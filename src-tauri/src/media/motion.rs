//! How the camera moves between two frames, for research (RES-4): pyramidal Lucas–Kanade
//! optical flow on corner points of a small grey copy, fitted to a similarity transform
//! (scale, turn, shift) with RANSAC, so a person walking or a graphic sliding in does not count
//! as a camera move. Scale above 1 is a zoom in; the shift, turned around, is the pan.
//! [`super::transitions`] runs it on every frame pair of its pass and joins the steps into
//! zooms and pans per shot.

/// One frame-to-frame step of the picture: a point `p` (pixels from the frame's centre) moves to
/// `s·R(θ)·p + (tx, ty)`, with `a = s·cos θ` and `b = s·sin θ`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub a: f32,
    pub b: f32,
    pub tx: f32,
    pub ty: f32,
    /// The share of tracked points that agree with it.
    pub agree: f32,
}

impl Step {
    pub const STILL: Step = Step {
        a: 1.0,
        b: 0.0,
        tx: 0.0,
        ty: 0.0,
        agree: 1.0,
    };

    pub fn scale(&self) -> f32 {
        (self.a * self.a + self.b * self.b).sqrt()
    }

    fn apply(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            self.a * x - self.b * y + self.tx,
            self.b * x + self.a * y + self.ty,
        )
    }
}

/// A grey picture as floats.
#[derive(Clone)]
pub struct Grey {
    pub w: usize,
    pub h: usize,
    pub px: Vec<f32>,
}

impl Grey {
    pub fn new(w: usize, h: usize, px: Vec<f32>) -> Grey {
        debug_assert_eq!(px.len(), w * h);
        Grey { w, h, px }
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        self.px[y * self.w + x]
    }

    /// Bilinear sample; `None` outside.
    fn sample(&self, x: f32, y: f32) -> Option<f32> {
        if x < 0.0 || y < 0.0 || x > (self.w - 1) as f32 || y > (self.h - 1) as f32 {
            return None;
        }
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.w - 1), (y0 + 1).min(self.h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let top = self.at(x0, y0) * (1.0 - fx) + self.at(x1, y0) * fx;
        let bottom = self.at(x0, y1) * (1.0 - fx) + self.at(x1, y1) * fx;
        Some(top * (1.0 - fy) + bottom * fy)
    }

    /// Half the size, each pixel the mean of four.
    fn half(&self) -> Grey {
        let (w, h) = (self.w / 2, self.h / 2);
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                px.push(
                    (self.at(2 * x, 2 * y)
                        + self.at(2 * x + 1, 2 * y)
                        + self.at(2 * x, 2 * y + 1)
                        + self.at(2 * x + 1, 2 * y + 1))
                        / 4.0,
                );
            }
        }
        Grey { w, h, px }
    }

    /// Horizontal and vertical gradients (central differences, 0 at the border).
    fn gradients(&self) -> (Grey, Grey) {
        let mut gx = vec![0.0; self.w * self.h];
        let mut gy = vec![0.0; self.w * self.h];
        for y in 1..self.h - 1 {
            for x in 1..self.w - 1 {
                gx[y * self.w + x] = (self.at(x + 1, y) - self.at(x - 1, y)) / 2.0;
                gy[y * self.w + x] = (self.at(x, y + 1) - self.at(x, y - 1)) / 2.0;
            }
        }
        (Grey::new(self.w, self.h, gx), Grey::new(self.w, self.h, gy))
    }
}

/// Pyramid levels: the picture, a half, a quarter.
const LEVELS: usize = 3;
/// The tracking window is (2·HALF + 1)² pixels.
const HALF: i32 = 3;
const ITERATIONS: usize = 12;
/// The most points tracked.
const POINTS: usize = 90;
/// Corner points are picked on a grid this many pixels apart, this far from the border.
const GRID: usize = 6;
const BORDER: usize = 8;
/// A point tracked forward then back must land within this of where it started.
const ROUND_TRIP_PX: f32 = 0.5;
/// A point agrees with a fit within this many pixels.
const INLIER_PX: f32 = 0.35;
const RANSAC_TRIES: usize = 120;
/// A step needs this many points and this share agreeing.
const MIN_POINTS: usize = 12;
const MIN_AGREE: f32 = 0.5;

