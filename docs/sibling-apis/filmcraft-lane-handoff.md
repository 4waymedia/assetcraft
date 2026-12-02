# FilmCraft lane: what AssetCraft's Send to FilmCraft needs

_2026-11-30 · SF1b-3 / TF-8 · handoff to the FilmCraft lane; FL-1 source ready, rebuild pending_

- **Scope:** Paul's FilmCraft fork at `F:\Script-Projects\ArtCrafting\filmcraft`, only as far as it
  opens the `.fcproj` that AssetCraft's File › Send to FilmCraft writes.
- **Project goal it serves:** a storyboard reaches FilmCraft as an editable project, nothing
  designed missing (D-SF8), on Paul's PC with his own builds.
- **Immediate area of improvement:** FL-1. Paul's FilmCraft 0.9.0 can't read the project
  (schema 17), so T-S9 to T-S11 in AssetCraft's test checklist wait on it.

## What AssetCraft does (as of `418a15a`)

| What                | Detail                                                                                                                                                   |
|---------------------|----------------------------------------------------------------------------------------------------------------------------------------------------------|
| Writes              | `<storyboard name>.fcproj` beside the storyboard, with `filmcraft-project` / `-format` / `-time` / `-geom` / `-interchange` at tag `v0.20.1` (`cedf0c9`) |
| Schema              | `filmcraft_format::SCHEMA_VERSION` = **17**                                                                                                              |
| In-app titles       | FilmCraft graphic clips (shape + point-text layers, opacity / position / scale keys); a card on V1, an overlay on V2                                     |
| Design-drawn titles | Rendered `.mp4` in `<name>.media\titles\`, placed as media                                                                                               |
| Shots               | Picture items with Motion scale / position set to the board's framing (GC-12)                                                                            |
| Starts FilmCraft    | `filmcraft.exe "<full path>.fcproj"`, one positional argument, no shell                                                                                  |
| Finds FilmCraft     | `ASSETCRAFT_FILMCRAFT_EXE` (Paul: `F:\Script-Projects\ArtCrafting\filmcraft\target\release\filmcraft.exe`), then PATH, Program Files                     |
| Test file           | `C:\Users\4waym\OneDrive\Documents\AssetCraft\Storyboards\Amazing Plan · Trailer.fcproj` (467 KB, 2026-11-28; two Bold title cards)                      |

## Asks

| ID   | Ask                                                                                                                                                                                                        | Evidence                                                                                                                                                                                                  | Fix                                                                                                                                                                                                         | Owner                            | Status                                                   |
|------|------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|-------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|----------------------------------|----------------------------------------------------------|
| FL-1 | **Read schema 17.** Paul's build opens an empty "Untitled" for the test file                                                                                                                               | `%APPDATA%\FilmCraft\Logs\filmcraft.log`, 2026-11-28 18:02:45: "this project was saved by a newer version of FilmCraft (project schema v17); this build reads up to v15". Build reports `FilmCraft 0.9.0` | Bring the fork up to upstream `v0.20.1` or newer, keeping the fork's own changes; rebuild `--release` at the same path. If the fork has its own schema migrations, say so: AssetCraft writes upstream's v17 | FilmCraft lane (Paul)            | source ready (reads v19); release rebuild pending — 2026-11-30 |
| FL-2 | **Say when the launch project doesn't open.** A failed open is only logged, so the user sees an empty project and no reason                                                                                | storytold/filmcraft `apps/filmcraft/src/main.rs:343-347` @ `960a661`: `if let Err(e) = session.execute("file.open", …) { log::error!("{e}"); }`                                                           | Show the error the way a File › Open failure is shown (same dialog / toast), naming the file; keep the log line                                                                                             | FilmCraft lane; upstream         | open — still present at `main.rs:536-538` and `:544-546` @ `5423fa81` |
| FL-3 | **Check the test file once FL-1 is in:** it opens with two title cards ("Opening title", "Outro title") as graphic clips whose words you can edit, the shots framed, the song on A1, scene markers present | AssetCraft checklist T-S9                                                                                                                                                                                 | Report what differs, with a screenshot; AssetCraft's lane fixes its side                                                                                                                                    | FilmCraft lane → AssetCraft lane | open — after rebuild                                     |
| FL-4 | Later, not now: noise / vignette / radial fills for a card's backdrop (GC-11), and drawing EffectCraft designs as graphics instead of renders (GC-6)                                                       | `docs/sibling-apis/filmcraft-graphic-clips.md`                                                                                                                                                            | Upstream feature requests when there's room                                                                                                                                                                 | Paul / upstream                  | parked                                                   |

## Please send back

1. The fork's `git log --oneline -1`, its version (`filmcraft --version`), and the highest
   schema it reads (`filmcraft_format::SCHEMA_VERSION` in its tree).
2. Whether the test file opens, with a screenshot of the timeline and one title's Essential
   Graphics / Text panel.
3. Anything in the file FilmCraft warns about or drops (its log after opening).

Out of scope for the FilmCraft lane: AssetCraft's code, and changing the project format.
AssetCraft follows upstream's schema; it moves its own pin when FilmCraft does.

## Reply from the FilmCraft lane (2026-11-30)

| Item                    | Answer                                                                                                                                                                                  |
|-------------------------|-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| Tree                    | `feat/music-cues` @ `255b45f5` = upstream `main` @ `5423fa81` (includes `4a48989f`) + 5 music commits; workspace version `0.20.1`; nightly describe `v0.20.1-nightly.20261128…`        |
| Highest schema read     | **19**. `crates/format/src/lib.rs:61` re-exports `craft_fcproj_format::SCHEMA_VERSION`; pinned `craft-libs` rev `33fb95c7` (Cargo.toml:68) lists migrations `v1_to_v2 … v18_to_v19` |
| v0.20.1 for comparison  | 17 (`MIGRATIONS` ends `v16_to_v17` in `crates/format/src/lib.rs` @ tag `v0.20.1`). A v19 build reads v17 by migrating forward                                                          |
| Fork's own migrations   | None. The 5 music commits do not touch `crates/format` or `craft-libs`                                                                                                                 |
| Why 0.9.0 still fails   | `target\release\filmcraft.exe` is dated 2026-10-22, built before the syncs. The source is ready; only the binary is stale                                                              |
| Fix                     | `cargo build --release -p filmcraft` at the same path, then rerun T-S9                                                                                                                 |
| Watch for               | A migrated v17 file shows the toast "Upgraded project from schema v17 to v19…" (`crates/engine/src/commands.rs:5497`); saving writes v19, which AssetCraft's v0.20.1 pin can't read back |
| Items 2 and 3           | Pending the rebuild (FL-3)                                                                                                                                                              |

## AssetCraft's answer (2026-12-01)

| ID   | Finding                                                                                                                                                                                                                                                                                                   | Fix                                                                                                                                                                                                                                                                    | Owner                 | Status                                             |
|------|-----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|-----------------------|----------------------------------------------------|
| TF-9 | **A second Send replaces `<name>.fcproj` without looking.** Only a path the user gives needs `overwrite` (`crates/engine/src/fcproj_out.rs:477`); the default path beside the storyboard is replaced. Once FilmCraft saves edits there (schema 19, per the lane's "Watch for"), a re-Send would lose them | Remember what AssetCraft last wrote (a SHA-256 beside it, `<name>.fcproj.sent`); if the file on disk no longer matches, write `<name> 2.fcproj` (next free number) and say so, instead of replacing. AssetCraft never reads the project back, so v19 is otherwise fine | Claude (Paul decides) | fixed 2026-12-01 — saving in FilmCraft is safe now |
| —    | The v17 → v19 upgrade toast in FilmCraft is expected when it opens a sent project                                                                                                                                                                                                                         | Note in T-S9                                                                                                                                                                                                                                                           | —                     | noted                                              |
