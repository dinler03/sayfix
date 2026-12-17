// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Make Fillable: real AcroForm fields (text, multi-line text, checkbox,
//! radio button, drop-down) and field suggestions from page drawings/labels.

use crate::error::{Error, Result};
use crate::fonts::{EmbeddedFont, Face};
use crate::pdf::{self, Visual, fmt};
use crate::render;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FieldKind {
    Text,
    Multiline,
    Checkbox,
    /// Radio button; buttons sharing `group` form one choice.
    Radio {
        group: String,
        value: String,
    },
    Dropdown {
        options: Vec<String>,
    },
}

/// A field to create. Geometry is in visual points with the origin at the
/// top-left of the displayed page.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FieldPlacement {
    pub name: String,
    pub kind: FieldKind,
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub required: bool,
}

fn user_rect(v: &Visual, x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
    // Visual top-left → visual bottom-left coordinates.
    let (u0, v0) = (x, v.height - y - h);
    let (u1, v1) = (x + w, v.height - y);
    let a = v.to_user(u0, v0);
    let b = v.to_user(u1, v1);
    [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]
}

fn rect_obj(r: [f32; 4]) -> Object {
    Object::Array(r.iter().map(|v| Object::Real(*v as f64)).collect())
}

fn name(n: &str) -> Object {
    Object::Name(n.as_bytes().to_vec())
}

/// Appearance stream with a matrix that keeps the widget upright on rotated pages.
fn appearance(w: f32, h: f32, rotation: i64, content: String, resources: Dictionary) -> Stream {
    let mut dict = Dictionary::new();
    dict.set("Type", name("XObject"));
    dict.set("Subtype", name("Form"));
    let (bw, bh) = if rotation % 180 == 0 { (w, h) } else { (h, w) };
    dict.set(
        "BBox",
        Object::Array(vec![
            0.into(),
            0.into(),
            Object::Real(bw as f64),
            Object::Real(bh as f64),
        ]),
    );
    let matrix: [f32; 6] = match rotation {
        90 => [0.0, 1.0, -1.0, 0.0, 0.0, 0.0],
        180 => [-1.0, 0.0, 0.0, -1.0, 0.0, 0.0],
        270 => [0.0, -1.0, 1.0, 0.0, 0.0, 0.0],
        _ => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
    };
    dict.set(
        "Matrix",
        Object::Array(matrix.iter().map(|v| Object::Real(*v as f64)).collect()),
    );
    dict.set("Resources", Object::Dictionary(resources));
    Stream::new(dict, content.into_bytes())
}

fn border_ops(w: f32, h: f32) -> String {
    format!(
        "q 1 1 1 rg 0 0 {} {} re f 0.55 0.6 0.7 RG 0.8 w 0.4 0.4 {} {} re S Q\n",
        fmt(w),
        fmt(h),
        fmt(w - 0.8),
        fmt(h - 0.8)
    )
}

fn mk(rotation: i64) -> Object {
    let mut d = Dictionary::new();
    d.set(
        "BC",
        Object::Array(vec![
            Object::Real(0.55),
            Object::Real(0.6),
            Object::Real(0.7),
        ]),
    );
    d.set(
        "BG",
        Object::Array(vec![
            Object::Real(1.0),
            Object::Real(1.0),
            Object::Real(1.0),
        ]),
    );
    if rotation != 0 {
        d.set("R", rotation);
    }
    Object::Dictionary(d)
}

/// Text appearance for a value, using `font` (already registered in DR as /SyFF).
pub fn text_appearance(
    font: &mut EmbeddedFont,
    font_id: ObjectId,
    w: f32,
    h: f32,
    value: &str,
    multiline: bool,
    rotation: i64,
) -> Stream {
    let (bw, bh) = if rotation % 180 == 0 { (w, h) } else { (h, w) };
    let mut ops = border_ops(bw, bh);
    if !value.is_empty() {
        let size = if multiline {
            10.0f32.min(bh * 0.7)
        } else {
            (bh * 0.6).clamp(4.0, 12.0)
        };
        ops.push_str("/Tx BMC q 1 1 ");
        ops.push_str(&format!(
            "{} {} re W n BT /SyFF {} Tf 0 g ",
            fmt(bw - 2.0),
            fmt(bh - 2.0),
            fmt(size)
        ));
        if multiline {
            let lines = font.metrics.wrap(value, size, bw - 6.0);
            let mut y = bh - 2.0 - size;
            ops.push_str(&format!("{} {} Td ", fmt(3.0), fmt(y)));
            for (i, line) in lines.iter().enumerate() {
                if i > 0 {
                    ops.push_str(&format!("0 {} Td ", fmt(-size * 1.2)));
                    y -= size * 1.2;
                    if y < 0.0 {
                        break;
                    }
                }
                ops.push_str(&font.show_identity(line));
                ops.push(' ');
            }
        } else {
            let baseline = (bh - size) / 2.0 + size * 0.22;
            ops.push_str(&format!(
                "{} {} Td {} ",
                fmt(3.0),
                fmt(baseline),
                font.show_identity(value)
            ));
        }
        ops.push_str("ET Q EMC\n");
    }
    let mut font_dict = Dictionary::new();
    font_dict.set("SyFF", Object::Reference(font_id));
    let mut res = Dictionary::new();
    res.set("Font", Object::Dictionary(font_dict));
    appearance(w, h, rotation, ops, res)
}

