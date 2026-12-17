// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! The "bold & vivid" visual system (see CONTRIBUTING.md): palette, category
//! colours, fonts, egui style, SVG icons and shared widgets.

use crate::raster::rasterize;
use crate::tools::{Category, Tool};
use egui::{
    Color32, CornerRadius, FontFamily, FontId, Pos2, Rect, Response, RichText, Sense, Shape,
    Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::collections::HashMap;
use std::sync::Arc;

pub const INK: Color32 = Color32::from_rgb(0x15, 0x17, 0x2B);
pub const PAPER: Color32 = Color32::WHITE;

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub ground: Color32,
    pub surface: Color32,
    pub well: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub strong: Color32,
    pub focus: Color32,
}

pub const LIGHT: Palette = Palette {
    dark: false,
    ground: Color32::from_rgb(0xEE, 0xF1, 0xF8),
    surface: PAPER,
    well: Color32::from_rgb(0xE4, 0xE8, 0xF3),
    text: INK,
    muted: Color32::from_rgb(0x56, 0x5B, 0x7C),
    line: Color32::from_rgb(0xD3, 0xD8, 0xE8),
    strong: INK,
    focus: Color32::from_rgb(0x2D, 0x5B, 0xFF),
};

pub const DARK: Palette = Palette {
    dark: true,
    ground: Color32::from_rgb(0x12, 0x14, 0x2A),
    surface: Color32::from_rgb(0x1C, 0x20, 0x40),
    well: Color32::from_rgb(0x26, 0x2B, 0x52),
    text: Color32::from_rgb(0xEE, 0xF0, 0xFA),
    muted: Color32::from_rgb(0xA9, 0xAF, 0xD2),
    line: Color32::from_rgb(0x35, 0x3B, 0x69),
    strong: Color32::from_rgb(0x4A, 0x51, 0x90),
    focus: Color32::from_rgb(0xFF, 0xC3, 0x4D),
};

pub fn palette(ui: &Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

/// Category colour. Text on it is always [`INK`] (AA in both themes).
pub fn cat(category: Category, dark: bool) -> Color32 {
    let (l, d) = match category {
        Category::Edit => ((0x4D, 0x82, 0xFF), (0x7A, 0xA2, 0xFF)),
        Category::Convert => ((0xFF, 0xB2, 0x24), (0xFF, 0xC3, 0x4D)),
        Category::Optimize => ((0x27, 0xC7, 0x95), (0x45, 0xD9, 0xA8)),
        Category::Secure => ((0xA5, 0x86, 0xFF), (0xB9, 0xA1, 0xFF)),
        Category::Create => ((0xFF, 0x6B, 0x8E), (0xFF, 0x8A, 0xA8)),
    };
    let (r, g, b) = if dark { d } else { l };
    Color32::from_rgb(r, g, b)
}

pub fn tool_color(tool: Tool, dark: bool) -> Color32 {
    cat(crate::tools::info(tool).category, dark)
}

/// Light tint of a category colour for alert/selection backgrounds.
pub fn tint(c: Color32, amount: f32) -> Color32 {
    let mix = |v: u8| (v as f32 + (255.0 - v as f32) * (1.0 - amount)) as u8;
    Color32::from_rgb(mix(c.r()), mix(c.g()), mix(c.b()))
}

// ------------------------------------------------------------------ fonts

static BRIC_L: &[u8] = include_bytes!("../../assets/fonts/ui/Bricolage-800-latin.ttf");
static BRIC_X: &[u8] = include_bytes!("../../assets/fonts/ui/Bricolage-800-latin-ext.ttf");
static ATK4_L: &[u8] = include_bytes!("../../assets/fonts/ui/Atkinson-400-latin.ttf");
static ATK4_X: &[u8] = include_bytes!("../../assets/fonts/ui/Atkinson-400-latin-ext.ttf");
static ATK7_L: &[u8] = include_bytes!("../../assets/fonts/ui/Atkinson-700-latin.ttf");
static ATK7_X: &[u8] = include_bytes!("../../assets/fonts/ui/Atkinson-700-latin-ext.ttf");
static DEJAVU: &[u8] = include_bytes!("../../assets/fonts/DejaVuSans.ttf");

pub fn display() -> FontFamily {
    FontFamily::Name("display".into())
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for (name, data) in [
        ("bric-l", BRIC_L),
        ("bric-x", BRIC_X),
        ("atk4-l", ATK4_L),
        ("atk4-x", ATK4_X),
        ("atk7-l", ATK7_L),
        ("atk7-x", ATK7_X),
        ("dejavu", DEJAVU),
        ("noto", sayfix_core::fonts::NOTO_REGULAR),
        ("noto-bold", sayfix_core::fonts::NOTO_BOLD),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(egui::FontData::from_static(data)));
    }
    let emoji: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let chain = |first: &[&str], fallback: &[&str]| -> Vec<String> {
        first
            .iter()
            .map(|s| s.to_string())
            .chain(fallback.iter().map(|s| s.to_string()))
            .chain(emoji.iter().cloned())
            .collect()
    };
    fonts.families.insert(
        FontFamily::Proportional,
        chain(&["atk4-l", "atk4-x"], &["noto", "dejavu"]),
    );
    fonts.families.insert(
        bold(),
        chain(&["atk7-l", "atk7-x"], &["noto-bold", "dejavu"]),
    );
    fonts.families.insert(
        display(),
        chain(&["bric-l", "bric-x"], &["noto-bold", "dejavu"]),
    );
    if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
        list.push("noto".into());
        list.push("dejavu".into());
    }
    ctx.set_fonts(fonts);
}

