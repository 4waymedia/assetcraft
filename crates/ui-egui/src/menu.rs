//! The menu bar: File, Edit, View, Go come from the engine command registry
//! (`CommandSpec.menu`, `.label`, `.shortcut`), so menus and shortcuts can't drift apart.
//! Commands that need parameters get small wrappers (Sort By submenu, Grid / List, …).
//! Tools holds Batch Rename… (a dialog over `file.renamePreview`) and, greyed until their steps
//! land, the metadata items (T3/T4). Window and Help hold UI actions: panel toggles, layout
//! reset, shortcuts and about boxes.
//!
//! [`menus`] builds a plain model that the bar draws and tests inspect; every item ends in a
//! [`MenuAction`], and commands go through `Session::execute` like keys and clicks do.

use crate::dock::{self, Panel};
use crate::widgets::format_size;
use crate::{Navigator, content::sort_name, pathbar};
use assetcraft_engine::{
    BoardView, CommandSpec, Location, Mode, ModelBackground, ModelDisplay, SortKey, ThemeMode, ViewMode, commands,
    same_path,
};
use egui::{Button, Rect, Ui};
use serde_json::{Value, json};

/// Thumbnail size step for View → Thumbnail Size → Smaller / Larger.
const SIZE_STEP: u32 = 32;

/// Registry commands deliberately not in the menus (pointer- or key-driven, or internal).
pub const NOT_IN_MENUS: &[&str] = &[
    "select.click",
    "select.set",
    "select.move",
    "item.probe",
    "view.panels",
    "nav.changed",
    "app.state",
    "app.commands",
    "app.openInTargets",
    // Storyboard mode drives these from its mode bar, Shot map and Inspector (and Ctrl+Z / Ctrl+Y).
    // The video export's progress and Esc live in the Viewer (`export_view`).
    "storyboard.exportStatus",
    "storyboard.exportCancel",
    // SF1b: CLI / MCP; the File menu's Send to FilmCraft (SF1b-3) runs them for the user.
    "storyboard.renderTitles",
    "storyboard.writeOtio",
    "storyboard.writeFcproj",
    // Open Recent is built from the session's list under the Open item.
    "storyboard.recent",
    "storyboard.select",
    "storyboard.recut",
    "storyboard.text.kind",
    // The Start screen (design 3b / 3c) drives these.
    "storyboard.musicFolder",
    "storyboard.tracks",
    "storyboard.analyse",
    "storyboard.musicImport",
    // The Folders panel's My Folders context menu drives it.
    "nav.favorite.scope",
    // The Folders panel's right-click menu drives these (Favorites › Recent and System).
    "nav.recent.remove",
    "nav.place.hide",
    "app.workingFolder",
    "storyboard.preview",
    "track.preview",
    "track.previewVolume",
    "track.peaks",
    // `assetcraft-cli info` and the 3D viewer call it; no menu item.
    "asset.meshInfo",
    // `assetcraft-cli analyze --cuemap` and automation; the app analyses through storyboard.analyse.
    "track.analyze",
    "storyboard.text.style",
    // The Inspector's area controls (R-T19).
    "storyboard.text.area",
    // The Inspector's design fields (R-T18).
    "storyboard.text.designField",
    // The title as layers (L1), for the CLI and automation; the Inspector reads it in L5.
    "storyboard.title",
    // The Inspector's Design row: "Edit in EffectCraft…" (TP4c-1) and "Save into Template" (TP4c-2).
    "storyboard.editDesign",
    "storyboard.saveDesign",
    // The Inspector's MOTION section drives it (SB-3D1).
    "storyboard.motion",
    // The Inspector's Duration field and the Strip's card edge drive it (SR1).
    "storyboard.resize",
    // The Strip's cut lines drive it (cut-editing.md C1).
    "storyboard.roll",
    // The Inspector's In field drives it (cut-editing.md C6a).
    "storyboard.slip",
    // The corner handles on the AUDIO row's sections drive it (cut-editing.md V4).
    "storyboard.fade",
    // The Setup window and the Start screen's Frame row drive these (frame-settings.md F4).
    "storyboard.framePresets",
    "storyboard.defaultFrame",
    "storyboard.layout",
    "storyboard.region",
    // Ctrl+K at the playhead on the Strip drives it (cut-editing.md C3).
    "storyboard.split",
    // The Song slider in the Strip's transport controls drives it (V1).
    "storyboard.trackLevel",
    // The Strip's − / + / Fit buttons and Ctrl+wheel (Z1).
    "storyboard.zoom",
    // The title dip (B-R3): CLI/MCP only (Paul, 2026-11-14: editing needs the song and
    // listening levels only).
    "storyboard.titleLevel",
    // The volume line on the AUDIO row drives it (V3).
    "storyboard.volume",
    // The speaker slider beside it (V2).
    "storyboard.listenVolume",
    // The Strip's INSET row and the Inspector's INSET section drive these (SR2).
    "storyboard.inset",
    "storyboard.insetClear",
    // The Strip's VOICE row drives it (SR4b).
    "storyboard.voiceover",
    // The Inspector's theme picker lists them (themes step 1b).
    "storyboard.themes",
    // The Inspector's text and description fields drive it.
    "storyboard.text.set",
    "storyboard.undo",
    "storyboard.redo",
    "storyboard.state",
    "storyboard.cueMaps",
    "storyboard.autofill",
    "storyboard.clear",
    "storyboard.play",
    "storyboard.pause",
    "storyboard.seek",
    // Track facts for the CLI, MCP and scripts (`assetcraft-cli analyze`); the Tracks view comes with A3.
    "track.summary",
];

