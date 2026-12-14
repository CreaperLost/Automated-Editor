//! The picture board of planned graphics (KIT-12): each graphic `graphic_add` `plan: true`
//! proposes, drawn at its fullest moment over the video's own frame at that time, in the
//! project's style and shape, one numbered tile each. Nothing is added. A still is kept in the
//! project's cache by what it was drawn from, so planning again ("drop 3") draws only what
//! changed.
use super::views::{draw_text, text_width};
use crate::under_take::GraphicFrom;
use image::{Rgba, RgbaImage};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// Where in a graphic its still is drawn: past the entrance, before the exit (as its card).
const FULLEST: f64 = 0.6;
/// Stills drawn at once (each runs a Chrome).
const AT_ONCE: usize = 4;

const BACKGROUND: Rgba<u8> = Rgba([22, 24, 28, 255]);
const MISSING: Rgba<u8> = Rgba([38, 38, 42, 255]);
const ACCENT: Rgba<u8> = Rgba([120, 200, 255, 255]);
const TITLE: Rgba<u8> = Rgba([230, 232, 236, 255]);
const SAID: Rgba<u8> = Rgba([160, 166, 178, 255]);
const PAD: u32 = 12;
const TAG_PX: f32 = 30.0;
const NOTE_PX: f32 = 18.0;
const SAID_PX: f32 = 16.0;
const BAND_H: u32 = 92;

/// One planned graphic, as `graphic_add` would make it.
pub struct Planned {
    pub start_us: u64,
    pub length_us: u64,
    pub from: GraphicFrom,
    pub name: Option<String>,
    pub variables: Map<String, Value>,
    /// The agent's own composition (its index.html), drawn instead of the `blank` start.
    pub html: Option<String>,
    /// Its kind or where it comes from, for the tile.
    pub label: String,
    /// Its scene type's job for the viewer (KIT-13), when the style says.
    pub reason: Option<String>,
    /// The sentence it sits on.
    pub said: String,
}

/// The board: a PNG and about how many seconds rendering them all takes, whether that was timed
/// on this computer, and why a tile could not be drawn (the first reason).
pub struct Board {
    pub png: Vec<u8>,
    pub render_s: f64,
    pub measured: bool,
    pub missing: Option<String>,
}

