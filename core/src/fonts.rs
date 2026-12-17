// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Embedding of the bundled Noto Sans fonts as Type0/CIDFontType2 with
//! Identity-H encoding and a ToUnicode CMap, so generated text (including
//! Turkish ç ğ ı İ ö ş ü) renders, searches and copies correctly.

use crate::error::{Error, Result};
use crate::pdf::fmt;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use std::collections::{BTreeMap, HashMap};
use subsetter::GlyphRemapper;

pub static NOTO_REGULAR: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Regular.ttf");
pub static NOTO_BOLD: &[u8] = include_bytes!("../../assets/fonts/NotoSans-Bold.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Face {
    Regular,
    Bold,
}

impl Face {
    pub fn data(self) -> &'static [u8] {
        match self {
            Face::Regular => NOTO_REGULAR,
            Face::Bold => NOTO_BOLD,
        }
    }
    fn postscript_name(self) -> &'static str {
        match self {
            Face::Regular => "NotoSans-Regular",
            Face::Bold => "NotoSans-Bold",
        }
    }
}

/// Font metrics needed for layout, independent of a document.
pub struct Metrics {
    face: Face,
    units_per_em: f32,
    ascender: f32,
    descender: f32,
    glyphs: HashMap<char, (u16, u16)>,
}

impl Metrics {
    pub fn new(face: Face) -> Result<Self> {
        let parsed = ttf_parser::Face::parse(face.data(), 0)
            .map_err(|e| Error::Other(format!("font: {e}")))?;
        Ok(Metrics {
            face,
            units_per_em: parsed.units_per_em() as f32,
            ascender: parsed.ascender() as f32,
            descender: parsed.descender() as f32,
            glyphs: HashMap::new(),
        })
    }

    fn glyph(&mut self, c: char) -> (u16, u16) {
        if let Some(g) = self.glyphs.get(&c) {
            return *g;
        }
        let result = ttf_parser::Face::parse(self.face.data(), 0)
            .ok()
            .and_then(|f| {
                let id = f.glyph_index(c)?;
                Some((id.0, f.glyph_hor_advance(id).unwrap_or(0)))
            })
            .unwrap_or((0, 0));
        self.glyphs.insert(c, result);
        result
    }

    /// True when the font has a glyph for `c` (whitespace always counts).
    pub fn covers(&mut self, c: char) -> bool {
        c.is_whitespace() || self.glyph(c).0 != 0
    }

    /// Width of `text` at `size` points.
    pub fn width(&mut self, text: &str, size: f32) -> f32 {
        let units: u32 = text
            .chars()
            .map(|c| self.glyph(normalize(c)).1 as u32)
            .sum();
        units as f32 * size / self.units_per_em
    }

    pub fn ascent(&self, size: f32) -> f32 {
        self.ascender * size / self.units_per_em
    }

    pub fn descent(&self, size: f32) -> f32 {
        -self.descender * size / self.units_per_em
    }

    /// Breaks `text` into lines no wider than `max_width` (words longer than a line are split).
    pub fn wrap(&mut self, text: &str, size: f32, max_width: f32) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let mut current = String::new();
            for word in paragraph.split(' ') {
                let candidate = if current.is_empty() {
                    word.to_string()
                } else {
                    format!("{current} {word}")
                };
                if self.width(&candidate, size) <= max_width
                    || current.is_empty() && self.width(word, size) <= max_width
                {
                    current = candidate;
                    continue;
                }
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                // Split an overlong word.
                let mut piece = String::new();
                for c in word.chars() {
                    piece.push(c);
                    if self.width(&piece, size) > max_width && piece.chars().count() > 1 {
                        piece.pop();
                        lines.push(std::mem::take(&mut piece));
                        piece.push(c);
                    }
                }
                current = piece;
            }
            lines.push(current);
        }
        lines
    }
}

fn normalize(c: char) -> char {
    match c {
        '\t' | '\u{a0}' => ' ',
        c if c.is_control() => ' ',
        c => c,
    }
}

/// A font being embedded into one document. Call [`EmbeddedFont::finish`] once
/// all text has been encoded.
pub struct EmbeddedFont {
    pub metrics: Metrics,
    id: ObjectId,
    remapper: GlyphRemapper,
    /// new gid -> (old gid, unicode text)
    used: BTreeMap<u16, (u16, String)>,
}

impl EmbeddedFont {
    pub fn new(doc: &mut Document, face: Face) -> Result<Self> {
        Ok(EmbeddedFont {
            metrics: Metrics::new(face)?,
            id: doc.new_object_id(),
            remapper: GlyphRemapper::new(),
            used: BTreeMap::new(),
        })
    }

