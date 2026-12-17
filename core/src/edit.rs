// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Edit PDF and Sign PDF: add text, images, rectangles, ellipses, lines and
//! arrows; retype existing text; fill form fields.
//!
//! Coordinates are visual points with the origin at the top-left of the
//! displayed page (y grows downwards), the same space the viewer uses.
//!
//! Retyping existing text covers the original line with a rectangle in the
//! background colour and writes the new text in the embedded font. The
//! original glyphs stay in the content stream underneath (hidden), so text
//! extraction may still find the old words; this is reported in the UI.

use crate::draw::{Canvas, Rgb};
use crate::error::{Error, Result};
use crate::fonts::{Face, FontSet};
use crate::forms::FieldValue;
use crate::job::Job;
use crate::pdf;
use lopdf::Document;

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Element {
    Text {
        x: f32,
        y: f32,
        size: f32,
        color: Rgb,
        bold: bool,
        text: String,
    },
    Image {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        data: Vec<u8>,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        stroke: Option<Rgb>,
        fill: Option<Rgb>,
        width: f32,
        opacity: f32,
    },
    Ellipse {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        stroke: Option<Rgb>,
        fill: Option<Rgb>,
        width: f32,
        opacity: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Rgb,
        width: f32,
        arrow: bool,
    },
    /// Marks (x, y, w, h) for redaction. [`apply`] leaves it alone: the
    /// caller passes these areas to [`crate::redact::redact`] after saving.
    Redact { x: f32, y: f32, w: f32, h: f32 },
    /// Covers (x, y, w, h) with `background` and writes `text` there.
    Retype {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        background: Rgb,
        size: f32,
        color: Rgb,
        bold: bool,
        text: String,
    },
}

impl Element {
    /// Bounding box (x, y, w, h) in visual top-left coordinates.
    pub fn bounds(&self, measure: &mut crate::layout::Measure) -> (f32, f32, f32, f32) {
        match self {
            Element::Text {
                x,
                y,
                size,
                bold,
                text,
                ..
            } => {
                let style = crate::layout::Style::new(
                    if *bold { Face::Bold } else { Face::Regular },
                    *size,
                );
                let lines: Vec<&str> = text.split('\n').collect();
                let w = lines
                    .iter()
                    .map(|l| measure.width(l, style))
                    .fold(0.0, f32::max);
                (*x, *y, w.max(4.0), size * 1.25 * lines.len() as f32)
            }
            Element::Image { x, y, w, h, .. }
            | Element::Rect { x, y, w, h, .. }
            | Element::Ellipse { x, y, w, h, .. }
            | Element::Retype { x, y, w, h, .. }
            | Element::Redact { x, y, w, h } => (*x, *y, *w, *h),
            Element::Line { x1, y1, x2, y2, .. } => (
                x1.min(*x2),
                y1.min(*y2),
                (x2 - x1).abs().max(1.0),
                (y2 - y1).abs().max(1.0),
            ),
        }
    }

