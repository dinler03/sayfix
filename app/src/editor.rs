// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Edit PDF, Make Fillable and Sign PDF: a page canvas with an overlay of
//! items that can be added, selected, moved, resized and deleted, with
//! undo/redo and keyboard control.

use crate::app::{ACCENT, App};
use crate::i18n::{error_text, is_tr, t};
use crate::task::Task;
use crate::theme;
use crate::toolpanel::Output;
use crate::tools::Tool;
use egui::{Color32, Key, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use sayfix_core::draw::Rgb;
use sayfix_core::edit::{Edits, Element};

/// Outline of redaction marks while editing.
const REDACT: Color32 = Color32::from_rgb(0xE5, 0x1A, 0x4B);
use sayfix_core::forms::{FieldInfo, FieldKind, FieldPlacement, FieldValue, Suggestion};
use sayfix_core::render::TextRun;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Select,
    Text,
    Rect,
    Ellipse,
    Line,
    Arrow,
    Image,
    Retype,
    Redact,
    FieldText,
    FieldMultiline,
    FieldCheckbox,
    FieldRadio,
    FieldDropdown,
}

#[derive(Clone)]
struct Snapshot {
    elements: Vec<(usize, Element)>,
    fields: Vec<FieldPlacement>,
    values: HashMap<String, FieldValue>,
}

enum Drag {
    Create { start: Pos2 },
    Move { last: Pos2 },
    Resize,
}

pub struct Editor {
    pub elements: Vec<(usize, Element)>,
    pub fields: Vec<FieldPlacement>,
    pub suggestions: Vec<Suggestion>,
    pub values: HashMap<String, FieldValue>,
    pub existing: Vec<FieldInfo>,
    pub existing_for: Option<u64>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    pub mode: Mode,
    pub selected: Option<usize>,
    pub page: usize,
    /// Manual zoom; 0 = fit the page width, below 0 = show the whole page.
    pub zoom: f32,
    /// Scale used in the last frame, so +/- continue from what is shown.
    shown_scale: f32,
    drag: Option<Drag>,
    drag_preview: Option<Rect>,
    pub color: [u8; 3],
    pub fill: Option<[u8; 3]>,
    pub width: f32,
    pub size: f32,
    pub bold: bool,
    pub new_text: String,
    pub image: Option<(Vec<u8>, f32)>,
    pub strokes: Vec<Vec<Pos2>>,
    pub typed_signature: String,
    runs: HashMap<(u64, usize), Vec<TextRun>>,
    /// Text being marked for redaction: (page, anchor, focus) character indices.
    redact_sel: Option<(usize, usize, usize)>,
    pub retype_bg: [u8; 3],
    pub detect_task: Option<Task<Vec<Suggestion>>>,
    pub field_counter: usize,
    pub radio_group: String,
    pub dropdown_options: String,
}

impl Default for Editor {
    fn default() -> Self {
        Editor {
            elements: Vec::new(),
            fields: Vec::new(),
            suggestions: Vec::new(),
            values: HashMap::new(),
            existing: Vec::new(),
            existing_for: None,
            undo: Vec::new(),
            redo: Vec::new(),
            mode: Mode::Select,
            selected: None,
            page: 0,
            zoom: 0.0,
            shown_scale: 1.0,
            drag: None,
            drag_preview: None,
            color: [20, 20, 20],
            fill: None,
            width: 2.0,
            size: 14.0,
            bold: false,
            new_text: String::new(),
            image: None,
            strokes: Vec::new(),
            typed_signature: String::new(),
            runs: HashMap::new(),
            redact_sel: None,
            retype_bg: [255, 255, 255],
            detect_task: None,
            field_counter: 1,
            radio_group: t("choice", "secim").into(),
            dropdown_options: String::new(),
        }
    }
}

fn rgb(c: [u8; 3]) -> Rgb {
    Rgb(
        c[0] as f32 / 255.0,
        c[1] as f32 / 255.0,
        c[2] as f32 / 255.0,
    )
}

fn color32(c: Rgb) -> Color32 {
    Color32::from_rgb(
        (c.0 * 255.0) as u8,
        (c.1 * 255.0) as u8,
        (c.2 * 255.0) as u8,
    )
}

impl Editor {
    pub fn reset(&mut self) {
        *self = Editor {
            color: self.color,
            size: self.size,
            ..Editor::default()
        };
    }

    pub fn wants_escape(&self) -> bool {
        self.drag.is_some() || self.selected.is_some()
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            elements: self.elements.clone(),
            fields: self.fields.clone(),
            values: self.values.clone(),
        }
    }

    fn checkpoint(&mut self) {
        self.undo.push(self.snapshot());
        if self.undo.len() > 200 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    fn restore(&mut self, s: Snapshot) {
        self.elements = s.elements;
        self.fields = s.fields;
        self.values = s.values;
        self.selected = None;
    }

    pub fn undo(&mut self) {
        if let Some(s) = self.undo.pop() {
            self.redo.push(self.snapshot());
            self.restore(s);
        }
    }

    pub fn redo(&mut self) {
        if let Some(s) = self.redo.pop() {
            self.undo.push(self.snapshot());
            self.restore(s);
        }
    }

    fn is_dirty(&self) -> bool {
        !self.elements.is_empty() || !self.fields.is_empty() || !self.values.is_empty()
    }

    /// Items on a page as (index, bounds) — elements or fields depending on the tool.
    fn items(
        &self,
        tool: Tool,
        page: usize,
        measure: &mut sayfix_core::layout::Measure,
    ) -> Vec<(usize, (f32, f32, f32, f32))> {
        if tool == Tool::MakeFillable {
            self.fields
                .iter()
                .enumerate()
                .filter(|(_, f)| f.page == page)
                .map(|(i, f)| (i, (f.x, f.y, f.w, f.h)))
                .collect()
        } else {
            self.elements
                .iter()
                .enumerate()
                .filter(|(_, (p, _))| *p == page)
                .map(|(i, (_, e))| (i, e.bounds(measure)))
                .collect()
        }
    }

    fn translate(&mut self, tool: Tool, index: usize, dx: f32, dy: f32) {
        if tool == Tool::MakeFillable {
            if let Some(f) = self.fields.get_mut(index) {
                f.x += dx;
                f.y += dy;
            }
        } else if let Some((_, e)) = self.elements.get_mut(index) {
            e.translate(dx, dy);
        }
    }

    fn resize(&mut self, tool: Tool, index: usize, w: f32, h: f32) {
        let (w, h) = (w.max(4.0), h.max(4.0));
        if tool == Tool::MakeFillable {
            if let Some(f) = self.fields.get_mut(index) {
                f.w = w;
                f.h = h;
            }
            return;
        }
        if let Some((_, e)) = self.elements.get_mut(index) {
            match e {
                Element::Image { w: ew, h: eh, .. } => {
                    let ratio = *eh / ew.max(1.0);
                    *ew = w;
                    *eh = w * ratio;
                }
                Element::Rect { w: ew, h: eh, .. }
                | Element::Ellipse { w: ew, h: eh, .. }
                | Element::Retype { w: ew, h: eh, .. }
                | Element::Redact { w: ew, h: eh, .. } => {
                    *ew = w;
                    *eh = h;
                }
                Element::Line { x1, y1, x2, y2, .. } => {
                    *x2 = *x1
                        + w * (*x2 - *x1).signum().max(0.0).max(if *x2 >= *x1 {
                            1.0
                        } else {
                            -1.0
                        });
                    *y2 = *y1 + h * if *y2 >= *y1 { 1.0 } else { -1.0 };
                }
                Element::Text { size, text, .. } => {
                    let lines = text.split('\n').count().max(1) as f32;
                    *size = (h / lines / 1.25).clamp(4.0, 200.0);
                }
            }
        }
    }

    fn delete(&mut self, tool: Tool, index: usize) {
        self.checkpoint();
        if tool == Tool::MakeFillable {
            if index < self.fields.len() {
                self.fields.remove(index);
            }
        } else if index < self.elements.len() {
            self.elements.remove(index);
        }
        self.selected = None;
    }
}

