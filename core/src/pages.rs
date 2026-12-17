// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Page-level operations: merge, extract, delete, reorder, split, rotate, crop.

use crate::error::{Error, Result};
use crate::job::Job;
use crate::pagesel;
use crate::pdf::{self, Rect};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::{BTreeSet, HashSet};

fn catalog_pages_id(doc: &Document) -> Result<ObjectId> {
    doc.catalog()
        .and_then(|c| c.get(b"Pages"))
        .and_then(Object::as_reference)
        .map_err(|_| Error::Unreadable("missing page tree".into()))
}

fn annotation_ids(doc: &Document, page: ObjectId) -> Vec<ObjectId> {
    let annots = match doc
        .get_dictionary(page)
        .ok()
        .and_then(|d| d.get(b"Annots").ok())
    {
        Some(Object::Array(items)) => items.clone(),
        Some(Object::Reference(id)) => doc
            .get_object(*id)
            .ok()
            .and_then(|o| o.as_array().ok().cloned())
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    annots
        .iter()
        .filter_map(|o| o.as_reference().ok())
        .collect()
}

/// Keeps only form fields with a widget in `widgets`. Returns true if `field` survives.
fn filter_field(
    doc: &mut Document,
    field: ObjectId,
    widgets: &HashSet<ObjectId>,
    depth: usize,
) -> bool {
    if depth > 32 {
        return false;
    }
    if widgets.contains(&field) {
        return true;
    }
    let kids: Vec<ObjectId> = match doc
        .get_dictionary(field)
        .ok()
        .and_then(|d| d.get(b"Kids").ok())
    {
        Some(Object::Array(items)) => items.iter().filter_map(|o| o.as_reference().ok()).collect(),
        _ => return false,
    };
    let kept: Vec<ObjectId> = kids
        .into_iter()
        .filter(|k| filter_field(doc, *k, widgets, depth + 1))
        .collect();
    if kept.is_empty() {
        return false;
    }
    if let Ok(dict) = doc.get_dictionary_mut(field) {
        dict.set(
            "Kids",
            Object::Array(kept.into_iter().map(Object::Reference).collect()),
        );
    }
    true
}

fn acroform_id_or_dict(doc: &Document) -> Option<Object> {
    doc.catalog().ok()?.get(b"AcroForm").ok().cloned()
}

fn acroform_mut(doc: &mut Document) -> Option<&mut Dictionary> {
    match acroform_id_or_dict(doc)? {
        Object::Reference(id) => doc.get_dictionary_mut(id).ok(),
        Object::Dictionary(_) => match doc.catalog_mut().ok()?.get_mut(b"AcroForm").ok()? {
            Object::Dictionary(d) => Some(d),
            _ => None,
        },
        _ => None,
    }
}

pub fn form_field_ids(doc: &Document) -> Vec<ObjectId> {
    let form = match acroform_id_or_dict(doc) {
        Some(Object::Reference(id)) => doc.get_dictionary(id).ok().cloned(),
        Some(Object::Dictionary(d)) => Some(d),
        _ => None,
    };
    let fields = form.and_then(|f| f.get(b"Fields").ok().cloned());
    let fields = match fields {
        Some(Object::Reference(id)) => doc.get_object(id).ok().cloned(),
        other => other,
    };
    match fields {
        Some(Object::Array(items)) => items.iter().filter_map(|o| o.as_reference().ok()).collect(),
        _ => Vec::new(),
    }
}

fn set_form_fields(doc: &mut Document, fields: Vec<ObjectId>) {
    if let Some(form) = acroform_mut(doc) {
        form.set(
            "Fields",
            Object::Array(fields.into_iter().map(Object::Reference).collect()),
        );
    }
}

/// Builds a new document containing the pages at `order` (0-based, repeats allowed).
pub fn subset(src: &Document, order: &[usize]) -> Result<Document> {
    if order.is_empty() {
        return Err(Error::invalid("no pages selected"));
    }
    let mut doc = src.clone();
    pdf::materialize_inherited(&mut doc);
    let pages = pdf::page_ids(&doc);
    let root = catalog_pages_id(&doc)?;
    let mut chosen = Vec::with_capacity(order.len());
    let mut used = HashSet::new();
    for &i in order {
        let id = *pages
            .get(i)
            .ok_or_else(|| Error::invalid(format!("page {} does not exist", i + 1)))?;
        if used.insert(id) {
            chosen.push(id);
        } else {
            // Duplicate: clone the page dictionary (content streams are shared).
            let mut copy = doc.get_dictionary(id).map_err(Error::from)?.clone();
            copy.remove(b"Annots");
            chosen.push(doc.add_object(copy));
        }
    }
    let chosen_set: HashSet<ObjectId> = chosen.iter().copied().collect();
    for id in &chosen {
        if let Ok(page) = doc.get_dictionary_mut(*id) {
            page.set("Parent", Object::Reference(root));
        }
    }
    // Drop links into pages that are gone.
    for id in &chosen {
        let annots = annotation_ids(&doc, *id);
        let mut keep = Vec::new();
        for a in annots {
            let dest_page = doc.get_dictionary(a).ok().and_then(|d| {
                let dest = d.get(b"Dest").ok().cloned().or_else(|| {
                    d.get(b"A").ok().and_then(|a| match a {
                        Object::Dictionary(ad) => ad.get(b"D").ok().cloned(),
                        Object::Reference(r) => doc
                            .get_dictionary(*r)
                            .ok()
                            .and_then(|ad| ad.get(b"D").ok().cloned()),
                        _ => None,
                    })
                })?;
                dest.as_array().ok()?.first()?.as_reference().ok()
            });
            match dest_page {
                Some(p) if !chosen_set.contains(&p) && pages.contains(&p) => {}
                _ => keep.push(Object::Reference(a)),
            }
        }
        if let Ok(page) = doc.get_dictionary_mut(*id)
            && page.has(b"Annots")
        {
            page.set("Annots", Object::Array(keep));
        }
    }
    let mut root_dict = Dictionary::new();
    root_dict.set("Type", Object::Name(b"Pages".to_vec()));
    root_dict.set("Count", chosen.len() as i64);
    root_dict.set(
        "Kids",
        Object::Array(chosen.iter().map(|k| Object::Reference(*k)).collect()),
    );
    doc.objects.insert(root, Object::Dictionary(root_dict));

    if (chosen.len() != pages.len() || order.iter().enumerate().any(|(i, &p)| i != p))
        && let Ok(catalog) = doc.catalog_mut()
    {
        {
            for key in [
                &b"Outlines"[..],
                b"StructTreeRoot",
                b"PageLabels",
                b"OpenAction",
            ] {
                catalog.remove(key);
            }
            catalog.remove(b"MarkInfo");
        }
    }
    // Keep only form fields that still have a widget.
    let widgets: HashSet<ObjectId> = chosen
        .iter()
        .flat_map(|p| annotation_ids(&doc, *p))
        .collect();
    let fields = form_field_ids(&doc);
    if !fields.is_empty() {
        let kept: Vec<ObjectId> = fields
            .into_iter()
            .filter(|f| filter_field(&mut doc, *f, &widgets, 0))
            .collect();
        set_form_fields(&mut doc, kept);
    }
    doc.prune_objects();
    doc.renumber_objects();
    Ok(doc)
}

/// Merge PDF: documents in order.
pub fn merge(inputs: Vec<Document>, job: &Job) -> Result<Document> {
    let mut iter = inputs.into_iter();
    let first = iter
        .next()
        .ok_or_else(|| Error::invalid("choose at least two PDFs"))?;
    let n = first.get_pages().len();
    let mut target = subset(&first, &(0..n).collect::<Vec<_>>())?;
    let root = catalog_pages_id(&target)?;
    let mut kids: Vec<ObjectId> = pdf::page_ids(&target);
    let mut fields = form_field_ids(&target);
    let mut names: HashSet<Vec<u8>> = fields
        .iter()
        .filter_map(|f| {
            target
                .get_dictionary(*f)
                .ok()?
                .get(b"T")
                .ok()?
                .as_str()
                .ok()
                .map(|s| s.to_vec())
        })
        .collect();
    let mut first_form: Option<Dictionary> = match acroform_id_or_dict(&target) {
        Some(Object::Reference(id)) => target.get_dictionary(id).ok().cloned(),
        Some(Object::Dictionary(d)) => Some(d),
        _ => None,
    };
    let total = iter.len() + 1;
    for (index, next) in iter.enumerate() {
        job.check()?;
        let count = next.get_pages().len();
        let mut part = subset(&next, &(0..count).collect::<Vec<_>>())?;
        part.renumber_objects_with(target.max_id + 1);
        let part_pages = pdf::page_ids(&part);
        let part_fields = form_field_ids(&part);
        if first_form.is_none() {
            first_form = match acroform_id_or_dict(&part) {
                Some(Object::Reference(id)) => part.get_dictionary(id).ok().cloned(),
                Some(Object::Dictionary(d)) => Some(d),
                _ => None,
            };
        }
        let max = part.max_id;
        target.objects.extend(std::mem::take(&mut part.objects));
        target.max_id = target.max_id.max(max);
        for page in &part_pages {
            if let Ok(dict) = target.get_dictionary_mut(*page) {
                dict.set("Parent", Object::Reference(root));
            }
        }
        kids.extend(part_pages);
        for field in part_fields {
            let name = target
                .get_dictionary(field)
                .ok()
                .and_then(|d| d.get(b"T").ok()?.as_str().ok().map(|s| s.to_vec()));
            if let Some(name) = name {
                let mut unique = name.clone();
                let mut n = 2;
                while names.contains(&unique) {
                    unique = [name.clone(), format!("_{n}").into_bytes()].concat();
                    n += 1;
                }
                names.insert(unique.clone());
                if unique != name
                    && let Ok(dict) = target.get_dictionary_mut(field)
                {
                    dict.set("T", Object::String(unique, lopdf::StringFormat::Literal));
                }
            }
            fields.push(field);
        }
        job.step(index + 2, total, 0.0, 0.9);
    }
    let mut root_dict = Dictionary::new();
    root_dict.set("Type", Object::Name(b"Pages".to_vec()));
    root_dict.set("Count", kids.len() as i64);
    root_dict.set(
        "Kids",
        Object::Array(kids.into_iter().map(Object::Reference).collect()),
    );
    target.objects.insert(root, Object::Dictionary(root_dict));
    if !fields.is_empty() {
        let mut form = first_form.unwrap_or_default();
        form.set(
            "Fields",
            Object::Array(fields.into_iter().map(Object::Reference).collect()),
        );
        let form_id = target.add_object(form);
        if let Ok(catalog) = target.catalog_mut() {
            catalog.set("AcroForm", Object::Reference(form_id));
        }
    }
    target.prune_objects();
    target.renumber_objects();
    Ok(target)
}

pub fn extract(doc: &Document, pages: &str) -> Result<Document> {
    let indices = pagesel::parse(pages, doc.get_pages().len())?;
    subset(doc, &indices)
}

pub fn delete(doc: &Document, pages: &str) -> Result<Document> {
    let total = doc.get_pages().len();
    let remove: BTreeSet<usize> = pagesel::parse(pages, total)?.into_iter().collect();
    let keep: Vec<usize> = (0..total).filter(|i| !remove.contains(i)).collect();
    if keep.is_empty() {
        return Err(Error::invalid("you cannot delete every page"));
    }
    subset(doc, &keep)
}

/// `order` is a permutation of 0..n.
pub fn reorder(doc: &Document, order: &[usize]) -> Result<Document> {
    let total = doc.get_pages().len();
    let mut check: Vec<usize> = order.to_vec();
    check.sort_unstable();
    if check != (0..total).collect::<Vec<_>>() {
        return Err(Error::invalid(
            "the new order must contain every page exactly once",
        ));
    }
    subset(doc, order)
}

/// Adds `angle` (multiple of 90) to each listed page.
pub fn rotate(doc: &mut Document, rotations: &[(usize, i64)]) -> Result<()> {
    pdf::materialize_inherited(doc);
    let pages = pdf::page_ids(doc);
    for &(index, angle) in rotations {
        if angle % 90 != 0 {
            return Err(Error::invalid("rotation must be a multiple of 90°"));
        }
        let id = *pages
            .get(index)
            .ok_or_else(|| Error::invalid(format!("page {} does not exist", index + 1)))?;
        let current = pdf::rotation(doc, id);
        let new = ((current + angle) % 360 + 360) % 360;
        doc.get_dictionary_mut(id)
            .map_err(Error::from)?
            .set("Rotate", new);
    }
    Ok(())
}

pub fn rotate_selection(doc: &mut Document, pages: &str, angle: i64) -> Result<()> {
    let indices = pagesel::parse(pages, doc.get_pages().len())?;
    let list: Vec<(usize, i64)> = indices.into_iter().map(|i| (i, angle)).collect();
    rotate(doc, &list)
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct Margins {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

/// Crop: margins are percentages (0–45) of the visible page, per visual edge.
pub fn crop(doc: &mut Document, margins: Margins, pages: &str) -> Result<()> {
    let clamp = |v: f32| {
        if v.is_finite() {
            v.clamp(0.0, 45.0)
        } else {
            0.0
        }
    };
    let edges = [
        clamp(margins.top),
        clamp(margins.right),
        clamp(margins.bottom),
        clamp(margins.left),
    ];
    if edges.iter().all(|e| *e == 0.0) {
        return Err(Error::invalid("set at least one margin above zero"));
    }
    let ids = pdf::page_ids(doc);
    for index in pagesel::parse(pages, ids.len())? {
        let id = ids[index];
        let r = pdf::crop_box(doc, id);
        let turns = (pdf::rotation(doc, id) / 90) as usize;
        let m: Vec<f32> = (0..4).map(|i| edges[(i + turns) % 4]).collect();
        let (top, right, bottom, left) = (m[0], m[1], m[2], m[3]);
        let new = Rect {
            x0: r.x0 + r.width() * left / 100.0,
            y0: r.y0 + r.height() * bottom / 100.0,
            x1: r.x1 - r.width() * right / 100.0,
            y1: r.y1 - r.height() * top / 100.0,
        };
        doc.get_dictionary_mut(id)
            .map_err(Error::from)?
            .set("CropBox", new.to_object());
    }
    Ok(())
}

/// File name of a split part: its number, then its pages.
fn part_name(index: usize, pages: &[usize]) -> String {
    format!("{:02}-pages-{}.pdf", index + 1, pagesel::label(pages))
}

/// Split by pages per file. Returns parts as `(name, document)`.
pub fn split_every(
    doc: &Document,
    per_file: usize,
    pages: &str,
    job: &Job,
) -> Result<Vec<(String, Document)>> {
    let per_file = per_file.max(1);
    let indices = pagesel::parse(pages, doc.get_pages().len())?;
    let chunks: Vec<&[usize]> = indices.chunks(per_file).collect();
    let mut parts = Vec::with_capacity(chunks.len());
    for (n, chunk) in chunks.iter().enumerate() {
        job.check()?;
        parts.push((part_name(n, chunk), subset(doc, chunk)?));
        job.step(n + 1, chunks.len(), 0.0, 1.0);
    }
    Ok(parts)
}

/// Split at the given page numbers: each listed page starts a new part.
pub fn split_at(doc: &Document, starts: &str, job: &Job) -> Result<Vec<(String, Document)>> {
    let total = doc.get_pages().len();
    let mut cuts: Vec<usize> = pagesel::parse(starts, total)?
        .into_iter()
        .filter(|&i| i > 0)
        .collect();
    cuts.dedup();
    if cuts.is_empty() {
        return Err(Error::invalid(
            "choose at least one page (other than the first) to start a new part",
        ));
    }
    let mut bounds = vec![0];
    bounds.extend(cuts);
    bounds.push(total);
    let mut parts = Vec::new();
    let n = bounds.len() - 1;
    for (k, w) in bounds.windows(2).enumerate() {
        job.check()?;
        let chunk: Vec<usize> = (w[0]..w[1]).collect();
        parts.push((part_name(k, &chunk), subset(doc, &chunk)?));
        job.step(k + 1, n, 0.0, 1.0);
    }
    Ok(parts)
}

/// Split by maximum size: greedy, each candidate is actually serialized.
pub fn split_max_size(
    doc: &Document,
    max_mb: f32,
    pages: &str,
    job: &Job,
) -> Result<Vec<(String, Vec<u8>)>> {
    if !max_mb.is_finite() || max_mb < 1.0 {
        return Err(Error::invalid("choose a part size of 1 MB or more"));
    }
    let limit = (max_mb * 1024.0 * 1024.0) as usize;
    let indices = pagesel::parse(pages, doc.get_pages().len())?;
    let serialize = |chunk: &[usize]| -> Result<Vec<u8>> {
        let mut part = subset(doc, chunk)?;
        pdf::save(&mut part)
    };
    let mut parts: Vec<(Vec<usize>, Vec<u8>)> = Vec::new();
    let mut current: Vec<usize> = Vec::new();
    let mut current_bytes: Vec<u8> = Vec::new();
    for (pos, &page) in indices.iter().enumerate() {
        job.check()?;
        let mut candidate = current.clone();
        candidate.push(page);
        let bytes = serialize(&candidate)?;
        if bytes.len() <= limit {
            current = candidate;
            current_bytes = bytes;
        } else if !current.is_empty() {
            parts.push((
                std::mem::take(&mut current),
                std::mem::take(&mut current_bytes),
            ));
            let single = serialize(&[page])?;
            if single.len() > limit {
                return Err(Error::invalid(format!(
                    "page {} is larger than {max_mb} MB on its own",
                    page + 1
                )));
            }
            current = vec![page];
            current_bytes = single;
        } else {
            return Err(Error::invalid(format!(
                "page {} is larger than {max_mb} MB on its own",
                page + 1
            )));
        }
        job.step(pos + 1, indices.len(), 0.0, 1.0);
    }
    if !current.is_empty() {
        parts.push((current, current_bytes));
    }
    Ok(parts
        .into_iter()
        .enumerate()
        .map(|(n, (idx, bytes))| (part_name(n, &idx), bytes))
        .collect())
}
