// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::Job;
use sayfix_core::office::{docx, pdf_to_docx};
use std::io::Write;

fn make_docx(body: &str) -> Vec<u8> {
    let doc = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/></w:sectPr></w:body></w:document>"#
    );
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut out);
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("[Content_Types].xml", o).unwrap();
        z.write_all(br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#).unwrap();
        z.start_file("word/document.xml", o).unwrap();
        z.write_all(doc.as_bytes()).unwrap();
        z.finish().unwrap();
    }
    out.into_inner()
}

const BODY: &str = r#"
<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Başlık Ğüşİ</w:t></w:r></w:p>
<w:p><w:r><w:t>Ad</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t>Soyad</w:t></w:r></w:p>
<w:p><w:r><w:t>Birinci satır</w:t></w:r><w:r><w:br/></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>İkinci satır</w:t></w:r></w:p>
<w:tbl><w:tblGrid><w:gridCol w:w="3000"/><w:gridCol w:w="3000"/></w:tblGrid>
<w:tr><w:tc><w:p><w:r><w:t>Hücre A1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Hücre B1</w:t></w:r></w:p></w:tc></w:tr>
<w:tr><w:tc><w:p><w:r><w:t>Çay</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Şeker</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:r><w:br w:type="page"/></w:r></w:p>
<w:p><w:r><w:t>Yeni sayfa ışık</w:t></w:r></w:p>"#;

#[test]
fn word_to_pdf_keeps_text_breaks_tabs_tables_page_breaks() {
    let pdf = docx::to_pdf(make_docx(BODY), &Job::new()).unwrap();
    let doc = sayfix_core::render::open(pdf.clone(), None).unwrap();
    assert_eq!(sayfix_core::render::page_count(&doc), 2);
    let (w, h) = sayfix_core::render::page_size(&doc, 0).unwrap();
    assert!(
        (w - 595.3).abs() < 1.0 && (h - 841.9).abs() < 1.0,
        "A4 from sectPr"
    );
    let p1 = sayfix_core::render::page_text(&doc, 0).unwrap();
    for needle in [
        "Başlık Ğüşİ",
        "Birinci satır",
        "İkinci satır",
        "Hücre A1",
        "Hücre B1",
        "Çay",
        "Şeker",
    ] {
        assert!(p1.contains(needle), "missing {needle} in {p1}");
    }
    // Line break: the two lines are on separate lines.
    let lines: Vec<&str> = p1.lines().collect();
    assert!(
        lines.iter().any(|l| l.trim() == "Birinci satır"),
        "{lines:?}"
    );
    // Tab: Ad and Soyad are separated by more than a space.
    let runs = sayfix_core::render::text_runs(&doc, 0).unwrap();
    let ad = runs.iter().find(|r| r.text.trim() == "Ad").expect("Ad run");
    let soyad = runs
        .iter()
        .find(|r| r.text.trim() == "Soyad")
        .expect("Soyad run");
    assert!(soyad.x - (ad.x + ad.w) > 10.0, "tab gap {ad:?} {soyad:?}");
    assert!(
        sayfix_core::render::page_text(&doc, 1)
            .unwrap()
            .contains("Yeni sayfa ışık")
    );
}

#[test]
fn word_to_pdf_sample_letter() {
    let pdf = docx::to_pdf(fixture("letter.docx"), &Job::new()).unwrap();
    assert!(page_count(&pdf) >= 1);
    assert!(!texts(&pdf)[0].is_empty());
}

#[test]
fn word_rejects_bad_input() {
    assert!(docx::to_pdf(b"not a zip".to_vec(), &Job::new()).is_err());
    assert!(docx::to_pdf(make_docx(""), &Job::new()).is_err());
}

#[test]
fn zip_bomb_is_refused() {
    // 300 MB of zeros compresses to a few hundred KB.
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut out);
        let o = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        z.start_file("word/document.xml", o).unwrap();
        let chunk = vec![b' '; 1024 * 1024];
        for _ in 0..40 {
            z.write_all(&chunk).unwrap();
        }
        z.finish().unwrap();
    }
    let err = docx::to_pdf(out.into_inner(), &Job::new()).unwrap_err();
    assert!(matches!(err, sayfix_core::Error::TooLarge(_)), "{err:?}");
}

