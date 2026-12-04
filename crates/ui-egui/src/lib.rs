//! egui panels: folders, content grid, preview, metadata. Draws only; logic lives in the engine.
//!
//! Layer L6. See `AGENTS.md` → "Layers" for what this crate may depend on.
//!
//! [`Navigator`] owns an engine [`Session`] and a thumbnail pool. Each frame,
//! [`Navigator::ui`] reads state back from the session and draws it; every click and key press
//! becomes a `Session::execute(id, params)` call. The only state kept here is view plumbing:
//! the path-field text, the folder tree's expansion and child cache, textures, scroll offsets
//! and the docking arrangement (which is also saved through the engine's `view.panels`).

mod chrome;
mod content;
mod dock;
mod document_view;
mod export_view;
mod folders;
mod inset_view;
mod inspector;
mod keys;
mod menu;
mod model_preview;
mod motion_view;
mod pathbar;
pub mod prefs_file;
mod rename_dialog;
mod setup_view;
mod start_timeline;
mod start_tracks;
mod start_view;
mod storyboard_view;
mod strip_view;
mod template_view;
mod text_view;
pub mod theme;
mod thumbnails;
mod timebar;
mod widgets;
mod workspace;

pub use dock::{Panel, default_layout};
pub use menu::{Menu, MenuAction, MenuEntry, NOT_IN_MENUS};
pub use prefs_file::PrefsStore;
pub use thumbnails::Badge;

use assetcraft_engine::{FileInfo, Location, Session, ThemeMode, ViewMode, WatchStatus};
use assetcraft_thumbs::{ThumbCache, ThumbPool, default_workers};
use craft_ui::docking::Layout;
use egui::{RichText, Ui};
use serde_json::{Value, json};
use std::path::PathBuf;

/// Crate name, used by `assetcraft-cli --version` and the about box.
pub const CRATE: &str = env!("CARGO_PKG_NAME");

/// Seconds a status message stays visible.
const MESSAGE_SECONDS: f64 = 6.0;

/// Shown in place of file facts (format, dimensions) still being probed.
pub const PENDING: &str = "…";

/// The navigator window's contents.
pub struct Navigator {
    session: Session,
    thumbs: thumbnails::Thumbnails,
    state: UiState,
}

/// View plumbing that isn't application state.
#[derive(Default)]
struct UiState {
    path_text: String,
    /// Status-bar message, when it was first shown, and whether it is just information
    /// (drawn plainly) rather than an error (drawn red).
    message: Option<(String, Option<f64>)>,
    message_is_info: bool,
    /// The theme last handed to egui (re-applied when `view.theme` changes it).
    applied_theme: Option<ThemeMode>,
    tree: folders::Tree,
    grid_columns: usize,
    seen_focus: Option<PathBuf>,
    reveal_focus: bool,
    scroll: Option<(Location, f32)>,
    layout: Layout<Panel>,
    hidden: dock::Hidden,
    drawn: Vec<(PathBuf, Badge)>,
    fonts_installed: bool,
    /// The theme packs whose display faces egui has (TP4b-2): refreshed when themes reload.
    pack_fonts: Option<std::sync::Arc<assetcraft_animatic::DesignSet>>,
    show_shortcuts: bool,
    /// Draw the window's own title bar and resize edges (W2b); set by the app when it turned the
    /// OS decorations off.
    custom_chrome: bool,
    chrome_icon: Option<egui::TextureHandle>,
    /// The centred title as last drawn; `None` when the window was too narrow for it.
    chrome_title: Option<String>,
    show_about: bool,
    /// The "FilmCraft isn't installed" info box (D-SF9).
    show_filmcraft_missing: bool,
    exit_requested: bool,
    /// "Save changes?" before the window closes (SF1), while it is up.
    unsaved: Option<document_view::Pending>,
    /// The Export Video window (SF5-5), while it is open.
    export: Option<export_view::ExportDialog>,
    /// Storyboard › Setup… is open (frame-settings.md F4).
    setup_open: bool,
    /// The framed post's headline and caption while they are typed (F5, L2).
    post_draft: Option<[String; 2]>,
    /// The Save as Template window (ST3), while it is open.
    save_template: Option<template_view::SaveTemplateDialog>,
    /// The export stage last seen, to notice when a job ends.
    export_seen: Option<assetcraft_engine::ExportStage>,
    /// Send to FilmCraft is waiting for its titles to render, and goes on when they are done.
    send_after_render: bool,
    /// What the Save picker "returns" in tests (no native dialog there).
    #[cfg(test)]
    test_save_path: Option<PathBuf>,
    menu_rects: Vec<(String, egui::Rect)>,
    /// The menu bar title whose menu was open last frame (drawn on its pad, design 3a).
    menu_open: Option<String>,
    /// Files whose header facts were drawn this frame (queued probes for others are dropped).
    probe_wanted: std::collections::HashSet<PathBuf>,
    /// The Metadata panel's rows as last drawn (for tests and diagnostics).
    metadata_rows: Vec<(String, String)>,
    /// The 3D model shown in the Preview panel, with its orbit camera.
    model: Option<model_preview::ModelPreview>,
    /// Open In ▸ entries and the session generation they were built at.
    open_in_cache: std::cell::RefCell<Option<(u64, Vec<MenuEntry>)>>,
    /// Tools → Batch Rename…, while open.
    rename: Option<rename_dialog::RenameDialog>,
    /// Storyboard view plumbing: playback clock and the Re-cut toast.
    storyboard: strip_view::SbUi,
}

