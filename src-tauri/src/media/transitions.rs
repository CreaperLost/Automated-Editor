//! Cuts and dissolves in someone else's video, for research (RES-3). FFmpeg's `scdet` (FTG-7,
//! [`super::shots`]) misses animated transitions and takes a popping graphic for a cut; this
//! reads the video once at 10 frames a second on a 64×36 copy and runs two tests:
//!
//! - **Cuts:** the HSV histogram distance from the frame before stands well above its own
//!   neighbourhood (median plus spread over ±1 s), or is large on its own, and most of the
//!   picture changed, so a graphic popping onto part of the frame is not a cut, and neither is
//!   a one-frame flash. When the change goes on over the next frames (a whip, a flash, a zoom
//!   through, shots shorter than a frame here) it is one fast transition with its span. A frame
//!   whose blocks can't be found in the one before ([`super::lost`]) is a cut too: a jump inside
//!   one scene, or in half of a split screen. One where they all can is only the light changing.
//! - **Dissolves:** 0.3–2 s between two held pictures where every middle frame is a blend of the
//!   two ends, the share of the first falling steadily. Fades to and from black count.
//!
//! The same pass gives the change curve RES-5 shows: how much the picture changes every half
//! second.
use super::lost::{self, Lost};
use super::motion;
use crate::tied::Tied;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// One frame read every this long.
pub const STEP_US: u64 = 100_000;
/// The change curve's step: one value every half second.
pub const CHANGE_STEP_US: u64 = 500_000;
const W: usize = 64;
const H: usize = 36;
const PIXELS: usize = W * H;
/// Hue, saturation and value bins of the histogram.
const HUE_BINS: usize = 16;
const SV_BINS: usize = 4;
const BINS: usize = HUE_BINS * SV_BINS * SV_BINS;
/// A cut's histogram distance is at least this, whatever its neighbourhood.
const MIN_CUT: f32 = 0.15;
/// A cut changes at least this share of the picture (a grey step over [`CHANGED_LEVEL`], or a
/// colour turning [`CHANGED_HUE`] hue bins or more).
const CUT_SHARE: f32 = 0.3;
const CHANGED_LEVEL: u8 = 24;
/// Hue bins (of [`HUE_BINS`]) a coloured pixel turns by to count as changed with its grey
/// alone hardly moving: red to blue on flat graphics of one brightness.
const CHANGED_HUE: usize = 2;
/// A change this big over [`STRONG_SHARE`] of the picture is a cut whatever its neighbours, so
/// a montage of quarter-second shots does not raise its own bar.
const STRONG_CUT: f32 = 0.45;
const STRONG_SHARE: f32 = 0.5;
/// A cut or fast transition losing less than this share of its blocks moved nothing: a flash, a
/// flickering light, a coloured filter.
const STILL: f32 = 0.1;
/// A flash is over, and the picture from before it back, within this many frames; one that only
/// lights the picture up (everything still in place) may take longer to fade.
const FLASH_MAX: usize = 4;
const GLOW_MAX: usize = 8;
/// The most frames one fast transition spans; a longer run of change is busy footage.
const FAST_MAX: usize = 10;
/// Dissolve lengths, in steps from the last frame of one picture to the first of the next.
const DISSOLVE_MIN: usize = 3;
const DISSOLVE_MAX: usize = 20;
/// The ends of a dissolve differ by at least this much (mean grey difference, 0 to 1).
const DISSOLVE_ENDS: f32 = 0.08;
/// Ends whose edges correlate over this are one shot whose light changed, not a dissolve.
const SAME_EDGES: f32 = 0.7;
/// The most a middle frame may stray from the blend of the ends, as a share of their difference.
const BLEND_FIT: f32 = 0.25;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Cut,
    Dissolve,
    /// A change over several frames that is not a blend: a whip, a flash, a zoom through, or
    /// shots too short to tell apart at 10 frames a second.
    Fast,
}

/// A change of shot: a cut (start = end), or a dissolve or fast transition from `start_us` to
/// `end_us`.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Transition {
    pub kind: Kind,
    pub start_us: u64,
    pub end_us: u64,
    /// What a fast one looks like, once read ([`super::transition_looks`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<super::transition_looks::Look>,
}

impl Transition {
    /// Where the next shot starts: the cut, or the middle of the dissolve.
    pub fn shot_start(&self) -> u64 {
        (self.start_us + self.end_us) / 2
    }
}

/// What a camera move does.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MoveKind {
    ZoomIn,
    ZoomOut,
    Pan,
}

/// A camera move inside one shot (RES-4): a zoom or a pan, from [`super::motion`]'s steps.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Move {
    pub kind: MoveKind,
    pub start_us: u64,
    pub end_us: u64,
    /// How big the picture is at the end against the start (above 1 in, below 1 out).
    pub scale: f32,
    /// Zooms: where the end's view is centred in the start's picture, as a share of the frame
    /// (0.5, 0.5 is straight in).
    #[serde(default)]
    pub toward: Option<(f32, f32)>,
    /// Where the camera went, as a share of the frame's width and height (right and down
    /// positive). Zooms off the centre move it too.
    pub shift: (f32, f32),
    /// Slow at both ends, fastest in the middle.
    pub eased: bool,
}

