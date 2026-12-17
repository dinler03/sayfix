// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Page selection parsing: "1-3, 5, 8-" (1-based, inclusive).

use crate::error::{Error, Result};

/// Parses a page range expression into sorted, unique 0-based indices.
/// An empty expression selects every page.
pub fn parse(expr: &str, total: usize) -> Result<Vec<usize>> {
    if total == 0 {
        return Err(Error::NoPages);
    }
    let expr = expr.trim();
    if expr.is_empty() {
        return Ok((0..total).collect());
    }
    let mut pages = Vec::new();
    for part in expr.split([',', ';']) {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (start, end) = match part.split_once('-') {
            Some((a, b)) => {
                let a = a.trim();
                let b = b.trim();
                let start = if a.is_empty() { 1 } else { num(a)? };
                let end = if b.is_empty() { total } else { num(b)? };
                (start, end)
            }
            None => {
                let n = num(part)?;
                (n, n)
            }
        };
        if start == 0 || end == 0 || start > total || end > total || start > end {
            return Err(Error::invalid(format!(
                "page range '{part}' is outside 1-{total}"
            )));
        }
        pages.extend(start - 1..end);
    }
    pages.sort_unstable();
    pages.dedup();
    if pages.is_empty() {
        return Err(Error::invalid("no pages selected"));
    }
    Ok(pages)
}

fn num(s: &str) -> Result<usize> {
    s.parse::<usize>()
        .map_err(|_| Error::invalid(format!("'{s}' is not a page number")))
}

/// Compact label for a set of 0-based indices, e.g. `1-3_5`.
pub fn label(indices: &[usize]) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < indices.len() {
        let start = indices[i];
        let mut end = start;
        while i + 1 < indices.len() && indices[i + 1] == end + 1 {
            i += 1;
            end = indices[i];
        }
        parts.push(if start == end {
            format!("{}", start + 1)
        } else {
            format!("{}-{}", start + 1, end + 1)
        });
        i += 1;
    }
    parts.join("_")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranges() {
        assert_eq!(parse("1-3,5", 6).ok(), Some(vec![0, 1, 2, 4]));
        assert_eq!(parse("", 3).ok(), Some(vec![0, 1, 2]));
        assert_eq!(parse("4-", 5).ok(), Some(vec![3, 4]));
        assert!(parse("7", 5).is_err());
        assert!(parse("a", 5).is_err());
        assert_eq!(label(&[0, 1, 2, 4]), "1-3_5");
    }
}
