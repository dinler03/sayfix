// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Extract Text: from the text layer, or with OCR (Tesseract, Turkish + English).

use crate::error::{Error, Result};
use crate::job::Job;
use crate::render;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    TextLayer,
    Ocr,
}

pub struct Extracted {
    pub text: String,
    pub pages_read: usize,
    pub total_pages: usize,
}

pub fn text_layer(bytes: Vec<u8>, password: Option<&str>, job: &Job) -> Result<Extracted> {
    let doc = render::open(bytes, password)?;
    let pages = render::all_text(&doc, job)?;
    let total = pages.len();
    let text = join_pages(&pages);
    if text.trim().is_empty() {
        return Err(Error::invalid(
            "this PDF has no text layer; use OCR for scanned pages",
        ));
    }
    Ok(Extracted {
        text,
        pages_read: total,
        total_pages: total,
    })
}

pub fn join_pages(pages: &[String]) -> String {
    pages
        .iter()
        .map(|p| {
            p.replace("\r\n", "\n")
                .replace('\r', "\n")
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(feature = "ocr")]
mod engine {
    use crate::error::{Error, Result};
    use std::path::PathBuf;
    use tesseract_rs::TesseractAPI;

    /// Writes the embedded traineddata files once and returns their directory.
    fn tessdata_dir() -> Result<PathBuf> {
        use sha2::{Digest, Sha256};
        let dir = crate::engine::cache_dir().join("tessdata-fast-1");
        std::fs::create_dir_all(&dir).map_err(|e| Error::io(&dir, e))?;
        for lang in ["eng", "tur"] {
            let data = tesseract_rs::get_embedded_tessdata(lang)
                .ok_or_else(|| Error::Engine(format!("OCR language {lang} is not embedded")))?;
            let path = dir.join(format!("{lang}.traineddata"));
            let ok = std::fs::read(&path)
                .map(|b| Sha256::digest(&b) == Sha256::digest(data))
                .unwrap_or(false);
            if !ok {
                let tmp = dir.join(format!("{lang}.{}.tmp", std::process::id()));
                std::fs::write(&tmp, data).map_err(|e| Error::io(&tmp, e))?;
                std::fs::rename(&tmp, &path).map_err(|e| Error::io(&path, e))?;
            }
        }
        Ok(dir)
    }

    pub struct Ocr {
        api: TesseractAPI,
    }

    impl Ocr {
        pub fn new(languages: &str) -> Result<Self> {
            let dir = tessdata_dir()?;
            let api = TesseractAPI::new();
            api.init(&dir, languages)
                .map_err(|e| Error::Engine(format!("OCR: {e}")))?;
            Ok(Ocr { api })
        }

        pub fn recognize(&self, gray: &image::GrayImage, dpi: u32) -> Result<String> {
            let (w, h) = (gray.width() as i32, gray.height() as i32);
            self.api
                .set_image(gray.as_raw(), w, h, 1, w)
                .map_err(|e| Error::Engine(format!("OCR: {e}")))?;
            let _ = self.api.set_source_resolution(dpi as i32);
            self.api
                .get_utf8_text()
                .map_err(|e| Error::Engine(format!("OCR: {e}")))
        }

        /// Words with their boxes in pixels.
        pub fn words(&self, gray: &image::GrayImage, dpi: u32) -> Result<Vec<super::Word>> {
            let (w, h) = (gray.width() as i32, gray.height() as i32);
            let ocr = |e| Error::Engine(format!("OCR: {e}"));
            self.api.set_image(gray.as_raw(), w, h, 1, w).map_err(ocr)?;
            let _ = self.api.set_source_resolution(dpi as i32);
            self.api.recognize().map_err(ocr)?;
            let tsv = self.api.get_tsv_text(0).map_err(ocr)?;
            Ok(super::parse_tsv(&tsv))
        }
    }
}

/// A recognized word; the box is in pixels of the image that was read.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Word rows (level 5) of Tesseract's TSV output.
#[cfg_attr(not(feature = "ocr"), allow(dead_code))]
fn parse_tsv(tsv: &str) -> Vec<Word> {
    tsv.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() < 12 || f[0] != "5" {
                return None;
            }
            let num = |i: usize| f[i].trim().parse::<f32>().ok();
            let text = f[11..].join("\t").trim().to_string();
            (!text.is_empty()).then_some(Word {
                text,
                x: num(6)?,
                y: num(7)?,
                w: num(8)?,
                h: num(9)?,
            })
        })
        .collect()
}