impl Navigator {
    /// A navigator over `session`, with a thumbnail pool sized for this machine that uses the
    /// session's disk cache, if it has one.
    pub fn new(session: Session) -> Self {
        let disk = session.thumb_cache().cloned();
        let pool = ThumbPool::with_disk(session.services(), default_workers(), ThumbCache::default(), disk);
        Self::with_pool(session, pool)
    }

    /// A navigator with a given pool (tests use one worker).
    pub fn with_pool(session: Session, pool: ThumbPool) -> Self {
        let layout = dock::restore(session.panels());
        let mut thumbs = thumbnails::Thumbnails::new(pool);
        thumbs.set_options(session.decode_options());
        Self { session, thumbs, state: UiState { layout, ..UiState::default() } }
    }

    /// A navigator with a single-worker pool and the default cache.
    pub fn with_one_worker(session: Session) -> Self {
        let pool = ThumbPool::new(session.services(), 1, ThumbCache::default());
        Self::with_pool(session, pool)
    }

    /// Draw the window's own title bar, menus inline, and resize edges: for an app that turned
    /// the OS decorations off (W2b). Not drawn on the web, where the browser is the frame.
    pub fn with_custom_chrome(mut self) -> Self {
        self.state.custom_chrome = !cfg!(target_arch = "wasm32");
        self
    }

    /// The engine session (read-only; change it with [`Navigator::run`]).
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Run an engine command. Failures are shown in the status bar, never fatal; a result
    /// carrying a `message` (e.g. "Revealed setup.exe …") is shown as information.
    pub fn run(&mut self, id: &str, params: Value) -> Option<Value> {
        match self.session.execute(id, &params) {
            Ok(value) => {
                if matches!(id, "nav.refresh" | "view.hidden") {
                    self.state.tree.clear_cache();
                }
                if matches!(id, "nav.refresh" | "cache.clear") {
                    self.thumbs.invalidate_all();
                }
                if id == "nav.changed" {
                    self.apply_folder_changes(&value);
                }
                if id == "formats.heic" {
                    self.thumbs.set_options(self.session.decode_options());
                }
                if id == "storyboard.recut" {
                    // Re-cut reports as a toast over the timeline (design 4a), not the status bar.
                    if let Some(text) = value.get("message").and_then(Value::as_str) {
                        self.state.storyboard.toast = Some((text.to_owned(), None));
                    }
                } else if let Some(text) = value.get("message").and_then(Value::as_str) {
                    self.inform(text.to_owned());
                }
                Some(value)
            }
            Err(error) => {
                self.notify(error.to_string());
                None
            }
        }
    }

    /// Show an error in the status bar for a few seconds.
    pub fn notify(&mut self, text: impl Into<String>) {
        self.state.message = Some((text.into(), None));
        self.state.message_is_info = false;
    }

    /// Show information (not an error) in the status bar for a few seconds.
    pub fn inform(&mut self, text: impl Into<String>) {
        self.state.message = Some((text.into(), None));
        self.state.message_is_info = true;
    }

    /// Give the session a folder watcher (live updates for the open folder).
    pub fn set_watcher(&mut self, watcher: Box<dyn assetcraft_watch::Watcher>) {
        self.session.set_watcher(watcher);
    }