/// What a menu item does.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuAction {
    /// Run an engine command.
    Command(&'static str, Value),
    /// Put the cursor in the path field (Go → Open Folder…).
    FocusPath,
    /// Show or hide a panel.
    TogglePanel(Panel),
    /// Restore the default panel arrangement.
    ResetLayout,
    /// View → Render Motion Cache (Storyboard mode; Return).
    RenderCache,
    /// Help → Keyboard Shortcuts…
    Shortcuts,
    /// Help → About AssetCraft.
    About,
    /// File → Open Storyboard… (Ctrl+O): the native picker, then `storyboard.open`.
    Open,
    /// File → Open Recent ▸ item: `storyboard.open` on that file.
    OpenRecent(std::path::PathBuf),
    /// File → Save Storyboard (Ctrl+S): the document's own file, or the Save As picker.
    Save,
    /// File → Save Storyboard As…: the native picker, then `storyboard.save`.
    SaveAs,
    /// File → Export Video…: the settings window, the picker, then `storyboard.exportVideo`.
    ExportVideo,
    /// File → Send to FilmCraft: `storyboard.sendToFilmCraft`, sent again by itself once the
    /// titles a design draws are rendered (SF1b-3).
    SendToFilmCraft,
    /// The greyed Send to FilmCraft item, clicked while FilmCraft isn't installed: the info box
    /// with its download links (D-SF9).
    FilmCraftMissing,
    /// File → Save as Template…: the name window, then `storyboard.saveTemplate`.
    SaveTemplate,
    /// File → Storyboard Setup…: the frame window (`storyboard.frame`; F4).
    Setup,
    /// File → Import Theme File… (`false`) or Import Theme Pack… (`true`): the native picker,
    /// then `storyboard.importTheme` (TP2a).
    ImportTheme(bool),
    /// File → Exit.
    Exit,
    /// Tools → Batch Rename… (opens the dialog; `file.renamePreview` fills it).
    BatchRename,
    /// A Tools item whose step hasn't landed yet (always disabled; the tooltip says when).
    NotYet,
}

impl MenuAction {
    /// `true` for an action a greyed item still runs when clicked, to say why it is greyed.
    pub fn explains_when_greyed(&self) -> bool {
        matches!(self, Self::FilmCraftMissing)
    }
}

/// One menu entry.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuEntry {
    /// A clickable item.
    Item {
        /// Label.
        label: String,
        /// Shortcut shown on the right (from the registry).
        shortcut: Option<&'static str>,
        /// Greyed out when `false`; clicking does nothing.
        enabled: bool,
        /// `Some` for a checkmark item.
        checked: Option<bool>,
        /// Hover text (shown on disabled items too, e.g. "PhotoCraft isn't installed").
        tooltip: Option<String>,
        /// What it does.
        action: MenuAction,
    },
    /// A submenu.
    Sub {
        /// Label.
        label: String,
        /// Its entries.
        entries: Vec<MenuEntry>,
    },
    /// A divider.
    Separator,
}

/// A top-level menu.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu {
    /// Title in the bar.
    pub title: &'static str,
    /// Entries.
    pub entries: Vec<MenuEntry>,
}

fn item(label: impl Into<String>, shortcut: Option<&'static str>, enabled: bool, action: MenuAction) -> MenuEntry {
    MenuEntry::Item { label: label.into(), shortcut, enabled, checked: None, tooltip: None, action }
}

fn check(label: impl Into<String>, checked: bool, enabled: bool, action: MenuAction) -> MenuEntry {
    MenuEntry::Item { label: label.into(), shortcut: None, enabled, checked: Some(checked), tooltip: None, action }
}