/// A picture ready to track from or to.
pub struct Prepared {
    levels: Vec<Grey>,
    gradients: Vec<(Grey, Grey)>,
}

pub fn prepare(picture: Grey) -> Prepared {
    let mut levels = vec![picture];
    while levels.len() < LEVELS {
        let next = levels.last().unwrap().half();
        levels.push(next);
    }
    let gradients = levels.iter().map(Grey::gradients).collect();
    Prepared { levels, gradients }
}

/// The camera's step from `from` to `to` (`prior`: the step before, if any), or `None` when it
/// cannot be told (too few corners, or no motion most points agree on: a cut, a flat picture,
/// everything moving its own way).
pub fn step(from: &Prepared, to: &Prepared, prior: Option<Step>) -> Option<Step> {
    let points = corners(from);
    // A camera move keeps on as it was: start from the step before. A fast zoom grows the
    // picture by a third between frames, too far for tracking to find from there: then start
    // from the best whole-picture match.
    let first = prior.unwrap_or(Step::STILL);
    fit_from(from, to, &points, first).or_else(|| {
        let guess = coarse(from, to);
        (guess != first)
            .then(|| fit_from(from, to, &points, guess))
            .flatten()
    })
}

/// The step from tracking `points` with every point starting where `guess` takes it.
fn fit_from(from: &Prepared, to: &Prepared, points: &[(f32, f32)], guess: Step) -> Option<Step> {
    let base = &from.levels[0];
    let (cx, cy) = ((base.w - 1) as f32 / 2.0, (base.h - 1) as f32 / 2.0);
    let zoom = guess.scale();
    let mut pairs = Vec::new();
    for &p in points {
        let (gx, gy) = guess.apply((p.0 - cx, p.1 - cy));
        let Some(q) = track(from, to, p, (gx + cx - p.0, gy + cy - p.1), zoom) else {
            continue;
        };
        let Some(back) = track(to, from, q, (p.0 - q.0, p.1 - q.1), 1.0 / zoom) else {
            continue;
        };
        if (back.0 - p.0).hypot(back.1 - p.1) > ROUND_TRIP_PX {
            continue;
        }
        pairs.push(((p.0 - cx, p.1 - cy), (q.0 - cx, q.1 - cy)));
    }
    if pairs.len() < MIN_POINTS {
        return None;
    }
    let fit = ransac(&pairs)?;
    (fit.agree >= MIN_AGREE).then_some(fit)
}

/// Scales tried by the whole-picture match: 0.67× to 1.5×, evenly in ratio.
const COARSE_SCALES: i32 = 8;
const COARSE_MAX_SCALE: f32 = 1.5;
/// Shifts tried, in pixels of the smallest level either way.
const COARSE_SHIFT: i32 = 5;

/// The scale and shift that best match `from` to `to` on the smallest level (mean squared
/// difference over where they overlap), as a step at full size.
fn coarse(from: &Prepared, to: &Prepared) -> Step {
    let (a, b) = (&from.levels[LEVELS - 1], &to.levels[LEVELS - 1]);
    let (cx, cy) = ((a.w - 1) as f32 / 2.0, (a.h - 1) as f32 / 2.0);
    let mut best = (f32::MAX, Step::STILL);
    for k in -COARSE_SCALES..=COARSE_SCALES {
        let s = COARSE_MAX_SCALE.powf(k as f32 / COARSE_SCALES as f32);
        for ty in -COARSE_SHIFT..=COARSE_SHIFT {
            for tx in -COARSE_SHIFT..=COARSE_SHIFT {
                let (mut sum, mut count) = (0.0f32, 0u32);
                // Every other pixel is plenty to rank the candidates.
                for y in (0..a.h).step_by(2) {
                    for x in (0..a.w).step_by(2) {
                        let (u, v) = (x as f32 - cx, y as f32 - cy);
                        let Some(there) = b.sample(s * u + tx as f32 + cx, s * v + ty as f32 + cy)
                        else {
                            continue;
                        };
                        let d = a.at(x, y) - there;
                        sum += d * d;
                        count += 1;
                    }
                }
                // Enough overlap to judge: half the picture.
                if count * 8 < (a.w * a.h) as u32 {
                    continue;
                }
                let score = sum / count as f32;
                if score < best.0 {
                    let full = (1usize << (LEVELS - 1)) as f32;
                    best = (
                        score,
                        Step {
                            a: s,
                            b: 0.0,
                            tx: tx as f32 * full,
                            ty: ty as f32 * full,
                            agree: 0.0,
                        },
                    );
                }
            }
        }
    }
    best.1
}

