//! The command registry. Each command has a stable id, its effects, a label and menu for the
//! UI, an optional shortcut, a one-line parameter description, and a handler.

use crate::effect::Effects;
use crate::prefs::{THUMB_SIZE_RANGE, ThemeMode, ViewMode, panels_json_ok};
use crate::select::ClickMode;
use crate::sort::SortKey;
use crate::storyboard;
use crate::{CmdError, CmdResult, Location, Session, clean_user_path};
use assetcraft_fs::{EntryKind, KnownFolder};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// One command.
pub struct CommandSpec {
    /// Stable id, e.g. `"nav.back"`.
    pub id: &'static str,
    /// What it touches (suite command effects, PipelineCraft spec §6.4); remote doors and MCP
    /// hints read it.
    pub effects: Effects,
    /// Menu label.
    pub label: &'static str,
    /// Menu it lives in.
    pub menu: &'static str,
    /// Default shortcut, as shown in menus.
    pub shortcut: Option<&'static str>,
    /// Parameters, in a compact human-readable form.
    pub params: &'static str,
    /// Handler.
    pub run: fn(&mut Session, &Value) -> CmdResult,
}

impl std::fmt::Debug for CommandSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommandSpec")
            .field("id", &self.id)
            .field("effects", &self.effects.classes)
            .finish_non_exhaustive()
    }
}

macro_rules! cmd {
    ($effects:ident, $id:literal, $label:literal, $menu:literal, $shortcut:expr, $params:literal, $run:expr) => {
        CommandSpec {
            id: $id,
            effects: Effects::$effects,
            label: $label,
            menu: $menu,
            shortcut: $shortcut,
            params: $params,
            run: $run,
        }
    };
}

