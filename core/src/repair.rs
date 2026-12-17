// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Repair PDF: re-save through a tolerant parser, falling back to PDFium.

use crate::error::{Error, Result};
use crate::pdf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepairPath {
    Structure,
    Engine,
}

pub fn repair(bytes: &[u8], password: Option<&str>) -> Result<(Vec<u8>, RepairPath)> {
    match pdf::open(bytes, password) {
        Ok(mut doc) => {
            doc.prune_objects();
            let out = pdf::save_classic(&mut doc)?;
            // Verify PDFium can read the result; otherwise use the engine path.
            if crate::render::open(out.clone(), None).is_ok() {
                return Ok((out, RepairPath::Structure));
            }
        }
        Err(e @ (Error::PasswordRequired | Error::WrongPassword)) => return Err(e),
        Err(_) => {}
    }
    let doc = crate::render::open(bytes.to_vec(), password)?;
    if crate::render::page_count(&doc) == 0 {
        return Err(Error::NoPages);
    }
    let out = doc.save_to_bytes().map_err(Error::from)?;
    drop(doc);
    // Normalize once more through lopdf when possible.
    if let Ok(mut d) = pdf::open(&out, None) {
        return Ok((pdf::save_classic(&mut d)?, RepairPath::Engine));
    }
    Ok((out, RepairPath::Engine))
}
