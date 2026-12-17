// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Screens for every tool except the three editors.

use crate::app::{App, InputFile};
use crate::i18n::{error_text, format_bytes, is_tr, t};
use crate::task::Task;
use crate::theme;
use crate::tools::Category;
use crate::tools::Tool;
use egui::{Color32, Key, Rect, RichText, Sense, Vec2, pos2, vec2};
use sayfix_core::business::{Kind, Line, Paper, Party};
use sayfix_core::compress::Level;
use sayfix_core::convert::{Enhance, ImagePdfOptions, Orientation, PageSize};
use sayfix_core::draw::Rgb;
use sayfix_core::render::ImageFormat;
use sayfix_core::{Error, Job, pages, pdf, stamp};
use std::collections::BTreeSet;
use zeroize::Zeroizing;

/// Work run on a background thread.
type JobFn = Box<dyn FnOnce(&Job) -> Result<Output, Error> + Send>;

pub struct Output {
    pub files: Vec<(String, Vec<u8>)>,
    pub message: Option<String>,
    pub report: Option<String>,
    pub tool: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SplitMode {
    Every,
    At,
    Size,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BatchOp {
    Compress,
    Split,
    ToImages,
    ToWord,
    Rotate,
    Protect,
    Unlock,
    Metadata,
    Flatten,
    Text,
    Watermark,
    Numbers,
    Repair,
}

pub struct Options {
    pub selection: BTreeSet<usize>,
    pub range: String,
    pub order: Vec<usize>,
    pub rotations: Vec<i64>,
    pub split_mode: SplitMode,
    pub split_n: usize,
    pub split_at: String,
    pub split_mb: f32,
    pub margins: pages::Margins,
    pub watermark: stamp::WatermarkOptions,
    pub watermark_color: [u8; 3],
    pub numbers: stamp::PageNumberOptions,
    pub number_position: usize,
    pub header: stamp::HeaderFooterOptions,
    pub image_opts: ImagePdfOptions,
    pub image_format: ImageFormat,
    pub dpi: f32,
    pub jpeg_quality: u8,
    pub ocr: bool,
    pub ocr_pages: usize,
    pub level: Level,
    pub rasterize: bool,
    pub blank_threshold: f32,
    pub blank_found: Option<Vec<usize>>,
    pub password: Zeroizing<String>,
    pub password2: Zeroizing<String>,
    pub meta: sayfix_core::metadata::Info,
    pub batch_op: BatchOp,
    pub batch_text: String,
    pub business: Paper,
    pub preview: Option<egui::TextureHandle>,
    pub preview_task: Option<Task<image::RgbaImage>>,
    pub preview_page: usize,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            selection: BTreeSet::new(),
            range: String::new(),
            order: Vec::new(),
            rotations: Vec::new(),
            split_mode: SplitMode::Every,
            split_n: 1,
            split_at: String::new(),
            split_mb: 5.0,
            margins: pages::Margins {
                top: 5.0,
                right: 5.0,
                bottom: 5.0,
                left: 5.0,
            },
            watermark: stamp::WatermarkOptions {
                text: String::new(),
                ..Default::default()
            },
            watermark_color: [200, 30, 30],
            numbers: stamp::PageNumberOptions::default(),
            number_position: 1,
            header: stamp::HeaderFooterOptions::default(),
            image_opts: ImagePdfOptions::default(),
            image_format: ImageFormat::Png,
            dpi: 150.0,
            jpeg_quality: 88,
            ocr: false,
            ocr_pages: 10,
            level: Level::Balanced,
            rasterize: false,
            blank_threshold: sayfix_core::blank::DEFAULT_THRESHOLD,
            blank_found: None,
            password: Zeroizing::new(String::new()),
            password2: Zeroizing::new(String::new()),
            meta: Default::default(),
            batch_op: BatchOp::Compress,
            batch_text: String::new(),
            business: default_business(Kind::Invoice),
            preview: None,
            preview_task: None,
            preview_page: 0,
        }
    }
}

impl Options {
    pub fn reset_selection(&mut self) {
        self.selection.clear();
        self.range.clear();
        self.order.clear();
        self.rotations.clear();
        self.blank_found = None;
        self.preview = None;
        self.preview_task = None;
        self.preview_page = 0;
        self.password = Zeroizing::new(String::new());
        self.password2 = Zeroizing::new(String::new());
    }

    fn selection_expr(&self) -> String {
        if self.selection.is_empty() {
            self.range.clone()
        } else {
            let v: Vec<usize> = self.selection.iter().copied().collect();
            sayfix_core::pagesel::label(&v).replace('_', ",")
        }
    }
}

pub fn default_business(kind: Kind) -> Paper {
    let (y, m, d, ..) = sayfix_core::metadata::civil(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0),
    );
    Paper {
        kind,
        number: format!("{y}-001"),
        date: format!("{d:02}.{m:02}.{y}"),
        second_date: String::new(),
        seller: Party::default(),
        customer: Party::default(),
        lines: vec![Line {
            description: String::new(),
            quantity: 1.0,
            price: 0.0,
        }],
        currency: if is_tr() { "TRY".into() } else { "USD".into() },
        tax_name: String::new(),
        tax_percent: if is_tr() { 20.0 } else { 0.0 },
        note: String::new(),
        paid_by: String::new(),
        accent: Rgb(0.878, 0.353, 0.169),
        logo: None,
        turkish: is_tr(),
    }
}

// ---------------------------------------------------------------------- helpers

fn accepts(tool: Tool) -> (&'static str, &'static [&'static str], bool) {
    match tool {
        Tool::ImageToPdf | Tool::MakePdf => (
            "Images",
            &["jpg", "jpeg", "png", "webp", "bmp", "gif", "tif", "tiff"],
            true,
        ),
        Tool::WordToPdf => ("Word", &["docx"], false),
        Tool::ExcelToPdf => ("Excel", &["xlsx", "xlsm"], false),
        Tool::PptToPdf => ("PowerPoint", &["pptx"], false),
        Tool::Merge | Tool::Batch | Tool::Compare => ("PDF", &["pdf"], true),
        _ => ("PDF", &["pdf"], false),
    }
}

fn wants_pdf(tool: Tool) -> bool {
    !matches!(
        tool,
        Tool::ImageToPdf
            | Tool::MakePdf
            | Tool::WordToPdf
            | Tool::ExcelToPdf
            | Tool::PptToPdf
            | Tool::Invoice
            | Tool::Receipt
            | Tool::Quote
    )
}

fn stem(name: &str) -> String {
    match name.rsplit_once('.') {
        Some((s, _)) if !s.is_empty() => s.to_string(),
        _ => name.to_string(),
    }
}

impl App {
    pub fn add_files_dialog(&mut self, ctx: &egui::Context, tool: Tool) {
        let (name, exts, multiple) = accepts(tool);
        let files = self.pick_files(multiple, &[(name, exts)]);
        if !multiple && !files.is_empty() {
            self.clear_inputs();
        }
        self.load_files(ctx, files, false);
    }

    pub fn on_inputs_changed(&mut self) {
        self.opts.reset_selection();
        if let Some(first) = self.inputs.first().filter(|f| f.is_pdf) {
            self.opts.order = (0..first.pages).collect();
            self.opts.rotations = vec![0; first.pages];
            self.opts.numbers.last_page = 0;
            if let Ok(doc) = pdf::open(&first.bytes, first.pw().as_deref()) {
                self.opts.meta = sayfix_core::metadata::read(&doc);
            }
        }
    }
}

fn single_input(app: &App) -> Result<InputFile, String> {
    app.inputs
        .first()
        .cloned()
        .ok_or_else(|| t("Add a file first.", "Önce bir dosya ekle.").to_string())
}

// ---------------------------------------------------------------------- screen

pub fn action_label(tool: Tool) -> &'static str {
    match tool {
        Tool::Merge => t("Merge", "Birleştir"),
        Tool::Split => t("Split", "Böl"),
        Tool::Watermark => t("Add watermark", "Filigran ekle"),
        Tool::DeletePages => t("Delete pages", "Sayfaları sil"),
        Tool::PageNumbers => t("Add page numbers", "Numara ekle"),
        Tool::Reorder => t("Save new order", "Yeni sırayı kaydet"),
        Tool::Rotate => t("Rotate", "Döndür"),
        Tool::ExtractPages => t("Extract pages", "Sayfaları ayıkla"),
        Tool::Crop => t("Crop", "Kırp"),
        Tool::HeaderFooter => t("Add header & footer", "Üst/alt bilgi ekle"),
        Tool::MakePdf | Tool::ImageToPdf => t("Create PDF", "PDF oluştur"),
        Tool::PdfToImage => t("Convert to images", "Görsele çevir"),
        Tool::PdfToWord => t("Convert to Word", "Word'e çevir"),
        Tool::WordToPdf | Tool::ExcelToPdf | Tool::PptToPdf => t("Convert to PDF", "PDF'ye çevir"),
        Tool::ExtractText => t("Extract text", "Metni çıkar"),
        Tool::ExtractImages => t("Extract images", "Görselleri çıkar"),
        Tool::Compress => t("Compress", "Sıkıştır"),
        Tool::Flatten => t("Flatten", "Düzleştir"),
        Tool::Repair => t("Repair", "Onar"),
        Tool::Compare => t("Compare", "Karşılaştır"),
        Tool::RemoveBlank => t("Remove blank pages", "Boş sayfaları sil"),
        Tool::Batch => t("Run batch", "Toplu işlemi başlat"),
        Tool::VerifySignatures => t("Verify", "Doğrula"),
        Tool::Protect => t("Add password", "Parola koy"),
        Tool::Unlock => t("Remove password", "Parolayı kaldır"),
        Tool::Metadata => t("Save info", "Bilgiyi kaydet"),
        Tool::RemoveHidden => t("Remove hidden info", "Gizli bilgileri sil"),
        Tool::RemoveComments => t("Remove comments", "Yorumları sil"),
        Tool::Sanitize => t("Clean up", "Temizle"),
        Tool::Invoice => t("Create invoice", "Faturayı oluştur"),
        Tool::Receipt => t("Create receipt", "Makbuzu oluştur"),
        Tool::Quote => t("Create quote", "Teklifi oluştur"),
        Tool::View | Tool::Edit | Tool::MakeFillable | Tool::Sign => t("Apply", "Uygula"),
    }
}

fn empty_heading(tool: Tool) -> &'static str {
    match tool {
        Tool::Merge => t(
            "Add at least two PDFs to merge",
            "Birleştirmek için en az iki PDF ekle",
        ),
        Tool::Compare => t(
            "Add the two PDFs to compare",
            "Karşılaştırılacak iki PDF'yi ekle",
        ),
        Tool::Batch => t("Add the PDFs to process", "İşlenecek PDF'leri ekle"),
        Tool::ImageToPdf | Tool::MakePdf => t(
            "Add photos or images to start",
            "Başlamak için fotoğraf veya görsel ekle",
        ),
        Tool::WordToPdf => t(
            "Add a Word (.docx) file to start",
            "Başlamak için bir Word (.docx) dosyası ekle",
        ),
        Tool::ExcelToPdf => t(
            "Add an Excel (.xlsx) file to start",
            "Başlamak için bir Excel (.xlsx) dosyası ekle",
        ),
        Tool::PptToPdf => t(
            "Add a PowerPoint (.pptx) file to start",
            "Başlamak için bir PowerPoint (.pptx) dosyası ekle",
        ),
        _ => t("Add a PDF to start", "Başlamak için bir PDF ekle"),
    }
}

/// The category band at the top of every tool screen.
pub fn tool_band(app: &mut App, ui: &mut egui::Ui, tool: Tool) {
    let p = theme::palette(ui);
    let info = crate::tools::info(tool);
    let color = theme::tool_color(tool, p.dark);
    let band = egui::Panel::top("tool-band")
        .show_separator_line(false)
        .frame(egui::Frame::new().fill(color).inner_margin(egui::Margin {
            left: 28,
            right: 28,
            top: 16,
            bottom: 18,
        }))
        .show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(theme::INK);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                let icon = app.icons.show(ui, info.id, 48.0);
                ui.painter().rect_stroke(
                    icon.rect,
                    12.0,
                    egui::Stroke::new(2.0, theme::INK),
                    egui::StrokeKind::Outside,
                );
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(theme::h(if is_tr() { info.tr } else { info.en }, 30.0));
                    ui.label(
                        theme::b(if is_tr() { info.desc_tr } else { info.desc_en }).size(15.0),
                    );
                });
            });
        });
    theme::bottom_rule(ui, band.response.rect, theme::INK);
}