pub fn h(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text.into()).family(display()).size(size)
}

pub fn b(text: impl Into<String>) -> RichText {
    RichText::new(text.into()).family(bold())
}

// ------------------------------------------------------------------ style

pub fn style_for(style: &mut egui::Style, p: Palette) {
    let v = &mut style.visuals;
    v.dark_mode = p.dark;
    v.panel_fill = p.ground;
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(2.0, p.strong);
    v.window_corner_radius = CornerRadius::same(18);
    v.extreme_bg_color = p.surface;
    v.faint_bg_color = p.well;
    v.override_text_color = Some(p.text);
    v.hyperlink_color = p.focus;
    v.selection.bg_fill = if p.dark {
        Color32::from_rgb(0x3A, 0x4A, 0x99)
    } else {
        Color32::from_rgb(0xC9, 0xD8, 0xFF)
    };
    v.selection.stroke = Stroke::new(2.0, p.focus);
    v.text_cursor.stroke = Stroke::new(2.0, p.text);
    let radius = CornerRadius::same(10);
    for (w, fill, stroke) in [
        (
            &mut v.widgets.noninteractive,
            p.surface,
            Stroke::new(1.0, p.line),
        ),
        (&mut v.widgets.inactive, p.surface, Stroke::new(2.0, p.line)),
        (&mut v.widgets.hovered, p.well, Stroke::new(2.0, p.strong)),
        (&mut v.widgets.active, p.well, Stroke::new(2.0, p.strong)),
        (&mut v.widgets.open, p.well, Stroke::new(2.0, p.strong)),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = stroke;
        w.corner_radius = radius;
        w.fg_stroke = Stroke::new(1.5, p.text);
        w.expansion = 0.0;
    }
    // Slider rails and radio/check backgrounds use `bg_fill`, buttons `weak_bg_fill`.
    v.widgets.inactive.bg_fill = p.line;
    v.slider_trailing_fill = true;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 90 } else { 40 }),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 16,
        spread: 0,
        color: Color32::from_black_alpha(if p.dark { 90 } else { 30 }),
    };
    v.menu_corner_radius = CornerRadius::same(12);
    let s = &mut style.spacing;
    s.item_spacing = vec2(8.0, 8.0);
    s.button_padding = vec2(14.0, 8.0);
    s.interact_size = vec2(32.0, 32.0);
    s.combo_height = 300.0;
    s.window_margin = egui::Margin::same(20);
    s.menu_margin = egui::Margin::same(14);
    s.icon_width = 20.0;
    s.icon_width_inner = 10.0;
    s.icon_spacing = 8.0;
    use egui::TextStyle::*;
    style.text_styles = [
        (Heading, FontId::new(22.0, display())),
        (Body, FontId::new(15.0, FontFamily::Proportional)),
        (Button, FontId::new(15.0, bold())),
        (Small, FontId::new(12.5, FontFamily::Proportional)),
        (Monospace, FontId::new(13.5, FontFamily::Monospace)),
    ]
    .into();
}