static COMMANDS: &[CommandSpec] = &[
    // Navigate
    cmd!(
        APP,
        "nav.open",
        "Open Folder",
        "Go",
        None,
        "{path} (quotes trimmed; made absolute; `C:` means `C:\\`)",
        nav_open
    ),
    cmd!(APP, "nav.computer", "Computer", "Go", None, "{} (also rescans drives and known folders)", |s, _| {
        s.rescan_places();
        s.go(Location::Computer)
    }),
    cmd!(
        APP,
        "nav.known",
        "Go to Known Folder",
        "Go",
        None,
        "{folder: home|desktop|documents|downloads|pictures|videos}",
        nav_known
    ),
    cmd!(APP_STEP, "nav.back", "Back", "Go", Some("Alt+Left"), "{}", nav_back),
    cmd!(APP_STEP, "nav.forward", "Forward", "Go", Some("Alt+Right"), "{}", nav_forward),
    cmd!(APP_STEP, "nav.up", "Up", "Go", Some("Alt+Up"), "{}", nav_up),
    cmd!(APP, "nav.refresh", "Refresh", "View", Some("F5"), "{} (also rescans drives and known folders)", |s, _| s
        .refresh()),
    cmd!(
        APP,
        "nav.changed",
        "Apply Folder Changes",
        "View",
        None,
        "{paths: [path]} | {rescan: true} (from the folder watcher; keeps selection)",
        |s, p| s.apply_changes(p)
    ),
    cmd!(
        APP,
        "nav.favorite.add",
        "Pin to My Folders",
        "File",
        None,
        "{path?, scope?: all|app} (default: current folder, shared with all Crafting apps) → {favorites, pins}",
        fav_add
    ),
    cmd!(APP, "nav.favorite.remove", "Unpin from My Folders", "Go", None, "{path}", fav_remove),
    cmd!(
        APP,
        "nav.recent.remove",
        "Remove from Recent",
        "Go",
        None,
        "{path} | {all: true} → {recent, changed} (forget a folder in Favorites › Recent, or all of them; the folder itself is untouched)",
        recent_remove
    ),
    cmd!(
        APP,
        "nav.place.hide",
        "Hide from Favorites",
        "Go",
        None,
        "{path, hidden?: bool} | {showAll: true} → {places, hidden, changed} (hide a folder from Favorites › System in AssetCraft, show it again, or show every hidden one; the system sidebar itself is never changed)",
        place_hide
    ),
    cmd!(
        APP,
        "nav.favorite.scope",
        "Share Pinned Folder",
        "Go",
        None,
        "{path, scope: all|app} → {favorites, pins: [{path, shared}]} (all = every Crafting app sees the pin in My Folders; app = AssetCraft only; saved in the suite's places.json)",
        fav_scope
    ),
    // View
    cmd!(APP, "view.mode", "View As", "View", None, "{mode: grid|list}", view_mode),
    cmd!(APP, "view.thumbSize", "Thumbnail Size", "View", None, "{px: 48..512}", view_thumb_size),
    cmd!(APP, "view.sort", "Sort By", "View", None, "{by: name|date|size|type, ascending?: bool}", view_sort),
    cmd!(APP, "view.hidden", "Show Hidden Files", "View", Some("Ctrl+H"), "{show: bool}", view_hidden),
    cmd!(APP, "view.theme", "Theme", "View", None, "{mode: system|dark|light}", view_theme),
    cmd!(
        APP,
        "view.model",
        "3D Preview",
        "View",
        None,
        "{turntable?: bool, mode?: shaded|wireframe|normals|uv, background?: panel|dark|grey|light, exposure?: 25..400 (percent)}",
        view_model
    ),
    cmd!(
        APP,
        "formats.heic",
        "HEIC / HEIF thumbnails (HEVC)",
        "View",
        None,
        "{enabled: bool} (off by default; needs a build with --features heic)",
        formats_heic
    ),
    cmd!(
        APP_STEP,
        "view.preview",
        "Full-Window Preview",
        "View",
        Some("Space"),
        "{open?: bool} (default: toggle)",
        view_preview
    ),
    cmd!(
        APP,
        "view.panels",
        "Panel Layout",
        "View",
        None,
        "{layout: object | null} (UI-owned, saved in prefs)",
        view_panels
    ),
    // Select
    cmd!(APP_STEP, "select.click", "Click Item", "Edit", None, "{path, mode?: replace|toggle|range}", select_click),
    cmd!(APP, "select.set", "Select Items", "Edit", None, "{paths: [path]}", select_set),
    cmd!(APP, "select.all", "Select All", "Edit", Some("Ctrl+A"), "{}", |s, _| {
        s.selection.all(&s.item_paths);
        Ok(selection_json(s))
    }),
    cmd!(APP, "select.none", "Deselect All", "Edit", Some("Ctrl+Shift+A"), "{}", |s, _| {
        s.selection.clear();
        Ok(selection_json(s))
    }),
    cmd!(APP_STEP, "select.move", "Move Selection", "Edit", Some("Arrows"), "{delta: int, extend?: bool}", select_move),
    // File
    cmd!(
        LAUNCH,
        "file.open",
        "Open",
        "File",
        Some("Enter"),
        "{path?} (default: focused item); folders navigate; programs are revealed, not run",
        file_open
    ),
    cmd!(
        RUN,
        "file.run",
        "Run…",
        "File",
        Some("Shift+Enter"),
        "{path?} (default: focused item); runs programs too",
        file_run
    ),
    cmd!(
        LAUNCH,
        "file.openIn",
        "Open In",
        "File",
        None,
        "{app: photocraft|lightcraft|filmcraft|pdfcraft|designcraft|wordcraft, paths?: [path]} (default: selection)",
        file_open_in
    ),
    cmd!(LAUNCH, "file.reveal", "Reveal in Explorer", "File", None, "{path?} (default: focused item)", file_reveal),
    cmd!(READ, "item.probe", "File Info", "File", None, "{path}", item_probe),
    // Tools (Stage 2; T1 previews only, nothing is written)
    cmd!(
        READ,
        "file.renamePreview",
        "Batch Rename",
        "Tools",
        None,
        "{template, start?: 0.. (default 1), paths?: [path]} (default: selection) → {plans: [{from, to, name, newName, changes, suffixed}], count, changed, suffixed, skipped, unknownTokens} (tokens {name} {num} {seq} {seq:3} {folder} {ext}; never overwrites: a taken name gets -1, -2…; changes nothing)",
        crate::rename::rename_preview
    ),
    // Cache
    cmd!(
        APP,
        "cache.clear",
        "Clear Thumbnail Cache",
        "View",
        None,
        "{} (deletes the disk cache in the background)",
        cache_clear
    ),
    // Storyboard (Stage 4; in memory until saving lands, see docs/storyboard-plan.md)
    cmd!(APP, "app.mode", "Mode", "View", None, "{mode: organizer|storyboard}", storyboard::app_mode),
    cmd!(
        APP,
        "storyboard.new",
        "New Storyboard",
        "File",
        None,
        "{name?, sample?: bool, template?: id | path, titleTheme?: theme id (every title card and text overlay takes it; a built-in's or a loaded user theme's; the reply's `titlesThemed` counts them), intro?: video path, outro?: video path (TP5d: an Opening scene first and a Close scene last, before the credits), steps?: 1..=12, stepSeconds?: 10..=300, cueMap?, music?: structured | chorus | firstChorus | whole, credits?: bool, inset?: {kind?, corner?, size?, mixAudio?, addTo?: every | first}, voiceover?: path} (Manual start, the 24-clip handoff sample, or a template: review | tutorial | instructions or a .storyboard.json — every repeating section a title card + three shots of `stepSeconds` (30); with `cueMap` the song becomes its track as `music` says — intro · a chorus starting on each section's title · outro (default), the chorus looped, the first chorus only, or the whole song — and the shots snap to its beat at the template's own length); opens Storyboard mode",
        storyboard::sb_new
    ),
    cmd!(
        EDIT,
        "storyboard.generate",
        "New Storyboard from Track",
        "File",
        None,
        "{cueMap: path, pacing?: calm|cinematic|energetic|trailer, seconds?: 30|60|90|120|null, fit?: fade|edit, density?: 0.5..2, name?, credits?: bool, titleTheme?: theme id (every title card and text overlay takes it, a built-in's or a loaded user theme's; the reply's `titlesThemed` counts them), intro?: video path, outro?: video path (TP5d: the first and last clips, each its video's length up to 30 s, kept when the cut makes room)} (scenes from sections, clips on bars and hits; `credits` appends the credits clip; density: fewer, longer shots below 1, more, shorter above; one undo step)",
        crate::generate_cmd::sb_generate
    ),
    cmd!(
        APP,
        "storyboard.open",
        "Open Storyboard",
        "File",
        Some("Ctrl+O"),
        "{path} → state + {opened, missing: [asset…], message} (a `.storyboard.json` read with the document limits and validated; one undo step like New; a newer format is refused; assets no longer at their path are listed and kept)",
        crate::document_cmd::sb_open
    ),
    cmd!(
        READ,
        "storyboard.templates",
        "New from Template",
        "File",
        None,
        "{} → {templates: [{id, name, description?, source: bundled|user, path?}], folder} (the bundled Review, Tutorial, 5-minute instructions, then the user's <working>/Templates/*.storyboard.json)",
        crate::template_cmd::sb_templates
    ),
    cmd!(
        READ,
        "storyboard.themes",
        "Themes",
        "Storyboard",
        None,
        "{reload?: bool, ifChanged?: bool} → {reloaded, themes: [{id, name, tags, source: builtin|user|pack, colors: {background, text, accent}, display, body, titleIn?, path?, warnings?, pack?, designs?: [{role, name, width, height, seconds, controls: [{name, fills}], path, editCopy}], assets?: [{role, path, license, credit}]}], problems: [{path, reason}], builtinDesigns: [{id, role, name, width, height, seconds, controls}], folder} (the built-ins Bold, Minimal, Cinematic, Paper, Noir Gold, Neon Night, Field Notes, Blueprint, then <working>/Themes/*.theme.json and theme packs <working>/Themes/<pack>/theme.json with their designs/*.ectemplate; loaded at startup, `reload: true` reads the folder again)",
        crate::theme_cmd::sb_themes
    ),
    cmd!(
        SAVE,
        "storyboard.saveTemplate",
        "Save as Template",
        "File",
        None,
        "{name, overwrite?} → {path, message} + state (the open board with assets and track removed, `template: true`, written to <working>/Templates/<name>.storyboard.json; an existing template only with `overwrite`)",
        crate::template_cmd::sb_save_template
    ),
    cmd!(
        APP,
        "storyboard.credits",
        "Edit Credits Clip",
        "File",
        None,
        "{on?: bool, edit?: bool} → {path, exists, bundled, on} (`on` sets the Start screen's checkbox, remembered; the credits clip template: the user's Templates/Credits.storyboard.json or the bundled one; `edit` writes the default when missing and opens it to edit — File › Save keeps it). New and Generate take `credits: true` to append it last",
        crate::template_cmd::sb_credits
    ),
    cmd!(
        READ,
        "storyboard.recent",
        "Open Recent",
        "File",
        None,
        "{} → {recent: [{path, name, exists}]} (the last 10 storyboards opened or saved, newest first)",
        crate::document_cmd::sb_recent
    ),
    cmd!(
        SAVE,
        "storyboard.save",
        "Save Storyboard",
        "File",
        Some("Ctrl+S"),
        "{path?, overwrite?: bool} → {path, bytes, message} + state (no path: the document's own file; a never-saved storyboard needs one; `<name>.storyboard.json`, written to a temp file then renamed; a different existing file is refused without `overwrite`)",
        crate::document_cmd::sb_save
    ),
    cmd!(
        SAVE,
        "storyboard.saveAs",
        "Save Storyboard As",
        "File",
        None,
        "{path, overwrite?: bool} → {path, bytes, message} + state (Save with the path required; the UI's picker starts in <working folder>/Storyboards)",
        crate::document_cmd::sb_save_as
    ),
    cmd!(
        EXPORT,
        "storyboard.exportVideo",
        "Export Video",
        "File",
        None,
        "{path (.mp4|.mov), size?: '720p'|'1080p'|'4k'|{width,height}, fps?: 24|25|30|50|60, quality?: 16..=36 (QP, default 24), overwrite?, dryRun?, wait?} → the plan + status (a background job: frames through the compositor into H.264, the song through its edit into AAC, written atomically; `dryRun` plans only; `wait` blocks until done)",
        crate::export_job::sb_export_video
    ),
    cmd!(
        EXPORT,
        "storyboard.renderTitles",
        "Render Titles",
        "File",
        None,
        "{dryRun?: bool, overwrite?: bool, wait?: bool, designed?: bool (only titles a design draws)} → {folder, width, height, fps, titles: [{clip, index, kind: card|overlay, renderer, frames, seconds, hash, path, reuse}], problems: [{clip, index, what: design|theme|media|effect|font, why}], ready, render, reuse, message} (D-SF7: every title as a finished .mp4 in <name>.media/titles/, an overlay merged with its shot; a problem stops the send; without `dryRun` renders the missing ones on the export thread — follow with storyboard.exportStatus, stop with storyboard.exportCancel)",
        crate::title_render::sb_render_titles
    ),
    cmd!(
        EXPORT,
        "storyboard.writeOtio",
        "Write OTIO for FilmCraft",
        "File",
        None,
        "{dryRun?: bool, path?: string, overwrite?: bool} → {path, fps, video, audio, markers, unrendered: [clip], problems, notes: [string], dryRun?, otio? (with dryRun), written?, bytes?, message?} (SF1b-2: the Cut for FilmCraft — V1 the shots and the rendered titles back to back in whole frames, A1 the song through its edit, title markers whose comment carries `assetcraft clip <id> · <theme> · <design>`, scene markers; `<name>.otio` beside the storyboard by default; every title rendered first; `notes` lists what FilmCraft won't get)",
        crate::otio_out::sb_write_otio
    ),
    cmd!(
        EXPORT,
        "storyboard.writeFcproj",
        "Write FilmCraft Project",
        "File",
        None,
        "{dryRun?: bool, path?: string, overwrite?: bool} → {path, graphics: [clip], rendered: [clip], unrendered: [clip], problems, notes: [string], bytes, dryRun?, written?, kept?, filmcraftVersion?, schema?, message?} (FC-2, D-SF8: the Cut as a FilmCraft project — shots and the song as the OTIO carries them, read by FilmCraft's own importer; each in-app title a FilmCraft graphic clip you can edit there, built from the compositor's own layout of it (face, size, lines, plate, decor, finish; the in and out as keyframes), a card on V1, an overlay on V2 over its shot, its marker carrying `assetcraft clip <id> · <theme> · <design>`; a title drawn by a design goes as its render, so run storyboard.renderTitles first; `<name>.fcproj` beside the storyboard by default — kept, with `<name> 2.fcproj` written instead, when it changed since AssetCraft sent it (TF-9, recorded in `<name>.fcproj.sent`); `notes` lists what FilmCraft won't get)",
        crate::fcproj_out::sb_write_fcproj
    ),
    cmd!(
        EXPORT,
        "storyboard.sendToFilmCraft",
        "Send to FilmCraft",
        "File",
        None,
        "{open?: bool (default true)} → {stage: rendering | written | opened, …} (SF1b-3: renders any title a design draws that isn't rendered yet, on the export thread — then `stage: rendering`; send again once storyboard.exportStatus is done, as the app does — else writes `<name>.fcproj` beside the storyboard (storyboard.writeFcproj: in-app titles as graphic clips you edit in FilmCraft) and opens it there (file.openIn); a title problem stops it, listed; disabled while FilmCraft isn't installed; FilmCraft 0.20.1+ opens it, see writeFcproj's filmcraftVersion / schema)",
        crate::fcproj_out::sb_send_to_filmcraft
    ),
    cmd!(
        READ,
        "storyboard.exportStatus",
        "Export Status",
        "File",
        None,
        "{} → {stage, framesDone, framesTotal, path, bytes, elapsedSecs, problems, message}",
        crate::export_job::sb_export_status
    ),
    cmd!(
        APP,
        "storyboard.exportCancel",
        "Cancel Export",
        "File",
        None,
        "{} → {cancelled, message} (stops at the next frame; the temp file is removed)",
        crate::export_job::sb_export_cancel
    ),
    cmd!(
        READ,
        "storyboard.cueMaps",
        "Cue Maps Here",
        "Help",
        None,
        "{} → the .cuemap.json files in the open folder",
        crate::generate_cmd::sb_cue_maps
    ),
    cmd!(
        READ,
        "asset.meshInfo",
        "Mesh Info",
        "Help",
        None,
        "{path} → {path, format, bytes, vertices, triangles, materials, normals, uvs, bounds, images: [{index, mime, bytes, width, height, drawn}], warnings} (parses the whole file under the viewer's limits; image sizes from the headers)",
        crate::model_cmd::mesh_info
    ),
    cmd!(
        READ,
        "track.summary",
        "Track Summary",
        "Help",
        None,
        "{path} → {path, format, rate, channels, frames, seconds, peakDbfs, rmsDbfs} (decodes the whole file; ≤ 20 min, ≤ 8 channels, 8–384 kHz)",
        crate::track_cmd::track_summary
    ),
    cmd!(
        READ,
        "track.analyze",
        "Analyze Track",
        "Storyboard",
        None,
        "{path} → {path, cueMapPath, cueMap, seconds, tempo: {bpm, candidates, half, double, pulseClarity, stabilityCv, rhythm}} (decodes and analyses the whole file: beats, bars, sections, hits, fits; writes nothing; cueMapPath is the sidecar storyboard.tracks reads)",
        crate::track_cmd::track_analyze
    ),
    cmd!(
        READ,
        "track.peaks",
        "Track Waveform",
        "Storyboard",
        None,
        "{path, buckets?: 16..4096, from?: seconds, to?: seconds} → {path, status: loading|ready|failed, seconds?, peaks?: [[min, max]], error?} (the whole file, or with from/to just that window at full detail; decodes in the background; ask again while loading)",
        crate::waveform::track_peaks
    ),
    cmd!(
        APP,
        "app.workingFolder",
        "Working Folder",
        "Storyboard",
        None,
        "{path?: folder | null} → {workingFolder, default, music, custom} (no path = read; null = the default, Documents/AssetCraft; saved; created on first use)",
        crate::working_cmd::working_folder
    ),
    cmd!(
        APP,
        "storyboard.musicFolder",
        "Music Folder",
        "Storyboard",
        None,
        "{path: folder | null} (where the Start screen looks for tracks; saved)",
        crate::library_cmd::sb_music_folder
    ),
    cmd!(
        READ,
        "storyboard.tracks",
        "Music Library",
        "Storyboard",
        None,
        "{} → {musicFolder, tracks: [{audio, cueMap, analysed, title, artist, license, seconds, bpm, lengths, status?: new|queued|analysing|failed, error?}], analysis: {pending, done, failed, batches, available}} (music folder + the open folder)",
        crate::library_cmd::sb_tracks
    ),
    cmd!(
        APP,
        "storyboard.analyse",
        "Analyse Tracks",
        "Storyboard",
        None,
        "{paths?: [audio]} → {queued, pending, message} (analyses in the background: beats, bars, sections, hits, fits; default every listed track not analysed, queued or failed (Retry passes `paths`); results kept in AssetCraft's own analysis folder, never beside the music; storyboard.tracks shows queued / analysing / failed and counts the queue in `analysis`)",
        crate::analyse_job::sb_analyse
    ),
    cmd!(
        COPY,
        "storyboard.musicImport",
        "Copy Music Into AssetCraft",
        "Storyboard",
        None,
        "{paths?: [audio], dryRun?: bool} → {music, dryRun, copied, present, failed, items: [{from, to?, action: copy|present|failed, error?}], tracks, message} (copies songs into <working folder>/Music; default every song in the music folder; never overwrites, originals untouched, same name + size = already there, else `name (2).ext`; then the music folder is Music)",
        crate::working_cmd::music_import
    ),
    cmd!(
        READ,
        "storyboard.preview",
        "Preview Storyboard",
        "Storyboard",
        None,
        "{cueMap, pacing?, seconds?, density?, shape?} or {cueMap, template, steps?, stepSeconds?, credits?, music?, inset?} → {clips: [{shot, start, seconds, scene, text?, in, out}], count, titleCards, scenes, sections: [{scene, title, start, seconds, shots, inset?}], length, avgSeconds, avgBeats, trackSeconds, edit: {segments: [[start, end]], fadeOut?}} (what storyboard.generate or storyboard.new {template} would build; times in seconds, edit in track time; changes nothing)",
        crate::library_cmd::sb_preview
    ),
    cmd!(
        APP,
        "track.preview",
        "Preview Track",
        "Storyboard",
        None,
        "{path: audio file | null, from?: seconds, cut?: {cueMap, seconds?, fit?: fade|edit} | storyboard.preview's params (template or pacing: plays that plan's music)} (null stops; without `cut` plays the whole song, from = song seconds; with `cut` plays it through that length's edit, from = cut seconds; one preview at a time; the Cut's ▶ stops it)",
        crate::track_cmd::track_preview
    ),
    cmd!(
        APP,
        "track.previewVolume",
        "Preview Volume",
        "Storyboard",
        None,
        "{volume: 0..1} (track preview level, saved; Watch your Cut has its own, storyboard.listenVolume)",
        crate::track_cmd::track_preview_volume
    ),
    cmd!(APP, "storyboard.view", "Shot Map View", "View", None, "{view: map|strip|fill}", storyboard::sb_view),
    cmd!(
        APP,
        "storyboard.select",
        "Select Clip",
        "Storyboard",
        None,
        "{clip: number | null, extend?: bool} (extend = Shift+click: select the run from the last clicked clip)",
        storyboard::sb_select
    ),
    cmd!(
        EDIT,
        "storyboard.delete",
        "Delete",
        "Edit",
        Some("Delete"),
        "{clips?: [number]} (default: the selection) — removes the shots; with no shot left in them, removes the clips",
        storyboard::sb_delete
    ),
    cmd!(
        EDIT,
        "storyboard.place",
        "Place in Next Empty Clip",
        "Edit",
        None,
        "{asset: path, clip?: number} (Quick fill; with `clip`, replaces that clip's shot)",
        storyboard::sb_place
    ),
    cmd!(
        EDIT,
        "storyboard.text.kind",
        "Switch Text Clip Type",
        "Storyboard",
        None,
        "{clip: number, kind: card|overlay} (Card: a whole clip with the theme's background; Overlay: text over the shot. Keeps the clip's place and length; one undo step)",
        crate::text_cmd::sb_text_kind
    ),
    cmd!(
        EDIT,
        "storyboard.text.set",
        "Clip Text",
        "Storyboard",
        None,
        "{clip: number, text?: string, description?: string} (the words on screen — a title card's text, an overlay's text; on a plain shot `text` adds an overlay, `\"\"` on an overlay removes it — and the shot note; line breaks kept; one undo step)",
        crate::text_cmd::sb_text_set
    ),
    cmd!(
        EDIT,
        "storyboard.text.style",
        "Text Clip Style",
        "Storyboard",
        None,
        "{clip: number, theme?: bold|minimal|cinematic|paper|noir-gold|neon-night|field-notes|blueprint or a loaded user theme's id (storyboard.themes; the clip keeps its built-in as the fallback), animation?: none|fade|rise|zoom|typewriter|theme (the in), duration?: seconds 0.5–600 (how long the text stays up from the clip's start, in and out included; 0 = until the clip ends) or \"theme\", effect?: none|push|drift|pulse|theme (while it is up), exit?: none|fade|sink|zoom|erase|theme (the out); \"theme\" follows the theme's moves again; the reply gives the moves in effect and `fromTheme`, position?: lowerThirdLeft|lowerThirdRight|center|top|bottom, design?: theme|none|banner-laser-trace|banner-stack (the design it draws through: its theme pack's own (theme), none (the theme's words) or a built-in banner filled with its theme)} → {clip, changed, theme, fallback, missingTheme, design, drawnBy: {name, role} | null, animation, position, duration, effect, exit, fromTheme} (one undo step; `missingTheme`: a user theme the clip names that isn't loaded, so it draws `fallback`)",
        crate::text_cmd::sb_text_style
    ),
    cmd!(
        EDIT,
        "storyboard.text.area",
        "Text Clip Area",
        "Storyboard",
        None,
        "{clip: number, align?: left|center|right (in the title-safe area), width?: percent of the frame's width (15–90), height?: percent of its height (8–60), y?: where its middle is, percent of the height from the top, x?: where its middle is, percent of the width from the left (TF-5: slides it; not with `align`, which snaps it to a side and drops `x`), center?: true (dead centre: align center, x dropped, y 50), reset?: true (alone: the title falls where it does by itself)} → {clip, changed, area: {align, width, height, y, x?} | null, from: {align, width, height, y}} (R-T19, L4: where the clip's title sits and its size — the words wrap to its width and shrink to fit, an overlay's plate fills it, a built-in banner (Laser Trace, Stack) is built in it with its words fitted to its plate (L4c), a pack's design is scaled whole into it keeping its shape, a full-frame design keeps its frame; starts from its area or `from`, about where the title falls by itself; values are clamped so it stays inside the title-safe area; one undo step)",
        crate::text_cmd::sb_text_area
    ),
    cmd!(
        EDIT,
        "storyboard.text.designField",
        "Text Clip Design Field",
        "Storyboard",
        None,
        "{clip: number, control: a text field of the clip's design (any case; `storyboard.title` lists them as designFields), text?: string (≤ 500 characters; \"\" shows nothing), reset?: true (back to the design's)} → {clip, control, changed, text} (R-T18: the clip's own words for its design's fields — a banner's Caption, a pack design's \"Date\" — while its words still fill the Headline; a built-in banner shows no caption unless the clip gives one; one undo step)",
        crate::text_cmd::sb_text_design_field
    ),
    cmd!(
        READ,
        "storyboard.title",
        "Text Clip Title",
        "Storyboard",
        None,
        "{clip: number} → {clip, kind: card|overlay, area: {align, width, height, y, x?} | null, background: {kind: theme | scrim, alpha?} | null, plate: {color, alpha} | null, text: {position, size, uppercase, byEffect}, effects: [{target: whole|text|plate|background, per: whole|line|word|letter, kind: {kind: inApp, animation, effect, exit} | {kind: built, effect: laserTrace|stack} | {kind: design, theme, role}, durationMs}], renderer: inApp|effectCraft} (L1: the clip's title as layers, its style over its theme — what draws it and how; colours are 0xRRGGBB numbers; read only)",
        crate::text_cmd::sb_title
    ),
    cmd!(
        EDIT,
        "storyboard.motion",
        "Clip Motion",
        "Storyboard",
        None,
        "{clip: number, preset?: turntable|pushIn|pullOut|panLeft|panRight|rise|custom, start?: {yaw?, pitch?, zoom?, pan?: [x, y]}, amount?: {…}, ease?: linear|inOut|out, swap?: true, clear?: true} (angles in degrees; End = Start + amount; one undo step)",
        crate::motion_cmd::sb_motion
    ),
    cmd!(
        EDIT,
        "storyboard.resize",
        "Clip Length",
        "Storyboard",
        None,
        "{clip: number, seconds?: number | beats?: number} (one clip's length; the clips after it move and the Cut's total follows; the track is left alone; one undo step)",
        crate::resize_cmd::sb_resize
    ),
    cmd!(
        EDIT,
        "storyboard.roll",
        "Move Cut",
        "Storyboard",
        None,
        "{left: number, seconds?: number | beats?: number | to?: number} (move the cut after clip `left` by seconds or beats, signed, or to a time in the Cut; the clip after it gives or takes the difference, so the Cut's total and the music stay put; neither clip goes under half a second, and the reply says how far it moved; FilmCraft's roll; one undo step)",
        crate::cut_cmd::sb_roll
    ),
    cmd!(
        EDIT,
        "storyboard.slip",
        "Slip Clip",
        "Storyboard",
        None,
        "{clip: number, seconds?: number | to?: number} → {in, moved, video, limited, message} (change where in its video a clip starts, by seconds, signed, or to a time in the video, without moving the clip or changing its length; it can't start before the video or so late the video runs out before the clip ends; video clips only; FilmCraft's slip; one undo step)",
        crate::cut_cmd::sb_slip
    ),
    cmd!(
        EDIT,
        "storyboard.split",
        "Split Clip",
        "Storyboard",
        // The Strip's Ctrl+K supplies `at` from the playhead.
        Some("Ctrl+K"),
        "{at: number, clip?: number} (split the clip under `at`, seconds in the Cut, into two: the first half keeps its in-transition, notes and overlay text; the second is the same shot with the original's out-transition; both keep half a second at least; title cards aren't split; FilmCraft's razor; one undo step)",
        crate::cut_cmd::sb_split
    ),
    cmd!(
        APP,
        "storyboard.listenVolume",
        "Listening Volume",
        "Storyboard",
        None,
        "{volume: 0..1} → {volume} (how loud the Cut plays while editing; saved; the exported video doesn't use it — the song's level in the mix is storyboard.trackLevel)",
        crate::track_cmd::sb_listen_volume
    ),
    cmd!(
        SAVE,
        "storyboard.saveDesign",
        "Save Design Edit into Template",
        "Storyboard",
        None,
        "{theme: pack theme id, role, dryRun?: bool} → {theme, role, path, from, dryRun, message} (writes the design's edit copy into its .ectemplate, atomically, keeping the template's other entries, so a shared or imported pack carries the edit; only while the edit copy is the one drawing)",
        crate::theme_cmd::sb_save_design
    ),
    cmd!(
        EDIT_IN_APP,
        "storyboard.editDesign",
        "Edit Design in EffectCraft",
        "Storyboard",
        None,
        "{theme: pack theme id, role: card|banner|…, dryRun?: bool} → {theme, role, path, created, program, dryRun, message} (opens the pack design's edit copy, designs/<name>.ecproj, in EffectCraft; writes it from the template first if it isn't there, atomically, never over an existing one; while it's newer than the template, loading uses it — a save shows on the next storyboard.themes {reload: true, ifChanged: true}; storyboard.saveDesign keeps it in the template)",
        crate::theme_cmd::sb_edit_design
    ),
    cmd!(
        SAVE,
        "storyboard.importTheme",
        "Import Theme",
        "File",
        None,
        "{path: .theme.json file | theme pack folder, replace?: bool, dryRun?: bool} → {id, name, kind: file|pack, to, files, warnings, dryRun, message} (copies the theme file, and a pack's theme.json and the designs and assets it lists that pass, into <working>/Themes — nothing else from the folder; read with the same checks as loading; a theme already loaded under that id only with `replace`; then loads it)",
        crate::theme_cmd::sb_import_theme
    ),
    cmd!(
        EDIT,
        "storyboard.frame",
        "Frame Setup",
        "File",
        None,
        "{preset?: string, width?: number, height?: number, fps?: number, fill?: \"vertical\"|\"horizontal\", snap?: \"center\"|\"top\"|\"bottom\"|\"left\"|\"right\"} → {width, height, fps, ratio, vertical, fill, snap, preset, changed, message} (the Cut's frame: a film or social preset, or a size and rate by hand — sides even, 16 to 8192 px; fps 24, 25, 30, 50 or 60 — and how a picture of another shape is cropped into it; {} reports it; one undo step)",
        crate::frame_cmd::sb_frame
    ),
    cmd!(
        EDIT,
        "storyboard.layout",
        "Stage Layout",
        "Storyboard",
        None,
        "{kind?: \"full\"|\"split\", stack?: boolean, share?: 50|60|70} → {kind, stack, share, label, changed, message} (the stage's layout theme: the whole frame, or split in two regions — stacked or side by side, A taking share per cent — each clip cropped into its region and the other region holding its last clip; title cards take the whole frame; one undo step)",
        crate::frame_cmd::sb_layout
    ),
    cmd!(
        EDIT,
        "storyboard.region",
        "Clip Region",
        "Storyboard",
        None,
        "{clip: number | clips: number[], region: \"a\"|\"b\"} → {region, clips, changed, message} (which region of a split stage the clips play in — A is top or left; title cards are left as they are; one undo step)",
        crate::frame_cmd::sb_region
    ),
    cmd!(
        APP,
        "storyboard.defaultFrame",
        "Default Frame",
        "Storyboard",
        None,
        "{preset?, width?, height?, fps?, fill?, snap?} | {fromBoard: true} | {reset: true} → {width, height, fps, ratio, vertical, fill, snap, preset, changed, message} (the frame new storyboards start with, kept in prefs; set like storyboard.frame, copied from the open storyboard, or reset to 1920 × 1080 at 24; {} reports it; storyboard.new and storyboard.generate also take a `frame` of their own)",
        crate::frame_cmd::sb_default_frame
    ),
    cmd!(
        READ,
        "storyboard.framePresets",
        "Frame Presets",
        "Storyboard",
        None,
        "{} → {presets: [{id, group, name, for, width, height, fps, ratio, fill}], rates, sides, fills, snaps} (the film, square and social frames storyboard.frame offers)",
        crate::frame_cmd::sb_frame_presets
    ),
    cmd!(
        EDIT,
        "storyboard.fade",
        "Section Fade",
        "Storyboard",
        None,
        "{section: number, in?: seconds, out?: seconds} → {section, name, in, out, message} (the music fades in from silence at a song section's start and out to silence by its end; section is its index from 0; a side left out keeps its fade, 0 removes it; the two together fit in the section; playback and the export use them; one undo step)",
        crate::inset_cmd::sb_fade
    ),
    cmd!(
        EDIT,
        "storyboard.volume",
        "Volume Line",
        "Storyboard",
        None,
        "{points: [[seconds, dB], …]} → {points, message} (the song's volume line on the Cut: straight lines in dB between points, held before the first and after the last; -60 dB is silence, +6 the top; [] clears it back to the song level; playback and the export use it; one undo step)",
        crate::inset_cmd::sb_volume
    ),
    cmd!(
        EDIT,
        "storyboard.titleLevel",
        "Title Level",
        "Storyboard",
        None,
        "{db: integer} → {db, message} (how far the music dips under title cards, -30..=0 dB, default -6, 0 = no dip; it eases down after the card starts and is back to full by the first shot; playback, the Start preview and the export use it; one undo step)",
        crate::inset_cmd::sb_title_level
    ),
    cmd!(
        EDIT,
        "storyboard.trackLevel",
        "Song Level",
        "Storyboard",
        None,
        "{db: integer} → {db, message} (the song's level in the Cut's mix, -30..=6 dB, 0 = as the file is; playback and the exported video both use it; one undo step)",
        crate::inset_cmd::sb_track_level
    ),
    cmd!(
        APP,
        "storyboard.zoom",
        "Zoom Strip",
        "View",
        None,
        "{zoom?: 0.25..16 | by?: factor} → {zoom, message} (the Strip's zoom, 1 = 44 pt a second; Ctrl+wheel over the Strip zooms around the pointer)",
        crate::cut_cmd::sb_zoom
    ),
    cmd!(
        APP_STEP,
        "storyboard.safeZones",
        "Safe Zones",
        "View",
        None,
        "{on?: bool} → {on, message} (the Viewer's guides: on a vertical frame where Reels, TikTok and Shorts put their buttons and words, else title-safe 90 %; never exported; no `on` toggles; remembered)",
        crate::cut_cmd::sb_safe_zones
    ),
    cmd!(
        APP_STEP,
        "storyboard.snapping",
        "Snapping",
        "View",
        Some("S"),
        "{on?: bool} → {on, message} (cut tools snap to cuts, the playhead, song sections, bars and beats within 9 pt on screen; no `on` toggles; remembered; Shift while dragging is a free drag)",
        crate::cut_cmd::sb_snapping
    ),
    cmd!(
        EDIT,
        "storyboard.inset",
        "Section Inset",
        "Storyboard",
        None,
        "{scene: number, asset?: path | null, kind?: video | graphic (else by extension), corner?: topLeft | topRight | bottomLeft | bottomRight, size?: small | medium | large, mixAudio?: bool, swap?: bool, musicDb?: -40..=0, voiceDb?: -24..=12, note?: text | null, seconds?: number, fit?: bool} (a section's inset lane over its shots; omitted fields keep their value; `seconds` stretches the section's shots to the recording, else a new video's own length does (`fit`, default; MP4 / MOV); one undo step)",
        crate::inset_cmd::sb_inset
    ),
    cmd!(
        EDIT,
        "storyboard.voiceover",
        "Voiceover",
        "Storyboard",
        None,
        "{asset?: path | null, musicDb?: -40..=0, voiceDb?: -24..=12} (a narration under the whole Cut from the top; the song ducks to musicDb while it speaks; null removes it; one undo step)",
        crate::inset_cmd::sb_voiceover
    ),
    cmd!(
        EDIT,
        "storyboard.insetClear",
        "Clear Section Inset",
        "Storyboard",
        None,
        "{scene: number, remove?: bool} (empty the slot, or drop the lane with `remove`; one undo step)",
        crate::inset_cmd::sb_inset_clear
    ),
    cmd!(
        EDIT,
        "storyboard.recut",
        "Re-cut to Track",
        "Storyboard",
        None,
        "{bpm?: 20..400, seconds?, keepTitleCards?: bool} (defaults: the current track)",
        storyboard::sb_recut
    ),
    cmd!(
        EDIT,
        "storyboard.autofill",
        "Auto-fill Rest",
        "Storyboard",
        None,
        "{assets?: [path]} (default: the open folder's files; unused ones first, then repeats)",
        storyboard::sb_autofill
    ),
    cmd!(
        EDIT,
        "storyboard.clear",
        "Clear Shots",
        "Storyboard",
        None,
        "{} (every clip's assets; undoable)",
        storyboard::sb_clear
    ),
    cmd!(
        APP,
        "storyboard.play",
        "Watch your Cut",
        "Storyboard",
        Some("Space"),
        "{from?: seconds} (from the end starts over)",
        storyboard::sb_play
    ),
    cmd!(
        APP,
        "storyboard.pause",
        "Pause",
        "Storyboard",
        Some("Space"),
        "{at?: seconds} (where the playhead stopped)",
        storyboard::sb_pause
    ),
    cmd!(APP, "storyboard.seek", "Seek", "Storyboard", None, "{seconds}", storyboard::sb_seek),
    cmd!(APP_STEP, "storyboard.undo", "Undo", "Storyboard", Some("Ctrl+Z"), "{}", storyboard::sb_undo),
    cmd!(APP_STEP, "storyboard.redo", "Redo", "Storyboard", Some("Ctrl+Y"), "{}", storyboard::sb_redo),
    cmd!(READ, "storyboard.state", "Storyboard State", "Help", None, "{}", storyboard::sb_state),
    // App
    cmd!(READ, "app.state", "State", "Help", None, "{}", |s, _| Ok(state_json(s))),
    cmd!(READ, "app.commands", "Commands", "Help", None, "{}", |s, _| Ok(s.command_infos())),
    cmd!(
        READ,
        "app.openInTargets",
        "Open In Targets",
        "Help",
        None,
        "{paths?: [path]} (default: selection) → apps that open all of them, installed or not",
        open_in_targets
    ),
];

