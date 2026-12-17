// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Embeds the PDFium shared library (compressed) into the crate, so the final
//! executable is a single file. See CONTRIBUTING.md (Architecture).
use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("..");
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let lib = match os.as_str() {
        "windows" => root.join("vendor/pdfium/win-x64/bin/pdfium.dll"),
        _ => root.join("vendor/pdfium/linux-x64/lib/libpdfium.so"),
    };
    println!("cargo:rerun-if-changed={}", lib.display());
    let bytes = match fs::read(&lib) {
        Ok(bytes) => bytes,
        Err(error) => {
            println!(
                "cargo:warning=PDFium library missing at {} ({error}). Run scripts/fetch-pdfium.sh first.",
                lib.display()
            );
            std::process::exit(1);
        }
    };
    let digest = Sha256::digest(&bytes);
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    let compressed = miniz_oxide::deflate::compress_to_vec(&bytes, 8);
    let out = PathBuf::from(env::var("OUT_DIR").unwrap_or_default());
    if fs::write(out.join("pdfium.deflate"), compressed).is_err()
        || fs::write(out.join("pdfium.sha256"), hex).is_err()
    {
        println!("cargo:warning=could not write embedded PDFium");
        std::process::exit(1);
    }
}