pub fn show(app: &mut App, ui: &mut egui::Ui, tool: Tool) {
    tool_band(app, ui, tool);
    if matches!(tool, Tool::Edit | Tool::MakeFillable | Tool::Sign) {
        crate::editor::show(app, ui, tool);
        return;
    }
    poll_preview(app, ui.ctx());
    let ctx = ui.ctx().clone();
    let p = theme::palette(ui);
    let run_shortcut = ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter));
    egui::Panel::right("options")
        .resizable(true)
        .default_size(360.0)
        .min_size(300.0)
        .frame(
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(egui::Margin {
                    left: 24,
                    right: 24,
                    top: 22,
                    bottom: 22,
                })
                .stroke(egui::Stroke::new(2.0, p.line)),
        )
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if app.output.is_some() {
                        output_area(app, ui);
                        ui.add_space(14.0);
                    }
                    if app.task.is_none() && app.output.is_none() {
                        if !matches!(tool, Tool::Invoice | Tool::Receipt | Tool::Quote) {
                            ui.label(theme::h(t("Options", "Seçenekler"), 20.0));
                            ui.add_space(4.0);
                        }
                        options_ui(app, ui, tool);
                        ui.add_space(14.0);
                    }
                    run_area(app, ui, tool, run_shortcut);
                });
        });
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(p.ground)
                .inner_margin(egui::Margin {
                    left: 28,
                    right: 28,
                    top: 22,
                    bottom: 22,
                }),
        )
        .show(ui, |ui| {
            if matches!(tool, Tool::Invoice | Tool::Receipt | Tool::Quote) {
                business_form(app, ui, tool);
                return;
            }
            if app.inputs.is_empty() {
                empty_state(app, ui, &ctx, tool);
                return;
            }
            inputs_ui(app, ui, &ctx, tool);
            ui.add_space(10.0);
            if let Some(tex) = app.opts.preview.clone() {
                theme::split_row(
                    ui,
                    30.0,
                    |ui| {
                        ui.label(theme::h(
                            t("Preview of the result", "Sonucun önizlemesi"),
                            20.0,
                        ));
                    },
                    |ui| {
                        if ui.button(t("Close", "Kapat")).clicked() {
                            app.opts.preview = None;
                        }
                    },
                );
                let size = tex.resolution_vec2();
                let scale = (ui.available_width() / size.x)
                    .min((ui.available_height() - 10.0) / size.y)
                    .min(1.0);
                let r = ui
                    .vertical_centered(|ui| ui.image((tex.id(), size * scale)))
                    .inner;
                ui.painter().rect_stroke(
                    r.rect,
                    2.0,
                    egui::Stroke::new(2.0, theme::INK),
                    egui::StrokeKind::Outside,
                );
                return;
            }
            if let Some(report) = app.output.as_ref().and_then(|o| o.report.clone()) {
                ui.label(theme::h(t("Report", "Rapor"), 20.0));
                theme::block(p, 14)
                    .stroke(egui::Stroke::new(2.0, p.line))
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("report")
                            .show(ui, |ui| {
                                let mut text = report;
                                ui.add(
                                    egui::TextEdit::multiline(&mut text)
                                        .desired_width(f32::INFINITY)
                                        .font(egui::TextStyle::Monospace)
                                        .frame(egui::Frame::NONE)
                                        .interactive(true),
                                );
                            });
                    });
                return;
            }
            if app.inputs.first().is_some_and(|f| f.is_pdf)
                && !matches!(tool, Tool::Merge | Tool::Batch | Tool::Compare)
            {
                page_grid(app, ui, tool);
            }
        });
}

fn empty_state(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, tool: Tool) {
    let p = theme::palette(ui);
    let rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(rect, egui::Sense::click());
    ui.painter().rect_filled(rect, 24.0, p.surface);
    theme::dashed_rect(ui.painter(), rect.shrink(1.5), 24.0, p.muted, 3.0);
    let c = rect.center();
    let fan_rect =
        egui::Rect::from_center_size(egui::pos2(c.x, c.y - 92.0), egui::vec2(240.0, 180.0));
    theme::fan(ui.painter(), fan_rect, p.dark);
    ui.painter().text(
        egui::pos2(c.x, fan_rect.max.y + 48.0),
        egui::Align2::CENTER_CENTER,
        empty_heading(tool),
        egui::FontId::new(28.0, theme::display()),
        p.text,
    );
    let (kind, _, multiple) = accepts(tool);
    let sub = if multiple {
        format!(
            "{} ({kind})",
            t(
                "Drag files here or choose them from your computer.",
                "Dosyaları buraya sürükle ya da bilgisayarından seç."
            )
        )
    } else {
        format!(
            "{} ({kind})",
            t(
                "Drag a file here or choose it from your computer.",
                "Dosyayı buraya sürükle ya da bilgisayarından seç."
            )
        )
    };
    ui.painter().text(
        egui::pos2(c.x, fan_rect.max.y + 84.0),
        egui::Align2::CENTER_CENTER,
        sub,
        egui::FontId::new(16.0, egui::FontFamily::Proportional),
        p.muted,
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(egui::Rect::from_center_size(
                egui::pos2(c.x, fan_rect.max.y + 130.0),
                egui::vec2(160.0, 44.0),
            ))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    let button = theme::ink_button(&mut child, t("Choose file", "Dosya seç"));
    if button.clicked() || response.clicked() {
        app.add_files_dialog(ctx, tool);
    }
}

fn inputs_ui(app: &mut App, ui: &mut egui::Ui, ctx: &egui::Context, tool: Tool) {
    let p = theme::palette(ui);
    let (_, _, multiple) = accepts(tool);
    let mut add = false;
    let mut clear = false;
    theme::split_row(
        ui,
        40.0,
        |ui| {
            ui.label(theme::h(
                if multiple {
                    t("Files", "Dosyalar")
                } else {
                    t("File", "Dosya")
                },
                20.0,
            ));
        },
        |ui| {
            let label = if multiple {
                t("Add files", "Dosya ekle")
            } else {
                t("Choose another", "Başka dosya seç")
            };
            if ui
                .add(egui::Button::new(theme::b(label)).min_size(egui::vec2(0.0, 40.0)))
                .on_hover_text("Ctrl+O")
                .clicked()
            {
                add = true;
            }
            if app.inputs.len() > 1
                && ui
                    .add(
                        egui::Button::new(theme::b(t("Clear", "Temizle")))
                            .min_size(egui::vec2(0.0, 40.0)),
                    )
                    .clicked()
            {
                clear = true;
            }
        },
    );
    if add {
        app.add_files_dialog(ctx, tool);
    }
    if clear {
        app.clear_inputs();
        return;
    }
    let mut remove = None;
    let mut swap = None;
    let n = app.inputs.len();
    let strips = [
        Category::Edit,
        Category::Convert,
        Category::Create,
        Category::Optimize,
        Category::Secure,
    ];
    for (i, f) in app.inputs.iter().enumerate() {
        let wrong = (!wants_pdf(tool) && f.is_pdf) || (wants_pdf(tool) && !f.is_pdf);
        egui::Frame::new().fill(p.surface).stroke(egui::Stroke::new(2.0, if wrong { theme::INK } else { p.line })).corner_radius(14).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
            let color = theme::cat(strips[i % strips.len()], p.dark);
            theme::split_row(ui, 40.0, |ui| {
                if multiple {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                    ui.painter().circle(rect.center(), 13.0, color, egui::Stroke::new(2.0, theme::INK));
                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, format!("{}", i + 1), egui::FontId::new(13.0, theme::bold()), theme::INK);
                }
                theme::mini_page(ui, 30.0, 38.0, multiple.then_some(color));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(theme::b(&f.name));
                    let mut detail = format_bytes(f.bytes.len() as u64);
                    if f.is_pdf {
                        detail.push_str(&format!(" · {}", crate::i18n::count(f.pages, "page", "pages", "sayfa")));
                    }
                    if f.password.is_some() {
                        detail.push_str(&format!(" · {}", t("unlocked with password", "parolayla açıldı")));
                    }
                    ui.label(RichText::new(detail).size(13.0).color(p.muted));
                    if wrong {
                        ui.label(theme::b(t("This tool cannot use this file type. Remove it or choose another file.", "Bu araç bu dosya türünü kullanamaz. Listeden çıkar ya da başka dosya seç.")).size(13.0));
                    }
                });
            }, |ui| {
                if ui.add(egui::Button::new(theme::b("✕")).min_size(egui::vec2(36.0, 36.0))).on_hover_text(t("Remove from list", "Listeden çıkar")).clicked() {
                    remove = Some(i);
                }
                if multiple && n > 1 {
                    if ui.add_enabled(i + 1 < n, egui::Button::new(theme::b("↓")).min_size(egui::vec2(36.0, 36.0))).on_hover_text(t("Move down", "Aşağı taşı")).clicked() {
                        swap = Some((i, i + 1));
                    }
                    if ui.add_enabled(i > 0, egui::Button::new(theme::b("↑")).min_size(egui::vec2(36.0, 36.0))).on_hover_text(t("Move up", "Yukarı taşı")).clicked() {
                        swap = Some((i, i - 1));
                    }
                }
            });
        });
    }
    if multiple && n > 1 && tool == Tool::Merge {
        ui.label(
            RichText::new(t(
                "The files are joined in this order. Use ↑ ↓ to change it.",
                "Dosyalar bu sırayla birleştirilir. Sırayı ↑ ↓ ile değiştir.",
            ))
            .size(13.0)
            .color(p.muted),
        );
    }
    if let Some((a, b)) = swap {
        app.inputs.swap(a, b);
        app.output = None;
    }
    if let Some(i) = remove {
        app.remove_input(i);
    }
    if app.inputs.len() > 1 && !multiple {
        let extra: Vec<usize> = (1..app.inputs.len()).collect();
        for i in extra.into_iter().rev() {
            app.remove_input(i);
        }
    }
}

// ---------------------------------------------------------------------- page grid

