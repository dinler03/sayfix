#![cfg_attr(windows, windows_subsystem = "windows")]
//! Sayfix: offline desktop PDF toolkit.
//!
//! Copyright (C) 2026 dinler03
//! SPDX-License-Identifier: GPL-3.0-or-later

mod app;
mod docview;
mod editor;
mod i18n;
mod icon;
mod licenses;
mod print;
mod raster;
mod render_service;
mod settings;
mod task;
mod textsel;
mod theme;
mod toolpanel;
mod tools;
mod viewer;

use std::path::PathBuf;

const HELP: &str = "Sayfix — offline PDF toolkit\n\nUsage: sayfix [FILE.pdf ...]\n\nOptions:\n  -h, --help       Show this help\n  -V, --version    Show the version\n";

fn main() -> eframe::Result<()> {
    let mut files = Vec::new();
    for arg in std::env::args_os().skip(1) {
        match arg.to_str() {
            Some("-h") | Some("--help") => {
                print!("{HELP}");
                return Ok(());
            }
            Some("-V") | Some("--version") => {
                println!("Sayfix {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            _ => files.push(PathBuf::from(arg)),
        }
    }
    let viewport = egui::ViewportBuilder::default()
        .with_title("Sayfix")
        .with_app_id("sayfix")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([720.0, 480.0])
        .with_drag_and_drop(true)
        .with_icon(icon::icon_data());
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Sayfix",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, files)))),
    )
}