#[test]
fn path_traversal_entries_are_refused() {
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut out);
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("../../evil.xml", o).unwrap();
        z.write_all(b"x").unwrap();
        z.finish().unwrap();
    }
    assert!(docx::to_pdf(out.into_inner(), &Job::new()).is_err());
}

#[test]
fn pdf_to_word_roundtrip() {
    let pdf = text_pdf(&["Merhaba dünya ığüşöç", "İkinci sayfa"]);
    let docx_bytes = pdf_to_docx::convert(pdf, None, &Job::new()).unwrap();
    let content = docx::read(docx_bytes.clone()).unwrap();
    let all: Vec<String> = content
        .blocks
        .iter()
        .filter_map(|b| match b {
            docx::Block::Para { para, .. } => Some(
                para.spans
                    .iter()
                    .map(|s| s.text.clone())
                    .collect::<String>(),
            ),
            _ => None,
        })
        .collect();
    assert!(
        all.iter().any(|t| t.contains("Merhaba dünya ığüşöç")),
        "{all:?}"
    );
    assert!(all.iter().any(|t| t.contains("İkinci sayfa")));
    // Only the first line of the second page starts a new page.
    let new_pages = content.blocks.iter().filter(|b| {
        matches!(
            b,
            docx::Block::Para {
                page_break_before: true,
                ..
            }
        )
    });
    assert_eq!(new_pages.count(), 1);
    // And back to PDF: two pages.
    assert_eq!(
        page_count(&docx::to_pdf(docx_bytes, &Job::new()).unwrap()),
        2
    );
}

#[test]
fn pdf_to_word_without_text_fails() {
    assert!(pdf_to_docx::convert(text_pdf(&[""]), None, &Job::new()).is_err());
}

fn make_pptx() -> Vec<u8> {
    let ns = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
    let pres = format!(
        r#"<?xml version="1.0"?><p:presentation {ns}><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId3"/></p:sldIdLst><p:sldSz cx="12192000" cy="6858000"/></p:presentation>"#
    );
    let pres_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId2" Type="slide" Target="slides/slide1.xml"/><Relationship Id="rId3" Type="slide" Target="slides/slide2.xml"/></Relationships>"#;
    let slide1 = format!(
        r#"<?xml version="1.0"?><p:sld {ns}><p:cSld><p:spTree>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="914400" y="457200"/><a:ext cx="10363200" cy="1143000"/></a:xfrm><a:prstGeom prst="rect"/></p:spPr>
<p:txBody><a:bodyPr anchor="ctr"/><a:p><a:pPr algn="ctr"/><a:r><a:rPr sz="4000" b="1"/><a:t>Merhaba Sunum ğş</a:t></a:r></a:p></p:txBody></p:sp>
<p:sp><p:nvSpPr><p:cNvPr id="3" name="Box"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="914400" y="2286000"/><a:ext cx="3048000" cy="1524000"/></a:xfrm><a:prstGeom prst="rect"/><a:solidFill><a:srgbClr val="1F77B4"/></a:solidFill></p:spPr>
<p:txBody><a:bodyPr/><a:p><a:r><a:rPr sz="1800"><a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill></a:rPr><a:t>Kutu içi</a:t></a:r></a:p></p:txBody></p:sp>
<p:pic><p:nvPicPr><p:cNvPr id="4" name="Pic"/><p:cNvPicPr/><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rIdImg"/></p:blipFill><p:spPr><a:xfrm><a:off x="6096000" y="2286000"/><a:ext cx="1524000" cy="1524000"/></a:xfrm></p:spPr></p:pic>
</p:spTree></p:cSld></p:sld>"#
    );
    let slide1_rels = r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rIdImg" Type="image" Target="../media/image1.png"/></Relationships>"#;
    let slide2 = format!(
        r#"<?xml version="1.0"?><p:sld {ns}><p:cSld><p:bg><p:bgPr><a:solidFill><a:srgbClr val="FFEEDD"/></a:solidFill></p:bgPr></p:bg><p:spTree>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="T"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="914400" y="914400"/><a:ext cx="6000000" cy="800000"/></a:xfrm></p:spPr><p:txBody><a:bodyPr/><a:p><a:r><a:t>İkinci slayt</a:t></a:r></a:p></p:txBody></p:sp>
</p:spTree></p:cSld></p:sld>"#
    );
    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(8, 8, image::Rgb([200, 30, 30]))
        .write_to(&mut png, image::ImageFormat::Png)
        .unwrap();
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut out);
        let o = zip::write::SimpleFileOptions::default();
        for (name, data) in [
            ("[Content_Types].xml", br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"/>"#.to_vec()),
            ("ppt/presentation.xml", pres.into_bytes()),
            ("ppt/_rels/presentation.xml.rels", pres_rels.as_bytes().to_vec()),
            ("ppt/slides/slide1.xml", slide1.into_bytes()),
            ("ppt/slides/_rels/slide1.xml.rels", slide1_rels.as_bytes().to_vec()),
            ("ppt/slides/slide2.xml", slide2.into_bytes()),
            ("ppt/media/image1.png", png.into_inner()),
        ] {
            z.start_file(name, o).unwrap();
            z.write_all(&data).unwrap();
        }
        z.finish().unwrap();
    }
    out.into_inner()
}