/// Reads words with positions (for an invisible, searchable text layer).
pub struct WordReader {
    #[cfg(feature = "ocr")]
    engine: engine::Ocr,
}

impl WordReader {
    #[cfg(feature = "ocr")]
    pub fn new(languages: &str) -> Result<Self> {
        Ok(WordReader {
            engine: engine::Ocr::new(languages)?,
        })
    }

    #[cfg(not(feature = "ocr"))]
    pub fn new(_languages: &str) -> Result<Self> {
        Err(Error::Unsupported("this build was made without OCR".into()))
    }

    #[cfg(feature = "ocr")]
    pub fn read(&self, gray: &image::GrayImage, dpi: u32) -> Result<Vec<Word>> {
        self.engine.words(gray, dpi)
    }

    #[cfg(not(feature = "ocr"))]
    pub fn read(&self, _gray: &image::GrayImage, _dpi: u32) -> Result<Vec<Word>> {
        Err(Error::Unsupported("this build was made without OCR".into()))
    }
}

/// OCR of the first `max_pages` pages at 300 DPI.
#[cfg(feature = "ocr")]
pub fn ocr(
    bytes: Vec<u8>,
    password: Option<&str>,
    max_pages: usize,
    languages: &str,
    job: &Job,
) -> Result<Extracted> {
    let doc = render::open(bytes, password)?;
    let total = render::page_count(&doc);
    let limit = max_pages.clamp(1, total.max(1));
    let engine = engine::Ocr::new(languages)?;
    let mut pages = Vec::with_capacity(limit);
    for i in 0..limit {
        job.check()?;
        let (w, h) = render::page_size(&doc, i)?;
        // 300 DPI, capped to keep memory bounded on huge pages.
        let dpi = (300.0f32).min(8000.0 / w.max(h) * 72.0).max(72.0);
        let img = render::render_dpi(&doc, i, dpi)?;
        let gray = image::DynamicImage::ImageRgb8(render::flatten_alpha(&img)).to_luma8();
        pages.push(engine.recognize(&gray, dpi as u32)?);
        job.step(i + 1, limit, 0.02, 1.0);
    }
    Ok(Extracted {
        text: join_pages(&pages),
        pages_read: limit,
        total_pages: total,
    })
}

#[cfg(not(feature = "ocr"))]
pub fn ocr(
    _bytes: Vec<u8>,
    _password: Option<&str>,
    _max_pages: usize,
    _languages: &str,
    _job: &Job,
) -> Result<Extracted> {
    Err(Error::Unsupported("this build was made without OCR".into()))
}

pub fn available() -> bool {
    cfg!(feature = "ocr")
}

#[cfg(test)]
mod tsv_tests {
    use super::*;

    #[test]
    fn tsv_words() {
        let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
                   4\t1\t1\t1\t1\t0\t10\t20\t300\t40\t-1\t\n\
                   5\t1\t1\t1\t1\t1\t10\t20\t120\t40\t96.5\tMerhaba\n\
                   5\t1\t1\t1\t1\t2\t140\t22\t90\t38\t91\tdünya\n\
                   5\t1\t1\t1\t1\t3\t240\t22\t5\t38\t10\t \n";
        let words = parse_tsv(tsv);
        assert_eq!(words.len(), 2);
        assert_eq!(words[1].text, "dünya");
        assert_eq!(
            (words[1].x, words[1].y, words[1].w, words[1].h),
            (140.0, 22.0, 90.0, 38.0)
        );
    }
}
