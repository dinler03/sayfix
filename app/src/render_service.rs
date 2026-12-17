// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! A rendering thread that owns PDFium documents. The UI asks for pages at a
//! pixel width and receives RGBA images; only requested (visible) pages are
//! rendered. Newer requests for the same document supersede older ones.

use sayfix_core::render;
use std::collections::{HashMap, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

pub type DocId = u64;

pub enum Request {
    Open {
        id: DocId,
        bytes: Arc<Vec<u8>>,
        password: Option<String>,
    },
    Close(DocId),
    Render {
        id: DocId,
        page: usize,
        width: u32,
    },
    Chars {
        id: DocId,
        page: usize,
    },
}

pub enum Event {
    Opened {
        id: DocId,
        sizes: Vec<(f32, f32)>,
    },
    OpenFailed {
        id: DocId,
        error: sayfix_core::Error,
    },
    Page {
        id: DocId,
        page: usize,
        width: u32,
        image: image::RgbaImage,
    },
    PageFailed {
        id: DocId,
        page: usize,
    },
    Chars {
        id: DocId,
        page: usize,
        chars: crate::textsel::Chars,
    },
}

pub struct RenderService {
    queue: Arc<(Mutex<VecDeque<Request>>, std::sync::Condvar)>,
    events: Receiver<Event>,
    next_id: DocId,
}

impl RenderService {
    pub fn new(ctx: egui::Context) -> Self {
        let queue: Arc<(Mutex<VecDeque<Request>>, std::sync::Condvar)> =
            Arc::new((Mutex::new(VecDeque::new()), std::sync::Condvar::new()));
        let (tx, rx) = channel();
        let q = queue.clone();
        let _ = std::thread::Builder::new()
            .name("sayfix-render".into())
            .spawn(move || worker(q, tx, ctx));
        RenderService {
            queue,
            events: rx,
            next_id: 1,
        }
    }

    fn push(&self, request: Request) {
        let (lock, cv) = &*self.queue;
        if let Ok(mut q) = lock.lock() {
            // Drop queued renders of a page that is requested again.
            if let Request::Render { id, page, width } = &request {
                let class = crate::docview::small(*width);
                q.retain(|r| !matches!(r, Request::Render { id: i, page: p, width: w } if i == id && p == page && crate::docview::small(*w) == class));
            }
            q.push_back(request);
            cv.notify_one();
        }
    }

    pub fn open(&mut self, bytes: Arc<Vec<u8>>, password: Option<String>) -> DocId {
        let id = self.next_id;
        self.next_id += 1;
        self.push(Request::Open {
            id,
            bytes,
            password,
        });
        id
    }

    pub fn close(&self, id: DocId) {
        let (lock, _) = &*self.queue;
        if let Ok(mut q) = lock.lock() {
            q.retain(|r| !matches!(r, Request::Render { id: i, .. } if *i == id));
        }
        self.push(Request::Close(id));
    }

    /// Asks for the text layer of a page (for selecting text).
    pub fn chars(&self, id: DocId, page: usize) {
        self.push(Request::Chars { id, page });
    }

    pub fn render(&self, id: DocId, page: usize, width: u32) {
        self.push(Request::Render { id, page, width });
    }

    /// Cancels queued renders for a document that are not in `keep`.
    pub fn retain_pages(&self, id: DocId, keep: &[usize], class: &dyn Fn(u32) -> bool) {
        let (lock, _) = &*self.queue;
        if let Ok(mut q) = lock.lock() {
            q.retain(|r| match r {
                Request::Render { id: i, page, width } if *i == id && class(*width) => {
                    keep.contains(page)
                }
                _ => true,
            });
        }
    }

    pub fn events(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

fn worker(
    queue: Arc<(Mutex<VecDeque<Request>>, std::sync::Condvar)>,
    tx: Sender<Event>,
    ctx: egui::Context,
) {
    let mut docs: HashMap<DocId, render::Doc> = HashMap::new();
    loop {
        let request = {
            let (lock, cv) = &*queue;
            let Ok(mut q) = lock.lock() else { return };
            loop {
                if let Some(r) = q.pop_front() {
                    break r;
                }
                q = match cv.wait(q) {
                    Ok(q) => q,
                    Err(_) => return,
                };
            }
        };
        let event = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match request {
            Request::Open {
                id,
                bytes,
                password,
            } => match render::open(bytes.as_ref().clone(), password.as_deref()) {
                Ok(doc) => {
                    let n = render::page_count(&doc);
                    let sizes = (0..n)
                        .map(|i| render::page_size(&doc, i).unwrap_or((612.0, 792.0)))
                        .collect();
                    docs.insert(id, doc);
                    Some(Event::Opened { id, sizes })
                }
                Err(error) => Some(Event::OpenFailed { id, error }),
            },
            Request::Close(id) => {
                docs.remove(&id);
                None
            }
            Request::Render { id, page, width } => {
                let doc = docs.get(&id)?;
                Some(match render::render(doc, page, width) {
                    Ok(image) => Event::Page {
                        id,
                        page,
                        width,
                        image,
                    },
                    Err(_) => Event::PageFailed { id, page },
                })
            }
            Request::Chars { id, page } => {
                let doc = docs.get(&id)?;
                // A page without readable text gets an empty layer.
                let chars = render::page_chars(doc, page).unwrap_or_default();
                Some(Event::Chars {
                    id,
                    page,
                    chars: std::sync::Arc::new(chars),
                })
            }
        }));
        if let Ok(Some(event)) = event {
            if tx.send(event).is_err() {
                return;
            }
            ctx.request_repaint();
        }
    }
}
