// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::pages::{self, Margins};
use sayfix_core::{Job, pdf};

const TR: &str = "Çalışma ğüşıöç İĞÜŞÖÇ";

#[test]
fn generated_text_is_extractable_with_turkish_letters() {
    let bytes = text_pdf(&[TR, "Page two"]);
    let t = texts(&bytes);
    assert_eq!(t, vec![TR.to_string(), "Page two".to_string()]);
}

#[test]
fn merge_keeps_order_and_pages() {
    let a = pdf::open(&text_pdf(&["A1", "A2", "A3"]), None).unwrap();
    let b = pdf::open(&text_pdf(&["B1", "B2"]), None).unwrap();
    let mut merged = pages::merge(vec![a, b], &Job::new()).unwrap();
    let bytes = save(&mut merged);
    assert_eq!(texts(&bytes), vec!["A1", "A2", "A3", "B1", "B2"]);
}

#[test]
fn merge_real_fixtures_with_forms() {
    let a = pdf::open(&fixture("fillable-form.pdf"), None).unwrap();
    let b = pdf::open(&fixture("fillable-form.pdf"), None).unwrap();
    let mut merged = pages::merge(vec![a, b], &Job::new()).unwrap();
    let fields = pages::form_field_ids(&merged);
    assert!(fields.len() >= 2, "fields from both files are kept");
    let bytes = save(&mut merged);
    assert_eq!(page_count(&bytes), 2);
}

#[test]
fn split_every_two_pages() {
    let doc = pdf::open(&text_pdf(&["1", "2", "3", "4", "5"]), None).unwrap();
    let parts = pages::split_every(&doc, 2, "", &Job::new()).unwrap();
    let names: Vec<&str> = parts.iter().map(|p| p.0.as_str()).collect();
    assert_eq!(
        names,
        vec!["01-pages-1-2.pdf", "02-pages-3-4.pdf", "03-pages-5.pdf"]
    );
    let mut last = parts.into_iter().last().unwrap().1;
    assert_eq!(texts(&save(&mut last)), vec!["5"]);
}

#[test]
fn split_at_pages() {
    let doc = pdf::open(&text_pdf(&["1", "2", "3", "4", "5"]), None).unwrap();
    let parts = pages::split_at(&doc, "3,5", &Job::new()).unwrap();
    assert_eq!(parts.len(), 3);
    let counts: Vec<usize> = parts
        .into_iter()
        .map(|(_, mut d)| page_count(&save(&mut d)))
        .collect();
    assert_eq!(counts, vec![2, 2, 1]);
}

#[test]
fn split_by_size_respects_limit() {
    let doc = pdf::open(&fixture("photos-12-pages.pdf"), None).unwrap();
    let parts = pages::split_max_size(&doc, 1.0, "", &Job::new()).unwrap();
    assert!(!parts.is_empty());
    for (_, bytes) in &parts {
        assert!(bytes.len() <= 1024 * 1024);
    }
    let total: usize = parts.iter().map(|(_, b)| page_count(b)).sum();
    assert_eq!(total, 12);
}

#[test]
fn delete_extract_reorder() {
    let doc = pdf::open(&text_pdf(&["1", "2", "3", "4", "5"]), None).unwrap();
    assert_eq!(
        texts(&save(&mut pages::delete(&doc, "2,4").unwrap())),
        vec!["1", "3", "5"]
    );
    assert_eq!(
        texts(&save(&mut pages::extract(&doc, "2,4").unwrap())),
        vec!["2", "4"]
    );
    assert_eq!(
        texts(&save(&mut pages::reorder(&doc, &[2, 0, 1, 4, 3]).unwrap())),
        vec!["3", "1", "2", "5", "4"]
    );
    assert!(pages::delete(&doc, "1-5").is_err());
    assert!(pages::reorder(&doc, &[0, 0, 1, 2, 3]).is_err());
}

#[test]
fn rotate_adds_to_existing() {
    let mut doc = pdf::open(&text_pdf(&["1", "2"]), None).unwrap();
    pages::rotate(&mut doc, &[(0, 90), (1, 270)]).unwrap();
    pages::rotate(&mut doc, &[(0, 180)]).unwrap();
    let ids = pdf::page_ids(&doc);
    assert_eq!(pdf::rotation(&doc, ids[0]), 270);
    assert_eq!(pdf::rotation(&doc, ids[1]), 270);
    let bytes = save(&mut doc);
    let r = sayfix_core::render::open(bytes, None).unwrap();
    let (w, h) = sayfix_core::render::page_size(&r, 0).unwrap();
    assert!(w > h, "rotated page is landscape when displayed");
}

#[test]
fn crop_margins() {
    let mut doc = pdf::open(&text_pdf(&["1"]), None).unwrap();
    pages::crop(
        &mut doc,
        Margins {
            top: 10.0,
            right: 10.0,
            bottom: 10.0,
            left: 10.0,
        },
        "",
    )
    .unwrap();
    let id = pdf::page_ids(&doc)[0];
    let c = pdf::crop_box(&doc, id);
    assert!((c.width() - 595.0 * 0.8).abs() < 0.5);
    assert!((c.height() - 842.0 * 0.8).abs() < 0.5);
    assert!(pages::crop(&mut doc, Margins::default(), "").is_err());
}

#[test]
fn page_count_of_real_fixture() {
    let doc = pdf::open(&fixture("book-80-pages.pdf"), None).unwrap();
    assert_eq!(doc.get_pages().len(), 80);
}
