// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Remove blank pages: no text and (almost) no ink when rendered.

use crate::error::{Error, Result};
use crate::job::Job;
use crate::render;

/// Share of the page that may carry ink (dust, scan noise) while the page
/// still counts as blank.
pub const DEFAULT_THRESHOLD: f32 = 0.0005;
/// Gray level below which a pixel is ink rather than paper.
const INK_LEVEL: u8 = 225;

/// Returns 0-based indices of blank pages.
pub fn find(
    bytes: Vec<u8>,
    password: Option<&str>,
    threshold: f32,
    job: &Job,
) -> Result<Vec<usize>> {
    let allowed = if threshold.is_finite() {
        threshold.max(0.0)
    } else {
        DEFAULT_THRESHOLD
    };
    let doc = render::open(bytes, password)?;
    let total = render::page_count(&doc);
    let mut blank = Vec::new();
    for page in 0..total {
        job.check()?;
        if render::page_text(&doc, page)?.trim().is_empty() && ink_share(&doc, page)? <= allowed {
            blank.push(page);
        }
        job.step(page + 1, total, 0.0, 0.9);
    }
    Ok(blank)
}

/// Share of pixels with ink, on the page drawn at 72 DPI over white.
fn ink_share(doc: &render::Doc, page: usize) -> Result<f32> {
    let image = render::render_dpi(doc, page, 72.0)?;
    let gray = image::DynamicImage::ImageRgb8(render::flatten_alpha(&image)).to_luma8();
    let ink = gray.pixels().filter(|p| p.0[0] < INK_LEVEL).count();
    Ok(ink as f32 / gray.len().max(1) as f32)
}

/// Removes the given pages; refuses when every page would go.
pub fn remove(doc: &lopdf::Document, blank: &[usize]) -> Result<lopdf::Document> {
    let total = doc.get_pages().len();
    let keep: Vec<usize> = (0..total).filter(|i| !blank.contains(i)).collect();
    if keep.is_empty() {
        return Err(Error::invalid(
            "every page is blank, so nothing would be left",
        ));
    }
    if blank.is_empty() {
        return Err(Error::invalid("there are no blank pages to remove"));
    }
    crate::pages::subset(doc, &keep)
}
