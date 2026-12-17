// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Remove hidden info, remove comments, sanitize.

use crate::error::Result;
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::HashSet;

fn page_annots(doc: &Document, page: ObjectId) -> Vec<Object> {
    match doc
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
        _ => Vec::new(),
    }
}

fn subtype(doc: &Document, annot: &Object) -> Vec<u8> {
    let dict = match annot {
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        Object::Dictionary(d) => Some(d),
        _ => None,
    };
    dict.and_then(|d| d.get(b"Subtype").ok())
        .and_then(|o| o.as_name().ok())
        .map(|n| n.to_vec())
        .unwrap_or_default()
}

/// Removes every annotation that is not a form widget, plus page actions.
/// Returns the number removed.
pub fn remove_annotations(doc: &mut Document) -> Result<usize> {
    let mut removed = 0;
    for page in crate::pdf::page_ids(doc) {
        let annots = page_annots(doc, page);
        let keep: Vec<Object> = annots
            .iter()
            .filter(|a| subtype(doc, a) == b"Widget")
            .cloned()
            .collect();
        removed += annots.len() - keep.len();
        if let Ok(dict) = doc.get_dictionary_mut(page) {
            if keep.is_empty() {
                dict.remove(b"Annots");
            } else {
                dict.set("Annots", Object::Array(keep));
            }
            dict.remove(b"AA");
        }
    }
    doc.prune_objects();
    Ok(removed)
}

/// An XMP packet: a metadata stream with XML inside.
fn is_xmp(object: &Object) -> bool {
    object
        .as_stream()
        .is_ok_and(|s| s.dict.has_type(b"Metadata") || name_of(&s.dict, b"Subtype") == b"XML")
}

fn name_of<'a>(dict: &'a Dictionary, key: &[u8]) -> &'a [u8] {
    dict.get(key).and_then(Object::as_name).unwrap_or_default()
}

/// Removes data that readers do not show on the page: document properties,
/// XMP packets, private data of other programs (`/PieceInfo`), and what the
/// document does or how it looks when it is opened.
pub fn remove_hidden_info(doc: &mut Document) -> Result<()> {
    let mut dropped: HashSet<ObjectId> = doc
        .objects
        .iter()
        .filter(|(_, object)| is_xmp(object))
        .map(|(id, _)| *id)
        .collect();
    if let Some(Object::Reference(info)) = doc.trailer.remove(b"Info") {
        dropped.insert(info);
    }
    doc.objects.retain(|id, _| !dropped.contains(id));
    for object in doc.objects.values_mut() {
        let dict = match object {
            Object::Dictionary(dict) => dict,
            Object::Stream(stream) => &mut stream.dict,
            _ => continue,
        };
        dict.remove(b"PieceInfo");
        let points_to_xmp = dict
            .get(b"Metadata")
            .and_then(Object::as_reference)
            .is_ok_and(|id| dropped.contains(&id));
        if points_to_xmp {
            dict.remove(b"Metadata");
        }
    }
    if let Ok(catalog) = doc.catalog_mut() {
        for key in ["OpenAction", "AA", "ViewerPreferences", "Metadata"] {
            catalog.remove(key.as_bytes());
        }
    }
    doc.prune_objects();
    Ok(())
}

/// Clean up: comments + hidden info + embedded JavaScript and launch actions.
pub fn sanitize(doc: &mut Document) -> Result<()> {
    remove_annotations(doc)?;
    remove_hidden_info(doc)?;
    // Drop document JavaScript and embedded files from the name tree.
    let names = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"Names").ok().cloned());
    match names {
        Some(Object::Reference(id)) => {
            if let Ok(d) = doc.get_dictionary_mut(id) {
                d.remove(b"JavaScript");
                d.remove(b"EmbeddedFiles");
            }
        }
        Some(Object::Dictionary(_)) => {
            if let Ok(catalog) = doc.catalog_mut()
                && let Ok(Object::Dictionary(d)) = catalog.get_mut(b"Names")
            {
                d.remove(b"JavaScript");
                d.remove(b"EmbeddedFiles");
            }
        }
        _ => {}
    }
    // Widget actions (JavaScript, Launch, URI) are removed; the fields stay.
    let ids: Vec<ObjectId> = doc.objects.keys().copied().collect();
    for id in ids {
        if let Some(Object::Dictionary(d)) = doc.objects.get_mut(&id)
            && matches!(d.get(b"Subtype"), Ok(Object::Name(n)) if n == b"Widget")
        {
            d.remove(b"A");
            d.remove(b"AA");
        }
    }
    doc.prune_objects();
    Ok(())
}