/// Renders signature strokes to a transparent PNG.
fn strokes_png(strokes: &[Vec<Pos2>], size: Vec2) -> Option<(Vec<u8>, f32)> {
    let points: Vec<&Pos2> = strokes.iter().flatten().collect();
    if points.is_empty() {
        return None;
    }
    let (minx, maxx) = points
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    let (miny, maxy) = points
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    let scale = 3.0;
    let pad = 6.0;
    let w = ((maxx - minx) * scale + 2.0 * pad * scale).max(8.0) as u32;
    let h = ((maxy - miny) * scale + 2.0 * pad * scale).max(8.0) as u32;
    let _ = size;
    let mut img = image::RgbaImage::new(w, h);
    let radius = 1.6 * scale;
    let mut dab = |x: f32, y: f32| {
        let (x0, x1) = (
            (x - radius - 1.0).max(0.0) as u32,
            ((x + radius + 1.0) as u32).min(w - 1),
        );
        let (y0, y1) = (
            (y - radius - 1.0).max(0.0) as u32,
            ((y + radius + 1.0) as u32).min(h - 1),
        );
        for py in y0..=y1 {
            for px in x0..=x1 {
                let d = ((px as f32 - x).powi(2) + (py as f32 - y).powi(2)).sqrt();
                let a = ((radius + 0.5 - d).clamp(0.0, 1.0) * 255.0) as u8;
                let p = img.get_pixel_mut(px, py);
                if a > p.0[3] {
                    *p = image::Rgba([16, 32, 96, a]);
                }
            }
        }
    };
    for stroke in strokes {
        let pts: Vec<(f32, f32)> = stroke
            .iter()
            .map(|p| ((p.x - minx + pad) * scale, (p.y - miny + pad) * scale))
            .collect();
        if pts.len() == 1 {
            dab(pts[0].0, pts[0].1);
        }
        for pair in pts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let steps = (((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt() / 1.0)
                .ceil()
                .max(1.0) as usize;
            for s in 0..=steps {
                let f = s as f32 / steps as f32;
                dab(a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f);
            }
        }
    }
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some((out.into_inner(), h as f32 / w as f32))
}

fn mode_button(ui: &mut egui::Ui, ed: &mut Editor, mode: Mode, label: &str, tip: &str) {
    if theme::toggle(ui, ed.mode == mode, label, ACCENT)
        .on_hover_text(tip)
        .clicked()
    {
        ed.mode = mode;
        ed.selected = None;
    }
}

pub fn show(app: &mut App, ui: &mut egui::Ui, tool: Tool) {
    crate::toolpanel::poll_preview(app, ui.ctx());
    let ctx = ui.ctx().clone();
    // Inputs.
    if app.inputs.is_empty() || !app.inputs[0].is_pdf {
        ui.vertical_centered(|ui| {
            ui.add_space(60.0);
            ui.label(
                RichText::new(t("Choose a PDF to start", "Başlamak için bir PDF seç")).size(18.0),
            );
            if ui
                .button(format!("📂 {}", t("Choose file…", "Dosya seç…")))
                .clicked()
            {
                app.add_files_dialog(&ctx, tool);
            }
        });
        return;
    }
    let file = app.inputs[0].clone();
    let Some(doc_id) = file.doc else { return };
    let ready = app.docs.get(doc_id).is_some_and(|v| v.is_ready());
    if !ready {
        ui.spinner();
        return;
    }
    let sizes = app
        .docs
        .get(doc_id)
        .map(|v| v.sizes.clone())
        .unwrap_or_default();
    let pages = sizes.len();
    if app.editor.page >= pages {
        app.editor.page = 0;
    }
    if app.editor.existing_for != Some(doc_id) {
        app.editor.existing_for = Some(doc_id);
        app.editor.existing = sayfix_core::pdf::open(&file.bytes, file.pw().as_deref())
            .map(|d| sayfix_core::forms::read_fields(&d))
            .unwrap_or_default();
    }
    // Detection task.
    if let Some(task) = &app.editor.detect_task
        && let Some(result) = task.poll()
    {
        app.editor.detect_task = None;
        match result {
            Ok(s) => {
                app.notice = Some(format!(
                    "{} {}",
                    t("Suggested fields:", "Önerilen alan:"),
                    s.len()
                ));
                app.editor.suggestions = s;
            }
            Err(e) => app.error = Some(error_text(&e)),
        }
    }

    // Keyboard.
    let typing = ctx.memory(|m| m.focused().is_some());
    let (undo, redo, del, esc, arrows, shift) = ctx.input(|i| {
        let cmd = i.modifiers.command;
        let arrows = (
            i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32,
            i.key_pressed(Key::ArrowDown) as i32 - i.key_pressed(Key::ArrowUp) as i32,
        );
        (
            cmd && i.key_pressed(Key::Z) && !i.modifiers.shift,
            cmd && (i.key_pressed(Key::Y) || (i.key_pressed(Key::Z) && i.modifiers.shift)),
            i.key_pressed(Key::Delete) || i.key_pressed(Key::Backspace),
            i.key_pressed(Key::Escape),
            arrows,
            i.modifiers.shift,
        )
    });
    if !typing {
        if undo {
            app.editor.undo();
        }
        if redo {
            app.editor.redo();
        }
        if del && let Some(i) = app.editor.selected {
            app.editor.delete(tool, i);
        }
        if let Some(i) = app.editor.selected
            && arrows != (0, 0)
        {
            app.editor.checkpoint();
            let step = if shift { 10.0 } else { 1.0 };
            app.editor
                .translate(tool, i, arrows.0 as f32 * step, arrows.1 as f32 * step);
        }
        if arrows != (0, 0) && app.editor.selected.is_none() {
            if arrows.0 > 0 || arrows.1 > 0 {
                app.editor.page = (app.editor.page + 1).min(pages - 1);
            } else {
                app.editor.page = app.editor.page.saturating_sub(1);
            }
        }
    }
    if esc {
        app.editor.selected = None;
        app.editor.drag = None;
        app.editor.mode = Mode::Select;
    }

    let p = theme::palette(ui);
    egui::Panel::right("editor-side")
        .resizable(true)
        .default_size(340.0)
        .min_size(300.0)
        .frame(egui::Frame::new().fill(p.surface).inner_margin(22))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| side_panel(app, ui, tool, &file));
        });

    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(p.ground)
                .inner_margin(egui::Margin::symmetric(20, 14)),
        )
        .show(ui, |ui| {
            // Toolbar.
            ui.horizontal_wrapped(|ui| {
                let ed = &mut app.editor;
                mode_button(
                    ui,
                    ed,
                    Mode::Select,
                    "↖",
                    t("Select, move, resize", "Seç, taşı, boyutlandır"),
                );
                match tool {
                    Tool::Edit => {
                        mode_button(
                            ui,
                            ed,
                            Mode::Text,
                            "T",
                            t("Add text (click on the page)", "Metin ekle (sayfaya tıkla)"),
                        );
                        mode_button(
                            ui,
                            ed,
                            Mode::Retype,
                            "✎T",
                            t(
                                "Retype existing text (click a line)",
                                "Mevcut metni yeniden yaz (satıra tıkla)",
                            ),
                        );
                        mode_button(
                            ui,
                            ed,
                            Mode::Redact,
                            t("Redact", "Sansürle"),
                            t(
                                "Redact: drag over text, double-click a word, or drag a box over anything",
                                "Sansürle: metnin üstünden sürükle, kelimeye çift tıkla ya da herhangi bir yere kutu çiz",
                            ),
                        );
                        mode_button(
                            ui,
                            ed,
                            Mode::Rect,
                            "▭",
                            t("Rectangle (drag)", "Dikdörtgen (sürükle)"),
                        );
                        mode_button(
                            ui,
                            ed,
                            Mode::Ellipse,
                            "◯",
                            t("Ellipse (drag)", "Elips (sürükle)"),
                        );
                        mode_button(ui, ed, Mode::Line, "╱", t("Line (drag)", "Çizgi (sürükle)"));
                        mode_button(ui, ed, Mode::Arrow, "➚", t("Arrow (drag)", "Ok (sürükle)"));
                        mode_button(
                            ui,
                            ed,
                            Mode::Image,
                            "🖼",
                            t(
                                "Image (choose a file, then click or drag)",
                                "Görsel (dosya seç, sonra tıkla veya sürükle)",
                            ),
                        );
                    }
                    Tool::Sign => {
                        mode_button(
                            ui,
                            ed,
                            Mode::Image,
                            "✍",
                            t(
                                "Place signature (click or drag)",
                                "İmzayı yerleştir (tıkla veya sürükle)",
                            ),
                        );
                        mode_button(
                            ui,
                            ed,
                            Mode::Text,
                            "T",
                            t(
                                "Add text, e.g. date or name",
                                "Metin ekle, ör. tarih veya ad",
                            ),
                        );
                    }
                    _ => {
                        mode_button(
                            ui,
                            ed,
                            Mode::FieldText,
                            "▭ abc",
                            t("Text field (drag)", "Metin alanı (sürükle)"),
                        );
                        mode_button(
                            ui,
                            ed,
                            Mode::FieldMultiline,
                            "▤",
                            t("Multi-line text (drag)", "Çok satırlı metin (sürükle)"),
                        );
                        mode_button(
                            ui,
                            ed,
                            Mode::FieldCheckbox,
                            "☑",
                            t(
                                "Checkbox (click or drag)",
                                "Onay kutusu (tıkla veya sürükle)",
                            ),
                        );
                        mode_button(
                            ui,
                            ed,
                            Mode::FieldRadio,
                            "◉",
                            t(
                                "Radio button (click or drag)",
                                "Seçenek düğmesi (tıkla veya sürükle)",
                            ),
                        );
                        mode_button(
                            ui,
                            ed,
                            Mode::FieldDropdown,
                            "▾",
                            t("Drop-down (drag)", "Açılır liste (sürükle)"),
                        );
                    }
                }
                ui.separator();
                if ui
                    .add_enabled(!ed.undo.is_empty(), egui::Button::new("↶"))
                    .on_hover_text(t("Undo (Ctrl+Z)", "Geri al (Ctrl+Z)"))
                    .clicked()
                {
                    ed.undo();
                }
                if ui
                    .add_enabled(!ed.redo.is_empty(), egui::Button::new("↷"))
                    .on_hover_text(t("Redo (Ctrl+Y)", "Yinele (Ctrl+Y)"))
                    .clicked()
                {
                    ed.redo();
                }
                if ui
                    .add_enabled(ed.selected.is_some(), egui::Button::new("🗑"))
                    .on_hover_text(t("Delete (Del)", "Sil (Del)"))
                    .clicked()
                    && let Some(i) = ed.selected
                {
                    ed.delete(tool, i);
                }
                ui.separator();
                if ui.button("◀").clicked() {
                    ed.page = ed.page.saturating_sub(1);
                    ed.selected = None;
                }
                ui.label(format!("{} / {pages}", ed.page + 1));
                if ui.button("▶").clicked() {
                    ed.page = (ed.page + 1).min(pages - 1);
                    ed.selected = None;
                }
                ui.separator();
                if ui
                    .button("−")
                    .on_hover_text(t("Zoom out", "Uzaklaştır"))
                    .clicked()
                {
                    ed.zoom = (ed.shown_scale / 1.2).max(0.2);
                }
                ui.label(format!("{:.0}%", ed.shown_scale * 100.0));
                if ui
                    .button("+")
                    .on_hover_text(t("Zoom in", "Yakınlaştır"))
                    .clicked()
                {
                    ed.zoom = (ed.shown_scale * 1.2).min(5.0);
                }
                if theme::toggle(
                    ui,
                    ed.zoom == 0.0,
                    t("Fit width", "Genişliğe sığdır"),
                    crate::app::ACCENT,
                )
                .clicked()
                {
                    ed.zoom = 0.0;
                }
                if theme::toggle(
                    ui,
                    ed.zoom < 0.0,
                    t("Whole page", "Tüm sayfa"),
                    crate::app::ACCENT,
                )
                .clicked()
                {
                    ed.zoom = -1.0;
                }
            });
            ui.separator();
            canvas(app, ui, tool, doc_id, &sizes, &file);
        });
}