pub fn board(state: &crate::commands::AppState, planned: &[Planned]) -> Result<Board, String> {
    let (document, root, _) = super::frames::document(state, None)?;
    let canvas = crate::graphics::video_canvas(&document);
    let portrait = canvas.1 > canvas.0;
    // Read at phone width: two across for a wide video, three for a tall one.
    let (tile_w, cols) = if portrait { (360, 3) } else { (640, 2) };
    let tile_h = tile_w * canvas.1 / canvas.0;
    let style = crate::style::of(&document);
    let folder = tempfile::tempdir().map_err(|e| e.to_string())?;
    let cache = root.join("cache").join("graphic-plan");
    std::fs::create_dir_all(&cache).map_err(|e| format!("{}: {e}", cache.display()))?;
    let mut render_s = 0.0;
    let mut measured = true;
    // Each graphic made as `graphic_add` makes it, in a folder of its own, with the frame it
    // shows over.
    let jobs: Vec<Result<Job, String>> = planned
        .iter()
        .map(|p| {
            let (asset, length, _) = crate::under_take::make_graphic(
                &root,
                folder.path(),
                &document,
                &p.from,
                Some(p.length_us),
                &p.name,
                &p.variables,
                canvas,
            )?;
            if let Some(html) = &p.html {
                crate::graphics::write_file(
                    &crate::graphics::folder(folder.path(), &asset.id),
                    crate::graphics::ENTRY,
                    html.as_bytes(),
                )?;
            }
            let mut spec =
                crate::graphics::render::Spec::new(folder.path(), &asset, canvas, length);
            spec.dress(&style, portrait, document.color_set);
            spec.fps = document.export.fps.clamp(1, 60);
            let (seconds, timed) = crate::graphics::render::speed::estimate(&spec);
            render_s += seconds;
            measured &= timed;
            let at_s = (length as f64 / 1e6 * FULLEST).min((length as f64 / 1e6 - 0.4).max(0.0));
            let at_us =
                (p.start_us + (at_s * 1e6) as u64).min(document.duration_us().saturating_sub(1));
            let key = {
                let mut hasher = Sha256::new();
                hasher.update(spec.hash()?);
                hasher.update(format!("{at_s:.2}@{at_us}r{}w{tile_w}", document.revision));
                hasher
                    .finalize()
                    .iter()
                    .take(10)
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>()
            };
            Ok(Job {
                spec,
                at_s,
                at_us,
                still: cache.join(format!("{key}.jpg")),
                seconds,
            })
        })
        .collect();
    // The frames under them, drawn one by one (they share the project's evaluator).
    let backdrops: Vec<Option<PathBuf>> = jobs
        .iter()
        .enumerate()
        .map(|(n, job)| {
            let job = job.as_ref().ok().filter(|j| !j.still.is_file())?;
            let (frame, _) = super::frames::render(state, None, job.at_us, tile_w * 3 / 2).ok()?;
            let path = folder.path().join(format!("backdrop-{n}.png"));
            std::fs::write(&path, super::frames::png(&frame).ok()?).ok()?;
            Some(path)
        })
        .collect();
    let cancel = AtomicBool::new(false);
    let mut stills: Vec<Result<RgbaImage, String>> = Vec::with_capacity(jobs.len());
    let work: Vec<(usize, &Job)> = jobs
        .iter()
        .enumerate()
        .filter_map(|(n, j)| j.as_ref().ok().map(|j| (n, j)))
        .collect();
    let mut drawn: Vec<Option<Result<RgbaImage, String>>> = (0..jobs.len()).map(|_| None).collect();
    for batch in work.chunks(AT_ONCE) {
        let results: Vec<(usize, Result<RgbaImage, String>)> = std::thread::scope(|scope| {
            let running: Vec<_> = batch
                .iter()
                .map(|&(n, job)| {
                    let backdrop = backdrops[n].as_deref();
                    let cancel = &cancel;
                    (
                        n,
                        scope.spawn(move || still(job, backdrop, tile_w, tile_h, cancel)),
                    )
                })
                .collect();
            running
                .into_iter()
                .map(|(n, h)| {
                    (
                        n,
                        h.join()
                            .unwrap_or_else(|_| Err("the still failed".to_string())),
                    )
                })
                .collect()
        });
        for (n, result) in results {
            drawn[n] = Some(result);
        }
    }
    for (job, done) in jobs.iter().zip(drawn) {
        stills.push(match (job, done) {
            (Err(e), _) => Err(e.clone()),
            (Ok(_), Some(result)) => result,
            (Ok(_), None) => Err("not drawn".into()),
        });
    }
    let mut missing = None;
    let tiles: Vec<Tile> = planned
        .iter()
        .zip(&jobs)
        .zip(stills)
        .enumerate()
        .map(|(n, ((p, job), still))| {
            let image = still.unwrap_or_else(|reason| {
                missing.get_or_insert(format!("{}: {reason}", n + 1));
                RgbaImage::from_pixel(tile_w, tile_h, MISSING)
            });
            let cost = job
                .as_ref()
                .map(|j| format!(" · renders ~{}", seconds(j.seconds)))
                .unwrap_or_default();
            Tile {
                image,
                tag: (n + 1).to_string(),
                note: format!("{} · {}{cost}", super::tools::clock(p.start_us), p.label),
                reason: p.reason.clone(),
                said: p.said.clone(),
            }
        })
        .collect();
    Ok(Board {
        png: draw(&tiles, cols, tile_w, tile_h)?,
        render_s,
        measured,
        missing,
    })
}

struct Job {
    spec: crate::graphics::render::Spec,
    at_s: f64,
    at_us: u64,
    /// Where its still is kept.
    still: PathBuf,
    /// About how long it takes to render.
    seconds: f64,
}

