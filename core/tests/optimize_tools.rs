// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use lopdf::{Dictionary, Object};
use sayfix_core::compress::Level;
use sayfix_core::{Job, blank, clean, compare, compress, flatten, images, pdf, render, repair};

fn add_comment(doc: &mut lopdf::Document) {
    let page = pdf::page_ids(doc)[0];
    let mut a = Dictionary::new();
    a.set("Type", Object::Name(b"Annot".to_vec()));
    a.set("Subtype", Object::Name(b"Text".to_vec()));
    a.set(
        "Rect",
        Object::Array(vec![10.into(), 10.into(), 30.into(), 30.into()]),
    );
    a.set("Contents", Object::string_literal("a note"));
    let id = doc.add_object(a);
    doc.get_dictionary_mut(page)
        .unwrap()
        .set("Annots", Object::Array(vec![Object::Reference(id)]));
}

#[test]
fn remove_comments_keeps_widgets() {
    let mut doc = pdf::open(&fixture("fillable-form.pdf"), None).unwrap();
    let page = pdf::page_ids(&doc)[0];
    let before = doc
        .get_dictionary(page)
        .unwrap()
        .get(b"Annots")
        .unwrap()
        .as_array()
        .unwrap()
        .len();
    let mut a = Dictionary::new();
    a.set("Subtype", Object::Name(b"Highlight".to_vec()));
    a.set(
        "Rect",
        Object::Array(vec![0.into(), 0.into(), 5.into(), 5.into()]),
    );
    let id = doc.add_object(a);
    if let Ok(Object::Array(arr)) = doc.get_dictionary_mut(page).unwrap().get_mut(b"Annots") {
        arr.push(Object::Reference(id));
    }
    assert_eq!(clean::remove_annotations(&mut doc).unwrap(), 1);
    let bytes = save(&mut doc);
    let doc = pdf::open(&bytes, None).unwrap();
    let after = doc
        .get_dictionary(pdf::page_ids(&doc)[0])
        .unwrap()
        .get(b"Annots")
        .unwrap()
        .as_array()
        .unwrap()
        .len();
    assert_eq!(after, before);
}

#[test]
fn remove_hidden_info_clears_info_xmp_actions() {
    let mut doc = pdf::open(&text_pdf(&["x"]), None).unwrap();
    let mut meta = lopdf::Stream::new(Dictionary::new(), b"<x:xmpmeta/>".to_vec());
    meta.dict.set("Type", Object::Name(b"Metadata".to_vec()));
    meta.dict.set("Subtype", Object::Name(b"XML".to_vec()));
    let mid = doc.add_object(meta);
    doc.catalog_mut()
        .unwrap()
        .set("Metadata", Object::Reference(mid));
    doc.catalog_mut()
        .unwrap()
        .set("OpenAction", Object::Array(vec![]));
    clean::remove_hidden_info(&mut doc).unwrap();
    let bytes = save(&mut doc);
    let doc = pdf::open(&bytes, None).unwrap();
    assert!(doc.trailer.get(b"Info").is_err());
    let cat = doc.catalog().unwrap();
    assert!(!cat.has(b"Metadata") && !cat.has(b"OpenAction"));
    assert!(!sayfix_core::metadata::has_xmp(&doc));
}

#[test]
fn sanitize_removes_comments_and_info() {
    let mut doc = pdf::open(&text_pdf(&["x"]), None).unwrap();
    add_comment(&mut doc);
    clean::sanitize(&mut doc).unwrap();
    let bytes = save(&mut doc);
    let doc = pdf::open(&bytes, None).unwrap();
    assert!(
        !doc.get_dictionary(pdf::page_ids(&doc)[0])
            .unwrap()
            .has(b"Annots")
    );
    assert!(doc.trailer.get(b"Info").is_err());
    assert_eq!(texts(&bytes), vec!["x"]);
}

#[test]
fn flatten_real_fillable_fixture() {
    let mut doc = pdf::open(&fixture("fillable-form.pdf"), None).unwrap();
    let n = flatten::flatten(&mut doc).unwrap();
    assert!(n >= 2);
    let bytes = save(&mut doc);
    let doc = pdf::open(&bytes, None).unwrap();
    assert!(!doc.catalog().unwrap().has(b"AcroForm"));
    assert_eq!(page_count(&bytes), 1);
}

#[test]
fn flatten_without_form_keeps_document() {
    let mut doc = pdf::open(&text_pdf(&["kept"]), None).unwrap();
    assert_eq!(flatten::flatten(&mut doc).unwrap(), 0);
    assert_eq!(texts(&save(&mut doc)), vec!["kept"]);
}