/// What one pass over a video finds.
#[derive(Debug, Default, PartialEq)]
pub struct Measured {
    pub transitions: Vec<Transition>,
    /// Zooms and pans, in order.
    pub moves: Vec<Move>,
    /// How much the picture changes, one value every [`CHANGE_STEP_US`]: the mean grey
    /// difference (0 to 255) from the frame half a second before; the first is 0.
    pub change: Vec<u8>,
}

struct Frame {
    grey: Vec<u8>,
    hist: Vec<f32>,
    /// Each pixel's histogram bin, to tell its colour changed where its grey did not.
    bins: Vec<u8>,
}

/// What each frame lost against the one before, and where a flash started.
#[derive(Default)]
struct Steps {
    lost: Vec<Lost>,
    /// Frames the picture changed on and was back as it was soon after.
    flashes: Vec<usize>,
}

/// The copy camera moves are measured on: twice the size of the copy cuts are found on.
const MOTION_W: usize = 2 * W;
const MOTION_H: usize = 2 * H;

/// Reads `path` once and finds its cuts, dissolves, camera moves and change curve.
pub fn measure(path: &Path, stop: &dyn Fn() -> bool) -> Result<Measured, String> {
    let mut command = Command::new(super::ffmpeg::ffmpeg_path()?);
    crate::graphics::runtime::hide_window(&mut command);
    let mut child = command
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-i"])
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-vf",
            &format!(
                "fps={},scale={MOTION_W}:{MOTION_H}:flags=area,format=rgb24",
                1_000_000 / STEP_US
            ),
            "-f",
            "rawvideo",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn_tied()
        .map_err(|e| format!("Reading the video could not start: {e}"))?;
    let mut stderr = child.stderr.take().expect("piped");
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let mut stdout = child.stdout.take().expect("piped");
    let mut frames = Vec::new();
    // steps[i]: how the camera moved from frame i - 1 to frame i.
    let mut steps: Vec<Option<motion::Step>> = Vec::new();
    let mut before: Option<motion::Prepared> = None;
    let mut blocks = Steps::default();
    let mut last_grey: Vec<f32> = Vec::new();
    // Changes that may be a flash: the frame, whether it hid the picture, and the picture before.
    let mut maybe_flash: Vec<(usize, bool, Vec<f32>)> = Vec::new();
    let mut rgb = vec![0u8; MOTION_W * MOTION_H * 3];
    loop {
        if stop() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Stopped".into());
        }
        match stdout.read_exact(&mut rgb) {
            Ok(()) => {
                let (small, grey) = halve(&rgb);
                let this = frame(&small);
                // A plain cut has no camera move to measure.
                let cut = frames.last().is_some_and(|last: &Frame| {
                    hist_distance(&last.hist, &this.hist) >= STRONG_CUT
                        && changed_share(last, &this) >= STRONG_SHARE
                });
                let i = frames.len();
                let step = match i {
                    0 => Lost::default(),
                    _ => lost::lost(&last_grey, &grey.px, MOTION_W, MOTION_H),
                };
                maybe_flash.retain(|(start, moved, picture)| {
                    let since = i - start;
                    if since < 2 {
                        return true;
                    }
                    let back = lost::lost(picture, &grey.px, MOTION_W, MOTION_H);
                    if back.textured >= lost::ENOUGH && back.share < STILL {
                        blocks.flashes.push(*start);
                        return false;
                    }
                    since < if *moved { FLASH_MAX } else { GLOW_MAX }
                });
                if frames
                    .last()
                    .is_some_and(|last| changed_share(last, &this) >= CUT_SHARE)
                {
                    maybe_flash.push((i, step.share >= STILL, std::mem::take(&mut last_grey)));
                }
                blocks.lost.push(step);
                last_grey.clone_from(&grey.px);
                frames.push(this);
                let now = motion::prepare(grey);
                let prior = steps.last().copied().flatten();
                steps.push(match &before {
                    Some(b) if !cut => motion::step(b, &now, prior),
                    _ => None,
                });
                before = Some(now);
            }
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Reading the video failed: {e}"));
            }
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let log = errors.join().unwrap_or_default();
    if !status.success() {
        return Err(format!(
            "Reading the video failed: {}",
            log.lines().last().unwrap_or("").trim()
        ));
    }
    Ok(analyse(&frames, &steps, &blocks))
}

/// The cuts' 64×36 RGB copy (each pixel the mean of four) and the moves' 128×72 grey one.
fn halve(rgb: &[u8]) -> (Vec<u8>, motion::Grey) {
    let mut small = Vec::with_capacity(PIXELS * 3);
    for y in 0..H {
        for x in 0..W {
            for c in 0..3 {
                let at = |dx: usize, dy: usize| {
                    rgb[((2 * y + dy) * MOTION_W + 2 * x + dx) * 3 + c] as u32
                };
                small.push(((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1) + 2) / 4) as u8);
            }
        }
    }
    let grey = rgb
        .chunks_exact(3)
        .map(|p| p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114)
        .collect();
    (small, motion::Grey::new(MOTION_W, MOTION_H, grey))
}

fn frame(rgb: &[u8]) -> Frame {
    let mut grey = Vec::with_capacity(PIXELS);
    let mut hist = vec![0f32; BINS];
    let mut bins = Vec::with_capacity(PIXELS);
    for px in rgb.chunks_exact(3) {
        let (r, g, b) = (px[0] as u32, px[1] as u32, px[2] as u32);
        grey.push(((r * 299 + g * 587 + b * 114) / 1000) as u8);
        let bin = hsv_bin(r, g, b);
        hist[bin] += 1.0 / PIXELS as f32;
        bins.push(bin as u8);
    }
    Frame { grey, hist, bins }
}

