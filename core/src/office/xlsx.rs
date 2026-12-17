// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Excel (.xlsx) → PDF. Every visible sheet starts on a new page. Kept: the
//! stored cell values with their number and date formats, column widths and
//! row heights (enlarged where the text needs more room), merged cells, fills,
//! borders, bold, font size, colour, alignment, wrapped text, print area, page
//! breaks, paper size and orientation. Not kept: fonts (Noto Sans is used),
//! italics, charts, pictures, conditional formatting, table styles, comments,
//! headers, footers and repeated title rows.
//! Formulas are not calculated; the result saved by the spreadsheet program is
//! shown. Macros are ignored.

use super::number_format::{self, Locale, format_number, format_text};
use super::package::{Package, parse};
use crate::draw::{Canvas, Rgb};
use crate::error::{Error, Result};
use crate::fonts::{Face, FontSet};
use crate::job::Job;
use crate::layout::{self, Align, Measure, Para, Style};
use crate::newdoc::{A4, LETTER, NewDoc};
use roxmltree::{Document, Node};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const MAX_SHEETS: usize = 200;
const MAX_CELLS: usize = 500_000;
const MAX_PAGES: usize = 1000;
/// Text in all cells together, in bytes. One long shared string can be used
/// by any number of cells.
const MAX_TEXT: usize = 64 * 1024 * 1024;
/// Excel's own limits for one cell and one row.
const MAX_CELL_TEXT: usize = 32_767;
const MAX_ROW_HEIGHT: f32 = 409.5;
const MAX_ROW: u32 = 1_048_576;
const MAX_COLUMN: u32 = 16_384;
/// Wide sheets shrink to the page width down to this scale; beyond it, the
/// columns continue on further pages.
const MIN_SCALE: f32 = 0.5;
/// Noto Sans is wider than the usual spreadsheet fonts.
const FONT_SCALE: f32 = 0.9;
/// Space between a cell's edge and its text, in points.
const PAD: f32 = 4.0;
/// The same above and below the text.
const PAD_Y: f32 = 2.0;
/// Full height of Noto Sans, so a line sits in the middle of its row.
const LINE: f32 = 1.35;
/// Columns grow to fit their text, up to this many times their width (but
/// at least to `GROW_TO` points). Numbers always get the room they need.
const GROW: f32 = 2.0;
const GROW_TO: f32 = 110.0;
/// Empty cells with a fill or border enlarge the printed range by this much
/// at most; some files style whole rows and columns.
const STYLED_ROWS: u32 = 200;
const STYLED_COLUMNS: u32 = 30;

/// The PDF and what could not be shown in it.
pub struct Converted {
    pub pdf: Vec<u8>,
    /// Charts and pictures left out.
    pub skipped: usize,
    /// Formulas whose result is not stored in the file.
    pub uncalculated: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Vertical {
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Copy, Default)]
struct Borders {
    left: Option<(Rgb, f32)>,
    right: Option<(Rgb, f32)>,
    top: Option<(Rgb, f32)>,
    bottom: Option<(Rgb, f32)>,
}

#[derive(Debug, Clone)]
struct CellStyle {
    format: String,
    size: f32,
    bold: bool,
    color: Rgb,
    fill: Option<Rgb>,
    borders: Borders,
    /// `None` aligns by content: text left, numbers right.
    align: Option<Align>,
    vertical: Vertical,
    wrap: bool,
    indent: f32,
}

impl Default for CellStyle {
    fn default() -> Self {
        CellStyle {
            format: "General".into(),
            size: 11.0,
            bold: false,
            color: Rgb::BLACK,
            fill: None,
            borders: Borders::default(),
            align: None,
            vertical: Vertical::Bottom,
            wrap: false,
            indent: 0.0,
        }
    }
}

impl CellStyle {
    fn visible(&self) -> bool {
        let b = &self.borders;
        self.fill.is_some()
            || [b.left, b.right, b.top, b.bottom]
                .iter()
                .any(Option::is_some)
    }
    /// Whether the cell asks for wrapped text. Numbers never break.
    fn wraps(&self, cell: &Cell) -> bool {
        self.wrap && !cell.number
    }
    fn line_height(&self) -> f32 {
        self.size * FONT_SCALE * LINE
    }
    fn text(&self, color: Option<Rgb>) -> Style {
        Style {
            face: if self.bold { Face::Bold } else { Face::Regular },
            size: self.size * FONT_SCALE,
            color: color.unwrap_or(self.color),
        }
    }
}

#[derive(Debug, Clone)]
struct Cell {
    text: String,
    style: usize,
    /// Colour set by the number format.
    color: Option<Rgb>,
    align: Align,
    number: bool,
}

/// Rows and columns from 0, both ends included.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Range {
    top: u32,
    left: u32,
    bottom: u32,
    right: u32,
}

#[derive(Debug, Clone, Copy)]
struct PageSetup {
    size: (f32, f32),
    landscape: Option<bool>,
    /// Top, right, bottom, left, in points.
    margins: (f32, f32, f32, f32),
    scale: f32,
    /// Pages wide and tall; 0 means any number.
    fit: Option<(u32, u32)>,
    grid: bool,
    /// Pages go across before they go down.
    across_first: bool,
}

#[derive(Debug, Clone, Copy)]
struct Row {
    height: Option<f32>,
    /// Set by hand, so wrapped text does not enlarge it.
    fixed: bool,
    hidden: bool,
}

impl PageSetup {
    /// Width and height left inside the margins.
    fn room(&self, landscape: bool) -> (f32, f32) {
        let (top, right, bottom, left) = self.margins;
        let (w, h) = if landscape {
            (self.size.1, self.size.0)
        } else {
            self.size
        };
        ((w - left - right).max(72.0), (h - top - bottom).max(72.0))
    }
}

struct Sheet {
    cells: BTreeMap<(u32, u32), Cell>,
    rows: HashMap<u32, Row>,
    /// First column, last column, width in points.
    columns: Vec<(u32, u32, f32)>,
    default_height: f32,
    default_width: f32,
    merges: Vec<Range>,
    /// A page starts before these rows and columns.
    breaks: HashSet<u32>,
    column_breaks: HashSet<u32>,
    setup: PageSetup,
    print_area: Option<Range>,
}