#[test]
fn repair_broken_xref() {
    let good = fixture("report.pdf");
    let mut broken = good.clone();
    // Damage the startxref offset and the xref table.
    let s = String::from_utf8_lossy(&broken).to_string();
    let pos = s.rfind("startxref").unwrap() + "startxref".len();
    for b in broken.iter_mut().skip(pos + 1).take(3) {
        if b.is_ascii_digit() {
            *b = b'9';
        }
    }
    let (fixed, _) = repair::repair(&broken, None).unwrap();
    assert_eq!(texts(&fixed), texts(&good));
}

#[test]
fn repair_garbage_is_an_error_not_a_crash() {
    assert!(repair::repair(b"%PDF-1.7\nthis is not a pdf", None).is_err());
    assert!(repair::repair(b"", None).is_err());
}

#[test]
fn compress_image_pdf_gets_smaller_and_keeps_pages() {
    let original = fixture("photos-12-pages.pdf");
    let out = compress::compress(&original, None, Level::Strong, false, &Job::new()).unwrap();
    assert!(out.smaller, "{} vs {}", out.bytes.len(), original.len());
    assert!(out.bytes.len() < original.len());
    assert_eq!(page_count(&out.bytes), 12);
    assert_eq!(texts(&out.bytes), texts(&original));
}

#[test]
fn compress_rasterize_mode() {
    let original = fixture("photos-12-pages.pdf");
    let out = compress::compress(&original, None, Level::Strong, true, &Job::new()).unwrap();
    assert_eq!(page_count(&out.bytes), 12);
}

#[test]
fn compress_text_pdf_returns_original_when_not_smaller() {
    let original = text_pdf(&["tiny"]);
    let out = compress::compress(&original, None, Level::Light, true, &Job::new()).unwrap();
    if !out.smaller {
        assert_eq!(out.bytes, original);
    }
}

#[test]
fn blank_pages_found_and_removed() {
    let bytes = text_pdf(&["one", "", "three", ""]);
    let found = blank::find(bytes.clone(), None, blank::DEFAULT_THRESHOLD, &Job::new()).unwrap();
    assert_eq!(found, vec![1, 3]);
    let doc = pdf::open(&bytes, None).unwrap();
    let mut out = blank::remove(&doc, &found).unwrap();
    assert_eq!(texts(&save(&mut out)), vec!["one", "three"]);
    let all_blank = text_pdf(&["", ""]);
    let found = blank::find(
        all_blank.clone(),
        None,
        blank::DEFAULT_THRESHOLD,
        &Job::new(),
    )
    .unwrap();
    assert!(blank::remove(&pdf::open(&all_blank, None).unwrap(), &found).is_err());
}

#[test]
fn compare_reports_different_pages() {
    let a = text_pdf(&["same", "alpha beta", "x"]);
    let b = text_pdf(&["same", "alpha gamma"]);
    let r = compare::compare(("a.pdf", a, None), ("b.pdf", b, None), &Job::new()).unwrap();
    assert_eq!(r.identical_pages, 1);
    assert_eq!(r.different.len(), 1);
    assert_eq!(r.different[0].page, 2);
    assert_eq!(r.only_in_a, vec![3]);
    let text = compare::report_text(&r, true);
    assert!(text.contains("Metni farklı sayfalar: 2"), "{text}");
}

#[test]
fn export_and_extract_images() {
    let bytes = fixture("photos-12-pages.pdf");
    let out = render::export_images(
        bytes.clone(),
        None,
        "1-3",
        render::ImageFormat::Png,
        72.0,
        90,
        "doc",
        &Job::new(),
    )
    .unwrap();
    assert_eq!(out.len(), 3);
    let img = image::load_from_memory(&out[0].1).unwrap();
    let doc = render::open(bytes.clone(), None).unwrap();
    let (w, _) = render::page_size(&doc, 0).unwrap();
    assert!((img.width() as f32 - w).abs() <= 1.0);
    assert_eq!(out[0].0, "doc-page-001.png");
    let extracted = images::extract(bytes, None, "doc", &Job::new()).unwrap();
    assert!(!extracted.is_empty());
    assert!(images::extract(text_pdf(&["no images"]), None, "d", &Job::new()).is_err());
}

#[test]
fn corrupt_and_empty_inputs_do_not_crash() {
    for input in [
        &b""[..],
        b"not a pdf",
        b"%PDF-1.4\n%%EOF",
        &fixture("report.pdf")[..100],
    ] {
        assert!(pdf::open(input, None).is_err());
        assert!(render::open(input.to_vec(), None).is_err());
    }
}

#[test]
fn cancellation_stops_work() {
    let job = Job::new();
    job.cancel();
    let doc = pdf::open(&fixture("book-80-pages.pdf"), None).unwrap();
    assert!(matches!(
        sayfix_core::pages::split_every(&doc, 1, "", &job),
        Err(sayfix_core::Error::Cancelled)
    ));
}
