//! Graphics over a video's shots, for research (RES-2, RES-11): when each appears, where it sits,
//! how it comes in and how long it stays. It reads no words.
//!
//! A graphic holds perfectly still, all of it from one moment to another, while the picture goes
//! on. So the video is read in grey at 10 frames a second, each pixel's still stretches are
//! found, and neighbours that start and stop together are one part. A part counts as a graphic
//! when:
//!
//! - it has an edge around it that was not there before it came or after it went, and what was
//!   under it changed; or
//! - it stays the same through a cut, with a clear edge, or a weaker one round something with
//!   detail inside (a flat patch of sky the camera holds still through a cut is not); or
//! - it starts and ends with its shot, but what is around it moves the whole time.
//!
//! What it misses: graphics that never hold still (a wobbling sticker, a clip in a box), ones
//! under half a second, small or faint ones, and a still card that lasts exactly its own shot.
//! Its box can take in a dark patch the graphic touches.
use crate::tied::Tied;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Frames a second read.
const FPS: u32 = 10;
const STEP_US: u64 = 1_000_000 / FPS as u64;
/// Frames are read this wide, grey (their shape kept).
const READ_W: u32 = 320;
/// The video is read in stretches of this length, several at once.
const STRETCH_US: u64 = 60_000_000;
const READERS: usize = 4;
/// A pixel holds still while it stays this close to where it started (grey levels).
const HOLDS: u8 = 14;
/// Frames a part holds at least (0.5 s).
const SHORTEST: usize = 5;
/// Pixels a part has at least, and a whole graphic (0.35% of a 16:9 frame).
const PART: usize = 24;
const WHOLE: usize = 200;
/// The step in grey across a graphic's edge; less will do when it fills its box like a card.
const EDGE: f32 = 45.0;
const CARD_EDGE: f32 = 32.0;
const CARD_FILL: f32 = 0.8;
/// How far what is under a graphic changes as it comes and goes.
const CHANGES: f32 = 36.0;
/// Neighbours inside a part this far apart (grey levels) are detail.
const BUSY: u8 = 12;
/// A box on screen for this share of the video, over cuts, is part of the layout.
const STANDS: f64 = 0.25;

/// How a graphic comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entrance {
    /// There from one frame to the next.
    Cuts,
    /// From small to its size.
    Grows,
    /// From larger to its size: a stamp.
    Lands,
    Fades,
    SlidesFromLeft,
    SlidesFromRight,
    SlidesFromTop,
    SlidesFromBottom,
    /// Word by word or part by part.
    Builds,
}

impl Entrance {
    pub fn words(&self) -> &'static str {
        match self {
            Entrance::Cuts => "cuts in",
            Entrance::Grows => "grows in",
            Entrance::Lands => "lands from larger",
            Entrance::Fades => "fades in",
            Entrance::SlidesFromLeft => "slides in from the left",
            Entrance::SlidesFromRight => "slides in from the right",
            Entrance::SlidesFromTop => "slides in from the top",
            Entrance::SlidesFromBottom => "slides in from the bottom",
            Entrance::Builds => "comes in part by part",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graphic {
    /// On screen, holding still, from here to there.
    pub from_us: u64,
    pub to_us: u64,
    /// Left, top, width and height as shares of the frame.
    pub area: [f32; 4],
    /// Stays through at least one cut.
    pub over_cut: bool,
    /// Part of the layout (a camera frame, a game's own display), not a passing graphic.
    pub standing: bool,
    /// How it comes in, when asked for ([`entrances`]) and clear.
    pub entrance: Option<Entrance>,
    /// When its last part was in place.
    whole_us: u64,
}

#[cfg(test)]
impl Graphic {
    /// A test's graphic on screen `from_us..to_us` at `area`.
    pub fn at(from_us: u64, to_us: u64, area: [f32; 4]) -> Self {
        Graphic {
            from_us,
            to_us,
            area,
            over_cut: false,
            standing: false,
            entrance: None,
            whole_us: from_us,
        }
    }
}

/// What was measured.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub duration_us: u64,
    /// Each graphic found, in order.
    pub found: Vec<Graphic>,
}

impl Reading {
    /// The graphics that come and go, without the layout's own.
    pub fn passing(&self) -> impl Iterator<Item = &Graphic> {
        self.found.iter().filter(|g| !g.standing)
    }

    /// When each passing graphic shows, (from, to).
    pub fn shown(&self) -> Vec<(u64, u64)> {
        self.passing().map(|g| (g.from_us, g.to_us)).collect()
    }