fn page_grid(app: &mut App, ui: &mut egui::Ui, tool: Tool) {
    let accent = theme::tool_color(tool, theme::palette(ui).dark);
    let Some(file) = app.inputs.first().cloned() else {
        return;
    };
    let Some(id) = file.doc else { return };
    let ready = app.docs.get(id).is_some_and(|v| v.is_ready());
    if !ready {
        ui.spinner();
        return;
    }
    let sizes = app
        .docs
        .get(id)
        .map(|v| v.sizes.clone())
        .unwrap_or_default();
    let selecting = matches!(
        tool,
        Tool::DeletePages
            | Tool::ExtractPages
            | Tool::Rotate
            | Tool::Split
            | Tool::PdfToImage
            | Tool::RemoveBlank
            | Tool::Watermark
            | Tool::Crop
    );
    let hint = match tool {
        Tool::DeletePages => t("Click the pages to delete.", "Silinecek sayfalara tıkla."),
        Tool::ExtractPages => t("Click the pages to keep.", "Saklanacak sayfalara tıkla."),
        Tool::Rotate => t(
            "Click a page to turn it 90°. Right-click turns it back.",
            "Sayfayı 90° döndürmek için tıkla. Sağ tık geri döndürür.",
        ),
        Tool::Reorder => t(
            "Drag pages to a new place, or select one and use ◀ ▶.",
            "Sayfaları yeni yerine sürükle veya birini seçip ◀ ▶ kullan.",
        ),
        Tool::Split => t(
            "Optional: select pages to split only those.",
            "İsteğe bağlı: yalnızca belirli sayfaları bölmek için seç.",
        ),
        Tool::RemoveBlank => t(
            "Find blank pages, then check the marked pages.",
            "Boş sayfaları bul, sonra işaretlenenleri kontrol et.",
        ),
        _ => t("Pages", "Sayfalar"),
    };
    ui.horizontal(|ui| {
        ui.label(hint);
        if selecting {
            if ui.small_button(t("Select all", "Tümünü seç")).clicked() {
                app.opts.selection = (0..sizes.len()).collect();
            }
            if ui.small_button(t("Select none", "Seçimi kaldır")).clicked() {
                app.opts.selection.clear();
            }
        }
        if tool == Tool::Reorder {
            if ui.small_button(t("Reverse", "Ters çevir")).clicked() {
                app.opts.order.reverse();
            }
            if ui.small_button(t("Reset", "Sıfırla")).clicked() {
                app.opts.order = (0..sizes.len()).collect();
            }
        }
    });
    let order: Vec<usize> = if tool == Tool::Reorder && app.opts.order.len() == sizes.len() {
        app.opts.order.clone()
    } else {
        (0..sizes.len()).collect()
    };
    let thumb_w = 130.0f32;
    let cell = vec2(thumb_w + 16.0, thumb_w * 1.45 + 30.0);
    let per_row = ((ui.available_width()) / cell.x).floor().max(1.0) as usize;
    let rows = order.len().div_ceil(per_row);
    let ppp = ui.ctx().pixels_per_point();
    let mut drop_target: Option<(usize, usize)> = None;
    let blank = app.opts.blank_found.clone().unwrap_or_default();
    egui::ScrollArea::vertical()
        .id_salt("grid")
        .auto_shrink([false, false])
        .show_viewport(ui, |ui, viewport| {
            ui.set_min_height(rows as f32 * cell.y);
            let origin = ui.min_rect().min;
            let first_row = (viewport.min.y / cell.y).floor().max(0.0) as usize;
            let last_row = ((viewport.max.y / cell.y).ceil() as usize + 1).min(rows);
            let mut visible = Vec::new();
            for row in first_row..last_row {
                for col in 0..per_row {
                    let pos = row * per_row + col;
                    let Some(&page) = order.get(pos) else { break };
                    visible.push(page);
                    let top_left =
                        origin + vec2(col as f32 * cell.x + 8.0, row as f32 * cell.y + 4.0);
                    let (w, h) = sizes[page];
                    let rotation = if tool == Tool::Rotate {
                        app.opts.rotations.get(page).copied().unwrap_or(0)
                    } else {
                        0
                    };
                    let (vw, vh) = if rotation % 180 == 0 { (w, h) } else { (h, w) };
                    let scale = (thumb_w / vw).min((thumb_w * 1.4) / vh);
                    let box_size = vec2(vw * scale, vh * scale);
                    let rect = Rect::from_min_size(
                        top_left + vec2((thumb_w - box_size.x) / 2.0, 0.0),
                        box_size,
                    );
                    let id_key = ui.scope_id().with(("page", page));
                    let response = if tool == Tool::Reorder {
                        ui.interact(rect, id_key, Sense::click_and_drag())
                    } else {
                        ui.interact(rect, id_key, Sense::click())
                    };
                    ui.painter().rect_filled(rect, 2.0, Color32::WHITE);
                    if let Some(view) = app.docs.get(id)
                        && let Some(tex) =
                            view.texture(&app.service, page, (w * scale * ppp) as u32)
                    {
                        let image = egui::Image::new((tex.id(), vec2(w * scale, h * scale)))
                            .rotate(
                                rotation as f32 * std::f32::consts::PI / 180.0,
                                Vec2::splat(0.5),
                            );
                        let img_rect =
                            Rect::from_center_size(rect.center(), vec2(w * scale, h * scale));
                        ui.put(img_rect, image);
                    }
                    let selected = app.opts.selection.contains(&page);
                    let marked = selected || blank.contains(&page) && app.opts.selection.is_empty();
                    let (stroke, overlay) = match tool {
                        Tool::DeletePages if marked => (
                            egui::Stroke::new(3.0, Color32::from_rgb(210, 40, 40)),
                            Some(("✕", Color32::from_rgb(210, 40, 40))),
                        ),
                        Tool::RemoveBlank if marked => (
                            egui::Stroke::new(3.0, Color32::from_rgb(210, 40, 40)),
                            Some(("✕", Color32::from_rgb(210, 40, 40))),
                        ),
                        _ if selected => (egui::Stroke::new(3.0, accent), Some(("✔", accent))),
                        _ if response.hovered() => {
                            (egui::Stroke::new(2.0, accent.linear_multiply(0.6)), None)
                        }
                        _ => (egui::Stroke::new(1.0, Color32::from_gray(150)), None),
                    };
                    ui.painter()
                        .rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Outside);
                    if let Some((mark, color)) = overlay {
                        ui.painter().circle_filled(
                            rect.right_top() + vec2(-12.0, 12.0),
                            10.0,
                            color,
                        );
                        ui.painter().text(
                            rect.right_top() + vec2(-12.0, 12.0),
                            egui::Align2::CENTER_CENTER,
                            mark,
                            egui::FontId::proportional(13.0),
                            Color32::WHITE,
                        );
                    }
                    let label = if rotation != 0 {
                        format!("{} ⟳{}°", page + 1, rotation)
                    } else {
                        format!("{}", page + 1)
                    };
                    ui.painter().text(
                        pos2(top_left.x + thumb_w / 2.0, rect.max.y + 14.0),
                        egui::Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(13.0),
                        ui.visuals().text_color(),
                    );
                    match tool {
                        Tool::Rotate => {
                            if response.clicked()
                                && let Some(r) = app.opts.rotations.get_mut(page)
                            {
                                *r = (*r + 90) % 360;
                            }
                            if response.secondary_clicked()
                                && let Some(r) = app.opts.rotations.get_mut(page)
                            {
                                *r = (*r + 270) % 360;
                            }
                        }
                        Tool::Reorder => {
                            if response.clicked() {
                                app.opts.selection = std::iter::once(page).collect();
                            }
                            if response.dragged() {
                                ui.painter().rect_stroke(
                                    rect,
                                    2.0,
                                    egui::Stroke::new(3.0, accent),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            if response.drag_stopped()
                                && let Some(p) = ui.ctx().pointer_interact_pos()
                            {
                                let local = p - origin;
                                let c = (local.x / cell.x).floor().clamp(0.0, per_row as f32 - 1.0)
                                    as usize;
                                let r = (local.y / cell.y).floor().max(0.0) as usize;
                                drop_target = Some((pos, (r * per_row + c).min(order.len() - 1)));
                            }
                        }
                        Tool::PageNumbers
                        | Tool::HeaderFooter
                        | Tool::Compress
                        | Tool::Flatten
                        | Tool::Repair
                        | Tool::Protect
                        | Tool::Unlock
                        | Tool::Metadata
                        | Tool::RemoveHidden
                        | Tool::RemoveComments
                        | Tool::Sanitize
                        | Tool::PdfToWord
                        | Tool::ExtractText
                        | Tool::ExtractImages
                        | Tool::VerifySignatures => {
                            if response.clicked() {
                                app.opts.preview_page = page;
                            }
                        }
                        _ => {
                            if response.clicked() {
                                if !app.opts.selection.remove(&page) {
                                    app.opts.selection.insert(page);
                                }
                                app.opts.preview_page = page;
                            }
                        }
                    }
                }
            }
            if let Some(view) = app.docs.get(id) {
                view.keep_only(&app.service, &visible, true);
            }
        });
    if let Some((from, to)) = drop_target
        && from != to
        && from < app.opts.order.len()
    {
        let page = app.opts.order.remove(from);
        app.opts.order.insert(to.min(app.opts.order.len()), page);
    }
    // Keyboard move for reorder.
    if tool == Tool::Reorder
        && let Some(&sel) = app.opts.selection.iter().next()
    {
        let (left, right) = ui.input(|i| {
            (
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
            )
        });
        if let Some(pos) = app.opts.order.iter().position(|p| *p == sel) {
            if left && pos > 0 {
                app.opts.order.swap(pos, pos - 1);
            }
            if right && pos + 1 < app.opts.order.len() {
                app.opts.order.swap(pos, pos + 1);
            }
        }
    }
}

// ---------------------------------------------------------------------- options

fn password_fields(
    ui: &mut egui::Ui,
    a: &mut Zeroizing<String>,
    b: Option<&mut Zeroizing<String>>,
) {
    ui.add(
        egui::TextEdit::singleline(&mut **a)
            .password(true)
            .hint_text(t("Password", "Parola"))
            .desired_width(f32::INFINITY),
    );
    if let Some(b) = b {
        ui.add(
            egui::TextEdit::singleline(&mut **b)
                .password(true)
                .hint_text(t("Repeat password", "Parolayı tekrarla"))
                .desired_width(f32::INFINITY),
        );
    }
}

fn range_field(ui: &mut egui::Ui, o: &mut Options) {
    ui.horizontal(|ui| {
        ui.label(t("Pages:", "Sayfalar:"));
        let mut expr = o.selection_expr();
        let r = ui.add(
            egui::TextEdit::singleline(&mut expr)
                .hint_text(t("all, or e.g. 1-3, 5", "tümü veya ör. 1-3, 5"))
                .desired_width(160.0),
        );
        if r.changed() {
            o.selection.clear();
            o.range = expr;
        }
    });
}

fn color_edit(ui: &mut egui::Ui, rgb: &mut [u8; 3]) {
    theme::swatch(ui, rgb);
}

fn options_ui(app: &mut App, ui: &mut egui::Ui, tool: Tool) {
    // Controls need a visible outline on the white panel.
    let edge = theme::palette(ui).muted;
    ui.visuals_mut().widgets.inactive.bg_stroke.color = edge;
    let o = &mut app.opts;
    match tool {
        Tool::Merge if app.inputs.is_empty() => {}
        Tool::Merge => {
            let pages: usize = app.inputs.iter().map(|f| f.pages).sum();
            let bytes: usize = app.inputs.iter().map(|f| f.bytes.len()).sum();
            ui.label(format!(
                "{} · {} · {}",
                crate::i18n::count(app.inputs.len(), "file", "files", "dosya"),
                crate::i18n::count(pages, "page", "pages", "sayfa"),
                format_bytes(bytes as u64)
            ));
        }
        Tool::Split => {
            ui.radio_value(
                &mut o.split_mode,
                SplitMode::Every,
                t("Every N pages", "Her N sayfada bir"),
            );
            if o.split_mode == SplitMode::Every {
                ui.add(
                    egui::DragValue::new(&mut o.split_n)
                        .range(1..=10000)
                        .prefix("N = "),
                );
            }
            ui.radio_value(
                &mut o.split_mode,
                SplitMode::At,
                t(
                    "Start a new file at pages",
                    "Şu sayfalarda yeni dosya başlat",
                ),
            );
            if o.split_mode == SplitMode::At {
                ui.add(
                    egui::TextEdit::singleline(&mut o.split_at)
                        .hint_text(t("e.g. 4, 9", "ör. 4, 9")),
                );
            }
            ui.radio_value(
                &mut o.split_mode,
                SplitMode::Size,
                t("Maximum file size", "En büyük dosya boyutu"),
            );
            if o.split_mode == SplitMode::Size {
                ui.add(
                    egui::DragValue::new(&mut o.split_mb)
                        .range(1.0..=2000.0)
                        .suffix(" MB")
                        .speed(0.5),
                );
            }
            if o.split_mode != SplitMode::At {
                range_field(ui, o);
            }
        }
        Tool::DeletePages | Tool::ExtractPages => range_field(ui, o),
        Tool::Rotate => {
            ui.label(t(
                "Turn the selected pages (or every page):",
                "Seçili sayfaları (veya tüm sayfaları) döndür:",
            ));
            ui.horizontal(|ui| {
                for (label, angle) in [("⟲ 90°", 270), ("⟳ 90°", 90), ("180°", 180)] {
                    if ui.button(label).clicked() {
                        let targets: Vec<usize> = if o.selection.is_empty() {
                            (0..o.rotations.len()).collect()
                        } else {
                            o.selection.iter().copied().collect()
                        };
                        for p in targets {
                            if let Some(r) = o.rotations.get_mut(p) {
                                *r = (*r + angle) % 360;
                            }
                        }
                    }
                }
                if ui.button(t("Reset", "Sıfırla")).clicked() {
                    o.rotations.iter_mut().for_each(|r| *r = 0);
                }
            });
        }
        Tool::Reorder => {
            ui.label(t(
                "The new order is shown in the page grid.",
                "Yeni sıra sayfa ızgarasında gösterilir.",
            ));
        }
        Tool::Crop => {
            ui.label(t(
                "Trim each edge by a percentage of the page:",
                "Her kenarı sayfanın yüzdesi kadar kırp:",
            ));
            for (label, v) in [
                (t("Top", "Üst"), &mut o.margins.top),
                (t("Right", "Sağ"), &mut o.margins.right),
                (t("Bottom", "Alt"), &mut o.margins.bottom),
                (t("Left", "Sol"), &mut o.margins.left),
            ] {
                ui.add(egui::Slider::new(v, 0.0..=45.0).suffix(" %").text(label));
            }
            range_field(ui, o);
        }
        Tool::Watermark => {
            ui.add(
                egui::TextEdit::singleline(&mut o.watermark.text)
                    .hint_text(t("Text, e.g. CONFIDENTIAL", "Metin, ör. GİZLİ"))
                    .desired_width(f32::INFINITY),
            );
            ui.add(egui::Slider::new(&mut o.watermark.size, 8.0..=200.0).text(t("Size", "Boyut")));
            ui.add(
                egui::Slider::new(&mut o.watermark.opacity, 0.05..=1.0)
                    .text(t("Opacity", "Opaklık")),
            );
            ui.add(
                egui::Slider::new(&mut o.watermark.rotation, -90.0..=90.0)
                    .suffix("°")
                    .text(t("Angle", "Açı")),
            );
            ui.horizontal(|ui| {
                ui.label(t("Colour", "Renk"));
                color_edit(ui, &mut o.watermark_color);
            });
            ui.add(
                egui::Slider::new(&mut o.watermark.x, 0.0..=1.0)
                    .text(t("Horizontal position", "Yatay konum")),
            );
            ui.add(
                egui::Slider::new(&mut o.watermark.y, 0.0..=1.0)
                    .text(t("Vertical position", "Dikey konum")),
            );
            range_field(ui, o);
        }
        Tool::PageNumbers => {
            ui.add(egui::TextEdit::singleline(&mut o.numbers.format).hint_text("{n} / {total}"));
            ui.small(t(
                "{n} = page number, {total} = page count",
                "{n} = sayfa numarası, {total} = sayfa sayısı",
            ));
            ui.label(t("Position", "Konum"));
            let positions = [
                (t("Top left", "Sol üst"), 0.06, 0.955),
                (t("Top centre", "Üst orta"), 0.5, 0.955),
                (t("Top right", "Sağ üst"), 0.94, 0.955),
                (t("Bottom left", "Sol alt"), 0.06, 0.035),
                (t("Bottom centre", "Alt orta"), 0.5, 0.035),
                (t("Bottom right", "Sağ alt"), 0.94, 0.035),
            ];
            egui::Grid::new("pos").show(ui, |ui| {
                for (i, (label, x, y)) in positions.iter().enumerate() {
                    if ui
                        .selectable_label(
                            o.number_position == i || (o.number_position == 1 && i == 4 && false),
                            *label,
                        )
                        .clicked()
                    {
                        o.number_position = i;
                        o.numbers.x = *x;
                        o.numbers.y = *y;
                    }
                    if i == 2 {
                        ui.end_row();
                    }
                }
            });
            ui.add(egui::Slider::new(&mut o.numbers.size, 6.0..=36.0).text(t("Size", "Boyut")));
            ui.horizontal(|ui| {
                ui.label(t("From page", "Başlangıç sayfası"));
                ui.add(egui::DragValue::new(&mut o.numbers.first_page).range(1..=100000));
                ui.label(t("to", "bitiş"));
                ui.add(egui::DragValue::new(&mut o.numbers.last_page).range(0..=100000));
            });
            ui.small(t("End 0 = last page", "Bitiş 0 = son sayfa"));
            ui.horizontal(|ui| {
                ui.label(t("First number", "İlk numara"));
                ui.add(egui::DragValue::new(&mut o.numbers.start_at).range(1..=100000));
            });
        }
        Tool::HeaderFooter => {
            ui.label(t("Header", "Üst bilgi"));
            ui.add(egui::TextEdit::singleline(&mut o.header.header).desired_width(f32::INFINITY));
            ui.label(t("Footer", "Alt bilgi"));
            ui.add(egui::TextEdit::singleline(&mut o.header.footer).desired_width(f32::INFINITY));
            ui.small(t(
                "{n} = page number, {total} = page count",
                "{n} = sayfa numarası, {total} = sayfa sayısı",
            ));
            {
                let c = theme::tool_color(tool, ui.visuals().dark_mode);
                theme::check(
                    ui,
                    &mut o.header.include_page_numbers,
                    t(
                        "Page numbers in an empty footer",
                        "Boş alt bilgide sayfa numarası",
                    ),
                    None,
                    c,
                )
            };
            ui.add(egui::Slider::new(&mut o.header.size, 8.0..=48.0).text(t("Size", "Boyut")));
        }
        Tool::ImageToPdf | Tool::MakePdf => {
            ui.label(t("Page size", "Sayfa boyutu"));
            ui.horizontal(|ui| {
                ui.radio_value(&mut o.image_opts.page, PageSize::A4, "A4");
                ui.radio_value(&mut o.image_opts.page, PageSize::Letter, "Letter");
                ui.radio_value(
                    &mut o.image_opts.page,
                    PageSize::Fit,
                    t("Image size", "Görsel boyutu"),
                );
            });
            if o.image_opts.page != PageSize::Fit {
                ui.horizontal(|ui| {
                    ui.radio_value(
                        &mut o.image_opts.orientation,
                        Orientation::Auto,
                        t("Auto", "Otomatik"),
                    );
                    ui.radio_value(
                        &mut o.image_opts.orientation,
                        Orientation::Portrait,
                        t("Portrait", "Dikey"),
                    );
                    ui.radio_value(
                        &mut o.image_opts.orientation,
                        Orientation::Landscape,
                        t("Landscape", "Yatay"),
                    );
                });
            }
            ui.add(
                egui::Slider::new(&mut o.image_opts.margin, 0.0..=72.0)
                    .suffix(" pt")
                    .text(t("Margin", "Kenar boşluğu")),
            );
            if tool == Tool::MakePdf {
                ui.label(t("Clean-up", "İyileştirme"));
                ui.radio_value(
                    &mut o.image_opts.enhance,
                    Enhance::Document,
                    t(
                        "Document (black & white, high contrast)",
                        "Belge (siyah-beyaz, yüksek kontrast)",
                    ),
                );
                ui.radio_value(
                    &mut o.image_opts.enhance,
                    Enhance::Gray,
                    t("Grayscale", "Gri tonlama"),
                );
                ui.radio_value(
                    &mut o.image_opts.enhance,
                    Enhance::None,
                    t("Original colours", "Orijinal renkler"),
                );
            }
        }
        Tool::PdfToImage => {
            ui.horizontal(|ui| {
                ui.radio_value(&mut o.image_format, ImageFormat::Png, "PNG");
                ui.radio_value(&mut o.image_format, ImageFormat::Jpeg, "JPG");
            });
            ui.add(
                egui::Slider::new(&mut o.dpi, 36.0..=600.0)
                    .suffix(" DPI")
                    .text(t("Resolution", "Çözünürlük")),
            );
            if o.image_format == ImageFormat::Jpeg {
                ui.add(
                    egui::Slider::new(&mut o.jpeg_quality, 30..=100).text(t("Quality", "Kalite")),
                );
            }
            range_field(ui, o);
        }
        Tool::PdfToWord => {
            ui.label(t("Exports the text (one paragraph per line, page breaks kept). Layout, images and fonts are not copied.", "Metni dışa aktarır (her satır bir paragraf, sayfa sonları korunur). Yerleşim, görseller ve yazı tipleri kopyalanmaz."));
        }
        Tool::WordToPdf => {
            ui.label(t("Keeps text, line breaks, tabs, tables (cell text and grid), page breaks, bold, sizes, colours and alignment. Not kept: fonts (Noto Sans is used), italics, images, headers/footers.", "Metin, satır sonları, sekmeler, tablolar (hücre metni ve çizgiler), sayfa sonları, kalın, boyut, renk ve hizalama korunur. Korunmayanlar: yazı tipleri (Noto Sans kullanılır), italik, görseller, üst/alt bilgiler."));
        }
        Tool::ExcelToPdf => {
            ui.label(t("Every visible sheet starts on a new page; wide sheets are turned or made smaller. Values, number and date formats, column widths, merged cells, colours and borders are kept. Not kept: fonts (Noto Sans is used), charts, pictures, conditional formatting and table styles. Formulas show their last saved result.", "Görünen her sayfa yeni bir PDF sayfasında başlar; geniş sayfalar yan çevrilir veya küçültülür. Değerler, sayı ve tarih biçimleri, sütun genişlikleri, birleşik hücreler, renkler ve kenarlıklar korunur. Korunmayanlar: yazı tipleri (Noto Sans kullanılır), grafikler, resimler, koşullu biçimlendirme ve tablo stilleri. Formüller son kaydedilen sonucu gösterir."));
        }
        Tool::PptToPdf => {
            ui.label(t("Each slide becomes a page with the slide's own shape. Text, shapes, pictures and tables are drawn; theme fonts, gradients, charts, SmartArt and animations are not.", "Her slayt kendi oranında bir sayfa olur. Metin, şekiller, resimler ve tablolar çizilir; tema yazı tipleri, geçişli dolgular, grafikler, SmartArt ve animasyonlar çizilmez."));
        }
        Tool::ExtractText => {
            ui.radio_value(
                &mut o.ocr,
                false,
                t("Normal PDF (text layer)", "Normal PDF (metin katmanı)"),
            );
            ui.radio_value(
                &mut o.ocr,
                true,
                t(
                    "Scanned pages (OCR, Turkish + English)",
                    "Taranmış sayfalar (OCR, Türkçe + İngilizce)",
                ),
            );
            if o.ocr {
                ui.add(
                    egui::DragValue::new(&mut o.ocr_pages)
                        .range(1..=2000)
                        .prefix(t("Pages to read: ", "Okunacak sayfa: ")),
                );
                if !sayfix_core::ocr::available() {
                    ui.colored_label(
                        Color32::RED,
                        t("This build has no OCR.", "Bu derlemede OCR yok."),
                    );
                }
            }
        }
        Tool::ExtractImages => {
            ui.label(t(
                "Every distinct picture is saved as PNG.",
                "Her farklı resim PNG olarak kaydedilir.",
            ));
        }
        Tool::Compress => {
            ui.radio_value(
                &mut o.level,
                Level::Light,
                t("Light: for printing", "Hafif: baskı için"),
            );
            ui.radio_value(
                &mut o.level,
                Level::Balanced,
                t(
                    "Balanced: for everyday use",
                    "Dengeli: günlük kullanım için",
                ),
            );
            ui.radio_value(
                &mut o.level,
                Level::Strong,
                t("Strong: smallest file", "Güçlü: en küçük dosya"),
            );
            {
                let c = theme::tool_color(tool, ui.visuals().dark_mode);
                theme::check(
                    ui,
                    &mut o.rasterize,
                    t(
                        "Turn pages into pictures (text stops being selectable)",
                        "Sayfaları resme çevir (metin seçilemez olur)",
                    ),
                    None,
                    c,
                )
            };
            ui.small(t(
                "If the result is not smaller, the original is kept.",
                "Sonuç daha küçük değilse orijinal korunur.",
            ));
        }
        Tool::Flatten => {
            ui.label(t("Form fields become part of the page and can no longer be edited. Other annotations are kept.", "Form alanları sayfanın parçası olur ve artık düzenlenemez. Diğer açıklamalar korunur."));
        }
        Tool::Repair => {
            ui.label(t("Re-saves the PDF through a tolerant reader. Damaged content that cannot be read is not recovered.", "PDF'yi hoşgörülü bir okuyucuyla yeniden kaydeder. Okunamayan hasarlı içerik kurtarılamaz."));
        }
        Tool::Compare => {
            ui.label(t(
                "Add exactly two PDFs (A and B). Their text is compared page by page.",
                "Tam olarak iki PDF ekle (A ve B). Metinleri sayfa sayfa karşılaştırılır.",
            ));
        }
        Tool::RemoveBlank => {
            ui.add(
                egui::Slider::new(&mut o.blank_threshold, 0.0001..=0.03)
                    .logarithmic(true)
                    .text(t("Ink threshold", "Mürekkep eşiği")),
            );
            if ui
                .button(t("Find blank pages", "Boş sayfaları bul"))
                .clicked()
                && let Some(f) = app.inputs.first().cloned()
            {
                let threshold = o.blank_threshold;
                match sayfix_core::blank::find(
                    f.bytes.as_ref().clone(),
                    f.pw().as_deref(),
                    threshold,
                    &Job::new(),
                ) {
                    Ok(found) => {
                        app.notice = Some(format!(
                            "{}: {}",
                            t("Blank pages found", "Bulunan boş sayfa"),
                            found.len()
                        ));
                        app.opts.selection = found.iter().copied().collect();
                        app.opts.blank_found = Some(found);
                    }
                    Err(e) => app.error = Some(error_text(&e)),
                }
            }
            if let Some(found) = &app.opts.blank_found {
                ui.label(format!(
                    "{}: {}",
                    t("Marked", "İşaretli"),
                    found
                        .iter()
                        .map(|p| (p + 1).to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
        }
        Tool::Batch => {
            let ops = [
                (BatchOp::Compress, t("Compress", "Sıkıştır")),
                (BatchOp::Split, t("Split", "Böl")),
                (BatchOp::ToImages, t("Convert to images", "Görsele çevir")),
                (BatchOp::ToWord, t("Convert to Word", "Word'e çevir")),
                (BatchOp::Rotate, t("Rotate 90°", "90° döndür")),
                (BatchOp::Protect, t("Add password", "Parola koy")),
                (BatchOp::Unlock, t("Remove password", "Parola kaldır")),
                (BatchOp::Metadata, t("Remove metadata", "Meta veriyi sil")),
                (BatchOp::Flatten, t("Flatten", "Düzleştir")),
                (BatchOp::Text, t("Extract text", "Metin çıkar")),
                (BatchOp::Watermark, t("Watermark", "Filigran")),
                (BatchOp::Numbers, t("Page numbers", "Sayfa numarası")),
                (BatchOp::Repair, t("Repair", "Onar")),
            ];
            let current = ops
                .iter()
                .find(|(op, _)| *op == o.batch_op)
                .map(|(_, l)| *l)
                .unwrap_or("");
            egui::ComboBox::from_id_salt("batch-op")
                .selected_text(current)
                .width(240.0)
                .show_ui(ui, |ui| {
                    for (op, label) in ops {
                        ui.selectable_value(&mut o.batch_op, op, label);
                    }
                });
            match o.batch_op {
                BatchOp::Compress => {
                    ui.radio_value(&mut o.level, Level::Light, t("Light", "Hafif"));
                    ui.radio_value(
                        &mut o.level,
                        Level::Balanced,
                        t(
                            "Balanced: for everyday use",
                            "Dengeli: günlük kullanım için",
                        ),
                    );
                    ui.radio_value(&mut o.level, Level::Strong, t("Strong", "Güçlü"));
                }
                BatchOp::Split => {
                    ui.add(
                        egui::DragValue::new(&mut o.split_n)
                            .range(1..=10000)
                            .prefix(t("Pages per file: ", "Dosya başına sayfa: ")),
                    );
                }
                BatchOp::ToImages => {
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut o.image_format, ImageFormat::Jpeg, "JPG");
                        ui.radio_value(&mut o.image_format, ImageFormat::Png, "PNG");
                    });
                    ui.add(egui::Slider::new(&mut o.dpi, 36.0..=300.0).suffix(" DPI"));
                }
                BatchOp::Protect => password_fields(ui, &mut o.password, Some(&mut o.password2)),
                BatchOp::Unlock => password_fields(ui, &mut o.password, None),
                BatchOp::Watermark => {
                    ui.add(
                        egui::TextEdit::singleline(&mut o.batch_text)
                            .hint_text(t("Watermark text", "Filigran metni")),
                    );
                }
                BatchOp::Numbers => {
                    if o.batch_text.is_empty() {
                        o.batch_text = "{n} / {total}".into();
                    }
                    ui.add(egui::TextEdit::singleline(&mut o.batch_text));
                }
                _ => {}
            }
            ui.small(t("Results come in one ZIP. Files that fail are listed in errors.txt.", "Sonuçlar tek bir ZIP dosyasında gelir. Başarısız dosyalar errors.txt içinde listelenir."));
        }
        Tool::VerifySignatures => {
            ui.label(t("Checks each digital signature: whether the signed bytes are unchanged, the signer's certificate dates, and trust against the certificates in Settings. Revocation is not checked (offline).", "Her dijital imzayı kontrol eder: imzalı baytların değişmediğini, imzalayan sertifikanın tarihlerini ve Ayarlar'daki sertifikalara göre güveni. İptal durumu kontrol edilmez (çevrimdışı)."));
        }
        Tool::Protect => {
            ui.label(t("Anyone who opens the file will need this password. Keep it safe: it cannot be recovered.", "Dosyayı açan herkesin bu parolaya ihtiyacı olacak. Güvende tut: kurtarılamaz."));
            password_fields(ui, &mut o.password, Some(&mut o.password2));
            ui.small(t(
                "AES-256 encryption, at least 4 characters.",
                "AES-256 şifreleme, en az 4 karakter.",
            ));
        }
        Tool::Unlock => {
            ui.label(t(
                "Enter the password you already know. Sayfix does not guess passwords.",
                "Bildiğin parolayı gir. Sayfix parola tahmin etmez.",
            ));
            password_fields(ui, &mut o.password, None);
        }
        Tool::Metadata => {
            egui::Grid::new("meta").num_columns(2).show(ui, |ui| {
                for (label, v) in [
                    (t("Title", "Başlık"), &mut o.meta.title),
                    (t("Author", "Yazar"), &mut o.meta.author),
                    (t("Subject", "Konu"), &mut o.meta.subject),
                    (t("Keywords", "Anahtar kelimeler"), &mut o.meta.keywords),
                    (t("Creator", "Oluşturan"), &mut o.meta.creator),
                    (t("Producer", "Üreten"), &mut o.meta.producer),
                ] {
                    ui.label(label);
                    ui.add(egui::TextEdit::singleline(v).desired_width(200.0));
                    ui.end_row();
                }
            });
            ui.small(format!(
                "{}: {} · {}: {} · PDF {}",
                t("Created", "Oluşturma"),
                o.meta.created,
                t("Modified", "Değiştirme"),
                o.meta.modified,
                o.meta.pdf_version
            ));
            if ui
                .button(t("Clear all fields", "Tüm alanları temizle"))
                .clicked()
            {
                for v in [
                    &mut o.meta.title,
                    &mut o.meta.author,
                    &mut o.meta.subject,
                    &mut o.meta.keywords,
                    &mut o.meta.creator,
                    &mut o.meta.producer,
                ] {
                    v.clear();
                }
            }
        }
        Tool::RemoveHidden => {
            ui.label(t("Removes the document information (title, author, dates, app names), XMP metadata, viewer preferences and actions that run on open.", "Belge bilgisini (başlık, yazar, tarihler, uygulama adları), XMP meta verisini, görüntüleme tercihlerini ve açılışta çalışan eylemleri siler."));
            let m = &o.meta;
            for (label, v) in [
                (t("Title", "Başlık"), &m.title),
                (t("Author", "Yazar"), &m.author),
                (t("Creator", "Oluşturan"), &m.creator),
                (t("Producer", "Üreten"), &m.producer),
                (t("Created", "Oluşturma"), &m.created),
            ] {
                if !v.is_empty() {
                    ui.small(format!("{label}: {v}"));
                }
            }
            if m.has_xmp {
                ui.small(t("XMP metadata present", "XMP meta verisi var"));
            }
        }
        Tool::RemoveComments => {
            ui.label(t("Removes comments, notes, highlights, stamps and drawings. Form fields stay.", "Yorumları, notları, vurguları, damgaları ve çizimleri kaldırır. Form alanları kalır."));
        }
        Tool::Sanitize => {
            ui.label(t("Removes comments, hidden information, document JavaScript, embedded files and field actions.", "Yorumları, gizli bilgileri, belge JavaScript'ini, gömülü dosyaları ve alan eylemlerini kaldırır."));
        }
        _ => {}
    }
}

// ---------------------------------------------------------------------- run

fn run_area(app: &mut App, ui: &mut egui::Ui, tool: Tool, shortcut: bool) {
    let p = theme::palette(ui);
    let color = theme::tool_color(tool, p.dark);
    let full = ui.available_width();
    if let Some(task) = &app.task {
        let frac = task.job.fraction();
        ui.label(theme::h(t("Working", "İşleniyor"), 22.0));
        ui.label(t(
            "This runs on your computer. You can keep using the window.",
            "İşlem bilgisayarında yapılıyor. Pencereyi kullanmaya devam edebilirsin.",
        ));
        ui.add_space(6.0);
        theme::progress(ui, frac, color);
        ui.label(theme::b(format!("%{:.0}", frac * 100.0)));
        ui.add_space(10.0);
        if theme::ghost(ui, t("Cancel", "İptal et"), full, 46.0).clicked() {
            task.job.cancel();
        }
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new(t(
                    "If you cancel, nothing is saved.",
                    "İptal edersen hiçbir dosya kaydedilmez.",
                ))
                .size(13.0)
                .color(p.muted),
            )
        });
        return;
    }
    if app.output.is_some() {
        ui.add_space(4.0);
        if theme::ghost(
            ui,
            t(
                "Change options and run again",
                "Seçenekleri değiştirip yeniden çalıştır",
            ),
            full,
            40.0,
        )
        .clicked()
        {
            app.output = None;
        }
        return;
    }
    let ready =
        !app.inputs.is_empty() || matches!(tool, Tool::Invoice | Tool::Receipt | Tool::Quote);
    let width = ui.available_width();
    let r = if ready {
        theme::primary(ui, action_label(tool), color, width, 52.0)
    } else {
        let (rect, r) = ui.allocate_exact_size(egui::vec2(width, 52.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 26.0, p.well);
        theme::dashed_rect(ui.painter(), rect.shrink(1.0), 25.0, p.muted, 2.0);
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            action_label(tool),
            egui::FontId::new(16.5, theme::bold()),
            p.muted,
        );
        r
    };
    if (r.clicked() || shortcut) && ready {
        start(app, ui.ctx(), tool);
    }
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(if ready {
                "Ctrl+Enter"
            } else {
                t("Add a file first.", "Önce dosya ekle.")
            })
            .size(13.0)
            .color(p.muted),
        );
    });
    let previewable = matches!(
        tool,
        Tool::Watermark | Tool::PageNumbers | Tool::HeaderFooter | Tool::Crop | Tool::Rotate
    );
    if previewable
        && app.inputs.first().is_some_and(|f| f.is_pdf)
        && theme::ghost(
            ui,
            t(
                "Preview the first selected page",
                "Seçili ilk sayfayı önizle",
            ),
            width,
            40.0,
        )
        .clicked()
    {
        start_preview(app, ui.ctx(), tool);
    }
    if app.opts.preview_task.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(t("Preparing preview…", "Önizleme hazırlanıyor…"));
        });
    }
}

