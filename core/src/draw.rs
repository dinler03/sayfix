// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Drawing on pages in *visual* coordinates (points, origin at the bottom-left
//! of the page as displayed, after /Rotate and CropBox).

use crate::error::Result;
use crate::fonts::EmbeddedFont;
use crate::pdf::{self, Visual, fmt};
use lopdf::{Dictionary, Document, Object, ObjectId};

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Rgb(pub f32, pub f32, pub f32);

impl Rgb {
    pub const BLACK: Rgb = Rgb(0.0, 0.0, 0.0);
    pub const WHITE: Rgb = Rgb(1.0, 1.0, 1.0);

    pub fn from_hex(hex: &str) -> Option<Rgb> {
        let h = hex.trim().trim_start_matches('#');
        let full: String = if h.len() == 3 {
            h.chars().flat_map(|c| [c, c]).collect()
        } else {
            h.to_string()
        };
        if full.len() != 6 {
            return None;
        }
        let v = u32::from_str_radix(&full, 16).ok()?;
        Some(Rgb(
            ((v >> 16) & 255) as f32 / 255.0,
            ((v >> 8) & 255) as f32 / 255.0,
            (v & 255) as f32 / 255.0,
        ))
    }

    fn ops(self, stroke: bool) -> String {
        format!(
            "{} {} {} {}",
            fmt(self.0),
            fmt(self.1),
            fmt(self.2),
            if stroke { "RG" } else { "rg" }
        )
    }
}

/// Collects drawing operators for one page and commits them with the
/// resources they need.
pub struct Canvas {
    page: ObjectId,
    pub visual: Visual,
    ops: String,
    fonts: Vec<(String, ObjectId)>,
    gstates: Vec<(String, f32)>,
    xobjects: Vec<(String, ObjectId)>,
}

impl Canvas {
    pub fn new(doc: &Document, page: ObjectId) -> Self {
        let visual = Visual::of(doc, page);
        let m = visual.matrix();
        let ops = format!(
            "q {} {} {} {} {} {} cm\n",
            fmt(m[0]),
            fmt(m[1]),
            fmt(m[2]),
            fmt(m[3]),
            fmt(m[4]),
            fmt(m[5])
        );
        Canvas {
            page,
            visual,
            ops,
            fonts: Vec::new(),
            gstates: Vec::new(),
            xobjects: Vec::new(),
        }
    }

    pub fn width(&self) -> f32 {
        self.visual.width
    }

    pub fn height(&self) -> f32 {
        self.visual.height
    }

    fn font_name(&mut self, doc: &Document, font: &EmbeddedFont) -> String {
        if let Some((name, _)) = self.fonts.iter().find(|(_, id)| *id == font.id()) {
            return name.clone();
        }
        let name = pdf::fresh_name(
            doc,
            self.page,
            b"Font",
            &format!("SyF{}n", self.fonts.len()),
        );
        self.fonts.push((name.clone(), font.id()));
        name
    }

    fn alpha_name(&mut self, doc: &Document, alpha: f32) -> String {
        let alpha = alpha.clamp(0.0, 1.0);
        if let Some((name, _)) = self
            .gstates
            .iter()
            .find(|(_, a)| (*a - alpha).abs() < 0.001)
        {
            return name.clone();
        }
        let name = pdf::fresh_name(
            doc,
            self.page,
            b"ExtGState",
            &format!("SyGs{}n", self.gstates.len()),
        );
        self.gstates.push((name.clone(), alpha));
        name
    }

    pub fn raw(&mut self, ops: &str) {
        self.ops.push_str(ops);
        self.ops.push('\n');
    }