/// File → Open In ▸ and the content context menu's Open In ▸: one item per sibling app that
/// opens every selected file, greyed with a "not installed" tooltip when it wasn't found. The
/// actions carry no paths (`file.openIn` defaults to the selection), and the entries are cached
/// until the session's [`generation`](assetcraft_engine::Session::generation) moves, so a large
/// selection isn't walked every frame.
pub(crate) fn open_in_entries(nav: &Navigator) -> Vec<MenuEntry> {
    let s = nav.session();
    let mut cache = nav.state.open_in_cache.borrow_mut();
    if let Some((generation, entries)) = cache.as_ref()
        && *generation == s.generation()
    {
        return entries.clone();
    }
    let paths = s.selected_paths();
    let targets = s.open_in_targets(&paths);
    let entries = if targets.is_empty() {
        let label = if paths.is_empty() { "Nothing selected" } else { "No sibling app opens this selection" };
        vec![item(label, None, false, cmd("file.openIn", json!({})))]
    } else {
        targets
            .into_iter()
            .map(|t| {
                let tooltip = match &t.program {
                    Some(program) => program.display().to_string(),
                    None => format!("{} is not installed (or set {}, then press F5)", t.app.label, t.app.env_var()),
                };
                MenuEntry::Item {
                    label: t.app.label.into(),
                    shortcut: None,
                    enabled: t.installed(),
                    checked: None,
                    tooltip: Some(tooltip),
                    action: cmd("file.openIn", json!({ "app": t.app.id })),
                }
            })
            .collect()
    };
    *cache = Some((s.generation(), entries.clone()));
    entries
}

fn cmd(id: &'static str, params: Value) -> MenuAction {
    MenuAction::Command(id, params)
}

/// Every menu, as the bar would draw it now.
pub fn menus(nav: &Navigator) -> Vec<Menu> {
    let mut out: Vec<Menu> = ["File", "Edit", "View", "Go", "Tools"]
        .into_iter()
        .map(|title| Menu {
            title,
            entries: commands().iter().filter(|c| c.menu == title).flat_map(|spec| entries_for(nav, spec)).collect(),
        })
        .collect();
    if let Some(tools) = out.iter_mut().find(|m| m.title == "Tools") {
        tools.entries.push(MenuEntry::Separator);
        for (label, step) in [
            ("Create Metadata Template…", "T3"),
            ("Edit Metadata Template", "T3"),
            ("Append Metadata", "T4"),
            ("Replace Metadata", "T4"),
        ] {
            tools.entries.push(MenuEntry::Item {
                label: label.into(),
                shortcut: None,
                enabled: false,
                checked: None,
                tooltip: Some(format!(
                    "Coming in step {step}: creator, copyright, keywords, rating and label, written to .xmp sidecars"
                )),
                action: MenuAction::NotYet,
            });
        }
    }
    if let Some(file) = out.first_mut() {
        file.entries.push(MenuEntry::Separator);
        file.entries.push(item("Exit", None, true, MenuAction::Exit));
    }
    if nav.session().mode() == Mode::Storyboard
        && let Some(view) = out.iter_mut().find(|m| m.title == "View")
    {
        view.entries.push(MenuEntry::Separator);
        let has_board = nav.session().storyboard().is_some();
        view.entries.push(MenuEntry::Item {
            label: "Render Motion Cache".into(),
            shortcut: Some("Return"),
            enabled: has_board,
            checked: None,
            tooltip: Some("Render every 3D clip's motion ahead of time, so Play is smooth from the first frame".into()),
            action: MenuAction::RenderCache,
        });
    }
    let mut window: Vec<MenuEntry> = Panel::TOGGLEABLE
        .iter()
        .map(|p| check(p.label(), nav.layout().contains(p), true, MenuAction::TogglePanel(*p)))
        .collect();
    window.push(MenuEntry::Separator);
    window.push(item("Reset Panel Layout", None, true, MenuAction::ResetLayout));
    out.push(Menu { title: "Window", entries: window });
    out.push(Menu {
        title: "Help",
        entries: vec![
            item("Keyboard Shortcuts…", None, true, MenuAction::Shortcuts),
            item("About AssetCraft", None, true, MenuAction::About),
        ],
    });
    out
}