/// Corner points (Shi–Tomasi: the smaller eigenvalue of the gradients over a 5×5 window), the
/// strongest one per grid cell, the strongest [`POINTS`] cells.
fn corners(picture: &Prepared) -> Vec<(f32, f32)> {
    let (gx, gy) = &picture.gradients[0];
    let (w, h) = (gx.w, gx.h);
    let mut found: Vec<(f32, (f32, f32))> = Vec::new();
    let mut y = BORDER;
    while y + BORDER < h {
        let mut x = BORDER;
        while x + BORDER < w {
            let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
            for v in y - 2..=y + 2 {
                for u in x - 2..=x + 2 {
                    let (a, b) = (gx.at(u, v), gy.at(u, v));
                    xx += a * a;
                    xy += a * b;
                    yy += b * b;
                }
            }
            let mean = (xx + yy) / 2.0;
            let smaller = mean - (((xx - yy) / 2.0).powi(2) + xy * xy).sqrt();
            // Flat or a straight edge tracks badly.
            if smaller > 2.0 {
                found.push((smaller, (x as f32, y as f32)));
            }
            x += GRID;
        }
        y += GRID;
    }
    found.sort_by(|a, b| b.0.total_cmp(&a.0));
    found.truncate(POINTS);
    found.into_iter().map(|(_, p)| p).collect()
}

/// Where point `p` of `from` is in `to`, coarse to fine, starting from shift `guess`, the
/// window compared at `zoom` times its size in `to` (the picture's guessed scale).
fn track(
    from: &Prepared,
    to: &Prepared,
    p: (f32, f32),
    guess: (f32, f32),
    zoom: f32,
) -> Option<(f32, f32)> {
    let top = (1usize << (LEVELS - 1)) as f32;
    let mut g = (guess.0 / top, guess.1 / top);
    for level in (0..LEVELS).rev() {
        let scale = (1usize << level) as f32;
        let (px, py) = (p.0 / scale, p.1 / scale);
        let (image, (gx, gy)) = (&from.levels[level], &from.gradients[level]);
        let target = &to.levels[level];
        // The window's gradients and their matrix.
        let mut window = Vec::with_capacity(((2 * HALF + 1) * (2 * HALF + 1)) as usize);
        let (mut xx, mut xy, mut yy) = (0.0f32, 0.0f32, 0.0f32);
        for dy in -HALF..=HALF {
            for dx in -HALF..=HALF {
                let (x, y) = (px + dx as f32, py + dy as f32);
                let (Some(i), Some(a), Some(b)) =
                    (image.sample(x, y), gx.sample(x, y), gy.sample(x, y))
                else {
                    return None;
                };
                xx += a * a;
                xy += a * b;
                yy += b * b;
                window.push((px + dx as f32 * zoom, py + dy as f32 * zoom, i, a, b));
            }
        }
        let det = xx * yy - xy * xy;
        if det.abs() < 1e-3 {
            return None;
        }
        let mut v = (0.0f32, 0.0f32);
        for _ in 0..ITERATIONS {
            let (mut bx, mut by) = (0.0, 0.0);
            for &(x, y, i, a, b) in &window {
                let j = target.sample(x + g.0 + v.0, y + g.1 + v.1)?;
                let diff = i - j;
                bx += diff * a;
                by += diff * b;
            }
            let step = ((yy * bx - xy * by) / det, (xx * by - xy * bx) / det);
            v = (v.0 + step.0, v.1 + step.1);
            if step.0.hypot(step.1) < 0.01 {
                break;
            }
        }
        g = (g.0 + v.0, g.1 + v.1);
        if level > 0 {
            g = (g.0 * 2.0, g.1 * 2.0);
        }
    }
    let q = (p.0 + g.0, p.1 + g.1);
    let base = &to.levels[0];
    let inside =
        q.0 >= 0.0 && q.1 >= 0.0 && q.0 <= (base.w - 1) as f32 && q.1 <= (base.h - 1) as f32;
    inside.then_some(q)
}