    /// Draws one line of text with its baseline origin at (x, y), rotated
    /// counter-clockwise by `angle` degrees around that origin.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        doc: &Document,
        font: &mut EmbeddedFont,
        text: &str,
        x: f32,
        y: f32,
        size: f32,
        color: Rgb,
        angle: f32,
        alpha: f32,
    ) {
        if text.is_empty() {
            return;
        }
        let name = self.font_name(doc, font);
        let gs = (alpha < 0.999).then(|| self.alpha_name(doc, alpha));
        let (s, c) = angle.to_radians().sin_cos();
        self.ops.push_str("q ");
        if let Some(gs) = gs {
            self.ops.push_str(&format!("/{gs} gs "));
        }
        self.ops.push_str(&format!(
            "{} BT /{name} {} Tf {} {} {} {} {} {} Tm {} ET Q\n",
            color.ops(false),
            fmt(size),
            fmt(c),
            fmt(s),
            fmt(-s),
            fmt(c),
            fmt(x),
            fmt(y),
            font.show(text)
        ));
    }

    /// Invisible text (render mode 3) stretched to `width`: a searchable,
    /// selectable layer over a scanned image.
    #[allow(clippy::too_many_arguments)]
    pub fn invisible_text(
        &mut self,
        doc: &Document,
        font: &mut EmbeddedFont,
        text: &str,
        x: f32,
        baseline: f32,
        size: f32,
        width: f32,
    ) {
        let natural = font.width(text, size);
        if text.trim().is_empty() || natural <= 0.0 || size <= 0.0 {
            return;
        }
        let name = self.font_name(doc, font);
        let scale = (width / natural * 100.0).clamp(10.0, 1000.0);
        self.ops.push_str(&format!(
            "BT 3 Tr /{name} {} Tf {} Tz 1 0 0 1 {} {} Tm {} ET\n",
            fmt(size),
            fmt(scale),
            fmt(x),
            fmt(baseline),
            font.show(text)
        ));
    }

    fn style(
        &mut self,
        doc: &Document,
        stroke: Option<(Rgb, f32)>,
        fill: Option<Rgb>,
        alpha: f32,
    ) -> &'static str {
        if alpha < 0.999 {
            let gs = self.alpha_name(doc, alpha);
            self.ops.push_str(&format!("/{gs} gs "));
        }
        if let Some((color, width)) = stroke {
            self.ops
                .push_str(&format!("{} {} w ", color.ops(true), fmt(width.max(0.0))));
        }
        if let Some(color) = fill {
            self.ops.push_str(&format!("{} ", color.ops(false)));
        }
        match (stroke.is_some(), fill.is_some()) {
            (true, true) => "B",
            (true, false) => "S",
            (false, true) => "f",
            (false, false) => "n",
        }
    }

    pub fn rect(
        &mut self,
        doc: &Document,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        stroke: Option<(Rgb, f32)>,
        fill: Option<Rgb>,
        alpha: f32,
    ) {
        self.ops.push_str("q ");
        let paint = self.style(doc, stroke, fill, alpha);
        self.ops.push_str(&format!(
            "{} {} {} {} re {paint} Q\n",
            fmt(x),
            fmt(y),
            fmt(w),
            fmt(h)
        ));
    }

    pub fn ellipse(
        &mut self,
        doc: &Document,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        stroke: Option<(Rgb, f32)>,
        fill: Option<Rgb>,
        alpha: f32,
    ) {
        const K: f32 = 0.552_284_8;
        let (rx, ry) = (w / 2.0, h / 2.0);
        let (cx, cy) = (x + rx, y + ry);
        self.ops.push_str("q ");
        let paint = self.style(doc, stroke, fill, alpha);
        let p = |a: f32, b: f32| format!("{} {}", fmt(a), fmt(b));
        self.ops.push_str(&format!(
            "{} m {} {} {} c {} {} {} c {} {} {} c {} {} {} c h {paint} Q\n",
            p(cx + rx, cy),
            p(cx + rx, cy + ry * K),
            p(cx + rx * K, cy + ry),
            p(cx, cy + ry),
            p(cx - rx * K, cy + ry),
            p(cx - rx, cy + ry * K),
            p(cx - rx, cy),
            p(cx - rx, cy - ry * K),
            p(cx - rx * K, cy - ry),
            p(cx, cy - ry),
            p(cx + rx * K, cy - ry),
            p(cx + rx, cy - ry * K),
            p(cx + rx, cy),
        ));
    }

    pub fn line(
        &mut self,
        doc: &Document,
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Rgb,
        width: f32,
        alpha: f32,
        arrow: bool,
    ) {
        self.ops.push_str("q 1 J ");
        if arrow {
            self.ops.push_str(&format!("{} ", color.ops(false)));
        }
        let paint = self.style(doc, Some((color, width)), None, alpha);
        self.ops.push_str(&format!(
            "{} {} m {} {} l {paint}",
            fmt(x1),
            fmt(y1),
            fmt(x2),
            fmt(y2)
        ));
        if arrow {
            let angle = (y2 - y1).atan2(x2 - x1);
            let len = (width * 4.0).max(8.0);
            let spread = 0.45f32;
            let a = (
                x2 - len * (angle - spread).cos(),
                y2 - len * (angle - spread).sin(),
            );
            let b = (
                x2 - len * (angle + spread).cos(),
                y2 - len * (angle + spread).sin(),
            );
            self.ops.push_str(&format!(
                " {} {} m {} {} l {} {} l h f",
                fmt(x2),
                fmt(y2),
                fmt(a.0),
                fmt(a.1),
                fmt(b.0),
                fmt(b.1)
            ));
        }
        self.ops.push_str(" Q\n");
    }

    /// Places an image XObject in the box (x, y, w, h).
    pub fn image(
        &mut self,
        doc: &Document,
        xobject: ObjectId,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        alpha: f32,
    ) {
        let name = match self.xobjects.iter().find(|(_, id)| *id == xobject) {
            Some((name, _)) => name.clone(),
            None => {
                let name = pdf::fresh_name(
                    doc,
                    self.page,
                    b"XObject",
                    &format!("SyIm{}n", self.xobjects.len()),
                );
                self.xobjects.push((name.clone(), xobject));
                name
            }
        };
        self.ops.push_str("q ");
        if alpha < 0.999 {
            let gs = self.alpha_name(doc, alpha);
            self.ops.push_str(&format!("/{gs} gs "));
        }
        self.ops.push_str(&format!(
            "{} 0 0 {} {} {} cm /{name} Do Q\n",
            fmt(w),
            fmt(h),
            fmt(x),
            fmt(y)
        ));
    }

    /// Writes the operators and resources into the page.
    pub fn commit(mut self, doc: &mut Document) -> Result<()> {
        self.ops.push_str("Q\n");
        for (name, id) in &self.fonts {
            pdf::add_resource(doc, self.page, "Font", name, Object::Reference(*id))?;
        }
        for (name, alpha) in &self.gstates {
            let mut gs = Dictionary::new();
            gs.set("Type", Object::Name(b"ExtGState".to_vec()));
            gs.set("ca", *alpha);
            gs.set("CA", *alpha);
            let id = doc.add_object(gs);
            pdf::add_resource(doc, self.page, "ExtGState", name, Object::Reference(id))?;
        }
        for (name, id) in &self.xobjects {
            pdf::add_resource(doc, self.page, "XObject", name, Object::Reference(*id))?;
        }
        pdf::append_content(doc, self.page, self.ops.into_bytes())
    }
}