fn canvas(
    app: &mut App,
    ui: &mut egui::Ui,
    tool: Tool,
    doc_id: u64,
    sizes: &[(f32, f32)],
    file: &crate::app::InputFile,
) {
    let page = app.editor.page;
    let (pw, ph) = sizes[page];
    // The vertical scroll bar takes room once the page is taller than the view.
    let avail = ui.available_size() - vec2(20.0 + ui.spacing().scroll.bar_width, 20.0);
    let scale = match app.editor.zoom {
        z if z < 0.0 => (avail.x / pw).min(avail.y / ph),
        0.0 => avail.x / pw,
        z => z,
    }
    .clamp(0.1, 5.0);
    app.editor.shown_scale = scale;
    let ppp = ui.ctx().pixels_per_point();
    egui::ScrollArea::both()
        .id_salt("editor-canvas")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // As wide as the view, so a narrower page sits in the middle.
            let width = (pw * scale + 20.0).max(ui.available_width());
            let (response, painter) =
                ui.allocate_painter(vec2(width, ph * scale + 20.0), Sense::click_and_drag());
            let left = ((width - pw * scale) / 2.0).max(10.0);
            let page_rect = Rect::from_min_size(
                response.rect.min + vec2(left, 10.0),
                vec2(pw * scale, ph * scale),
            );
            painter.rect_filled(
                page_rect.translate(vec2(2.0, 3.0)),
                0.0,
                Color32::from_black_alpha(40),
            );
            painter.rect_filled(page_rect, 0.0, Color32::WHITE);
            if let Some(view) = app.docs.get(doc_id)
                && let Some(tex) = view.texture(&app.service, page, (pw * scale * ppp) as u32)
            {
                painter.image(
                    tex.id(),
                    page_rect,
                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
            }
            let to_screen = |x: f32, y: f32| page_rect.min + vec2(x * scale, y * scale);
            let to_page = |p: Pos2| {
                (
                    (p.x - page_rect.min.x) / scale,
                    (p.y - page_rect.min.y) / scale,
                )
            };
            let mut measure = sayfix_core::layout::Measure::new();

            // Existing form fields (Edit PDF fills them).
            if tool == Tool::Edit {
                for f in app.editor.existing.iter().filter(|f| f.page == page) {
                    let r =
                        Rect::from_min_size(to_screen(f.x, f.y), vec2(f.w * scale, f.h * scale));
                    painter.rect_stroke(
                        r,
                        1.0,
                        Stroke::new(1.0, Color32::from_rgb(60, 120, 220)),
                        StrokeKind::Inside,
                    );
                    let value = app
                        .editor
                        .values
                        .get(&f.name)
                        .cloned()
                        .unwrap_or(f.value.clone());
                    let label = match value {
                        FieldValue::Text(s) | FieldValue::Choice(s) => s,
                        FieldValue::Bool(true) => "✔".into(),
                        FieldValue::Bool(false) => String::new(),
                    };
                    if !label.is_empty() {
                        painter.text(
                            r.left_center() + vec2(3.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            label,
                            egui::FontId::proportional((f.h * scale * 0.6).clamp(6.0, 20.0)),
                            Color32::from_rgb(20, 40, 140),
                        );
                    }
                }
            }
            // Suggestions (Make Fillable).
            if tool == Tool::MakeFillable {
                for s in app.editor.suggestions.iter().filter(|s| s.page == page) {
                    let r =
                        Rect::from_min_size(to_screen(s.x, s.y), vec2(s.w * scale, s.h * scale));
                    painter.rect_filled(r, 1.0, Color32::from_rgba_unmultiplied(255, 180, 0, 40));
                    painter.rect_stroke(
                        r,
                        1.0,
                        Stroke::new(1.0, Color32::from_rgb(230, 150, 0)),
                        StrokeKind::Inside,
                    );
                }
                for f in app.editor.existing.iter().filter(|f| f.page == page) {
                    let r =
                        Rect::from_min_size(to_screen(f.x, f.y), vec2(f.w * scale, f.h * scale));
                    painter.rect_stroke(
                        r,
                        1.0,
                        Stroke::new(1.0, Color32::GRAY),
                        StrokeKind::Inside,
                    );
                }
            }
            // Retype hover targets.
            let key = (doc_id, page);
            if app.editor.mode == Mode::Retype && !app.editor.runs.contains_key(&key) {
                let runs =
                    sayfix_core::render::open(file.bytes.as_ref().clone(), file.pw().as_deref())
                        .and_then(|d| sayfix_core::render::text_runs(&d, page))
                        .unwrap_or_default();
                app.editor.runs.insert(key, runs);
            }
            let hover_pos = response.hover_pos();
            let mut hovered_run: Option<TextRun> = None;
            if app.editor.mode == Mode::Retype
                && let Some(runs) = app.editor.runs.get(&key)
            {
                for r in runs {
                    let rect =
                        Rect::from_min_size(to_screen(r.x, r.y), vec2(r.w * scale, r.h * scale));
                    let over = hover_pos.is_some_and(|p| rect.contains(p));
                    painter.rect_stroke(
                        rect,
                        0.0,
                        Stroke::new(if over { 2.0 } else { 0.5 }, ACCENT),
                        StrokeKind::Outside,
                    );
                    if over {
                        hovered_run = Some(r.clone());
                    }
                }
            }
            // Text layer for redaction by selecting text.
            let chars = if app.editor.mode == Mode::Redact {
                app.docs
                    .get(doc_id)
                    .and_then(|v| v.chars(&app.service, page))
            } else {
                None
            };
            let over_text = |pos: Pos2| {
                let (x, y) = to_page(pos);
                chars
                    .as_ref()
                    .is_some_and(|c| crate::textsel::over_text(c, x, y))
            };
            if hover_pos.is_some_and(over_text) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
            }
            // Items.
            let items = app.editor.items(tool, page, &mut measure);
            for (index, (x, y, w, h)) in &items {
                let r = Rect::from_min_size(to_screen(*x, *y), vec2(w * scale, h * scale));
                if tool == Tool::MakeFillable {
                    let f = &app.editor.fields[*index];
                    painter.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(60, 120, 220, 40));
                    painter.rect_stroke(
                        r,
                        2.0,
                        Stroke::new(1.5, Color32::from_rgb(60, 120, 220)),
                        StrokeKind::Inside,
                    );
                    let icon = match &f.kind {
                        FieldKind::Text => "abc",
                        FieldKind::Multiline => "¶",
                        FieldKind::Checkbox => "☑",
                        FieldKind::Radio { .. } => "◉",
                        FieldKind::Dropdown { .. } => "▾",
                    };
                    painter.text(
                        r.left_top() + vec2(2.0, 1.0),
                        egui::Align2::LEFT_TOP,
                        format!("{icon} {}", f.name),
                        egui::FontId::proportional(10.0),
                        Color32::from_rgb(30, 60, 160),
                    );
                } else {
                    draw_element(&painter, &app.editor.elements[*index].1, &to_screen, scale);
                }
                if app.editor.selected == Some(*index) {
                    painter.rect_stroke(
                        r.expand(2.0),
                        0.0,
                        Stroke::new(1.5, ACCENT),
                        StrokeKind::Outside,
                    );
                    painter.rect_filled(
                        Rect::from_center_size(r.right_bottom(), Vec2::splat(9.0)),
                        1.0,
                        ACCENT,
                    );
                }
            }
            if let Some(r) = app.editor.drag_preview {
                let color = if app.editor.mode == Mode::Redact {
                    REDACT
                } else {
                    ACCENT
                };
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, color), StrokeKind::Inside);
            }
            if let (Some((p, a, b)), Some(chars)) = (app.editor.redact_sel, &chars)
                && p == page
            {
                for (x, y, w, h) in crate::textsel::highlight(chars, a.min(b), a.max(b)) {
                    let r = Rect::from_min_size(to_screen(x, y), vec2(w * scale, h * scale));
                    painter.rect_filled(
                        r,
                        0.0,
                        Color32::from_rgba_unmultiplied(0xE5, 0x1A, 0x4B, 90),
                    );
                }
            }

            // Interaction.
            let ed = &mut app.editor;
            if response.drag_started()
                && let Some(p) = response.interact_pointer_pos()
            {
                let (px, py) = to_page(p);
                let hit = items
                    .iter()
                    .rev()
                    .find(|(_, (x, y, w, h))| {
                        px >= *x - 2.0 && px <= x + w + 2.0 && py >= *y - 2.0 && py <= y + h + 2.0
                    })
                    .map(|(i, b)| (*i, *b));
                let on_handle = ed
                    .selected
                    .and_then(|s| items.iter().find(|(i, _)| *i == s))
                    .is_some_and(|(_, (x, y, w, h))| {
                        (px - (x + w)).abs() < 6.0 / scale + 2.0
                            && (py - (y + h)).abs() < 6.0 / scale + 2.0
                    });
                if ed.mode == Mode::Select {
                    if on_handle {
                        ed.checkpoint();
                        ed.drag = Some(Drag::Resize);
                    } else if let Some((i, _)) = hit {
                        ed.checkpoint();
                        ed.selected = Some(i);
                        ed.drag = Some(Drag::Move { last: p });
                    } else {
                        ed.selected = None;
                    }
                } else if ed.mode == Mode::Redact && over_text(p) {
                    // Starting on text selects text; elsewhere it draws a box.
                    let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(p);
                    let (ox, oy) = to_page(origin);
                    ed.redact_sel = chars
                        .as_ref()
                        .and_then(|c| crate::textsel::hit(c, ox, oy))
                        .map(|i| (page, i, i));
                } else {
                    ed.drag = Some(Drag::Create { start: p });
                }
            }
            if let Some((_, _, focus)) = ed.redact_sel.as_mut()
                && response.dragged()
                && let Some(p) = response.interact_pointer_pos()
                && let Some(i) = chars.as_ref().and_then(|c| {
                    let (x, y) = to_page(p);
                    crate::textsel::hit(c, x, y)
                })
            {
                *focus = i;
            }
            // Marks the characters s..e: one box per line, slightly padded.
            let mark_text = |ed: &mut Editor, s: usize, e: usize| {
                let Some(chars) = &chars else { return };
                let boxes = crate::textsel::highlight(chars, s, e);
                if boxes.is_empty() {
                    return;
                }
                ed.checkpoint();
                for (x, y, w, h) in boxes {
                    ed.elements.push((
                        page,
                        Element::Redact {
                            x: x - 0.5,
                            y: y - 0.5,
                            w: w + 1.0,
                            h: h + 1.0,
                        },
                    ));
                }
                ed.selected = None;
            };
            if response.drag_stopped()
                && let Some((_, a, b)) = ed.redact_sel.take()
            {
                mark_text(ed, a.min(b), a.max(b));
            }
            if ed.mode == Mode::Redact
                && response.double_clicked()
                && let Some(p) = response.interact_pointer_pos()
                && over_text(p)
                && let Some(c) = &chars
            {
                let (x, y) = to_page(p);
                let under = c.iter().position(|ch| {
                    ch.has_box() && x >= ch.x && x <= ch.x + ch.w && y >= ch.y && y <= ch.y + ch.h
                });
                if let Some(i) = under {
                    let (s, e) = crate::textsel::word_at(c, i);
                    mark_text(ed, s, e);
                }
            }
            if response.dragged()
                && let Some(p) = response.interact_pointer_pos()
            {
                match &mut ed.drag {
                    Some(Drag::Move { last }) => {
                        let d = (p - *last) / scale;
                        *last = p;
                        if let Some(i) = ed.selected {
                            ed.translate(tool, i, d.x, d.y);
                        }
                    }
                    Some(Drag::Resize) => {
                        if let Some(i) = ed.selected
                            && let Some((_, (x, y, _, _))) = items.iter().find(|(j, _)| *j == i)
                        {
                            let (px, py) = to_page(p);
                            ed.resize(tool, i, px - x, py - y);
                        }
                    }
                    Some(Drag::Create { start }) => {
                        ed.drag_preview = Some(Rect::from_two_pos(*start, p))
                    }
                    None => {}
                }
            }
            let mut create: Option<Rect> = None;
            if response.drag_stopped() {
                if let Some(Drag::Create { start }) = ed.drag.take()
                    && let Some(p) = response.interact_pointer_pos()
                {
                    create = Some(Rect::from_two_pos(start, p));
                }
                ed.drag = None;
                ed.drag_preview = None;
            }
            if response.clicked()
                && let Some(p) = response.interact_pointer_pos()
            {
                if ed.mode == Mode::Select {
                    let (px, py) = to_page(p);
                    ed.selected = items
                        .iter()
                        .rev()
                        .find(|(_, (x, y, w, h))| {
                            px >= *x && px <= x + w && py >= *y && py <= y + h
                        })
                        .map(|(i, _)| *i);
                } else if ed.mode == Mode::Retype {
                    if let Some(run) = hovered_run {
                        ed.checkpoint();
                        ed.elements.push((
                            page,
                            Element::Retype {
                                x: run.x,
                                y: run.y,
                                w: run.w,
                                h: run.h,
                                background: rgb(ed.retype_bg),
                                size: run.font_size.clamp(4.0, 72.0),
                                color: rgb(ed.color),
                                bold: ed.bold,
                                text: run.text.trim_end().to_string(),
                            },
                        ));
                        ed.selected = Some(ed.elements.len() - 1);
                        ed.mode = Mode::Select;
                    }
                } else {
                    create = Some(Rect::from_center_size(p, Vec2::ZERO));
                }
            }
            if let Some(r) = create {
                let (x0, y0) = to_page(r.min);
                let (x1, y1) = to_page(r.max);
                let (x0, y0) = (x0.clamp(0.0, pw), y0.clamp(0.0, ph));
                let (x1, y1) = (x1.clamp(0.0, pw), y1.clamp(0.0, ph));
                let (w, h) = (x1 - x0, y1 - y0);
                let small = w < 4.0 && h < 4.0;
                let color = rgb(ed.color);
                let element = match ed.mode {
                    Mode::Text => Some(Element::Text {
                        x: x0,
                        y: y0,
                        size: ed.size,
                        color,
                        bold: ed.bold,
                        text: if ed.new_text.trim().is_empty() {
                            t("Text", "Metin").to_string()
                        } else {
                            ed.new_text.clone()
                        },
                    }),
                    Mode::Redact if !small => Some(Element::Redact { x: x0, y: y0, w, h }),
                    Mode::Rect if !small => Some(Element::Rect {
                        x: x0,
                        y: y0,
                        w,
                        h,
                        stroke: Some(color),
                        fill: ed.fill.map(rgb),
                        width: ed.width,
                        opacity: 1.0,
                    }),
                    Mode::Ellipse if !small => Some(Element::Ellipse {
                        x: x0,
                        y: y0,
                        w,
                        h,
                        stroke: Some(color),
                        fill: ed.fill.map(rgb),
                        width: ed.width,
                        opacity: 1.0,
                    }),
                    Mode::Line | Mode::Arrow if !small => {
                        let (sx, sy) = to_page(r.min);
                        let (ex, ey) = to_page(r.max);
                        let start = response.interact_pointer_pos().map(to_page);
                        // Keep the drag direction: the end is where the pointer was released.
                        let (x1, y1, x2, y2) = match start {
                            Some((px, py)) if (px - sx).abs() < 0.5 && (py - sy).abs() < 0.5 => {
                                (ex, ey, sx, sy)
                            }
                            Some((px, py)) if (px - ex).abs() < 0.5 && (py - sy).abs() < 0.5 => {
                                (sx, ey, ex, sy)
                            }
                            Some((px, py)) if (px - sx).abs() < 0.5 && (py - ey).abs() < 0.5 => {
                                (ex, sy, sx, ey)
                            }
                            _ => (sx, sy, ex, ey),
                        };
                        Some(Element::Line {
                            x1,
                            y1,
                            x2,
                            y2,
                            color,
                            width: ed.width,
                            arrow: ed.mode == Mode::Arrow,
                        })
                    }
                    Mode::Image => match &ed.image {
                        Some((data, ratio)) => {
                            let w = if small { 160.0f32.min(pw * 0.4) } else { w };
                            let (x, y) = if small {
                                (x0 - w / 2.0, y0 - w * ratio / 2.0)
                            } else {
                                (x0, y0)
                            };
                            Some(Element::Image {
                                x,
                                y,
                                w,
                                h: w * ratio,
                                data: data.clone(),
                            })
                        }
                        None => {
                            app.error = Some(
                                t(
                                    "Choose or draw an image first (right panel).",
                                    "Önce bir görsel seç veya çiz (sağ panel).",
                                )
                                .into(),
                            );
                            None
                        }
                    },
                    _ => None,
                };
                if let Some(e) = element {
                    ed.checkpoint();
                    let redaction = matches!(e, Element::Redact { .. });
                    ed.elements.push((page, e));
                    if redaction {
                        // Stay in redaction mode to mark more.
                        ed.selected = None;
                    } else {
                        ed.selected = Some(ed.elements.len() - 1);
                        ed.mode = Mode::Select;
                    }
                }
                let field_kind = match ed.mode {
                    Mode::FieldText => Some((FieldKind::Text, 160.0, 20.0)),
                    Mode::FieldMultiline => Some((FieldKind::Multiline, 240.0, 60.0)),
                    Mode::FieldCheckbox => Some((FieldKind::Checkbox, 14.0, 14.0)),
                    Mode::FieldRadio => Some((
                        FieldKind::Radio {
                            group: ed.radio_group.clone(),
                            value: format!("{}{}", t("option", "secenek"), ed.field_counter),
                        },
                        14.0,
                        14.0,
                    )),
                    Mode::FieldDropdown => Some((
                        FieldKind::Dropdown {
                            options: ed
                                .dropdown_options
                                .lines()
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect(),
                        },
                        160.0,
                        20.0,
                    )),
                    _ => None,
                };
                if let Some((kind, dw, dh)) = field_kind {
                    let (w, h) = if w < 6.0 || h < 6.0 { (dw, dh) } else { (w, h) };
                    let base = match &kind {
                        FieldKind::Checkbox => t("check", "onay"),
                        FieldKind::Radio { .. } => t("option", "secenek"),
                        FieldKind::Dropdown { .. } => t("list", "liste"),
                        _ => t("field", "alan"),
                    };
                    let name = format!("{base}{}", ed.field_counter);
                    ed.field_counter += 1;
                    ed.checkpoint();
                    ed.fields.push(FieldPlacement {
                        name,
                        kind,
                        page,
                        x: x0,
                        y: y0,
                        w,
                        h,
                        required: false,
                    });
                    ed.selected = Some(ed.fields.len() - 1);
                }
            }
        });
}