/// The histogram bin of one RGB pixel: 16 hues × 4 saturations × 4 values.
fn hsv_bin(r: u32, g: u32, b: u32) -> usize {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let chroma = (max - min) as f32;
    let hue = if chroma == 0.0 {
        0.0
    } else if max == r {
        ((g as f32 - b as f32) / chroma).rem_euclid(6.0)
    } else if max == g {
        (b as f32 - r as f32) / chroma + 2.0
    } else {
        (r as f32 - g as f32) / chroma + 4.0
    };
    let h = ((hue / 6.0 * HUE_BINS as f32) as usize).min(HUE_BINS - 1);
    let s = if max == 0 {
        0
    } else {
        ((chroma / max as f32 * SV_BINS as f32) as usize).min(SV_BINS - 1)
    };
    let v = (max as usize * SV_BINS / 256).min(SV_BINS - 1);
    (h * SV_BINS + s) * SV_BINS + v
}

/// Half the L1 distance between two histograms: 0 the same, 1 nothing in common.
fn hist_distance(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f32>() / 2.0
}

/// Mean grey difference, 0 to 1.
fn grey_distance(a: &[u8], b: &[u8]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| x.abs_diff(*y) as u32)
        .sum::<u32>() as f32
        / (PIXELS as f32 * 255.0)
}

/// The share of pixels that changed noticeably: their grey, or, where both are coloured,
/// their hue.
fn changed_share(a: &Frame, b: &Frame) -> f32 {
    a.grey
        .iter()
        .zip(&b.grey)
        .zip(a.bins.iter().zip(&b.bins))
        .filter(|((x, y), (p, q))| x.abs_diff(**y) > CHANGED_LEVEL || hue_turned(**p, **q))
        .count() as f32
        / PIXELS as f32
}

/// Whether two pixels' bins are both coloured (saturation and value over their lowest bin) and
/// [`CHANGED_HUE`] or more hue bins apart, around the circle.
fn hue_turned(a: u8, b: u8) -> bool {
    let parts = |bin: u8| {
        let bin = bin as usize;
        (
            bin / (SV_BINS * SV_BINS),
            bin / SV_BINS % SV_BINS,
            bin % SV_BINS,
        )
    };
    let ((ha, sa, va), (hb, sb, vb)) = (parts(a), parts(b));
    let coloured = sa > 0 && va > 0 && sb > 0 && vb > 0;
    let apart = ha.abs_diff(hb).min(HUE_BINS - ha.abs_diff(hb));
    coloured && apart >= CHANGED_HUE
}

fn analyse(frames: &[Frame], steps: &[Option<motion::Step>], blocks: &Steps) -> Measured {
    let every = (CHANGE_STEP_US / STEP_US) as usize;
    let change = (0..frames.len())
        .step_by(every)
        .map(|k| {
            if k == 0 {
                0
            } else {
                (grey_distance(&frames[k].grey, &frames[k - every].grey) * 255.0).round() as u8
            }
        })
        .collect();
    let dissolves = find_dissolves(frames);
    let cuts = by_blocks(find_cuts(frames, &dissolves), &dissolves, blocks);
    let at = |i: usize| i as u64 * STEP_US;
    let mut transitions: Vec<Transition> = cuts
        .into_iter()
        .map(|(i, j)| Transition {
            kind: if i == j { Kind::Cut } else { Kind::Fast },
            start_us: at(i),
            end_us: at(j),
            look: None,
        })
        .chain(dissolves.into_iter().map(|(i, j)| Transition {
            kind: Kind::Dissolve,
            start_us: at(i),
            end_us: at(j),
            look: None,
        }))
        .collect();
    transitions.sort_by_key(|t| t.start_us);
    let moves = camera_moves(steps, &transitions);
    Measured {
        transitions,
        moves,
        change,
    }
}

/// A step zooms when its scale differs from 1 by this much (in log): 2.5% a second.
const ZOOM_STEP: f32 = 0.0025;
/// A step pans when the camera moves this share of the frame: 3% a second.
const PAN_STEP: f32 = 0.003;
/// A move counts once the picture grew or shrank by 5%, or the camera went 5% of the frame.
const MOVE_MIN: f32 = 0.05;

