//! Headless UI tests: drive `Navigator::ui` through `egui::Context::run_ui` with synthetic
//! input, then check the engine state it produced. No window, no GPU.

use super::*;
use assetcraft_engine::{Prefs, RecordingLauncher, SortKey};
use assetcraft_fs::{FakeFs, KnownFolder, RealFs, Services};
use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const SCREEN: Rect = Rect { min: Pos2::ZERO, max: Pos2 { x: 1280.0, y: 800.0 } };

fn navigator(fs: impl Services + 'static, prefs: Prefs) -> (Navigator, Arc<RecordingLauncher>) {
    let launcher = Arc::new(RecordingLauncher::default());
    let session = Session::new(Arc::new(fs), launcher.clone(), prefs);
    (Navigator::with_one_worker(session), launcher)
}

/// One frame with `events`.
fn frame_with(ctx: &Context, nav: &mut Navigator, events: Vec<Event>) {
    let input = RawInput { screen_rect: Some(SCREEN), events, focused: true, ..RawInput::default() };
    let mut output = ctx.run_ui(input, |ui| nav.ui(ui));
    output.textures_delta.clear(); // no renderer here
}

fn frame(ctx: &Context, nav: &mut Navigator) {
    frame_with(ctx, nav, Vec::new());
}

fn press(ctx: &Context, nav: &mut Navigator, key: Key, modifiers: Modifiers) {
    let event = Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
    frame_with(ctx, nav, vec![event]);
}

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../test_data/library")
}

fn fake() -> FakeFs {
    FakeFs::new()
        .known(KnownFolder::Home, "/home/paul")
        .known(KnownFolder::Pictures, "/home/paul/Pictures")
        .dir("/home/paul/Pictures/reapers")
        .file("/home/paul/Pictures/reapers/concept.png", 50)
        .dir("/home/paul/Pictures/shots")
        .file("/home/paul/Pictures/a.png", 10)
        .file("/home/paul/Pictures/b.png", 10)
        .file("/home/paul/Pictures/c.png", 10)
        .file("/home/paul/Pictures/d.png", 10)
        .file("/home/paul/Pictures/e.png", 10)
        .file("/home/paul/Pictures/f.png", 10)
        .volume("F:", "/f")
}

/// Frames until no thumbnail work is left (bounded), so badges settle.
fn settle(ctx: &Context, nav: &mut Navigator) {
    for _ in 0..200 {
        frame(ctx, nav);
        if nav.thumbs.busy() == 0 && !nav.drawn().iter().any(|(_, b)| *b == Badge::Loading) {
            return;
        }
        nav.wait_thumbs(Duration::from_millis(50));
    }
}

#[test]
fn renders_library_root_edge_cases_and_computer_without_panic() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(RealFs, Prefs::default());
    assert!(nav.open_folder(&library()));
    frame(&ctx, &mut nav);
    frame(&ctx, &mut nav);
    let folders = nav.drawn().iter().filter(|(_, b)| *b == Badge::Folder).count();
    assert_eq!(folders, 6, "six library folders drawn with folder glyphs: {:?}", nav.drawn());

    assert!(nav.open_folder(&library().join("edge-cases")));
    settle(&ctx, &mut nav);
    let badge_of = |nav: &Navigator, name: &str| {
        nav.drawn().iter().find(|(p, _)| p.file_name().is_some_and(|n| n == name)).map(|(_, b)| *b)
    };
    assert_eq!(badge_of(&nav, "broken_not_an_image.jpg"), Some(Badge::Unreadable));
    assert_eq!(badge_of(&nav, "TINY_ICON.JPG"), Some(Badge::Image));
    assert_eq!(badge_of(&nav, "panorama_20to1.jpg"), Some(Badge::Image));

    // Select the broken file so preview and metadata draw it too, then the list view.
    let broken = library().join("edge-cases/broken_not_an_image.jpg");
    nav.run("select.click", json!({ "path": broken }));
    nav.run("view.mode", json!({ "mode": "list" }));
    settle(&ctx, &mut nav);
    assert_eq!(nav.drawn().len(), 4);

    nav.run("nav.computer", json!({}));
    frame(&ctx, &mut nav);
    assert!(matches!(nav.session().location(), Location::Computer));
    assert!(nav.message().is_none(), "no errors: {:?}", nav.message());
}

#[test]
fn keys_drive_the_engine() {
    let ctx = Context::default();
    let (mut nav, launcher) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    assert_eq!(nav.session().location().path(), Some(Path::new("/home/paul/Pictures")));
    let focus = |nav: &Navigator| nav.session().selection().focus().map(Path::to_path_buf);

    press(&ctx, &mut nav, Key::ArrowRight, Modifiers::NONE);
    assert_eq!(focus(&nav), Some(PathBuf::from("/home/paul/Pictures/reapers")), "first press focuses the first item");
    press(&ctx, &mut nav, Key::ArrowRight, Modifiers::NONE);
    assert_eq!(focus(&nav), Some(PathBuf::from("/home/paul/Pictures/shots")));
    press(&ctx, &mut nav, Key::ArrowLeft, Modifiers::NONE);

    // Down moves by a whole grid row.
    let columns = nav.grid_columns();
    assert!(columns > 1, "the grid has several columns at 1280 px");
    press(&ctx, &mut nav, Key::ArrowDown, Modifiers::NONE);
    let index = nav.session().items().iter().position(|e| Some(&e.path) == focus(&nav).as_ref());
    assert_eq!(index, Some(columns.min(nav.session().items().len() - 1)));
    press(&ctx, &mut nav, Key::ArrowUp, Modifiers::NONE);
    assert_eq!(focus(&nav), Some(PathBuf::from("/home/paul/Pictures/reapers")));

    // Enter on a folder navigates; Alt+Left comes back and focuses it.
    press(&ctx, &mut nav, Key::Enter, Modifiers::NONE);
    assert_eq!(nav.session().location().path(), Some(Path::new("/home/paul/Pictures/reapers")));
    press(&ctx, &mut nav, Key::ArrowLeft, Modifiers::ALT);
    assert_eq!(nav.session().location().path(), Some(Path::new("/home/paul/Pictures")));
    assert_eq!(focus(&nav), Some(PathBuf::from("/home/paul/Pictures/reapers")));
    press(&ctx, &mut nav, Key::ArrowRight, Modifiers::ALT);
    assert_eq!(nav.session().location().path(), Some(Path::new("/home/paul/Pictures/reapers")));

    // Backspace goes up.
    press(&ctx, &mut nav, Key::Backspace, Modifiers::NONE);
    assert_eq!(nav.session().location().path(), Some(Path::new("/home/paul/Pictures")));

    // Ctrl+A selects everything; Shift+Right extends from the focus.
    press(&ctx, &mut nav, Key::A, Modifiers::COMMAND);
    assert_eq!(nav.session().selection().len(), nav.session().items().len());
    press(&ctx, &mut nav, Key::ArrowRight, Modifiers::NONE);
    press(&ctx, &mut nav, Key::ArrowRight, Modifiers::SHIFT);
    assert_eq!(nav.session().selection().len(), 2);

    // Enter on a file opens it through the launcher; Space opens the preview, Esc closes it.
    press(&ctx, &mut nav, Key::End, Modifiers::NONE);
    press(&ctx, &mut nav, Key::Enter, Modifiers::NONE);
    let calls = launcher.calls.lock().map(|c| c.clone()).unwrap_or_default();
    assert_eq!(calls, [("open", PathBuf::from("/home/paul/Pictures/f.png"))]);
    press(&ctx, &mut nav, Key::Space, Modifiers::NONE);
    assert!(nav.session().preview_open());
    press(&ctx, &mut nav, Key::Escape, Modifiers::NONE);
    assert!(!nav.session().preview_open());

    // F5 refreshes without losing the focus.
    press(&ctx, &mut nav, Key::F5, Modifiers::NONE);
    assert_eq!(focus(&nav), Some(PathBuf::from("/home/paul/Pictures/f.png")));
}