/// Every command, in menu order.
pub fn commands() -> &'static [CommandSpec] {
    COMMANDS
}

/// Look a command up by id.
pub fn find(id: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|c| c.id == id)
}

// ---- parameter helpers ------------------------------------------------------------------

fn str_param<'a>(params: &'a Value, key: &str) -> Option<&'a str> {
    params.get(key).and_then(Value::as_str)
}

fn need_str<'a>(params: &'a Value, key: &str) -> Result<&'a str, CmdError> {
    str_param(params, key).ok_or_else(|| CmdError::BadParams(format!("need `{key}` (string)")))
}

fn need_bool(params: &Value, key: &str) -> Result<bool, CmdError> {
    params.get(key).and_then(Value::as_bool).ok_or_else(|| CmdError::BadParams(format!("need `{key}` (true/false)")))
}

/// `path` param, or the focused item, or (for some commands) the current folder.
fn target_path(s: &Session, params: &Value, fallback_to_folder: bool) -> Result<PathBuf, CmdError> {
    if let Some(p) = str_param(params, "path") {
        return Ok(PathBuf::from(p));
    }
    if let Some(f) = s.selection.focus() {
        return Ok(f.to_path_buf());
    }
    match (fallback_to_folder, s.location.path()) {
        (true, Some(p)) => Ok(p.to_path_buf()),
        _ => Err(CmdError::BadParams("need `path`, or a focused item".into())),
    }
}