/// The entries one registry command contributes.
fn entries_for(nav: &Navigator, spec: &'static CommandSpec) -> Vec<MenuEntry> {
    let s = nav.session();
    let view = s.view();
    let focus = s.selection().focus().is_some();
    let here = s.location().path();
    let is_favorite = here.is_some_and(|h| s.favorites().iter().any(|f| same_path(f, h)));
    let simple = |enabled: bool| vec![item(spec.label, spec.shortcut, enabled, cmd(spec.id, json!({})))];
    match spec.id {
        id if NOT_IN_MENUS.contains(&id) => Vec::new(),
        "nav.open" => vec![item(format!("{}…", spec.label), None, true, MenuAction::FocusPath)],
        // View › Snapping, in Storyboard mode only (cut-editing.md C5).
        "storyboard.snapping" if s.mode() == Mode::Storyboard => vec![MenuEntry::Item {
            label: spec.label.into(),
            shortcut: spec.shortcut,
            enabled: true,
            checked: Some(s.snapping_on()),
            tooltip: Some(
                "Cuts snap to other cuts, the playhead, song sections, bars and beats; Shift while dragging is free"
                    .into(),
            ),
            action: cmd(spec.id, json!({ "on": !s.snapping_on() })),
        }],
        "storyboard.snapping" => Vec::new(),
        // View › Safe Zones, in Storyboard mode only (frame-settings.md F6).
        "storyboard.safeZones" if s.mode() == Mode::Storyboard => vec![MenuEntry::Item {
            label: spec.label.into(),
            shortcut: spec.shortcut,
            enabled: true,
            checked: Some(s.safe_zones_on()),
            tooltip: Some("Guides in the Viewer: where platform buttons and captions sit on a vertical post, else title-safe 90 %".into()),
            action: cmd(spec.id, json!({ "on": !s.safe_zones_on() })),
        }],
        "storyboard.safeZones" => Vec::new(),
        "nav.back" => simple(s.can_back()),
        "nav.forward" => simple(s.can_forward()),
        "nav.up" => simple(s.can_up()),
        "nav.known" => {
            let entries: Vec<MenuEntry> = s
                .known_folders()
                .iter()
                .map(|(k, _)| item(k.label(), None, true, cmd(spec.id, json!({ "folder": k.label().to_lowercase() }))))
                .collect();
            vec![MenuEntry::Sub { label: "Known Folders".into(), entries }]
        }
        "nav.favorite.add" => simple(here.is_some() && !is_favorite),
        "nav.favorite.remove" => {
            let mut entries: Vec<MenuEntry> = s
                .favorites()
                .iter()
                .map(|f| {
                    item(
                        assetcraft_fs::display_name(f),
                        None,
                        true,
                        cmd("nav.open", json!({ "path": f.to_string_lossy() })),
                    )
                })
                .collect();
            if entries.is_empty() {
                entries.push(item("Nothing pinned yet", None, false, cmd("nav.open", json!({}))));
            }
            entries.push(MenuEntry::Separator);
            let path = here.map(|h| h.to_string_lossy().into_owned()).unwrap_or_default();
            entries.push(item(
                format!("{} (Current Folder)", spec.label),
                None,
                is_favorite,
                cmd(spec.id, json!({ "path": path })),
            ));
            vec![MenuEntry::Sub { label: "My Folders".into(), entries }]
        }
        "view.mode" => vec![
            check("Grid", view.mode == ViewMode::Grid, true, cmd(spec.id, json!({ "mode": "grid" }))),
            check("List", view.mode == ViewMode::List, true, cmd(spec.id, json!({ "mode": "list" }))),
        ],
        "view.thumbSize" => {
            let (lo, hi) = assetcraft_engine::prefs::THUMB_SIZE_RANGE;
            let grid = view.mode == ViewMode::Grid;
            let px = view.thumb_size;
            vec![MenuEntry::Sub {
                label: spec.label.into(),
                entries: vec![
                    item(
                        "Smaller",
                        None,
                        grid && px > lo,
                        cmd(spec.id, json!({ "px": px.saturating_sub(SIZE_STEP).max(lo) })),
                    ),
                    item("Larger", None, grid && px < hi, cmd(spec.id, json!({ "px": (px + SIZE_STEP).min(hi) }))),
                ],
            }]
        }
        "view.sort" => {
            let mut entries: Vec<MenuEntry> = [
                (SortKey::Name, "Name"),
                (SortKey::Date, "Date Modified"),
                (SortKey::Size, "Size"),
                (SortKey::Type, "Type"),
            ]
            .into_iter()
            .map(|(k, label)| check(label, view.sort == k, true, cmd(spec.id, json!({ "by": sort_name(k) }))))
            .collect();
            entries.push(MenuEntry::Separator);
            let by = sort_name(view.sort);
            entries.push(check(
                "Ascending",
                view.ascending,
                true,
                cmd(spec.id, json!({ "by": by, "ascending": true })),
            ));
            entries.push(check(
                "Descending",
                !view.ascending,
                true,
                cmd(spec.id, json!({ "by": by, "ascending": false })),
            ));
            vec![MenuEntry::Sub { label: spec.label.into(), entries }]
        }
        "view.hidden" => vec![MenuEntry::Item {
            label: spec.label.into(),
            shortcut: spec.shortcut,
            enabled: true,
            checked: Some(view.show_hidden),
            tooltip: None,
            action: cmd(spec.id, json!({ "show": !view.show_hidden })),
        }],
        "view.preview" => vec![MenuEntry::Item {
            label: spec.label.into(),
            shortcut: spec.shortcut,
            enabled: focus || s.preview_open(),
            checked: Some(s.preview_open()),
            tooltip: None,
            action: cmd(spec.id, json!({ "open": !s.preview_open() })),
        }],
        "cache.clear" => simple(s.thumb_cache().is_some()),
        "select.all" => simple(!s.items().is_empty()),
        "select.none" => simple(!s.selection().is_empty()),
        "file.open" | "file.run" => simple(focus),
        "file.openIn" => vec![MenuEntry::Sub { label: spec.label.into(), entries: open_in_entries(nav) }],
        "formats.heic" => {
            let built = assetcraft_thumbs::HEIC_BUILT;
            let on = s.decode_options().heic;
            let tooltip = if built {
                "HEVC-coded photos (iPhone). Off by default: HEVC is patent-encumbered in some countries."
            } else {
                assetcraft_engine::NO_HEIC_BUILD
            };
            let entry = MenuEntry::Item {
                label: spec.label.into(),
                shortcut: None,
                enabled: built,
                checked: Some(on),
                tooltip: Some(tooltip.into()),
                action: cmd(spec.id, json!({ "enabled": !on })),
            };
            vec![MenuEntry::Sub { label: "Formats".into(), entries: vec![entry] }]
        }
        "view.theme" => {
            let entries = [(ThemeMode::System, "System"), (ThemeMode::Dark, "Dark"), (ThemeMode::Light, "Light")]
                .into_iter()
                .map(|(m, label)| check(label, view.theme == m, true, cmd(spec.id, json!({ "mode": m.name() }))))
                .collect();
            vec![MenuEntry::Sub { label: spec.label.into(), entries }]
        }
        "view.model" => {
            let model = s.model();
            let mut entries =
                vec![check("Turntable", model.turntable, true, cmd(spec.id, json!({ "turntable": !model.turntable })))];
            entries.push(MenuEntry::Sub {
                label: "Display".into(),
                entries: ModelDisplay::ALL
                    .into_iter()
                    .map(|(m, label)| check(label, model.mode == m, true, cmd(spec.id, json!({ "mode": m.name() }))))
                    .collect(),
            });
            entries.push(MenuEntry::Sub {
                label: "Background".into(),
                entries: ModelBackground::ALL
                    .into_iter()
                    .map(|(b, label)| {
                        check(label, model.background == b, true, cmd(spec.id, json!({ "background": b.name() })))
                    })
                    .collect(),
            });
            vec![MenuEntry::Sub { label: spec.label.into(), entries }]
        }
        "file.reveal" => simple(focus || matches!(s.location(), Location::Folder(_))),
        "file.renamePreview" => {
            vec![item(format!("{}…", spec.label), None, !s.selection().is_empty(), MenuAction::BatchRename)]
        }
        _ if spec.params.starts_with("{}") => simple(true),
        // A new parameterized command needs a wrapper here (the registry test fails until then).
        "app.mode" => {
            let mode = s.mode();
            vec![
                check("Organizer", mode == Mode::Organizer, true, cmd(spec.id, json!({ "mode": "organizer" }))),
                check("Storyboard", mode == Mode::Storyboard, true, cmd(spec.id, json!({ "mode": "storyboard" }))),
            ]
        }
        "storyboard.view" => {
            let on = s.mode() == Mode::Storyboard;
            let view = s.board_view();
            vec![
                MenuEntry::Separator,
                check("Shot Map", on && view == BoardView::Map, on, cmd(spec.id, json!({ "view": "map" }))),
                check("Strip", on && view == BoardView::Strip, on, cmd(spec.id, json!({ "view": "strip" }))),
                check("Quick Fill", on && view == BoardView::Fill, on, cmd(spec.id, json!({ "view": "fill" }))),
            ]
        }
        "storyboard.generate" => {
            let maps = s.cue_maps();
            let mut entries: Vec<MenuEntry> = maps
                .iter()
                .map(|path| {
                    let lengths = crate::storyboard_view::LENGTH_CHOICES
                        .iter()
                        .map(|(secs, label)| {
                            item(
                                *label,
                                None,
                                true,
                                cmd(spec.id, json!({ "cueMap": path.to_string_lossy(), "seconds": secs })),
                            )
                        })
                        .collect();
                    MenuEntry::Sub { label: assetcraft_engine::cue_map_label(path), entries: lengths }
                })
                .collect();
            if entries.is_empty() {
                entries.push(item("No .cuemap.json files in the open folder", None, false, cmd(spec.id, json!({}))));
            }
            vec![MenuEntry::Sub { label: spec.label.into(), entries }]
        }
        "storyboard.new" => vec![
            item("New Storyboard", None, true, cmd(spec.id, json!({}))),
            item("New Storyboard from Sample", None, true, cmd(spec.id, json!({ "sample": true }))),
            MenuEntry::Sub { label: "New from Template".into(), entries: crate::template_view::entries(s) },
        ],
        // Listed under New from Template (above); the item itself would only repeat it.
        "storyboard.templates" => vec![],
        "storyboard.credits" => {
            vec![item(format!("{}…", spec.label), None, true, cmd(spec.id, json!({ "edit": true })))]
        }
        "storyboard.saveTemplate" => {
            vec![item(format!("{}…", spec.label), None, s.storyboard().is_some(), MenuAction::SaveTemplate)]
        }
        "storyboard.open" => {
            let recent: Vec<MenuEntry> = s
                .recent_storyboards()
                .iter()
                .map(|p| {
                    item(
                        assetcraft_engine::document_cmd::document_name(p),
                        None,
                        true,
                        MenuAction::OpenRecent(p.clone()),
                    )
                })
                .collect();
            let mut out = vec![item(format!("{}…", spec.label), spec.shortcut, true, MenuAction::Open)];
            out.push(if recent.is_empty() {
                item("Open Recent", None, false, MenuAction::NotYet)
            } else {
                MenuEntry::Sub { label: "Open Recent".into(), entries: recent }
            });
            out
        }
        // Save is enabled whenever a storyboard is open: without a document it is Save As.
        "storyboard.save" => vec![item(spec.label, spec.shortcut, s.storyboard().is_some(), MenuAction::Save)],
        "storyboard.saveAs" => {
            vec![item(format!("{}…", spec.label), None, s.storyboard().is_some(), MenuAction::SaveAs)]
        }
        "storyboard.importTheme" => vec![
            MenuEntry::Separator,
            MenuEntry::Item {
                label: "Import Theme File…".into(),
                shortcut: None,
                enabled: true,
                checked: None,
                tooltip: Some("A .theme.json file: copied into your Themes folder and loaded".into()),
                action: MenuAction::ImportTheme(false),
            },
            MenuEntry::Item {
                label: "Import Theme Pack…".into(),
                shortcut: None,
                enabled: true,
                checked: None,
                tooltip: Some("A folder with a theme.json and its designs: copied into your Themes folder and loaded".into()),
                action: MenuAction::ImportTheme(true),
            },
            MenuEntry::Item {
                label: "Reload Themes".into(),
                shortcut: None,
                enabled: true,
                checked: None,
                tooltip: Some("Read the Themes folder again (themes are loaded when AssetCraft starts)".into()),
                action: cmd("storyboard.themes", json!({ "reload": true })),
            },
        ],
        "storyboard.frame" => {
            let enabled = s.enabled(spec.id);
            vec![MenuEntry::Item {
                label: "Storyboard Setup…".into(),
                shortcut: None,
                enabled: enabled.is_ok(),
                checked: None,
                tooltip: enabled.err().or_else(|| Some("The frame: size, frame rate and crop".into())),
                action: MenuAction::Setup,
            }]
        }
        "storyboard.exportVideo" => {
            let enabled = s.enabled(spec.id);
            vec![
                MenuEntry::Separator,
                MenuEntry::Item {
                    label: format!("{}…", spec.label),
                    shortcut: None,
                    enabled: enabled.is_ok(),
                    checked: None,
                    tooltip: enabled.err(),
                    action: MenuAction::ExportVideo,
                },
            ]
        }
        "storyboard.sendToFilmCraft" if s.app_program("filmcraft").is_none() => vec![MenuEntry::Item {
            label: spec.label.to_owned(),
            shortcut: None,
            enabled: false,
            checked: None,
            tooltip: Some(assetcraft_engine::FILMCRAFT_MISSING.into()),
            action: MenuAction::FilmCraftMissing,
        }],
        "storyboard.sendToFilmCraft" => {
            let enabled = s.enabled(spec.id);
            vec![MenuEntry::Item {
                label: spec.label.to_owned(),
                shortcut: None,
                enabled: enabled.is_ok(),
                checked: None,
                tooltip: enabled.err().or_else(|| {
                    Some("Write the Cut as a FilmCraft project beside the storyboard and open it there".into())
                }),
                action: MenuAction::SendToFilmCraft,
            }]
        }
        "storyboard.delete" => {
            let storyboard = s.mode() == assetcraft_engine::Mode::Storyboard;
            simple(storyboard && !s.selected_clips().is_empty())
        }
        "storyboard.place" => {
            let file = crate::storyboard_view::focused_file(nav);
            let has_empty = s.storyboard().and_then(assetcraft_storyboard::next_empty).is_some();
            let path = file.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            vec![item(spec.label, None, file.is_some() && has_empty, cmd(spec.id, json!({ "asset": path })))]
        }
        _ => Vec::new(),
    }
}

