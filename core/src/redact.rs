// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Redaction: removes what is under the marked areas for good.
//!
//! A page with redactions is rendered to an image, the areas are painted
//! black in the image, and the page's content, resources, annotations and
//! form fields are replaced by that image. Nothing that was on the page
//! survives in the file except the pixels outside the black boxes, so the
//! redacted text cannot be selected, searched or recovered. Other pages are
//! not touched. With OCR, the words outside the boxes are read back from the
//! image and put on the page as invisible text, so the page stays
//! searchable.

use crate::draw::Canvas;
use crate::error::{Error, Result};
use crate::fonts::{Face, FontSet};
use crate::job::Job;
use crate::{images, pdf, render};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::{BTreeMap, HashSet};

/// An area to black out, in visual page points (origin top-left, y down).
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Area {
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Resolution of the page images.
    pub dpi: f32,
    /// Add an invisible OCR text layer (needs a build with OCR).
    pub searchable: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            dpi: 200.0,
            searchable: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Pages that were turned into images (0-based).
    pub pages: Vec<usize>,
    /// Whether those pages got a searchable OCR text layer.
    pub searchable: bool,
}

/// Applies the redactions and returns the new file. The input is not changed.
pub fn redact(
    bytes: &[u8],
    password: Option<&str>,
    areas: &[Area],
    options: Options,
    job: &Job,
) -> Result<(Vec<u8>, Report)> {
    let areas: Vec<Area> = areas
        .iter()
        .copied()
        .filter(|a| a.w > 0.5 && a.h > 0.5)
        .collect();
    if areas.is_empty() {
        return Err(Error::invalid("nothing is marked for redaction"));
    }
    let shown = render::open(bytes.to_vec(), password)?;
    let mut doc = pdf::open(bytes, password)?;
    let pages = pdf::page_ids(&doc);
    let mut by_page: BTreeMap<usize, Vec<Area>> = BTreeMap::new();
    for a in areas {
        if a.page >= pages.len() {
            return Err(Error::invalid(format!(
                "page {} does not exist",
                a.page + 1
            )));
        }
        by_page.entry(a.page).or_default().push(a);
    }
    let reader = if options.searchable {
        crate::ocr::WordReader::new("tur+eng").ok()
    } else {
        None
    };
    let dpi = options.dpi.clamp(100.0, 400.0);
    let mut fonts = FontSet::new();
    let mut removed_widgets = HashSet::new();
    let total = by_page.len();
    for (n, (index, marks)) in by_page.iter().enumerate() {
        job.check()?;
        let (vw, vh) = render::page_size(&shown, *index)?;
        // Keep huge pages within a bounded image size.
        let dpi = dpi.min(9000.0 / vw.max(vh) * 72.0).max(36.0);
        let mut image = render::render_dpi(&shown, *index, dpi)?;
        let scale = image.width() as f32 / vw;
        // OCR reads a copy with the marks painted white: black boxes next to
        // a word make Tesseract misread it. Words under a mark are dropped
        // below either way.
        let words = match &reader {
            Some(r) => {
                let mut blank = image.clone();
                for m in marks {
                    paint(&mut blank, m, scale, [255, 255, 255, 255]);
                }
                let gray = image::DynamicImage::ImageRgb8(render::flatten_alpha(&blank)).to_luma8();
                r.read(&gray, dpi as u32).unwrap_or_default()
            }
            None => Vec::new(),
        };
        for m in marks {
            paint(&mut image, m, scale, [0, 0, 0, 255]);
        }
        let rgb = render::flatten_alpha(&image);
        let page = pages[*index];
        removed_widgets.extend(annotation_ids(&doc, page));
        reset_page(&mut doc, page, vw, vh)?;
        let picture = if rgb.pixels().all(|p| p.0[0] == p.0[1] && p.0[1] == p.0[2]) {
            image::DynamicImage::ImageLuma8(image::DynamicImage::ImageRgb8(rgb).to_luma8())
        } else {
            image::DynamicImage::ImageRgb8(rgb)
        };
        let embedded = images::embed_image(&mut doc, &picture)?;
        let mut canvas = Canvas::new(&doc, page);
        canvas.image(&doc, embedded.id, 0.0, 0.0, vw, vh, 1.0);
        if !words.is_empty() {
            let font = fonts.get(&mut doc, Face::Regular)?;
            for w in &words {
                let (x, y, ww, wh) = (w.x / scale, w.y / scale, w.w / scale, w.h / scale);
                if marks.iter().any(|m| overlaps(m, x, y, ww, wh)) {
                    continue;
                }
                let size = wh.max(1.0);
                canvas.invisible_text(&doc, font, &w.text, x, vh - (y + wh * 0.8), size, ww);
            }
        }
        canvas.commit(&mut doc)?;
        job.step(n + 1, total, 0.0, 0.95);
    }
    fonts.finish(&mut doc)?;
    drop_form_fields(&mut doc, &removed_widgets);
    // Tagged-PDF structure can repeat page text (/ActualText, /Alt).
    if let Ok(catalog) = doc.catalog_mut() {
        catalog.remove(b"StructTreeRoot");
        catalog.remove(b"MarkInfo");
    }
    // The old content streams, fonts and images are now unreferenced: drop
    // them so they are not written into the file.
    doc.prune_objects();
    let out = pdf::save(&mut doc)?;
    Ok((
        out,
        Report {
            pages: by_page.keys().copied().collect(),
            searchable: reader.is_some(),
        },
    ))
}