// ---- handlers ----------------------------------------------------------------------------

fn nav_open(s: &mut Session, p: &Value) -> CmdResult {
    let raw = need_str(p, "path")?;
    let cleaned = clean_user_path(raw, cfg!(windows));
    if cleaned.is_empty() {
        return Err(CmdError::BadParams("`path` is empty".into()));
    }
    // Relative paths resolve against the process's working directory, once, here, so the
    // session never holds a relative folder. Paths that already start at a root are kept as
    // typed: on Windows `\Users` (root of the current drive) is valid, and `std::path::absolute`
    // would turn it, and every Unix-style test path, into `C:\Users`.
    let cleaned = PathBuf::from(cleaned);
    let path = if cleaned.has_root() {
        cleaned
    } else {
        std::path::absolute(&cleaned).map_err(|e| CmdError::BadParams(format!("bad path `{raw}`: {e}")))?
    };
    s.go(Location::Folder(path))
}

fn nav_known(s: &mut Session, p: &Value) -> CmdResult {
    let which = match need_str(p, "folder")? {
        "home" => KnownFolder::Home,
        "desktop" => KnownFolder::Desktop,
        "documents" => KnownFolder::Documents,
        "downloads" => KnownFolder::Downloads,
        "pictures" => KnownFolder::Pictures,
        "videos" => KnownFolder::Videos,
        other => return Err(CmdError::BadParams(format!("unknown folder `{other}`"))),
    };
    let path =
        s.services.known_folder(which).ok_or_else(|| CmdError::Unavailable(format!("no {} folder", which.label())))?;
    s.go(Location::Folder(path))
}

