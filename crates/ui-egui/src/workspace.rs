//! The workspace row under the window's title bar (design 3a phase 2,
//! `docs/design/top-bar-3a.md`, 2026-12-03): the Organizer | Storyboard switch at its left end —
//! the one blue on the bar — then the mode's own row: the Organizer's ← → ↑ ↻ and breadcrumb, or
//! the storyboard's name, its controls and its views. The switch's own row is gone.

use crate::widgets::{divider, segmented};
use crate::{Navigator, pathbar, storyboard_view, theme};
use assetcraft_engine::Mode;
use egui::{Margin, Stroke, Ui};
use serde_json::json;

/// The row's height (the design's 36 px).
pub(crate) const HEIGHT: f32 = 36.0;

/// The row's frame: the toolbar fill with a 1 px border.
pub(crate) fn frame(ui: &Ui) -> egui::Frame {
    let c = theme::chrome(ui.visuals());
    egui::Frame::NONE.fill(c.toolbar).inner_margin(Margin::symmetric(10, 0)).stroke(Stroke::new(1.0, c.border))
}

/// Draw the row (inside a top panel of [`HEIGHT`] with [`frame`]).
pub(crate) fn show(nav: &mut Navigator, ui: &mut Ui) {
    let c = theme::chrome(ui.visuals());
    ui.horizontal_centered(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        let mode = nav.session.mode();
        let options = [
            ("Organizer", mode == Mode::Organizer, "Browse folders and assets"),
            ("Storyboard", mode == Mode::Storyboard, "Cut a storyboard to a song"),
        ];
        if let Some(i) = segmented(ui, &options, c.accent) {
            let to = if i == 0 { Mode::Organizer } else { Mode::Storyboard };
            nav.run("app.mode", json!({ "mode": to.as_str() }));
        }
        divider(ui);
        match nav.session.mode() {
            Mode::Organizer => pathbar::nav_row(nav, ui),
            Mode::Storyboard => storyboard_view::storyboard_bar(nav, ui),
        }
    });
}
