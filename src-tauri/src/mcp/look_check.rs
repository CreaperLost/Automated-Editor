//! The look check at the start of every video (KIT-9): one board of this video in up to three
//! styles, a row a style: its frame with a caption, the 9:16 version (for a wide video), and
//! one of the style's graphics filled with a line the video says, light and dark. The text
//! names the project's preset, style and colour set so "go" keeps them. Nothing changes.
use super::tools::{Ctx, Output};
use crate::style::parts::ColorSet;
use image::RgbaImage;
use std::sync::atomic::AtomicBool;

/// Styles shown at most.
pub const MOST: usize = 3;
/// A tile's width on the board (16:9 cells; a tall picture is fitted inside one).
const TILE_W: u32 = 400;
/// The template drawn when the preset names none.
const FALLBACK_TEMPLATE: &str = "key-point";

pub fn look(ctx: &Ctx, asked: &[String]) -> Result<Vec<Output>, String> {
    let (png, said) = board(ctx.state, asked)?;
    Ok(vec![Output::Png(png), Output::Text(said)])
}

/// The board (a PNG) and what to ask with it.
pub fn board(
    state: &crate::commands::AppState,
    asked: &[String],
) -> Result<(Vec<u8>, String), String> {
    use crate::style::store;
    let (document, root, _) = super::frames::document(state, None)?;
    if document.sequence.duration_us() == 0 {
        return Err("The timeline is empty: the look check needs the video's footage".into());
    }
    let ours = store::current_name(&store::dir(), &document.style);
    let all = store::list();
    let styles = candidates(&ours, asked, &all)?;
    let at = moment(&document, &root);
    let portrait = crate::style::is_portrait(&document);
    let tile_h = TILE_W * 9 / 16;
    let line = said_line(&root, &document);
    let kinds = crate::preset::of(&document).kinds;
    let graphics = graphics(&styles, &all, &kinds, line.as_deref(), portrait);
    let mut tiles: Vec<(RgbaImage, String, String)> = Vec::new();
    let mut missing = None;
    for (n, (style, drawn)) in styles.iter().zip(graphics).enumerate() {
        let frame = super::frames::trying_look(style, document.color_set, || {
            let width = if portrait { tile_h * 9 / 16 } else { TILE_W };
            super::frames::render(state, None, at, width).map(|(f, _)| f)
        })?;
        tiles.push((
            fit(rgba(&frame)?, TILE_W, tile_h),
            (n + 1).to_string(),
            style.clone(),
        ));
        if !portrait {
            let frame = super::frames::trying_look(style, document.color_set, || {
                super::frames::render(state, Some("vertical"), at, tile_h * 9 / 16).map(|(f, _)| f)
            })?;
            tiles.push((
                fit(rgba(&frame)?, TILE_W, tile_h),
                String::new(),
                "9:16".into(),
            ));
        }
        let (template, stills) = drawn;
        for (set, still) in [ColorSet::Light, ColorSet::Dark].into_iter().zip(stills) {
            let tile = match still {
                Ok(image) => fit(image, TILE_W, tile_h),
                Err(reason) => {
                    missing.get_or_insert(reason);
                    RgbaImage::from_pixel(TILE_W, tile_h, image::Rgba([38, 38, 42, 255]))
                }
            };
            tiles.push((tile, String::new(), format!("{template}, {}", name_of(set))));
        }
    }
    let cols = if portrait { 3 } else { 4 };
    let png = super::storyboard::labelled_board(&tiles, cols)?;
    let preset = crate::preset::store::load(&document.preset)
        .map(|p| first_line(&crate::preset::workflow::summary(&p)))
        .unwrap_or_else(|_| document.preset.clone());
    let mut lines = vec![format!(
        "The look check, frames at {} with captions on, each style's graphic in light and dark{}. \
         Ask the user once, in one message with this board, before the first pass (in \
         automatic mode too); \"go\" keeps what is saved:",
        super::tools::clock(at),
        line.as_ref()
            .map_or(String::new(), |l| format!(" saying \"{l}\""))
    )];
    lines.push(format!("- Preset: {preset}."));
    lines.push(format!(
        "- Style: {}.",
        styles
            .iter()
            .enumerate()
            .map(|(n, s)| match n {
                0 => format!("1 {s} (saved)"),
                _ => format!("{} {s}", n + 1),
            })
            .collect::<Vec<_>>()
            .join(", ")
    ));
    lines.push(format!(
        "- Colour set: {} (saved).",
        name_of(document.color_set)
    ));
    if let Some(reason) = missing {
        lines.push(format!("Graphics not drawn: {reason}"));
    }
    lines.push(
        "On a change: `library` `op: use` (`kind: preset` or `kind: style`, `colorSet`). Don't \
         ask again in this run."
            .into(),
    );
    Ok((png, lines.join("\n")))
}

