// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::forms::{self, FieldKind, FieldPlacement, FieldValue};
use sayfix_core::{Job, flatten, pdf};

fn placements() -> Vec<FieldPlacement> {
    let f = |name: &str, kind: FieldKind, y: f32, w: f32, h: f32| FieldPlacement {
        name: name.into(),
        kind,
        page: 0,
        x: 72.0,
        y,
        w,
        h,
        required: false,
    };
    vec![
        f("ad", FieldKind::Text, 100.0, 200.0, 20.0),
        f("adres", FieldKind::Multiline, 140.0, 300.0, 60.0),
        f("onay", FieldKind::Checkbox, 220.0, 14.0, 14.0),
        FieldPlacement {
            x: 72.0,
            ..f(
                "r1",
                FieldKind::Radio {
                    group: "cinsiyet".into(),
                    value: "kadin".into(),
                },
                260.0,
                14.0,
                14.0,
            )
        },
        FieldPlacement {
            x: 120.0,
            ..f(
                "r2",
                FieldKind::Radio {
                    group: "cinsiyet".into(),
                    value: "erkek".into(),
                },
                260.0,
                14.0,
                14.0,
            )
        },
        f(
            "sehir",
            FieldKind::Dropdown {
                options: vec!["İstanbul".into(), "Ankara".into(), "İzmir".into()],
            },
            300.0,
            150.0,
            20.0,
        ),
    ]
}

#[test]
fn creates_real_acroform_fields() {
    let mut doc = pdf::open(&text_pdf(&["Form"]), None).unwrap();
    forms::create_fields(&mut doc, &placements()).unwrap();
    let bytes = save(&mut doc);
    let doc = pdf::open(&bytes, None).unwrap();
    assert!(doc.catalog().unwrap().has(b"AcroForm"));
    let fields = forms::read_fields(&doc);
    let kinds: Vec<(&str, &str)> = fields
        .iter()
        .map(|f| (f.name.as_str(), f.kind.as_str()))
        .collect();
    assert!(kinds.contains(&("ad", "text")));
    assert!(kinds.contains(&("adres", "text")));
    assert!(fields.iter().any(|f| f.name == "adres" && f.multiline));
    assert!(kinds.contains(&("onay", "checkbox")));
    assert_eq!(
        fields
            .iter()
            .filter(|f| f.kind == "radio" && f.name == "cinsiyet")
            .count(),
        2
    );
    assert!(
        fields
            .iter()
            .any(|f| f.kind == "choice" && f.options == vec!["İstanbul", "Ankara", "İzmir"])
    );
    // Geometry round-trips.
    let ad = fields.iter().find(|f| f.name == "ad").unwrap();
    assert!((ad.x - 72.0).abs() < 0.5 && (ad.y - 100.0).abs() < 0.5 && (ad.w - 200.0).abs() < 0.5);
    // PDFium sees the form fields too.
    let r = sayfix_core::render::open(bytes, None).unwrap();
    let page = r.pages().get(0).unwrap();
    let widgets = page
        .annotations()
        .iter()
        .filter(|a| a.as_form_field().is_some())
        .count();
    assert_eq!(widgets, 6);
}

#[test]
fn fill_then_flatten_shows_values() {
    let mut doc = pdf::open(&text_pdf(&["Form"]), None).unwrap();
    forms::create_fields(&mut doc, &placements()).unwrap();
    forms::fill(
        &mut doc,
        &[
            ("ad".into(), FieldValue::Text("Ayşe Çağlar".into())),
            ("onay".into(), FieldValue::Bool(true)),
            ("cinsiyet".into(), FieldValue::Choice("kadin".into())),
            ("sehir".into(), FieldValue::Choice("İzmir".into())),
        ],
    )
    .unwrap();
    let bytes = save(&mut doc);
    let doc2 = pdf::open(&bytes, None).unwrap();
    let fields = forms::read_fields(&doc2);
    assert_eq!(
        fields.iter().find(|f| f.name == "ad").unwrap().value,
        FieldValue::Text("Ayşe Çağlar".into())
    );
    assert_eq!(
        fields.iter().find(|f| f.name == "onay").unwrap().value,
        FieldValue::Bool(true)
    );
    let radios: Vec<_> = fields.iter().filter(|f| f.kind == "radio").collect();
    assert!(
        radios
            .iter()
            .any(|f| f.export == "kadin" && f.value == FieldValue::Bool(true))
    );
    assert!(
        radios
            .iter()
            .any(|f| f.export == "erkek" && f.value == FieldValue::Bool(false))
    );
    let mut flat = doc2.clone();
    flatten::flatten(&mut flat).unwrap();
    let flat_bytes = save(&mut flat);
    let t = texts(&flat_bytes);
    assert!(
        t[0].contains("Ayşe Çağlar") && t[0].contains("İzmir"),
        "{t:?}"
    );
    assert!(
        !pdf::open(&flat_bytes, None)
            .unwrap()
            .catalog()
            .unwrap()
            .has(b"AcroForm")
    );
}

