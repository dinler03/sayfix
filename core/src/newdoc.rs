// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Building new PDF documents from scratch.

use crate::error::{Error, Result};
use lopdf::{Dictionary, Document, Object, ObjectId};

pub struct NewDoc {
    pub doc: Document,
    pages_id: ObjectId,
    kids: Vec<ObjectId>,
}

impl NewDoc {
    pub fn new() -> Self {
        let mut doc = Document::with_version("1.7");
        let pages_id = doc.new_object_id();
        NewDoc {
            doc,
            pages_id,
            kids: Vec::new(),
        }
    }

    /// Adds an empty page of the given size (points) and returns its id.
    pub fn add_page(&mut self, width: f32, height: f32) -> ObjectId {
        let mut page = Dictionary::new();
        page.set("Type", Object::Name(b"Page".to_vec()));
        page.set("Parent", Object::Reference(self.pages_id));
        page.set(
            "MediaBox",
            Object::Array(vec![0.into(), 0.into(), width.into(), height.into()]),
        );
        page.set("Resources", Object::Dictionary(Dictionary::new()));
        let id = self.doc.add_object(page);
        self.kids.push(id);
        id
    }

    pub fn page_count(&self) -> usize {
        self.kids.len()
    }

    /// Writes the page tree and catalog. Further pages cannot be added.
    pub fn finish(mut self, title: Option<&str>) -> Result<Document> {
        if self.kids.is_empty() {
            return Err(Error::NoPages);
        }
        let mut pages = Dictionary::new();
        pages.set("Type", Object::Name(b"Pages".to_vec()));
        pages.set("Count", self.kids.len() as i64);
        pages.set(
            "Kids",
            Object::Array(self.kids.iter().map(|k| Object::Reference(*k)).collect()),
        );
        self.doc
            .objects
            .insert(self.pages_id, Object::Dictionary(pages));
        let mut catalog = Dictionary::new();
        catalog.set("Type", Object::Name(b"Catalog".to_vec()));
        catalog.set("Pages", Object::Reference(self.pages_id));
        let catalog_id = self.doc.add_object(catalog);
        self.doc.trailer.set("Root", Object::Reference(catalog_id));
        let mut info = Dictionary::new();
        info.set("Producer", Object::string_literal("Sayfix"));
        if let Some(title) = title {
            info.set("Title", crate::pdf::text_string(title));
        }
        let info_id = self.doc.add_object(info);
        self.doc.trailer.set("Info", Object::Reference(info_id));
        Ok(self.doc)
    }
}

impl Default for NewDoc {
    fn default() -> Self {
        Self::new()
    }
}

/// Common paper sizes in points.
pub const A4: (f32, f32) = (595.276, 841.89);
pub const LETTER: (f32, f32) = (612.0, 792.0);
