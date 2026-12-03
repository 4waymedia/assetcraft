//! `storyboard.generate` and `storyboard.cueMaps`: a storyboard from a track's cue map.
//!
//! The cue map (`<track>.cuemap.json`, docs/track-analysis.md §5) is read through `Services` with a
//! size cap and validated as hostile input; generation itself is pure (`assetcraft-storyboard`
//! `generate`). The audio file is expected next to the cue map (`track.file`); it isn't opened
//! here. The last generation's inputs are kept so the UI can regenerate with another pacing or
//! length (`generatedFrom` in `storyboard.state`).

use crate::storyboard::{Mode, Transport};
use crate::{CmdError, CmdResult, Session};
use assetcraft_storyboard::cuemap::MAX_CUEMAP_BYTES;
use assetcraft_storyboard::{CueMap, FitMode, GenerateOptions, Pacing, RecutOptions, generate, next_empty};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// File-name suffix of a cue map.
pub const CUEMAP_SUFFIX: &str = ".cuemap.json";

/// Lengths offered for generation, in seconds (`None` = the whole track).
pub const LENGTHS: [Option<u32>; 5] = [None, Some(30), Some(60), Some(90), Some(120)];

/// What the last generation was made from.
#[derive(Debug, Clone, PartialEq)]
pub struct GeneratedFrom {
    /// The cue map file.
    pub cue_map: PathBuf,
    /// The pacing profile.
    pub pacing: Pacing,
    /// The target length (`None` = whole track).
    pub seconds: Option<u32>,
    /// Lengths the cue map can fit to (whole track included as `None`).
    pub lengths: Vec<Option<u32>>,
    /// Tone (`density`, 1 = the profile as designed).
    pub density: f32,
    /// Shape overrides (titles, tighten, end card, transition, overlays).
    pub shape: assetcraft_storyboard::Shape,
}

impl Session {
    /// Cue maps in the open folder (from the listing; nothing is read).
    pub fn cue_maps(&self) -> Vec<PathBuf> {
        self.items
            .iter()
            .filter(|e| e.kind == assetcraft_fs::EntryKind::File && e.name.to_lowercase().ends_with(CUEMAP_SUFFIX))
            .map(|e| e.path.clone())
            .collect()
    }

    /// What the open storyboard was generated from, if it was.
    pub fn generated_from(&self) -> Option<&GeneratedFrom> {
        self.boards.generated.as_ref()
    }
}

/// Display name for a cue map path: the file name without the suffix.
pub fn cue_map_label(path: &Path) -> String {
    let name = assetcraft_fs::display_name(path);
    match name.to_lowercase().rfind(CUEMAP_SUFFIX) {
        Some(i) => name[..i].to_string(),
        None => name.to_string(),
    }
}

pub(crate) fn sb_cue_maps(s: &mut Session, _: &Value) -> CmdResult {
    let maps: Vec<Value> =
        s.cue_maps().iter().map(|p| json!({ "path": p.to_string_lossy(), "label": cue_map_label(p) })).collect();
    Ok(json!({ "cueMaps": maps }))
}

/// The `cueMap` param: a full path.
pub(crate) fn cue_map_param(p: &Value) -> Result<PathBuf, CmdError> {
    let path = match p.get("cueMap").and_then(Value::as_str).map(str::trim) {
        Some(x) if !x.is_empty() && x.len() <= 4096 => PathBuf::from(x),
        _ => return Err(CmdError::BadParams("need `cueMap` (path to a .cuemap.json)".into())),
    };
    // `has_root`, not `is_absolute` (as `file.openIn`): listing paths always have one, and
    // Windows calls `\music\x` rooted but not absolute.
    if !path.has_root() {
        return Err(CmdError::BadParams("`cueMap` must be a full path".into()));
    }
    Ok(path)
}