fn check_appearance(w: f32, h: f32, on: bool, round: bool, rotation: i64) -> Stream {
    let (bw, bh) = if rotation % 180 == 0 { (w, h) } else { (h, w) };
    let s = bw.min(bh);
    let mut ops = String::new();
    if round {
        let k = 0.5523;
        let r = s / 2.0 - 0.6;
        let (cx, cy) = (bw / 2.0, bh / 2.0);
        let circle = |r: f32| {
            format!(
                "{} {} m {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c",
                fmt(cx + r),
                fmt(cy),
                fmt(cx + r),
                fmt(cy + r * k),
                fmt(cx + r * k),
                fmt(cy + r),
                fmt(cx),
                fmt(cy + r),
                fmt(cx - r * k),
                fmt(cy + r),
                fmt(cx - r),
                fmt(cy + r * k),
                fmt(cx - r),
                fmt(cy),
                fmt(cx - r),
                fmt(cy - r * k),
                fmt(cx - r * k),
                fmt(cy - r),
                fmt(cx),
                fmt(cy - r),
                fmt(cx + r * k),
                fmt(cy - r),
                fmt(cx + r),
                fmt(cy - r * k),
                fmt(cx + r),
                fmt(cy)
            )
        };
        ops.push_str(&format!(
            "q 1 1 1 rg 0.4 0.45 0.55 RG 0.8 w {} B Q\n",
            circle(r)
        ));
        if on {
            ops.push_str(&format!("q 0.1 0.2 0.5 rg {} f Q\n", circle(r * 0.5)));
        }
    } else {
        ops.push_str(&border_ops(bw, bh));
        if on {
            ops.push_str(&format!(
                "q 0.1 0.2 0.5 RG {} w 1 J 1 j {} {} m {} {} l {} {} l S Q\n",
                fmt((s * 0.12).max(1.0)),
                fmt(bw * 0.22),
                fmt(bh * 0.52),
                fmt(bw * 0.42),
                fmt(bh * 0.28),
                fmt(bw * 0.8),
                fmt(bh * 0.75)
            ));
        }
    }
    appearance(w, h, rotation, ops, Dictionary::new())
}

fn acroform(doc: &mut Document) -> Result<ObjectId> {
    let existing = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"AcroForm").ok().cloned());
    let id = match existing {
        Some(Object::Reference(id)) => id,
        Some(Object::Dictionary(d)) => {
            let id = doc.add_object(d);
            doc.catalog_mut()
                .map_err(Error::from)?
                .set("AcroForm", Object::Reference(id));
            id
        }
        _ => {
            let mut d = Dictionary::new();
            d.set("Fields", Object::Array(Vec::new()));
            let id = doc.add_object(d);
            doc.catalog_mut()
                .map_err(Error::from)?
                .set("AcroForm", Object::Reference(id));
            id
        }
    };
    Ok(id)
}

/// Font used by form fields: the full Noto Sans (so any typed text renders),
/// registered once in /DR as /SyFF. Returns its object id.
pub fn ensure_form_font(doc: &mut Document) -> Result<ObjectId> {
    let form_id = acroform(doc)?;
    let existing = doc
        .get_dictionary(form_id)
        .ok()
        .and_then(|f| f.get(b"DR").ok())
        .and_then(|dr| match dr {
            Object::Dictionary(d) => Some(d.clone()),
            Object::Reference(r) => doc.get_dictionary(*r).ok().cloned(),
            _ => None,
        })
        .and_then(|dr| dr.get(b"Font").ok().cloned())
        .and_then(|f| match f {
            Object::Dictionary(d) => Some(d),
            Object::Reference(r) => doc.get_dictionary(r).ok().cloned(),
            _ => None,
        })
        .and_then(|f| f.get(b"SyFF").ok().and_then(|o| o.as_reference().ok()));
    if let Some(id) = existing {
        return Ok(id);
    }
    let font = EmbeddedFont::full(doc, Face::Regular)?;
    let id = font.id();
    font.finish(doc)?;
    let form = doc.get_dictionary_mut(form_id).map_err(Error::from)?;
    let mut dr = match form.get(b"DR") {
        Ok(Object::Dictionary(d)) => d.clone(),
        _ => Dictionary::new(),
    };
    let mut fonts = match dr.get(b"Font") {
        Ok(Object::Dictionary(d)) => d.clone(),
        _ => Dictionary::new(),
    };
    fonts.set("SyFF", Object::Reference(id));
    dr.set("Font", Object::Dictionary(fonts));
    form.set("DR", Object::Dictionary(dr));
    form.set("DA", Object::string_literal("/SyFF 0 Tf 0 g"));
    form.set("NeedAppearances", false);
    Ok(id)
}

