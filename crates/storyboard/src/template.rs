//! Storyboard templates (ST1–ST2; Paul, 2026-11-05: "storyboard templates for: reviews,
//! tutorials, and 5 min instructions on things").
//!
//! A template is a board with `template: true`: scenes, shot types, title cards, overlays,
//! durations, transitions and motion, with no assets and no track. Three are bundled as code
//! (so they move with the format and need no asset rows): [`review`], [`tutorial`],
//! [`instructions`]. The user's own are files under `<working>/Templates/` written by
//! `storyboard.saveTemplate` ([`Storyboard::as_template`]). A new board comes from either
//! through [`Storyboard::from_template`].
//!
//! Beats are first drafts (owner: Paul); durations are seconds, since a template has no song
//! yet. Each bundled template has one repeating section (points, steps) whose count the user
//! sets ([`bundled_with`], [`STEPS_RANGE`]).
//!
//! **Step sections (SR2, Paul 2026-11-06: "I set 10 steps, and for these templates, it should
//! have a 'title' clip every 30 seconds… 10 titles, 1 intro, 1 outro clip, 12 title clips, and
//! then the chorus music between each title"):** every repeating section opens with a title
//! card ([`TITLE_SECS`]) and runs [`STEP_SECS`] in all by default ([`bundled_sized`] takes
//! another length); its shots follow the "Varied" pattern — odd sections EST · MS · CU, even
//! sections WS · CU · INS ([`STEP_PATTERN`]) — so the Cut moves between wide and close and a
//! section's inset lane has shots to sit over. The intro and outro sections keep their own
//! designed beats. With a song, the engine snaps the shots to the beat at the template's own
//! length and attaches the whole song (the chorus loop under the sections is SR3).

use crate::model::{AssetId, Clip, ClipId, Scene, SceneId, ScenePart, ShotType, Storyboard, Transition};
use crate::motion::{Camera, Motion, MotionKind, MotionPreset};
use crate::text::{TextPosition, TextStyle, TextTheme};
use crate::time::Ticks;

/// What a template is called in a list, and how many of its repeating section it starts with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateInfo {
    /// Stable id (`review`, `tutorial`, `instructions`).
    pub id: &'static str,
    /// Shown name.
    pub name: &'static str,
    /// One line on the shape.
    pub description: &'static str,
    /// What the repeating section is called ("points", "steps").
    pub steps_name: &'static str,
    /// How many of them by default.
    pub steps: usize,
}

/// Fewest and most repeating sections a bundled template takes (Paul, 2026-11-06: "a Tutorial
/// or Instruction video might have 5 sections, or 3 steps").
pub const STEPS_RANGE: (usize, usize) = (1, 12);

/// The bundled templates, in menu order.
pub const BUNDLED: [TemplateInfo; 3] = [
    TemplateInfo {
        id: "review",
        name: "Review",
        description: "Hook · what it is · the points, a title card each · verdict · end card (about 2 min with three 30 s points)",
        steps_name: "points",
        steps: 3,
    },
    TemplateInfo {
        id: "tutorial",
        name: "Tutorial",
        description: "Goal · setup · the steps, a title card each · result · recap (about 2 min with three 30 s steps)",
        steps_name: "steps",
        steps: 3,
    },
    TemplateInfo {
        id: "instructions",
        name: "5-minute instructions",
        description: "Title · what you need · numbered steps, a title card each · check · outro (about 5 min with nine 30 s steps)",
        steps_name: "steps",
        steps: 9,
    },
];

/// How long a repeating section runs by default, title card included.
pub const STEP_SECS: f64 = 30.0;
/// Shortest and longest a repeating section can be made, in seconds.
pub const STEP_SECS_RANGE: (u32, u32) = (10, 300);
/// A step section's title card.
pub const TITLE_SECS: f64 = crate::model::TITLE_MIN_SECS;
/// The "Varied" shot pattern: odd step sections take the first row, even ones the second.
pub const STEP_PATTERN: [[ShotType; 3]; 2] =
    [[ShotType::Est, ShotType::Ms, ShotType::Cu], [ShotType::Ws, ShotType::Cu, ShotType::Ins]];

