// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(dead_code)]
//! Shared helpers for integration tests.

use sayfix_core::draw::{Canvas, Rgb};
use sayfix_core::fonts::{Face, FontSet};
use sayfix_core::newdoc::NewDoc;
use sayfix_core::{Job, pdf, render};
use std::path::PathBuf;

pub fn fixture(name: &str) -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../tests/fixtures")
        .join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// A PDF whose page i shows `texts[i]` (empty string = blank page).
pub fn text_pdf(texts: &[&str]) -> Vec<u8> {
    let mut nd = NewDoc::new();
    let mut fonts = FontSet::new();
    for t in texts {
        let page = nd.add_page(595.0, 842.0);
        if !t.is_empty() {
            let mut c = Canvas::new(&nd.doc, page);
            let font = fonts.get(&mut nd.doc, Face::Regular).unwrap();
            c.text(&nd.doc, font, t, 72.0, 700.0, 18.0, Rgb::BLACK, 0.0, 1.0);
            c.commit(&mut nd.doc).unwrap();
        }
    }
    fonts.finish(&mut nd.doc).unwrap();
    let mut doc = nd.finish(Some("Test")).unwrap();
    pdf::save(&mut doc).unwrap()
}

pub fn texts(bytes: &[u8]) -> Vec<String> {
    let doc = render::open(bytes.to_vec(), None).unwrap();
    render::all_text(&doc, &Job::new())
        .unwrap()
        .into_iter()
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

pub fn texts_pw(bytes: &[u8], pw: &str) -> Vec<String> {
    let doc = render::open(bytes.to_vec(), Some(pw)).unwrap();
    render::all_text(&doc, &Job::new()).unwrap()
}

pub fn page_count(bytes: &[u8]) -> usize {
    render::page_count(&render::open(bytes.to_vec(), None).unwrap())
}

pub fn save(doc: &mut lopdf::Document) -> Vec<u8> {
    pdf::save(doc).unwrap()
}