/// `job`'s still at tile size: from the cache, else drawn over `backdrop` and kept.
fn still(
    job: &Job,
    backdrop: Option<&Path>,
    w: u32,
    h: u32,
    cancel: &AtomicBool,
) -> Result<RgbaImage, String> {
    if let Ok(kept) = image::open(&job.still) {
        return Ok(kept.to_rgba8());
    }
    let png = crate::graphics::render::stills_over(&job.spec, &[job.at_s], backdrop, cancel)?
        .into_iter()
        .next()
        .ok_or("The graphic did not draw")?;
    let small = image::load_from_memory(&png)
        .map_err(|e| e.to_string())?
        .resize_exact(w, h, image::imageops::FilterType::Triangle);
    // Kept as JPEG: a tile is a picture, and the cache stays small.
    let _ = small
        .to_rgb8()
        .save_with_format(&job.still, image::ImageFormat::Jpeg);
    Ok(small.to_rgba8())
}

/// "8 s", "1 min 20 s".
pub fn seconds(s: f64) -> String {
    let s = s.round() as u64;
    if s < 60 {
        format!("{s} s")
    } else if s.is_multiple_of(60) {
        format!("{} min", s / 60)
    } else {
        format!("{} min {} s", s / 60, s % 60)
    }
}

/// KIT-13's comparison of plans: the planned graphics (start, length, scene type) over a video
/// of `length_us` against the reference's timeline in the style's playbook, by scene type and
/// rhythm. Empty when the playbook has no timeline.
pub fn against_playbook(
    style: &crate::style::Style,
    planned: &[(u64, u64, Option<String>)],
    length_us: u64,
) -> Vec<String> {
    let book = &style.playbook;
    if book.timeline.is_empty() || length_us == 0 {
        return Vec::new();
    }
    let length_s = length_us as f64 / 1e6;
    let minutes = length_s / 60.0;
    let known = |k: &str| {
        style
            .kinds
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(k.trim()))
    };
    let ours: Vec<(f64, f64, String, bool)> = planned
        .iter()
        .map(|(start, len, kind)| {
            (
                *start as f64 / 1e6,
                (start + len) as f64 / 1e6,
                kind.as_deref()
                    .and_then(known)
                    .map(|k| k.name.clone())
                    .unwrap_or_default(),
                false,
            )
        })
        .collect();
    let theirs = crate::style::rhythm(&book.spans(), book.length_s);
    let mine = crate::style::rhythm(&ours, length_s);
    let mut out = vec![
        format!(
            "Against the playbook (the reference's rhythm scaled to this video's {}):",
            seconds(length_s)
        ),
        format!(
            "- Graphics a minute: reference {:.1}, this plan {:.1}. Longest stretch with none: \
             reference {}, this plan {}.",
            theirs.per_minute,
            mine.per_minute,
            seconds(theirs.longest_gap_s),
            seconds(mine.longest_gap_s)
        ),
    ];
    for (kind, rate) in &theirs.by_kind {
        let expected = rate * minutes;
        let count = ours
            .iter()
            .filter(|o| o.2.eq_ignore_ascii_case(kind))
            .count() as f64;
        let verdict = if count == 0.0 && expected >= 1.0 {
            "none planned: a trigger missed?"
        } else if count > expected * 1.5 + 1.0 {
            "more than the reference: forced?"
        } else if count + 1.0 < expected * 0.5 {
            "fewer than the reference: triggers missed?"
        } else {
            "as the reference"
        };
        out.push(format!(
            "- {kind}: about {expected:.0} at the reference's rate, {count:.0} planned: {verdict}"
        ));
    }
    let loose: Vec<String> = ours
        .iter()
        .enumerate()
        .filter(|(_, o)| o.2.is_empty())
        .map(|(n, _)| (n + 1).to_string())
        .collect();
    if !loose.is_empty() {
        out.push(format!(
            "- {} {} no scene type of the style (`kind`): forced, or a new scene type to \
             offer the user?",
            loose.join(", "),
            if loose.len() == 1 { "has" } else { "have" }
        ));
    }
    out
}

struct Tile {
    image: RgbaImage,
    tag: String,
    note: String,
    /// Its scene type's job, under the words.
    reason: Option<String>,
    said: String,
}