#[test]
fn typing_in_the_path_field_does_not_trigger_shortcuts_and_bad_paths_are_reported() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    ctx.memory_mut(|m| m.request_focus(pathbar::edit_id()));
    frame(&ctx, &mut nav);
    press(&ctx, &mut nav, Key::Backspace, Modifiers::NONE);
    assert_eq!(nav.session().location().path(), Some(Path::new("/home/paul/Pictures")), "Backspace edits text");
    nav.state.path_text = "/does/not/exist".into();
    press(&ctx, &mut nav, Key::Enter, Modifiers::NONE);
    assert!(nav.message().is_some_and(|m| m.contains("not found")), "{:?}", nav.message());
    assert_eq!(nav.session().location().path(), Some(Path::new("/home/paul/Pictures")));
}

#[test]
fn a_huge_folder_only_asks_for_visible_thumbnails() {
    let ctx = Context::default();
    let mut fs = FakeFs::new().known(KnownFolder::Pictures, "/big");
    for i in 0..2_500 {
        fs = fs.file(format!("/big/shot_{i:05}.png"), 64);
    }
    let (mut nav, _) = navigator(fs, Prefs::default());
    frame(&ctx, &mut nav);
    frame(&ctx, &mut nav);
    assert_eq!(nav.session().items().len(), 2_500);
    let wanted = nav.thumbs_wanted_last_frame();
    assert!(wanted > 0 && wanted < 100, "only visible cells ask for thumbnails, got {wanted}");
    assert!(nav.drawn().len() < 100, "only visible cells are laid out, got {}", nav.drawn().len());
    // Jump to the end (the first key press focuses the first item): the view follows the focus
    // and still only draws a screenful.
    press(&ctx, &mut nav, Key::ArrowRight, Modifiers::NONE);
    press(&ctx, &mut nav, Key::End, Modifiers::NONE);
    frame(&ctx, &mut nav);
    assert!(
        nav.drawn().iter().any(|(p, _)| p.ends_with("shot_02499.png")),
        "the focused last item is scrolled into view"
    );
    assert!(nav.thumbs_requested_total() < 250, "requested {}", nav.thumbs_requested_total());
    nav.run("view.mode", json!({ "mode": "list" }));
    frame(&ctx, &mut nav);
    assert!(nav.drawn().len() < 100, "list rows are virtualized too, got {}", nav.drawn().len());
}

#[test]
fn folder_tree_lists_only_expanded_nodes() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    for _ in 0..3 {
        frame(&ctx, &mut nav);
    }
    assert_eq!(nav.state.tree.listings, 0, "nothing is listed until a node is expanded");
    nav.state.tree.expand_place(Path::new("/home/paul"));
    for _ in 0..3 {
        frame(&ctx, &mut nav);
    }
    assert_eq!(nav.state.tree.listings, 1, "one listing for the expanded node, then cached");
    nav.run("nav.refresh", json!({}));
    frame(&ctx, &mut nav);
    assert_eq!(nav.state.tree.listings, 2, "refresh re-lists expanded nodes only");
}

#[test]
fn a_click_in_favorites_or_craft_reveals_the_folder_in_the_computer_tab() {
    use crate::folders::FolderTab;
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake().volume("Root", "/"), Prefs::default());
    frame(&ctx, &mut nav);
    assert_eq!(nav.state.tree.tab, FolderTab::Favorites, "the panel opens on Favorites");
    let volumes = nav.session().volumes().to_vec();
    let target = Path::new("/home/paul/Pictures/reapers");
    assert!(nav.state.tree.reveal(target, &volumes));
    assert_eq!(nav.state.tree.tab, FolderTab::Computer);
    for above in ["/", "/home", "/home/paul", "/home/paul/Pictures"] {
        assert!(nav.state.tree.is_open_in_computer(Path::new(above)), "{above} is expanded");
    }
    assert!(!nav.state.tree.is_open_in_computer(target), "the folder itself stays closed");
    for _ in 0..3 {
        frame(&ctx, &mut nav);
    }
    assert_eq!(nav.state.tree.listings, 4, "one listing per expanded level, nothing deeper");
    // A folder on no listed drive (a share that isn't mounted) leaves the tab alone.
    let (mut nav, _) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    assert!(!nav.state.tree.reveal(Path::new("/nowhere/else"), &[]));
    assert_eq!(nav.state.tree.tab, FolderTab::Favorites);
}

#[test]
fn favorites_and_panel_layout_reach_prefs() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    nav.run("nav.favorite.add", json!({ "path": "/f" }));
    frame(&ctx, &mut nav);
    assert_eq!(nav.session().prefs().favorites, [PathBuf::from("/f")]);
    assert_eq!(nav.layout(), &default_layout());
    // A saved custom layout is restored by a new navigator.
    let mut custom = default_layout();
    let swap = craft_ui::docking::Action::Move {
        panel: Panel::Metadata,
        anchor: Panel::Preview,
        placement: craft_ui::docking::Placement::Tab { before: None },
    };
    assert!(custom.apply(swap).is_ok());
    let value = serde_json::to_value(&custom).unwrap();
    nav.run("view.panels", json!({ "layout": value }));
    let (restored, _) = navigator(fake(), nav.session().prefs());
    assert_eq!(restored.layout(), &custom);
}

