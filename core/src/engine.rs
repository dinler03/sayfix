// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Process-wide PDFium instance, loaded from the copy embedded in the executable.

use crate::error::{Error, Result};
use pdfium_render::prelude::*;
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static EMBEDDED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/pdfium.deflate"));
static EMBEDDED_SHA: &str = include_str!(concat!(env!("OUT_DIR"), "/pdfium.sha256"));
static PDFIUM: OnceLock<std::result::Result<Pdfium, String>> = OnceLock::new();

fn lib_name() -> &'static str {
    if cfg!(windows) {
        "pdfium.dll"
    } else {
        "libpdfium.so"
    }
}

/// Directory the embedded library is unpacked to. Overridable for tests and portable use.
pub fn cache_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("SAYFIX_CACHE_DIR") {
        return PathBuf::from(dir);
    }
    let base = dirs::cache_dir().unwrap_or_else(std::env::temp_dir);
    base.join(if cfg!(windows) { "Sayfix" } else { "sayfix" })
}

fn file_matches(path: &Path) -> bool {
    match fs::read(path) {
        Ok(bytes) => {
            let digest = Sha256::digest(&bytes);
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            hex == EMBEDDED_SHA.trim()
        }
        Err(_) => false,
    }
}

/// Unpacks the library (if missing or modified) and returns its path.
fn unpack() -> std::result::Result<PathBuf, String> {
    let dir = cache_dir().join(format!("pdfium-{}", &EMBEDDED_SHA.trim()[..16]));
    let target = dir.join(lib_name());
    if file_matches(&target) {
        return Ok(target);
    }
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let bytes = miniz_oxide::inflate::decompress_to_vec(EMBEDDED)
        .map_err(|e| format!("embedded PDFium is damaged: {e:?}"))?;
    let tmp = dir.join(format!("{}.{}.tmp", lib_name(), std::process::id()));
    {
        let mut file = fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }
    if fs::rename(&tmp, &target).is_err() {
        // Another process may hold the file open (Windows); accept it if it is intact.
        let _ = fs::remove_file(&tmp);
        if !file_matches(&target) {
            return Err(format!("could not write {}", target.display()));
        }
    }
    if !file_matches(&target) {
        return Err("unpacked PDFium failed its integrity check".into());
    }
    Ok(target)
}

/// The shared PDFium instance. Loads it on first use.
pub fn pdfium() -> Result<&'static Pdfium> {
    let slot = PDFIUM.get_or_init(|| {
        let path = unpack()?;
        let bindings = Pdfium::bind_to_library(&path).map_err(|e| e.to_string())?;
        Ok(Pdfium::new(bindings))
    });
    slot.as_ref().map_err(|e| Error::Engine(e.clone()))
}