pub fn apply(ctx: &egui::Context, scale: f32) {
    ctx.style_mut_of(egui::Theme::Light, |s| style_for(s, LIGHT));
    ctx.style_mut_of(egui::Theme::Dark, |s| style_for(s, DARK));
    ctx.set_zoom_factor(scale);
}

// ------------------------------------------------------------------ icons

macro_rules! icons {
    ($($id:literal),* $(,)?) => {
        &[$(($id, include_bytes!(concat!("../../design/icons/", $id, ".svg")) as &[u8])),*]
    };
}

static SVG: &[(&str, &[u8])] = icons!(
    "app-icon",
    "view",
    "merge",
    "split",
    "edit",
    "make-fillable",
    "sign",
    "watermark",
    "delete-pages",
    "page-numbers",
    "reorder",
    "rotate",
    "extract-pages",
    "crop",
    "header-footer",
    "make-pdf",
    "image-to-pdf",
    "pdf-to-image",
    "pdf-to-word",
    "word-to-pdf",
    "excel-to-pdf",
    "powerpoint-to-pdf",
    "extract-text",
    "extract-images",
    "compress",
    "flatten",
    "repair",
    "compare",
    "remove-blank",
    "batch",
    "verify-signatures",
    "protect",
    "unlock",
    "metadata",
    "remove-metadata",
    "remove-annotations",
    "sanitize",
    "invoice",
    "receipt",
    "quote",
);

pub fn app_icon_rgba(px: u32) -> Option<Vec<u8>> {
    SVG.iter()
        .find(|(n, _)| *n == "app-icon")
        .and_then(|(_, s)| rasterize(s, px))
}

#[derive(Default)]
pub struct Icons {
    cache: HashMap<(&'static str, u32), egui::TextureHandle>,
}

impl Icons {
    pub fn get(&mut self, ctx: &egui::Context, id: &str, size: f32) -> Option<egui::TextureHandle> {
        let (name, svg) = SVG.iter().find(|(n, _)| *n == id)?;
        let px = ((size * ctx.pixels_per_point()).round() as u32).clamp(8, 512);
        if let Some(t) = self.cache.get(&(*name, px)) {
            return Some(t.clone());
        }
        let data = rasterize(svg, px)?;
        let image = egui::ColorImage::from_rgba_unmultiplied([px as usize, px as usize], &data);
        let tex = ctx.load_texture(
            format!("icon-{name}-{px}"),
            image,
            egui::TextureOptions::LINEAR,
        );
        self.cache.insert((*name, px), tex.clone());
        Some(tex)
    }

