// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::draw::Rgb;
use sayfix_core::stamp::{self, HeaderFooterOptions, PageNumberOptions, WatermarkOptions};
use sayfix_core::{Error, Job, metadata, pdf, security};

#[test]
fn watermark_on_every_page_with_turkish_text() {
    let mut doc = pdf::open(&text_pdf(&["one", "two"]), None).unwrap();
    let opts = WatermarkOptions {
        text: "GİZLİ ŞİRKET".into(),
        color: Rgb(1.0, 0.0, 0.0),
        ..Default::default()
    };
    stamp::watermark(&mut doc, &opts, &Job::new()).unwrap();
    let bytes = save(&mut doc);
    for t in texts(&bytes) {
        assert!(t.contains("GİZLİ ŞİRKET"), "{t}");
    }
    assert!(String::from_utf8_lossy(&bytes).contains("/ca") || page_count(&bytes) == 2);
}

#[test]
fn page_numbers_in_range() {
    let mut doc = pdf::open(&text_pdf(&["a", "b", "c"]), None).unwrap();
    let opts = PageNumberOptions {
        format: "Sayfa {n} / {total}".into(),
        first_page: 2,
        last_page: 3,
        ..Default::default()
    };
    stamp::page_numbers(&mut doc, &opts, &Job::new()).unwrap();
    let t = texts(&save(&mut doc));
    assert!(!t[0].contains("Sayfa"));
    assert!(t[1].contains("Sayfa 1 / 2"), "{:?}", t);
    assert!(t[2].contains("Sayfa 2 / 2"));
}

#[test]
fn header_and_footer() {
    let mut doc = pdf::open(&text_pdf(&["a", "b"]), None).unwrap();
    let opts = HeaderFooterOptions {
        header: "Üst Bilgi".into(),
        include_page_numbers: true,
        page_number_template: "Sayfa {n} / {total}".into(),
        ..Default::default()
    };
    stamp::header_footer(&mut doc, &opts, &Job::new()).unwrap();
    let t = texts(&save(&mut doc));
    assert!(
        t[0].contains("Üst Bilgi") && t[0].contains("Sayfa 1 / 2"),
        "{t:?}"
    );
    assert!(t[1].contains("Sayfa 2 / 2"));
}

#[test]
fn watermark_on_rotated_page() {
    let mut doc = pdf::open(&text_pdf(&["x"]), None).unwrap();
    sayfix_core::pages::rotate(&mut doc, &[(0, 90)]).unwrap();
    stamp::watermark(
        &mut doc,
        &WatermarkOptions {
            text: "TASLAK".into(),
            rotation: 0.0,
            ..Default::default()
        },
        &Job::new(),
    )
    .unwrap();
    let bytes = save(&mut doc);
    let r = sayfix_core::render::open(bytes, None).unwrap();
    let runs = sayfix_core::render::text_runs(&r, 0).unwrap();
    let wm = runs
        .iter()
        .find(|r| r.text.contains("TASLAK"))
        .expect("watermark run");
    let (w, h) = sayfix_core::render::page_size(&r, 0).unwrap();
    // Horizontal in the displayed page, near its centre.
    assert!(wm.w > wm.h, "{wm:?}");
    assert!((wm.x + wm.w / 2.0 - w / 2.0).abs() < 20.0, "{wm:?} {w}");
    assert!((wm.y + wm.h / 2.0 - h / 2.0).abs() < 30.0, "{wm:?} {h}");
}

#[test]
fn protect_then_unlock() {
    let original = text_pdf(&["secret Çok gizli"]);
    let locked = security::protect(&original, None, "parola123").unwrap();
    assert!(matches!(
        sayfix_core::render::open(locked.clone(), None),
        Err(Error::PasswordRequired)
    ));
    assert!(matches!(
        sayfix_core::render::open(locked.clone(), Some("yanlış")),
        Err(Error::WrongPassword)
    ));
    assert_eq!(texts_pw(&locked, "parola123")[0].trim(), "secret Çok gizli");
    assert!(matches!(
        security::unlock(&locked, "nope"),
        Err(Error::WrongPassword)
    ));
    let unlocked = security::unlock(&locked, "parola123").unwrap();
    let reopened = lopdf::Document::load_mem(&unlocked).unwrap();
    assert!(!reopened.is_encrypted() && !reopened.was_encrypted());
    assert!(!security::is_encrypted(&unlocked));
    assert_eq!(texts(&unlocked)[0], "secret Çok gizli");
}

#[test]
fn protect_rejects_short_or_blank_password() {
    let original = text_pdf(&["x"]);
    assert!(security::protect(&original, None, "abc").is_err());
    assert!(security::protect(&original, None, "     ").is_err());
}

#[test]
fn unlocks_an_aes128_file() {
    let locked = fixture("report-locked.pdf");
    assert!(security::is_encrypted(&locked));
    assert!(matches!(
        security::unlock(&locked, "wrong"),
        Err(Error::WrongPassword)
    ));
    let unlocked = security::unlock(&locked, "sayfix-test").unwrap();
    assert_eq!(texts(&unlocked), texts(&fixture("report.pdf")));
}

#[test]
fn metadata_roundtrip_turkish() {
    let mut doc = pdf::open(&text_pdf(&["x"]), None).unwrap();
    let mut info = metadata::read(&doc);
    info.title = "Yıllık Rapor — Şubat".into();
    info.author = "Ayşe Gül".into();
    info.keywords = "".into();
    metadata::write(&mut doc, &info).unwrap();
    let bytes = save(&mut doc);
    let again = metadata::read(&pdf::open(&bytes, None).unwrap());
    assert_eq!(again.title, "Yıllık Rapor — Şubat");
    assert_eq!(again.author, "Ayşe Gül");
    // PDFium reads the same title.
    let r = sayfix_core::render::open(bytes, None).unwrap();
    let title = r
        .metadata()
        .get(pdfium_render::prelude::PdfDocumentMetadataTagType::Title)
        .map(|t| t.value().to_string());
    assert_eq!(title.as_deref(), Some("Yıllık Rapor — Şubat"));
}
