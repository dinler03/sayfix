// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::batch::{self, Operation};
use sayfix_core::compress::Level;
use sayfix_core::render::ImageFormat;
use sayfix_core::{Job, security};
use std::io::Read;

fn entries(zip: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut a = zip::ZipArchive::new(std::io::Cursor::new(zip.to_vec())).unwrap();
    (0..a.len())
        .map(|i| {
            let mut f = a.by_index(i).unwrap();
            let mut buf = Vec::new();
            f.read_to_end(&mut buf).unwrap();
            (f.name().unwrap().to_string(), buf)
        })
        .collect()
}

fn inputs() -> Vec<(String, Vec<u8>)> {
    vec![
        ("a.pdf".into(), text_pdf(&["A one", "A two"])),
        ("b.pdf".into(), fixture("report.pdf")),
    ]
}

#[test]
fn all_thirteen_operations_work() {
    let locked: Vec<(String, Vec<u8>)> = inputs()
        .into_iter()
        .map(|(n, b)| (n, security::protect(&b, None, "gizli1").unwrap()))
        .collect();
    let ops: Vec<(Operation, Option<&str>, &str)> = vec![
        (Operation::Compress(Level::Balanced), None, "pdf"),
        (Operation::Split { pages_per_file: 1 }, None, ""),
        (
            Operation::ToImages {
                format: ImageFormat::Jpeg,
                dpi: 72.0,
            },
            None,
            "zip",
        ),
        (Operation::ToWord, None, "docx"),
        (Operation::Rotate(90), None, "pdf"),
        (Operation::Protect, Some("parola1"), "pdf"),
        (Operation::RemoveMetadata, None, "pdf"),
        (Operation::Flatten, None, "pdf"),
        (Operation::ExtractText, None, "txt"),
        (Operation::Watermark("TASLAK".into()), None, "pdf"),
        (Operation::PageNumbers("{n}/{total}".into()), None, "pdf"),
        (Operation::Repair, None, "pdf"),
    ];
    for (op, pw, ext) in ops {
        let out = batch::run(&inputs(), &op, pw, &Job::new(), &|e| e.to_string()).unwrap();
        assert_eq!(out.succeeded, 2, "{op:?} {:?}", out.failures);
        let e = entries(&out.zip);
        assert_eq!(e.len(), 2, "{op:?}");
        if !ext.is_empty() {
            assert!(
                e.iter().all(|(n, _)| n.ends_with(ext)),
                "{op:?} {:?}",
                e.iter().map(|x| &x.0).collect::<Vec<_>>()
            );
        }
    }
    let out = batch::run(
        &locked,
        &Operation::Unlock,
        Some("gizli1"),
        &Job::new(),
        &|e| e.to_string(),
    )
    .unwrap();
    assert_eq!(out.succeeded, 2);
    for (_, b) in entries(&out.zip) {
        assert!(!security::is_encrypted(&b));
    }
}

#[test]
fn partial_failures_are_listed() {
    let mut files = inputs();
    files.push(("broken.pdf".into(), b"not a pdf".to_vec()));
    let out = batch::run(&files, &Operation::Rotate(180), None, &Job::new(), &|e| {
        e.to_string()
    })
    .unwrap();
    assert_eq!(out.succeeded, 2);
    let e = entries(&out.zip);
    let failures = e
        .iter()
        .find(|(n, _)| n == "errors.txt")
        .expect("errors.txt");
    assert!(String::from_utf8_lossy(&failures.1).contains("broken.pdf"));
}

#[test]
fn all_failed_is_an_error_and_protect_needs_password() {
    let files = vec![("x.pdf".into(), b"junk".to_vec())];
    assert!(
        batch::run(&files, &Operation::Repair, None, &Job::new(), &|e| e
            .to_string())
        .is_err()
    );
    assert!(
        batch::run(
            &inputs(),
            &Operation::Protect,
            Some("ab"),
            &Job::new(),
            &|e| e.to_string()
        )
        .is_err()
    );
}