    /// Moves the element by (dx, dy).
    pub fn translate(&mut self, dx: f32, dy: f32) {
        match self {
            Element::Text { x, y, .. }
            | Element::Image { x, y, .. }
            | Element::Rect { x, y, .. }
            | Element::Ellipse { x, y, .. }
            | Element::Retype { x, y, .. }
            | Element::Redact { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
            Element::Line { x1, y1, x2, y2, .. } => {
                *x1 += dx;
                *x2 += dx;
                *y1 += dy;
                *y2 += dy;
            }
        }
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Edits {
    /// (page index, element)
    pub elements: Vec<(usize, Element)>,
    pub form_values: Vec<(String, FieldValue)>,
}

fn draw_element(
    canvas: &mut Canvas,
    doc: &mut Document,
    fonts: &mut FontSet,
    element: &Element,
) -> Result<()> {
    let h = canvas.height();
    match element {
        Element::Redact { .. } => {}
        Element::Text {
            x,
            y,
            size,
            color,
            bold,
            text,
        } => {
            let size = size.clamp(2.0, 400.0);
            let font = fonts.get(doc, if *bold { Face::Bold } else { Face::Regular })?;
            let ascent = font.metrics.ascent(size);
            for (i, line) in text.split('\n').enumerate() {
                let baseline = h - y - ascent - i as f32 * size * 1.25;
                canvas.text(doc, font, line, *x, baseline, size, *color, 0.0, 1.0);
            }
        }
        Element::Image {
            x,
            y,
            w,
            h: ih,
            data,
        } => {
            let embedded = crate::images::embed_bytes(doc, data)?;
            canvas.image(doc, embedded.id, *x, h - y - ih, *w, *ih, 1.0);
        }
        Element::Rect {
            x,
            y,
            w,
            h: rh,
            stroke,
            fill,
            width,
            opacity,
        } => {
            canvas.rect(
                doc,
                *x,
                h - y - rh,
                *w,
                *rh,
                stroke.map(|c| (c, *width)),
                *fill,
                *opacity,
            );
        }
        Element::Ellipse {
            x,
            y,
            w,
            h: eh,
            stroke,
            fill,
            width,
            opacity,
        } => {
            canvas.ellipse(
                doc,
                *x,
                h - y - eh,
                *w,
                *eh,
                stroke.map(|c| (c, *width)),
                *fill,
                *opacity,
            );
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
            canvas.line(doc, *x1, h - y1, *x2, h - y2, *color, *width, 1.0, *arrow);
        }
        Element::Retype {
            x,
            y,
            w,
            h: rh,
            background,
            size,
            color,
            bold,
            text,
        } => {
            // Cover a little more than the box to hide anti-aliased edges.
            canvas.rect(
                doc,
                x - 1.0,
                h - y - rh - 1.0,
                w + 2.0,
                rh + 2.0,
                None,
                Some(*background),
                1.0,
            );
            let size = size.clamp(2.0, 400.0);
            let font = fonts.get(doc, if *bold { Face::Bold } else { Face::Regular })?;
            let ascent = font.metrics.ascent(size);
            let descent = font.metrics.descent(size);
            let baseline = h - y - rh + ((rh - ascent - descent) / 2.0).max(0.0) + descent;
            canvas.text(doc, font, text, *x, baseline, size, *color, 0.0, 1.0);
        }
    }
    Ok(())
}

/// Applies edits to a document.
pub fn apply(doc: &mut Document, edits: &Edits, job: &Job) -> Result<()> {
    let pages = pdf::page_ids(doc);
    if !edits.form_values.is_empty() {
        crate::forms::fill(doc, &edits.form_values)?;
    }
    let mut fonts = FontSet::new();
    let mut by_page: Vec<Vec<&Element>> = vec![Vec::new(); pages.len()];
    for (page, element) in &edits.elements {
        by_page
            .get_mut(*page)
            .ok_or_else(|| Error::invalid(format!("page {} does not exist", page + 1)))?
            .push(element);
    }
    let total = by_page.len();
    for (index, elements) in by_page.into_iter().enumerate() {
        job.check()?;
        if elements.is_empty() {
            continue;
        }
        let mut canvas = Canvas::new(doc, pages[index]);
        for element in elements {
            draw_element(&mut canvas, doc, &mut fonts, element)?;
        }
        canvas.commit(doc)?;
        job.step(index + 1, total, 0.0, 0.95);
    }
    fonts.finish(doc)
}

/// The redaction marks among the elements, as areas for [`crate::redact::redact`].
pub fn redactions(elements: &[(usize, Element)]) -> Vec<crate::redact::Area> {
    elements
        .iter()
        .filter_map(|(page, e)| match e {
            Element::Redact { x, y, w, h } => Some(crate::redact::Area {
                page: *page,
                x: *x,
                y: *y,
                w: *w,
                h: *h,
            }),
            _ => None,
        })
        .collect()
}
