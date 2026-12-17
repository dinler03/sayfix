// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 dinler03
//! Application shell: home screen, viewer, settings, history and dialogs.

use crate::docview::Docs;
use crate::i18n::{error_text, format_bytes, is_tr, t};
use crate::render_service::{DocId, RenderService};
use crate::settings::{Settings, ThemeChoice};
use crate::task::Task;
use crate::theme;
use crate::toolpanel::{Options, Output};
use crate::tools::{self, Category, Tool};
use egui::{Align, Color32, Key, Layout, RichText, Vec2};
use sayfix_core::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zeroize::Zeroizing;

pub const ACCENT: Color32 = Color32::from_rgb(0x4D, 0x82, 0xFF);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Viewer,
    Tool(Tool),
    Settings,
    History,
    Licenses,
}

/// A file chosen as tool input. The bytes are shared, never modified.
#[derive(Clone)]
pub struct InputFile {
    pub path: PathBuf,
    pub name: String,
    pub bytes: Arc<Vec<u8>>,
    pub password: Option<Zeroizing<String>>,
    pub pages: usize,
    pub is_pdf: bool,
    pub doc: Option<DocId>,
}

impl InputFile {
    pub fn pw(&self) -> Option<String> {
        self.password.as_ref().map(|p| p.as_str().to_string())
    }
}

pub enum Loaded {
    Ready(InputFile),
    NeedsPassword { path: PathBuf, bytes: Arc<Vec<u8>> },
    Failed { path: PathBuf, error: Error },
}

pub struct PasswordDialog {
    pub path: PathBuf,
    pub bytes: Arc<Vec<u8>>,
    pub text: Zeroizing<String>,
    pub wrong: bool,
    pub for_viewer: bool,
}

pub struct PendingSave {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub tool: String,
}

pub struct ViewerState {
    pub file: Option<InputFile>,
    pub zoom: f32,
    pub page: usize,
    pub thumbs: bool,
    pub scroll_to: Option<usize>,
    pub page_input: String,
    pub fit_width: bool,
    /// Selected text; `selecting` while the mouse button is held.
    pub selection: Option<crate::textsel::Selection>,
    pub selecting: bool,
    /// Copy waits until the text layer of every selected page is loaded.
    pub copy_pending: bool,
}