/// A bundled template by id, with its default number of sections.
pub fn bundled(id: &str) -> Option<Storyboard> {
    let info = BUNDLED.iter().find(|t| t.id == id)?;
    bundled_with(id, info.steps)
}

/// A bundled template by id with `steps` repeating sections (clamped to [`STEPS_RANGE`]) of
/// [`STEP_SECS`] each.
pub fn bundled_with(id: &str, steps: usize) -> Option<Storyboard> {
    bundled_sized(id, steps, STEP_SECS)
}

/// A bundled template by id with `steps` repeating sections of `step_secs` each (both clamped).
pub fn bundled_sized(id: &str, steps: usize, step_secs: f64) -> Option<Storyboard> {
    let n = steps.clamp(STEPS_RANGE.0, STEPS_RANGE.1);
    let secs = step_secs.clamp(f64::from(STEP_SECS_RANGE.0), f64::from(STEP_SECS_RANGE.1));
    match id {
        "review" => Some(review(n, secs)),
        "tutorial" => Some(tutorial(n, secs)),
        "instructions" => Some(instructions(n, secs)),
        _ => None,
    }
}

/// One repeating section: a title card, then the pattern's three shots sharing the rest of
/// `step_secs`. `n` is 1-based; `what` names the section ("Step", "Point"); `lines` describe
/// the three shots in pattern order.
fn step_section(what: &str, n: usize, step_secs: f64, lines: [&str; 3]) -> (String, Vec<Beat>) {
    let row = STEP_PATTERN[(n + 1) % 2];
    let each = ((step_secs - TITLE_SECS) / 3.0).max(1.0);
    let mut beats = vec![beat(ShotType::Ttl, TITLE_SECS, format!("{what} {n}"))];
    for (shot, line) in row.into_iter().zip(lines) {
        beats.push(beat(shot, each, format!("{what} {n}: {line}")));
    }
    (format!("{what} {n}"), beats)
}

/// One clip of a template, in seconds.
struct Beat {
    shot: ShotType,
    secs: f64,
    description: String,
    overlay: Option<String>,
    motion: Option<MotionPreset>,
}

fn beat(shot: ShotType, secs: f64, description: impl Into<String>) -> Beat {
    Beat { shot, secs, description: description.into(), overlay: None, motion: None }
}

fn titled(shot: ShotType, secs: f64, description: impl Into<String>, overlay: impl Into<String>) -> Beat {
    Beat { shot, secs, description: description.into(), overlay: Some(overlay.into()), motion: None }
}

fn moving(shot: ShotType, secs: f64, description: impl Into<String>, motion: MotionPreset) -> Beat {
    Beat { shot, secs, description: description.into(), overlay: None, motion: Some(motion) }
}

/// Build a template from scenes of beats.
fn build(name: &str, format: &str, theme: TextTheme, scenes: &[(String, Vec<Beat>)]) -> Storyboard {
    let mut board = Storyboard::new(name);
    board.format = Some(format.into());
    board.template = true;
    let mut next = 1u32;
    // Parts (SR3b): the scenes before the first repeating section are the opening, those after
    // the last are the close; the music under them follows (intro · a chorus each · outro).
    let is_step = |name: &str| name.starts_with("Step ") || name.starts_with("Point ");
    let first_step = scenes.iter().position(|(n, _)| is_step(n));
    let last_step = scenes.iter().rposition(|(n, _)| is_step(n));
    for (s, (section, beats)) in scenes.iter().enumerate() {
        let scene_id = SceneId(s as u32 + 1);
        let part = match (first_step, last_step) {
            (Some(a), _) if s < a => ScenePart::Opening,
            (_, Some(b)) if s > b => ScenePart::Close,
            _ => ScenePart::Section,
        };
        board.scenes.push(Scene { id: scene_id, song_section: Some(section.clone()), inset: None, part });
        for b in beats.iter() {
            let mut clip =
                Clip::new(ClipId(next), scene_id, b.shot, Ticks::from_secs_f64(b.secs).unwrap_or(Ticks::ZERO));
            clip.description = b.description.clone();
            clip.overlay = b.overlay.clone();
            // The moves follow the theme (themes 1g), so a theme change re-times every title.
            clip.text_style = TextStyle { theme, position: TextPosition::LowerThirdLeft, ..TextStyle::default() };
            if let Some(preset) = b.motion {
                let kind = if b.shot == ShotType::Ttl { None } else { Some(MotionKind::PanZoom) };
                if let Some(kind) = kind {
                    clip.motion = Some(Motion::preset(preset, kind, Camera::NONE));
                }
            }
            board.clips.push(clip);
            next += 1;
        }
    }
    if let Some(first) = board.clips.first_mut() {
        first.transition_in = Transition::FadeIn;
    }
    if let Some(last) = board.clips.last_mut() {
        last.transition_out = Transition::FadeOut;
    }
    board
}

