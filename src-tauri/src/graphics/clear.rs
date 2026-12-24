//! A graphic never hides the face (GFX-12), in the presets that want it (gaming). What a
//! graphic draws is measured from its render; where that would cover the face at any moment it
//! plays, the whole graphic is slid, and shrunk if it must be, to where the frame is free. Done
//! as the frame is put together, so the video, a clip in another shape and the export agree,
//! and nothing has to be rendered again.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// x, y, w, h as shares of the canvas.
pub type Area = (f64, f64, f64, f64);

/// Renders are looked at on a grid this many cells a side.
pub const GRID: usize = 64;
/// Alpha from which a cell hides what is under it.
const OPAQUE_ALPHA: u8 = 200;
/// Alpha from which a cell shows anything. A wash of it along the canvas edges (a verdict's
/// glow) must not move with the rest: it would show as a box.
const FAINT_ALPHA: u8 = 12;
const WASH_SHARE: f64 = 0.25;
/// What a washed graphic keeps round what it draws, as a share of the canvas.
const CROP_ROOM: f64 = 0.03;
/// A cell counts when it is drawn in this share of the looks: a card flying in passes over
/// cells it does not stay on.
const STAYS: f64 = 0.3;
/// Drawn over this share of the canvas it is a full card, which replaces the picture on
/// purpose.
const CARD_SHARE: f64 = 0.8;
/// Less of the face than this under a graphic is a graze.
const SLIVER: f64 = 0.04;
/// Kept free round the face, as a share of its size.
const FACE_ROOM: f64 = 0.12;
/// Kept to the canvas edges.
const EDGE: f64 = 0.03;
const SCALES: [f64; 8] = [1.0, 0.9, 0.8, 0.7, 0.6, 0.5, 0.42, 0.35];
const STEPS: usize = 32;
/// A graphic this short that reaches across this much of the frame both ways is a hit.
const HIT_US: u64 = 1_000_000;
const HIT_SPAN: f64 = 0.8;
/// Templates that aim at something in the picture, or wipe over all of it: moved, they would
/// point elsewhere.
const AIMED: [&str; 9] = [
    "video-page",
    "arrow",
    "lightning",
    "scratch-hit",
    "energy-burst",
    "flash-cut",
    "swoosh-title",
    "timeline-cut",
    "progress-bar",
];

/// Whether a graphic made from `template` may be moved.
pub fn movable(template: Option<&str>) -> bool {
    template.is_none_or(|t| !AIMED.contains(&t))
}

/// The cells a render draws while it stays on, row by row.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    cells: Vec<bool>,
    /// It tints the canvas's edges too.
    wash: bool,
}

impl Drawn {
    /// From `GRID` x `GRID` alpha pictures, one after another.
    pub fn from_alpha(alpha: &[u8]) -> Option<Self> {
        let looks: Vec<&[u8]> = alpha.chunks_exact(GRID * GRID).collect();
        // The looks with nothing on yet, or any more, say nothing about where it stays.
        let looks: Vec<&[u8]> = looks
            .into_iter()
            .filter(|l| l.iter().any(|&a| a >= OPAQUE_ALPHA))
            .collect();
        if looks.is_empty() {
            return None;
        }
        let needed = (looks.len() as f64 * STAYS).ceil().max(1.0) as usize;
        let cells = (0..GRID * GRID)
            .map(|i| looks.iter().filter(|l| l[i] >= OPAQUE_ALPHA).count() >= needed)
            .collect();
        let edge = |i: usize| {
            let (x, y) = (i % GRID, i / GRID);
            x == 0 || y == 0 || x == GRID - 1 || y == GRID - 1
        };
        let edges = (0..GRID * GRID).filter(|&i| edge(i));
        let faint = |l: &[u8], i: usize| (FAINT_ALPHA..OPAQUE_ALPHA).contains(&l[i]);
        let washed = edges
            .clone()
            .filter(|&i| looks.iter().filter(|l| faint(l, i)).count() >= needed)
            .count();
        let wash = washed as f64 >= WASH_SHARE * edges.count() as f64;
        Some(Self { cells, wash })
    }

