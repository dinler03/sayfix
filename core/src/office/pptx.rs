// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! PowerPoint (.pptx) → PDF. Each slide becomes one page with the slide's
//! own size (aspect ratio kept). Drawn: backgrounds (solid), master/layout
//! decoration, shapes (rectangle, rounded rectangle, ellipse, line; solid fill
//! and outline), pictures (PNG/JPEG/GIF/BMP), text boxes and placeholders
//! (size, bold, colour, alignment, vertical anchor, shrink-to-fit), group
//! shapes and table cell text. Not kept: theme fonts (Noto Sans is used),
//! gradients, effects, rotation, SmartArt, charts, notes, animations, media.

use super::package::{Package, parse};
use crate::draw::{Canvas, Rgb};
use crate::error::{Error, Result};
use crate::fonts::{Face, FontSet};
use crate::job::Job;
use crate::layout::{self, Align, Measure, Para, Span, Style};
use crate::newdoc::NewDoc;
use roxmltree::Node;
use std::collections::HashMap;

const A: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
const P: &str = "http://schemas.openxmlformats.org/presentationml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const EMU: f32 = 12700.0;
const MAX_SLIDES: usize = 250;

fn is(node: &Node, ns: &str, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name && node.tag_name().namespace() == Some(ns)
}

fn kid<'a, 'i>(node: &Node<'a, 'i>, ns: &str, name: &str) -> Option<Node<'a, 'i>> {
    node.children().find(|c| is(c, ns, name))
}

fn path<'a, 'i>(node: &Node<'a, 'i>, steps: &[(&str, &str)]) -> Option<Node<'a, 'i>> {
    let mut current = *node;
    for (ns, name) in steps {
        current = kid(&current, ns, name)?;
    }
    Some(current)
}

fn num(node: &Node, attr: &str) -> Option<f32> {
    node.attribute(attr).and_then(|v| v.parse::<f32>().ok())
}