/// Review: hook · what it is · `points` points · verdict · end card.
pub fn review(points: usize, step_secs: f64) -> Storyboard {
    let mut scenes: Vec<(String, Vec<Beat>)> = vec![
        (
            "Hook".into(),
            vec![
                beat(ShotType::Ttl, TITLE_SECS, "Review: <product>"),
                moving(ShotType::Cu, 4.0, "The one detail that sold you (or didn't)", MotionPreset::PushIn),
            ],
        ),
        (
            "What it is".into(),
            vec![
                moving(ShotType::Est, 6.0, "The thing in its place", MotionPreset::PanRight),
                titled(ShotType::Ms, 5.0, "What it is, in one sentence", "What it is"),
            ],
        ),
    ];
    for n in 1..=points {
        scenes.push(step_section("Point", n, step_secs, ["what stands out", "in use", "the detail that decides it"]));
    }
    scenes.push((
        "Verdict".into(),
        vec![
            titled(ShotType::Ms, 6.0, "The verdict, to camera", "Verdict"),
            beat(ShotType::Ttl, 4.0, "Who it's for · Who should skip it"),
        ],
    ));
    build("Review", "Review", TextTheme::Bold, &scenes)
}

/// Tutorial: goal · setup · `steps` steps with an insert each · result · recap.
pub fn tutorial(steps: usize, step_secs: f64) -> Storyboard {
    let mut scenes: Vec<(String, Vec<Beat>)> = vec![
        (
            "Goal".into(),
            vec![
                beat(ShotType::Ttl, TITLE_SECS, "How to <do the thing>"),
                titled(ShotType::Ws, 5.0, "What you'll have at the end", "The goal"),
            ],
        ),
        (
            "Setup".into(),
            vec![
                titled(ShotType::Ms, 6.0, "What you need, laid out", "Setup"),
                beat(ShotType::Ins, 3.0, "The one thing people get wrong"),
            ],
        ),
    ];
    for n in 1..=steps {
        scenes.push(step_section("Step", n, step_secs, ["start to finish", "the hands", "the detail"]));
    }
    scenes.push((
        "Result".into(),
        vec![
            moving(ShotType::Ws, 6.0, "The result, working", MotionPreset::PushIn),
            beat(ShotType::Ttl, 5.0, "Recap, step by step"),
        ],
    ));
    build("Tutorial", "Tutorial", TextTheme::Minimal, &scenes)
}

/// 5-minute instructions: title · what you need · `steps` numbered steps with a close-up each ·
/// check · outro.
pub fn instructions(steps: usize, step_secs: f64) -> Storyboard {
    let mut scenes: Vec<(String, Vec<Beat>)> = vec![(
        "Title".into(),
        vec![
            beat(ShotType::Ttl, 4.0, "<Thing>: step by step"),
            titled(ShotType::Ws, 12.0, "Everything you need, on the table", "What you need"),
        ],
    )];
    for n in 1..=steps {
        scenes.push(step_section(
            "Step",
            n,
            step_secs,
            ["the step, start to finish", "close on the work", "the result of the step"],
        ));
    }
    scenes.push((
        "Check".into(),
        vec![
            titled(ShotType::Ws, 15.0, "Does it work? Show it", "Check"),
            beat(ShotType::Ttl, 5.0, "Done · what's next"),
        ],
    ));
    build("5-minute instructions", "Instructions", TextTheme::Paper, &scenes)
}