    pub fn id(&self) -> ObjectId {
        self.id
    }

    /// A font that maps every character of the face (no subsetting), for
    /// interactive form fields where any text may be typed later.
    pub fn full(doc: &mut Document, face: Face) -> Result<Self> {
        let mut font = EmbeddedFont::new(doc, face)?;
        let parsed = ttf_parser::Face::parse(face.data(), 0)
            .map_err(|e| Error::Other(format!("font: {e}")))?;
        let mut pairs: Vec<(char, u16)> = Vec::new();
        if let Some(cmap) = parsed.tables().cmap {
            for sub in cmap.subtables.into_iter().filter(|s| s.is_unicode()) {
                sub.codepoints(|cp| {
                    if let (Some(c), Some(g)) = (char::from_u32(cp), sub.glyph_index(cp)) {
                        pairs.push((c, g.0));
                    }
                });
            }
        }
        pairs.sort_unstable();
        pairs.dedup_by_key(|p| p.0);
        font.remapper = GlyphRemapper::new_from_glyphs_sorted(
            &(0..parsed.number_of_glyphs()).collect::<Vec<u16>>(),
        );
        for (c, g) in pairs {
            let new = font.remapper.remap(g);
            font.used.entry(new).or_insert_with(|| (g, c.to_string()));
        }
        for g in 0..parsed.number_of_glyphs() {
            let new = font.remapper.remap(g);
            font.used.entry(new).or_insert_with(|| (g, String::new()));
        }
        Ok(font)
    }

    pub fn width(&mut self, text: &str, size: f32) -> f32 {
        self.metrics.width(text, size)
    }

    /// Encodes text as 2-byte glyph ids (for `<hex> Tj`).
    pub fn encode(&mut self, text: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len() * 2);
        for c in text.chars() {
            let c = normalize(c);
            let (old, _) = self.metrics.glyph(c);
            let new = self.remapper.remap(old);
            self.used.entry(new).or_insert_with(|| (old, c.to_string()));
            out.extend_from_slice(&new.to_be_bytes());
        }
        out
    }

    /// `<hex> Tj` operator for the text.
    pub fn show(&mut self, text: &str) -> String {
        let bytes = self.encode(text);
        let hex: String = bytes.iter().map(|b| format!("{b:02X}")).collect();
        format!("<{hex}> Tj")
    }

    /// `<hex> Tj` with the face's own glyph ids, for use with a font made by [`EmbeddedFont::full`].
    pub fn show_identity(&mut self, text: &str) -> String {
        let mut hex = String::with_capacity(text.len() * 4);
        for c in text.chars() {
            let (gid, _) = self.metrics.glyph(normalize(c));
            hex.push_str(&format!("{gid:04X}"));
        }
        format!("<{hex}> Tj")
    }

    /// Writes the font objects (subset) into the document.
    pub fn finish(self, doc: &mut Document) -> Result<()> {
        let face = self.metrics.face;
        let data = face.data();
        let parsed =
            ttf_parser::Face::parse(data, 0).map_err(|e| Error::Other(format!("font: {e}")))?;
        let upem = parsed.units_per_em() as f32;
        let scale = 1000.0 / upem;
        let subset = subsetter::subset(data, 0, &self.remapper)
            .map_err(|e| Error::Other(format!("font subset: {e:?}")))?;

        // Subset tag from the glyph set, so different subsets get different names.
        let mut tag_seed: u32 = 2166136261;
        for gid in self.used.keys() {
            tag_seed = (tag_seed ^ *gid as u32).wrapping_mul(16777619);
        }
        let tag: String = (0..6)
            .map(|i| (b'A' + ((tag_seed >> (i * 5)) % 26) as u8) as char)
            .collect();
        let base_font = format!("{tag}+{}", face.postscript_name());

        let mut file_dict = Dictionary::new();
        file_dict.set("Length1", subset.len() as i64);
        let mut file_stream = Stream::new(file_dict, subset);
        let _ = file_stream.compress();
        let file_id = doc.add_object(file_stream);

        let bbox = parsed.global_bounding_box();
        let mut descriptor = Dictionary::new();
        descriptor.set("Type", Object::Name(b"FontDescriptor".to_vec()));
        descriptor.set("FontName", Object::Name(base_font.clone().into_bytes()));
        descriptor.set("Flags", 32);
        descriptor.set(
            "FontBBox",
            Object::Array(vec![
                (bbox.x_min as f32 * scale).into(),
                (bbox.y_min as f32 * scale).into(),
                (bbox.x_max as f32 * scale).into(),
                (bbox.y_max as f32 * scale).into(),
            ]),
        );
        descriptor.set("ItalicAngle", 0);
        descriptor.set("Ascent", (parsed.ascender() as f32 * scale) as i64);
        descriptor.set("Descent", (parsed.descender() as f32 * scale) as i64);
        descriptor.set(
            "CapHeight",
            (parsed.capital_height().unwrap_or(parsed.ascender()) as f32 * scale) as i64,
        );
        descriptor.set("StemV", if face == Face::Bold { 120 } else { 80 });
        descriptor.set("FontFile2", Object::Reference(file_id));
        let descriptor_id = doc.add_object(descriptor);

        // Widths: [gid [w] gid [w] ...]
        let mut widths = Vec::new();
        for (new, (old, _)) in &self.used {
            let advance = parsed
                .glyph_hor_advance(ttf_parser::GlyphId(*old))
                .unwrap_or(0) as f32
                * scale;
            widths.push(Object::Integer(*new as i64));
            widths.push(Object::Array(vec![Object::Real(advance.round() as f64)]));
        }

        let mut cid_font = Dictionary::new();
        cid_font.set("Type", Object::Name(b"Font".to_vec()));
        cid_font.set("Subtype", Object::Name(b"CIDFontType2".to_vec()));
        cid_font.set("BaseFont", Object::Name(base_font.clone().into_bytes()));
        let mut system_info = Dictionary::new();
        system_info.set(
            "Registry",
            Object::String(b"Adobe".to_vec(), StringFormat::Literal),
        );
        system_info.set(
            "Ordering",
            Object::String(b"Identity".to_vec(), StringFormat::Literal),
        );
        system_info.set("Supplement", 0);
        cid_font.set("CIDSystemInfo", Object::Dictionary(system_info));
        cid_font.set("FontDescriptor", Object::Reference(descriptor_id));
        cid_font.set("DW", 1000);
        cid_font.set("W", Object::Array(widths));
        cid_font.set("CIDToGIDMap", Object::Name(b"Identity".to_vec()));
        let cid_id = doc.add_object(cid_font);

        let mut to_unicode =
            Stream::new(Dictionary::new(), to_unicode_cmap(&self.used).into_bytes());
        let _ = to_unicode.compress();
        let to_unicode_id = doc.add_object(to_unicode);

        let mut type0 = Dictionary::new();
        type0.set("Type", Object::Name(b"Font".to_vec()));
        type0.set("Subtype", Object::Name(b"Type0".to_vec()));
        type0.set("BaseFont", Object::Name(base_font.into_bytes()));
        type0.set("Encoding", Object::Name(b"Identity-H".to_vec()));
        type0.set(
            "DescendantFonts",
            Object::Array(vec![Object::Reference(cid_id)]),
        );
        type0.set("ToUnicode", Object::Reference(to_unicode_id));
        doc.objects.insert(self.id, Object::Dictionary(type0));
        Ok(())
    }
}