/// Draw the bar and run whatever was chosen.
pub(crate) fn bar(nav: &mut Navigator, ui: &mut Ui) {
    bar_styled(nav, ui, egui::MenuBar::new(), None);
}

/// [`bar`] with the menu bar's own style, and `open_pad` (fill, text) behind the title whose
/// menu is open (the title bar's pads, design 3a; egui draws an open title like a closed one).
pub(crate) fn bar_styled(
    nav: &mut Navigator,
    ui: &mut Ui,
    menu_bar: egui::MenuBar,
    open_pad: Option<(egui::Color32, egui::Color32)>,
) {
    let menus = menus(nav);
    let mut chosen = None;
    let mut rects = Vec::new();
    let was_open = nav.state.menu_open.take();
    let mut open = None;
    menu_bar.ui(ui, |ui| {
        for menu in &menus {
            let marked = open_pad.filter(|_| was_open.as_deref() == Some(menu.title));
            let (response, popup) = ui
                .scope(|ui| {
                    let mut button = Button::new(menu.title);
                    if let Some((fill, text)) = marked {
                        ui.visuals_mut().selection.bg_fill = fill;
                        ui.visuals_mut().selection.stroke.color = text;
                        button = button.selected(true);
                    }
                    egui::containers::menu::MenuButton::from_button(button)
                        .ui(ui, |ui| draw(ui, &menu.entries, &mut chosen, &mut rects))
                })
                .inner;
            if popup.is_some() {
                open = Some(menu.title.to_string());
            }
            rects.push((menu.title.to_string(), response.rect));
        }
    });
    nav.state.menu_open = open;
    nav.state.menu_rects = rects;
    if let Some(action) = chosen {
        apply(nav, ui.ctx(), action);
    }
}