    pub fn per_minute(&self) -> f64 {
        self.passing().count() as f64 / (self.duration_us as f64 / 60e6).max(1.0 / 60.0)
    }

    /// The median time a graphic stays on screen, seconds.
    pub fn median_s(&self) -> Option<f64> {
        let mut lengths: Vec<u64> = self.shown().iter().map(|(a, b)| b - a).collect();
        lengths.sort_unstable();
        (!lengths.is_empty()).then(|| lengths[lengths.len() / 2] as f64 / 1e6)
    }
}

/// Reads all of `path`; `cuts` are where its shots start (the first not included).
pub fn read(path: &Path, cuts: &[u64], stop: &dyn Fn() -> bool) -> Result<Reading, String> {
    let end = super::ffmpeg::duration_us(path)?;
    read_part(path, cuts, (0, end), stop)
}

/// Reads `path` from one time to another.
pub fn read_part(
    path: &Path,
    cuts: &[u64],
    (from_us, to_us): (u64, u64),
    stop: &dyn Fn() -> bool,
) -> Result<Reading, String> {
    let info = super::ffmpeg::probe_video(path)?;
    let w = READ_W as usize;
    let h = (info.height as f64 * w as f64 / info.width.max(1) as f64).round() as usize;
    let h = h.max(8) & !1;
    let program = super::ffmpeg::ffmpeg_path()?;
    let starts: Vec<u64> = (from_us..to_us.max(from_us + 1))
        .step_by(STRETCH_US as usize)
        .collect();
    let mut found = Vec::new();
    let mut frames_read = 0;
    for some in starts.chunks(READERS) {
        if stop() {
            return Err("Stopped".into());
        }
        let next = AtomicUsize::new(0);
        let mut read: Vec<(u64, usize, Vec<Graphic>)> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..some.len())
                .map(|_| {
                    scope.spawn(|| {
                        let mut out = Vec::new();
                        while let Some(&a) = some.get(next.fetch_add(1, Ordering::Relaxed)) {
                            let b = (a + STRETCH_US).min(to_us);
                            let frames = decode(program, path, (a, b), FPS, w, h)?;
                            if frames.is_empty() {
                                continue;
                            }
                            let cuts: Vec<usize> = cuts
                                .iter()
                                .filter(|&&c| c > a && c < b)
                                .map(|c| ((c - a + STEP_US / 2) / STEP_US) as usize)
                                .collect();
                            let graphics = analyse(&frames, w, h, &cuts)
                                .into_iter()
                                .map(|mut g| {
                                    g.from_us += a;
                                    g.to_us += a;
                                    g.whole_us += a;
                                    g
                                })
                                .collect();
                            out.push((a, frames.len(), graphics));
                        }
                        Ok::<_, String>(out)
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|w| {
                    w.join()
                        .map_err(|_| "Reading graphics failed".to_string())?
                })
                .collect::<Result<Vec<_>, _>>()
                .map(|all| all.concat())
        })?;
        read.sort_by_key(|r| r.0);
        for (at, frames, graphics) in read {
            frames_read += frames;
            for g in graphics {
                // One cut in two by the end of a stretch goes on in the next.
                let before = (g.from_us <= at + 2 * STEP_US && at > from_us)
                    .then(|| {
                        found.iter_mut().find(|f: &&mut Graphic| {
                            f.to_us + 2 * STEP_US >= at && f.to_us <= at && same(&f.area, &g.area)
                        })
                    })
                    .flatten();
                match before {
                    Some(f) => {
                        f.to_us = g.to_us;
                        f.over_cut |= g.over_cut;
                    }
                    None => found.push(g),
                }
            }
        }
    }
    if frames_read == 0 {
        return Err("No frames to read".into());
    }
    let duration_us = frames_read as u64 * STEP_US;
    mark_standing(&mut found, duration_us);
    Ok(Reading { duration_us, found })
}

/// Grey frames of a part of `path`.
fn decode(
    program: &Path,
    path: &Path,
    (from_us, to_us): (u64, u64),
    fps: u32,
    w: usize,
    h: usize,
) -> Result<Vec<Vec<u8>>, String> {
    let mut command = Command::new(program);
    crate::graphics::runtime::hide_window(&mut command);
    let mut child = command
        .args(["-hide_banner", "-nostdin", "-loglevel", "error", "-ss"])
        .arg(format!("{:.3}", from_us as f64 / 1e6))
        .arg("-i")
        .arg(path)
        .arg("-t")
        .arg(format!("{:.3}", to_us.saturating_sub(from_us) as f64 / 1e6))
        .args(["-map", "0:v:0", "-an", "-vf"])
        .arg(format!("fps={fps},scale={w}:{h}:flags=area,format=gray"))
        .args(["-f", "rawvideo", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn_tied()
        .map_err(|e| format!("Reading the video could not start: {e}"))?;
    let mut stdout = child.stdout.take().expect("piped");
    let mut frames = Vec::new();
    let mut frame = vec![0u8; w * h];
    while stdout.read_exact(&mut frame).is_ok() {
        frames.push(frame.clone());
    }
    let _ = child.wait();
    Ok(frames)
}

/// One pixel holding still over frames `from..to`.
struct Still {
    pixel: u32,
    from: u32,
    to: u32,
}

/// Every pixel's still stretches, and where each pixel's start in the list.
fn stills(frames: &[Vec<u8>]) -> (Vec<Still>, Vec<usize>) {
    let n = frames.len();
    let mut all = Vec::new();
    let mut first = Vec::with_capacity(frames[0].len() + 1);
    for pixel in 0..frames[0].len() {
        first.push(all.len());
        let mut from = 0;
        for t in 1..=n {
            if t < n && frames[t][pixel].abs_diff(frames[from][pixel]) <= HOLDS {
                continue;
            }
            if t - from >= SHORTEST {
                all.push(Still {
                    pixel: pixel as u32,
                    from: from as u32,
                    to: t as u32,
                });
            }
            from = t;
        }
    }
    first.push(all.len());
    (all, first)
}

fn root(up: &mut [u32], mut i: u32) -> u32 {
    while up[i as usize] != i {
        up[i as usize] = up[up[i as usize] as usize];
        i = up[i as usize];
    }
    i
}

/// Neighbouring pixels that start and stop holding together, as lists of stills.
fn parts(stills: &[Still], first: &[usize], w: usize, h: usize) -> Vec<Vec<u32>> {
    let mut up: Vec<u32> = (0..stills.len() as u32).collect();
    for y in 0..h {
        for x in 0..w {
            let p = y * w + x;
            for (dx, dy) in [(1i32, 0usize), (2, 0), (-1, 1), (0, 1), (1, 1), (0, 2)] {
                let qx = x as i32 + dx;
                if qx < 0 || qx >= w as i32 || y + dy >= h {
                    continue;
                }
                let q = (y + dy) * w + qx as usize;
                for i in first[p]..first[p + 1] {
                    for j in first[q]..first[q + 1] {
                        let (a, b) = (&stills[i], &stills[j]);
                        if a.from.abs_diff(b.from) <= 2 && a.to.abs_diff(b.to) <= 2 {
                            let (ra, rb) = (root(&mut up, i as u32), root(&mut up, j as u32));
                            up[ra as usize] = rb;
                        }
                    }
                }
            }
        }
    }
    let mut groups: HashMap<u32, Vec<u32>> = HashMap::new();
    for i in 0..stills.len() as u32 {
        groups.entry(root(&mut up, i)).or_default().push(i);
    }
    groups.into_values().filter(|g| g.len() >= PART).collect()
}

/// A part that is a graphic, in frames and pixels.
#[derive(Clone, Debug)]
struct Part {
    from: usize,
    to: usize,
    /// Left, top, right, bottom.
    bounds: [usize; 4],
    count: usize,
    over_cut: bool,
    /// When its last part was in place.
    whole: usize,
}

/// Finds graphics in grey frames read at [`FPS`].
fn analyse(frames: &[Vec<u8>], w: usize, h: usize, cuts: &[usize]) -> Vec<Graphic> {
    let n = frames.len();
    // A cut only counts where most of the picture is another one just after: a flicker is not.
    let cuts: Vec<usize> = cuts
        .iter()
        .copied()
        .filter(|&c| {
            c < 4 || c + 4 >= n || {
                let (x, y) = (&frames[c - 4], &frames[c + 4]);
                let changed = x
                    .iter()
                    .zip(y)
                    .filter(|(a, b)| a.abs_diff(**b) > 20)
                    .count();
                changed * 100 > x.len() * 30
            }
        })
        .collect();
    let (stills, first) = stills(frames);
    let mut mask = vec![false; w * h];
    let mut kept: Vec<Part> = Vec::new();
    for group in parts(&stills, &first, w, h) {
        if group.len() > w * h / 2 {
            continue;
        }
        let pixels: Vec<usize> = group
            .iter()
            .map(|&i| stills[i as usize].pixel as usize)
            .collect();
        let middle = |mut v: Vec<u32>| {
            v.sort_unstable();
            v[v.len() / 2] as usize
        };
        let from = middle(group.iter().map(|&i| stills[i as usize].from).collect());
        let to = middle(group.iter().map(|&i| stills[i as usize].to).collect());
        pixels.iter().for_each(|&p| mask[p] = true);
        if let Some(over_cut) = is_graphic(frames, w, h, &cuts, &pixels, &mask, (from, to)) {
            let bounds = pixels.iter().fold([w, h, 0, 0], |b, &p| {
                let (x, y) = (p % w, p / w);
                [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)]
            });
            kept.push(Part {
                from,
                to,
                bounds,
                count: pixels.len(),
                over_cut,
                whole: from,
            });
        }
        pixels.iter().for_each(|&p| mask[p] = false);
    }
    kept.sort_by_key(|p| (p.from, p.bounds[1], p.bounds[0]));
    join(kept, w, h)
        .into_iter()
        .filter(|p| p.count >= WHOLE)
        .map(|p| Graphic {
            from_us: p.from as u64 * STEP_US,
            to_us: p.to as u64 * STEP_US,
            area: [
                p.bounds[0] as f32 / w as f32,
                p.bounds[1] as f32 / h as f32,
                (p.bounds[2] - p.bounds[0]) as f32 / w as f32,
                (p.bounds[3] - p.bounds[1]) as f32 / h as f32,
            ],
            over_cut: p.over_cut,
            standing: false,
            entrance: None,
            whole_us: p.whole as u64 * STEP_US,
        })
        .collect()
}

/// Whether a part (its `pixels`, set in `mask`) holding over `from..to` is a graphic, and if so
/// whether it stays through a cut.
fn is_graphic(
    frames: &[Vec<u8>],
    w: usize,
    h: usize,
    cuts: &[usize],
    pixels: &[usize],
    mask: &[bool],
    (from, to): (usize, usize),
) -> Option<bool> {
    let n = frames.len();
    let at_cut = |t: usize| t <= 1 || t + 1 >= n || cuts.iter().any(|&c| c.abs_diff(t) <= 2);
    let over_cut = cuts.iter().any(|&c| c > from + 3 && c + 3 < to);
    // Its border: a pixel of it, and ones two and four out.
    let mut border = Vec::new();
    let mut around = Vec::new();
    let (mut bx, mut by) = ((w, 0), (h, 0));
    for &p in pixels {
        let (x, y) = ((p % w) as i32, (p / w) as i32);
        bx = (bx.0.min(x as usize), bx.1.max(x as usize + 1));
        by = (by.0.min(y as usize), by.1.max(y as usize + 1));
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let out = |k: i32| {
                let (x, y) = (x + k * dx, y + k * dy);
                (x >= 0 && y >= 0 && x < w as i32 && y < h as i32)
                    .then(|| y as usize * w + x as usize)
            };
            if let (Some(next), Some(two)) = (out(1), out(2)) {
                if !mask[next] {
                    border.push((p, two));
                    around.extend(out(4).filter(|&q| !mask[q]));
                }
            }
        }
    }
    if border.is_empty() {
        return None;
    }
    let step = |t: usize| {
        let sum: u32 = border
            .iter()
            .map(|&(a, b)| frames[t][a].abs_diff(frames[t][b]) as u32)
            .sum();
        sum as f32 / border.len() as f32
    };
    let edge = (1..4)
        .map(|q| step(from + (to - from) * q / 4))
        .sum::<f32>()
        / 3.0;
    // Over a cut a weaker edge will do, but not round a flat patch: a piece of sky the camera
    // holds still through the cut has a weak edge where it meets the trees.
    if over_cut
        && pixels.len() >= 300
        && (edge >= EDGE || edge >= 28.0 && !plain(frames, w, pixels, mask, (from + to) / 2))
    {
        return Some(true);
    }
    let fill = pixels.len() as f32 / ((bx.1 - bx.0) * (by.1 - by.0)) as f32;
    if edge < EDGE && (edge < CARD_EDGE || fill < CARD_FILL) {
        return None;
    }
    if at_cut(from) && at_cut(to) {
        // From cut to cut: only when what is around it moves while it holds.
        let moving = around
            .iter()
            .filter(|&&q| {
                let (low, high) = (from + 1..to.saturating_sub(1))
                    .fold((255u8, 0u8), |(l, h), t| {
                        (l.min(frames[t][q]), h.max(frames[t][q]))
                    });
                high.saturating_sub(low) > 24
            })
            .count();
        let whole = pixels.len() >= 300 && !around.is_empty();
        return (whole && edge >= 1.3 * EDGE && moving * 10 >= around.len() * 6)
            .then_some(over_cut);
    }
    let hold = (from + to) / 2;
    let changed = |t: usize| {
        let sum: u32 = pixels
            .iter()
            .map(|&p| frames[t][p].abs_diff(frames[hold][p]) as u32)
            .sum();
        sum as f32 / pixels.len() as f32
    };
    let (mut beside, mut change) = (0f32, f32::MAX);
    if !at_cut(from) {
        beside = step(from.saturating_sub(5));
        change = changed(from.saturating_sub(6)).max(changed(from.saturating_sub(4)));
    }
    if !at_cut(to) {
        beside = beside.max(step((to + 4).min(n - 1)));
        change = change.min(changed((to + 3).min(n - 1)).max(changed((to + 5).min(n - 1))));
    }
    (edge >= 2.0 * beside && change >= CHANGES).then_some(over_cut)
}

/// Whether a part is one flat colour inside: under a tenth of its neighbours differ by more than
/// [`BUSY`].
fn plain(frames: &[Vec<u8>], w: usize, pixels: &[usize], mask: &[bool], at: usize) -> bool {
    let (mut pairs, mut busy) = (0usize, 0usize);
    for &p in pixels {
        for q in [p + 1, p + w] {
            if q < mask.len() && mask[q] {
                pairs += 1;
                busy += (frames[at][p].abs_diff(frames[at][q]) > BUSY) as usize;
            }
        }
    }
    busy * 10 < pairs
}

/// Joins parts near each other that leave together: a line's letters, a card's words, words that
/// come one after the other.
fn join(mut all: Vec<Part>, w: usize, h: usize) -> Vec<Part> {
    let gap =
        |a: (usize, usize), b: (usize, usize)| b.0.saturating_sub(a.1).max(a.0.saturating_sub(b.1));
    let mut i = 0;
    while i < all.len() {
        let a = all[i].bounds;
        // Words of one line come and go in the same frames, however wide their gaps.
        let line = |p: &Part, q: &Part| {
            p.from.abs_diff(q.from) <= 1
                && p.to.abs_diff(q.to) <= 1
                && gap((p.bounds[1], p.bounds[3]), (q.bounds[1], q.bounds[3])) == 0
        };
        let near = (0..all.len()).find(|&j| {
            let (p, q) = (&all[i], &all[j]);
            let b = q.bounds;
            j != i
                && p.to.abs_diff(q.to) <= 3
                && p.from.abs_diff(q.from) <= 15
                && gap((a[0], a[2]), (b[0], b[2])) <= if line(p, q) { w / 4 } else { w / 14 }
                && gap((a[1], a[3]), (b[1], b[3])) <= h / 14
        });
        let Some(j) = near else {
            i += 1;
            continue;
        };
        let q = all.remove(j);
        let p = &mut all[if j < i { i - 1 } else { i }];
        p.whole = p.whole.max(q.whole);
        p.over_cut |= q.over_cut;
        p.from = p.from.min(q.from);
        p.to = p.to.max(q.to);
        p.count += q.count;
        p.bounds = [
            a[0].min(q.bounds[0]),
            a[1].min(q.bounds[1]),
            a[2].max(q.bounds[2]),
            a[3].max(q.bounds[3]),
        ];
        i = 0;
    }
    all.sort_by_key(|p| (p.from, p.bounds[1], p.bounds[0]));
    all
}

/// Whether two areas are the same place: they share most of both.
fn same(a: &[f32; 4], b: &[f32; 4]) -> bool {
    let over = |i: usize| (a[i] + a[i + 2]).min(b[i] + b[i + 2]) - a[i].max(b[i]);
    let shared = over(0).max(0.0) * over(1).max(0.0);
    shared > 0.6 * (a[2] * a[3]).max(b[2] * b[3])
}

/// Marks what belongs to the layout: a place that is on screen, over cuts, for a good share of
/// the video.
fn mark_standing(found: &mut [Graphic], duration_us: u64) {
    let stands: Vec<bool> = found
        .iter()
        .map(|g| {
            let there = found.iter().filter(|o| same(&o.area, &g.area));
            let (time, over) = there.fold((0, false), |(t, c), o| {
                (t + o.to_us - o.from_us, c || o.over_cut)
            });
            over && time > 10_000_000 && time as f64 >= STANDS * duration_us as f64
        })
        .collect();
    // So is what holds still inside such a place, such as a shelf behind the person in it.
    let inside = |g: &Graphic| {
        found.iter().zip(&stands).any(|(o, &s)| {
            let within = |i: usize| {
                g.area[i] >= o.area[i] - 0.01
                    && g.area[i] + g.area[i + 2] <= o.area[i] + o.area[i + 2] + 0.01
            };
            s && g.from_us < o.to_us && o.from_us < g.to_us && within(0) && within(1)
        })
    };
    let stands: Vec<bool> = found
        .iter()
        .zip(&stands)
        .map(|(g, &s)| s || inside(g))
        .collect();
    found
        .iter_mut()
        .zip(stands)
        .for_each(|(g, s)| g.standing = s);
}

/// Finds how each passing graphic comes in, from the half second before it holds still, read at
/// 30 frames a second. Ones that are not clear stay without.
pub fn entrances(
    path: &Path,
    found: &mut [Graphic],
    stop: &dyn Fn() -> bool,
) -> Result<(), String> {
    let info = super::ffmpeg::probe_video(path)?;
    let w = READ_W as usize;
    let h = (info.height as f64 * w as f64 / info.width.max(1) as f64).round() as usize;
    let h = h.max(8) & !1;
    let program = super::ffmpeg::ffmpeg_path()?;
    let mut todo: Vec<&mut Graphic> = found.iter_mut().filter(|g| !g.standing).collect();
    for some in todo.chunks_mut(READERS) {
        if stop() {
            return Err("Stopped".into());
        }
        std::thread::scope(|scope| {
            for g in some {
                scope.spawn(|| {
                    let part = (g.from_us.saturating_sub(600_000), g.whole_us + 300_000);
                    let way = decode(program, path, part, 30, w, h)
                        .ok()
                        .and_then(|frames| entrance(&frames, w, h, &g.area));
                    let parts = g.whole_us - g.from_us > 3 * STEP_US;
                    g.entrance = match way {
                        None | Some(Entrance::Cuts) if parts => Some(Entrance::Builds),
                        way => way,
                    };
                });
            }
        });
    }
    Ok(())
}

/// How the picture in `area` of the last frame got there.
fn entrance(frames: &[Vec<u8>], w: usize, h: usize, area: &[f32; 4]) -> Option<Entrance> {
    let last = frames.last()?;
    let (x0, y0) = (area[0] * w as f32, area[1] * h as f32);
    let (bw, bh) = (area[2] * w as f32, area[3] * h as f32);
    let (cx, cy) = (x0 + bw / 2.0, y0 + bh / 2.0);
    // Points spread over the area, up to 40 × 24.
    let (nx, ny) = (
        (bw as usize / 2).clamp(6, 40),
        (bh as usize / 2).clamp(4, 24),
    );
    let points: Vec<(f32, f32)> = (0..ny)
        .flat_map(|j| {
            (0..nx).map(move |i| {
                let at = |k: usize, n: usize, size: f32| ((k as f32 + 0.5) / n as f32 - 0.5) * size;
                (at(i, nx, bw), at(j, ny, bh))
            })
        })
        .collect();
    let want: Vec<f32> = points
        .iter()
        .map(|(x, y)| last[(cy + y) as usize * w + (cx + x) as usize] as f32)
        .collect();
    // How well a frame shows it at a size and place: the correlation, and its strength.
    let shows = |frame: &[u8], scale: f32, dx: f32, dy: f32| -> (f32, f32) {
        let (mut a, mut b) = (Vec::new(), Vec::new());
        for ((x, y), v) in points.iter().zip(&want) {
            let (px, py) = (cx + dx + x * scale, cy + dy + y * scale);
            if px >= 0.0 && py >= 0.0 && px < w as f32 && py < h as f32 {
                a.push(*v);
                b.push(frame[py as usize * w + px as usize] as f32);
            }
        }
        if a.len() * 3 < points.len() {
            return (0.0, 0.0);
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let (ma, mb) = (mean(&a), mean(&b));
        let (mut ab, mut aa, mut bb) = (0.0, 1.0, 1.0);
        for (p, q) in a.iter().zip(&b) {
            ab += (p - ma) * (q - mb);
            aa += (p - ma) * (p - ma);
            bb += (q - mb) * (q - mb);
        }
        (ab / (aa * bb).sqrt(), ab / aa)
    };
    // How strong each half shows in place: a fade is even, words coming one by one are not.
    let halves = |frame: &[u8]| -> [f32; 2] {
        [0, 1].map(|half| {
            let (mut ab, mut aa) = (0.0, 1.0);
            let of = |i: usize| ((i % nx) * 2 >= nx) as usize == half;
            let picked: Vec<(f32, f32)> = points
                .iter()
                .zip(&want)
                .enumerate()
                .filter(|(i, _)| of(*i))
                .map(|(_, ((x, y), v))| {
                    let at = (cy + y) as usize * w + (cx + x) as usize;
                    (*v, frame[at] as f32)
                })
                .collect();
            let n = picked.len().max(1) as f32;
            let ma = picked.iter().map(|p| p.0).sum::<f32>() / n;
            let mb = picked.iter().map(|p| p.1).sum::<f32>() / n;
            for (p, q) in picked {
                ab += (p - ma) * (q - mb);
                aa += (p - ma) * (p - ma);
            }
            ab / aa
        })
    };
    // The first frame from which it is in place.
    let placed = |f: &Vec<u8>| {
        let (like, strength) = shows(f, 1.0, 0.0, 0.0);
        like >= 0.93 && strength >= 0.85
    };
    let there = frames.iter().rposition(|f| !placed(f))? + 1;
    if there < 3 || there >= frames.len() {
        return None;
    }
    // The frames before it, nearest first: how each shows it, and how far from its place.
    let mut ways: Vec<(Entrance, f32)> = Vec::new();
    let mut unclear = 0;
    let mut faintest = f32::MAX;
    let mut hinted = 0f32;
    for f in frames[..there].iter().rev().take(9) {
        let (like, strength) = shows(f, 1.0, 0.0, 0.0);
        if like >= 0.85 && strength >= 0.85 {
            // Settling, all but in place.
            continue;
        }
        let mut best = (like + 0.04, None);
        let mut try_way = |like: f32, way: Entrance, far: f32| {
            if like > best.0 {
                best = (like, Some((way, far)));
            }
        };
        for scale in [
            0.3f32, 0.45, 0.6, 0.72, 0.84, 0.92, 1.08, 1.16, 1.3, 1.5, 1.8,
        ] {
            let way = if scale < 1.0 {
                Entrance::Grows
            } else {
                Entrance::Lands
            };
            try_way(shows(f, scale, 0.0, 0.0).0, way, scale.ln().abs());
        }
        for d in (2..w as i32 / 2).step_by(2).map(|d| d as f32) {
            let far = d / h as f32 * 2.0;
            try_way(shows(f, 1.0, -d, 0.0).0, Entrance::SlidesFromLeft, far);
            try_way(shows(f, 1.0, d, 0.0).0, Entrance::SlidesFromRight, far);
            if d < h as f32 * 0.7 {
                try_way(shows(f, 1.0, 0.0, -d).0, Entrance::SlidesFromTop, far);
                try_way(shows(f, 1.0, 0.0, d).0, Entrance::SlidesFromBottom, far);
            }
        }
        if ways.is_empty() && unclear == 0 {
            hinted = best.0;
        }
        let [left, right] = halves(f);
        match best {
            (like, Some(way)) if like >= 0.65 => ways.push(way),
            _ if like >= 0.6 && strength < 0.9 && (left - right).abs() <= 0.25 => {
                faintest = faintest.min(strength);
                ways.push((Entrance::Fades, 0.3));
            }
            // One smeared by its speed is passed over.
            _ if unclear == 0 => unclear = 1,
            _ => break,
        }
    }
    if ways.is_empty() {
        // Something like it just before, but not clear what: say nothing.
        return (hinted < 0.5).then_some(Entrance::Cuts);
    }
    let far = |way: Entrance| ways.iter().filter(|w| w.0 == way).map(|w| w.1).sum::<f32>();
    let most = ways
        .iter()
        .map(|w| w.0)
        .max_by(|a, b| far(*a).total_cmp(&far(*b)))?;
    // A slide or a size has to go somewhere, and be most of what is seen.
    let all: f32 = ways.iter().map(|w| w.1).sum();
    let faded = most != Entrance::Fades || faintest < 0.5;
    (faded && far(most) >= 0.15 && far(most) > 0.6 * all).then_some(most)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eight seconds of moving footage, cut at 4 s, with four stickers: one slides in from the
    /// left at 1.0 s, one cuts in at 3.2 s and stays over the cut, one grows in at 5.4 s and one
    /// fades in at 5.4 s.
    fn clip(path: &Path) {
        let sticker =
            "color=c=white:s=180x100:r=30:d=8,drawbox=x=20:y=20:w=60:h=60:color=black:t=fill,\
                       drawbox=x=100:y=30:w=60:h=16:color=black:t=fill,\
                       drawbox=x=100:y=60:w=40:h=16:color=black:t=fill";
        let graph = format!(
            "testsrc2=s=640x360:r=30:d=8,scroll=h=0.012:v=0.007,eq=contrast=0.5:saturation=0.5,\
             negate=enable='gte(t,4)',hue=b=2:enable='gte(t,4)'[bg];\
             {sticker},split=3[a][b][c];{sticker},format=yuva420p,fade=t=in:st=5.4:d=0.3:alpha=1[d];\
             [c]scale=w='trunc(180*clip((t-5.4)/0.3,0.1,1)/2)*2':h='trunc(100*clip((t-5.4)/0.3,0.1,1)/2)*2':eval=frame[g];\
             [bg][a]overlay=x='min(-180+240*(t-1)/0.25,60)':y=60:enable='between(t,1,2.8)'[1];\
             [1][b]overlay=x=400:y=200:enable='between(t,3.2,5)'[2];\
             [2][g]overlay=x='150-w/2':y='110-h/2':enable='between(t,5.4,7.4)'[3];\
             [3][d]overlay=x=400:y=200:enable='between(t,5.4,7.4)'[out]"
        );
        let out = Command::new(super::super::ffmpeg::ffmpeg_path().unwrap())
            .args(["-y", "-loglevel", "error", "-filter_complex", &graph])
            .args(["-map", "[out]", "-t", "8", "-pix_fmt", "yuv420p"])
            .arg(path)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    #[test]
    fn graphics_over_moving_footage_are_found_placed_and_timed() {
        if !super::super::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("made.mp4");
        clip(&path);
        let mut read = read(&path, &[4_000_000], &|| false).unwrap();
        entrances(&path, &mut read.found, &|| false).unwrap();
        let want = [
            (1.2, 2.8, [60, 60], false, Entrance::SlidesFromLeft),
            (3.2, 5.0, [400, 200], true, Entrance::Cuts),
            (5.6, 7.4, [60, 60], false, Entrance::Grows),
            (5.6, 7.4, [400, 200], false, Entrance::Fades),
        ];
        assert_eq!(read.found.len(), want.len(), "{:#?}", read.found);
        for (g, (from, to, [x, y], over_cut, way)) in read.found.iter().zip(want) {
            let near = |us: u64, s: f64| (us as f64 / 1e6 - s).abs() <= 0.21;
            assert!(near(g.from_us, from) && near(g.to_us, to), "{g:?}");
            let area = [
                x as f32 / 640.0,
                y as f32 / 360.0,
                180.0 / 640.0,
                100.0 / 360.0,
            ];
            assert!(same(&g.area, &area), "{g:?}");
            assert_eq!((g.over_cut, g.standing), (over_cut, false), "{g:?}");
            assert_eq!(g.entrance, Some(way), "{g:?}");
        }
        assert_eq!(read.passing().count(), 4);
        assert!((29.0..31.0).contains(&read.per_minute()));
        assert!((1.5..2.1).contains(&read.median_s().unwrap()));
    }

    /// A real video: `GRAPHICS_FILE=<video> GRAPHICS_SPAN=60,120 cargo test --lib graphics_probe
    /// -- --ignored --nocapture` prints what this finds there.
    #[test]
    #[ignore]
    fn graphics_probe() {
        let Ok(file) = std::env::var("GRAPHICS_FILE") else {
            return;
        };
        let path = Path::new(&file);
        let span = std::env::var("GRAPHICS_SPAN").unwrap_or("0,60".into());
        let at = |s: &str| (s.parse::<f64>().unwrap() * 1e6) as u64;
        let (a, b) = span.split_once(',').unwrap();
        let found = super::super::transitions::measure(path, &|| false).unwrap();
        let cuts: Vec<u64> = found.transitions.iter().map(|t| t.shot_start()).collect();
        let started = std::time::Instant::now();
        let mut read = read_part(path, &cuts, (at(a), at(b)), &|| false).unwrap();
        entrances(path, &mut read.found, &|| false).unwrap();
        eprintln!("read in {:.1} s", started.elapsed().as_secs_f64());
        for g in &read.found {
            eprintln!("{g:?}");
        }
    }

    #[test]
    fn what_stays_in_its_place_is_layout() {
        let camera = [0.02, 0.02, 0.22, 0.34];
        let mut stays = Graphic::at(0, 40_000_000, camera);
        stays.over_cut = true;
        let mut found = vec![
            stays,
            Graphic::at(5_000_000, 9_000_000, [0.03, 0.05, 0.05, 0.2]),
            Graphic::at(5_000_000, 9_000_000, [0.4, 0.4, 0.2, 0.2]),
        ];
        mark_standing(&mut found, 60_000_000);
        let standing: Vec<bool> = found.iter().map(|g| g.standing).collect();
        assert_eq!(standing, [true, true, false]);
    }
}