fn nav_back(s: &mut Session, _: &Value) -> CmdResult {
    let target = s.back.last().cloned().ok_or_else(|| CmdError::Unavailable("nothing to go back to".into()))?;
    s.load(&target)?;
    s.back.pop();
    let current = std::mem::replace(&mut s.location, target);
    focus_child(s, &current);
    s.forward.push(current);
    Ok(s.location_json())
}

fn nav_forward(s: &mut Session, _: &Value) -> CmdResult {
    let target = s.forward.last().cloned().ok_or_else(|| CmdError::Unavailable("nothing to go forward to".into()))?;
    s.load(&target)?;
    s.forward.pop();
    let current = std::mem::replace(&mut s.location, target);
    focus_child(s, &current);
    s.back.push(current);
    Ok(s.location_json())
}

fn nav_up(s: &mut Session, _: &Value) -> CmdResult {
    let target = match s.location.path() {
        None => return Err(CmdError::Unavailable("already at Computer".into())),
        Some(path) => path.parent().map_or(Location::Computer, |p| Location::Folder(p.to_path_buf())),
    };
    let child = s.location.clone();
    let result = s.go(target)?;
    focus_child(s, &child);
    Ok(result)
}

/// After moving to a parent (up, or back out of a sub-folder), focus the folder we came from,
/// like a file manager does. No-op if it isn't in the new listing.
fn focus_child(s: &mut Session, came_from: &Location) {
    if let Some(path) = came_from.path().filter(|p| s.item_paths.iter().any(|i| i == p)) {
        s.selection.click(path, ClickMode::Replace, &s.item_paths);
    }
}