/// Elements are compared by local name only: "strict" workbooks use other
/// namespaces for the same content.
fn kid<'a, 'i>(node: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    node.children()
        .find(|c| c.is_element() && c.tag_name().name() == name)
}

fn kids<'a, 'i>(node: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children()
        .filter(move |c| c.is_element() && c.tag_name().name() == name)
}

fn num<T: std::str::FromStr>(node: Node, name: &str) -> Option<T> {
    node.attribute(name)?.trim().parse().ok()
}

/// A finite number; "NaN" and "inf" would upset the layout.
fn real(node: Node, name: &str) -> Option<f32> {
    num(node, name).filter(|v: &f32| v.is_finite())
}

fn on(node: Node, name: &str) -> bool {
    matches!(node.attribute(name), Some("1" | "true" | "on"))
}

fn relation_id<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name() == "id" && a.namespace().is_some())
        .map(|a| a.value())
}

/// "BC12" → (row 11, column 54).
fn cell_ref(text: &str) -> Option<(u32, u32)> {
    let text = text.trim().replace('$', "");
    let split = text.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = text.split_at(split);
    if letters.is_empty() || letters.len() > 3 {
        return None;
    }
    let mut column = 0u32;
    for c in letters.chars() {
        if !c.is_ascii_alphabetic() {
            return None;
        }
        column = column * 26 + (c.to_ascii_uppercase() as u32 - 'A' as u32 + 1);
    }
    let row: u32 = digits.parse().ok()?;
    ((1..=MAX_ROW).contains(&row) && column <= MAX_COLUMN).then(|| (row - 1, column - 1))
}

fn range_ref(text: &str) -> Option<Range> {
    let (a, b) = text.split_once(':').unwrap_or((text, text));
    let (a, b) = (cell_ref(a)?, cell_ref(b)?);
    Some(Range {
        top: a.0.min(b.0),
        left: a.1.min(b.1),
        bottom: a.0.max(b.0),
        right: a.1.max(b.1),
    })
}

/// The fixed colours behind `indexed="8"` to `"63"`.
const INDEXED: [u32; 56] = [
    0x000000, 0xFFFFFF, 0xFF0000, 0x00FF00, 0x0000FF, 0xFFFF00, 0xFF00FF, 0x00FFFF, 0x800000,
    0x008000, 0x000080, 0x808000, 0x800080, 0x008080, 0xC0C0C0, 0x808080, 0x9999FF, 0x993366,
    0xFFFFCC, 0xCCFFFF, 0x660066, 0xFF8080, 0x0066CC, 0xCCCCFF, 0x000080, 0xFF00FF, 0xFFFF00,
    0x00FFFF, 0x800080, 0x800000, 0x008080, 0x0000FF, 0x00CCFF, 0xCCFFFF, 0xCCFFCC, 0xFFFF99,
    0x99CCFF, 0xFF99CC, 0xCC99FF, 0xFFCC99, 0x3366FF, 0x33CCCC, 0x99CC00, 0xFFCC00, 0xFF9900,
    0xFF6600, 0x666699, 0x969696, 0x003366, 0x339966, 0x003300, 0x333300, 0x993300, 0x993366,
    0x333399, 0x333333,
];

/// Theme colours in the order `theme="0"` and so on count them.
fn theme_colors(pkg: &mut Package) -> Vec<Rgb> {
    const ORDER: [&str; 12] = [
        "lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5",
        "accent6", "hlink", "folHlink",
    ];
    const OFFICE: [&str; 12] = [
        "FFFFFF", "000000", "E7E6E6", "44546A", "4472C4", "ED7D31", "A5A5A5", "FFC000", "5B9BD5",
        "70AD47", "0563C1", "954F72",
    ];
    let mut colors: Vec<Rgb> = OFFICE.iter().filter_map(|h| Rgb::from_hex(h)).collect();
    if let Ok(xml) = pkg.read_xml("xl/theme/theme1.xml")
        && let Ok(doc) = parse(&xml)
        && let Some(scheme) = doc
            .descendants()
            .find(|n| n.tag_name().name() == "clrScheme")
    {
        for (color, name) in colors.iter_mut().zip(ORDER) {
            if let Some(value) = kid(scheme, name).and_then(|n| n.first_element_child())
                && let Some(rgb) = value
                    .attribute("lastClr")
                    .or(value.attribute("val"))
                    .and_then(Rgb::from_hex)
            {
                *color = rgb;
            }
        }
    }
    colors
}

fn color(node: Node, theme: &[Rgb]) -> Option<Rgb> {
    let base = if let Some(argb) = node.attribute("rgb") {
        Rgb::from_hex(argb.get(argb.len().saturating_sub(6)..)?)?
    } else if let Some(i) = num::<usize>(node, "theme") {
        *theme.get(i)?
    } else {
        // 0 to 7 repeat 8 to 15; 64 and 65 are the system colours.
        let i = num::<usize>(node, "indexed")?;
        let hex = INDEXED.get(if i < 8 { i } else { i - 8 })?;
        Rgb::from_hex(&format!("{hex:06X}"))?
    };
    let tint = real(node, "tint").unwrap_or(0.0);
    let tint = tint.clamp(-1.0, 1.0);
    let shade = |c: f32| {
        if tint < 0.0 {
            c * (1.0 + tint)
        } else {
            c + (1.0 - c) * tint
        }
    };
    Some(Rgb(shade(base.0), shade(base.1), shade(base.2)))
}

fn border(node: Option<Node>, theme: &[Rgb]) -> Option<(Rgb, f32)> {
    let node = node?;
    let width = match node.attribute("style")? {
        "none" => return None,
        "hair" => 0.25,
        "medium" | "mediumDashed" | "mediumDashDot" | "mediumDashDotDot" | "slantDashDot" => 1.25,
        "thick" | "double" => 1.75,
        _ => 0.5,
    };
    let ink = kid(node, "color").and_then(|c| color(c, theme));
    Some((ink.unwrap_or(Rgb::BLACK), width))
}

