//! Sayfix core: PDF operations without any GUI dependency.
//!
//! Copyright (C) 2026 dinler03
//! SPDX-License-Identifier: GPL-3.0-or-later
#![allow(clippy::too_many_arguments)]

pub mod draw;
pub mod engine;
pub mod error;
pub mod fonts;
pub mod images;
pub mod job;
pub mod newdoc;
pub mod output;
pub mod pages;
pub mod pagesel;
pub mod pdf;
pub mod redact;
pub mod render;

pub use error::{Error, Result};
pub use job::Job;
pub mod batch;
pub mod blank;
pub mod business;
pub mod clean;
pub mod compare;
pub mod compress;
pub mod convert;
pub mod edit;
pub mod flatten;
pub mod forms;
pub mod layout;
pub mod metadata;
pub mod ocr;
pub mod office;
pub mod repair;
pub mod security;
pub mod signature;
pub mod stamp;
pub mod syntax;
