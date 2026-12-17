// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Embeds the application icon and version information into the Windows executable.

#[path = "src/raster.rs"]
mod raster;

fn main() {
    println!("cargo:rerun-if-changed=src/raster.rs");
    println!("cargo:rerun-if-changed=../design/icons/app-icon.svg");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let svg = std::fs::read("../design/icons/app-icon.svg").unwrap_or_default();
    let mut dir = ico::IconDir::new(ico::ResourceType::Icon);
    for size in [16u32, 32, 48, 256] {
        let Some(pixels) = raster::rasterize(&svg, size) else {
            println!("cargo:warning=could not draw the application icon");
            continue;
        };
        let image = ico::IconImage::from_rgba_data(size, size, pixels);
        if let Ok(entry) = ico::IconDirEntry::encode(&image) {
            dir.add_entry(entry);
        }
    }
    let ico_path = out.join("sayfix.ico");
    if let Ok(file) = std::fs::File::create(&ico_path) {
        let _ = dir.write(file);
    }
    let mut res = winresource::WindowsResource::new();
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") && cfg!(not(windows)) {
        res.set_toolkit_path("/usr/bin")
            .set_windres_path("x86_64-w64-mingw32-windres")
            .set_ar_path("x86_64-w64-mingw32-ar");
    }
    res.set_icon(&ico_path.to_string_lossy());
    res.set("ProductName", "Sayfix");
    res.set("FileDescription", "Sayfix - offline PDF toolkit");
    res.set(
        "LegalCopyright",
        "Copyright (C) 2026 dinler03. GPL-3.0-or-later.",
    );
    if let Err(e) = res.compile() {
        println!("cargo:warning=could not embed the Windows icon: {e}");
    }
}