#[test]
fn prefs_save_and_load_round_trip_atomically() {
    let dir = std::env::temp_dir().join(format!(
        "assetcraft-prefs-test-{}-{:?}",
        std::process::id(),
        std::thread::current().id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let path = dir.join("nested").join(prefs_file::FILE_NAME);
    assert_eq!(prefs_file::load(&path), Prefs::from_json("{}"), "missing file gives defaults");

    let mut prefs = Prefs::default();
    prefs.favorites.push("/shots".into());
    prefs.view.mode = ViewMode::List;
    prefs.panels = Some(serde_json::to_value(default_layout()).unwrap());
    prefs_file::save(&path, &prefs).unwrap();
    assert_eq!(prefs_file::load(&path), Prefs::from_json(&prefs.to_json()));
    let leftovers: Vec<_> =
        std::fs::read_dir(path.parent().unwrap()).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(leftovers, [std::ffi::OsString::from(prefs_file::FILE_NAME)], "no temp file left behind");

    // The store writes only when something the user chose changed.
    let mut store = PrefsStore::new(Some(path.clone()), prefs_file::load(&path));
    assert!(!store.maybe_save(&prefs_file::load(&path)));
    let mut changed = prefs.clone();
    changed.favorites.push("/more".into());
    assert!(store.maybe_save(&changed));
    assert_eq!(prefs_file::load(&path).favorites, changed.favorites);
    changed.last_folder = Some("/elsewhere".into());
    assert!(!store.maybe_save(&changed), "the last folder alone waits for exit");
    assert!(store.save_now(&changed));
    assert_eq!(prefs_file::load(&path).last_folder, changed.last_folder);
    // Every chosen setting autosaves, not just favorites, view and panels (audit AR-4); the
    // navigation state (last folder, Recent) alone does not.
    type Edit = (&'static str, fn(&mut Prefs));
    let edits: [Edit; 6] = [
        ("music folder", |p| p.music_folder = Some("/music".into())),
        ("working folder", |p| p.working_folder = Some("/work".into())),
        ("preview volume", |p| p.preview_volume = Some(12)),
        ("3D settings", |p| p.model.turntable = !p.model.turntable),
        ("formats", |p| p.formats.heic = !p.formats.heic),
        ("recent (must not)", |p| p.recent.push("/somewhere".into())),
    ];
    for (what, change) in edits {
        let mut store = PrefsStore::new(Some(path.clone()), changed.clone());
        let mut next = changed.clone();
        change(&mut next);
        assert_eq!(store.maybe_save(&next), !what.ends_with("(must not)"), "{what}");
    }

    // Junk on disk falls back to defaults, and is kept aside before anything overwrites it.
    std::fs::write(&path, b"{ not json").unwrap();
    assert_eq!(prefs_file::load(&path), Prefs::from_json("{}"));
    assert!(!path.exists(), "the unreadable file is moved out of the way");
    assert_eq!(std::fs::read(prefs_file::bad_path(&path)).unwrap(), b"{ not json");
    assert!(PrefsStore::new(Some(path.clone()), Prefs::default()).save_now(&changed));
    assert_eq!(std::fs::read(prefs_file::bad_path(&path)).unwrap(), b"{ not json", "the save left the copy alone");
    // One bad field: the good ones survive and the file is not renamed.
    std::fs::write(&path, br#"{"favorites":["/keep"],"view":{"thumb_size":"big","mode":"list"}}"#).unwrap();
    let partial = prefs_file::load(&path);
    assert_eq!((partial.favorites.clone(), partial.view.mode), (vec![PathBuf::from("/keep")], ViewMode::List));
    assert!(path.exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn folders_panel_does_not_rescan_drives_every_frame() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    struct Counting(FakeFs, Arc<AtomicUsize>);
    impl Services for Counting {
        fn list_entries(
            &self,
            dir: &Path,
            opts: &assetcraft_fs::ListOptions,
        ) -> Result<assetcraft_fs::Listing, assetcraft_fs::FsError> {
            self.0.list_entries(dir, opts)
        }
        fn entry(&self, path: &Path) -> Result<assetcraft_fs::Entry, assetcraft_fs::FsError> {
            self.0.entry(path)
        }
        fn read_head(&self, path: &Path, max: usize) -> Result<Vec<u8>, assetcraft_fs::FsError> {
            self.0.read_head(path, max)
        }
        fn read_range(&self, path: &Path, offset: u64, len: usize) -> Result<Vec<u8>, assetcraft_fs::FsError> {
            self.0.read_range(path, offset, len)
        }
        fn volumes(&self) -> Vec<assetcraft_fs::Volume> {
            self.1.fetch_add(1, Ordering::Relaxed);
            self.0.volumes()
        }
        fn home_dir(&self) -> Option<PathBuf> {
            self.0.home_dir()
        }
        fn known_folder(&self, which: KnownFolder) -> Option<PathBuf> {
            self.1.fetch_add(1, Ordering::Relaxed);
            self.0.known_folder(which)
        }
    }
    let scans = Arc::new(AtomicUsize::new(0));
    let ctx = Context::default();
    let (mut nav, _) = navigator(Counting(fake(), scans.clone()), Prefs::default());
    frame(&ctx, &mut nav);
    let after_first = scans.load(Ordering::Relaxed);
    for _ in 0..30 {
        frame(&ctx, &mut nav);
    }
    assert_eq!(scans.load(Ordering::Relaxed), after_first, "30 frames, zero drive / known-folder scans");
    press(&ctx, &mut nav, Key::F5, Modifiers::NONE);
    assert!(scans.load(Ordering::Relaxed) > after_first, "F5 rescans");
}

#[test]
fn refresh_retries_failed_thumbnails() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(RealFs, Prefs::default());
    assert!(nav.open_folder(&library().join("edge-cases")));
    settle(&ctx, &mut nav);
    assert!(nav.thumbs.pool().failed_len() > 0, "broken_not_an_image.jpg failed");
    nav.run("nav.refresh", json!({}));
    assert_eq!(nav.thumbs.pool().failed_len(), 0, "F5 forgets failures so they are retried");
    assert_eq!(nav.thumbs.texture_bytes(), 0);
    settle(&ctx, &mut nav);
    assert!(nav.thumbs.pool().failed_len() > 0, "and the broken file is tried (and fails) again");
}

#[test]
fn texture_memory_stays_within_its_byte_budget() {
    let ctx = Context::default();
    let launcher = Arc::new(RecordingLauncher::default());
    let session = Session::new(Arc::new(RealFs), launcher, Prefs::default());
    let mut nav = Navigator::with_one_worker(session);
    let pool = ThumbPool::new(nav.session().services(), 1, ThumbCache::default());
    nav.thumbs = thumbnails::Thumbnails::with_budget(pool, 1);
    assert!(nav.open_folder(&library().join("characters/reaper")));
    settle(&ctx, &mut nav);
    let shown = nav.thumbs.texture_bytes();
    assert!(shown > 0, "textures drawn this frame are kept even over budget");
    assert!(nav.open_folder(&library().join("props")));
    settle(&ctx, &mut nav);
    frame(&ctx, &mut nav);
    let drawn = nav.drawn().iter().filter(|(_, b)| *b == Badge::Image).count();
    assert_eq!(drawn, 2, "{:?}", nav.drawn());
    // Only the two props textures (<= 256 px buckets at the default size) are left; a count
    // limit would still hold the four reaper concepts too.
    assert!(nav.thumbs.texture_bytes() <= 2 * 256 * 256 * 4, "{} of {shown}", nav.thumbs.texture_bytes());
}

// ---- menu bar ---------------------------------------------------------------------------

fn walk<'a>(entries: &'a [MenuEntry], out: &mut Vec<&'a MenuEntry>) {
    for e in entries {
        match e {
            MenuEntry::Sub { entries, .. } => walk(entries, out),
            MenuEntry::Item { .. } => out.push(e),
            MenuEntry::Separator => {}
        }
    }
}

fn find_item(nav: &Navigator, menu: &str, label: &str) -> MenuEntry {
    let menus = nav.menus();
    let mut items = Vec::new();
    for m in menus.iter().filter(|m| m.title == menu) {
        walk(&m.entries, &mut items);
    }
    items
        .into_iter()
        .find(|e| matches!(e, MenuEntry::Item { label: l, .. } if l == label))
        .cloned()
        .unwrap_or_else(|| panic!("no {menu} › {label}"))
}

fn pointer_click(ctx: &Context, nav: &mut Navigator, pos: Pos2) {
    let button = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame_with(ctx, nav, vec![Event::PointerMoved(pos)]);
    frame_with(ctx, nav, vec![button(true)]);
    frame_with(ctx, nav, vec![button(false)]);
    frame(ctx, nav);
}

fn menu_rect(nav: &Navigator, label: &str) -> Rect {
    nav.state
        .menu_rects
        .iter()
        .find(|(l, _)| l == label)
        .map(|(_, r)| *r)
        .unwrap_or_else(|| panic!("{label} not drawn"))
}

#[test]
fn every_menu_item_is_a_registered_command_or_a_window_action() {
    let ctx = Context::default();
    let prefs = Prefs { favorites: vec!["/f".into()], ..Prefs::default() };
    let (mut nav, _) = navigator(fake(), prefs);
    frame(&ctx, &mut nav);
    nav.run("select.move", json!({ "delta": 1 }));
    let menus = nav.menus();
    let titles: Vec<_> = menus.iter().map(|m| m.title).collect();
    assert_eq!(titles, ["File", "Edit", "View", "Go", "Tools", "Window", "Help"]);
    // Storyboard mode adds its own items (View › Snapping): walk those menus too.
    let mut board = navigator(fake(), Prefs::default()).0;
    board.run("app.mode", json!({ "mode": "storyboard" }));
    let board_menus = board.menus();
    let mut items = Vec::new();
    for m in menus.iter().chain(&board_menus) {
        walk(&m.entries, &mut items);
    }
    let mut used = std::collections::HashSet::new();
    for entry in items {
        let MenuEntry::Item { action, shortcut, label, .. } = entry else { continue };
        match action {
            MenuAction::Command(id, _) => {
                let spec = assetcraft_engine::find(id).unwrap_or_else(|| panic!("{label}: `{id}` is not registered"));
                if shortcut.is_some() {
                    assert_eq!(*shortcut, spec.shortcut, "{label}: shortcut text comes from the registry");
                }
                used.insert(*id);
            }
            MenuAction::FocusPath => {
                used.insert("nav.open");
            }
            MenuAction::TogglePanel(p) => assert_ne!(*p, Panel::Content),
            MenuAction::BatchRename => {
                used.insert("file.renamePreview");
            }
            MenuAction::Open | MenuAction::OpenRecent(_) => {
                used.insert("storyboard.open");
            }
            MenuAction::Save => {
                used.insert("storyboard.save");
            }
            MenuAction::Setup => {
                used.insert("storyboard.frame");
            }
            MenuAction::ImportTheme(_) => {
                used.insert("storyboard.importTheme");
            }
            MenuAction::SaveAs => {
                used.insert("storyboard.saveAs");
            }
            MenuAction::ExportVideo => {
                used.insert("storyboard.exportVideo");
            }
            MenuAction::SendToFilmCraft | MenuAction::FilmCraftMissing => {
                used.insert("storyboard.sendToFilmCraft");
            }
            MenuAction::SaveTemplate => {
                used.insert("storyboard.saveTemplate");
            }
            MenuAction::ResetLayout
            | MenuAction::RenderCache
            | MenuAction::Shortcuts
            | MenuAction::About
            | MenuAction::Exit
            | MenuAction::NotYet => {}
        }
    }
    for spec in assetcraft_engine::commands() {
        assert!(
            used.contains(spec.id) || NOT_IN_MENUS.contains(&spec.id),
            "`{}` is neither in a menu nor listed in NOT_IN_MENUS",
            spec.id
        );
    }
    // Shortcuts appear on the right of their items.
    assert!(matches!(find_item(&nav, "Go", "Back"), MenuEntry::Item { shortcut: Some("Alt+Left"), .. }));
    assert!(matches!(find_item(&nav, "View", "Show Hidden Files"), MenuEntry::Item { checked: Some(false), .. }));
    assert!(matches!(find_item(&nav, "Window", "Folders"), MenuEntry::Item { checked: Some(true), .. }));
}

#[test]
fn window_menu_hides_and_restores_panels_through_view_panels() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    assert!(nav.activate(&ctx, &find_item(&nav, "Window", "Preview")));
    frame(&ctx, &mut nav);
    assert!(!nav.layout().contains(&Panel::Preview));
    assert_eq!(nav.session().panels(), serde_json::to_value(nav.layout()).ok().as_ref(), "saved via view.panels");
    assert!(matches!(find_item(&nav, "Window", "Preview"), MenuEntry::Item { checked: Some(false), .. }));
    // A restart keeps it closed.
    let (reloaded, _) = navigator(fake(), nav.session().prefs());
    assert!(!reloaded.layout().contains(&Panel::Preview));
    // Showing it again puts it back where it was.
    assert!(nav.activate(&ctx, &find_item(&nav, "Window", "Preview")));
    frame(&ctx, &mut nav);
    assert!(nav.layout().contains(&Panel::Preview));
    assert_eq!(nav.layout(), &default_layout());
    assert_eq!(nav.session().panels(), serde_json::to_value(default_layout()).ok().as_ref());
    // A restarted app with Folders closed reopens it beside the content.
    assert!(nav.activate(&ctx, &find_item(&nav, "Window", "Folders")));
    let (mut reloaded, _) = navigator(fake(), nav.session().prefs());
    frame(&ctx, &mut reloaded);
    assert!(reloaded.activate(&ctx, &find_item(&reloaded, "Window", "Folders")));
    assert!(reloaded.layout().contains(&Panel::Folders));
}

#[test]
fn reset_panel_layout_restores_the_default() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    for label in ["Folders", "Metadata", "Preview"] {
        assert!(nav.activate(&ctx, &find_item(&nav, "Window", label)));
    }
    assert_eq!(craft_ui::docking::Layout::panels(nav.layout()), [&Panel::Content]);
    assert!(nav.activate(&ctx, &find_item(&nav, "Window", "Reset Panel Layout")));
    frame(&ctx, &mut nav);
    assert_eq!(nav.layout(), &default_layout());
    assert_eq!(nav.session().panels(), serde_json::to_value(default_layout()).ok().as_ref());
}

#[test]
fn clicking_menus_runs_commands_and_disabled_items_do_nothing() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    frame(&ctx, &mut nav);
    let before = nav.session().location().clone();
    assert!(!nav.session().can_back());

    // Real pointer clicks: Go, then the greyed-out Back.
    let at = menu_rect(&nav, "Go").center();
    pointer_click(&ctx, &mut nav, at);
    let back = menu_rect(&nav, "Back");
    pointer_click(&ctx, &mut nav, back.center());
    assert_eq!(nav.session().location(), &before, "disabled Back does nothing");
    assert!(nav.message().is_none(), "and reports nothing: {:?}", nav.message());
    assert!(!nav.activate(&ctx, &find_item(&nav, "Go", "Back")), "disabled items don't run");

    // An enabled item does run: View › List.
    let at = menu_rect(&nav, "View").center();
    pointer_click(&ctx, &mut nav, at);
    let at = menu_rect(&nav, "List").center();
    pointer_click(&ctx, &mut nav, at);
    assert_eq!(nav.session().view().mode, ViewMode::List);

    // Help windows and Exit.
    assert!(nav.activate(&ctx, &find_item(&nav, "Help", "Keyboard Shortcuts…")));
    assert!(nav.activate(&ctx, &find_item(&nav, "Help", "About AssetCraft")));
    frame(&ctx, &mut nav);
    assert!(nav.state.show_shortcuts && nav.state.show_about);
    assert!(nav.activate(&ctx, &find_item(&nav, "File", "Exit")));
    assert!(nav.exit_requested());
}