/// The tiles in rows of `cols`: each still, its number large, its time, kind and render cost,
/// then the words it sits on and its scene type's job.
fn draw(tiles: &[Tile], cols: u32, w: u32, h: u32) -> Result<Vec<u8>, String> {
    if tiles.is_empty() {
        return Err("Nothing to show".into());
    }
    let cols = cols.clamp(1, tiles.len() as u32);
    let rows = (tiles.len() as u32).div_ceil(cols);
    let cell_h = h + BAND_H;
    let width = PAD + cols * (w + PAD);
    let height = PAD + rows * (cell_h + PAD);
    let mut image = RgbaImage::from_pixel(width, height, BACKGROUND);
    for (i, tile) in tiles.iter().enumerate() {
        let (col, row) = (i as u32 % cols, i as u32 / cols);
        let x = (PAD + col * (w + PAD)) as i64;
        let y = (PAD + row * (cell_h + PAD)) as i64;
        image::imageops::overlay(&mut image, &tile.image, x, y);
        let band = y + h as i64 + 4;
        draw_text(&mut image, x + 2, band, &tile.tag, TAG_PX, ACCENT);
        let left = 2.0 + text_width(&tile.tag, TAG_PX) + 10.0;
        let room = w as f32 - left - 2.0;
        draw_text(
            &mut image,
            x + left as i64,
            band + 2,
            &cut(&tile.note, NOTE_PX, room),
            NOTE_PX,
            TITLE,
        );
        draw_text(
            &mut image,
            x + left as i64,
            band + 30,
            &cut(&format!("\u{201c}{}\u{201d}", tile.said), SAID_PX, room),
            SAID_PX,
            SAID,
        );
        if let Some(reason) = &tile.reason {
            draw_text(
                &mut image,
                x + left as i64,
                band + 52,
                &cut(&format!("for: {reason}"), SAID_PX, room),
                SAID_PX,
                ACCENT,
            );
        }
    }
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| format!("Could not encode the board: {e}"))?;
    Ok(png.into_inner())
}

