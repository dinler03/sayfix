// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Flatten PDF: bakes form-field appearances into page content and removes
//! the interactive form. Other annotations are kept.

use crate::error::Result;
use crate::fonts::{Face, FontSet};
use crate::pdf::{self, fmt, number};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

fn dict_of(doc: &Document, object: &Object) -> Option<Dictionary> {
    match object {
        Object::Reference(id) => match doc.get_object(*id).ok()? {
            Object::Dictionary(d) => Some(d.clone()),
            Object::Stream(s) => Some(s.dict.clone()),
            _ => None,
        },
        Object::Dictionary(d) => Some(d.clone()),
        _ => None,
    }
}

fn rect(doc: &Document, dict: &Dictionary) -> Option<[f32; 4]> {
    let arr = dict.get(b"Rect").ok()?;
    let arr = match arr {
        Object::Reference(id) => doc.get_object(*id).ok()?.as_array().ok()?.clone(),
        Object::Array(a) => a.clone(),
        _ => return None,
    };
    let v: Vec<f32> = arr.iter().filter_map(number).collect();
    (v.len() == 4).then(|| {
        [
            v[0].min(v[2]),
            v[1].min(v[3]),
            v[0].max(v[2]),
            v[1].max(v[3]),
        ]
    })
}

/// Finds the normal appearance stream id for a widget.
fn normal_appearance(doc: &Document, widget: &Dictionary) -> Option<ObjectId> {
    let ap = dict_of(doc, widget.get(b"AP").ok()?)?;
    match ap.get(b"N").ok()? {
        Object::Reference(id) => match doc.get_object(*id).ok()? {
            Object::Stream(_) => Some(*id),
            Object::Dictionary(states) => {
                let state = widget.get(b"AS").ok()?.as_name().ok()?;
                states.get(state).ok()?.as_reference().ok()
            }
            _ => None,
        },
        Object::Dictionary(states) => {
            let state = widget.get(b"AS").ok()?.as_name().ok()?;
            states.get(state).ok()?.as_reference().ok()
        }
        _ => None,
    }
}

fn inherited_field_value(doc: &Document, widget: &Dictionary, key: &[u8]) -> Option<Object> {
    let mut current = widget.clone();
    for _ in 0..16 {
        if let Ok(v) = current.get(key) {
            return Some(v.clone());
        }
        let parent = current.get(b"Parent").ok()?.as_reference().ok()?;
        current = doc.get_dictionary(parent).ok()?.clone();
    }
    None
}

