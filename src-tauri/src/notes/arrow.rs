//! An arrow at a note's circle or box (AUTO-4, the rest of FX-7): the app finds when that spot
//! of the finished picture holds still near the note's moment, and where an `arrow` graphic
//! goes so it points at the spot from the side with the most room. The agent only asks.
use super::{Mark, Shape};

/// Frames are read this often around the note.
pub const STEP_US: u64 = 200_000;
/// How far before the note's moment a still stretch may start being looked for.
pub const LOOK_BEFORE_US: u64 = 3_000_000;
/// How far after it.
pub const LOOK_AFTER_US: u64 = 5_000_000;
/// The least time the spot must hold still for an arrow on it.
pub const STILL_US: u64 = 1_200_000;
/// The arrow's length at most: the template's own.
pub const ARROW_US: u64 = 2_500_000;
/// How far before the note's moment the arrow may come in, when the spot is still then.
const LEAD_US: u64 = 500_000;
/// The spot is still from one frame to the next when its grey changes by less than this on
/// average (0 to 255). Video noise and compression stay under 2; a moving pointer or a
/// scrolling page goes well over.
pub const STILL_LEVEL: f32 = 3.0;
/// The spot read with this much more around it, as a share of its size, on each side.
const MARGIN: f32 = 0.15;
/// The template draws the arrow 40 units long at 0.85 % of the frame's short side a unit.
const ARROW_SHARE: f32 = 0.34;

/// The pixels of `mark` (with a margin) in a `w`×`h` frame, as (x0, y0, x1, y1).
fn pixels(mark: &Mark, w: usize, h: usize) -> (usize, usize, usize, usize) {
    let (mx, my) = (mark.w * MARGIN, mark.h * MARGIN);
    let x0 = ((mark.x - mx).max(0.0) * w as f32).floor() as usize;
    let y0 = ((mark.y - my).max(0.0) * h as f32).floor() as usize;
    let x1 = ((mark.x + mark.w + mx).min(1.0) * w as f32).ceil() as usize;
    let y1 = ((mark.y + mark.h + my).min(1.0) * h as f32).ceil() as usize;
    (
        x0.min(w.saturating_sub(1)),
        y0.min(h.saturating_sub(1)),
        x1.clamp(x0 + 1, w),
        y1.clamp(y0 + 1, h),
    )
}

/// How much the spot under `mark` changes from grey frame `a` to `b` (`w`×`h`): the mean
/// difference of its pixels.
pub fn change(a: &[u8], b: &[u8], w: usize, h: usize, mark: &Mark) -> f32 {
    let (x0, y0, x1, y1) = pixels(mark, w, h);
    let mut sum = 0u64;
    let mut count = 0u64;
    for y in y0..y1 {
        let row = y * w;
        for x in x0..x1 {
            let (Some(&p), Some(&q)) = (a.get(row + x), b.get(row + x)) else {
                continue;
            };
            sum += p.abs_diff(q) as u64;
            count += 1;
        }
    }
    if count == 0 {
        return 0.0;
    }
    sum as f32 / count as f32
}

/// The stretches where the spot holds still, from frames read at `times` (in order) and the
/// change between each frame and the next (`changes`, one fewer). Each is (from, to), at
/// least [`STILL_US`] long.
pub fn still_stretches(times: &[u64], changes: &[f32]) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let close = |from: usize, to: usize, out: &mut Vec<(u64, u64)>| {
        let (a, b) = (times[from], times[to]);
        if b - a >= STILL_US {
            out.push((a, b));
        }
    };
    for (i, &c) in changes
        .iter()
        .enumerate()
        .take(times.len().saturating_sub(1))
    {
        match (c < STILL_LEVEL, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                close(s, i, &mut out);
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        close(s, times.len() - 1, &mut out);
    }
    out
}

/// When the arrow plays, as (start, length): in the still stretch holding the note's moment
/// `at_us` (coming in a little before it when it can), else in the nearest one.
pub fn when(stretches: &[(u64, u64)], at_us: u64) -> Option<(u64, u64)> {
    let distance = |&(a, b): &(u64, u64)| {
        if at_us < a {
            a - at_us
        } else {
            at_us.saturating_sub(b)
        }
    };
    let &(a, b) = stretches.iter().min_by_key(|s| distance(s))?;
    let start = if at_us < a {
        a
    } else if at_us <= b {
        // In it: a little before the note, keeping enough of the stretch after.
        at_us
            .saturating_sub(LEAD_US)
            .max(a)
            .min(b.saturating_sub(STILL_US).max(a))
    } else {
        b.saturating_sub(ARROW_US).max(a)
    };
    Some((start, (b - start).min(ARROW_US)))
}

/// Where the arrow goes: the `arrow` template's variables.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aim {
    /// Its tip, percent of the frame from the left.
    pub x: f32,
    /// Its tip, percent from the top.
    pub y: f32,
    /// Where it points, in degrees (0 right, 90 down).
    pub angle: f32,
    /// The template's `size`: smaller when the room is short.
    pub size: f32,
    /// The side it comes from, in words.
    pub from: &'static str,
}

