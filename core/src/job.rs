// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Progress reporting and cooperative cancellation for long operations.

use crate::error::{Error, Result};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// Shared handle between a worker and the UI.
#[derive(Clone, Default)]
pub struct Job {
    cancel: Arc<AtomicBool>,
    /// Progress in 1/10000 units (0..=10000).
    progress: Arc<AtomicU32>,
}

impl Job {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }

    /// Returns `Err(Cancelled)` when the user asked to stop.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }

    /// Sets progress, 0.0..=1.0.
    pub fn set(&self, fraction: f32) {
        let value = (fraction.clamp(0.0, 1.0) * 10000.0) as u32;
        self.progress.store(value, Ordering::Relaxed);
    }

    /// Sets progress as `done / total` within the sub-range `[from, to]`.
    pub fn step(&self, done: usize, total: usize, from: f32, to: f32) {
        let f = if total == 0 {
            1.0
        } else {
            done as f32 / total as f32
        };
        self.set(from + (to - from) * f);
    }

    pub fn fraction(&self) -> f32 {
        self.progress.load(Ordering::Relaxed) as f32 / 10000.0
    }
}
