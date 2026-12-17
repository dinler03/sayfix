// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Simple rich-text line layout (spans with font face, size, colour; tabs;
//! forced line breaks; left/centre/right alignment).

use crate::draw::{Canvas, Rgb};
use crate::error::Result;
use crate::fonts::{Face, FontSet, Metrics};
use lopdf::Document;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Style {
    pub face: Face,
    pub size: f32,
    pub color: Rgb,
}

impl Style {
    pub fn new(face: Face, size: f32) -> Self {
        Style {
            face,
            size,
            color: Rgb::BLACK,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone)]
pub struct Para {
    pub spans: Vec<Span>,
    pub align: Align,
    pub indent: f32,
    pub space_before: f32,
    pub space_after: f32,
    pub line_spacing: f32,
    /// Style used for the height of an empty paragraph.
    pub base: Style,
}

impl Para {
    pub fn plain(text: &str, style: Style) -> Self {
        Para {
            spans: vec![Span {
                text: text.to_string(),
                style,
            }],
            align: Align::Left,
            indent: 0.0,
            space_before: 0.0,
            space_after: 0.0,
            line_spacing: 1.2,
            base: style,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.spans.iter().all(|s| s.text.is_empty())
    }
}

#[derive(Debug, Clone)]
pub struct Line {
    /// (x offset from the left edge of the text box, text, style)
    pub items: Vec<(f32, String, Style)>,
    pub width: f32,
    pub ascent: f32,
    pub height: f32,
}

/// Caches font metrics per face.
#[derive(Default)]
pub struct Measure {
    metrics: HashMap<Face, Metrics>,
}

impl Measure {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn get(&mut self, face: Face) -> Result<&mut Metrics> {
        if let std::collections::hash_map::Entry::Vacant(e) = self.metrics.entry(face) {
            e.insert(Metrics::new(face)?);
        }
        self.metrics
            .get_mut(&face)
            .ok_or_else(|| crate::Error::Other("metrics".into()))
    }
    pub fn width(&mut self, text: &str, style: Style) -> f32 {
        self.get(style.face)
            .map(|m| m.width(text, style.size))
            .unwrap_or(0.0)
    }
}

#[derive(Debug, Clone)]
enum Token {
    Word(String, Style),
    Space(Style),
    Tab,
    Break(Style),
}

fn tokenize(para: &Para) -> Vec<Token> {
    let mut tokens = Vec::new();
    for span in &para.spans {
        let mut word = String::new();
        for c in span.text.chars() {
            match c {
                ' ' | '\u{a0}' => {
                    if !word.is_empty() {
                        tokens.push(Token::Word(std::mem::take(&mut word), span.style));
                    }
                    tokens.push(Token::Space(span.style));
                }
                '\t' => {
                    if !word.is_empty() {
                        tokens.push(Token::Word(std::mem::take(&mut word), span.style));
                    }
                    tokens.push(Token::Tab);
                }
                '\n' | '\u{2028}' => {
                    if !word.is_empty() {
                        tokens.push(Token::Word(std::mem::take(&mut word), span.style));
                    }
                    tokens.push(Token::Break(span.style));
                }
                c if c.is_control() => {}
                c => word.push(c),
            }
        }
        if !word.is_empty() {
            tokens.push(Token::Word(word, span.style));
        }
    }
    tokens
}

pub const TAB_STOP: f32 = 36.0;

/// Lays out a paragraph into lines no wider than `width`.
pub fn layout(para: &Para, width: f32, measure: &mut Measure) -> Vec<Line> {
    let width = width.max(10.0);
    let mut lines = Vec::new();
    let mut items: Vec<(f32, String, Style)> = Vec::new();
    let mut x = para.indent;
    let mut max_size: f32 = 0.0;
    let mut pending_space = 0.0f32;
    let spacing = para.line_spacing.max(0.8);
    let finish = |items: &mut Vec<(f32, String, Style)>,
                  max_size: &mut f32,
                  measure: &mut Measure,
                  lines: &mut Vec<Line>| {
        let size = if *max_size > 0.0 {
            *max_size
        } else {
            para.base.size
        };
        let face = items
            .first()
            .map(|i: &(f32, String, Style)| i.2.face)
            .unwrap_or(para.base.face);
        let ascent = measure
            .get(face)
            .map(|m| m.ascent(size))
            .unwrap_or(size * 0.8);
        let w = items
            .last()
            .map(|(x, t, s)| x + measure.width(t, *s))
            .unwrap_or(0.0);
        lines.push(Line {
            items: std::mem::take(items),
            width: w,
            ascent,
            height: size * spacing,
        });
        *max_size = 0.0;
    };
    for token in tokenize(para) {
        match token {
            Token::Space(style) => {
                pending_space += measure.width(" ", style);
            }
            Token::Tab => {
                x += pending_space;
                pending_space = 0.0;
                let next = ((x / TAB_STOP).floor() + 1.0) * TAB_STOP;
                x = if next > width { x } else { next };
            }
            Token::Break(style) => {
                max_size = max_size.max(style.size);
                finish(&mut items, &mut max_size, measure, &mut lines);
                x = para.indent;
                pending_space = 0.0;
            }
            Token::Word(word, style) => {
                let w = measure.width(&word, style);
                if !items.is_empty() && x + pending_space + w > width {
                    finish(&mut items, &mut max_size, measure, &mut lines);
                    x = para.indent;
                    pending_space = 0.0;
                }
                if x + pending_space + w > width && w > width - para.indent {
                    // Split an overlong word.
                    let mut piece = String::new();
                    for c in word.chars() {
                        piece.push(c);
                        if measure.width(&piece, style) > width - x && piece.chars().count() > 1 {
                            piece.pop();
                            items.push((x, std::mem::take(&mut piece), style));
                            max_size = max_size.max(style.size);
                            finish(&mut items, &mut max_size, measure, &mut lines);
                            x = para.indent;
                            piece.push(c);
                        }
                    }
                    let pw = measure.width(&piece, style);
                    items.push((x, piece, style));
                    max_size = max_size.max(style.size);
                    x += pw;
                    pending_space = 0.0;
                    continue;
                }
                x += pending_space;
                pending_space = 0.0;
                // Merge with the previous item when styles match and it ends adjacently.
                if let Some(last) = items.last_mut()
                    && last.2 == style
                    && (last.0 + measure.width(&last.1, style) - x).abs() < 0.01
                {
                    last.1.push_str(&word);
                } else if let Some(last) = items.last_mut()
                    && last.2 == style
                {
                    let gap = x - (last.0 + measure.width(&last.1, style));
                    let space_w = measure.width(" ", style);
                    if (gap - space_w).abs() < 0.01 {
                        last.1.push(' ');
                        last.1.push_str(&word);
                    } else {
                        items.push((x, word, style));
                    }
                } else {
                    items.push((x, word, style));
                }
                max_size = max_size.max(style.size);
                x += w;
            }
        }
    }
    if !items.is_empty() || lines.is_empty() {
        finish(&mut items, &mut max_size, measure, &mut lines);
    }
    for line in &mut lines {
        let shift = match para.align {
            Align::Left => 0.0,
            Align::Center => ((width - line.width) / 2.0).max(0.0),
            Align::Right => (width - line.width).max(0.0),
        };
        if shift > 0.0 {
            for item in &mut line.items {
                item.0 += shift;
            }
        }
    }
    lines
}

/// Height of laid-out lines.
pub fn height(lines: &[Line]) -> f32 {
    lines.iter().map(|l| l.height).sum()
}

/// Draws lines with the top of the first line at visual `top` (y up).
pub fn draw(
    canvas: &mut Canvas,
    doc: &mut Document,
    fonts: &mut FontSet,
    lines: &[Line],
    left: f32,
    top: f32,
) -> Result<f32> {
    let mut y = top;
    for line in lines {
        let baseline = y - line.ascent;
        for (x, text, style) in &line.items {
            let font = fonts.get(doc, style.face)?;
            canvas.text(
                doc,
                font,
                text,
                left + x,
                baseline,
                style.size,
                style.color,
                0.0,
                1.0,
            );
        }
        y -= line.height;
    }
    Ok(y)
}
