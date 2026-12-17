// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Image to PDF and Create PDF (photos/scans → clean PDF).

use crate::draw::Canvas;
use crate::error::{Error, Result};
use crate::job::Job;
use crate::newdoc::{A4, LETTER, NewDoc};
use image::DynamicImage;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PageSize {
    /// Page is exactly the image size (at 96 DPI).
    Fit,
    A4,
    Letter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Orientation {
    Auto,
    Portrait,
    Landscape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Enhance {
    None,
    /// Grayscale.
    Gray,
    /// Grayscale + contrast stretch, for photographed paper documents.
    Document,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct ImagePdfOptions {
    pub page: PageSize,
    pub orientation: Orientation,
    /// Margin in points.
    pub margin: f32,
    pub enhance: Enhance,
}

impl Default for ImagePdfOptions {
    fn default() -> Self {
        ImagePdfOptions {
            page: PageSize::A4,
            orientation: Orientation::Auto,
            margin: 0.0,
            enhance: Enhance::None,
        }
    }
}

/// Stretches contrast between the 2nd and 98th luminance percentiles.
pub fn enhance_document(image: &DynamicImage) -> DynamicImage {
    let gray = image.to_luma8();
    let mut hist = [0u32; 256];
    for p in gray.pixels() {
        hist[p.0[0] as usize] += 1;
    }
    let total: u32 = hist.iter().sum();
    let pick = |fraction: f32| {
        let target = (total as f32 * fraction) as u32;
        let mut acc = 0;
        for (i, h) in hist.iter().enumerate() {
            acc += h;
            if acc >= target {
                return i as f32;
            }
        }
        255.0
    };
    let (lo, hi) = (pick(0.02), pick(0.98).max(pick(0.02) + 1.0));
    let out = image::GrayImage::from_fn(gray.width(), gray.height(), |x, y| {
        let v = gray.get_pixel(x, y).0[0] as f32;
        let s = ((v - lo) / (hi - lo)).clamp(0.0, 1.0);
        // Push light paper to white.
        let s = if s > 0.85 { 1.0 } else { s };
        image::Luma([(s * 255.0) as u8])
    });
    DynamicImage::ImageLuma8(out)
}

pub fn images_to_pdf(
    images: &[(String, Vec<u8>)],
    options: &ImagePdfOptions,
    job: &Job,
) -> Result<Vec<u8>> {
    if images.is_empty() {
        return Err(Error::invalid("choose at least one image"));
    }
    let mut nd = NewDoc::new();
    let margin = if options.margin.is_finite() {
        options.margin.clamp(0.0, 144.0)
    } else {
        0.0
    };
    for (i, (name, bytes)) in images.iter().enumerate() {
        job.check()?;
        let embedded = if options.enhance == Enhance::None {
            crate::images::embed_bytes(&mut nd.doc, bytes)
        } else {
            let img = crate::images::decode(bytes)?;
            let processed = match options.enhance {
                Enhance::Gray => DynamicImage::ImageLuma8(img.to_luma8()),
                _ => enhance_document(&img),
            };
            crate::images::embed_jpeg(&mut nd.doc, &processed, 85)
        }
        .map_err(|e| Error::invalid(format!("{name}: {e}")))?;
        let (iw, ih) = (embedded.width as f32 * 0.75, embedded.height as f32 * 0.75);
        let landscape_img = iw > ih;
        let (mut pw, mut ph) = match options.page {
            PageSize::Fit => (iw + 2.0 * margin, ih + 2.0 * margin),
            PageSize::A4 => A4,
            PageSize::Letter => LETTER,
        };
        if options.page != PageSize::Fit {
            let landscape = match options.orientation {
                Orientation::Auto => landscape_img,
                Orientation::Portrait => false,
                Orientation::Landscape => true,
            };
            if landscape {
                std::mem::swap(&mut pw, &mut ph);
            }
        }
        let page = nd.add_page(pw, ph);
        let (bw, bh) = ((pw - 2.0 * margin).max(1.0), (ph - 2.0 * margin).max(1.0));
        let scale = (bw / iw).min(bh / ih);
        let (dw, dh) = (iw * scale, ih * scale);
        let mut canvas = Canvas::new(&nd.doc, page);
        canvas.image(
            &nd.doc,
            embedded.id,
            (pw - dw) / 2.0,
            (ph - dh) / 2.0,
            dw,
            dh,
            1.0,
        );
        canvas.commit(&mut nd.doc)?;
        job.step(i + 1, images.len(), 0.0, 0.95);
    }
    let mut doc = nd.finish(None)?;
    crate::pdf::save(&mut doc)
}
