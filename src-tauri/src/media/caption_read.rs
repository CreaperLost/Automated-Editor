//! Captions read from a video's frames, for research (RES-6): where they sit and how big, how
//! many lines and words show at once, their colours and when words come on, measured in the
//! part of the frame the agent says holds them. It reads no letters: the agent reads the words
//! from sharp frames. Caption pixels are the ones that differ from the region as it looks with
//! the least on it (the quietest frames), so it reads captions over a screen or a still shot
//! best. Over footage that moves under them (gameplay), where even the quietest frames differ
//! from that background, caption pixels are instead light letters with a dark outline around
//! them, or the outline: captions over moving footage nearly always have one.
use crate::style::measure::{self, Swatch};
use crate::tied::Tied;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// Frames a second read.
pub const FPS: u32 = 10;
const STEP_US: u64 = 1_000_000 / FPS as u64;
/// The longest stretch read at once.
pub const MAX_US: u64 = 120_000_000;
/// The region is read this wide (its shape kept).
const READ_W: u32 = 960;
/// A pixel this far from the background (summed over R, G, B) is a caption's.
const DIFFERS: i32 = 90;
/// A frame shows a caption when this share of the region is caption pixels.
const SHOWN: f32 = 0.004;
/// Captions change when this share of the region turns on or off between frames.
const CHANGED: f32 = 0.003;
/// Inside a run of changing frames, this many times the calmest frame since is a new change.
const SURGE: f32 = 2.0;
/// The share of frames, quietest first, the background is the median of.
const QUIET: f32 = 0.15;
/// When frames differ from the background over this share of the region at the median, and
/// the quietest ones over [`MOVING_QUIET`], the footage moves under the captions and letters
/// are found by their outline.
const MOVING: f32 = 0.25;
const MOVING_QUIET: f32 = 0.03;
/// Letters at least this light (luma), an outline at most this dark, this close (pixels).
const LIGHT: u32 = 190;
const DARK: u32 = 60;
const NEAR: usize = 3;

/// What was measured. Shares are of the whole frame.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub frames: usize,
    /// The share of the time a caption shows.
    pub shown: f32,
    /// Where caption pixels sit on average, (x, y).
    pub centre: (f32, f32),
    /// The caption's lowest top and highest bottom, as shares of the frame's height.
    pub top: f32,
    pub bottom: f32,
    /// A line's height (letters with outline), as a share of the frame's height.
    pub line_height: f32,
    /// Lines and words on screen when a caption is fullest (medians).
    pub lines: u32,
    pub words: u32,
    /// When captions change: a word comes on, a caption replaces another, one goes.
    pub changes: Vec<u64>,
    pub fill: Option<Swatch>,
    pub outline: Option<Swatch>,
    pub emphasis: Option<Swatch>,
    /// A box behind the letters, when one fills most of the caption.
    pub boxed: Option<Swatch>,
}

/// Reads `region` ([left, top, width, height] as shares) of `path` from `from_us` to `to_us`;
/// `said` (when each word is said, if known) counts the words a caption holds.
pub fn read(
    path: &Path,
    region: [f64; 4],
    from_us: u64,
    to_us: u64,
    said: &[u64],
    stop: &dyn Fn() -> bool,
) -> Result<Reading, String> {
    let info = super::ffmpeg::probe_video(path)?;
    let (vw, vh) = (info.width as f64, info.height as f64);
    let crop_w = ((region[2] * vw) as u32).max(16);
    let crop_h = ((region[3] * vh) as u32).max(16);
    let w = READ_W.min(crop_w) & !1;
    let h = (((crop_h as f64 * w as f64 / crop_w as f64).round() as u32).max(8)) & !1;
    let mut command = Command::new(super::ffmpeg::ffmpeg_path()?);
    crate::graphics::runtime::hide_window(&mut command);
    let mut child = command
        .args(["-hide_banner", "-nostdin", "-loglevel", "error"])
        .args(["-ss", &format!("{:.3}", from_us as f64 / 1e6)])
        .args([
            "-t",
            &format!("{:.3}", to_us.saturating_sub(from_us) as f64 / 1e6),
        ])
        .arg("-i")
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-vf",
            &format!(
                "fps={FPS},crop={crop_w}:{crop_h}:{}:{},scale={w}:{h}:flags=area,format=rgb24",
                (region[0] * vw) as u32,
                (region[1] * vh) as u32
            ),
            "-f",
            "rawvideo",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn_tied()
        .map_err(|e| format!("Reading the video could not start: {e}"))?;
    let mut stdout = child.stdout.take().expect("piped");
    let mut frames = Vec::new();
    let mut frame = vec![0u8; (w * h * 3) as usize];
    loop {
        if stop() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Stopped".into());
        }
        match stdout.read_exact(&mut frame) {
            Ok(()) => frames.push(frame.clone()),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Reading the video failed: {e}"));
            }
        }
    }
    let _ = child.wait();
    if frames.is_empty() {
        return Err("No frames in that stretch".into());
    }
    Ok(analyse(
        &frames, w as usize, h as usize, region, from_us, said,
    ))
}

