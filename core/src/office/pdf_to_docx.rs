// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! PDF → Word: a searchable-text export (one paragraph per text line, page
//! breaks between pages). Layout, images and fonts are not reproduced.

use crate::error::{Error, Result};
use crate::job::Job;
use crate::render;
use std::io::Write;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;

const ROOT_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;

const DOC_RELS: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#;

const STYLES: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/><w:lang w:val="tr-TR"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="80" w:line="259" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults></w:styles>"#;

/// Text as XML character data. Characters that XML 1.0 forbids are dropped.
pub fn escape(value: &str) -> String {
    let allowed = |c: &char| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}');
    value
        .chars()
        .filter(allowed)
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// One text line as a paragraph; tabs become Word tabs. `new_page` starts the
/// paragraph on a new page.
fn paragraph(line: &str, new_page: bool) -> String {
    let mut xml = String::from("<w:p>");
    if new_page {
        xml.push_str("<w:pPr><w:pageBreakBefore/></w:pPr>");
    }
    let cells: Vec<String> = line
        .trim_end()
        .split('\t')
        .map(|cell| format!(r#"<w:t xml:space="preserve">{}</w:t>"#, escape(cell)))
        .collect();
    xml.push_str(&format!("<w:r>{}</w:r></w:p>", cells.join("<w:tab/>")));
    xml
}

/// Builds document.xml from page texts. A4, 2 cm margins.
pub fn document_xml(pages: &[String]) -> String {
    let mut xml = String::from(concat!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
        r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>"#
    ));
    for (number, page) in pages.iter().enumerate() {
        // An empty page still needs a paragraph to exist.
        let lines = if page.trim().is_empty() { "\n" } else { page };
        for (i, line) in lines.lines().enumerate() {
            xml.push_str(&paragraph(line, i == 0 && number > 0));
        }
    }
    xml.push_str(concat!(
        r#"<w:sectPr><w:pgSz w:w="11906" w:h="16838"/><w:pgMar w:top="1134" w:right="1134" "#,
        r#"w:bottom="1134" w:left="1134" w:header="567" w:footer="567" w:gutter="0"/></w:sectPr>"#,
        "</w:body></w:document>"
    ));
    xml
}

pub fn build_docx(pages: &[String]) -> Result<Vec<u8>> {
    let mut out = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut out);
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (name, data) in [
            ("[Content_Types].xml", CONTENT_TYPES.to_string()),
            ("_rels/.rels", ROOT_RELS.to_string()),
            ("word/_rels/document.xml.rels", DOC_RELS.to_string()),
            ("word/styles.xml", STYLES.to_string()),
            ("word/document.xml", document_xml(pages)),
        ] {
            zip.start_file(name, options)?;
            zip.write_all(data.as_bytes())?;
        }
        zip.finish()?;
    }
    Ok(out.into_inner())
}

/// Converts a PDF's text layer to DOCX.
pub fn convert(bytes: Vec<u8>, password: Option<&str>, job: &Job) -> Result<Vec<u8>> {
    let doc = render::open(bytes, password)?;
    let pages = render::all_text(&doc, job)?;
    let pages: Vec<String> = pages
        .into_iter()
        .map(|p| p.replace("\r\n", "\n").replace('\r', "\n"))
        .collect();
    if pages.iter().all(|p| p.trim().is_empty()) {
        return Err(Error::invalid(
            "this PDF has no text layer; run Extract Text with OCR first",
        ));
    }
    build_docx(&pages)
}
