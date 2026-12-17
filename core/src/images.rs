// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Embedding images into PDFs and extracting images from PDFs.

use crate::error::{Error, Result};
use crate::job::Job;
use image::{DynamicImage, ImageDecoder, ImageReader};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::io::Cursor;

/// Maximum decoded image size accepted (pixels).
const MAX_PIXELS: u64 = 120_000_000;

pub struct Embedded {
    pub id: ObjectId,
    pub width: u32,
    pub height: u32,
}

/// Minimal JPEG header scan: (width, height, components, adobe_marker).
fn jpeg_info(bytes: &[u8]) -> Option<(u32, u32, u8, bool)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut i = 2;
    let mut adobe = false;
    while i + 4 <= bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = bytes[i + 1];
        if marker == 0xD8 || (0xD0..=0xD7).contains(&marker) || marker == 0x01 || marker == 0xFF {
            i += if marker == 0xFF { 1 } else { 2 };
            continue;
        }
        let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
        if marker == 0xEE && bytes.get(i + 4..i + 9) == Some(b"Adobe") {
            adobe = true;
        }
        if matches!(marker, 0xC0..=0xC2) {
            let s = bytes.get(i + 4..i + 10)?;
            let height = u16::from_be_bytes([s[1], s[2]]) as u32;
            let width = u16::from_be_bytes([s[3], s[4]]) as u32;
            return Some((width, height, s[5], adobe));
        }
        i += 2 + len;
    }
    None
}

/// Decodes an image applying its EXIF orientation.
pub fn decode(bytes: &[u8]) -> Result<DynamicImage> {
    let reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| Error::invalid(format!("image: {e}")))?;
    let mut decoder = reader.into_decoder()?;
    let (w, h) = decoder.dimensions();
    if (w as u64) * (h as u64) > MAX_PIXELS {
        return Err(Error::TooLarge(format!("image is {w}×{h} pixels")));
    }
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn exif_rotated(bytes: &[u8]) -> bool {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|r| r.into_decoder().ok())
        .and_then(|mut d| d.orientation().ok())
        .is_some_and(|o| o != image::metadata::Orientation::NoTransforms)
}

/// Embeds image bytes (JPEG kept as-is when possible) as an image XObject.
pub fn embed_bytes(doc: &mut Document, bytes: &[u8]) -> Result<Embedded> {
    if let Some((width, height, components, adobe)) = jpeg_info(bytes)
        && !exif_rotated(bytes)
        && width > 0
        && height > 0
    {
        let (space, decode) = match components {
            1 => ("DeviceGray", None),
            3 => ("DeviceRGB", None),
            4 => ("DeviceCMYK", adobe.then(|| vec![1, 0, 1, 0, 1, 0, 1, 0])),
            _ => ("", None),
        };
        if !space.is_empty() {
            let mut dict = Dictionary::new();
            dict.set("Type", Object::Name(b"XObject".to_vec()));
            dict.set("Subtype", Object::Name(b"Image".to_vec()));
            dict.set("Width", width as i64);
            dict.set("Height", height as i64);
            dict.set("ColorSpace", Object::Name(space.as_bytes().to_vec()));
            dict.set("BitsPerComponent", 8);
            dict.set("Filter", Object::Name(b"DCTDecode".to_vec()));
            if let Some(decode) = decode {
                dict.set(
                    "Decode",
                    Object::Array(decode.into_iter().map(Object::Integer).collect()),
                );
            }
            let stream = Stream::new(dict, bytes.to_vec()).with_compression(false);
            return Ok(Embedded {
                id: doc.add_object(stream),
                width,
                height,
            });
        }
    }
    let image = decode(bytes)?;
    embed_image(doc, &image)
}