/// `text` cut with "..." to fit `room` pixels at `px`.
fn cut(text: &str, px: f32, room: f32) -> String {
    if text_width(text, px) <= room {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate = format!("{}...", chars.iter().collect::<String>().trim_end());
        if text_width(&candidate, px) <= room {
            return candidate;
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_compared_with_the_playbook_by_scene_type() {
        let style = crate::style::Style::default()
            .patched(&serde_json::json!({
                "kinds": [
                    { "name": "count-up", "trigger": "a number said" },
                    { "name": "chapter card", "trigger": "a new part" },
                    { "name": "quote", "trigger": "a line worth reading" }
                ],
                "playbook": {
                    "lengthS": 120.0,
                    "timeline": [
                        { "startS": 0.0, "endS": 4.0, "kind": "chapter card", "full": true },
                        { "startS": 10.0, "endS": 13.0, "kind": "count-up" },
                        { "startS": 30.0, "endS": 33.0, "kind": "count-up" },
                        { "startS": 50.0, "endS": 53.0, "kind": "count-up" },
                        { "startS": 70.0, "endS": 73.0, "kind": "count-up" },
                        { "startS": 90.0, "endS": 93.0, "kind": "quote" }
                    ]
                }
            }))
            .unwrap();
        // Four minutes: about 8 count-ups, 2 chapter cards and 2 quotes at the reference's rate.
        let s = |t: u64| t * 1_000_000;
        let planned: Vec<(u64, u64, Option<String>)> = vec![
            (s(0), s(4), Some("Chapter card".into())),
            (s(20), s(3), Some("count-up".into())),
            (s(60), s(3), Some("count-up".into())),
            (s(100), s(3), Some("quote".into())),
            (s(110), s(3), Some("quote".into())),
            (s(130), s(3), Some("quote".into())),
            (s(140), s(3), Some("quote".into())),
            (s(150), s(3), Some("quote".into())),
            (s(160), s(3), None),
        ];
        let lines = against_playbook(&style, &planned, s(240));
        let text = lines.join("\n");
        assert!(text.contains("reference 3.0, this plan 2.2"), "{text}");
        assert!(text.contains("this plan 1 min 17 s"), "{text}");
        assert!(
            text.contains("count-up: about 8 at the reference's rate, 2 planned: fewer"),
            "{text}"
        );
        assert!(
            text.contains("chapter card: about 2 at the reference's rate, 1 planned: as the"),
            "{text}"
        );
        assert!(
            text.contains("quote: about 2 at the reference's rate, 5 planned: more"),
            "{text}"
        );
        assert!(text.contains("- 9 has no scene type"), "{text}");
        // No timeline, no comparison.
        assert!(against_playbook(&crate::style::Style::default(), &planned, s(240)).is_empty());
    }

    /// With a real renderer (`AEROEDITS_GRAPHICS_RUNTIME=<dir>`): planning draws a board of the
    /// graphics over the video, adds nothing, and planning again draws none twice.
    /// `AEROEDITS_BOARD_OUT=<file.png>` keeps the board.
    #[test]
    #[ignore]
    fn a_plan_board_draws_each_graphic_once() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let ctx = super::super::tools::Ctx::new(&host, "claude-code", false);
        let revision = ctx
            .state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .revision;
        let args = serde_json::json!({ "plan": true, "items": [
            { "template": "key-point", "atUs": 0,
              "variables": { "statement": "Reset the chat. Keep the plan." } },
            { "template": "shortcut", "atUs": 1_000_000 },
            { "template": "count-up", "atUs": 2_000_000 },
            { "template": "step", "atUs": 2_500_000 },
            { "template": "headline", "atUs": 3_000_000 },
            { "template": "quote", "atUs": 3_500_000 },
            { "template": "bars", "atUs": 4_000_000 },
            { "template": "items-stack", "atUs": 4_500_000 },
        ] });
        let run = || {
            let started = std::time::Instant::now();
            let outputs =
                (super::super::tools::find("graphic_add").unwrap().run)(&ctx, args.clone())
                    .unwrap();
            (outputs, started.elapsed())
        };
        let (outputs, first) = run();
        let super::super::tools::Output::Png(png) = &outputs[0] else {
            panic!("the board comes first")
        };
        let super::super::tools::Output::Text(said) = &outputs[1] else {
            panic!("then the table")
        };
        eprintln!("{said}\nfirst board in {first:?}");
        // KIT-12's acceptance: a board of 8 in under a minute.
        assert!(first.as_secs() < 60, "{first:?}");
        assert!(said.contains("Rendering them all takes about"), "{said}");
        assert!(!said.contains("Not drawn"), "{said}");
        if let Some(out) = std::env::var_os("AEROEDITS_BOARD_OUT") {
            std::fs::write(out, png).unwrap();
        }
        let board = image::load_from_memory(png).unwrap();
        assert_eq!(board.width(), PAD + 2 * (640 + PAD));
        let (_, again) = run();
        eprintln!("again in {again:?}");
        assert!(again < first / 3, "{again:?} after {first:?}");
        let after = ctx
            .state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .revision;
        assert_eq!(after, revision, "nothing was added");
    }

    #[test]
    fn render_times_read_in_seconds_then_minutes() {
        assert_eq!(seconds(8.4), "8 s");
        assert_eq!(seconds(60.0), "1 min");
        assert_eq!(seconds(80.0), "1 min 20 s");
    }

    #[test]
    fn a_tile_shows_its_number_and_a_board_wraps_into_rows() {
        let tiles: Vec<Tile> = (0..3)
            .map(|n| Tile {
                image: RgbaImage::from_pixel(640, 360, Rgba([255, 255, 255, 255])),
                tag: (n + 1).to_string(),
                note: "0:12 · key-point · renders ~30 s".into(),
                reason: (n == 0).then(|| "pin a number".into()),
                said: "Reset the chat and keep the plan, every single time you start".into(),
            })
            .collect();
        let png = draw(&tiles, 2, 640, 360).unwrap();
        let board = image::load_from_memory(&png).unwrap().to_rgba8();
        // The first tile's scene type is written under its words, in the accent; the second's
        // has none.
        let reason_row = |x0: u32| {
            let y0 = PAD + 360 + 4 + 52;
            (y0..y0 + 18).any(|y| (x0..x0 + 300).any(|x| *board.get_pixel(x, y) == ACCENT))
        };
        assert!(reason_row(PAD + 40));
        assert!(!reason_row(PAD + 640 + PAD + 40));
        assert_eq!(board.width(), PAD + 2 * (640 + PAD));
        assert_eq!(board.height(), PAD + 2 * (360 + BAND_H + PAD));
        assert!(cut(&"word ".repeat(40), SAID_PX, 300.0).ends_with("..."));
    }
}