    /// Paints an icon into `rect`.
    pub fn paint(&mut self, ui: &Ui, id: &str, rect: Rect) {
        if let Some(t) = self.get(ui.ctx(), id, rect.width()) {
            ui.painter().image(
                t.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
    }

    pub fn show(&mut self, ui: &mut Ui, id: &str, size: f32) -> Response {
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        self.paint(ui, id, rect);
        r
    }
}

// ------------------------------------------------------------------ widgets

/// The bold block: surface fill and a 2 px border in the strong colour.
pub fn block(p: Palette, radius: u8) -> egui::Frame {
    egui::Frame::new()
        .fill(p.surface)
        .stroke(Stroke::new(2.0, p.strong))
        .corner_radius(radius)
        .inner_margin(16)
}

fn focus_ring(ui: &Ui, r: &Response, rect: Rect, radius: f32) {
    if r.has_focus() {
        let p = palette(ui);
        ui.painter().rect_stroke(
            rect.expand(3.0),
            radius + 3.0,
            Stroke::new(3.0, p.focus),
            StrokeKind::Outside,
        );
    }
}

/// Primary action: pill, category colour, ink text and border.
pub fn primary(ui: &mut Ui, text: &str, color: Color32, width: f32, height: f32) -> Response {
    let (rect, r) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let fill = if r.is_pointer_button_down_on() {
        tint(color, 0.8)
    } else if r.hovered() {
        tint(color, 0.9)
    } else {
        color
    };
    ui.painter().rect(
        rect,
        height / 2.0,
        fill,
        Stroke::new(2.0, INK),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::new(16.5, bold()),
        INK,
    );
    focus_ring(ui, &r, rect, height / 2.0);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Ink pill (secondary call to action that must stand out).
pub fn ink_button(ui: &mut Ui, text: &str) -> Response {
    let p = palette(ui);
    let (bg, fg) = if p.dark { (p.text, INK) } else { (INK, PAPER) };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), FontId::new(15.0, bold()), fg);
    let size = vec2(galley.size().x + 40.0, 40.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    ui.painter().rect_filled(
        rect,
        20.0,
        if r.hovered() {
            bg.gamma_multiply(0.85)
        } else {
            bg
        },
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, fg);
    focus_ring(ui, &r, rect, 20.0);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Square icon-only button (40 px) with a symbol glyph.
pub fn icon_button(ui: &mut Ui, glyph: &str, tip: &str) -> Response {
    let p = palette(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
    ui.painter().rect(
        rect,
        10.0,
        if r.hovered() {
            p.well
        } else {
            Color32::TRANSPARENT
        },
        Stroke::new(2.0, if r.hovered() { p.strong } else { p.line }),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        glyph,
        FontId::new(18.0, FontFamily::Proportional),
        p.text,
    );
    focus_ring(ui, &r, rect, 10.0);
    r.on_hover_text(tip)
}

/// A tool row: icon tile + name, 40 px tall, hover and keyboard focus visible.
pub fn tool_row(
    ui: &mut Ui,
    icons: &mut Icons,
    id: &str,
    label: &str,
    width: f32,
    height: f32,
) -> Response {
    let p = palette(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    if r.hovered() || r.has_focus() {
        ui.painter().rect_filled(rect, 10.0, p.well);
    }
    let icon = Rect::from_min_size(
        pos2(rect.min.x + 8.0, rect.center().y - 12.0),
        Vec2::splat(24.0),
    );
    icons.paint(ui, id, icon);
    let font = FontId::new(14.5, bold());
    let max = rect.max.x - icon.max.x - 14.0;
    let galley = ui.painter().layout(label.to_string(), font, p.text, max);
    ui.painter().galley(
        pos2(icon.max.x + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        p.text,
    );
    if r.has_focus() {
        ui.painter().rect_stroke(
            rect.shrink(1.5),
            9.0,
            Stroke::new(3.0, p.focus),
            StrokeKind::Inside,
        );
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Lane header shape: a category-coloured band with rounded top corners.
pub fn band(ui: &mut Ui, color: Color32, radius: u8, add: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(color)
        .corner_radius(CornerRadius {
            nw: radius,
            ne: radius,
            sw: 0,
            se: 0,
        })
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(INK);
            add(ui);
        });
}

/// Dashed rounded rectangle (egui has no dashed rect): the outline is
/// sampled, corners included, and drawn as one dashed polyline.
pub fn dashed_rect(painter: &egui::Painter, rect: Rect, radius: f32, color: Color32, width: f32) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut pts = Vec::new();
    for (c, start) in [
        (pos2(rect.max.x - r, rect.min.y + r), -90.0f32),
        (pos2(rect.max.x - r, rect.max.y - r), 0.0),
        (pos2(rect.min.x + r, rect.max.y - r), 90.0),
        (pos2(rect.min.x + r, rect.min.y + r), 180.0),
    ] {
        for i in 0..=8 {
            let (s, k) = (start + 90.0 * i as f32 / 8.0).to_radians().sin_cos();
            pts.push(pos2(c.x + r * k, c.y + r * s));
        }
    }
    pts.push(pts[0]);
    painter.extend(Shape::dashed_line(
        &pts,
        Stroke::new(width, color),
        8.0,
        6.0,
    ));
}

/// Full-width secondary pill with centred text.
pub fn ghost(ui: &mut Ui, text: &str, width: f32, height: f32) -> Response {
    let p = palette(ui);
    let (rect, r) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let edge = if r.hovered() { p.text } else { p.strong };
    ui.painter().rect(
        rect,
        height / 2.0,
        if r.hovered() { p.well } else { p.surface },
        Stroke::new(2.0, edge),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::new(15.0, bold()),
        p.text,
    );
    focus_ring(ui, &r, rect, height / 2.0);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// 2 px rule along the bottom of a panel.
pub fn bottom_rule(ui: &Ui, rect: Rect, color: Color32) {
    ui.painter().rect_filled(
        Rect::from_min_max(pos2(rect.min.x, rect.max.y - 2.0), rect.max),
        0.0,
        color,
    );
}

/// The signature "sheet stack": category-coloured pages fanned around their
/// bottom-left corner, a white front page with lines and a check.
pub fn fan(painter: &egui::Painter, rect: Rect, dark: bool) {
    let colors = [
        Category::Create,
        Category::Secure,
        Category::Optimize,
        Category::Convert,
        Category::Edit,
    ]
    .map(|c| cat(c, dark));
    let rots = [26.0f32, 15.0, 5.0, -5.0, -14.0];
    // Design space 260x210; the sheet is 94x146 with a 24 px fold.
    let s = (rect.width() / 260.0).min(rect.height() / 210.0);
    let origin = rect.center() - vec2(130.0, 105.0) * s;
    let pt = |x: f32, y: f32| origin + vec2(x, y) * s;
    let pivot = pt(70.0, 186.0);
    let rot = |q: Pos2, deg: f32| -> Pos2 {
        let (sn, cs) = deg.to_radians().sin_cos();
        let d = q - pivot;
        pivot + vec2(d.x * cs - d.y * sn, d.x * sn + d.y * cs)
    };
    let sheet = |deg: f32, fill: Color32| {
        let outline = [
            pt(70.0, 40.0),
            pt(140.0, 40.0),
            pt(164.0, 64.0),
            pt(164.0, 186.0),
            pt(70.0, 186.0),
        ]
        .map(|q| rot(q, deg));
        painter.add(Shape::convex_polygon(
            outline.to_vec(),
            fill,
            Stroke::new(4.0 * s, INK),
        ));
        painter.add(Shape::line(
            [pt(140.0, 40.0), pt(140.0, 64.0), pt(164.0, 64.0)]
                .map(|q| rot(q, deg))
                .to_vec(),
            Stroke::new(4.0 * s, INK),
        ));
    };
    for (c, r) in colors.iter().zip(rots) {
        sheet(r, *c);
    }
    sheet(-24.0, PAPER);
    for (y, x2) in [(82.0, 134.0), (100.0, 146.0), (118.0, 128.0)] {
        painter.line_segment(
            [rot(pt(88.0, y), -24.0), rot(pt(x2, y), -24.0)],
            Stroke::new(5.0 * s, INK),
        );
    }
    painter.add(Shape::line(
        [pt(100.0, 150.0), pt(112.0, 162.0), pt(134.0, 136.0)]
            .map(|q| rot(q, -24.0))
            .to_vec(),
        Stroke::new(6.0 * s, INK),
    ));
}

/// Progress bar: ink outline, category fill.
pub fn progress(ui: &mut Ui, fraction: f32, color: Color32) {
    let p = palette(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    ui.painter()
        .rect(rect, 10.0, p.well, Stroke::NONE, StrokeKind::Inside);
    let w = (rect.width() * fraction.clamp(0.0, 1.0)).max(20.0);
    ui.painter().rect_filled(
        Rect::from_min_size(rect.min, vec2(w, rect.height())),
        10.0,
        color,
    );
    ui.painter()
        .rect_stroke(rect, 10.0, Stroke::new(2.0, INK), StrokeKind::Inside);
}

/// Segmented control. Returns the clicked index.
pub fn segmented(ui: &mut Ui, options: &[&str], selected: usize) -> Option<usize> {
    let p = palette(ui);
    let mut clicked = None;
    egui::Frame::new()
        .stroke(Stroke::new(2.0, if p.dark { p.text } else { INK }))
        .corner_radius(20)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            // Explicit: a right-aligned parent would reverse the options.
            let width: f32 = options
                .iter()
                .map(|o| {
                    ui.painter()
                        .layout_no_wrap(o.to_string(), FontId::new(14.5, bold()), p.text)
                        .size()
                        .x
                        + 32.0
                })
                .sum::<f32>()
                + 3.0 * (options.len() as f32 - 1.0);
            ui.allocate_ui_with_layout(
                vec2(width, 34.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    for (i, o) in options.iter().enumerate() {
                        let galley = ui.painter().layout_no_wrap(
                            o.to_string(),
                            FontId::new(14.5, bold()),
                            p.text,
                        );
                        let (rect, r) = ui.allocate_exact_size(
                            vec2(galley.size().x + 32.0, 34.0),
                            Sense::click(),
                        );
                        let on = i == selected;
                        let (bg, fg) = if on {
                            if p.dark { (p.text, INK) } else { (INK, PAPER) }
                        } else {
                            (Color32::TRANSPARENT, p.text)
                        };
                        ui.painter().rect_filled(
                            rect,
                            17.0,
                            if !on && r.hovered() { p.well } else { bg },
                        );
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            *o,
                            FontId::new(14.5, bold()),
                            fg,
                        );
                        focus_ring(ui, &r, rect, 17.0);
                        if r.clicked() {
                            clicked = Some(i);
                        }
                    }
                },
            );
        });
    clicked
}

/// On/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let p = palette(ui);
    let (rect, mut r) = ui.allocate_exact_size(vec2(56.0, 32.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    let ok = cat(Category::Optimize, p.dark);
    ui.painter().rect(
        rect,
        16.0,
        if *on { ok } else { p.well },
        Stroke::new(2.0, INK),
        StrokeKind::Inside,
    );
    let x = if *on {
        rect.max.x - 16.0
    } else {
        rect.min.x + 16.0
    };
    ui.painter()
        .circle(pos2(x, rect.center().y), 11.0, PAPER, Stroke::new(2.0, INK));
    focus_ring(ui, &r, rect, 16.0);
    r
}

/// Square check box in the brand style.
pub fn check(
    ui: &mut Ui,
    on: &mut bool,
    label: &str,
    hint: Option<&str>,
    color: Color32,
) -> Response {
    let p = palette(ui);

    ui.horizontal(|ui| {
        let (rect, mut r) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
        ui.painter().rect(
            rect.shrink(1.0),
            6.0,
            if *on { color } else { p.surface },
            Stroke::new(2.0, if p.dark && !*on { p.text } else { INK }),
            StrokeKind::Inside,
        );
        if *on {
            ui.painter().add(Shape::line(
                vec![
                    pos2(rect.min.x + 6.0, rect.center().y),
                    pos2(rect.min.x + 10.5, rect.max.y - 7.0),
                    pos2(rect.max.x - 5.5, rect.min.y + 7.0),
                ],
                Stroke::new(2.4, INK),
            ));
        }
        focus_ring(ui, &r, rect, 6.0);
        let text = |ui: &mut Ui| ui.add(egui::Label::new(b(label)).sense(Sense::click()));
        let text = match hint {
            None => text(ui),
            Some(h) => {
                ui.vertical(|ui| {
                    let l = text(ui);
                    ui.label(RichText::new(h).size(13.0).color(p.muted));
                    l
                })
                .inner
            }
        };
        if r.clicked() || text.clicked() {
            *on = !*on;
            r.mark_changed();
        }
        r
    })
    .inner
}

/// Alert card: tinted background, ink border, coloured icon tile.
pub fn alert(
    ui: &mut Ui,
    color: Color32,
    glyph: &str,
    title: &str,
    body: &str,
    add: impl FnOnce(&mut Ui),
) {
    egui::Frame::new()
        .fill(tint(color, 0.35))
        .stroke(Stroke::new(2.0, INK))
        .corner_radius(16)
        .inner_margin(14)
        .show(ui, |ui| {
            ui.visuals_mut().override_text_color = Some(INK);
            // The card is light in both themes, so its buttons must be too:
            // white with an ink outline, never the dark theme's fill.
            let w = &mut ui.visuals_mut().widgets;
            for (state, fill) in [
                (&mut w.inactive, PAPER),
                (&mut w.hovered, tint(color, 0.6)),
                (&mut w.active, tint(color, 0.8)),
            ] {
                state.weak_bg_fill = fill;
                state.bg_fill = fill;
                state.bg_stroke = Stroke::new(2.0, INK);
                state.fg_stroke = Stroke::new(1.5, INK);
            }
            ui.horizontal_top(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                ui.painter()
                    .rect(rect, 12.0, color, Stroke::new(2.0, INK), StrokeKind::Inside);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    glyph,
                    FontId::new(20.0, bold()),
                    INK,
                );
                ui.vertical(|ui| {
                    ui.label(b(title).size(16.0));
                    if !body.is_empty() {
                        ui.label(body);
                    }
                    add(ui);
                });
            });
        });
}

/// Mini page thumbnail with an optional coloured top strip.
pub fn mini_page(ui: &mut Ui, w: f32, h: f32, strip: Option<Color32>) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let painter = ui.painter();
    painter.rect(rect, 3.0, PAPER, Stroke::new(2.0, INK), StrokeKind::Inside);
    if let Some(c) = strip {
        painter.rect_filled(
            Rect::from_min_size(rect.min + vec2(2.0, 2.0), vec2(w - 4.0, 4.0)),
            1.0,
            c,
        );
    }
    for i in 0..3 {
        let y = rect.min.y + 10.0 + i as f32 * 6.0;
        if y > rect.max.y - 4.0 {
            break;
        }
        let x2 = rect.min.x + 5.0 + (w - 10.0) * [0.8, 0.62, 0.44][i];
        painter.line_segment(
            [pos2(rect.min.x + 5.0, y), pos2(x2, y)],
            Stroke::new(2.0, Color32::from_rgb(0xC3, 0xC8, 0xDA)),
        );
    }
}

/// A row with `left` content and `right` content pushed to the right edge,
/// without letting the right-to-left layout grow the row's height.
pub fn split_row(
    ui: &mut Ui,
    height: f32,
    left: impl FnOnce(&mut Ui),
    right: impl FnOnce(&mut Ui),
) {
    ui.horizontal(|ui| {
        ui.set_height(height);
        left(ui);
        let w = ui.available_width();
        ui.allocate_ui_with_layout(
            vec2(w, height),
            egui::Layout::right_to_left(egui::Align::Center),
            right,
        );
    });
}

/// Toggle button: filled with `color` and outlined in ink while on.
pub fn toggle(ui: &mut Ui, on: bool, text: &str, color: Color32) -> Response {
    let p = palette(ui);
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        FontId::new(15.0, bold()),
        if on { INK } else { p.text },
    );
    let (rect, r) = ui.allocate_exact_size(
        vec2((galley.size().x + 22.0).max(38.0), 38.0),
        Sense::click(),
    );
    let fill = if on {
        color
    } else if r.hovered() {
        p.well
    } else {
        p.surface
    };
    ui.painter().rect(
        rect,
        10.0,
        fill,
        Stroke::new(2.0, if on { INK } else { p.line }),
        StrokeKind::Inside,
    );
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, p.text);
    focus_ring(ui, &r, rect, 10.0);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Colour picker button with an outline, so light colours stay visible.
pub fn swatch(ui: &mut Ui, rgb: &mut [u8; 3]) -> Response {
    let r = ui.color_edit_button_srgb(rgb);
    let edge = palette(ui).text;
    ui.painter()
        .rect_stroke(r.rect, 10.0, Stroke::new(2.0, edge), StrokeKind::Inside);
    r
}