/// The preset's first graphic in each style (its own for it when it has one, else [`FALLBACK_TEMPLATE`]) filled
/// with `line`, drawn light and dark, all at once in a folder of their own.
#[allow(clippy::type_complexity)]
fn graphics(
    styles: &[String],
    all: &[crate::style::Style],
    kinds: &[crate::preset::scenes::GraphicKind],
    line: Option<&str>,
    portrait: bool,
) -> Vec<(String, Vec<Result<RgbaImage, String>>)> {
    let failed = |reason: String| vec![Err(reason.clone()), Err(reason)];
    let folder = match tempfile::tempdir() {
        Ok(folder) => folder,
        Err(e) => {
            return styles
                .iter()
                .map(|_| (FALLBACK_TEMPLATE.to_string(), failed(e.to_string())))
                .collect()
        }
    };
    let canvas = if portrait { (1080, 1920) } else { (1920, 1080) };
    let cancel = AtomicBool::new(false);
    let jobs: Vec<(String, Result<Vec<crate::graphics::render::Spec>, String>)> = styles
        .iter()
        .map(|name| {
            let style = all
                .iter()
                .find(|s| &s.name == name)
                .cloned()
                .unwrap_or_default();
            let template = kinds
                .iter()
                .flat_map(|k| style.own_for(&k.name).chain(&k.graphics))
                .find(|g| crate::graphics::templates::find(g).is_ok())
                .cloned()
                .unwrap_or_else(|| FALLBACK_TEMPLATE.into());
            let specs = (|| {
                let found = crate::graphics::templates::find(&template)?;
                let mut values = serde_json::Map::new();
                if let Some(line) = line {
                    // The longest text the template asks for takes the line.
                    let declared = crate::graphics::parse_declarations(found.html())?;
                    if let Some(slot) = declared
                        .iter()
                        .filter(|d| d.kind == "string")
                        .max_by_key(|d| d.default.as_str().map_or(0, str::len))
                    {
                        values.insert(slot.id.clone(), serde_json::json!(line));
                    }
                }
                let asset = crate::graphics::create(folder.path(), &template, None, &values)?;
                Ok([ColorSet::Light, ColorSet::Dark]
                    .into_iter()
                    .map(|set| {
                        let mut spec = crate::graphics::render::Spec::new(
                            folder.path(),
                            &asset,
                            canvas,
                            found.length_us,
                        );
                        spec.dress(&style, portrait, set);
                        spec
                    })
                    .collect())
            })();
            (template, specs)
        })
        .collect();
    std::thread::scope(|scope| {
        let running: Vec<_> = jobs
            .iter()
            .map(|(template, specs)| {
                let cancel = &cancel;
                let handles: Vec<_> = match specs {
                    Ok(specs) => specs
                        .iter()
                        .map(|spec| {
                            scope.spawn(move || {
                                // Past the entrance, before any exit.
                                let at = (spec.length_us as f64 / 1e6 * 0.6).min(2.5);
                                let png = crate::graphics::render::still(spec, at, cancel)?;
                                Ok(image::load_from_memory(&png)
                                    .map_err(|e| e.to_string())?
                                    .to_rgba8())
                            })
                        })
                        .map(Some)
                        .collect(),
                    Err(_) => Vec::new(),
                };
                (template, specs, handles)
            })
            .collect();
        running
            .into_iter()
            .map(|(template, specs, handles)| {
                let stills = match specs {
                    Err(reason) => failed(reason.clone()),
                    Ok(_) => handles
                        .into_iter()
                        .flatten()
                        .map(|h| h.join().unwrap_or_else(|_| Err("the render failed".into())))
                        .collect(),
                };
                (template.clone(), stills)
            })
            .collect()
    })
}

