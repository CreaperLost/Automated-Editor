//! Measures for copying a style (KIT-10): the main colours of reference frames, and the palette
//! roles they most likely play. A role is a guess from area, contrast and colourfulness; the
//! agent checks it by eye and says it is a guess until it has.
use std::collections::HashMap;

/// One of the main colours: its mean, and its share of the pixels measured.
#[derive(Clone, Debug, PartialEq)]
pub struct Swatch {
    pub rgb: [u8; 3],
    pub share: f32,
}

impl Swatch {
    pub fn hex(&self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.rgb[0], self.rgb[1], self.rgb[2])
    }

    /// Perceived lightness, 0 to 100 (CIE L*).
    pub fn lightness(&self) -> f32 {
        lightness(self.rgb)
    }

    /// How colourful, 0 (grey) to 255.
    pub fn chroma(&self) -> f32 {
        let max = *self.rgb.iter().max().unwrap_or(&0) as f32;
        let min = *self.rgb.iter().min().unwrap_or(&0) as f32;
        max - min
    }

    /// Hue in degrees (meaningless for a grey).
    pub fn hue(&self) -> f32 {
        let [r, g, b] = self.rgb.map(|v| v as f32 / 255.0);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let d = max - min;
        if d <= f32::EPSILON {
            return 0.0;
        }
        let h = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h * 60.0
    }
}

fn lightness(rgb: [u8; 3]) -> f32 {
    let lin = |v: u8| {
        let c = v as f32 / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    let y = 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) + 0.0722 * lin(rgb[2]);
    if y > 0.008856 {
        116.0 * y.cbrt() - 16.0
    } else {
        903.3 * y
    }
}

/// Colours closer than this (in RGB) are one colour: anti-aliasing and compression noise.
const SAME_COLOUR: f32 = 24.0;
/// The most colours kept.
const MOST: usize = 10;
/// Smaller than this share is noise, unless it is colourful (an accent can be a thin line).
const LEAST_SHARE: f32 = 0.002;
const LEAST_COLOURFUL_SHARE: f32 = 0.0005;

/// The main colours of `pixels`, biggest share first: pixels binned at 4 bits a channel, bins
/// joined greedily into the biggest colour within [`SAME_COLOUR`].
pub fn swatches(pixels: impl IntoIterator<Item = [u8; 3]>) -> Vec<Swatch> {
    let mut bins: HashMap<u16, (u64, [u64; 3])> = HashMap::new();
    let mut total = 0u64;
    for p in pixels {
        let key = ((p[0] as u16 >> 4) << 8) | ((p[1] as u16 >> 4) << 4) | (p[2] as u16 >> 4);
        let bin = bins.entry(key).or_insert((0, [0; 3]));
        bin.0 += 1;
        for c in 0..3 {
            bin.1[c] += p[c] as u64;
        }
        total += 1;
    }
    if total == 0 {
        return Vec::new();
    }
    let mut sorted: Vec<(u64, [f32; 3])> = bins
        .into_values()
        .map(|(n, sum)| (n, sum.map(|s| s as f32 / n as f32)))
        .collect();
    sorted.sort_by(|a, b| b.0.cmp(&a.0));
    // Each bin joins the first (biggest) colour near it, else starts one.
    let mut groups: Vec<(u64, [f64; 3], [f32; 3])> = Vec::new();
    for (n, mean) in sorted {
        let near = groups.iter_mut().find(|(_, _, seed)| {
            let d: f32 = (0..3).map(|c| (seed[c] - mean[c]).powi(2)).sum();
            d.sqrt() < SAME_COLOUR
        });
        match near {
            Some(group) => {
                group.0 += n;
                for c in 0..3 {
                    group.1[c] += mean[c] as f64 * n as f64;
                }
            }
            None => groups.push((n, mean.map(|v| v as f64 * n as f64), mean)),
        }
    }
    let mut out: Vec<Swatch> = groups
        .into_iter()
        .map(|(n, sum, _)| Swatch {
            rgb: sum.map(|s| (s / n as f64).round().clamp(0.0, 255.0) as u8),
            share: n as f32 / total as f32,
        })
        .filter(|s| {
            s.share >= LEAST_SHARE || (s.share >= LEAST_COLOURFUL_SHARE && s.chroma() >= 60.0)
        })
        .collect();
    out.sort_by(|a, b| b.share.total_cmp(&a.share));
    out.truncate(MOST);
    out
}

