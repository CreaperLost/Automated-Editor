//! How much of a picture can't be found in the one before (RES-3): a cut inside one scene, or in
//! one half of a split screen, keeps the colours but moves everything at once, while a flash or
//! a flickering light changes every pixel and moves nothing.
//!
//! The picture is split into blocks. Each block with some texture is looked for around the same
//! place in the frame before, by its pattern, so a change of light alone still matches.

/// A block's side in pixels, on a picture about 128 wide.
const BLOCK: usize = 8;
/// How far a block may have moved between two frames, each way.
const REACH: isize = 12;
/// A block is found when its pattern correlates over this.
const FOUND: f32 = 0.75;
/// The least spread (standard deviation, grey levels) of a block worth looking for.
const TEXTURE: f32 = 4.0;
/// Fewer textured blocks than this say nothing about the picture.
pub const ENOUGH: usize = 20;

/// What was lost from one frame to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lost {
    /// The share of the textured blocks not found, 0 to 1.
    pub share: f32,
    /// The same, of all blocks: a small graphic on a plain picture stays small.
    pub area: f32,
    /// How many blocks have texture.
    pub textured: usize,
}

/// Compares `to` with the frame before it, `from`: grey pictures of `w` × `h`.
pub fn lost(from: &[f32], to: &[f32], w: usize, h: usize) -> Lost {
    let (columns, rows) = (w / BLOCK, h / BLOCK);
    let order = nearest_first();
    let mut textured = 0;
    let mut missing = 0;
    // Where the last block was found: its neighbour usually moved the same way.
    let mut last = (0, 0);
    let mut block = [0f32; BLOCK * BLOCK];
    for row in 0..rows {
        for column in 0..columns {
            let (x, y) = (column * BLOCK, row * BLOCK);
            for (k, line) in block.chunks_exact_mut(BLOCK).enumerate() {
                let at = (y + k) * w + x;
                line.copy_from_slice(&to[at..at + BLOCK]);
            }
            let mean = block.iter().sum::<f32>() / block.len() as f32;
            block.iter_mut().for_each(|v| *v -= mean);
            let energy = block.iter().map(|v| v * v).sum::<f32>().sqrt();
            if energy <= TEXTURE * BLOCK as f32 {
                continue;
            }
            textured += 1;
            let matches = |&(dx, dy): &(isize, isize)| {
                let (fx, fy) = (x as isize + dx, y as isize + dy);
                if fx < 0 || fy < 0 || fx as usize + BLOCK > w || fy as usize + BLOCK > h {
                    return false;
                }
                correlation(from, w, fx as usize, fy as usize, &block, energy) >= FOUND
            };
            let found = Some(last).filter(|by| matches(by));
            match found.or_else(|| order.iter().copied().find(|by| matches(by))) {
                Some(by) => last = by,
                None => missing += 1,
            }
        }
    }
    Lost {
        share: missing as f32 / textured.max(ENOUGH) as f32,
        area: missing as f32 / (columns * rows).max(1) as f32,
        textured,
    }
}

/// Every shift within reach, the smallest first.
fn nearest_first() -> Vec<(isize, isize)> {
    let mut all: Vec<(isize, isize)> = (-REACH..=REACH)
        .flat_map(|dy| (-REACH..=REACH).map(move |dx| (dx, dy)))
        .collect();
    all.sort_by_key(|(dx, dy)| dx * dx + dy * dy);
    all
}

/// The normalised correlation of `block` (its mean taken off, `energy` its length) with the
/// window of `from` at `x`, `y`.
fn correlation(from: &[f32], w: usize, x: usize, y: usize, block: &[f32], energy: f32) -> f32 {
    let (mut sum, mut squares, mut cross) = (0f32, 0f32, 0f32);
    for (k, line) in block.chunks_exact(BLOCK).enumerate() {
        let at = (y + k) * w + x;
        for (b, p) in line.iter().zip(&from[at..at + BLOCK]) {
            sum += p;
            squares += p * p;
            cross += p * b;
        }
    }
    // The block's mean is zero, so the window's does not enter the cross sum.
    let spread = (squares - sum * sum / block.len() as f32).max(0.0).sqrt();
    cross / (spread * energy + 1e-3)
}

