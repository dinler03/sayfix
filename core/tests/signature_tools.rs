// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::signature::{
    self, CertificateDate, Coverage, Integrity, Report, SignatureInfo, Trust,
};

/// 1 January 2027; the test certificates run from 2026 to 2046.
const NOW: i64 = 1_798_761_600;

fn roots() -> Vec<Vec<u8>> {
    vec![fixture("signature-root.der")]
}

fn check(file: &[u8], password: Option<&str>, roots: &[Vec<u8>], now: i64) -> SignatureInfo {
    match signature::verify(file, password, roots, now) {
        Report::Checked(mut list) if list.len() == 1 => list.remove(0),
        other => panic!("expected one signature: {other:?}"),
    }
}

#[test]
fn good_signatures_in_every_supported_format() {
    for (name, signer, sha1) in [
        ("signed.pdf", "Sayfix Test Signer RSA", false),
        ("signed-p256.pdf", "Sayfix Test Signer EC", false),
        ("signed-sha1.pdf", "Sayfix Test Signer RSA", true),
    ] {
        let s = check(&fixture(name), None, &roots(), NOW);
        assert_eq!(s.integrity, Integrity::Intact, "{name}");
        assert_eq!(s.coverage, Coverage::EntireFile, "{name}");
        assert_eq!(s.trust, Trust::Trusted, "{name}");
        assert_eq!(s.certificate, CertificateDate::InDate, "{name}");
        assert_eq!(s.signer, signer);
        assert_eq!(s.uses_sha1, sha1, "{name}");
        assert!(s.signing_time.is_some(), "{name}");
    }
}

#[test]
fn trust_needs_a_root_and_a_date_in_range() {
    let file = fixture("signed.pdf");
    let s = check(&file, None, &[], NOW);
    assert_eq!(
        (s.integrity, s.trust),
        (Integrity::Intact, Trust::NotTrusted)
    );
    // 2050 and 2020: outside the certificate's dates.
    for (now, status) in [
        (2_524_608_000, CertificateDate::Expired),
        (1_577_836_800, CertificateDate::NotStarted),
    ] {
        let s = check(&file, None, &roots(), now);
        assert_eq!(s.integrity, Integrity::Intact);
        assert_eq!((s.certificate, s.trust), (status, Trust::NotTrusted));
    }
}

#[test]
fn encrypted_file_needs_its_password() {
    let file = fixture("signed-locked.pdf");
    for password in [None, Some("wrong")] {
        let report = signature::verify(&file, password, &roots(), NOW);
        assert!(matches!(report, Report::NeedsPassword));
    }
    let s = check(&file, Some("sayfix-test"), &roots(), NOW);
    assert_eq!((s.integrity, s.trust), (Integrity::Intact, Trust::Trusted));
}

#[test]
fn later_additions_are_reported() {
    let s = check(&fixture("signed-then-extended.pdf"), None, &roots(), NOW);
    assert_eq!(s.integrity, Integrity::Intact);
    assert_eq!(s.coverage, Coverage::EarlierVersion);
}

#[test]
fn changed_content_breaks_the_signature() {
    let original = fixture("signed.pdf");
    let find = |needle: &[u8]| {
        original
            .windows(needle.len())
            .position(|w| w == needle)
            .unwrap()
    };
    for at in [find(b"Signed agreement"), find(b"0.9 0.5 0.1 rg")] {
        let mut changed = original.clone();
        changed[at] ^= 1;
        let s = check(&changed, None, &roots(), NOW);
        assert_eq!(s.integrity, Integrity::Broken);
        assert_eq!(
            (s.trust, s.certificate),
            (Trust::Unknown, CertificateDate::Unknown)
        );
        assert!(s.signer.is_empty());
    }
}

#[test]
fn unsigned_bytes_cannot_hide_in_the_gap() {
    for name in [
        "attack-wide-gap.pdf",
        "attack-comment.pdf",
        "attack-replaced-object.pdf",
    ] {
        let s = check(&fixture(name), None, &roots(), NOW);
        assert_eq!(s.integrity, Integrity::Broken, "{name}");
    }
}

#[test]
fn files_without_signatures() {
    let report = signature::verify(&text_pdf(&["x"]), None, &[], NOW);
    assert!(matches!(report, Report::Checked(list) if list.is_empty()));
    let report = signature::verify(b"junk", None, &[], NOW);
    assert!(matches!(report, Report::Unreadable));
}
