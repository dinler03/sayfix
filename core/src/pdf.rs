// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! lopdf helpers: opening (with passwords), saving, page boxes and resources.

use crate::error::{Error, Result};
use lopdf::{Dictionary, Document, LoadOptions, Object, ObjectId, Stream};

/// Upper bound on input size accepted by in-memory operations.
pub const MAX_INPUT_BYTES: usize = 1024 * 1024 * 1024;

/// Opens a PDF for modification. Encrypted files are decrypted with `password`
/// (an empty password is tried first, which opens owner-password-only files);
/// the returned document is no longer encrypted.
pub fn open(bytes: &[u8], password: Option<&str>) -> Result<Document> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(Error::TooLarge("input is larger than 1 GB".into()));
    }
    if !bytes.windows(5).take(1024).any(|w| w == b"%PDF-") {
        return Err(Error::Unreadable("missing %PDF header".into()));
    }
    let options = LoadOptions {
        password: Some(password.unwrap_or("").to_string()),
        ..Default::default()
    };
    let mut doc = match Document::load_mem_with_options(bytes, options) {
        Ok(doc) => doc,
        Err(lopdf::Error::InvalidPassword) | Err(lopdf::Error::Decryption(_)) => {
            return Err(if password.is_some_and(|p| !p.is_empty()) {
                Error::WrongPassword
            } else {
                Error::PasswordRequired
            });
        }
        Err(other) => {
            // Second chance: rebuild the cross-reference table.
            let retry = LoadOptions {
                password: Some(password.unwrap_or("").to_string()),
                force_reconstruct: true,
                ..Default::default()
            };
            Document::load_mem_with_options(bytes, retry).map_err(|_| Error::from(other))?
        }
    };
    if doc.is_encrypted() && !doc.was_encrypted() {
        return Err(if password.is_some_and(|p| !p.is_empty()) {
            Error::WrongPassword
        } else {
            Error::PasswordRequired
        });
    }
    // The document is decrypted in memory; make sure it is written without encryption.
    if let Some(id) = doc
        .trailer
        .get(b"Encrypt")
        .ok()
        .and_then(|o| o.as_reference().ok())
    {
        doc.objects.remove(&id);
    }
    doc.trailer.remove(b"Encrypt");
    doc.encryption_state = None;
    if doc.get_pages().is_empty() {
        return Err(Error::NoPages);
    }
    Ok(doc)
}

/// True when the bytes describe an encrypted PDF that needs a user password.
pub fn needs_password(bytes: &[u8]) -> bool {
    matches!(open(bytes, None), Err(Error::PasswordRequired))
}

/// Serializes a document. Object streams keep output compact.
pub fn save(doc: &mut Document) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let options = lopdf::SaveOptions::builder()
        .use_object_streams(true)
        .use_xref_streams(true)
        .build();
    doc.save_with_options(&mut out, options)
        .map_err(Error::from)?;
    Ok(out)
}

/// Saves without object streams (most compatible, used by Repair).
pub fn save_classic(doc: &mut Document) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(Error::from)?;
    Ok(out)
}

pub fn page_ids(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().values().copied().collect()
}

/// Looks up a page attribute, following the /Parent chain (inheritable attributes).
pub fn inherited(doc: &Document, page: ObjectId, key: &[u8]) -> Option<Object> {
    let mut current = doc.get_dictionary(page).ok()?;
    for _ in 0..64 {
        if let Ok(value) = current.get(key) {
            return Some(value.clone());
        }
        let parent = current.get(b"Parent").ok()?.as_reference().ok()?;
        current = doc.get_dictionary(parent).ok()?;
    }
    None
}

fn resolve<'a>(doc: &'a Document, object: &'a Object) -> &'a Object {
    doc.dereference(object).map(|(_, o)| o).unwrap_or(object)
}

pub fn number(object: &Object) -> Option<f32> {
    match object {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(r) => Some(*r as f32),
        _ => None,
    }
}

/// A rectangle [llx, lly, urx, ury], normalized.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }
    pub fn to_object(self) -> Object {
        Object::Array(vec![
            self.x0.into(),
            self.y0.into(),
            self.x1.into(),
            self.y1.into(),
        ])
    }
}

