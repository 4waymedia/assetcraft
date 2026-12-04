//! Path bar: back / forward / up / refresh and a clickable breadcrumb on the workspace row
//! (design 3a phase 2), and the editable path field under it (phase 3 folds it into the
//! breadcrumb).

use crate::Navigator;
use crate::widgets::{Icon, icon_button};
use assetcraft_engine::Location;
use egui::{Id, Key, TextEdit, Ui};
use serde_json::json;

/// The path field's widget id (keyboard shortcuts are off while it has focus).
pub(crate) fn edit_id() -> Id {
    Id::new("assetcraft-path-edit")
}

/// ← → ↑ ↻, a divider, the breadcrumb: the Organizer's part of the workspace row.
pub(crate) fn nav_row(nav: &mut Navigator, ui: &mut Ui) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if icon_button(ui, Icon::Back, nav.session.can_back(), "Back (Alt+Left)").clicked() {
            nav.run("nav.back", json!({}));
        }
        if icon_button(ui, Icon::Forward, nav.session.can_forward(), "Forward (Alt+Right)").clicked() {
            nav.run("nav.forward", json!({}));
        }
        if icon_button(ui, Icon::Up, nav.session.can_up(), "Up (Alt+Up, Backspace)").clicked() {
            nav.run("nav.up", json!({}));
        }
        if icon_button(ui, Icon::Refresh, true, "Refresh (F5)").clicked() {
            nav.run("nav.refresh", json!({}));
        }
    });
    crate::widgets::divider(ui);
    breadcrumb(nav, ui);
}

/// The editable path field, on its own row under the workspace row (until phase 3).
pub(crate) fn field_row(nav: &mut Navigator, ui: &mut Ui) {
    ui.add_space(2.0);
    path_field(nav, ui);
    ui.add_space(2.0);
}

/// The breadcrumb (design 3a): crumbs in the muted colour, `›` between them, the last crumb
/// bold in the strong colour with no fill (the mode switch is the bar's only blue).
fn breadcrumb(nav: &mut Navigator, ui: &mut Ui) {
    let c = crate::theme::chrome(ui.visuals());
    ui.spacing_mut().item_spacing.x = 0.0;
    let crumb = |text: &str, last: bool| {
        let rich = egui::RichText::new(text);
        let rich = if last { rich.strong().color(c.strong) } else { rich.color(c.muted) };
        egui::Button::new(rich).frame(false)
    };
    let crumbs = nav.session.breadcrumb();
    let at_computer = matches!(nav.session.location(), Location::Computer);
    if ui.add(crumb("Computer", at_computer)).clicked() && !at_computer {
        nav.run("nav.computer", json!({}));
    }
    let last = crumbs.len().saturating_sub(1);
    for (i, path) in crumbs.iter().enumerate() {
        ui.label(egui::RichText::new(" › ").color(c.meta));
        let label = assetcraft_fs::display_name(path);
        let response = ui.add(crumb(&label, i == last)).on_hover_text(path.display().to_string());
        if response.clicked() && i != last {
            nav.run("nav.open", json!({ "path": path.to_string_lossy() }));
        }
    }
}

/// The editable path. Shows the current location until focused; Enter opens, Esc reverts.
fn path_field(nav: &mut Navigator, ui: &mut Ui) {
    let focused = ui.memory(|m| m.has_focus(edit_id()));
    if !focused {
        nav.state.path_text = match nav.session.location() {
            Location::Computer => "Computer".into(),
            Location::Folder(path) => path.display().to_string(),
        };
    }
    let response = ui.add(
        TextEdit::singleline(&mut nav.state.path_text)
            .id(edit_id())
            .desired_width(f32::INFINITY)
            .hint_text("Type a folder path and press Enter"),
    );
    if response.lost_focus() {
        let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if enter && !escape {
            let text = nav.state.path_text.trim().to_string();
            if text.is_empty() || text.eq_ignore_ascii_case("computer") {
                nav.run("nav.computer", json!({}));
            } else {
                nav.run("nav.open", json!({ "path": text }));
            }
        }
    }
}