fn draw_element(
    painter: &egui::Painter,
    e: &Element,
    to_screen: &dyn Fn(f32, f32) -> Pos2,
    scale: f32,
) {
    match e {
        Element::Redact { x, y, w, h } => {
            // Dark but see-through, so the marked text can still be checked.
            let r = Rect::from_min_size(to_screen(*x, *y), vec2(w * scale, h * scale));
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(0, 0, 0, 170));
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, REDACT), StrokeKind::Outside);
        }
        Element::Text {
            x,
            y,
            size,
            color,
            bold,
            text,
        } => {
            for (i, line) in text.split('\n').enumerate() {
                let font = egui::FontId::new(
                    size * scale,
                    if *bold {
                        egui::FontFamily::Name("bold".into())
                    } else {
                        egui::FontFamily::Proportional
                    },
                );
                painter.text(
                    to_screen(*x, y + i as f32 * size * 1.25),
                    egui::Align2::LEFT_TOP,
                    line,
                    font,
                    color32(*color),
                );
            }
        }
        Element::Retype {
            x,
            y,
            w,
            h,
            background,
            size,
            color,
            text,
            ..
        } => {
            let r = Rect::from_min_size(to_screen(*x, *y), vec2(w * scale, h * scale));
            painter.rect_filled(r.expand(1.0), 0.0, color32(*background));
            painter.text(
                r.left_center(),
                egui::Align2::LEFT_CENTER,
                text,
                egui::FontId::proportional(size * scale),
                color32(*color),
            );
        }
        Element::Rect {
            x,
            y,
            w,
            h,
            stroke,
            fill,
            width,
            ..
        } => {
            let r = Rect::from_min_size(to_screen(*x, *y), vec2(w * scale, h * scale));
            if let Some(f) = fill {
                painter.rect_filled(r, 0.0, color32(*f));
            }
            if let Some(s) = stroke {
                painter.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(width * scale, color32(*s)),
                    StrokeKind::Middle,
                );
            }
        }
        Element::Ellipse {
            x,
            y,
            w,
            h,
            stroke,
            fill,
            width,
            ..
        } => {
            let r = Rect::from_min_size(to_screen(*x, *y), vec2(w * scale, h * scale));
            let shape = egui::epaint::EllipseShape {
                center: r.center(),
                radius: r.size() / 2.0,
                angle: 0.0,
                fill: fill.map(color32).unwrap_or(Color32::TRANSPARENT),
                stroke: stroke
                    .map(|s| Stroke::new(width * scale, color32(s)))
                    .unwrap_or_default(),
            };
            painter.add(shape);
        }
        Element::Line {
            x1,
            y1,
            x2,
            y2,
            color,
            width,
            arrow,
        } => {
            let (a, b) = (to_screen(*x1, *y1), to_screen(*x2, *y2));
            let stroke = Stroke::new(width * scale, color32(*color));
            if *arrow {
                painter.arrow(a, b - a, stroke);
            } else {
                painter.line_segment([a, b], stroke);
            }
        }
        Element::Image { x, y, w, h, .. } => {
            let r = Rect::from_min_size(to_screen(*x, *y), vec2(w * scale, h * scale));
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(80, 110, 200, 40));
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, Color32::from_rgb(80, 110, 200)),
                StrokeKind::Inside,
            );
            painter.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                "🖼",
                egui::FontId::proportional((h * scale * 0.4).clamp(10.0, 40.0)),
                Color32::from_rgb(80, 110, 200),
            );
        }
    }
}