/// How much a frame has on it: its edges, which captions add.
fn busyness(frame: &[u8], w: usize, h: usize) -> u64 {
    let mut sum = 0u64;
    for y in 0..h {
        for x in 1..w {
            let i = (y * w + x) * 3;
            for c in 0..3 {
                sum += (frame[i + c] as i32 - frame[i - 3 + c] as i32).unsigned_abs() as u64;
            }
        }
    }
    sum
}

/// Rows of `mask` (`w` wide) with caption pixels, as bands (first row, rows).
fn bands(mask: &[bool], w: usize, h: usize) -> Vec<(usize, usize)> {
    let least = (w / 200).max(1);
    let rows: Vec<bool> = (0..h)
        .map(|y| mask[y * w..(y + 1) * w].iter().filter(|m| **m).count() >= least)
        .collect();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut y = 0;
    while y < h {
        if !rows[y] {
            y += 1;
            continue;
        }
        let start = y;
        while y < h && rows[y] {
            y += 1;
        }
        // A gap of a row or two inside a line (between a letter and its accent) joins it.
        match out.last_mut() {
            Some((s, n)) if start - (*s + *n) <= 2 => *n = y - *s,
            _ => out.push((start, y - start)),
        }
    }
    // Specks are not lines.
    let tallest = out.iter().map(|b| b.1).max().unwrap_or(0);
    out.retain(|b| b.1 * 3 >= tallest);
    out
}

/// Words in band (`top`, `rows`) of `mask`: runs of columns with caption pixels, apart by more
/// than a third of the line's height (a space; letters sit closer).
fn words_in(mask: &[bool], w: usize, (top, rows): (usize, usize)) -> u32 {
    let gap = (rows as f32 * 0.3).max(2.0) as usize;
    let cols: Vec<bool> = (0..w)
        .map(|x| (top..top + rows).any(|y| mask[y * w + x]))
        .collect();
    let mut words = 0;
    let mut empty = gap;
    for on in cols {
        if on {
            if empty >= gap {
                words += 1;
            }
            empty = 0;
        } else {
            empty += 1;
        }
    }
    words
}

fn median<T: Copy + Ord>(mut values: Vec<T>) -> Option<T> {
    if values.is_empty() {
        return None;
    }
    values.sort();
    Some(values[values.len() / 2])
}