fn read_styles(pkg: &mut Package, locale: Locale) -> Result<Vec<CellStyle>> {
    if !pkg.has("xl/styles.xml") {
        return Ok(vec![CellStyle::default()]);
    }
    let theme = theme_colors(pkg);
    let xml = pkg.read_xml("xl/styles.xml")?;
    let doc = parse(&xml)?;
    let root = doc.root_element();
    let list = |name: &str, item: &'static str| -> Vec<Node> {
        kid(root, name)
            .map(|n| kids(n, item).collect())
            .unwrap_or_default()
    };
    let formats: HashMap<u32, &str> = list("numFmts", "numFmt")
        .into_iter()
        .filter_map(|n| Some((num(n, "numFmtId")?, n.attribute("formatCode")?)))
        .collect();
    let fonts = list("fonts", "font");
    let fills = list("fills", "fill");
    let borders = list("borders", "border");
    let mut styles = Vec::new();
    for xf in list("cellXfs", "xf") {
        let mut style = CellStyle::default();
        let id: u32 = num(xf, "numFmtId").unwrap_or(0);
        if let Some(code) = formats
            .get(&id)
            .copied()
            .or(number_format::builtin(id, locale.turkish))
        {
            style.format = code.to_string();
        }
        let pick =
            |list: &[Node<'_, '_>], name: &str| num::<usize>(xf, name).filter(|i| *i < list.len());
        if let Some(font) = pick(&fonts, "fontId").map(|i| fonts[i]) {
            style.bold =
                kid(font, "b").is_some_and(|b| b.attribute("val").is_none() || on(b, "val"));
            if let Some(size) = kid(font, "sz").and_then(|n| real(n, "val")) {
                style.size = size.clamp(1.0, 200.0);
            }
            if let Some(rgb) = kid(font, "color").and_then(|n| color(n, &theme)) {
                style.color = rgb;
            }
        }
        if let Some(pattern) = pick(&fills, "fillId").and_then(|i| kid(fills[i], "patternFill"))
            && !matches!(pattern.attribute("patternType"), None | Some("none"))
        {
            style.fill = kid(pattern, "fgColor").and_then(|n| color(n, &theme));
        }
        if let Some(b) = pick(&borders, "borderId").map(|i| borders[i]) {
            style.borders = Borders {
                left: border(kid(b, "left").or(kid(b, "start")), &theme),
                right: border(kid(b, "right").or(kid(b, "end")), &theme),
                top: border(kid(b, "top"), &theme),
                bottom: border(kid(b, "bottom"), &theme),
            };
        }
        if let Some(a) = kid(xf, "alignment") {
            let horizontal = a.attribute("horizontal");
            style.align = match horizontal {
                Some("left" | "fill" | "justify" | "distributed") => Some(Align::Left),
                Some("center" | "centerContinuous") => Some(Align::Center),
                Some("right") => Some(Align::Right),
                _ => None,
            };
            style.vertical = match a.attribute("vertical") {
                Some("top" | "justify" | "distributed") => Vertical::Top,
                Some("center") => Vertical::Middle,
                _ => Vertical::Bottom,
            };
            style.wrap = on(a, "wrapText") || matches!(horizontal, Some("justify" | "distributed"));
            style.indent = real(a, "indent").unwrap_or(0.0).clamp(0.0, 50.0) * 6.5;
        }
        styles.push(style);
    }
    if styles.is_empty() {
        styles.push(CellStyle::default());
    }
    Ok(styles)
}

/// Text of a shared or inline string; phonetic hints are left out.
fn rich_text(node: Node) -> String {
    let mut out = String::new();
    for n in node.children().filter(Node::is_element) {
        match n.tag_name().name() {
            "t" => out.push_str(n.text().unwrap_or("")),
            "r" => out.extend(kids(n, "t").filter_map(|t| t.text())),
            _ => {}
        }
    }
    if let Some((end, _)) = out.char_indices().nth(MAX_CELL_TEXT) {
        out.truncate(end);
    }
    unescape(out)
}

