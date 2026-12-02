# AssetCraft top bar — handoff for Claude Code

**Scope:** the chrome rows above the panels, in **Organizer** and **Storyboard** modes. Nothing below the top bar changes.
**Goal it serves:** File/Edit/... are easy to find, each name appears once, one blue selection, and the window gets ~48px of vertical space back.
**Design source:** AssetCraft storyboard canvas, round 3, option **3a "Menus first"**.
**How to work:** do it in three phases, one commit each. Build and check the app after each phase before starting the next.

---

## Current state (Organizer, 2026-12-02)

```
R1  [icon] AssetCraft · midjourney_session_1  File Edit View Go Tools Window Help          – ▢ ✕
R2  [Organizer|Storyboard]                                                    ← own row, mostly empty
R3  ← → ↑ ↻   Computer › C:\ › Users › 4waym › Downloads › [midjourney_session_1]   ← last crumb is a blue pill
R4  [C:\Users\4waym\Downloads\midjourney_session_1                                  ]   ← same path again
    ───────── Folders | Grid List Sort… | Preview ─────────
```

Opportunities:
| # | Today | Fix |
|---|---|---|
| 1 | Menus come straight after the dim title, at the same weight, so File is hard to spot | Menus lead R1 directly after the icon, with hover pads. The title moves to the centre of the window, dimmed |
| 2 | The mode switch uses a whole row (R2) | Move it to the left end of the nav row |
| 3 | The path is shown twice (R3 breadcrumb + R4 text field) | Keep the breadcrumb and edit it in place: click empty breadcrumb space or press Ctrl+L to swap it for the text field. R4 goes away |
| 4 | Two blue fills (the Organizer pill and the last breadcrumb) | Only the mode switch is blue. The last crumb is bold `#f0f0f0` with no fill |

## Target

```
R1 · 32px · #1f1f1f
[icon] 8 [File][Edit][View][Go][Tools][Window][Help]      midjourney_session_1 — AssetCraft      – ▢ ✕
                                                          ^ centred on the window, #8a8a8a

R2 · 36px · #232323 · 1px #2c2c2c top+bottom
Organizer:  [Organizer|Storyboard] │ ← → ↑ ↻ │ Computer › C:\ › Users › 4waym › Downloads › midjourney_session_1
Storyboard: [Organizer|Storyboard] │ Geography  Energetic · 0:30                 [Strip|Shot map] │ [+ New story]
```
Result: 4 rows become 2 in Organizer. In Storyboard the story name appears once.

## Tokens

| Role | Hex |
|---|---|
| chrome (R1) | `#1f1f1f` |
| toolbar (R2) | `#232323` |
| border-chrome | `#2c2c2c` |
| menu hover/open | `#2c2c2c` |
| divider (1×18px) | `#333333` |
| control border | `#3a3a3a` |
| accent: mode switch on, **only** | `#2f6fd6` |
| view-switch on (Strip/Shot map) | `#3a3a3a` |
| menu text | `#e6e6e6` |
| strong (last crumb, story name) | `#f0f0f0` |
| centred title | `#8a8a8a` |
| crumbs, separators, meta | `#aaaaaa` / `#7d7d7d` |
| unsaved marker `● Edited` | `#6fa3dc` |

---

## Phase 1: menus first + centred title (R1, both modes)

