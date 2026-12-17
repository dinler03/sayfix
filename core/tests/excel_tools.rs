// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod common;
use common::*;
use sayfix_core::office::xlsx::{self, Converted};
use sayfix_core::{Error, Job, render};
use std::io::Write;

const MAIN: &str = r#"xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;

fn zip_of(parts: &[(String, String)]) -> Vec<u8> {
    let mut out = std::io::Cursor::new(Vec::new());
    let mut z = zip::ZipWriter::new(&mut out);
    for (name, data) in parts {
        z.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(data.as_bytes()).unwrap();
    }
    z.finish().unwrap();
    out.into_inner()
}

/// A workbook whose sheets have the given XML inside `<worksheet>`.
fn workbook(sheets: &[&str], extra: &[(&str, &str)], after_sheets: &str) -> Vec<u8> {
    let mut list = String::new();
    let mut rels = String::new();
    let mut parts = Vec::new();
    for (i, body) in sheets.iter().enumerate() {
        let n = i + 1;
        list += &format!(r#"<sheet name="S{n}" sheetId="{n}" r:id="rId{n}"/>"#);
        rels += &format!(r#"<Relationship Id="rId{n}" Target="worksheets/sheet{n}.xml"/>"#);
        parts.push((
            format!("xl/worksheets/sheet{n}.xml"),
            format!("<worksheet {MAIN}>{body}</worksheet>"),
        ));
    }
    parts.push((
        "xl/workbook.xml".into(),
        format!("<workbook {MAIN}><sheets>{list}</sheets>{after_sheets}</workbook>"),
    ));
    parts.push((
        "xl/_rels/workbook.xml.rels".into(),
        format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#),
    ));
    for (name, data) in extra {
        parts.push((name.to_string(), data.to_string()));
    }
    zip_of(&parts)
}

fn text(at: &str, value: &str) -> String {
    format!(r#"<c r="{at}" t="inlineStr"><is><t>{value}</t></is></c>"#)
}

fn convert(bytes: Vec<u8>) -> Converted {
    xlsx::to_pdf(bytes, true, &Job::new()).unwrap()
}

fn size(pdf: &[u8], page: usize) -> (f32, f32) {
    render::page_size(&render::open(pdf.to_vec(), None).unwrap(), page).unwrap()
}

fn find(pdf: &[u8], page: usize, text: &str) -> render::TextRun {
    let doc = render::open(pdf.to_vec(), None).unwrap();
    let runs = render::text_runs(&doc, page).unwrap();
    runs.iter()
        .find(|r| r.text.trim() == text)
        .unwrap_or_else(|| panic!("{text} not in {runs:?}"))
        .clone()
}

#[test]
fn sample_budget_keeps_values_formats_and_layout() {
    let out = convert(fixture("budget.xlsx"));
    assert_eq!((out.skipped, out.uncalculated), (0, 0));
    let pages = texts(&out.pdf);
    assert_eq!(pages.len(), 2, "one page per visible sheet");
    for needle in [
        "Okul kermesi bütçesi",
        "Kek ve börek satışı",
        "01.04.2026",
        "4.380,50 ₺",
        "-1.250,00 ₺",
        "5.625,75 ₺",
        "%60",
        "bir okuma köşesi için",
    ] {
        assert!(pages[0].contains(needle), "missing {needle}: {}", pages[0]);
    }
    assert!(pages[1].contains("Çarşamba") && pages[1].contains("Masa düzeni"));
    assert!(
        !pages.concat().contains("Gizli"),
        "hidden sheet is left out"
    );
    let (w, h) = size(&out.pdf, 0);
    assert!((w - 595.3).abs() < 1.0 && (h - 841.9).abs() < 1.0, "A4");

    // Numbers end at the same right edge; the title is centred over A to D.
    let (a, b) = (
        find(&out.pdf, 0, "4.380,50 ₺"),
        find(&out.pdf, 0, "-420,00 ₺"),
    );
    assert!((a.x + a.w - b.x - b.w).abs() < 1.5, "{a:?} {b:?}");
    let title = find(&out.pdf, 0, "Okul kermesi bütçesi");
    let table = (26.0 + 15.0 + 15.0 + 9.0) * 5.25;
    assert!(
        (title.x + title.w / 2.0 - 50.4 - table / 2.0).abs() < 3.0,
        "{title:?}"
    );

    // The head row is filled with its colour.
    let doc = render::open(out.pdf.clone(), None).unwrap();
    let image = render::render(&doc, 0, 595).unwrap();
    let head = find(&out.pdf, 0, "Kalem");
    let p = image.get_pixel(54, (head.y + head.h / 2.0) as u32);
    assert!(p[1] > p[0] && p[0] < 90, "green head row, got {p:?}");

    let english = xlsx::to_pdf(fixture("budget.xlsx"), false, &Job::new()).unwrap();
    assert!(texts(&english.pdf)[0].contains("4,380.50 ₺"));
}

#[test]
fn english_sample_uses_english_formats() {
    let out = xlsx::to_pdf(fixture("budget-en.xlsx"), false, &Job::new()).unwrap();
    let pages = texts(&out.pdf);
    assert_eq!(pages.len(), 2);
    for needle in [
        "School fair budget",
        "Cake and pie sales",
        "4/1/2026",
        "$4,380.50",
        "-$1,250.00",
        "$5,625.75",
        "60%",
    ] {
        assert!(pages[0].contains(needle), "missing {needle}: {}", pages[0]);
    }
    assert!(pages[1].contains("Wednesday") && pages[1].contains("Table layout"));
    assert!(!pages.concat().contains("Hidden"));
    assert_eq!(size(&out.pdf, 0), (612.0, 792.0), "Letter");
}

#[test]
fn shared_strings_booleans_errors_and_missing_results() {
    let strings = format!(
        r#"<sst {MAIN}><si><t>Elma</t></si><si><r><t>Kuru </t></r><r><t>üzüm</t></r><rPh sb="0" eb="1"><t>xx</t></rPh></si></sst>"#
    );
    let body = r#"<sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="C1" t="b"><v>1</v></c><c r="D1" t="e"><v>#DIV/0!</v></c><c r="E1" t="str"><f>A1</f><v>sonuç</v></c><c r="F1"><f>1+1</f></c><c r="G1" t="s"><v>99</v></c></row></sheetData>"#;
    let out = convert(workbook(&[body], &[("xl/sharedStrings.xml", &strings)], ""));
    let page = &texts(&out.pdf)[0];
    for needle in ["Elma", "Kuru üzüm", "DOĞRU", "#DIV/0!", "sonuç"] {
        assert!(page.contains(needle), "missing {needle}: {page}");
    }
    assert!(!page.contains("xx"));
    assert_eq!(out.uncalculated, 1);
}

#[test]
fn hidden_rows_and_columns_stay_hidden() {
    let body = format!(
        r#"<cols><col min="2" max="2" width="9" hidden="1"/></cols><sheetData><row r="1">{}{}{}</row><row r="2" hidden="1">{}</row></sheetData>"#,
        text("A1", "Açık"),
        text("B1", "SaklıSütun"),
        text("C1", "Yan"),
        text("A2", "SaklıSatır"),
    );
    let page = texts(&convert(workbook(&[&body], &[], "")).pdf).concat();
    assert!(page.contains("Açık") && page.contains("Yan"));
    assert!(!page.contains("Saklı"), "{page}");
}

#[test]
fn long_sheets_continue_and_wide_sheets_turn_or_split() {
    let rows: String = (1..=200)
        .map(|r| {
            format!(
                r#"<row r="{r}">{}</row>"#,
                text(&format!("A{r}"), &format!("satır{r}."))
            )
        })
        .collect();
    let out = convert(workbook(
        &[&format!("<sheetData>{rows}</sheetData>")],
        &[],
        "",
    ));
    let pages = texts(&out.pdf);
    assert!(pages.len() > 3);
    for r in 1..=200 {
        let hits = pages
            .iter()
            .filter(|p| p.contains(&format!("satır{r}.")))
            .count();
        assert_eq!(hits, 1, "row {r} is on exactly one page");
    }

    let name = |c: u32| {
        if c < 26 {
            char::from(b'A' + c as u8).to_string()
        } else {
            format!("A{}", char::from(b'A' + (c - 26) as u8))
        }
    };
    let wide = |columns: u32| {
        let cells: String = (0..columns)
            .map(|c| text(&format!("{}1", name(c)), &format!("k{c}.")))
            .collect();
        convert(workbook(
            &[&format!(
                r#"<sheetData><row r="1">{cells}</row></sheetData>"#
            )],
            &[],
            "",
        ))
    };
    let turned = wide(13);
    assert_eq!(page_count(&turned.pdf), 1);
    let (w, h) = size(&turned.pdf, 0);
    assert!(w > h, "a wide sheet uses a landscape page");
    let split = texts(&wide(40).pdf);
    assert!(split.len() > 1);
    for c in 0..40 {
        assert!(split.concat().contains(&format!("k{c}.")), "column {c}");
    }
}

#[test]
fn page_breaks_print_area_and_fit_to_page() {
    let rows: String = (1..=90)
        .map(|r| {
            format!(
                r#"<row r="{r}">{}</row>"#,
                text(&format!("A{r}"), &format!("n{r}."))
            )
        })
        .collect();
    let data = format!("<sheetData>{rows}</sheetData>");
    let broken =
        format!(r#"{data}<rowBreaks count="1"><brk id="3" max="16383" man="1"/></rowBreaks>"#);
    let pages = texts(&convert(workbook(&[&broken], &[], "")).pdf);
    assert_eq!(pages[0], "n1. n2. n3.");

    let fit = format!(r#"<sheetPr><pageSetUpPr fitToPage="1"/></sheetPr>{data}"#);
    assert_eq!(page_count(&convert(workbook(&[&fit], &[], "")).pdf), 1);

    let area = r#"<definedNames><definedName name="_xlnm.Print_Area" localSheetId="0">'S1'!$A$2:$B$4</definedName></definedNames>"#;
    let pages = texts(&convert(workbook(&[&data], &[], area)).pdf);
    assert_eq!(pages, ["n2. n3. n4."]);
}

#[test]
fn long_text_runs_over_empty_cells_and_numbers_are_never_cut() {
    let long = "Bu uzun açıklama yanındaki boş hücrelerin üzerinden devam eder ve kesilmez";
    let body = format!(
        r#"<cols><col min="1" max="1" width="4"/></cols><sheetData><row r="1">{}</row><row r="2"><c r="A2"><v>1234567890</v></c>{}</row></sheetData>"#,
        text("A1", long),
        text("B2", "yan")
    );
    let out = convert(workbook(&[&body], &[], ""));
    assert!(texts(&out.pdf)[0].contains(long));
    let number = find(&out.pdf, 0, "1234567890");
    let next = find(&out.pdf, 0, "yan");
    assert!(number.font_size > 9.0, "keeps its size: {number:?}");
    assert!(next.x > number.x + number.w + 4.0, "{number:?} {next:?}");
}

#[test]
fn tight_columns_and_rows_grow_to_fit_their_text() {
    let body = format!(
        r#"<sheetFormatPr defaultRowHeight="8"/><cols><col min="1" max="3" width="5"/></cols><sheetData><row r="1" ht="8" customHeight="1">{}{}{}</row><row r="2">{}</row></sheetData>"#,
        text("A1", "Çarşamba"),
        text("B1", "Perşembe"),
        text("C1", "Cuma"),
        text("A2", "Alt satır"),
    );
    let out = convert(workbook(&[&body], &[], ""));
    let [a, b, c] = ["Çarşamba", "Perşembe", "Cuma"].map(|t| find(&out.pdf, 0, t));
    for run in [&a, &b, &c] {
        assert!(run.font_size > 9.0, "keeps its size: {run:?}");
    }
    assert!(
        b.x - (a.x + a.w) >= 6.0,
        "room between columns: {a:?} {b:?}"
    );
    assert!(
        c.x - (b.x + b.w) >= 6.0,
        "room between columns: {b:?} {c:?}"
    );
    let below = find(&out.pdf, 0, "Alt satır");
    assert!(
        below.y - (a.y + a.h) >= 4.0,
        "room between rows: {a:?} {below:?}"
    );
}

#[test]
fn text_too_long_for_its_column_folds_instead_of_being_cut() {
    let long = "Teslimat öğleden sonra yapılacak, gelmeden önce kapıda mutlaka arayın";
    let body = format!(
        r#"<sheetData><row r="1">{}{}</row><row r="2">{}</row></sheetData>"#,
        text("A1", long),
        text("B1", "Hazır"),
        text("A2", "sonraki"),
    );
    let out = convert(workbook(&[&body], &[], ""));
    assert!(texts(&out.pdf)[0].contains(long), "{:?}", texts(&out.pdf));
    let doc = render::open(out.pdf.clone(), None).unwrap();
    let runs = render::text_runs(&doc, 0).unwrap();
    let right = find(&out.pdf, 0, "Hazır").x;
    let below = find(&out.pdf, 0, "sonraki").y;
    let lines: Vec<_> = runs
        .iter()
        .filter(|r| long.contains(r.text.trim()) && !r.text.trim().is_empty())
        .collect();
    assert!(lines.len() >= 2, "{runs:?}");
    for line in lines {
        assert!(
            line.x + line.w < right && line.y + line.h < below,
            "{line:?}"
        );
        assert!(line.font_size > 9.0, "{line:?}");
    }
}

#[test]
fn charts_are_counted() {
    let drawing = r#"<d xmlns:a="u"><a:graphicFrame/><a:pic/></d>"#;
    let rels = r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Target="../drawings/drawing1.xml"/></Relationships>"#;
    let body = format!(
        r#"<sheetData><row r="1">{}</row></sheetData>"#,
        text("A1", "x")
    );
    let out = convert(workbook(
        &[&body],
        &[
            ("xl/drawings/drawing1.xml", drawing),
            ("xl/worksheets/_rels/sheet1.xml.rels", rels),
        ],
        "",
    ));
    assert_eq!(out.skipped, 2);
}

#[test]
fn bad_input_is_an_error() {
    let run = |bytes| {
        xlsx::to_pdf(bytes, true, &Job::new())
            .map(|_| ())
            .unwrap_err()
    };
    assert!(matches!(run(b"not a zip".to_vec()), Error::Unreadable(_)));
    assert!(matches!(run(fixture("letter.docx")), Error::Unreadable(_)));
    assert!(matches!(
        run(workbook(&["<sheetData/>"], &[], "")),
        Error::Invalid(_)
    ));
    // Content far apart must not produce thousands of pages.
    let far = format!(
        r#"<sheetData><row r="1">{}</row><row r="1048576">{}</row></sheetData>"#,
        text("A1", "ilk"),
        text("XFD1048576", "son")
    );
    let started = std::time::Instant::now();
    let out = convert(workbook(&[&far], &[], ""));
    assert_eq!(texts(&out.pdf), ["ilk", "son"], "empty pages are left out");
    assert!(started.elapsed().as_secs() < 30);
}

#[test]
fn files_made_to_exhaust_memory_are_refused() {
    let strings = format!(
        "<sst {MAIN}><si><t>{}</t></si></sst>",
        "uzun metin ".repeat(2900)
    );
    let rows: String = (1..=4000)
        .map(|r| format!(r#"<row r="{r}"><c r="A{r}" t="s"><v>0</v></c></row>"#))
        .collect();
    let bytes = workbook(
        &[&format!("<sheetData>{rows}</sheetData>")],
        &[("xl/sharedStrings.xml", &strings)],
        "",
    );
    let error = xlsx::to_pdf(bytes, true, &Job::new())
        .map(|_| ())
        .unwrap_err();
    assert!(matches!(error, Error::TooLarge(_)), "{error:?}");
}

#[test]
fn very_long_text_stays_on_its_page() {
    // In a free row, in a wrapped cell next to others, and in a hidden column.
    let long = "kelime ".repeat(400);
    let styles = format!(
        r#"<styleSheet {MAIN}><cellXfs><xf/><xf><alignment wrapText="1"/></xf></cellXfs></styleSheet>"#
    );
    let wrapped = |at: &str| text(at, &long).replace("<c ", r#"<c s="1" "#);
    let body = format!(
        r#"<cols><col min="4" max="4" width="9" hidden="1"/></cols><sheetData><row r="1">{}</row><row r="2">{}{}{}</row><row r="3">{}</row></sheetData>"#,
        text("A1", &long),
        text("A2", "yandaki"),
        wrapped("B2"),
        wrapped("D2"),
        text("A3", "sonraki"),
    );
    let pages = texts(&convert(workbook(&[&body], &[("xl/styles.xml", &styles)], "")).pdf);
    assert!(pages.len() <= 2, "{} pages", pages.len());
    for needle in ["yandaki", "sonraki"] {
        assert!(pages.concat().contains(needle), "missing {needle}");
    }
}

#[test]
fn wrapped_numbers_do_not_break_and_escapes_are_read() {
    let styles = format!(
        r#"<styleSheet {MAIN}><cellXfs><xf/><xf><alignment wrapText="1"/></xf></cellXfs></styleSheet>"#
    );
    let body = format!(
        r#"<cols><col min="1" max="1" width="3"/></cols><sheetData><row r="1"><c r="A1" s="1"><v>12345678901</v></c>{}</row></sheetData>"#,
        text("B1", "bir_x000D__x0041_ _xyz_ ş_x00")
    );
    let out = convert(workbook(&[&body], &[("xl/styles.xml", &styles)], ""));
    find(&out.pdf, 0, "12345678901");
    let page = &texts(&out.pdf)[0];
    assert!(page.contains("birA _xyz_ ş_x00"), "{page}");
}

#[test]
fn pages_go_down_before_across() {
    let rows: String = (1..=60)
        .map(|r| {
            let cells: String = ["A", "B"]
                .iter()
                .map(|c| text(&format!("{c}{r}"), &format!("{c}{r}.")))
                .collect();
            format!(r#"<row r="{r}">{cells}</row>"#)
        })
        .collect();
    let body = |order: &str| {
        format!(
            r#"<sheetData>{rows}</sheetData><pageSetup paperSize="9" orientation="portrait"{order}/><colBreaks><brk id="1"/></colBreaks>"#
        )
    };
    let first = |order: &str| -> Vec<String> {
        texts(&convert(workbook(&[&body(order)], &[], "")).pdf)
            .iter()
            .map(|p| p.split('.').next().unwrap_or("").to_string())
            .collect()
    };
    let down = first("");
    assert_eq!(down.len(), 4, "{down:?}");
    assert!(down[1].starts_with('A') && down[2] == "B1", "{down:?}");
    let over = first(r#" pageOrder="overThenDown""#);
    assert!(over[1] == "B1" && over[2].starts_with('A'), "{over:?}");
}