/// The credits template's name (the user's own lives at `<working>/Templates/Credits.storyboard.json`).
pub const CREDITS_NAME: &str = "Credits";

/// The bundled credits clip (Paul, 2026-11-06: "a prebuilt and saved template… a simple
/// checkbox next to Create storyboard that will insert the credit clip at the end"): one scene
/// with one title card. Its words carry placeholders filled when it is appended
/// ([`Storyboard::append_credits`]): `{title}` the storyboard's name, `{music}` the song's
/// credit line (dropped with its line when there is no song).
pub fn credits() -> Storyboard {
    let mut board = Storyboard::new(CREDITS_NAME);
    board.format = Some("Credits".into());
    board.template = true;
    board.scenes.push(Scene {
        id: SceneId(1),
        song_section: Some(CREDITS_NAME.into()),
        inset: None,
        part: ScenePart::Close,
    });
    let mut card = Clip::new(ClipId(1), SceneId(1), ShotType::Ttl, Ticks::from_secs(6).unwrap_or(Ticks::ZERO));
    card.description = "{title}\n{music}\nMade with AssetCraft".into();
    card.text_style = TextStyle { theme: TextTheme::Minimal, position: TextPosition::Center, ..TextStyle::default() };
    card.transition_in = Transition::FadeIn;
    card.transition_out = Transition::FadeOut;
    board.clips.push(card);
    board
}

/// The longest an intro or outro clip is made, in seconds (TP5d): a pack's sting, not a film.
pub const MAX_BOOKEND_SECS: f64 = 30.0;

/// An intro or outro clip (TP5d): the video and its length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bookend {
    /// The video.
    pub asset: AssetId,
    /// Its length on the Cut (capped at [`MAX_BOOKEND_SECS`] when added).
    pub duration: Ticks,
}

impl Storyboard {
    /// Open the board with `intro` and end it with `outro` (TP5d; Paul, 2026-11-20: "the Intro,
    /// Outro, and Credits are very standard sections to a film"): each a video clip in a scene of
    /// its own, the intro's an Opening before every other scene, the outro's a Close after them
    /// (so credits appended later follow it). The board's fade in moves onto the intro and its
    /// fade out onto the outro. Returns the clips added, in order, for a re-cut to keep.
    pub fn add_bookends(&mut self, intro: Option<Bookend>, outro: Option<Bookend>) -> Vec<ClipId> {
        let cap = Ticks::from_secs_f64(MAX_BOOKEND_SECS).unwrap_or(Ticks::ZERO);
        let mut next_scene = self.scenes.iter().map(|s| s.id.0).max().unwrap_or(0) + 1;
        let mut next_clip = self.clips.iter().map(|c| c.id.0).max().unwrap_or(0) + 1;
        let mut added = Vec::new();
        let mut make = |b: Bookend, what: &str, part: ScenePart| {
            let scene = SceneId(next_scene);
            next_scene += 1;
            let mut clip = Clip::new(ClipId(next_clip), scene, ShotType::Est, b.duration.min(cap).max(Ticks(1)));
            next_clip += 1;
            clip.description = what.into();
            clip.set_assets(vec![b.asset]);
            let mut sc = Scene::new(scene, None);
            sc.part = part;
            (sc, clip)
        };
        if let Some(b) = intro {
            let (sc, mut clip) = make(b, "Intro", ScenePart::Opening);
            self.scenes.insert(0, sc);
            if let Some(first) = self.clips.first_mut()
                && first.transition_in == Transition::FadeIn
            {
                first.transition_in = Transition::Cut;
                clip.transition_in = Transition::FadeIn;
            }
            added.push(clip.id);
            self.clips.insert(0, clip);
        }
        if let Some(b) = outro {
            let (sc, mut clip) = make(b, "Outro", ScenePart::Close);
            self.scenes.push(sc);
            if let Some(last) = self.clips.last_mut()
                && last.transition_out == Transition::FadeOut
            {
                last.transition_out = Transition::Cut;
                clip.transition_out = Transition::FadeOut;
            }
            added.push(clip.id);
            self.clips.push(clip);
        }
        added
    }

