//! The camera's colour corrected from its own frames (GRD-1): white balance from the areas
//! that should be grey, black and white points from the darkest and lightest, and skin kept a
//! natural colour. It answers slider values ([`crate::style::Grade`]); it never sets them.
use super::grade;
use crate::face::FaceBox;
use crate::project::revision::EditDocument;
use crate::sequence::sources::StreamSource;
use crate::sequence::Clip;
use crate::style::Grade;
use std::path::Path;

/// Frames looked at, over every camera file together.
const FRAMES: u64 = 24;
const WIDTH: u32 = 160;
/// Where the darkest and lightest parts should land, as displayed.
const BLACK: f32 = 0.03;
const WHITE: f32 = 0.92;
/// The brightest a face's lighter parts are made, as displayed: past this a forehead burns out.
const FACE_LIGHT: f32 = 0.68;
/// The most stops of light added when no face was found to judge it by.
const BLIND_STOPS: f32 = 0.5;
/// The share of the picture that has to agree on what grey is.
const GREY_SHARE: f32 = 0.08;
/// Lab hues (degrees) every skin tone falls in under neutral light.
const SKIN_HUE: std::ops::RangeInclusive<f32> = 30.0..=75.0;

/// What a look at the footage found.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Measured {
    pub exposure: f32,
    pub contrast: f32,
    pub warmth: f32,
    pub tint: f32,
    /// Whether enough grey was found to judge the white balance.
    pub balanced: bool,
}

impl Measured {
    /// `base` with the measured values in place of its own; its saturation and LUT stay.
    pub fn over(&self, base: &Grade) -> Grade {
        Grade {
            exposure: self.exposure,
            contrast: self.contrast,
            warmth: self.warmth,
            tint: self.tint,
            ..base.clone()
        }
    }

    pub fn is_neutral(&self) -> bool {
        [self.exposure, self.contrast, self.warmth, self.tint] == [0.0; 4]
    }
}

/// Pixels as displayed, 0 to 1 RGB: the whole picture, and the middle of the faces in it.
#[derive(Default)]
pub struct Pixels {
    pub all: Vec<[f32; 3]>,
    pub skin: Vec<[f32; 3]>,
}

