// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Text selection in the viewer: hit testing against PDFium's character
//! boxes, the selected range across pages, highlight boxes and copied text.

use sayfix_core::render::TextChar;
use std::sync::Arc;

pub type Chars = Arc<Vec<TextChar>>;

/// A position between characters: before `chars[index]` on `page`.
/// `index` may exceed the page's length; it is clamped where it is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Caret {
    pub page: usize,
    pub index: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Caret,
    pub focus: Caret,
}

impl Selection {
    pub fn at(caret: Caret) -> Self {
        Selection {
            anchor: caret,
            focus: caret,
        }
    }

    /// Start and end in reading order.
    pub fn range(&self) -> (Caret, Caret) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.focus
    }

    /// The part of `page` that is selected, as `start..end` character indices.
    pub fn on_page(&self, page: usize, len: usize) -> Option<(usize, usize)> {
        let (start, end) = self.range();
        if page < start.page || page > end.page {
            return None;
        }
        let s = if page == start.page {
            start.index.min(len)
        } else {
            0
        };
        let e = if page == end.page {
            end.index.min(len)
        } else {
            len
        };
        (s < e).then_some((s, e))
    }
}

/// The caret nearest to a point (page points, top-left origin): the closest
/// character, preferring the same line, then its left or right edge.
/// `None` if the page has no positioned text.
pub fn hit(chars: &[TextChar], x: f32, y: f32) -> Option<usize> {
    let outside = |v: f32, lo: f32, hi: f32| (lo - v).max(v - hi).max(0.0);
    let (index, c) = chars
        .iter()
        .enumerate()
        .filter(|(_, c)| c.has_box())
        .min_by(|(_, a), (_, b)| {
            let score =
                |c: &TextChar| outside(y, c.y, c.y + c.h) * 4.0 + outside(x, c.x, c.x + c.w);
            score(a).total_cmp(&score(b))
        })?;
    Some(if x > c.x + c.w / 2.0 {
        index + 1
    } else {
        index
    })
}

/// Whether the point lies on a character (for the text cursor).
pub fn over_text(chars: &[TextChar], x: f32, y: f32) -> bool {
    chars
        .iter()
        .any(|c| c.has_box() && x >= c.x && x <= c.x + c.w && y >= c.y && y <= c.y + c.h)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\'' || c == '’'
}

/// The word around character `index` (or the single character if it is not
/// part of a word).
pub fn word_at(chars: &[TextChar], index: usize) -> (usize, usize) {
    let Some(c) = chars.get(index) else {
        return (index, index);
    };
    if !is_word(c.ch) {
        return (index, index + 1);
    }
    let mut s = index;
    while s > 0 && is_word(chars[s - 1].ch) {
        s -= 1;
    }
    let mut e = index + 1;
    while e < chars.len() && is_word(chars[e].ch) {
        e += 1;
    }
    (s, e)
}

/// The line around character `index`, without its line break.
pub fn line_at(chars: &[TextChar], index: usize) -> (usize, usize) {
    let brk = |c: &TextChar| c.ch == '\n' || c.ch == '\r';
    let index = index.min(chars.len());
    let s = chars[..index].iter().rposition(brk).map_or(0, |i| i + 1);
    let e = chars[index..]
        .iter()
        .position(brk)
        .map_or(chars.len(), |i| index + i);
    (s, e)
}

/// Highlight boxes for `chars[s..e]`: neighbouring characters on one line
/// are joined into one box. Returned as `(x, y, w, h)` in page points.
pub fn highlight(chars: &[TextChar], s: usize, e: usize) -> Vec<(f32, f32, f32, f32)> {
    let mut out: Vec<(f32, f32, f32, f32)> = Vec::new();
    for c in chars
        .get(s..e)
        .unwrap_or_default()
        .iter()
        .filter(|c| c.has_box())
    {
        if let Some(last) = out.last_mut() {
            let same_line = (c.y - last.1).abs() < last.3.min(c.h) * 0.5;
            if same_line && c.x >= last.0 - 1.0 && c.x <= last.0 + last.2 + c.h {
                let top = last.1.min(c.y);
                let bottom = (last.1 + last.3).max(c.y + c.h);
                last.2 = (c.x + c.w).max(last.0 + last.2) - last.0;
                last.1 = top;
                last.3 = bottom - top;
                continue;
            }
        }
        out.push((c.x, c.y, c.w, c.h));
    }
    out
}