#[test]
fn view_and_go_wrappers_pass_the_right_parameters() {
    let ctx = Context::default();
    let prefs = Prefs { favorites: vec!["/f".into()], ..Prefs::default() };
    let (mut nav, _) = navigator(fake(), prefs);
    frame(&ctx, &mut nav);
    assert!(nav.activate(&ctx, &find_item(&nav, "View", "Size")));
    assert_eq!(nav.session().view().sort, SortKey::Size);
    assert!(nav.activate(&ctx, &find_item(&nav, "View", "Descending")));
    assert!(!nav.session().view().ascending);
    let px = nav.session().view().thumb_size;
    assert!(nav.activate(&ctx, &find_item(&nav, "View", "Larger")));
    assert!(nav.session().view().thumb_size > px);
    assert!(nav.activate(&ctx, &find_item(&nav, "View", "Show Hidden Files")));
    assert!(nav.session().view().show_hidden);
    assert!(nav.activate(&ctx, &find_item(&nav, "Go", "Home")));
    assert_eq!(nav.session().location().path(), Some(Path::new("/home/paul")));
    assert!(nav.activate(&ctx, &find_item(&nav, "Go", "f")));
    assert_eq!(nav.session().location().path(), Some(Path::new("/f")));
    assert!(nav.activate(&ctx, &find_item(&nav, "Go", "Unpin from My Folders (Current Folder)")));
    assert!(nav.session().favorites().is_empty());
    assert!(nav.activate(&ctx, &find_item(&nav, "File", "Pin to My Folders")));
    assert_eq!(nav.session().favorites(), [PathBuf::from("/f")]);
}