pub fn output_area(app: &mut App, ui: &mut egui::Ui) {
    let Some(out) = &app.output else { return };
    if out.files.is_empty() {
        return;
    }
    let p = theme::palette(ui);
    let files = out.files.clone();
    let tool = out.tool;
    let tool_kind = crate::tools::by_id(tool)
        .map(|i| i.tool)
        .unwrap_or(Tool::View);
    let color = theme::tool_color(tool_kind, p.dark);
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(36.0, 36.0), egui::Sense::hover());
        ui.painter().circle(
            rect.center(),
            17.0,
            theme::cat(Category::Optimize, p.dark),
            egui::Stroke::new(2.0, theme::INK),
        );
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "✓",
            egui::FontId::new(19.0, theme::bold()),
            theme::INK,
        );
        ui.label(theme::h(
            if files.len() == 1 {
                t("Your file is ready", "Dosyan hazır")
            } else {
                t("Your files are ready", "Dosyaların hazır")
            },
            26.0,
        ));
    });
    if let Some(m) = &out.message {
        ui.label(m.as_str());
    }
    for (name, bytes) in files.iter().take(6) {
        egui::Frame::new()
            .stroke(egui::Stroke::new(
                2.0,
                if p.dark { p.text } else { theme::INK },
            ))
            .corner_radius(14)
            .inner_margin(12)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    theme::mini_page(ui, 34.0, 44.0, Some(color));
                    ui.vertical(|ui| {
                        ui.label(theme::b(name));
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                format_bytes(bytes.len() as u64),
                                t("not saved yet", "henüz kaydedilmedi")
                            ))
                            .size(13.0)
                            .color(p.muted),
                        );
                    });
                });
            });
    }
    if files.len() > 6 {
        ui.label(format!(
            "+{} {}",
            files.len() - 6,
            t("more files", "dosya daha")
        ));
    }
    let width = ui.available_width();
    let mut save_one: Option<(String, Vec<u8>)> = None;
    let mut save_zip = false;
    let mut save_folder = false;
    let mut open_viewer = None;
    ui.add_space(6.0);
    if files.len() == 1 {
        if theme::primary(ui, t("Save", "Kaydet"), color, width, 52.0)
            .on_hover_text("Ctrl+S")
            .clicked()
            || ui.input(|i| i.modifiers.command && i.key_pressed(Key::S))
        {
            save_one = Some(files[0].clone());
        }
        if files[0].0.ends_with(".pdf")
            && theme::ghost(ui, t("Open in viewer", "Görüntüleyicide aç"), width, 44.0).clicked()
        {
            open_viewer = Some(files[0].clone());
        }
    } else {
        if theme::primary(
            ui,
            t("Save as ZIP", "ZIP olarak kaydet"),
            color,
            width,
            52.0,
        )
        .clicked()
        {
            save_zip = true;
        }
        if theme::ghost(
            ui,
            t("Save each to a folder", "Her birini klasöre kaydet"),
            width,
            44.0,
        )
        .clicked()
        {
            save_folder = true;
        }
    }
    if files.len() == 1 && files[0].0.ends_with(".pdf") {
        ui.add_space(10.0);
        ui.label(theme::b(t("What next?", "Sırada ne var?")));
        let mut go = None;
        for next in [Tool::Sign, Tool::Compress, Tool::Protect] {
            if next == tool_kind {
                continue;
            }
            let info = crate::tools::info(next);
            if theme::tool_row(
                ui,
                &mut app.icons,
                info.id,
                if is_tr() { info.tr } else { info.en },
                width,
                40.0,
            )
            .clicked()
            {
                go = Some(next);
            }
        }
        if let Some(next) = go {
            let (name, bytes) = files[0].clone();
            app.clear_inputs();
            app.add_input(InputFile {
                path: std::path::PathBuf::from(&name),
                name,
                bytes: std::sync::Arc::new(bytes),
                password: None,
                pages: 0,
                is_pdf: true,
                doc: None,
            });
            if let Some(first) = app.inputs.first_mut()
                && let Ok(d) = sayfix_core::render::open(first.bytes.as_ref().clone(), None)
            {
                first.pages = sayfix_core::render::page_count(&d);
            }
            app.go(crate::app::Screen::Tool(next));
            return;
        }
    }
    if let Some((name, bytes)) = save_one {
        app.save_bytes(&name, bytes, tool);
    }
    if save_zip {
        match sayfix_core::output::zip_entries(&files) {
            Ok(zip) => {
                let base = app
                    .inputs
                    .first()
                    .map(|f| stem(&f.name))
                    .unwrap_or_else(|| "sayfix".into());
                app.save_bytes(&format!("{base}-{tool}.zip"), zip, tool);
            }
            Err(e) => app.error = Some(error_text(&e)),
        }
    }
    if save_folder && let Some(dir) = rfd::FileDialog::new().pick_folder() {
        let mut saved = 0;
        for (name, bytes) in &files {
            let mut path = dir.join(name);
            let mut n = 2;
            while path.exists() {
                path = dir.join(format!(
                    "{} ({n}).{}",
                    stem(name),
                    name.rsplit('.').next().unwrap_or("pdf")
                ));
                n += 1;
            }
            let protected: Vec<std::path::PathBuf> =
                app.inputs.iter().map(|f| f.path.clone()).collect();
            match sayfix_core::output::write_atomic(&path, bytes, false, &protected) {
                Ok(()) => {
                    saved += 1;
                    app.settings.add_history(&path, tool, bytes.len() as u64);
                }
                Err(e) => app.error = Some(error_text(&e)),
            }
        }
        app.settings.save();
        app.notice = Some(format!(
            "{} {} → {}",
            saved,
            t("files saved", "dosya kaydedildi"),
            dir.display()
        ));
    }
    if let Some((name, bytes)) = open_viewer {
        let file = InputFile {
            path: std::path::PathBuf::from(&name),
            name,
            bytes: std::sync::Arc::new(bytes),
            password: None,
            pages: 0,
            is_pdf: true,
            doc: None,
        };
        app.open_in_viewer(file);
    }
}

