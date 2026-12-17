// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! PDF viewer: continuous scrolling, lazy page rendering, thumbnails, zoom.

use crate::app::App;
use crate::docview::State;
use crate::i18n::{error_text, t};
use crate::theme;
use egui::{Color32, Key, Rect, RichText, Sense, Vec2, pos2, vec2};

const GAP: f32 = 12.0;
/// Selection highlight: the focus blue, translucent so the text stays legible.
const SELECTION: Color32 = Color32::from_rgba_premultiplied(0x16, 0x2D, 0x80, 0x80);

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    let Some(file) = app.viewer.file.clone() else {
        ui.vertical_centered(|ui| {
            ui.add_space(80.0);
            ui.label(
                RichText::new(t("Open a PDF to read it", "Okumak için bir PDF aç")).size(18.0),
            );
            if ui
                .button(format!("📂 {}", t("Open PDF…", "PDF Aç…")))
                .clicked()
            {
                let ctx = ui.ctx().clone();
                app.open_dialog(&ctx);
            }
            ui.label(t(
                "or drop a file into this window",
                "veya dosyayı pencereye sürükle",
            ));
        });
        return;
    };
    let Some(id) = file.doc else { return };
    let (ready, failed, pages) = match app.docs.get(id) {
        Some(v) => (
            v.is_ready(),
            match &v.state {
                State::Failed(e) => Some(error_text(e)),
                _ => None,
            },
            v.pages(),
        ),
        None => return,
    };
    if let Some(e) = failed {
        ui.colored_label(Color32::RED, e);
        return;
    }
    if !ready {
        ui.spinner();
        return;
    }

    // Keyboard navigation.
    let (next, prev, home, end, zin, zout) = ui.input(|i| {
        let cmd = i.modifiers.command;
        (
            i.key_pressed(Key::PageDown) || (i.key_pressed(Key::ArrowRight) && !cmd),
            i.key_pressed(Key::PageUp) || (i.key_pressed(Key::ArrowLeft) && !cmd),
            i.key_pressed(Key::Home),
            i.key_pressed(Key::End),
            cmd && (i.key_pressed(Key::Plus) || i.key_pressed(Key::Equals)),
            cmd && i.key_pressed(Key::Minus),
        )
    });
    let editing_text = ui.ctx().memory(|m| m.focused().is_some());
    if !editing_text {
        if next {
            app.viewer.scroll_to = Some((app.viewer.page + 1).min(pages - 1));
        }
        if prev {
            app.viewer.scroll_to = Some(app.viewer.page.saturating_sub(1));
        }
        if home {
            app.viewer.scroll_to = Some(0);
        }
        if end {
            app.viewer.scroll_to = Some(pages - 1);
        }
    }
    if zin {
        app.viewer.zoom = (app.viewer.zoom * 1.2).min(6.0);
        app.viewer.fit_width = false;
    }
    if zout {
        app.viewer.zoom = (app.viewer.zoom / 1.2).max(0.1);
        app.viewer.fit_width = false;
    }

    // Toolbar (the file name is in the top bar).
    let p = theme::palette(ui);
    let bar = egui::Panel::top("viewer-bar")
        .show_separator_line(false)
        .frame(
            egui::Frame::new()
                .fill(p.surface)
                .inner_margin(egui::Margin {
                    left: 24,
                    right: 24,
                    top: 8,
                    bottom: 10,
                }),
        )
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("⏮")
                    .on_hover_text(t("First page (Home)", "İlk sayfa (Home)"))
                    .clicked()
                {
                    app.viewer.scroll_to = Some(0);
                }
                if ui
                    .button("◀")
                    .on_hover_text(t("Previous page (PgUp)", "Önceki sayfa (PgUp)"))
                    .clicked()
                {
                    app.viewer.scroll_to = Some(app.viewer.page.saturating_sub(1));
                }
                let r = ui.add(
                    egui::TextEdit::singleline(&mut app.viewer.page_input).desired_width(44.0),
                );
                if r.lost_focus()
                    && ui.input(|i| i.key_pressed(Key::Enter))
                    && let Ok(n) = app.viewer.page_input.trim().parse::<usize>()
                {
                    app.viewer.scroll_to = Some(n.clamp(1, pages) - 1);
                }
                ui.label(format!("/ {pages}"));
                if ui
                    .button("▶")
                    .on_hover_text(t("Next page (PgDn)", "Sonraki sayfa (PgDn)"))
                    .clicked()
                {
                    app.viewer.scroll_to = Some((app.viewer.page + 1).min(pages - 1));
                }
                if ui
                    .button("⏭")
                    .on_hover_text(t("Last page (End)", "Son sayfa (End)"))
                    .clicked()
                {
                    app.viewer.scroll_to = Some(pages - 1);
                }
                ui.separator();
                if ui
                    .button("−")
                    .on_hover_text(t("Zoom out (Ctrl -)", "Uzaklaştır (Ctrl -)"))
                    .clicked()
                {
                    app.viewer.zoom = (app.viewer.zoom / 1.2).max(0.1);
                    app.viewer.fit_width = false;
                }
                ui.label(format!("{:.0}%", app.viewer.zoom * 100.0));
                if ui
                    .button("+")
                    .on_hover_text(t("Zoom in (Ctrl +)", "Yakınlaştır (Ctrl +)"))
                    .clicked()
                {
                    app.viewer.zoom = (app.viewer.zoom * 1.2).min(6.0);
                    app.viewer.fit_width = false;
                }
                if theme::toggle(
                    ui,
                    app.viewer.fit_width,
                    t("Fit width", "Genişliğe sığdır"),
                    crate::app::ACCENT,
                )
                .clicked()
                {
                    app.viewer.fit_width = !app.viewer.fit_width;
                }
                ui.separator();
                if theme::toggle(
                    ui,
                    app.viewer.thumbs,
                    t("Thumbnails", "Küçük resimler"),
                    crate::app::ACCENT,
                )
                .clicked()
                {
                    app.viewer.thumbs = !app.viewer.thumbs;
                }
                if ui
                    .button(format!("🖶 {}", t("Print", "Yazdır")))
                    .on_hover_text("Ctrl+P")
                    .clicked()
                {
                    app.print_current();
                }
                ui.menu_button(format!("{} ▾", t("Use in tool", "Araçta kullan")), |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| {
                            for info in crate::tools::TOOLS.iter().filter(|i| {
                                !matches!(
                                    i.tool,
                                    crate::tools::Tool::View
                                        | crate::tools::Tool::MakePdf
                                        | crate::tools::Tool::ImageToPdf
                                        | crate::tools::Tool::WordToPdf
                                        | crate::tools::Tool::ExcelToPdf
                                        | crate::tools::Tool::PptToPdf
                                        | crate::tools::Tool::Invoice
                                        | crate::tools::Tool::Receipt
                                        | crate::tools::Tool::Quote
                                )
                            }) {
                                let name = if crate::i18n::is_tr() {
                                    info.tr
                                } else {
                                    info.en
                                };
                                if theme::tool_row(ui, &mut app.icons, info.id, name, 230.0, 36.0)
                                    .clicked()
                                {
                                    app.clear_inputs();
                                    let mut copy = file.clone();
                                    copy.doc = None;
                                    app.add_input(copy);
                                    app.go(crate::app::Screen::Tool(info.tool));
                                    ui.close();
                                }
                            }
                        });
                });
            })
        });
    theme::bottom_rule(ui, bar.response.rect, p.line);

    // Thumbnails.
    if app.viewer.thumbs {
        egui::Panel::left("thumbs")
            .resizable(true)
            .default_size(168.0)
            .frame(
                egui::Frame::new()
                    .fill(p.surface)
                    .inner_margin(egui::Margin {
                        left: 10,
                        right: 6,
                        top: 14,
                        bottom: 8,
                    }),
            )
            .show(ui, |ui| {
                let Some(view) = app.docs.get(id) else { return };
                let sizes = view.sizes.clone();
                let width = (ui.available_width() - 16.0).max(60.0);
                let heights: Vec<f32> = sizes.iter().map(|(w, h)| width * h / w + 22.0).collect();
                let mut offsets = Vec::with_capacity(heights.len());
                let mut acc = 0.0;
                for h in &heights {
                    offsets.push(acc);
                    acc += h + 6.0;
                }
                let ppp = ui.ctx().pixels_per_point();
                egui::ScrollArea::vertical()
                    .id_salt("thumbs-scroll")
                    .auto_shrink([false, false])
                    .show_viewport(ui, |ui, viewport| {
                        ui.set_min_height(acc);
                        let origin = ui.min_rect().min;
                        let first = offsets.partition_point(|o| *o + 400.0 < viewport.min.y);
                        let mut visible = Vec::new();
                        for i in first..sizes.len() {
                            if offsets[i] > viewport.max.y {
                                break;
                            }
                            visible.push(i);
                            let rect = Rect::from_min_size(
                                pos2(origin.x + 8.0, origin.y + offsets[i]),
                                vec2(width, heights[i] - 22.0),
                            );
                            let response = ui.interact(
                                rect.expand(2.0),
                                ui.scope_id().with(("thumb", i)),
                                Sense::click(),
                            );
                            let selected = i == app.viewer.page;
                            ui.painter().rect_filled(rect, 2.0, Color32::WHITE);
                            if let Some(view) = app.docs.get(id)
                                && let Some(tex) =
                                    view.texture(&app.service, i, (width * ppp) as u32)
                            {
                                ui.painter().image(
                                    tex.id(),
                                    rect,
                                    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            let stroke = if selected {
                                egui::Stroke::new(2.5, crate::app::ACCENT)
                            } else {
                                egui::Stroke::new(1.0, Color32::from_gray(160))
                            };
                            ui.painter()
                                .rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Outside);
                            ui.painter().text(
                                pos2(rect.center().x, rect.max.y + 10.0),
                                egui::Align2::CENTER_CENTER,
                                format!("{}", i + 1),
                                egui::FontId::proportional(12.0),
                                ui.visuals().text_color(),
                            );
                            if response.clicked() {
                                app.viewer.scroll_to = Some(i);
                            }
                        }
                        if let Some(view) = app.docs.get(id) {
                            view.keep_only(&app.service, &visible, true);
                        }
                    });
            });
    }

    // Pages.
    ui.painter()
        .rect_filled(ui.available_rect_before_wrap(), 0.0, p.well);
    let Some(view) = app.docs.get(id) else { return };
    let sizes = view.sizes.clone();
    let avail = ui.available_width() - 24.0;
    let max_w = sizes.iter().map(|s| s.0).fold(1.0, f32::max);
    if app.viewer.fit_width {
        app.viewer.zoom = (avail / max_w).clamp(0.1, 6.0);
    }
    let zoom = app.viewer.zoom;
    let mut offsets = Vec::with_capacity(sizes.len());
    let mut acc = GAP;
    for (_, h) in &sizes {
        offsets.push(acc);
        acc += h * zoom + GAP;
    }
    let content_w = (max_w * zoom + 2.0 * GAP).max(avail);
    // Dragging selects text, so it must not also scroll (touch still scrolls).
    let mut scroll = egui::ScrollArea::both()
        .id_salt("pages")
        .auto_shrink([false, false])
        .scroll_source(egui::containers::scroll_area::ScrollSource {
            scroll_bar: true,
            drag: egui::containers::scroll_area::DragScroll::OnTouch,
            mouse_wheel: true,
        });
    if let Some(target) = app.viewer.scroll_to.take() {
        scroll = scroll.vertical_scroll_offset(offsets.get(target).copied().unwrap_or(0.0) - GAP);
        app.viewer.page = target;
        app.viewer.page_input = (target + 1).to_string();
    }
    let ppp = ui.ctx().pixels_per_point();
    // Ctrl + mouse wheel zoom.
    let wheel_zoom = ui.input(|i| {
        if i.modifiers.command {
            i.zoom_delta()
        } else {
            1.0
        }
    });
    if (wheel_zoom - 1.0).abs() > 0.001 && ui.rect_contains_pointer(ui.max_rect()) {
        app.viewer.zoom = (app.viewer.zoom * wheel_zoom).clamp(0.1, 6.0);
        app.viewer.fit_width = false;
    }
    scroll.show_viewport(ui, |ui, viewport| {
        ui.set_min_size(Vec2::new(content_w, acc));
        let origin = ui.min_rect().min;
        let first = offsets
            .partition_point(|o| *o < viewport.min.y - 2000.0)
            .saturating_sub(1);
        let mut visible = Vec::new();
        let mut placed: Vec<(usize, Rect)> = Vec::new();
        let mut current = None;
        for i in first..sizes.len() {
            let top = offsets[i];
            if top > viewport.max.y + 300.0 {
                break;
            }
            let (w, h) = (sizes[i].0 * zoom, sizes[i].1 * zoom);
            if top + h < viewport.min.y - 300.0 {
                continue;
            }
            visible.push(i);
            if current.is_none() && top + h * 0.5 >= viewport.min.y {
                current = Some(i);
            }
            let x = origin.x + ((content_w - w) / 2.0).max(GAP);
            let rect = Rect::from_min_size(pos2(x, origin.y + top), vec2(w, h));
            ui.painter().rect_filled(
                rect.translate(vec2(2.0, 3.0)),
                0.0,
                Color32::from_black_alpha(40),
            );
            ui.painter().rect_filled(rect, 0.0, Color32::WHITE);
            if let Some(view) = app.docs.get(id) {
                match view.texture(&app.service, i, (w * ppp).round() as u32) {
                    Some(tex) => {
                        ui.painter().image(
                            tex.id(),
                            rect,
                            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    }
                    None => {
                        ui.painter().text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("{}…", i + 1),
                            egui::FontId::proportional(16.0),
                            Color32::GRAY,
                        );
                    }
                }
                if let Some(chars) = view.chars(&app.service, i)
                    && let Some((s, e)) = app
                        .viewer
                        .selection
                        .and_then(|sel| sel.on_page(i, chars.len()))
                {
                    for (x, y, w, h) in crate::textsel::highlight(&chars, s, e) {
                        let r = Rect::from_min_size(
                            rect.min + vec2(x * zoom, y * zoom),
                            vec2(w * zoom, h * zoom),
                        );
                        ui.painter().rect_filled(r, 0.0, SELECTION);
                    }
                }
            }
            placed.push((i, rect));
        }
        select_text(app, ui, id, &placed, zoom);
        if let Some(view) = app.docs.get(id) {
            view.keep_only(&app.service, &visible, false);
        }
        if let Some(c) = current
            && c != app.viewer.page
        {
            app.viewer.page = c;
            app.viewer.page_input = (c + 1).to_string();
        }
    });
}

