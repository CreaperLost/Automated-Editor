//! What a fast transition looks like, for research (RES-10). [`super::transitions`] finds them on
//! a small copy at 10 frames a second, too few to tell a flash from a wipe; this reads each one
//! again at 30 and names it by what the frames between the two shots do:
//!
//! - **Flash:** even the darkest quarter of the picture lifts, all of it at once, towards white or
//!   one colour, then fades away over several frames.
//! - **Dip to black:** even the brightest quarter goes black.
//! - **Graphic wipe:** flat vivid shapes with hard edges cover the picture, or leave it, part by
//!   part (a swoosh of colour bands, drawn ink, slashes).
//! - **Wipe or slide:** one straight edge crossing the frame explains every frame between.
//!
//! Anything else (a camera turning fast, a light in the scene, two cuts close together, a zoom or
//! a whip) stays unnamed: it is better looked at than guessed.
use super::transitions::{Kind, Transition};
use crate::tied::Tied;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Tint {
    White,
    Red,
    Green,
    Blue,
    Yellow,
    Cyan,
    Magenta,
}

/// The way an edge travels.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Look {
    Flash(Tint),
    DipToBlack,
    GraphicWipe,
    Wipe(Way),
    Slide(Way),
    /// Read, and none of these.
    Unnamed,
}

impl Look {
    /// In words, `None` when it has no name.
    pub fn words(&self) -> Option<String> {
        let lower = |s: String| s.to_lowercase();
        Some(match self {
            Look::Flash(tint) => format!("{} flash", lower(format!("{tint:?}"))),
            Look::DipToBlack => "dip to black".into(),
            Look::GraphicWipe => "graphic wipe".into(),
            Look::Wipe(way) => format!("wipe {}", lower(format!("{way:?}"))),
            Look::Slide(way) => format!("slide {}", lower(format!("{way:?}"))),
            Look::Unnamed => return None,
        })
    }
}

const W: usize = 64;
const H: usize = 36;
const FPS: usize = 30;
/// Read from this long before a transition to this long after it, so a flash has faded.
const BEFORE_US: u64 = 200_000;
const AFTER_US: u64 = 450_000;
/// Videos read at once.
const READERS: usize = 4;
/// A flash lifts the darkest quarter by this much (0 to 255); a mix of two channels (yellow,
/// cyan, magenta) by more, as a new shot's sky or sea lifts two as well.
const FLASH: f32 = 35.0;
const FLASH_TWO: f32 = 80.0;
/// A dip drops the brightest quarter by this much, to at most [`BLACK`].
const DIP: f32 = 25.0;
const BLACK: f32 = 14.0;
/// Neighbours this far apart are a hard edge.
const HARD: i32 = 90;
/// A straight edge explains the frames when it misses by at most this share of the two
/// pictures' difference.
const EDGE_FIT: f32 = 0.15;

/// One RGB frame, [`W`] × [`H`].
type Frame = Vec<[u8; 3]>;

/// Names every fast transition not read yet; one that can't be read is [`Look::Unnamed`].
pub fn name(
    path: &Path,
    transitions: &mut [Transition],
    stop: &dyn Fn() -> bool,
) -> Result<(), String> {
    let program = super::ffmpeg::ffmpeg_path()?;
    let todo: Vec<(usize, u64, u64)> = transitions
        .iter()
        .enumerate()
        .filter(|(_, t)| t.kind == Kind::Fast && t.look.is_none())
        .map(|(i, t)| (i, t.start_us, t.end_us))
        .collect();
    for some in todo.chunks(READERS * 4) {
        if stop() {
            return Err("Stopped".into());
        }
        let next = AtomicUsize::new(0);
        let named: Vec<(usize, Look)> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..READERS)
                .map(|_| {
                    scope.spawn(|| {
                        let mut out = Vec::new();
                        while let Some(&(i, a, b)) = some.get(next.fetch_add(1, Ordering::Relaxed))
                        {
                            let from = a.saturating_sub(BEFORE_US);
                            let at = |us: u64| ((us - from) as usize * FPS) / 1_000_000;
                            let span = (at(a).saturating_sub(4), at(b) + 3);
                            let read = window(program, path, from, b + AFTER_US);
                            out.push((i, read.map_or(Look::Unnamed, |f| look(&f, span))));
                        }
                        out
                    })
                })
                .collect();
            workers
                .into_iter()
                .flat_map(|w| w.join().unwrap_or_default())
                .collect()
        });
        for (i, look) in named {
            transitions[i].look = Some(look);
        }
    }
    Ok(())
}

