//! Fonts and text styles, matching the sibling PhotoCraft: Inter for the UI, JetBrains Mono for
//! numbers and paths, egui's own default faces kept last as fallbacks for symbols and emoji.
//! The font files live in `assets/fonts/` (SIL OFL 1.1, see ATTRIBUTION.md).
//!
//! Colours: dark by default (like Bridge and the sibling apps), with a light theme, and
//! `System` following the OS. Both themes are installed once; [`preference`] picks one.

use assetcraft_engine::ThemeMode;
use egui::{
    Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Theme, ThemePreference, Visuals,
};
use std::sync::Arc;

const INTER_REGULAR: &[u8] = include_bytes!("../../../assets/fonts/Inter-Regular.ttf");
const INTER_MEDIUM: &[u8] = include_bytes!("../../../assets/fonts/Inter-Medium.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/Inter-SemiBold.ttf");
const JETBRAINS_MONO: &[u8] = include_bytes!("../../../assets/fonts/JetBrainsMono-Regular.ttf");

/// Named family for Inter Medium.
pub const MEDIUM: &str = "medium";
/// Named family for Inter SemiBold.
pub const SEMIBOLD: &str = "semibold";

/// egui's defaults with Inter first in Proportional, JetBrains Mono first in Monospace, and
/// `medium` / `semibold` families that fall back to the proportional stack.
pub fn font_definitions() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    for (name, bytes) in [
        ("Inter", INTER_REGULAR),
        ("Inter-Medium", INTER_MEDIUM),
        ("Inter-SemiBold", INTER_SEMIBOLD),
        ("JetBrainsMono", JETBRAINS_MONO),
    ] {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "Inter".to_owned());
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "JetBrainsMono".to_owned());
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (family, face) in [(MEDIUM, "Inter-Medium"), (SEMIBOLD, "Inter-SemiBold")] {
        let mut stack = vec![face.to_owned()];
        stack.extend(fallback.iter().filter(|f| f.as_str() != "Inter").cloned());
        fonts.families.insert(FontFamily::Name(family.into()), stack);
    }
    fonts
}

/// Fill for the red "unreadable" thumbnail badge (white text; reads on both themes).
pub const BADGE_ERROR: Color32 = Color32::from_rgb(170, 40, 40);
/// A note that something is off but still works (a theme that isn't loaded, drawn in its fallback).
pub const WARN: Color32 = Color32::from_rgb(0xe0, 0xa0, 0x40);

/// The top bar's colours (design 3a, `docs/design/top-bar-3a.md`): the window row, the
/// workspace row under it, and what's drawn on them. Dark is the design's AssetCraft Dark; light
/// mirrors it on the light theme's greys. The mode switch is the one blue on either.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chrome {
    /// The window row's fill (R1).
    pub window: Color32,
    /// The workspace row's fill (R2).
    pub toolbar: Color32,
    /// The rows' borders, and a menu's pad when hovered or open.
    pub border: Color32,
    /// The 1 × 18 px dividers between groups.
    pub divider: Color32,
    /// A segmented control's outline, and the grey "on" of a view switch (Strip | Shot map).
    pub control: Color32,
    /// The mode switch's "on" (Organizer | Storyboard), and nothing else.
    pub accent: Color32,
    /// Menu titles.
    pub text: Color32,
    /// The last crumb, the story's name.
    pub strong: Color32,
    /// The centred window title.
    pub title: Color32,
    /// Crumbs and other secondary words.
    pub muted: Color32,
    /// Separators and meta (preset · length).
    pub meta: Color32,
    /// The `● Edited` marker beside the title.
    pub edited: Color32,
}

/// The top bar's colours for the current theme.
pub fn chrome(visuals: &Visuals) -> Chrome {
    let rgb = Color32::from_rgb;
    if visuals.dark_mode {
        Chrome {
            window: rgb(0x1f, 0x1f, 0x1f),
            toolbar: rgb(0x23, 0x23, 0x23),
            border: rgb(0x2c, 0x2c, 0x2c),
            divider: rgb(0x33, 0x33, 0x33),
            control: rgb(0x3a, 0x3a, 0x3a),
            accent: rgb(0x2f, 0x6f, 0xd6),
            text: rgb(0xe6, 0xe6, 0xe6),
            strong: rgb(0xf0, 0xf0, 0xf0),
            title: rgb(0x8a, 0x8a, 0x8a),
            muted: rgb(0xaa, 0xaa, 0xaa),
            meta: rgb(0x7d, 0x7d, 0x7d),
            edited: rgb(0x6f, 0xa3, 0xdc),
        }
    } else {
        Chrome {
            window: Color32::from_gray(0xe8),
            toolbar: Color32::from_gray(0xee),
            border: Color32::from_gray(0xcf),
            divider: Color32::from_gray(0xc6),
            control: Color32::from_gray(0xbc),
            accent: rgb(0x2f, 0x6f, 0xd6),
            text: Color32::from_gray(0x20),
            strong: Color32::from_gray(0x10),
            title: Color32::from_gray(0x6a),
            muted: Color32::from_gray(0x50),
            meta: Color32::from_gray(0x78),
            edited: rgb(0x2a, 0x62, 0xb0),
        }
    }
}