/// A short line the video says: its first sentence's opening words, from the transcript the
/// captions read (see [`opening`]).
fn said_line(
    root: &std::path::Path,
    document: &crate::project::revision::EditDocument,
) -> Option<String> {
    let keys = document
        .captions
        .track_id
        .iter()
        .cloned()
        .chain(crate::export::caption_candidates(document));
    for key in keys {
        let Some(transcript) = crate::transcript::store::load_transcript(root, &key)
            .ok()
            .flatten()
        else {
            continue;
        };
        if let Some(line) = opening(&transcript.words) {
            return Some(line);
        }
    }
    None
}

/// The styles to show: the project's first, then those asked for, else the user's own newest
/// and the built-ins, up to [`MOST`].
fn candidates(
    ours: &str,
    asked: &[String],
    all: &[crate::style::Style],
) -> Result<Vec<String>, String> {
    let mut out = vec![ours.to_string()];
    let push = |out: &mut Vec<String>, name: &str| {
        if out.len() < MOST && !out.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            out.push(name.to_string());
        }
    };
    if asked.is_empty() {
        let (own, built): (Vec<_>, Vec<_>) =
            all.iter().partition(|s| !crate::style::is_builtin(&s.name));
        for style in own.iter().rev().chain(built.iter()) {
            push(&mut out, &style.name);
        }
    } else {
        for name in asked.iter().map(|n| n.trim()).filter(|n| !n.is_empty()) {
            let found = all
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| {
                    format!(
                        "No style {name}. Styles: {}",
                        all.iter()
                            .map(|s| s.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })?;
            push(&mut out, &found.name);
        }
    }
    Ok(out)
}

/// A moment with no graphic on screen (so nothing waits for a render) and a caption showing
/// (the board is there to show them), a third of the way in if it is free: a moment in a
/// pause moves to the middle of the nearest caption.
fn moment(document: &crate::project::revision::EditDocument, root: &std::path::Path) -> u64 {
    let mut settings = document.captions.clone();
    settings.enabled = true;
    let captions: Vec<(u64, u64)> = crate::export::caption_track_cues(document, &settings, |key| {
        crate::transcript::store::load_transcript(root, key)
            .ok()
            .flatten()
    })
    .unwrap_or_default()
    .into_iter()
    .map(|(_, cue)| (cue.start_us, cue.end_us))
    .filter(|(start, end)| end > start)
    .collect();
    picked(document, &captions)
}

/// [`moment`] with the captions' stretches given.
fn picked(document: &crate::project::revision::EditDocument, captions: &[(u64, u64)]) -> u64 {
    let length = document.sequence.duration_us();
    let graphic_at = |t: u64| {
        document
            .sequence
            .video_tracks()
            .flat_map(|track| &track.clips)
            .filter(|c| document.asset(&c.asset).is_some_and(|a| a.is_graphic()))
            .any(|c| t >= c.start_us && t < c.end_us())
    };
    let captioned = |t: u64| -> Option<u64> {
        if captions.iter().any(|&(start, end)| t >= start && t < end) {
            return Some(t);
        }
        captions
            .iter()
            .map(|&(start, end)| start + (end - start) / 2)
            .filter(|&middle| !graphic_at(middle))
            .min_by_key(|&middle| middle.abs_diff(t))
    };
    let shares = [0.33, 0.5, 0.2, 0.7, 0.1, 0.9];
    let free = || {
        shares
            .iter()
            .map(|share| (length as f64 * share) as u64)
            .filter(|&t| !graphic_at(t))
    };
    free()
        .find_map(captioned)
        .or_else(|| free().next())
        .unwrap_or(length / 3)
}

/// The opening of what is said, for a graphic to show: up to the first sentence's end, at
/// most 12 words, without filler sounds ("Um,") or sound tags ("(laughter)"), with a capital.
fn opening(words: &[crate::transcript::TranscriptWord]) -> Option<String> {
    let words: Vec<&str> = words
        .iter()
        .filter(|w| w.kind == crate::transcript::WordKind::Word)
        .map(|w| w.text.trim())
        .filter(|w| {
            let plain = crate::transcript::edit::normalize(w);
            !plain.is_empty() && !crate::transcript::edit::is_filler_sound(&plain)
        })
        .take(12)
        .collect();
    let end = words
        .iter()
        .position(|w| w.ends_with(['.', '!', '?']))
        .map_or(words.len(), |i| i + 1);
    let line = words[..end].join(" ");
    let mut chars = line.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

fn name_of(set: ColorSet) -> &'static str {
    match set {
        ColorSet::Light => "light",
        ColorSet::Dark => "dark",
    }
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or_default().to_string()
}