/// The palette roles `swatches` most likely play, as (role, index into `swatches`): `ground`
/// the biggest; `surface` the next big one close to it in lightness; `ink` the one furthest
/// from the ground in lightness; `muted` a grey between them; `accent` the most colourful;
/// `accent-2` the next colourful one of another hue. A role with no likely colour is left out.
pub fn guess_roles(swatches: &[Swatch]) -> Vec<(&'static str, usize)> {
    let mut out = Vec::new();
    let Some(ground) = swatches.first() else {
        return out;
    };
    out.push(("ground", 0));
    let gl = ground.lightness();
    let taken = |out: &Vec<(&str, usize)>, i: usize| out.iter().any(|(_, j)| *j == i);
    if let Some(i) = (1..swatches.len()).find(|&i| {
        let s = &swatches[i];
        s.share >= 0.05 && (s.lightness() - gl).abs() < 15.0 && s.chroma() < 60.0
    }) {
        out.push(("surface", i));
    }
    let ink = (1..swatches.len())
        .filter(|&i| !taken(&out, i) && swatches[i].share >= 0.002)
        .max_by(|&a, &b| {
            let d = |i: usize| (swatches[i].lightness() - gl).abs();
            d(a).total_cmp(&d(b))
        })
        .filter(|&i| (swatches[i].lightness() - gl).abs() >= 40.0);
    if let Some(i) = ink {
        out.push(("ink", i));
        let il = swatches[i].lightness();
        let (lo, hi) = (gl.min(il), gl.max(il));
        if let Some(m) = (1..swatches.len()).find(|&m| {
            let s = &swatches[m];
            !taken(&out, m)
                && s.chroma() < 40.0
                && s.lightness() > lo + 15.0
                && s.lightness() < hi - 15.0
        }) {
            out.push(("muted", m));
        }
    }
    let mut colourful: Vec<usize> = (0..swatches.len())
        .filter(|&i| !taken(&out, i) && swatches[i].chroma() >= 60.0)
        .collect();
    // Colourful and big enough to be seen: chroma, weighed a little by area.
    let score = |i: usize| swatches[i].chroma() * swatches[i].share.powf(0.25);
    colourful.sort_by(|&a, &b| score(b).total_cmp(&score(a)));
    if let Some(&first) = colourful.first() {
        out.push(("accent", first));
        let hue = swatches[first].hue();
        if let Some(&second) = colourful.iter().skip(1).find(|&&i| {
            let d = (swatches[i].hue() - hue).abs();
            d.min(360.0 - d) >= 40.0
        }) {
            out.push(("accent-2", second));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many(rgb: [u8; 3], n: usize) -> impl Iterator<Item = [u8; 3]> {
        std::iter::repeat_n(rgb, n)
    }

    #[test]
    fn a_white_card_with_dark_text_and_two_accents_reads_as_its_roles() {
        // A cream ground, a white card, near-black text, a grey label, a red mark and a blue
        // underline, with a little noise around each.
        let pixels: Vec<[u8; 3]> = many([244, 238, 226], 5000)
            .chain(many([246, 240, 229], 500))
            .chain(many([255, 255, 255], 2500))
            .chain(many([20, 22, 28], 900))
            .chain(many([24, 25, 30], 100))
            .chain(many([120, 124, 132], 300))
            .chain(many([214, 40, 40], 150))
            .chain(many([30, 90, 220], 60))
            .collect();
        let found = swatches(pixels);
        assert_eq!(found[0].hex(), "#F4EEE2", "{found:?}");
        assert!((found[0].share - 5500.0 / 9510.0).abs() < 0.01);
        let roles = guess_roles(&found);
        let role = |name: &str| {
            roles
                .iter()
                .find(|(r, _)| *r == name)
                .map(|(_, i)| found[*i].hex())
        };
        assert_eq!(role("ground").as_deref(), Some("#F4EEE2"));
        assert_eq!(role("surface").as_deref(), Some("#FFFFFF"));
        assert_eq!(role("ink").as_deref(), Some("#14161C"));
        assert_eq!(role("muted").as_deref(), Some("#787C84"));
        assert_eq!(role("accent").as_deref(), Some("#D62828"));
        assert_eq!(role("accent-2").as_deref(), Some("#1E5ADC"));
    }

    #[test]
    fn noise_is_dropped_and_a_grey_frame_has_no_accent() {
        let pixels: Vec<[u8; 3]> = many([30, 30, 30], 10_000)
            .chain(many([200, 200, 200], 3000))
            .chain(many([90, 200, 90], 2))
            .collect();
        let found = swatches(pixels);
        assert_eq!(found.len(), 2, "{found:?}");
        let roles = guess_roles(&found);
        assert!(roles.iter().all(|(r, _)| !r.starts_with("accent")));
        assert!(roles.contains(&("ink", 1)));
        assert!(swatches(Vec::new()).is_empty());
    }
}