#[derive(Debug, Clone, Copy)]
struct Xfrm {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

/// Maps child coordinates of a group into slide coordinates.
#[derive(Debug, Clone, Copy)]
struct Map {
    sx: f32,
    sy: f32,
    tx: f32,
    ty: f32,
}

impl Map {
    const ID: Map = Map {
        sx: 1.0,
        sy: 1.0,
        tx: 0.0,
        ty: 0.0,
    };
    fn apply(&self, x: Xfrm) -> Xfrm {
        Xfrm {
            x: x.x * self.sx + self.tx,
            y: x.y * self.sy + self.ty,
            w: x.w * self.sx,
            h: x.h * self.sy,
        }
    }
}

fn xfrm(sp_pr: &Node) -> Option<Xfrm> {
    let xf = kid(sp_pr, A, "xfrm")?;
    let off = kid(&xf, A, "off")?;
    let ext = kid(&xf, A, "ext")?;
    Some(Xfrm {
        x: num(&off, "x")? / EMU,
        y: num(&off, "y")? / EMU,
        w: num(&ext, "cx")? / EMU,
        h: num(&ext, "cy")? / EMU,
    })
}

struct Theme {
    colors: HashMap<String, Rgb>,
}

impl Theme {
    fn color(&self, node: &Node) -> Option<Rgb> {
        for c in node.children().filter(|c| c.is_element()) {
            let base = match c.tag_name().name() {
                "srgbClr" => c.attribute("val").and_then(Rgb::from_hex),
                "schemeClr" => {
                    let key = match c.attribute("val")? {
                        "tx1" => "dk1",
                        "bg1" => "lt1",
                        "tx2" => "dk2",
                        "bg2" => "lt2",
                        other => other,
                    };
                    self.colors.get(key).copied()
                }
                "sysClr" => c.attribute("lastClr").and_then(Rgb::from_hex),
                "prstClr" => match c.attribute("val")? {
                    "black" => Some(Rgb::BLACK),
                    "white" => Some(Rgb::WHITE),
                    "red" => Some(Rgb(1.0, 0.0, 0.0)),
                    "green" => Some(Rgb(0.0, 0.5, 0.0)),
                    "blue" => Some(Rgb(0.0, 0.0, 1.0)),
                    _ => None,
                },
                _ => None,
            };
            if let Some(mut rgb) = base {
                // lumMod / lumOff / shade / tint approximations.
                for m in c.children().filter(|m| m.is_element()) {
                    let v = num(&m, "val").unwrap_or(100000.0) / 100000.0;
                    match m.tag_name().name() {
                        "lumMod" | "shade" => rgb = Rgb(rgb.0 * v, rgb.1 * v, rgb.2 * v),
                        "lumOff" => {
                            rgb = Rgb(
                                (rgb.0 + v).min(1.0),
                                (rgb.1 + v).min(1.0),
                                (rgb.2 + v).min(1.0),
                            )
                        }
                        "tint" => {
                            rgb = Rgb(
                                1.0 - (1.0 - rgb.0) * v,
                                1.0 - (1.0 - rgb.1) * v,
                                1.0 - (1.0 - rgb.2) * v,
                            )
                        }
                        _ => {}
                    }
                }
                return Some(rgb);
            }
        }
        None
    }
}

fn solid_fill(node: &Node, theme: &Theme) -> Option<Option<Rgb>> {
    if kid(node, A, "noFill").is_some() {
        return Some(None);
    }
    kid(node, A, "solidFill").map(|f| theme.color(&f))
}

#[derive(Clone, Copy, PartialEq)]
enum PhKind {
    Title,
    Body,
    Other,
}

/// A placeholder's geometry and text defaults from a layout or master.
#[derive(Clone)]
struct PhInfo {
    xfrm: Option<Xfrm>,
}

fn ph_key(sp: &Node) -> Option<(String, String)> {
    let ph = sp.descendants().find(|n| is(n, P, "ph"))?;
    Some((
        ph.attribute("type").unwrap_or("body").to_string(),
        ph.attribute("idx").unwrap_or("").to_string(),
    ))
}

fn ph_kind(ty: &str) -> PhKind {
    match ty {
        "title" | "ctrTitle" => PhKind::Title,
        "body" | "subTitle" | "obj" => PhKind::Body,
        _ => PhKind::Other,
    }
}

struct Part<'a> {
    xml: &'a roxmltree::Document<'a>,
    rels: HashMap<String, String>,
}

fn placeholders(part: &Part) -> Vec<((String, String), PhInfo)> {
    part.xml
        .descendants()
        .filter(|n| is(n, P, "sp"))
        .filter_map(|sp| {
            let key = ph_key(&sp)?;
            let xf = kid(&sp, P, "spPr").and_then(|s| xfrm(&s));
            Some((key, PhInfo { xfrm: xf }))
        })
        .collect()
}

fn lookup(phs: &[((String, String), PhInfo)], key: &(String, String)) -> Option<PhInfo> {
    phs.iter()
        .find(|(k, _)| k.1 == key.1 && !key.1.is_empty())
        .or_else(|| phs.iter().find(|(k, _)| k.0 == key.0))
        .or_else(|| {
            let kind = ph_kind(&key.0);
            phs.iter()
                .find(|(k, _)| ph_kind(&k.0) == kind && kind != PhKind::Other)
        })
        .map(|(_, info)| info.clone())
}

struct Renderer<'r> {
    pkg: &'r mut Package,
    theme: Theme,
    fonts: FontSet,
    measure: Measure,
    images: HashMap<String, Option<(lopdf::ObjectId, u32, u32)>>,
    skipped: usize,
}

struct SlideCtx<'c> {
    height: f32,
    layout_phs: &'c [((String, String), PhInfo)],
    master_phs: &'c [((String, String), PhInfo)],
    include_placeholders: bool,
}