fn window(program: &Path, path: &Path, from_us: u64, to_us: u64) -> Option<Vec<Frame>> {
    let mut command = Command::new(program);
    crate::graphics::runtime::hide_window(&mut command);
    let mut child = command
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-ss"])
        .arg(format!("{:.3}", from_us as f64 / 1e6))
        .arg("-i")
        .arg(path)
        .arg("-t")
        .arg(format!("{:.3}", (to_us - from_us) as f64 / 1e6))
        .args(["-map", "0:v:0", "-an", "-vf"])
        .arg(format!("fps={FPS},scale={W}:{H}:flags=area,format=rgb24"))
        .args(["-f", "rawvideo", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn_tied()
        .ok()?;
    let mut bytes = Vec::new();
    let read = child.stdout.take().expect("piped").read_to_end(&mut bytes);
    let _ = child.wait();
    read.ok()?;
    let frames: Vec<Frame> = bytes
        .chunks_exact(W * H * 3)
        .map(|f| f.chunks_exact(3).map(|p| [p[0], p[1], p[2]]).collect())
        .collect();
    (frames.len() >= 4).then_some(frames)
}

/// The look of a transition from its frames; `span` is where the change itself is.
fn look(frames: &[Frame], span: (usize, usize)) -> Look {
    let last = frames.len() - 1;
    // The exact tests first: an edge or a shape crossing the frame can lift it like a flash.
    if let Some(edge) = straight_edge(&frames[span.0.min(last)..=span.1.min(last)]) {
        return edge;
    }
    let (cover, hard) = drawn(frames);
    if cover >= 0.5 && hard >= 0.03 || covers(frames.iter()) || covers(frames.iter().rev()) {
        return Look::GraphicWipe;
    }
    if let Some(tint) = flash(frames) {
        return Look::Flash(tint);
    }
    if dips(frames) {
        return Look::DipToBlack;
    }
    Look::Unnamed
}

/// Each channel's value at `share` of the pixels, darkest first.
fn level(frame: &Frame, share: f32) -> [f32; 3] {
    std::array::from_fn(|c| {
        let mut count = [0usize; 256];
        for p in frame {
            count[p[c] as usize] += 1;
        }
        let want = (share * (frame.len() - 1) as f32) as usize;
        let mut seen = 0;
        count
            .iter()
            .position(|n| {
                seen += n;
                seen > want
            })
            .unwrap_or(255) as f32
    })
}

/// The colour a flash washes the picture with.
fn flash(frames: &[Frame]) -> Option<Tint> {
    let dark: Vec<[f32; 3]> = frames.iter().map(|f| level(f, 0.25)).collect();
    let (first, last) = (dark[0], *dark.last()?);
    let lift = |i: usize| -> [f32; 3] {
        std::array::from_fn(|c| (dark[i][c] - first[c]).min(dark[i][c] - last[c]))
    };
    let top = |v: [f32; 3]| v[0].max(v[1]).max(v[2]);
    let peak = (0..frames.len()).max_by(|&a, &b| top(lift(a)).total_cmp(&top(lift(b))))?;
    let by = lift(peak);
    let most = top(by);
    let channel = by.iter().position(|&v| v == most)?;
    let least = by[0].min(by[1]).min(by[2]);
    // It fades: a cut through a bright shot drops in one frame.
    let high = dark[peak][channel] - last[channel];
    let fading = dark[peak + 1..]
        .iter()
        .map(|d| d[channel] - last[channel])
        .filter(|v| (0.1 * high..0.92 * high).contains(v))
        .count();
    if most < FLASH || least <= -0.5 * most || fading < 2 {
        return None;
    }
    let on = by.map(|v| v > 0.5 * most);
    let tint = match on {
        [true, true, true] => Tint::White,
        [true, false, false] => Tint::Red,
        [false, true, false] => Tint::Green,
        [false, false, true] => Tint::Blue,
        [true, true, false] => Tint::Yellow,
        [false, true, true] => Tint::Cyan,
        _ => Tint::Magenta,
    };
    let two = on.iter().filter(|&&o| o).count() == 2;
    (!two || most >= FLASH_TWO).then_some(tint)
}

fn dips(frames: &[Frame]) -> bool {
    let light: Vec<[f32; 3]> = frames.iter().map(|f| level(f, 0.75)).collect();
    let (first, last) = (light[0], light[light.len() - 1]);
    light.iter().any(|l| {
        l.iter().all(|&v| v <= BLACK)
            && (0..3).all(|c| first[c] - l[c] >= DIP && last[c] - l[c] >= DIP)
    })
}

fn apart(a: [u8; 3], b: [u8; 3]) -> i32 {
    (0..3)
        .map(|c| (a[c] as i32 - b[c] as i32).abs())
        .max()
        .unwrap_or(0)
}

/// The share of the frame in flat vivid colour (or white) that none of `from` shows there.
fn painted(frame: &Frame, from: &[&Frame]) -> f32 {
    let mut n = 0;
    for y in 0..H - 1 {
        for x in 0..W - 1 {
            let i = y * W + x;
            let p = frame[i];
            let (high, low) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
            n += ((high - low > 110 || low > 215)
                && apart(p, frame[i + 1]) < 12
                && apart(p, frame[i + W]) < 12
                && from.iter().all(|f| apart(p, f[i]) > 40)) as usize;
        }
    }
    n as f32 / ((W - 1) * (H - 1)) as f32
}

/// The share of neighbours across that meet at a hard edge.
fn edges(frame: &Frame) -> f32 {
    frame
        .chunks_exact(W)
        .flat_map(|row| row.windows(2))
        .filter(|p| apart(p[0], p[1]) > HARD)
        .count() as f32
        / (H * (W - 1)) as f32
}

/// Shapes drawn between the shots: the most of the frame painted in colours neither shot has,
/// and the hard edges beyond what either shot has.
fn drawn(frames: &[Frame]) -> (f32, f32) {
    let (first, last) = (&frames[0], &frames[frames.len() - 1]);
    let ends = edges(first).max(edges(last));
    frames.iter().fold((0.0, 0.0), |(cover, hard), f| {
        (
            f32::max(cover, painted(f, &[first, last])),
            f32::max(hard, edges(f) - ends),
        )
    })
}

/// Whether flat colour covers the first picture part by part, its edges hard on the way. Run
/// backwards: whether it uncovers the last one.
fn covers<'a>(frames: impl Iterator<Item = &'a Frame>) -> bool {
    let frames: Vec<&Frame> = frames.collect();
    let shares: Vec<f32> = frames.iter().map(|f| painted(f, &[frames[0]])).collect();
    let Some(peak) = (0..shares.len()).max_by(|&a, &b| shares[a].total_cmp(&shares[b])) else {
        return false;
    };
    let before = edges(frames[0]);
    shares[peak] >= 0.5
        && (1..peak)
            .filter(|&i| (0.12..0.7).contains(&shares[i]) && edges(frames[i]) - before > 0.008)
            .count()
            >= 2
}

/// How a straight-edge transition moves its pictures.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// Nothing moves.
    Wipe,
    /// Both pictures move.
    Push,
    /// The new one slides over the old.
    Cover,
    /// The old one slides off the new.
    Reveal,
}