/// Zooms and pans: runs of steps the same way inside a shot, one quiet step allowed.
fn camera_moves(steps: &[Option<motion::Step>], transitions: &[Transition]) -> Vec<Move> {
    let at = |i: usize| i as u64 * STEP_US;
    // A step across or inside a transition is not a camera move.
    let in_change = |i: usize| {
        transitions
            .iter()
            .any(|t| at(i) + STEP_US > t.start_us && at(i) <= t.end_us + STEP_US)
    };
    let (cx, cy) = ((MOTION_W - 1) as f32 / 2.0, (MOTION_H - 1) as f32 / 2.0);
    #[derive(Clone, Copy, PartialEq)]
    enum Way {
        In,
        Out,
        Pan(f32, f32),
    }
    let way = |s: &motion::Step| {
        let zoom = s.scale().ln();
        let pan = (-s.tx / MOTION_W as f32, -s.ty / MOTION_H as f32);
        if zoom > ZOOM_STEP {
            Some(Way::In)
        } else if zoom < -ZOOM_STEP {
            Some(Way::Out)
        } else if pan.0.hypot(pan.1) > PAN_STEP {
            Some(Way::Pan(pan.0, pan.1))
        } else {
            None
        }
    };
    let same = |a: Way, b: Way| match (a, b) {
        (Way::Pan(x1, y1), Way::Pan(x2, y2)) => {
            x1 * x2 + y1 * y2 > 0.5 * x1.hypot(y1) * x2.hypot(y2)
        }
        _ => a == b,
    };
    let mut moves = Vec::new();
    // The run: its way, its steps (index, step), and quiet steps since its last.
    let mut run: Option<(Way, Vec<(usize, motion::Step)>, usize)> = None;
    let mut close = |run: &mut Option<(Way, Vec<(usize, motion::Step)>, usize)>| {
        if let Some((w, taken, _)) = run.take() {
            if let Some(m) = finish(w == Way::In, w == Way::Out, &taken, (cx, cy)) {
                moves.push(m);
            }
        }
    };
    for (i, step) in steps.iter().enumerate() {
        let step = step.filter(|_| !in_change(i));
        let this = step.as_ref().and_then(way);
        match (&mut run, this) {
            (Some((w, taken, quiet)), Some(t)) if same(*w, t) => {
                taken.push((i, step.unwrap()));
                *quiet = 0;
                if let Way::Pan(..) = *w {
                    // The run's way is where it went so far.
                    let (sx, sy) = taken.iter().fold((0.0, 0.0), |acc, (_, s)| {
                        (
                            acc.0 - s.tx / MOTION_W as f32,
                            acc.1 - s.ty / MOTION_H as f32,
                        )
                    });
                    *w = Way::Pan(sx, sy);
                }
            }
            (Some((_, taken, quiet)), None) if *quiet == 0 && step.is_some() => {
                taken.push((i, step.unwrap()));
                *quiet = 1;
            }
            _ => {
                close(&mut run);
                if let (Some(t), Some(s)) = (this, step) {
                    run = Some((t, vec![(i, s)], 0));
                }
            }
        }
    }
    close(&mut run);
    moves
}

/// The move a run of steps makes, when it is big enough.
fn finish(
    zoom_in: bool,
    zoom_out: bool,
    taken: &[(usize, motion::Step)],
    centre: (f32, f32),
) -> Option<Move> {
    // A trailing quiet step is not part of the move.
    let mut taken = taken.to_vec();
    if taken.len() > 1 {
        let last = taken.last().unwrap().1;
        if last.scale().ln().abs() <= ZOOM_STEP
            && (last.tx / MOTION_W as f32).hypot(last.ty / MOTION_H as f32) <= PAN_STEP
        {
            taken.pop();
        }
    }
    if taken.len() < 2 {
        return None;
    }
    let scale: f32 = taken.iter().map(|(_, s)| s.scale()).product();
    let shift = taken.iter().fold((0.0, 0.0), |acc, (_, s)| {
        (
            acc.0 - s.tx / MOTION_W as f32,
            acc.1 - s.ty / MOTION_H as f32,
        )
    });
    let zoom = zoom_in || zoom_out;
    if zoom && (scale - 1.0).abs() < MOVE_MIN || !zoom && shift.0.hypot(shift.1) < MOVE_MIN {
        return None;
    }
    let toward = zoom.then(|| {
        // All the steps as one: z = a + ib and t, applied in order (z2·z1, z2·t1 + t2).
        let (mut za, mut zb, mut t) = (1.0f32, 0.0f32, (0.0f32, 0.0f32));
        for (_, s) in &taken {
            t = (s.a * t.0 - s.b * t.1 + s.tx, s.b * t.0 + s.a * t.1 + s.ty);
            (za, zb) = (s.a * za - s.b * zb, s.b * za + s.a * zb);
        }
        // The start's point that lands on the end's centre: -t / z.
        let norm = za * za + zb * zb;
        let p = (-(t.0 * za + t.1 * zb) / norm, -(t.1 * za - t.0 * zb) / norm);
        (
            (p.0 + centre.0) / (MOTION_W - 1) as f32,
            (p.1 + centre.1) / (MOTION_H - 1) as f32,
        )
    });
    let speed: Vec<f32> = taken
        .iter()
        .map(|(_, s)| {
            if zoom {
                s.scale().ln().abs()
            } else {
                (s.tx / MOTION_W as f32).hypot(s.ty / MOTION_H as f32)
            }
        })
        .collect();
    let eased = speed.len() >= 5 && {
        let third = speed.len() / 3;
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
        let middle = mean(&speed[third..speed.len() - third]);
        mean(&speed[..third]) < 0.6 * middle && mean(&speed[speed.len() - third..]) < 0.6 * middle
    };
    let first = taken[0].0;
    let last = taken.last().unwrap().0;
    Some(Move {
        kind: if zoom_in {
            MoveKind::ZoomIn
        } else if zoom_out {
            MoveKind::ZoomOut
        } else {
            MoveKind::Pan
        },
        start_us: (first - 1) as u64 * STEP_US,
        end_us: last as u64 * STEP_US,
        scale,
        toward,
        shift,
        eased,
    })
}

