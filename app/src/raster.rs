// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! SVG rasterizing, shared by the app and build.rs.

/// Rasterizes an SVG to straight-alpha RGBA.
pub fn rasterize(svg: &[u8], px: u32) -> Option<Vec<u8>> {
    let tree = resvg::usvg::Tree::from_data(
        svg,
        &resvg::usvg::Options::default(),
        &resvg::usvg::Resolvers::default(),
    )
    .ok()?;
    let size = tree.size();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(px, px)?;
    let t = resvg::tiny_skia::Transform::from_scale(
        px as f32 / size.width(),
        px as f32 / size.height(),
    );
    resvg::render(&tree, t, &mut pixmap.as_mut());
    let mut data = pixmap.take();
    for p in data.as_chunks_mut::<4>().0 {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(data)
}