/// Excel writes control characters as `_x000D_`.
fn unescape(text: String) -> String {
    if !text.contains("_x") {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(at) = rest.find("_x") {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let code = rest
            .get(2..6)
            .filter(|_| rest.as_bytes().get(6) == Some(&b'_'))
            .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
            .and_then(char::from_u32);
        match code {
            Some(c) => {
                // The line break that follows a carriage return is enough.
                if c != '\r' {
                    out.push(c);
                }
                rest = &rest[7..];
            }
            None => {
                out.push_str("_x");
                rest = &rest[2..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn shared_strings(pkg: &mut Package) -> Result<Vec<String>> {
    if !pkg.has("xl/sharedStrings.xml") {
        return Ok(Vec::new());
    }
    let xml = pkg.read_xml("xl/sharedStrings.xml")?;
    let doc = parse(&xml)?;
    Ok(kids(doc.root_element(), "si").map(rich_text).collect())
}

/// Column width in characters to points: 7 pixels a digit, 96 pixels an inch.
fn column_points(chars: f32) -> f32 {
    (chars.clamp(0.0, 255.0) * 7.0).round() * 0.75
}

fn page_setup(root: Node) -> PageSetup {
    let mut setup = PageSetup {
        size: A4,
        landscape: None,
        margins: (54.0, 50.4, 54.0, 50.4),
        scale: 1.0,
        fit: None,
        grid: kid(root, "printOptions").is_some_and(|n| on(n, "gridLines")),
        across_first: false,
    };
    if let Some(m) = kid(root, "pageMargins") {
        let get = |name: &str, default: f32| {
            real(m, name).map_or(default, |inches| (inches * 72.0).clamp(0.0, 200.0))
        };
        setup.margins = (
            get("top", setup.margins.0),
            get("right", setup.margins.1),
            get("bottom", setup.margins.2),
            get("left", setup.margins.3),
        );
    }
    let fit = kid(root, "sheetPr")
        .and_then(|n| kid(n, "pageSetUpPr"))
        .is_some_and(|n| on(n, "fitToPage"));
    if fit {
        setup.fit = Some((1, 1));
    }
    if let Some(p) = kid(root, "pageSetup") {
        setup.size = match num::<u32>(p, "paperSize") {
            Some(1) => LETTER,
            Some(3) => (792.0, 1224.0),
            Some(5) => (612.0, 1008.0),
            Some(7) => (522.0, 756.0),
            Some(8) => (A4.1, 2.0 * A4.0),
            Some(11) => (A4.1 / 2.0, A4.0),
            Some(13) => (515.9, 728.5),
            _ => A4,
        };
        setup.landscape = match p.attribute("orientation") {
            Some("landscape") => Some(true),
            Some("portrait") => Some(false),
            _ => None,
        };
        setup.across_first = p.attribute("pageOrder") == Some("overThenDown");
        if fit {
            setup.fit = Some((
                num(p, "fitToWidth").unwrap_or(1),
                num(p, "fitToHeight").unwrap_or(1),
            ));
        } else if let Some(percent) = real(p, "scale") {
            setup.scale = (percent / 100.0).clamp(0.1, 4.0);
        }
    }
    setup
}

struct Book {
    styles: Vec<CellStyle>,
    strings: Vec<String>,
    locale: Locale,
    cells: usize,
    uncalculated: usize,
    /// Bytes of text in all cells so far.
    text: usize,
}

impl Book {
    fn cell(&mut self, c: Node) -> Cell {
        let style = num::<usize>(c, "s")
            .filter(|i| *i < self.styles.len())
            .unwrap_or(0);
        let format = &self.styles[style].format;
        let value = kid(c, "v").and_then(|v| v.text()).unwrap_or("");
        let mut cell = Cell {
            text: String::new(),
            style,
            color: None,
            align: Align::Left,
            number: false,
        };
        if value.is_empty() && kid(c, "f").is_some() && c.attribute("t") != Some("str") {
            self.uncalculated += 1;
        }
        match c.attribute("t").unwrap_or("n") {
            "s" => {
                let shared = value
                    .trim()
                    .parse()
                    .ok()
                    .and_then(|i: usize| self.strings.get(i));
                cell.text = format_text(shared.map_or("", String::as_str), format);
            }
            "str" => cell.text = format_text(value, format),
            "inlineStr" => {
                let text = kid(c, "is").map(rich_text).unwrap_or_default();
                cell.text = format_text(&text, format);
            }
            "b" => {
                cell.align = Align::Center;
                cell.text = match (value.trim(), self.locale.turkish) {
                    ("", _) => "",
                    ("1" | "true", true) => "DOĞRU",
                    ("1" | "true", false) => "TRUE",
                    (_, true) => "YANLIŞ",
                    (_, false) => "FALSE",
                }
                .into();
            }
            "e" => {
                cell.align = Align::Center;
                cell.text = value.into();
            }
            // ISO dates, written by few programs.
            "d" => cell.text = value.replace('T', " "),
            _ => {
                cell.align = Align::Right;
                cell.number = true;
                if let Some(v) = value.trim().parse().ok().filter(|v: &f64| v.is_finite()) {
                    let shown = format_number(v, format, self.locale);
                    cell.text = shown.text;
                    cell.color = shown.color;
                }
            }
        }
        if let Some(align) = self.styles[style].align {
            cell.align = align;
        }
        cell
    }

    fn sheet(&mut self, root: Node, print_area: Option<Range>, job: &Job) -> Result<Sheet> {
        let format = kid(root, "sheetFormatPr");
        let hidden_rows = format.is_some_and(|f| on(f, "zeroHeight"));
        let default_height = format
            .and_then(|f| real(f, "defaultRowHeight"))
            .unwrap_or(15.0)
            .clamp(0.0, MAX_ROW_HEIGHT);
        let default_width = format
            .and_then(|f| real(f, "defaultColWidth").or(real(f, "baseColWidth").map(|w| w + 0.71)))
            .unwrap_or(9.14);
        let mut columns: Vec<(u32, u32, f32)> = kid(root, "cols")
            .map(|cols| {
                kids(cols, "col")
                    .filter_map(|c| {
                        let first: u32 = num(c, "min")?;
                        let last: u32 = num(c, "max")?;
                        let width = real(c, "width").unwrap_or(default_width);
                        let shown = if on(c, "hidden") {
                            0.0
                        } else {
                            column_points(width)
                        };
                        (first >= 1 && last >= first).then(|| (first - 1, last - 1, shown))
                    })
                    .collect()
            })
            .unwrap_or_default();
        columns.sort_by_key(|c| c.0);
        let mut sheet = Sheet {
            cells: BTreeMap::new(),
            rows: HashMap::new(),
            columns,
            default_height: if hidden_rows { 0.0 } else { default_height },
            default_width: column_points(default_width),
            merges: Vec::new(),
            breaks: HashSet::new(),
            column_breaks: HashSet::new(),
            setup: page_setup(root),
            print_area,
        };
        let mut next_row = 0;
        for r in kid(root, "sheetData")
            .into_iter()
            .flat_map(|d| kids(d, "row"))
        {
            job.check()?;
            let row = num::<u32>(r, "r").map_or(next_row, |r| r.saturating_sub(1));
            if row >= MAX_ROW {
                break;
            }
            next_row = row + 1;
            sheet.rows.insert(
                row,
                Row {
                    height: real(r, "ht").map(|h| h.clamp(0.0, MAX_ROW_HEIGHT)),
                    fixed: on(r, "customHeight"),
                    hidden: on(r, "hidden"),
                },
            );
            let mut next_column = 0;
            for c in kids(r, "c") {
                let column = c
                    .attribute("r")
                    .and_then(cell_ref)
                    .map_or(next_column, |(_, column)| column);
                if column >= MAX_COLUMN {
                    break;
                }
                next_column = column + 1;
                let cell = self.cell(c);
                if cell.text.is_empty() && !self.styles[cell.style].visible() {
                    continue;
                }
                self.text += cell.text.len();
                if self.text > MAX_TEXT {
                    return Err(Error::TooLarge("the cells hold too much text".into()));
                }
                self.cells += 1;
                if self.cells > MAX_CELLS {
                    return Err(Error::TooLarge(format!("more than {MAX_CELLS} cells")));
                }
                sheet.cells.insert((row, column), cell);
            }
        }
        if let Some(merges) = kid(root, "mergeCells") {
            sheet.merges = kids(merges, "mergeCell")
                .filter_map(|m| m.attribute("ref").and_then(range_ref))
                .collect();
        }
        let breaks = |name: &str| -> HashSet<u32> {
            kid(root, name)
                .into_iter()
                .flat_map(|b| kids(b, "brk"))
                .filter_map(|b| num(b, "id"))
                .collect()
        };
        sheet.breaks = breaks("rowBreaks");
        sheet.column_breaks = breaks("colBreaks");
        Ok(sheet)
    }
}

/// Edges of consecutive rows or columns: item `i` spans `[i]..[i + 1]`.
type Edges = Vec<f32>;

fn edges(sizes: impl Iterator<Item = f32>) -> Edges {
    let mut at = 0.0;
    std::iter::once(0.0)
        .chain(sizes.map(|s| {
            at += s;
            at
        }))
        .collect()
}

/// Groups items into pages no longer than `limit`, as `first..end`.
fn paginate(edges: &[f32], limit: f32, starts: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let count = edges.len().saturating_sub(1);
    let mut pages = Vec::new();
    let mut first = 0;
    for i in 0..count {
        let full = edges[i + 1] - edges[first] > limit + 0.01;
        if i > first && (full || starts(i)) {
            pages.push((first, i));
            first = i;
        }
    }
    if count > first {
        pages.push((first, count));
    }
    pages
}

struct Writer {
    nd: NewDoc,
    fonts: FontSet,
    measure: Measure,
}

/// Where a cell's text goes when that is not simply its own cell.
#[derive(Debug, Clone, Copy)]
struct Place {
    left: f32,
    right: f32,
    fold: bool,
}

/// A sheet ready to draw: the printed range and the size of everything in it.
struct Plan<'a> {
    sheet: &'a Sheet,
    styles: &'a [CellStyle],
    range: Range,
    x: Edges,
    y: Edges,
    /// Merged ranges by their top left cell.
    merged: HashMap<(u32, u32), Range>,
    /// Text that runs over its neighbours, or is folded although the
    /// workbook does not ask for it.
    places: HashMap<(u32, u32), Place>,
}

type At = (u32, u32);
/// First row or column of a page, and the one after its last.
type Span = (usize, usize);

impl Sheet {
    fn column_width(&self, column: u32) -> f32 {
        let after = self.columns.partition_point(|c| c.0 <= column);
        self.columns[..after]
            .last()
            .filter(|c| column <= c.1)
            .map_or(self.default_width, |c| c.2)
    }

    /// The closest cells with text in the same row.
    fn filled_after(&self, (row, column): At) -> Option<u32> {
        self.cells
            .range((row, column + 1)..(row + 1, 0))
            .find(|(_, c)| !c.text.is_empty())
            .map(|((_, column), _)| *column)
    }
    fn filled_before(&self, (row, column): At) -> Option<u32> {
        self.cells
            .range((row, 0)..(row, column))
            .rfind(|(_, c)| !c.text.is_empty())
            .map(|((_, column), _)| *column)
    }

    fn filled(&self, row: u32, column: u32) -> bool {
        self.cells
            .get(&(row, column))
            .is_some_and(|c| !c.text.is_empty())
    }

    /// Whether unwrapped text should stay in its cell: in a table (with a
    /// fill or border) or next to other text. Elsewhere it may run over the
    /// empty neighbour.
    fn confined(&self, row: u32, column: u32, cell: &Cell, style: &CellStyle) -> bool {
        style.visible()
            || match cell.align {
                Align::Left => self.filled(row, column + 1),
                Align::Right => column == 0 || self.filled(row, column - 1),
                Align::Center => true,
            }
    }

    /// The cells to print: everything from A1 to the last cell with content.
    fn used(&self) -> Option<Range> {
        let mut used: Option<(u32, u32)> = None;
        for (&(row, column), cell) in &self.cells {
            if !cell.text.is_empty() {
                let (r, c) = used.unwrap_or((0, 0));
                used = Some((r.max(row), c.max(column)));
            }
        }
        let (text_row, text_column) = used?;
        let (mut bottom, mut right) = (text_row, text_column);
        for &(row, column) in self.cells.keys() {
            if row <= text_row + STYLED_ROWS && column <= text_column + STYLED_COLUMNS {
                bottom = bottom.max(row);
                right = right.max(column);
            }
        }
        Some(Range {
            top: 0,
            left: 0,
            bottom,
            right,
        })
    }
}

impl Writer {
    /// The text as lines: one, or folded to `width`.
    fn lines(
        &mut self,
        cell: &Cell,
        style: &CellStyle,
        width: f32,
        fold: bool,
    ) -> Vec<layout::Line> {
        let text = if fold {
            cell.text.clone()
        } else {
            cell.text.replace(['\r', '\n'], " ")
        };
        let mut para = Para::plain(&text, style.text(cell.color));
        para.line_spacing = LINE;
        if fold {
            para.align = cell.align;
        }
        layout::layout(
            &para,
            if fold { width } else { f32::MAX },
            &mut self.measure,
        )
    }

    /// Width of the text on one line.
    fn natural(&mut self, cell: &Cell, style: &CellStyle) -> f32 {
        self.measure.width(&cell.text, style.text(cell.color))
    }

    /// Column widths, enlarged where the text would touch or cross the edge.
    fn widths(
        &mut self,
        sheet: &Sheet,
        styles: &[CellStyle],
        range: Range,
        merged: &HashMap<At, Range>,
        job: &Job,
    ) -> Result<Vec<f32>> {
        let mut widths: Vec<f32> = (range.left..=range.right)
            .map(|c| sheet.column_width(c))
            .collect();
        for (&(row, column), cell) in &sheet.cells {
            job.check()?;
            let style = &styles[cell.style];
            if !(range.top..=range.bottom).contains(&row)
                || !(range.left..=range.right).contains(&column)
                || cell.text.is_empty()
                || style.wraps(cell)
                || merged.contains_key(&(row, column))
                || sheet.rows.get(&row).is_some_and(|r| r.hidden)
            {
                continue;
            }
            let original = sheet.column_width(column);
            if original <= 0.0 || !(cell.number || sheet.confined(row, column, cell, style)) {
                continue;
            }
            let mut needed = self.natural(cell, style) + style.indent + 2.0 * PAD;
            if !cell.number {
                needed = needed.min((original * GROW).max(GROW_TO));
            }
            let width = &mut widths[(column - range.left) as usize];
            *width = width.max(needed);
        }
        Ok(widths)
    }

    fn plan<'a>(
        &mut self,
        sheet: &'a Sheet,
        styles: &'a [CellStyle],
        job: &Job,
    ) -> Result<Option<Plan<'a>>> {
        let Some(mut range) = sheet.used() else {
            return Ok(None);
        };
        if let Some(area) = sheet.print_area {
            range = Range {
                bottom: area.bottom.min(range.bottom),
                right: area.right.min(range.right),
                ..area
            };
            if range.bottom < range.top || range.right < range.left {
                return Ok(None);
            }
        }
        let merged: HashMap<At, Range> =
            sheet.merges.iter().map(|m| ((m.top, m.left), *m)).collect();
        let mut x = edges(self.widths(sheet, styles, range, &merged, job)?.into_iter());
        // Text after the last column may use the rest of the page, unless a
        // print area sets the limit.
        let end = x[x.len() - 1];
        let limit = if sheet.print_area.is_some() {
            end
        } else {
            end.max(sheet.setup.room(sheet.setup.landscape.unwrap_or(false)).0 / sheet.setup.scale)
        };
        let mut heights: Vec<f32> = (range.top..=range.bottom)
            .map(|r| match sheet.rows.get(&r) {
                Some(row) if row.hidden => 0.0,
                Some(row) => row.height.unwrap_or(sheet.default_height),
                None => sheet.default_height,
            })
            .collect();
        let mut places = HashMap::new();
        let mut reach = end;
        // Merged cells last: they use the rows as the other cells left them.
        let (joined, single): (Vec<_>, Vec<_>) = sheet
            .cells
            .iter()
            .filter(|((row, column), cell)| {
                (range.top..=range.bottom).contains(row)
                    && (range.left..=range.right).contains(column)
                    && !cell.text.is_empty()
                    && !sheet.rows.get(row).is_some_and(|r| r.hidden)
            })
            .partition(|(at, _)| merged.contains_key(at));
        for (&at, cell) in single.into_iter().chain(joined) {
            job.check()?;
            let (row, column) = at;
            let style = &styles[cell.style];
            let area = merged.get(&at);
            let last_column = area.map_or(column, |m| m.right).min(range.right);
            let last_row = area.map_or(row, |m| m.bottom).min(range.bottom);
            let edge = |c: u32| x[(c.clamp(range.left, range.right + 1) - range.left) as usize];
            let (left, right) = (edge(column), edge(last_column + 1));
            if right <= left {
                continue;
            }
            let extra = style.indent + 2.0 * PAD;
            let mut fold = style.wraps(cell);
            let mut space = right - left;
            if !fold && !cell.number {
                let needed = self.natural(cell, style) + extra;
                if needed > space + 0.1 {
                    let (from, to) = match cell.align {
                        _ if area.is_some() || sheet.confined(row, column, cell, style) => {
                            (left, right)
                        }
                        Align::Right => {
                            (sheet.filled_before(at).map_or(0.0, |c| edge(c + 1)), right)
                        }
                        _ => (left, sheet.filled_after(at).map_or(limit, edge)),
                    };
                    space = to - from;
                    fold = needed > space + 0.1;
                    let used = needed.min(space);
                    let place = match cell.align {
                        Align::Right => Place {
                            left: to - used,
                            right: to,
                            fold,
                        },
                        _ => Place {
                            left: from,
                            right: from + used,
                            fold,
                        },
                    };
                    reach = reach.max(place.right);
                    places.insert(at, place);
                }
            }
            let by_hand = sheet.rows.get(&row).is_some_and(|r| r.fixed);
            // A height set by hand only has to hold one line of wrapped text.
            let needed = if fold && !(by_hand && style.wraps(cell)) {
                let height = layout::height(&self.lines(cell, style, space - extra, true));
                (height + 2.0 * PAD_Y).min(MAX_ROW_HEIGHT)
            } else {
                style.line_height() + 2.0 * PAD_Y
            };
            let rows = (row - range.top) as usize..=(last_row - range.top) as usize;
            let missing = needed - heights[rows.clone()].iter().sum::<f32>();
            if missing > 0.0 {
                heights[*rows.end()] += missing;
            }
        }
        while x[x.len() - 1] < reach - 0.1 && range.right + 1 < MAX_COLUMN {
            range.right += 1;
            // Hidden columns have no width; step over them.
            x.push(x[x.len() - 1] + sheet.column_width(range.right));
        }
        Ok(Some(Plan {
            sheet,
            styles,
            range,
            x,
            y: edges(heights.into_iter()),
            merged,
            places,
        }))
    }

    fn sheet(&mut self, sheet: &Sheet, styles: &[CellStyle], job: &Job) -> Result<()> {
        let Some(plan) = self.plan(sheet, styles, job)? else {
            return Ok(());
        };
        let setup = &sheet.setup;
        let (width, height) = (plan.x[plan.x.len() - 1], plan.y[plan.y.len() - 1]);
        if width <= 0.0 || height <= 0.0 {
            return Ok(());
        }
        let (top, _, _, left) = setup.margins;
        // Turn the page when a wide sheet does not say what it wants.
        let landscape = setup
            .landscape
            .unwrap_or(width * setup.scale > setup.room(false).0 + 0.1);
        let page = if landscape {
            (setup.size.1, setup.size.0)
        } else {
            setup.size
        };
        let room = setup.room(landscape);
        let scale = match setup.fit {
            Some((wide, tall)) => {
                let fit = |pages: u32, room: f32, size: f32| match pages {
                    0 => 1.0,
                    n => room * n as f32 / size,
                };
                fit(wide, room.0, width)
                    .min(fit(tall, room.1, height))
                    .clamp(0.1, 1.0)
            }
            None => {
                let fit = room.0 / width;
                if fit >= MIN_SCALE {
                    setup.scale.min(fit)
                } else {
                    setup.scale.min(1.0)
                }
            }
        };
        let columns = paginate(&plan.x, room.0 / scale, |i| {
            sheet.column_breaks.contains(&(plan.range.left + i as u32))
        });
        let rows = paginate(&plan.y, room.1 / scale, |i| {
            sheet.breaks.contains(&(plan.range.top + i as u32))
        });
        for (down, across) in plan.pages(&rows, &columns, job)? {
            job.check()?;
            if self.nd.page_count() >= MAX_PAGES {
                return Err(too_many_pages());
            }
            let id = self.nd.add_page(page.0, page.1);
            let mut canvas = Canvas::new(&self.nd.doc, id);
            let origin = (left, page.1 - top);
            self.page(&plan, &mut canvas, down, across, origin, scale)?;
            canvas.commit(&mut self.nd.doc)?;
        }
        Ok(())
    }

    /// Draws one page. Inside, x and y are points on the sheet with y
    /// growing upwards, so rows have negative positions.
    fn page(
        &mut self,
        plan: &Plan,
        canvas: &mut Canvas,
        rows: (usize, usize),
        columns: (usize, usize),
        origin: (f32, f32),
        scale: f32,
    ) -> Result<()> {
        use crate::pdf::fmt;
        let (x0, x1) = (plan.x[columns.0], plan.x[columns.1]);
        let (y0, y1) = (plan.y[rows.0], plan.y[rows.1]);
        canvas.raw(&format!(
            "q {s} 0 0 {s} {} {} cm {} {} {} {} re W n",
            fmt(origin.0 - x0 * scale),
            fmt(origin.1 + y0 * scale),
            // A little wider, so borders on the edge keep their full width.
            fmt(x0 - 1.0),
            fmt(-y1 - 1.0),
            fmt(x1 - x0 + 2.0),
            fmt(y1 - y0 + 2.0),
            s = fmt(scale),
        ));
        let cells = plan.on_page(rows, columns);
        for (at, cell) in &cells {
            if let Some(fill) = plan.styles[cell.style].fill {
                let (l, t, r, b) = plan.area(*at);
                canvas.rect(&self.nd.doc, l, -b, r - l, b - t, None, Some(fill), 1.0);
            }
        }
        if plan.sheet.setup.grid {
            let line = Rgb(0.75, 0.75, 0.75);
            for x in &plan.x[columns.0..=columns.1] {
                canvas.line(&self.nd.doc, *x, -y0, *x, -y1, line, 0.25, 1.0, false);
            }
            for y in &plan.y[rows.0..=rows.1] {
                canvas.line(&self.nd.doc, x0, -y, x1, -y, line, 0.25, 1.0, false);
            }
        }
        for (at, cell) in &cells {
            let (l, t, r, b) = plan.area(*at);
            let edge = &plan.styles[cell.style].borders;
            for (side, line) in [
                (edge.left, (l, t, l, b)),
                (edge.right, (r, t, r, b)),
                (edge.top, (l, t, r, t)),
                (edge.bottom, (l, b, r, b)),
            ] {
                if let Some((ink, width)) = side {
                    let (ax, ay, bx, by) = line;
                    canvas.line(&self.nd.doc, ax, -ay, bx, -by, ink, width, 1.0, false);
                }
            }
        }
        for (at, cell) in &cells {
            if !cell.text.is_empty() {
                self.text(plan, canvas, *at, cell)?;
            }
        }
        canvas.raw("Q");
        Ok(())
    }

    fn text(
        &mut self,
        plan: &Plan,
        canvas: &mut Canvas,
        at: (u32, u32),
        cell: &Cell,
    ) -> Result<()> {
        use crate::pdf::fmt;
        let style = &plan.styles[cell.style];
        let (l, t, r, b) = plan.area(at);
        if r - l <= 0.0 || b - t <= 0.0 {
            return Ok(());
        }
        let Place {
            left: l,
            right: r,
            fold,
        } = plan.places.get(&at).copied().unwrap_or(Place {
            left: l,
            right: r,
            fold: style.wraps(cell),
        });
        let room = (r - l - 2.0 * PAD - style.indent).max(1.0);
        let mut lines = self.lines(cell, style, room, fold);
        let widest = |lines: &[layout::Line]| lines.iter().map(|l| l.width).fold(0.0, f32::max);
        // A number must never be cut: "1,234" would turn into "1,23".
        if cell.number && widest(&lines) > room {
            let mut smaller = style.clone();
            smaller.size *= (room / widest(&lines)).max(0.05);
            lines = self.lines(cell, &smaller, room, false);
        }
        let width = widest(&lines);
        let height = layout::height(&lines);
        let left = match cell.align {
            Align::Center if !fold => (l + r - width) / 2.0,
            Align::Right if !fold => r - PAD - style.indent - width,
            _ => l + PAD + style.indent,
        };
        let top = match style.vertical {
            Vertical::Top => t + PAD_Y,
            Vertical::Middle => t + (b - t - height) / 2.0,
            Vertical::Bottom => b - PAD_Y - height,
        };
        // Text taller than its row starts at the top, so its beginning shows.
        let top = if height > b - t && fold {
            t + PAD_Y
        } else {
            top
        };
        let cut = left < l - 0.1 || left + width > r + 0.1 || top + height > b + 1.0;
        if cut {
            canvas.raw(&format!(
                "q {} {} {} {} re W n",
                fmt(l),
                fmt(-b),
                fmt(r - l),
                fmt(b - t)
            ));
        }
        layout::draw(
            canvas,
            &mut self.nd.doc,
            &mut self.fonts,
            &lines,
            left,
            -top,
        )?;
        if cut {
            canvas.raw("Q");
        }
        Ok(())
    }
}

impl Plan<'_> {
    /// Left, top, right and bottom of a cell, merged cells included.
    fn area(&self, at: (u32, u32)) -> (f32, f32, f32, f32) {
        let (row, column) = at;
        let (bottom, right) = self
            .merged
            .get(&at)
            .map_or((row, column), |m| (m.bottom, m.right));
        let x = |c: u32| {
            self.x[((c.max(self.range.left) - self.range.left) as usize).min(self.x.len() - 1)]
        };
        let y = |r: u32| {
            self.y[((r.max(self.range.top) - self.range.top) as usize).min(self.y.len() - 1)]
        };
        (x(column), y(row), x(right + 1), y(bottom + 1))
    }

    /// Left and right edge of everything a cell draws.
    fn extent(&self, at: At) -> (f32, f32) {
        let (l, _, r, _) = self.area(at);
        self.places
            .get(&at)
            .map_or((l, r), |p| (l.min(p.left), r.max(p.right)))
    }

    /// The pages that show something, in printing order.
    fn pages(&self, rows: &[Span], columns: &[Span], job: &Job) -> Result<Vec<(Span, Span)>> {
        let across_first = self.sheet.setup.across_first;
        let mut used = BTreeSet::new();
        for &at in self.sheet.cells.keys() {
            job.check()?;
            let (_, t, _, b) = self.area(at);
            let (l, r) = self.extent(at);
            let inside = (self.range.top..=self.range.bottom).contains(&at.0)
                && (self.range.left..=self.range.right).contains(&at.1);
            if !inside || b <= t || r <= l {
                continue;
            }
            let down = rows.partition_point(|p| self.y[p.1] <= t)
                ..rows.partition_point(|p| self.y[p.0] < b);
            let across = columns.partition_point(|p| self.x[p.1] <= l)
                ..columns.partition_point(|p| self.x[p.0] < r);
            for row in down {
                for column in across.clone() {
                    used.insert(if across_first {
                        (row, column)
                    } else {
                        (column, row)
                    });
                    if used.len() > MAX_PAGES {
                        return Err(too_many_pages());
                    }
                }
            }
        }
        Ok(used
            .into_iter()
            .map(|(a, b)| if across_first { (a, b) } else { (b, a) })
            .map(|(row, column)| (rows[row], columns[column]))
            .collect())
    }

    /// Cells that reach into the page. Text can come from a column on
    /// another page, and a merged cell can start on an earlier page.
    fn on_page(&self, rows: Span, columns: Span) -> Vec<(At, &Cell)> {
        let top = self.range.top + rows.0 as u32;
        let bottom = self.range.top + rows.1 as u32;
        let (x0, x1) = (self.x[columns.0], self.x[columns.1]);
        let mut found: Vec<_> = self
            .merged
            .values()
            .filter(|m| m.top < top && m.bottom >= top)
            .filter_map(|m| {
                self.sheet
                    .cells
                    .get(&(m.top, m.left))
                    .map(|c| ((m.top, m.left), c))
            })
            .collect();
        found.sort_by_key(|(at, _)| *at);
        found.extend(
            self.sheet
                .cells
                .range((top, 0)..(bottom, 0))
                .map(|(at, cell)| (*at, cell)),
        );
        found.retain(|(at, _)| {
            let (l, r) = self.extent(*at);
            (self.range.left..=self.range.right).contains(&at.1) && r > x0 && l < x1
        });
        found
    }
}

fn too_many_pages() -> Error {
    Error::TooLarge(format!("more than {MAX_PAGES} pages"))
}

/// Charts and pictures of a sheet.
fn drawings(pkg: &mut Package, part: &str) -> usize {
    let Ok(relations) = pkg.relationships(part) else {
        return 0;
    };
    let mut count = 0;
    for target in relations
        .values()
        .filter(|t| t.contains("drawings/drawing"))
    {
        if let Ok(xml) = pkg.read_xml(target)
            && let Ok(doc) = parse(&xml)
        {
            count += doc
                .descendants()
                .filter(|n| matches!(n.tag_name().name(), "pic" | "graphicFrame"))
                .count();
        }
    }
    count
}

/// Print areas by sheet position. Only single ranges are used.
fn print_areas(workbook: &Document) -> HashMap<usize, Range> {
    workbook
        .descendants()
        .filter(|n| n.attribute("name") == Some("_xlnm.Print_Area"))
        .filter_map(|n| {
            let (_, range) = n.text()?.rsplit_once('!')?;
            let single = !n.text()?.contains("),") && n.text()?.matches('!').count() == 1;
            Some((
                num(n, "localSheetId")?,
                range_ref(range).filter(|_| single)?,
            ))
        })
        .collect()
}

/// Converts XLSX bytes to PDF. `turkish` sets the separators, month names
/// and short date order, which Excel takes from the computer as well.
pub fn to_pdf(bytes: Vec<u8>, turkish: bool, job: &Job) -> Result<Converted> {
    let mut pkg = Package::open(bytes).map_err(|e| match e {
        Error::Unreadable(_) => Error::Unreadable(
            "this is not a readable Excel (.xlsx) file; .xls files and workbooks with an opening password are not supported".into(),
        ),
        other => other,
    })?;
    if !pkg.has("xl/workbook.xml") {
        return Err(Error::Unreadable(
            "this package does not contain an Excel workbook".into(),
        ));
    }
    let xml = pkg.read_xml("xl/workbook.xml")?;
    let workbook = parse(&xml)?;
    let root = workbook.root_element();
    let locale = Locale {
        turkish,
        date1904: kid(root, "workbookPr").is_some_and(|n| on(n, "date1904")),
    };
    let relations = pkg.relationships("xl/workbook.xml")?;
    let areas = print_areas(&workbook);
    let parts: Vec<(usize, String)> = kid(root, "sheets")
        .into_iter()
        .flat_map(|s| kids(s, "sheet"))
        .enumerate()
        .filter(|(_, s)| !matches!(s.attribute("state"), Some("hidden" | "veryHidden")))
        .filter_map(|(i, s)| Some((i, relations.get(relation_id(s)?)?.clone())))
        .collect();
    if parts.len() > MAX_SHEETS {
        return Err(Error::TooLarge(format!("more than {MAX_SHEETS} sheets")));
    }
    let mut book = Book {
        styles: read_styles(&mut pkg, locale)?,
        strings: shared_strings(&mut pkg)?,
        locale,
        cells: 0,
        uncalculated: 0,
        text: 0,
    };
    let mut writer = Writer {
        nd: NewDoc::new(),
        fonts: FontSet::new(),
        measure: Measure::new(),
    };
    let mut skipped = 0;
    for (done, (index, part)) in parts.iter().enumerate() {
        job.check()?;
        let xml = pkg.read_xml(part)?;
        let doc = parse(&xml)?;
        skipped += drawings(&mut pkg, part);
        // A sheet that holds only a chart has no cells.
        if doc.root_element().tag_name().name() == "worksheet" {
            let sheet = book.sheet(doc.root_element(), areas.get(index).copied(), job)?;
            writer.sheet(&sheet, &book.styles, job)?;
        }
        job.step(done + 1, parts.len(), 0.0, 0.9);
    }
    if writer.nd.page_count() == 0 {
        return Err(Error::invalid("this workbook has no cells to print"));
    }
    writer.fonts.finish(&mut writer.nd.doc)?;
    let mut doc = writer.nd.finish(None)?;
    Ok(Converted {
        pdf: crate::pdf::save(&mut doc)?,
        skipped,
        uncalculated: book.uncalculated,
    })
}
