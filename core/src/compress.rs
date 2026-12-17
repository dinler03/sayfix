// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Compress PDF: re-encode large images (text stays selectable) or rasterize pages.

use crate::error::Result;
use crate::job::Job;
use crate::newdoc::NewDoc;
use crate::pdf;
use image::DynamicImage;
use lopdf::{Document, Object, ObjectId, Stream};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Level {
    /// Sharp enough for printing.
    Light,
    /// Good on screens, fine for everyday printing.
    Balanced,
    /// Smallest file, for reading on a screen.
    Strong,
}

impl Level {
    /// Image resolution (DPI) and JPEG quality.
    const fn settings(self) -> (f32, u8) {
        match self {
            Level::Light => (220.0, 88),
            Level::Balanced => (150.0, 76),
            Level::Strong => (96.0, 60),
        }
    }

    pub fn dpi(self) -> f32 {
        self.settings().0
    }

    pub fn quality(self) -> u8 {
        self.settings().1
    }
}

pub struct Outcome {
    pub bytes: Vec<u8>,
    /// False when the compressed copy was not smaller and the original is returned.
    pub smaller: bool,
    pub images_recompressed: usize,
}

fn name_is(o: Option<&Object>, n: &[u8]) -> bool {
    matches!(o, Some(Object::Name(x)) if x == n)
}

fn components(doc: &Document, cs: Option<&Object>) -> Option<usize> {
    match cs? {
        Object::Name(n) if n == b"DeviceRGB" => Some(3),
        Object::Name(n) if n == b"DeviceGray" => Some(1),
        Object::Array(a) if a.len() == 2 && name_is(a.first(), b"ICCBased") => {
            let id = a.get(1)?.as_reference().ok()?;
            let n = match doc.get_object(id).ok()? {
                Object::Stream(s) => s.dict.get(b"N").ok()?.as_i64().ok()?,
                _ => return None,
            };
            matches!(n, 1 | 3).then_some(n as usize)
        }
        Object::Reference(id) => components(doc, doc.get_object(*id).ok()),
        _ => None,
    }
}