// ---- Stage 1: live folder updates, programs, theme ---------------------------------------

/// A fake disk a test can change while the navigator holds it.
#[derive(Clone)]
struct SwapFs(Arc<std::sync::RwLock<FakeFs>>);

impl SwapFs {
    fn add_file(&self, path: &str, size: u64) {
        let mut guard = self.0.write().unwrap();
        let old = std::mem::take(&mut *guard);
        *guard = old.file(path, size);
    }
}

impl Services for SwapFs {
    fn list_entries(
        &self,
        dir: &Path,
        opts: &assetcraft_fs::ListOptions,
    ) -> Result<assetcraft_fs::Listing, assetcraft_fs::FsError> {
        self.0.read().unwrap().list_entries(dir, opts)
    }
    fn entry(&self, path: &Path) -> Result<assetcraft_fs::Entry, assetcraft_fs::FsError> {
        self.0.read().unwrap().entry(path)
    }
    fn read_head(&self, path: &Path, max: usize) -> Result<Vec<u8>, assetcraft_fs::FsError> {
        self.0.read().unwrap().read_head(path, max)
    }
    fn read_range(&self, path: &Path, offset: u64, len: usize) -> Result<Vec<u8>, assetcraft_fs::FsError> {
        self.0.read().unwrap().read_range(path, offset, len)
    }
    fn volumes(&self) -> Vec<assetcraft_fs::Volume> {
        self.0.read().unwrap().volumes()
    }
    fn home_dir(&self) -> Option<PathBuf> {
        self.0.read().unwrap().home_dir()
    }
    fn known_folder(&self, which: KnownFolder) -> Option<PathBuf> {
        self.0.read().unwrap().known_folder(which)
    }
}

#[test]
fn a_watched_file_appears_without_losing_selection_or_scroll() {
    let ctx = Context::default();
    let mut fs = FakeFs::new().known(KnownFolder::Pictures, "/big");
    for i in 0..600 {
        fs = fs.file(format!("/big/shot_{i:05}.png"), 64);
    }
    let disk = SwapFs(Arc::new(std::sync::RwLock::new(fs)));
    let (mut nav, _) = navigator(disk.clone(), Prefs::default());
    let watcher = assetcraft_watch::FakeWatcher::new();
    nav.set_watcher(Box::new(watcher.clone()));
    frame(&ctx, &mut nav);
    press(&ctx, &mut nav, Key::ArrowRight, Modifiers::NONE);
    press(&ctx, &mut nav, Key::End, Modifiers::NONE);
    frame(&ctx, &mut nav);
    let scrolled = nav.state.scroll.as_ref().map(|(_, y)| *y).unwrap_or_default();
    assert!(scrolled > 100.0, "scrolled to the end: {scrolled}");

    disk.add_file("/big/aaa_new.png", 10); // sorts first, so everything shifts by one cell
    watcher.emit("/big/aaa_new.png");
    frame(&ctx, &mut nav);
    frame(&ctx, &mut nav);
    assert_eq!(nav.session().items().len(), 601);
    assert_eq!(nav.session().items()[0].name, "aaa_new.png");
    assert_eq!(nav.session().selection().focus(), Some(Path::new("/big/shot_00599.png")), "focus kept");
    let after = nav.state.scroll.as_ref().map(|(_, y)| *y).unwrap_or_default();
    assert!((after - scrolled).abs() < 1.0, "scroll kept: {scrolled} -> {after}");
    assert!(nav.message().is_none(), "{:?}", nav.message());
}

#[test]
fn live_updates_off_is_a_quiet_status_note() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    let watcher = assetcraft_watch::FakeWatcher::new();
    watcher.fail_with(Some("\\\\nas\\share: not supported"));
    nav.set_watcher(Box::new(watcher));
    frame(&ctx, &mut nav);
    frame(&ctx, &mut nav);
    assert!(matches!(nav.session().watch_status(), assetcraft_engine::WatchStatus::Unavailable(_)));
    assert!(nav.message().is_none(), "no error message: {:?}", nav.message());
}