/// The `pacing` param, defaulting to `default`.
pub(crate) fn pacing_param(p: &Value, default: Pacing) -> Result<Pacing, CmdError> {
    match p.get("pacing") {
        None => Ok(default),
        Some(v) => v
            .as_str()
            .and_then(Pacing::from_id)
            .ok_or_else(|| CmdError::BadParams("`pacing`: calm|cinematic|energetic|trailer".into())),
    }
}

/// The `seconds` param (`None` = the whole track).
pub(crate) fn seconds_param(p: &Value) -> Result<Option<u32>, CmdError> {
    match p.get("seconds") {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (5..=3600).contains(n))
            .map(Some)
            .ok_or_else(|| CmdError::BadParams("`seconds`: 5..3600, or null for the whole track".into())),
    }
}

/// The `density` param (tone: 0.5 fewer, longer shots … 2 more, shorter), defaulting to `default`.
pub(crate) fn density_param(p: &Value, default: f32) -> Result<f32, CmdError> {
    match p.get("density") {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v
            .as_f64()
            .map(|d| d as f32)
            .filter(|d| assetcraft_storyboard::DENSITY_RANGE.contains(d))
            .ok_or_else(|| CmdError::BadParams("`density`: 0.5..2 (1 = the style as designed)".into())),
    }
}

/// The `shape` param: `{titles?: every|key|opening|none, tighten?, endCard?, transition?:
/// cut|crossfade|dip|flash, overlays?}`; missing fields keep the style's own choice.
pub(crate) fn shape_param(
    p: &Value,
    default: assetcraft_storyboard::Shape,
) -> Result<assetcraft_storyboard::Shape, CmdError> {
    match p.get("shape") {
        None | Some(Value::Null) => Ok(default),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| CmdError::BadParams(format!("`shape`: {e}"))),
    }
}

/// The `fit` param: `fade` or `edit` (default: the cue map's chosen one).
pub(crate) fn fit_mode_param(p: &Value) -> Result<Option<FitMode>, CmdError> {
    match p.get("fit").and_then(Value::as_str) {
        None => Ok(None),
        Some("fade") => Ok(Some(FitMode::Fade)),
        Some("edit") => Ok(Some(FitMode::Edit)),
        Some(_) => Err(CmdError::BadParams("`fit`: fade|edit".into())),
    }
}

/// Read and validate a cue map (size-capped, hostile input).
pub(crate) fn read_cue(s: &Session, path: &Path) -> Result<CueMap, CmdError> {
    let bytes = s.services.read_head(path, MAX_CUEMAP_BYTES + 1).map_err(CmdError::Fs)?;
    CueMap::from_json(&bytes).map_err(|e| CmdError::Unavailable(e.to_string()))
}

/// The audio file a cue map describes: `track.file` next to the cue map, or, for one the in-app
/// analyser stored, the song its `.source` names.
pub(crate) fn track_path(s: &Session, path: &Path, cue: &CueMap) -> PathBuf {
    if let Some(audio) = s.stored_audio(path, &cue.track.file) {
        return audio;
    }
    path.parent().map(|d| d.join(&cue.track.file)).unwrap_or_else(|| PathBuf::from(&cue.track.file))
}

/// Lengths a cue map can be generated at (`None` = whole track, then each fit shorter than it).
pub(crate) fn fit_lengths(cue: &CueMap) -> Vec<Option<u32>> {
    let duration_secs = cue.duration_frames / u64::from(cue.sample_rate.max(1));
    std::iter::once(None)
        .chain(
            cue.fits
                .keys()
                .filter_map(|k| k.parse::<u32>().ok())
                .filter(|k| u64::from(*k) + 2 < duration_secs)
                .map(Some),
        )
        .collect()
}