fn side_panel(app: &mut App, ui: &mut egui::Ui, tool: Tool, file: &crate::app::InputFile) {
    let ctx = ui.ctx().clone();
    if app.output.is_some() {
        crate::toolpanel::output_area(app, ui);
        ui.add_space(10.0);
        let width = ui.available_width();
        if theme::ghost(ui, t("Keep editing", "Düzenlemeye devam et"), width, 44.0).clicked() {
            app.output = None;
        }
        return;
    }
    ui.label(theme::b(&file.name));
    ui.small(t(
        "Nothing changes in the file until you apply and save.",
        "Uygulayıp kaydedene kadar dosyada hiçbir şey değişmez.",
    ));
    ui.separator();
    let ed = &mut app.editor;
    match tool {
        Tool::Edit => {
            let marks = ed
                .elements
                .iter()
                .filter(|(_, e)| matches!(e, Element::Redact { .. }))
                .count();
            if ed.mode == Mode::Redact || marks > 0 {
                ui.label(theme::b(t("Redaction", "Sansür")));
                ui.label(t(
                    "Drag over text or double-click a word to mark it. Drag on an empty spot to mark a box (for images, signatures).",
                    "İşaretlemek için metnin üstünden sürükle ya da kelimeye çift tıkla. Resim veya imza için boş bir yerden kutu çiz.",
                ));
                ui.add_space(4.0);
                ui.label(
                    RichText::new(t(
                        "When you apply, pages with marks become images: what is under the marks is removed from the file for good. The rest of the page stays searchable with OCR. Bookmarks and document properties are not changed.",
                        "Uyguladığında işaretli sayfalar resme dönüşür: işaretlerin altındakiler dosyadan kalıcı olarak silinir. Sayfanın geri kalanı OCR ile aranabilir kalır. Yer imleri ve belge özellikleri değişmez.",
                    ))
                    .small(),
                );
                if marks > 0 {
                    ui.horizontal(|ui| {
                        ui.label(crate::i18n::count(
                            marks,
                            "marked area",
                            "marked areas",
                            "işaretli alan",
                        ));
                        if ui
                            .button(t("Remove all marks", "Tüm işaretleri kaldır"))
                            .clicked()
                        {
                            ed.checkpoint();
                            ed.elements
                                .retain(|(_, e)| !matches!(e, Element::Redact { .. }));
                            ed.selected = None;
                        }
                    });
                }
                ui.separator();
            }
            ui.label(theme::b(t("Style", "Stil")));
            ui.horizontal(|ui| {
                ui.label(t("Colour", "Renk"));
                theme::swatch(ui, &mut ed.color);
                let mut has_fill = ed.fill.is_some();
                if theme::check(ui, &mut has_fill, t("Fill", "Dolgu"), None, ACCENT).changed() {
                    ed.fill = if has_fill {
                        Some([255, 230, 120])
                    } else {
                        None
                    };
                }
                if let Some(f) = &mut ed.fill {
                    theme::swatch(ui, f);
                }
            });
            ui.add(
                egui::Slider::new(&mut ed.width, 0.5..=12.0)
                    .text(t("Line width", "Çizgi kalınlığı")),
            );
            ui.add(egui::Slider::new(&mut ed.size, 6.0..=72.0).text(t("Text size", "Yazı boyutu")));
            theme::check(ui, &mut ed.bold, t("Bold", "Kalın"), None, ACCENT);
            ui.label(t(
                "Text for new text items:",
                "Yeni metin öğeleri için yazı:",
            ));
            ui.add(
                egui::TextEdit::multiline(&mut ed.new_text)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                ui.label(t("Retype background", "Yeniden yazma arka planı"));
                theme::swatch(ui, &mut ed.retype_bg);
            });
            ui.small(t("Retyping covers the old line with the background colour and writes the new text on top. The old words stay hidden underneath and may still be found by search.", "Yeniden yazma eski satırı arka plan rengiyle örter ve yeni metni üstüne yazar. Eski kelimeler altta gizli kalır ve aramada hâlâ bulunabilir."));
            if ui
                .button(format!("🖼 {}", t("Choose image…", "Görsel seç…")))
                .clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("Image", &["png", "jpg", "jpeg", "webp", "bmp", "gif"])
                    .pick_file()
            {
                match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| {
                    sayfix_core::images::decode(&b)
                        .map(|i| (b, i.height() as f32 / i.width().max(1) as f32))
                        .map_err(|e| error_text(&e))
                }) {
                    Ok(v) => {
                        ed.image = Some(v);
                        ed.mode = Mode::Image;
                    }
                    Err(e) => app.error = Some(e),
                }
            }
            let ed = &mut app.editor;
            selected_props(ui, ed, tool);
            if !ed.existing.is_empty() {
                ui.separator();
                ui.label(theme::b(t("Form fields", "Form alanları")));
                let existing = ed.existing.clone();
                for f in existing {
                    let current = ed.values.get(&f.name).cloned().unwrap_or(f.value.clone());
                    ui.horizontal(|ui| {
                        ui.label(format!("{} ({}{})", f.name, t("p. ", "s. "), f.page + 1));
                        match (f.kind.as_str(), current) {
                            ("text", FieldValue::Text(mut s)) => {
                                if ui.text_edit_singleline(&mut s).changed() {
                                    ed.values.insert(f.name.clone(), FieldValue::Text(s));
                                }
                            }
                            ("checkbox", FieldValue::Bool(mut b)) => {
                                if theme::check(ui, &mut b, "", None, ACCENT).changed() {
                                    ed.values.insert(f.name.clone(), FieldValue::Bool(b));
                                }
                            }
                            ("radio", _) => {
                                let selected = matches!(ed.values.get(&f.name), Some(FieldValue::Choice(c)) if *c == f.export) || (!ed.values.contains_key(&f.name) && f.value == FieldValue::Bool(true));
                                if ui.radio(selected, &f.export).clicked() {
                                    ed.values.insert(f.name.clone(), FieldValue::Choice(f.export.clone()));
                                }
                            }
                            ("choice", FieldValue::Choice(c)) | ("choice", FieldValue::Text(c)) => {
                                let mut c = c;
                                egui::ComboBox::from_id_salt(("choice", &f.name, f.page)).selected_text(c.clone()).show_ui(ui, |ui| {
                                    for o in &f.options {
                                        ui.selectable_value(&mut c, o.clone(), o);
                                    }
                                });
                                if Some(&FieldValue::Choice(c.clone())) != ed.values.get(&f.name) && c != match &f.value { FieldValue::Choice(v) | FieldValue::Text(v) => v.clone(), _ => String::new() } {
                                    ed.values.insert(f.name.clone(), FieldValue::Choice(c));
                                }
                            }
                            _ => {}
                        }
                    });
                }
            }
        }
        Tool::Sign => {
            ui.label(theme::b(t("Draw your signature", "İmzanı çiz")));
            let (response, painter) =
                ui.allocate_painter(vec2(ui.available_width().min(300.0), 120.0), Sense::drag());
            painter.rect_filled(response.rect, 4.0, Color32::WHITE);
            painter.rect_stroke(
                response.rect,
                4.0,
                Stroke::new(1.0, Color32::GRAY),
                StrokeKind::Inside,
            );
            painter.line_segment(
                [
                    response.rect.left_bottom() + vec2(10.0, -25.0),
                    response.rect.right_bottom() + vec2(-10.0, -25.0),
                ],
                Stroke::new(0.5, Color32::LIGHT_GRAY),
            );
            if response.drag_started() {
                ed.strokes.push(Vec::new());
            }
            if response.dragged()
                && let Some(p) = response.interact_pointer_pos()
                && let Some(s) = ed.strokes.last_mut()
            {
                s.push(p - response.rect.min.to_vec2());
            }
            for s in &ed.strokes {
                let pts: Vec<Pos2> = s.iter().map(|p| *p + response.rect.min.to_vec2()).collect();
                painter.add(egui::Shape::line(
                    pts,
                    Stroke::new(2.5, Color32::from_rgb(16, 32, 96)),
                ));
            }
            ui.horizontal(|ui| {
                if ui.button(t("Clear", "Temizle")).clicked() {
                    ed.strokes.clear();
                }
                if ui
                    .button(t("Use this signature", "Bu imzayı kullan"))
                    .clicked()
                {
                    match strokes_png(&ed.strokes, response.rect.size()) {
                        Some(v) => {
                            ed.image = Some(v);
                            ed.mode = Mode::Image;
                        }
                        None => {
                            app.error =
                                Some(t("Draw your signature first.", "Önce imzanı çiz.").into())
                        }
                    }
                }
            });
            let ed = &mut app.editor;
            ui.label(t("…or type it:", "…veya yaz:"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut ed.typed_signature);
                if ui.button(t("Use", "Kullan")).clicked() && !ed.typed_signature.trim().is_empty()
                {
                    ed.new_text = ed.typed_signature.clone();
                    ed.bold = true;
                    ed.size = 22.0;
                    ed.color = [16, 32, 96];
                    ed.mode = Mode::Text;
                }
            });
            if ui
                .button(t("…or choose an image of it…", "…veya resmini seç…"))
                .clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("Image", &["png", "jpg", "jpeg"])
                    .pick_file()
            {
                match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| {
                    sayfix_core::images::decode(&b)
                        .map(|i| (b, i.height() as f32 / i.width().max(1) as f32))
                        .map_err(|e| error_text(&e))
                }) {
                    Ok(v) => {
                        app.editor.image = Some(v);
                        app.editor.mode = Mode::Image;
                    }
                    Err(e) => app.error = Some(e),
                }
            }
            let ed = &mut app.editor;
            if ed.image.is_some() {
                ui.colored_label(
                    ACCENT,
                    t(
                        "Now click or drag on the page to place it.",
                        "Şimdi yerleştirmek için sayfaya tıkla veya sürükle.",
                    ),
                );
            }
            ui.small(t("This is a visible, handwritten-style signature, not a certificate-based digital signature.", "Bu görünür, el yazısı tarzı bir imzadır; sertifika tabanlı dijital imza değildir."));
            selected_props(ui, ed, tool);
        }
        _ => {
            ui.label(theme::b(t("Fields", "Alanlar")));
            ui.horizontal(|ui| {
                if ed.detect_task.is_some() {
                    ui.spinner();
                } else if ui.button(t("Detect fields", "Alanları algıla")).on_hover_text(t("Suggests fields from lines, boxes and \"Label:\" text. Review every suggestion.", "Çizgi, kutu ve \"Etiket:\" metinlerinden alan önerir. Her öneriyi kontrol et.")).clicked() {
                    let bytes = file.bytes.as_ref().clone();
                    let pw = file.pw();
                    ed.detect_task = Some(Task::spawn("detect", &ctx, move |job| sayfix_core::forms::detect(bytes, pw.as_deref(), job)));
                }
                if !ed.suggestions.is_empty() {
                    if ui.button(format!("{} ({})", t("Accept all", "Tümünü kabul et"), ed.suggestions.len())).clicked() {
                        ed.checkpoint();
                        let suggestions = std::mem::take(&mut ed.suggestions);
                        for s in suggestions {
                            let base = if s.label.trim().is_empty() { t("field", "alan").to_string() } else { s.label.trim().to_lowercase().replace(' ', "_") };
                            let name = format!("{base}{}", ed.field_counter);
                            ed.field_counter += 1;
                            ed.fields.push(FieldPlacement { name, kind: s.kind, page: s.page, x: s.x, y: s.y, w: s.w, h: s.h, required: false });
                        }
                    }
                    if ui.button(t("Discard", "Yoksay")).clicked() {
                        ed.suggestions.clear();
                    }
                }
            });
            ui.horizontal(|ui| {
                ui.label(t("Radio group", "Seçenek grubu"));
                ui.text_edit_singleline(&mut ed.radio_group);
            });
            ui.label(t(
                "Drop-down options (one per line)",
                "Açılır liste seçenekleri (her satıra bir tane)",
            ));
            ui.add(
                egui::TextEdit::multiline(&mut ed.dropdown_options)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            selected_props(ui, ed, tool);
            ui.separator();
            let mut select = None;
            for (i, f) in ed.fields.iter().enumerate() {
                if ui
                    .selectable_label(
                        ed.selected == Some(i),
                        format!(
                            "{} · {} · {}{}",
                            f.name,
                            kind_name(&f.kind),
                            t("p. ", "s. "),
                            f.page + 1
                        ),
                    )
                    .clicked()
                {
                    select = Some((i, f.page));
                }
            }
            if let Some((i, p)) = select {
                ed.selected = Some(i);
                ed.page = p;
            }
        }
    }
    ui.separator();
    // Save.
    let width = ui.available_width();
    if let Some(task) = &app.task {
        ui.label(theme::h(t("Working", "İşleniyor"), 20.0));
        theme::progress(ui, task.job.fraction(), ACCENT);
    } else {
        let dirty = app.editor.is_dirty();
        let r = ui
            .add_enabled_ui(dirty, |ui| {
                theme::primary(
                    ui,
                    t("Apply changes", "Değişiklikleri uygula"),
                    ACCENT,
                    width,
                    52.0,
                )
            })
            .inner;
        if dirty && r.clicked() {
            start_save(app, &ctx, tool, file.clone());
        }
    }
}

