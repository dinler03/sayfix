// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Batch Processing: one operation on many PDFs, results in one ZIP.
//! Files that fail are listed in `errors.txt`; if every file fails the
//! batch is an error.

use crate::compress::Level;
use crate::error::{Error, Result};
use crate::job::Job;
use crate::render::ImageFormat;
use crate::{pages, pdf, stamp};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum Operation {
    Compress(Level),
    Split { pages_per_file: usize },
    ToImages { format: ImageFormat, dpi: f32 },
    ToWord,
    Rotate(i64),
    Protect,
    Unlock,
    RemoveMetadata,
    Flatten,
    ExtractText,
    Watermark(String),
    PageNumbers(String),
    Repair,
}

impl Operation {
    pub fn suffix(&self) -> &'static str {
        match self {
            Operation::Compress(_) => "compressed",
            Operation::Split { .. } => "split",
            Operation::ToImages { .. } => "images",
            Operation::ToWord => "word",
            Operation::Rotate(_) => "rotated",
            Operation::Protect => "protected",
            Operation::Unlock => "unlocked",
            Operation::RemoveMetadata => "clean",
            Operation::Flatten => "flattened",
            Operation::ExtractText => "text",
            Operation::Watermark(_) => "watermarked",
            Operation::PageNumbers(_) => "numbered",
            Operation::Repair => "repaired",
        }
    }
}

pub struct Outcome {
    pub zip: Vec<u8>,
    pub succeeded: usize,
    pub failures: Vec<(String, String)>,
}

fn stem(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match base.rsplit_once('.') {
        Some((s, _)) if !s.is_empty() => s.to_string(),
        _ => base.to_string(),
    }
}

/// Runs one file. `password` is used by Protect (new password) and Unlock
/// and to open protected inputs for the other operations.
fn one(
    name: &str,
    bytes: &[u8],
    op: &Operation,
    password: Option<&str>,
    job: &Job,
) -> Result<Vec<(String, Vec<u8>)>> {
    let s = stem(name);
    let sub = Job::new();
    let out_name = |ext: &str| format!("{s}-{}.{ext}", op.suffix());
    let single = |data: Vec<u8>, ext: &str| -> Result<Vec<(String, Vec<u8>)>> {
        Ok(vec![(out_name(ext), data)])
    };
    job.check()?;
    match op {
        Operation::Compress(level) => {
            let o = crate::compress::compress(bytes, password, *level, false, &sub)?;
            if o.smaller {
                single(o.bytes, "pdf")
            } else {
                Ok(vec![(format!("{s}-kept.pdf"), o.bytes)])
            }
        }
        Operation::Split { pages_per_file } => {
            let doc = pdf::open(bytes, password)?;
            let parts = pages::split_every(&doc, *pages_per_file, "", &sub)?;
            if parts.len() == 1 {
                let mut d = parts
                    .into_iter()
                    .next()
                    .map(|p| p.1)
                    .ok_or(Error::NoPages)?;
                return single(pdf::save(&mut d)?, "pdf");
            }
            let mut entries = Vec::new();
            for (n, mut d) in parts {
                entries.push((n, pdf::save(&mut d)?));
            }
            single(crate::output::zip_entries(&entries)?, "zip")
        }
        Operation::ToImages { format, dpi } => {
            let images = crate::render::export_images(
                bytes.to_vec(),
                password,
                "",
                *format,
                *dpi,
                88,
                &s,
                &sub,
            )?;
            single(crate::output::zip_entries(&images)?, "zip")
        }
        Operation::ToWord => Ok(vec![(
            format!("{s}.docx"),
            crate::office::pdf_to_docx::convert(bytes.to_vec(), password, &sub)?,
        )]),
        Operation::Rotate(angle) => {
            let mut doc = pdf::open(bytes, None)?;
            pages::rotate_selection(&mut doc, "", *angle)?;
            single(pdf::save(&mut doc)?, "pdf")
        }
        Operation::Protect => single(
            crate::security::protect(bytes, None, password.unwrap_or(""))?,
            "pdf",
        ),
        Operation::Unlock => {
            if !crate::security::is_encrypted(bytes) {
                return Err(Error::invalid("not password protected"));
            }
            single(
                crate::security::unlock(bytes, password.unwrap_or(""))?,
                "pdf",
            )
        }
        Operation::RemoveMetadata => {
            let mut doc = pdf::open(bytes, password)?;
            crate::clean::remove_hidden_info(&mut doc)?;
            single(pdf::save(&mut doc)?, "pdf")
        }
        Operation::Flatten => {
            let mut doc = pdf::open(bytes, password)?;
            crate::flatten::flatten(&mut doc)?;
            single(pdf::save(&mut doc)?, "pdf")
        }
        Operation::ExtractText => {
            let e = crate::ocr::text_layer(bytes.to_vec(), password, &sub)?;
            Ok(vec![(format!("{s}.txt"), e.text.into_bytes())])
        }
        Operation::Watermark(text) => {
            let mut doc = pdf::open(bytes, password)?;
            stamp::watermark(
                &mut doc,
                &stamp::WatermarkOptions {
                    text: text.clone(),
                    ..Default::default()
                },
                &sub,
            )?;
            single(pdf::save(&mut doc)?, "pdf")
        }
        Operation::PageNumbers(format) => {
            let mut doc = pdf::open(bytes, password)?;
            stamp::page_numbers(
                &mut doc,
                &stamp::PageNumberOptions {
                    format: format.clone(),
                    ..Default::default()
                },
                &sub,
            )?;
            single(pdf::save(&mut doc)?, "pdf")
        }
        Operation::Repair => single(crate::repair::repair(bytes, password)?.0, "pdf"),
    }
}

/// `files`: (display name, bytes). `error_text` turns an error into the
/// message written to errors.txt (lets the app localize it).
pub fn run(
    files: &[(String, Vec<u8>)],
    op: &Operation,
    password: Option<&str>,
    job: &Job,
    error_text: &dyn Fn(&Error) -> String,
) -> Result<Outcome> {
    if files.is_empty() {
        return Err(Error::invalid("add at least one PDF"));
    }
    if matches!(op, Operation::Protect)
        && password.is_none_or(|p| {
            p.chars().count() < crate::security::MIN_PASSWORD_CHARS || p.trim().is_empty()
        })
    {
        return Err(Error::invalid("the password must be at least 4 characters"));
    }
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    let mut failures = Vec::new();
    for (i, (name, bytes)) in files.iter().enumerate() {
        job.check()?;
        match one(name, bytes, op, password, job) {
            Ok(outputs) => entries.extend(outputs),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => failures.push((name.clone(), error_text(&e))),
        }
        job.step(i + 1, files.len(), 0.0, 0.95);
    }
    let succeeded = files.len() - failures.len();
    if succeeded == 0 {
        let detail = failures
            .iter()
            .map(|(n, e)| format!("{n}: {e}"))
            .collect::<Vec<_>>()
            .join("; ");
        return Err(Error::Other(format!("every file failed — {detail}")));
    }
    if !failures.is_empty() {
        let text = failures
            .iter()
            .map(|(n, e)| format!("{n}\t{e}"))
            .collect::<Vec<_>>()
            .join("\n");
        entries.push(("errors.txt".to_string(), text.into_bytes()));
    }
    let zip = crate::output::zip_entries(&entries)?;
    job.set(1.0);
    Ok(Outcome {
        zip,
        succeeded,
        failures,
    })
}