type Pair = ((f32, f32), (f32, f32));

/// The similarity most pairs agree with, refined on those that agree.
fn ransac(pairs: &[Pair]) -> Option<Step> {
    let mut seed: u32 = 0x9e37_79b9;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % n
    };
    let mut best: Vec<usize> = Vec::new();
    for _ in 0..RANSAC_TRIES {
        let (i, j) = (next(pairs.len()), next(pairs.len()));
        if i == j {
            continue;
        }
        let Some(model) = from_two(pairs[i], pairs[j]) else {
            continue;
        };
        let agree: Vec<usize> = (0..pairs.len())
            .filter(|&k| fits(&model, pairs[k]))
            .collect();
        if agree.len() > best.len() {
            best = agree;
        }
    }
    if best.len() < MIN_POINTS {
        return None;
    }
    let refined = least_squares(&best.iter().map(|&k| pairs[k]).collect::<Vec<_>>())?;
    let agree = pairs.iter().filter(|&&p| fits(&refined, p)).count();
    Some(Step {
        agree: agree as f32 / pairs.len() as f32,
        ..refined
    })
}

fn fits(model: &Step, (p, q): Pair) -> bool {
    let m = model.apply(p);
    (m.0 - q.0).hypot(m.1 - q.1) <= INLIER_PX
}

/// The similarity taking two points exactly where they went.
fn from_two((p1, q1): Pair, (p2, q2): Pair) -> Option<Step> {
    let (dpx, dpy) = (p2.0 - p1.0, p2.1 - p1.1);
    let (dqx, dqy) = (q2.0 - q1.0, q2.1 - q1.1);
    let norm = dpx * dpx + dpy * dpy;
    if norm < 4.0 {
        return None;
    }
    // (a + ib) = dq / dp, as complex numbers.
    let a = (dqx * dpx + dqy * dpy) / norm;
    let b = (dqy * dpx - dqx * dpy) / norm;
    Some(Step {
        a,
        b,
        tx: q1.0 - (a * p1.0 - b * p1.1),
        ty: q1.1 - (b * p1.0 + a * p1.1),
        agree: 0.0,
    })
}