fn kind_name(k: &FieldKind) -> &'static str {
    match k {
        FieldKind::Text => t("text", "metin"),
        FieldKind::Multiline => t("multi-line", "çok satırlı"),
        FieldKind::Checkbox => t("checkbox", "onay kutusu"),
        FieldKind::Radio { .. } => t("radio", "seçenek"),
        FieldKind::Dropdown { .. } => t("drop-down", "açılır liste"),
    }
}

fn selected_props(ui: &mut egui::Ui, ed: &mut Editor, tool: Tool) {
    let Some(i) = ed.selected else { return };
    ui.separator();
    ui.label(theme::b(t("Selected item", "Seçili öğe")));
    if tool == Tool::MakeFillable {
        let Some(f) = ed.fields.get_mut(i) else {
            return;
        };
        ui.horizontal(|ui| {
            ui.label(t("Name", "Ad"));
            ui.text_edit_singleline(&mut f.name);
        });
        theme::check(ui, &mut f.required, t("Required", "Zorunlu"), None, ACCENT);
        match &mut f.kind {
            FieldKind::Radio { group, value } => {
                ui.horizontal(|ui| {
                    ui.label(t("Group", "Grup"));
                    ui.text_edit_singleline(group);
                });
                ui.horizontal(|ui| {
                    ui.label(t("Value", "Değer"));
                    ui.text_edit_singleline(value);
                });
            }
            FieldKind::Dropdown { options } => {
                let mut text = options.join("\n");
                ui.label(t("Options", "Seçenekler"));
                if ui
                    .add(egui::TextEdit::multiline(&mut text).desired_rows(3))
                    .changed()
                {
                    *options = text.lines().map(|s| s.to_string()).collect();
                }
            }
            kind @ (FieldKind::Text | FieldKind::Multiline) => {
                let mut multi = *kind == FieldKind::Multiline;
                if theme::check(ui, &mut multi, t("Multi-line", "Çok satırlı"), None, ACCENT)
                    .changed()
                {
                    *kind = if multi {
                        FieldKind::Multiline
                    } else {
                        FieldKind::Text
                    };
                }
            }
            FieldKind::Checkbox => {}
        }
        ui.horizontal(|ui| {
            ui.add(egui::DragValue::new(&mut f.x).prefix("x ").speed(1.0));
            ui.add(egui::DragValue::new(&mut f.y).prefix("y ").speed(1.0));
            ui.add(
                egui::DragValue::new(&mut f.w)
                    .prefix("w ")
                    .speed(1.0)
                    .range(4.0..=2000.0),
            );
            ui.add(
                egui::DragValue::new(&mut f.h)
                    .prefix("h ")
                    .speed(1.0)
                    .range(4.0..=2000.0),
            );
        });
        return;
    }
    let Some((_, e)) = ed.elements.get_mut(i) else {
        return;
    };
    match e {
        Element::Redact { .. } => {
            ui.label(t(
                "Redaction area. When you save, everything under it is removed from the file for good.",
                "Sansür alanı. Kaydedince altındaki her şey dosyadan kalıcı olarak silinir.",
            ));
        }
        Element::Text {
            text,
            size,
            color,
            bold,
            ..
        }
        | Element::Retype {
            text,
            size,
            color,
            bold,
            ..
        } => {
            ui.add(
                egui::TextEdit::multiline(text)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ui.add(egui::Slider::new(size, 4.0..=120.0).text(t("Size", "Boyut")));
            let mut c = [
                (color.0 * 255.0) as u8,
                (color.1 * 255.0) as u8,
                (color.2 * 255.0) as u8,
            ];
            ui.horizontal(|ui| {
                if theme::swatch(ui, &mut c).changed() {
                    *color = rgb(c);
                }
                theme::check(ui, bold, t("Bold", "Kalın"), None, ACCENT);
            });
        }
        Element::Rect {
            stroke,
            fill,
            width,
            ..
        }
        | Element::Ellipse {
            stroke,
            fill,
            width,
            ..
        } => {
            ui.add(egui::Slider::new(width, 0.0..=20.0).text(t("Line width", "Çizgi kalınlığı")));
            if let Some(s) = stroke {
                let mut c = [
                    (s.0 * 255.0) as u8,
                    (s.1 * 255.0) as u8,
                    (s.2 * 255.0) as u8,
                ];
                if theme::swatch(ui, &mut c).changed() {
                    *s = rgb(c);
                }
            }
            let mut has_fill = fill.is_some();
            if theme::check(ui, &mut has_fill, t("Fill", "Dolgu"), None, ACCENT).changed() {
                *fill = if has_fill {
                    Some(Rgb(1.0, 0.9, 0.5))
                } else {
                    None
                };
            }
            if let Some(f) = fill {
                let mut c = [
                    (f.0 * 255.0) as u8,
                    (f.1 * 255.0) as u8,
                    (f.2 * 255.0) as u8,
                ];
                if theme::swatch(ui, &mut c).changed() {
                    *f = rgb(c);
                }
            }
        }
        Element::Line {
            width,
            color,
            arrow,
            ..
        } => {
            ui.add(egui::Slider::new(width, 0.5..=20.0).text(t("Line width", "Çizgi kalınlığı")));
            let mut c = [
                (color.0 * 255.0) as u8,
                (color.1 * 255.0) as u8,
                (color.2 * 255.0) as u8,
            ];
            if theme::swatch(ui, &mut c).changed() {
                *color = rgb(c);
            }
            theme::check(ui, arrow, t("Arrow head", "Ok ucu"), None, ACCENT);
        }
        Element::Image { .. } => {
            ui.small(t(
                "Drag the corner handle to resize.",
                "Boyutlandırmak için köşe tutamağını sürükle.",
            ));
        }
    }
    let _ = is_tr();
}

pub fn start_save(app: &mut App, ctx: &egui::Context, tool: Tool, file: crate::app::InputFile) {
    let info = crate::tools::info(tool);
    let id = info.id;
    let elements = app.editor.elements.clone();
    let fields = app.editor.fields.clone();
    let values: Vec<(String, FieldValue)> = app
        .editor
        .values
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let stem = file
        .name
        .rsplit_once('.')
        .map(|(s, _)| s.to_string())
        .unwrap_or(file.name.clone());
    app.output = None;
    app.task = Some(Task::spawn(id, ctx, move |job| {
        let mut doc = sayfix_core::pdf::open(&file.bytes, file.pw().as_deref())?;
        let areas = sayfix_core::edit::redactions(&elements);
        let suffix = match tool {
            Tool::MakeFillable => {
                sayfix_core::forms::create_fields(&mut doc, &fields)?;
                "fillable"
            }
            Tool::Sign => {
                sayfix_core::edit::apply(
                    &mut doc,
                    &Edits {
                        elements,
                        form_values: Vec::new(),
                    },
                    job,
                )?;
                "signed"
            }
            _ => {
                sayfix_core::edit::apply(
                    &mut doc,
                    &Edits {
                        elements,
                        form_values: values,
                    },
                    job,
                )?;
                "edited"
            }
        };
        let mut bytes = sayfix_core::pdf::save(&mut doc)?;
        let mut suffix = suffix;
        let mut message = None;
        if tool == Tool::Edit && !areas.is_empty() {
            // After the other edits, so anything drawn under a mark goes too.
            let (redacted, report) = sayfix_core::redact::redact(
                &bytes,
                None,
                &areas,
                sayfix_core::redact::Options::default(),
                job,
            )?;
            bytes = redacted;
            suffix = "redacted";
            let pages = report
                .pages
                .iter()
                .map(|p| (p + 1).to_string())
                .collect::<Vec<_>>()
                .join(", ");
            message = Some(if report.searchable {
                format!(
                    "{} {pages}. {}",
                    t("Redacted pages:", "Sansürlenen sayfalar:"),
                    t(
                        "They were turned into images, so the hidden text is gone from the file. The rest of each page was read with OCR and can still be searched.",
                        "Bu sayfalar resme dönüştürüldü; gizlenen metin dosyadan tamamen silindi. Sayfaların geri kalanı OCR ile okundu, aranabilir.",
                    )
                )
            } else {
                format!(
                    "{} {pages}. {}",
                    t("Redacted pages:", "Sansürlenen sayfalar:"),
                    t(
                        "They were turned into images, so the hidden text is gone from the file. Text on these pages can no longer be selected or searched.",
                        "Bu sayfalar resme dönüştürüldü; gizlenen metin dosyadan tamamen silindi. Bu sayfalardaki metin artık seçilemez ve aranamaz.",
                    )
                )
            });
        }
        Ok(Output {
            files: vec![(format!("{stem}-{suffix}.pdf"), bytes)],
            message,
            report: None,
            tool: id,
        })
    }));
}
