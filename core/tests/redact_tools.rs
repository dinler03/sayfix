// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use sayfix_core::redact::{Area, Options, redact};
use sayfix_core::{Job, render};

/// Two pages with plain Helvetica text in literal strings, so the text is
/// visible in the raw file too.
fn plain_pdf() -> Vec<u8> {
    let content = |lines: &[&str]| {
        let mut s = String::from("BT /F1 20 Tf 72 760 Td 30 TL\n");
        for l in lines {
            s.push_str(&format!("({l}) Tj T*\n"));
        }
        s.push_str("ET");
        s
    };
    let c1 = content(&[
        "Hesap numarasi 99887766 gizli",
        "Bu satir acik kalacak metin",
    ]);
    let c2 = content(&["Ikinci sayfa 99887766 dokunulmaz"]);
    let objs = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 7 0 R >> >> /Contents 4 0 R /Annots [8 0 R] >>".into(),
        format!("<< /Length {} >>\nstream\n{c1}\nendstream", c1.len()),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Resources << /Font << /F1 7 0 R >> >> /Contents 6 0 R >>".into(),
        format!("<< /Length {} >>\nstream\n{c2}\nendstream", c2.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
        "<< /Type /Annot /Subtype /Text /Rect [400 700 420 720] /Contents (Not: 99887766) >>".into(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objs.len() + 1
        )
        .bytes(),
    );
    out
}

/// Box around the first occurrence of `word` on `page`, from PDFium.
fn word_box(pdf: &[u8], page: usize, word: &str) -> Area {
    let doc = render::open(pdf.to_vec(), None).unwrap();
    let chars = render::page_chars(&doc, page).unwrap();
    let text: Vec<char> = chars.iter().map(|c| c.ch).collect();
    let needle: Vec<char> = word.chars().collect();
    let start = text
        .windows(needle.len())
        .position(|w| w == needle.as_slice())
        .expect("word on page");
    let cs = &chars[start..start + needle.len()];
    let x0 = cs.iter().map(|c| c.x).fold(f32::MAX, f32::min);
    let y0 = cs.iter().map(|c| c.y).fold(f32::MAX, f32::min);
    let x1 = cs.iter().map(|c| c.x + c.w).fold(f32::MIN, f32::max);
    let y1 = cs.iter().map(|c| c.y + c.h).fold(f32::MIN, f32::max);
    Area {
        page,
        x: x0 - 1.0,
        y: y0 - 1.0,
        w: x1 - x0 + 2.0,
        h: y1 - y0 + 2.0,
    }
}

/// Every stream of the file, decompressed, as text.
fn all_streams(pdf: &[u8]) -> String {
    let doc = lopdf::Document::load_mem(pdf).unwrap();
    let mut all = String::new();
    for object in doc.objects.values() {
        match object {
            lopdf::Object::Stream(s) => {
                let data = s
                    .decompressed_content()
                    .unwrap_or_else(|_| s.content.clone());
                all.push_str(&String::from_utf8_lossy(&data));
            }
            other => all.push_str(&format!("{other:?}")),
        }
        all.push('\n');
    }
    all
}

#[test]
fn redacted_text_is_gone_from_the_file() {
    let input = plain_pdf();
    assert!(all_streams(&input).contains("99887766"));
    let mark = word_box(&input, 0, "99887766");
    let (out, report) = redact(&input, None, &[mark], Options::default(), &Job::new()).unwrap();
    assert_eq!(report.pages, vec![0]);
    let raw = all_streams(&out);
    // Page 2 still has its own copy of the number; nothing else may.
    assert_eq!(raw.matches("99887766").count(), 1, "only page 2 keeps it");
    assert!(raw.contains("Ikinci sayfa 99887766"));
    assert!(
        !raw.contains("Hesap numarasi"),
        "old content of page 1 is gone"
    );
    assert!(!raw.contains("Not: "), "annotation of page 1 is gone");

    let doc = render::open(out.clone(), None).unwrap();
    assert_eq!(render::page_count(&doc), 2);
    let p1 = render::page_text(&doc, 0).unwrap();
    assert!(!p1.contains("99887766"), "{p1}");
    let p2 = render::page_text(&doc, 1).unwrap();
    assert!(p2.contains("99887766"), "page 2 untouched: {p2}");
    // The box is black in the rendered page.
    let img = render::render_dpi(&doc, 0, 72.0).unwrap();
    let (cx, cy) = (mark.x + mark.w / 2.0, mark.y + mark.h / 2.0);
    let px = img.get_pixel(cx as u32, cy as u32).0;
    assert!(px[0] < 30 && px[1] < 30 && px[2] < 30, "{px:?}");
    if sayfix_core::ocr::available() {
        assert!(report.searchable);
        assert!(p1.to_lowercase().contains("metin"), "OCR layer: {p1}");
    }
}

#[test]
fn redaction_without_text_layer_and_bad_input() {
    let input = plain_pdf();
    let mark = word_box(&input, 0, "gizli");
    let options = Options {
        searchable: false,
        ..Options::default()
    };
    let (out, report) = redact(&input, None, &[mark], options, &Job::new()).unwrap();
    assert!(!report.searchable);
    let doc = render::open(out, None).unwrap();
    assert!(render::page_text(&doc, 0).unwrap().trim().is_empty());
    assert!(redact(&input, None, &[], Options::default(), &Job::new()).is_err());
    let far = Area { page: 9, ..mark };
    assert!(redact(&input, None, &[far], Options::default(), &Job::new()).is_err());
}
