//! Tutorial effects on the screen (FX-2): blur or hide a part of it (API keys, emails,
//! balances), a spotlight that dims all but a part, a magnifier, dimming or blurring
//! behind a graphic, and a graphic drawn behind the camera's person (LAY-5).
//!
//! A screen effect is a rectangle of a screen recording's own picture (0..1 of its frame) for a
//! stretch of its own clock, like chapters and shorts are anchored in an asset's time. Crops,
//! zooms and layouts change how the picture is drawn, and cuts change what plays, but never
//! what a moment of the recording shows, so the effect stays on what it covers in the preview
//! and the export alike (the one drawing path, `export::SceneEvaluator::scene_at`). Dimming
//! and blurring behind a graphic follow its graphic clip instead.
//!
//! A blur or hide is drawn fully for its whole stretch: it never fades, so nothing it covers
//! shows for even a frame.
//!
//! Snap zooms, shakes and flashes (HYP-2) move or cover the whole frame under the captions,
//! timed on the screen recording's clock like the rest: [`frame_view_at`] gives the move (a
//! scale and shift every layer takes, GPU and CPU alike) and [`flash_at`] the colour over it.
//! A shake's path comes from its id, so the preview and the export draw the same one.
//!
//! A freeze frame holds the picture (HYP-6, [`freeze_at`]); music drops, bleeps and voice
//! effects on a word change only the sound, in the mixer (`media/audio.rs`).
use crate::project::revision::EditDocument;
use crate::sequence::Role;
use serde::{Deserialize, Serialize};

/// Spotlights and magnifiers ease in and out over this much of the recording's clock.
pub const EASE_US: u64 = 250_000;
/// The smallest effect: a hundredth of the picture across.
const MIN_SIZE: f32 = 0.01;
/// At most this many effects in a video.
pub const MAX_EFFECTS: usize = 500;
/// The library sound a music drop comes back in with (HYP-6), at its end.
pub const DROP_HIT: &str = "hit-boom";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum EffectKind {
    /// Blurred so text can't be read: what it shows is reduced to a coarse grid of colour.
    Blur,
    /// Covered by a solid block: the safest way to keep something out of a video.
    Hide,
    /// The rest of the screen dims, this part stays bright.
    Spotlight,
    /// This part shown larger beside itself, in a round lens.
    Magnify,
    /// Everything behind a graphic dims while it plays.
    Dim,
    /// The screen and camera behind a graphic blur while it plays.
    BlurBehind,
    /// The graphic sits behind the camera's person (in front of their room), from the
    /// camera's matte (FX-1): words and shapes stand behind the head (LAY-5).
    BehindPerson,
    /// The whole frame punches in on a point or the face, held, then snapped or eased back.
    SnapZoom,
    /// The whole frame shakes, dying away.
    Shake,
    /// A white or coloured flash over the frame, fading out.
    Flash,
    /// The picture holds its first frame for the stretch (HYP-6); a box spotlights a part.
    Freeze,
    /// The music stops for the stretch and comes back in with a hit.
    MusicDrop,
    /// The voice is replaced by a beep.
    Bleep,
    /// The voice goes up in pitch.
    PitchUp,
    /// The voice echoes.
    Echo,
    /// A colour builds over the frame, strongest at its edges, up to its end: the red before a
    /// "busted" stamp, the teal before "confirmed" (default red).
    Tint,
    /// The camera's picture punches bigger in two frames, then settles back over the stretch:
    /// a shock or a laugh.
    CamPunch,
    /// The camera's background behind the person (from their matte) turns one colour,
    /// blinking every two frames for its first half second: a check mark's "yes" (default
    /// green).
    BackdropFlash,
    /// A highlighter over words on the screen, swept from left to right as they are read.
    Marker,
    /// The answer: the whole picture turns green (or red, `color`) at once and holds, and so do
    /// the caption's words said meanwhile.
    Verdict,
    /// A fail: the face fills the frame in black and white with a slow push in.
    FailFace,
    /// The picture starts blurred and clears, for the opening of a long explainer.
    ClearIn,
}

impl EffectKind {
    /// Timed on a recording's clock (all but the ones behind a graphic).
    pub fn on_screen(self) -> bool {
        !self.behind_graphic()
    }

    /// Moves or covers the whole frame rather than a box of the screen (HYP-2).
    pub fn whole_frame(self) -> bool {
        matches!(
            self,
            Self::SnapZoom
                | Self::Shake
                | Self::Flash
                | Self::Tint
                | Self::CamPunch
                | Self::BackdropFlash
                | Self::Verdict
                | Self::FailFace
                | Self::ClearIn
        )
    }

    /// Changes the sound, not the picture (HYP-6).
    pub fn sound(self) -> bool {
        matches!(
            self,
            Self::MusicDrop | Self::Bleep | Self::PitchUp | Self::Echo
        )
    }

    /// Follows a graphic clip rather than a stretch of a recording.
    pub fn behind_graphic(self) -> bool {
        matches!(self, Self::Dim | Self::BlurBehind | Self::BehindPerson)
    }

    /// Never eased: shown whole for its stretch.
    pub fn covers(self) -> bool {
        matches!(self, Self::Blur | Self::Hide)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Blur => "blur",
            Self::Hide => "hide",
            Self::Spotlight => "spotlight",
            Self::Magnify => "magnifier",
            Self::Dim => "dim behind graphic",
            Self::BlurBehind => "blur behind graphic",
            Self::BehindPerson => "graphic behind the person",
            Self::SnapZoom => "snap zoom",
            Self::Shake => "shake",
            Self::Flash => "flash",
            Self::Freeze => "freeze frame",
            Self::MusicDrop => "music drop",
            Self::Bleep => "bleep",
            Self::PitchUp => "pitch up",
            Self::Echo => "echo",
            Self::Tint => "tint build-up",
            Self::CamPunch => "camera punch",
            Self::BackdropFlash => "background flash",
            Self::Marker => "marker",
            Self::Verdict => "verdict colour",
            Self::FailFace => "face in black and white",
            Self::ClearIn => "blurred opening",
        }
    }
}

