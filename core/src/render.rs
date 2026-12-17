// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! PDFium-backed reading: rendering, page sizes and text with positions.

use crate::engine::pdfium;
use crate::error::{Error, Result};
use image::RgbaImage;
use pdfium_render::prelude::*;

pub type Doc = PdfDocument<'static>;

/// Opens a document with PDFium. Distinguishes "password needed" from "wrong password".
pub fn open(bytes: Vec<u8>, password: Option<&str>) -> Result<Doc> {
    let engine = pdfium()?;
    let password = password.filter(|p| !p.is_empty());
    match engine.load_pdf_from_byte_vec(bytes, password) {
        Ok(doc) => Ok(doc),
        Err(PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError)) => {
            Err(if password.is_some() {
                Error::WrongPassword
            } else {
                Error::PasswordRequired
            })
        }
        Err(other) => Err(Error::Unreadable(other.to_string())),
    }
}

pub fn page_count(doc: &Doc) -> usize {
    doc.pages().len().max(0) as usize
}

fn page(doc: &Doc, index: usize) -> Result<PdfPage<'_>> {
    doc.pages().get(index as PdfPageIndex).map_err(Error::from)
}

/// Visual page size in points (after rotation).
pub fn page_size(doc: &Doc, index: usize) -> Result<(f32, f32)> {
    let p = page(doc, index)?;
    Ok((p.width().value, p.height().value))
}

/// Renders a page to RGBA with the given pixel width. Form fields and
/// annotations are drawn; nothing executes (PDFium is built without V8).
pub fn render(doc: &Doc, index: usize, width_px: u32) -> Result<RgbaImage> {
    let p = page(doc, index)?;
    let width_px = width_px.clamp(16, 12000) as i32;
    let config = PdfRenderConfig::new()
        .set_target_width(width_px)
        .set_maximum_height(16000)
        .render_form_data(true)
        .render_annotations(true);
    let bitmap = p.render_with_config(&config).map_err(Error::from)?;
    let image = bitmap.as_image().map_err(Error::from)?;
    Ok(image.to_rgba8())
}

/// Renders at a given resolution.
pub fn render_dpi(doc: &Doc, index: usize, dpi: f32) -> Result<RgbaImage> {
    let (w, _) = page_size(doc, index)?;
    let px = (w * dpi / 72.0).round().max(16.0) as u32;
    render(doc, index, px)
}

/// Plain text of one page.
pub fn page_text(doc: &Doc, index: usize) -> Result<String> {
    let p = page(doc, index)?;
    let text = p.text().map_err(Error::from)?;
    Ok(text.all())
}

/// Text of all pages, separated by blank lines.
pub fn all_text(doc: &Doc, job: &crate::job::Job) -> Result<Vec<String>> {
    let n = page_count(doc);
    let mut pages = Vec::with_capacity(n);
    for i in 0..n {
        job.check()?;
        pages.push(page_text(doc, i)?);
        job.step(i + 1, n, 0.0, 1.0);
    }
    Ok(pages)
}

/// A run of text on a page in *visual* coordinates (points, origin top-left, y down).
#[derive(Debug, Clone)]
pub struct TextRun {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub font_size: f32,
}

/// Maps a rectangle in PDFium page space (user space) to visual top-left coordinates.
fn to_visual(
    rect: &PdfRect,
    rotation: i32,
    page_w: f32,
    page_h: f32,
    crop: (f32, f32),
) -> (f32, f32, f32, f32) {
    let (l, b, r, t) = (
        rect.left().value - crop.0,
        rect.bottom().value - crop.1,
        rect.right().value - crop.0,
        rect.top().value - crop.1,
    );
    // page_w/page_h are visual sizes.
    match rotation {
        90 => {
            // visual u = y', v(up) = w - x'  -> top-left y = x'
            let (x, y) = (b, l);
            (x, y, t - b, r - l)
        }
        180 => (page_w - r, b, r - l, t - b),
        270 => (page_w - t, page_h - r, t - b, r - l),
        _ => (l, page_h - t, r - l, t - b),
    }
}

fn rotation_degrees(p: &PdfPage) -> i32 {
    match p.rotation() {
        Ok(PdfPageRenderRotation::Degrees90) => 90,
        Ok(PdfPageRenderRotation::Degrees180) => 180,
        Ok(PdfPageRenderRotation::Degrees270) => 270,
        _ => 0,
    }
}