fn median(values: &mut [f32]) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_by(f32::total_cmp);
    values[values.len() / 2]
}

/// Cuts and fast transitions outside the dissolves (frame ranges), as (first frame changed,
/// last frame changed): the same frame for a cut.
fn find_cuts(frames: &[Frame], dissolves: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let n = frames.len();
    let step: Vec<f32> = (0..n)
        .map(|i| {
            if i == 0 {
                0.0
            } else {
                hist_distance(&frames[i - 1].hist, &frames[i].hist)
            }
        })
        .collect();
    let mut found: Vec<(usize, usize)> = Vec::new();
    for i in 1..n {
        if dissolves.iter().any(|&(a, b)| i + 1 >= a && i <= b + 1) {
            continue;
        }
        let lo = i.saturating_sub(10).max(1);
        let hi = (i + 11).min(n);
        let mut around: Vec<f32> = (lo..hi).filter(|&j| j != i).map(|j| step[j]).collect();
        let middle = median(&mut around);
        let mut spread: Vec<f32> = around.iter().map(|v| (v - middle).abs()).collect();
        let spread = median(&mut spread);
        let threshold = (3.0 * middle + 6.0 * spread).max(MIN_CUT);
        let share = changed_share(&frames[i - 1], &frames[i]);
        let strong = step[i] >= STRONG_CUT && share >= STRONG_SHARE;
        if !strong && (step[i] <= threshold || share < CUT_SHARE) {
            continue;
        }
        // A flash: the frame after is the frame before again, or this is the way back.
        let again =
            |x: usize, y: usize| hist_distance(&frames[x].hist, &frames[y].hist) < step[i] * 0.3;
        if (i + 1 < n && again(i - 1, i + 1)) || (i >= 2 && again(i - 2, i)) {
            continue;
        }
        if found.last().is_some_and(|&(_, end)| i <= end + 1) {
            continue;
        }
        // The change goes on over the frames next to it: a fast transition.
        let moving =
            |k: usize| step[k] >= MIN_CUT && changed_share(&frames[k - 1], &frames[k]) >= CUT_SHARE;
        let floor = found.last().map_or(1, |&(_, end)| end + 2);
        let mut start = i;
        while start > floor && i - start < FAST_MAX && moving(start - 1) {
            start -= 1;
        }
        let mut end = i;
        while end + 1 < n && end - start < FAST_MAX && moving(end + 1) {
            end += 1;
        }
        found.push((start, end));
    }
    found
}

/// The cuts the colours show, checked against what the blocks lost: those where nothing moved go,
/// and the jumps the colours hid come in.
fn by_blocks(
    cuts: Vec<(usize, usize)>,
    dissolves: &[(usize, usize)],
    blocks: &Steps,
) -> Vec<(usize, usize)> {
    let lost = &blocks.lost;
    let mut kept: Vec<(usize, usize)> = Vec::new();
    for (start, end) in cuts {
        let near = start.saturating_sub(1)..(end + 2).min(lost.len());
        let still = near.clone().all(|i| lost[i].share < STILL)
            && (start..=end).all(|i| lost.get(i).is_some_and(|l| l.textured >= lost::ENOUGH));
        if !still && !blocks.flashes.contains(&start) {
            kept.push((start, end));
        }
    }
    // A flash's way back can look like a jump.
    let flashes: Vec<(usize, usize)> = blocks
        .flashes
        .iter()
        .map(|&start| (start, start + FLASH_MAX))
        .collect();
    for i in lost::jumps(lost) {
        let inside = |spans: &[(usize, usize)], by: usize| {
            spans.iter().any(|&(a, b)| i + by >= a && i <= b + by)
        };
        if !inside(&kept, 2) && !inside(dissolves, 1) && !inside(&flashes, 0) {
            kept.push((i, i));
        }
    }
    kept.sort_unstable();
    kept
}

/// Dissolves as (first frame changing, first frame fully the next picture).
fn find_dissolves(frames: &[Frame]) -> Vec<(usize, usize)> {
    let n = frames.len();
    let mut out = Vec::new();
    let mut i = 1;
    while i + DISSOLVE_MIN < n {
        let mut best: Option<(f32, usize)> = None;
        for steps in DISSOLVE_MIN..=DISSOLVE_MAX {
            let j = i - 1 + steps;
            if j + 1 >= n {
                break;
            }
            if let Some(score) = dissolve_fit(frames, i - 1, j) {
                if best.is_none_or(|(s, _)| score < s) {
                    best = Some((score, j));
                }
            }
        }
        match best {
            Some((_, j)) => {
                out.push((i, j));
                i = j + 1;
            }
            None => i += 1,
        }
    }
    out
}

