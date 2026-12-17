// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Page textures for one open document, fed by the render service.

use crate::render_service::{DocId, Event, RenderService};
use egui::{TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet, VecDeque};

pub enum State {
    Loading,
    Ready,
    Failed(sayfix_core::Error),
}

pub struct DocView {
    pub id: DocId,
    pub sizes: Vec<(f32, f32)>,
    pub state: State,
    textures: HashMap<(usize, bool), (u32, TextureHandle)>,
    pending: HashSet<(usize, u32)>,
    lru: VecDeque<(usize, bool)>,
    pub max_textures: usize,
    chars: HashMap<usize, crate::textsel::Chars>,
    chars_pending: HashSet<usize>,
}

impl DocView {
    pub fn new(id: DocId) -> Self {
        DocView {
            id,
            sizes: Vec::new(),
            state: State::Loading,
            textures: HashMap::new(),
            pending: HashSet::new(),
            lru: VecDeque::new(),
            max_textures: 48,
            chars: HashMap::new(),
            chars_pending: HashSet::new(),
        }
    }

    pub fn pages(&self) -> usize {
        self.sizes.len()
    }

    pub fn is_ready(&self) -> bool {
        matches!(self.state, State::Ready)
    }

    /// Applies a render-service event addressed to this document.
    pub fn handle(&mut self, ctx: &egui::Context, event: Event) {
        match event {
            Event::Opened { sizes, .. } => {
                self.sizes = sizes;
                self.state = State::Ready;
            }
            Event::OpenFailed { error, .. } => self.state = State::Failed(error),
            Event::Page {
                page, width, image, ..
            } => {
                self.pending.remove(&(page, width));
                let size = [image.width() as usize, image.height() as usize];
                let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                let tex = ctx.load_texture(
                    format!("doc{}-p{page}", self.id),
                    color,
                    TextureOptions::LINEAR,
                );
                let key = (page, small(width));
                self.textures.insert(key, (width, tex));
                self.touch(key);
                while self.textures.len() > self.max_textures {
                    let Some(old) = self.lru.pop_back() else {
                        break;
                    };
                    self.textures.remove(&old);
                }
            }
            Event::PageFailed { page, .. } => {
                self.pending.retain(|(p, _)| *p != page);
            }
            Event::Chars { page, chars, .. } => {
                self.chars_pending.remove(&page);
                self.chars.insert(page, chars);
            }
        }
    }

    fn touch(&mut self, key: (usize, bool)) {
        self.lru.retain(|p| *p != key);
        self.lru.push_front(key);
    }

    /// Returns the best texture available for `page`, requesting a new render
    /// when the cached one is missing or much smaller/larger than `width`.
    pub fn texture(
        &mut self,
        service: &RenderService,
        page: usize,
        width: u32,
    ) -> Option<TextureHandle> {
        let width = width.clamp(16, 6000);
        let key = (page, small(width));
        let current = self.textures.get(&key).map(|(w, t)| (*w, t.clone()));
        let good = current
            .as_ref()
            .is_some_and(|(w, _)| (*w as f32 / width as f32 - 1.0).abs() < 0.2);
        if !good
            && !self.pending.iter().any(|(p, w)| {
                *p == page && small(*w) == key.1 && (*w as f32 / width as f32 - 1.0).abs() < 0.2
            })
            && self.is_ready()
        {
            self.pending.insert((page, width));
            service.render(self.id, page, width);
        }
        if current.is_some() {
            self.touch(key);
        }
        current.map(|(_, t)| t)
    }

    /// The text layer of `page`, requested on first use.
    pub fn chars(&mut self, service: &RenderService, page: usize) -> Option<crate::textsel::Chars> {
        if let Some(c) = self.chars.get(&page) {
            return Some(c.clone());
        }
        if self.is_ready() && page < self.pages() && self.chars_pending.insert(page) {
            service.chars(self.id, page);
        }
        None
    }

    /// The text layer of `page` if it is already loaded.
    pub fn loaded_chars(&self, page: usize) -> Option<crate::textsel::Chars> {
        self.chars.get(&page).cloned()
    }

    /// Drops queued work for pages that scrolled away (keeps other size classes).
    pub fn keep_only(&mut self, service: &RenderService, visible: &[usize], thumbnails: bool) {
        self.pending
            .retain(|(p, w)| small(*w) != thumbnails || visible.contains(p));
        service.retain_pages(self.id, visible, &|w| small(w) == thumbnails);
    }
}

/// All open documents, keyed by id.
#[derive(Default)]
pub struct Docs {
    pub map: HashMap<DocId, DocView>,
}

impl Docs {
    pub fn open(
        &mut self,
        service: &mut RenderService,
        bytes: std::sync::Arc<Vec<u8>>,
        password: Option<String>,
    ) -> DocId {
        let id = service.open(bytes, password);
        self.map.insert(id, DocView::new(id));
        id
    }

    pub fn close(&mut self, service: &RenderService, id: DocId) {
        if self.map.remove(&id).is_some() {
            service.close(id);
        }
    }

    pub fn pump(&mut self, ctx: &egui::Context, service: &RenderService) {
        for event in service.events() {
            let id = match &event {
                Event::Opened { id, .. }
                | Event::OpenFailed { id, .. }
                | Event::Page { id, .. }
                | Event::PageFailed { id, .. }
                | Event::Chars { id, .. } => *id,
            };
            if let Some(view) = self.map.get_mut(&id) {
                view.handle(ctx, event);
            }
        }
    }

    pub fn get(&mut self, id: DocId) -> Option<&mut DocView> {
        self.map.get_mut(&id)
    }
}

/// Thumbnails and full-size pages are cached separately.
pub fn small(width: u32) -> bool {
    width < 360
}