#[test]
fn enter_reveals_a_program_and_shift_enter_runs_it() {
    let ctx = Context::default();
    let fs = FakeFs::new().known(KnownFolder::Pictures, "/p").file("/p/setup.exe", 10);
    let (mut nav, launcher) = navigator(fs, Prefs::default());
    frame(&ctx, &mut nav);
    press(&ctx, &mut nav, Key::ArrowRight, Modifiers::NONE);
    press(&ctx, &mut nav, Key::Enter, Modifiers::NONE);
    assert_eq!(
        nav.message(),
        Some("Revealed setup.exe (programs aren't run on Enter; use Shift+Enter)"),
        "shown as information"
    );
    assert!(nav.state.message_is_info);
    press(&ctx, &mut nav, Key::Enter, Modifiers::SHIFT);
    let calls = launcher.calls.lock().map(|c| c.clone()).unwrap_or_default();
    assert_eq!(calls, [("reveal", PathBuf::from("/p/setup.exe")), ("open", PathBuf::from("/p/setup.exe"))]);
    assert!(matches!(
        find_item(&nav, "File", "Run…"),
        MenuEntry::Item { shortcut: Some("Shift+Enter"), enabled: true, .. }
    ));
}

#[test]
fn theme_is_dark_by_default_and_the_view_menu_switches_and_saves_it() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    assert_eq!(ctx.theme(), egui::Theme::Dark);
    assert!(matches!(find_item(&nav, "View", "Dark"), MenuEntry::Item { checked: Some(true), .. }));
    assert!(nav.activate(&ctx, &find_item(&nav, "View", "Light")));
    frame(&ctx, &mut nav);
    assert_eq!(ctx.theme(), egui::Theme::Light);
    assert_eq!(nav.session().prefs().view.theme, assetcraft_engine::ThemeMode::Light);
    assert_eq!(ctx.global_style().visuals.panel_fill, theme::light_visuals().panel_fill);
    // System follows what the OS reports (here: light, then dark).
    assert!(nav.activate(&ctx, &find_item(&nav, "View", "System")));
    for (os, want) in [(egui::Theme::Light, egui::Theme::Light), (egui::Theme::Dark, egui::Theme::Dark)] {
        let input = RawInput { screen_rect: Some(SCREEN), system_theme: Some(os), ..RawInput::default() };
        let mut out = ctx.run_ui(input, |ui| nav.ui(ui));
        out.textures_delta.clear();
        assert_eq!(ctx.theme(), want);
    }
    // A restart keeps the choice.
    let (reloaded, _) = navigator(fake(), nav.session().prefs());
    assert_eq!(reloaded.session().view().theme, assetcraft_engine::ThemeMode::System);
}

#[test]
fn tools_batch_rename_opens_a_preview_that_changes_nothing() {
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    // Greyed until something is selected.
    assert!(matches!(find_item(&nav, "Tools", "Batch Rename…"), MenuEntry::Item { enabled: false, .. }));
    assert!(matches!(find_item(&nav, "Tools", "Append Metadata"), MenuEntry::Item { enabled: false, .. }));
    nav.run("select.set", json!({ "paths": ["/home/paul/Pictures/a.png", "/home/paul/Pictures/b.png"] }));
    assert!(nav.activate(&ctx, &find_item(&nav, "Tools", "Batch Rename…")));
    frame(&ctx, &mut nav);
    let dialog = nav.state.rename.clone().unwrap_or_default();
    let preview = dialog.preview.unwrap_or_default();
    let new: Vec<&str> = preview["plans"]
        .as_array()
        .map(|a| a.iter().filter_map(|p| p["newName"].as_str()).collect())
        .unwrap_or_default();
    assert_eq!(new, ["Pictures_001.png", "Pictures_002.png"]);
    assert!(nav.message().is_none(), "previews don't use the status bar");
    // The preview is cached: another frame doesn't run it again.
    let generation = nav.session().generation();
    frame(&ctx, &mut nav);
    assert_eq!(nav.session().generation(), generation);
    // Nothing was renamed.
    assert!(nav.session().items().iter().any(|e| e.name == "a.png"));
}

#[test]
fn the_apps_own_title_bar_moves_maximizes_and_closes_the_window_through_viewport_commands() {
    use egui::{ViewportCommand, ViewportId};
    let ctx = Context::default();
    let (nav, _) = navigator(fake(), Prefs::default());
    let mut nav = nav.with_custom_chrome();
    let screen = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1280.0, 800.0));
    let run = |nav: &mut Navigator, events: Vec<Event>, t: f64| -> Vec<ViewportCommand> {
        let input = egui::RawInput { screen_rect: Some(screen), time: Some(t), events, ..egui::RawInput::default() };
        let mut out = ctx.run_ui(input, |ui| nav.ui(ui));
        out.textures_delta.clear();
        out.viewport_output.remove(&ViewportId::ROOT).map(|v| v.commands).unwrap_or_default()
    };
    run(&mut nav, Vec::new(), 0.0);
    // The menus live in the bar now, on its one row.
    let file = nav.state.menu_rects.iter().find(|(t, _)| t == "File").map(|(_, r)| *r).expect("a File menu");
    assert!(file.top() < crate::chrome::HEIGHT && file.bottom() <= crate::chrome::HEIGHT + 1.0, "{file:?}");
    // Design 3a phase 1: File is the first word after the icon (nothing but the icon before it),
    // and the folder is the centred, dimmed title.
    let first = nav.state.menu_rects.iter().map(|(_, r)| r.left()).fold(f32::INFINITY, f32::min);
    assert_eq!(first, file.left(), "File leads the menus");
    let icon_end = if cfg!(target_os = "macos") { 72.0 + 16.0 } else { 8.0 + 16.0 };
    assert!((file.left() - (icon_end + 8.0)).abs() < 0.5, "8 px after the icon, then File: {file:?}");
    let title = format!("{} — AssetCraft", nav.session().location().label());
    assert_eq!(crate::chrome::caption_for_tests(&nav), (title.clone(), false));
    assert_eq!(nav.state.chrome_title.as_deref(), Some(title.as_str()), "drawn at 1280 wide");
    // Too narrow for the title to clear the menus: it's hidden, the menus stay.
    let narrow = Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(560.0, 800.0));
    let input = egui::RawInput { screen_rect: Some(narrow), time: Some(0.05), ..egui::RawInput::default() };
    let mut out = ctx.run_ui(input, |ui| nav.ui(ui));
    out.textures_delta.clear();
    assert!(nav.state.chrome_title.is_none(), "hidden when it can't clear the menus");
    run(&mut nav, Vec::new(), 0.08);
    // A double-click on the empty part of the bar maximizes.
    let at = egui::pos2(700.0, 15.0);
    let click = |pressed| Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let mut cmds = Vec::new();
    for (t, ev) in [(0.1, click(true)), (0.15, click(false)), (0.2, click(true)), (0.25, click(false))] {
        cmds.extend(run(&mut nav, vec![Event::PointerMoved(at), ev], t));
    }
    assert!(cmds.iter().any(|c| matches!(c, ViewportCommand::Maximized(true))), "{cmds:?}");
    // The close button, at the right end of the bar (not on macOS, whose traffic lights are native).
    if !cfg!(target_os = "macos") {
        let x = screen.right() - 23.0;
        let at = egui::pos2(x, 15.0);
        let press = Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let release = Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        };
        let mut cmds = run(&mut nav, vec![Event::PointerMoved(at), press], 1.0);
        cmds.extend(run(&mut nav, vec![release], 1.05));
        assert!(cmds.iter().any(|c| matches!(c, ViewportCommand::Close)), "{cmds:?}");
    }
    // Without the opt-in nothing of this is drawn: the menus sit in their own panel.
    let (mut plain, _) = navigator(fake(), Prefs::default());
    let input = egui::RawInput { screen_rect: Some(screen), ..egui::RawInput::default() };
    let mut out = ctx.run_ui(input, |ui| plain.ui(ui));
    out.textures_delta.clear();
    assert!(plain.state.chrome_icon.is_none());
}