/// Embeds a decoded image (Flate, with an SMask when it has transparency).
pub fn embed_image(doc: &mut Document, image: &DynamicImage) -> Result<Embedded> {
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return Err(Error::invalid("empty image"));
    }
    let rgba = image.to_rgba8();
    let has_alpha = rgba.pixels().any(|p| p.0[3] < 255);
    let gray = image.color().channel_count() <= 2;
    let mut color = Vec::with_capacity((width * height * if gray { 1 } else { 3 }) as usize);
    let mut alpha = Vec::new();
    for p in rgba.pixels() {
        if gray {
            color.push(p.0[0]);
        } else {
            color.extend_from_slice(&p.0[..3]);
        }
        if has_alpha {
            alpha.push(p.0[3]);
        }
    }
    let mut dict = Dictionary::new();
    dict.set("Type", Object::Name(b"XObject".to_vec()));
    dict.set("Subtype", Object::Name(b"Image".to_vec()));
    dict.set("Width", width as i64);
    dict.set("Height", height as i64);
    dict.set(
        "ColorSpace",
        Object::Name(if gray {
            b"DeviceGray".to_vec()
        } else {
            b"DeviceRGB".to_vec()
        }),
    );
    dict.set("BitsPerComponent", 8);
    if has_alpha {
        let mut mask = Dictionary::new();
        mask.set("Type", Object::Name(b"XObject".to_vec()));
        mask.set("Subtype", Object::Name(b"Image".to_vec()));
        mask.set("Width", width as i64);
        mask.set("Height", height as i64);
        mask.set("ColorSpace", Object::Name(b"DeviceGray".to_vec()));
        mask.set("BitsPerComponent", 8);
        let mut mask_stream = Stream::new(mask, alpha);
        let _ = mask_stream.compress();
        let mask_id = doc.add_object(mask_stream);
        dict.set("SMask", Object::Reference(mask_id));
    }
    let mut stream = Stream::new(dict, color);
    let _ = stream.compress();
    Ok(Embedded {
        id: doc.add_object(stream),
        width,
        height,
    })
}

/// Embeds as JPEG at the given quality (used by compression and photos).
pub fn embed_jpeg(doc: &mut Document, image: &DynamicImage, quality: u8) -> Result<Embedded> {
    let rgb = image.to_rgb8();
    let mut out = Cursor::new(Vec::new());
    let encoder =
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality.clamp(10, 100));
    rgb.write_with_encoder(encoder)?;
    embed_bytes(doc, &out.into_inner())
}

/// Extract images: every image object on every page, as PNG (JPEG when the
/// stored data is already JPEG). Returns `(file name, bytes)`.
pub fn extract(
    bytes: Vec<u8>,
    password: Option<&str>,
    stem: &str,
    job: &Job,
) -> Result<Vec<(String, Vec<u8>)>> {
    use pdfium_render::prelude::*;
    let doc = crate::render::open(bytes, password)?;
    let total = crate::render::page_count(&doc);
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for index in 0..total {
        job.check()?;
        let page = doc
            .pages()
            .get(index as PdfPageIndex)
            .map_err(Error::from)?;
        let mut counter = 0usize;
        let mut found: Vec<image::RgbaImage> = Vec::new();
        for object in page.objects().iter() {
            collect_images(&object, &mut found, 0);
        }
        for rgba in found {
            let digest = {
                use sha2::{Digest, Sha256};
                Sha256::digest(rgba.as_raw())
            };
            if !seen.insert(digest) {
                continue;
            }
            counter += 1;
            let data = crate::render::encode(&rgba, crate::render::ImageFormat::Png, 90)?;
            out.push((
                format!("{stem}-page-{:03}-image-{counter:02}.png", index + 1),
                data,
            ));
        }
        job.step(index + 1, total, 0.0, 1.0);
    }
    if out.is_empty() {
        return Err(Error::invalid("this PDF contains no embedded images"));
    }
    Ok(out)
}

fn collect_images(
    object: &pdfium_render::prelude::PdfPageObject,
    out: &mut Vec<image::RgbaImage>,
    depth: usize,
) {
    if depth > 16 || out.len() > 10_000 {
        return;
    }
    if let Some(form) = object.as_x_object_form_object() {
        for child in form.iter() {
            collect_images(&child, out, depth + 1);
        }
        return;
    }
    if let Some(img) = object.as_image_object()
        && let Ok(raw) = img.get_raw_image()
    {
        out.push(raw.to_rgba8());
    }
}