pub(crate) fn draw(
    ui: &mut Ui,
    entries: &[MenuEntry],
    chosen: &mut Option<MenuAction>,
    rects: &mut Vec<(String, Rect)>,
) {
    // In a menu with checkmarks, every label leaves room for one so they line up.
    let checks = entries.iter().any(|e| matches!(e, MenuEntry::Item { checked: Some(_), .. }));
    let pad = |label: &str| if checks { format!("     {label}") } else { label.to_owned() };
    for entry in entries {
        match entry {
            MenuEntry::Item { label, shortcut, enabled, checked, tooltip, action } => {
                let text = match checked {
                    Some(true) => format!("✓  {label}"),
                    _ => pad(label),
                };
                let mut button = Button::new(text);
                if let Some(keys) = shortcut {
                    button = button.shortcut_text(*keys);
                }
                let mut response = ui.add_enabled(*enabled, button);
                if let Some(tip) = tooltip {
                    response = response.on_hover_text(tip.as_str()).on_disabled_hover_text(tip.as_str());
                }
                rects.push((label.clone(), response.rect));
                if response.clicked() && *enabled {
                    *chosen = Some(action.clone());
                }
                // A greyed item that explains itself when clicked (D-SF9).
                if !*enabled
                    && action.explains_when_greyed()
                    && ui.interact(response.rect, response.id.with("greyed"), egui::Sense::click()).clicked()
                {
                    *chosen = Some(action.clone());
                }
            }
            MenuEntry::Sub { label, entries } => {
                let response = ui.menu_button(pad(label), |ui| draw(ui, entries, chosen, rects));
                rects.push((label.clone(), response.response.rect));
            }
            MenuEntry::Separator => {
                ui.separator();
            }
        }
    }
}