/// Decodes an image XObject when it is a plain 8-bit gray/RGB image.
fn decode_image(doc: &Document, stream: &Stream) -> Option<DynamicImage> {
    let d = &stream.dict;
    if d.get(b"ImageMask")
        .ok()
        .and_then(|o| o.as_bool().ok())
        .unwrap_or(false)
        || d.has(b"Decode")
        || d.has(b"Mask")
    {
        return None;
    }
    if d.get(b"BitsPerComponent")
        .ok()
        .and_then(|o| o.as_i64().ok())
        != Some(8)
    {
        return None;
    }
    let w = d.get(b"Width").ok()?.as_i64().ok()? as u32;
    let h = d.get(b"Height").ok()?.as_i64().ok()? as u32;
    if w == 0 || h == 0 || (w as u64 * h as u64) > 80_000_000 {
        return None;
    }
    let filter = match d.get(b"Filter").ok() {
        Some(Object::Name(n)) => Some(n.clone()),
        Some(Object::Array(a)) if a.len() == 1 => a[0].as_name().ok().map(|n| n.to_vec()),
        None => None,
        _ => return None,
    };
    let comps = components(doc, d.get(b"ColorSpace").ok())?;
    match filter.as_deref() {
        Some(b"DCTDecode") => {
            let img =
                image::load_from_memory_with_format(&stream.content, image::ImageFormat::Jpeg)
                    .ok()?;
            (img.color().channel_count() as usize == comps).then_some(img)
        }
        Some(b"FlateDecode") | None => {
            if d.has(b"DecodeParms") && filter.is_some() {
                // Predictors are handled by lopdf's decompression.
            }
            let raw = if filter.is_some() {
                stream.decompressed_content().ok()?
            } else {
                stream.content.clone()
            };
            if raw.len() < (w * h) as usize * comps {
                return None;
            }
            let raw = raw[..(w * h) as usize * comps].to_vec();
            match comps {
                3 => image::RgbImage::from_raw(w, h, raw).map(DynamicImage::ImageRgb8),
                1 => image::GrayImage::from_raw(w, h, raw).map(DynamicImage::ImageLuma8),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Keeps text and vector content; recompresses images above the target resolution.
pub fn compress(
    bytes: &[u8],
    password: Option<&str>,
    level: Level,
    rasterize: bool,
    job: &Job,
) -> Result<Outcome> {
    let out = if rasterize {
        rasterize_pages(bytes, password, level, job)?
    } else {
        recompress(bytes, password, level, job)?
    };
    let (bytes_out, count) = out;
    if bytes_out.len() >= bytes.len() {
        return Ok(Outcome {
            bytes: bytes.to_vec(),
            smaller: false,
            images_recompressed: count,
        });
    }
    Ok(Outcome {
        bytes: bytes_out,
        smaller: true,
        images_recompressed: count,
    })
}

fn recompress(
    bytes: &[u8],
    password: Option<&str>,
    level: Level,
    job: &Job,
) -> Result<(Vec<u8>, usize)> {
    let mut doc = pdf::open(bytes, password)?;
    // Longest side of an A4 page at the target DPI is the cap for image pixels.
    let max_side = (842.0 * level.dpi() / 72.0) as u32;
    let ids: Vec<ObjectId> = doc
        .objects
        .iter()
        .filter_map(|(id, o)| match o {
            Object::Stream(s) if name_is(s.dict.get(b"Subtype").ok(), b"Image") => Some(*id),
            _ => None,
        })
        .collect();
    let mut count = 0;
    for (n, id) in ids.iter().enumerate() {
        job.check()?;
        let Some(Object::Stream(stream)) = doc.objects.get(id) else {
            continue;
        };
        let original_len = stream.content.len();
        if original_len < 16 * 1024 {
            continue;
        }
        let Some(mut img) = decode_image(&doc, stream) else {
            continue;
        };
        if img.width().max(img.height()) > max_side {
            img = img.resize(max_side, max_side, image::imageops::FilterType::Triangle);
        }
        let gray = img.color().channel_count() == 1;
        let mut buf = std::io::Cursor::new(Vec::new());
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, level.quality());
        let encoded = if gray {
            img.to_luma8().write_with_encoder(encoder)
        } else {
            img.to_rgb8().write_with_encoder(encoder)
        };
        if encoded.is_err() {
            continue;
        }
        let data = buf.into_inner();
        if data.len() >= original_len {
            continue;
        }
        if let Some(Object::Stream(stream)) = doc.objects.get_mut(id) {
            let d = &mut stream.dict;
            d.set("Width", img.width() as i64);
            d.set("Height", img.height() as i64);
            d.set("Filter", Object::Name(b"DCTDecode".to_vec()));
            d.remove(b"DecodeParms");
            d.set(
                "ColorSpace",
                Object::Name(if gray {
                    b"DeviceGray".to_vec()
                } else {
                    b"DeviceRGB".to_vec()
                }),
            );
            d.set("BitsPerComponent", 8);
            stream.set_content(data);
            stream.allows_compression = false;
            count += 1;
        }
        job.step(n + 1, ids.len(), 0.0, 0.8);
    }
    // Compress any remaining uncompressed streams and drop unused objects.
    doc.compress();
    doc.prune_objects();
    let out = pdf::save(&mut doc)?;
    job.set(1.0);
    Ok((out, count))
}

fn rasterize_pages(
    bytes: &[u8],
    password: Option<&str>,
    level: Level,
    job: &Job,
) -> Result<(Vec<u8>, usize)> {
    let doc = crate::render::open(bytes.to_vec(), password)?;
    let n = crate::render::page_count(&doc);
    let mut out = NewDoc::new();
    for i in 0..n {
        job.check()?;
        let (w, h) = crate::render::page_size(&doc, i)?;
        let img = crate::render::render_dpi(&doc, i, level.dpi())?;
        let rgb = DynamicImage::ImageRgb8(crate::render::flatten_alpha(&img));
        let page = out.add_page(w, h);
        let embedded = crate::images::embed_jpeg(&mut out.doc, &rgb, level.quality())?;
        let mut canvas = crate::draw::Canvas::new(&out.doc, page);
        canvas.image(&out.doc, embedded.id, 0.0, 0.0, w, h, 1.0);
        canvas.commit(&mut out.doc)?;
        job.step(i + 1, n, 0.0, 0.95);
    }
    let mut doc = out.finish(None)?;
    Ok((pdf::save(&mut doc)?, n))
}