/// Text segments (PDFium groups characters that share a line and style).
pub fn text_runs(doc: &Doc, index: usize) -> Result<Vec<TextRun>> {
    let p = page(doc, index)?;
    let rotation = rotation_degrees(&p);
    let (w, h) = (p.width().value, p.height().value);
    let crop = p
        .boundaries()
        .crop()
        .or_else(|_| p.boundaries().media())
        .map(|b| (b.bounds.left().value, b.bounds.bottom().value))
        .unwrap_or((0.0, 0.0));
    let text = p.text().map_err(Error::from)?;
    let mut runs = Vec::new();
    for segment in text.segments().iter() {
        let s = segment.text();
        if s.trim().is_empty() {
            continue;
        }
        let (x, y, rw, rh) = to_visual(&segment.bounds(), rotation, w, h, crop);
        let font_size = segment
            .chars()
            .ok()
            .and_then(|chars| chars.iter().next().map(|c| c.scaled_font_size().value))
            .unwrap_or(rh * 0.8);
        runs.push(TextRun {
            text: s,
            x,
            y,
            w: rw,
            h: rh,
            font_size,
        });
    }
    Ok(runs)
}

/// One character of a page's text layer, for selecting and copying.
/// The box is in visual page points (origin top-left, y down); characters
/// that PDFium inserts (spaces, line breaks) have `w == 0.0` and `h == 0.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextChar {
    pub ch: char,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl TextChar {
    pub fn has_box(&self) -> bool {
        self.w > 0.0 && self.h > 0.0
    }
}

/// Characters of a page in reading order, as PDFium orders them.
pub fn page_chars(doc: &Doc, index: usize) -> Result<Vec<TextChar>> {
    let p = page(doc, index)?;
    let rotation = rotation_degrees(&p);
    let (w, h) = (p.width().value, p.height().value);
    let crop = p
        .boundaries()
        .crop()
        .or_else(|_| p.boundaries().media())
        .map(|b| (b.bounds.left().value, b.bounds.bottom().value))
        .unwrap_or((0.0, 0.0));
    let text = p.text().map_err(Error::from)?;
    let mut out = Vec::new();
    for c in text.chars().iter() {
        let Some(ch) = c.unicode_char() else { continue };
        let generated = c.is_generated().unwrap_or(false);
        let bounds = if generated {
            None
        } else {
            c.loose_bounds().ok()
        };
        let (x, y, cw, chh) = bounds
            .map(|b| to_visual(&b, rotation, w, h, crop))
            .unwrap_or((0.0, 0.0, 0.0, 0.0));
        let (cw, chh) = if cw > 0.0 && chh > 0.0 {
            (cw, chh)
        } else {
            (0.0, 0.0)
        };
        out.push(TextChar {
            ch,
            x,
            y,
            w: cw,
            h: chh,
        });
    }
    Ok(out)
}

/// Encodes an RGBA image.
pub fn encode(image: &RgbaImage, format: ImageFormat, jpeg_quality: u8) -> Result<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    match format {
        ImageFormat::Png => {
            image::DynamicImage::ImageRgba8(image.clone())
                .write_to(&mut out, image::ImageFormat::Png)?;
        }
        ImageFormat::Jpeg => {
            let rgb = flatten_alpha(image);
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut out,
                jpeg_quality.clamp(10, 100),
            );
            rgb.write_with_encoder(encoder)?;
        }
    }
    Ok(out.into_inner())
}

/// Composites an RGBA image over white.
pub fn flatten_alpha(image: &RgbaImage) -> image::RgbImage {
    image::RgbImage::from_fn(image.width(), image.height(), |x, y| {
        let p = image.get_pixel(x, y).0;
        let a = p[3] as u32;
        let mix = |c: u8| ((c as u32 * a + 255 * (255 - a)) / 255) as u8;
        image::Rgb([mix(p[0]), mix(p[1]), mix(p[2])])
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ImageFormat {
    Png,
    Jpeg,
}

impl ImageFormat {
    pub fn ext(self) -> &'static str {
        match self {
            ImageFormat::Png => "png",
            ImageFormat::Jpeg => "jpg",
        }
    }
}

/// PDF to Image: renders the selected pages. Returns `(file name, bytes)`.
pub fn export_images(
    bytes: Vec<u8>,
    password: Option<&str>,
    pages: &str,
    format: ImageFormat,
    dpi: f32,
    jpeg_quality: u8,
    stem: &str,
    job: &crate::job::Job,
) -> Result<Vec<(String, Vec<u8>)>> {
    let doc = open(bytes, password)?;
    let total = page_count(&doc);
    let indices = crate::pagesel::parse(pages, total)?;
    let dpi = dpi.clamp(36.0, 600.0);
    let digits = total.to_string().len().max(3);
    let mut out = Vec::new();
    for (n, i) in indices.iter().enumerate() {
        job.check()?;
        let img = render_dpi(&doc, *i, dpi)?;
        let data = encode(&img, format, jpeg_quality)?;
        out.push((
            format!("{stem}-page-{:0digits$}.{}", i + 1, format.ext()),
            data,
        ));
        job.step(n + 1, indices.len(), 0.0, 1.0);
    }
    Ok(out)
}