fn overlaps(m: &Area, x: f32, y: f32, w: f32, h: f32) -> bool {
    x < m.x + m.w && x + w > m.x && y < m.y + m.h && y + h > m.y
}

/// Fills the area, rounded outwards to whole pixels.
fn paint(image: &mut image::RgbaImage, m: &Area, scale: f32, color: [u8; 4]) {
    let (iw, ih) = (image.width() as f32, image.height() as f32);
    let x0 = (m.x * scale).floor().clamp(0.0, iw) as u32;
    let y0 = (m.y * scale).floor().clamp(0.0, ih) as u32;
    let x1 = ((m.x + m.w) * scale).ceil().clamp(0.0, iw) as u32;
    let y1 = ((m.y + m.h) * scale).ceil().clamp(0.0, ih) as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            image.put_pixel(x, y, image::Rgba(color));
        }
    }
}

fn annotation_ids(doc: &Document, page: ObjectId) -> Vec<ObjectId> {
    let Ok(dict) = doc.get_dictionary(page) else {
        return Vec::new();
    };
    let annots = match dict.get(b"Annots") {
        Ok(Object::Reference(id)) => doc.get_object(*id).ok().and_then(|o| o.as_array().ok()),
        Ok(Object::Array(a)) => Some(a),
        _ => None,
    };
    annots
        .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
        .unwrap_or_default()
}

/// Leaves an empty page of the visual size, without rotation or content.
fn reset_page(doc: &mut Document, page: ObjectId, w: f32, h: f32) -> Result<()> {
    let dict = doc.get_dictionary_mut(page).map_err(Error::from)?;
    for key in [
        &b"Contents"[..],
        b"Annots",
        b"CropBox",
        b"BleedBox",
        b"TrimBox",
        b"ArtBox",
        b"Thumb",
        b"StructParents",
        b"PieceInfo",
        b"Metadata",
        b"AA",
        b"Group",
        b"B",
    ] {
        dict.remove(key);
    }
    // Explicit values so nothing is inherited from the page tree.
    dict.set("Resources", Dictionary::new());
    dict.set("Rotate", 0);
    dict.set(
        "MediaBox",
        Object::Array(vec![0.into(), 0.into(), w.into(), h.into()]),
    );
    Ok(())
}

/// Removes form fields whose widgets were on redacted pages.
fn drop_form_fields(doc: &mut Document, widgets: &HashSet<ObjectId>) {
    if widgets.is_empty() {
        return;
    }
    fn keep(doc: &mut Document, id: ObjectId, widgets: &HashSet<ObjectId>) -> bool {
        if widgets.contains(&id) {
            return false;
        }
        let kids: Option<Vec<Object>> = doc
            .get_dictionary(id)
            .ok()
            .and_then(|d| d.get(b"Kids").ok())
            .and_then(|k| k.as_array().ok())
            .cloned();
        let Some(kids) = kids else { return true };
        let left: Vec<Object> = kids
            .into_iter()
            .filter(|k| k.as_reference().map_or(true, |kid| keep(doc, kid, widgets)))
            .collect();
        let empty = left.is_empty();
        if let Ok(d) = doc.get_dictionary_mut(id) {
            d.set("Kids", Object::Array(left));
        }
        !empty
    }
    let form = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok())
        .and_then(|f| f.as_reference().ok());
    let fields: Option<Vec<Object>> = match form {
        Some(id) => doc
            .get_dictionary(id)
            .ok()
            .and_then(|d| d.get(b"Fields").ok())
            .and_then(|f| f.as_array().ok())
            .cloned(),
        None => doc
            .catalog()
            .ok()
            .and_then(|c| c.get(b"AcroForm").ok())
            .and_then(|f| f.as_dict().ok())
            .and_then(|d| d.get(b"Fields").ok())
            .and_then(|f| f.as_array().ok())
            .cloned(),
    };
    let Some(fields) = fields else { return };
    let left: Vec<Object> = fields
        .into_iter()
        .filter(|f| f.as_reference().map_or(true, |id| keep(doc, id, widgets)))
        .collect();
    match form {
        Some(id) => {
            if let Ok(d) = doc.get_dictionary_mut(id) {
                d.set("Fields", Object::Array(left));
            }
        }
        None => {
            if let Ok(c) = doc.catalog_mut()
                && let Ok(Object::Dictionary(d)) = c.get_mut(b"AcroForm")
            {
                d.set("Fields", Object::Array(left));
            }
        }
    }
}