pub struct App {
    pub autoshot: Option<(PathBuf, u32)>,
    pub settings: Settings,
    pub screen: Screen,
    pub search: String,
    pub focus_search: bool,
    pub service: RenderService,
    pub docs: Docs,
    pub viewer: ViewerState,
    pub inputs: Vec<InputFile>,
    pub opts: Options,
    pub task: Option<Task<Output>>,
    pub load_task: Option<(Task<Vec<Loaded>>, bool)>,
    pub output: Option<Output>,
    pub error: Option<String>,
    pub notice: Option<String>,
    pub password: Option<PasswordDialog>,
    pub pending_passwords: Vec<(PathBuf, Arc<Vec<u8>>, bool)>,
    pub overwrite: Option<PendingSave>,
    pub editor: crate::editor::Editor,
    pub applied_theme: Option<(ThemeChoice, f32)>,
    pub icons: theme::Icons,
    pub home_tab: usize,
    pub licenses: crate::licenses::LicenseView,
    pub about: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, open: Vec<PathBuf>) -> Self {
        let settings = Settings::load();
        crate::i18n::set_turkish(settings.turkish);
        theme::setup_fonts(&cc.egui_ctx);
        let autoshot = std::env::var_os("SAYFIX_SHOT").map(|p| (PathBuf::from(p), 0));
        let mut app = App {
            autoshot,
            settings,
            screen: Screen::Home,
            search: String::new(),
            focus_search: false,
            service: RenderService::new(cc.egui_ctx.clone()),
            docs: Docs::default(),
            viewer: ViewerState {
                file: None,
                zoom: 1.0,
                page: 0,
                thumbs: true,
                scroll_to: None,
                page_input: "1".into(),
                fit_width: true,
                selection: None,
                selecting: false,
                copy_pending: false,
            },
            inputs: Vec::new(),
            opts: Options::default(),
            task: None,
            load_task: None,
            output: None,
            error: None,
            notice: None,
            password: None,
            pending_passwords: Vec::new(),
            overwrite: None,
            editor: crate::editor::Editor::default(),
            applied_theme: None,
            licenses: Default::default(),
            about: false,
            icons: theme::Icons::default(),
            home_tab: 0,
        };
        if let Ok(screen) = std::env::var("SAYFIX_SCREEN") {
            match screen.as_str() {
                "settings" => app.screen = Screen::Settings,
                "about" => app.about = true,
                "history" => app.screen = Screen::History,
                "licenses" => app.screen = Screen::Licenses,
                "notices" => {
                    app.screen = Screen::Licenses;
                    app.licenses.tab = 1;
                }
                "viewer" => app.screen = Screen::Viewer,
                id => {
                    if let Some(info) = tools::by_id(id) {
                        app.screen = Screen::Tool(info.tool);
                    }
                }
            }
        }
        if !open.is_empty() {
            let for_viewer = !matches!(app.screen, Screen::Tool(_));
            app.load_files(&cc.egui_ctx, open, for_viewer);
        }
        app
    }

    // ------------------------------------------------------------------ files

    /// Reads files in the background. `for_viewer` opens the first PDF in the viewer.
    pub fn load_files(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>, for_viewer: bool) {
        if paths.is_empty() {
            return;
        }
        let task = Task::spawn("load", ctx, move |job| {
            let mut out = Vec::new();
            for (i, path) in paths.into_iter().enumerate() {
                job.check()?;
                out.push(load_one(&path));
                job.step(i + 1, out.len().max(1), 0.0, 1.0);
            }
            Ok(out)
        });
        self.load_task = Some((task, for_viewer));
    }

    fn finish_load(&mut self, ctx: &egui::Context, loaded: Vec<Loaded>, for_viewer: bool) {
        let mut errors = Vec::new();
        for item in loaded {
            match item {
                Loaded::Ready(file) => {
                    // "Recent files" open in the viewer, so only PDFs belong there.
                    if file.is_pdf {
                        self.settings.add_recent_file(&file.path);
                    }
                    if for_viewer && file.is_pdf {
                        self.open_in_viewer(file);
                    } else {
                        self.add_input(file);
                    }
                }
                Loaded::NeedsPassword { path, bytes } => {
                    self.pending_passwords.push((path, bytes, for_viewer))
                }
                Loaded::Failed { path, error } => errors.push(format!(
                    "{}: {}",
                    path.file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    error_text(&error)
                )),
            }
        }
        if !errors.is_empty() {
            self.error = Some(errors.join("\n"));
        }
        self.settings.save();
        ctx.request_repaint();
    }

    pub fn add_input(&mut self, mut file: InputFile) {
        if file.is_pdf {
            let pw = file.pw();
            file.doc = Some(self.docs.open(&mut self.service, file.bytes.clone(), pw));
        }
        self.inputs.push(file);
        self.output = None;
        self.on_inputs_changed();
    }

    pub fn remove_input(&mut self, index: usize) {
        if index < self.inputs.len() {
            let file = self.inputs.remove(index);
            if let Some(id) = file.doc {
                self.docs.close(&self.service, id);
            }
            self.output = None;
            self.on_inputs_changed();
        }
    }

    pub fn clear_inputs(&mut self) {
        for file in self.inputs.drain(..) {
            if let Some(id) = file.doc {
                self.docs.close(&self.service, id);
            }
        }
        self.output = None;
        self.opts.reset_selection();
    }

    pub fn open_in_viewer(&mut self, mut file: InputFile) {
        if let Some(old) = self.viewer.file.take().and_then(|f| f.doc) {
            self.docs.close(&self.service, old);
        }
        file.doc = Some(
            self.docs
                .open(&mut self.service, file.bytes.clone(), file.pw()),
        );
        self.viewer.file = Some(file);
        self.viewer.page = 0;
        self.viewer.page_input = "1".into();
        self.viewer.scroll_to = Some(0);
        self.viewer.fit_width = true;
        self.viewer.selection = None;
        self.viewer.selecting = false;
        self.viewer.copy_pending = false;
        self.screen = Screen::Viewer;
        self.settings.add_recent_tool("view");
    }

    pub fn pick_files(&self, multiple: bool, filters: &[(&str, &[&str])]) -> Vec<PathBuf> {
        let mut dialog = rfd::FileDialog::new();
        for (name, exts) in filters {
            dialog = dialog.add_filter(*name, exts);
        }
        if let Some(dir) = &self.settings.last_dir {
            dialog = dialog.set_directory(dir);
        }
        if multiple {
            dialog.pick_files().unwrap_or_default()
        } else {
            dialog.pick_file().into_iter().collect()
        }
    }

    pub fn open_dialog(&mut self, ctx: &egui::Context) {
        let files = self.pick_files(false, &[("PDF", &["pdf"])]);
        self.load_files(ctx, files, true);
    }

    /// Asks where to save and writes atomically. Never overwrites an input;
    /// asks before replacing another existing file.
    pub fn save_bytes(&mut self, suggested: &str, bytes: Vec<u8>, tool: &str) {
        let ext = suggested.rsplit('.').next().unwrap_or("pdf").to_string();
        let mut dialog = rfd::FileDialog::new()
            .set_file_name(suggested)
            .add_filter(ext.to_uppercase(), &[ext.as_str()]);
        let dir = self
            .inputs
            .first()
            .and_then(|f| f.path.parent().map(Path::to_path_buf))
            .or_else(|| self.settings.last_dir.clone());
        if let Some(dir) = dir {
            dialog = dialog.set_directory(dir);
        }
        let Some(path) = dialog.save_file() else {
            return;
        };
        if path.exists() {
            self.overwrite = Some(PendingSave {
                path,
                bytes,
                tool: tool.to_string(),
            });
        } else {
            self.write_output(path, bytes, tool, false);
        }
    }

    pub fn write_output(&mut self, path: PathBuf, bytes: Vec<u8>, tool: &str, overwrite: bool) {
        let mut protected: Vec<PathBuf> = self.inputs.iter().map(|f| f.path.clone()).collect();
        if let Some(f) = &self.viewer.file {
            protected.push(f.path.clone());
        }
        match sayfix_core::output::write_atomic(&path, &bytes, overwrite, &protected) {
            Ok(()) => {
                self.settings.add_history(&path, tool, bytes.len() as u64);
                if let Some(dir) = path.parent() {
                    self.settings.last_dir = Some(dir.to_path_buf());
                }
                self.settings.save();
                self.notice = Some(format!(
                    "{} {} ({})",
                    t("Saved", "Kaydedildi:"),
                    path.display(),
                    format_bytes(bytes.len() as u64)
                ));
            }
            Err(e) => self.error = Some(error_text(&e)),
        }
    }

    pub fn go(&mut self, screen: Screen) {
        if let Screen::Tool(tool) = screen {
            let info = tools::info(tool);
            self.settings.add_recent_tool(info.id);
            self.settings.save();
            if !matches!(self.screen, Screen::Tool(t) if t == tool) {
                self.output = None;
                self.opts.reset_selection();
                self.editor.reset();
            }
            // Carry the viewer's document into the tool.
            if self.inputs.is_empty()
                && tool != Tool::View
                && let Some(file) = self.viewer.file.clone()
            {
                let mut copy = file;
                copy.doc = None;
                self.add_input(copy);
            }
            if tool == Tool::View {
                if let Some(file) = self.inputs.first().cloned().filter(|f| f.is_pdf) {
                    self.open_in_viewer(file);
                    return;
                }
                self.screen = Screen::Viewer;
                return;
            }
        }
        self.screen = screen;
    }

    // ------------------------------------------------------------------ frame

    fn apply_theme(&mut self, ctx: &egui::Context) {
        let key = (self.settings.theme, self.settings.ui_scale);
        if self.applied_theme == Some(key) {
            return;
        }
        self.applied_theme = Some(key);
        ctx.set_theme(match self.settings.theme {
            ThemeChoice::System => egui::ThemePreference::System,
            ThemeChoice::Light => egui::ThemePreference::Light,
            ThemeChoice::Dark => egui::ThemePreference::Dark,
        });
        theme::apply(ctx, self.settings.ui_scale);
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let (open, find, back, print, settings) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                cmd && i.key_pressed(Key::O),
                cmd && i.key_pressed(Key::F) || cmd && i.key_pressed(Key::K),
                i.key_pressed(Key::Escape),
                cmd && i.key_pressed(Key::P),
                cmd && i.key_pressed(Key::Comma),
            )
        });
        if self.password.is_some() || self.overwrite.is_some() || self.about {
            return;
        }
        if open {
            if let Screen::Tool(tool) = self.screen {
                self.add_files_dialog(ctx, tool);
            } else {
                self.open_dialog(ctx);
            }
        }
        if find {
            self.screen = Screen::Home;
            self.focus_search = true;
        }
        if back && self.screen != Screen::Home && !self.editor.wants_escape() {
            self.screen = Screen::Home;
        }
        if print && self.screen == Screen::Viewer {
            self.print_current();
        }
        if settings {
            self.screen = Screen::Settings;
        }
    }

    fn dropped_files(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if dropped.is_empty() {
            return;
        }
        match self.screen {
            Screen::Tool(_) => self.load_files(ctx, dropped, false),
            _ => self.load_files(ctx, dropped, true),
        }
    }

    fn poll_tasks(&mut self, ctx: &egui::Context) {
        if let Some((task, for_viewer)) = &self.load_task
            && let Some(result) = task.poll()
        {
            let for_viewer = *for_viewer;
            self.load_task = None;
            match result {
                Ok(loaded) => self.finish_load(ctx, loaded, for_viewer),
                Err(e) => self.error = Some(error_text(&e)),
            }
        }
        if self.password.is_none()
            && let Some((path, bytes, for_viewer)) = self.pending_passwords.pop()
        {
            self.password = Some(PasswordDialog {
                path,
                bytes,
                text: Zeroizing::new(String::new()),
                wrong: false,
                for_viewer,
            });
        }
        if let Some(task) = &self.task
            && let Some(result) = task.poll()
        {
            self.task = None;
            match result {
                Ok(output) => {
                    // The result card shows the message.
                    if output.files.is_empty() {
                        self.notice = output.message.clone();
                    }
                    self.output = Some(output);
                }
                Err(Error::Cancelled) => {
                    self.notice = Some(
                        t(
                            "Cancelled. Nothing was saved.",
                            "İptal edildi. Hiçbir şey kaydedilmedi.",
                        )
                        .into(),
                    )
                }
                Err(e) => self.error = Some(error_text(&e)),
            }
        }
        if self.task.is_some() || self.load_task.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }

    // ------------------------------------------------------------------ dialogs

    fn dialogs(&mut self, ctx: &egui::Context) {
        crate::licenses::about(self, ctx);
        if let Some(dialog) = &mut self.password {
            let mut submit = false;
            let mut cancel = false;
            egui::Modal::new(egui::Id::unique("password")).show(ctx, |ui| {
                ui.set_width(380.0);
                ui.heading(t("Password required", "Parola gerekli"));
                ui.label(
                    dialog
                        .path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                );
                if dialog.wrong {
                    ui.colored_label(
                        Color32::from_rgb(200, 40, 40),
                        t("The password is not correct.", "Parola yanlış."),
                    );
                }
                let r = ui.add(
                    egui::TextEdit::singleline(&mut *dialog.text)
                        .password(true)
                        .hint_text(t("Password", "Parola"))
                        .desired_width(f32::INFINITY),
                );
                r.request_focus();
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    submit = true;
                }
                ui.horizontal(|ui| {
                    if theme::ink_button(ui, t("Open", "Aç")).clicked() {
                        submit = true;
                    }
                    if ui.button(t("Cancel", "İptal")).clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        cancel = true;
                    }
                });
            });
            if submit {
                let password = dialog.text.clone();
                let bytes = dialog.bytes.clone();
                let path = dialog.path.clone();
                let for_viewer = dialog.for_viewer;
                let check =
                    sayfix_core::render::open(bytes.as_ref().clone(), Some(password.as_str()))
                        .map(|d| sayfix_core::render::page_count(&d));
                match check {
                    Ok(pages) => {
                        self.password = None;
                        let file = InputFile {
                            name: file_name(&path),
                            path: path.clone(),
                            bytes,
                            password: Some(password),
                            pages,
                            is_pdf: true,
                            doc: None,
                        };
                        self.settings.add_recent_file(&path);
                        if for_viewer {
                            self.open_in_viewer(file)
                        } else {
                            self.add_input(file)
                        }
                    }
                    Err(_) => {
                        if let Some(p) = &mut self.password {
                            p.wrong = true;
                            p.text = Zeroizing::new(String::new());
                        }
                    }
                }
            } else if cancel {
                self.password = None;
            }
        }
        if let Some(pending) = &self.overwrite {
            let mut decision = None;
            egui::Modal::new(egui::Id::unique("overwrite")).show(ctx, |ui| {
                ui.set_width(420.0);
                ui.heading(t(
                    "Replace the existing file?",
                    "Mevcut dosya değiştirilsin mi?",
                ));
                ui.label(pending.path.display().to_string());
                ui.horizontal(|ui| {
                    if ui.button(t("Replace", "Değiştir")).clicked() {
                        decision = Some(true);
                    }
                    if ui.button(t("Cancel", "İptal")).clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        decision = Some(false);
                    }
                });
            });
            if let Some(yes) = decision
                && let Some(p) = self.overwrite.take()
                && yes
            {
                self.write_output(p.path, p.bytes, &p.tool, true);
            }
        }
    }

    fn banners(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(ui);
        if let Some(e) = self.error.clone() {
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 28,
                    right: 28,
                    top: 14,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    theme::alert(
                        ui,
                        theme::cat(Category::Convert, p.dark),
                        "!",
                        &e,
                        "",
                        |ui| {
                            if ui.button(t("Dismiss", "Kapat")).clicked() {
                                self.error = None;
                            }
                        },
                    );
                });
        }
        if let Some(n) = self.notice.clone() {
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: 28,
                    right: 28,
                    top: 14,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    theme::alert(
                        ui,
                        theme::cat(Category::Optimize, p.dark),
                        "✓",
                        &n,
                        "",
                        |ui| {
                            if ui.button(t("Dismiss", "Kapat")).clicked() {
                                self.notice = None;
                            }
                        },
                    );
                });
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(ui);
        // The About button is a plain "?" where its text would not fit.
        let narrow = ui.available_width() < 820.0;
        ui.horizontal(|ui| {
            ui.set_min_height(42.0);
            ui.spacing_mut().item_spacing.x = 10.0;
            let logo = ui
                .scope(|ui| {
                    self.icons.show(ui, "app-icon", 32.0);
                    ui.label(theme::h("Sayfix", 22.0));
                })
                .response
                .interact(egui::Sense::click())
                .on_hover_text(t("Home (Esc)", "Ana ekran (Esc)"))
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if logo.clicked() {
                self.screen = Screen::Home;
            }
            if self.screen != Screen::Home {
                if ui
                    .add(
                        egui::Button::new(theme::b(format!("‹  {}", t("Tools", "Araçlar"))))
                            .min_size(Vec2::new(0.0, 36.0)),
                    )
                    .clicked()
                {
                    self.screen = Screen::Home;
                }
                if self.screen == Screen::Viewer
                    && let Some(f) = &self.viewer.file
                {
                    ui.vertical(|ui| {
                        ui.label(theme::b(&f.name));
                        ui.label(
                            RichText::new(format!(
                                "{} · {}",
                                crate::i18n::count(f.pages, "page", "pages", "sayfa"),
                                format_bytes(f.bytes.len() as u64)
                            ))
                            .size(12.5)
                            .color(p.muted),
                        );
                    });
                }
            } else {
                ui.add_space(12.0);
                self.search_pill(ui, p, narrow);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let about = t("About", "Hakkında");
                let clicked = if narrow {
                    theme::icon_button(ui, "?", about).clicked()
                } else {
                    ui.add(egui::Button::new(theme::b(about)).min_size(Vec2::new(0.0, 40.0)))
                        .clicked()
                };
                if clicked {
                    self.about = true;
                }
                let lang = if is_tr() { "TR" } else { "EN" };
                if ui
                    .add(egui::Button::new(theme::b(lang)).min_size(Vec2::new(44.0, 40.0)))
                    .on_hover_text(t("Türkçe'ye geç", "Switch to English"))
                    .clicked()
                {
                    self.settings.turkish = !self.settings.turkish;
                    crate::i18n::set_turkish(self.settings.turkish);
                    self.settings.save();
                }
                if theme::icon_button(ui, "⚙", t("Settings (Ctrl+,)", "Ayarlar (Ctrl+,)")).clicked()
                {
                    self.screen = Screen::Settings;
                }
                if theme::icon_button(
                    ui,
                    if p.dark { "☀" } else { "☾" },
                    t("Light / dark theme", "Açık / koyu tema"),
                )
                .clicked()
                {
                    self.settings.theme = if p.dark {
                        ThemeChoice::Light
                    } else {
                        ThemeChoice::Dark
                    };
                    self.settings.save();
                }
                if theme::icon_button(ui, "🕘", t("Output history", "Çıktı geçmişi")).clicked()
                {
                    self.screen = Screen::History;
                }
            });
        });
    }

    fn search_pill(&mut self, ui: &mut egui::Ui, p: theme::Palette, narrow: bool) {
        let width = (ui.available_width() - if narrow { 290.0 } else { 350.0 }).clamp(180.0, 520.0);
        let id = egui::Id::unique("tool-search");
        let focused = ui.memory(|m| m.has_focus(id));
        let frame = egui::Frame::new()
            .fill(p.well)
            .stroke(egui::Stroke::new(
                2.0,
                if focused { p.strong } else { p.line },
            ))
            .corner_radius(21)
            .inner_margin(egui::Margin::symmetric(14, 0))
            .show(ui, |ui| {
                ui.set_width(width);
                ui.set_height(42.0);
                ui.horizontal_centered(|ui| {
                    ui.label(RichText::new("🔍").color(p.muted));
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut self.search)
                            .id(id)
                            .frame(egui::Frame::NONE)
                            .hint_text(t(
                                "What do you want to do? E.g. merge, sign",
                                "Ne yapmak istiyorsun? Ör. birleştir, imzala",
                            ))
                            .desired_width(width - 100.0),
                    );
                    if self.focus_search {
                        r.request_focus();
                        self.focus_search = false;
                    }
                    if r.lost_focus()
                        && ui.input(|i| i.key_pressed(Key::Enter))
                        && let Some(first) = tools::TOOLS
                            .iter()
                            .find(|i| tools::matches(i, &self.search))
                    {
                        let tool = first.tool;
                        self.go(Screen::Tool(tool));
                    }
                    ui.label(RichText::new("Ctrl K").size(12.0).color(p.muted));
                });
            });
        if focused {
            ui.painter().rect_stroke(
                frame.response.rect.expand(3.0),
                24.0,
                egui::Stroke::new(3.0, p.focus),
                egui::StrokeKind::Outside,
            );
        }
    }

    fn home(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(ui);
        let mut open: Option<Tool> = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin {
                        left: 32,
                        right: 32,
                        top: 22,
                        bottom: 24,
                    })
                    .show(ui, |ui| {
                        let wide = ui.available_width() >= 1180.0;
                        if !self.search.trim().is_empty() {
                            open = self.search_results(ui, p);
                            return;
                        }
                        if wide {
                            self.hero_wide(ui, p)
                        } else {
                            self.hero_narrow(ui, p)
                        }
                        ui.add_space(20.0);
                        open = if wide {
                            self.lanes(ui, p)
                        } else {
                            self.category_tabs(ui, p)
                        };
                        if !wide {
                            ui.add_space(14.0);
                            self.recent_strip(ui, p);
                        }
                    });
            });
        if let Some(tool) = open {
            self.go(Screen::Tool(tool));
        }
    }

    fn recent(&self) -> Vec<PathBuf> {
        self.settings
            .recent_files
            .iter()
            .filter(|p| p.exists())
            .take(3)
            .cloned()
            .collect()
    }

    fn recent_meta(path: &Path) -> String {
        let meta = std::fs::metadata(path).ok();
        let size = meta
            .as_ref()
            .map(|m| format_bytes(m.len()))
            .unwrap_or_default();
        let when = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| {
                let (y, mo, da, ..) = sayfix_core::metadata::civil(d.as_secs() as i64);
                format!("{da:02}.{mo:02}.{y}")
            })
            .unwrap_or_default();
        format!("{size} · {when}")
    }

    fn drop_zone(
        &mut self,
        ui: &mut egui::Ui,
        p: theme::Palette,
        size: Vec2,
        fan: Vec2,
        compact: bool,
    ) {
        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
        ui.painter().rect_filled(rect, 16.0, p.well);
        theme::dashed_rect(ui.painter(), rect.shrink(1.0), 16.0, p.muted, 2.0);
        if compact {
            let fan_rect =
                egui::Rect::from_min_size(rect.min + Vec2::new(4.0, (size.y - fan.y) / 2.0), fan);
            theme::fan(ui.painter(), fan_rect, p.dark);
            let x = fan_rect.max.x + 4.0;
            ui.painter().text(
                egui::pos2(x, rect.center().y - 10.0),
                egui::Align2::LEFT_CENTER,
                t("Drop a PDF", "PDF bırak"),
                egui::FontId::new(15.0, theme::bold()),
                p.text,
            );
            ui.painter().text(
                egui::pos2(x, rect.center().y + 12.0),
                egui::Align2::LEFT_CENTER,
                t("or click to choose", "veya tıklayıp seç"),
                egui::FontId::new(13.5, theme::bold()),
                p.muted,
            );
        } else {
            let fan_rect = egui::Rect::from_center_size(
                egui::pos2(rect.center().x, rect.min.y + 18.0 + fan.y / 2.0),
                fan,
            );
            theme::fan(ui.painter(), fan_rect, p.dark);
            ui.painter().text(
                egui::pos2(rect.center().x, fan_rect.max.y + 14.0),
                egui::Align2::CENTER_CENTER,
                t("Drop PDFs here", "PDF'leri buraya bırak"),
                egui::FontId::new(16.0, theme::bold()),
                p.text,
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(egui::Rect::from_center_size(
                        egui::pos2(rect.center().x, fan_rect.max.y + 46.0),
                        Vec2::new(190.0, 40.0),
                    ))
                    .layout(Layout::left_to_right(Align::Center)),
            );
            child.label(RichText::new(t("or", "veya")).color(p.muted));
            if theme::ink_button(&mut child, t("Choose file", "Dosya seç")).clicked() {
                let ctx = child.ctx().clone();
                self.open_dialog(&ctx);
            }
        }
        if r.clicked() {
            let ctx = ui.ctx().clone();
            self.open_dialog(&ctx);
        }
        r.on_hover_cursor(egui::CursorIcon::PointingHand);
    }

    fn hero_wide(&mut self, ui: &mut egui::Ui, p: theme::Palette) {
        let height = 268.0;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 20.0;
            let left_w = ui.available_width() - 380.0;
            let zone_w = (left_w * 0.4).clamp(250.0, 330.0);
            let text_w = left_w - 48.0 - zone_w - 20.0;
            let size = (text_w / 8.2).clamp(36.0, 58.0);
            theme::block(p, 22).inner_margin(egui::Margin { left: 34, right: 14, top: 26, bottom: 14 }).show(ui, |ui| {
                ui.set_width(left_w - 48.0);
                ui.set_height(height - 40.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(text_w);
                        ui.label(theme::h(t("Your file\nstays on\nyour computer.", "Dosyan\nbilgisayarında\nkalır."), size).line_height(Some(size * 0.97)));
                        ui.add_space(10.0);
                        ui.label(RichText::new(t("39 tools, no internet, no uploads. Drop a PDF and choose what to do.", "39 araç, internet bağlantısı yok, yükleme yok. Bir PDF bırak, ne yapmak istediğini seç.")).size(16.0).color(p.muted));
                    });
                    self.drop_zone(ui, p, Vec2::new(zone_w, height - 40.0), Vec2::new(zone_w - 110.0, 128.0), false);
                });
            });
            theme::block(p, 22).inner_margin(18).show(ui, |ui| ui.vertical(|ui| {
                ui.set_width(324.0);
                ui.set_height(height - 40.0);
                let mut go_history = false;
                theme::split_row(ui, 28.0, |ui| {
                    ui.label(theme::h(t("Recent files", "Son dosyalar"), 20.0));
                }, |ui| {
                    if ui.link(theme::b(t("History", "Geçmiş")).size(13.0)).clicked() {
                        go_history = true;
                    }
                });
                if go_history {
                    self.screen = Screen::History;
                }
                let recent = self.recent();
                if recent.is_empty() {
                    ui.add_space(8.0);
                    ui.label(RichText::new(t("Nothing yet. PDFs you open appear here.", "Henüz dosya yok. Açtığın PDF'ler burada görünür.")).color(p.muted));
                }
                let strips = [Category::Edit, Category::Create, Category::Optimize];
                for (i, path) in recent.into_iter().enumerate() {
                    let r = ui
                        .horizontal(|ui| {
                            ui.set_min_height(52.0);
                            theme::mini_page(ui, 30.0, 38.0, Some(theme::cat(strips[i % 3], p.dark)));
                            ui.vertical(|ui| {
                                ui.label(theme::b(file_name(&path)));
                                ui.label(RichText::new(Self::recent_meta(&path)).size(13.0).color(p.muted));
                            });
                        })
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(path.display().to_string());
                    if r.hovered() {
                        ui.painter().rect_filled(r.rect.expand(2.0), 10.0, p.well.gamma_multiply(0.5));
                    }
                    if r.clicked() {
                        let ctx = ui.ctx().clone();
                        self.load_files(&ctx, vec![path], true);
                    }
                }
            }));
        });
    }

    fn hero_narrow(&mut self, ui: &mut egui::Ui, p: theme::Palette) {
        theme::block(p, 20)
            .inner_margin(egui::Margin {
                left: 26,
                right: 18,
                top: 18,
                bottom: 18,
            })
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 270.0);
                        ui.label(theme::h(
                            t(
                                "Your file stays on your computer.",
                                "Dosyan bilgisayarında kalır.",
                            ),
                            38.0,
                        ));
                        ui.label(
                            RichText::new(t(
                                "39 tools · offline · no uploads",
                                "39 araç · çevrimdışı · yükleme yok",
                            ))
                            .size(15.0)
                            .color(p.muted),
                        );
                    });
                    self.drop_zone(
                        ui,
                        p,
                        Vec2::new(250.0, 112.0),
                        Vec2::new(120.0, 100.0),
                        true,
                    );
                });
            });
    }

    fn lane(
        &mut self,
        ui: &mut egui::Ui,
        p: theme::Palette,
        category: Category,
        cols: usize,
        width: f32,
    ) -> Option<Tool> {
        let items: Vec<&'static tools::Info> = tools::TOOLS
            .iter()
            .filter(|i| i.category == category)
            .collect();
        let mut clicked = None;
        egui::Frame::new()
            .fill(p.surface)
            .stroke(egui::Stroke::new(2.0, p.strong))
            .corner_radius(18)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 0.0;
                    theme::band(ui, theme::cat(category, p.dark), 16, |ui| {
                        ui.set_width(width - 28.0);
                        let count = format!("{} {}", items.len(), t("tools", "araç"));
                        let name = category.name(is_tr());
                        let fits = width >= 200.0;
                        theme::split_row(
                            ui,
                            24.0,
                            |ui| {
                                ui.label(theme::h(name, if fits { 19.0 } else { 17.5 }));
                            },
                            |ui| {
                                ui.label(theme::b(count).size(if fits { 13.0 } else { 12.0 }));
                            },
                        );
                    });
                    let (line, _) =
                        ui.allocate_exact_size(Vec2::new(width, 2.0), egui::Sense::hover());
                    ui.painter().rect_filled(line, 0.0, p.strong);
                    egui::Frame::new().inner_margin(6).show(ui, |ui| {
                        let col_w = (width - 12.0 - 4.0 * (cols as f32 - 1.0)) / cols as f32;
                        let per = items.len().div_ceil(cols);
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(4.0, 0.0);
                            for c in 0..cols {
                                ui.vertical(|ui| {
                                    for info in items.iter().skip(c * per).take(per) {
                                        let name = if is_tr() { info.tr } else { info.en };
                                        let r = theme::tool_row(
                                            ui,
                                            &mut self.icons,
                                            info.id,
                                            name,
                                            col_w,
                                            40.0,
                                        )
                                        .on_hover_text(if is_tr() {
                                            info.desc_tr
                                        } else {
                                            info.desc_en
                                        });
                                        if r.clicked() {
                                            clicked = Some(info.tool);
                                        }
                                    }
                                });
                            }
                        });
                    });
                })
            });
        clicked
    }

    fn trust_card(ui: &mut egui::Ui, p: theme::Palette, width: f32) {
        let (bg, fg) = if p.dark {
            (p.text, theme::INK)
        } else {
            (theme::INK, theme::PAPER)
        };
        egui::Frame::new()
            .fill(bg)
            .corner_radius(18)
            .inner_margin(16)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.set_width(width - 32.0);
                    ui.visuals_mut().override_text_color = Some(fg);
                    ui.label(RichText::new("🛡").size(24.0));
                    ui.label(theme::h(t("Works offline", "Çevrimdışı çalışır"), 17.0));
                    ui.label(
                        RichText::new(t(
                            "No file is uploaded and no data is sent.",
                            "Hiçbir dosya yüklenmez, hiçbir veri gönderilmez.",
                        ))
                        .size(13.0),
                    );
                })
            });
    }

    fn lanes(&mut self, ui: &mut egui::Ui, p: theme::Palette) -> Option<Tool> {
        let mut open = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            let total = ui.available_width();
            let (first, last) = (404.0, 166.0);
            let mid = ((total - first - last - 4.0 * 14.0 - 5.0 * 4.0 - 2.0) / 3.0).max(160.0);
            open = open.or(self.lane(ui, p, Category::Edit, 2, first));
            for c in [Category::Convert, Category::Optimize, Category::Secure] {
                open = open.or(self.lane(ui, p, c, 1, mid));
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 14.0;
                open = open.or(self.lane(ui, p, Category::Create, 1, last));
                Self::trust_card(ui, p, last + 4.0);
            });
        });
        open
    }

    fn category_tabs(&mut self, ui: &mut egui::Ui, p: theme::Palette) -> Option<Tool> {
        ui.horizontal_wrapped(|ui| {
            for (i, c) in Category::ALL.iter().enumerate() {
                let count = tools::TOOLS.iter().filter(|t| t.category == *c).count();
                let on = self.home_tab == i;
                let label = format!("{}  {}", c.name(is_tr()), count);
                let galley = ui.painter().layout_no_wrap(
                    label.clone(),
                    egui::FontId::new(14.5, theme::bold()),
                    theme::INK,
                );
                let (rect, r) = ui.allocate_exact_size(
                    Vec2::new(galley.size().x + 50.0, 40.0),
                    egui::Sense::click(),
                );
                let color = theme::cat(*c, p.dark);
                ui.painter().rect(
                    rect,
                    20.0,
                    if on { color } else { p.surface },
                    egui::Stroke::new(2.0, if p.dark && !on { p.line } else { theme::INK }),
                    egui::StrokeKind::Inside,
                );
                let sq = egui::Rect::from_center_size(
                    egui::pos2(rect.min.x + 20.0, rect.center().y),
                    Vec2::splat(12.0),
                );
                ui.painter().rect(
                    sq,
                    3.0,
                    color,
                    egui::Stroke::new(1.5, theme::INK),
                    egui::StrokeKind::Inside,
                );
                ui.painter().text(
                    egui::pos2(rect.min.x + 34.0, rect.center().y),
                    egui::Align2::LEFT_CENTER,
                    label,
                    egui::FontId::new(14.5, theme::bold()),
                    if on { theme::INK } else { p.text },
                );
                if r.has_focus() {
                    ui.painter().rect_stroke(
                        rect.expand(3.0),
                        23.0,
                        egui::Stroke::new(3.0, p.focus),
                        egui::StrokeKind::Outside,
                    );
                }
                if r.clicked() {
                    self.home_tab = i;
                }
            }
        });
        ui.add_space(10.0);
        let category = Category::ALL[self.home_tab.min(4)];
        let items: Vec<&'static tools::Info> = tools::TOOLS
            .iter()
            .filter(|i| i.category == category)
            .collect();
        let mut open = None;
        theme::block(p, 18).inner_margin(8).show(ui, |ui| {
            let w = ui.available_width();
            let cols = 4usize;
            let col_w = (w - 4.0 * 3.0) / cols as f32;
            for row in items.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for info in row {
                        if theme::tool_row(
                            ui,
                            &mut self.icons,
                            info.id,
                            if is_tr() { info.tr } else { info.en },
                            col_w,
                            42.0,
                        )
                        .clicked()
                        {
                            open = Some(info.tool);
                        }
                    }
                });
            }
        });
        open
    }

    fn recent_strip(&mut self, ui: &mut egui::Ui, p: theme::Palette) {
        let recent = self.recent();
        if recent.is_empty() {
            return;
        }
        ui.horizontal(|ui| {
            ui.label(theme::h(t("Recent files", "Son dosyalar"), 17.0));
            for path in recent {
                let r = egui::Frame::new()
                    .fill(p.surface)
                    .stroke(egui::Stroke::new(2.0, p.line))
                    .corner_radius(12)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            theme::mini_page(ui, 22.0, 28.0, None);
                            ui.vertical(|ui| {
                                ui.label(theme::b(file_name(&path)).size(13.0));
                                ui.label(
                                    RichText::new(Self::recent_meta(&path))
                                        .size(12.0)
                                        .color(p.muted),
                                );
                            });
                        });
                    });
                if r.response.interact(egui::Sense::click()).clicked() {
                    let ctx = ui.ctx().clone();
                    self.load_files(&ctx, vec![path], true);
                }
            }
        });
    }

    fn search_results(&mut self, ui: &mut egui::Ui, p: theme::Palette) -> Option<Tool> {
        let items: Vec<&'static tools::Info> = tools::TOOLS
            .iter()
            .filter(|i| tools::matches(i, &self.search))
            .collect();
        ui.label(theme::h(
            format!("{} {}", items.len(), t("matching tools", "eşleşen araç")),
            24.0,
        ));
        ui.add_space(8.0);
        if items.is_empty() {
            ui.label(
                RichText::new(t(
                    "No tool matches. Try another word, e.g. “password” or “Word”.",
                    "Eşleşen araç yok. Başka bir kelime dene, ör. “parola” veya “Word”.",
                ))
                .size(16.0)
                .color(p.muted),
            );
            return None;
        }
        let mut open = None;
        theme::block(p, 18).inner_margin(8).show(ui, |ui| {
            let w = ui.available_width();
            let col_w = (w - 8.0) / 3.0;
            for row in items.chunks(3) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    for info in row {
                        let label = format!(
                            "{}  ·  {}",
                            if is_tr() { info.tr } else { info.en },
                            info.category.name(is_tr())
                        );
                        if theme::tool_row(ui, &mut self.icons, info.id, &label, col_w, 44.0)
                            .clicked()
                        {
                            open = Some(info.tool);
                        }
                    }
                });
            }
        });
        open
    }

    fn settings_screen(&mut self, ui: &mut egui::Ui) {
        let p = theme::palette(ui);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 48, right: 48, top: 30, bottom: 30 }).show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 40.0;
                    let main_w = (ui.available_width() - 360.0).min(760.0);
                    ui.vertical(|ui| {
                        ui.set_width(main_w);
                        ui.label(theme::h(t("Settings", "Ayarlar"), 40.0));
                        ui.label(RichText::new(t("Changes apply at once and are stored only on this computer.", "Değişiklikler hemen uygulanır ve yalnızca bu bilgisayarda saklanır.")).size(15.0).color(p.muted));
                        ui.add_space(14.0);
                        let row = |ui: &mut egui::Ui, title: &str, hint: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
                            let (line, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), egui::Sense::hover());
                            ui.painter().rect_filled(line, 0.0, p.line);
                            theme::split_row(ui, 64.0, |ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width() - 320.0);
                                    ui.label(theme::b(title).size(16.0));
                                    ui.label(RichText::new(hint).color(p.muted));
                                });
                            }, |ui| add(ui));
                        };
                        ui.label(theme::h(t("Appearance", "Görünüm"), 20.0));
                        let mut theme_sel = match self.settings.theme {
                            ThemeChoice::Light => 0,
                            ThemeChoice::Dark => 1,
                            ThemeChoice::System => 2,
                        };
                        row(ui, t("Theme", "Tema"), t("System follows your operating system.", "Sistem seçilirse işletim sisteminin ayarını izler."), &mut |ui| {
                            if let Some(i) = theme::segmented(ui, &[t("Light", "Açık"), t("Dark", "Koyu"), t("System", "Sistem")], theme_sel) {
                                theme_sel = i;
                            }
                        });
                        self.settings.theme = [ThemeChoice::Light, ThemeChoice::Dark, ThemeChoice::System][theme_sel];
                        let mut lang = if self.settings.turkish { 0 } else { 1 };
                        row(ui, t("Language", "Dil"), t("Interface language. Your documents do not change.", "Arayüz dili. Belgelerin dili değişmez."), &mut |ui| {
                            if let Some(i) = theme::segmented(ui, &["Türkçe", "English"], lang) {
                                lang = i;
                            }
                        });
                        self.settings.turkish = lang == 0;
                        let mut scale = self.settings.ui_scale;
                        row(ui, t("Interface size", "Arayüz boyutu"), t("Makes text and buttons larger.", "Yazıları ve düğmeleri büyütür."), &mut |ui| {
                            ui.allocate_ui_with_layout(Vec2::new(230.0, 32.0), Layout::left_to_right(Align::Center), |ui| ui.add(egui::Slider::new(&mut scale, 0.75..=2.0).step_by(0.05).custom_formatter(|v, _| format!("{:.0}%", v * 100.0))));
                        });
                        self.settings.ui_scale = scale;
                        ui.add_space(18.0);
                        ui.label(theme::h(t("Privacy", "Gizlilik"), 20.0));
                        let mut hist = self.settings.history_enabled;
                        row(ui, t("Output history", "Çıktı geçmişi"), t("Name, size and time of files you save. No copies. Max. 50 entries.", "Kaydettiğin dosyaların adı, boyutu ve zamanı tutulur. Kopya tutulmaz. En fazla 50 kayıt."), &mut |ui| {
                            theme::switch(ui, &mut hist).on_hover_text(t("Output history", "Çıktı geçmişi"));
                        });
                        self.settings.history_enabled = hist;
                        let count = self.settings.history.len();
                        let mut clear = false;
                        row(ui, t("Clear history", "Geçmişi temizle"), &format!("{} {count} {}", t("There are", "Şu an"), t("entries. Saved files are not deleted.", "kayıt var. Kaydettiğin dosyalar silinmez.")), &mut |ui| {
                            if ui.add_enabled(count > 0, egui::Button::new(theme::b(format!("{count} {}", t("entries: clear", "kaydı temizle"))).color(Color32::from_rgb(0x8E, 0x0E, 0x33))).fill(Color32::from_rgb(0xFF, 0xE3, 0xEA)).stroke(egui::Stroke::new(2.0, Color32::from_rgb(0xB4, 0x12, 0x3F))).corner_radius(20).min_size(Vec2::new(0.0, 40.0))).clicked() {
                                clear = true;
                            }
                        });
                        if clear {
                            self.settings.history.clear();
                        }
                        let mut clear_recent = false;
                        row(ui, t("Recent files and tools", "Son dosyalar ve araçlar"), t("Shortcuts on the home screen.", "Ana ekrandaki kısa yollar."), &mut |ui| {
                            if ui.add(egui::Button::new(theme::b(t("Clear list", "Listeyi temizle"))).min_size(Vec2::new(0.0, 40.0))).clicked() {
                                clear_recent = true;
                            }
                        });
                        if clear_recent {
                            self.settings.recent_files.clear();
                            self.settings.recent_tools.clear();
                        }
                        let dir = crate::settings::trusted_certs_dir();
                        let mut add_cert = false;
                        row(ui, t("Trusted certificates", "Güvenilen sertifikalar"), &format!("{} {}", t("Root certificates trusted by Verify Signatures:", "İmza Doğrula'nın güvendiği kök sertifikalar:"), dir.display()), &mut |ui| {
                            if ui.add(egui::Button::new(theme::b(t("Add certificate…", "Sertifika ekle…"))).min_size(Vec2::new(0.0, 40.0))).clicked() {
                                add_cert = true;
                            }
                        });
                        if add_cert && let Some(src) = rfd::FileDialog::new().add_filter("Certificate", &["cer", "der", "pem", "crt"]).pick_file() {
                            let _ = std::fs::create_dir_all(&dir);
                            let target = dir.join(src.file_name().unwrap_or_default());
                            match std::fs::read(&src) {
                                Ok(bytes) if bytes.len() < 1024 * 1024 => match sayfix_core::output::write_atomic(&target, &bytes, false, &[]) {
                                    Ok(()) => self.notice = Some(t("Certificate added.", "Sertifika eklendi.").into()),
                                    Err(e) => self.error = Some(error_text(&e)),
                                },
                                _ => self.error = Some(t("The certificate could not be read.", "Sertifika okunamadı.").into()),
                            }
                        }
                    });
                    ui.vertical(|ui| {
                        ui.set_width(320.0);
                        let (bg, fg) = if p.dark { (p.text, theme::INK) } else { (theme::INK, theme::PAPER) };
                        egui::Frame::new().fill(bg).corner_radius(20).inner_margin(22).show(ui, |ui| {
                            ui.set_width(276.0);
                            ui.visuals_mut().override_text_color = Some(fg);
                            ui.label(RichText::new("🛡").size(28.0));
                            ui.label(theme::h(t("Sayfix never connects to the internet", "Sayfix internete hiç bağlanmaz"), 22.0));
                            ui.label(t("Your files never leave this computer. No telemetry, no account.", "Dosyaların bu bilgisayardan çıkmaz. Telemetri yok, hesap yok."));
                        });
                        ui.add_space(14.0);
                        theme::block(p, 20).stroke(egui::Stroke::new(2.0, p.line)).inner_margin(18).show(ui, |ui| {
                            ui.set_width(280.0);
                            crate::licenses::summary(self, ui);
                        });
                        ui.add_space(14.0);
                        theme::block(p, 20).stroke(egui::Stroke::new(2.0, p.line)).inner_margin(18).show(ui, |ui| {
                            ui.set_width(280.0);
                            ui.label(theme::b(t("Keyboard shortcuts", "Klavye kısayolları")));
                            for (en, tr, k) in [
                                ("Open file", "Dosya aç", "Ctrl O"),
                                ("Search tools", "Araç ara", "Ctrl K"),
                                ("Run the tool", "Aracı çalıştır", "Ctrl Enter"),
                                ("Save result", "Sonucu kaydet", "Ctrl S"),
                                ("Undo / redo", "Geri al / yinele", "Ctrl Z / Y"),
                                ("Print", "Yazdır", "Ctrl P"),
                                ("Zoom", "Yakınlaştır", "Ctrl + / −"),
                                ("Back to tools", "Araçlara dön", "Esc"),
                            ] {
                                ui.horizontal(|ui| {
                                    ui.label(if is_tr() { tr } else { en });
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        egui::Frame::new().stroke(egui::Stroke::new(1.5, p.line)).corner_radius(6).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
                                            ui.label(theme::b(k).size(13.0));
                                        });
                                    });
                                });
                            }
                        });
                    });
                });
            });
        });
        crate::i18n::set_turkish(self.settings.turkish);
        self.settings.save();
    }

    fn history_screen(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(t("Output history", "Çıktı geçmişi"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(t("Clear all", "Tümünü sil")).clicked() {
                    self.settings.history.clear();
                    self.settings.save();
                }
            });
        });
        ui.small(t("Only the file name, size, tool and time are stored on this device. Files are never copied.", "Bu cihazda yalnızca dosya adı, boyut, araç ve zaman saklanır. Dosyalar kopyalanmaz."));
        if !self.settings.history_enabled {
            ui.label(t(
                "History is turned off in Settings.",
                "Geçmiş Ayarlar'da kapalı.",
            ));
        }
        let mut remove = None;
        let mut open = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (i, h) in self.settings.history.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (y, mo, d, hh, mi, _) = sayfix_core::metadata::civil(h.when);
                    ui.monospace(format!("{y:04}-{mo:02}-{d:02} {hh:02}:{mi:02}"));
                    let name = tools::by_id(&h.tool)
                        .map(|i| if is_tr() { i.tr } else { i.en })
                        .unwrap_or(&h.tool);
                    ui.label(name);
                    let exists = h.path.exists();
                    let label = ui.label(RichText::new(h.path.display().to_string()).color(
                        if exists {
                            ui.visuals().text_color()
                        } else {
                            Color32::GRAY
                        },
                    ));
                    label.on_hover_text(format_bytes(h.bytes));
                    if exists
                        && h.path
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
                        && ui.small_button(t("Open", "Aç")).clicked()
                    {
                        open = Some(h.path.clone());
                    }
                    if ui
                        .small_button("🗑")
                        .on_hover_text(t("Remove from history", "Geçmişten kaldır"))
                        .clicked()
                    {
                        remove = Some(i);
                    }
                });
            }
        });
        if let Some(i) = remove {
            self.settings.history.remove(i);
            self.settings.save();
        }
        if let Some(p) = open {
            let ctx = ui.ctx().clone();
            self.load_files(&ctx, vec![p], true);
        }
    }

    pub fn print_current(&mut self) {
        let Some(file) = self.viewer.file.clone() else {
            return;
        };
        match crate::print::print(&file.bytes, file.pw().as_deref(), &file.name) {
            Ok(msg) => self.notice = Some(msg),
            Err(e) => self.error = Some(e),
        }
    }
}