impl Pixels {
    /// Adds a frame of packed BGR, `w` x `h`, with the face in it.
    fn add(&mut self, bgr: &[u8], (w, h): (u32, u32), face: Option<FaceBox>) {
        for (i, p) in bgr.chunks_exact(3).enumerate() {
            let rgb = [p[2], p[1], p[0]].map(|v| v as f32 / 255.0);
            self.all.push(rgb);
            let x = (i as u32 % w) as f32 / w as f32;
            let y = (i as u32 / w) as f32 / h as f32;
            // The middle of the face: cheeks and nose, not hair or the wall behind.
            if face.is_some_and(|f| {
                (x - f.cx()).abs() < f.w * 0.25 && (y - f.y - f.h * 0.55).abs() < f.h * 0.2
            }) {
                self.skin.push(rgb);
            }
        }
    }
}

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn median(mut values: Vec<f32>) -> f32 {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// The value `share` of the way up `sorted`.
fn at_share(sorted: &[f32], share: f32) -> f32 {
    sorted[((sorted.len() - 1) as f32 * share).round() as usize]
}

/// CIE Lab (D65) of a displayed colour.
fn lab(rgb: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = rgb.map(grade::to_linear);
    let f = |t: f32| {
        if t > 0.008_856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let x = f((0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.950_47);
    let y = f(0.2126 * r + 0.7152 * g + 0.0722 * b);
    let z = f((0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.088_83);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// How far a skin colour's hue is outside the natural range, in degrees.
fn off_skin(rgb: [f32; 3]) -> f32 {
    let [_, a, b] = lab(rgb);
    let hue = b.atan2(a).to_degrees();
    (SKIN_HUE.start() - hue).max(hue - SKIN_HUE.end()).max(0.0)
}

/// The colour of light the picture's greys were filmed in, as logs of red and blue over
/// green, or `None` when too little of it is near one grey.
fn grey(pixels: &[[f32; 3]]) -> Option<(f32, f32)> {
    let ratios: Vec<(f32, f32)> = pixels
        .iter()
        .map(|p| p.map(grade::to_linear))
        // Neither lost in the dark nor clipped.
        .filter(|p| p.iter().all(|&v| (0.02..0.9).contains(&v)))
        .map(|[r, g, b]| ((r / g).ln(), (b / g).ln()))
        .collect();
    let mut centre = (0.0, 0.0);
    // Closing in on the densest near-grey colour.
    for reach in [0.55f32, 0.4, 0.25, 0.15, 0.1, 0.1] {
        let near: Vec<&(f32, f32)> = ratios
            .iter()
            .filter(|(r, b)| (r - centre.0).hypot(b - centre.1) < reach)
            .collect();
        if (near.len() as f32) < pixels.len() as f32 * GREY_SHARE {
            return None;
        }
        centre = (
            median(near.iter().map(|p| p.0).collect()),
            median(near.iter().map(|p| p.1).collect()),
        );
    }
    Some(centre)
}

/// The warmth and tint that turn light of this colour grey, `amount` of the way.
fn balance(light: (f32, f32), amount: f32) -> (f32, f32) {
    let (r, b) = ((light.0 * amount).exp(), (light.1 * amount).exp());
    // r(1 + w) = b(1 - w) = 1 - t, green being 1.
    let w = (b - r) / (b + r);
    let t = 1.0 - r * (1.0 + w);
    let part = |v: f32| (v / grade::BALANCE).clamp(-1.0, 1.0);
    (part(w), part(t))
}

/// Measures a correction from the camera's pixels.
pub fn measure(pixels: &Pixels) -> Option<Measured> {
    if pixels.all.len() < 100 {
        return None;
    }
    let mut look = Grade::default();
    let light = grey(&pixels.all);
    if let Some(light) = light {
        let skin = (!pixels.skin.is_empty())
            .then(|| [0, 1, 2].map(|c| median(pixels.skin.iter().map(|p| p[c]).collect())));
        // A beige wall looks like warm light: only as much as leaves the skin a skin colour.
        for amount in [1.0, 0.75, 0.5, 0.25, 0.0] {
            (look.warmth, look.tint) = balance(light, amount);
            let natural = skin.is_none_or(|skin| {
                let after = off_skin(grade::apply(&look, None, skin));
                after == 0.0 || after < off_skin(skin)
            });
            if natural {
                break;
            }
        }
    }
    let mut lumas: Vec<f32> = pixels
        .all
        .iter()
        .map(|&p| luma(grade::apply(&look, None, p)))
        .collect();
    lumas.sort_by(f32::total_cmp);
    let (black, white) = (at_share(&lumas, 0.01), at_share(&lumas, 0.98));
    let lit = |v: f32, stops: f32| grade::to_srgb(grade::to_linear(v) * 2f32.powf(stops)).min(1.0);
    // Contrast turns about mid grey, so how much light is needed depends on it, and the other
    // way round. A picture of one flat tone has no black and white to stretch.
    if white - black > 0.15 {
        for _ in 0..12 {
            let dark = lit(black, look.exposure);
            let spread = lit(white, look.exposure) - dark;
            // Never so much that the darkest parts fall to nothing: hair and black clothes.
            let room = (0.5 - BLACK / 2.0) / (0.5 - dark).max(0.1) - 1.0;
            look.contrast = ((WHITE - BLACK) / spread - 1.0).min(room).clamp(0.0, 0.3);
            let aim = (WHITE - 0.5) / (1.0 + look.contrast) + 0.5;
            look.exposure = (grade::to_linear(aim) / grade::to_linear(white))
                .log2()
                .clamp(-0.5, 1.5);
        }
    }
    // A dark room or shirt is no reason to burn out the face: it has the last word.
    if pixels.skin.is_empty() {
        look.exposure = look.exposure.min(BLIND_STOPS);
    } else {
        let face_light = |look: &Grade| {
            let mut lumas: Vec<f32> = pixels
                .skin
                .iter()
                .map(|&p| luma(grade::apply(look, None, p)))
                .collect();
            lumas.sort_by(f32::total_cmp);
            at_share(&lumas, 0.9)
        };
        while look.exposure > 0.0 && face_light(&look) > FACE_LIGHT {
            look.exposure = (look.exposure - 0.05).max(0.0);
        }
        while look.contrast > 0.0 && face_light(&look) > FACE_LIGHT {
            look.contrast = (look.contrast - 0.05).max(0.0);
        }
    }
    // Steps too small to see are left at nothing.
    let step = |v: f32, least: f32| {
        if v.abs() < least {
            0.0
        } else {
            (v * 100.0).round() / 100.0
        }
    };
    Some(Measured {
        exposure: step(look.exposure, 0.08),
        contrast: step(look.contrast, 0.03),
        warmth: step(look.warmth, 0.04),
        tint: step(look.tint, 0.04),
        balanced: light.is_some(),
    })
}

/// What [`measure_camera`] answers when it was told to stop.
pub const STOPPED: &str = "Measuring was stopped, nothing was changed";

/// Measures the open project's camera footage, about one frame in every part of it. `go_on`
/// hears how far it is (0 to 1) after every frame, and stops it by answering false.
pub fn measure_camera(
    root: &Path,
    document: &EditDocument,
    go_on: &mut dyn FnMut(f32) -> bool,
) -> Result<Measured, String> {
    let streams = crate::face::camera_streams(document);
    if streams.is_empty() {
        return Err("This project has no camera footage".into());
    }
    let mut files = Vec::new();
    for (asset, stream) in &streams {
        let found = document.assets.iter().find(|a| a.id == *asset);
        let Some(found) = found else { continue };
        let track = crate::face::cached_track(root, asset, stream);
        for (path, start, end) in crate::face::pieces(root, found, stream)? {
            files.push((path, start, end, track.clone()));
        }
    }
    let total: u64 = files.iter().map(|(_, a, b, _)| b - a).sum();
    let every_s = (total / 1_000_000 / FRAMES).clamp(1, 600) as u32;
    let mut pixels = Pixels::default();
    let (mut before, mut stopped) = (0u64, false);
    for (path, start, end, track) in &files {
        if !go_on(before as f32 / total.max(1) as f32) {
            return Err(STOPPED.into());
        }
        let info = crate::media::ffmpeg::probe_video(path)?;
        let (w, h) = crate::face::yunet::fit(info.width, info.height, WIDTH);
        crate::media::ffmpeg::sample_bgr(path, every_s, w, h, &mut |index, bgr| {
            let t_us = start + index as u64 * every_s as u64 * 1_000_000;
            pixels.add(bgr, (w, h), face_at(track.as_deref(), t_us));
            let read = ((index as u64 + 1) * every_s as u64 * 1_000_000).min(end - start);
            stopped = !go_on((before + read) as f32 / total.max(1) as f32);
            !stopped
        })?;
        if stopped {
            return Err(STOPPED.into());
        }
        before += end - start;
    }
    measure(&pixels).ok_or_else(|| "No frame of the camera could be read".into())
}

/// Measures one clip's picture over the stretch it plays, or the whole of its source.
pub fn measure_clip(
    root: &Path,
    document: &EditDocument,
    clip: &Clip,
    whole: bool,
    go_on: &mut dyn FnMut(f32) -> bool,
) -> Result<Measured, String> {
    let asset = document.assets.iter().find(|a| a.id == clip.asset);
    let asset = asset.filter(|a| !a.missing).ok_or("Its media is missing")?;
    let (from, to) = if whole {
        (0, u64::MAX)
    } else {
        let plays = (clip.duration_us as f64 * clip.speed) as u64;
        (clip.in_us, clip.in_us + plays)
    };
    let source = crate::sequence::sources::stream_source(root, asset, &clip.stream)?;
    let files = match source {
        StreamSource::Image(path) => vec![(path, 0, 1)],
        StreamSource::Graphic(_) => {
            return Err("A graphic's colours come from its style, not from footage".into())
        }
        _ => crate::face::pieces(root, asset, &clip.stream)?,
    };
    // The part of each file it plays, on the file's clock.
    let parts: Vec<_> = files
        .into_iter()
        .filter_map(|(path, start, end)| {
            let (a, b) = (start.max(from), end.min(to));
            (a < b || asset.is_still()).then(|| (path, start, a, b.max(a + 1)))
        })
        .collect();
    let track = crate::face::cached_track(root, &clip.asset, &clip.stream);
    let total: u64 = parts.iter().map(|(_, _, a, b)| b - a).sum();
    let mut pixels = Pixels::default();
    let (mut before, mut stopped) = (0u64, false);
    for (path, start, a, b) in &parts {
        if !go_on(before as f32 / total.max(1) as f32) {
            return Err(STOPPED.into());
        }
        let info = crate::media::ffmpeg::probe_video(path)?;
        let (w, h) = crate::face::yunet::fit(info.width, info.height, WIDTH);
        let count = (FRAMES * (b - a)).div_ceil(total.max(1)).max(1);
        let each = (b - a) / count;
        crate::media::ffmpeg::sample_bgr_between(
            path,
            a - start,
            b - start,
            count as u32,
            w,
            h,
            &mut |index, bgr| {
                let at = index as u64 * each;
                pixels.add(bgr, (w, h), face_at(track.as_deref(), a + at));
                stopped = !go_on((before + at).min(total) as f32 / total.max(1) as f32);
                !stopped
            },
        )?;
        if stopped {
            return Err(STOPPED.into());
        }
        before += b - a;
    }
    measure(&pixels).ok_or_else(|| "No frame of this clip could be read".into())
}

/// The clip of the project's main camera: of the cameras on the timeline, the one that plays
/// longest, in its longest clip. `but` is left out, with every clip of its camera.
pub fn main_camera<'a>(document: &'a EditDocument, but: &Clip) -> Option<&'a Clip> {
    let cameras = crate::face::camera_streams(document);
    let of = |c: &Clip| (c.asset.clone(), c.stream.clone());
    let clips: Vec<&Clip> = document
        .sequence
        .clips()
        .map(|(_, c)| c)
        .filter(|c| cameras.contains(&of(c)) && of(c) != of(but))
        .collect();
    let plays = |camera: &(String, String)| -> u64 {
        let own = clips.iter().filter(|c| of(c) == *camera);
        own.map(|c| c.duration_us).sum()
    };
    clips
        .iter()
        .copied()
        .max_by_key(|c| (plays(&of(c)), c.duration_us))
}

/// The colour that makes footage which needs `this` look like the main camera, which needs
/// `main` and plays with `look`: both brought to the same picture, then `look`'s own taste on top.
pub fn matched(this: &Measured, main: &Measured, look: &Grade) -> Grade {
    let step = |v: f32| (v * 100.0).round() / 100.0;
    Grade {
        exposure: step(look.exposure + this.exposure - main.exposure),
        contrast: step(look.contrast + this.contrast - main.contrast),
        warmth: step(look.warmth + this.warmth - main.warmth),
        tint: step(look.tint + this.tint - main.tint),
        ..look.clone()
    }
    .clamped()
}

/// The face at `t_us` of a camera, when its track has one then.
fn face_at(track: Option<&crate::face::FaceTrack>, t_us: u64) -> Option<FaceBox> {
    track?
        .samples
        .iter()
        .filter(|s| s.t_us.abs_diff(t_us) <= crate::face::SAMPLE_US)
        .min_by_key(|s| s.t_us.abs_diff(t_us))?
        .face
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREY: [f32; 3] = [0.5, 0.5, 0.5];
    const SKIN: [f32; 3] = [0.78, 0.60, 0.50];

    /// A room: grey wall, white paper, black shirt, a blue shelf and a face, each pixel seen
    /// through `film`.
    fn room(film: impl Fn([f32; 3]) -> [f32; 3]) -> Pixels {
        let mut pixels = Pixels::default();
        for (colour, share) in [
            (GREY, 40),
            ([0.92, 0.92, 0.92], 8),
            ([0.03, 0.03, 0.03], 12),
            ([0.15, 0.30, 0.70], 20),
            (SKIN, 20),
        ] {
            for i in 0..share * 50 {
                // A little light and shade, so no colour is one exact value.
                let shade = 1.0 + ((i % 11) as f32 - 5.0) * 0.004;
                pixels.all.push(film(colour.map(|v| v * shade)));
            }
        }
        pixels.skin = vec![film(SKIN); 50];
        pixels
    }

    /// Light of another colour, in linear light.
    fn cast(by: [f32; 3]) -> impl Fn([f32; 3]) -> [f32; 3] {
        move |c| [0, 1, 2].map(|i| grade::to_srgb(grade::to_linear(c[i]) * by[i]).min(1.0))
    }

    fn chroma(rgb: [f32; 3]) -> f32 {
        let [_, a, b] = lab(rgb);
        a.hypot(b)
    }

    #[test]
    fn matching_adds_the_difference_to_the_main_cameras_look() {
        let this = Measured {
            exposure: 0.5,
            warmth: -0.1,
            ..Default::default()
        };
        let main = Measured {
            exposure: 0.2,
            warmth: 0.2,
            ..Default::default()
        };
        let look = Grade {
            exposure: 0.1,
            saturation: 0.15,
            lut: "film.cube".into(),
            ..Default::default()
        };
        let own = matched(&this, &main, &look);
        assert_eq!((own.exposure, own.warmth), (0.4, -0.3));
        assert_eq!((own.saturation, own.lut.as_str()), (0.15, "film.cube"));
        assert_eq!(
            matched(&main, &main, &look),
            look,
            "one camera keeps its look"
        );
    }

    /// The same room through two films, each corrected or matched, ends up the same picture.
    #[test]
    fn a_dull_blue_camera_matched_to_a_bright_warm_one_looks_like_it() {
        let film = |by: [f32; 3]| {
            move |c: [f32; 3]| {
                [0, 1, 2].map(|i| grade::to_srgb(grade::to_linear(c[i]) * by[i]).min(1.0))
            }
        };
        let (main_film, other_film) = (film([1.05, 0.95, 0.80]), film([0.55, 0.62, 0.75]));
        let main = measure(&room(main_film)).unwrap();
        let other = measure(&room(other_film)).unwrap();
        // The main camera plays with a taste of its own on top of what it needs.
        let look = Grade {
            warmth: main.warmth + 0.1,
            ..main.over(&Grade::default())
        };
        let own = matched(&other, &main, &look);
        let far = |a: [f32; 3], b: [f32; 3]| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f32>();
        for colour in [GREY, SKIN] {
            let there = grade::apply(&look, None, main_film(colour));
            let before = far(grade::apply(&look, None, other_film(colour)), there);
            let after = far(grade::apply(&own, None, other_film(colour)), there);
            assert!(after < before * 0.35, "{colour:?}: {before} to {after}");
        }
    }

    #[test]
    fn a_colour_cast_on_a_grey_patch_goes() {
        for by in [[1.15, 1.0, 0.8], [0.85, 1.0, 1.15], [0.92, 1.05, 0.9]] {
            let film = cast(by);
            let measured = measure(&room(&film)).unwrap();
            let look = measured.over(&Grade::default());
            let (before, after) = (
                chroma(film(GREY)),
                chroma(grade::apply(&look, None, film(GREY))),
            );
            assert!(before > 5.0 && after < 3.0, "{by:?}: {before} to {after}");
            assert!(measured.balanced);
        }
    }

    #[test]
    fn a_dull_dark_picture_gets_its_whites_and_blacks_and_a_good_one_is_left_alone() {
        let good = measure(&room(|c| c)).unwrap();
        assert!(good.is_neutral(), "{good:?}");
        let dull = |c: [f32; 3]| c.map(|v| 0.12 + v * 0.55);
        let look = measure(&room(dull)).unwrap().over(&Grade::default());
        assert!(look.exposure > 0.0 && look.contrast > 0.1, "{look:?}");
        let at = |v: f32| grade::apply(&look, None, dull([v; 3]))[1];
        assert!(at(0.92) > 0.8 && at(0.92) < 1.0, "{}", at(0.92));
        assert!(at(0.03) < dull([0.03; 3])[1] + 0.03, "{}", at(0.03));
    }

    #[test]
    fn a_lit_face_in_a_dark_room_is_not_burnt_out() {
        let mut pixels = Pixels::default();
        pixels.all = vec![[0.05, 0.05, 0.06]; 6000];
        pixels.all.extend(vec![[0.2, 0.18, 0.2]; 3000]);
        pixels.all.extend(vec![SKIN; 1000]);
        pixels.skin = vec![SKIN; 200];
        let look = measure(&pixels).unwrap().over(&Grade::default());
        let after = luma(grade::apply(&look, None, SKIN));
        assert!(after <= FACE_LIGHT + 0.02, "{look:?}: {after}");
        // The same face badly lit is lifted.
        let dim = SKIN.map(|v| v * 0.5);
        for p in pixels.all.iter_mut().chain(pixels.skin.iter_mut()) {
            *p = p.map(|v| v * 0.5);
        }
        let look = measure(&pixels).unwrap().over(&Grade::default());
        assert!(luma(grade::apply(&look, None, dim)) > luma(dim) + 0.08);
    }

    #[test]
    fn blacks_that_are_black_already_are_not_crushed() {
        let film = |c: [f32; 3]| c.map(|v| v * 0.55);
        let look = measure(&room(film)).unwrap().over(&Grade::default());
        assert!(look.exposure > 0.5, "{look:?}");
        let black = luma(grade::apply(&look, None, film([0.03; 3])));
        assert!((0.005..0.06).contains(&black), "{look:?}: {black}");
    }

    #[test]
    fn a_beige_wall_does_not_turn_the_skin_blue() {
        // No grey anywhere: the wall alone says the light was warm, the face says it wasn't.
        let mut pixels = Pixels::default();
        pixels.all = vec![[0.72, 0.62, 0.48]; 3000];
        pixels.all.extend(vec![SKIN; 1000]);
        pixels.skin = vec![SKIN; 200];
        let look = measure(&pixels).unwrap().over(&Grade::default());
        assert_eq!(off_skin(grade::apply(&look, None, SKIN)), 0.0, "{look:?}");
    }

    #[test]
    fn coloured_lights_with_no_grey_leave_the_balance_alone() {
        let mut pixels = Pixels::default();
        pixels.all = vec![[0.75, 0.1, 0.6]; 2000];
        pixels.all.extend(vec![[0.1, 0.25, 0.8]; 2000]);
        let measured = measure(&pixels).unwrap();
        assert!(!measured.balanced && measured.warmth == 0.0 && measured.tint == 0.0);
    }

    /// Looks at real footage: `GRADE_FILE=<video> GRADE_OUT=<folder> GRADE_FACE=x,y,half`
    /// writes before.png and
    /// after.png.
    #[test]
    #[ignore]
    fn probe_real_footage() {
        let file = std::env::var("GRADE_FILE").unwrap();
        let out = std::path::PathBuf::from(std::env::var("GRADE_OUT").unwrap());
        let file = Path::new(&file);
        // The middle of the cheeks and half the width of a square on them, as picture shares.
        let face: Vec<f32> = std::env::var("GRADE_FACE")
            .unwrap_or("0,0,0".into())
            .split(',')
            .map(|v| v.parse().unwrap())
            .collect();
        let info = crate::media::ffmpeg::probe_video(file).unwrap();
        let (w, h) = crate::face::yunet::fit(info.width, info.height, 640);
        let mut pixels = Pixels::default();
        let mut still = Vec::new();
        crate::media::ffmpeg::sample_bgr(file, 5, w, h, &mut |i, bgr| {
            for (n, p) in bgr.chunks_exact(3).enumerate().step_by(7) {
                let rgb = [p[2], p[1], p[0]].map(|v| v as f32 / 255.0);
                pixels.all.push(rgb);
                let x = (n as u32 % w) as f32 / w as f32;
                let y = (n as u32 / w) as f32 / h as f32;
                if (x - face[0]).abs() < face[2] && (y - face[1]).abs() < face[2] {
                    pixels.skin.push(rgb);
                }
            }
            if i < 3 {
                still = bgr.to_vec();
            }
            i < 24
        })
        .unwrap();
        let measured = measure(&pixels).unwrap();
        println!("{measured:?}");
        let look = measured.over(&Grade::default());
        for (name, on) in [("before.png", false), ("after.png", true)] {
            let rgb: Vec<u8> = still
                .chunks_exact(3)
                .flat_map(|p| {
                    let c = [p[2], p[1], p[0]].map(|v| v as f32 / 255.0);
                    let c = if on { grade::apply(&look, None, c) } else { c };
                    c.map(|v| (v * 255.0).round() as u8)
                })
                .collect();
            image::RgbImage::from_raw(w, h, rgb)
                .unwrap()
                .save(out.join(name))
                .unwrap();
        }
    }
}
