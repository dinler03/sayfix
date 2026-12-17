// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Compare two PDFs page by page by their text.

use crate::error::Result;
use crate::job::Job;
use crate::render;

#[derive(Debug, Clone)]
pub struct PageDiff {
    pub page: usize,
    pub a: String,
    pub b: String,
    pub similarity: f32,
}

#[derive(Debug, Clone)]
pub struct Report {
    pub name_a: String,
    pub name_b: String,
    pub pages_a: usize,
    pub pages_b: usize,
    pub size_a: usize,
    pub size_b: usize,
    pub identical_pages: usize,
    pub compared: usize,
    pub different: Vec<PageDiff>,
    pub only_in_a: Vec<usize>,
    pub only_in_b: Vec<usize>,
}

impl Report {
    pub fn same_share(&self) -> f32 {
        if self.compared == 0 {
            0.0
        } else {
            self.identical_pages as f32 / self.compared as f32
        }
    }
}

fn normalize(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Word-level similarity (Dice coefficient on word multisets).
fn similarity(a: &str, b: &str) -> f32 {
    use std::collections::HashMap;
    let mut counts: HashMap<&str, i32> = HashMap::new();
    let wa: Vec<&str> = a.split(' ').filter(|w| !w.is_empty()).collect();
    let wb: Vec<&str> = b.split(' ').filter(|w| !w.is_empty()).collect();
    if wa.is_empty() && wb.is_empty() {
        return 1.0;
    }
    for w in &wa {
        *counts.entry(w).or_default() += 1;
    }
    let mut common = 0;
    for w in &wb {
        if let Some(c) = counts.get_mut(w)
            && *c > 0
        {
            *c -= 1;
            common += 1;
        }
    }
    2.0 * common as f32 / (wa.len() + wb.len()) as f32
}

pub fn compare(
    a: (&str, Vec<u8>, Option<&str>),
    b: (&str, Vec<u8>, Option<&str>),
    job: &Job,
) -> Result<Report> {
    let (size_a, size_b) = (a.1.len(), b.1.len());
    let doc_a = render::open(a.1, a.2)?;
    let doc_b = render::open(b.1, b.2)?;
    let (na, nb) = (render::page_count(&doc_a), render::page_count(&doc_b));
    let common = na.min(nb);
    let mut report = Report {
        name_a: a.0.to_string(),
        name_b: b.0.to_string(),
        pages_a: na,
        pages_b: nb,
        size_a,
        size_b,
        identical_pages: 0,
        compared: common,
        different: Vec::new(),
        only_in_a: (common..na).map(|i| i + 1).collect(),
        only_in_b: (common..nb).map(|i| i + 1).collect(),
    };
    for i in 0..common {
        job.check()?;
        let ta = normalize(&render::page_text(&doc_a, i)?);
        let tb = normalize(&render::page_text(&doc_b, i)?);
        if ta == tb {
            report.identical_pages += 1;
        } else {
            report.different.push(PageDiff {
                page: i + 1,
                similarity: similarity(&ta, &tb),
                a: ta,
                b: tb,
            });
        }
        job.step(i + 1, common, 0.0, 1.0);
    }
    Ok(report)
}

/// Human-readable report (Turkish when `tr`).
pub fn report_text(r: &Report, tr: bool) -> String {
    let yes_no = |v: bool| {
        if tr {
            if v { "Evet" } else { "Hayır" }
        } else if v {
            "Yes"
        } else {
            "No"
        }
    };
    let mut out = String::new();
    let l = |en: &str, trs: &str| if tr { trs.to_string() } else { en.to_string() };
    out.push_str(&l("PDF comparison report\n", "PDF karşılaştırma raporu\n"));
    out.push_str(&format!(
        "\nA: {} — {} {}, {} B\n",
        r.name_a,
        r.pages_a,
        l("pages", "sayfa"),
        r.size_a
    ));
    out.push_str(&format!(
        "B: {} — {} {}, {} B\n\n",
        r.name_b,
        r.pages_b,
        l("pages", "sayfa"),
        r.size_b
    ));
    out.push_str(&format!(
        "{}: {}\n",
        l("Same page count", "Sayfa sayısı aynı"),
        yes_no(r.pages_a == r.pages_b)
    ));
    out.push_str(&format!(
        "{}: {} / {} ({:.0}%)\n",
        l("Identical pages", "Aynı sayfalar"),
        r.identical_pages,
        r.compared,
        r.same_share() * 100.0
    ));
    if !r.different.is_empty() {
        let list: Vec<String> = r.different.iter().map(|d| d.page.to_string()).collect();
        out.push_str(&format!(
            "{}: {}\n",
            l("Pages with different text", "Metni farklı sayfalar"),
            list.join(", ")
        ));
    }
    if !r.only_in_a.is_empty() {
        out.push_str(&format!(
            "{}: {}\n",
            l("Only in A", "Yalnızca A'da"),
            r.only_in_a
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !r.only_in_b.is_empty() {
        out.push_str(&format!(
            "{}: {}\n",
            l("Only in B", "Yalnızca B'de"),
            r.only_in_b
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    for d in r.different.iter().take(20) {
        let cut = |s: &str| s.chars().take(180).collect::<String>();
        out.push_str(&format!(
            "\n{} {} ({}: {:.0}%)\n  A: {}\n  B: {}\n",
            l("Page", "Sayfa"),
            d.page,
            l("similarity", "benzerlik"),
            d.similarity * 100.0,
            cut(&d.a),
            cut(&d.b)
        ));
    }
    out
}