/// Measures captions in `frames` (packed RGB, `w` x `h`, one every [`STEP_US`] from `from_us`)
/// of `region` of the frame.
pub fn analyse(
    frames: &[Vec<u8>],
    w: usize,
    h: usize,
    region: [f64; 4],
    from_us: u64,
    said: &[u64],
) -> Reading {
    let n = frames.len();
    let px = w * h;
    // The background: each pixel's median over the quietest frames.
    let mut order: Vec<usize> = (0..n).collect();
    let busy: Vec<u64> = frames.iter().map(|f| busyness(f, w, h)).collect();
    order.sort_by_key(|&i| busy[i]);
    let quiet = &order[..((n as f32 * QUIET).ceil() as usize).clamp(1, n)];
    let mut background = vec![0u8; px * 3];
    let mut values = Vec::with_capacity(quiet.len());
    for (i, b) in background.iter_mut().enumerate() {
        values.clear();
        values.extend(quiet.iter().map(|&f| frames[f][i]));
        values.sort_unstable();
        *b = values[values.len() / 2];
    }
    let masks: Vec<Vec<bool>> = frames
        .iter()
        .map(|f| {
            (0..px)
                .map(|p| {
                    (0..3)
                        .map(|c| (f[p * 3 + c] as i32 - background[p * 3 + c] as i32).abs())
                        .sum::<i32>()
                        > DIFFERS
                })
                .collect()
        })
        .collect();
    let share = |m: &Vec<bool>| m.iter().filter(|v| **v).count() as f32 / px as f32;
    // Footage that moves: most frames differ from the background over much of the region,
    // and even the quiet ones somewhat (a box caption on a still screen leaves those clear).
    let median_share = |frames: &mut dyn Iterator<Item = usize>| {
        let mut shares: Vec<u32> = frames.map(|f| (share(&masks[f]) * 1000.0) as u32).collect();
        shares.sort_unstable();
        shares
            .get(shares.len() / 2)
            .map_or(0.0, |s| *s as f32 / 1000.0)
    };
    let moving = median_share(&mut (0..n)) >= MOVING
        && median_share(&mut quiet.iter().copied()) >= MOVING_QUIET;
    if moving {
        let masks: Vec<Vec<bool>> = frames.iter().map(|f| outlined(f, w, h)).collect();
        return measure(frames, &masks, w, h, region, from_us, said);
    }
    let read = measure(frames, &masks, w, h, region, from_us, said);
    // Footage that moves a little (a calm game scene) passes for a still background, and its
    // motion for a caption that never goes: then light letters ringed dark, when found, win.
    if read.shown >= 0.8 && read.outline.is_none() && read.boxed.is_none() {
        let masks: Vec<Vec<bool>> = frames.iter().map(|f| outlined(f, w, h)).collect();
        let ringed = measure(frames, &masks, w, h, region, from_us, said);
        if ringed.outline.is_some() && ringed.fill.as_ref().is_some_and(|f| f.lightness() >= 70.0) {
            return ringed;
        }
    }
    read
}