fn rgba(frame: &crate::media::VideoFrame) -> Result<RgbaImage, String> {
    let png = super::frames::png(frame)?;
    Ok(image::load_from_memory(&png)
        .map_err(|e| e.to_string())?
        .to_rgba8())
}

/// `image` fitted inside `w`×`h`, centred on the board's grey.
fn fit(image: RgbaImage, w: u32, h: u32) -> RgbaImage {
    if image.dimensions() == (w, h) {
        return image;
    }
    let scale = (w as f32 / image.width() as f32).min(h as f32 / image.height() as f32);
    let (iw, ih) = (
        ((image.width() as f32 * scale) as u32).clamp(1, w),
        ((image.height() as f32 * scale) as u32).clamp(1, h),
    );
    let small = image::imageops::resize(&image, iw, ih, image::imageops::FilterType::Triangle);
    let mut out = RgbaImage::from_pixel(w, h, image::Rgba([38, 38, 42, 255]));
    image::imageops::overlay(
        &mut out,
        &small,
        ((w - iw) / 2) as i64,
        ((h - ih) / 2) as i64,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_check_answers_on_one_board_with_the_saved_picks() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let outputs = (crate::mcp::tools::find("library").unwrap().run)(
            &ctx,
            serde_json::json!({ "kind": "style", "op": "look" }),
        )
        .unwrap();
        let Output::Png(png) = &outputs[0] else {
            panic!("the board comes first")
        };
        let image = image::load_from_memory(png).unwrap();
        // A row a style, four 400-pixel tiles across.
        assert!(image.width() < 1800, "{}", image.width());
        let Output::Text(said) = &outputs[1] else {
            panic!("then the lines")
        };
        for line in [
            "- Preset: ",
            "- Style: 1 ",
            " (saved), 2 ",
            "- Colour set: light (saved).",
            "saying \"Hello there.\"",
        ] {
            assert!(said.contains(line), "{line:?} in:\n{said}");
        }
    }

    #[test]
    fn the_frames_show_a_moment_with_a_caption() {
        const S: u64 = 1_000_000;
        let document = crate::project::revision::EditDocument::from_recording(
            crate::sequence::tests::recording("rec", 30 * S, &[]),
        )
        .unwrap();
        // A third of the way in (10 s) is in a pause: the nearest caption's middle is taken.
        let captions = [(2 * S, 8 * S), (11 * S, 13 * S), (20 * S, 24 * S)];
        assert_eq!(picked(&document, &captions), 12 * S);
        // Said at a third of the way in: that moment stays.
        assert_eq!(picked(&document, &[(9 * S, 12 * S)]), 9_900_000);
        // Nothing transcribed: a third of the way in, as before.
        assert_eq!(picked(&document, &[]), 9_900_000);
    }

    #[test]
    fn the_graphics_line_leaves_out_fillers_and_sound_tags() {
        use crate::transcript::{TranscriptWord, WordKind};
        let words: Vec<TranscriptWord> = [
            ("Um,", WordKind::Word),
            ("(laughter)", WordKind::AudioEvent),
            ("so", WordKind::Word),
            ("uh", WordKind::Word),
            ("today", WordKind::Word),
            ("we", WordKind::Word),
            ("start.", WordKind::Word),
            ("Next", WordKind::Word),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (text, kind))| TranscriptWord {
            id: format!("w-{i}"),
            text: text.into(),
            kind,
            source_start_us: i as u64,
            source_end_us: i as u64 + 1,
            confidence: None,
            speaker: None,
        })
        .collect();
        assert_eq!(opening(&words).as_deref(), Some("So today we start."));
        assert_eq!(opening(&words[..2]), None);
    }

    #[test]
    fn the_projects_style_comes_first_then_the_users_own_then_built_ins() {
        let all = crate::style::builtin();
        let names: Vec<String> = all.iter().map(|s| s.name.clone()).collect();
        let picked = candidates(&names[1], &[], &all).unwrap();
        assert_eq!(picked.len(), all.len().min(MOST));
        assert_eq!(picked[0], names[1]);
        assert!(!picked[1..].contains(&names[1]), "{picked:?}");
        let asked = candidates(&names[0], &[names[1].to_uppercase()], &all).unwrap();
        assert_eq!(asked, vec![names[0].clone(), names[1].clone()]);
        assert!(candidates(&names[0], &["Nope".into()], &all)
            .unwrap_err()
            .starts_with("No style Nope."));
    }
}
