//! Pop words (HYP-4): short punch words ("NO WAY", "+1 STAR") that bounce in with an
//! overshoot, drawn by the caption renderer in the style's typeface and accent: no HyperFrames
//! render, so they cost nothing. Anchored in a recording's time like a marker, so they follow
//! cuts and come along into a short. Kept off the camera and, at 9:16, off the platform bars.
use super::{
    colorize, rasterize_cue, CaptionCue, CaptionLook, CaptionSettings, CaptionStyle, CueWord,
};
use crate::media::VideoFrame;
use crate::project::revision::EditDocument;
use serde::{Deserialize, Serialize};

/// The most pop words a video holds.
pub const MAX_POP_WORDS: usize = 200;
/// The most characters in one.
pub const MAX_CHARS: usize = 24;
/// How long one stays on screen.
pub const SHOWN_US: u64 = 1_200_000;
/// Its letters' height, as a share of the canvas' short side, once settled.
const SIZE: f32 = 0.09;
/// The biggest it gets in the bounce, as a multiple of its settled size: it is drawn this big
/// once and shown smaller, so the overshoot stays sharp.
pub const PEAK: f32 = 1.3;
/// Where its middle sits, as a share of the canvas height: above the captions.
const MIDDLE_Y: f32 = 0.3;
/// The bounce: starts at this share of its size, springs past 1 and settles.
const FROM: f32 = 0.2;
const DAMPING: f32 = 9.0;
const SPRING_HZ: f32 = 3.2;
const FADE_IN_US: f32 = 60_000.0;
const FADE_OUT_US: f32 = 160_000.0;

/// One pop word.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PopWord {
    pub id: String,
    pub text: String,
    /// When it pops, in its asset's time.
    pub source_us: u64,
    /// The asset whose time `source_us` is in; `None` is the first recording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<String>,
}

/// The words as drawn: one line, capitals (Greek ones without accents), trimmed.
pub fn cleaned(text: &str) -> Result<String, String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return Err("A pop word needs `text`".into());
    }
    if text.chars().count() > MAX_CHARS || text.chars().any(char::is_control) {
        return Err(format!("A pop word is at most {MAX_CHARS} characters"));
    }
    Ok(crate::transcript::language::to_caps(&text))
}

/// Where `word` pops on the edited timeline; `None` when that moment was cut.
pub fn edited_at(word: &PopWord, document: &EditDocument) -> Option<u64> {
    let asset = document.clock_asset(word.media.as_deref())?;
    document
        .asset_clock(asset)
        .source_to_edited_us(word.source_us)
}

/// The pop words that play, as (edited time, index into `document.pop_words`), in order.
pub fn timeline(document: &EditDocument) -> Vec<(u64, usize)> {
    let mut placed: Vec<(u64, usize)> = document
        .pop_words
        .iter()
        .enumerate()
        .filter_map(|(i, w)| Some((edited_at(w, document)?, i)))
        .collect();
    placed.sort();
    placed
}

/// Its size (a share of its settled size, as drawn at [`PEAK`] = 1/`PEAK`) and opacity
/// `age_us` after it pops; `None` once it is gone.
pub fn bounce(age_us: u64) -> Option<(f32, f32)> {
    if age_us >= SHOWN_US {
        return None;
    }
    let t = age_us as f32 / 1e6;
    let wobble = (-DAMPING * t).exp() * (std::f32::consts::TAU * SPRING_HZ * t).cos();
    let scale = 1.0 - (1.0 - FROM) * wobble;
    let left = (SHOWN_US - age_us) as f32;
    let alpha = (age_us as f32 / FADE_IN_US)
        .min(left / FADE_OUT_US)
        .clamp(0.0, 1.0);
    Some((scale, alpha))
}

/// `text` drawn at its peak size for a `canvas_w` x `canvas_h` canvas: the look's typeface
/// and weight, letters in its accent with a dark outline.
pub fn rasterize(
    text: &str,
    look: &CaptionLook,
    canvas_w: u32,
    canvas_h: u32,
) -> Option<VideoFrame> {
    let words: Vec<CueWord> = text
        .split(' ')
        .enumerate()
        .map(|(i, w)| CueWord {
            id: i.to_string(),
            text: w.to_string(),
            start_us: 0,
            end_us: 1,
            emphasis: false,
        })
        .collect();
    let cue = CaptionCue {
        start_us: 0,
        end_us: 1,
        words,
        counts: Default::default(),
    };
    let short = canvas_w.min(canvas_h);
    let settings = CaptionSettings {
        enabled: true,
        // A share of the height it is given: the short side, so a short's are as big.
        font_size_pct: SIZE * PEAK * 100.0,
        text_color: look.accent.clone(),
        style: CaptionStyle::Static,
        emphasis: false,
        outline: true,
        background: false,
        max_lines: 2,
        max_words: 8,
        uppercase: true,
        ..CaptionSettings::default()
    };
    let raster = rasterize_cue(&cue, &settings, look, canvas_w, short)?;
    Some(colorize(&raster, &settings, look, &[]))
}

