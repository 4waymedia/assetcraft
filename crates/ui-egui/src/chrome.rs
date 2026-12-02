//! The window's own title bar and resize edges (W2b; Paul, 2026-11-05: in-app like Trellis).
//! Design 3a "Menus first" (`docs/design/top-bar-3a.md`, phase 1, 2026-12-02): a 32 px row —
//! the icon, then the menus straight after it with hover pads, the window's title centred and
//! dimmed ("<story or folder> — AssetCraft", `● Edited` beside it while unsaved), ⎯ ▢ ✕ at the
//! right. Everything the OS frame did is done
//! through `egui::ViewportCommand`: drag to move, double-click to maximize, the three buttons,
//! and eight edge zones that start a resize. On macOS the native traffic lights stay (the app
//! hides only the title), so the bar leaves room for them and draws no buttons. On the web the
//! browser is the frame and nothing here is drawn.
//!
//! Only drawn when the app asked for it ([`crate::Navigator::with_custom_chrome`]), so headless
//! and native-framed builds are unchanged.

use crate::{Navigator, menu, theme};
use egui::{Color32, CursorIcon, Rect, ResizeDirection, Sense, Stroke, Ui, ViewportCommand, pos2, vec2};

/// The bar's height (design 3a's 32 px).
pub(crate) const HEIGHT: f32 = 32.0;
/// The gap the centred title keeps from the menus and the window controls; less room hides it.
const TITLE_CLEAR: f32 = 16.0;
/// Width of each window control.
const CONTROL_W: f32 = 46.0;
/// The invisible resize zone along each edge, in points.
const EDGE: f32 = 6.0;
/// Room for macOS's traffic lights.
#[cfg(target_os = "macos")]
const LEADING: f32 = 72.0;
#[cfg(not(target_os = "macos"))]
const LEADING: f32 = 8.0;
/// The app icon, 32 px, drawn at 16.
const ICON_PNG: &[u8] = include_bytes!("../../../assets/app-icon/hicolor/32x32/apps/ai.storyteller.assetcraft.png");

/// What the window is showing: the storyboard's name in Storyboard mode, the open folder in
/// Organizer.
fn context(nav: &Navigator) -> String {
    if nav.session.mode() == assetcraft_engine::Mode::Storyboard {
        nav.session.storyboard().map(|b| b.name.clone()).unwrap_or_default()
    } else {
        nav.session.location().label()
    }
}

/// The centred title, "<story or folder> — AssetCraft" (just "AssetCraft" with neither), and
/// whether to mark it `● Edited` (the storyboard has unsaved changes, SF1).
fn caption(nav: &Navigator) -> (String, bool) {
    let what = context(nav);
    let title = if what.trim().is_empty() { "AssetCraft".to_owned() } else { format!("{what} — AssetCraft") };
    let edited = nav.session.mode() == assetcraft_engine::Mode::Storyboard && nav.session.storyboard_dirty();
    (title, edited)
}

/// Whether the window is maximized, as the OS last told us.
fn maximized(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.viewport().maximized.unwrap_or(false))
}

/// Draw the title bar (call inside a top panel of [`HEIGHT`]).
pub(crate) fn title_bar(nav: &mut Navigator, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let bar = ui.max_rect();
    let c = theme::chrome(ui.visuals());
    ui.painter().rect_filled(bar, 0, c.window);
    ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0, c.border));

    // The bar itself moves the window (a drag) and maximizes it (a double-click). Widgets drawn
    // after this take the pointer first, so menus and buttons still work, and the empty space
    // between the menus and the controls (the centred title included) stays draggable.
    let grab = ui.interact(bar, ui.id().with("chrome-grab"), Sense::click_and_drag());
    if grab.double_clicked() {
        ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized(&ctx)));
    } else if grab.drag_started() {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let (mut menus_end, mut controls_start) = (bar.left(), bar.right());
    ui.horizontal(|ui| {
        ui.set_height(HEIGHT);
        // The gaps are the design's own: 8 after the icon, menu pads edge to edge.
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(LEADING);
        if let Some(icon) = app_icon(nav, &ctx) {
            let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
            ui.painter().image(icon, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            ui.add_space(8.0);
        }
        // Menus first: File is the first word after the icon, each title on a pad when hovered
        // or open.
        // The menu bar styles its own titles (egui's `menu_style`), so the pads go in there.
        let pads = egui::style::StyleModifier::new(move |style: &mut egui::Style| {
            egui::containers::menu::menu_style(style);
            style.spacing.button_padding = vec2(9.0, 4.0);
            let w = &mut style.visuals.widgets;
            w.inactive.fg_stroke.color = c.text;
            w.hovered.weak_bg_fill = c.border;
            w.open.weak_bg_fill = c.border;
            w.active.weak_bg_fill = c.border;
        });
        menu::bar_styled(nav, ui, egui::MenuBar::new().style(pads), Some((c.border, c.text)));
        // Where the menu titles end (the menu bar itself claims the whole row); an open menu's
        // items hang below the bar and don't count.
        menus_end = nav
            .state
            .menu_rects
            .iter()
            .filter(|(_, r)| r.bottom() <= bar.bottom() + 1.0)
            .map(|(_, r)| r.right())
            .fold(bar.left(), f32::max);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            controls(ui, &ctx, c.text);
            controls_start = ui.min_rect().left();
        });
    });

    // The title, centred on the window; hidden when it can't clear the menus and the controls.
    let (title, edited) = caption(nav);
    let font = egui::FontId::proportional(12.0);
    let painter = ui.painter();
    let title_w = painter.layout_no_wrap(title.clone(), font.clone(), c.title).size().x;
    let mark = "● Edited";
    let mark_font = egui::FontId::proportional(10.0);
    let mark_w =
        if edited { 8.0 + painter.layout_no_wrap(mark.to_owned(), mark_font.clone(), c.edited).size().x } else { 0.0 };
    let center = bar.center();
    let (left, right) = (center.x - title_w / 2.0, center.x + title_w / 2.0 + mark_w);
    let fits = left >= menus_end + TITLE_CLEAR && right <= controls_start - TITLE_CLEAR;
    nav.state.chrome_title = fits.then(|| title.clone());
    if fits {
        painter.text(center, egui::Align2::CENTER_CENTER, &title, font, c.title);
        if edited {
            let at = pos2(center.x + title_w / 2.0 + 8.0, center.y);
            painter.text(at, egui::Align2::LEFT_CENTER, mark, mark_font, c.edited);
        }
    }
}