fn add_annot(doc: &mut Document, page: ObjectId, annot: ObjectId) -> Result<()> {
    let annots = doc
        .get_dictionary(page)
        .ok()
        .and_then(|d| d.get(b"Annots").ok().cloned());
    let mut list = match annots {
        Some(Object::Array(a)) => a,
        Some(Object::Reference(id)) => doc
            .get_object(id)
            .ok()
            .and_then(|o| o.as_array().ok().cloned())
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    list.push(Object::Reference(annot));
    doc.get_dictionary_mut(page)
        .map_err(Error::from)?
        .set("Annots", Object::Array(list));
    Ok(())
}

fn push_field(doc: &mut Document, field: ObjectId) -> Result<()> {
    let form_id = acroform(doc)?;
    let fields = doc
        .get_dictionary(form_id)
        .ok()
        .and_then(|d| d.get(b"Fields").ok().cloned());
    let mut list = match fields {
        Some(Object::Array(a)) => a,
        Some(Object::Reference(id)) => doc
            .get_object(id)
            .ok()
            .and_then(|o| o.as_array().ok().cloned())
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    list.push(Object::Reference(field));
    doc.get_dictionary_mut(form_id)
        .map_err(Error::from)?
        .set("Fields", Object::Array(list));
    Ok(())
}

fn existing_names(doc: &Document) -> Vec<String> {
    crate::pages::form_field_ids(doc)
        .into_iter()
        .filter_map(|f| {
            doc.get_dictionary(f)
                .ok()?
                .get(b"T")
                .ok()?
                .as_str()
                .ok()
                .map(pdf::decode_text)
        })
        .collect()
}

/// Adds the fields to the document.
pub fn create_fields(doc: &mut Document, fields: &[FieldPlacement]) -> Result<()> {
    if fields.is_empty() {
        return Err(Error::invalid("add at least one field"));
    }
    let pages = pdf::page_ids(doc);
    let font_id = ensure_form_font(doc)?;
    let mut font = EmbeddedFont::new(doc, Face::Regular)?; // metrics only; never finished
    let mut names = existing_names(doc);
    let mut radio_groups: Vec<(String, ObjectId)> = Vec::new();
    for f in fields {
        let page = *pages
            .get(f.page)
            .ok_or_else(|| Error::invalid(format!("page {} does not exist", f.page + 1)))?;
        if f.w < 4.0 || f.h < 4.0 {
            return Err(Error::invalid("a field is too small"));
        }
        let visual = Visual::of(doc, page);
        let rect = user_rect(&visual, f.x, f.y, f.w, f.h);
        let (rw, rh) = (rect[2] - rect[0], rect[3] - rect[1]);
        let rotation = visual.rotation;
        let mut widget = Dictionary::new();
        widget.set("Type", name("Annot"));
        widget.set("Subtype", name("Widget"));
        widget.set("Rect", rect_obj(rect));
        widget.set("P", Object::Reference(page));
        widget.set("F", 4);
        widget.set("MK", mk(rotation));
        let mut flags: i64 = if f.required { 2 } else { 0 };
        let unique = |base: &str, names: &mut Vec<String>| {
            let base = if base.trim().is_empty() {
                "field".to_string()
            } else {
                base.replace('.', "_")
            };
            let mut candidate = base.clone();
            let mut n = 2;
            while names.contains(&candidate) {
                candidate = format!("{base}_{n}");
                n += 1;
            }
            names.push(candidate.clone());
            candidate
        };
        match &f.kind {
            FieldKind::Text | FieldKind::Multiline => {
                let multiline = f.kind == FieldKind::Multiline;
                if multiline {
                    flags |= 4096;
                }
                widget.set("FT", name("Tx"));
                widget.set("T", pdf::text_string(&unique(&f.name, &mut names)));
                widget.set(
                    "DA",
                    Object::string_literal(if multiline {
                        "/SyFF 10 Tf 0 g"
                    } else {
                        "/SyFF 0 Tf 0 g"
                    }),
                );
                widget.set("Ff", flags);
                let ap = doc.add_object(text_appearance(
                    &mut font, font_id, rw, rh, "", multiline, rotation,
                ));
                let mut apd = Dictionary::new();
                apd.set("N", Object::Reference(ap));
                widget.set("AP", Object::Dictionary(apd));
                let id = doc.add_object(widget);
                add_annot(doc, page, id)?;
                push_field(doc, id)?;
            }
            FieldKind::Dropdown { options } => {
                let opts: Vec<String> = options
                    .iter()
                    .map(|o| o.trim().to_string())
                    .filter(|o| !o.is_empty())
                    .collect();
                if opts.is_empty() {
                    return Err(Error::invalid("a drop-down needs at least one option"));
                }
                widget.set("FT", name("Ch"));
                widget.set("T", pdf::text_string(&unique(&f.name, &mut names)));
                widget.set("Ff", flags | 131072);
                widget.set(
                    "Opt",
                    Object::Array(opts.iter().map(|o| pdf::text_string(o)).collect()),
                );
                widget.set("DA", Object::string_literal("/SyFF 0 Tf 0 g"));
                let ap = doc.add_object(text_appearance(
                    &mut font, font_id, rw, rh, "", false, rotation,
                ));
                let mut apd = Dictionary::new();
                apd.set("N", Object::Reference(ap));
                widget.set("AP", Object::Dictionary(apd));
                let id = doc.add_object(widget);
                add_annot(doc, page, id)?;
                push_field(doc, id)?;
            }
            FieldKind::Checkbox => {
                widget.set("FT", name("Btn"));
                widget.set("T", pdf::text_string(&unique(&f.name, &mut names)));
                widget.set("Ff", flags);
                widget.set("V", name("Off"));
                widget.set("AS", name("Off"));
                let on = doc.add_object(check_appearance(rw, rh, true, false, rotation));
                let off = doc.add_object(check_appearance(rw, rh, false, false, rotation));
                let mut states = Dictionary::new();
                states.set("Yes", Object::Reference(on));
                states.set("Off", Object::Reference(off));
                let mut apd = Dictionary::new();
                apd.set("N", Object::Dictionary(states));
                widget.set("AP", Object::Dictionary(apd));
                let id = doc.add_object(widget);
                add_annot(doc, page, id)?;
                push_field(doc, id)?;
            }
            FieldKind::Radio { group, value } => {
                let group_name = if group.trim().is_empty() {
                    "choice".to_string()
                } else {
                    group.replace('.', "_")
                };
                let parent = match radio_groups.iter().find(|(g, _)| *g == group_name) {
                    Some((_, id)) => *id,
                    None => {
                        let mut p = Dictionary::new();
                        p.set("FT", name("Btn"));
                        p.set("T", pdf::text_string(&unique(&group_name, &mut names)));
                        p.set("Ff", flags | 32768 | 16384);
                        p.set("V", name("Off"));
                        p.set("Kids", Object::Array(Vec::new()));
                        let id = doc.add_object(p);
                        push_field(doc, id)?;
                        radio_groups.push((group_name.clone(), id));
                        id
                    }
                };
                let state: String = value
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
                    .collect();
                let state = if state.is_empty() {
                    format!("opt{}", radio_groups.len())
                } else {
                    state
                };
                widget.set("Parent", Object::Reference(parent));
                widget.set("AS", name("Off"));
                let on = doc.add_object(check_appearance(rw, rh, true, true, rotation));
                let off = doc.add_object(check_appearance(rw, rh, false, true, rotation));
                let mut states = Dictionary::new();
                states.set(state.as_str(), Object::Reference(on));
                states.set("Off", Object::Reference(off));
                let mut apd = Dictionary::new();
                apd.set("N", Object::Dictionary(states));
                widget.set("AP", Object::Dictionary(apd));
                let id = doc.add_object(widget);
                add_annot(doc, page, id)?;
                if let Ok(Object::Array(kids)) = doc
                    .get_dictionary_mut(parent)
                    .map_err(Error::from)?
                    .get_mut(b"Kids")
                {
                    kids.push(Object::Reference(id));
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- reading & filling

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FieldValue {
    Text(String),
    Bool(bool),
    Choice(String),
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct FieldInfo {
    pub name: String,
    pub kind: String,
    pub page: usize,
    /// Visual rectangle, top-left origin.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub value: FieldValue,
    pub options: Vec<String>,
    pub multiline: bool,
    /// For radio buttons: the on-state of this widget.
    pub export: String,
}

fn inherited(doc: &Document, dict: &Dictionary, key: &[u8]) -> Option<Object> {
    let mut current = dict.clone();
    for _ in 0..16 {
        if let Ok(v) = current.get(key) {
            return Some(v.clone());
        }
        let parent = current.get(b"Parent").ok()?.as_reference().ok()?;
        current = doc.get_dictionary(parent).ok()?.clone();
    }
    None
}

fn full_name(doc: &Document, id: ObjectId) -> String {
    let mut parts = Vec::new();
    let mut current = Some(id);
    let mut guard = 0;
    while let Some(c) = current {
        guard += 1;
        if guard > 16 {
            break;
        }
        let Ok(d) = doc.get_dictionary(c) else { break };
        if let Ok(t) = d.get(b"T").and_then(|t| t.as_str()) {
            parts.push(pdf::decode_text(t));
        }
        current = d.get(b"Parent").ok().and_then(|p| p.as_reference().ok());
    }
    parts.reverse();
    parts.join(".")
}

fn on_state(doc: &Document, widget: &Dictionary) -> Option<String> {
    let ap = match widget.get(b"AP").ok()? {
        Object::Dictionary(d) => d.clone(),
        Object::Reference(r) => doc.get_dictionary(*r).ok()?.clone(),
        _ => return None,
    };
    let n = match ap.get(b"N").ok()? {
        Object::Dictionary(d) => d.clone(),
        Object::Reference(r) => doc.get_dictionary(*r).ok()?.clone(),
        _ => return None,
    };
    n.iter()
        .map(|(k, _)| String::from_utf8_lossy(k).into_owned())
        .find(|k| k != "Off")
}

/// Lists the widgets of every form field.
pub fn read_fields(doc: &Document) -> Vec<FieldInfo> {
    let mut out = Vec::new();
    for (page_index, page) in pdf::page_ids(doc).into_iter().enumerate() {
        let visual = Visual::of(doc, page);
        let annots: Vec<ObjectId> = match doc
            .get_dictionary(page)
            .ok()
            .and_then(|d| d.get(b"Annots").ok())
        {
            Some(Object::Array(a)) => a.iter().filter_map(|o| o.as_reference().ok()).collect(),
            Some(Object::Reference(r)) => doc
                .get_object(*r)
                .ok()
                .and_then(|o| o.as_array().ok())
                .map(|a| a.iter().filter_map(|o| o.as_reference().ok()).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        for id in annots {
            let Ok(w) = doc.get_dictionary(id) else {
                continue;
            };
            if !matches!(w.get(b"Subtype"), Ok(Object::Name(n)) if n == b"Widget") {
                continue;
            }
            let Some(ft) =
                inherited(doc, w, b"FT").and_then(|o| o.as_name().ok().map(|n| n.to_vec()))
            else {
                continue;
            };
            let flags = inherited(doc, w, b"Ff")
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(0);
            let Some(r) = w
                .get(b"Rect")
                .ok()
                .and_then(|r| r.as_array().ok())
                .map(|a| a.iter().filter_map(pdf::number).collect::<Vec<f32>>())
            else {
                continue;
            };
            if r.len() != 4 {
                continue;
            }
            // User rect → visual top-left rect.
            let inv = |x: f32, y: f32| -> (f32, f32) {
                let [a, b, c, d, e, f] = visual.matrix();
                let det = a * d - b * c;
                let (x, y) = (x - e, y - f);
                ((d * x - c * y) / det, (-b * x + a * y) / det)
            };
            let p0 = inv(r[0], r[1]);
            let p1 = inv(r[2], r[3]);
            let (vx0, vx1) = (p0.0.min(p1.0), p0.0.max(p1.0));
            let (vy0, vy1) = (p0.1.min(p1.1), p0.1.max(p1.1));
            let value_obj = inherited(doc, w, b"V");
            let text_value = match &value_obj {
                Some(Object::String(s, _)) => pdf::decode_text(s),
                Some(Object::Name(n)) => String::from_utf8_lossy(n).into_owned(),
                _ => String::new(),
            };
            let options: Vec<String> = inherited(doc, w, b"Opt")
                .and_then(|o| o.as_array().ok().cloned())
                .map(|a| {
                    a.iter()
                        .filter_map(|o| match o {
                            Object::String(s, _) => Some(pdf::decode_text(s)),
                            Object::Array(pair) => pair
                                .get(1)
                                .and_then(|p| p.as_str().ok())
                                .map(pdf::decode_text),
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default();
            let (kind, value, export) = match ft.as_slice() {
                b"Tx" => ("text", FieldValue::Text(text_value), String::new()),
                b"Ch" => ("choice", FieldValue::Choice(text_value), String::new()),
                b"Btn" if flags & 65536 != 0 => continue, // push button
                b"Btn" if flags & 32768 != 0 => {
                    let state = on_state(doc, w).unwrap_or_default();
                    (
                        "radio",
                        FieldValue::Bool(!state.is_empty() && text_value == state),
                        state,
                    )
                }
                b"Btn" => {
                    let as_ = w
                        .get(b"AS")
                        .ok()
                        .and_then(|o| o.as_name().ok())
                        .map(|n| String::from_utf8_lossy(n).into_owned())
                        .unwrap_or_default();
                    (
                        "checkbox",
                        FieldValue::Bool(!as_.is_empty() && as_ != "Off"),
                        on_state(doc, w).unwrap_or_else(|| "Yes".into()),
                    )
                }
                _ => continue,
            };
            let name = if w.has(b"T") {
                full_name(doc, id)
            } else {
                w.get(b"Parent")
                    .ok()
                    .and_then(|p| p.as_reference().ok())
                    .map(|p| full_name(doc, p))
                    .unwrap_or_default()
            };
            out.push(FieldInfo {
                name,
                kind: kind.to_string(),
                page: page_index,
                x: vx0,
                y: visual.height - vy1,
                w: vx1 - vx0,
                h: vy1 - vy0,
                value,
                options,
                multiline: flags & 4096 != 0,
                export,
            });
        }
    }
    out
}

fn widgets_by_name(doc: &Document, name: &str) -> Vec<ObjectId> {
    let mut out = Vec::new();
    for page in pdf::page_ids(doc) {
        let annots: Vec<ObjectId> = match doc
            .get_dictionary(page)
            .ok()
            .and_then(|d| d.get(b"Annots").ok())
        {
            Some(Object::Array(a)) => a.iter().filter_map(|o| o.as_reference().ok()).collect(),
            _ => Vec::new(),
        };
        for id in annots {
            let Ok(w) = doc.get_dictionary(id) else {
                continue;
            };
            if !matches!(w.get(b"Subtype"), Ok(Object::Name(n)) if n == b"Widget") {
                continue;
            }
            let n = if w.has(b"T") {
                full_name(doc, id)
            } else {
                w.get(b"Parent")
                    .ok()
                    .and_then(|p| p.as_reference().ok())
                    .map(|p| full_name(doc, p))
                    .unwrap_or_default()
            };
            if n == name {
                out.push(id);
            }
        }
    }
    out
}

/// Field that holds the value: the widget itself or its parent (for kids without /T).
fn value_holder(doc: &Document, widget: ObjectId) -> ObjectId {
    match doc.get_dictionary(widget) {
        Ok(w) if !w.has(b"T") => w
            .get(b"Parent")
            .ok()
            .and_then(|p| p.as_reference().ok())
            .unwrap_or(widget),
        _ => widget,
    }
}

/// Sets field values and regenerates their appearances.
pub fn fill(doc: &mut Document, values: &[(String, FieldValue)]) -> Result<()> {
    if values.is_empty() {
        return Ok(());
    }
    let font_id = ensure_form_font(doc)?;
    let mut font = EmbeddedFont::new(doc, Face::Regular)?;
    let infos = read_fields(doc);
    for (name, value) in values {
        let widgets = widgets_by_name(doc, name);
        if widgets.is_empty() {
            return Err(Error::invalid(format!("no field named {name}")));
        }
        for w in widgets {
            let holder = value_holder(doc, w);
            let info = infos.iter().find(|i| i.name == *name);
            let Some(info) = info else { continue };
            match (info.kind.as_str(), value) {
                ("text", FieldValue::Text(t))
                | ("choice", FieldValue::Choice(t))
                | ("choice", FieldValue::Text(t)) => {
                    doc.get_dictionary_mut(holder)
                        .map_err(Error::from)?
                        .set("V", pdf::text_string(t));
                    let (r, rotation) = {
                        let wd = doc.get_dictionary(w).map_err(Error::from)?;
                        let r: Vec<f32> = wd
                            .get(b"Rect")
                            .ok()
                            .and_then(|r| r.as_array().ok())
                            .map(|a| a.iter().filter_map(pdf::number).collect())
                            .unwrap_or_default();
                        let rot = wd
                            .get(b"MK")
                            .ok()
                            .and_then(|m| m.as_dict().ok())
                            .and_then(|m| m.get(b"R").ok())
                            .and_then(|r| r.as_i64().ok())
                            .unwrap_or(0);
                        (r, rot)
                    };
                    if r.len() == 4 {
                        let ap = text_appearance(
                            &mut font,
                            font_id,
                            (r[2] - r[0]).abs(),
                            (r[3] - r[1]).abs(),
                            t,
                            info.multiline,
                            rotation,
                        );
                        let ap_id = doc.add_object(ap);
                        let mut apd = Dictionary::new();
                        apd.set("N", Object::Reference(ap_id));
                        doc.get_dictionary_mut(w)
                            .map_err(Error::from)?
                            .set("AP", Object::Dictionary(apd));
                    }
                }
                ("checkbox", FieldValue::Bool(on)) => {
                    let state = on_state(doc, doc.get_dictionary(w).map_err(Error::from)?)
                        .unwrap_or_else(|| "Yes".into());
                    let v = if *on { state } else { "Off".into() };
                    doc.get_dictionary_mut(holder)
                        .map_err(Error::from)?
                        .set("V", name_obj(&v));
                    doc.get_dictionary_mut(w)
                        .map_err(Error::from)?
                        .set("AS", name_obj(&v));
                }
                ("radio", FieldValue::Choice(choice)) => {
                    let state = on_state(doc, doc.get_dictionary(w).map_err(Error::from)?)
                        .unwrap_or_default();
                    let selected = state == *choice;
                    doc.get_dictionary_mut(holder)
                        .map_err(Error::from)?
                        .set("V", name_obj(choice));
                    doc.get_dictionary_mut(w)
                        .map_err(Error::from)?
                        .set("AS", name_obj(if selected { &state } else { "Off" }));
                }
                _ => {
                    return Err(Error::invalid(format!(
                        "value does not match the type of field {name}"
                    )));
                }
            }
        }
    }
    Ok(())
}

fn name_obj(s: &str) -> Object {
    Object::Name(s.as_bytes().to_vec())
}

/// Converts a text string in a field `T` entry (for tests).
pub fn literal(s: &str) -> Object {
    Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
}

// ---------------------------------------------------------------- detection

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Suggestion {
    pub kind: FieldKind,
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: String,
}

fn overlap(a: (f32, f32, f32, f32), b: (f32, f32, f32, f32)) -> f32 {
    let w = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
    let h = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
    if w <= 0.0 || h <= 0.0 { 0.0 } else { w * h }
}

/// Pixels per point when looking for drawn fields.
const DETECT_SCALE: f32 = 2.0;

type Area = (f32, f32, f32, f32);

/// A group of touching pixels of one colour: its box in pixels and how many
/// pixels belong to it.
struct Patch {
    left: usize,
    top: usize,
    right: usize,
    bottom: usize,
    pixels: usize,
}

impl Patch {
    fn width(&self) -> usize {
        self.right - self.left + 1
    }

    fn height(&self) -> usize {
        self.bottom - self.top + 1
    }

    /// Share of the box that the patch fills; 1.0 for a solid rectangle.
    fn fill(&self) -> f32 {
        self.pixels as f32 / (self.width() * self.height()) as f32
    }

    fn area(&self, scale: f32) -> Area {
        (
            self.left as f32 / scale,
            self.top as f32 / scale,
            self.width() as f32 / scale,
            self.height() as f32 / scale,
        )
    }
}

/// Splits a black-and-white page into patches. Returns the ink patches and
/// the paper patches that ink encloses (the insides of boxes and cells).
fn patches(ink: &[bool], width: usize) -> (Vec<Patch>, Vec<Patch>) {
    let height = ink.len() / width.max(1);
    let mut seen = vec![false; ink.len()];
    let (mut dark, mut enclosed) = (Vec::new(), Vec::new());
    let mut todo = Vec::new();
    for start in 0..ink.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        todo.push(start);
        let mut patch = Patch {
            left: width,
            top: height,
            right: 0,
            bottom: 0,
            pixels: 0,
        };
        while let Some(i) = todo.pop() {
            let (x, y) = (i % width, i / width);
            patch.left = patch.left.min(x);
            patch.right = patch.right.max(x);
            patch.top = patch.top.min(y);
            patch.bottom = patch.bottom.max(y);
            patch.pixels += 1;
            let around = [
                (x > 0).then(|| i - 1),
                (x + 1 < width).then(|| i + 1),
                (y > 0).then(|| i - width),
                (y + 1 < height).then(|| i + width),
            ];
            for next in around.into_iter().flatten() {
                if !seen[next] && ink[next] == ink[start] {
                    seen[next] = true;
                    todo.push(next);
                }
            }
        }
        let touches_edge = patch.left == 0
            || patch.top == 0
            || patch.right + 1 == width
            || patch.bottom + 1 == height;
        if ink[start] {
            dark.push(patch);
        } else if !touches_edge {
            enclosed.push(patch);
        }
    }
    (dark, enclosed)
}

/// Suggestions of one page. Keeps them clear of existing fields, of printed
/// text and of each other.
struct PageSuggestions<'a> {
    page: usize,
    taken: Vec<Area>,
    words: &'a [render::TextRun],
    list: Vec<Suggestion>,
}

impl PageSuggestions<'_> {
    fn covers_text(&self, area: Area) -> bool {
        self.words
            .iter()
            .any(|w| overlap((w.x, w.y, w.w, w.h), area) > 0.25 * w.w * w.h)
    }

    fn add(&mut self, kind: FieldKind, area: Area, label: &str) {
        let (x, y, w, h) = area;
        if self.taken.iter().any(|t| overlap(*t, area) > 0.2 * w * h) || self.covers_text(area) {
            return;
        }
        self.taken.push(area);
        self.list.push(Suggestion {
            kind,
            page: self.page,
            x,
            y,
            w,
            h,
            label: label.trim().trim_end_matches(':').trim_end().to_string(),
        });
    }

    /// The text that ends just left of `area` on the same line.
    fn label_before(&self, area: Area) -> String {
        let middle = area.1 + area.3 / 2.0;
        self.words
            .iter()
            .filter(|w| w.x + w.w <= area.0 + 3.0 && area.0 - (w.x + w.w) < 120.0)
            .filter(|w| w.y <= middle + 8.0 && w.y + w.h >= middle - 4.0)
            .max_by(|a, b| (a.x + a.w).total_cmp(&(b.x + b.w)))
            .map(|w| w.text.clone())
            .unwrap_or_default()
    }
}

/// Suggests fields for a printed form: empty boxes, writing lines and labels
/// that end in a colon. They are guesses that the user reviews.
pub fn detect(
    bytes: Vec<u8>,
    password: Option<&str>,
    job: &crate::job::Job,
) -> Result<Vec<Suggestion>> {
    let existing = read_fields(&pdf::open(&bytes, password)?);
    let doc = render::open(bytes, password)?;
    let pages = render::page_count(&doc);
    let mut found = Vec::new();
    for page in 0..pages {
        job.check()?;
        let (page_w, _) = render::page_size(&doc, page)?;
        let image = render::render(&doc, page, (page_w * DETECT_SCALE) as u32)?;
        let scale = image.width() as f32 / page_w;
        let gray = image::DynamicImage::ImageRgb8(render::flatten_alpha(&image)).to_luma8();
        let ink: Vec<bool> = gray.pixels().map(|p| p.0[0] < 150).collect();
        let (dark, enclosed) = patches(&ink, gray.width() as usize);

        // Fill-in lines typed as underscores or dots are lines, not words.
        let words: Vec<render::TextRun> = render::text_runs(&doc, page)?
            .into_iter()
            .filter(|w| w.text.chars().any(char::is_alphanumeric))
            .collect();
        let mut suggestions = PageSuggestions {
            page,
            taken: existing
                .iter()
                .filter(|f| f.page == page)
                .map(|f| (f.x, f.y, f.w, f.h))
                .collect(),
            words: &words,
            list: Vec::new(),
        };

        // The empty inside of a drawn box or table cell.
        for patch in enclosed.iter().filter(|p| p.fill() > 0.9) {
            let area = patch.area(scale);
            let (w, h) = (area.2, area.3);
            if w < 6.0 || !(6.0..=150.0).contains(&h) || w > page_w * 0.96 {
                continue;
            }
            let kind = if w <= 28.0 && (w / h - 1.0).abs() < 0.3 {
                FieldKind::Checkbox
            } else if h > 42.0 {
                FieldKind::Multiline
            } else {
                FieldKind::Text
            };
            let label = suggestions.label_before(area);
            suggestions.add(kind, area, &label);
        }
        // A thin, solid, horizontal stroke: room to write above it.
        for patch in dark.iter().filter(|p| p.fill() > 0.8) {
            let (x, y, w, h) = patch.area(scale);
            if h <= 2.5 && w >= 45.0 && w <= page_w * 0.9 {
                let area = (x, (y - 15.0).max(0.0), w, 15.0);
                let label = suggestions.label_before(area);
                suggestions.add(FieldKind::Text, area, &label);
            }
        }
        // "Name:" with free space up to the next word or the page margin.
        for word in words.iter().filter(|w| w.text.trim().ends_with(':')) {
            let left = word.x + word.w + 5.0;
            let right = words
                .iter()
                .filter(|o| o.x >= left && o.y < word.y + word.h && o.y + o.h > word.y)
                .map(|o| o.x - 5.0)
                .fold(page_w - 40.0, f32::min);
            if word.text.chars().count() <= 48 && right - left >= 56.0 {
                let h = (word.h * 1.5).clamp(13.0, 26.0);
                let area = (
                    left,
                    word.y + (word.h - h) / 2.0,
                    (right - left).min(240.0),
                    h,
                );
                suggestions.add(FieldKind::Text, area, &word.text);
            }
        }
        found.extend(suggestions.list);
        job.step(page + 1, pages, 0.0, 1.0);
    }
    Ok(found)
}