/// Mouse selection over the pages, like a browser's PDF viewer: drag to
/// select, double-click for a word, triple-click for a line, Shift+click to
/// extend, Ctrl+A for everything and Ctrl+C or the context menu to copy.
fn select_text(app: &mut App, ui: &mut egui::Ui, id: u64, placed: &[(usize, Rect)], zoom: f32) {
    use crate::textsel::{self, Caret, Selection};
    let Some(view) = app.docs.get(id) else { return };
    let area = ui.clip_rect();
    let response = ui.interact(
        area,
        ui.scope_id().with("text-select"),
        Sense::click_and_drag(),
    );
    // The page under a point, or the nearest one above or below it.
    let locate = |pos: egui::Pos2| {
        placed
            .iter()
            .min_by(|a, b| {
                let d = |r: &Rect| (r.top() - pos.y).max(pos.y - r.bottom()).max(0.0);
                d(&a.1).total_cmp(&d(&b.1))
            })
            .map(|(page, rect)| (*page, (pos - rect.min) / zoom))
    };
    let caret = |pos: egui::Pos2| {
        let (page, local) = locate(pos)?;
        let chars = view.loaded_chars(page)?;
        textsel::hit(&chars, local.x, local.y).map(|index| Caret { page, index })
    };
    if let Some(pos) = response.hover_pos()
        && let Some((page, local)) = locate(pos)
        && view
            .loaded_chars(page)
            .is_some_and(|c| textsel::over_text(&c, local.x, local.y))
    {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Text);
    }
    let shift = ui.input(|i| i.modifiers.shift);
    let viewer = &mut app.viewer;
    if response.drag_started()
        && let Some(start) = response.interact_pointer_pos()
    {
        let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(start);
        viewer.selecting = true;
        viewer.selection = caret(origin).map(|c| match viewer.selection {
            Some(sel) if shift => Selection { focus: c, ..sel },
            _ => Selection::at(c),
        });
    }
    if viewer.selecting
        && response.dragged()
        && let Some(pos) = response.interact_pointer_pos()
    {
        if let (Some(sel), Some(c)) = (viewer.selection.as_mut(), caret(pos)) {
            sel.focus = c;
        }
        // Keep scrolling while the pointer is past the top or bottom edge.
        let edge = 24.0;
        let dy = if pos.y < area.top() + edge {
            (area.top() + edge - pos.y).min(60.0)
        } else if pos.y > area.bottom() - edge {
            -(pos.y - area.bottom() + edge).min(60.0)
        } else {
            0.0
        };
        if dy != 0.0 {
            ui.scroll_with_delta(vec2(0.0, dy * 0.5));
            ui.ctx().request_repaint();
        }
    }
    if response.drag_stopped() {
        viewer.selecting = false;
    }
    if let Some(pos) = response.interact_pointer_pos()
        && let Some(c) = caret(pos)
        && let Some((_, local)) = locate(pos)
    {
        let chars = view.loaded_chars(c.page).unwrap_or_default();
        let pick = |(s, e): (usize, usize)| Selection {
            anchor: Caret {
                page: c.page,
                index: s,
            },
            focus: Caret {
                page: c.page,
                index: e,
            },
        };
        // The character under the pointer: the caret is on its left or right.
        let under = if c.index > 0
            && chars
                .get(c.index - 1)
                .is_some_and(|ch| local.x >= ch.x && local.x <= ch.x + ch.w)
        {
            c.index - 1
        } else {
            c.index.min(chars.len().saturating_sub(1))
        };
        if response.triple_clicked() {
            viewer.selection = Some(pick(textsel::line_at(&chars, under)));
        } else if response.double_clicked() {
            viewer.selection = Some(pick(textsel::word_at(&chars, under)));
        } else if response.clicked() {
            viewer.selection = match viewer.selection {
                Some(sel) if shift => Some(Selection { focus: c, ..sel }),
                _ => None,
            };
        }
    } else if response.clicked() && !shift {
        viewer.selection = None;
    }
    let (select_all, copy) = ui.input(|i| {
        (
            i.modifiers.command && i.key_pressed(Key::A),
            i.events.iter().any(|e| matches!(e, egui::Event::Copy)),
        )
    });
    let typing = ui.ctx().memory(|m| m.focused().is_some());
    let pages = view.pages();
    let select_everything = || Selection {
        anchor: Caret { page: 0, index: 0 },
        focus: Caret {
            page: pages.saturating_sub(1),
            index: usize::MAX,
        },
    };
    if select_all && !typing && pages > 0 {
        viewer.selection = Some(select_everything());
    }
    let has_text = viewer.selection.is_some_and(|s| !s.is_empty());
    if copy && !typing && has_text {
        viewer.copy_pending = true;
    }
    response.context_menu(|ui| {
        if ui
            .add_enabled(
                has_text,
                egui::Button::new(t("Copy", "Kopyala")).shortcut_text("Ctrl+C"),
            )
            .clicked()
        {
            viewer.copy_pending = true;
            ui.close();
        }
        if ui
            .add(egui::Button::new(t("Select all", "Tümünü seç")).shortcut_text("Ctrl+A"))
            .clicked()
        {
            viewer.selection = Some(select_everything());
            ui.close();
        }
    });
    if viewer.copy_pending
        && let Some(sel) = viewer.selection
    {
        let (start, end) = sel.range();
        for page in start.page..=end.page.min(pages.saturating_sub(1)) {
            let _ = view.chars(&app.service, page);
        }
        let view = &*view;
        if let Some(text) = textsel::text(&sel, |p| view.loaded_chars(p)) {
            if std::env::var_os("SAYFIX_DRAG").is_some() {
                // Test hook output (see App::raw_input_hook).
                eprintln!("SAYFIX_COPIED {text:?}");
            }
            ui.ctx().copy_text(text);
            viewer.copy_pending = false;
        } else {
            ui.ctx().request_repaint();
        }
    }
}