/// Where a pop word drawn `w` x `h` sits (top left) on a `canvas_w` x `canvas_h` canvas:
/// centred above the captions, moved off `camera` (x, y, w, h) with the captions' rule, and
/// at 9:16 kept off where Shorts, Reels and TikTok draw their bars and buttons.
pub fn place(
    (w, h): (u32, u32),
    (canvas_w, canvas_h): (u32, u32),
    camera: Option<(f32, f32, f32, f32)>,
) -> (u32, u32) {
    let x = canvas_w.saturating_sub(w) / 2;
    let y = ((canvas_h as f32 * MIDDLE_Y) - h as f32 / 2.0).max(0.0) as u32;
    let (x, y) = match camera {
        Some(camera) => super::clear_of_camera((x, y), (w, h), (canvas_w, canvas_h), camera),
        None => (x, y),
    };
    if canvas_h <= canvas_w {
        return (x, y);
    }
    // The platform bands (`mcp::graphic_checks`): the top 8%, the bottom 20%, 5% at each side
    // and the buttons on the right 12% from 45% down.
    let (cw, ch) = (canvas_w as f32, canvas_h as f32);
    let (fw, fh) = (w as f32, h as f32);
    let fy = (y as f32).clamp(ch * 0.08, (ch * 0.8 - fh).max(ch * 0.08));
    let right = if fy + fh > ch * 0.45 { 0.88 } else { 0.95 };
    let fx = (x as f32).clamp(cw * 0.05, (cw * right - fw).max(cw * 0.05));
    (fx.round() as u32, fy.round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_bounces_past_its_size_then_settles_and_fades() {
        let (start, alpha0) = bounce(0).unwrap();
        assert!((start - FROM).abs() < 1e-3 && alpha0 == 0.0);
        let peak = (0..400_000)
            .step_by(10_000)
            .map(|t| bounce(t).unwrap().0)
            .fold(0.0, f32::max);
        assert!(peak > 1.1 && peak <= PEAK, "overshoot {peak}");
        let (settled, alpha) = bounce(800_000).unwrap();
        assert!((settled - 1.0).abs() < 0.02 && alpha == 1.0);
        assert!(bounce(SHOWN_US - 40_000).unwrap().1 < 0.5);
        assert!(bounce(SHOWN_US).is_none());
    }

    #[test]
    fn words_are_one_short_line_in_capitals() {
        assert_eq!(cleaned("  no\n way ").unwrap(), "NO WAY");
        // Greek capitals drop the accent ("ΤΈΛΟΣ" is misspelt).
        assert_eq!(cleaned("τέλος!").unwrap(), "ΤΕΛΟΣ!");
        assert!(cleaned(" ").is_err());
        assert!(cleaned(&"x".repeat(MAX_CHARS + 1)).is_err());
    }

    /// The bands `mcp::graphic_checks` warns about at 9:16, as shares (x, y, w, h).
    const BANDS: [(f32, f32, f32, f32); 5] = [
        (0.0, 0.0, 1.0, 0.08),
        (0.0, 0.8, 1.0, 0.2),
        (0.88, 0.45, 0.12, 0.35),
        (0.0, 0.0, 0.05, 1.0),
        (0.95, 0.0, 0.05, 1.0),
    ];

    fn clear_of(rect: (u32, u32, u32, u32), other: (f32, f32, f32, f32)) -> bool {
        let (x, y, w, h) = (rect.0 as f32, rect.1 as f32, rect.2 as f32, rect.3 as f32);
        x + w <= other.0 || other.0 + other.2 <= x || y + h <= other.1 || other.1 + other.3 <= y
    }

    #[test]
    fn it_draws_at_16_9_and_9_16_off_the_camera_and_the_platform_bars() {
        let look = CaptionLook::plain(&CaptionSettings::default());
        for (cw, ch) in [(1920u32, 1080u32), (1080, 1920)] {
            let frame = rasterize("NO WAY", &look, cw, ch).unwrap();
            // Its letters stand about SIZE x PEAK of the short side, on one line.
            let short = cw.min(ch) as f32;
            assert!(frame.height as f32 > short * SIZE && (frame.height as f32) < short * 0.3);
            assert!(frame.width < cw);
            // The accent shows in its letters (BGRA).
            let accent = crate::project::layout::parse_hex_rgb(&look.accent).unwrap();
            let lit = frame
                .data
                .chunks_exact(4)
                .filter(|p| p[3] > 200 && (0..3).all(|i| p[2 - i].abs_diff(accent[i]) < 30));
            assert!(lit.count() > 500, "{cw}x{ch}: no accent letters");

            let (w, h) = (frame.width, frame.height);
            let free = place((w, h), (cw, ch), None);
            assert_eq!(free.0, (cw - w) / 2);
            // A camera bubble where it would sit: it moves off it.
            let (bx, by) = (free.0 as f32, free.1 as f32);
            let camera = (bx + w as f32 * 0.25, by, w as f32 * 0.5, h as f32);
            let moved = place((w, h), (cw, ch), Some(camera));
            assert!(
                clear_of((moved.0, moved.1, w, h), camera),
                "{cw}x{ch}: {moved:?}"
            );
            if ch > cw {
                for (x, y, bw, bh) in BANDS {
                    let band = (x * cw as f32, y * ch as f32, bw * cw as f32, bh * ch as f32);
                    for at in [free, moved] {
                        assert!(clear_of((at.0, at.1, w, h), band), "{at:?} under {band:?}");
                    }
                }
            }
        }
        // A camera filling the top of a short pushes it down, still above the bottom bar.
        let at = place((600, 200), (1080, 1920), Some((0.0, 0.0, 1080.0, 900.0)));
        assert!(at.1 >= 900 && at.1 + 200 <= 1536, "{at:?}");
    }
}