/// The similarity closest to all pairs (least squares on a, b, tx, ty).
fn least_squares(pairs: &[Pair]) -> Option<Step> {
    let n = pairs.len() as f64;
    let (mut sx, mut sy, mut sqx, mut sqy, mut spp, mut spq_a, mut spq_b) =
        (0.0f64, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &((px, py), (qx, qy)) in pairs {
        let (px, py, qx, qy) = (px as f64, py as f64, qx as f64, qy as f64);
        sx += px;
        sy += py;
        sqx += qx;
        sqy += qy;
        spp += px * px + py * py;
        spq_a += px * qx + py * qy;
        spq_b += px * qy - py * qx;
    }
    // Centre both sets, then a and b follow directly.
    let (mx, my, mqx, mqy) = (sx / n, sy / n, sqx / n, sqy / n);
    let var = spp - n * (mx * mx + my * my);
    if var < 1e-6 {
        return None;
    }
    let a = (spq_a - n * (mx * mqx + my * mqy)) / var;
    let b = (spq_b - n * (mx * mqy - my * mqx)) / var;
    Some(Step {
        a: a as f32,
        b: b as f32,
        tx: (mqx - (a * mx - b * my)) as f32,
        ty: (mqy - (b * mx + a * my)) as f32,
        agree: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A textured picture: smooth blobs, like a photo at small size.
    fn texture(w: usize, h: usize, at: impl Fn(f32, f32) -> (f32, f32)) -> Grey {
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = at(x as f32, y as f32);
                px.push(
                    128.0
                        + 50.0 * (u * 0.31).sin() * (v * 0.23).cos()
                        + 40.0 * (u * 0.11 + v * 0.17).sin()
                        + 30.0 * ((u - v) * 0.07).cos(),
                );
            }
        }
        Grey::new(w, h, px)
    }

    const W: usize = 128;
    const H: usize = 72;

    #[test]
    fn a_still_picture_does_not_move() {
        let p = prepare(texture(W, H, |x, y| (x, y)));
        let q = prepare(texture(W, H, |x, y| (x, y)));
        let s = step(&p, &q, None).unwrap();
        assert!(
            (s.scale() - 1.0).abs() < 0.002 && s.tx.abs() < 0.05 && s.ty.abs() < 0.05,
            "{s:?}"
        );
    }

    #[test]
    fn a_pan_is_a_shift() {
        // The camera moves right by 2.5 px: the picture moves left.
        let p = prepare(texture(W, H, |x, y| (x, y)));
        let q = prepare(texture(W, H, |x, y| (x + 2.5, y - 1.0)));
        let s = step(&p, &q, None).unwrap();
        assert!(
            (s.tx + 2.5).abs() < 0.1 && (s.ty - 1.0).abs() < 0.1,
            "{s:?}"
        );
        assert!((s.scale() - 1.0).abs() < 0.003, "{s:?}");
    }

    #[test]
    fn a_zoom_in_is_a_scale_above_one_around_its_focus() {
        // 4% bigger around (80, 30): a point at distance d from there is now 1.04·d away.
        let (fx, fy) = (80.0, 30.0);
        let p = prepare(texture(W, H, |x, y| (x, y)));
        let q = prepare(texture(W, H, |x, y| {
            (fx + (x - fx) / 1.04, fy + (y - fy) / 1.04)
        }));
        let s = step(&p, &q, None).unwrap();
        assert!((s.scale() - 1.04).abs() < 0.004, "{s:?}");
        // The fixed point, from the frame's centre, is t / (1 - s).
        let (cx, cy) = ((W - 1) as f32 / 2.0, (H - 1) as f32 / 2.0);
        let focus = (s.tx / (1.0 - s.a) + cx, s.ty / (1.0 - s.a) + cy);
        assert!(
            (focus.0 - fx).abs() < 3.0 && (focus.1 - fy).abs() < 3.0,
            "{focus:?}"
        );
    }

    #[test]
    fn a_fast_zoom_is_found_from_the_whole_picture_match() {
        // A third bigger between two frames, around the centre.
        let (cx, cy) = ((W - 1) as f32 / 2.0, (H - 1) as f32 / 2.0);
        let p = prepare(texture(W, H, |x, y| (x, y)));
        let q = prepare(texture(W, H, |x, y| {
            (cx + (x - cx) / 1.33, cy + (y - cy) / 1.33)
        }));
        let s = step(&p, &q, None).unwrap();
        assert!((s.scale() - 1.33).abs() < 0.02, "{s:?}");
    }

    #[test]
    fn something_moving_on_its_own_is_not_the_camera() {
        // A third of the picture slides; the rest holds.
        let p = prepare(texture(W, H, |x, y| (x, y)));
        let q = prepare(texture(
            W,
            H,
            |x, y| if x < 40.0 { (x + 4.0, y) } else { (x, y) },
        ));
        let s = step(&p, &q, None).unwrap();
        assert!(s.tx.abs() < 0.1 && (s.scale() - 1.0).abs() < 0.003, "{s:?}");
    }

    #[test]
    fn a_flat_picture_cannot_be_told() {
        let flat = || prepare(Grey::new(W, H, vec![90.0; W * H]));
        assert_eq!(step(&flat(), &flat(), None), None);
    }
}
