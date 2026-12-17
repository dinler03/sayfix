// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::draw::Rgb;
use sayfix_core::edit::{self, Edits, Element};
use sayfix_core::{Job, pdf, render};

#[test]
fn adds_text_shapes_and_image() {
    let mut doc = pdf::open(&text_pdf(&["Original", "Two"]), None).unwrap();
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_pixel(10, 5, image::Rgba([0, 0, 200, 255]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let edits = Edits {
        elements: vec![
            (
                0,
                Element::Text {
                    x: 100.0,
                    y: 300.0,
                    size: 14.0,
                    color: Rgb(0.8, 0.0, 0.0),
                    bold: true,
                    text: "Eklenen metin: ğüşıöç".into(),
                },
            ),
            (
                0,
                Element::Rect {
                    x: 50.0,
                    y: 400.0,
                    w: 100.0,
                    h: 50.0,
                    stroke: Some(Rgb::BLACK),
                    fill: Some(Rgb(0.0, 1.0, 0.0)),
                    width: 2.0,
                    opacity: 1.0,
                },
            ),
            (
                0,
                Element::Ellipse {
                    x: 200.0,
                    y: 400.0,
                    w: 80.0,
                    h: 40.0,
                    stroke: Some(Rgb::BLACK),
                    fill: None,
                    width: 1.0,
                    opacity: 1.0,
                },
            ),
            (
                0,
                Element::Line {
                    x1: 50.0,
                    y1: 500.0,
                    x2: 250.0,
                    y2: 520.0,
                    color: Rgb::BLACK,
                    width: 2.0,
                    arrow: true,
                },
            ),
            (
                1,
                Element::Image {
                    x: 300.0,
                    y: 300.0,
                    w: 100.0,
                    h: 50.0,
                    data: png.into_inner(),
                },
            ),
        ],
        form_values: vec![],
    };
    edit::apply(&mut doc, &edits, &Job::new()).unwrap();
    let bytes = save(&mut doc);
    let t = texts(&bytes);
    assert!(
        t[0].contains("Original") && t[0].contains("Eklenen metin: ğüşıöç"),
        "{t:?}"
    );
    let r = render::open(bytes, None).unwrap();
    let img = render::render(&r, 0, 595).unwrap();
    let green = img.get_pixel(100, 425).0;
    assert!(green[1] > 200 && green[0] < 50, "{green:?}");
    // Text placed at visual (100, 300): a run starting near x=100, y≈300.
    let runs = render::text_runs(&r, 0).unwrap();
    let run = runs.iter().find(|r| r.text.contains("Eklenen")).unwrap();
    assert!(
        (run.x - 100.0).abs() < 2.0 && (run.y - 300.0).abs() < 6.0,
        "{run:?}"
    );
    let img2 = render::render(&r, 1, 595).unwrap();
    let blue = img2.get_pixel(350, 325).0;
    assert!(blue[2] > 150 && blue[0] < 50, "{blue:?}");
}

#[test]
fn retype_covers_old_text_visually() {
    let mut doc = pdf::open(&text_pdf(&["Eski satır"]), None).unwrap();
    let bytes0 = save(&mut doc);
    let r0 = render::open(bytes0, None).unwrap();
    let run = render::text_runs(&r0, 0)
        .unwrap()
        .into_iter()
        .next()
        .unwrap();
    let edits = Edits {
        elements: vec![(
            0,
            Element::Retype {
                x: run.x,
                y: run.y,
                w: run.w,
                h: run.h,
                background: Rgb::WHITE,
                size: run.font_size,
                color: Rgb::BLACK,
                bold: false,
                text: "Yeni satır".into(),
            },
        )],
        form_values: vec![],
    };
    edit::apply(&mut doc, &edits, &Job::new()).unwrap();
    let bytes = save(&mut doc);
    assert!(texts(&bytes)[0].contains("Yeni satır"));
}

#[test]
fn edits_on_rotated_page_land_where_seen() {
    let mut doc = pdf::open(&text_pdf(&["x"]), None).unwrap();
    sayfix_core::pages::rotate(&mut doc, &[(0, 90)]).unwrap();
    let edits = Edits {
        elements: vec![(
            0,
            Element::Rect {
                x: 10.0,
                y: 10.0,
                w: 100.0,
                h: 40.0,
                stroke: None,
                fill: Some(Rgb(1.0, 0.0, 0.0)),
                width: 0.0,
                opacity: 1.0,
            },
        )],
        form_values: vec![],
    };
    edit::apply(&mut doc, &edits, &Job::new()).unwrap();
    let r = render::open(save(&mut doc), None).unwrap();
    let (w, h) = render::page_size(&r, 0).unwrap();
    assert!(w > h);
    let img = render::render(&r, 0, w as u32).unwrap();
    let p = img.get_pixel(60, 30).0;
    assert!(p[0] > 200 && p[1] < 50, "{p:?}");
}