/// How well frames `a + 1 .. b` blend from frame `a` to frame `b` (mean misfit, smaller is
/// better), or `None` when they are not a dissolve: the ends are too alike or not held, a
/// step stalls or jumps, or a middle frame is not a blend.
fn dissolve_fit(frames: &[Frame], a: usize, b: usize) -> Option<f32> {
    let (first, last) = (&frames[a].grey, &frames[b].grey);
    let apart = grey_distance(first, last);
    if apart < DISSOLVE_ENDS || hist_distance(&frames[a].hist, &frames[b].hist) < MIN_CUT {
        return None;
    }
    // One shot changing its light (a time-lapse sky) keeps its edges; a dissolve changes them.
    if same_edges(first, last) {
        return None;
    }
    // Held ends: the picture before `a` and after `b` barely moves.
    if (a > 0 && grey_distance(&frames[a - 1].grey, first) > 0.35 * apart)
        || grey_distance(last, &frames[b + 1].grey) > 0.35 * apart
    {
        return None;
    }
    // Every step moves, none jumps.
    let len = (b - a) as f32;
    for k in a + 1..=b {
        let step = grey_distance(&frames[k - 1].grey, &frames[k].grey);
        if step < 0.25 * apart / len || step > 0.6 * apart {
            return None;
        }
    }
    let diff: Vec<f32> = first
        .iter()
        .zip(last)
        .map(|(x, y)| *x as f32 - *y as f32)
        .collect();
    let norm: f32 = diff.iter().map(|d| d * d).sum();
    let mut shares = Vec::new();
    let mut misfit = 0.0;
    for m in &frames[a + 1..b] {
        let towards: Vec<f32> = m
            .grey
            .iter()
            .zip(last)
            .map(|(x, y)| *x as f32 - *y as f32)
            .collect();
        let share = towards.iter().zip(&diff).map(|(t, d)| t * d).sum::<f32>() / norm;
        let off = towards
            .iter()
            .zip(&diff)
            .map(|(t, d)| (t - share * d).powi(2))
            .sum::<f32>()
            .sqrt()
            / norm.sqrt();
        if off > BLEND_FIT || !(-0.1..=1.1).contains(&share) {
            return None;
        }
        if shares.last().is_some_and(|&p: &f32| share > p + 0.05) {
            return None;
        }
        shares.push(share);
        misfit += off;
    }
    Some(misfit / shares.len().max(1) as f32)
}