    fn share(&self) -> f64 {
        self.cells.iter().filter(|&&c| c).count() as f64 / self.cells.len() as f64
    }

    /// A quick hit over the whole frame (a scratch, a burst) on for `duration_us`: made small in
    /// a corner it would be a mark that means nothing.
    pub fn is_hit(&self, duration_us: u64) -> bool {
        duration_us <= HIT_US
            && self
                .bounds()
                .is_some_and(|b| b.2 >= HIT_SPAN && b.3 >= HIT_SPAN)
    }

    /// The box round what it draws.
    fn bounds(&self) -> Option<Area> {
        let (mut x0, mut y0, mut x1, mut y1) = (GRID, GRID, 0, 0);
        for (i, _) in self.cells.iter().enumerate().filter(|(_, &c)| c) {
            let (x, y) = (i % GRID, i / GRID);
            (x0, y0) = (x0.min(x), y0.min(y));
            (x1, y1) = (x1.max(x + 1), y1.max(y + 1));
        }
        let g = GRID as f64;
        (x1 > x0).then(|| {
            (
                x0 as f64 / g,
                y0 as f64 / g,
                (x1 - x0) as f64 / g,
                (y1 - y0) as f64 / g,
            )
        })
    }

    /// The share of `area` it draws over.
    fn covers(&self, area: Area) -> f64 {
        let steps = 24;
        let mut hits = 0;
        for j in 0..steps {
            for i in 0..steps {
                let x = area.0 + (i as f64 + 0.5) / steps as f64 * area.2;
                let y = area.1 + (j as f64 + 0.5) / steps as f64 * area.3;
                if (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y) {
                    let cell = (y * GRID as f64) as usize * GRID + (x * GRID as f64) as usize;
                    hits += self.cells[cell] as usize;
                }
            }
        }
        hits as f64 / (steps * steps) as f64
    }
}

static MEASURED: AtomicU64 = AtomicU64::new(0);

/// Goes up when a render has been measured in the background: a paused preview draws its frame
/// again, now with the graphic off the face.
pub fn measured() -> u64 {
    MEASURED.load(Ordering::SeqCst)
}

/// What a render at `path` draws, measured once and kept. `wait`: an export needs the answer;
/// without it a render not looked at yet is measured in the background and answers next time.
pub fn drawn(path: &Path, wait: bool) -> Option<Arc<Drawn>> {
    type Kept = HashMap<PathBuf, Option<Option<Arc<Drawn>>>>;
    static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();
    let kept = KEPT.get_or_init(Default::default);
    let lock = || kept.lock().unwrap_or_else(|e| e.into_inner());
    {
        let mut kept = lock();
        match kept.get(path) {
            Some(Some(done)) => return done.clone(),
            // Being measured.
            Some(None) if !wait => return None,
            _ => {}
        }
        kept.insert(path.to_path_buf(), None);
    }
    let measure = move |path: PathBuf| {
        let found = crate::media::ffmpeg::alpha_looks(&path, GRID as u32)
            .ok()
            .and_then(|alpha| Drawn::from_alpha(&alpha))
            .map(Arc::new);
        KEPT.get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(path, Some(found.clone()));
        found
    };
    let path = path.to_path_buf();
    if wait {
        return measure(path);
    }
    std::thread::spawn(move || {
        measure(path);
        MEASURED.fetch_add(1, Ordering::SeqCst);
    });
    None
}

/// What the frame holds while a graphic plays, over all the moments looked at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Around {
    pub faces: Vec<Area>,
    pub cameras: Vec<Area>,
    pub captions: Vec<Area>,
}

/// A graphic drawn `scale` of its size with its middle moved: canvas point `p` lands on
/// `p * scale + shift`, per axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moved {
    pub scale: f64,
    pub shift: (f64, f64),
    /// The part of it that is drawn, where it was made: all of it, or what a glow round the
    /// frame leaves out.
    pub part: Area,
}

impl Moved {
    pub fn area(&self, a: Area) -> Area {
        (
            a.0 * self.scale + self.shift.0,
            a.1 * self.scale + self.shift.1,
            a.2 * self.scale,
            a.3 * self.scale,
        )
    }
}