    /// Room for the close at the end (TF-11; Paul, 2026-12-03: "the last card should always be the
    /// credits/close … all the clips and edits go between"): the board ends on the last beat of
    /// its song that leaves at least `len` before the song's end (`song_end`); clips after that
    /// beat go and the one across it ends there. Every other cut stays where it was (on the
    /// song's beats, as generated), unlike a re-cut. A clip that would be left under half a beat
    /// goes too. Without a beat grid, the last cut that leaves `len` is used. Returns the room
    /// made (from that beat to `song_end`); `None`, changing nothing, when it can't be made.
    pub fn free_tail(&mut self, len: Ticks, song_end: Ticks) -> Option<Ticks> {
        let limit = song_end.0.checked_sub(len.0)?;
        let starts = self.starts();
        let (grid, half) = self.grid();
        let mut at = grid
            .iter()
            .rev()
            .map(|g| g.0)
            .find(|g| *g <= limit && *g > 0)
            .or_else(|| (1..starts.len()).rev().map(|i| starts[i].0).find(|s| *s <= limit))?;
        // The clip across `at`; one that would be left too short goes, the cut before it used.
        let mut keep = starts.iter().rposition(|s| s.0 < at)?;
        if at - starts[keep].0 < half {
            if keep == 0 {
                return None;
            }
            at = starts[keep].0;
            keep -= 1;
        }
        let fade = self.clips.last().map(|c| c.transition_out);
        self.clips.truncate(keep + 1);
        let last = self.clips.last_mut()?;
        last.duration = Ticks(at - starts[keep].0);
        if let Some(fade) = fade {
            last.transition_out = fade;
        }
        self.drop_empty_scenes();
        Some(Ticks(song_end.0.saturating_sub(at)))
    }

    /// Room for the opening at the start, like [`free_tail`](Self::free_tail): the board starts
    /// on the first beat at or after `len`; clips before it go and the one across it starts
    /// there. Returns the room made (from 0:00 to that beat).
    pub fn free_head(&mut self, len: Ticks) -> Option<Ticks> {
        let starts = self.starts();
        let total = self.total().0;
        let (grid, half) = self.grid();
        let mut at = grid
            .iter()
            .map(|g| g.0)
            .find(|g| *g >= len.0 && *g < total)
            .or_else(|| (1..starts.len()).map(|i| starts[i].0).find(|s| *s >= len.0))?;
        // The clip across `at` (it starts before it and ends after it).
        let mut from = starts.iter().rposition(|s| s.0 <= at)?;
        let end = starts.get(from + 1).map_or(total, |s| s.0);
        if starts[from].0 < at && end.saturating_sub(at) < half {
            from += 1;
            at = end;
        }
        if from >= self.clips.len() {
            return None;
        }
        let fade = self.clips.first().map(|c| c.transition_in);
        let cut = at.saturating_sub(starts[from].0);
        self.clips.drain(..from);
        let first = self.clips.first_mut()?;
        first.duration = Ticks(first.duration.0.saturating_sub(cut));
        if let Some(fade) = fade {
            first.transition_in = fade;
        }
        self.drop_empty_scenes();
        Some(Ticks(at))
    }

    /// The track's beats and half a beat (both empty / zero without a track).
    fn grid(&self) -> (Vec<Ticks>, u64) {
        self.track.as_ref().map_or((Vec::new(), 0), |t| (t.beat_grid.clone(), t.bpm.beat().0 / 2))
    }

    /// Scenes left without a clip go.
    fn drop_empty_scenes(&mut self) {
        let used: Vec<SceneId> = self.clips.iter().map(|c| c.scene_id).collect();
        self.scenes.retain(|s| used.contains(&s.id));
    }