fn rect_from(doc: &Document, object: &Object) -> Option<Rect> {
    let array = resolve(doc, object).as_array().ok()?;
    if array.len() != 4 {
        return None;
    }
    let v: Vec<f32> = array
        .iter()
        .filter_map(|o| number(resolve(doc, o)))
        .collect();
    if v.len() != 4 {
        return None;
    }
    let r = Rect {
        x0: v[0].min(v[2]),
        y0: v[1].min(v[3]),
        x1: v[0].max(v[2]),
        y1: v[1].max(v[3]),
    };
    (r.width() > 0.0 && r.height() > 0.0).then_some(r)
}

pub fn media_box(doc: &Document, page: ObjectId) -> Rect {
    inherited(doc, page, b"MediaBox")
        .and_then(|o| rect_from(doc, &o))
        .unwrap_or(Rect {
            x0: 0.0,
            y0: 0.0,
            x1: 612.0,
            y1: 792.0,
        })
}

/// The visible box: CropBox clipped to MediaBox.
pub fn crop_box(doc: &Document, page: ObjectId) -> Rect {
    let media = media_box(doc, page);
    match inherited(doc, page, b"CropBox").and_then(|o| rect_from(doc, &o)) {
        Some(c) => {
            let r = Rect {
                x0: c.x0.max(media.x0),
                y0: c.y0.max(media.y0),
                x1: c.x1.min(media.x1),
                y1: c.y1.min(media.y1),
            };
            if r.width() > 0.0 && r.height() > 0.0 {
                r
            } else {
                media
            }
        }
        None => media,
    }
}

/// Page rotation normalized to 0, 90, 180 or 270.
pub fn rotation(doc: &Document, page: ObjectId) -> i64 {
    let raw = inherited(doc, page, b"Rotate")
        .and_then(|o| o.as_i64().ok())
        .unwrap_or(0);
    ((raw % 360) + 360) % 360 / 90 * 90
}

/// Geometry of a page as the reader sees it (after /Rotate).
#[derive(Debug, Clone, Copy)]
pub struct Visual {
    pub crop: Rect,
    pub rotation: i64,
    pub width: f32,
    pub height: f32,
}

impl Visual {
    pub fn of(doc: &Document, page: ObjectId) -> Self {
        let crop = crop_box(doc, page);
        let rotation = rotation(doc, page);
        let (width, height) = if rotation % 180 == 0 {
            (crop.width(), crop.height())
        } else {
            (crop.height(), crop.width())
        };
        Visual {
            crop,
            rotation,
            width,
            height,
        }
    }

    /// `cm` operands mapping visual coordinates (origin bottom-left of the
    /// displayed page, y up) to PDF user space.
    pub fn matrix(&self) -> [f32; 6] {
        let Rect { x0, y0, .. } = self.crop;
        let w = self.crop.width();
        let h = self.crop.height();
        match self.rotation {
            90 => [0.0, 1.0, -1.0, 0.0, x0 + w, y0],
            180 => [-1.0, 0.0, 0.0, -1.0, x0 + w, y0 + h],
            270 => [0.0, -1.0, 1.0, 0.0, x0, y0 + h],
            _ => [1.0, 0.0, 0.0, 1.0, x0, y0],
        }
    }

    /// Maps a visual point to user space.
    pub fn to_user(&self, u: f32, v: f32) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.matrix();
        (a * u + c * v + e, b * u + d * v + f)
    }
}

/// Copies inheritable attributes onto every page so pages can be moved freely.
pub fn materialize_inherited(doc: &mut Document) {
    for page in page_ids(doc) {
        for key in [&b"Resources"[..], b"MediaBox", b"CropBox", b"Rotate"] {
            let present = doc.get_dictionary(page).map(|d| d.has(key)).unwrap_or(true);
            if !present
                && let Some(value) = inherited(doc, page, key)
                && let Ok(dict) = doc.get_dictionary_mut(page)
            {
                dict.set(key, value);
            }
        }
    }
}

/// Returns a mutable, page-owned resources dictionary (copying shared or
/// inherited resources so changes affect only this page).
pub fn own_resources(doc: &mut Document, page: ObjectId) -> Result<&mut Dictionary> {
    let current = inherited(doc, page, b"Resources");
    let resolved = match current {
        Some(Object::Reference(id)) => doc.get_dictionary(id).cloned().unwrap_or_default(),
        Some(Object::Dictionary(d)) => d,
        _ => Dictionary::new(),
    };
    // Resolve sub-dictionaries that are references so we can add to them.
    let mut owned = Dictionary::new();
    for (key, value) in resolved.iter() {
        let value = match value {
            Object::Reference(id)
                if matches!(key.as_slice(), b"Font" | b"XObject" | b"ExtGState") =>
            {
                doc.get_dictionary(*id)
                    .cloned()
                    .map(Object::Dictionary)
                    .unwrap_or_else(|_| value.clone())
            }
            other => other.clone(),
        };
        owned.set(key.clone(), value);
    }
    let page_dict = doc.get_dictionary_mut(page).map_err(Error::from)?;
    page_dict.set("Resources", Object::Dictionary(owned));
    match page_dict.get_mut(b"Resources") {
        Ok(Object::Dictionary(d)) => Ok(d),
        _ => Err(Error::Other("resources".into())),
    }
}