#[test]
fn powerpoint_to_pdf_keeps_slide_aspect_and_text() {
    let (pdf, skipped) = sayfix_core::office::pptx::to_pdf(make_pptx(), &Job::new()).unwrap();
    assert_eq!(skipped, 0);
    let doc = sayfix_core::render::open(pdf.clone(), None).unwrap();
    assert_eq!(sayfix_core::render::page_count(&doc), 2);
    let (w, h) = sayfix_core::render::page_size(&doc, 0).unwrap();
    assert!(
        (w - 960.0).abs() < 0.5 && (h - 540.0).abs() < 0.5,
        "{w}x{h}"
    );
    let t = texts(&pdf);
    assert!(
        t[0].contains("Merhaba Sunum ğş") && t[0].contains("Kutu içi"),
        "{t:?}"
    );
    assert!(t[1].contains("İkinci slayt"));
    // The picture is drawn: a red pixel where it sits.
    let img = sayfix_core::render::render(&doc, 0, 960).unwrap();
    let p = img.get_pixel(540, 240).0;
    assert!(p[0] > 150 && p[1] < 80, "{p:?}");
    // Slide 2 background colour.
    let img2 = sayfix_core::render::render(&doc, 1, 960).unwrap();
    let bg = img2.get_pixel(900, 500).0;
    assert!(
        bg[0] > 240 && bg[1] > 220 && bg[2] > 200 && bg[2] < 230,
        "{bg:?}"
    );
}

#[test]
fn powerpoint_sample_slides() {
    let (pdf, _) = sayfix_core::office::pptx::to_pdf(fixture("slides.pptx"), &Job::new()).unwrap();
    assert!(page_count(&pdf) >= 1);
}

#[test]
fn page_chars_give_positions_for_selection() {
    let pdf = common::text_pdf(&["Seçim ğüşıöç"]);
    let doc = sayfix_core::render::open(pdf, None).unwrap();
    let chars = sayfix_core::render::page_chars(&doc, 0).unwrap();
    let text: String = chars.iter().map(|c| c.ch).collect();
    assert!(text.contains("Seçim ğüşıöç"), "{text:?}");
    let boxed: Vec<_> = chars.iter().filter(|c| c.has_box()).collect();
    assert!(boxed.len() >= 11);
    // Drawn at x = 72 pt, baseline 700 pt from the bottom of a 842 pt page,
    // so the boxes sit near y = 842 - 700 - 18 in visual coordinates.
    let first = boxed[0];
    assert!((first.x - 72.0).abs() < 3.0, "{first:?}");
    assert!(first.y > 110.0 && first.y < 150.0, "{first:?}");
    assert!(boxed.windows(2).all(|w| w[1].x >= w[0].x), "left to right");
}
