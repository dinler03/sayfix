// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! A small reader for PDF object syntax (ISO 32000-1, 7.2 and 7.3). It finds
//! where a dictionary value sits in the raw file, which a parsed document no
//! longer tells.

use std::ops::Range;

/// Nested arrays and dictionaries deeper than this are refused.
const MAX_DEPTH: usize = 64;

struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

fn is_space(b: u8) -> bool {
    matches!(b, b'\0' | b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}

fn is_delimiter(b: u8) -> bool {
    b"()<>[]{}/%".contains(&b)
}

impl<'a> Reader<'a> {
    fn rest(&self) -> &'a [u8] {
        self.data.get(self.at..).unwrap_or_default()
    }

    /// Skips white space and comments.
    fn skip_blank(&mut self) {
        while let Some(&b) = self.data.get(self.at) {
            if b == b'%' {
                let line = self.rest();
                let end = line.iter().position(|b| matches!(b, b'\n' | b'\r'));
                self.at += end.unwrap_or(line.len());
            } else if is_space(b) {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    /// Consumes `token` if it comes next.
    fn eat(&mut self, token: &[u8]) -> bool {
        self.skip_blank();
        let found = self.rest().starts_with(token);
        if found {
            self.at += token.len();
        }
        found
    }

    /// A run of regular characters: a number, keyword or the body of a name.
    fn word(&mut self) -> &'a [u8] {
        let rest = self.rest();
        let end = rest
            .iter()
            .position(|b| is_space(*b) || is_delimiter(*b))
            .unwrap_or(rest.len());
        self.at += end;
        &rest[..end]
    }

    /// A name without its slash, with `#xx` escapes resolved.
    fn name(&mut self) -> Option<Vec<u8>> {
        if !self.eat(b"/") {
            return None;
        }
        let raw = self.word();
        let mut out = Vec::with_capacity(raw.len());
        let mut i = 0;
        while i < raw.len() {
            let escaped = (raw[i] == b'#')
                .then(|| raw.get(i + 1..i + 3))
                .flatten()
                .and_then(|h| std::str::from_utf8(h).ok())
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            out.push(escaped.unwrap_or(raw[i]));
            i += if escaped.is_some() { 3 } else { 1 };
        }
        Some(out)
    }

    /// Moves past `(...)`, honouring escapes and balanced parentheses.
    fn skip_text(&mut self) -> Option<()> {
        let mut open = 0usize;
        loop {
            match self.data.get(self.at)? {
                b'\\' => self.at += 1,
                b'(' => open += 1,
                b')' => open -= 1,
                _ => {}
            }
            self.at += 1;
            if open == 0 {
                return Some(());
            }
        }
    }

    /// Moves past one object.
    fn skip_object(&mut self, depth: usize) -> Option<()> {
        if depth > MAX_DEPTH {
            return None;
        }
        self.skip_blank();
        let rest = self.rest();
        if rest.starts_with(b"<<") {
            self.entries(depth + 1, &mut |_, _| {})
        } else if rest.starts_with(b"<") {
            self.at += rest.iter().position(|b| *b == b'>')? + 1;
            Some(())
        } else if rest.starts_with(b"(") {
            self.skip_text()
        } else if rest.starts_with(b"/") {
            self.name().map(|_| ())
        } else if rest.starts_with(b"[") {
            self.at += 1;
            while !self.eat(b"]") {
                self.skip_object(depth + 1)?;
            }
            Some(())
        } else {
            (!self.word().is_empty()).then_some(())
        }
    }

    /// Reads a dictionary and reports each key with the span of its value.
    fn entries(&mut self, depth: usize, found: &mut dyn FnMut(&[u8], Range<usize>)) -> Option<()> {
        if !self.eat(b"<<") {
            return None;
        }
        while !self.eat(b">>") {
            let key = self.name()?;
            self.skip_blank();
            let start = self.at;
            self.skip_object(depth)?;
            let mut end = self.at;
            // An indirect reference is three words: "12 0 R".
            loop {
                self.skip_blank();
                let rest = self.rest();
                if rest.starts_with(b"/") || rest.starts_with(b">>") {
                    break;
                }
                self.skip_object(depth)?;
                end = self.at;
            }
            found(&key, start..end);
        }
        Some(())
    }
}

/// Where the value of `key` lies in the file, for the dictionary object
/// `number` that starts at `offset`. `None` if the object is not a dictionary,
/// its syntax is broken, or the key is missing or given more than once.
pub fn value_span(file: &[u8], offset: usize, number: u32, key: &[u8]) -> Option<Range<usize>> {
    let mut reader = Reader {
        data: file,
        at: offset,
    };
    reader.skip_blank();
    if reader.word() != number.to_string().as_bytes() {
        return None;
    }
    reader.skip_blank();
    reader.word();
    if !reader.eat(b"obj") {
        return None;
    }
    let mut spans = Vec::new();
    reader.entries(0, &mut |name, span| {
        if name == key {
            spans.push(span);
        }
    })?;
    (spans.len() == 1).then(|| spans.remove(0))
}

/// Decodes a complete `<...>` string. An odd digit count is refused.
pub fn hex_string(token: &[u8]) -> Option<Vec<u8>> {
    let body = token.strip_prefix(b"<")?.strip_suffix(b">")?;
    let digits: Vec<u8> = body
        .iter()
        .filter(|b| !is_space(**b))
        .map(|b| char::from(*b).to_digit(16).map(|d| d as u8))
        .collect::<Option<_>>()?;
    if !digits.len().is_multiple_of(2) {
        return None;
    }
    Some(digits.chunks(2).map(|p| p[0] * 16 + p[1]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str) -> Option<&str> {
        value_span(text.as_bytes(), 0, 7, b"Contents").map(|r| &text[r])
    }

    #[test]
    fn finds_the_value_of_the_right_key() {
        assert_eq!(span("7 0 obj << /Contents <0A> >>"), Some("<0A>"));
        assert_eq!(span("7 0 obj<</A[1 2]/Contents 9 0 R/B 1>>"), Some("9 0 R"));
        // Keys inside comments, text and nested dictionaries do not count.
        let tricky = "7 0 obj <<\n% /Contents <01>\n/N (a \\) /Contents <02>) /D << /Contents <03> >> /Cont#65nts <04>>>";
        assert_eq!(span(tricky), Some("<04>"));
    }

    #[test]
    fn refuses_ambiguous_or_broken_objects() {
        assert_eq!(span("7 0 obj << /Contents <01> /Contents <02> >>"), None);
        assert_eq!(span("8 0 obj << /Contents <01> >>"), None);
        assert_eq!(span("7 0 obj << /Contents <01>"), None);
        assert_eq!(span("7 0 obj << /Contents (never closed >>"), None);
        assert_eq!(span(&format!("7 0 obj << /A {}", "[".repeat(5000))), None);
        assert_eq!(span("7 0 obj << /Other 1 >>"), None);
    }

    #[test]
    fn hex_strings() {
        assert_eq!(hex_string(b"<0a 0B>"), Some(vec![10, 11]));
        assert_eq!(hex_string(b"<0a0>"), None);
        assert_eq!(hex_string(b"<0g>"), None);
        assert_eq!(hex_string(b"0a"), None);
    }
}