pub(crate) fn sb_generate(s: &mut Session, p: &Value) -> CmdResult {
    let path = cue_map_param(p)?;
    let pacing = pacing_param(p, s.boards.generated.as_ref().map_or(Pacing::Trailer, |g| g.pacing))?;
    let seconds = seconds_param(p)?;
    let density = density_param(p, s.boards.generated.as_ref().map_or(1.0, |g| g.density))?;
    let shape = shape_param(p, s.boards.generated.as_ref().map(|g| g.shape).unwrap_or_default())?;
    let fit_mode = fit_mode_param(p)?;
    let title_theme = crate::text_cmd::title_theme_param(s, p)?;
    let (intro, outro) = crate::template_cmd::bookends_param(s, p)?;
    let cue = read_cue(s, &path)?;
    let track_path = track_path(s, &path, &cue);
    let name = match p.get("name").and_then(Value::as_str).map(str::trim) {
        Some(n) if !n.is_empty() && n.len() <= 256 => n.to_owned(),
        Some(_) => return Err(CmdError::BadParams("`name` must be 1–256 bytes".into())),
        None => format!("{} · {}", cue.track.title, pacing.name()),
    };
    let opts = GenerateOptions {
        name,
        track_path: track_path.to_string_lossy().into_owned(),
        pacing,
        seconds,
        fit_mode,
        density,
        shape,
    };
    let (mut board, report) = generate(&cue, &opts).map_err(|e| CmdError::Unavailable(e.to_string()))?;
    // The board's shape (TF-11; Paul, 2026-12-03): the opening, the cuts as generated on the
    // song's beats, the close. The intro takes the slot up to the first cut at or after its own
    // length (its video holds its last frame for the rest); the outro and the credits take the
    // slot from the last cut that leaves them their lengths to the song's end. No re-cut, so no
    // cut moves off its beat.
    let (mut intro, outro) = (intro, outro);
    let wants_credits = p.get("credits").and_then(Value::as_bool).unwrap_or(false);
    let credits_len = if wants_credits { s.credits_template().total() } else { assetcraft_storyboard::Ticks::ZERO };
    let mut squeezed = false;
    // The song plays from 0:00 under the intro, so once it's out of the clips the rest of the
    // song runs that much earlier in them.
    let mut head = 0u64;
    if let Some(b) = intro.as_mut() {
        match board.free_head(b.duration) {
            Some(room) => {
                b.duration = room;
                head = room.0;
            }
            None => squeezed = true,
        }
    }
    let close = outro.as_ref().map_or(0, |b| b.duration.0).saturating_add(credits_len.0);
    let mut spare = 0u64;
    if !squeezed && close > 0 {
        // An end title card belongs to the close: it goes just before the outro and credits, its
        // own length kept, starting on the freed cut.
        let mut end_cards = Vec::new();
        while board.clips.len() > 1
            && board.clips.last().is_some_and(|c| c.shot_type == assetcraft_storyboard::ShotType::Ttl)
        {
            end_cards.extend(board.clips.pop());
        }
        end_cards.reverse();
        let cards = end_cards.iter().map(|c| c.duration.0).fold(0u64, u64::saturating_add);
        let song = board.track.as_ref().map_or(0, |t| t.duration.0).saturating_sub(head);
        let song_end = assetcraft_storyboard::Ticks(song.max(board.total().0));
        match board.free_tail(assetcraft_storyboard::Ticks(close.saturating_add(cards)), song_end) {
            Some(room) => spare = room.0.saturating_sub(close.saturating_add(cards)),
            None => squeezed = true,
        }
        // The cut out of the end card goes on a beat too: the next one when the spare reaches it,
        // else the one before (the credits take what the card gives up).
        if !squeezed
            && !end_cards.is_empty()
            && let Some(track) = board.track.as_ref()
        {
            let card_start =
                board.total().0.saturating_add(cards).saturating_sub(end_cards.last().map_or(0, |c| c.duration.0));
            let end = board.total().0.saturating_add(cards);
            let half = track.bpm.beat().0 / 2;
            let next = track.beat_grid.iter().map(|g| g.0).find(|g| *g >= end).filter(|g| g - end <= spare);
            let before = track.beat_grid.iter().rev().map(|g| g.0).find(|g| *g <= end && *g >= card_start + half);
            if let Some(last) = end_cards.last_mut() {
                if let Some(next) = next {
                    last.duration = assetcraft_storyboard::Ticks(last.duration.0 + (next - end));
                    spare -= next - end;
                } else if let Some(before) = before {
                    last.duration = assetcraft_storyboard::Ticks(last.duration.0 - (end - before));
                    spare += end - before;
                }
            }
        }
        board.clips.extend(end_cards);
    }
    // The intro and outro (TP5d) first, so the credits follow the outro.
    let bookends = board.add_bookends(intro, outro);
    let credits = crate::template_cmd::append_credits_if(s, p, &mut board, title_theme);
    // The close runs to the song's end: its last clip takes what the last cut left over.
    if let Some(last) = board.clips.last_mut() {
        last.duration = assetcraft_storyboard::Ticks(last.duration.0.saturating_add(spare));
    }
    if squeezed
        && (credits > 0 || !bookends.is_empty())
        && let Some(track) = board.track.clone()
    {
        // A Cut too short to give the opening or close its slot: the clips make room by a re-cut
        // (their own lengths kept for the intro and outro), so the Cut still ends with the song.
        let fit = assetcraft_storyboard::recut(
            &board,
            track.bpm,
            track.duration,
            RecutOptions { keep_title_cards: true, keep: bookends.clone() },
        );
        for (clip, d) in board.clips.iter_mut().zip(&fit.durations) {
            clip.duration = *d;
        }
    }
    // The Start screen's title theme: every title (the credits card too) takes it.
    let titles_themed = title_theme.map_or(0, |t| crate::text_cmd::apply_title_theme(&mut board, t));
    let lengths = fit_lengths(&cue);
    // The workspace's frame (F4), unless the call names one.
    board.frame = crate::storyboard::frame_param(s, p)?;
    s.boards.checkpoint();
    s.boards.selected = next_empty(&board);
    s.boards.board = Some(board);
    s.boards.mode = Mode::Storyboard;
    // A new storyboard opens in the Strip view: Viewer, Content panel and timeline (Paul, 2026-10-16).
    s.boards.view = crate::storyboard::BoardView::Strip;
    s.boards.transport = Transport::default();
    s.audio_stop();
    s.boards.generated = Some(GeneratedFrom { cue_map: path, pacing, seconds, lengths, density, shape });
    let mut message = format!(
        "{} · {}: {} clips in {} scenes, {} on bars, {} on hits, {}",
        cue.track.title,
        pacing.name(),
        report.clips,
        report.scenes,
        report.cuts_on_downbeats,
        report.cuts_on_hits,
        report.length.timecode()
    );
    if let Some(c) = &report.fit_changes {
        message.push_str(&format!(" ({c})"));
    }
    Ok(json!({
        "clips": report.clips,
        "scenes": report.scenes,
        "titleCards": report.title_cards,
        "titlesThemed": titles_themed,
        "cutsOnDownbeats": report.cuts_on_downbeats,
        "cutsOnHits": report.cuts_on_hits,
        "length": report.length.timecode(),
        "fitChanges": report.fit_changes,
        "track": track_path.to_string_lossy(),
        "credit": cue.track.credit,
        "license": cue.track.license,
        "message": message,
    }))
}

/// `generatedFrom` for `storyboard.state`.
pub(crate) fn generated_json(s: &Session) -> Value {
    match &s.boards.generated {
        Some(g) => json!({
            "cueMap": g.cue_map.to_string_lossy(),
            "pacing": g.pacing.id(),
            "seconds": g.seconds,
            "lengths": g.lengths,
            "density": g.density,
            "shape": serde_json::to_value(g.shape).unwrap_or(Value::Null),
        }),
        None => Value::Null,
    }
}