/// My Folders as `{favorites, pins: [{path, shared}]}`.
fn pins_json(s: &Session) -> Value {
    let pins: Vec<Value> =
        s.favorites.iter().map(|f| json!({ "path": lossy(f), "shared": s.pin_shared(f).unwrap_or(true) })).collect();
    json!({ "favorites": lossy_all(&s.favorites), "pins": pins })
}

fn fav_add(s: &mut Session, p: &Value) -> CmdResult {
    let path = match str_param(p, "path") {
        Some(p) => PathBuf::from(p),
        None => s.location.path().map(Path::to_path_buf).ok_or_else(|| CmdError::BadParams("need `path`".into()))?,
    };
    if !path.has_root() {
        return Err(CmdError::BadParams("`path` must be a full path".into()));
    }
    let scope = crate::places::scope_param(p, crate::places::PinScope::All)?;
    let entry = s.services.entry(&path)?;
    if entry.kind != EntryKind::Dir {
        return Err(CmdError::BadParams("favorites are folders".into()));
    }
    s.edit_pins(|pins| crate::places::pin(pins, path, scope))?;
    Ok(pins_json(s))
}

fn fav_remove(s: &mut Session, p: &Value) -> CmdResult {
    let path = PathBuf::from(need_str(p, "path")?);
    s.edit_pins(|pins| crate::places::unpin(pins, &path))?;
    Ok(pins_json(s))
}

