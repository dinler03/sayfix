// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::convert::{self, Enhance, ImagePdfOptions, Orientation, PageSize};
use sayfix_core::{Job, ocr, render};

fn png(w: u32, h: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(w, h, image::Rgba(rgba))
        .write_to(&mut out, image::ImageFormat::Png)
        .unwrap();
    out.into_inner()
}

fn jpeg(w: u32, h: u32) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(w, h, |x, _| image::Rgb([(x % 255) as u8, 100, 50]))
        .write_to(&mut out, image::ImageFormat::Jpeg)
        .unwrap();
    out.into_inner()
}

#[test]
fn images_to_a4_pages() {
    let images = vec![
        ("a.jpg".to_string(), jpeg(800, 600)),
        ("b.png".to_string(), png(300, 600, [0, 0, 255, 128])),
    ];
    let pdf = convert::images_to_pdf(&images, &ImagePdfOptions::default(), &Job::new()).unwrap();
    let doc = render::open(pdf.clone(), None).unwrap();
    assert_eq!(render::page_count(&doc), 2);
    let (w, h) = render::page_size(&doc, 0).unwrap();
    assert!(w > h, "landscape image gets a landscape A4 page");
    let (w2, h2) = render::page_size(&doc, 1).unwrap();
    assert!((w2 - 595.3).abs() < 1.0 && (h2 - 841.9).abs() < 1.0);
    // JPEG stored as-is (DCTDecode), PNG with transparency has an SMask.
    let s = String::from_utf8_lossy(&pdf);
    assert!(s.contains("DCTDecode"));
    let lo = lopdf::Document::load_mem(&pdf).unwrap();
    assert!(
        lo.objects
            .values()
            .any(|o| matches!(o, lopdf::Object::Stream(st) if st.dict.has(b"SMask")))
    );
}

#[test]
fn image_fit_page_and_document_enhance() {
    let images = vec![("a.jpg".to_string(), jpeg(400, 200))];
    let opts = ImagePdfOptions {
        page: PageSize::Fit,
        orientation: Orientation::Auto,
        margin: 0.0,
        enhance: Enhance::Document,
    };
    let pdf = convert::images_to_pdf(&images, &opts, &Job::new()).unwrap();
    let doc = render::open(pdf, None).unwrap();
    let (w, h) = render::page_size(&doc, 0).unwrap();
    assert!(
        (w - 300.0).abs() < 1.0 && (h - 150.0).abs() < 1.0,
        "{w}x{h}"
    );
}

#[test]
fn bad_image_is_reported() {
    let images = vec![("x.png".to_string(), b"nope".to_vec())];
    assert!(convert::images_to_pdf(&images, &ImagePdfOptions::default(), &Job::new()).is_err());
    assert!(convert::images_to_pdf(&[], &ImagePdfOptions::default(), &Job::new()).is_err());
}

#[test]
fn text_layer_extraction() {
    let pdf = text_pdf(&["Birinci sayfa", "İkinci sayfa"]);
    let out = ocr::text_layer(pdf, None, &Job::new()).unwrap();
    assert!(out.text.contains("Birinci sayfa") && out.text.contains("İkinci sayfa"));
    assert!(ocr::text_layer(text_pdf(&[""]), None, &Job::new()).is_err());
}

#[cfg(feature = "ocr")]
#[test]
fn ocr_reads_turkish_from_scanned_page() {
    use sayfix_core::draw::{Canvas, Rgb};
    use sayfix_core::fonts::{Face, FontSet};
    use sayfix_core::newdoc::NewDoc;
    // Make a text page, render it to an image, and wrap the image in a PDF (a "scan").
    let mut nd = NewDoc::new();
    let mut fonts = FontSet::new();
    let page = nd.add_page(595.0, 842.0);
    let mut c = Canvas::new(&nd.doc, page);
    let f = fonts.get(&mut nd.doc, Face::Regular).unwrap();
    c.text(
        &nd.doc,
        f,
        "Çalışma Şeker Günü",
        60.0,
        700.0,
        32.0,
        Rgb::BLACK,
        0.0,
        1.0,
    );
    c.text(
        &nd.doc,
        f,
        "Hello world document",
        60.0,
        640.0,
        32.0,
        Rgb::BLACK,
        0.0,
        1.0,
    );
    c.commit(&mut nd.doc).unwrap();
    fonts.finish(&mut nd.doc).unwrap();
    let mut d = nd.finish(None).unwrap();
    let text_pdf = sayfix_core::pdf::save(&mut d).unwrap();
    let r = render::open(text_pdf, None).unwrap();
    let img = render::render_dpi(&r, 0, 200.0).unwrap();
    let png = render::encode(&img, render::ImageFormat::Png, 90).unwrap();
    let scan = convert::images_to_pdf(
        &[("scan.png".into(), png)],
        &ImagePdfOptions {
            page: PageSize::A4,
            ..Default::default()
        },
        &Job::new(),
    )
    .unwrap();
    assert!(
        ocr::text_layer(scan.clone(), None, &Job::new()).is_err(),
        "scan has no text layer"
    );
    let out = ocr::ocr(scan, None, 5, "tur+eng", &Job::new()).unwrap();
    eprintln!("OCR: {}", out.text);
    assert!(out.text.contains("Çalışma"), "{}", out.text);
    assert!(out.text.contains("Şeker"), "{}", out.text);
    assert!(out.text.contains("Hello"), "{}", out.text);
}
