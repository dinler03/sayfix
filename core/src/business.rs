// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Invoice, Receipt and Quote PDFs.

use crate::draw::{Canvas, Rgb};
use crate::error::{Error, Result};
use crate::fonts::{Face, FontSet};
use crate::layout::{self, Align, Measure, Para, Span, Style};
use crate::newdoc::{A4, NewDoc};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kind {
    Invoice,
    Receipt,
    Quote,
}

/// Whoever issues the document, or receives it.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Party {
    pub name: String,
    pub address: String,
    pub email: String,
    pub phone: String,
    pub tax_id: String,
}

/// One row of the table. The amount is `quantity * price`.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Line {
    pub description: String,
    pub quantity: f64,
    pub price: f64,
}

/// What the user typed for one invoice, receipt or quote.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Paper {
    pub kind: Kind,
    /// Turkish labels, dates and number format; English otherwise.
    pub turkish: bool,
    pub number: String,
    pub date: String,
    /// Last day to pay (invoice), day of payment (receipt) or last day of the
    /// offer (quote).
    pub second_date: String,
    pub seller: Party,
    pub customer: Party,
    pub lines: Vec<Line>,
    pub currency: String,
    /// Shown next to the tax; "Tax" or "KDV" when empty.
    pub tax_name: String,
    /// 20 means 20 %.
    pub tax_percent: f64,
    /// Receipts only: cash, card, transfer...
    pub paid_by: String,
    pub note: String,
    pub accent: Rgb,
    pub logo: Option<Vec<u8>>,
}

/// Sums in cents.
pub struct Totals {
    pub subtotal: i64,
    pub tax: i64,
    pub total: i64,
}

fn cents(v: f64) -> i64 {
    (v * 100.0).round() as i64
}

pub fn totals(doc: &Paper) -> Totals {
    let subtotal: i64 = doc.lines.iter().map(|i| cents(i.quantity * i.price)).sum();
    let tax = (subtotal as f64 * doc.tax_percent.max(0.0) / 100.0).round() as i64;
    Totals {
        subtotal,
        tax,
        total: subtotal + tax,
    }
}

/// Formats cents as money: "1.234,56 ₺" (Turkish) or "$1,234.56" (English).
pub fn money(cents: i64, currency: &str, turkish: bool) -> String {
    let negative = cents < 0;
    let abs = cents.unsigned_abs();
    let (whole, frac) = (abs / 100, abs % 100);
    let digits = whole.to_string();
    let sep = if turkish { '.' } else { ',' };
    let mut grouped = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(sep);
        }
        grouped.push(c);
    }
    let number = format!(
        "{}{grouped}{}{frac:02}",
        if negative { "-" } else { "" },
        if turkish { ',' } else { '.' }
    );
    let code = currency.trim().to_uppercase();
    let symbol = match code.as_str() {
        "TRY" | "TL" | "₺" => Some("₺"),
        "USD" | "$" => Some("$"),
        "EUR" | "€" => Some("€"),
        "GBP" | "£" => Some("£"),
        _ => None,
    };
    match (symbol, turkish) {
        (Some(s), true) => format!("{number} {s}"),
        (Some(s), false) => format!("{s}{number}"),
        (None, _) if code.is_empty() => number,
        (None, _) => format!("{number} {code}"),
    }
}

fn fmt_qty(q: f64, turkish: bool) -> String {
    let s = if (q - q.round()).abs() < 1e-9 {
        format!("{}", q.round() as i64)
    } else {
        format!("{:.2}", q).trim_end_matches('0').to_string()
    };
    if turkish { s.replace('.', ",") } else { s }
}