    /// After `nav.changed`: forget thumbnails of changed or removed files, and folder-tree
    /// children that may have changed.
    fn apply_folder_changes(&mut self, result: &Value) {
        let paths = ["modified", "removed"]
            .into_iter()
            .filter_map(|k| result.get(k).and_then(Value::as_array))
            .flatten()
            .filter_map(Value::as_str);
        for path in paths {
            let path = std::path::Path::new(path);
            let modified = self.session.items().iter().find(|e| e.path == path).and_then(|e| e.modified);
            self.thumbs.invalidate_path(path, modified);
        }
        let added_or_removed = ["added", "removed"]
            .into_iter()
            .any(|k| result.get(k).and_then(Value::as_array).is_some_and(|a| !a.is_empty()));
        if added_or_removed {
            self.state.tree.clear_cache();
        }
    }

    /// Apply whatever the folder watcher has ready, and schedule a repaint for what's pending.
    fn pump_watcher(&mut self, ctx: &egui::Context) {
        if let Some(params) = self.session.pending_changes() {
            self.run("nav.changed", params);
        }
        if let Some(wait) = self.session.changes_due_in() {
            ctx.request_repaint_after(wait.max(std::time::Duration::from_millis(16)));
        }
    }

    /// Hand the theme to egui when it changes. `System` follows the OS (eframe reports it).
    fn apply_theme(&mut self, ctx: &egui::Context) {
        let want = self.session.view().theme;
        if self.state.applied_theme != Some(want) {
            ctx.set_theme(theme::preference(want));
            self.state.applied_theme = Some(want);
            ctx.request_repaint();
        }
    }

    /// The current status-bar message, if one is showing.
    pub fn message(&self) -> Option<&str> {
        self.state.message.as_ref().map(|(text, _)| text.as_str())
    }

    /// The current panel arrangement.
    pub fn layout(&self) -> &Layout<Panel> {
        &self.state.layout
    }

    /// Distinct thumbnails the last frame asked for (only visible cells ask).
    pub fn thumbs_wanted_last_frame(&self) -> usize {
        self.thumbs.last_wanted()
    }

    /// Thumbnail jobs handed to the pool since start.
    pub fn thumbs_requested_total(&self) -> usize {
        self.thumbs.total_requested()
    }

    /// Every item cell drawn in the last frame and how (thumbnail, badge, folder…).
    pub fn drawn(&self) -> &[(PathBuf, Badge)] {
        &self.state.drawn
    }

    /// The Metadata panel's `(label, value)` rows as last drawn.
    pub fn metadata_rows(&self) -> &[(String, String)] {
        &self.state.metadata_rows
    }