/// ⎯ ▢ ✕ at the right (not on macOS, whose traffic lights stay native).
fn controls(ui: &mut Ui, ctx: &egui::Context, text: Color32) {
    if cfg!(target_os = "macos") {
        return;
    }
    let max = maximized(ctx);
    for (what, command) in [
        (Control::Close, ViewportCommand::Close),
        (Control::Maximize, ViewportCommand::Maximized(!max)),
        (Control::Minimize, ViewportCommand::Minimized(true)),
    ] {
        let (rect, response) = ui.allocate_exact_size(vec2(CONTROL_W, HEIGHT), Sense::click());
        let response = response.on_hover_text(what.tooltip(max));
        if response.hovered() {
            let hover = if what == Control::Close {
                Color32::from_rgb(0xc4, 0x2b, 0x1c)
            } else {
                Color32::from_white_alpha(18)
            };
            ui.painter().rect_filled(rect, 0, hover);
        }
        let color = if what == Control::Close && response.hovered() { Color32::WHITE } else { text };
        what.glyph(ui, rect, color, max);
        if response.clicked() {
            ctx.send_viewport_cmd(command);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Control {
    Minimize,
    Maximize,
    Close,
}

impl Control {
    fn tooltip(self, maximized: bool) -> &'static str {
        match self {
            Control::Minimize => "Minimize",
            Control::Maximize if maximized => "Restore",
            Control::Maximize => "Maximize",
            Control::Close => "Close",
        }
    }

    /// The 10 px glyph, drawn with lines so it stays crisp at every scale.
    fn glyph(self, ui: &Ui, rect: Rect, color: Color32, maximized: bool) {
        let p = ui.painter();
        let c = rect.center();
        let s = Stroke::new(1.0, color);
        match self {
            Control::Minimize => {
                p.hline((c.x - 5.0)..=(c.x + 5.0), c.y + 0.5, s);
            }
            Control::Maximize if maximized => {
                let a = Rect::from_center_size(c + vec2(-1.5, 1.5), vec2(8.0, 8.0));
                p.rect_stroke(a, 0, s, egui::StrokeKind::Middle);
                p.line_segment([a.left_top() + vec2(3.0, -3.0), a.right_top() + vec2(3.0, -3.0)], s);
                p.line_segment([a.right_top() + vec2(3.0, -3.0), a.right_bottom() + vec2(3.0, -3.0)], s);
            }
            Control::Maximize => {
                p.rect_stroke(Rect::from_center_size(c, vec2(9.0, 9.0)), 0, s, egui::StrokeKind::Middle);
            }
            Control::Close => {
                p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s);
                p.line_segment([c + vec2(-5.0, 5.0), c + vec2(5.0, -5.0)], s);
            }
        }
    }
}

/// The app icon as a texture, decoded once.
fn app_icon(nav: &mut Navigator, ctx: &egui::Context) -> Option<egui::TextureId> {
    if nav.state.chrome_icon.is_none() {
        let (w, h, rgba) = assetcraft_thumbs::decode_rgba(ICON_PNG)?;
        let image = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        nav.state.chrome_icon = Some(ctx.load_texture("assetcraft-chrome-icon", image, egui::TextureOptions::LINEAR));
    }
    nav.state.chrome_icon.as_ref().map(|t| t.id())
}

/// The eight resize zones along the window's edges: a cursor hint, and a press starts the OS
/// resize. Nothing when maximized (or on macOS, where the native frame resizes).
pub(crate) fn resize_edges(ctx: &egui::Context) {
    if cfg!(target_os = "macos") || maximized(ctx) {
        return;
    }
    let screen = ctx.content_rect();
    let Some(pos) = ctx.input(|i| i.pointer.latest_pos()) else { return };
    let (left, right) = (pos.x < screen.left() + EDGE, pos.x > screen.right() - EDGE);
    let (top, bottom) = (pos.y < screen.top() + EDGE, pos.y > screen.bottom() - EDGE);
    let direction = match (left, right, top, bottom) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, _, _, _) => Some(ResizeDirection::West),
        (_, true, _, _) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (_, _, _, true) => Some(ResizeDirection::South),
        _ => None,
    };
    let Some(direction) = direction else { return };
    ctx.set_cursor_icon(match direction {
        ResizeDirection::North | ResizeDirection::South => CursorIcon::ResizeVertical,
        ResizeDirection::East | ResizeDirection::West => CursorIcon::ResizeHorizontal,
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => CursorIcon::ResizeNeSw,
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => CursorIcon::ResizeNwSe,
    });
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(direction));
    }
}

/// The centred title and whether it's marked `● Edited` (tests and screenshots).
#[cfg(test)]
pub(crate) fn caption_for_tests(nav: &Navigator) -> (String, bool) {
    caption(nav)
}
