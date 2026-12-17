// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Word (.docx) → PDF. Keeps text, line breaks, tabs, table cell text and
//! explicit page breaks; also bold, font size, colour, alignment, headings,
//! list bullets and table grid lines. Not kept: fonts (Noto Sans is used),
//! italics, images, headers/footers, footnotes, exact spacing.

use super::package::{Package, parse};
use crate::draw::{Canvas, Rgb};
use crate::error::{Error, Result};
use crate::fonts::{Face, FontSet};
use crate::job::Job;
use crate::layout::{self, Align, Measure, Para, Span, Style};
use crate::newdoc::NewDoc;
use roxmltree::Node;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";

#[derive(Debug, Clone)]
pub enum Block {
    Para {
        para: Para,
        page_break_before: bool,
    },
    Table {
        widths: Vec<f32>,
        rows: Vec<Vec<Vec<Para>>>,
    },
    PageBreak,
}

pub struct DocxContent {
    pub blocks: Vec<Block>,
    pub page: (f32, f32),
    pub margins: (f32, f32, f32, f32),
}

fn is_w(node: &Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name && node.tag_name().namespace() == Some(W)
}

fn child<'a, 'i>(node: &Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| is_w(c, name))
}

fn wval<'a>(node: &Node<'a, '_>) -> Option<&'a str> {
    node.attribute((W, "val"))
}

fn on(node: Option<Node>) -> bool {
    match node {
        Some(n) => !matches!(
            wval(&n),
            Some("0") | Some("false") | Some("off") | Some("none")
        ),
        None => false,
    }
}

fn twips(v: Option<&str>) -> Option<f32> {
    v.and_then(|s| s.parse::<f32>().ok()).map(|t| t / 20.0)
}

struct Ctx {
    base_size: f32,
}

fn paragraph(p: &Node, ctx: &Ctx, blocks: &mut Vec<Block>) {
    let ppr = child(p, "pPr");
    let style_id = ppr
        .and_then(|n| child(&n, "pStyle"))
        .and_then(|n| wval(&n))
        .unwrap_or("")
        .to_ascii_lowercase();
    let (heading_size, heading) = if style_id == "title" {
        (ctx.base_size * 2.0, true)
    } else if let Some(level) = style_id
        .strip_prefix("heading")
        .and_then(|l| l.parse::<u32>().ok())
    {
        (ctx.base_size * (1.8 - 0.15 * level.min(5) as f32), true)
    } else {
        (ctx.base_size, false)
    };
    let align = match ppr.and_then(|n| child(&n, "jc")).and_then(|n| wval(&n)) {
        Some("center") => Align::Center,
        Some("right") | Some("end") => Align::Right,
        _ => Align::Left,
    };
    let page_break_before = on(ppr.and_then(|n| child(&n, "pageBreakBefore")));
    let numbered = ppr.and_then(|n| child(&n, "numPr")).is_some();
    let indent = ppr
        .and_then(|n| child(&n, "ind"))
        .and_then(|n| twips(n.attribute((W, "left")).or(n.attribute((W, "start")))))
        .unwrap_or(0.0)
        .clamp(0.0, 300.0);
    let base = Style::new(
        if heading { Face::Bold } else { Face::Regular },
        heading_size,
    );
    let mut para = Para {
        spans: Vec::new(),
        align,
        indent,
        space_before: if heading { heading_size * 0.5 } else { 0.0 },
        space_after: ctx.base_size * 0.45,
        line_spacing: 1.25,
        base,
    };
    if numbered {
        para.spans.push(Span {
            text: "•\t".into(),
            style: base,
        });
    }
    let mut pending_breaks: Vec<Para> = Vec::new();
    // Walk runs in document order, skipping nested paragraphs (text boxes) and deleted text.
    fn walk(node: Node, para: &mut Para, base: Style, out: &mut Vec<Para>, depth: usize) {
        if depth > 64 {
            return;
        }
        for n in node.children() {
            if !n.is_element() {
                continue;
            }
            if n.tag_name().namespace() != Some(W) {
                // e.g. mc:AlternateContent – descend into the fallback-free path.
                if n.tag_name().name() == "AlternateContent"
                    && let Some(choice) = n
                        .children()
                        .find(|c| c.tag_name().name() == "Fallback")
                        .or_else(|| n.children().find(|c| c.is_element()))
                {
                    walk(choice, para, base, out, depth + 1);
                }
                continue;
            }
            match n.tag_name().name() {
                "r" => {
                    let rpr = child(&n, "rPr");
                    let bold = base.face == Face::Bold || on(rpr.and_then(|r| child(&r, "b")));
                    let size = rpr
                        .and_then(|r| child(&r, "sz"))
                        .and_then(|s| wval(&s))
                        .and_then(|v| v.parse::<f32>().ok())
                        .map(|hp| hp / 2.0)
                        .unwrap_or(base.size)
                        .clamp(4.0, 96.0);
                    let color = rpr
                        .and_then(|r| child(&r, "color"))
                        .and_then(|c| wval(&c))
                        .filter(|v| *v != "auto")
                        .and_then(Rgb::from_hex)
                        .unwrap_or(Rgb::BLACK);
                    let style = Style {
                        face: if bold { Face::Bold } else { Face::Regular },
                        size,
                        color,
                    };
                    for part in n.children().filter(|c| c.is_element()) {
                        if part.tag_name().namespace() != Some(W) {
                            continue;
                        }
                        let text = match part.tag_name().name() {
                            "t" => part.text().unwrap_or("").to_string(),
                            "tab" | "ptab" => "\t".to_string(),
                            "br" if part.attribute((W, "type")) == Some("page") => {
                                // Close the current paragraph; the caller inserts a page break.
                                let done = std::mem::take(&mut para.spans);
                                let mut first = para.clone();
                                first.spans = done;
                                out.push(first);
                                continue;
                            }
                            "br" | "cr" => "\n".to_string(),
                            "noBreakHyphen" => "-".to_string(),
                            "sym" => part
                                .attribute((W, "char"))
                                .and_then(|c| u32::from_str_radix(c, 16).ok())
                                .and_then(char::from_u32)
                                .map(|c| c.to_string())
                                .unwrap_or_default(),
                            _ => String::new(),
                        };
                        if !text.is_empty() {
                            para.spans.push(Span { text, style });
                        }
                    }
                }
                "hyperlink" | "ins" | "smartTag" | "fldSimple" | "sdt" | "sdtContent"
                | "customXml" | "dir" | "bdo" => walk(n, para, base, out, depth + 1),
                _ => {}
            }
        }
    }
    walk(*p, &mut para, base, &mut pending_breaks, 0);
    let mut first = true;
    for part in pending_breaks {
        blocks.push(Block::Para {
            para: part,
            page_break_before: page_break_before && first,
        });
        blocks.push(Block::PageBreak);
        first = false;
    }
    blocks.push(Block::Para {
        para,
        page_break_before: page_break_before && first,
    });
}