/// A rectangle of a picture, each value 0..1 of its width or height.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    /// Inside the picture, at least [`MIN_SIZE`] across, or `None` when it isn't a rectangle.
    pub fn clamped(self) -> Option<Self> {
        let finite = [self.x, self.y, self.w, self.h]
            .iter()
            .all(|v| v.is_finite());
        if !finite {
            return None;
        }
        let x0 = self.x.clamp(0.0, 1.0);
        let y0 = self.y.clamp(0.0, 1.0);
        let x1 = (self.x + self.w).clamp(0.0, 1.0);
        let y1 = (self.y + self.h).clamp(0.0, 1.0);
        (x1 - x0 >= MIN_SIZE && y1 - y0 >= MIN_SIZE).then_some(Self {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ScreenEffect {
    pub id: String,
    pub kind: EffectKind,
    /// The screen recording (or video) it is drawn on; none behind a graphic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset: Option<String>,
    /// The stretch of that media's own clock it shows for.
    #[serde(default)]
    pub start_us: u64,
    #[serde(default)]
    pub end_us: u64,
    /// The part of the picture it covers or points at (a dim covers the whole canvas).
    #[serde(default = "whole")]
    pub area: Area,
    /// How strong: spotlight, freeze and dim, how dark the rest goes (0..1, default 0.6 and 0.5);
    /// magnifier, how much larger (1.5..4, default 2); blur and blur behind, how coarse (0..1,
    /// default 0.5); pitch up, how much higher (1.2..2, default 1.5); echo, each repeat's
    /// level (0.2..0.7, default 0.5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<f32>,
    /// The graphic clip a dim or blur behind sits under: it plays with that clip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graphic: Option<String>,
    /// A snap zoom's, shake's or flash's own settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hype: Option<Hype>,
}

/// Settings of a snap zoom, shake or flash (HYP-2), or a freeze's arrow (HYP-6); each
/// defaults when left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Hype {
    /// Snap zoom: on the camera's face instead of the middle of `area`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub face: bool,
    /// Snap zoom: frames (of 30 a second) to reach the full zoom, 0 to 3 (default 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frames: Option<u8>,
    /// Snap zoom: eases back out over a quarter second instead of snapping back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ease_out: bool,
    /// Shake: how fast it dies away, 0 (not at all) to 1 (default 0.6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decay: Option<f32>,
    /// Flash, tint, background flash, or a freeze's arrow (default yellow): its colour,
    /// `#RRGGBB`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Freeze with a box: an arrow points at the box as well.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub arrow: bool,
}

/// A freeze's arrow when it names no colour.
pub const ARROW_YELLOW: [u8; 3] = [255, 214, 10];

/// One frame of the 30 a second that a snap zoom's `frames` counts.
pub const SNAP_FRAME_US: u64 = 33_333;
/// A shake's path changes direction this many times a second.
const SHAKE_HZ: f32 = 18.0;
/// A shake at amount 1 moves the frame this share of its height at most.
const SHAKE_REACH: f32 = 0.04;

fn whole() -> Area {
    Area {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    }
}

impl ScreenEffect {
    /// Its strength, defaulted and within range.
    pub fn amount(&self) -> f32 {
        let (default, low, high) = match self.kind {
            EffectKind::Spotlight => (0.6, 0.1, 0.95),
            // A freeze may leave the rest as bright as it was.
            EffectKind::Freeze => (0.6, 0.0, 0.95),
            EffectKind::Dim => (0.5, 0.1, 0.95),
            EffectKind::Magnify => (2.0, 1.5, 4.0),
            EffectKind::Blur | EffectKind::BlurBehind => (0.5, 0.0, 1.0),
            EffectKind::Hide | EffectKind::BehindPerson => (1.0, 1.0, 1.0),
            EffectKind::SnapZoom => (1.3, 1.1, 1.6),
            EffectKind::Shake => (0.5, 0.1, 1.0),
            EffectKind::Flash => (0.9, 0.1, 1.0),
            EffectKind::PitchUp => (1.5, 1.2, 2.0),
            EffectKind::Echo => (0.5, 0.2, 0.7),
            EffectKind::Tint => (0.45, 0.1, 0.9),
            EffectKind::CamPunch => (1.25, 1.05, 1.6),
            EffectKind::BackdropFlash => (1.0, 0.3, 1.0),
            EffectKind::Marker => (0.42, 0.2, 0.7),
            EffectKind::Verdict => (0.6, 0.2, 0.9),
            EffectKind::FailFace => (1.15, 1.0, 1.4),
            EffectKind::ClearIn => (1.0, 0.4, 1.0),
            EffectKind::MusicDrop | EffectKind::Bleep => (1.0, 1.0, 1.0),
        };
        self.amount
            .filter(|a| a.is_finite())
            .unwrap_or(default)
            .clamp(low, high)
    }

    /// How much of it shows at `source_us` of its media (0 when not at all), easing a spotlight
    /// or magnifier in and out.
    pub fn weight_at(&self, source_us: u64) -> f32 {
        if source_us < self.start_us || source_us >= self.end_us {
            return 0.0;
        }
        if self.kind.covers() {
            return 1.0;
        }
        if self.kind.whole_frame() {
            return self.hype_weight(source_us - self.start_us);
        }
        let ease = EASE_US.min((self.end_us - self.start_us) / 2).max(1);
        let edge = (source_us - self.start_us).min(self.end_us - 1 - source_us);
        let t = (edge as f32 / ease as f32).min(1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

impl ScreenEffect {
    fn hype(&self) -> Hype {
        self.hype.clone().unwrap_or_default()
    }

    /// A freeze frame's arrow pointing at its box (HYP-6).
    pub fn arrow(&self) -> bool {
        self.kind == EffectKind::Freeze && self.hype.as_ref().is_some_and(|h| h.arrow)
    }

    /// The colour of a freeze's arrow (FX-7) or a marker.
    pub fn arrow_rgb(&self) -> [u8; 3] {
        self.hype
            .as_ref()
            .and_then(|h| h.color.as_deref())
            .and_then(|c| crate::project::layout::parse_hex_rgb(c).ok())
            .unwrap_or(ARROW_YELLOW)
    }

    /// How far in a snap zoom, shake or flash is `elapsed` µs after it starts (0 to 1).
    fn hype_weight(&self, elapsed: u64) -> f32 {
        let length = (self.end_us - self.start_us).max(1);
        let left = length - elapsed.min(length);
        let smooth = |t: f32| {
            let t = t.clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        match self.kind {
            EffectKind::SnapZoom => {
                let hype = self.hype();
                // Frame i (from 0) of a snap reached in n frames shows (i + 1) / (n + 1) of it.
                let frames = u64::from(hype.frames.unwrap_or(1).min(3));
                let rise = ((elapsed / SNAP_FRAME_US + 1) as f32 / (frames + 1) as f32).min(1.0);
                let fall = if hype.ease_out {
                    smooth(left as f32 / EASE_US.min(length / 2).max(1) as f32)
                } else {
                    1.0
                };
                rise * fall
            }
            EffectKind::Shake => {
                let decay = self.hype().decay.unwrap_or(0.6).clamp(0.0, 1.0);
                let t = elapsed as f32 / length as f32;
                (-4.0 * decay * t).exp()
            }
            EffectKind::Flash => {
                let t = left as f32 / length as f32;
                t * t
            }
            // Builds to its end, where a stamp or a cut takes over.
            EffectKind::Tint => smooth(elapsed as f32 / length as f32),
            // Up in two frames, back down over the rest.
            EffectKind::CamPunch => {
                let rise = ((elapsed / SNAP_FRAME_US + 1) as f32 / 3.0).min(1.0);
                rise * smooth(left as f32 / length as f32 * 1.25)
            }
            // On at once, like the answer; it fades over its last third of a second.
            EffectKind::Verdict => {
                let rise = ((elapsed / SNAP_FRAME_US + 1) as f32 / 3.0).min(1.0);
                rise * smooth(left as f32 / 350_000u64.min(length / 2).max(1) as f32)
            }
            // Blurred for the first half, clear at its end.
            EffectKind::ClearIn => 1.0 - smooth(elapsed as f32 / length as f32 * 2.0 - 1.0),
            _ => 1.0,
        }
    }
}

/// A move of the whole frame: canvas point `p` lands on `p * scale + shift` (pixels).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameView {
    pub scale: f32,
    pub shift: [f32; 2],
}

impl FrameView {
    pub const STILL: Self = Self {
        scale: 1.0,
        shift: [0.0, 0.0],
    };

    /// `self` then `next`.
    pub(crate) fn then(self, next: Self) -> Self {
        Self {
            scale: self.scale * next.scale,
            shift: [
                self.shift[0] * next.scale + next.shift[0],
                self.shift[1] * next.scale + next.shift[1],
            ],
        }
    }

    pub fn is_still(&self) -> bool {
        (self.scale - 1.0).abs() < 1e-6 && self.shift[0].abs() < 1e-3 && self.shift[1].abs() < 1e-3
    }
}

/// A zoom by `scale` (at least 1) on canvas point `at`, bringing it toward the middle as far as
/// the frame stays covered.
pub fn zoom_on(at: [f32; 2], scale: f32, width: f32, height: f32) -> FrameView {
    let scale = scale.max(1.0);
    let shift = |p: f32, side: f32| {
        // Where the point lands: the middle, if the scaled frame still covers [0, side].
        let lands = (side / 2.0).clamp(side - scale * (side - p), scale * p);
        lands - scale * p
    };
    FrameView {
        scale,
        shift: [shift(at[0], width), shift(at[1], height)],
    }
}

/// A stable hash of `text` (FNV-1a), the same on every run and computer.
fn seed_of(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// A value from -1 to 1 for step `k` of seed `seed`.
fn noise_step(seed: u64, k: u64) -> f32 {
    let mut x = seed ^ k.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^= x >> 33;
    x = x.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    x ^= x >> 33;
    (x >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}

/// Smooth noise from -1 to 1 at `t` seconds: steps at [`SHAKE_HZ`], eased between.
fn noise(seed: u64, t: f32) -> f32 {
    let at = t * SHAKE_HZ;
    let k = at.floor();
    let f = at - k;
    let f = f * f * (3.0 - 2.0 * f);
    let k = k as u64;
    noise_step(seed, k) * (1.0 - f) + noise_step(seed, k + 1) * f
}

/// A shake's offset in pixels on a `height`-tall frame, `elapsed` µs in and `weight` strong.
pub fn shake_offset(effect: &ScreenEffect, elapsed: u64, weight: f32, height: f32) -> [f32; 2] {
    let seed = seed_of(&effect.id);
    let t = elapsed as f32 / 1e6;
    let reach = effect.amount() * SHAKE_REACH * height * weight;
    [noise(seed, t) * reach, noise(seed ^ 0x5bd1_e995, t) * reach]
}

/// The move of the whole frame from the snap zooms and shakes on `asset` at `source_us` of its
/// clock, on a `width` x `height` canvas; `point` gives a snap zoom's canvas point (from its
/// area, or the face). A shake zooms in just enough that no edge shows.
pub fn frame_view_at(
    effects: &[ScreenEffect],
    asset: &str,
    source_us: u64,
    width: f32,
    height: f32,
    point: impl Fn(&ScreenEffect) -> Option<[f32; 2]>,
) -> FrameView {
    let mut view = FrameView::STILL;
    let showing = |kind: EffectKind| {
        effects.iter().filter(move |e| {
            e.kind == kind
                && e.asset.as_deref() == Some(asset)
                && source_us >= e.start_us
                && source_us < e.end_us
        })
    };
    for effect in showing(EffectKind::SnapZoom) {
        let weight = effect.weight_at(source_us);
        let Some(at) = point(effect) else { continue };
        if weight <= 0.0 {
            continue;
        }
        let full = zoom_on(at, effect.amount(), width, height);
        // Part of the way: scale and shift both go linearly, so the frame stays covered.
        let part = FrameView {
            scale: 1.0 + (full.scale - 1.0) * weight,
            shift: [full.shift[0] * weight, full.shift[1] * weight],
        };
        view = view.then(part);
    }
    for effect in showing(EffectKind::Shake) {
        let weight = effect.weight_at(source_us);
        let [dx, dy] = shake_offset(effect, source_us - effect.start_us, weight, height);
        let scale = 1.0 + 2.0 * (dx.abs() / width).max(dy.abs() / height);
        let about = |side: f32, d: f32| side / 2.0 * (1.0 - scale) + d;
        view = view.then(FrameView {
            scale,
            shift: [about(width, dx), about(height, dy)],
        });
    }
    view
}

/// The flash over the frame from `asset` at `source_us`: its colour (RGB, 0 to 1) and opacity.
pub fn flash_at(effects: &[ScreenEffect], asset: &str, source_us: u64) -> Option<([f32; 3], f32)> {
    effects
        .iter()
        .filter(|e| e.kind == EffectKind::Flash && e.asset.as_deref() == Some(asset))
        .filter_map(|e| {
            let weight = e.weight_at(source_us);
            (weight > 0.0).then(|| {
                let rgb = e
                    .hype()
                    .color
                    .and_then(|c| crate::project::layout::parse_hex_rgb(&c).ok())
                    .unwrap_or([255, 255, 255]);
                (rgb.map(|v| v as f32 / 255.0), e.amount() * weight)
            })
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// The colour building over the frame on `asset` at `source_us` of its clock, and how strong it
/// is now (0 to 1), if a tint plays.
pub fn tint_at(effects: &[ScreenEffect], asset: &str, source_us: u64) -> Option<([f32; 3], f32)> {
    effects
        .iter()
        .filter(|e| e.kind == EffectKind::Tint && e.asset.as_deref() == Some(asset))
        .filter_map(|e| {
            let weight = e.weight_at(source_us);
            (weight > 0.0).then(|| {
                let rgb = e
                    .hype()
                    .color
                    .and_then(|c| crate::project::layout::parse_hex_rgb(&c).ok())
                    .unwrap_or(TINT_RED);
                (rgb.map(|v| v as f32 / 255.0), e.amount() * weight)
            })
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// How far a marker has swept over its words at `source_us` (0 to 1).
pub fn marker_sweep(effect: &ScreenEffect, source_us: u64) -> f32 {
    const SWEEP_US: f32 = 450_000.0;
    let t = (source_us.saturating_sub(effect.start_us) as f32 / SWEEP_US).min(1.0);
    1.0 - (1.0 - t).powi(3)
}

/// The verdict on `asset` at `source_us` of its clock: its colour, how strong it is now (0 to
/// 1) and how long it has played.
pub fn verdict_at(
    effects: &[ScreenEffect],
    asset: &str,
    source_us: u64,
) -> Option<([u8; 3], f32, u64)> {
    let e = effects.iter().rev().find(|e| {
        e.kind == EffectKind::Verdict
            && e.asset.as_deref() == Some(asset)
            && (e.start_us..e.end_us).contains(&source_us)
    })?;
    let color = e.hype().color.unwrap_or_else(|| BACKDROP_GREEN.into());
    let rgb = crate::project::layout::parse_hex_rgb(&color).ok()?;
    Some((
        rgb,
        e.amount() * e.weight_at(source_us),
        source_us - e.start_us,
    ))
}

/// How much closer the face is at `source_us` of `asset`'s clock while a fail shows it alone in
/// black and white (`None` when none does): from 1 to its amount, slowly, at an even speed.
pub fn fail_face_at(effects: &[ScreenEffect], asset: &str, source_us: u64) -> Option<f32> {
    let e = effects.iter().find(|e| {
        e.kind == EffectKind::FailFace
            && e.asset.as_deref() == Some(asset)
            && (e.start_us..e.end_us).contains(&source_us)
    })?;
    let t = (source_us - e.start_us) as f32 / (e.end_us - e.start_us).max(1) as f32;
    Some(1.0 + (e.amount() - 1.0) * t)
}

/// How blurred the picture on `asset` still is at `source_us` of its clock (0 clear, 1 all).
pub fn clear_in_at(effects: &[ScreenEffect], asset: &str, source_us: u64) -> f32 {
    effects
        .iter()
        .filter(|e| e.kind == EffectKind::ClearIn && e.asset.as_deref() == Some(asset))
        .map(|e| e.amount() * e.weight_at(source_us))
        .fold(0.0, f32::max)
}

/// The colour behind the person on `asset` at `source_us` of its clock, as `#RRGGBB`, and how
/// much (0 to 1), if a background flash plays: on and off every two frames (at 30 fps) for its
/// first half second, then held.
pub fn backdrop_flash_at(
    effects: &[ScreenEffect],
    asset: &str,
    source_us: u64,
) -> Option<(String, f32)> {
    const FRAMES_US: u64 = 66_667;
    const BLINKING_US: u64 = 500_000;
    let e = effects.iter().find(|e| {
        e.kind == EffectKind::BackdropFlash
            && e.asset.as_deref() == Some(asset)
            && (e.start_us..e.end_us).contains(&source_us)
    })?;
    let into = source_us - e.start_us;
    if into < BLINKING_US && (into / FRAMES_US) % 2 == 1 {
        return None;
    }
    let color = e.hype().color.unwrap_or_else(|| BACKDROP_GREEN.into());
    Some((color, e.amount().clamp(0.0, 1.0)))
}

/// A background flash's colour when it names none: a chroma green, "yes".
pub const BACKDROP_GREEN: &str = "#22C55E";

/// A tint's colour when it names none: the red before "busted".
pub const TINT_RED: [u8; 3] = [0xE5, 0x26, 0x2E];

/// How much bigger the camera's picture is drawn on `asset` at `source_us` (1 when no camera
/// punch plays).
pub fn cam_punch_at(effects: &[ScreenEffect], asset: &str, source_us: u64) -> f32 {
    effects
        .iter()
        .filter(|e| e.kind == EffectKind::CamPunch && e.asset.as_deref() == Some(asset))
        .map(|e| 1.0 + (e.amount() - 1.0) * e.weight_at(source_us))
        .fold(1.0, f32::max)
}

/// The freeze frame on `asset` at `source_us` of its clock (HYP-6): the moment of the clock
/// its pictures hold, and itself with how far its spotlight (and arrow, if it has one) is in
/// when it has a box.
pub fn freeze_at<'a>(
    effects: &'a [ScreenEffect],
    asset: &str,
    source_us: u64,
) -> Option<(u64, Option<(&'a ScreenEffect, f32)>)> {
    let freeze = effects.iter().find(|e| {
        e.kind == EffectKind::Freeze
            && e.asset.as_deref() == Some(asset)
            && source_us >= e.start_us
            && source_us < e.end_us
    })?;
    let spot = (freeze.area != whole()).then(|| {
        let ease = EASE_US.min((freeze.end_us - freeze.start_us) / 2).max(1);
        let edge = (source_us - freeze.start_us).min(freeze.end_us - 1 - source_us);
        let t = (edge as f32 / ease as f32).min(1.0);
        (freeze, t * t * (3.0 - 2.0 * t))
    });
    Some((freeze.start_us, spot))
}

/// The screen effects on `asset` showing at `source_us` of its clock, in the order drawn (the
/// order they were added, a magnifier last so it shows what the others did), with how much.
pub fn on_screen_at<'a>(
    effects: &'a [ScreenEffect],
    asset: &str,
    source_us: u64,
) -> Vec<(&'a ScreenEffect, f32)> {
    let mut shown: Vec<(&ScreenEffect, f32)> = effects
        .iter()
        .filter(|e| {
            e.kind.on_screen()
                && !e.kind.whole_frame()
                && !e.kind.sound()
                && e.kind != EffectKind::Freeze
                && e.asset.as_deref() == Some(asset)
        })
        .filter_map(|e| {
            let weight = e.weight_at(source_us);
            (weight > 0.0).then_some((e, weight))
        })
        .collect();
    shown.sort_by_key(|(e, _)| e.kind == EffectKind::Magnify);
    shown
}

/// The `kind` effect (a dim or a blur) behind graphic clip `clip_id` at `local_us` of its
/// `len_us`: its amount and how far in it is (eased in and out), if it has one.
pub fn behind(
    effects: &[ScreenEffect],
    kind: EffectKind,
    clip_id: &str,
    local_us: u64,
    len_us: u64,
) -> Option<(f32, f32)> {
    let effect = effects
        .iter()
        .find(|e| e.kind == kind && e.graphic.as_deref() == Some(clip_id))?;
    let ease = EASE_US.min(len_us / 2).max(1);
    let last = len_us.saturating_sub(1);
    let local = local_us.min(last);
    let edge = local.min(last - local);
    let t = (edge as f32 / ease as f32).min(1.0);
    Some((effect.amount(), t * t * (3.0 - 2.0 * t)))
}

/// How dark the canvas goes behind graphic clip `clip_id` at `local_us` of its `len_us`
/// (eased in and out), if it has a dim.
pub fn dim_behind(
    effects: &[ScreenEffect],
    clip_id: &str,
    local_us: u64,
    len_us: u64,
) -> Option<f32> {
    behind(effects, EffectKind::Dim, clip_id, local_us, len_us).map(|(a, w)| a * w)
}

/// `effect` checked against `document`: a known screen media (or graphic clip for one behind a
/// graphic), a real stretch and rectangle. Answers it tidied.
pub fn checked(document: &EditDocument, mut effect: ScreenEffect) -> Result<ScreenEffect, String> {
    if effect.kind.behind_graphic() {
        let graphic = effect
            .graphic
            .as_deref()
            .ok_or_else(|| format!("A {} needs its graphic clip", effect.kind.label()))?;
        let (_, clip) = document
            .sequence
            .clip(graphic)
            .ok_or_else(|| format!("No clip {graphic}"))?;
        if !document.asset(&clip.asset).is_some_and(|a| a.is_graphic()) {
            return Err(format!("Clip {graphic} is not a graphic"));
        }
        effect.asset = None;
        effect.area = whole();
        effect.start_us = 0;
        effect.end_us = 0;
        return Ok(effect);
    }
    effect.graphic = None;
    if effect.kind.whole_frame() {
        let mut hype = effect.hype.take().unwrap_or_default();
        if effect.kind != EffectKind::SnapZoom {
            effect.area = whole();
            hype.face = false;
        }
        if let Some(color) = &hype.color {
            crate::project::layout::parse_hex_rgb(color)?;
        }
        hype.frames = hype.frames.map(|f| f.min(3));
        hype.arrow = false;
        effect.hype = (hype != Hype::default()).then_some(hype);
    } else if effect.kind == EffectKind::Marker {
        // Only its colour.
        let color = effect.hype.take().and_then(|h| h.color);
        if let Some(color) = &color {
            crate::project::layout::parse_hex_rgb(color)?;
        }
        effect.hype = color.map(|color| Hype {
            color: Some(color),
            ..Hype::default()
        });
    } else if effect.kind == EffectKind::Freeze && effect.area != whole() {
        // A freeze keeps only its arrow and that arrow's colour, and only with a box to point at.
        effect.hype = match effect.hype.take().filter(|h| h.arrow) {
            Some(hype) => {
                if let Some(color) = &hype.color {
                    crate::project::layout::parse_hex_rgb(color)?;
                }
                Some(Hype {
                    arrow: true,
                    color: hype.color,
                    ..Hype::default()
                })
            }
            None => None,
        };
    } else {
        effect.hype = None;
    }
    if effect.kind.sound() {
        effect.area = whole();
    }
    let asset_id = effect
        .asset
        .as_deref()
        .ok_or("A screen effect needs the media it is drawn on")?;
    let asset = document
        .asset(asset_id)
        .ok_or_else(|| format!("No media {asset_id}"))?;
    // A sound effect may sit on speech with no picture (a narration, HYP-6).
    if !effect.kind.sound() && (asset.is_still() || asset.width == 0) {
        return Err(format!("\"{}\" has no moving picture to mark", asset.name));
    }
    effect.end_us = effect.end_us.min(asset.duration_us);
    if effect.end_us <= effect.start_us + 100_000 {
        return Err("An effect needs at least a tenth of a second".into());
    }
    effect.area = effect
        .area
        .clamped()
        .ok_or("The area must be a rectangle inside the picture (x, y, w, h from 0 to 1)")?;
    Ok(effect)
}

/// The screen clip playing at `edited_us` (the topmost one whose picture is the screen).
fn screen_clip_at(document: &EditDocument, edited_us: u64) -> Option<&crate::sequence::Clip> {
    document
        .sequence
        .video_tracks()
        .rev()
        .filter(|t| !t.hidden)
        .flat_map(|t| t.clips.iter().map(move |c| (t, c)))
        .find(|(t, c)| {
            c.local_us(edited_us).is_some()
                && crate::sequence::clip_role(&document.assets, t, c) == Some(Role::Screen)
        })
        .map(|(_, c)| c)
}

/// The screen media and its clock for edited time `[from_us, to_us)`: the media of the screen
/// playing at `from_us`, from the earliest to the latest moment of it the stretch plays.
pub fn anchor(
    document: &EditDocument,
    from_us: u64,
    to_us: u64,
) -> Result<(String, u64, u64), String> {
    let first = screen_clip_at(document, from_us)
        .ok_or("No screen recording plays there to put an effect on")?;
    anchor_on(document, first.asset.clone(), false, from_us, to_us)
        .ok_or_else(|| "No screen recording plays there to put an effect on".into())
}

/// [`anchor`] for a sound effect (HYP-6): the screen recording playing at `from_us`, else the
/// speech playing there (a faceless narration, a camera-only take's sound), on its own clock.
pub fn anchor_sound(
    document: &EditDocument,
    from_us: u64,
    to_us: u64,
) -> Result<(String, u64, u64), String> {
    if let Some(first) = screen_clip_at(document, from_us) {
        if let Some(found) = anchor_on(document, first.asset.clone(), false, from_us, to_us) {
            return Ok(found);
        }
    }
    let speech = document
        .sequence
        .audio_tracks()
        .filter(|t| !t.muted)
        .flat_map(|t| t.clips.iter().map(move |c| (t, c)))
        .find(|(t, c)| {
            c.local_us(from_us).is_some()
                && crate::sequence::clip_role(&document.assets, t, c) == Some(Role::Mic)
        })
        .map(|(_, c)| c.asset.clone())
        .ok_or("No recording or speech plays there to put a sound effect on")?;
    anchor_on(document, speech, true, from_us, to_us)
        .ok_or_else(|| "No recording or speech plays there to put a sound effect on".into())
}

/// Media `asset`'s earliest and latest moments playing in edited `[from_us, to_us)`, on video
/// tracks (or audio tracks with `sound`).
fn anchor_on(
    document: &EditDocument,
    asset: String,
    sound: bool,
    from_us: u64,
    to_us: u64,
) -> Option<(String, u64, u64)> {
    let mut start = u64::MAX;
    let mut end = 0;
    let tracks: Vec<&crate::sequence::Track> = if sound {
        document.sequence.audio_tracks().collect()
    } else {
        document.sequence.video_tracks().collect()
    };
    for track in tracks {
        for clip in track.clips.iter().filter(|c| c.asset == asset) {
            let a = clip.start_us.max(from_us);
            let b = clip.end_us().min(to_us.max(from_us + 1));
            if a >= b {
                continue;
            }
            if let (Some(s), Some(e)) = (clip.local_us(a), clip.local_us(b - 1)) {
                start = start.min(s);
                end = end.max(e + 1);
            }
        }
    }
    (start < end).then_some((asset, start, end))
}

/// The edited stretch an effect plays in (its first moment to its last on the timeline), if it
/// plays at all.
pub fn edited_span(document: &EditDocument, effect: &ScreenEffect) -> Option<(u64, u64)> {
    if effect.kind.behind_graphic() {
        let (_, clip) = document.sequence.clip(effect.graphic.as_deref()?)?;
        return Some((clip.start_us, clip.end_us()));
    }
    let asset = effect.asset.as_deref()?;
    let on = |tracks: Vec<&crate::sequence::Track>| {
        let mut span: Option<(u64, u64)> = None;
        for track in tracks {
            for clip in track.clips.iter().filter(|c| c.asset == asset) {
                let a = effect.start_us.max(clip.in_us);
                let b = effect.end_us.min(clip.out_us());
                if a >= b {
                    continue;
                }
                let (s, e) = (clip.timeline_at(a), clip.timeline_at(b));
                span = Some(span.map_or((s, e), |(x, y)| (x.min(s), y.max(e))));
            }
        }
        span
    };
    // A sound effect on speech with no picture plays on the speech's clock (HYP-6).
    on(document.sequence.video_tracks().collect()).or_else(|| {
        effect
            .kind
            .sound()
            .then(|| on(document.sequence.audio_tracks().collect()))
            .flatten()
    })
}

/// A new effect id not taken in `document`.
pub fn new_id(document: &EditDocument) -> String {
    (1..)
        .map(|n| format!("fx{n}"))
        .find(|id| !document.effects.iter().any(|e| &e.id == id))
        .expect("an id is free")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn effect(kind: EffectKind, start: u64, end: u64) -> ScreenEffect {
        ScreenEffect {
            id: "fx1".into(),
            kind,
            asset: Some("rec".into()),
            start_us: start,
            end_us: end,
            area: Area {
                x: 0.1,
                y: 0.1,
                w: 0.2,
                h: 0.1,
            },
            amount: None,
            graphic: None,
            hype: None,
        }
    }

    #[test]
    fn a_marker_sweeps_a_verdict_lands_at_once_and_a_fail_closes_in() {
        let marker = effect(EffectKind::Marker, 1_000_000, 3_000_000);
        assert_eq!(marker_sweep(&marker, 1_000_000), 0.0);
        assert!(marker_sweep(&marker, 1_100_000) < marker_sweep(&marker, 1_300_000));
        assert_eq!(marker_sweep(&marker, 1_500_000), 1.0);

        let mut verdict = effect(EffectKind::Verdict, 1_000_000, 2_000_000);
        let at = |e: &ScreenEffect, t| verdict_at(std::slice::from_ref(e), "rec", t);
        assert_eq!(at(&verdict, 999_999), None);
        let (green, strong, since) = at(&verdict, 1_100_000).unwrap();
        assert!(green[1] > green[0] && since == 100_000);
        assert!((strong - 0.6).abs() < 1e-6 && at(&verdict, 1_950_000).unwrap().1 < 0.2);
        verdict.hype = Some(Hype {
            color: Some("#E5262E".into()),
            ..Default::default()
        });
        assert_eq!(at(&verdict, 1_100_000).unwrap().0, TINT_RED);

        let fail = [effect(EffectKind::FailFace, 0, 2_000_000)];
        assert_eq!(fail_face_at(&fail, "rec", 0), Some(1.0));
        assert!((fail_face_at(&fail, "rec", 1_999_999).unwrap() - 1.15).abs() < 1e-3);
        assert_eq!(fail_face_at(&fail, "rec", 2_000_000), None);

        let opening = [effect(EffectKind::ClearIn, 0, 2_000_000)];
        assert_eq!(clear_in_at(&opening, "rec", 900_000), 1.0);
        assert!(clear_in_at(&opening, "rec", 1_990_000) < 0.01);
    }

    #[test]
    fn a_blur_shows_whole_for_its_stretch_and_a_spotlight_eases() {
        let blur = effect(EffectKind::Blur, 1_000_000, 2_000_000);
        assert_eq!(blur.weight_at(999_999), 0.0);
        assert_eq!(blur.weight_at(1_000_000), 1.0);
        assert_eq!(blur.weight_at(1_999_999), 1.0);
        assert_eq!(blur.weight_at(2_000_000), 0.0);
        let spot = effect(EffectKind::Spotlight, 1_000_000, 2_000_000);
        assert!(spot.weight_at(1_000_000) < 0.01);
        assert_eq!(spot.weight_at(1_500_000), 1.0);
        assert!(spot.weight_at(1_100_000) > 0.0 && spot.weight_at(1_100_000) < 1.0);
    }

    #[test]
    fn a_tint_builds_to_its_end_and_a_camera_punch_settles_back() {
        let mut tint = effect(EffectKind::Tint, 1_000_000, 3_000_000);
        tint.asset = Some("screen".into());
        tint.kind = EffectKind::Tint;
        let all = vec![tint.clone()];
        assert!(tint_at(&all, "screen", 999_999).is_none());
        let (rgb, early) = tint_at(&all, "screen", 1_200_000).unwrap();
        let (_, late) = tint_at(&all, "screen", 2_900_000).unwrap();
        assert_eq!(rgb, TINT_RED.map(|v| v as f32 / 255.0));
        assert!(early < 0.05 && late > 0.43, "{early} {late}");
        tint.hype = Some(Hype {
            color: Some("#14B8A6".into()),
            ..Hype::default()
        });
        let (teal, _) = tint_at(&[tint], "screen", 2_000_000).unwrap();
        assert!(teal[1] > teal[0]);

        let mut punch = effect(EffectKind::CamPunch, 1_000_000, 1_600_000);
        punch.asset = Some("screen".into());
        let all = vec![punch];
        assert_eq!(cam_punch_at(&all, "screen", 900_000), 1.0);
        // Two frames up, held, then back down by the end.
        assert!(cam_punch_at(&all, "screen", 1_000_000) > 1.05);
        assert!((cam_punch_at(&all, "screen", 1_080_000) - 1.25).abs() < 0.01);
        assert!(cam_punch_at(&all, "screen", 1_590_000) < 1.03);

        // A background flash blinks for half a second, then holds.
        let mut flash = effect(EffectKind::BackdropFlash, 1_000_000, 2_000_000);
        flash.asset = Some("screen".into());
        let all = vec![flash];
        let on = |t| backdrop_flash_at(&all, "screen", t).is_some();
        assert!(!on(999_999) && on(1_000_000) && !on(1_070_000) && on(1_140_000));
        assert!((1_500_000..2_000_000).step_by(30_000).all(on));
        assert!(!on(2_000_000));
        assert_eq!(
            backdrop_flash_at(&all, "screen", 1_600_000).unwrap().0,
            BACKDROP_GREEN
        );
    }

    #[test]
    fn areas_stay_inside_the_picture() {
        let a = Area {
            x: 0.9,
            y: -0.2,
            w: 0.5,
            h: 0.4,
        }
        .clamped()
        .unwrap();
        assert!((a.x - 0.9).abs() < 1e-6 && (a.w - 0.1).abs() < 1e-6);
        assert!(a.y == 0.0 && (a.h - 0.2).abs() < 1e-6);
        assert!(Area {
            x: 0.5,
            y: 0.5,
            w: 0.001,
            h: 0.3
        }
        .clamped()
        .is_none());
        assert!(Area {
            x: f32::NAN,
            y: 0.0,
            w: 0.5,
            h: 0.5
        }
        .clamped()
        .is_none());
    }

    #[test]
    fn a_freeze_keeps_its_arrow_only_with_a_box() {
        let rec = crate::sequence::tests::recording("rec", 10_000_000, &[]);
        let document = EditDocument::from_recording(rec).unwrap();
        let arrow = Some(Hype {
            arrow: true,
            face: true,
            ..Hype::default()
        });
        let mut freeze = effect(EffectKind::Freeze, 1_000_000, 3_000_000);
        freeze.hype = arrow.clone();
        let kept = checked(&document, freeze.clone()).unwrap();
        assert!(kept.arrow());
        assert_eq!(kept.arrow_rgb(), ARROW_YELLOW);
        // In any colour, with the rest left as bright (FX-7).
        let mut red = kept.clone();
        red.amount = Some(0.0);
        red.hype = Some(Hype {
            arrow: true,
            color: Some("#FF0000".into()),
            ..Hype::default()
        });
        let red = checked(&document, red).unwrap();
        assert_eq!((red.arrow_rgb(), red.amount()), ([255, 0, 0], 0.0));
        let mut bad = red.clone();
        bad.hype.as_mut().unwrap().color = Some("reddish".into());
        assert!(checked(&document, bad).is_err());
        assert_eq!(
            kept.hype,
            Some(Hype {
                arrow: true,
                ..Hype::default()
            })
        );
        freeze.area = whole();
        assert!(checked(&document, freeze).unwrap().hype.is_none());
        let mut flash = effect(EffectKind::Flash, 1_000_000, 2_000_000);
        flash.hype = arrow;
        assert!(!checked(&document, flash).unwrap().arrow());
    }

    #[test]
    fn a_freeze_holds_its_first_moment_and_sound_effects_draw_nothing() {
        let mut freeze = effect(EffectKind::Freeze, 1_000_000, 3_000_000);
        let effects = vec![freeze.clone(), effect(EffectKind::Bleep, 0, 5_000_000)];
        assert!(on_screen_at(&effects, "rec", 2_000_000).is_empty());
        assert_eq!(freeze_at(&effects, "rec", 999_999), None);
        let (held, spot) = freeze_at(&effects, "rec", 2_000_000).unwrap();
        assert_eq!(held, 1_000_000);
        assert_eq!(spot.unwrap().1, 1.0);
        freeze.area = whole();
        let (_, spot) = freeze_at(std::slice::from_ref(&freeze), "rec", 2_000_000).unwrap();
        assert!(spot.is_none());
        assert!(EffectKind::Echo.sound() && !EffectKind::Freeze.sound());
    }

    #[test]
    fn magnifiers_are_drawn_last() {
        let mut lens = effect(EffectKind::Magnify, 0, 1_000_000);
        lens.id = "fx2".into();
        let effects = vec![lens, effect(EffectKind::Blur, 0, 1_000_000)];
        let shown = on_screen_at(&effects, "rec", 500_000);
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[1].0.kind, EffectKind::Magnify);
        assert!(on_screen_at(&effects, "other", 500_000).is_empty());
    }

    #[test]
    fn a_dim_eases_with_its_graphic() {
        let mut dim = effect(EffectKind::Dim, 0, 0);
        dim.asset = None;
        dim.graphic = Some("g1".into());
        let effects = vec![dim];
        assert_eq!(dim_behind(&effects, "g2", 0, 5_000_000), None);
        assert!(dim_behind(&effects, "g1", 0, 5_000_000).unwrap() < 0.01);
        assert!((dim_behind(&effects, "g1", 2_500_000, 5_000_000).unwrap() - 0.5).abs() < 1e-6);
        assert!(dim_behind(&effects, "g1", 4_999_999, 5_000_000).unwrap() < 0.01);
        assert_eq!(
            behind(&effects, EffectKind::BlurBehind, "g1", 2_500_000, 5_000_000),
            None
        );
    }

    #[test]
    fn a_blur_behind_follows_its_graphic_not_the_screen() {
        let mut frost = effect(EffectKind::BlurBehind, 0, 0);
        frost.asset = None;
        frost.graphic = Some("g1".into());
        assert!(!frost.kind.on_screen());
        let effects = vec![frost];
        assert!(on_screen_at(&effects, "rec", 0).is_empty());
        let (amount, weight) =
            behind(&effects, EffectKind::BlurBehind, "g1", 2_500_000, 5_000_000).unwrap();
        assert_eq!((amount, weight), (0.5, 1.0));
    }

    fn hype(kind: EffectKind, hype: Hype) -> ScreenEffect {
        let mut e = effect(kind, 1_000_000, 1_500_000);
        e.hype = Some(hype);
        e
    }

    /// Whether a frame moved by `view` still covers a `w` x `h` canvas.
    fn covers(view: FrameView, w: f32, h: f32) -> bool {
        let fits =
            |shift: f32, side: f32| shift <= 1e-3 && shift + view.scale * side >= side - 1e-3;
        fits(view.shift[0], w) && fits(view.shift[1], h)
    }

    #[test]
    fn a_snap_zoom_is_reached_in_its_frames_and_snaps_or_eases_back() {
        let at = |e: &ScreenEffect, after: u64| e.weight_at(1_000_000 + after);
        let instant = hype(
            EffectKind::SnapZoom,
            Hype {
                frames: Some(0),
                ..Hype::default()
            },
        );
        assert_eq!(at(&instant, 0), 1.0);
        let three = hype(
            EffectKind::SnapZoom,
            Hype {
                frames: Some(3),
                ..Hype::default()
            },
        );
        assert_eq!(at(&three, 0), 0.25);
        assert_eq!(at(&three, SNAP_FRAME_US * 2), 0.75);
        assert_eq!(at(&three, SNAP_FRAME_US * 3), 1.0);
        // Snapped back: whole to its last moment, gone after.
        assert_eq!(at(&three, 499_999), 1.0);
        assert_eq!(at(&three, 500_000), 0.0);
        let eased = hype(
            EffectKind::SnapZoom,
            Hype {
                frames: Some(0),
                ease_out: true,
                ..Hype::default()
            },
        );
        assert_eq!(at(&eased, 200_000), 1.0);
        assert!(at(&eased, 400_000) < 0.5 && at(&eased, 400_000) > 0.0);
        // Default 1.3x, kept to 1.1-1.6x.
        assert_eq!(eased.amount(), 1.3);
        let mut big = eased.clone();
        big.amount = Some(3.0);
        assert_eq!(big.amount(), 1.6);
    }

    #[test]
    fn a_zoom_keeps_the_frame_covered_and_brings_its_point_toward_the_middle() {
        let (w, h) = (1920.0, 1080.0);
        for at in [[0.0, 0.0], [1920.0, 1080.0], [300.0, 900.0], [960.0, 540.0]] {
            for scale in [1.1, 1.3, 1.6] {
                let view = zoom_on(at, scale, w, h);
                assert!(covers(view, w, h), "{at:?} {scale}");
            }
        }
        let middle = zoom_on([960.0, 540.0], 1.5, w, h);
        assert!((960.0 * middle.scale + middle.shift[0] - 960.0).abs() < 1e-3);
        // A point near the left edge moves right, but not so far that the edge shows.
        let left = zoom_on([200.0, 540.0], 1.5, w, h);
        let lands = 200.0 * left.scale + left.shift[0];
        assert!(lands > 200.0 && left.shift[0].abs() < 1e-3);
    }

    #[test]
    fn a_shake_is_seeded_by_its_id_dies_away_and_shows_no_edge() {
        let shake = hype(EffectKind::Shake, Hype::default());
        let path = |e: &ScreenEffect| {
            (0..15)
                .map(|i| {
                    let t = 1_000_000 + i * 33_333;
                    frame_view_at(std::slice::from_ref(e), "rec", t, 1920.0, 1080.0, |_| None)
                })
                .collect::<Vec<_>>()
        };
        let first = path(&shake);
        assert_eq!(first, path(&shake.clone()));
        let mut other = shake.clone();
        other.id = "fx9".into();
        assert_ne!(first, path(&other));
        assert!(first.iter().all(|v| covers(*v, 1920.0, 1080.0)));
        assert!(first.iter().any(|v| !v.is_still()));
        let reach = |e: &ScreenEffect, from: u64, to: u64| {
            (from..to)
                .step_by(5_000)
                .map(|t| {
                    let w = e.weight_at(1_000_000 + t);
                    let [x, y] = shake_offset(e, t, w, 1080.0);
                    x.abs().max(y.abs())
                })
                .fold(0.0f32, f32::max)
        };
        assert!(reach(&shake, 400_000, 500_000) < reach(&shake, 0, 100_000) * 0.6);
        // At most 4% of the height at amount 1.
        let mut strong = shake.clone();
        strong.amount = Some(1.0);
        assert!(reach(&strong, 0, 500_000) <= 1080.0 * SHAKE_REACH + 1e-3);
        // Not showing outside its stretch.
        let before = frame_view_at(&[shake], "rec", 999_999, 1920.0, 1080.0, |_| None);
        assert!(before.is_still());
    }

    #[test]
    fn a_flash_starts_bright_in_its_colour_and_fades() {
        let flash = hype(
            EffectKind::Flash,
            Hype {
                color: Some("#FF0000".into()),
                ..Hype::default()
            },
        );
        let effects = vec![flash];
        let (rgb, start) = flash_at(&effects, "rec", 1_000_000).unwrap();
        assert_eq!(rgb, [1.0, 0.0, 0.0]);
        assert!((start - 0.9).abs() < 1e-3);
        let (_, later) = flash_at(&effects, "rec", 1_400_000).unwrap();
        assert!(later < 0.1);
        assert_eq!(flash_at(&effects, "rec", 1_500_000), None);
        assert_eq!(flash_at(&effects, "other", 1_000_000), None);
        // Drawn by the frame, not as a box on the screen.
        assert!(on_screen_at(&effects, "rec", 1_000_000).is_empty());
    }
}