/// Measures captions whose pixels are `masks` (one per frame).
fn measure(
    frames: &[Vec<u8>],
    masks: &[Vec<bool>],
    w: usize,
    h: usize,
    region: [f64; 4],
    from_us: u64,
    said: &[u64],
) -> Reading {
    let n = frames.len();
    let px = w * h;
    let share = |m: &Vec<bool>| m.iter().filter(|v| **v).count() as f32 / px as f32;
    let shown: Vec<bool> = masks.iter().map(|m| share(m) >= SHOWN).collect();
    // Changes: the start of each run of changing frames, and inside a run (captions that follow
    // each other and pop in) every new surge.
    let mut changes = Vec::new();
    // The least change since the last one counted; `None` outside a run.
    let mut calmest: Option<f32> = None;
    for i in 1..n {
        let flipped = masks[i]
            .iter()
            .zip(&masks[i - 1])
            .filter(|(a, b)| a != b)
            .count() as f32
            / px as f32;
        if flipped < CHANGED || !(shown[i] || shown[i - 1]) {
            calmest = None;
        } else if calmest.is_none_or(|least| flipped >= least * SURGE) {
            changes.push(from_us + i as u64 * STEP_US);
            calmest = Some(flipped);
        } else {
            calmest = calmest.map(|least| least.min(flipped));
        }
    }
    // The fullest moments: a caption just before it goes or is replaced (pixels turn off), and
    // the last frame when one shows then.
    let mut fullest: Vec<usize> = (1..n)
        .filter(|&i| {
            let off = masks[i - 1]
                .iter()
                .zip(&masks[i])
                .filter(|(was, now)| **was && !**now)
                .count() as f32
                / px as f32;
            shown[i - 1] && off >= CHANGED
        })
        .map(|i| i - 1)
        .collect();
    if shown[n - 1] {
        fullest.push(n - 1);
    }
    // Where: caption pixels of the frames that show one. What colour: of the fullest (a
    // karaoke caption is dim until said).
    let (mut sx, mut sy, mut count) = (0f64, 0f64, 0u64);
    let mut pixels = Vec::new();
    for (f, mask) in masks.iter().enumerate() {
        if !shown[f] {
            continue;
        }
        for (p, on) in mask.iter().enumerate() {
            if *on {
                sx += (p % w) as f64;
                sy += (p / w) as f64;
                count += 1;
                if count % 3 == 0 && (fullest.contains(&f) || fullest.is_empty()) {
                    let i = p * 3;
                    pixels.push([frames[f][i], frames[f][i + 1], frames[f][i + 2]]);
                }
            }
        }
    }
    let to_x = |x: f64| (region[0] + (x + 0.5) / w as f64 * region[2]) as f32;
    let to_y = |y: f64| (region[1] + (y + 0.5) / h as f64 * region[3]) as f32;
    let centre = if count > 0 {
        (to_x(sx / count as f64), to_y(sy / count as f64))
    } else {
        (0.0, 0.0)
    };
    // A box fills the caption's whole area; letters leave gaps.
    let solidity: Vec<u32> = masks
        .iter()
        .zip(&shown)
        .filter(|(_, s)| **s)
        .filter_map(|(mask, _)| {
            let on: Vec<usize> = (0..px).filter(|&p| mask[p]).collect();
            let (x0, x1) = (
                on.iter().map(|p| p % w).min()?,
                on.iter().map(|p| p % w).max()?,
            );
            let (y0, y1) = (
                on.iter().map(|p| p / w).min()?,
                on.iter().map(|p| p / w).max()?,
            );
            let area = (x1 - x0 + 1) * (y1 - y0 + 1);
            Some((on.len() * 100 / area.max(1)) as u32)
        })
        .collect();
    let solid = median(solidity).is_some_and(|s| s >= 85);
    let (fill, outline, emphasis, boxed) = colours(&measure::swatches(pixels), solid);
    // Behind a box, the letters are the pixels far from the box's colour.
    let letters: Vec<Vec<bool>> = match &boxed {
        Some(b) => masks
            .iter()
            .zip(frames)
            .map(|(mask, f)| {
                mask.iter()
                    .enumerate()
                    .map(|(p, on)| {
                        *on && (0..3)
                            .map(|c| (f[p * 3 + c] as i32 - b.rgb[c] as i32).abs())
                            .sum::<i32>()
                            > DIFFERS
                    })
                    .collect()
            })
            .collect(),
        None => masks.to_vec(),
    };
    let (mut lines, mut words, mut heights, mut tops, mut bottoms) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let at = |f: usize| from_us + f as u64 * STEP_US;
    let mut spans = Vec::new();
    for (k, &f) in fullest.iter().enumerate() {
        let found = bands(&letters[f], w, h);
        if found.is_empty() {
            continue;
        }
        lines.push(found.len() as u32);
        // With the words' times: the words said while this caption was on (from when it came
        // on, or the caption before went). Without: runs of letters apart by a space.
        let mut start = f;
        let before = if k > 0 { fullest[k - 1] + 1 } else { 0 };
        while start > before && shown[start - 1] {
            start -= 1;
        }
        if said.is_empty() {
            words.push(
                found
                    .iter()
                    .map(|b| words_in(&letters[f], w, *b))
                    .sum::<u32>(),
            );
        }
        spans.push((at(start), at(f) + STEP_US));
        heights.extend(found.iter().map(|b| b.1));
        tops.push(found[0].0);
        bottoms.push(found.last().map_or(0, |b| b.0 + b.1));
    }
    if !said.is_empty() {
        words = said_on(&spans, said);
    }
    let rows_share = |rows: usize| (rows as f64 / h as f64 * region[3]) as f32;
    Reading {
        frames: n,
        shown: shown.iter().filter(|s| **s).count() as f32 / n as f32,
        centre,
        top: median(tops).map_or(0.0, |t| to_y(t as f64 - 0.5)),
        bottom: median(bottoms).map_or(0.0, |b| to_y(b as f64 - 0.5)),
        line_height: median(heights).map_or(0.0, rows_share),
        lines: median(lines).unwrap_or(0),
        words: median(words).unwrap_or(0),
        changes,
        fill,
        outline,
        emphasis,
        boxed,
    }
}

