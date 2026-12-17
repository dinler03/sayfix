// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Safe output writing: temp file + fsync + rename; never silently overwrites.

use crate::error::{Error, Result};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Writes `bytes` to `target` atomically. Fails if `target` exists and
/// `overwrite` is false, or if `target` is one of `protected` (the inputs).
pub fn write_atomic(
    target: &Path,
    bytes: &[u8],
    overwrite: bool,
    protected: &[PathBuf],
) -> Result<()> {
    let canonical_target = target
        .parent()
        .and_then(|p| fs::canonicalize(p).ok())
        .map(|p| p.join(target.file_name().unwrap_or_default()));
    for input in protected {
        if let (Some(a), Ok(b)) = (&canonical_target, fs::canonicalize(input))
            && *a == b
        {
            return Err(Error::invalid(
                "the output would overwrite an input file; choose another name",
            ));
        }
    }
    if target.exists() && !overwrite {
        return Err(Error::invalid(format!(
            "{} already exists",
            target.display()
        )));
    }
    let dir = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".into());
    let tmp = dir.join(format!(".{name}.{}.sayfix-tmp", std::process::id()));
    let result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, target)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&tmp);
        return Err(Error::io(target, error));
    }
    Ok(())
}

/// Suggests a free output path next to `input`: `<stem>-<suffix>.<ext>`, adding (2), (3)… when taken.
pub fn suggest_path(input: &Path, suffix: &str, ext: &str) -> PathBuf {
    let dir = input.parent().unwrap_or(Path::new("."));
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "document".into());
    let mut candidate = dir.join(format!("{stem}-{suffix}.{ext}"));
    let mut n = 2;
    while candidate.exists() {
        candidate = dir.join(format!("{stem}-{suffix} ({n}).{ext}"));
        n += 1;
    }
    candidate
}

/// Builds a ZIP archive in memory. Duplicate names get " (n)" suffixes.
pub fn zip_entries(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>> {
    use std::collections::HashSet;
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut out);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let mut used = HashSet::new();
        for (name, data) in entries {
            let safe = sanitize_entry_name(name);
            let mut unique = safe.clone();
            let mut n = 2;
            while !used.insert(unique.clone()) {
                unique = match safe.rsplit_once('.') {
                    Some((stem, ext)) => format!("{stem} ({n}).{ext}"),
                    None => format!("{safe} ({n})"),
                };
                n += 1;
            }
            writer.start_file(unique, options)?;
            writer.write_all(data)?;
        }
        writer.finish()?;
    }
    Ok(out.into_inner())
}

fn sanitize_entry_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = cleaned.trim_start_matches('.').trim();
    if trimmed.is_empty() {
        "file".into()
    } else {
        trimmed.to_string()
    }
}
