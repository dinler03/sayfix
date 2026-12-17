// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::business::{self, Kind, Line, Paper, Party};
use sayfix_core::draw::Rgb;

fn sample(kind: Kind, turkish: bool, items: usize) -> Paper {
    Paper {
        kind,
        number: "2026-001".into(),
        date: "08.12.2026".into(),
        second_date: "08.01.2027".into(),
        seller: Party {
            name: "Şirin Yazılım Ltd. Şti.".into(),
            address: "Çankaya, Ankara".into(),
            email: "info@example.com".into(),
            ..Default::default()
        },
        customer: Party {
            name: "Güneş İnşaat".into(),
            address: "Kadıköy, İstanbul".into(),
            ..Default::default()
        },
        lines: (0..items)
            .map(|i| Line {
                description: format!("Danışmanlık hizmeti {}", i + 1),
                quantity: 2.0,
                price: 1250.5,
            })
            .collect(),
        currency: "TRY".into(),
        tax_name: "KDV".into(),
        tax_percent: 20.0,
        note: "Ödeme IBAN ile yapılmalıdır.".into(),
        paid_by: "Havale".into(),
        accent: Rgb(0.1, 0.4, 0.7),
        logo: None,
        turkish,
    }
}

#[test]
fn totals_and_money_format() {
    let d = sample(Kind::Invoice, true, 3);
    let t = business::totals(&d);
    assert_eq!(t.subtotal, 750300);
    assert_eq!(t.tax, 150060);
    assert_eq!(t.total, 900360);
    assert_eq!(business::money(900360, "TRY", true), "9.003,60 ₺");
    assert_eq!(business::money(123456789, "USD", false), "$1,234,567.89");
    assert_eq!(business::money(5, "CHF", false), "0.05 CHF");
}

#[test]
fn invoice_pdf_has_text_and_totals() {
    let pdf = business::build(&sample(Kind::Invoice, true, 3)).unwrap();
    let t = texts(&pdf).join(" ");
    for needle in [
        "FATURA",
        "Şirin Yazılım Ltd. Şti.",
        "Güneş İnşaat",
        "Danışmanlık hizmeti 1",
        "Ara toplam",
        "7.503,00 ₺",
        "1.500,60 ₺",
        "9.003,60 ₺",
        "Ödeme IBAN ile yapılmalıdır.",
    ] {
        assert!(t.contains(needle), "missing {needle}: {t}");
    }
}

#[test]
fn receipt_and_quote_in_english() {
    let pdf = business::build(&sample(Kind::Receipt, false, 1)).unwrap();
    let t = texts(&pdf).join(" ");
    assert!(
        t.contains("RECEIPT") && t.contains("Total received") && t.contains("PAID WITH"),
        "{t}"
    );
    let pdf = business::build(&sample(Kind::Quote, true, 1)).unwrap();
    let t = texts(&pdf).join(" ");
    assert!(t.contains("TEKLİF") && t.contains("Son geçerlilik"), "{t}");
}

#[test]
fn many_items_paginate() {
    let pdf = business::build(&sample(Kind::Invoice, true, 60)).unwrap();
    assert!(page_count(&pdf) >= 2);
    let t = texts(&pdf).join(" ");
    assert!(t.contains("Danışmanlık hizmeti 60") && t.contains("1 / "));
}

#[test]
fn validation() {
    let mut d = sample(Kind::Invoice, true, 1);
    d.lines.clear();
    assert!(business::build(&d).is_err());
    let mut d = sample(Kind::Invoice, true, 1);
    d.seller.name.clear();
    assert!(business::build(&d).is_err());
    let mut d = sample(Kind::Invoice, true, 1);
    d.lines[0].quantity = f64::NAN;
    assert!(business::build(&d).is_err());
}
