// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Bounded, in-memory reading of OOXML (zip) packages.
//!
//! Entries are never written to disk, so archive paths cannot escape any
//! directory. Limits guard against zip bombs.

use crate::error::{Error, Result};
use std::collections::HashMap;
use std::io::Read;

pub struct Limits {
    pub max_archive: usize,
    pub max_entries: usize,
    pub max_entry: u64,
    pub max_total: u64,
    pub max_ratio: u64,
}

pub const DEFAULT_LIMITS: Limits = Limits {
    max_archive: 128 * 1024 * 1024,
    max_entries: 4000,
    max_entry: 64 * 1024 * 1024,
    max_total: 512 * 1024 * 1024,
    max_ratio: 200,
};

/// Maximum size of a single XML part once decompressed.
pub const MAX_XML: u64 = 16 * 1024 * 1024;

pub struct Package {
    archive: zip::ZipArchive<std::io::Cursor<Vec<u8>>>,
    names: HashMap<String, usize>,
    total_read: u64,
    limits: Limits,
}

fn safe_name(name: &str) -> bool {
    !name.starts_with('/')
        && !name.starts_with('\\')
        && !name.split(['/', '\\']).any(|p| p == "..")
        && !name.contains(':')
}

impl Package {
    pub fn open(bytes: Vec<u8>) -> Result<Self> {
        Self::open_with(bytes, DEFAULT_LIMITS)
    }

    pub fn open_with(bytes: Vec<u8>, limits: Limits) -> Result<Self> {
        if bytes.len() > limits.max_archive {
            return Err(Error::TooLarge(format!(
                "the file is larger than {} MB",
                limits.max_archive / 1024 / 1024
            )));
        }
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes))
            .map_err(|_| Error::Unreadable("not a valid Office (zip) file".into()))?;
        if archive.len() > limits.max_entries {
            return Err(Error::TooLarge(format!(
                "the package contains more than {} files",
                limits.max_entries
            )));
        }
        let mut names = HashMap::new();
        let mut declared: u64 = 0;
        for i in 0..archive.len() {
            let entry = archive
                .by_index_raw(i)
                .map_err(|_| Error::Unreadable("damaged package".into()))?;
            let name = entry
                .name()
                .map(|n| n.to_string())
                .map_err(|_| Error::Unreadable("damaged package".into()))?;
            if !safe_name(&name) {
                return Err(Error::Unreadable(format!("unsafe path in package: {name}")));
            }
            declared = declared.saturating_add(entry.size());
            names.insert(name.trim_start_matches('/').to_string(), i);
        }
        if declared > limits.max_total {
            return Err(Error::TooLarge(
                "the package expands to more than 512 MB".into(),
            ));
        }
        Ok(Package {
            archive,
            names,
            total_read: 0,
            limits,
        })
    }

    pub fn has(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.names.keys()
    }

    /// Reads an entry, enforcing the per-entry, ratio and total limits on the
    /// bytes actually produced (not only the declared sizes).
    pub fn read(&mut self, name: &str, max: u64) -> Result<Vec<u8>> {
        let index = *self
            .names
            .get(name)
            .ok_or_else(|| Error::Unreadable(format!("missing part {name}")))?;
        let max = max.min(self.limits.max_entry);
        let mut entry = self
            .archive
            .by_index(index)
            .map_err(|_| Error::Unreadable(format!("damaged part {name}")))?;
        let compressed = entry.compressed_size().max(1);
        let mut out = Vec::new();
        let read = entry
            .by_ref()
            .take(max + 1)
            .read_to_end(&mut out)
            .map_err(|_| Error::Unreadable(format!("damaged part {name}")))?;
        if read as u64 > max {
            return Err(Error::TooLarge(format!("part {name} is too large")));
        }
        if read as u64 > 1024 * 1024 && read as u64 / compressed > self.limits.max_ratio {
            return Err(Error::TooLarge(format!(
                "part {name} has a suspicious compression ratio"
            )));
        }
        self.total_read += read as u64;
        if self.total_read > self.limits.max_total {
            return Err(Error::TooLarge(
                "the package expands to more than 512 MB".into(),
            ));
        }
        Ok(out)
    }

    pub fn read_xml(&mut self, name: &str) -> Result<String> {
        let bytes = self.read(name, MAX_XML)?;
        String::from_utf8(bytes).map_err(|_| Error::Unreadable(format!("{name} is not UTF-8 XML")))
    }

    /// Relationship targets of a part: id -> resolved part name.
    pub fn relationships(&mut self, part: &str) -> Result<HashMap<String, String>> {
        let (dir, file) = match part.rsplit_once('/') {
            Some((d, f)) => (d.to_string(), f.to_string()),
            None => (String::new(), part.to_string()),
        };
        let rels_name = if dir.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{dir}/_rels/{file}.rels")
        };
        let mut map = HashMap::new();
        if !self.has(&rels_name) {
            return Ok(map);
        }
        let xml = self.read_xml(&rels_name)?;
        let doc = parse(&xml)?;
        for rel in doc.descendants().filter(|n| n.has_tag_name("Relationship")) {
            if rel.attribute("TargetMode") == Some("External") {
                continue;
            }
            if let (Some(id), Some(target)) = (rel.attribute("Id"), rel.attribute("Target")) {
                map.insert(id.to_string(), resolve(&dir, target));
            }
        }
        Ok(map)
    }
}

/// Resolves a relative target against a directory, normalizing `..`.
pub fn resolve(dir: &str, target: &str) -> String {
    let mut parts: Vec<&str> = if target.starts_with('/') {
        Vec::new()
    } else {
        dir.split('/').filter(|p| !p.is_empty()).collect()
    };
    for p in target.trim_start_matches('/').split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

pub fn parse(xml: &str) -> Result<roxmltree::Document<'_>> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 4_000_000,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(xml, options).map_err(|e| match e {
        roxmltree::Error::NodesLimitReached => {
            Error::TooLarge("a part has too many elements".into())
        }
        e => Error::Unreadable(format!("damaged XML: {e}")),
    })
}