```rust
use egui::{Align2, Color32, FontId, Margin, RichText, Stroke};

const CHROME: Color32 = Color32::from_rgb(0x1f, 0x1f, 0x1f);
const TOOLBAR: Color32 = Color32::from_rgb(0x23, 0x23, 0x23);
const BORDER: Color32 = Color32::from_rgb(0x2c, 0x2c, 0x2c);
const ACCENT: Color32 = Color32::from_rgb(0x2f, 0x6f, 0xd6);
const SEG_ON: Color32 = Color32::from_rgb(0x3a, 0x3a, 0x3a);
const TXT: Color32 = Color32::from_rgb(0xe6, 0xe6, 0xe6);
const TXT_STRONG: Color32 = Color32::from_rgb(0xf0, 0xf0, 0xf0);
const TXT_MUTED: Color32 = Color32::from_rgb(0xaa, 0xaa, 0xaa);
const TXT_2: Color32 = Color32::from_rgb(0x8a, 0x8a, 0x8a);
const TXT_3: Color32 = Color32::from_rgb(0x7d, 0x7d, 0x7d);
const TXT_AI: Color32 = Color32::from_rgb(0x6f, 0xa3, 0xdc);

fn window_row(ctx: &egui::Context, app: &mut AssetCraftApp) {
    egui::TopBottomPanel::top("window_row")
        .exact_height(32.0)
        .frame(egui::Frame::none().fill(CHROME).inner_margin(Margin::symmetric(10.0, 0.0)))
        .show(ctx, |ui| {
            let full = ui.max_rect();
            ui.horizontal_centered(|ui| {
                app_icon(ui);                       // existing glyph
                ui.add_space(8.0);
                let v = ui.visuals_mut();
                v.widgets.hovered.weak_bg_fill = BORDER;
                v.widgets.open.weak_bg_fill = BORDER;
                ui.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
                egui::menu::bar(ui, |ui| {
                    for (label, f) in MENUS { /* or the existing menu_button calls */ 
                        ui.menu_button(RichText::new(*label).color(TXT), |ui| f(ui, app));
                    }
                });
                // existing caption/window controls stay as they are (right side)
            });

            // Centred title: Organizer = current folder, Storyboard = story name
            let title = format!("{} — AssetCraft", app.context_title());
            let font = FontId::proportional(12.0);
            ui.painter().text(full.center(), Align2::CENTER_CENTER, &title, font.clone(), TXT_2);
            if app.is_dirty() {
                let w = ui.fonts(|f| f.layout_no_wrap(title.clone(), font, TXT_2).size().x);
                ui.painter().text(full.center() + egui::vec2(w / 2.0 + 8.0, 0.0),
                    Align2::LEFT_CENTER, "● Edited", FontId::proportional(10.0), TXT_AI);
            }
        });
}
```
- Remove `AssetCraft · <name>` from the left side of R1.
- If the window is too narrow for the centred title to clear the menus, hide the title. Check this against the menu bar's right edge.
- Keep window dragging working. If R1 is the drag region today, keep the empty space between the menus and the controls draggable (`ui.interact(.., Sense::click_and_drag())` → `ViewportCommand::StartDrag`).

**Done when:** File is the first word after the icon and shows a hover pad. The folder or story name appears centred and dimmed. The left side has no title.

```powershell
git add -A
git commit -m "ui(topbar): menus lead the window row; centred dimmed title (phase 1 of 3a)"
```

## Phase 2: mode switch joins the nav row (R2 removed)

```rust
fn workspace_row(ctx: &egui::Context, app: &mut AssetCraftApp) {
    egui::TopBottomPanel::top("workspace_row")
        .exact_height(36.0)
        .frame(egui::Frame::none().fill(TOOLBAR).inner_margin(Margin::symmetric(10.0, 0.0))
               .stroke(Stroke::new(1.0, BORDER)))
        .show(ctx, |ui| {
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                segmented(ui, &mut app.mode,
                    &[(Mode::Organizer, "Organizer"), (Mode::Storyboard, "Storyboard")], ACCENT);
                divider(ui);
                match app.mode {
                    Mode::Organizer => organizer_nav(ui, app),   // ← → ↑ ↻ │ breadcrumb (phase 3)
                    Mode::Storyboard => storyboard_bar(ui, app),
                }
            });
        });
}

fn storyboard_bar(ui: &mut egui::Ui, app: &mut AssetCraftApp) {
    ui.label(RichText::new(&app.story.name).size(13.0).strong().color(TXT_STRONG));
    ui.label(RichText::new(format!("{} · {}", app.story.preset, fmt_dur(app.story.length)))
        .monospace().size(11.0).color(TXT_3));
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button("+ New story").clicked() { app.new_story(); }
        divider(ui);
        segmented(ui, &mut app.sb_view,
            &[(SbView::Strip, "Strip"), (SbView::ShotMap, "Shot map")], SEG_ON); // grey, not blue
    });
}

/// One selection colour per group: mode = blue, everything else = grey.
fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, opts: &[(T, &str)], on: Color32) {
    ui.scope(|ui| {
        ui.visuals_mut().selection.bg_fill = on;
        ui.visuals_mut().selection.stroke = Stroke::new(1.0, Color32::WHITE);
        ui.spacing_mut().item_spacing.x = 0.0;
        egui::Frame::none().stroke(Stroke::new(1.0, SEG_ON)).rounding(3.0).show(ui, |ui| {
            ui.horizontal(|ui| for (v, l) in opts { ui.selectable_value(value, *v, *l); });
        });
    });
}

fn divider(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(1.0, 18.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 0.0, Color32::from_rgb(0x33, 0x33, 0x33));
}
```
- Delete the standalone Organizer/Storyboard row.
- Storyboard: remove the duplicate story-name label and the `Energetic › Geography` breadcrumb.