/// The printed words, in one language.
struct Words {
    title: &'static str,
    number: &'static str,
    date: &'static str,
    second_date: &'static str,
    seller: &'static str,
    customer: &'static str,
    total: &'static str,
    /// Table head: description, quantity, price, amount.
    columns: [&'static str; 4],
    subtotal: &'static str,
    tax: &'static str,
    paid_by: &'static str,
    note: &'static str,
}

const ENGLISH: Words = Words {
    title: "INVOICE",
    number: "Invoice no.",
    date: "Issue date",
    second_date: "Pay by",
    seller: "Issued by",
    customer: "Customer",
    total: "Balance",
    columns: ["Details", "Quantity", "Price", "Sum"],
    subtotal: "Net total",
    tax: "Tax",
    paid_by: "Paid with",
    note: "Additional information",
};

const TURKISH: Words = Words {
    title: "FATURA",
    number: "Fatura no",
    date: "Düzenleme tarihi",
    second_date: "Son ödeme",
    seller: "Düzenleyen",
    customer: "Müşteri",
    total: "Ödenecek",
    columns: ["Açıklama", "Miktar", "Fiyat", "Tutar"],
    subtotal: "Ara toplam",
    tax: "KDV",
    paid_by: "Ödeme şekli",
    note: "Ek bilgi",
};

fn words(kind: Kind, turkish: bool) -> Words {
    match (kind, turkish) {
        (Kind::Invoice, false) => ENGLISH,
        (Kind::Invoice, true) => TURKISH,
        (Kind::Receipt, false) => Words {
            title: "RECEIPT",
            number: "Receipt no.",
            second_date: "Payment date",
            customer: "Payer",
            total: "Total received",
            ..ENGLISH
        },
        (Kind::Receipt, true) => Words {
            title: "MAKBUZ",
            number: "Makbuz no",
            second_date: "Ödendiği tarih",
            customer: "Ödeyen",
            total: "Alınan tutar",
            ..TURKISH
        },
        (Kind::Quote, false) => Words {
            title: "QUOTE",
            number: "Quote no.",
            second_date: "Offer ends",
            total: "Offer total",
            ..ENGLISH
        },
        (Kind::Quote, true) => Words {
            title: "TEKLİF",
            number: "Teklif no",
            second_date: "Son geçerlilik",
            total: "Teklif tutarı",
            ..TURKISH
        },
    }
}

pub fn validate(doc: &Paper) -> Result<()> {
    if doc.seller.name.trim().is_empty() {
        return Err(Error::invalid("fill in who issues the document"));
    }
    if doc.customer.name.trim().is_empty() {
        return Err(Error::invalid("fill in who the document is for"));
    }
    if doc.lines.is_empty() || doc.lines.iter().all(|i| i.description.trim().is_empty()) {
        return Err(Error::invalid("describe at least one item"));
    }
    for i in &doc.lines {
        if !i.quantity.is_finite()
            || !i.price.is_finite()
            || i.quantity < 0.0
            || i.quantity > 1e9
            || i.price.abs() > 1e12
        {
            return Err(Error::invalid(format!(
                "check the quantity and price of '{}'",
                i.description
            )));
        }
    }
    if !doc.tax_percent.is_finite() || !(0.0..=100.0).contains(&doc.tax_percent) {
        return Err(Error::invalid("tax must be between 0 and 100 percent"));
    }
    Ok(())
}

fn party_text(p: &Party) -> String {
    [&p.address, &p.email, &p.phone, &p.tax_id]
        .iter()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Builds the PDF.
pub fn build(d: &Paper) -> Result<Vec<u8>> {
    validate(d)?;
    let tr = d.turkish;
    let l = words(d.kind, tr);
    let t = totals(d);
    let (pw, ph) = A4;
    let margin = 48.0;
    let content_w = pw - 2.0 * margin;
    let mut nd = NewDoc::new();
    let mut fonts = FontSet::new();
    let mut measure = Measure::new();
    let accent = d.accent;
    let gray = Rgb(0.35, 0.35, 0.4);
    let regular = |size: f32| Style::new(Face::Regular, size);
    let bold = |size: f32| Style::new(Face::Bold, size);
    let colored = |s: Style, c: Rgb| Style { color: c, ..s };

    let mut pages: Vec<lopdf::ObjectId> = Vec::new();
    let mut page = nd.add_page(pw, ph);
    pages.push(page);
    let mut canvas = Canvas::new(&nd.doc, page);
    canvas.rect(&nd.doc, 0.0, ph - 8.0, pw, 8.0, None, Some(accent), 1.0);

    // Header: logo, title, reference block.
    let mut y = ph - margin;
    let mut logo_h = 0.0;
    if let Some(bytes) = &d.logo {
        let img = crate::images::embed_bytes(&mut nd.doc, bytes)
            .map_err(|e| Error::invalid(format!("logo: {e}")))?;
        let scale = (120.0 / img.width as f32).min(56.0 / img.height as f32);
        let (w, h) = (img.width as f32 * scale, img.height as f32 * scale);
        canvas.image(&nd.doc, img.id, margin, y - h, w, h, 1.0);
        logo_h = h + 10.0;
    }
    let title = Para::plain(l.title, colored(bold(26.0), accent));
    let lines = layout::layout(&title, content_w / 2.0, &mut measure);
    layout::draw(
        &mut canvas,
        &mut nd.doc,
        &mut fonts,
        &lines,
        margin,
        y - logo_h,
    )?;
    let name_para = Para::plain(d.seller.name.trim(), bold(12.0));
    let name_lines = layout::layout(&name_para, content_w / 2.0, &mut measure);
    let after_title = y - logo_h - layout::height(&lines) - 4.0;
    layout::draw(
        &mut canvas,
        &mut nd.doc,
        &mut fonts,
        &name_lines,
        margin,
        after_title,
    )?;

    let mut meta = vec![
        (l.number, d.number.trim().to_string()),
        (l.date, d.date.trim().to_string()),
    ];
    if !d.second_date.trim().is_empty() {
        meta.push((l.second_date, d.second_date.trim().to_string()));
    }
    let mut my = y;
    for (label, value) in meta {
        if value.is_empty() {
            continue;
        }
        let para = Para {
            spans: vec![
                Span {
                    text: format!("{label}: "),
                    style: colored(regular(10.0), gray),
                },
                Span {
                    text: value,
                    style: bold(10.0),
                },
            ],
            align: Align::Right,
            indent: 0.0,
            space_before: 0.0,
            space_after: 0.0,
            line_spacing: 1.4,
            base: regular(10.0),
        };
        let lines = layout::layout(&para, content_w / 2.0, &mut measure);
        layout::draw(
            &mut canvas,
            &mut nd.doc,
            &mut fonts,
            &lines,
            margin + content_w / 2.0,
            my,
        )?;
        my -= layout::height(&lines);
    }
    y = (after_title - layout::height(&name_lines)).min(my) - 22.0;

    // Parties.
    let col = (content_w - 24.0) / 2.0;
    let mut block_bottom = y;
    for (i, (label, party)) in [(l.seller, &d.seller), (l.customer, &d.customer)]
        .into_iter()
        .enumerate()
    {
        let x = margin + i as f32 * (col + 24.0);
        let paras = [
            Para::plain(&label.to_uppercase(), colored(bold(8.5), accent)),
            Para::plain(party.name.trim(), bold(11.0)),
            Para {
                line_spacing: 1.35,
                ..Para::plain(&party_text(party), colored(regular(9.5), gray))
            },
        ];
        let mut by = y;
        for p in &paras {
            if p.is_empty() {
                continue;
            }
            let lines = layout::layout(p, col, &mut measure);
            layout::draw(&mut canvas, &mut nd.doc, &mut fonts, &lines, x, by)?;
            by -= layout::height(&lines) + 2.0;
        }
        block_bottom = block_bottom.min(by);
    }
    y = block_bottom - 18.0;

    // Items table.
    let widths = [
        content_w * 0.52,
        content_w * 0.12,
        content_w * 0.18,
        content_w * 0.18,
    ];
    let header = l.columns;
    let draw_header = |canvas: &mut Canvas,
                       doc: &mut lopdf::Document,
                       fonts: &mut FontSet,
                       measure: &mut Measure,
                       y: f32|
     -> Result<f32> {
        let h = 20.0;
        let light = Rgb(
            1.0 - (1.0 - accent.0) * 0.15,
            1.0 - (1.0 - accent.1) * 0.15,
            1.0 - (1.0 - accent.2) * 0.15,
        );
        canvas.rect(doc, margin, y - h, content_w, h, None, Some(light), 1.0);
        let mut x = margin;
        for (i, text) in header.iter().enumerate() {
            let para = Para {
                align: if i == 0 { Align::Left } else { Align::Right },
                ..Para::plain(text, bold(9.0))
            };
            let lines = layout::layout(&para, widths[i] - 12.0, measure);
            layout::draw(canvas, doc, fonts, &lines, x + 6.0, y - 5.0)?;
            x += widths[i];
        }
        Ok(y - h)
    };
    y = draw_header(&mut canvas, &mut nd.doc, &mut fonts, &mut measure, y)?;
    for item in d.lines.iter().filter(|i| !i.description.trim().is_empty()) {
        let cells = [
            item.description.trim().to_string(),
            fmt_qty(item.quantity, tr),
            money(cents(item.price), &d.currency, tr),
            money(cents(item.quantity * item.price), &d.currency, tr),
        ];
        let laid: Vec<Vec<layout::Line>> = cells
            .iter()
            .enumerate()
            .map(|(i, text)| {
                let para = Para {
                    align: if i == 0 { Align::Left } else { Align::Right },
                    ..Para::plain(text, regular(9.5))
                };
                layout::layout(&para, widths[i] - 12.0, &mut measure)
            })
            .collect();
        let row_h = laid.iter().map(|l| layout::height(l)).fold(0.0, f32::max) + 10.0;
        if y - row_h < margin + 40.0 {
            canvas.commit(&mut nd.doc)?;
            page = nd.add_page(pw, ph);
            pages.push(page);
            canvas = Canvas::new(&nd.doc, page);
            canvas.rect(&nd.doc, 0.0, ph - 8.0, pw, 8.0, None, Some(accent), 1.0);
            y = draw_header(
                &mut canvas,
                &mut nd.doc,
                &mut fonts,
                &mut measure,
                ph - margin,
            )?;
        }
        let mut x = margin;
        for (i, lines) in laid.iter().enumerate() {
            layout::draw(
                &mut canvas,
                &mut nd.doc,
                &mut fonts,
                lines,
                x + 6.0,
                y - 5.0,
            )?;
            x += widths[i];
        }
        y -= row_h;
        canvas.line(
            &nd.doc,
            margin,
            y,
            margin + content_w,
            y,
            Rgb(0.85, 0.85, 0.88),
            0.6,
            1.0,
            false,
        );
    }

    // Totals.
    let tax_name = if d.tax_name.trim().is_empty() {
        l.tax.to_string()
    } else {
        d.tax_name.trim().to_string()
    };
    let rate = if (d.tax_percent - d.tax_percent.round()).abs() < 1e-9 {
        format!("{}", d.tax_percent.round() as i64)
    } else {
        format!("{}", d.tax_percent)
    };
    let mut rows = vec![(
        l.subtotal.to_string(),
        money(t.subtotal, &d.currency, tr),
        false,
    )];
    if d.tax_percent > 0.0 {
        let label = if tr {
            format!("{tax_name} (%{rate})")
        } else {
            format!("{tax_name} ({rate}%)")
        };
        rows.push((label, money(t.tax, &d.currency, tr), false));
    }
    rows.push((l.total.to_string(), money(t.total, &d.currency, tr), true));
    let needed = rows.len() as f32 * 22.0 + 20.0;
    if y - needed < margin {
        canvas.commit(&mut nd.doc)?;
        page = nd.add_page(pw, ph);
        pages.push(page);
        canvas = Canvas::new(&nd.doc, page);
        y = ph - margin;
    }
    y -= 10.0;
    let tx = margin + content_w * 0.5;
    let tw = content_w * 0.5;
    for (label, value, strong) in rows {
        if strong {
            canvas.rect(&nd.doc, tx, y - 24.0, tw, 24.0, None, Some(accent), 1.0);
        }
        let color = if strong { Rgb::WHITE } else { Rgb::BLACK };
        let ls = if strong {
            colored(bold(11.0), color)
        } else {
            colored(regular(10.0), gray)
        };
        let vs = if strong {
            colored(bold(11.0), color)
        } else {
            regular(10.0)
        };
        let left = layout::layout(&Para::plain(&label, ls), tw / 2.0, &mut measure);
        let right = layout::layout(
            &Para {
                align: Align::Right,
                ..Para::plain(&value, vs)
            },
            tw / 2.0 - 8.0,
            &mut measure,
        );
        layout::draw(
            &mut canvas,
            &mut nd.doc,
            &mut fonts,
            &left,
            tx + 8.0,
            y - 6.0,
        )?;
        layout::draw(
            &mut canvas,
            &mut nd.doc,
            &mut fonts,
            &right,
            tx + tw / 2.0,
            y - 6.0,
        )?;
        y -= if strong { 24.0 } else { 20.0 };
    }
    y -= 20.0;

    // Payment method and notes.
    let mut extras: Vec<(&str, String)> = Vec::new();
    if !d.paid_by.trim().is_empty() {
        extras.push((l.paid_by, d.paid_by.trim().to_string()));
    }
    if !d.note.trim().is_empty() {
        extras.push((l.note, d.note.trim().to_string()));
    }
    for (label, text) in extras {
        let head = layout::layout(
            &Para::plain(&label.to_uppercase(), colored(bold(8.5), accent)),
            content_w,
            &mut measure,
        );
        let body = layout::layout(
            &Para {
                line_spacing: 1.35,
                ..Para::plain(&text, regular(9.5))
            },
            content_w,
            &mut measure,
        );
        if y - layout::height(&head) - layout::height(&body) < margin {
            canvas.commit(&mut nd.doc)?;
            page = nd.add_page(pw, ph);
            pages.push(page);
            canvas = Canvas::new(&nd.doc, page);
            y = ph - margin;
        }
        layout::draw(&mut canvas, &mut nd.doc, &mut fonts, &head, margin, y)?;
        y -= layout::height(&head) + 2.0;
        layout::draw(&mut canvas, &mut nd.doc, &mut fonts, &body, margin, y)?;
        y -= layout::height(&body) + 12.0;
    }
    canvas.commit(&mut nd.doc)?;

    // Page numbers when more than one page.
    if pages.len() > 1 {
        let total = pages.len();
        for (i, p) in pages.iter().enumerate() {
            let mut c = Canvas::new(&nd.doc, *p);
            let text = format!("{} / {total}", i + 1);
            let font = fonts.get(&mut nd.doc, Face::Regular)?;
            let w = font.width(&text, 8.5);
            c.text(
                &nd.doc,
                font,
                &text,
                pw - margin - w,
                24.0,
                8.5,
                gray,
                0.0,
                1.0,
            );
            c.commit(&mut nd.doc)?;
        }
    }
    fonts.finish(&mut nd.doc)?;
    let title = format!("{} {}", l.title, d.number.trim());
    let mut doc = nd.finish(Some(title.trim()))?;
    crate::pdf::save(&mut doc)
}