impl Renderer<'_> {
    fn image(
        &mut self,
        doc: &mut lopdf::Document,
        part_name: &str,
    ) -> Option<(lopdf::ObjectId, u32, u32)> {
        if let Some(cached) = self.images.get(part_name) {
            return *cached;
        }
        let lower = part_name.to_ascii_lowercase();
        let supported = [
            ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".tif", ".tiff", ".webp",
        ]
        .iter()
        .any(|e| lower.ends_with(e));
        let result = if supported {
            self.pkg
                .read(part_name, 64 * 1024 * 1024)
                .ok()
                .and_then(|bytes| crate::images::embed_bytes(doc, &bytes).ok())
                .map(|e| (e.id, e.width, e.height))
        } else {
            None
        };
        if result.is_none() {
            self.skipped += 1;
        }
        self.images.insert(part_name.to_string(), result);
        result
    }

    fn text_body(&mut self, body: &Node, kind: PhKind) -> Vec<Para> {
        let default_size = match kind {
            PhKind::Title => 40.0,
            PhKind::Body => 24.0,
            PhKind::Other => 18.0,
        };
        let default_face = if kind == PhKind::Title {
            Face::Bold
        } else {
            Face::Regular
        };
        // List-style default size (lvl1pPr/defRPr sz).
        let list_size = path(body, &[(A, "lstStyle"), (A, "lvl1pPr"), (A, "defRPr")])
            .and_then(|d| num(&d, "sz"))
            .map(|s| s / 100.0);
        let mut paras = Vec::new();
        for p in body.children().filter(|c| is(c, A, "p")) {
            let ppr = kid(&p, A, "pPr");
            let align = match ppr.and_then(|n| n.attribute("algn")) {
                Some("ctr") => Align::Center,
                Some("r") => Align::Right,
                _ => Align::Left,
            };
            let bullet = ppr
                .and_then(|n| kid(&n, A, "buChar"))
                .and_then(|b| b.attribute("char"))
                .map(|c| c.to_string());
            let end_size = kid(&p, A, "endParaRPr")
                .and_then(|r| num(&r, "sz"))
                .map(|s| s / 100.0);
            let mut spans = Vec::new();
            let mut base = Style::new(default_face, list_size.or(end_size).unwrap_or(default_size));
            for r in p.children().filter(|c| c.is_element()) {
                let (text, rpr) = match r.tag_name().name() {
                    "r" | "fld" => (
                        kid(&r, A, "t")
                            .and_then(|t| t.text())
                            .unwrap_or("")
                            .to_string(),
                        kid(&r, A, "rPr"),
                    ),
                    "br" => ("\n".to_string(), kid(&r, A, "rPr")),
                    _ => continue,
                };
                let size = rpr
                    .and_then(|n| num(&n, "sz"))
                    .map(|s| s / 100.0)
                    .or(list_size)
                    .unwrap_or(default_size)
                    .clamp(4.0, 200.0);
                let bold = match rpr.and_then(|n| n.attribute("b")) {
                    Some("1") | Some("true") => true,
                    Some(_) => false,
                    None => default_face == Face::Bold,
                };
                let color = rpr
                    .and_then(|n| kid(&n, A, "solidFill"))
                    .and_then(|f| self.theme.color(&f))
                    .or_else(|| self.theme.colors.get("dk1").copied())
                    .unwrap_or(Rgb::BLACK);
                let style = Style {
                    face: if bold { Face::Bold } else { Face::Regular },
                    size,
                    color,
                };
                base = style;
                spans.push(Span { text, style });
            }
            if let Some(b) = bullet
                && !spans.is_empty()
            {
                spans.insert(
                    0,
                    Span {
                        text: format!("{b} "),
                        style: base,
                    },
                );
            }
            paras.push(Para {
                spans,
                align,
                indent: 0.0,
                space_before: 0.0,
                space_after: base.size * 0.2,
                line_spacing: 1.15,
                base,
            });
        }
        paras
    }

    fn draw_text(
        &mut self,
        canvas: &mut Canvas,
        doc: &mut lopdf::Document,
        body: &Node,
        frame: Xfrm,
        kind: PhKind,
        height: f32,
    ) -> Result<()> {
        let mut paras = self.text_body(body, kind);
        if paras.iter().all(|p| p.is_empty()) {
            return Ok(());
        }
        let bp = kid(body, A, "bodyPr");
        let ins = |k: &str, d: f32| bp.and_then(|b| num(&b, k)).map(|v| v / EMU).unwrap_or(d);
        let (l, r, t, b) = (
            ins("lIns", 7.2),
            ins("rIns", 7.2),
            ins("tIns", 3.6),
            ins("bIns", 3.6),
        );
        let width = (frame.w - l - r).max(8.0);
        let avail = (frame.h - t - b).max(4.0);
        let wrap = bp.and_then(|b| b.attribute("wrap")) != Some("none");
        let lay = |paras: &[Para], measure: &mut Measure| -> Vec<layout::Line> {
            paras
                .iter()
                .flat_map(|p| layout::layout(p, if wrap { width } else { 100_000.0 }, measure))
                .collect()
        };
        let mut lines = lay(&paras, &mut self.measure);
        // Shrink to fit (like normAutofit) when text overflows the box.
        let mut guard = 0;
        while layout::height(&lines) > avail && guard < 12 {
            for p in &mut paras {
                for s in &mut p.spans {
                    s.style.size = (s.style.size * 0.9).max(5.0);
                }
                p.base.size = (p.base.size * 0.9).max(5.0);
            }
            lines = lay(&paras, &mut self.measure);
            guard += 1;
        }
        let total = layout::height(&lines);
        let top_visual = match bp.and_then(|b| b.attribute("anchor")) {
            Some("ctr") => frame.y + t + (avail - total).max(0.0) / 2.0,
            Some("b") => frame.y + t + (avail - total).max(0.0),
            _ => frame.y + t,
        };
        layout::draw(
            canvas,
            doc,
            &mut self.fonts,
            &lines,
            frame.x + l,
            height - top_visual,
        )?;
        Ok(())
    }

    fn shape(
        &mut self,
        canvas: &mut Canvas,
        doc: &mut lopdf::Document,
        sp: &Node,
        map: Map,
        ctx: &SlideCtx,
        rels: &HashMap<String, String>,
        depth: usize,
    ) -> Result<()> {
        if depth > 32 {
            return Ok(());
        }
        let h = ctx.height;
        match sp.tag_name().name() {
            "sp" | "cxnSp" => {
                let key = ph_key(sp);
                if key.is_some() && !ctx.include_placeholders {
                    return Ok(());
                }
                let kind = key.as_ref().map(|k| ph_kind(&k.0)).unwrap_or(PhKind::Other);
                let sp_pr = kid(sp, P, "spPr");
                let frame = sp_pr.and_then(|s| xfrm(&s)).or_else(|| {
                    let k = key.as_ref()?;
                    lookup(ctx.layout_phs, k)
                        .and_then(|i| i.xfrm)
                        .or_else(|| lookup(ctx.master_phs, k).and_then(|i| i.xfrm))
                });
                let Some(frame) = frame.map(|f| map.apply(f)) else {
                    return Ok(());
                };
                if let Some(spr) = sp_pr {
                    let geom = kid(&spr, A, "prstGeom")
                        .and_then(|g| g.attribute("prst"))
                        .unwrap_or("rect");
                    let fill = solid_fill(&spr, &self.theme).flatten();
                    let line = kid(&spr, A, "ln").and_then(|ln| {
                        let color = solid_fill(&ln, &self.theme)?;
                        let w = num(&ln, "w").map(|v| v / EMU).unwrap_or(0.75);
                        color.map(|c| (c, w))
                    });
                    let line = if sp.tag_name().name() == "cxnSp"
                        || geom.contains("line")
                        || geom.contains("Connector")
                    {
                        let (c, w) = line.unwrap_or((
                            self.theme.colors.get("dk1").copied().unwrap_or(Rgb::BLACK),
                            1.0,
                        ));
                        canvas.line(
                            doc,
                            frame.x,
                            h - frame.y,
                            frame.x + frame.w,
                            h - frame.y - frame.h,
                            c,
                            w,
                            1.0,
                            false,
                        );
                        None
                    } else {
                        line
                    };
                    if fill.is_some() || line.is_some() {
                        let (x, y) = (frame.x, h - frame.y - frame.h);
                        if geom == "ellipse" {
                            canvas.ellipse(doc, x, y, frame.w, frame.h, line, fill, 1.0);
                        } else {
                            canvas.rect(doc, x, y, frame.w, frame.h, line, fill, 1.0);
                        }
                    }
                }
                if let Some(body) = kid(sp, P, "txBody") {
                    self.draw_text(canvas, doc, &body, frame, kind, h)?;
                }
            }
            "pic" => {
                let Some(frame) = kid(sp, P, "spPr")
                    .and_then(|s| xfrm(&s))
                    .map(|f| map.apply(f))
                else {
                    return Ok(());
                };
                let embed = sp
                    .descendants()
                    .find(|n| is(n, A, "blip"))
                    .and_then(|b| b.attribute((R, "embed")));
                if let Some(target) = embed.and_then(|id| rels.get(id))
                    && let Some((id, _, _)) = self.image(doc, target)
                {
                    canvas.image(
                        doc,
                        id,
                        frame.x,
                        h - frame.y - frame.h,
                        frame.w,
                        frame.h,
                        1.0,
                    );
                }
            }
            "grpSp" => {
                let gpr = kid(sp, P, "grpSpPr");
                let inner = gpr.and_then(|g| kid(&g, A, "xfrm")).and_then(|xf| {
                    let off = kid(&xf, A, "off")?;
                    let ext = kid(&xf, A, "ext")?;
                    let choff = kid(&xf, A, "chOff")?;
                    let chext = kid(&xf, A, "chExt")?;
                    let (cw, ch) = (num(&chext, "cx")?.max(1.0), num(&chext, "cy")?.max(1.0));
                    let sx = num(&ext, "cx")? / cw;
                    let sy = num(&ext, "cy")? / ch;
                    let tx = num(&off, "x")? / EMU - num(&choff, "x")? / EMU * sx;
                    let ty = num(&off, "y")? / EMU - num(&choff, "y")? / EMU * sy;
                    Some(Map { sx, sy, tx, ty })
                });
                let inner = inner.unwrap_or(Map::ID);
                let composed = Map {
                    sx: map.sx * inner.sx,
                    sy: map.sy * inner.sy,
                    tx: map.tx + inner.tx * map.sx,
                    ty: map.ty + inner.ty * map.sy,
                };
                for child in sp.children().filter(|c| c.is_element()) {
                    self.shape(canvas, doc, &child, composed, ctx, rels, depth + 1)?;
                }
            }
            "graphicFrame" => {
                let frame = kid(sp, P, "xfrm").and_then(|xf| {
                    let off = kid(&xf, A, "off")?;
                    let ext = kid(&xf, A, "ext")?;
                    Some(Xfrm {
                        x: num(&off, "x")? / EMU,
                        y: num(&off, "y")? / EMU,
                        w: num(&ext, "cx")? / EMU,
                        h: num(&ext, "cy")? / EMU,
                    })
                });
                let Some(frame) = frame.map(|f| map.apply(f)) else {
                    return Ok(());
                };
                if let Some(tbl) = sp.descendants().find(|n| is(n, A, "tbl")) {
                    let cols: Vec<f32> = tbl
                        .descendants()
                        .filter(|n| is(n, A, "gridCol"))
                        .filter_map(|c| num(&c, "w"))
                        .map(|w| w / EMU)
                        .collect();
                    let mut y = frame.y;
                    for tr in tbl.children().filter(|n| is(n, A, "tr")) {
                        let row_h = num(&tr, "h").map(|v| v / EMU).unwrap_or(20.0);
                        let mut x = frame.x;
                        for (i, tc) in tr.children().filter(|n| is(n, A, "tc")).enumerate() {
                            let w = cols
                                .get(i)
                                .copied()
                                .unwrap_or(frame.w / cols.len().max(1) as f32);
                            let cell = Xfrm { x, y, w, h: row_h };
                            canvas.rect(
                                doc,
                                x,
                                h - y - row_h,
                                w,
                                row_h,
                                Some((Rgb(0.6, 0.6, 0.6), 0.5)),
                                None,
                                1.0,
                            );
                            if let Some(body) = kid(&tc, A, "txBody") {
                                self.draw_text(canvas, doc, &body, cell, PhKind::Other, h)?;
                            }
                            x += w;
                        }
                        y += row_h;
                    }
                }
            }
            "AlternateContent" => {
                if let Some(fallback) = sp.children().find(|c| c.tag_name().name() == "Fallback") {
                    for child in fallback.children().filter(|c| c.is_element()) {
                        self.shape(canvas, doc, &child, map, ctx, rels, depth + 1)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn tree(
        &mut self,
        canvas: &mut Canvas,
        doc: &mut lopdf::Document,
        part: &Part,
        ctx: &SlideCtx,
    ) -> Result<()> {
        if let Some(tree) = part.xml.descendants().find(|n| is(n, P, "spTree")) {
            for child in tree.children().filter(|c| c.is_element()) {
                self.shape(canvas, doc, &child, Map::ID, ctx, &part.rels, 0)?;
            }
        }
        Ok(())
    }
}

fn background(xml: &roxmltree::Document, theme: &Theme) -> Option<Rgb> {
    let bg = xml.descendants().find(|n| is(n, P, "bg"))?;
    if let Some(pr) = kid(&bg, P, "bgPr") {
        return solid_fill(&pr, theme).flatten();
    }
    let reference = kid(&bg, P, "bgRef")?;
    theme.color(&reference)
}

/// Converts PPTX bytes to PDF bytes. Returns the PDF and the number of
/// pictures that could not be drawn (unsupported formats such as EMF).
pub fn to_pdf(bytes: Vec<u8>, job: &Job) -> Result<(Vec<u8>, usize)> {
    let mut pkg = Package::open(bytes).map_err(|e| match e {
        Error::Unreadable(_) => {
            Error::Unreadable("this is not a readable PowerPoint (.pptx) file".into())
        }
        other => other,
    })?;
    if !pkg.has("ppt/presentation.xml") {
        return Err(Error::Unreadable(
            "this package does not contain a presentation".into(),
        ));
    }
    let pres_xml = pkg.read_xml("ppt/presentation.xml")?;
    let pres = parse(&pres_xml)?;
    let size = pres
        .descendants()
        .find(|n| is(n, P, "sldSz"))
        .ok_or_else(|| Error::Unreadable("missing slide size".into()))?;
    let width = num(&size, "cx").unwrap_or(9144000.0) / EMU;
    let height = num(&size, "cy").unwrap_or(6858000.0) / EMU;
    if !(36.0..=10000.0).contains(&width) || !(36.0..=10000.0).contains(&height) {
        return Err(Error::Unreadable("invalid slide size".into()));
    }
    let pres_rels = pkg.relationships("ppt/presentation.xml")?;
    let slides: Vec<String> = pres
        .descendants()
        .filter(|n| is(n, P, "sldId"))
        .filter_map(|n| {
            n.attribute((R, "id"))
                .and_then(|id| pres_rels.get(id))
                .cloned()
        })
        .collect();
    if slides.is_empty() {
        return Err(Error::invalid("this presentation has no slides"));
    }
    if slides.len() > MAX_SLIDES {
        return Err(Error::TooLarge(format!("more than {MAX_SLIDES} slides")));
    }
    // Theme colours.
    let mut colors = HashMap::new();
    let mut theme_names: Vec<String> = pkg
        .names()
        .filter(|n| n.starts_with("ppt/theme/theme") && n.ends_with(".xml"))
        .cloned()
        .collect();
    theme_names.sort();
    if let Some(theme_name) = theme_names.first().cloned()
        && let Ok(theme_xml) = pkg.read_xml(&theme_name)
        && let Ok(tdoc) = parse(&theme_xml)
        && let Some(scheme) = tdoc.descendants().find(|n| is(n, A, "clrScheme"))
    {
        let bootstrap = Theme {
            colors: HashMap::new(),
        };
        for c in scheme.children().filter(|c| c.is_element()) {
            if let Some(rgb) = bootstrap.color(&c) {
                colors.insert(c.tag_name().name().to_string(), rgb);
            }
        }
    }
    let theme = Theme { colors };
    let mut nd = NewDoc::new();
    let mut renderer = Renderer {
        pkg: &mut pkg,
        theme,
        fonts: FontSet::new(),
        measure: Measure::new(),
        images: HashMap::new(),
        skipped: 0,
    };
    for (index, slide_name) in slides.iter().enumerate() {
        job.check()?;
        let slide_xml = renderer.pkg.read_xml(slide_name)?;
        let slide_doc = parse(&slide_xml)?;
        let slide_rels = renderer.pkg.relationships(slide_name)?;
        let layout_name = slide_rels
            .values()
            .find(|t| t.contains("slideLayouts/"))
            .cloned();
        let (layout_xml, layout_rels) = match &layout_name {
            Some(n) => (
                renderer.pkg.read_xml(n).ok(),
                renderer.pkg.relationships(n).unwrap_or_default(),
            ),
            None => (None, HashMap::new()),
        };
        let master_name = layout_rels
            .values()
            .find(|t| t.contains("slideMasters/"))
            .cloned();
        let (master_xml, master_rels) = match &master_name {
            Some(n) => (
                renderer.pkg.read_xml(n).ok(),
                renderer.pkg.relationships(n).unwrap_or_default(),
            ),
            None => (None, HashMap::new()),
        };
        let layout_doc = layout_xml.as_deref().and_then(|x| parse(x).ok());
        let master_doc = master_xml.as_deref().and_then(|x| parse(x).ok());
        let layout_part = layout_doc.as_ref().map(|d| Part {
            xml: d,
            rels: layout_rels.clone(),
        });
        let master_part = master_doc.as_ref().map(|d| Part {
            xml: d,
            rels: master_rels.clone(),
        });
        let layout_phs = layout_part.as_ref().map(placeholders).unwrap_or_default();
        let master_phs = master_part.as_ref().map(placeholders).unwrap_or_default();

        let page = nd.add_page(width, height);
        let mut canvas = Canvas::new(&nd.doc, page);
        let bg = background(&slide_doc, &renderer.theme)
            .or_else(|| {
                layout_doc
                    .as_ref()
                    .and_then(|d| background(d, &renderer.theme))
            })
            .or_else(|| {
                master_doc
                    .as_ref()
                    .and_then(|d| background(d, &renderer.theme))
            })
            .unwrap_or(Rgb::WHITE);
        canvas.rect(&nd.doc, 0.0, 0.0, width, height, None, Some(bg), 1.0);
        let deco = SlideCtx {
            height,
            layout_phs: &layout_phs,
            master_phs: &master_phs,
            include_placeholders: false,
        };
        let show_master = slide_doc.root_element().attribute("showMasterSp") != Some("0");
        if show_master {
            if let Some(m) = &master_part
                && layout_doc
                    .as_ref()
                    .is_none_or(|l| l.root_element().attribute("showMasterSp") != Some("0"))
            {
                renderer.tree(&mut canvas, &mut nd.doc, m, &deco)?;
            }
            if let Some(l) = &layout_part {
                renderer.tree(&mut canvas, &mut nd.doc, l, &deco)?;
            }
        }
        let content = SlideCtx {
            height,
            layout_phs: &layout_phs,
            master_phs: &master_phs,
            include_placeholders: true,
        };
        let slide_part = Part {
            xml: &slide_doc,
            rels: slide_rels.clone(),
        };
        renderer.tree(&mut canvas, &mut nd.doc, &slide_part, &content)?;
        canvas.commit(&mut nd.doc)?;
        job.step(index + 1, slides.len(), 0.0, 0.95);
    }
    let skipped = renderer.skipped;
    renderer.fonts.finish(&mut nd.doc)?;
    let mut doc = nd.finish(None)?;
    Ok((crate::pdf::save(&mut doc)?, skipped))
}