pub fn poll_preview(app: &mut App, ctx: &egui::Context) {
    if let Some(task) = &app.opts.preview_task
        && let Some(result) = task.poll()
    {
        app.opts.preview_task = None;
        match result {
            Ok(img) => {
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                );
                app.opts.preview =
                    Some(ctx.load_texture("preview", color, egui::TextureOptions::LINEAR));
            }
            Err(e) => app.error = Some(error_text(&e)),
        }
    }
}

/// Applies the page-changing tool to a one-page copy and renders it.
pub fn start_preview(app: &mut App, ctx: &egui::Context, tool: Tool) {
    let Some(file) = app.inputs.first().cloned() else {
        return;
    };
    let page = app
        .opts
        .selection
        .iter()
        .next()
        .copied()
        .unwrap_or(app.opts.preview_page);
    let pw = file.pw();
    let wm = watermark_opts(&app.opts);
    let numbers = app.opts.numbers.clone();
    let header = header_opts(&app.opts);
    let margins = app.opts.margins;
    let rotation = app.opts.rotations.get(page).copied().unwrap_or(0);
    let total = file.pages;
    app.opts.preview_task = Some(Task::spawn("preview", ctx, move |job| {
        let doc = pdf::open(&file.bytes, pw.as_deref())?;
        let mut one = pages::subset(&doc, &[page])?;
        match tool {
            Tool::Watermark => stamp::watermark(
                &mut one,
                &stamp::WatermarkOptions {
                    pages: String::new(),
                    ..wm
                },
                job,
            )?,
            Tool::PageNumbers => {
                // Number as in the full document.
                let shown = page + 1;
                if shown >= numbers.first_page.max(1)
                    && (numbers.last_page == 0 || shown <= numbers.last_page)
                {
                    let n = numbers.start_at.max(1) + shown - numbers.first_page.max(1);
                    let last = if numbers.last_page == 0 {
                        total
                    } else {
                        numbers.last_page.min(total)
                    };
                    let shown_total = numbers.start_at.max(1) + last - numbers.first_page.max(1);
                    let text = stamp::interpolate(
                        if numbers.format.trim().is_empty() {
                            "{n}"
                        } else {
                            &numbers.format
                        },
                        n,
                        shown_total,
                    );
                    stamp::page_numbers(
                        &mut one,
                        &stamp::PageNumberOptions {
                            format: text,
                            first_page: 1,
                            last_page: 1,
                            start_at: 1,
                            ..numbers
                        },
                        job,
                    )?;
                }
            }
            Tool::HeaderFooter => {
                let fix = |s: &str| {
                    s.replace("{n}", &(page + 1).to_string())
                        .replace("{total}", &total.to_string())
                };
                let opts = stamp::HeaderFooterOptions {
                    header: fix(&header.header),
                    footer: fix(&header.footer),
                    page_number_template: fix(&header.page_number_template),
                    ..header
                };
                stamp::header_footer(&mut one, &opts, job)?;
            }
            Tool::Crop => pages::crop(&mut one, margins, "")?,
            Tool::Rotate => pages::rotate(&mut one, &[(0, rotation)])?,
            _ => {}
        }
        let bytes = pdf::save(&mut one)?;
        let r = sayfix_core::render::open(bytes, None)?;
        sayfix_core::render::render(&r, 0, 900)
    }));
}