fn overlap(a: Area, b: Area) -> f64 {
    let w = (a.0 + a.2).min(b.0 + b.2) - a.0.max(b.0);
    let h = (a.1 + a.3).min(b.1 + b.3) - a.1.max(b.1);
    w.max(0.0) * h.max(0.0)
}

/// Where a graphic goes so it leaves the face free; `None` where it already does, or it is a
/// full card. The face comes first, then the camera's part and the captions, then staying the
/// size and the place it was made for.
pub fn place(drawn: &Drawn, around: &Around) -> Option<Moved> {
    if drawn.share() >= CARD_SHARE || !around.faces.iter().any(|&f| drawn.covers(f) > SLIVER) {
        return None;
    }
    let made = drawn.bounds()?;
    let middle = (made.0 + made.2 / 2.0, made.1 + made.3 / 2.0);
    let roomy: Vec<Area> = around
        .faces
        .iter()
        .map(|f| {
            let (rx, ry) = (f.2 * FACE_ROOM, f.3 * FACE_ROOM);
            (f.0 - rx, f.1 - ry, f.2 + 2.0 * rx, f.3 + 2.0 * ry)
        })
        .collect();
    let most = |areas: &[Area], b: Area, of_area: bool| {
        areas
            .iter()
            .map(|&a| overlap(a, b) / if of_area { a.2 * a.3 } else { b.2 * b.3 }.max(1e-9))
            .fold(0.0, f64::max)
    };
    let part = if drawn.wash {
        let (x0, y0) = ((made.0 - CROP_ROOM).max(0.0), (made.1 - CROP_ROOM).max(0.0));
        let x1 = (made.0 + made.2 + CROP_ROOM).min(1.0);
        let y1 = (made.1 + made.3 + CROP_ROOM).min(1.0);
        (x0, y0, x1 - x0, y1 - y0)
    } else {
        (0.0, 0.0, 1.0, 1.0)
    };
    let mut best: Option<(f64, Moved)> = None;
    for scale in SCALES {
        let (w, h) = (made.2 * scale, made.3 * scale);
        let (free_x, free_y) = (1.0 - 2.0 * EDGE - w, 1.0 - 2.0 * EDGE - h);
        if free_x < 0.0 || free_y < 0.0 {
            continue;
        }
        for j in 0..=STEPS {
            for i in 0..=STEPS {
                let b = (
                    EDGE + free_x * i as f64 / STEPS as f64,
                    EDGE + free_y * j as f64 / STEPS as f64,
                    w,
                    h,
                );
                let to = (b.0 + w / 2.0, b.1 + h / 2.0);
                let away = (to.0 - middle.0).hypot(to.1 - middle.1);
                let cost = 100.0 * most(&roomy, b, true)
                    + 4.0 * most(&around.cameras, b, false)
                    + 3.0 * most(&around.captions, b, true)
                    + 5.0 * (1.0 - scale)
                    + away;
                if best.as_ref().is_none_or(|(c, _)| cost < *c) {
                    let shift = (to.0 - middle.0 * scale, to.1 - middle.1 * scale);
                    best = Some((cost, Moved { scale, shift, part }));
                }
            }
        }
    }
    best.map(|(_, moved)| moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(area: Area) -> Drawn {
        let g = GRID as f64;
        let alpha: Vec<u8> = (0..GRID * GRID)
            .map(|i| {
                let (x, y) = ((i % GRID) as f64 / g, (i / GRID) as f64 / g);
                let inside =
                    x >= area.0 && x < area.0 + area.2 && y >= area.1 && y < area.1 + area.3;
                if inside {
                    255
                } else {
                    0
                }
            })
            .collect();
        Drawn::from_alpha(&alpha).unwrap()
    }

    fn face_free(moved: Moved, card: Area, around: &Around) {
        let b = moved.area(card);
        for &f in &around.faces {
            assert_eq!(overlap(f, b), 0.0, "{b:?} over {f:?}");
        }
        assert!(
            b.0 >= 0.0 && b.1 >= 0.0 && b.0 + b.2 <= 1.0 && b.1 + b.3 <= 1.0,
            "{b:?}"
        );
    }

    #[test]
    fn a_card_over_the_face_goes_over_the_gameplay() {
        // A 9:16 clip, the camera in the top 35%: the myth card lay over it (23 Dec).
        let around = Around {
            faces: vec![(0.35, 0.08, 0.3, 0.2)],
            cameras: vec![(0.0, 0.0, 1.0, 0.35)],
            captions: vec![(0.1, 0.32, 0.8, 0.06)],
        };
        let at = (0.1, 0.1, 0.8, 0.3);
        let moved = place(&card(at), &around).unwrap();
        face_free(moved, at, &around);
        let b = moved.area(at);
        assert_eq!(moved.scale, 1.0, "there is room for all of it");
        assert!(b.1 >= 0.35, "off the camera: {b:?}");
        assert_eq!(
            overlap(b, around.captions[0]),
            0.0,
            "off the captions: {b:?}"
        );
    }

    #[test]
    fn over_the_camera_alone_it_goes_small_under_the_chin() {
        let around = Around {
            faces: vec![(0.35, 0.15, 0.3, 0.5)],
            cameras: vec![(0.0, 0.0, 1.0, 1.0)],
            captions: Vec::new(),
        };
        let at = (0.2, 0.3, 0.6, 0.4);
        let moved = place(&card(at), &around).unwrap();
        face_free(moved, at, &around);
        assert!(moved.scale < 1.0);
    }

    #[test]
    fn a_graphic_off_the_face_and_a_full_card_stay() {
        let around = Around {
            faces: vec![(0.05, 0.2, 0.2, 0.4)],
            ..Default::default()
        };
        assert_eq!(place(&card((0.5, 0.2, 0.4, 0.4)), &around), None);
        assert_eq!(place(&card((0.0, 0.0, 1.0, 1.0)), &around), None);
        assert!(!movable(Some("arrow")) && movable(Some("myth-card")) && movable(None));
    }

    #[test]
    fn a_quick_hit_across_the_frame_stays() {
        let line: Vec<u8> = (0..GRID * GRID)
            .map(|i| if i % GRID == i / GRID { 255 } else { 0 })
            .collect();
        let line = Drawn::from_alpha(&line).unwrap();
        assert!(line.is_hit(800_000));
        assert!(!line.is_hit(3_000_000), "on for longer it hides the face");
        assert!(!card((0.2, 0.3, 0.6, 0.4)).is_hit(800_000));
    }

    #[test]
    fn a_glow_round_the_frame_stays_behind() {
        let glow: Vec<u8> = (0..GRID * GRID)
            .map(|i| {
                let (x, y) = (i % GRID, i / GRID);
                let stamp = (10..54).contains(&x) && (10..24).contains(&y);
                let edge = x < 6 || y < 6 || x >= GRID - 6 || y >= GRID - 6;
                match (stamp, edge) {
                    (true, _) => 255,
                    (_, true) => 150,
                    _ => 0,
                }
            })
            .collect();
        let around = Around {
            faces: vec![(0.35, 0.08, 0.3, 0.2)],
            cameras: vec![(0.0, 0.0, 1.0, 0.35)],
            captions: Vec::new(),
        };
        let moved = place(&Drawn::from_alpha(&glow).unwrap(), &around).unwrap();
        assert_eq!(moved.scale, 1.0, "the glow takes no room");
        assert!(moved.part.1 > 0.1 && moved.part.3 < 0.3, "{:?}", moved.part);
        assert_eq!(
            place(&card((0.1, 0.1, 0.8, 0.3)), &around).unwrap().part.3,
            1.0
        );
    }

    #[test]
    fn where_it_flies_through_is_not_where_it_stays() {
        let on = |x: usize| {
            (0..GRID * GRID)
                .map(|i| if i % GRID == x { 255 } else { 0 })
                .collect::<Vec<u8>>()
        };
        let looks = [on(0), on(30), on(30), on(30), on(30)].concat();
        let b = Drawn::from_alpha(&looks).unwrap().bounds().unwrap();
        assert_eq!((b.0 * GRID as f64, b.2 * GRID as f64), (30.0, 1.0));
        assert!(Drawn::from_alpha(&[0; GRID * GRID]).is_none());
    }
}