/// Run a menu action.
pub(crate) fn apply(nav: &mut Navigator, ctx: &egui::Context, action: MenuAction) {
    match action {
        MenuAction::Command(id, params) => {
            nav.run(id, params);
        }
        MenuAction::FocusPath => ctx.memory_mut(|m| m.request_focus(pathbar::edit_id())),
        MenuAction::TogglePanel(panel) => {
            let visible = nav.layout().contains(&panel);
            dock::set_visible(nav, panel, !visible);
        }
        MenuAction::ResetLayout => dock::reset(nav),
        MenuAction::RenderCache => crate::motion_view::toggle_render_job(nav),
        MenuAction::Shortcuts => nav.state.show_shortcuts = true,
        MenuAction::About => nav.state.show_about = true,
        MenuAction::BatchRename => crate::rename_dialog::open(nav),
        MenuAction::NotYet => {}
        MenuAction::Open => {
            crate::document_view::open(nav);
        }
        MenuAction::OpenRecent(path) => {
            crate::document_view::open_path(nav, &path);
        }
        MenuAction::Save => {
            crate::document_view::save(nav);
        }
        MenuAction::SaveAs => {
            crate::document_view::save_as(nav);
        }
        MenuAction::ExportVideo => crate::export_view::open(nav),
        MenuAction::SendToFilmCraft => crate::export_view::send_to_filmcraft(nav),
        MenuAction::FilmCraftMissing => nav.state.show_filmcraft_missing = true,
        MenuAction::SaveTemplate => crate::template_view::open(nav),
        MenuAction::Setup => crate::setup_view::open(nav),
        MenuAction::ImportTheme(pack) => crate::document_view::import_theme(nav, pack),
        MenuAction::Exit => crate::document_view::request_exit(nav, ctx),
    }
}