fn recent_remove(s: &mut Session, p: &Value) -> CmdResult {
    let changed = if p.get("all").and_then(Value::as_bool) == Some(true) {
        let any = !s.recent().is_empty();
        s.recent.clear();
        any
    } else {
        let path = PathBuf::from(need_str(p, "path")?);
        s.forget_recent(&path)
    };
    Ok(json!({ "recent": lossy_all(s.recent()), "changed": changed }))
}

fn place_hide(s: &mut Session, p: &Value) -> CmdResult {
    let changed = if p.get("showAll").and_then(Value::as_bool) == Some(true) {
        s.show_all_places() > 0
    } else {
        let path = PathBuf::from(need_str(p, "path")?);
        let hidden = match p.get("hidden") {
            None | Some(Value::Null) => true,
            Some(v) => v.as_bool().ok_or_else(|| CmdError::BadParams("`hidden` must be true or false".into()))?,
        };
        s.set_place_hidden(&path, hidden)
    };
    let places: Vec<Value> = s.system_places().iter().map(|(n, p)| json!({ "name": n, "path": lossy(p) })).collect();
    Ok(json!({ "places": places, "hidden": lossy_all(s.hidden_places()), "changed": changed }))
}

fn fav_scope(s: &mut Session, p: &Value) -> CmdResult {
    let path = PathBuf::from(need_str(p, "path")?);
    if p.get("scope").is_none_or(Value::is_null) {
        return Err(CmdError::BadParams("need `scope`: all or app".into()));
    }
    let scope = crate::places::scope_param(p, crate::places::PinScope::All)?;
    if s.pin_shared(&path).is_none() {
        return Err(CmdError::BadParams("that folder isn't in My Folders".into()));
    }
    s.edit_pins(|pins| {
        crate::places::set_scope(pins, &path, scope);
    })?;
    Ok(pins_json(s))
}

fn view_mode(s: &mut Session, p: &Value) -> CmdResult {
    s.view.mode = match need_str(p, "mode")? {
        "grid" => ViewMode::Grid,
        "list" => ViewMode::List,
        other => return Err(CmdError::BadParams(format!("unknown mode `{other}`"))),
    };
    Ok(json!({ "view": s.view }))
}

fn view_thumb_size(s: &mut Session, p: &Value) -> CmdResult {
    let px = p.get("px").and_then(Value::as_u64).ok_or_else(|| CmdError::BadParams("need `px` (number)".into()))?;
    s.view.thumb_size = u32::try_from(px).unwrap_or(u32::MAX).clamp(THUMB_SIZE_RANGE.0, THUMB_SIZE_RANGE.1);
    Ok(json!({ "view": s.view }))
}

fn view_sort(s: &mut Session, p: &Value) -> CmdResult {
    let by = need_str(p, "by")?;
    s.view.sort = SortKey::parse(by).ok_or_else(|| CmdError::BadParams(format!("unknown sort `{by}`")))?;
    if let Some(asc) = p.get("ascending").and_then(Value::as_bool) {
        s.view.ascending = asc;
    }
    s.resort();
    Ok(json!({ "view": s.view }))
}

fn view_hidden(s: &mut Session, p: &Value) -> CmdResult {
    s.view.show_hidden = need_bool(p, "show")?;
    s.refresh()
}

fn view_theme(s: &mut Session, p: &Value) -> CmdResult {
    let mode = need_str(p, "mode")?;
    s.view.theme = ThemeMode::parse(mode).ok_or_else(|| CmdError::BadParams(format!("unknown theme `{mode}`")))?;
    Ok(json!({ "view": s.view }))
}

/// `view.model`: every field optional; a bad value refuses the whole call and changes nothing.
fn view_model(s: &mut Session, p: &Value) -> CmdResult {
    let mut next = s.model;
    if let Some(v) = p.get("turntable") {
        next.turntable = v.as_bool().ok_or_else(|| CmdError::BadParams("`turntable` must be true/false".into()))?;
    }
    if let Some(v) = p.get("mode") {
        let text = v.as_str().unwrap_or_default();
        next.mode =
            crate::ModelDisplay::parse(text).ok_or_else(|| CmdError::BadParams(format!("unknown mode `{text}`")))?;
    }
    if let Some(v) = p.get("background") {
        let text = v.as_str().unwrap_or_default();
        next.background = crate::ModelBackground::parse(text)
            .ok_or_else(|| CmdError::BadParams(format!("unknown background `{text}`")))?;
    }
    if let Some(v) = p.get("exposure") {
        let (lo, hi) = crate::prefs::EXPOSURE_RANGE;
        let e = v.as_u64().filter(|e| (u64::from(lo)..=u64::from(hi)).contains(e));
        next.exposure =
            e.map(|e| e as u16).ok_or_else(|| CmdError::BadParams(format!("`exposure` must be {lo}..{hi}")))?;
    }
    s.model = next;
    Ok(json!({ "model": s.model }))
}

/// The message shown when HEIC is asked for in a build without the decoder.
pub const NO_HEIC_BUILD: &str = "this build has no HEIC support; rebuild with --features heic";

fn formats_heic(s: &mut Session, p: &Value) -> CmdResult {
    let enabled = need_bool(p, "enabled")?;
    if enabled && !assetcraft_thumbs::HEIC_BUILT {
        return Err(CmdError::Unavailable(NO_HEIC_BUILD.into()));
    }
    s.formats.heic = enabled;
    Ok(formats_json(s))
}

fn formats_json(s: &Session) -> Value {
    json!({ "heic": s.formats.heic, "heic_built": assetcraft_thumbs::HEIC_BUILT, "heic_active": s.decode_options().heic })
}

fn view_preview(s: &mut Session, p: &Value) -> CmdResult {
    let open = p.get("open").and_then(Value::as_bool).unwrap_or(!s.preview_open);
    if open && s.selection.focus().is_none() {
        return Err(CmdError::Unavailable("nothing focused to preview".into()));
    }
    s.preview_open = open;
    Ok(json!({ "preview": s.preview_open, "focus": s.selection.focus() }))
}

fn view_panels(s: &mut Session, p: &Value) -> CmdResult {
    let layout = p.get("layout").ok_or_else(|| CmdError::BadParams("need `layout` (object or null)".into()))?;
    if layout.is_null() {
        s.panels = None;
    } else if panels_json_ok(layout) {
        s.panels = Some(layout.clone());
    } else {
        return Err(CmdError::BadParams("`layout` must be an object under 64 KiB".into()));
    }
    Ok(json!({ "panels": s.panels }))
}

fn select_click(s: &mut Session, p: &Value) -> CmdResult {
    let path = PathBuf::from(need_str(p, "path")?);
    let mode = match str_param(p, "mode").unwrap_or("replace") {
        "replace" => ClickMode::Replace,
        "toggle" => ClickMode::Toggle,
        "range" => ClickMode::Range,
        other => return Err(CmdError::BadParams(format!("unknown mode `{other}`"))),
    };
    s.selection.click(&path, mode, &s.item_paths);
    Ok(selection_json(s))
}

fn select_set(s: &mut Session, p: &Value) -> CmdResult {
    let paths: Vec<PathBuf> = p
        .get("paths")
        .and_then(Value::as_array)
        .ok_or_else(|| CmdError::BadParams("need `paths` (list)".into()))?
        .iter()
        .filter_map(Value::as_str)
        .map(PathBuf::from)
        .collect();
    s.selection.set(&paths, &s.item_paths);
    Ok(selection_json(s))
}

fn select_move(s: &mut Session, p: &Value) -> CmdResult {
    let delta =
        p.get("delta").and_then(Value::as_i64).ok_or_else(|| CmdError::BadParams("need `delta` (integer)".into()))?;
    let extend = p.get("extend").and_then(Value::as_bool).unwrap_or(false);
    s.selection.move_focus(delta, extend, &s.item_paths);
    // The full-window preview follows the focus; it closes if nothing is focused.
    s.preview_open &= s.selection.focus().is_some();
    Ok(selection_json(s))
}