    /// Append `credits` (a template, usually [`credits`] or the user's own) as the last scene(s)
    /// of this board: scenes and clips renumbered after the board's own, placeholders in the
    /// words filled (`{title}`, `{music}`; a line left empty is dropped), the last clip fading
    /// out. Returns how many clips were added.
    pub fn append_credits(&mut self, credits: &Storyboard) -> usize {
        self.append_credits_with(credits, &[])
    }

    /// [`append_credits`](Self::append_credits) with more attribution lines (TP5e: the CC-BY
    /// lines of the theme pack files the board uses) under the song's, in `{music}`: a template
    /// the user edited keeps working, its attributions in one place.
    pub fn append_credits_with(&mut self, credits: &Storyboard, more: &[String]) -> usize {
        let next_scene = self.scenes.iter().map(|s| s.id.0).max().unwrap_or(0) + 1;
        let next_clip = self.clips.iter().map(|c| c.id.0).max().unwrap_or(0) + 1;
        let song = self
            .track
            .as_ref()
            .map(|t| t.credit.clone().unwrap_or_else(|| format!("Music: {}", t.name)))
            .unwrap_or_default();
        let music = std::iter::once(song)
            .chain(more.iter().cloned())
            .filter(|l| !l.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let title = self.name.clone();
        let fill = |text: &str| -> String {
            text.replace("{title}", &title)
                .replace("{music}", &music)
                .lines()
                .map(str::trim_end)
                .filter(|l| !l.trim().is_empty())
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut scene_map: Vec<(SceneId, SceneId)> = Vec::new();
        for (i, scene) in credits.scenes.iter().enumerate() {
            let id = SceneId(next_scene + i as u32);
            scene_map.push((scene.id, id));
            self.scenes.push(Scene {
                id,
                song_section: scene.song_section.clone(),
                inset: scene.inset.clone(),
                part: scene.part,
            });
        }
        if let Some(last) = self.clips.last_mut()
            && last.transition_out == Transition::FadeOut
        {
            last.transition_out = Transition::Cut;
        }
        let mut added = 0;
        for (i, clip) in credits.clips.iter().enumerate() {
            let Some((_, scene_id)) = scene_map.iter().find(|(from, _)| *from == clip.scene_id) else { continue };
            let mut c = clip.clone();
            c.id = ClipId(next_clip + i as u32);
            c.scene_id = *scene_id;
            c.set_assets(Vec::new());
            c.description = fill(&clip.description);
            c.overlay = clip.overlay.as_deref().map(fill).filter(|o| !o.is_empty());
            self.clips.push(c);
            added += 1;
        }
        if let Some(last) = self.clips.last_mut() {
            last.transition_out = Transition::FadeOut;
        }
        added
    }

    /// This board as a template: the same scenes, shots, cards, overlays, durations and motion,
    /// with every asset and the track removed, `template` set.
    pub fn as_template(&self, name: &str) -> Storyboard {
        let mut t = self.clone();
        t.name = name.to_owned();
        t.template = true;
        t.track = None;
        t.preset = None;
        for clip in &mut t.clips {
            clip.set_assets(Vec::new());
        }
        for scene in &mut t.scenes {
            if let Some(inset) = &mut scene.inset {
                inset.asset = None;
            }
        }
        t.voiceover = None;
        t
    }

    /// A new board from a template: its skeleton, `template` off, `name` as given, no assets
    /// and no track (Start › New fills them). A board that is not a template gives its shape
    /// the same way — its assets and track are left behind.
    pub fn from_template(template: &Storyboard, name: &str) -> Storyboard {
        let mut b = template.as_template(name);
        b.template = false;
        b.version = crate::FORMAT_VERSION;
        b
    }

    /// The assets a template may still name (none, after `as_template`).
    pub fn asset_refs(&self) -> impl Iterator<Item = &AssetId> {
        self.clips
            .iter()
            .flat_map(|c| c.asset_ids.iter())
            .chain(self.scenes.iter().filter_map(|s| s.inset.as_ref().and_then(|i| i.asset.as_ref())))
            .chain(self.voiceover.iter().map(|v| &v.asset))
    }
}