/// A step's loss stands out as a cut: this much on its own, and this much over the middle of the
/// half second either side (a fast camera loses a lot on every step).
const LEAST: f32 = 0.25;
const RISE: f32 = 0.18;
/// It also covers this share of the whole picture, so a graphic popping up is not a cut.
const AREA: f32 = 0.2;
/// The steps next to it lose less than this share of it, unless it stands [`CLEAR`] over the rest.
const ALONE: f32 = 0.85;
const CLEAR: f32 = 0.3;

/// The steps that lose the picture at once: cuts, whatever the colours do.
pub fn jumps(steps: &[Lost]) -> Vec<usize> {
    let at = |i: usize| steps.get(i).map_or(0.0, |s| s.share);
    (1..steps.len())
        .filter(|&i| {
            let this = steps[i];
            let mut around: Vec<f32> = (i.saturating_sub(5).max(1)..(i + 6).min(steps.len()))
                .filter(|&j| j != i)
                .map(at)
                .collect();
            around.sort_by(f32::total_cmp);
            let middle = around.get(around.len() / 2).copied().unwrap_or(0.0);
            let beside = if i > 1 { at(i - 1) } else { 0.0 }.max(at(i + 1));
            this.share >= LEAST
                && this.area >= AREA
                && this.share >= middle + RISE
                && (beside < this.share * ALONE
                    || (this.share >= beside && this.share - middle > CLEAR))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const W: usize = 128;
    const H: usize = 72;

    /// A picture with texture everywhere, seen from `x`, `y` and lit by `light`.
    fn view(x: usize, y: usize, light: f32) -> Vec<f32> {
        (0..W * H)
            .map(|p| {
                // Patches of 2 pixels, each its own grey.
                let (px, py) = (((p % W) + x) / 2, ((p / W) + y) / 2);
                let mix = ((px as u32).wrapping_mul(0x9E37)
                    ^ (py as u32).wrapping_mul(0x85EB_CA6B))
                .wrapping_mul(2_654_435_761);
                let grey = (mix ^ (mix >> 15)).wrapping_mul(0x2C1B_3C6D) >> 25;
                (30 + grey) as f32 * light
            })
            .collect()
    }

    #[test]
    fn a_moving_camera_or_a_change_of_light_loses_nothing_and_a_cut_loses_most() {
        let here = view(0, 0, 1.0);
        assert_eq!(lost(&here, &here, W, H).share, 0.0);
        assert!(lost(&here, &view(0, 0, 0.4), W, H).share < 0.02);
        assert!(lost(&here, &view(5, 3, 1.0), W, H).share < 0.2);
        let far = lost(&here, &view(400, 300, 1.0), W, H);
        assert!(far.share > 0.5 && far.textured > 100, "{far:?}");
        // A plain picture has nothing to look for.
        assert_eq!(lost(&here, &vec![90.0; W * H], W, H).textured, 0);
    }

    #[test]
    fn only_a_step_that_stands_out_is_a_jump() {
        let step = |share: f32| Lost {
            share,
            area: share,
            textured: 140,
        };
        let quiet = vec![step(0.02); 20];
        let with = |at: usize, share: f32| {
            let mut all = quiet.clone();
            all[at] = step(share);
            all
        };
        assert_eq!(jumps(&with(8, 0.5)), [8]);
        assert!(jumps(&with(8, 0.2)).is_empty());
        // A fast camera: every step loses a lot.
        assert!(jumps(&vec![step(0.45); 20]).is_empty());
        // A graphic popping up on a picture with little texture.
        let mut pop = quiet.clone();
        pop[8].share = 0.6;
        assert!(jumps(&pop).is_empty());
    }
}
