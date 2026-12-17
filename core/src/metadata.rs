// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Document Info (read/write) and hidden info listing.

use crate::error::Result;
use crate::pdf::{self, decode_text, text_string};
use lopdf::{Dictionary, Document, Object};

#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Info {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub producer: String,
    pub created: String,
    pub modified: String,
    pub has_xmp: bool,
    pub pages: usize,
    pub pdf_version: String,
}

fn info_dict(doc: &Document) -> Option<Dictionary> {
    match doc.trailer.get(b"Info").ok()? {
        Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
        Object::Dictionary(d) => Some(d.clone()),
        _ => None,
    }
}

fn get(dict: &Option<Dictionary>, key: &[u8]) -> String {
    dict.as_ref()
        .and_then(|d| d.get(key).ok())
        .and_then(|o| o.as_str().ok())
        .map(decode_text)
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// Formats a PDF date `D:YYYYMMDDHHmmSS` as `YYYY-MM-DD HH:mm:SS`.
pub fn pretty_date(raw: &str) -> String {
    let d = raw.trim_start_matches("D:");
    let digits: String = d.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.len() >= 8 {
        let mut s = format!("{}-{}-{}", &digits[0..4], &digits[4..6], &digits[6..8]);
        if digits.len() >= 12 {
            s.push_str(&format!(" {}:{}", &digits[8..10], &digits[10..12]));
        }
        if digits.len() >= 14 {
            s.push_str(&format!(":{}", &digits[12..14]));
        }
        s
    } else {
        raw.to_string()
    }
}

pub fn has_xmp(doc: &Document) -> bool {
    doc.objects.values().any(|o| {
        let dict = match o {
            Object::Stream(s) => &s.dict,
            Object::Dictionary(d) => d,
            _ => return false,
        };
        matches!(dict.get(b"Type"), Ok(Object::Name(n)) if n == b"Metadata")
            || matches!(dict.get(b"Subtype"), Ok(Object::Name(n)) if n == b"XML")
    })
}

pub fn read(doc: &Document) -> Info {
    let dict = info_dict(doc);
    Info {
        title: get(&dict, b"Title"),
        author: get(&dict, b"Author"),
        subject: get(&dict, b"Subject"),
        keywords: get(&dict, b"Keywords"),
        creator: get(&dict, b"Creator"),
        producer: get(&dict, b"Producer"),
        created: pretty_date(&get(&dict, b"CreationDate")),
        modified: pretty_date(&get(&dict, b"ModDate")),
        has_xmp: has_xmp(doc),
        pages: doc.get_pages().len(),
        pdf_version: doc.version.clone(),
    }
}

/// Writes the six editable fields. Empty values remove the key. The XMP
/// packet is removed so viewers do not show stale values from it.
pub fn write(doc: &mut Document, info: &Info) -> Result<()> {
    let mut dict = info_dict(doc).unwrap_or_default();
    for (key, value) in [
        (&b"Title"[..], &info.title),
        (b"Author", &info.author),
        (b"Subject", &info.subject),
        (b"Keywords", &info.keywords),
        (b"Creator", &info.creator),
        (b"Producer", &info.producer),
    ] {
        let clean: String = value
            .chars()
            .filter(|c| !c.is_control() || *c == '\t')
            .collect();
        if clean.trim().is_empty() {
            dict.remove(key);
        } else {
            dict.set(key, text_string(&clean));
        }
    }
    dict.set("ModDate", Object::string_literal(now_pdf_date()));
    let id = doc.add_object(dict);
    doc.trailer.set("Info", Object::Reference(id));
    if let Ok(catalog) = doc.catalog_mut() {
        catalog.remove(b"Metadata");
    }
    doc.prune_objects();
    let _ = pdf::page_ids(doc);
    Ok(())
}

pub fn now_pdf_date() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let (y, mo, d, h, mi, s) = civil(now);
    format!("D:{y:04}{mo:02}{d:02}{h:02}{mi:02}{s:02}Z")
}

/// Unix seconds → (year, month, day, hour, min, sec) in UTC.
pub fn civil(secs: i64) -> (i64, i64, i64, i64, i64, i64) {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}
