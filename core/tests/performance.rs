// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Large-document behaviour: opening and rendering stay fast because pages
//! are only rendered on demand.
mod common;
use sayfix_core::{Job, pdf, render};
use std::time::Instant;

#[test]
fn five_hundred_pages_open_and_render_lazily() {
    let base = pdf::open(&common::fixture("book-80-pages.pdf"), None).unwrap();
    let order: Vec<usize> = (0..500).map(|i| i % 80).collect();
    let mut big = sayfix_core::pages::subset(&base, &order).unwrap();
    let bytes = pdf::save(&mut big).unwrap();
    let t0 = Instant::now();
    let doc = render::open(bytes.clone(), None).unwrap();
    let n = render::page_count(&doc);
    let sizes: Vec<(f32, f32)> = (0..n)
        .map(|i| render::page_size(&doc, i).unwrap())
        .collect();
    let open_ms = t0.elapsed().as_millis();
    assert_eq!(sizes.len(), 500);
    let t1 = Instant::now();
    for i in [0, 250, 499] {
        render::render(&doc, i, 1200).unwrap();
    }
    let per_page_ms = t1.elapsed().as_millis() / 3;
    eprintln!("500 pages: open + sizes {open_ms} ms, render {per_page_ms} ms/page at 1200 px");
    assert!(open_ms < 3000, "open took {open_ms} ms");
    assert!(per_page_ms < 1000, "render took {per_page_ms} ms");
    // Whole-document operations on 500 pages also work.
    let mut doc2 = pdf::open(&bytes, None).unwrap();
    sayfix_core::stamp::page_numbers(&mut doc2, &Default::default(), &Job::new()).unwrap();
    assert_eq!(doc2.get_pages().len(), 500);
}