**Done when:** each mode shows two rows above the panels, and only one blue fill is visible.

```powershell
git add -A
git commit -m "ui(topbar): mode switch moves into workspace row; story named once (phase 2 of 3a)"
```

## Phase 3: editable breadcrumb (R4 removed)

```rust
// in app state
pub path_editing: bool,
pub path_draft: String,

fn organizer_nav(ui: &mut egui::Ui, app: &mut AssetCraftApp) {
    nav_buttons(ui, app);           // existing ← → ↑ ↻
    divider(ui);

    let ctrl_l = ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::L));
    if ctrl_l && !app.path_editing { app.start_path_edit(); }

    if app.path_editing {
        let r = ui.add(egui::TextEdit::singleline(&mut app.path_draft)
            .font(egui::TextStyle::Monospace)
            .desired_width(ui.available_width()));
        r.request_focus();
        if ui.input(|i| i.key_pressed(egui::Key::Enter)) { app.navigate_to(app.path_draft.clone()); app.path_editing = false; }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) || r.lost_focus() { app.path_editing = false; }
    } else {
        let segs = app.current_path_segments(); // ["Computer","C:\\","Users",...]
        let last = segs.len().saturating_sub(1);
        for (i, seg) in segs.iter().enumerate() {
            let text = if i == last {
                RichText::new(&seg.label).strong().color(TXT_STRONG)   // no blue fill
            } else {
                RichText::new(&seg.label).color(TXT_MUTED)
            };
            if ui.add(egui::Button::new(text).frame(false)).clicked() { app.navigate_to(seg.path.clone()); }
            if i < last { ui.label(RichText::new("›").color(TXT_3)); }
        }
        // empty space after the crumbs → click to edit
        let rest = ui.available_rect_before_wrap();
        if ui.interact(rest, ui.id().with("crumb_edit"), egui::Sense::click()).clicked() {
            app.start_path_edit();
        }
    }
}

impl AssetCraftApp {
    fn start_path_edit(&mut self) {
        self.path_draft = self.current_dir.display().to_string();
        self.path_editing = true;
    }
}
```
- Delete the always-visible path text-field row.
- Show the crumb tooltip as the full path (`on_hover_text`).

**Done when:** Organizer shows two chrome rows. Ctrl+L and a click on empty breadcrumb space both open the path for typing. Enter navigates, Esc cancels.

```powershell
git add -A
git commit -m "ui(organizer): breadcrumb edits in place via click or Ctrl+L; drop path row (phase 3 of 3a)"
```

---

## Notes for the implementer
- egui ≥ 0.31: `Frame::none()` → `Frame::new()`, `.rounding()` → `.corner_radius()`.
- Use the existing theme module (`prefs::ThemeMode` / `theme`) for colours when it already has these roles. The hex values above are the AssetCraft Dark defaults.
- Keep the existing window-control and menu-action code. This handoff only moves and restyles them.
- The File menu contents stay as they are. Proposed order for later: New story… Ctrl+N · Open… Ctrl+O · Open recent › │ Save Ctrl+S · Export Cut… Ctrl+E │ Exit.