/// The egui preference for a saved theme.
pub fn preference(mode: ThemeMode) -> ThemePreference {
    match mode {
        ThemeMode::System => ThemePreference::System,
        ThemeMode::Dark => ThemePreference::Dark,
        ThemeMode::Light => ThemePreference::Light,
    }
}

/// The dark theme: egui's dark visuals, a little lighter and bluer in the Bridge manner, with
/// a visible tile colour for placeholders and striped rows.
pub fn dark_visuals() -> Visuals {
    let mut v = Visuals::dark();
    v.panel_fill = Color32::from_gray(30);
    v.window_fill = Color32::from_gray(36);
    v.extreme_bg_color = Color32::from_gray(18);
    // egui's dark body text (gray 140) is dim for long file names; Bridge-like light gray.
    v.widgets.noninteractive.fg_stroke.color = Color32::from_gray(190);
    v.faint_bg_color = Color32::from_gray(40);
    v.selection.bg_fill = Color32::from_rgb(38, 94, 160);
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(160, 205, 255));
    v.warn_fg_color = Color32::from_rgb(230, 165, 50);
    v.error_fg_color = Color32::from_rgb(240, 100, 90);
    v
}

/// The light theme: egui's light visuals with stronger tiles and selection so thumbnails,
/// placeholders and the focus ring stand out from the near-white panels.
pub fn light_visuals() -> Visuals {
    let mut v = Visuals::light();
    v.panel_fill = Color32::from_gray(242);
    v.window_fill = Color32::from_gray(248);
    v.faint_bg_color = Color32::from_gray(226);
    v.selection.bg_fill = Color32::from_rgb(140, 188, 242);
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(20, 90, 170));
    v.warn_fg_color = Color32::from_rgb(165, 95, 0);
    v.error_fg_color = Color32::from_rgb(190, 40, 30);
    v
}

/// Colour for error text (status bar, metadata notes) in the current theme.
pub fn error_color(visuals: &Visuals) -> Color32 {
    visuals.error_fg_color
}

/// Colour for warnings (truncated listing, unreadable entries) in the current theme.
pub fn warn_color(visuals: &Visuals) -> Color32 {
    visuals.warn_fg_color
}

/// The egui family a pack theme's words are set in (TP4b-2): `pack:<theme id>`.
pub fn pack_family(theme_id: &str) -> FontFamily {
    FontFamily::Name(format!("pack:{theme_id}").into())
}

/// [`font_definitions`] plus each pack theme's display face (`(theme id, font file, face
/// index)`) as the family [`pack_family`] names, falling back to the proportional stack for
/// glyphs it lacks. A face egui can't read is left out, so its theme's words stay Inter.
pub fn font_definitions_with<'a>(packs: impl IntoIterator<Item = (&'a str, &'a [u8], u32)>) -> FontDefinitions {
    let mut fonts = font_definitions();
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (id, bytes, index) in packs {
        let data = FontData { font: bytes.to_vec().into(), index, tweak: egui::FontTweak::default() };
        if !egui_reads(&data) {
            continue;
        }
        let name = format!("pack:{id}");
        fonts.font_data.insert(name.clone(), Arc::new(data));
        let mut stack = vec![name];
        stack.extend(fallback.iter().cloned());
        fonts.families.insert(pack_family(id), stack);
    }
    fonts
}

/// Whether egui can read `data`. egui panics on a font it can't parse when the fonts are next
/// built (every frame after `set_fonts`), so a face is tried here, alone, first.
fn egui_reads(data: &FontData) -> bool {
    let mut probe = FontDefinitions::empty();
    probe.font_data.insert("probe".into(), Arc::new(data.clone()));
    probe.families.insert(FontFamily::Proportional, vec!["probe".into()]);
    std::panic::catch_unwind(|| egui::epaint::text::FontsImpl::new(egui::epaint::text::TextOptions::default(), probe))
        .is_ok()
}