#[test]
fn save_saves_the_storyboard_marks_the_title_and_asks_before_exit_with_unsaved_changes() {
    use crate::document_view::Pending;
    let dir = std::env::temp_dir().join(format!("assetcraft-ui-sf1-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = Context::default();
    let (nav, _) = navigator(fake(), Prefs::default());
    let mut nav = nav.with_custom_chrome();
    frame(&ctx, &mut nav);
    // No storyboard: Save and Save As are greyed.
    assert!(!nav.activate(&ctx, &find_item(&nav, "File", "Save Storyboard")));
    assert!(!nav.activate(&ctx, &find_item(&nav, "File", "Save Storyboard As…")));

    nav.run("storyboard.new", json!({ "sample": true }));
    frame(&ctx, &mut nav);
    let name = nav.session().storyboard().unwrap().name.clone();
    assert_eq!(
        crate::chrome::caption_for_tests(&nav),
        (format!("{name} — AssetCraft"), false),
        "a new storyboard is clean"
    );
    nav.run("storyboard.place", json!({ "asset": "/home/paul/Pictures/a.png" }));
    frame(&ctx, &mut nav);
    assert_eq!(crate::chrome::caption_for_tests(&nav), (format!("{name} — AssetCraft"), true), "edited: ● Edited");

    // Save with no document goes through the picker (stubbed here), then writes the file.
    let path = dir.join("Cut.storyboard.json");
    nav.state.test_save_path = Some(path.clone());
    assert!(nav.activate(&ctx, &find_item(&nav, "File", "Save Storyboard")));
    assert_eq!(nav.session().document(), Some(path.as_path()));
    assert!(assetcraft_storyboard::Storyboard::from_json(&std::fs::read(&path).unwrap()).is_ok());
    frame(&ctx, &mut nav);
    assert_eq!(crate::chrome::caption_for_tests(&nav), (format!("{name} — AssetCraft"), false), "saved: no mark");
    assert!(nav.message().is_some_and(|m| m.starts_with("Saved ")), "{:?}", nav.message());

    // Ctrl+S saves to the same file without the picker.
    nav.state.test_save_path = None;
    nav.run("storyboard.place", json!({ "asset": "/home/paul/Pictures/b.png" }));
    assert!(nav.session().storyboard_dirty());
    press(&ctx, &mut nav, Key::S, Modifiers::COMMAND);
    assert!(!nav.session().storyboard_dirty(), "Ctrl+S saved");
    assert_eq!(nav.session().document(), Some(path.as_path()));

    // Exit with unsaved changes asks instead of closing; saving answers the question.
    nav.run("storyboard.place", json!({ "asset": "/home/paul/Pictures/c.png" }));
    assert!(nav.activate(&ctx, &find_item(&nav, "File", "Exit")));
    assert!(!nav.exit_requested(), "held for the prompt");
    assert_eq!(nav.state.unsaved, Some(Pending::Exit));
    frame(&ctx, &mut nav);
    assert!(nav.state.unsaved.is_some(), "the prompt stays up while the board is dirty");
    press(&ctx, &mut nav, Key::S, Modifiers::COMMAND);
    frame(&ctx, &mut nav);
    assert!(nav.state.unsaved.is_none() && nav.exit_requested(), "saved, so the close goes ahead");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn export_video_opens_the_settings_window_runs_the_job_and_shows_its_progress() {
    use assetcraft_engine::ExportStage;
    let dir = std::env::temp_dir().join(format!("assetcraft-ui-sf5-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = Context::default();
    let (mut nav, _) = navigator(fake(), Prefs::default());
    frame(&ctx, &mut nav);
    // No storyboard: greyed with the reason.
    let item = find_item(&nav, "File", "Export Video…");
    assert!(matches!(&item, MenuEntry::Item { enabled: false, tooltip: Some(_), .. }), "{item:?}");

    nav.run("storyboard.new", json!({ "sample": true }));
    frame(&ctx, &mut nav);
    assert!(nav.activate(&ctx, &find_item(&nav, "File", "Export Video…")));
    assert!(nav.state.export.is_some(), "the settings window is open");
    frame(&ctx, &mut nav);
    let dialog = nav.state.export.clone().unwrap();
    let plan = dialog.plan.clone().expect("a dry run for the settings");
    assert_eq!(plan["dryRun"], true);
    assert!(plan["frames"].as_u64().unwrap() > 0);

    // Export… through the (stubbed) picker: the job runs, the window closes, the bar shows.
    let path = dir.join("Cut.mp4");
    nav.state.test_save_path = Some(path.clone());
    let mut tiny = dialog;
    tiny.tiny = true;
    tiny.quality = 36;
    crate::export_view::start(&mut nav, &tiny);
    assert!(nav.state.export.is_none(), "closed once started");
    assert!(nav.session().export_progress().running() || nav.session().export_progress().stage == ExportStage::Done);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(120);
    while nav.session().export_progress().running() && std::time::Instant::now() < deadline {
        frame(&ctx, &mut nav);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    frame(&ctx, &mut nav);
    let progress = nav.session().export_progress();
    assert_eq!(progress.stage, ExportStage::Done, "{progress:?}");
    assert!(path.exists());
    assert!(nav.state.export_seen.is_none(), "the end was noticed");
    assert!(nav.session().enabled("storyboard.exportCancel").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn open_storyboard_reads_a_saved_file_and_open_recent_lists_it() {
    let dir = std::env::temp_dir().join(format!("assetcraft-ui-sf2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = Context::default();
    // The real file system: Save writes a real file that Open reads back through `Services`.
    let (mut nav, _) = navigator(assetcraft_fs::RealFs, Prefs::default());
    frame(&ctx, &mut nav);
    // Open is always offered; Open Recent is greyed while there is nothing recent.
    assert!(matches!(find_item(&nav, "File", "Open Storyboard…"), MenuEntry::Item { enabled: true, .. }));
    assert!(matches!(find_item(&nav, "File", "Open Recent"), MenuEntry::Item { enabled: false, .. }));

    nav.run("storyboard.new", json!({ "sample": true }));
    let name = nav.session().storyboard().unwrap().name.clone();
    let path = dir.join("Saved.storyboard.json");
    nav.state.test_save_path = Some(path.clone());
    assert!(nav.activate(&ctx, &find_item(&nav, "File", "Save Storyboard")));
    nav.run("storyboard.new", json!({ "name": "Other" }));
    frame(&ctx, &mut nav);

    // Ctrl+O through the stubbed picker opens the file.
    press(&ctx, &mut nav, Key::O, Modifiers::COMMAND);
    assert_eq!(nav.session().storyboard().map(|b| b.name.as_str()), Some(name.as_str()), "{:?}", nav.message());
    assert_eq!(nav.session().document(), Some(path.as_path()));
    assert!(nav.message().is_some_and(|m| m.starts_with("Opened ")), "{:?}", nav.message());

    // From the Organizer, the menu item opens it and lands in Storyboard mode.
    nav.run("storyboard.new", json!({ "name": "Other" }));
    nav.run("app.mode", json!({ "mode": "organizer" }));
    frame(&ctx, &mut nav);
    assert!(nav.activate(&ctx, &find_item(&nav, "File", "Open Storyboard…")));
    assert_eq!(nav.session().storyboard().map(|b| b.name.as_str()), Some(name.as_str()));
    assert_eq!(nav.session().mode(), assetcraft_engine::Mode::Storyboard);

    // Open Recent ▸ Saved: the submenu item opens it again (after another New).
    nav.run("storyboard.new", json!({ "name": "Third" }));
    frame(&ctx, &mut nav);
    let recent = find_item(&nav, "File", "Saved");
    assert!(matches!(&recent, MenuEntry::Item { action: MenuAction::OpenRecent(p), .. } if *p == path), "{recent:?}");
    assert!(nav.activate(&ctx, &recent));
    assert_eq!(nav.session().storyboard().map(|b| b.name.as_str()), Some(name.as_str()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_from_template_and_save_as_template_round_trip_through_the_file_menu() {
    let dir = std::env::temp_dir().join(format!("assetcraft-ui-st-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = Context::default();
    let prefs = Prefs { working_folder: Some(dir.clone()), ..Prefs::default() };
    let (mut nav, _) = navigator(assetcraft_fs::RealFs, prefs);
    frame(&ctx, &mut nav);
    // The bundled three sit under File › New from Template ▸ with their descriptions.
    let tutorial = find_item(&nav, "File", "Tutorial");
    assert!(matches!(&tutorial, MenuEntry::Item { tooltip: Some(t), .. } if t.contains("steps")), "{tutorial:?}");
    assert!(nav.activate(&ctx, &tutorial));
    assert_eq!(nav.session().storyboard().map(|b| b.name.as_str()), Some("Tutorial"));
    assert_eq!(nav.session().mode(), assetcraft_engine::Mode::Storyboard);
    assert!(matches!(find_item(&nav, "File", "Save as Template…"), MenuEntry::Item { enabled: true, .. }));

    // Save as Template… opens the name window; saving lists it under the bundled three.
    assert!(nav.activate(&ctx, &find_item(&nav, "File", "Save as Template…")));
    let dialog = nav.state.save_template.clone().expect("the name window");
    assert_eq!(dialog.name, "Tutorial");
    nav.state.save_template.as_mut().unwrap().name = "My tutorial".into();
    assert!(crate::template_view::save(&mut nav, false));
    assert!(nav.state.save_template.is_none());
    assert!(nav.message().is_some_and(|m| m.starts_with("Saved template")), "{:?}", nav.message());
    assert!(dir.join("Templates").join("My tutorial.storyboard.json").exists());
    frame(&ctx, &mut nav);
    let mine = find_item(&nav, "File", "My tutorial");
    assert!(
        matches!(&mine, MenuEntry::Item { action: MenuAction::Command(id, _), .. } if *id == "storyboard.new"),
        "{mine:?}"
    );
    // Saving again with the same name is refused and the window offers Replace.
    crate::template_view::open(&mut nav);
    nav.state.save_template.as_mut().unwrap().name = "My tutorial".into();
    assert!(!crate::template_view::save(&mut nav, false));
    assert!(nav.state.save_template.as_ref().is_some_and(|d| d.name == "My tutorial"));
    assert!(crate::template_view::save(&mut nav, true));
    let _ = std::fs::remove_dir_all(&dir);
}

/// SF1b-3: File › Send to FilmCraft sits right after Export Video…, greyed with the reason
/// until there is a saved storyboard; a send waiting on its titles goes on only when they end
/// done (a stopped or failed render drops it).
#[test]
fn send_to_filmcraft_is_in_the_file_menu_and_waits_for_its_titles() {
    let ctx = Context::default();
    // FilmCraft installed (the locator is fixed, so the PC this runs on doesn't matter).
    let filmcraft = Arc::new(assetcraft_engine::FakeLocator {
        installed: vec![("filmcraft", std::path::PathBuf::from("/opt/filmcraft"))],
    });
    let session = Session::new(Arc::new(fake()), Arc::new(RecordingLauncher::default()), Prefs::default())
        .with_app_locator(filmcraft);
    let mut nav = Navigator::with_one_worker(session);
    frame(&ctx, &mut nav);
    let item = find_item(&nav, "File", "Send to FilmCraft");
    assert!(
        matches!(&item, MenuEntry::Item { enabled: false, tooltip: Some(_), action: MenuAction::SendToFilmCraft, .. }),
        "{item:?}"
    );
    let file = nav.menus().into_iter().find(|m| m.title == "File").unwrap();
    let mut items = Vec::new();
    walk(&file.entries, &mut items);
    let labels: Vec<String> = items
        .iter()
        .filter_map(|e| match e {
            MenuEntry::Item { label, .. } => Some(label.clone()),
            _ => None,
        })
        .collect();
    let export = labels.iter().position(|l| l == "Export Video…").unwrap();
    assert_eq!(labels.get(export + 1).map(String::as_str), Some("Send to FilmCraft"), "{labels:?}");

    // A render that didn't end done (here: nothing ran) drops the waiting send.
    nav.state.send_after_render = true;
    nav.state.export_seen = Some(assetcraft_engine::ExportStage::Rendering);
    frame(&ctx, &mut nav);
    assert!(!nav.state.send_after_render && nav.state.export_seen.is_none());
}

/// D-SF9 (Paul, 2026-11-28): without FilmCraft, Send to FilmCraft is greyed with the info text,
/// and clicking it opens the info box with the download links.
#[test]
fn send_to_filmcraft_without_filmcraft_is_greyed_and_explains() {
    let ctx = Context::default();
    let launcher = Arc::new(RecordingLauncher::default());
    let session = Session::new(Arc::new(fake()), launcher.clone(), Prefs::default())
        .with_app_locator(Arc::new(assetcraft_engine::FakeLocator { installed: vec![] }));
    let mut nav = Navigator::with_one_worker(session);
    frame(&ctx, &mut nav);
    let item = find_item(&nav, "File", "Send to FilmCraft");
    let MenuEntry::Item { enabled, tooltip, action, .. } = item else { panic!("{item:?}") };
    assert!(!enabled);
    assert_eq!(tooltip.as_deref(), Some(assetcraft_engine::FILMCRAFT_MISSING));
    assert!(action.explains_when_greyed());
    crate::menu::apply(&mut nav, &ctx, action);
    assert!(nav.state.show_filmcraft_missing);
    frame(&ctx, &mut nav);
    assert!(nav.state.show_filmcraft_missing, "the info box stays until closed");
    assert!(launcher.calls.lock().unwrap().is_empty(), "nothing is launched");
}