fn watermark_opts(o: &Options) -> stamp::WatermarkOptions {
    let c = o.watermark_color;
    stamp::WatermarkOptions {
        color: Rgb(
            c[0] as f32 / 255.0,
            c[1] as f32 / 255.0,
            c[2] as f32 / 255.0,
        ),
        pages: o.selection_expr(),
        ..o.watermark.clone()
    }
}

fn header_opts(o: &Options) -> stamp::HeaderFooterOptions {
    stamp::HeaderFooterOptions {
        page_number_template: t("Page {n} of {total}", "Sayfa {n} / {total}").into(),
        ..o.header.clone()
    }
}

fn pdf_output(name: String, bytes: Vec<u8>, tool: &'static str, message: Option<String>) -> Output {
    Output {
        files: vec![(name, bytes)],
        message,
        report: None,
        tool,
    }
}

/// Starts the tool in the background.
pub fn start(app: &mut App, ctx: &egui::Context, tool: Tool) {
    app.output = None;
    app.error = None;
    app.notice = None;
    app.opts.preview = None;
    let info = crate::tools::info(tool);
    let id = info.id;
    let needs_input = !matches!(tool, Tool::Invoice | Tool::Receipt | Tool::Quote);
    if needs_input && app.inputs.is_empty() {
        app.error = Some(t("Add a file first.", "Önce bir dosya ekle.").into());
        return;
    }
    if needs_input {
        let mismatched = app.inputs.iter().any(|f| f.is_pdf != wants_pdf(tool));
        if mismatched {
            app.error = Some(
                t(
                    "One of the files is not the right type for this tool.",
                    "Dosyalardan biri bu araç için uygun türde değil.",
                )
                .into(),
            );
            return;
        }
    }
    let o = &app.opts;
    let job_fn: JobFn = match tool {
        Tool::Merge => {
            if app.inputs.len() < 2 {
                app.error = Some(t("Add at least two PDFs.", "En az iki PDF ekle.").into());
                return;
            }
            let files = app.inputs.clone();
            let name = format!("{}-merged.pdf", stem(&files[0].name));
            Box::new(move |job| {
                let mut docs = Vec::new();
                for f in &files {
                    docs.push(pdf::open(&f.bytes, f.pw().as_deref())?);
                }
                let mut merged = pages::merge(docs, job)?;
                Ok(pdf_output(name, pdf::save(&mut merged)?, id, None))
            })
        }
        Tool::Compare => {
            if app.inputs.len() != 2 {
                app.error = Some(t("Add exactly two PDFs.", "Tam olarak iki PDF ekle.").into());
                return;
            }
            let (a, b) = (app.inputs[0].clone(), app.inputs[1].clone());
            let tr = is_tr();
            Box::new(move |job| {
                let r = sayfix_core::compare::compare(
                    (&a.name, a.bytes.as_ref().clone(), a.pw().as_deref()),
                    (&b.name, b.bytes.as_ref().clone(), b.pw().as_deref()),
                    job,
                )?;
                let text = sayfix_core::compare::report_text(&r, tr);
                let summary = format!(
                    "{}: {} / {}",
                    if tr {
                        "Aynı sayfalar"
                    } else {
                        "Identical pages"
                    },
                    r.identical_pages,
                    r.compared
                );
                Ok(Output {
                    files: vec![(
                        format!("{}-vs-{}.txt", stem(&a.name), stem(&b.name)),
                        text.clone().into_bytes(),
                    )],
                    message: Some(summary),
                    report: Some(text),
                    tool: id,
                })
            })
        }
        Tool::Batch => {
            let files: Vec<(String, Vec<u8>)> = app
                .inputs
                .iter()
                .map(|f| (f.name.clone(), f.bytes.as_ref().clone()))
                .collect();
            let passwords_needed = matches!(o.batch_op, BatchOp::Protect | BatchOp::Unlock);
            if o.batch_op == BatchOp::Protect && o.password.as_str() != o.password2.as_str() {
                app.error = Some(t("The passwords do not match.", "Parolalar eşleşmiyor.").into());
                return;
            }
            let op = match o.batch_op {
                BatchOp::Compress => sayfix_core::batch::Operation::Compress(o.level),
                BatchOp::Split => sayfix_core::batch::Operation::Split {
                    pages_per_file: o.split_n,
                },
                BatchOp::ToImages => sayfix_core::batch::Operation::ToImages {
                    format: o.image_format,
                    dpi: o.dpi,
                },
                BatchOp::ToWord => sayfix_core::batch::Operation::ToWord,
                BatchOp::Rotate => sayfix_core::batch::Operation::Rotate(90),
                BatchOp::Protect => sayfix_core::batch::Operation::Protect,
                BatchOp::Unlock => sayfix_core::batch::Operation::Unlock,
                BatchOp::Metadata => sayfix_core::batch::Operation::RemoveMetadata,
                BatchOp::Flatten => sayfix_core::batch::Operation::Flatten,
                BatchOp::Text => sayfix_core::batch::Operation::ExtractText,
                BatchOp::Watermark => {
                    sayfix_core::batch::Operation::Watermark(o.batch_text.clone())
                }
                BatchOp::Numbers => {
                    sayfix_core::batch::Operation::PageNumbers(o.batch_text.clone())
                }
                BatchOp::Repair => sayfix_core::batch::Operation::Repair,
            };
            let password = passwords_needed.then(|| o.password.clone());
            Box::new(move |job| {
                let out = sayfix_core::batch::run(
                    &files,
                    &op,
                    password.as_ref().map(|p| p.as_str()),
                    job,
                    &|e| error_text(e),
                )?;
                let msg = format!(
                    "{}: {} · {}: {}",
                    t("Succeeded", "Başarılı"),
                    out.succeeded,
                    t("Failed", "Başarısız"),
                    out.failures.len()
                );
                Ok(Output {
                    files: vec![(format!("sayfix-batch-{}.zip", op.suffix()), out.zip)],
                    message: Some(msg),
                    report: None,
                    tool: id,
                })
            })
        }
        Tool::ImageToPdf | Tool::MakePdf => {
            let images: Vec<(String, Vec<u8>)> = app
                .inputs
                .iter()
                .map(|f| (f.name.clone(), f.bytes.as_ref().clone()))
                .collect();
            let opts = o.image_opts;
            let opts = if tool == Tool::ImageToPdf {
                ImagePdfOptions {
                    enhance: Enhance::None,
                    ..opts
                }
            } else {
                opts
            };
            let name = format!("{}.pdf", stem(&images[0].0));
            Box::new(move |job| {
                Ok(pdf_output(
                    name,
                    sayfix_core::convert::images_to_pdf(&images, &opts, job)?,
                    id,
                    None,
                ))
            })
        }
        Tool::WordToPdf => {
            let Ok(f) = single_input(app) else { return };
            Box::new(move |job| {
                Ok(pdf_output(
                    format!("{}.pdf", stem(&f.name)),
                    sayfix_core::office::docx::to_pdf(f.bytes.as_ref().clone(), job)?,
                    id,
                    None,
                ))
            })
        }
        Tool::ExcelToPdf => {
            let Ok(f) = single_input(app) else { return };
            let turkish = is_tr();
            Box::new(move |job| {
                let out =
                    sayfix_core::office::xlsx::to_pdf(f.bytes.as_ref().clone(), turkish, job)?;
                let mut notes = Vec::new();
                if out.skipped > 0 {
                    notes.push(format!(
                        "{} {}",
                        t(
                            "Charts and pictures left out:",
                            "Aktarılmayan grafik ve resim sayısı:"
                        ),
                        out.skipped
                    ));
                }
                if out.uncalculated > 0 {
                    notes.push(format!(
                        "{} {}",
                        t(
                            "Formulas without a saved result, shown empty (open and save the file in Excel first):",
                            "Kayıtlı sonucu olmadığı için boş görünen formül sayısı (dosyayı önce Excel'de açıp kaydet):"
                        ),
                        out.uncalculated
                    ));
                }
                let msg = (!notes.is_empty()).then(|| notes.join("\n"));
                Ok(pdf_output(
                    format!("{}.pdf", stem(&f.name)),
                    out.pdf,
                    id,
                    msg,
                ))
            })
        }
        Tool::PptToPdf => {
            let Ok(f) = single_input(app) else { return };
            Box::new(move |job| {
                let (bytes, skipped) =
                    sayfix_core::office::pptx::to_pdf(f.bytes.as_ref().clone(), job)?;
                let msg = (skipped > 0).then(|| {
                    format!(
                        "{} {skipped}",
                        t(
                            "Pictures in unsupported formats (e.g. EMF) were skipped:",
                            "Desteklenmeyen biçimdeki resimler (ör. EMF) atlandı:"
                        )
                    )
                });
                Ok(pdf_output(format!("{}.pdf", stem(&f.name)), bytes, id, msg))
            })
        }
        Tool::Invoice | Tool::Receipt | Tool::Quote => {
            let mut d = o.business.clone();
            d.kind = match tool {
                Tool::Receipt => Kind::Receipt,
                Tool::Quote => Kind::Quote,
                _ => Kind::Invoice,
            };
            d.turkish = is_tr();
            let name = format!(
                "{}-{}.pdf",
                id,
                d.number.trim().replace(['/', '\\', ' '], "-")
            );
            Box::new(move |_| {
                Ok(pdf_output(
                    name,
                    sayfix_core::business::build(&d)?,
                    id,
                    None,
                ))
            })
        }
        _ => {
            let Ok(f) = single_input(app) else { return };
            match single_pdf_job(o, tool, f, id) {
                Ok(b) => b,
                Err(msg) => {
                    app.error = Some(msg);
                    return;
                }
            }
        }
    };
    app.task = Some(Task::spawn(id, ctx, job_fn));
}