/// Adds `name -> object` under the resource category (Font, XObject, ExtGState).
pub fn add_resource(
    doc: &mut Document,
    page: ObjectId,
    category: &str,
    name: &str,
    object: Object,
) -> Result<()> {
    let resources = own_resources(doc, page)?;
    if !matches!(
        resources.get(category.as_bytes()),
        Ok(Object::Dictionary(_))
    ) {
        resources.set(category, Object::Dictionary(Dictionary::new()));
    }
    if let Ok(Object::Dictionary(dict)) = resources.get_mut(category.as_bytes()) {
        dict.set(name, object);
    }
    Ok(())
}

/// Appends drawing operators to a page, isolating the existing content in q/Q
/// so its graphics state cannot leak into ours.
pub fn append_content(doc: &mut Document, page: ObjectId, content: Vec<u8>) -> Result<()> {
    let existing: Vec<Object> = match doc
        .get_dictionary(page)
        .ok()
        .and_then(|d| d.get(b"Contents").ok())
    {
        Some(Object::Reference(id)) => {
            // Could be a stream or an array of streams.
            match doc.get_object(*id) {
                Ok(Object::Array(items)) => items.clone(),
                _ => vec![Object::Reference(*id)],
            }
        }
        Some(Object::Array(items)) => items.clone(),
        _ => Vec::new(),
    };
    let open = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
    let mut body = b"\nQ\n".to_vec();
    body.extend_from_slice(&content);
    let mut stream = Stream::new(Dictionary::new(), body);
    let _ = stream.compress();
    let close = doc.add_object(stream);
    let mut items = Vec::with_capacity(existing.len() + 2);
    items.push(Object::Reference(open));
    items.extend(existing);
    items.push(Object::Reference(close));
    doc.get_dictionary_mut(page)
        .map_err(Error::from)?
        .set("Contents", Object::Array(items));
    Ok(())
}

/// Returns a resource name not yet used on the page in `category`.
pub fn fresh_name(doc: &Document, page: ObjectId, category: &[u8], prefix: &str) -> String {
    let existing: Vec<Vec<u8>> = inherited(doc, page, b"Resources")
        .and_then(|r| match r {
            Object::Reference(id) => doc.get_dictionary(id).ok().cloned(),
            Object::Dictionary(d) => Some(d),
            _ => None,
        })
        .and_then(|r| r.get(category).ok().cloned())
        .and_then(|c| match c {
            Object::Reference(id) => doc.get_dictionary(id).ok().cloned(),
            Object::Dictionary(d) => Some(d),
            _ => None,
        })
        .map(|d| d.iter().map(|(k, _)| k.clone()).collect())
        .unwrap_or_default();
    let mut n = 1;
    loop {
        let name = format!("{prefix}{n}");
        if !existing.iter().any(|k| k.as_slice() == name.as_bytes()) {
            return name;
        }
        n += 1;
    }
}

/// Formats a number for content streams.
pub fn fmt(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" {
        "0".into()
    } else {
        s.to_string()
    }
}

/// Encodes a text string for /Info and form values (PDFDocEncoding if ASCII, else UTF-16BE).
pub fn text_string(text: &str) -> Object {
    if text.is_ascii() {
        Object::String(text.as_bytes().to_vec(), lopdf::StringFormat::Literal)
    } else {
        let mut bytes = vec![0xFE, 0xFF];
        for unit in text.encode_utf16() {
            bytes.extend_from_slice(&unit.to_be_bytes());
        }
        Object::String(bytes, lopdf::StringFormat::Hexadecimal)
    }
}

/// Decodes a PDF text string (UTF-16BE with BOM, UTF-8 with BOM, or PDFDocEncoding≈Latin-1).
pub fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else {
        bytes.iter().map(|&b| b as char).collect()
    }
}