/// The edges of two pictures match (correlation of their gradients over [`SAME_EDGES`]).
/// A flat picture (black, white) has no edges and matches nothing.
fn same_edges(a: &[u8], b: &[u8]) -> bool {
    let edges = |g: &[u8]| -> Vec<f32> {
        let mut out = Vec::with_capacity(2 * PIXELS);
        for y in 0..H - 1 {
            for x in 0..W - 1 {
                let here = g[y * W + x] as f32;
                out.push(g[y * W + x + 1] as f32 - here);
                out.push(g[(y + 1) * W + x] as f32 - here);
            }
        }
        out
    };
    let (ea, eb) = (edges(a), edges(b));
    let energy = |e: &[f32]| e.iter().map(|v| v * v).sum::<f32>();
    let (na, nb) = (energy(&ea), energy(&eb));
    // Below about one grey level of change a pixel: flat.
    let flat = (2 * PIXELS) as f32;
    if na < flat || nb < flat {
        return false;
    }
    ea.iter().zip(&eb).map(|(x, y)| x * y).sum::<f32>() / (na * nb).sqrt() > SAME_EDGES
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(r: u8, g: u8, b: u8) -> Frame {
        frame(&[r, g, b].repeat(PIXELS))
    }

    fn blend(a: &Frame, b: &Frame, share: f32) -> Frame {
        Frame {
            bins: if share >= 0.5 {
                a.bins.clone()
            } else {
                b.bins.clone()
            },
            grey: a
                .grey
                .iter()
                .zip(&b.grey)
                .map(|(x, y)| (*x as f32 * share + *y as f32 * (1.0 - share)).round() as u8)
                .collect(),
            hist: a
                .hist
                .iter()
                .zip(&b.hist)
                .map(|(x, y)| x * share + y * (1.0 - share))
                .collect(),
        }
    }

    /// A picture with a left-to-right ramp, so blends are not flat.
    fn ramp(tint: u8) -> Frame {
        let mut rgb = Vec::with_capacity(PIXELS * 3);
        for _ in 0..H {
            for x in 0..W {
                let v = (x * 255 / (W - 1)) as u8;
                rgb.extend([v, tint, 255 - v]);
            }
        }
        frame(&rgb)
    }

    #[test]
    fn a_hard_cut_is_found_and_a_flash_is_not() {
        let mut frames: Vec<Frame> = (0..20).map(|_| solid(20, 40, 200)).collect();
        frames.extend((0..20).map(|_| solid(230, 200, 30)));
        frames[30] = solid(255, 255, 255);
        let found = analyse(&frames, &[], &Steps::default());
        assert_eq!(
            found.transitions,
            vec![Transition {
                kind: Kind::Cut,
                start_us: 2_000_000,
                end_us: 2_000_000,
                look: None,
            }]
        );
        assert_eq!(found.change.len(), 8);
        assert!(found.change[4] > 50 && found.change[1] == 0);
    }

    /// Two plain pictures as bright as each other, red then blue (as flat graphics often are):
    /// the grey hardly moves, the colour does, and it is a cut.
    #[test]
    fn a_cut_between_colours_of_one_brightness_is_found() {
        let mut frames: Vec<Frame> = (0..20).map(|_| solid(0xD6, 0x28, 0x28)).collect();
        frames.extend((0..20).map(|_| solid(0x1E, 0x6F, 0xD9)));
        assert!(changed_share(&frames[0], &frames[20]) > 0.9);
        assert_eq!(
            analyse(&frames, &[], &Steps::default()).transitions,
            vec![Transition {
                kind: Kind::Cut,
                start_us: 2_000_000,
                end_us: 2_000_000,
                look: None,
            }]
        );
        // Greys keep their old rule: no hue to compare.
        assert_eq!(
            changed_share(&solid(90, 90, 90), &solid(100, 100, 100)),
            0.0
        );
    }

    #[test]
    fn a_graphic_popping_onto_part_of_the_picture_is_not_a_cut() {
        let plain = solid(20, 40, 200);
        let mut rgb = [20u8, 40, 200].repeat(PIXELS);
        for y in 0..H / 3 {
            for x in 0..W / 3 {
                let p = (y * W + x) * 3;
                rgb[p..p + 3].copy_from_slice(&[255, 255, 0]);
            }
        }
        let mut frames: Vec<Frame> = (0..20).map(|_| solid(20, 40, 200)).collect();
        frames.extend((0..20).map(|_| frame(&rgb)));
        assert!(changed_share(&plain, &frames[25]) < CUT_SHARE);
        assert!(analyse(&frames, &[], &Steps::default())
            .transitions
            .is_empty());
    }

    #[test]
    fn a_dissolve_is_found_with_its_span_and_not_as_cuts() {
        let (a, b) = (ramp(0), solid(240, 220, 40));
        let mut frames: Vec<Frame> = (0..20).map(|_| ramp(0)).collect();
        // Frames 20..28 blend; from frame 29 it is the next picture.
        for k in 1..10 {
            frames.push(blend(&a, &b, 1.0 - k as f32 / 10.0));
        }
        frames.extend((0..20).map(|_| solid(240, 220, 40)));
        let found = analyse(&frames, &[], &Steps::default()).transitions;
        assert_eq!(
            found,
            vec![Transition {
                kind: Kind::Dissolve,
                start_us: 2_000_000,
                end_us: 2_900_000,
                look: None,
            }]
        );
        assert_eq!(found[0].shot_start(), 2_450_000);
    }

    #[test]
    fn a_shot_slowly_changing_its_light_is_not_a_dissolve() {
        // A checked picture, like buildings against a sky, getting darker.
        let lit = |level: f32| Frame {
            grey: (0..PIXELS)
                .map(|p| {
                    let bright = (p % W / 8 + p / W / 6) % 2 == 0;
                    ((if bright { 220.0 } else { 70.0 }) * level) as u8
                })
                .collect(),
            hist: ramp(0).hist,
            bins: ramp(0).bins,
        };
        let mut frames: Vec<Frame> = (0..15).map(|_| lit(1.0)).collect();
        frames.extend((1..10).map(|k| lit(1.0 - k as f32 * 0.06)));
        frames.extend((0..15).map(|_| lit(0.4)));
        assert!(same_edges(&frames[0].grey, &frames[30].grey));
        assert!(!same_edges(&ramp(0).grey, &solid(0, 0, 0).grey));
        assert!(analyse(&frames, &[], &Steps::default())
            .transitions
            .is_empty());
    }

    #[test]
    fn a_short_fade_through_three_frames_counts() {
        let mut frames: Vec<Frame> = (0..15).map(|_| ramp(60)).collect();
        let (a, b) = (ramp(60), solid(0, 0, 0));
        frames.push(blend(&a, &b, 0.66));
        frames.push(blend(&a, &b, 0.33));
        frames.extend((0..15).map(|_| solid(0, 0, 0)));
        let found = analyse(&frames, &[], &Steps::default()).transitions;
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].kind, Kind::Dissolve);
    }

    #[test]
    fn real_footage_gives_one_cut_one_dissolve_and_ignores_a_pop() {
        let Ok(ffmpeg) = super::super::ffmpeg::ffmpeg_path() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cut dissolve pop.mp4");
        // Bars, a 1 s dissolve at 2 s to a gradient, a cut at 5 s to blue, a box popping at 6 s.
        let made = Command::new(ffmpeg)
            .args(["-v", "error", "-y"])
            .args(["-f", "lavfi", "-i", "smptebars=size=320x180:rate=30:d=3"])
            .args(["-f", "lavfi", "-i", "rgbtestsrc=size=320x180:rate=30:d=3"])
            .args([
                "-f",
                "lavfi",
                "-i",
                "color=c=0x2050c0:size=320x180:rate=30:d=3",
            ])
            .args([
                "-filter_complex",
                "[0][1]xfade=transition=fade:duration=1:offset=2[ab];\
                 [2]drawbox=x=0:y=0:w=iw/3:h=ih/3:color=yellow:t=fill:enable='gte(t,1)'[c];\
                 [ab][c]concat=n=2:v=1:a=0,format=yuv420p[v]",
                "-map",
                "[v]",
                "-c:v",
                "libx264",
            ])
            .arg(&path)
            .status()
            .unwrap();
        assert!(made.success());
        let found = measure(&path, &|| false).unwrap();
        let kinds: Vec<Kind> = found.transitions.iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            [Kind::Dissolve, Kind::Cut],
            "{:?}",
            found.transitions
        );
        let dissolve = found.transitions[0];
        assert!(
            dissolve.start_us.abs_diff(2_000_000) <= 200_000,
            "{dissolve:?}"
        );
        assert!(
            dissolve.end_us.abs_diff(3_000_000) <= 200_000,
            "{dissolve:?}"
        );
        assert!(found.transitions[1].start_us.abs_diff(5_000_000) <= 100_000);
        assert_eq!(found.change.len(), 16);
    }

    /// Made footage: a still with texture, zoomed (1.5×, the point at 30%, 40% staying put, from
    /// 1 s to 2 s) or
    /// panned (half the frame to the right from 1 s to 2 s).
    #[test]
    fn camera_moves_are_found_in_made_footage() {
        let Ok(ffmpeg) = super::super::ffmpeg::ffmpeg_path() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let run = |args: &[&str]| {
            let made = Command::new(ffmpeg)
                .args(["-v", "error", "-y"])
                .args(args)
                .current_dir(dir.path())
                .status()
                .unwrap();
            assert!(made.success(), "{args:?}");
        };
        run(&[
            "-f",
            "lavfi",
            "-i",
            "nullsrc=s=2560x1440,geq=lum='128+50*sin(X/23)*cos(Y/17)+40*sin((X+2*Y)/61)+30*cos(X*Y/90000)':cb=128:cr=128",
            "-frames:v",
            "1",
            "still.png",
        ]);
        run(&[
            "-loop", "1", "-framerate", "30", "-t", "4", "-i", "still.png", "-vf",
            "zoompan=z='if(lt(on,30),1,if(lt(on,60),1+0.5*(on-30)/30,1.5))':x='0.3*iw*(1-1/zoom)':y='0.4*ih*(1-1/zoom)':d=1:s=640x360:fps=30,format=yuv420p",
            "-c:v", "libx264", "zoom.mp4",
        ]);
        run(&[
            "-loop", "1", "-framerate", "30", "-t", "3", "-i", "still.png", "-vf",
            "scale=1280:720,crop=640:360:x='if(lt(t,1),0,if(lt(t,2),(t-1)*320,320))':y=100,format=yuv420p",
            "-c:v", "libx264", "pan.mp4",
        ]);
        let zoom = measure(&dir.path().join("zoom.mp4"), &|| false).unwrap();
        assert!(zoom.transitions.is_empty(), "{:?}", zoom.transitions);
        assert_eq!(zoom.moves.len(), 1, "{:?}", zoom.moves);
        let m = zoom.moves[0];
        assert_eq!(m.kind, MoveKind::ZoomIn);
        assert!(
            m.start_us.abs_diff(1_000_000) <= 200_000 && m.end_us.abs_diff(2_000_000) <= 200_000,
            "{m:?}"
        );
        assert!((m.scale - 1.5).abs() < 0.08, "{m:?}");
        // The end's window starts 0.3 · (1 - 1/1.5) = 0.1 across and is 2/3 wide.
        let toward = m.toward.unwrap();
        assert!(
            (toward.0 - 0.433).abs() < 0.04 && (toward.1 - 0.467).abs() < 0.04,
            "{m:?}"
        );
        let pan = measure(&dir.path().join("pan.mp4"), &|| false).unwrap();
        assert_eq!(pan.moves.len(), 1, "{:?}", pan.moves);
        let m = pan.moves[0];
        assert_eq!(m.kind, MoveKind::Pan);
        assert!(
            (m.shift.0 - 0.5).abs() < 0.05 && m.shift.1.abs() < 0.03,
            "{m:?}"
        );
        assert!((m.scale - 1.0).abs() < 0.03, "{m:?}");
    }

    /// A real video: `TRANSITIONS_FILE=<video> cargo test --lib transitions_probe -- --ignored
    /// --nocapture` prints what this finds beside `scdet`'s cuts, and where they disagree.
    #[test]
    #[ignore]
    fn transitions_probe() {
        let Ok(file) = std::env::var("TRANSITIONS_FILE") else {
            return;
        };
        let path = Path::new(&file);
        let started = std::time::Instant::now();
        let mut found = measure(path, &|| false).unwrap();
        super::super::transition_looks::name(path, &mut found.transitions, &|| false).unwrap();
        eprintln!("measured in {:.1} s", started.elapsed().as_secs_f64());
        let scdet = super::super::shots::detect(path).unwrap();
        let s = |us: u64| format!("{:.1}", us as f64 / 1e6);
        for t in &found.transitions {
            let near = scdet
                .iter()
                .any(|c| c.abs_diff(t.shot_start()) <= 300_000 + (t.end_us - t.start_us) / 2);
            eprintln!(
                "{:?} {}-{} {} {}",
                t.kind,
                s(t.start_us),
                s(t.end_us),
                t.look.and_then(|l| l.words()).unwrap_or_default(),
                if near { "" } else { "<- scdet has none" }
            );
        }
        for c in &scdet {
            let near = found
                .transitions
                .iter()
                .any(|t| c.abs_diff(t.shot_start()) <= 300_000 + (t.end_us - t.start_us) / 2);
            if !near {
                eprintln!("scdet only: {}", s(*c));
            }
        }
        eprintln!("ours: {}, scdet: {}", found.transitions.len(), scdet.len());
        for m in &found.moves {
            eprintln!(
                "{:?} {}-{} scale {:.2} toward {:?} shift ({:.2}, {:.2}){}",
                m.kind,
                s(m.start_us),
                s(m.end_us),
                m.scale,
                m.toward
                    .map(|(x, y)| (format!("{x:.2}"), format!("{y:.2}"))),
                m.shift.0,
                m.shift.1,
                if m.eased { " eased" } else { "" }
            );
        }
    }
}