/// The arrow for `mark` on a `canvas` (width, height): its tail toward the corner with the most
/// room (down and right unless clearly less), its tip just off the mark's edge, pointing at it.
pub fn aim(mark: &Mark, canvas: (u32, u32)) -> Aim {
    let (cw, ch) = (canvas.0.max(1) as f32, canvas.1.max(1) as f32);
    let short = cw.min(ch);
    let (x0, y0) = (mark.x * cw, mark.y * ch);
    let (x1, y1) = ((mark.x + mark.w) * cw, (mark.y + mark.h) * ch);
    let slack = 0.01 * short;
    let right = cw - x1 + slack >= x0;
    let down = ch - y1 + slack >= y0;
    let (hx, vy) = (
        if right { 1.0f32 } else { -1.0 },
        if down { 1.0f32 } else { -1.0 },
    );
    let edge = match mark.shape {
        // The circle's edge on its diagonal toward the room.
        Shape::Circle => {
            let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
            let d = std::f32::consts::FRAC_1_SQRT_2;
            (cx + hx * (x1 - x0) / 2.0 * d, cy + vy * (y1 - y0) / 2.0 * d)
        }
        Shape::Box => (if right { x1 } else { x0 }, if down { y1 } else { y0 }),
    };
    let gap = 0.015 * short;
    let tip = (
        (edge.0 + hx * gap).clamp(0.0, cw),
        (edge.1 + vy * gap).clamp(0.0, ch),
    );
    let room = (if right { cw - tip.0 } else { tip.0 }).min(if down { ch - tip.1 } else { tip.1 })
        * std::f32::consts::SQRT_2;
    let size = (room * 0.9 / (ARROW_SHARE * short)).clamp(0.4, 1.0);
    let angle = (-vy).atan2(-hx).to_degrees();
    let from = match (right, down) {
        (true, true) => "the bottom right",
        (true, false) => "the top right",
        (false, true) => "the bottom left",
        (false, false) => "the top left",
    };
    let tenth = |v: f32| (v * 10.0).round() / 10.0;
    Aim {
        x: tenth(tip.0 / cw * 100.0),
        y: tenth(tip.1 / ch * 100.0),
        angle: angle.round(),
        size: (size * 100.0).round() / 100.0,
        from,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(shape: Shape, x: f32, y: f32, w: f32, h: f32) -> Mark {
        Mark { shape, x, y, w, h }
    }

    #[test]
    fn only_the_marked_spot_counts_as_change() {
        let (w, h) = (20, 10);
        let a = vec![100u8; w * h];
        let mut b = a.clone();
        // Something moves on the right half only.
        for y in 0..h {
            for x in 12..w {
                b[y * w + x] = 180;
            }
        }
        let left = mark(Shape::Box, 0.0, 0.0, 0.4, 1.0);
        let right = mark(Shape::Box, 0.7, 0.2, 0.3, 0.6);
        assert_eq!(change(&a, &b, w, h, &left), 0.0);
        assert!(change(&a, &b, w, h, &right) > 60.0);
    }

    #[test]
    fn still_stretches_are_long_enough_runs_under_the_level() {
        let times: Vec<u64> = (0..21).map(|i| i * STEP_US).collect();
        // Moving to 1.0 s, still to 3.0 s, moving 3.0-3.4, still 3.4-4.0 (too short).
        let changes: Vec<f32> = (0..20)
            .map(|i| match i {
                0..=4 => 20.0,
                5..=14 => 1.0,
                15..=16 => 9.0,
                _ => 0.5,
            })
            .collect();
        assert_eq!(
            still_stretches(&times, &changes),
            vec![(1_000_000, 3_000_000)]
        );
        let all_still = vec![0.0; 20];
        assert_eq!(still_stretches(&times, &all_still), vec![(0, 4_000_000)]);
        assert!(still_stretches(&times, &[30.0; 20]).is_empty());
    }

    #[test]
    fn the_arrow_plays_at_the_note_when_still_else_in_the_nearest_still_stretch() {
        // Still around the note: in a little before it.
        assert_eq!(
            when(&[(0, 8_000_000)], 2_000_000),
            Some((1_500_000, ARROW_US))
        );
        // The note late in a stretch: it keeps enough of the stretch after.
        assert_eq!(
            when(&[(1_000_000, 3_000_000)], 2_900_000),
            Some((1_800_000, 1_200_000))
        );
        // Moving at the note: the nearest still stretch, after or before.
        assert_eq!(
            when(&[(0, 1_500_000), (5_000_000, 9_000_000)], 3_000_000),
            Some((0, 1_500_000))
        );
        assert_eq!(
            when(&[(0, 1_500_000), (4_000_000, 9_000_000)], 3_000_000),
            Some((4_000_000, ARROW_US))
        );
        assert_eq!(when(&[], 3_000_000), None);
    }

    #[test]
    fn the_arrow_comes_from_the_most_room_and_points_at_the_mark() {
        // A box in the top left: from the bottom right, pointing up and left at its corner.
        let top_left = aim(&mark(Shape::Box, 0.1, 0.1, 0.2, 0.2), (1920, 1080));
        assert_eq!(top_left.from, "the bottom right");
        assert_eq!(top_left.angle, -135.0);
        assert!(top_left.x > 30.0 && top_left.x < 32.0, "{top_left:?}");
        assert!(top_left.y > 30.0 && top_left.y < 33.0, "{top_left:?}");
        assert_eq!(top_left.size, 1.0);
        // A circle in the bottom right: from the top left, its tip on the circle's diagonal.
        let circle = aim(&mark(Shape::Circle, 0.7, 0.6, 0.2, 0.3), (1920, 1080));
        assert_eq!(circle.from, "the top left");
        assert_eq!(circle.angle, 45.0);
        assert!(circle.x > 71.0 && circle.x < 74.0, "{circle:?}");
        assert!(circle.y > 62.0 && circle.y < 66.0, "{circle:?}");
        // Right at the edge of a tall frame: a smaller arrow that still fits.
        let tight = aim(&mark(Shape::Box, 0.05, 0.05, 0.9, 0.85), (1080, 1920));
        assert!(tight.size < 1.0 && tight.size >= 0.4, "{tight:?}");
    }
}