/// Install fonts, text styles and both themes' colours. Fonts take effect from the next pass.
pub fn install(ctx: &egui::Context) {
    ctx.set_visuals_of(Theme::Dark, dark_visuals());
    ctx.set_visuals_of(Theme::Light, light_visuals());
    ctx.set_fonts(font_definitions());
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(10.5)),
            (TextStyle::Body, FontId::proportional(12.5)),
            (TextStyle::Button, FontId::proportional(12.5)),
            (TextStyle::Heading, semibold(15.0)),
            (TextStyle::Monospace, FontId::monospace(12.0)),
        ]
        .into();
        style.spacing.scroll = scroll_style();
    });
}

/// In-app scroll bars, like Trellis's (Paul, 2026-11-05, W2a): a thin bar that floats over the
/// content and fades when idle, widening a little under the mouse; no gutter, no OS look.
pub fn scroll_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        floating: true,
        bar_width: 8.0,
        floating_width: 4.0,
        floating_allocated_width: 0.0,
        handle_min_length: 24.0,
        bar_inner_margin: 2.0,
        bar_outer_margin: 2.0,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.25,
        interact_background_opacity: 0.4,
        dormant_handle_opacity: 0.35,
        active_handle_opacity: 0.7,
        interact_handle_opacity: 1.0,
        foreground_color: true,
        ..egui::style::ScrollStyle::floating()
    }
}

/// Inter SemiBold at `size`.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

/// Inter Medium at `size`.
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}

/// Monospace for numeric columns (sizes, dimensions) so digits line up.
pub fn numbers(size: f32) -> FontId {
    FontId::monospace(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relative luminance difference proxy: distance between two grays / colours.
    fn contrast(a: Color32, b: Color32) -> i32 {
        let l = |c: Color32| i32::from(c.r()) * 3 + i32::from(c.g()) * 6 + i32::from(c.b());
        (l(a) - l(b)).abs() / 10
    }

    #[test]
    fn both_themes_keep_tiles_selection_and_glyphs_visible() {
        for v in [dark_visuals(), light_visuals()] {
            let bg = v.panel_fill;
            assert!(contrast(v.faint_bg_color, bg) >= 8, "placeholder tiles show: {:?}", v.dark_mode);
            assert!(contrast(v.selection.bg_fill, bg) >= 25, "selection shows: {:?}", v.dark_mode);
            assert!(contrast(v.selection.stroke.color, bg) >= 60, "focus ring shows: {:?}", v.dark_mode);
            assert!(contrast(v.text_color(), bg) >= 120, "text reads: {:?}", v.dark_mode);
            // The folder glyph's gold and the red badge stand off the panel in either theme.
            assert!(contrast(Color32::from_rgb(214, 170, 74), bg) >= 30);
            assert!(contrast(Color32::WHITE, BADGE_ERROR) >= 120);
        }
        assert_eq!(preference(ThemeMode::default()), ThemePreference::Dark);
    }

    #[test]
    fn inter_and_jetbrains_come_first_and_defaults_stay_as_fallbacks() {
        let fonts = font_definitions();
        let prop = &fonts.families[&FontFamily::Proportional];
        assert_eq!(prop.first().map(String::as_str), Some("Inter"));
        assert!(prop.len() > 1, "egui's default faces remain as fallbacks: {prop:?}");
        assert_eq!(fonts.families[&FontFamily::Monospace].first().map(String::as_str), Some("JetBrainsMono"));
        assert_eq!(
            fonts.families[&FontFamily::Name(SEMIBOLD.into())].first().map(String::as_str),
            Some("Inter-SemiBold")
        );
        assert_eq!(fonts.families[&FontFamily::Name(MEDIUM.into())].first().map(String::as_str), Some("Inter-Medium"));
        assert!(fonts.font_data.values().all(|d| !d.font.is_empty()));
    }

    /// TP4b-2: each pack theme's face is its own family (Inter behind it); one egui can't read
    /// is left out instead of panicking on the next frame.
    #[test]
    fn pack_faces_become_families_and_unreadable_ones_are_left_out() {
        let junk: &[u8] = b"not a font at all";
        let fonts = font_definitions_with([("broken", junk, 0), ("acme-type", JETBRAINS_MONO, 0)]);
        let stack = &fonts.families[&pack_family("acme-type")];
        assert_eq!(stack.first().map(String::as_str), Some("pack:acme-type"));
        assert_eq!(stack.get(1).map(String::as_str), Some("Inter"), "Inter for glyphs it lacks");
        assert!(!fonts.families.contains_key(&pack_family("broken")));
        assert!(!fonts.font_data.contains_key("pack:broken"));
        // Usable: egui builds these fonts.
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts);
        let mut out = ctx.run_ui(egui::RawInput::default(), |_| {});
        out.textures_delta.clear(); // no renderer here
        assert!(ctx.fonts(|f| f.families().contains(&pack_family("acme-type"))));
    }
}