/// How many words each caption holds: every word said counts once, for the caption on screen,
/// which may come on a little after the word starts. Captions with no word of their own (one
/// still animating in) are left out.
fn said_on(spans: &[(u64, u64)], said: &[u64]) -> Vec<u32> {
    let mut words = vec![0u32; spans.len()];
    for t in said {
        let on = spans.iter().rposition(|(from, _)| *from <= t + STEP_US * 2);
        if let Some(k) = on.filter(|&k| *t < spans[k].1) {
            words[k] += 1;
        }
    }
    words.retain(|n| *n > 0);
    words
}

/// Letters over moving footage: light pixels with a dark one near, and those dark ones.
fn outlined(frame: &[u8], w: usize, h: usize) -> Vec<bool> {
    let luma: Vec<u32> = frame
        .chunks_exact(3)
        .map(|p| (p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000)
        .collect();
    // Counts of light and dark pixels in every box from the top-left corner, so a square
    // around a pixel is counted in four reads.
    let integral = |pick: &dyn Fn(u32) -> bool| {
        let mut sums = vec![0u32; (w + 1) * (h + 1)];
        for y in 0..h {
            let mut row = 0;
            for x in 0..w {
                row += pick(luma[y * w + x]) as u32;
                sums[(y + 1) * (w + 1) + x + 1] = sums[y * (w + 1) + x + 1] + row;
            }
        }
        sums
    };
    let light = integral(&|l| l >= LIGHT);
    let dark = integral(&|l| l <= DARK);
    let around = |sums: &[u32], x: usize, y: usize| {
        let (x0, y0) = (x.saturating_sub(NEAR), y.saturating_sub(NEAR));
        let (x1, y1) = ((x + NEAR + 1).min(w), (y + NEAR + 1).min(h));
        sums[y1 * (w + 1) + x1] + sums[y0 * (w + 1) + x0]
            - sums[y0 * (w + 1) + x1]
            - sums[y1 * (w + 1) + x0]
    };
    (0..w * h)
        .map(|p| {
            let (x, y) = (p % w, p / w);
            (luma[p] >= LIGHT && around(&dark, x, y) > 0)
                || (luma[p] <= DARK && around(&light, x, y) > 0)
        })
        .collect()
}

/// The caption's colours from its pixels' main colours: a box when one colour takes most of
/// it, the letters the biggest of the rest, an outline the darkest far from them, an emphasis
/// the most colourful of a smaller share.
fn colours(
    swatches: &[Swatch],
    solid: bool,
) -> (
    Option<Swatch>,
    Option<Swatch>,
    Option<Swatch>,
    Option<Swatch>,
) {
    let mut rest: Vec<&Swatch> = swatches.iter().collect();
    let boxed = rest
        .first()
        .filter(|s| solid && s.share >= 0.5)
        .map(|s| (*s).clone());
    if boxed.is_some() {
        rest.remove(0);
    }
    // A thick dark outline can take more pixels than the letters it rings: then the letters
    // are the big light colour after it.
    if let (Some(first), false) = (rest.first().copied(), boxed.is_some()) {
        let dark = first.chroma() < 50.0 && first.lightness() < 40.0;
        if let Some(i) = rest.iter().position(|s| {
            dark && s.share >= 0.1
                && s.lightness() >= 70.0
                && s.lightness() - first.lightness() >= 40.0
        }) {
            let light = rest.remove(i);
            rest.insert(0, light);
        }
    }
    let fill = rest.first().map(|s| (*s).clone());
    let Some(letters) = fill.clone() else {
        return (None, None, None, boxed);
    };
    let outline = rest
        .iter()
        .skip(1)
        .filter(|s| {
            s.share >= 0.04
                && s.chroma() < 50.0
                && s.lightness() < 40.0
                && (s.lightness() - letters.lightness()).abs() >= 40.0
        })
        .min_by(|a, b| a.lightness().total_cmp(&b.lightness()))
        .filter(|s| s.lightness() < letters.lightness())
        .map(|s| (*s).clone());
    let emphasis = rest
        .iter()
        .skip(1)
        .filter(|s| {
            let hue_apart = {
                let d = (s.hue() - letters.hue()).abs();
                d.min(360.0 - d) >= 30.0 || letters.chroma() < 60.0
            };
            s.chroma() >= 60.0 && (0.02..0.5).contains(&s.share) && hue_apart
        })
        .max_by(|a, b| a.chroma().total_cmp(&b.chroma()))
        .map(|s| (*s).clone());
    (fill, outline, emphasis, boxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A grey frame, `w` x `h`, with blocks ("letters") drawn in `rgb`.
    fn frame(w: usize, h: usize, blocks: &[(usize, usize, usize, usize, [u8; 3])]) -> Vec<u8> {
        let mut f = vec![90u8; w * h * 3];
        for &(x, y, bw, bh, rgb) in blocks {
            for yy in y..y + bh {
                for xx in x..x + bw {
                    f[(yy * w + xx) * 3..(yy * w + xx) * 3 + 3].copy_from_slice(&rgb);
                }
            }
        }
        f
    }

    /// A word of three letters at `x` on a line at `y`, letters 6 wide and 2 apart.
    fn word(x: usize, y: usize, rgb: [u8; 3]) -> Vec<(usize, usize, usize, usize, [u8; 3])> {
        (0..3).map(|i| (x + i * 8, y, 6, 12, rgb)).collect()
    }

    #[test]
    fn words_coming_on_one_at_a_time_are_counted_placed_and_coloured() {
        let (w, h) = (200, 60);
        let white = [250, 250, 250];
        let red = [230, 30, 30];
        let mut frames = Vec::new();
        // Empty, then "one", "one two", "one TWO three" (the middle word red), then empty.
        let words = [word(20, 24, white), word(60, 24, red), word(100, 24, white)];
        for shown in [0, 0, 0, 1, 1, 1, 2, 2, 2, 3, 3, 3, 3, 0, 0, 0] {
            let blocks: Vec<_> = words[..shown].iter().flatten().copied().collect();
            frames.push(frame(w, h, &blocks));
        }
        let read = analyse(&frames, w, h, [0.0, 0.5, 1.0, 0.5], 1_000_000, &[]);
        assert_eq!((read.lines, read.words), (1, 3), "{read:?}");
        // On at 0.3 s, a word at 0.6 and 0.9 s, off at 1.3 s.
        assert_eq!(read.changes, [1_300_000, 1_600_000, 1_900_000, 2_300_000]);
        assert!((read.shown - 10.0 / 16.0).abs() < 0.01);
        // 12 rows of 60 in the lower half: a tenth of the half, a twentieth of the frame.
        assert!(
            (read.line_height - 0.1).abs() < 0.01,
            "{}",
            read.line_height
        );
        assert!(
            read.centre.1 > 0.74 && read.centre.1 < 0.77,
            "{:?}",
            read.centre
        );
        assert_eq!(read.fill.as_ref().unwrap().hex(), "#FAFAFA");
        assert_eq!(read.emphasis.as_ref().unwrap().hex(), "#E61E1E");
        assert!(read.boxed.is_none() && read.outline.is_none());
    }

    #[test]
    fn a_word_counts_for_one_caption_only() {
        // One word at a time, a quarter second each, every caption 0.1 s after its word.
        let spans: Vec<(u64, u64)> = (0..8)
            .map(|i| (100_000 + i * 250_000, 350_000 + i * 250_000))
            .collect();
        let said: Vec<u64> = (0..8).map(|i| i * 250_000).collect();
        let words = said_on(&spans, &said);
        assert_eq!(words.iter().sum::<u32>(), 8);
        assert_eq!(median(words), Some(1));
        // Four words on one caption, and one said after it went.
        let four = said_on(
            &[(0, 1_000_000)],
            &[0, 200_000, 500_000, 900_000, 1_500_000],
        );
        assert_eq!(four, [4]);
    }

    /// A researched video: `CAPTIONS_FILE=<video> CAPTIONS_REGION=left,top,width,height` prints
    /// what is read, with the words of the `transcript.json` beside it.
    #[test]
    #[ignore]
    fn captions_probe() {
        let (Ok(file), Ok(region)) = (
            std::env::var("CAPTIONS_FILE"),
            std::env::var("CAPTIONS_REGION"),
        ) else {
            return;
        };
        let region: Vec<f64> = region.split(',').map(|v| v.parse().unwrap()).collect();
        let path = Path::new(&file);
        let text = std::fs::read_to_string(path.with_file_name("transcript.json")).unwrap();
        let transcript: serde_json::Value = serde_json::from_str(&text).unwrap();
        // A line's words spread evenly over it, as the tool does.
        let said: Vec<u64> = transcript
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|l| {
                let (from, to) = (l["startUs"].as_u64().unwrap(), l["endUs"].as_u64().unwrap());
                let n = l["text"]
                    .as_str()
                    .unwrap()
                    .split_whitespace()
                    .count()
                    .max(1) as u64;
                (0..n).map(move |i| from + i * (to - from) / n)
            })
            .collect();
        let region = [region[0], region[1], region[2], region[3]];
        let read = read(path, region, 0, 60_000_000, &said, &|| false).unwrap();
        eprintln!("{} words known, {read:?}", said.len());
    }

    /// Noise that changes every frame, mid-grey (never as light or dark as a caption).
    fn moving(w: usize, h: usize, seed: u32) -> Vec<u8> {
        (0..w * h * 3)
            .map(|i| {
                let v =
                    (i as u32 ^ seed.wrapping_mul(0x9E37_79B9)).wrapping_mul(2_654_435_761) >> 24;
                (80 + v % 90) as u8
            })
            .collect()
    }

    #[test]
    fn outlined_words_over_moving_footage_are_read_as_light_letters() {
        let (w, h) = (200, 60);
        let mut frames = Vec::new();
        // A white word with a thick black outline on, then off, over footage that moves.
        for (i, on) in [0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0].into_iter().enumerate() {
            let mut f = moving(w, h, i as u32);
            if on == 1 {
                for &(x, y, bw, bh, rgb) in [(60, 18, 64, 24, [10, 10, 10])].iter().chain(&[
                    (64, 22, 14, 16, [250u8, 250, 250]),
                    (82, 22, 14, 16, [250, 250, 250]),
                    (100, 22, 14, 16, [250, 250, 250]),
                ]) {
                    for yy in y..y + bh {
                        for xx in x..x + bw {
                            f[(yy * w + xx) * 3..(yy * w + xx) * 3 + 3].copy_from_slice(&rgb);
                        }
                    }
                }
            }
            frames.push(f);
        }
        let read = analyse(&frames, w, h, [0.0, 0.5, 1.0, 0.5], 0, &[]);
        assert!((read.shown - 5.0 / 12.0).abs() < 0.01, "{read:?}");
        assert_eq!(read.fill.as_ref().unwrap().hex(), "#FAFAFA", "{read:?}");
        assert_eq!(read.outline.as_ref().unwrap().hex(), "#0A0A0A", "{read:?}");
        assert_eq!(read.changes, [200_000, 700_000]);
    }

    #[test]
    fn two_lines_in_a_box_are_two_lines_and_a_box() {
        let (w, h) = (200, 80);
        let dark = [20, 20, 24];
        let white = [250, 250, 250];
        let mut blocks = vec![(10, 10, 180, 60, dark)];
        blocks.extend(word(30, 18, white));
        blocks.extend(word(70, 18, white));
        blocks.extend(word(50, 44, white));
        let shown = frame(w, h, &blocks);
        let empty = frame(w, h, &[]);
        let frames = vec![empty.clone(), shown.clone(), shown.clone(), shown, empty];
        let read = analyse(&frames, w, h, [0.0, 0.0, 1.0, 1.0], 0, &[]);
        assert_eq!(read.boxed.as_ref().unwrap().hex(), "#141418", "{read:?}");
        assert_eq!((read.lines, read.words), (2, 3), "{read:?}");
        assert_eq!(read.fill.as_ref().unwrap().hex(), "#FAFAFA");
    }
}