fn table(t: &Node, ctx: &Ctx, blocks: &mut Vec<Block>) {
    let widths: Vec<f32> = child(t, "tblGrid")
        .map(|g| {
            g.children()
                .filter(|c| is_w(c, "gridCol"))
                .filter_map(|c| twips(c.attribute((W, "w"))))
                .collect()
        })
        .unwrap_or_default();
    let mut rows = Vec::new();
    for tr in t.children().filter(|c| is_w(c, "tr")) {
        let mut cells = Vec::new();
        for tc in tr.children().filter(|c| is_w(c, "tc")) {
            let mut inner = Vec::new();
            for p in tc.children().filter(|c| is_w(c, "p")) {
                paragraph(&p, ctx, &mut inner);
            }
            for nested in tc.children().filter(|c| is_w(c, "tbl")) {
                // Nested tables: keep their text, row by row.
                for row in nested.descendants().filter(|c| is_w(c, "tr")) {
                    let texts: Vec<String> = row
                        .children()
                        .filter(|c| is_w(c, "tc"))
                        .map(|c| {
                            c.descendants()
                                .filter(|d| is_w(d, "t"))
                                .filter_map(|d| d.text())
                                .collect::<String>()
                        })
                        .collect();
                    inner.push(Block::Para {
                        para: Para::plain(
                            &texts.join("\t"),
                            Style::new(Face::Regular, ctx.base_size),
                        ),
                        page_break_before: false,
                    });
                }
            }
            let paras: Vec<Para> = inner
                .into_iter()
                .filter_map(|b| match b {
                    Block::Para { para, .. } => Some(para),
                    _ => None,
                })
                .collect();
            cells.push(paras);
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
    }
    if !rows.is_empty() {
        blocks.push(Block::Table { widths, rows });
    }
}

/// Parses `word/document.xml`.
pub fn read(bytes: Vec<u8>) -> Result<DocxContent> {
    let mut pkg = Package::open(bytes).map_err(|e| match e {
        Error::Unreadable(_) => Error::Unreadable(
            "this is not a readable Word (.docx) file; legacy .doc files are not supported".into(),
        ),
        other => other,
    })?;
    if !pkg.has("word/document.xml") {
        return Err(Error::Unreadable(
            "this package does not contain a Word document".into(),
        ));
    }
    let xml = pkg.read_xml("word/document.xml")?;
    let doc = parse(&xml)?;
    // Default font size from styles.xml (docDefaults), else 11 pt.
    let mut base_size = 11.0;
    if pkg.has("word/styles.xml")
        && let Ok(styles) = pkg.read_xml("word/styles.xml")
        && let Ok(sdoc) = parse(&styles)
        && let Some(sz) = sdoc
            .descendants()
            .find(|n| is_w(n, "rPrDefault"))
            .and_then(|n| n.descendants().find(|c| is_w(c, "sz")))
            .and_then(|n| wval(&n).and_then(|v| v.parse::<f32>().ok()))
    {
        base_size = (sz / 2.0).clamp(6.0, 36.0);
    }
    let ctx = Ctx { base_size };
    let body = doc
        .root_element()
        .children()
        .find(|c| is_w(c, "body"))
        .ok_or_else(|| Error::Unreadable("the Word document has no body".into()))?;
    let mut blocks = Vec::new();
    let mut page = (612.0, 792.0);
    let mut margins = (72.0, 72.0, 72.0, 72.0);
    for node in body.children().filter(|c| c.is_element()) {
        if is_w(&node, "p") {
            paragraph(&node, &ctx, &mut blocks);
            // A section break inside a paragraph starts a new page.
            if node.descendants().any(|d| is_w(&d, "sectPr")) {
                blocks.push(Block::PageBreak);
            }
        } else if is_w(&node, "tbl") {
            table(&node, &ctx, &mut blocks);
        } else if is_w(&node, "sdt") {
            for p in node.descendants().filter(|d| is_w(d, "p")) {
                paragraph(&p, &ctx, &mut blocks);
            }
        } else if is_w(&node, "sectPr") {
            if let Some(sz) = child(&node, "pgSz")
                && let (Some(w), Some(h)) =
                    (twips(sz.attribute((W, "w"))), twips(sz.attribute((W, "h"))))
                && w > 72.0
                && h > 72.0
            {
                page = (w.min(5000.0), h.min(5000.0));
            }
            if let Some(m) = child(&node, "pgMar") {
                let get =
                    |k: &str, d: f32| twips(m.attribute((W, k))).unwrap_or(d).clamp(0.0, 200.0);
                margins = (
                    get("top", 72.0),
                    get("right", 72.0),
                    get("bottom", 72.0),
                    get("left", 72.0),
                );
            }
        }
    }
    let has_text = blocks.iter().any(|b| match b {
        Block::Para { para, .. } => !para.is_empty(),
        Block::Table { rows, .. } => rows.iter().flatten().flatten().any(|p| !p.is_empty()),
        Block::PageBreak => false,
    });
    if !has_text {
        return Err(Error::invalid("this Word document contains no text"));
    }
    Ok(DocxContent {
        blocks,
        page,
        margins,
    })
}

struct Writer {
    nd: NewDoc,
    fonts: FontSet,
    measure: Measure,
    page: (f32, f32),
    margins: (f32, f32, f32, f32),
    canvas: Option<Canvas>,
    y: f32,
}

impl Writer {
    fn content_width(&self) -> f32 {
        self.page.0 - self.margins.1 - self.margins.3
    }
    fn top(&self) -> f32 {
        self.page.1 - self.margins.0
    }
    fn new_page(&mut self) -> Result<()> {
        if let Some(c) = self.canvas.take() {
            c.commit(&mut self.nd.doc)?;
        }
        let id = self.nd.add_page(self.page.0, self.page.1);
        self.canvas = Some(Canvas::new(&self.nd.doc, id));
        self.y = self.top();
        Ok(())
    }
    fn at_top(&self) -> bool {
        (self.y - self.top()).abs() < 0.01
    }
    fn ensure(&mut self, h: f32) -> Result<()> {
        if self.canvas.is_none() || (self.y - h < self.margins.2 && !self.at_top()) {
            self.new_page()?;
        }
        Ok(())
    }
    fn paragraph(&mut self, para: &Para) -> Result<()> {
        let lines = layout::layout(para, self.content_width(), &mut self.measure);
        if self.canvas.is_none() {
            self.new_page()?;
        }
        if !self.at_top() {
            self.y -= para.space_before;
        }
        for line in &lines {
            self.ensure(line.height)?;
            let left = self.margins.3;
            let Some(canvas) = self.canvas.as_mut() else {
                continue;
            };
            layout::draw(
                canvas,
                &mut self.nd.doc,
                &mut self.fonts,
                std::slice::from_ref(line),
                left,
                self.y,
            )?;
            self.y -= line.height;
        }
        self.y -= para.space_after;
        Ok(())
    }
    fn table(&mut self, widths: &[f32], rows: &[Vec<Vec<Para>>]) -> Result<()> {
        let columns = rows.iter().map(|r| r.len()).max().unwrap_or(1).max(1);
        let total = self.content_width();
        let mut cols: Vec<f32> = if widths.len() >= columns {
            widths[..columns].to_vec()
        } else {
            vec![1.0; columns]
        };
        let sum: f32 = cols.iter().sum::<f32>().max(1.0);
        for c in &mut cols {
            *c = *c / sum * total;
        }
        let pad = 4.0;
        if self.canvas.is_none() {
            self.new_page()?;
        }
        for row in rows {
            let laid: Vec<Vec<layout::Line>> = row
                .iter()
                .enumerate()
                .map(|(i, paras)| {
                    let w = cols.get(i).copied().unwrap_or(total / columns as f32) - 2.0 * pad;
                    paras
                        .iter()
                        .flat_map(|p| layout::layout(p, w, &mut self.measure))
                        .collect()
                })
                .collect();
            let row_h = laid
                .iter()
                .map(|l| layout::height(l))
                .fold(0.0f32, f32::max)
                + 2.0 * pad;
            let row_h = row_h.min(self.top() - self.margins.2);
            self.ensure(row_h)?;
            let mut x = self.margins.3;
            for (i, lines) in laid.iter().enumerate() {
                let w = cols.get(i).copied().unwrap_or(total / columns as f32);
                let Some(canvas) = self.canvas.as_mut() else {
                    continue;
                };
                canvas.rect(
                    &self.nd.doc,
                    x,
                    self.y - row_h,
                    w,
                    row_h,
                    Some((Rgb(0.6, 0.6, 0.6), 0.5)),
                    None,
                    1.0,
                );
                // Lines that do not fit the page are dropped from the drawing only
                // when a single row is taller than a page.
                layout::draw(
                    canvas,
                    &mut self.nd.doc,
                    &mut self.fonts,
                    lines,
                    x + pad,
                    self.y - pad,
                )?;
                x += w;
            }
            self.y -= row_h;
        }
        self.y -= 6.0;
        Ok(())
    }
}

/// Converts DOCX bytes to PDF bytes.
pub fn to_pdf(bytes: Vec<u8>, job: &Job) -> Result<Vec<u8>> {
    let content = read(bytes)?;
    let mut w = Writer {
        nd: NewDoc::new(),
        fonts: FontSet::new(),
        measure: Measure::new(),
        page: content.page,
        margins: content.margins,
        canvas: None,
        y: 0.0,
    };
    let n = content.blocks.len();
    let mut break_pending = false;
    for (i, block) in content.blocks.iter().enumerate() {
        job.check()?;
        match block {
            Block::PageBreak => break_pending = true,
            Block::Para {
                para,
                page_break_before,
            } => {
                if (break_pending || *page_break_before) && w.canvas.is_some() {
                    w.new_page()?;
                }
                break_pending = false;
                w.paragraph(para)?;
            }
            Block::Table { widths, rows } => {
                if break_pending && w.canvas.is_some() {
                    w.new_page()?;
                }
                break_pending = false;
                w.table(widths, rows)?;
            }
        }
        job.step(i + 1, n, 0.0, 0.9);
    }
    if break_pending {
        w.new_page()?;
    }
    if let Some(c) = w.canvas.take() {
        c.commit(&mut w.nd.doc)?;
    }
    w.fonts.finish(&mut w.nd.doc)?;
    let mut doc = w.nd.finish(None)?;
    crate::pdf::save(&mut doc)
}