fn single_pdf_job(
    o: &Options,
    tool: Tool,
    f: InputFile,
    id: &'static str,
) -> Result<JobFn, String> {
    let s = stem(&f.name);
    let pw = f.pw();
    let bytes = f.bytes.clone();
    let open = move || pdf::open(&bytes, pw.as_deref());
    let selection = o.selection_expr();
    Ok(match tool {
        Tool::Split => {
            let mode = o.split_mode;
            let (n, at, mb) = (o.split_n, o.split_at.clone(), o.split_mb);
            Box::new(move |job| {
                let doc = open()?;
                let files: Vec<(String, Vec<u8>)> = match mode {
                    SplitMode::Size => pages::split_max_size(&doc, mb, &selection, job)?,
                    _ => {
                        let parts = if mode == SplitMode::Every {
                            pages::split_every(&doc, n, &selection, job)?
                        } else {
                            pages::split_at(&doc, &at, job)?
                        };
                        let mut out = Vec::new();
                        for (name, mut d) in parts {
                            out.push((format!("{s}-{name}"), pdf::save(&mut d)?));
                        }
                        out
                    }
                };
                let msg = crate::i18n::count(files.len(), "file", "files", "dosya");
                Ok(Output {
                    files,
                    message: Some(msg),
                    report: None,
                    tool: id,
                })
            })
        }
        Tool::DeletePages => {
            if selection.trim().is_empty() {
                return Err(t("Select the pages to delete.", "Silinecek sayfaları seç.").into());
            }
            Box::new(move |_| {
                Ok(pdf_output(
                    format!("{s}-edited.pdf"),
                    pdf::save(&mut pages::delete(&open()?, &selection)?)?,
                    id,
                    None,
                ))
            })
        }
        Tool::ExtractPages => {
            if selection.trim().is_empty() {
                return Err(t("Select the pages to extract.", "Ayıklanacak sayfaları seç.").into());
            }
            Box::new(move |_| {
                Ok(pdf_output(
                    format!("{s}-pages.pdf"),
                    pdf::save(&mut pages::extract(&open()?, &selection)?)?,
                    id,
                    None,
                ))
            })
        }
        Tool::Reorder => {
            let order = o.order.clone();
            Box::new(move |_| {
                Ok(pdf_output(
                    format!("{s}-reordered.pdf"),
                    pdf::save(&mut pages::reorder(&open()?, &order)?)?,
                    id,
                    None,
                ))
            })
        }
        Tool::Rotate => {
            let list: Vec<(usize, i64)> = o
                .rotations
                .iter()
                .enumerate()
                .filter(|(_, r)| **r != 0)
                .map(|(i, r)| (i, *r))
                .collect();
            if list.is_empty() {
                return Err(t("Turn at least one page.", "En az bir sayfayı döndür.").into());
            }
            Box::new(move |_| {
                let mut doc = open()?;
                pages::rotate(&mut doc, &list)?;
                Ok(pdf_output(
                    format!("{s}-rotated.pdf"),
                    pdf::save(&mut doc)?,
                    id,
                    None,
                ))
            })
        }
        Tool::Crop => {
            let m = o.margins;
            Box::new(move |_| {
                let mut doc = open()?;
                pages::crop(&mut doc, m, &selection)?;
                Ok(pdf_output(
                    format!("{s}-cropped.pdf"),
                    pdf::save(&mut doc)?,
                    id,
                    None,
                ))
            })
        }
        Tool::Watermark => {
            let w = watermark_opts(o);
            Box::new(move |job| {
                let mut doc = open()?;
                stamp::watermark(&mut doc, &w, job)?;
                Ok(pdf_output(
                    format!("{s}-watermarked.pdf"),
                    pdf::save(&mut doc)?,
                    id,
                    None,
                ))
            })
        }
        Tool::PageNumbers => {
            let n = o.numbers.clone();
            Box::new(move |job| {
                let mut doc = open()?;
                stamp::page_numbers(&mut doc, &n, job)?;
                Ok(pdf_output(
                    format!("{s}-numbered.pdf"),
                    pdf::save(&mut doc)?,
                    id,
                    None,
                ))
            })
        }
        Tool::HeaderFooter => {
            let h = header_opts(o);
            Box::new(move |job| {
                let mut doc = open()?;
                stamp::header_footer(&mut doc, &h, job)?;
                Ok(pdf_output(
                    format!("{s}-header-footer.pdf"),
                    pdf::save(&mut doc)?,
                    id,
                    None,
                ))
            })
        }
        Tool::PdfToImage => {
            let (format, dpi, q) = (o.image_format, o.dpi, o.jpeg_quality);
            Box::new(move |job| {
                let files = sayfix_core::render::export_images(
                    f.bytes.as_ref().clone(),
                    f.pw().as_deref(),
                    &selection,
                    format,
                    dpi,
                    q,
                    &s,
                    job,
                )?;
                Ok(Output {
                    files,
                    message: None,
                    report: None,
                    tool: id,
                })
            })
        }
        Tool::PdfToWord => Box::new(move |job| {
            Ok(pdf_output(
                format!("{s}.docx"),
                sayfix_core::office::pdf_to_docx::convert(
                    f.bytes.as_ref().clone(),
                    f.pw().as_deref(),
                    job,
                )?,
                id,
                None,
            ))
        }),
        Tool::ExtractText => {
            let (ocr, max) = (o.ocr, o.ocr_pages);
            Box::new(move |job| {
                let e = if ocr {
                    sayfix_core::ocr::ocr(
                        f.bytes.as_ref().clone(),
                        f.pw().as_deref(),
                        max,
                        "tur+eng",
                        job,
                    )?
                } else {
                    sayfix_core::ocr::text_layer(f.bytes.as_ref().clone(), f.pw().as_deref(), job)?
                };
                let msg = format!(
                    "{} {} / {}",
                    t("Pages read:", "Okunan sayfa:"),
                    e.pages_read,
                    e.total_pages
                );
                Ok(Output {
                    files: vec![(format!("{s}.txt"), e.text.clone().into_bytes())],
                    message: Some(msg),
                    report: Some(e.text),
                    tool: id,
                })
            })
        }
        Tool::ExtractImages => Box::new(move |job| {
            let files =
                sayfix_core::images::extract(f.bytes.as_ref().clone(), f.pw().as_deref(), &s, job)?;
            let msg = format!("{} {}", files.len(), t("images", "görsel"));
            Ok(Output {
                files,
                message: Some(msg),
                report: None,
                tool: id,
            })
        }),
        Tool::Compress => {
            let (level, raster) = (o.level, o.rasterize);
            let original = f.bytes.len() as u64;
            Box::new(move |job| {
                let out = sayfix_core::compress::compress(
                    &f.bytes,
                    f.pw().as_deref(),
                    level,
                    raster,
                    job,
                )?;
                let msg = if out.smaller {
                    format!(
                        "{} → {} (−{:.0}%)",
                        format_bytes(original),
                        format_bytes(out.bytes.len() as u64),
                        (1.0 - out.bytes.len() as f64 / original as f64) * 100.0
                    )
                } else {
                    t("This PDF is already compact; the compressed copy was not smaller, so the original is kept.", "Bu PDF zaten küçük; sıkıştırılmış kopya daha küçük olmadı, orijinal korundu.").to_string()
                };
                Ok(pdf_output(
                    format!("{s}-compressed.pdf"),
                    out.bytes,
                    id,
                    Some(msg),
                ))
            })
        }
        Tool::Flatten => Box::new(move |_| {
            let mut doc = open()?;
            let n = sayfix_core::flatten::flatten(&mut doc)?;
            Ok(pdf_output(
                format!("{s}-flattened.pdf"),
                pdf::save(&mut doc)?,
                id,
                Some(format!(
                    "{} {n}",
                    t("Fields flattened:", "Düzleştirilen alan:")
                )),
            ))
        }),
        Tool::Repair => Box::new(move |_| {
            let (bytes, _) = sayfix_core::repair::repair(&f.bytes, f.pw().as_deref())?;
            Ok(pdf_output(format!("{s}-repaired.pdf"), bytes, id, None))
        }),
        Tool::RemoveBlank => {
            let found = o.blank_found.clone();
            let marked: Vec<usize> = o.selection.iter().copied().collect();
            let threshold = o.blank_threshold;
            Box::new(move |job| {
                let doc = open()?;
                let blank = if !marked.is_empty() {
                    marked
                } else if let Some(fnd) = found {
                    fnd
                } else {
                    sayfix_core::blank::find(
                        f.bytes.as_ref().clone(),
                        f.pw().as_deref(),
                        threshold,
                        job,
                    )?
                };
                let mut out = sayfix_core::blank::remove(&doc, &blank)?;
                let msg = format!(
                    "{} {}",
                    t("Pages removed:", "Silinen sayfa:"),
                    blank
                        .iter()
                        .map(|p| (p + 1).to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                Ok(pdf_output(
                    format!("{s}-no-blanks.pdf"),
                    pdf::save(&mut out)?,
                    id,
                    Some(msg),
                ))
            })
        }
        Tool::VerifySignatures => Box::new(move |_| {
            let anchors = sayfix_core::signature::load_roots(&crate::settings::trusted_certs_dir());
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let report = sayfix_core::signature::verify(&f.bytes, f.pw().as_deref(), &anchors, now);
            let text = signature_report_text(&report);
            Ok(Output {
                files: vec![(format!("{s}-signatures.txt"), text.clone().into_bytes())],
                message: None,
                report: Some(text),
                tool: id,
            })
        }),
        Tool::Protect => {
            if o.password.as_str() != o.password2.as_str() {
                return Err(t("The passwords do not match.", "Parolalar eşleşmiyor.").into());
            }
            let password = o.password.clone();
            Box::new(move |_| {
                Ok(pdf_output(
                    format!("{s}-protected.pdf"),
                    sayfix_core::security::protect(&f.bytes, f.pw().as_deref(), &password)?,
                    id,
                    None,
                ))
            })
        }
        Tool::Unlock => {
            let password = if f.password.is_some() && o.password.is_empty() {
                f.password.clone().unwrap_or_default()
            } else {
                o.password.clone()
            };
            Box::new(move |_| {
                Ok(pdf_output(
                    format!("{s}-unlocked.pdf"),
                    sayfix_core::security::unlock(&f.bytes, &password)?,
                    id,
                    None,
                ))
            })
        }
        Tool::Metadata => {
            let meta = o.meta.clone();
            Box::new(move |_| {
                let mut doc = open()?;
                sayfix_core::metadata::write(&mut doc, &meta)?;
                Ok(pdf_output(
                    format!("{s}-info.pdf"),
                    pdf::save(&mut doc)?,
                    id,
                    None,
                ))
            })
        }
        Tool::RemoveHidden => Box::new(move |_| {
            let mut doc = open()?;
            sayfix_core::clean::remove_hidden_info(&mut doc)?;
            Ok(pdf_output(
                format!("{s}-clean.pdf"),
                pdf::save(&mut doc)?,
                id,
                None,
            ))
        }),
        Tool::RemoveComments => Box::new(move |_| {
            let mut doc = open()?;
            let n = sayfix_core::clean::remove_annotations(&mut doc)?;
            Ok(pdf_output(
                format!("{s}-no-comments.pdf"),
                pdf::save(&mut doc)?,
                id,
                Some(format!("{} {n}", t("Comments removed:", "Silinen yorum:"))),
            ))
        }),
        Tool::Sanitize => Box::new(move |_| {
            let mut doc = open()?;
            sayfix_core::clean::sanitize(&mut doc)?;
            Ok(pdf_output(
                format!("{s}-sanitized.pdf"),
                pdf::save(&mut doc)?,
                id,
                None,
            ))
        }),
        _ => return Err("unsupported".into()),
    })
}

fn signature_report_text(report: &sayfix_core::signature::Report) -> String {
    use sayfix_core::signature::{CertificateDate, Coverage, Integrity, Report, Trust};
    match report {
        Report::NeedsPassword => t(
            "This PDF is password protected. Open it with its password first.",
            "Bu PDF parola korumalı. Önce parolasıyla aç.",
        )
        .into(),
        Report::Unreadable => t(
            "The signatures could not be read: the file is damaged or not a PDF.",
            "İmzalar okunamadı: dosya hasarlı veya PDF değil.",
        )
        .into(),
        Report::Checked(list) if list.is_empty() => t(
            "This PDF has no digital signatures.",
            "Bu PDF'de dijital imza yok.",
        )
        .into(),
        Report::Checked(list) => {
            let mut out = String::new();
            for (i, s) in list.iter().enumerate() {
                out.push_str(&format!("{} {}\n", t("Signature", "İmza"), i + 1));
                out.push_str(&format!(
                    "  {}: {}\n",
                    t("Signer", "İmzalayan"),
                    if s.signer.is_empty() {
                        "—"
                    } else {
                        &s.signer
                    }
                ));
                let integrity = match s.integrity {
                    Integrity::Intact => t(
                        "VALID — the signed content has not changed",
                        "GEÇERLİ — imzalı içerik değişmemiş",
                    ),
                    Integrity::Broken => t(
                        "INVALID — the document was changed after signing, or the signature is damaged",
                        "GEÇERSİZ — belge imzadan sonra değiştirilmiş veya imza bozuk",
                    ),
                    Integrity::NotSupported => t(
                        "not checked — unsupported signature type",
                        "kontrol edilmedi — desteklenmeyen imza türü",
                    ),
                };
                out.push_str(&format!("  {}: {integrity}\n", t("Integrity", "Bütünlük")));
                let coverage = match s.coverage {
                    Coverage::EntireFile => t("whole document", "tüm belge"),
                    Coverage::EarlierVersion => t(
                        "signed version; there are later changes",
                        "imzalanmış sürüm; sonradan değişiklikler var",
                    ),
                    Coverage::Unknown => t("unknown", "bilinmiyor"),
                };
                out.push_str(&format!("  {}: {coverage}\n", t("Covers", "Kapsam")));
                let validity = match s.certificate {
                    CertificateDate::InDate => t("valid now", "şu an geçerli"),
                    CertificateDate::Expired => t("expired", "süresi dolmuş"),
                    CertificateDate::NotStarted => t("not yet valid", "henüz geçerli değil"),
                    CertificateDate::Unknown => t("unknown", "bilinmiyor"),
                };
                out.push_str(&format!(
                    "  {}: {validity}\n",
                    t("Certificate", "Sertifika")
                ));
                let trust = match s.trust {
                    Trust::Trusted => t(
                        "trusted (chains to a certificate in Settings)",
                        "güvenilir (Ayarlar'daki bir sertifikaya bağlanıyor)",
                    ),
                    Trust::NotTrusted => t(
                        "not trusted — the signer is not in your trusted certificates",
                        "güvenilmiyor — imzalayan güvenilen sertifikalarında değil",
                    ),
                    Trust::Unknown => t("unknown", "bilinmiyor"),
                };
                out.push_str(&format!("  {}: {trust}\n", t("Trust", "Güven")));
                out.push_str(&format!(
                    "  {}: {}\n",
                    t("Revocation", "İptal durumu"),
                    t("not checked (offline)", "kontrol edilmedi (çevrimdışı)")
                ));
                if let Some(time) = &s.signing_time {
                    out.push_str(&format!(
                        "  {}: {time}\n",
                        t(
                            "Signing time (claimed by signer)",
                            "İmza zamanı (imzalayanın beyanı)"
                        )
                    ));
                }
                if s.has_timestamp {
                    out.push_str(&format!(
                        "  {}\n",
                        t(
                            "Has a timestamp token (not verified)",
                            "Zaman damgası var (doğrulanmadı)"
                        )
                    ));
                }
                if s.uses_sha1 {
                    out.push_str(&format!(
                        "  ⚠ {}\n",
                        t(
                            "Uses SHA-1, a weak algorithm",
                            "Zayıf bir algoritma olan SHA-1 kullanılıyor"
                        )
                    ));
                }
                out.push_str(&format!("  SubFilter: {}\n\n", s.format));
            }
            out
        }
    }
}

// ---------------------------------------------------------------------- business

fn business_form(app: &mut App, ui: &mut egui::Ui, tool: Tool) {
    let d = &mut app.opts.business;
    let (settled, to) = match tool {
        Tool::Receipt => (t("Payment date", "Ödendiği tarih"), t("Payer", "Ödeyen")),
        Tool::Quote => (t("Offer ends", "Son geçerlilik"), t("Customer", "Müşteri")),
        _ => (t("Pay by", "Son ödeme"), t("Customer", "Müşteri")),
    };
    egui::ScrollArea::vertical()
        .id_salt("business")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("doc-head")
                .num_columns(4)
                .spacing([10.0, 6.0])
                .show(ui, |ui| {
                    ui.label(t("Number", "Numara"));
                    ui.add_sized([150.0, 24.0], egui::TextEdit::singleline(&mut d.number));
                    ui.label(t("Issue date", "Düzenleme"));
                    ui.add_sized([150.0, 24.0], egui::TextEdit::singleline(&mut d.date));
                    ui.end_row();
                    ui.label(settled);
                    ui.add_sized(
                        [150.0, 24.0],
                        egui::TextEdit::singleline(&mut d.second_date)
                            .hint_text(t("dd.mm.yyyy", "gg.aa.yyyy")),
                    );
                    ui.label(t("Currency", "Para birimi"));
                    egui::ComboBox::from_id_salt("currency")
                        .selected_text(d.currency.clone())
                        .show_ui(ui, |ui| {
                            for c in ["TRY", "USD", "EUR", "GBP"] {
                                ui.selectable_value(&mut d.currency, c.to_string(), c);
                            }
                        });
                    ui.end_row();
                });
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                for (ui, (label, party)) in cols.iter_mut().zip([
                    (t("Issued by (you)", "Düzenleyen (sen)"), &mut d.seller),
                    (to, &mut d.customer),
                ]) {
                    ui.label(theme::b(label));
                    ui.add(
                        egui::TextEdit::singleline(&mut party.name)
                            .hint_text(t("Name or company", "Ad veya firma")),
                    );
                    ui.add(
                        egui::TextEdit::multiline(&mut party.address)
                            .hint_text(t("Address", "Adres"))
                            .desired_rows(2),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut party.email)
                            .hint_text(t("E-mail", "E-posta")),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut party.phone)
                            .hint_text(t("Phone", "Telefon")),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut party.tax_id)
                            .hint_text(t("Tax ID", "Vergi no")),
                    );
                }
            });
            ui.add_space(6.0);
            ui.label(theme::b(t("Items", "Kalemler")));
            let mut remove = None;
            egui::Grid::new("items")
                .num_columns(5)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label(t("Details", "Açıklama"));
                    ui.label(t("Quantity", "Miktar"));
                    ui.label(t("Price", "Fiyat"));
                    ui.label(t("Sum", "Tutar"));
                    ui.end_row();
                    for (i, item) in d.lines.iter_mut().enumerate() {
                        ui.add_sized(
                            [260.0, 24.0],
                            egui::TextEdit::singleline(&mut item.description)
                                .hint_text(t("Service or product", "Hizmet veya ürün")),
                        );
                        ui.add(
                            egui::DragValue::new(&mut item.quantity)
                                .range(0.0..=1e9)
                                .speed(0.1),
                        );
                        ui.add(
                            egui::DragValue::new(&mut item.price)
                                .range(-1e12..=1e12)
                                .speed(1.0)
                                .fixed_decimals(2),
                        );
                        ui.label(sayfix_core::business::money(
                            (item.quantity * item.price * 100.0).round() as i64,
                            &d.currency,
                            is_tr(),
                        ));
                        if ui.small_button("✕").clicked() {
                            remove = Some(i);
                        }
                        ui.end_row();
                    }
                });
            if let Some(i) = remove {
                d.lines.remove(i);
            }
            if ui
                .button(format!("+ {}", t("Add item", "Kalem ekle")))
                .clicked()
            {
                d.lines.push(Line {
                    description: String::new(),
                    quantity: 1.0,
                    price: 0.0,
                });
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(t("Tax label", "Vergi adı"));
                ui.add(
                    egui::TextEdit::singleline(&mut d.tax_name)
                        .hint_text(t("Tax", "KDV"))
                        .desired_width(80.0),
                );
                ui.label(t("Rate %", "Oran %"));
                ui.add(
                    egui::DragValue::new(&mut d.tax_percent)
                        .range(0.0..=100.0)
                        .speed(0.5),
                );
            });
            let totals = sayfix_core::business::totals(d);
            ui.label(
                theme::b(format!(
                    "{}: {}",
                    t("Total", "Toplam"),
                    sayfix_core::business::money(totals.total, &d.currency, is_tr())
                ))
                .size(16.0),
            );
            if tool == Tool::Receipt {
                ui.add(
                    egui::TextEdit::singleline(&mut d.paid_by)
                        .hint_text(t("Paid with (cash, card…)", "Ödeme şekli (nakit, kart…)")),
                );
            }
            ui.add(
                egui::TextEdit::multiline(&mut d.note)
                    .hint_text(t(
                        "Additional information (bank account, conditions…)",
                        "Ek bilgi (banka hesabı, koşullar…)",
                    ))
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                ui.label(t("Accent colour", "Vurgu rengi"));
                let mut c = [
                    (d.accent.0 * 255.0) as u8,
                    (d.accent.1 * 255.0) as u8,
                    (d.accent.2 * 255.0) as u8,
                ];
                if theme::swatch(ui, &mut c).changed() {
                    d.accent = Rgb(
                        c[0] as f32 / 255.0,
                        c[1] as f32 / 255.0,
                        c[2] as f32 / 255.0,
                    );
                }
                if ui
                    .button(if d.logo.is_some() {
                        t("Change logo…", "Logoyu değiştir…")
                    } else {
                        t("Add logo…", "Logo ekle…")
                    })
                    .clicked()
                    && let Some(p) = rfd::FileDialog::new()
                        .add_filter("Image", &["png", "jpg", "jpeg"])
                        .pick_file()
                {
                    match std::fs::read(&p) {
                        Ok(b) if b.len() < 10 * 1024 * 1024 => d.logo = Some(b),
                        _ => {
                            app.error = Some(
                                t(
                                    "The logo could not be read (max. 10 MB).",
                                    "Logo okunamadı (en fazla 10 MB).",
                                )
                                .into(),
                            )
                        }
                    }
                }
                if d.logo.is_some() && ui.button(t("Remove logo", "Logoyu kaldır")).clicked() {
                    d.logo = None;
                }
            });
            ui.small(t(
                "Labels follow the interface language.",
                "Etiketler arayüz dilini izler.",
            ));
        });
}