/// The selected text, or `None` while a page in the range has no characters
/// loaded yet. Pages are separated by a line break.
pub fn text(sel: &Selection, page_chars: impl Fn(usize) -> Option<Chars>) -> Option<String> {
    let (start, end) = sel.range();
    let mut parts = Vec::new();
    for page in start.page..=end.page {
        let chars = page_chars(page)?;
        let Some((s, e)) = sel.on_page(page, chars.len()) else {
            continue;
        };
        let mut part = String::new();
        let mut prev = '\0';
        for c in &chars[s..e] {
            match c.ch {
                '\n' if prev == '\r' => {}
                '\r' | '\n' => part.push('\n'),
                '\t' => part.push('\t'),
                // PDFium marks soft hyphens and similar with control codes.
                ch if ch.is_control() => {}
                ch => part.push(ch),
            }
            prev = c.ch;
        }
        parts.push(part);
    }
    Some(parts.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "ab cd" on one line, a PDFium line break, then "ef" on the next line.
    fn sample() -> Vec<TextChar> {
        let c = |ch, x: f32, y: f32| TextChar {
            ch,
            x,
            y,
            w: 8.0,
            h: 12.0,
        };
        let generated = |ch| TextChar {
            ch,
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        };
        vec![
            c('a', 10.0, 10.0),
            c('b', 18.0, 10.0),
            generated(' '),
            c('c', 34.0, 10.0),
            c('d', 42.0, 10.0),
            generated('\r'),
            generated('\n'),
            c('e', 10.0, 30.0),
            c('f', 18.0, 30.0),
        ]
    }

    #[test]
    fn hit_picks_the_nearest_edge_on_the_same_line() {
        let chars = sample();
        assert_eq!(hit(&chars, 11.0, 15.0), Some(0));
        assert_eq!(hit(&chars, 17.0, 15.0), Some(1));
        // Right of the first line's end: after "d", not on the next line.
        assert_eq!(hit(&chars, 200.0, 14.0), Some(5));
        assert_eq!(hit(&chars, 19.0, 35.0), Some(8));
        assert_eq!(hit(&[], 1.0, 1.0), None);
        assert!(over_text(&chars, 12.0, 12.0));
        assert!(!over_text(&chars, 12.0, 25.0));
    }

    #[test]
    fn selection_text_spans_lines_and_pages() {
        let chars: Chars = Arc::new(sample());
        let sel = Selection {
            anchor: Caret { page: 1, index: 1 },
            focus: Caret { page: 0, index: 3 },
        };
        let got = text(&sel, |_| Some(chars.clone()));
        assert_eq!(got.as_deref(), Some("cd\nef\na"));
        // Clamped past the end, as select-all does.
        let all = Selection {
            anchor: Caret { page: 0, index: 0 },
            focus: Caret {
                page: 0,
                index: usize::MAX,
            },
        };
        assert_eq!(
            text(&all, |_| Some(chars.clone())).as_deref(),
            Some("ab cd\nef")
        );
        assert_eq!(text(&sel, |p| (p == 0).then(|| chars.clone())), None);
    }

    #[test]
    fn words_lines_and_highlight_boxes() {
        let chars = sample();
        assert_eq!(word_at(&chars, 4), (3, 5));
        assert_eq!(word_at(&chars, 2), (2, 3));
        assert_eq!(line_at(&chars, 8), (7, 9));
        assert_eq!(line_at(&chars, 1), (0, 5));
        let boxes = highlight(&chars, 0, 9);
        assert_eq!(boxes.len(), 2, "{boxes:?}");
        assert_eq!(boxes[0], (10.0, 10.0, 40.0, 12.0));
    }
}
