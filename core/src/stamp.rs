// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Watermark, page numbers, header & footer.

use crate::draw::{Canvas, Rgb};
use crate::error::{Error, Result};
use crate::fonts::{Face, FontSet};
use crate::job::Job;
use crate::pagesel;
use crate::pdf;
use lopdf::Document;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WatermarkOptions {
    pub text: String,
    pub size: f32,
    /// 0.05–1.0
    pub opacity: f32,
    /// Degrees, counter-clockwise, -90..=90.
    pub rotation: f32,
    pub color: Rgb,
    /// Centre as fractions of the visual page (x from left, y from bottom).
    pub x: f32,
    pub y: f32,
    pub pages: String,
}

impl Default for WatermarkOptions {
    fn default() -> Self {
        WatermarkOptions {
            text: String::new(),
            size: 50.0,
            opacity: 0.3,
            rotation: 45.0,
            color: Rgb(0.0, 0.0, 0.0),
            x: 0.5,
            y: 0.5,
            pages: String::new(),
        }
    }
}

pub fn watermark(doc: &mut Document, options: &WatermarkOptions, job: &Job) -> Result<()> {
    let text = options.text.trim().replace(['\n', '\r'], " ");
    if text.is_empty() {
        return Err(Error::invalid("enter the watermark text"));
    }
    let opacity = if options.opacity.is_finite() {
        options.opacity.clamp(0.05, 1.0)
    } else {
        0.3
    };
    let angle = if options.rotation.is_finite() {
        options.rotation.clamp(-90.0, 90.0)
    } else {
        45.0
    };
    let base_size = if options.size.is_finite() {
        options.size.clamp(6.0, 300.0)
    } else {
        50.0
    };
    let ids = pdf::page_ids(doc);
    let selection = pagesel::parse(&options.pages, ids.len())?;
    let mut fonts = FontSet::new();
    for (n, &index) in selection.iter().enumerate() {
        job.check()?;
        let page = ids[index];
        let mut canvas = Canvas::new(doc, page);
        let (w, h) = (canvas.width(), canvas.height());
        let font = fonts.get(doc, Face::Bold)?;
        let mut size = base_size;
        let limit = 0.95 * (w * w + h * h).sqrt();
        let mut tw = font.width(&text, size);
        if tw > limit {
            size *= limit / tw;
            tw = font.width(&text, size);
        }
        let th = font.metrics.ascent(size) * 0.72;
        let (s, c) = angle.to_radians().sin_cos();
        let (cx, cy) = (w * options.x.clamp(0.0, 1.0), h * options.y.clamp(0.0, 1.0));
        let ox = cx - c * tw / 2.0 + s * th / 2.0;
        let oy = cy - s * tw / 2.0 - c * th / 2.0;
        canvas.text(
            doc,
            font,
            &text,
            ox,
            oy,
            size,
            options.color,
            angle,
            opacity,
        );
        canvas.commit(doc)?;
        job.step(n + 1, selection.len(), 0.0, 0.95);
    }
    fonts.finish(doc)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PageNumberOptions {
    /// `{n}` = page number, `{total}` = page count.
    pub format: String,
    pub size: f32,
    /// Centre x as a fraction of width; baseline y as fraction of height from the bottom.
    pub x: f32,
    pub y: f32,
    pub first_page: usize,
    pub last_page: usize,
    /// Number shown on the first numbered page.
    pub start_at: usize,
}

impl Default for PageNumberOptions {
    fn default() -> Self {
        PageNumberOptions {
            format: "{n}".into(),
            size: 10.0,
            x: 0.5,
            y: 0.04,
            first_page: 1,
            last_page: 0,
            start_at: 1,
        }
    }
}

pub fn interpolate(template: &str, n: usize, total: usize) -> String {
    template
        .replace("{n}", &n.to_string())
        .replace("{total}", &total.to_string())
}

pub fn page_numbers(doc: &mut Document, options: &PageNumberOptions, job: &Job) -> Result<()> {
    let ids = pdf::page_ids(doc);
    let total = ids.len();
    let first = options.first_page.max(1);
    let last = if options.last_page == 0 {
        total
    } else {
        options.last_page.min(total)
    };
    if first > last {
        return Err(Error::invalid(format!(
            "choose pages between 1 and {total}"
        )));
    }
    let size = if options.size.is_finite() {
        options.size.clamp(6.0, 72.0)
    } else {
        10.0
    };
    let template = if options.format.trim().is_empty() {
        "{n}"
    } else {
        options.format.as_str()
    };
    let mut fonts = FontSet::new();
    let start = options.start_at.max(1);
    let shown_total = start + (last - first);
    for (index, &page) in ids.iter().enumerate().take(last).skip(first - 1) {
        job.check()?;
        let text = interpolate(template, start + (index + 1 - first), shown_total);
        let mut canvas = Canvas::new(doc, page);
        let (w, h) = (canvas.width(), canvas.height());
        let font = fonts.get(doc, Face::Regular)?;
        let tw = font.width(&text, size);
        let x = (w * options.x.clamp(0.0, 1.0) - tw / 2.0).clamp(4.0, (w - tw - 4.0).max(4.0));
        let y = (h * options.y.clamp(0.0, 1.0)).clamp(4.0, (h - size).max(4.0));
        canvas.text(doc, font, &text, x, y, size, Rgb(0.3, 0.3, 0.3), 0.0, 1.0);
        canvas.commit(doc)?;
        job.step(index + 1, last, 0.0, 0.95);
    }
    fonts.finish(doc)
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HeaderFooterOptions {
    pub header: String,
    pub footer: String,
    pub size: f32,
    pub include_page_numbers: bool,
    /// Used for the footer when `include_page_numbers` and the footer is empty.
    pub page_number_template: String,
}

impl Default for HeaderFooterOptions {
    fn default() -> Self {
        HeaderFooterOptions {
            header: String::new(),
            footer: String::new(),
            size: 10.0,
            include_page_numbers: false,
            page_number_template: "{n} / {total}".into(),
        }
    }
}

pub fn header_footer(doc: &mut Document, options: &HeaderFooterOptions, job: &Job) -> Result<()> {
    let header = options.header.trim().replace(['\n', '\r'], " ");
    let mut footer = options.footer.trim().replace(['\n', '\r'], " ");
    if footer.is_empty() && options.include_page_numbers {
        footer = options.page_number_template.clone();
    }
    if header.is_empty() && footer.is_empty() {
        return Err(Error::invalid("enter a header or a footer"));
    }
    let size = if options.size.is_finite() {
        options.size.clamp(8.0, 48.0)
    } else {
        10.0
    };
    let ids = pdf::page_ids(doc);
    let total = ids.len();
    let mut fonts = FontSet::new();
    let color = Rgb(0.25, 0.25, 0.25);
    for (index, &page) in ids.iter().enumerate() {
        job.check()?;
        let mut canvas = Canvas::new(doc, page);
        let (w, h) = (canvas.width(), canvas.height());
        let font = fonts.get(doc, Face::Regular)?;
        if !header.is_empty() {
            let line = interpolate(&header, index + 1, total);
            let tw = font.width(&line, size);
            canvas.text(
                doc,
                font,
                &line,
                ((w - tw) / 2.0).max(24.0),
                h - size - 18.0,
                size,
                color,
                0.0,
                1.0,
            );
        }
        if !footer.is_empty() {
            let line = interpolate(&footer, index + 1, total);
            let tw = font.width(&line, size);
            canvas.text(
                doc,
                font,
                &line,
                ((w - tw) / 2.0).max(24.0),
                18.0,
                size,
                color,
                0.0,
                1.0,
            );
        }
        canvas.commit(doc)?;
        job.step(index + 1, total, 0.0, 0.95);
    }
    fonts.finish(doc)
}
