// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! License screen: the GPL and the third-party notices, embedded so that the
//! single executable always carries them.

use crate::app::{App, Screen};
use crate::i18n::t;
use crate::theme;
use eframe::egui::{self, RichText};

const GPL: &str = include_str!("../../LICENSE");
const NOTICES: &str = include_str!("../../THIRD_PARTY_NOTICES.txt");
pub const COPYRIGHT: &str = "Copyright (C) 2026 dinler03";
const PROJECT_URL: &str = "https://github.com/dinler03/sayfix";
/// Longest line in characters; longer ones are wrapped so every row has the
/// same height and only the visible rows are laid out.
const COLUMNS: usize = 96;

#[derive(Default)]
pub struct LicenseView {
    pub tab: usize,
    lines: Option<(usize, Vec<String>)>,
}

/// Dialog behind the About button of the top bar.
pub fn about(app: &mut App, ctx: &egui::Context) {
    if !app.about {
        return;
    }
    let modal = egui::Modal::new(egui::Id::unique("about")).show(ctx, |ui| {
        ui.set_width(340.0);
        summary(app, ui);
        ui.add_space(6.0);
        let width = ui.available_width();
        if theme::ghost(ui, t("Close", "Kapat"), width, 40.0).clicked() {
            ui.close();
        }
    });
    // "Show licenses" leaves the dialog for the license screen.
    app.about = app.about && !modal.should_close();
}

/// Version, copyright, license, no warranty and the project page; shown in the
/// settings and in the About dialog.
pub fn summary(app: &mut App, ui: &mut egui::Ui) {
    ui.label(theme::h(t("About", "Hakkında"), 22.0));
    ui.label(format!("Sayfix {}", env!("CARGO_PKG_VERSION")));
    ui.label(COPYRIGHT);
    ui.label(t(
        "Free software under GPL-3.0-or-later: you may use, share and change it under its terms. It comes with no warranty.",
        "GPL-3.0-or-later ile lisanslı özgür yazılım: koşullarına uyarak kullanabilir, paylaşabilir ve değiştirebilirsin. Hiçbir garanti verilmez.",
    ));
    ui.add_space(6.0);
    let width = ui.available_width();
    if theme::ghost(ui, t("Show licenses", "Lisansları göster"), width, 40.0).clicked() {
        app.screen = Screen::Licenses;
        app.about = false;
    }
    ui.add_space(6.0);
    ui.label(t(
        "Source code and new versions:",
        "Kaynak kod ve yeni sürümler:",
    ));
    ui.label(theme::b(PROJECT_URL.trim_start_matches("https://")));
    if theme::ghost(
        ui,
        t("Open project page", "Proje sayfasını aç"),
        width,
        40.0,
    )
    .clicked()
        && open_project_page().is_err()
    {
        app.error = Some(t("The browser could not be opened.", "Tarayıcı açılamadı.").into());
    }
}

/// Opens the project page in the default browser, only when the user asks for
/// it. Sayfix itself makes no connection.
fn open_project_page() -> std::io::Result<()> {
    // Full path on Windows: a planted explorer.exe next to sayfix.exe must not run.
    let program = if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        std::path::PathBuf::from(root).join("explorer.exe")
    } else {
        "xdg-open".into()
    };
    std::process::Command::new(program)
        .arg(PROJECT_URL)
        .spawn()
        .map(drop)
}

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let p = theme::palette(ui);
    egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(48, 30))
        .show(ui, |ui| {
            ui.label(theme::h(t("Licenses", "Lisanslar"), 40.0));
            ui.label(
                RichText::new(format!("{COPYRIGHT} · GPL-3.0-or-later"))
                    .size(15.0)
                    .color(p.muted),
            );
            ui.add_space(10.0);
            let view = &mut app.licenses;
            let tabs = [
                t("Sayfix (GPL)", "Sayfix (GPL)"),
                t("Third-party components", "Üçüncü taraf bileşenler"),
            ];
            if let Some(tab) = theme::segmented(ui, &tabs, view.tab) {
                view.tab = tab;
            }
            ui.label(
                RichText::new(t(
                    "License texts are shown in their original language.",
                    "Lisans metinleri özgün dillerinde gösterilir.",
                ))
                .color(p.muted),
            );
            ui.add_space(10.0);
            let tab = view.tab;
            if view.lines.as_ref().is_none_or(|(t, _)| *t != tab) {
                view.lines = Some((tab, wrap(if tab == 0 { GPL } else { NOTICES }, COLUMNS)));
            }
            let Some((_, lines)) = &view.lines else {
                return;
            };
            theme::block(p, 16).inner_margin(16).show(ui, |ui| {
                let row = ui.text_style_height(&egui::TextStyle::Monospace);
                ui.spacing_mut().item_spacing.y = 2.0;
                egui::ScrollArea::both()
                    .id_salt(("licenses", tab))
                    .auto_shrink([false, false])
                    .show_rows(ui, row, lines.len(), |ui, range| {
                        for line in lines.get(range).unwrap_or_default() {
                            // A blank label would be shorter than a text row.
                            let text = if line.is_empty() { " " } else { line };
                            ui.add(egui::Label::new(RichText::new(text).monospace()).extend());
                        }
                    });
            });
        });
}

/// Splits `text` into lines of at most `columns` characters, at spaces where
/// possible. No text is dropped except the space at a break.
fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line;
        while let Some((limit, _)) = rest.char_indices().nth(columns) {
            let head = &rest[..limit];
            let cut = match head.rfind(' ') {
                Some(i) if !head[..i].trim().is_empty() => i,
                _ => limit,
            };
            out.push(rest[..cut].to_string());
            rest = rest[cut..].trim_start_matches(' ');
        }
        out.push(rest.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_texts_are_complete() {
        assert!(GPL.contains("GNU GENERAL PUBLIC LICENSE"));
        assert!(GPL.contains("END OF TERMS AND CONDITIONS"));
        for part in [
            "PDFium",
            "Tesseract OCR",
            "Leptonica",
            "egui 0.",
            "Noto Sans",
        ] {
            assert!(NOTICES.contains(part), "{part} is missing");
        }
    }

    #[test]
    fn wrapping_keeps_every_word() {
        for text in [GPL, NOTICES, "ğüşıöç ".repeat(60).as_str()] {
            let lines = wrap(text, COLUMNS);
            assert!(lines.iter().all(|l| l.chars().count() <= COLUMNS));
            let squash = |s: &str| s.split_whitespace().collect::<String>();
            assert_eq!(squash(&lines.join("\n")), squash(text));
        }
    }
}