impl App {
    /// Test hook: with SAYFIX_SHOT=<file.png>, saves a screenshot after the
    /// window has settled and exits.
    fn autoshot(&mut self, ctx: &egui::Context) {
        let Some((_, frames)) = &self.autoshot else {
            return;
        };
        let frames_now = *frames;
        // SAYFIX_AUTORUN=run|preview: start the tool once its input is loaded.
        if let (Ok(mode), Screen::Tool(tool)) = (std::env::var("SAYFIX_AUTORUN"), self.screen)
            && frames_now == 20
            && self.task.is_none()
            && self.load_task.is_none()
            && !self.inputs.is_empty()
        {
            if self.opts.watermark.text.is_empty() {
                self.opts.watermark.text = "GİZLİ TASLAK".into();
            }
            self.opts.selection.insert(0);
            if let Some(r) = self.opts.rotations.get_mut(0) {
                *r = 90;
            }
            self.opts.header.header = "Sayfix üst bilgi — {n}/{total}".into();
            if matches!(tool, Tool::Edit | Tool::Sign | Tool::MakeFillable) {
                use sayfix_core::edit::Element;
                let page = 0;
                match tool {
                    Tool::Edit => {
                        self.editor.elements.push((
                            page,
                            Element::Text {
                                x: 72.0,
                                y: 60.0,
                                size: 20.0,
                                color: sayfix_core::draw::Rgb(0.8, 0.1, 0.1),
                                bold: true,
                                text: "Eklenen başlık ğüşıöç".into(),
                            },
                        ));
                        self.editor.elements.push((
                            page,
                            Element::Rect {
                                x: 60.0,
                                y: 50.0,
                                w: 330.0,
                                h: 40.0,
                                stroke: Some(sayfix_core::draw::Rgb(0.1, 0.3, 0.8)),
                                fill: None,
                                width: 2.0,
                                opacity: 1.0,
                            },
                        ));
                        self.editor.elements.push((
                            page,
                            Element::Line {
                                x1: 400.0,
                                y1: 70.0,
                                x2: 500.0,
                                y2: 140.0,
                                color: sayfix_core::draw::Rgb::BLACK,
                                width: 2.0,
                                arrow: true,
                            },
                        ));
                        self.editor.selected = Some(1);
                    }
                    Tool::Sign => {
                        self.editor.elements.push((
                            page,
                            Element::Text {
                                x: 380.0,
                                y: 700.0,
                                size: 22.0,
                                color: sayfix_core::draw::Rgb(0.06, 0.12, 0.38),
                                bold: true,
                                text: "Ayşe Yılmaz".into(),
                            },
                        ));
                    }
                    _ => {
                        for f in sayfix_core::forms::detect(
                            self.inputs[0].bytes.as_ref().clone(),
                            None,
                            &sayfix_core::Job::new(),
                        )
                        .unwrap_or_default()
                        {
                            self.editor.fields.push(sayfix_core::forms::FieldPlacement {
                                name: format!(
                                    "{}{}",
                                    t("field", "alan"),
                                    self.editor.fields.len() + 1
                                ),
                                kind: f.kind,
                                page: f.page,
                                x: f.x,
                                y: f.y,
                                w: f.w,
                                h: f.h,
                                required: false,
                            });
                        }
                    }
                }
                if mode == "run" {
                    let file = self.inputs[0].clone();
                    crate::editor::start_save(self, ctx, tool, file);
                }
            } else if mode == "preview" {
                crate::toolpanel::start_preview(self, ctx, tool);
            } else {
                crate::toolpanel::start(self, ctx, tool);
            }
        }
        // SAYFIX_EDIT_MODE=redact: start the editor in redaction mode.
        // SAYFIX_APPLY_AT=<frame>: apply the editor's changes at that frame.
        // SAYFIX_OUT=<file>: write the first output file there.
        if frames_now == 20 && std::env::var("SAYFIX_EDIT_MODE").as_deref() == Ok("redact") {
            self.editor.mode = crate::editor::Mode::Redact;
        }
        if let (Ok(at), Screen::Tool(tool)) = (std::env::var("SAYFIX_APPLY_AT"), self.screen)
            && at.parse::<u32>().ok() == Some(frames_now)
            && let Some(file) = self.inputs.first().cloned()
        {
            crate::editor::start_save(self, ctx, tool, file);
        }
        if let (Some(out), Ok(path)) = (&self.output, std::env::var("SAYFIX_OUT"))
            && let Some((_, bytes)) = out.files.first()
            && !std::path::Path::new(&path).exists()
        {
            let _ = std::fs::write(&path, bytes);
        }
        let busy = busy_or(self);
        let Some((path, frames)) = &mut self.autoshot else {
            return;
        };
        *frames += 1;
        let wait: u32 = std::env::var("SAYFIX_SHOT_FRAMES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(60);
        if *frames == wait && !busy {
            let path = path.clone();
            let close_ctx = ctx.clone();
            let callback =
                egui::ScreenshotCallback::new(move |image: std::sync::Arc<egui::ColorImage>| {
                    let [w, h] = image.resolution();
                    let bytes: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_array()).collect();
                    if let Some(img) = image::RgbaImage::from_raw(w as u32, h as u32, bytes) {
                        let _ = img.save(&path);
                    }
                    close_ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                });
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(callback));
        } else if *frames < wait || busy {
            if busy && *frames >= wait {
                *frames = wait - 1;
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }
}

impl eframe::App for App {
    /// Test hook: with SAYFIX_SHOT and SAYFIX_DRAG="x1,y1,x2,y2[,clicks]"
    /// (points), drags the mouse from frame 40, then copies (Ctrl+C).
    /// `clicks` = 2 or 3 clicks at x1,y1 instead of dragging.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        let Some((_, frame)) = &self.autoshot else {
            return;
        };
        let Some(v) = std::env::var("SAYFIX_DRAG").ok().map(|s| {
            s.split(',')
                .filter_map(|n| n.trim().parse::<f32>().ok())
                .collect::<Vec<_>>()
        }) else {
            return;
        };
        if v.len() < 4 {
            return;
        }
        let (a, b) = (egui::pos2(v[0], v[1]), egui::pos2(v[2], v[3]));
        let clicks = v.get(4).copied().unwrap_or(0.0) as u32;
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let f = *frame;
        let ev = &mut raw.events;
        match f {
            40 => ev.push(egui::Event::PointerMoved(a)),
            41..=52 if clicks > 0 => {
                let n = f - 41;
                if n < clicks * 2 {
                    ev.push(button(a, n % 2 == 0));
                }
            }
            41 => ev.push(button(a, true)),
            42..=51 => {
                let t = (f - 41) as f32 / 10.0;
                ev.push(egui::Event::PointerMoved(a + (b - a) * t));
            }
            52 => ev.push(button(b, false)),
            56 => ev.push(egui::Event::Copy),
            _ => {}
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.apply_theme(&ctx);
        self.docs.pump(&ctx, &self.service);
        self.poll_tasks(&ctx);
        self.dropped_files(&ctx);
        self.shortcuts(&ctx);
        let pal = theme::palette(ui);
        let top = egui::Panel::top("top")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(pal.surface)
                    .inner_margin(egui::Margin::symmetric(24, 10)),
            )
            .show(ui, |ui| self.top_bar(ui));
        theme::bottom_rule(ui, top.response.rect, pal.line);
        if self.load_task.is_some() {
            egui::Panel::bottom("loading").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t("Reading files…", "Dosyalar okunuyor…"));
                });
            });
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal.ground))
            .show(ui, |ui| {
                self.banners(ui);
                match self.screen {
                    Screen::Home => self.home(ui),
                    Screen::Viewer => crate::viewer::show(self, ui),
                    Screen::Tool(tool) => crate::toolpanel::show(self, ui, tool),
                    Screen::Settings => self.settings_screen(ui),
                    Screen::History => self.history_screen(ui),
                    Screen::Licenses => crate::licenses::show(self, ui),
                }
            });
        self.dialogs(&ctx);
        self.autoshot(&ctx);
        if ctx.input(|i| i.raw.hovered_files.len()) > 0 {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("drop"),
            ));
            let rect = ctx.content_rect();
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(140));
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                t("Drop files to open", "Açmak için bırak"),
                egui::FontId::proportional(28.0),
                Color32::WHITE,
            );
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.settings.save();
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Reads one file (in a worker). PDFs are checked for passwords and pages.
pub fn load_one(path: &Path) -> Loaded {
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) => {
            return Loaded::Failed {
                path: path.to_path_buf(),
                error: Error::io(path, e),
            };
        }
    };
    if meta.len() > 1024 * 1024 * 1024 {
        return Loaded::Failed {
            path: path.to_path_buf(),
            error: Error::TooLarge("1 GB".into()),
        };
    }
    let bytes = match std::fs::read(path) {
        Ok(b) => Arc::new(b),
        Err(e) => {
            return Loaded::Failed {
                path: path.to_path_buf(),
                error: Error::io(path, e),
            };
        }
    };
    let is_pdf = bytes.windows(5).take(1024).any(|w| w == b"%PDF-");
    if !is_pdf {
        return Loaded::Ready(InputFile {
            name: file_name(path),
            path: path.to_path_buf(),
            bytes,
            password: None,
            pages: 0,
            is_pdf: false,
            doc: None,
        });
    }
    match sayfix_core::render::open(bytes.as_ref().clone(), None) {
        Ok(doc) => {
            let pages = sayfix_core::render::page_count(&doc);
            drop(doc);
            if pages == 0 {
                return Loaded::Failed {
                    path: path.to_path_buf(),
                    error: Error::NoPages,
                };
            }
            Loaded::Ready(InputFile {
                name: file_name(path),
                path: path.to_path_buf(),
                bytes,
                password: None,
                pages,
                is_pdf: true,
                doc: None,
            })
        }
        Err(Error::PasswordRequired) => Loaded::NeedsPassword {
            path: path.to_path_buf(),
            bytes,
        },
        Err(error) => Loaded::Failed {
            path: path.to_path_buf(),
            error,
        },
    }
}

fn busy_or(app: &App) -> bool {
    app.load_task.is_some() || app.task.is_some() || app.opts.preview_task.is_some()
}