fn to_unicode_cmap(used: &BTreeMap<u16, (u16, String)>) -> String {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let entries: Vec<_> = used
        .iter()
        .filter(|(new, (_, text))| **new != 0 && !text.is_empty())
        .collect();
    for chunk in entries.chunks(100) {
        out.push_str(&format!("{} beginbfchar\n", chunk.len()));
        for (new, (_, text)) in chunk {
            let hex: String = text.encode_utf16().map(|u| format!("{u:04X}")).collect();
            out.push_str(&format!("<{new:04X}> <{hex}>\n"));
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}

/// Holds the fonts of one document so operations can request faces lazily.
pub struct FontSet {
    fonts: Vec<EmbeddedFont>,
}

impl FontSet {
    pub fn new() -> Self {
        FontSet { fonts: Vec::new() }
    }

    pub fn get(&mut self, doc: &mut Document, face: Face) -> Result<&mut EmbeddedFont> {
        let index = match self.fonts.iter().position(|f| f.metrics.face == face) {
            Some(i) => i,
            None => {
                self.fonts.push(EmbeddedFont::new(doc, face)?);
                self.fonts.len() - 1
            }
        };
        self.fonts
            .get_mut(index)
            .ok_or_else(|| Error::Other("font".into()))
    }

    pub fn finish(self, doc: &mut Document) -> Result<()> {
        for font in self.fonts {
            font.finish(doc)?;
        }
        Ok(())
    }
}

impl Default for FontSet {
    fn default() -> Self {
        Self::new()
    }
}

/// Helper used by layout code: `x y Td` with formatted numbers.
pub fn td(x: f32, y: f32) -> String {
    format!("{} {} Td", fmt(x), fmt(y))
}