/// Keys handled by the key map that aren't a single registry shortcut.
const EXTRA_KEYS: &[(&str, &str)] = &[
    ("Up (also)", "Backspace"),
    ("First / last item", "Home / End"),
    ("Extend selection", "Shift+Arrows"),
    ("Close full-window preview", "Esc"),
    ("Open item", "Double-click"),
    ("Toggle selection / select range", "Ctrl+click / Shift+click"),
];

/// Help windows (Keyboard Shortcuts, About).
pub(crate) fn windows(nav: &mut Navigator, ctx: &egui::Context) {
    let mut open = nav.state.show_shortcuts;
    egui::Window::new("Keyboard Shortcuts").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
        egui::Grid::new("shortcut-grid").num_columns(2).spacing([24.0, 4.0]).striped(true).show(ui, |ui| {
            for spec in commands().iter().filter(|c| c.shortcut.is_some()) {
                ui.label(format!("{} › {}", spec.menu, spec.label));
                ui.label(egui::RichText::new(spec.shortcut.unwrap_or_default()).font(crate::theme::numbers(12.0)));
                ui.end_row();
            }
            for (what, keys) in EXTRA_KEYS {
                ui.label(*what);
                ui.label(egui::RichText::new(*keys).font(crate::theme::numbers(12.0)));
                ui.end_row();
            }
        });
    });
    nav.state.show_shortcuts = open;

    let mut open = nav.state.show_about;
    let cache = nav.session().thumb_cache().map(|c| (c.dir().display().to_string(), c.size_known(), c.budget()));
    let mut clear = false;
    egui::Window::new("About AssetCraft").open(&mut open).resizable(false).collapsible(false).show(ctx, |ui| {
        ui.label(egui::RichText::new("AssetCraft").font(crate::theme::semibold(18.0)));
        ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
        ui.label("A read-only, Bridge-style asset navigator.");
        ui.add_space(6.0);
        ui.label("Licensed under MIT OR Apache-2.0.");
        ui.label("Fonts: Inter (The Inter Project Authors) and JetBrains Mono (The JetBrains Mono");
        ui.label("Project Authors), SIL Open Font License 1.1; egui default fonts as fallbacks.");
        ui.add_space(6.0);
        match &cache {
            Some((dir, bytes, budget)) => {
                let used = bytes.map_or_else(|| "counting…".to_string(), format_size);
                ui.label(format!("Thumbnail cache: {used} of {}", format_size(*budget)));
                ui.weak(dir);
                clear = ui.button("Clear Thumbnail Cache").clicked();
            }
            None => {
                ui.weak("No disk thumbnail cache.");
            }
        }
    });
    nav.state.show_about = open;
    if clear {
        nav.run("cache.clear", json!({}));
    }

    // File › Send to FilmCraft while FilmCraft isn't installed (D-SF9, Paul 2026-11-28).
    let mut open = nav.state.show_filmcraft_missing;
    egui::Window::new("FilmCraft isn't installed")
        .open(&mut open)
        .resizable(false)
        .min_width(440.0)
        .collapsible(false)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            ui.label(assetcraft_engine::FILMCRAFT_MISSING);
            ui.add_space(6.0);
            egui::Grid::new("filmcraft-links").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                for (from, url) in assetcraft_engine::FILMCRAFT_LINKS {
                    ui.label(*from);
                    ui.add(
                        egui::Label::new(egui::RichText::new(*url).font(crate::theme::numbers(12.0))).selectable(true),
                    );
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.weak("Installed it already? Press F5 (View › Refresh) so AssetCraft finds it.");
        });
    nav.state.show_filmcraft_missing = open;
}