#[test]
fn rejects_bad_fields() {
    let mut doc = pdf::open(&text_pdf(&["Form"]), None).unwrap();
    assert!(forms::create_fields(&mut doc, &[]).is_err());
    let bad = FieldPlacement {
        name: "x".into(),
        kind: FieldKind::Dropdown { options: vec![] },
        page: 0,
        x: 1.0,
        y: 1.0,
        w: 50.0,
        h: 20.0,
        required: false,
    };
    assert!(forms::create_fields(&mut doc, &[bad]).is_err());
    let off_page = FieldPlacement {
        name: "x".into(),
        kind: FieldKind::Text,
        page: 5,
        x: 1.0,
        y: 1.0,
        w: 50.0,
        h: 20.0,
        required: false,
    };
    assert!(forms::create_fields(&mut doc, &[off_page]).is_err());
}

#[test]
fn suggests_fields_for_a_printed_form() {
    let found = forms::detect(fixture("printed-form.pdf"), None, &Job::new()).unwrap();
    let count = |kind: FieldKind| found.iter().filter(|s| s.kind == kind).count();
    assert_eq!(count(FieldKind::Checkbox), 3, "{found:?}");
    assert_eq!(count(FieldKind::Multiline), 1, "{found:?}");
    assert_eq!(count(FieldKind::Text), 4, "{found:?}");
    let mut labels: Vec<&str> = found
        .iter()
        .filter(|s| s.kind == FieldKind::Text)
        .map(|s| s.label.as_str())
        .collect();
    labels.sort();
    assert_eq!(labels, ["E-mail", "Full name", "Phone", "Signature"]);
    // The e-mail box is drawn at 150,640 with 270 x 24 points on an A4 page.
    let mail = found.iter().find(|s| s.label == "E-mail").unwrap();
    assert!(
        (mail.x - 150.0).abs() < 2.0 && (mail.y - 178.0).abs() < 2.0,
        "{mail:?}"
    );
    assert!(
        (mail.w - 270.0).abs() < 3.0 && (mail.h - 24.0).abs() < 3.0,
        "{mail:?}"
    );
}

#[test]
fn suggests_nothing_over_existing_fields_or_plain_text() {
    let found = forms::detect(fixture("fillable-form.pdf"), None, &Job::new()).unwrap();
    assert!(found.is_empty(), "{found:?}");
    let found = forms::detect(text_pdf(&["O D 8 B düz metin"]), None, &Job::new()).unwrap();
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn fills_an_existing_form() {
    let mut doc = pdf::open(&fixture("fillable-form.pdf"), None).unwrap();
    let fields = forms::read_fields(&doc);
    eprintln!("{fields:?}");
    let text = fields
        .iter()
        .find(|f| f.kind == "text")
        .expect("text field");
    let name = text.name.clone();
    forms::fill(
        &mut doc,
        &[(name.clone(), FieldValue::Text("Değer ğüş".into()))],
    )
    .unwrap();
    let bytes = save(&mut doc);
    let again = forms::read_fields(&pdf::open(&bytes, None).unwrap());
    assert_eq!(
        again.iter().find(|f| f.name == name).unwrap().value,
        FieldValue::Text("Değer ğüş".into())
    );
}