/// Enter / double-click / File → Open. Programs, scripts and shortcuts are shown in the file
/// manager instead of run (Paul's decision, 2026-10-13); `file.run` runs them.
fn file_open(s: &mut Session, p: &Value) -> CmdResult {
    let path = target_path(s, p, false)?;
    if s.is_program(&path) {
        s.launcher.reveal(&path).map_err(CmdError::Unavailable)?;
        let name = assetcraft_fs::display_name(&path);
        return Ok(json!({
            "revealed": lossy(&path),
            "program": true,
            "message": format!("Revealed {name} (programs aren't run on Enter; use Shift+Enter)"),
        }));
    }
    file_run(s, p)
}

/// Shift+Enter / File → Run…: open anything in its default app, programs included.
fn file_run(s: &mut Session, p: &Value) -> CmdResult {
    let path = target_path(s, p, false)?;
    let entry = s.services.entry(&path)?;
    if entry.kind == EntryKind::Dir && !s.is_program(&path) {
        return s.go(Location::Folder(path));
    }
    s.launcher.open(&path).map_err(CmdError::Unavailable)?;
    Ok(json!({ "opened": lossy(&path) }))
}

/// `paths` param, or the selection.
pub(crate) fn paths_param(s: &Session, params: &Value) -> Result<Vec<PathBuf>, CmdError> {
    match params.get("paths") {
        None => Ok(s.selected_paths()),
        Some(list) => list
            .as_array()
            .ok_or_else(|| CmdError::BadParams("`paths` must be a list of strings".into()))?
            .iter()
            .map(|v| v.as_str().map(PathBuf::from).ok_or_else(|| CmdError::BadParams("`paths` must be strings".into())))
            .collect(),
    }
}

/// File → Open In ▸ <app>: hand the files to an installed sibling app.
fn file_open_in(s: &mut Session, p: &Value) -> CmdResult {
    use crate::open_in::{MAX_OPEN_IN_CHARS, MAX_OPEN_IN_FILES};
    let id = need_str(p, "app")?;
    let app = crate::find_app(id).ok_or_else(|| CmdError::BadParams(format!("unknown app `{id}`")))?;
    let paths = paths_param(s, p)?;
    if paths.is_empty() {
        return Err(CmdError::BadParams("nothing selected to open".into()));
    }
    if paths.len() > MAX_OPEN_IN_FILES {
        return Err(CmdError::Unavailable(format!("{} opens at most {MAX_OPEN_IN_FILES} files at once", app.label)));
    }
    let mut chars = 0;
    for path in &paths {
        // Most siblings read their arguments with `std::env::args()`, which stops on
        // non-Unicode text, and a relative path would resolve against their working folder.
        let text = path.to_str().ok_or_else(|| CmdError::BadParams(format!("not valid Unicode: {}", lossy(path))))?;
        // `has_root`, not `is_absolute`: listing paths always have one, and a rooted path can
        // never start with `-`, so no sibling mistakes it for an option.
        if !path.has_root() {
            return Err(CmdError::BadParams(format!("not a full path: {text}")));
        }
        chars += text.len() + 3;
        let entry = s.services.entry(path)?;
        let ok = match entry.kind {
            EntryKind::File => app.opens_extension(path),
            EntryKind::Dir => app.folders,
            _ => false,
        };
        if !ok {
            return Err(CmdError::BadParams(format!("{} doesn't open {}", app.label, entry.name)));
        }
    }
    if chars > MAX_OPEN_IN_CHARS {
        return Err(CmdError::Unavailable("too many files for one command line; select fewer".into()));
    }
    let program = s.app_program(app.id).map(Path::to_path_buf).ok_or_else(|| {
        CmdError::Unavailable(format!(
            "{} isn't installed (or set {} to its program, then press F5)",
            app.label,
            app.env_var()
        ))
    })?;
    s.launcher.spawn(&program, &app.argv(&paths)).map_err(CmdError::Unavailable)?;
    let n = paths.len();
    let what = if n == 1 {
        paths.first().map(|p| assetcraft_fs::display_name(p)).unwrap_or_default()
    } else {
        format!("{n} items")
    };
    Ok(json!({
        "app": app.id,
        "program": lossy(&program),
        "opened": lossy_all(&paths),
        "message": format!("Opened {what} in {}", app.label),
    }))
}

fn open_in_targets(s: &mut Session, p: &Value) -> CmdResult {
    let paths = paths_param(s, p)?;
    Ok(Value::Array(
        s.open_in_targets(&paths)
            .iter()
            .map(|t| json!({ "app": t.app.id, "label": t.app.label, "installed": t.installed(), "program": t.program.as_deref().map(lossy) }))
            .collect(),
    ))
}

fn file_reveal(s: &mut Session, p: &Value) -> CmdResult {
    let path = target_path(s, p, true)?;
    s.launcher.reveal(&path).map_err(CmdError::Unavailable)?;
    Ok(json!({ "revealed": lossy(&path) }))
}

fn item_probe(s: &mut Session, p: &Value) -> CmdResult {
    let path = PathBuf::from(need_str(p, "path")?);
    let probe = s.probe(&path)?;
    Ok(json!({
        "path": lossy(&probe.path),
        "name": probe.name,
        "format": probe.format.label(),
        "category": format!("{:?}", probe.category()),
        "width": probe.dimensions.map(|d| d.width),
        "height": probe.dimensions.map(|d| d.height),
        "size": probe.size,
        "modified": probe.modified.and_then(unix_secs),
        "created": probe.created.and_then(unix_secs),
        "status": format!("{:?}", probe.status),
        "unreadable": probe.is_unreadable(),
        "extension_mismatch": probe.extension_mismatch(),
    }))
}

fn cache_clear(s: &mut Session, _: &Value) -> CmdResult {
    let cache = s.thumb_cache.as_ref().ok_or_else(|| CmdError::Unavailable("no thumbnail cache".into()))?;
    if !cache.clear_in_background() {
        return Err(CmdError::Unavailable("the thumbnail cache is busy; try again in a moment".into()));
    }
    Ok(json!({ "clearing": lossy(cache.dir()) }))
}

fn cache_json(s: &Session) -> Value {
    match &s.thumb_cache {
        None => Value::Null,
        Some(c) => json!({ "dir": lossy(c.dir()), "bytes": c.size_known(), "budget": c.budget(), "busy": c.is_busy() }),
    }
}

// ---- JSON views --------------------------------------------------------------------------

fn unix_secs(t: std::time::SystemTime) -> Option<u64> {
    t.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
}

/// Paths in command results. `json!` would panic serializing a non-UTF-8 `Path`, and file
/// names on disk are hostile input, so results carry lossy strings instead.
fn lossy(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn lossy_all(paths: &[PathBuf]) -> Vec<String> {
    paths.iter().map(|p| lossy(p)).collect()
}

fn selection_json(s: &Session) -> Value {
    json!({ "selected": lossy_all(&s.selected_paths()), "focus": s.selection.focus().map(lossy) })
}

pub(crate) fn state_json(s: &Session) -> Value {
    json!({
        "location": s.location.path().map(lossy),
        "label": s.location.label(),
        "can_back": s.can_back(),
        "can_forward": s.can_forward(),
        "can_up": s.can_up(),
        "truncated": s.truncated,
        "skipped": s.skipped,
        "view": s.view,
        "favorites": lossy_all(&s.favorites),
        "recent": lossy_all(&s.recent),
        "selected": lossy_all(&s.selected_paths()),
        "focus": s.selection.focus().map(lossy),
        "mode": s.mode().as_str(),
        "preview": s.preview_open,
        "thumb_cache": cache_json(s),
        "formats": formats_json(s),
        "model": s.model,
        "apps": s.installed_apps().iter().map(|(id, p)| json!({ "app": id, "program": lossy(p) })).collect::<Vec<_>>(),
        "items": s.items.iter().map(|e| json!({
            "name": e.name,
            "path": lossy(&e.path),
            "kind": format!("{:?}", e.kind),
            "size": e.size,
            "modified": e.modified.and_then(unix_secs),
            "created": e.created.and_then(unix_secs),
        })).collect::<Vec<_>>(),
    })
}