/// Returns the number of fields flattened.
pub fn flatten(doc: &mut Document) -> Result<usize> {
    let has_form = doc.catalog().map(|c| c.has(b"AcroForm")).unwrap_or(false);
    let mut count = 0;
    let mut fonts = FontSet::new();
    for page in pdf::page_ids(doc) {
        let annots: Vec<Object> = match doc
            .get_dictionary(page)
            .ok()
            .and_then(|d| d.get(b"Annots").ok())
        {
            Some(Object::Array(a)) => a.clone(),
            Some(Object::Reference(id)) => doc
                .get_object(*id)
                .ok()
                .and_then(|o| o.as_array().ok().cloned())
                .unwrap_or_default(),
            _ => continue,
        };
        let mut keep = Vec::new();
        let mut ops = String::new();
        let mut xobjects: Vec<(String, ObjectId)> = Vec::new();
        let mut text_fields: Vec<([f32; 4], String, f32)> = Vec::new();
        for annot in annots {
            let Some(widget) = dict_of(doc, &annot) else {
                continue;
            };
            let is_widget = matches!(widget.get(b"Subtype"), Ok(Object::Name(n)) if n == b"Widget");
            if !is_widget {
                keep.push(annot);
                continue;
            }
            count += 1;
            let flags = widget
                .get(b"F")
                .ok()
                .and_then(|f| f.as_i64().ok())
                .unwrap_or(0);
            if flags & 2 != 0 || flags & 32 != 0 {
                continue; // hidden or no-view
            }
            let Some(r) = rect(doc, &widget) else {
                continue;
            };
            if let Some(ap_id) = normal_appearance(doc, &widget) {
                let (bbox, matrix) = match doc.get_object_mut(ap_id) {
                    Ok(Object::Stream(s)) => {
                        s.dict.set("Type", Object::Name(b"XObject".to_vec()));
                        s.dict.set("Subtype", Object::Name(b"Form".to_vec()));
                        let bbox: Vec<f32> = s
                            .dict
                            .get(b"BBox")
                            .ok()
                            .and_then(|b| b.as_array().ok())
                            .map(|a| a.iter().filter_map(number).collect())
                            .unwrap_or_default();
                        let m: Vec<f32> = s
                            .dict
                            .get(b"Matrix")
                            .ok()
                            .and_then(|b| b.as_array().ok())
                            .map(|a| a.iter().filter_map(number).collect())
                            .unwrap_or_default();
                        (bbox, m)
                    }
                    _ => continue,
                };
                if bbox.len() != 4 {
                    continue;
                }
                let m = if matrix.len() == 6 {
                    matrix
                } else {
                    vec![1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
                };
                let corners = [
                    (bbox[0], bbox[1]),
                    (bbox[2], bbox[1]),
                    (bbox[0], bbox[3]),
                    (bbox[2], bbox[3]),
                ];
                let pts: Vec<(f32, f32)> = corners
                    .iter()
                    .map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]))
                    .collect();
                let bx0 = pts.iter().map(|p| p.0).fold(f32::MAX, f32::min);
                let by0 = pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
                let bx1 = pts.iter().map(|p| p.0).fold(f32::MIN, f32::max);
                let by1 = pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
                if bx1 - bx0 <= 0.0 || by1 - by0 <= 0.0 {
                    continue;
                }
                let sx = (r[2] - r[0]) / (bx1 - bx0);
                let sy = (r[3] - r[1]) / (by1 - by0);
                let tx = r[0] - bx0 * sx;
                let ty = r[1] - by0 * sy;
                let name = format!("SyFl{}", xobjects.len() + 1);
                ops.push_str(&format!(
                    "q {} 0 0 {} {} {} cm /{name} Do Q\n",
                    fmt(sx),
                    fmt(sy),
                    fmt(tx),
                    fmt(ty)
                ));
                xobjects.push((name, ap_id));
            } else if let Some(Object::String(bytes, _)) = inherited_field_value(doc, &widget, b"V")
            {
                let value = pdf::decode_text(&bytes);
                if !value.trim().is_empty() {
                    text_fields.push((r, value, 10.0));
                }
            }
        }
        if !xobjects.is_empty() || !text_fields.is_empty() {
            for (name, id) in &xobjects {
                pdf::add_resource(doc, page, "XObject", name, Object::Reference(*id))?;
            }
            if !text_fields.is_empty() {
                let font = fonts.get(doc, Face::Regular)?;
                let font_name = "SyFlF";
                for (r, value, size) in &text_fields {
                    let size = size.min((r[3] - r[1]) * 0.7).max(4.0);
                    let line = value.lines().next().unwrap_or("");
                    ops.push_str(&format!(
                        "q {} {} {} {} re W n BT /{font_name} {} Tf 0 g {} {} Td {} ET Q\n",
                        fmt(r[0]),
                        fmt(r[1]),
                        fmt(r[2] - r[0]),
                        fmt(r[3] - r[1]),
                        fmt(size),
                        fmt(r[0] + 2.0),
                        fmt(r[1] + (r[3] - r[1] - size) / 2.0 + size * 0.2),
                        font.show(line)
                    ));
                }
                let id = font.id();
                pdf::add_resource(doc, page, "Font", font_name, Object::Reference(id))?;
            }
            pdf::append_content(doc, page, ops.into_bytes())?;
        }
        if let Ok(dict) = doc.get_dictionary_mut(page) {
            if keep.is_empty() {
                dict.remove(b"Annots");
            } else {
                dict.set("Annots", Object::Array(keep));
            }
        }
    }
    fonts.finish(doc)?;
    if has_form && let Ok(catalog) = doc.catalog_mut() {
        catalog.remove(b"AcroForm");
    }
    doc.prune_objects();
    Ok(count)
}

/// Wraps an appearance stream into a Form XObject (helper for tests/other tools).
pub fn form_xobject(bbox: [f32; 4], content: Vec<u8>, resources: Dictionary) -> Stream {
    let mut dict = Dictionary::new();
    dict.set("Type", Object::Name(b"XObject".to_vec()));
    dict.set("Subtype", Object::Name(b"Form".to_vec()));
    dict.set(
        "BBox",
        Object::Array(bbox.iter().map(|v| Object::Real(*v as f64)).collect()),
    );
    dict.set("Resources", Object::Dictionary(resources));
    Stream::new(dict, content)
}