/// The pixel at `i` when the edge has travelled `gone` pixels `way`.
fn composed(a: &Frame, b: &Frame, mode: Mode, way: Way, gone: usize, i: usize) -> [u8; 3] {
    let (x, y) = (i % W, i / W);
    // Along the way the edge travels, 0 where it ends: `along` counts from there.
    let (along, size) = match way {
        Way::Left => (x, W),
        Way::Right => (W - 1 - x, W),
        Way::Up => (y, H),
        Way::Down => (H - 1 - y, H),
    };
    let place = |k: usize| match way {
        Way::Left => y * W + k,
        Way::Right => y * W + W - 1 - k,
        Way::Up => k * W + x,
        Way::Down => (H - 1 - k) * W + x,
    };
    let edge = size - gone;
    if along < edge {
        a[place(if matches!(mode, Mode::Push | Mode::Reveal) {
            along + gone
        } else {
            along
        })]
    } else {
        b[place(if matches!(mode, Mode::Push | Mode::Cover) {
            along - edge
        } else {
            along
        })]
    }
}

/// A wipe or slide, when one straight edge crossing the frame explains the frames between the
/// first and the last.
fn straight_edge(frames: &[Frame]) -> Option<Look> {
    if frames.len() < 6 {
        return None;
    }
    let (a, b) = (&frames[0], &frames[frames.len() - 1]);
    let miss = |f: &dyn Fn(usize) -> [u8; 3], m: &Frame| -> f32 {
        (0..W * H)
            .map(|i| {
                let (p, q) = (f(i), m[i]);
                (0..3).map(|c| p[c].abs_diff(q[c]) as u32).sum::<u32>()
            })
            .sum::<u32>() as f32
    };
    let whole = miss(&|i| a[i], b) + 1.0;
    let plain = |f: &Frame| {
        let (dark, light) = (level(f, 0.1), level(f, 0.9));
        (0..3).all(|c| light[c] - dark[c] < 40.0)
    };
    // A plain picture fits any edge through it.
    if plain(a) || plain(b) {
        return None;
    }
    let mut best: Option<(f32, Mode, Way)> = None;
    for way in [Way::Left, Way::Right, Way::Up, Way::Down] {
        let size = if matches!(way, Way::Left | Way::Right) {
            W
        } else {
            H
        };
        for mode in [Mode::Wipe, Mode::Push, Mode::Cover, Mode::Reveal] {
            let mut fits = Vec::new();
            let mut travel = Vec::new();
            for m in &frames[1..frames.len() - 1] {
                let (fit, gone) = (0..=size / 2)
                    .map(|k| 2 * k)
                    .map(|gone| (miss(&|i| composed(a, b, mode, way, gone, i), m), gone))
                    .min_by(|x, y| x.0.total_cmp(&y.0))?;
                fits.push(fit / whole);
                travel.push(gone as f32 / size as f32);
            }
            let onward = travel.windows(2).all(|p| p[1] >= p[0] - 0.05);
            let crossing = travel.iter().filter(|p| (0.08..0.92).contains(*p)).count();
            // The frames on the way, not the held ones round them, have to fit.
            let mut on_way: Vec<f32> = fits
                .iter()
                .zip(&travel)
                .filter(|(_, p)| (0.08..0.92).contains(*p))
                .map(|(f, _)| *f)
                .collect();
            on_way.sort_by(f32::total_cmp);
            if !onward || crossing < 3 {
                continue;
            }
            let fit = on_way[on_way.len() / 2];
            // Nothing moving is the simpler reading: a slide has to fit clearly better.
            let bar = best.map_or(f32::MAX, |(f, m, _)| {
                if m == Mode::Wipe && mode != Mode::Wipe {
                    0.8 * f
                } else {
                    f
                }
            });
            if fit < bar {
                best = Some((fit, mode, way));
            }
        }
    }
    let (fit, mode, way) = best?;
    (fit <= EDGE_FIT).then_some(if mode == Mode::Wipe {
        Look::Wipe(way)
    } else {
        Look::Slide(way)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second of one picture, the transition over 0.4 s, a second of the other; its look.
    fn made(filter: &str) -> Look {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("made.mp4");
        let graph = format!(
            "testsrc2=s=640x360:r=30:d=1.4,eq=contrast=0.6:brightness=-0.2:saturation=0.4,format=yuv420p,settb=AVTB[a];\
             testsrc2=s=640x360:r=30:d=1.4,transpose=1,scale=640:360,negate,eq=contrast=0.6:brightness=-0.1:saturation=0.4,setsar=1,format=yuv420p,settb=AVTB[b];\
             {filter}"
        );
        let status = Command::new(super::super::ffmpeg::ffmpeg_path().unwrap())
            .args(["-y", "-loglevel", "error", "-filter_complex", &graph])
            .args(["-map", "[out]", "-t", "2.4", "-pix_fmt", "yuv420p"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let mut all = [Transition {
            kind: Kind::Fast,
            start_us: 1_000_000,
            end_us: 1_400_000,
            look: None,
        }];
        name(&path, &mut all, &|| false).unwrap();
        all[0].look.unwrap()
    }

    #[test]
    fn made_transitions_are_named_with_their_way() {
        if !super::super::ffmpeg::available() {
            return;
        }
        let xfade = |t: &str| {
            made(&format!(
                "[a][b]xfade=transition={t}:duration=0.4:offset=1[out]"
            ))
        };
        // A colour laid over the cut, fading out over 0.4 s.
        let wash = |c: &str| {
            made(&format!(
                "[a][b]xfade=transition=fade:duration=0.034:offset=1[cut];\
                 color=c={c}:s=640x360:r=30:d=2,format=yuva420p,fade=t=out:st=1.05:d=0.35:alpha=1[w];\
                 [cut][w]overlay=enable='gte(t,1)'[out]"
            ))
        };
        let cases: Vec<(&str, Look, Box<dyn Fn() -> Look + Sync>)> = vec![
            (
                "wipe",
                Look::Wipe(Way::Left),
                Box::new(move || xfade("wipeleft")),
            ),
            (
                "wipe",
                Look::Wipe(Way::Down),
                Box::new(move || xfade("wipedown")),
            ),
            (
                "slide",
                Look::Slide(Way::Right),
                Box::new(move || xfade("slideright")),
            ),
            (
                "slide",
                Look::Slide(Way::Up),
                Box::new(move || xfade("slideup")),
            ),
            (
                "black",
                Look::DipToBlack,
                Box::new(move || xfade("fadeblack")),
            ),
            (
                "white",
                Look::Flash(Tint::White),
                Box::new(move || wash("white")),
            ),
            ("red", Look::Flash(Tint::Red), Box::new(move || wash("red"))),
            ("dissolve", Look::Unnamed, Box::new(move || xfade("fade"))),
            (
                "a flat sheet passing over the cut",
                Look::GraphicWipe,
                Box::new(|| {
                    made(
                        "[a][b]xfade=transition=fade:duration=0.034:offset=1.2[cut];\
                         color=c=0xF2402E:s=640x360:r=30:d=2.4[red];\
[cut][red]overlay=x='if(lt(t,1.2),640-640*(t-0.95)/0.2,-640*(t-1.2)/0.2)':\
                         enable='between(t,0.95,1.4)'[out]",
                    )
                }),
            ),
        ];
        let wrong: Vec<String> = std::thread::scope(|scope| {
            let runs: Vec<_> = cases
                .iter()
                .map(|(what, want, run)| (what, want, scope.spawn(run)))
                .collect();
            runs.into_iter()
                .filter_map(|(what, want, run)| {
                    let got = run.join().unwrap();
                    (got != *want).then(|| format!("{what}: {got:?}, not {want:?}"))
                })
                .collect()
        });
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