    /// Header facts for a file being drawn: never blocks (see `Session::file_info`).
    pub(crate) fn file_info(&mut self, path: &std::path::Path) -> FileInfo<'_> {
        self.state.probe_wanted.insert(path.to_path_buf());
        self.session.file_info(path)
    }

    /// The menu model as the bar would draw it now.
    pub fn menus(&self) -> Vec<menu::Menu> {
        menu::menus(self)
    }

    /// Run a menu entry as if clicked. Disabled items and submenus do nothing; returns whether
    /// anything ran.
    pub fn activate(&mut self, ctx: &egui::Context, entry: &MenuEntry) -> bool {
        match entry {
            MenuEntry::Item { enabled: true, action, .. } => {
                menu::apply(self, ctx, action.clone());
                true
            }
            _ => false,
        }
    }

    /// `true` once File → Exit was chosen (the window has been asked to close).
    pub fn exit_requested(&self) -> bool {
        self.state.exit_requested
    }

    /// Grid columns in the last frame (Up/Down move by this many).
    pub fn grid_columns(&self) -> usize {
        self.state.grid_columns.max(1)
    }

    /// Give egui each pack theme's display face (TP4b-2) when the loaded themes change, so the
    /// Viewer sets their words as the export does. Takes effect from the next pass.
    fn install_pack_fonts(&mut self, ctx: &egui::Context) {
        let designs = self.session.theme_designs();
        if self.state.pack_fonts.as_ref().is_some_and(|d| std::sync::Arc::ptr_eq(d, &designs)) {
            return;
        }
        let had = self.state.pack_fonts.as_ref().is_some_and(|d| !d.fonts.is_empty());
        if had || !designs.fonts.is_empty() {
            ctx.set_fonts(theme::font_definitions_with(
                designs.fonts.iter().map(|(id, f)| (id.as_str(), &f.bytes[..], f.index)),
            ));
        }
        self.state.pack_fonts = Some(designs);
    }

    /// Draw one frame. Call from `eframe::App::ui`, or from `Context::run_ui` in tests.
    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if !std::mem::replace(&mut self.state.fonts_installed, true) {
            theme::install(&ctx);
        }
        self.install_pack_fonts(&ctx);
        self.apply_theme(&ctx);
        self.pump_watcher(&ctx);
        self.thumbs.begin_frame();
        self.session.poll_file_info();
        self.state.probe_wanted.clear();
        self.state.drawn.clear();
        self.handle_keys(&ctx);
        self.track_focus();

        let storyboard = self.session.mode() == assetcraft_engine::Mode::Storyboard;
        if self.state.custom_chrome {
            egui::Panel::top("assetcraft-chrome")
                .exact_size(chrome::HEIGHT)
                .frame(egui::Frame::NONE)
                .show(ui, |ui| chrome::title_bar(self, ui));
        } else {
            egui::Panel::top("assetcraft-menubar").show(ui, |ui| menu::bar(self, ui));
        }
        // Design 3a phase 2: one workspace row — the mode switch, then the mode's own controls.
        let frame = workspace::frame(ui);
        egui::Panel::top("assetcraft-workspace")
            .exact_size(workspace::HEIGHT)
            .frame(frame)
            .show(ui, |ui| workspace::show(self, ui));
        if storyboard {
            egui::Panel::bottom("assetcraft-status").show(ui, |ui| {
                ui.horizontal(|ui| {
                    storyboard_view::status(self, ui);
                    self.message_label(ui);
                })
            });
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(ui.visuals().panel_fill)).show(ui, |ui| {
                storyboard_view::show(self, ui);
            });
        } else {
            egui::Panel::top("assetcraft-pathbar").show(ui, |ui| pathbar::field_row(self, ui));
            egui::Panel::bottom("assetcraft-status").show(ui, |ui| self.status_bar(ui));
            egui::CentralPanel::default().frame(egui::Frame::NONE.fill(ui.visuals().panel_fill)).show(ui, |ui| {
                dock::show(self, ui);
            });
        }
        if !storyboard && self.session.preview_open() {
            inspector::overlay(self, &ctx);
        }
        menu::windows(self, &ctx);
        rename_dialog::window(self, &ctx);
        document_view::intercept_close(self, &ctx);
        document_view::window(self, &ctx);
        export_view::window(self, &ctx);
        setup_view::window(self, &ctx);
        export_view::tick(self, &ctx);
        template_view::window(self, &ctx);
        if self.state.custom_chrome {
            chrome::resize_edges(&ctx);
        }
        self.thumbs.end_frame(&ctx);
        let wanted = &self.state.probe_wanted;
        self.session.retain_file_info(|p| wanted.contains(p));
        if self.session.file_info_busy() > 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
        self.expire_message(&ctx);
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let focused = ctx.memory(|m| m.focused());
        // Typing in any text field (the path bar, the Start screen's music folder and name, …):
        // the keys are the field's, and it keeps its focus.
        if focused == Some(pathbar::edit_id()) || ctx.text_edit_focused() {
            return;
        }
        // Our shortcuts own the keyboard: a button keeping focus after a click must not also
        // react to Space / Enter.
        if let Some(id) = focused {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::O)) {
            document_view::open(self);
        }
        if self.session.mode() == assetcraft_engine::Mode::Storyboard {
            let (undo, redo, save, space, delete, enter, escape, snapping, split, step) = ctx.input_mut(|i| {
                (
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::Z),
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::Y),
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::S),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Space),
                    // Delete or Backspace, with Shift too (it is held after a Shift+click range).
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                        | i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
                        | i.consume_key(egui::Modifiers::SHIFT, egui::Key::Delete)
                        | i.consume_key(egui::Modifiers::SHIFT, egui::Key::Backspace),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                    i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                    // Cut editing (cut-editing.md C5, C3): S toggles snapping, Ctrl+K splits.
                    i.consume_key(egui::Modifiers::NONE, egui::Key::S),
                    i.consume_key(egui::Modifiers::COMMAND, egui::Key::K),
                    // Z2: ← / → a frame, Shift+← / → a beat. Shift first: a plain match ignores Shift.
                    if i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowLeft) {
                        Some((false, true))
                    } else if i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowRight) {
                        Some((true, true))
                    } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                        Some((false, false))
                    } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                        Some((true, false))
                    } else {
                        None
                    },
                )
            });
            if delete && !self.session.selected_clips().is_empty() {
                self.run("storyboard.delete", json!({}));
            }
            // Return renders the Cut's motion clips ahead of time (Paul, 2026-11-05); Esc stops.
            let starting = self.session.storyboard().is_none() || self.state.storyboard.start.open;
            if enter && !starting {
                motion_view::toggle_render_job(self);
            }
            if escape && export_view::cancel_if_running(self) {
                // Esc stops the export first; the render job keeps its own Esc.
            } else if escape && motion_view::job_progress(self).is_some() {
                motion_view::toggle_render_job(self);
            }
            if snapping && !starting {
                self.run("storyboard.snapping", json!({}));
            }
            if let Some((forward, by_beat)) = step
                && !starting
            {
                strip_view::step_playhead(self, ctx, forward, by_beat);
            }
            // Ctrl+K splits the clip under the playhead (FilmCraft's razor). On a cut or a title
            // card the command says why in the status bar.
            if split && !starting {
                let at = strip_view::playhead(self, ctx).as_secs_f64();
                self.run("storyboard.split", json!({ "at": at }));
            }
            // Space: on the Start screen, the selected track's cut (timeline); else the Cut.
            if space && starting {
                start_view::toggle_play(self);
            } else if space {
                let at = strip_view::playhead(self, ctx);
                strip_view::toggle_play(self, at);
            }
            if undo && self.session.can_undo_storyboard() {
                self.run("storyboard.undo", json!({}));
            }
            if redo && self.session.can_redo_storyboard() {
                self.run("storyboard.redo", json!({}));
            }
            if save {
                document_view::save(self);
            }
            return;
        }
        let events = ctx.input(|i| i.events.clone());
        let cx = keys::KeyContext {
            step: if self.session.view().mode == ViewMode::Grid { self.grid_columns() } else { 1 },
            preview_open: self.session.preview_open(),
            show_hidden: self.session.view().show_hidden,
        };
        for (id, params) in keys::commands(&events, cx) {
            // Enter / Space with nothing focused are no-ops, not errors worth a message.
            let quiet =
                matches!(id, "file.open" | "file.run" | "view.preview") && self.session.selection().focus().is_none();
            if quiet {
                continue;
            }
            self.run(id, params);
        }
    }

    /// When the focus moves (keys, back/up landing on a folder…), scroll it into view.
    fn track_focus(&mut self) {
        let focus = self.session.selection().focus().map(|p| p.to_path_buf());
        if focus != self.state.seen_focus {
            self.state.reveal_focus = focus.is_some();
            self.state.seen_focus = focus;
        }
    }

    fn status_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let items = self.session.items().len();
            ui.label(format!("{items} item{}", if items == 1 { "" } else { "s" }));
            let selected = self.session.selection().len();
            if selected > 0 {
                ui.separator();
                ui.label(format!("{selected} selected"));
            }
            if self.session.truncated() {
                ui.separator();
                ui.colored_label(
                    theme::warn_color(ui.visuals()),
                    format!("Truncated: showing the first {} entries", assetcraft_engine::MAX_ITEMS),
                );
            }
            export_view::status(self, ui);
            let skipped = self.session.skipped();
            if skipped > 0 {
                ui.separator();
                ui.colored_label(theme::warn_color(ui.visuals()), format!("{skipped} entries could not be read"));
            }
            let busy = self.thumbs.busy();
            if busy > 0 {
                ui.separator();
                ui.weak(format!("{busy} thumbnails loading"));
            }
            if let WatchStatus::Unavailable(reason) = self.session.watch_status() {
                ui.separator();
                ui.weak("Live updates off").on_hover_text(format!("{reason}\nPress F5 to refresh."));
            }
            self.message_label(ui);
        });
    }

    /// The status-bar message (info or error), if one is showing.
    fn message_label(&self, ui: &mut Ui) {
        if let Some((text, _)) = &self.state.message {
            ui.separator();
            if self.state.message_is_info {
                ui.label(RichText::new(text).color(ui.visuals().strong_text_color()));
            } else {
                ui.label(RichText::new(text).color(theme::error_color(ui.visuals())));
            }
        }
    }

    fn expire_message(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if let Some((_, shown)) = &mut self.state.message {
            let since = *shown.get_or_insert(now);
            if now - since > MESSAGE_SECONDS {
                self.state.message = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(MESSAGE_SECONDS));
            }
        }
    }

    /// Test helper: wait for thumbnail results.
    #[cfg(test)]
    fn wait_thumbs(&mut self, timeout: std::time::Duration) -> usize {
        self.thumbs.wait(timeout)
    }
}

impl Navigator {
    /// Open a folder (e.g. from the command line). Errors go to the status bar.
    pub fn open_folder(&mut self, path: &std::path::Path) -> bool {
        self.run("nav.open", json!({ "path": path.to_string_lossy() })).is_some()
    }
}

#[cfg(test)]
mod screenshot;
#[cfg(test)]
mod stage1_tests;
#[cfg(test)]
mod storyboard_tests;
#[cfg(test)]
mod tests;
