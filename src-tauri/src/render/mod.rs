//! Offscreen WGPU compositor. One device, CPU upload + readback (bounded-copy fallback).
use crate::layouts::arrange::{CameraSlot, Corners, ScreenSlot};
use crate::layouts::Layout;
use crate::media::{validate_dim, ColorInfo, PixelFormat, VideoFrame, MAX_FRAME_DIM};
use crate::project::layout::{validate_wallpaper_relative, MAX_WALLPAPER_BYTES};
use crate::project::reader::{open_regular, safe_path};
use crate::project::EditLayout;
use bytemuck::{Pod, Zeroable};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use wgpu::util::DeviceExt;

pub mod auto_grade;
pub mod grade;
pub mod present;
#[cfg(target_os = "macos")]
pub mod underlay_macos;
use present::{Placement, WindowPresenter, WindowTarget};

pub const COPIES_COMPOSITE: u32 = 2;
/// Background, screen, webcam border, webcam, pointer and captions, plus an overlay for every
/// other video track a sequence may have (16 in all), and screen effects (FX-2), with room to
/// spare. A valid sequence never runs out of layers.
pub const MAX_LAYERS: usize = 48;
const SHADER: &str = include_str!("composite.wgsl");
const TO_YUV: &str = include_str!("to_yuv.wgsl");
const WEBCAM_SHADOW_BLUR_PX: f32 = 16.0;
const WEBCAM_SHADOW_OPACITY: f32 = 0.55;
const SHADOW_OFFSET_FACTOR: f32 = 0.35;
/// A blurred camera background's blocks, as a share of the picture's width.
const CAMERA_BLUR_BLOCK: f32 = 1.0 / 14.0;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    /// Clip space, with `w` for a tilted layer's perspective (1 when flat).
    pos: [f32; 4],
    uv: [f32; 2],
    local: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LayerParams {
    size_px: [f32; 2],
    radius_px: f32,
    clip_mode: u32,
    shadow_blur_px: f32,
    shadow_opacity: f32,
    shadow_offset: [f32; 2],
    pass_kind: u32,
    /// 0: BGRA; 1: NV12 (limited-range BT.709), converted to RGB in the shader.
    format: u32,
    opacity: f32,
    /// 1 when the picture goes through the bound colour table (FX-5).
    graded: u32,
    /// A dim's hole (layer pixels: x, y, w, h).
    hole: [f32; 4],
    /// Blur: block size (uv, x and y); dim: feather (px), unused, amount, hole radius (px).
    effect: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LayerRole {
    Background,
    #[default]
    Screen,
    WebcamBorder,
    Webcam,
    /// A clip on a video track above the main sequence; straight alpha, so a logo with a
    /// transparent background shows what is below.
    Overlay,
    /// Straight-alpha text over everything else.
    Caption,
    /// A screen effect (FX-2) over the screen: a blur, a block, a dim or a magnifier.
    Effect,
}

/// What a layer draws instead of its plain picture (FX-2).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum LayerEffect {
    #[default]
    None,
    /// The picture reduced to the mean colour of blocks `block` (uv) across, blended smoothly
    /// between them: what it shows can't be read. The grid sits on the picture, so it holds
    /// still through a zoom.
    ///
    /// `soft` fades it in from the layer's left, top, right and bottom edges, each over that
    /// share of its width or height (0 none), and `dim` darkens it (0 to 1). `fine` blends over
    /// three blocks each way instead of two, so the grid itself doesn't show.
    Blur {
        block: [f32; 2],
        soft: [f32; 4],
        dim: f32,
        fine: bool,
    },
    /// Black at `amount` everywhere in the layer but a rounded `hole` (layer pixels: x, y, w,
    /// h; none when empty), its edge `feather` pixels soft. Its picture is not drawn.
    Dim {
        hole: [f32; 4],
        radius: f32,
        feather: f32,
        amount: f32,
    },
    /// The camera's person over another background, from the layer's `matte` (FX-1): `mode`
    /// 1 blurs the rest (blocks `block` across, as [`LayerEffect::Blur`]), 2 leaves it out
    /// (what is behind shows), 3 fills it with `color` (RGB, 0 to 1). `strength` (0 to 1) is
    /// how far the rest has gone, for a move into or out of a presenter.
    Backdrop {
        mode: u32,
        block: [f32; 2],
        color: [f32; 3],
        strength: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ClipMode {
    #[default]
    None = 0,
    RoundedRect = 1,
    Circle = 2,
    Squircle = 3,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub frame: VideoFrame,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub uv_x: f32,
    pub uv_y: f32,
    pub uv_w: f32,
    pub uv_h: f32,
    pub role: LayerRole,
    pub clip: ClipMode,
    pub radius_px: f32,
    pub shadow_blur_px: f32,
    pub shadow_opacity: f32,
    pub shadow_offset: [f32; 2],
    /// Set when the pixels are the same on every frame (the background); the compositor then
    /// keeps the uploaded texture instead of uploading it again.
    pub cache_key: Option<u64>,
    /// How opaque the layer and its shadow are drawn, 0 to 1.
    pub opacity: f32,
    pub effect: LayerEffect,
    /// Draws the texture of the earlier layer at this index (the same frame) rather than
    /// uploading it again: a screen effect over the screen.
    pub shares: Option<usize>,
    /// The person in this camera picture: [`crate::face::matte::SIZE`]² bytes over the whole
    /// picture, 255 the person (with [`LayerEffect::Backdrop`]).
    pub matte: Option<std::sync::Arc<Vec<u8>>>,
    /// Turned in 3D and drawn in perspective (FX-6); `None` is flat.
    pub tilt: Option<Tilt>,
    /// A colour grade the picture goes through (FX-5): what it samples of its own picture,
    /// not a backdrop's colour or its shadow.
    pub grade: Option<std::sync::Arc<grade::Lut>>,
    /// The whole frame's move from a snap zoom or shake (HYP-2), after any tilt; `None` is
    /// still.
    pub view: Option<crate::effects::FrameView>,
}

/// A turn in 3D about a point of the canvas, seen in perspective (FX-6). Every layer of a
/// tilted screen (its picture, shadow, cursor and effects) carries the same one, so they stay
/// together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tilt {
    /// Radians about the vertical axis; positive takes the right edge away.
    pub turn: f32,
    /// Radians about the horizontal axis; positive takes the top edge away.
    pub lean: f32,
    /// The point turned about, canvas pixels.
    pub pivot: [f32; 2],
    /// The viewer's distance from the canvas, pixels.
    pub focal: f32,
}

impl Tilt {
    /// The tilt for a screen at `rect` (x, y, w, h) on a `canvas_w` x `canvas_h` canvas,
    /// `turn` and `lean` in degrees; `None` when both are 0.
    pub fn about(
        rect: [f32; 4],
        canvas_w: u32,
        canvas_h: u32,
        turn: f32,
        lean: f32,
    ) -> Option<Self> {
        if turn.abs() < 0.01 && lean.abs() < 0.01 {
            return None;
        }
        Some(Self {
            turn: turn.to_radians(),
            lean: lean.to_radians(),
            pivot: [rect[0] + rect[2] / 2.0, rect[1] + rect[3] / 2.0],
            focal: canvas_w.max(canvas_h) as f32 * 1.6,
        })
    }

    /// The homography taking canvas point `(x, y, 1)` of the flat plane to homogeneous
    /// projected canvas coordinates, row-major.
    fn matrix(&self) -> [[f64; 3]; 3] {
        // Canvas y runs down and depth away from the viewer, so the turns are taken negated
        // for the right and top edges to go away.
        let (sa, ca) = (-self.turn as f64).sin_cos();
        let (sp, cp) = (-self.lean as f64).sin_cos();
        let f = self.focal as f64;
        let (px, py) = (self.pivot[0] as f64, self.pivot[1] as f64);
        // A point (dx, dy, 0) from the pivot turns to r = (dx ca + dy sp sa, dy cp,
        // -dx sa + dy sp ca); it projects to pivot + f r.xy / (f + r.z).
        let rx = [ca, sp * sa];
        let ry = [0.0, cp];
        let rz = [-sa, sp * ca];
        // Homogeneous rows over (dx, dy, 1).
        let w = [rz[0], rz[1], f];
        let xh = [px * rz[0] + f * rx[0], px * rz[1] + f * rx[1], px * f];
        let yh = [py * rz[0] + f * ry[0], py * rz[1] + f * ry[1], py * f];
        // Over (x, y, 1): dx = x - px, dy = y - py.
        let shift = |row: [f64; 3]| [row[0], row[1], row[2] - row[0] * px - row[1] * py];
        [shift(xh), shift(yh), shift(w)]
    }

    /// Where canvas point `(x, y)` of the flat plane lands, and its perspective `w`
    /// (1 at the pivot's depth).
    pub fn project(&self, x: f32, y: f32) -> (f32, f32, f32) {
        let m = self.matrix();
        let (x, y) = (x as f64, y as f64);
        let at = |r: [f64; 3]| r[0] * x + r[1] * y + r[2];
        let w = at(m[2]);
        let f = self.focal as f64;
        ((at(m[0]) / w) as f32, (at(m[1]) / w) as f32, (w / f) as f32)
    }

    /// The flat-plane point that lands on canvas point `(x, y)`, the inverse of
    /// [`Tilt::project`]; `None` behind the viewer.
    fn unproject(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let inverse = invert3(self.matrix())?;
        let (x, y) = (x as f64, y as f64);
        let at = |r: [f64; 3]| r[0] * x + r[1] * y + r[2];
        let w = at(inverse[2]);
        (w.abs() > 1e-12).then(|| ((at(inverse[0]) / w) as f32, (at(inverse[1]) / w) as f32))
    }
}

fn invert3(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c =
        |r0: usize, c0: usize, r1: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
    let det = m[0][0] * c(1, 1, 2, 2) - m[0][1] * c(1, 0, 2, 2) + m[0][2] * c(1, 0, 2, 1);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = [
        [c(1, 1, 2, 2), -c(0, 1, 2, 2), c(0, 1, 1, 2)],
        [-c(1, 0, 2, 2), c(0, 0, 2, 2), -c(0, 0, 1, 2)],
        [c(1, 0, 2, 1), -c(0, 0, 2, 1), c(0, 0, 1, 1)],
    ];
    Some(inv.map(|row| row.map(|v| v / det)))
}

/// A thick arrow whose tip is at `tip`, pointing along unit vector `d`, `length` long:
/// shaft then head, as a polygon in canvas pixels.
fn arrow_polygon(tip: (f32, f32), d: (f32, f32), length: f32, unit: f32) -> [(f32, f32); 7] {
    let n = (-d.1, d.0);
    let (shaft, head_w) = (14.0 * unit, 38.0 * unit);
    let head_l = (60.0 * unit).min(0.6 * length);
    let at = |along: f32, across: f32| {
        (
            tip.0 - d.0 * along + n.0 * across,
            tip.1 - d.1 * along + n.1 * across,
        )
    };
    [
        at(length, shaft),
        at(head_l, shaft),
        at(head_l, head_w),
        at(0.0, 0.0),
        at(head_l, -head_w),
        at(head_l, -shaft),
        at(length, -shaft),
    ]
}

/// How far `p` is outside `polygon` (negative inside), in pixels.
fn signed_distance(polygon: &[(f32, f32)], p: (f32, f32)) -> f32 {
    let mut nearest = f32::MAX;
    let mut inside = false;
    for (i, &a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        let (ex, ey) = (b.0 - a.0, b.1 - a.1);
        let t =
            (((p.0 - a.0) * ex + (p.1 - a.1) * ey) / (ex * ex + ey * ey).max(1e-6)).clamp(0.0, 1.0);
        let (dx, dy) = (p.0 - a.0 - ex * t, p.1 - a.1 - ey * t);
        nearest = nearest.min(dx * dx + dy * dy);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < a.0 + (p.1 - a.1) / (b.1 - a.1) * ex {
            inside = !inside;
        }
    }
    let distance = nearest.sqrt();
    if inside {
        -distance
    } else {
        distance
    }
}

impl Layer {
    pub fn placed(frame: VideoFrame, x: u32, y: u32, width: u32, height: u32) -> Self {
        Self {
            frame,
            x,
            y,
            width,
            height,
            uv_x: 0.0,
            uv_y: 0.0,
            uv_w: 1.0,
            uv_h: 1.0,
            role: LayerRole::Screen,
            clip: ClipMode::None,
            radius_px: 0.0,
            shadow_blur_px: 0.0,
            shadow_opacity: 0.0,
            shadow_offset: [0.0, 0.0],
            cache_key: None,
            opacity: 1.0,
            effect: LayerEffect::None,
            shares: None,
            matte: None,
            tilt: None,
            grade: None,
            view: None,
        }
    }

    pub fn with_role(mut self, role: LayerRole) -> Self {
        self.role = role;
        self
    }

    pub fn with_clip(mut self, clip: ClipMode, radius_px: f32) -> Self {
        self.clip = clip;
        self.radius_px = radius_px.max(0.0);
        self
    }

    pub fn with_shadow(mut self, blur_px: f32, opacity: f32) -> Self {
        self.shadow_blur_px = blur_px.max(0.0);
        self.shadow_opacity = opacity.clamp(0.0, 1.0);
        self.shadow_offset = [0.0, self.shadow_blur_px * SHADOW_OFFSET_FACTOR];
        self
    }

    pub fn mirrored(mut self) -> Self {
        self.uv_x += self.uv_w;
        self.uv_w = -self.uv_w;
        self
    }

    pub fn cover_uv(mut self, dest_w: u32, dest_h: u32) -> Self {
        let (uv_x, uv_y, uv_w, uv_h) =
            cover_uv(self.frame.width, self.frame.height, dest_w, dest_h);
        self.uv_x = uv_x;
        self.uv_y = uv_y;
        self.uv_w = uv_w;
        self.uv_h = uv_h;
        self
    }

    /// Like [`Layer::cover_uv`], but the crop is cut around `focus` (a face) rather than the
    /// middle, then nudged by `offset`: see [`focus_uv`].
    pub fn focus_uv(
        mut self,
        focus: Option<crate::face::FocusPoint>,
        dest_w: u32,
        dest_h: u32,
        offset: (f32, f32),
    ) -> Self {
        let (uv_x, uv_y, uv_w, uv_h) = focus_uv(
            focus,
            self.frame.width,
            self.frame.height,
            dest_w,
            dest_h,
            offset,
        );
        self.uv_x = uv_x;
        self.uv_y = uv_y;
        self.uv_w = uv_w;
        self.uv_h = uv_h;
        self
    }

    fn has_shadow(&self) -> bool {
        self.shadow_blur_px > 0.0 && self.shadow_opacity > 0.0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub width: u32,
    pub height: u32,
    pub background: [f32; 4],
    pub layers: Vec<Layer>,
}

/// The camera in `slot`: its border ring (if any), then the picture, showing `uv` of it
/// (before mirroring). `tear` picks the torn border's picture ([`tear_at`]).
#[allow(clippy::too_many_arguments)]
fn camera_layers(
    width: u32,
    height: u32,
    camera: VideoFrame,
    slot: &CameraSlot,
    uv: (f32, f32, f32, f32),
    style: &EditLayout,
    unit: f32,
    tear: u32,
) -> Result<Vec<Layer>, String> {
    let mut layers = Vec::new();
    let (x, y, w, h) = slot.rect.pixels(width, height);
    let (clip, radius) = match slot.corners {
        Corners::Round(r) if r > 0.0 => (ClipMode::RoundedRect, r.min(w.min(h) as f32 / 2.0)),
        Corners::Round(_) => (ClipMode::None, 0.0),
        Corners::Circle => (ClipMode::Circle, 0.0),
        Corners::Squircle => (ClipMode::Squircle, 0.0),
    };
    let shadow = (style.webcam_shadow && slot.shadow > 0.0).then_some({
        (
            WEBCAM_SHADOW_BLUR_PX * unit,
            WEBCAM_SHADOW_OPACITY * slot.shadow,
        )
    });
    let torn = style.webcam_border_edge == crate::style::BorderEdge::Torn;
    let inset = if slot.border > 0.0 {
        let full = border_reach(style, unit, w, h);
        (full as f32 * slot.border.min(1.0)).round() as u32
    } else {
        0
    };
    let opacity = slot.opacity.clamp(0.0, 1.0);
    if inset > 0 {
        let bx = x.saturating_sub(inset);
        let by = y.saturating_sub(inset);
        let bwidth = (w + inset * 2).min(width.saturating_sub(bx)).max(1);
        let bheight = (h + inset * 2).min(height.saturating_sub(by)).max(1);
        let [r, g, b] = crate::project::layout::parse_hex_rgb(&style.webcam_border_color)?;
        // The ring stays concentric with the rounded camera inside it.
        let border_radius = if radius > 0.0 {
            radius + inset as f32
        } else {
            0.0
        };
        let mut border_layer = if torn {
            // Paper: its picture carries the torn edge, so no clip and no square shadow.
            let shape = (clip, border_radius);
            let mut layer = Layer::placed(
                torn_paper([r, g, b], (bwidth, bheight), shape, inset, tear)?,
                bx,
                by,
                bwidth,
                bheight,
            )
            .with_role(LayerRole::WebcamBorder);
            layer.cache_key = Some(
                u64::from_le_bytes([r, g, b, 0x74, 0x6f, 0x72, tear as u8, clip as u8])
                    ^ ((bwidth as u64) << 32 | bheight as u64).rotate_left(24)
                    ^ (border_radius.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15),
            );
            layer
        } else {
            let border = VideoFrame::solid(8, 8, b, g, r, 0)?;
            let mut layer = Layer::placed(border, bx, by, bwidth, bheight)
                .with_role(LayerRole::WebcamBorder)
                .with_clip(clip, border_radius);
            if let Some((blur, opacity)) = shadow {
                layer = layer.with_shadow(blur, opacity);
            }
            layer
        };
        // The ring sits under the whole camera: faded faster, it hardly shows through.
        border_layer.opacity = opacity * opacity;
        layers.push(border_layer);
    }
    let mut picture = Layer::placed(camera, x, y, w, h)
        .with_role(LayerRole::Webcam)
        .with_clip(clip, radius);
    (picture.uv_x, picture.uv_y, picture.uv_w, picture.uv_h) = uv;
    if inset == 0 {
        if let Some((blur, opacity)) = shadow {
            picture = picture.with_shadow(blur, opacity);
        }
    }
    if style.webcam_mirror {
        picture = picture.mirrored();
    }
    picture.opacity = opacity;
    layers.push(picture);
    Ok(layers)
}

/// How far the camera's border reaches out from a `w` by `h` camera, in pixels: its width, or
/// for torn paper a share of the camera's short side (paper needs room to tear). 0 without one.
pub(crate) fn border_reach(style: &EditLayout, unit: f32, w: u32, h: u32) -> u32 {
    if style.webcam_border_width == 0 {
        return 0;
    }
    let width = ((style.webcam_border_width as f32 * unit).round() as u32).max(1);
    if style.webcam_border_edge == crate::style::BorderEdge::Torn {
        let paper = w.min(h) as f32 * TORN_SHARE * style.webcam_border_width as f32
            / crate::project::layout::MAX_BORDER_WIDTH.max(1) as f32;
        width.max(paper.round() as u32)
    } else {
        width
    }
}

/// Torn paper's reach out from the camera at the widest border, as a share of its short side.
const TORN_SHARE: f32 = 0.12;
/// Torn paper moves like stop motion: this many tears, each held `TEAR_HOLD_US` at its usual
/// speed, in turn.
const TEARS: u64 = 4;
const TEAR_HOLD_US: u64 = 160_000;
/// The fastest torn paper moves (UI-25): faster is a flicker.
pub const MAX_TEAR_SPEED: f32 = 4.0;

/// Which tear shows at `edited_us` at `speed` times the usual speed (0 holds the first): from
/// the timeline's clock, so the preview and the export agree.
pub fn tear_at(edited_us: u64, speed: f32) -> u32 {
    if !speed.is_finite() || speed <= 0.0 {
        return 0;
    }
    let hold = (TEAR_HOLD_US as f64 / speed.min(MAX_TEAR_SPEED) as f64).round() as u64;
    (edited_us / hold.max(1) % TEARS) as u32
}

/// A sheet of paper in `rgb`, `w` by `h`, reaching `inset` pixels out from the camera on it:
/// ragged at its outer edge, with a faint grain (drawn at most 320 wide). Its outline follows
/// the camera's: `shape` is the paper's clip and corner radius. The same picture for the same
/// size, shape and `tear` every time; another tear shifts part of the edge, not all of it.
fn torn_paper(
    rgb: [u8; 3],
    (w, h): (u32, u32),
    (clip, radius): (ClipMode, f32),
    inset: u32,
    tear: u32,
) -> Result<VideoFrame, String> {
    let [r, g, b] = rgb;
    let scale = (320.0 / w.max(h).max(1) as f32).min(1.0);
    let (tw, th) = (
        ((w as f32 * scale).round() as u32).max(8),
        ((h as f32 * scale).round() as u32).max(8),
    );
    let mut frame = VideoFrame::solid(tw, th, b, g, r, 0)?;
    let mut data = frame.data.to_vec();
    // Seeded noise: a hash of an integer, 0 to 1.
    let hash = |n: u32| {
        let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
        x ^= x >> 15;
        x = x.wrapping_mul(0x2C1B_3C6D);
        x ^= x >> 12;
        (x & 0xFFFF) as f32 / 65535.0
    };
    // Rough along an edge: two octaves of smoothed noise at position `t` of side `side`.
    let rough = |side: u32, t: f32| {
        let octave = |step: f32, salt: u32| {
            let at = t / step;
            let i = at.floor() as u32;
            let f = at - at.floor();
            let f = f * f * (3.0 - 2.0 * f);
            let a = hash(i.wrapping_add(side * 7919 + salt));
            let c = hash(i.wrapping_add(1).wrapping_add(side * 7919 + salt));
            a + (c - a) * f
        };
        let moved = tear.wrapping_mul(15_485_863);
        0.4 * octave(9.0, 0)
            + 0.25 * octave(9.0, moved.wrapping_add(1))
            + 0.35 * octave(2.5, moved.wrapping_add(104_729))
    };
    // The same roughness round a curve, read from a field at the edge's own place, so it has no
    // seam where the outline closes.
    let rough_at = |x: f32, y: f32| {
        let octave = |step: f32, salt: u32| {
            let (gx, gy) = (x / step, y / step);
            let (ix, iy) = (gx.floor() as i32 as u32, gy.floor() as i32 as u32);
            let ease = |f: f32| f * f * (3.0 - 2.0 * f);
            let (fx, fy) = (ease(gx - gx.floor()), ease(gy - gy.floor()));
            let node = |dx: u32, dy: u32| {
                hash(
                    ix.wrapping_add(dx)
                        .wrapping_add(iy.wrapping_add(dy).wrapping_mul(7919))
                        .wrapping_add(salt),
                )
            };
            let top = node(0, 0) + (node(1, 0) - node(0, 0)) * fx;
            let low = node(0, 1) + (node(1, 1) - node(0, 1)) * fx;
            top + (low - top) * fy
        };
        let moved = tear.wrapping_mul(15_485_863);
        0.4 * octave(9.0, 0)
            + 0.25 * octave(9.0, moved.wrapping_add(1))
            + 0.35 * octave(2.5, moved.wrapping_add(104_729))
    };
    let (half_w, half_h) = (tw as f32 / 2.0, th as f32 / 2.0);
    let radius = (radius * scale).min(half_w).min(half_h);
    // How far inside the outline a point (from the middle) is, and the outline's place next to it.
    let outline = |px: f32, py: f32| match clip {
        ClipMode::Circle | ClipMode::Squircle => {
            let sdf = if clip == ClipMode::Circle {
                sdf_circle(px, py, half_w, half_h)
            } else {
                sdf_squircle(px, py, half_w, half_h)
            };
            let reach = half_w.min(half_h);
            let out = reach / (sdf + reach).max(1.0);
            (-sdf, px * out, py * out)
        }
        ClipMode::RoundedRect | ClipMode::None => {
            let sdf = sdf_rounded_rect(px, py, half_w, half_h, radius);
            let (qx, qy) = (px.abs() - (half_w - radius), py.abs() - (half_h - radius));
            let (nx, ny) = if qx > 0.0 && qy > 0.0 {
                let long = (qx * qx + qy * qy).sqrt();
                (qx / long, qy / long)
            } else if qx > qy {
                (1.0, 0.0)
            } else {
                (0.0, 1.0)
            };
            (
                -sdf,
                px - sdf * nx * px.signum(),
                py - sdf * ny * py.signum(),
            )
        }
    };
    let curved = clip != ClipMode::None;
    // The paper's margin in texture pixels: the tear eats into its outer part.
    let margin = (inset as f32 * scale).max(3.0);
    for y in 0..th {
        for x in 0..tw {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // How far in from the edge the tear reaches here.
            let torn = |(d, n): (f32, f32)| d - margin * (0.1 + 0.75 * n);
            let inside = if curved {
                let (d, ex, ey) = outline(fx - half_w, fy - half_h);
                torn((d, rough_at(ex, ey)))
            } else {
                [
                    (fy, rough(0, fx)),
                    (th as f32 - fy, rough(1, fx)),
                    (fx, rough(2, fy)),
                    (tw as f32 - fx, rough(3, fy)),
                ]
                .map(torn)
                .into_iter()
                .fold(f32::INFINITY, f32::min)
            };
            let alpha = (inside + 0.5).clamp(0.0, 1.0);
            let o = ((y * tw + x) * 4) as usize;
            // Fibres show white just inside the tear; a faint grain everywhere else.
            let fibre = (1.0 - inside / 1.6).clamp(0.0, 1.0) * 0.55;
            let grain = (hash(y * 4099 + x) - 0.5) * 10.0;
            for c in 0..3 {
                let v = data[o + c] as f32 + grain;
                data[o + c] = (v + (255.0 - v) * fibre).round().clamp(0.0, 255.0) as u8;
            }
            data[o + 3] = (alpha * 255.0).round() as u8;
        }
    }
    frame.data = data.into();
    Ok(frame)
}

/// A tint's wash over the whole frame, as a share of its strength (the edges take it all).
const TINT_WASH: f32 = 0.3;

/// The colour `r, g, b` clear in the middle and solid at the edges, as a small picture the
/// compositors stretch over the frame.
fn vignette(r: u8, g: u8, b: u8) -> Result<VideoFrame, String> {
    let (w, h) = (96u32, 54u32);
    let mut frame = VideoFrame::solid(w, h, b, g, r, 0)?;
    let mut data = frame.data.to_vec();
    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 + 0.5) / w as f32 * 2.0 - 1.0;
            let dy = (y as f32 + 0.5) / h as f32 * 2.0 - 1.0;
            // Square-ish, so the sides fill as well as the corners.
            let d = (dx.abs().powi(4) + dy.abs().powi(4)).powf(0.25);
            let t = ((d - 0.55) / 0.45).clamp(0.0, 1.0);
            data[((y * w + x) * 4 + 3) as usize] = (t * t * (3.0 - 2.0 * t) * 255.0).round() as u8;
        }
    }
    frame.data = data.into();
    Ok(frame)
}

/// The part of a camera picture a slot shows: cut to the slot's shape around the face (or the
/// middle), then `punch_in` times closer.
pub fn camera_uv(
    frame: (u32, u32),
    slot: &CameraSlot,
    focus: Option<crate::face::FocusPoint>,
    offset: (f32, f32),
) -> (f32, f32, f32, f32) {
    let (w, h) = (slot.rect.w.max(1.0) as u32, slot.rect.h.max(1.0) as u32);
    let (x, y, uw, uh) = focus_uv(focus, frame.0, frame.1, w, h, offset);
    let punch = slot.punch_in.max(1.0);
    if punch <= 1.0 {
        return (x, y, uw, uh);
    }
    let (pw, ph) = (uw / punch, uh / punch);
    // Closer around the face's eye line, else the middle.
    let (cx, cy) = match focus {
        Some(face) => (face.x, face.eye_y + ph * (0.5 - 1.0 / 3.0)),
        None => (x + uw / 2.0, y + uh / 2.0),
    };
    let px = (cx - pw / 2.0).clamp(x, x + uw - pw);
    let py = (cy - ph / 2.0).clamp(y, y + uh - ph);
    (px, py, pw, ph)
}

impl Scene {
    pub fn styled_preview(screen: VideoFrame, webcam: Option<VideoFrame>) -> Result<Self, String> {
        validate_dim(64, 64)?;
        let mut layers = vec![Layer::placed(screen, 12, 16, 40, 32)];
        if let Some(webcam) = webcam {
            layers.push(Layer::placed(webcam, 46, 4, 12, 12));
        }
        Ok(Self {
            width: 64,
            height: 64,
            background: [0.05, 0.12, 0.28, 1.0],
            layers,
        })
    }

    pub fn from_layout(
        width: u32,
        height: u32,
        style: &EditLayout,
        layout: &Layout,
        screen: Option<VideoFrame>,
        webcam: Option<VideoFrame>,
    ) -> Result<Self, String> {
        Self::from_layout_with_wallpaper(width, height, style, layout, screen, webcam, None)
    }

    pub fn from_layout_with_wallpaper(
        width: u32,
        height: u32,
        style: &EditLayout,
        layout: &Layout,
        screen: Option<VideoFrame>,
        webcam: Option<VideoFrame>,
        wallpaper: Option<VideoFrame>,
    ) -> Result<Self, String> {
        Self::from_layout_scaled(width, height, style, layout, screen, webcam, wallpaper, 1.0)
    }

    /// `layout` drawn in `style`, with style pixel values multiplied by `unit` (see
    /// [`layout_px_unit`]): the screen showing its crop, the camera its middle.
    #[allow(clippy::too_many_arguments)]
    pub fn from_layout_scaled(
        width: u32,
        height: u32,
        style: &EditLayout,
        layout: &Layout,
        screen: Option<VideoFrame>,
        webcam: Option<VideoFrame>,
        wallpaper: Option<VideoFrame>,
        unit: f32,
    ) -> Result<Self, String> {
        let unit = if unit.is_finite() && unit > 0.0 {
            unit
        } else {
            1.0
        };
        let parts = crate::layouts::arrange::arrange(
            layout,
            style,
            crate::layouts::arrange::Canvas {
                width,
                height,
                unit,
            },
            crate::layouts::arrange::Sources {
                screen: screen.as_ref().map(|f| (f.width, f.height)),
                camera: webcam.as_ref().map(|f| (f.width, f.height)),
            },
        );
        let mut scene = Self::backdrop(width, height, style, wallpaper, unit)?;
        if let (Some(frame), Some(slot)) = (screen, parts.screen) {
            let uv = if slot.fill {
                let (w, h) = (slot.rect.w.max(1.0) as u32, slot.rect.h.max(1.0) as u32);
                crate::shorts::screen_placement(
                    frame.width,
                    frame.height,
                    style.screen_crop_uv(),
                    (0, 0, w, h),
                    1.0,
                    (0.5, 0.5),
                    (0.0, 0.0),
                )
                .1
            } else {
                style.screen_crop_uv()
            };
            scene.push_screen(frame, &slot, uv, style, unit);
        }
        if let (Some(frame), Some(slot)) = (webcam, parts.camera) {
            let uv = camera_uv((frame.width, frame.height), &slot, None, (0.0, 0.0));
            scene.push_camera(frame, &slot, uv, style, unit, 0)?;
        }
        if scene.layers.len() > MAX_LAYERS {
            return Err("Compositor layer count exceeds the F2 bound".into());
        }
        Ok(scene)
    }

    /// The canvas with only its background: the wallpaper, the built-in background or the
    /// gradient, else the plain colour.
    pub fn backdrop(
        width: u32,
        height: u32,
        style: &EditLayout,
        wallpaper: Option<VideoFrame>,
        unit: f32,
    ) -> Result<Self, String> {
        validate_dim(width, height)?;
        style.validate()?;
        let padding = (style.padding_px as f32 * unit).round() as u32;
        if padding.saturating_mul(2) >= width || padding.saturating_mul(2) >= height {
            return Err("Export padding leaves no content rectangle".into());
        }
        let (background, background_end) = style.background_rgba()?;
        let mut layers = Vec::new();
        let generated = match (&wallpaper, style.background_type.as_str()) {
            (None, "preset") => Some(preset_frame(width, height, &style.background_preset)?),
            _ => None,
        };
        if let Some(paper) = wallpaper.or(generated) {
            layers.push(
                Layer::placed(paper, 0, 0, width, height)
                    .with_role(LayerRole::Background)
                    .cover_uv(width, height),
            );
        } else if let Some(end) = background_end {
            let gradient = gradient_frame(width, height, background, end)?;
            layers.push(
                Layer::placed(gradient, 0, 0, width, height).with_role(LayerRole::Background),
            );
        }
        Ok(Self {
            width,
            height,
            background,
            layers,
        })
    }

    /// The screen in `slot`, showing `uv` of the picture, with the style's corners and shadow
    /// as far as the slot has them.
    pub fn push_screen(
        &mut self,
        frame: VideoFrame,
        slot: &ScreenSlot,
        uv: (f32, f32, f32, f32),
        style: &EditLayout,
        unit: f32,
    ) {
        if self.layers.len() >= MAX_LAYERS || slot.opacity <= 0.0 {
            return;
        }
        let (x, y, w, h) = slot.rect.pixels(self.width, self.height);
        let radius = slot.radius.min(w.min(h) as f32 / 2.0);
        let clip = if radius > 0.0 {
            ClipMode::RoundedRect
        } else {
            ClipMode::None
        };
        let mut layer = Layer::placed(frame, x, y, w, h)
            .with_role(LayerRole::Screen)
            .with_clip(clip, radius);
        (layer.uv_x, layer.uv_y, layer.uv_w, layer.uv_h) = uv;
        if style.shadow_blur_px > 0 && style.shadow_opacity > 0.0 && slot.shadow > 0.0 {
            layer = layer.with_shadow(
                style.shadow_blur_px as f32 * unit,
                style.shadow_opacity * slot.shadow,
            );
        }
        layer.opacity = slot.opacity.min(1.0);
        // Over the background, under everything else.
        let at = self
            .layers
            .iter()
            .position(|l| l.role != LayerRole::Background)
            .unwrap_or(self.layers.len());
        // A `blur` background (GAM-4): the screen itself fills the canvas behind it, blurred
        // and darkened, instead of bars. Drawn as background, so it never tilts or zooms.
        let fill = if style.background_type == "blur" && self.layers.len() + 3 <= MAX_LAYERS {
            self.blurred_fill(&layer.frame)
        } else {
            Vec::new()
        };
        let mut at = at;
        for f in fill {
            self.layers.insert(at, f);
            at += 1;
        }
        self.layers.insert(at, layer);
    }

    /// The screen's picture over the whole canvas (cover), blurred in coarse blocks, then a
    /// third darker: the `blur` background, bottom first.
    fn blurred_fill(&self, frame: &VideoFrame) -> Vec<Layer> {
        let (w, h) = (self.width, self.height);
        let mut blurred = Layer::placed(frame.clone(), 0, 0, w, h)
            .with_role(LayerRole::Background)
            .cover_uv(w, h);
        // Blocks a 24th of the canvas across: only colour and light are left of the game.
        let block_px = w.max(h) as f32 / 24.0;
        blurred.effect = LayerEffect::Blur {
            block: [
                block_px * blurred.uv_w.abs() / w as f32,
                block_px * blurred.uv_h.abs() / h as f32,
            ],
            soft: [0.0; 4],
            dim: 0.0,
            fine: false,
        };
        let Ok(black) = VideoFrame::solid(8, 8, 0, 0, 0, 0) else {
            return vec![blurred];
        };
        let mut dim = Layer::placed(black, 0, 0, w, h).with_role(LayerRole::Background);
        dim.effect = LayerEffect::Dim {
            hole: [0.0; 4],
            radius: 0.0,
            feather: 0.0,
            amount: 0.35,
        };
        vec![blurred, dim]
    }

    /// Tilts the screen in 3D (FX-6) by `turn` and `lean` degrees about its middle, with
    /// everything on it: call right after the screen, its cursor and its effects are pushed,
    /// when they are the only layers over the background.
    pub fn tilt_screen(&mut self, turn: f32, lean: f32) {
        let Some(screen) = self.layers.iter().find(|l| l.role == LayerRole::Screen) else {
            return;
        };
        let rect = [
            screen.x as f32,
            screen.y as f32,
            screen.width as f32,
            screen.height as f32,
        ];
        let tilt = Tilt::about(rect, self.width, self.height, turn, lean);
        for layer in &mut self.layers {
            if layer.role != LayerRole::Background {
                layer.tilt = tilt;
            }
        }
    }

    /// The camera in `slot`, showing `uv` of the picture (before mirroring), under the
    /// captions.
    #[allow(clippy::too_many_arguments)]
    pub fn push_camera(
        &mut self,
        frame: VideoFrame,
        slot: &CameraSlot,
        uv: (f32, f32, f32, f32),
        style: &EditLayout,
        unit: f32,
        tear: u32,
    ) -> Result<(), String> {
        if frame.width == 0 || frame.height == 0 || slot.opacity <= 0.0 {
            return Ok(());
        }
        let layers = camera_layers(self.width, self.height, frame, slot, uv, style, unit, tear)?;
        if self.layers.len() + layers.len() > MAX_LAYERS {
            return Ok(());
        }
        let at = self
            .layers
            .iter()
            .position(|l| l.role == LayerRole::Caption)
            .unwrap_or(self.layers.len());
        self.layers.splice(at..at, layers);
        Ok(())
    }

    /// Puts the last camera's person over `backdrop` (blurred, left out or `color`), from
    /// `matte`, `strength` of the way (1 in full). Left out in full, the camera loses its ring
    /// and shadow: only the person shows.
    pub fn camera_backdrop(
        &mut self,
        backdrop: crate::style::CameraBackdrop,
        color: &str,
        matte: std::sync::Arc<Vec<u8>>,
        strength: f32,
    ) -> Result<(), String> {
        use crate::style::CameraBackdrop;
        let Some(index) = self
            .layers
            .iter()
            .rposition(|l| l.role == LayerRole::Webcam)
        else {
            return Ok(());
        };
        let mode = match backdrop {
            CameraBackdrop::None => return Ok(()),
            CameraBackdrop::Blur => 1,
            CameraBackdrop::Remove => 2,
            CameraBackdrop::Color => 3,
        };
        let [r, g, b] = crate::project::layout::parse_hex_rgb(color)?;
        let picture = &mut self.layers[index];
        let aspect = picture.frame.width as f32 / picture.frame.height.max(1) as f32;
        picture.effect = LayerEffect::Backdrop {
            mode,
            block: [CAMERA_BLUR_BLOCK, CAMERA_BLUR_BLOCK * aspect],
            color: [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0],
            strength: strength.clamp(0.0, 1.0),
        };
        picture.matte = Some(matte);
        if mode == 2 && strength >= 1.0 {
            picture.shadow_blur_px = 0.0;
            picture.shadow_opacity = 0.0;
            if index > 0 && self.layers[index - 1].role == LayerRole::WebcamBorder {
                self.layers.remove(index - 1);
            }
        }
        Ok(())
    }

    /// Draws the last camera's person again over everything pushed since (LAY-5): a graphic
    /// pushed before this stands behind the person and in front of their room. The person is
    /// cut out by `matte` (or the camera's own, when its backdrop has one); the copy shares
    /// the camera's texture, crop, shape, tilt and grade, with no ring or shadow.
    pub fn person_over(&mut self, matte: Option<std::sync::Arc<Vec<u8>>>) {
        let Some(index) = self
            .layers
            .iter()
            .rposition(|l| l.role == LayerRole::Webcam)
        else {
            return;
        };
        let camera = &self.layers[index];
        let Some(matte) = matte.or_else(|| camera.matte.clone()) else {
            return;
        };
        if self.layers.len() >= MAX_LAYERS {
            return;
        }
        let mut person = camera.clone();
        person.shares = Some(index);
        person.shadow_blur_px = 0.0;
        person.shadow_opacity = 0.0;
        person.cache_key = None;
        person.effect = LayerEffect::Backdrop {
            mode: 2,
            block: [CAMERA_BLUR_BLOCK, CAMERA_BLUR_BLOCK],
            color: [0.0; 3],
            strength: 1.0,
        };
        person.matte = Some(matte);
        self.layers.push(person);
    }

    /// Puts the last camera's picture through `lut` (FX-5).
    pub fn grade_camera(&mut self, lut: std::sync::Arc<grade::Lut>) {
        if let Some(picture) = self
            .layers
            .iter_mut()
            .rfind(|l| l.role == LayerRole::Webcam)
        {
            picture.grade = Some(lut);
        }
    }

    /// Puts the overlay pushed last through `lut` (GRD-1).
    pub fn grade_overlay(&mut self, lut: std::sync::Arc<grade::Lut>) {
        let last = self
            .layers
            .iter_mut()
            .rfind(|l| l.role == LayerRole::Overlay);
        if let Some(picture) = last {
            picture.grade = Some(lut);
        }
    }

    /// Puts the screen's picture through `lut`: the screen, its blurs and lenses, and a `blur`
    /// background made of it. Call once its effects are pushed.
    pub fn grade_screen(&mut self, lut: std::sync::Arc<grade::Lut>) {
        let Some(screen) = self.layers.iter().position(|l| l.role == LayerRole::Screen) else {
            return;
        };
        for (index, layer) in self.layers.iter_mut().enumerate() {
            let fill = layer.role == LayerRole::Background
                && matches!(layer.effect, LayerEffect::Blur { .. });
            if index == screen || layer.shares == Some(screen) || fill {
                layer.grade = Some(lut.clone());
            }
        }
    }

    /// Adds a caption on top of everything else, if the scene has room for one more layer.
    pub fn push_caption(&mut self, frame: VideoFrame, x: u32, y: u32) {
        if self.layers.len() >= MAX_LAYERS || x >= self.width || y >= self.height {
            return;
        }
        let width = frame.width.min(self.width - x);
        let height = frame.height.min(self.height - y);
        let mut layer = Layer::placed(frame, x, y, width, height).with_role(LayerRole::Caption);
        layer.uv_w = width as f32 / layer.frame.width as f32;
        layer.uv_h = height as f32 / layer.frame.height as f32;
        self.layers.push(layer);
    }

    /// Adds a caption drawn into `rect` (x, y, w, h), scaled to fit it, on top of everything
    /// else (HYP-4's pop words as they bounce).
    pub fn push_caption_in(&mut self, frame: VideoFrame, rect: (u32, u32, u32, u32)) {
        let (x, y, w, h) = rect;
        if self.layers.len() >= MAX_LAYERS || w == 0 || h == 0 || frame.width == 0 {
            return;
        }
        if x.saturating_add(w) > self.width || y.saturating_add(h) > self.height {
            return;
        }
        let layer = Layer::placed(frame, x, y, w, h).with_role(LayerRole::Caption);
        self.layers.push(layer);
    }

    /// Moves the layers added since `from` (a track below V1) to just above the background.
    pub fn move_under_main(&mut self, from: usize) {
        let added: Vec<Layer> = self.layers.drain(from..).collect();
        let at = self
            .layers
            .iter()
            .position(|l| l.role != LayerRole::Background)
            .unwrap_or(self.layers.len());
        // Captions stay on top: they were behind the added layers, so keep them at the end.
        let captions: Vec<Layer> = {
            let mut kept = Vec::new();
            let mut i = 0;
            while i < self.layers.len() {
                if self.layers[i].role == LayerRole::Caption {
                    kept.push(self.layers.remove(i));
                } else {
                    i += 1;
                }
            }
            kept
        };
        let at = at.min(self.layers.len());
        self.layers.splice(at..at, added);
        self.layers.extend(captions);
    }

    /// Draws the pointer `frame` over the screen picture: its tip (`hotspot`, source pixels
    /// into the picture) at recorded position `at` (0..1 of the recorded screen), sized
    /// `size` source pixels, scaled with the screen and its zoom, cut to the screen's area.
    pub fn push_cursor(
        &mut self,
        frame: VideoFrame,
        at: (f64, f64),
        hotspot: (f64, f64),
        size: (f64, f64),
        source: (f64, f64),
        cache_key: u64,
    ) {
        let Some(index) = self.layers.iter().position(|l| l.role == LayerRole::Screen) else {
            return;
        };
        if self.layers.len() >= MAX_LAYERS || frame.width == 0 || frame.height == 0 {
            return;
        }
        let screen = &self.layers[index];
        let (sx, sy, sw, sh) = (
            screen.x as f64,
            screen.y as f64,
            screen.width as f64,
            screen.height as f64,
        );
        let (uv_x, uv_y, uv_w, uv_h) = (
            screen.uv_x as f64,
            screen.uv_y as f64,
            screen.uv_w.max(1e-6) as f64,
            screen.uv_h.max(1e-6) as f64,
        );
        // Canvas pixels per recorded pixel, zoom included.
        let per_x = sw / (uv_w * source.0.max(1.0));
        let per_y = sh / (uv_h * source.1.max(1.0));
        let tip_x = sx + (at.0 - uv_x) / uv_w * sw;
        let tip_y = sy + (at.1 - uv_y) / uv_h * sh;
        if tip_x < sx || tip_y < sy || tip_x > sx + sw || tip_y > sy + sh {
            return;
        }
        let left = tip_x - hotspot.0 * per_x;
        let top = tip_y - hotspot.1 * per_y;
        let (w, h) = (size.0 * per_x, size.1 * per_y);
        // Cut to the screen's area, cropping the picture to match.
        let x0 = left.max(sx);
        let y0 = top.max(sy);
        let x1 = (left + w).min(sx + sw).min(self.width as f64);
        let y1 = (top + h).min(sy + sh).min(self.height as f64);
        if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
            return;
        }
        let mut layer = Layer::placed(
            frame,
            x0.round() as u32,
            y0.round() as u32,
            ((x1 - x0).round() as u32).max(1),
            ((y1 - y0).round() as u32).max(1),
        )
        .with_role(LayerRole::Overlay);
        layer.uv_x = ((x0 - left) / w) as f32;
        layer.uv_y = ((y0 - top) / h) as f32;
        layer.uv_w = ((x1 - x0) / w) as f32;
        layer.uv_h = ((y1 - y0) / h) as f32;
        layer.cache_key = Some(cache_key);
        // Right over the screen: under the camera, the tracks above and the captions.
        self.layers.insert(index + 1, layer);
    }

    /// `cache_key` names a picture that is the same on every frame (a still), so the GPU can
    /// keep it rather than upload it again.
    pub fn push_overlay(&mut self, frame: VideoFrame, cover: bool, cache_key: Option<u64>) {
        if self.layers.len() >= MAX_LAYERS || frame.width == 0 || frame.height == 0 {
            return;
        }
        let (canvas_w, canvas_h) = (self.width, self.height);
        let layer = if cover {
            Layer::placed(frame, 0, 0, canvas_w, canvas_h).cover_uv(canvas_w, canvas_h)
        } else {
            let scale =
                (canvas_w as f64 / frame.width as f64).min(canvas_h as f64 / frame.height as f64);
            let w = ((frame.width as f64 * scale).round() as u32).clamp(1, canvas_w);
            let h = ((frame.height as f64 * scale).round() as u32).clamp(1, canvas_h);
            Layer::placed(frame, (canvas_w - w) / 2, (canvas_h - h) / 2, w, h)
        }
        .with_role(LayerRole::Overlay);
        let mut layer = layer;
        layer.cache_key = cache_key;
        let at = self
            .layers
            .iter()
            .position(|l| l.role == LayerRole::Caption)
            .unwrap_or(self.layers.len());
        self.layers.insert(at, layer);
    }

    /// An overlay in `rect` (x, y, w, h on the canvas) showing `uv` of its picture, under the
    /// captions (GAM-1: a half of two stacked clips, or a clip framed by hand).
    pub fn push_overlay_in(
        &mut self,
        frame: VideoFrame,
        rect: (u32, u32, u32, u32),
        uv: (f32, f32, f32, f32),
        cache_key: Option<u64>,
    ) {
        let (x, y, w, h) = rect;
        if self.layers.len() >= MAX_LAYERS
            || frame.width == 0
            || frame.height == 0
            || w == 0
            || h == 0
        {
            return;
        }
        let mut layer = Layer::placed(frame, x, y, w, h).with_role(LayerRole::Overlay);
        (layer.uv_x, layer.uv_y, layer.uv_w, layer.uv_h) = uv;
        layer.cache_key = cache_key;
        let at = self
            .layers
            .iter()
            .position(|l| l.role == LayerRole::Caption)
            .unwrap_or(self.layers.len());
        self.layers.insert(at, layer);
    }

    /// A graphic in its slot `rect` (x, y, w, h: the whole canvas, or a part of a short's
    /// split), above every layer pushed so far.
    pub fn push_graphic(
        &mut self,
        frame: VideoFrame,
        rect: (u32, u32, u32, u32),
        cache_key: Option<u64>,
    ) {
        let (x, y, w, h) = rect;
        if self.layers.len() >= MAX_LAYERS
            || frame.width == 0
            || frame.height == 0
            || w == 0
            || h == 0
        {
            return;
        }
        let mut layer = Layer::placed(frame, x, y, w, h)
            .cover_uv(w, h)
            .with_role(LayerRole::Overlay);
        layer.cache_key = cache_key;
        self.layers.push(layer);
    }

    /// [`Self::push_graphic`] over the whole canvas, slid and shrunk as `moved` says, cut to it.
    pub fn push_graphic_moved(
        &mut self,
        frame: VideoFrame,
        moved: crate::graphics::clear::Moved,
        cache_key: Option<u64>,
    ) {
        let (w, h) = (self.width as f64, self.height as f64);
        let (x, y, mw, mh) = moved.area((0.0, 0.0, 1.0, 1.0));
        let (px, py, pw, ph) = moved.area(moved.part);
        let (x0, y0) = ((px * w).round().max(0.0), (py * h).round().max(0.0));
        let x1 = ((px + pw) * w).round().min(w);
        let y1 = ((py + ph) * h).round().min(h);
        if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
            return;
        }
        let before = self.layers.len();
        self.push_graphic(frame, (0, 0, self.width, self.height), cache_key);
        let Some(layer) = self.layers.get_mut(before) else {
            return;
        };
        let (ux, uy, uw, uh) = (layer.uv_x, layer.uv_y, layer.uv_w, layer.uv_h);
        layer.uv_x = ux + ((x0 / w - x) / mw) as f32 * uw;
        layer.uv_y = uy + ((y0 / h - y) / mh) as f32 * uh;
        layer.uv_w = ((x1 - x0) / w / mw) as f32 * uw;
        layer.uv_h = ((y1 - y0) / h / mh) as f32 * uh;
        (layer.x, layer.y) = (x0 as u32, y0 as u32);
        (layer.width, layer.height) = ((x1 - x0) as u32, (y1 - y0) as u32);
    }

    /// Where `area` (x, y, w, h: 0..1 of the screen's picture) is drawn on the canvas, cut to
    /// the screen's rect and rounded out to whole pixels: the screen layer's index, the canvas
    /// rect, and the part of the picture (uv) that rect shows. `None` when none of it shows.
    pub fn screen_area(&self, area: [f32; 4]) -> Option<(usize, [u32; 4], [f32; 4])> {
        let index = self
            .layers
            .iter()
            .position(|l| l.role == LayerRole::Screen)?;
        let s = &self.layers[index];
        let (sx, sy, sw, sh) = (s.x as f64, s.y as f64, s.width as f64, s.height as f64);
        let (ux, uy) = (s.uv_x as f64, s.uv_y as f64);
        let (uw, uh) = ((s.uv_w as f64).max(1e-6), (s.uv_h as f64).max(1e-6));
        let to_x = |u: f64| sx + (u - ux) / uw * sw;
        let to_y = |v: f64| sy + (v - uy) / uh * sh;
        let x0 = to_x(area[0] as f64).max(sx).floor();
        let y0 = to_y(area[1] as f64).max(sy).floor();
        let x1 = to_x((area[0] + area[2]) as f64)
            .min(sx + sw)
            .min(self.width as f64)
            .ceil();
        let y1 = to_y((area[1] + area[3]) as f64)
            .min(sy + sh)
            .min(self.height as f64)
            .ceil();
        if x1 - x0 < 1.0 || y1 - y0 < 1.0 {
            return None;
        }
        let from_x = |x: f64| ux + (x - sx) / sw * uw;
        let from_y = |y: f64| uy + (y - sy) / sh * uh;
        Some((
            index,
            [x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32],
            [
                from_x(x0) as f32,
                from_y(y0) as f32,
                (from_x(x1) - from_x(x0)) as f32,
                (from_y(y1) - from_y(y0)) as f32,
            ],
        ))
    }

    /// Draws a screen effect over `area` of the screen's picture (see [`Scene::screen_area`]),
    /// `weight` of the way in (spotlights and magnifiers ease; a blur or block is always
    /// whole). Over the screen and its pointer, under the camera and everything after it, so
    /// call it right after the pointer.
    pub fn push_screen_effect(
        &mut self,
        kind: crate::effects::EffectKind,
        area: [f32; 4],
        amount: f32,
        weight: f32,
        unit: f32,
    ) -> Result<(), String> {
        use crate::effects::EffectKind;
        let Some((index, [x, y, w, h], uv)) = self.screen_area(area) else {
            return Ok(());
        };
        if self.layers.len() + 2 > MAX_LAYERS {
            return Err("Too many screen effects at once to draw".into());
        }
        let screen = self.layers[index].clone();
        let (fw, fh) = (screen.frame.width as f32, screen.frame.height as f32);
        match kind {
            EffectKind::Blur => {
                // Blocks of 8 to 32 recorded pixels at 1080p: wider than a line of text.
                let block_px = (8.0 + 24.0 * amount.clamp(0.0, 1.0)) * (fh / 1080.0).max(0.5);
                let mut layer =
                    Layer::placed(screen.frame, x, y, w, h).with_role(LayerRole::Effect);
                (layer.uv_x, layer.uv_y, layer.uv_w, layer.uv_h) = (uv[0], uv[1], uv[2], uv[3]);
                layer.effect = LayerEffect::Blur {
                    block: [block_px / fw, block_px / fh],
                    soft: [0.0; 4],
                    dim: 0.0,
                    fine: false,
                };
                layer.shares = Some(index);
                self.layers.push(layer);
            }
            EffectKind::Hide => {
                let block = VideoFrame::solid(8, 8, 0x2B, 0x26, 0x26, 0)?;
                self.layers
                    .push(Layer::placed(block, x, y, w, h).with_role(LayerRole::Effect));
            }
            EffectKind::Spotlight => {
                let pad = 6.0 * unit;
                let black = VideoFrame::solid(8, 8, 0, 0, 0, 0)?;
                let mut layer =
                    Layer::placed(black, screen.x, screen.y, screen.width, screen.height)
                        .with_role(LayerRole::Effect)
                        .with_clip(screen.clip, screen.radius_px);
                layer.effect = LayerEffect::Dim {
                    hole: [
                        (x - screen.x) as f32 - pad,
                        (y - screen.y) as f32 - pad,
                        w as f32 + 2.0 * pad,
                        h as f32 + 2.0 * pad,
                    ],
                    radius: 10.0 * unit,
                    feather: 8.0 * unit,
                    amount: amount * weight,
                };
                layer.opacity = screen.opacity;
                self.layers.push(layer);
            }
            EffectKind::Magnify => {
                // A round lens over the part, showing it `amount` times larger.
                let per_source = screen.width as f32 / (screen.uv_w.max(1e-6) * fw);
                let side_source = (area[2] * fw).max(area[3] * fh);
                let full = (side_source * per_source * amount)
                    .min(0.6 * screen.width.min(screen.height) as f32);
                let d = (full * (0.85 + 0.15 * weight)).round().max(8.0);
                let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
                let fit = |c: f32, lo: u32, len: u32| {
                    (c - d / 2.0)
                        .min((lo + len) as f32 - d)
                        .max(lo as f32)
                        .max(0.0)
                };
                let (lx, ly) = (
                    fit(cx, screen.x, screen.width),
                    fit(cy, screen.y, screen.height),
                );
                let shown = d / (per_source * amount);
                let (ucx, ucy) = (area[0] + area[2] / 2.0, area[1] + area[3] / 2.0);
                let ring = (3.0 * unit).round().max(1.0);
                let white = VideoFrame::solid(8, 8, 255, 255, 255, 0)?;
                let mut border = Layer::placed(
                    white,
                    (lx - ring).max(0.0) as u32,
                    (ly - ring).max(0.0) as u32,
                    (d + 2.0 * ring) as u32,
                    (d + 2.0 * ring) as u32,
                )
                .with_role(LayerRole::Effect)
                .with_clip(ClipMode::Circle, 0.0)
                .with_shadow(WEBCAM_SHADOW_BLUR_PX * unit, WEBCAM_SHADOW_OPACITY);
                border.opacity = weight;
                let mut lens =
                    Layer::placed(screen.frame, lx as u32, ly as u32, d as u32, d as u32)
                        .with_role(LayerRole::Effect)
                        .with_clip(ClipMode::Circle, 0.0);
                lens.uv_w = shown / fw;
                lens.uv_h = shown / fh;
                lens.uv_x = ucx - lens.uv_w / 2.0;
                lens.uv_y = ucy - lens.uv_h / 2.0;
                lens.shares = Some(index);
                lens.opacity = weight;
                self.layers.push(border);
                self.layers.push(lens);
            }
            EffectKind::Dim
            | EffectKind::BlurBehind
            | EffectKind::BehindPerson
            | EffectKind::SnapZoom
            | EffectKind::Shake
            | EffectKind::Flash
            | EffectKind::Freeze
            | EffectKind::MusicDrop
            | EffectKind::Bleep
            | EffectKind::PitchUp
            | EffectKind::Echo
            | EffectKind::Tint
            | EffectKind::CamPunch
            | EffectKind::BackdropFlash
            | EffectKind::Marker
            | EffectKind::Verdict
            | EffectKind::FailFace
            | EffectKind::ClearIn => {}
        }
        Ok(())
    }

    /// A highlighter over `area` of the screen's picture, swept `sweep` of the way across from
    /// its left: see-through colour with round corners, over the screen and under the camera.
    pub fn push_marker(
        &mut self,
        area: [f32; 4],
        rgb: [u8; 3],
        opacity: f32,
        sweep: f32,
        unit: f32,
    ) -> Result<(), String> {
        let swept = [area[0], area[1], area[2] * sweep.clamp(0.0, 1.0), area[3]];
        let Some((index, [x, y, w, h], _)) = self.screen_area(swept) else {
            return Ok(());
        };
        if self.layers.len() >= MAX_LAYERS || opacity <= 0.0 {
            return Ok(());
        }
        let [r, g, b] = rgb;
        let radius = (4.0 * unit).min(w as f32 / 2.0).min(h as f32 / 2.0);
        let mut layer = Layer::placed(VideoFrame::solid(8, 8, b, g, r, 0)?, x, y, w, h)
            .with_role(LayerRole::Effect)
            .with_clip(ClipMode::RoundedRect, radius);
        layer.opacity = opacity.min(1.0) * self.layers[index].opacity;
        self.layers.push(layer);
        Ok(())
    }

    /// Moves every layer so far by `view` on top of any move it has: the whole picture into a
    /// graphic's window.
    pub fn move_all(&mut self, view: crate::effects::FrameView) {
        if view.is_still() {
            return;
        }
        for layer in &mut self.layers {
            let own = layer.view.unwrap_or(crate::effects::FrameView::STILL);
            layer.view = Some(own.then(view));
        }
    }

    /// An arrow pointing at `area` of the screen's picture (a freeze frame's, HYP-6), from the
    /// corner of the screen with the most room, sliding in and fading `weight` of the way in.
    /// A picture of its own drawn here, so both compositors draw it as any other layer. Over
    /// the screen and its effects, under the camera: call it right after them.
    pub fn push_arrow(
        &mut self,
        area: [f32; 4],
        rgb: [u8; 3],
        weight: f32,
        unit: f32,
    ) -> Result<(), String> {
        let Some((index, [x, y, w, h], _)) = self.screen_area(area) else {
            return Ok(());
        };
        if self.layers.len() >= MAX_LAYERS || weight <= 0.0 {
            return Ok(());
        }
        let s = &self.layers[index];
        let (sx, sy) = (s.x as f32, s.y as f32);
        let (sx1, sy1) = (
            (s.x + s.width).min(self.width) as f32,
            (s.y + s.height).min(self.height) as f32,
        );
        let (x0, y0, x1, y1) = (x as f32, y as f32, (x + w) as f32, (y + h) as f32);
        // The tail sits off the box's corner toward the most room (down and right unless
        // clearly less); the tip clears the spotlight's edge.
        let slack = 8.0 * unit;
        let right = sx1 - x1 + slack >= x0 - sx;
        let down = sy1 - y1 + slack >= y0 - sy;
        let (hx, vy) = (
            if right { 1.0 } else { -1.0 },
            if down { 1.0 } else { -1.0 },
        );
        let gap = 14.0 * unit;
        let corner = (if right { x1 } else { x0 }, if down { y1 } else { y0 });
        let room = if right { sx1 - corner.0 } else { corner.0 - sx }.min(if down {
            sy1 - corner.1
        } else {
            corner.1 - sy
        }) - gap;
        let length =
            (room * std::f32::consts::SQRT_2 - 8.0 * unit).clamp(80.0 * unit, 200.0 * unit);
        let d = (
            -hx * std::f32::consts::FRAC_1_SQRT_2,
            -vy * std::f32::consts::FRAC_1_SQRT_2,
        );
        let back = (1.0 - weight.clamp(0.0, 1.0)) * 0.3 * length;
        let tip = (
            corner.0 + hx * gap - d.0 * back,
            corner.1 + vy * gap - d.1 * back,
        );
        let polygon = arrow_polygon(tip, d, length, unit);
        let outline = (5.0 * unit).max(1.5);
        let pad = outline + 2.0;
        let fold = |f: fn(f32, f32) -> f32, pick: fn(&(f32, f32)) -> f32, start: f32| {
            polygon.iter().map(pick).fold(start, f)
        };
        let bx0 = (fold(f32::min, |p| p.0, f32::MAX) - pad).max(sx).floor();
        let by0 = (fold(f32::min, |p| p.1, f32::MAX) - pad).max(sy).floor();
        let bx1 = (fold(f32::max, |p| p.0, f32::MIN) + pad).min(sx1).ceil();
        let by1 = (fold(f32::max, |p| p.1, f32::MIN) + pad).min(sy1).ceil();
        if bx1 - bx0 < 1.0 || by1 - by0 < 1.0 {
            return Ok(());
        }
        let (bw, bh) = ((bx1 - bx0) as u32, (by1 - by0) as u32);
        let mut frame = VideoFrame::solid(bw, bh, 0, 0, 0, 0)?;
        let mut data = vec![0u8; (frame.stride * bh) as usize];
        // Straight alpha BGRA: its colour inside, a dark outline around it.
        let fill_bgr = [rgb[2] as f32, rgb[1] as f32, rgb[0] as f32];
        const EDGE: [f32; 3] = [17.0, 17.0, 17.0];
        for py in 0..bh {
            for px in 0..bw {
                let p = (bx0 + px as f32 + 0.5, by0 + py as f32 + 0.5);
                let sd = signed_distance(&polygon, p);
                let alpha = (outline + 0.5 - sd).clamp(0.0, 1.0);
                if alpha <= 0.0 {
                    continue;
                }
                let fill = (0.5 - sd).clamp(0.0, 1.0);
                let i = (py * frame.stride + px * 4) as usize;
                for c in 0..3 {
                    data[i + c] = (EDGE[c] + (fill_bgr[c] - EDGE[c]) * fill).round() as u8;
                }
                data[i + 3] = (alpha * 255.0).round() as u8;
            }
        }
        frame.data = crate::media::PixelBuffer::from(data);
        let mut layer =
            Layer::placed(frame, bx0 as u32, by0 as u32, bw, bh).with_role(LayerRole::Effect);
        layer.opacity = weight.min(1.0) * s.opacity;
        self.layers.push(layer);
        Ok(())
    }

    /// Moves every layer so far by `view` (a snap zoom or shake, HYP-2): captions and
    /// graphics pushed after stay still.
    pub fn move_frame(&mut self, view: crate::effects::FrameView) {
        if view.is_still() {
            return;
        }
        for layer in &mut self.layers {
            layer.view = Some(view);
        }
    }

    /// A flash of `rgb` (0 to 1) over the whole canvas at `opacity` (HYP-2).
    pub fn push_flash(&mut self, rgb: [f32; 3], opacity: f32) -> Result<(), String> {
        if self.layers.len() >= MAX_LAYERS || opacity <= 0.0 {
            return Ok(());
        }
        let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let mut layer = Layer::placed(
            VideoFrame::solid(8, 8, b, g, r, 0)?,
            0,
            0,
            self.width,
            self.height,
        )
        .with_role(LayerRole::Effect);
        layer.opacity = opacity.min(1.0);
        self.layers.push(layer);
        Ok(())
    }

    /// A colour building over the canvas (a tint, before a verdict): a light wash over all of
    /// it and the colour thick at its edges, `strength` 0 to 1.
    pub fn push_tint(&mut self, rgb: [f32; 3], strength: f32) -> Result<(), String> {
        if self.layers.len() + 2 > MAX_LAYERS || strength <= 0.0 {
            return Ok(());
        }
        let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
        let (w, h) = (self.width, self.height);
        let mut wash = Layer::placed(VideoFrame::solid(8, 8, b, g, r, 0)?, 0, 0, w, h)
            .with_role(LayerRole::Effect);
        wash.opacity = (strength * TINT_WASH).min(1.0);
        self.layers.push(wash);
        // Overlay: drawn with its picture's alpha, clear in the middle.
        let mut edges = Layer::placed(vignette(r, g, b)?, 0, 0, w, h).with_role(LayerRole::Overlay);
        edges.opacity = strength.min(1.0);
        edges.cache_key = Some(u64::from_le_bytes([r, g, b, 0x76, 0x69, 0x67, 0, 0]));
        self.layers.push(edges);
        Ok(())
    }

    /// Draws the camera (and its border) `scale` times bigger about its own middle, on top of
    /// any move of the whole frame (a camera punch).
    pub fn punch_camera(&mut self, scale: f32) {
        if (scale - 1.0).abs() < 1e-4 {
            return;
        }
        let Some(cam) = self
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam && l.opacity > 0.05)
        else {
            return;
        };
        let c = [
            cam.x as f32 + cam.width as f32 / 2.0,
            cam.y as f32 + cam.height as f32 / 2.0,
        ];
        for layer in self
            .layers
            .iter_mut()
            .filter(|l| matches!(l.role, LayerRole::Webcam | LayerRole::WebcamBorder))
        {
            let outer = layer.view.unwrap_or(crate::effects::FrameView::STILL);
            // p -> (p * scale + c * (1 - scale)) * outer.scale + outer.shift
            layer.view = Some(crate::effects::FrameView {
                scale: scale * outer.scale,
                shift: [
                    c[0] * (1.0 - scale) * outer.scale + outer.shift[0],
                    c[1] * (1.0 - scale) * outer.scale + outer.shift[1],
                ],
            });
        }
    }

    /// Dims the canvas inside `rect` to `amount` black (behind a graphic about to be pushed).
    pub fn push_dim(&mut self, rect: (u32, u32, u32, u32), amount: f32) -> Result<(), String> {
        let (x, y, w, h) = rect;
        if self.layers.len() >= MAX_LAYERS || w == 0 || h == 0 || amount <= 0.0 {
            return Ok(());
        }
        let mut layer = Layer::placed(VideoFrame::solid(8, 8, 0, 0, 0, 0)?, x, y, w, h)
            .with_role(LayerRole::Effect);
        layer.opacity = amount.min(1.0);
        self.layers.push(layer);
        Ok(())
    }

    /// Blurs the screen and camera pictures inside `rect` (behind a graphic about to be
    /// pushed), `amount` coarse (0..1) and `weight` of the way in. A round or rounded camera
    /// is blurred only when the rect covers it whole, so its shape stays.
    pub fn push_blur_behind(
        &mut self,
        rect: (u32, u32, u32, u32),
        amount: f32,
        weight: f32,
    ) -> Result<(), String> {
        self.blur_pictures(rect, amount, weight, false)
    }

    /// [`Self::push_blur_behind`]; `screen_only` leaves the camera out, and takes a part of a
    /// rounded screen when it keeps clear of the round corners.
    fn blur_pictures(
        &mut self,
        rect: (u32, u32, u32, u32),
        amount: f32,
        weight: f32,
        screen_only: bool,
    ) -> Result<(), String> {
        let (rx, ry, rw, rh) = rect;
        if rw == 0 || rh == 0 || weight <= 0.0 {
            return Ok(());
        }
        // A soft frost: 12 to 40 canvas pixels at 1080p.
        let block_px = (12.0 + 28.0 * amount.clamp(0.0, 1.0)) * (self.height as f32 / 1080.0);
        let pictures: Vec<usize> = (0..self.layers.len())
            .filter(|&i| {
                let l = &self.layers[i];
                (l.role == LayerRole::Screen || (l.role == LayerRole::Webcam && !screen_only))
                    && l.effect == LayerEffect::None
                    && l.width > 0
                    && l.height > 0
            })
            .collect();
        for index in pictures {
            if self.layers.len() >= MAX_LAYERS {
                return Err("Too many layers to blur behind a graphic".into());
            }
            let source = &self.layers[index];
            let x0 = rx.max(source.x);
            let y0 = ry.max(source.y);
            let x1 = (rx + rw).min(source.x + source.width);
            let y1 = (ry + rh).min(source.y + source.height);
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            let whole = (x0, y0, x1, y1)
                == (
                    source.x,
                    source.y,
                    source.x + source.width,
                    source.y + source.height,
                );
            if !whole && source.clip != ClipMode::None {
                let corner = source.radius_px.ceil() as u32 + 1;
                let (right, low) = (source.x + source.width, source.y + source.height);
                let across = x0 >= source.x + corner && x1 + corner <= right;
                let down = y0 >= source.y + corner && y1 + corner <= low;
                let flat = matches!(source.clip, ClipMode::RoundedRect | ClipMode::Squircle)
                    && (across || down);
                if !(screen_only && flat) {
                    continue;
                }
            }
            let (sw, sh) = (source.width as f32, source.height as f32);
            let mut layer = Layer::placed(source.frame.clone(), x0, y0, x1 - x0, y1 - y0)
                .with_role(LayerRole::Effect);
            layer.uv_x = source.uv_x + source.uv_w * (x0 - source.x) as f32 / sw;
            layer.uv_y = source.uv_y + source.uv_h * (y0 - source.y) as f32 / sh;
            layer.uv_w = source.uv_w * (x1 - x0) as f32 / sw;
            layer.uv_h = source.uv_h * (y1 - y0) as f32 / sh;
            if whole {
                layer = layer.with_clip(source.clip, source.radius_px);
            }
            layer.effect = LayerEffect::Blur {
                block: [
                    block_px * source.uv_w.abs() / sw,
                    block_px * source.uv_h.abs() / sh,
                ],
                soft: [0.0; 4],
                dim: 0.0,
                fine: true,
            };
            layer.opacity = weight.min(1.0) * source.opacity;
            layer.grade = source.grade.clone();
            layer.shares = Some(index);
            self.layers.push(layer);
        }
        Ok(())
    }

    /// Blurs and darkens the pictures under `rect` softly, for words on top (a key line near
    /// the face): it fades in from each edge of `rect` that is not the canvas's own, over 45%
    /// of its size there. `weight` (0 to 1) fades the whole of it.
    pub fn push_soft_shade(
        &mut self,
        rect: (u32, u32, u32, u32),
        weight: f32,
    ) -> Result<(), String> {
        const FADE: f32 = 0.45;
        const DIM: f32 = 0.5;
        let before = self.layers.len();
        self.push_blur_behind(rect, 0.55, weight)?;
        let (cw, ch) = (self.width, self.height);
        for layer in &mut self.layers[before..] {
            let edge = |inside: bool| if inside { FADE } else { 0.0 };
            let edges = [
                edge(layer.x > 0),
                edge(layer.y > 0),
                edge(layer.x + layer.width < cw),
                edge(layer.y + layer.height < ch),
            ];
            if let LayerEffect::Blur { soft, dim, .. } = &mut layer.effect {
                *soft = edges;
                *dim = DIM;
            }
        }
        Ok(())
    }

    /// Blurs and darkens the screen softly under `words` (a caption's rect), fading out all
    /// round it, so light words read on a white page. On a dark ground it does not show. It
    /// stops at the camera, which it never touches. `weight` (0 to 1) fades the whole of it.
    pub fn push_word_shade(
        &mut self,
        words: (u32, u32, u32, u32),
        weight: f32,
    ) -> Result<(), String> {
        const DIM: f32 = 0.62;
        let (x, y, w, h) = words;
        // Wide, and fading all the way from the words out: a narrow fade looked like a grey box
        // (25 Dec).
        let line = (h as f32).min(self.height as f32 * 0.09);
        let (wide, tall) = ((line * 1.9) as u32, (line * 1.3) as u32);
        let (mut left, mut top) = (x.saturating_sub(wide), y.saturating_sub(tall));
        let (mut right, mut low) = (
            (x + w + wide).min(self.width),
            (y + h + tall).min(self.height),
        );
        for camera in self
            .layers
            .iter()
            .filter(|l| l.role == LayerRole::Webcam && l.opacity > 0.0)
        {
            let (cx, cy) = (camera.x, camera.y);
            let (cr, cl) = (cx + camera.width, cy + camera.height);
            if cx >= right || cr <= left || cy >= low || cl <= top {
                continue;
            }
            if cx >= x + w {
                right = right.min(cx);
            } else if cr <= x {
                left = left.max(cr);
            } else if cy >= y + h {
                low = low.min(cy);
            } else if cl <= y {
                top = top.max(cl);
            } else {
                return Ok(());
            }
        }
        let before = self.layers.len();
        self.blur_pictures((left, top, right - left, low - top), 0.3, weight, true)?;
        for layer in &mut self.layers[before..] {
            // A side the screen itself ends at is not faded.
            let (lw, lh) = (layer.width as f32, layer.height as f32);
            let edge = |here: bool, pad: u32, size: f32| {
                if here {
                    // A little under the words too, so there is no flat part to see.
                    (pad as f32 * 1.15 / size).min(0.5)
                } else {
                    0.0
                }
            };
            let edges = [
                edge(layer.x == left, wide, lw),
                edge(layer.y == top, tall, lh),
                edge(layer.x + layer.width == right, wide, lw),
                edge(layer.y + layer.height == low, tall, lh),
            ];
            if let LayerEffect::Blur { soft, dim, .. } = &mut layer.effect {
                *soft = edges;
                *dim = DIM;
            }
        }
        Ok(())
    }

    pub fn apply_screen_uv(&mut self, uv_x: f32, uv_y: f32, uv_w: f32, uv_h: f32) {
        if let Some(layer) = self
            .layers
            .iter_mut()
            .find(|layer| layer.role == LayerRole::Screen)
        {
            layer.uv_x = uv_x;
            layer.uv_y = uv_y;
            layer.uv_w = uv_w;
            layer.uv_h = uv_h;
        }
    }

    /// Fades the webcam bubble (camera, border and shadow) to `opacity`; at 0 it is left out.
    pub fn fade_webcam(&mut self, opacity: f32) {
        let opacity = if opacity.is_finite() {
            opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if opacity >= 1.0 {
            return;
        }
        let webcam = |l: &Layer| matches!(l.role, LayerRole::Webcam | LayerRole::WebcamBorder);
        if opacity <= 0.0 {
            self.layers.retain(|l| !webcam(l));
            return;
        }
        for layer in self.layers.iter_mut().filter(|l| webcam(l)) {
            // The ring sits under the whole camera: faded faster, it hardly shows through.
            layer.opacity *= match layer.role {
                LayerRole::WebcamBorder => opacity * opacity,
                _ => opacity,
            };
        }
    }
}

struct LayerDraw {
    _content_uniform: wgpu::Buffer,
    bind_content: wgpu::BindGroup,
    v_content: wgpu::Buffer,
    shadow: Option<(wgpu::BindGroup, wgpu::Buffer, wgpu::Buffer)>,
}

/// The render target and its readback buffer, kept while the canvas size stays the same.
struct TargetCache {
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    staging: wgpu::Buffer,
    /// The NV12 planes for the encoder, made the first time they are asked for.
    yuv: Option<YuvTarget>,
}

/// The composited frame converted to NV12's two planes, and their readback (luma rows, then
/// chroma rows, each padded to the copy alignment).
struct YuvTarget {
    luma_view: wgpu::TextureView,
    luma: wgpu::Texture,
    chroma_view: wgpu::TextureView,
    chroma: wgpu::Texture,
    bind: wgpu::BindGroup,
    staging: wgpu::Buffer,
}

/// A layer texture kept for the layer in the same position on the next frame.
#[derive(Clone)]
struct LayerSlot {
    width: u32,
    height: u32,
    format: PixelFormat,
    /// BGRA pixels, or NV12's luma plane.
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    /// NV12's half-size chroma plane.
    chroma: Option<(wgpu::Texture, wgpu::TextureView)>,
    /// The `cache_key` of the pixels last uploaded, if they were static.
    key: Option<u64>,
    /// Another layer's texture (see [`Layer::shares`]): never uploaded into.
    shared: bool,
}

/// What a render produces: the frame read back, or whether it reached the window.
enum Output {
    Frame(VideoFrame),
    Presented(bool),
}

/// Where a render goes.
enum Destination<'a> {
    Readback { nv12: bool },
    Window(&'a mut WindowPresenter, &'a Placement),
}

static NEXT_COMPOSITOR_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

pub struct Compositor {
    /// Kept to make window surfaces, which must come from the device's own instance.
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    /// Tells a [`WindowPresenter`] which device it was made on.
    id: u64,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    bind_layout: wgpu::BindGroupLayout,
    adapter_name: String,
    copies: u32,
    /// Creating textures and buffers for every frame cost more than drawing it.
    target: std::sync::Mutex<Option<TargetCache>>,
    slots: std::sync::Mutex<Vec<LayerSlot>>,
    /// Bound as the chroma plane of layers that have none (BGRA).
    no_chroma: wgpu::TextureView,
    /// Bound as the matte of layers that have none.
    no_matte: wgpu::TextureView,
    /// Bound as the colour table of layers that have none.
    no_grade: wgpu::TextureView,
    /// The colour tables last uploaded, by their keys, newest last: the screen's and the
    /// camera's play for a whole edit.
    grade_cache: std::sync::Mutex<Vec<(u64, wgpu::TextureView)>>,
    /// Converting the composited frame to NV12 (see `to_yuv.wgsl`).
    yuv_layout: wgpu::BindGroupLayout,
    luma_pipeline: wgpu::RenderPipeline,
    chroma_pipeline: wgpu::RenderPipeline,
}

impl Compositor {
    pub fn new() -> Result<Self, String> {
        // One Vulkan instance and adapter for the whole process. Making an instance loads
        // the NVIDIA driver's DLLs under its own lock, while its DllMain takes that lock for
        // every thread that starts or ends: a second instance made while threads come and go
        // (parallel tests, exports beside the preview) deadlocked the process. Opening a
        // device loads DLLs under that lock too, so there is one device as well, shared by
        // every compositor and never closed; one the GPU dropped is opened again. Validation
        // only with `WGPU_VALIDATION=1`.
        static GPU: std::sync::OnceLock<Result<(wgpu::Instance, wgpu::Adapter), String>> =
            std::sync::OnceLock::new();
        type Opened = (wgpu::Device, wgpu::Queue, std::sync::Arc<AtomicBool>);
        static DEVICE: std::sync::Mutex<Option<Opened>> = std::sync::Mutex::new(None);
        let mut opened = DEVICE.lock().unwrap_or_else(|e| e.into_inner());
        let (instance, adapter) = GPU
            .get_or_init(|| {
                let mut instance_desc = wgpu::InstanceDescriptor::from_env_or_default();
                instance_desc.flags = wgpu::InstanceFlags::empty().with_env();
                let instance = wgpu::Instance::new(&instance_desc);
                let adapter =
                    pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                        power_preference: wgpu::PowerPreference::LowPower,
                        compatible_surface: None,
                        force_fallback_adapter: false,
                    }))
                    .map_err(|e| format!("No GPU adapter for the F2 compositor: {e}"))?;
                Ok((instance, adapter))
            })
            .clone()?;
        let adapter_name = adapter.get_info().name;
        let (device, queue) = match &*opened {
            Some((device, queue, lost)) if !lost.load(Ordering::Relaxed) => {
                (device.clone(), queue.clone())
            }
            _ => {
                let desc = wgpu::DeviceDescriptor {
                    label: Some("aeroedits-compositor"),
                    ..Default::default()
                };
                let (device, queue) = pollster::block_on(adapter.request_device(&desc))
                    .map_err(|e| format!("Failed to open the compositor device: {e}"))?;
                let lost = std::sync::Arc::new(AtomicBool::new(false));
                let flag = lost.clone();
                device.set_device_lost_callback(move |_, _| flag.store(true, Ordering::Relaxed));
                *opened = Some((device.clone(), queue.clone(), lost));
                (device, queue)
            }
        };
        drop(opened);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aeroedits-composite"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aeroedits-layer"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aeroedits-composite-layout"),
            bind_group_layouts: &[&bind_layout],
            push_constant_ranges: &[],
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("aeroedits-composite-pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x4,
                        1 => Float32x2,
                        2 => Float32x2
                    ],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Bgra8Unorm,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let yuv_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("aeroedits-to-yuv"),
            source: wgpu::ShaderSource::Wgsl(TO_YUV.into()),
        });
        let yuv_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("aeroedits-to-yuv"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let yuv_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("aeroedits-to-yuv-layout"),
            bind_group_layouts: &[&yuv_layout],
            push_constant_ranges: &[],
        });
        let plane_pipeline = |entry: &str, format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&yuv_pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &yuv_shader,
                    entry_point: Some("vs_full"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &yuv_shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        let luma_pipeline = plane_pipeline("fs_luma", wgpu::TextureFormat::R8Unorm);
        let chroma_pipeline = plane_pipeline("fs_chroma", wgpu::TextureFormat::Rg8Unorm);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            // Bilinear: layers are almost never drawn 1:1 (padding, screen size, zoom), and
            // nearest sampling dropped or doubled whole pixel columns of screen text.
            label: Some("aeroedits-bilinear"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let no_chroma = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("aeroedits-no-chroma"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rg8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let no_matte = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("aeroedits-no-matte"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::R8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        let no_grade = device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("aeroedits-no-grade"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default());
        Ok(Self {
            instance,
            adapter,
            id: NEXT_COMPOSITOR_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            device,
            queue,
            pipeline,
            sampler,
            bind_layout,
            adapter_name,
            copies: COPIES_COMPOSITE,
            target: std::sync::Mutex::new(None),
            slots: std::sync::Mutex::new(Vec::new()),
            no_chroma,
            no_matte,
            no_grade,
            grade_cache: std::sync::Mutex::new(Vec::new()),
            yuv_layout,
            luma_pipeline,
            chroma_pipeline,
        })
    }

    /// A presenter that draws this compositor's frames into `window`.
    pub fn window_presenter(&self, window: WindowTarget) -> Result<WindowPresenter, String> {
        WindowPresenter::new(&self.instance, &self.adapter, &self.device, window, self.id)
    }

    /// Whether `presenter` was made on this compositor's device.
    pub fn owns(&self, presenter: &WindowPresenter) -> bool {
        presenter.compositor_id == self.id
    }

    /// Composites `scene` and draws it straight into the presenter's window, with nothing read
    /// back. Returns false when the window had nothing to draw into (minimised, say).
    pub fn composite_present(
        &self,
        scene: &Scene,
        presenter: &mut WindowPresenter,
        placement: &Placement,
    ) -> Result<bool, String> {
        match self.render(scene, Destination::Window(presenter, placement))? {
            Output::Presented(presented) => Ok(presented),
            Output::Frame(_) => Err("The compositor read back a frame it should have shown".into()),
        }
    }

    /// Draws the last composited frame into the presenter's window again (the preview moved),
    /// or returns false when there is none.
    pub fn present_last(
        &self,
        presenter: &mut WindowPresenter,
        placement: &Placement,
    ) -> Result<bool, String> {
        let target = self.target.lock().unwrap_or_else(|e| e.into_inner());
        let Some(cached) = target.as_ref() else {
            return Ok(false);
        };
        let encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aeroedits-present-again"),
            });
        presenter.present(
            &self.device,
            &self.queue,
            encoder,
            &cached.view,
            (cached.width, cached.height),
            placement,
        )
    }

    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    pub fn copies(&self) -> u32 {
        self.copies
    }

    /// A camera matte as a texture to sample.
    fn matte_view(&self, matte: &[u8]) -> Result<wgpu::TextureView, String> {
        let side = crate::face::matte::SIZE as u32;
        if matte.len() != (side * side) as usize {
            return Err("A camera matte is the wrong size".into());
        }
        let size = wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aeroedits-matte"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            matte,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side),
                rows_per_image: Some(side),
            },
            size,
        );
        Ok(texture.create_view(&wgpu::TextureViewDescriptor::default()))
    }

    /// `lut` as a 3D texture, uploaded once while the same table plays.
    fn grade_view(&self, lut: &grade::Lut) -> Result<wgpu::TextureView, String> {
        let mut cache = self.grade_cache.lock().map_err(|e| e.to_string())?;
        if let Some((_, view)) = cache.iter().find(|(key, _)| *key == lut.key) {
            return Ok(view.clone());
        }
        let side = lut.size as u32;
        if lut.rgba.len() != (side * side * side * 4) as usize {
            return Err("A colour table is the wrong size".into());
        }
        let size = wgpu::Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: side,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aeroedits-grade"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &lut.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(side * 4),
                rows_per_image: Some(side),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        if cache.len() >= 2 {
            cache.remove(0);
        }
        cache.push((lut.key, view.clone()));
        Ok(view)
    }

    pub fn composite_cpu(scene: &Scene) -> Result<VideoFrame, String> {
        validate_dim(scene.width, scene.height)?;
        let r = (scene.background[0].clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (scene.background[1].clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (scene.background[2].clamp(0.0, 1.0) * 255.0).round() as u8;
        let mut frame = VideoFrame::solid(scene.width, scene.height, b, g, r, 0)?;
        for layer in &scene.layers {
            if layer.has_shadow() {
                blit_shadow(&mut frame, layer)?;
            }
            if layer.effect != LayerEffect::None {
                let bgra = Layer {
                    frame: layer.frame.to_bgra(),
                    ..layer.clone()
                };
                blit_effect(&mut frame, &bgra)?;
                continue;
            }
            if layer.frame.format == PixelFormat::Bgra8888 {
                blit_bilinear(&mut frame, layer)?;
            } else {
                let bgra = Layer {
                    frame: layer.frame.to_bgra(),
                    ..layer.clone()
                };
                blit_bilinear(&mut frame, &bgra)?;
            }
        }
        if let Some(first) = scene.layers.first() {
            frame.pts_us = first.frame.pts_us;
        }
        Ok(frame)
    }

    /// The scene as BGRA.
    pub fn composite(&self, scene: &Scene) -> Result<VideoFrame, String> {
        self.read_back(scene, false)
    }

    /// The scene as NV12 in limited-range BT.709, as an H.264 encoder takes it: the GPU
    /// converts it, and reading it back moves 1.5 bytes a pixel instead of 4. Even sizes only.
    pub fn composite_nv12(&self, scene: &Scene) -> Result<VideoFrame, String> {
        if !scene.width.is_multiple_of(2) || !scene.height.is_multiple_of(2) {
            return Err("NV12 needs an even width and height".into());
        }
        self.read_back(scene, true)
    }

    fn read_back(&self, scene: &Scene, nv12: bool) -> Result<VideoFrame, String> {
        match self.render(scene, Destination::Readback { nv12 })? {
            Output::Frame(frame) => Ok(frame),
            Output::Presented(_) => {
                Err("The compositor showed a frame it should have read back".into())
            }
        }
    }

    /// The NV12 planes for a target of `target`'s size.
    fn yuv_target(&self, target: &TargetCache) -> YuvTarget {
        let plane = |label: &str, width: u32, height: u32, format: wgpu::TextureFormat| {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            (texture, view)
        };
        let (w, h) = (target.width, target.height);
        let (luma, luma_view) = plane("aeroedits-luma", w, h, wgpu::TextureFormat::R8Unorm);
        let (chroma, chroma_view) = plane(
            "aeroedits-chroma",
            w / 2,
            h / 2,
            wgpu::TextureFormat::Rg8Unorm,
        );
        let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("aeroedits-to-yuv-bind"),
            layout: &self.yuv_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&target.view),
            }],
        });
        // Both planes have `w` bytes a row (chroma: w/2 pairs).
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aeroedits-yuv-readback"),
            size: u64::from(aligned_row(w)) * u64::from(h + h / 2),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        YuvTarget {
            luma_view,
            luma,
            chroma_view,
            chroma,
            bind,
            staging,
        }
    }

    fn render(&self, scene: &Scene, destination: Destination<'_>) -> Result<Output, String> {
        let nv12 = matches!(destination, Destination::Readback { nv12: true });
        validate_dim(scene.width, scene.height)?;
        if scene.layers.len() > MAX_LAYERS {
            return Err("Compositor layer count exceeds the F2 bound".into());
        }
        let padded = padded_bytes_per_row(scene.width);
        let mut target_cache = self.target.lock().unwrap_or_else(|e| e.into_inner());
        if target_cache
            .as_ref()
            .is_none_or(|t| (t.width, t.height) != (scene.width, scene.height))
        {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("aeroedits-target"),
                size: wgpu::Extent3d {
                    width: scene.width,
                    height: scene.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Bgra8Unorm,
                // Read by the NV12 conversion.
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("aeroedits-readback"),
                size: u64::from(padded * scene.height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            *target_cache = Some(TargetCache {
                width: scene.width,
                height: scene.height,
                texture,
                view,
                staging,
                yuv: None,
            });
        }
        if nv12 {
            let cached = target_cache.as_mut().unwrap();
            if cached.yuv.is_none() {
                cached.yuv = Some(self.yuv_target(cached));
            }
        }
        let cached = target_cache.as_ref().unwrap();
        let (target, view) = (&cached.texture, &cached.view);
        let yuv = cached.yuv.as_ref().filter(|_| nv12);
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        slots.truncate(scene.layers.len());
        let mut draws = Vec::new();
        for (index, layer) in scene.layers.iter().enumerate() {
            validate_dim(layer.frame.width, layer.frame.height)?;
            if layer.frame.width > MAX_FRAME_DIM || layer.frame.height > MAX_FRAME_DIM {
                return Err("Layer exceeds the compositor working-set limit".into());
            }
            // BGRA layers upload as they are (the target is BGRA too, so nothing is swapped);
            // NV12 uploads its two planes, and the shader converts them.
            let format = layer.frame.format;
            let nv12 = format == PixelFormat::Nv12;
            let row_bytes = layer.frame.width as usize * if nv12 { 1 } else { 4 };
            let needed = layer.frame.byte_len();
            if (layer.frame.stride as usize) < row_bytes
                || layer.frame.data.len() < needed
                || (nv12 && (layer.frame.width % 2 != 0 || layer.frame.height % 2 != 0))
            {
                return Err("Layer frame buffer is truncated".into());
            }
            let size = (layer.frame.width, layer.frame.height);
            let new_texture =
                |label: &str, width: u32, height: u32, format: wgpu::TextureFormat| {
                    let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some(label),
                        size: wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format,
                        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                        view_formats: &[],
                    });
                    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                    (texture, view)
                };
            let shares = layer
                .shares
                .filter(|&source| source < index && source < slots.len());
            if let Some(source) = shares {
                let slot = LayerSlot {
                    key: None,
                    shared: true,
                    ..slots[source].clone()
                };
                if index < slots.len() {
                    slots[index] = slot;
                } else {
                    slots.push(slot);
                }
            } else if slots.get(index).is_none_or(|slot| {
                slot.shared || (slot.width, slot.height, slot.format) != (size.0, size.1, format)
            }) {
                let (texture, view) = if nv12 {
                    new_texture(
                        "aeroedits-layer-luma",
                        size.0,
                        size.1,
                        wgpu::TextureFormat::R8Unorm,
                    )
                } else {
                    new_texture(
                        "aeroedits-layer",
                        size.0,
                        size.1,
                        wgpu::TextureFormat::Bgra8Unorm,
                    )
                };
                let chroma = nv12.then(|| {
                    new_texture(
                        "aeroedits-layer-chroma",
                        size.0 / 2,
                        size.1 / 2,
                        wgpu::TextureFormat::Rg8Unorm,
                    )
                });
                let slot = LayerSlot {
                    width: size.0,
                    height: size.1,
                    format,
                    texture,
                    view,
                    chroma,
                    key: None,
                    shared: false,
                };
                if index < slots.len() {
                    slots[index] = slot;
                } else {
                    slots.push(slot);
                }
            }
            let slot = &mut slots[index];
            let unchanged =
                shares.is_some() || (layer.cache_key.is_some() && slot.key == layer.cache_key);
            slot.key = layer.cache_key;
            if !unchanged {
                let stride = layer.frame.stride;
                let plane = |texture: &wgpu::Texture, bytes: &[u8], width: u32, height: u32| {
                    self.queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        bytes,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(stride),
                            rows_per_image: Some(height),
                        },
                        wgpu::Extent3d {
                            width,
                            height,
                            depth_or_array_layers: 1,
                        },
                    );
                };
                let (w, h) = size;
                if let Some((chroma, _)) = &slot.chroma {
                    let luma_len = stride as usize * h as usize;
                    plane(&slot.texture, &layer.frame.data[..luma_len], w, h);
                    plane(chroma, &layer.frame.data[luma_len..needed], w / 2, h / 2);
                } else {
                    plane(&slot.texture, &layer.frame.data[..needed], w, h);
                }
            }
            let layer_view = slot.view.clone();
            let chroma_view = slot
                .chroma
                .as_ref()
                .map_or_else(|| self.no_chroma.clone(), |(_, view)| view.clone());
            let matte_view = match &layer.matte {
                Some(matte) => self.matte_view(matte)?,
                None => self.no_matte.clone(),
            };
            let grade_view = match &layer.grade {
                Some(lut) => self.grade_view(lut)?,
                None => self.no_grade.clone(),
            };
            let content_params = layer_params(layer, 0);
            let content_uniform =
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("aeroedits-layer-params"),
                        contents: bytemuck::bytes_of(&content_params),
                        usage: wgpu::BufferUsages::UNIFORM,
                    });
            let bind_content = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("aeroedits-layer-bind"),
                layout: &self.bind_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&layer_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: content_uniform.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&chroma_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::TextureView(&matte_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&grade_view),
                    },
                ],
            });
            let v_content = self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("aeroedits-quad"),
                    contents: bytemuck::cast_slice(&quad_vertices(
                        scene.width,
                        scene.height,
                        layer,
                        0.0,
                    )),
                    usage: wgpu::BufferUsages::VERTEX,
                });
            let shadow = if layer.has_shadow() {
                let pad = shadow_pad(layer);
                let shadow_params = layer_params(layer, 1);
                let shadow_uniform =
                    self.device
                        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                            label: Some("aeroedits-shadow-params"),
                            contents: bytemuck::bytes_of(&shadow_params),
                            usage: wgpu::BufferUsages::UNIFORM,
                        });
                let bind_shadow = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("aeroedits-shadow-bind"),
                    layout: &self.bind_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&layer_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::Sampler(&self.sampler),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: shadow_uniform.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(&chroma_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::TextureView(&self.no_matte),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: wgpu::BindingResource::TextureView(&self.no_grade),
                        },
                    ],
                });
                let v_shadow = self
                    .device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("aeroedits-shadow-quad"),
                        contents: bytemuck::cast_slice(&quad_vertices(
                            scene.width,
                            scene.height,
                            layer,
                            pad,
                        )),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                Some((bind_shadow, v_shadow, shadow_uniform))
            } else {
                None
            };
            draws.push(LayerDraw {
                _content_uniform: content_uniform,
                bind_content,
                v_content,
                shadow,
            });
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aeroedits-composite-enc"),
            });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aeroedits-layers"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: scene.background[0] as f64,
                            g: scene.background[1] as f64,
                            b: scene.background[2] as f64,
                            a: scene.background[3] as f64,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_pipeline(&self.pipeline);
            for draw in &draws {
                if let Some((bind, vbuf, _)) = &draw.shadow {
                    pass.set_bind_group(0, bind, &[]);
                    pass.set_vertex_buffer(0, vbuf.slice(..));
                    pass.draw(0..6, 0..1);
                }
                pass.set_bind_group(0, &draw.bind_content, &[]);
                pass.set_vertex_buffer(0, draw.v_content.slice(..));
                pass.draw(0..6, 0..1);
            }
        }

        let copy = |encoder: &mut wgpu::CommandEncoder,
                    texture: &wgpu::Texture,
                    buffer: &wgpu::Buffer,
                    offset: u64,
                    row: u32,
                    (width, height): (u32, u32)| {
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset,
                        bytes_per_row: Some(row),
                        rows_per_image: Some(height),
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
        };
        let (w, h) = (scene.width, scene.height);
        if let Destination::Window(presenter, placement) = destination {
            let presented =
                presenter.present(&self.device, &self.queue, encoder, view, (w, h), placement)?;
            let _keep = draws;
            return Ok(Output::Presented(presented));
        }
        // What to read back: the buffer, its padded row, the bytes of each row and the rows.
        let (staging, padded, row_bytes, rows) = match yuv {
            Some(yuv) => {
                for (pipeline, plane) in [
                    (&self.luma_pipeline, &yuv.luma_view),
                    (&self.chroma_pipeline, &yuv.chroma_view),
                ] {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("aeroedits-to-yuv"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: plane,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                                store: wgpu::StoreOp::Store,
                            },
                            depth_slice: None,
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    pass.set_pipeline(pipeline);
                    pass.set_bind_group(0, &yuv.bind, &[]);
                    pass.draw(0..3, 0..1);
                }
                let row = aligned_row(w);
                copy(&mut encoder, &yuv.luma, &yuv.staging, 0, row, (w, h));
                let chroma_at = u64::from(row) * u64::from(h);
                copy(
                    &mut encoder,
                    &yuv.chroma,
                    &yuv.staging,
                    chroma_at,
                    row,
                    (w / 2, h / 2),
                );
                (&yuv.staging, row, w, h + h / 2)
            }
            None => {
                copy(&mut encoder, target, &cached.staging, 0, padded, (w, h));
                (&cached.staging, padded, w * 4, h)
            }
        };
        let submitted = self.queue.submit(Some(encoder.finish()));
        let slice = staging.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| ());
        self.device
            // This frame only: the device may be drawing another compositor's meanwhile.
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submitted),
                timeout: None,
            })
            .map_err(|e| format!("Compositor readback poll failed: {e}"))?;
        let data = slice.get_mapped_range();
        let mut packed = Vec::with_capacity(row_bytes as usize * rows as usize);
        for row in 0..rows {
            let start = (row * padded) as usize;
            packed.extend_from_slice(&data[start..start + row_bytes as usize]);
        }
        drop(data);
        staging.unmap();
        let _keep = draws;
        Ok(Output::Frame(VideoFrame {
            pts_us: scene.layers.first().map(|l| l.frame.pts_us).unwrap_or(0),
            width: w,
            height: h,
            stride: row_bytes,
            format: if nv12 {
                PixelFormat::Nv12
            } else {
                PixelFormat::Bgra8888
            },
            color: if nv12 {
                ColorInfo::rec709_limited()
            } else {
                ColorInfo::rec709_full()
            },
            data: packed.into(),
        }))
    }
}

fn fit_inside(
    src_w: u32,
    src_h: u32,
    dest_x: u32,
    dest_y: u32,
    dest_w: u32,
    dest_h: u32,
) -> (u32, u32, u32, u32) {
    if src_w == 0 || src_h == 0 || dest_w == 0 || dest_h == 0 {
        return (dest_x, dest_y, dest_w.max(1), dest_h.max(1));
    }
    let src_a = src_w as f64 / src_h as f64;
    let dest_a = dest_w as f64 / dest_h as f64;
    let (w, h) = if src_a > dest_a {
        let w = dest_w;
        let h = ((dest_w as f64 / src_a).round() as u32).clamp(1, dest_h);
        (w, h)
    } else {
        let h = dest_h;
        let w = ((dest_h as f64 * src_a).round() as u32).clamp(1, dest_w);
        (w, h)
    };
    let x = dest_x + dest_w.saturating_sub(w) / 2;
    let y = dest_y + dest_h.saturating_sub(h) / 2;
    (x, y, w, h)
}

/// Where the screen sits on the canvas, (x, y, width, height), for a screen picture of
/// `src_w` x `src_h` under `layout` (pixel values times `unit`).
pub fn screen_layer_rect(
    width: u32,
    height: u32,
    layout: &EditLayout,
    src_w: u32,
    src_h: u32,
    unit: f32,
) -> (u32, u32, u32, u32) {
    let padding = (layout.padding_px as f32 * unit).round() as u32;
    let padding = padding
        .min(width.saturating_sub(1) / 2)
        .min(height.saturating_sub(1) / 2);
    let (crop_x, crop_y, crop_w, crop_h) = layout.screen_crop_uv();
    let scale = layout.screen_scale_pct.clamp(1.0, 100.0) / 100.0;
    let area_w = width - padding * 2;
    let area_h = height - padding * 2;
    let box_w = ((area_w as f32 * scale).round() as u32).clamp(1, area_w);
    let box_h = ((area_h as f32 * scale).round() as u32).clamp(1, area_h);
    // The kept region keeps the scale of the uncropped screen (re-fitting it would
    // enlarge it, so cropping one side looked like cropping both) and is centred
    // in the content area at its new size.
    let (_, _, full_w, full_h) = fit_inside(src_w, src_h, 0, 0, box_w, box_h);
    let span = |size: u32, start: f32, length: f32| {
        let a = (size as f32 * start).round() as u32;
        let b = (size as f32 * (start + length)).round() as u32;
        b.saturating_sub(a).clamp(1, size.max(1))
    };
    let w = span(full_w, crop_x, crop_w);
    let h = span(full_h, crop_y, crop_h);
    (padding + (area_w - w) / 2, padding + (area_h - h) / 2, w, h)
}

/// The canvas rectangle `bubble` covers, border included, as (x, y, width, height) for a
/// camera picture of `src_w` x `src_h`.
pub fn webcam_bubble_rect(
    canvas_w: u32,
    canvas_h: u32,
    src_w: u32,
    src_h: u32,
    style: &EditLayout,
    bubble: &crate::layouts::Bubble,
) -> (u32, u32, u32, u32) {
    use crate::layouts::arrange::{bubble_origin, bubble_size};
    let unit = layout_px_unit(canvas_w, canvas_h);
    let (w, h) = bubble_size(bubble, canvas_w, canvas_h, (src_w, src_h));
    let inset = border_reach(style, unit, w, h);
    let (x, y) = bubble_origin(bubble, canvas_w, canvas_h, w, h, inset);
    let bx = x.saturating_sub(inset);
    let by = y.saturating_sub(inset);
    (
        bx,
        by,
        (w + inset * 2).min(canvas_w.saturating_sub(bx)),
        (h + inset * 2).min(canvas_h.saturating_sub(by)),
    )
}

fn gradient_frame(
    width: u32,
    height: u32,
    start: [f32; 4],
    end: [f32; 4],
) -> Result<VideoFrame, String> {
    let mut frame = VideoFrame::solid(
        width,
        height,
        (start[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        (start[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (start[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        0,
    )?;
    let denom_x = (width.saturating_sub(1)).max(1) as f32;
    let denom_y = (height.saturating_sub(1)).max(1) as f32;
    for y in 0..height {
        for x in 0..width {
            let t = 0.5 * (x as f32 / denom_x + y as f32 / denom_y);
            let lerp = |a: f32, b: f32| a + (b - a) * t;
            let i = (y * frame.stride + x * 4) as usize;
            frame.data[i] = (lerp(start[2], end[2]).clamp(0.0, 1.0) * 255.0).round() as u8;
            frame.data[i + 1] = (lerp(start[1], end[1]).clamp(0.0, 1.0) * 255.0).round() as u8;
            frame.data[i + 2] = (lerp(start[0], end[0]).clamp(0.0, 1.0) * 255.0).round() as u8;
            frame.data[i + 3] = 255;
        }
    }
    Ok(frame)
}

/// Multiplier for layout pixel values on a canvas of this size, so padding, radii, shadows and
/// borders keep their proportions between the downscaled preview and any export resolution.
pub fn layout_px_unit(canvas_w: u32, canvas_h: u32) -> f32 {
    (canvas_w.min(canvas_h) as f32 / crate::project::layout::REFERENCE_SHORT_SIDE_PX).max(0.01)
}

/// The screen UV for a zoom camera inside a crop. The zoom keeps its target point in full-source
/// coordinates and its size relative to the crop, and never shows anything the crop removed.
pub fn zoom_within_crop(
    crop: (f32, f32, f32, f32),
    zoom: (f32, f32, f32, f32),
) -> (f32, f32, f32, f32) {
    let (cx, cy, cw, ch) = crop;
    let (zx, zy, zw, zh) = zoom;
    let w = (zw * cw).clamp(0.0001, cw);
    let h = (zh * ch).clamp(0.0001, ch);
    let center_x = zx + zw * 0.5;
    let center_y = zy + zh * 0.5;
    // max/min rather than clamp: rounding can put the upper bound a hair below the lower one.
    let x = (center_x - w * 0.5).min(cx + cw - w).max(cx);
    let y = (center_y - h * 0.5).min(cy + ch - h).max(cy);
    (x, y, w, h)
}

struct Blob {
    x: f32,
    y: f32,
    radius: f32,
    color: [u8; 3],
}

const fn blob(x: f32, y: f32, radius: f32, color: u32) -> Blob {
    Blob {
        x,
        y,
        radius,
        color: [(color >> 16) as u8, (color >> 8) as u8, color as u8],
    }
}

/// Built-in backgrounds: a base color with soft color blobs. Positions are fractions of the
/// canvas; radii are fractions of its long side. The inspector swatches mirror these values.
fn preset_recipe(name: &str) -> Option<(u32, [Blob; 3])> {
    Some(match name {
        "aurora" => (
            0x0b1026,
            [
                blob(0.15, 0.2, 0.7, 0x3b82f6),
                blob(0.85, 0.3, 0.6, 0xa855f7),
                blob(0.5, 1.0, 0.7, 0x14b8a6),
            ],
        ),
        "sunset" => (
            0x1e1033,
            [
                blob(0.2, 0.9, 0.8, 0xf97316),
                blob(0.8, 0.2, 0.7, 0xdb2777),
                blob(0.55, 0.55, 0.4, 0xfacc15),
            ],
        ),
        "ocean" => (
            0x031b34,
            [
                blob(0.1, 0.1, 0.8, 0x0ea5e9),
                blob(0.9, 0.9, 0.8, 0x1d4ed8),
                blob(0.6, 0.4, 0.45, 0x22d3ee),
            ],
        ),
        "forest" => (
            0x052e16,
            [
                blob(0.2, 0.8, 0.8, 0x15803d),
                blob(0.85, 0.15, 0.6, 0x65a30d),
                blob(0.6, 0.6, 0.45, 0x0f766e),
            ],
        ),
        "candy" => (
            0x3b0764,
            [
                blob(0.1, 0.3, 0.7, 0xec4899),
                blob(0.9, 0.7, 0.7, 0x8b5cf6),
                blob(0.5, 0.0, 0.5, 0xf472b6),
            ],
        ),
        "graphite" => (
            0x111113,
            [
                blob(0.2, 0.15, 0.8, 0x3f3f46),
                blob(0.85, 0.85, 0.7, 0x27272a),
                blob(0.6, 0.4, 0.4, 0x52525b),
            ],
        ),
        _ => return None,
    })
}

pub fn preset_frame(width: u32, height: u32, name: &str) -> Result<VideoFrame, String> {
    let (base, blobs) =
        preset_recipe(name).ok_or_else(|| format!("Unknown background preset: {name}"))?;
    let base = [(base >> 16) as u8, (base >> 8) as u8, base as u8];
    let mut frame = VideoFrame::solid(width, height, base[2], base[1], base[0], 0)?;
    let long = width.max(height).max(1) as f32;
    for y in 0..height {
        for x in 0..width {
            let mut rgb = [base[0] as f32, base[1] as f32, base[2] as f32];
            for b in &blobs {
                let dx = (x as f32 + 0.5 - b.x * width as f32) / long;
                let dy = (y as f32 + 0.5 - b.y * height as f32) / long;
                let d = (dx * dx + dy * dy) / (b.radius * b.radius);
                if d >= 1.0 {
                    continue;
                }
                let t = (1.0 - d) * (1.0 - d) * 0.85;
                for c in 0..3 {
                    rgb[c] += (b.color[c] as f32 - rgb[c]) * t;
                }
            }
            let i = (y * frame.stride + x * 4) as usize;
            frame.data[i] = rgb[2].round() as u8;
            frame.data[i + 1] = rgb[1].round() as u8;
            frame.data[i + 2] = rgb[0].round() as u8;
            frame.data[i + 3] = 255;
        }
    }
    Ok(frame)
}

fn cover_uv(src_w: u32, src_h: u32, dest_w: u32, dest_h: u32) -> (f32, f32, f32, f32) {
    if src_w == 0 || src_h == 0 || dest_w == 0 || dest_h == 0 {
        return (0.0, 0.0, 1.0, 1.0);
    }
    let src_a = src_w as f32 / src_h as f32;
    let dest_a = dest_w as f32 / dest_h as f32;
    if src_a > dest_a {
        let vis_w = dest_a / src_a;
        ((1.0 - vis_w) * 0.5, 0.0, vis_w, 1.0)
    } else {
        let vis_h = src_a / dest_a;
        (0.0, (1.0 - vis_h) * 0.5, 1.0, vis_h)
    }
}

/// Where the eye line sits in a face-framed crop: a third of the way down, as in portraits.
const EYE_LINE: f32 = 1.0 / 3.0;

/// The most a face-framed crop zooms in to centre a face that sits near the picture's edge.
pub const MAX_FACE_ZOOM: f32 = 1.5;

/// The part of a `src_w` x `src_h` picture (as UV) that covers a `dest_w` x `dest_h` area, cut
/// around a face: the face in the middle across, its eyes a third of the way down, kept inside
/// the picture. A face too near the left or right edge to be centred that way is centred by
/// zooming in (a smaller crop, up to [`MAX_FACE_ZOOM`]), rather than leaving empty room on the
/// far side. Without a face it is the centre crop of [`cover_uv`]. `offset` (-1 to 1 each
/// way) then moves the crop by up to half the room it has to move in that direction: with no
/// face it spans the whole picture.
pub fn focus_uv(
    focus: Option<crate::face::FocusPoint>,
    src_w: u32,
    src_h: u32,
    dest_w: u32,
    dest_h: u32,
    offset: (f32, f32),
) -> (f32, f32, f32, f32) {
    let (cx, cy, mut w, mut h) = cover_uv(src_w, src_h, dest_w, dest_h);
    if let Some(face) = focus {
        // The widest crop centred on the face that stays inside the picture.
        let room = 2.0 * face.x.min(1.0 - face.x);
        if room < w {
            let zoom = (w / room.max(1e-3)).min(MAX_FACE_ZOOM);
            w /= zoom;
            h /= zoom;
        }
    }
    let (slack_x, slack_y) = (1.0 - w, 1.0 - h);
    let (mut x, mut y) = match focus {
        None => (cx, cy),
        Some(face) => (face.x - w / 2.0, face.eye_y - h * EYE_LINE),
    };
    x += offset.0.clamp(-1.0, 1.0) * slack_x / 2.0;
    y += offset.1.clamp(-1.0, 1.0) * slack_y / 2.0;
    (
        x.clamp(0.0, slack_x.max(0.0)),
        y.clamp(0.0, slack_y.max(0.0)),
        w,
        h,
    )
}

fn sdf_rounded_rect(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let r = radius.min(half_w).min(half_h).max(0.0);
    let qx = px.abs() - (half_w - r);
    let qy = py.abs() - (half_h - r);
    let outside_x = qx.max(0.0);
    let outside_y = qy.max(0.0);
    (outside_x * outside_x + outside_y * outside_y).sqrt() + qx.max(qy).min(0.0) - r
}

fn sdf_circle(px: f32, py: f32, half_w: f32, half_h: f32) -> f32 {
    (px * px + py * py).sqrt() - half_w.min(half_h)
}

fn sdf_squircle(px: f32, py: f32, half_w: f32, half_h: f32) -> f32 {
    let nx = if half_w > 0.0 { px.abs() / half_w } else { 0.0 };
    let ny = if half_h > 0.0 { py.abs() / half_h } else { 0.0 };
    let k = nx * nx * nx * nx + ny * ny * ny * ny;
    let r = half_w.min(half_h);
    k.max(0.0).powf(0.25) * r - r
}

fn layer_sdf(layer: &Layer, local_x: f32, local_y: f32, shadow: bool) -> f32 {
    let mut px = (local_x - 0.5) * layer.width as f32;
    let mut py = (local_y - 0.5) * layer.height as f32;
    if shadow {
        px -= layer.shadow_offset[0];
        py -= layer.shadow_offset[1];
    }
    let half_w = layer.width as f32 * 0.5;
    let half_h = layer.height as f32 * 0.5;
    match layer.clip {
        ClipMode::Circle => sdf_circle(px, py, half_w, half_h),
        ClipMode::Squircle => sdf_squircle(px, py, half_w, half_h),
        ClipMode::RoundedRect | ClipMode::None => {
            sdf_rounded_rect(px, py, half_w, half_h, layer.radius_px)
        }
    }
}

fn shadow_coverage(sdf: f32, blur: f32) -> f32 {
    if blur <= 0.0 {
        if sdf <= 0.0 {
            1.0
        } else {
            0.0
        }
    } else {
        1.0 - (sdf / blur).clamp(0.0, 1.0)
    }
}

fn shadow_pad(layer: &Layer) -> f32 {
    layer.shadow_blur_px + layer.shadow_offset[0].abs() + layer.shadow_offset[1].abs()
}

fn layer_params(layer: &Layer, pass_kind: u32) -> LayerParams {
    // The content pass of an effect layer draws the effect instead.
    let (pass_kind, hole, effect) = match (pass_kind, layer.effect) {
        (
            0,
            LayerEffect::Blur {
                block,
                soft,
                dim,
                fine,
            },
        ) => (2, soft, [block[0], block[1], fine as u32 as f32, dim]),
        (
            0,
            LayerEffect::Dim {
                hole,
                radius,
                feather,
                amount,
            },
        ) => (3, hole, [feather, 0.0, amount, radius]),
        (
            0,
            LayerEffect::Backdrop {
                mode,
                block,
                color,
                strength,
            },
        ) => (
            4,
            [color[0], color[1], color[2], 0.0],
            [block[0], block[1], mode as f32, strength],
        ),
        (kind, _) => (kind, [0.0; 4], [0.0; 4]),
    };
    LayerParams {
        size_px: [layer.width as f32, layer.height as f32],
        radius_px: layer.radius_px,
        clip_mode: layer.clip as u32,
        shadow_blur_px: layer.shadow_blur_px,
        shadow_opacity: layer.shadow_opacity,
        shadow_offset: layer.shadow_offset,
        pass_kind,
        format: match layer.frame.format {
            PixelFormat::Bgra8888 => 0,
            PixelFormat::Nv12 => 1,
        },
        opacity: layer.opacity.clamp(0.0, 1.0),
        graded: u32::from(layer.grade.is_some() && matches!(pass_kind, 0 | 2 | 4)),
        hole,
        effect,
    }
}

/// Decode a project-relative wallpaper asset. Never follows URLs or symlinks.
/// The scene background as one canvas-ready frame: the wallpaper, or the gradient. Callers
/// that render many frames of one layout compute it once and pass it as the wallpaper.
pub fn background_frame(
    root: &Path,
    layout: &EditLayout,
    canvas_w: u32,
    canvas_h: u32,
) -> Result<Option<VideoFrame>, String> {
    if let Some(paper) = load_wallpaper_frame(root, layout, canvas_w, canvas_h)? {
        return Ok(Some(paper));
    }
    if layout.background_type == "preset" {
        return preset_frame(canvas_w, canvas_h, &layout.background_preset).map(Some);
    }
    match layout.background_rgba()? {
        (start, Some(end)) => gradient_frame(canvas_w, canvas_h, start, end).map(Some),
        _ => Ok(None),
    }
}

pub fn load_wallpaper_frame(
    root: &Path,
    layout: &EditLayout,
    canvas_w: u32,
    canvas_h: u32,
) -> Result<Option<VideoFrame>, String> {
    if layout.background_type != "wallpaper" {
        return Ok(None);
    }
    let relative = layout
        .wallpaper_asset
        .as_deref()
        .ok_or_else(|| "Wallpaper background requires a project asset".to_string())?;
    if relative.contains("://") {
        return Err("Wallpaper cannot be an external URL".into());
    }
    validate_wallpaper_relative(relative)?;
    let path = safe_path(root, relative)?;
    let file = open_regular(&path)?;
    let mut bytes = Vec::new();
    file.take(MAX_WALLPAPER_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() as u64 > MAX_WALLPAPER_BYTES {
        return Err("Wallpaper exceeds size limit".into());
    }
    let img = image::load_from_memory(&bytes)
        .map_err(|e| format!("Wallpaper decode failed: {e}"))?
        .to_rgba8();
    if img.width() > MAX_FRAME_DIM
        || img.height() > MAX_FRAME_DIM
        || img.width() == 0
        || img.height() == 0
    {
        return Err("Wallpaper exceeds compositor working-set limit".into());
    }
    validate_dim(img.width(), img.height())?;
    // Shrink once to just cover the canvas, so each frame uploads and samples a small image.
    let cover = (canvas_w as f64 / img.width() as f64).max(canvas_h as f64 / img.height() as f64);
    let img = if cover < 1.0 && canvas_w > 0 && canvas_h > 0 {
        let w = ((img.width() as f64 * cover).ceil() as u32).clamp(canvas_w, img.width());
        let h = ((img.height() as f64 * cover).ceil() as u32).clamp(canvas_h, img.height());
        image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut frame = VideoFrame::solid(img.width(), img.height(), 0, 0, 0, 0)?;
    for y in 0..img.height() {
        for x in 0..img.width() {
            let p = img[(x, y)].0;
            let i = (y * frame.stride + x * 4) as usize;
            frame.data[i] = p[2];
            frame.data[i + 1] = p[1];
            frame.data[i + 2] = p[0];
            frame.data[i + 3] = 255;
        }
    }
    Ok(Some(frame))
}

fn blit_shadow(dest: &mut VideoFrame, layer: &Layer) -> Result<(), String> {
    if layer.width == 0 || layer.height == 0 {
        return Err("Layer size is empty".into());
    }
    let pad = shadow_pad(layer).ceil();
    let stride = dest.stride;
    let data = &mut dest.data;
    layer_pixels(
        dest.width,
        dest.height,
        layer,
        pad,
        |x, y, local_x, local_y| {
            let sdf = layer_sdf(layer, local_x, local_y, true);
            let alpha = layer.shadow_opacity
                * layer.opacity.clamp(0.0, 1.0)
                * shadow_coverage(sdf, layer.shadow_blur_px);
            if alpha <= 0.0 {
                return;
            }
            let di = (y * stride + x * 4) as usize;
            let keep = 1.0 - alpha.clamp(0.0, 1.0);
            data[di] = (data[di] as f32 * keep).round() as u8;
            data[di + 1] = (data[di + 1] as f32 * keep).round() as u8;
            data[di + 2] = (data[di + 2] as f32 * keep).round() as u8;
        },
    );
    Ok(())
}

/// Calls `each` with every canvas pixel a layer may cover (and `pad` pixels round it) and
/// where that pixel's centre falls in the layer (0 to 1 across, outside in the pad), through
/// the layer's tilt when it has one, then the frame's move (HYP-2): the CPU twin of the GPU's
/// quad (FX-6).
fn layer_pixels(
    dest_w: u32,
    dest_h: u32,
    layer: &Layer,
    pad: f32,
    mut each: impl FnMut(u32, u32, f32, f32),
) {
    let (lx, ly) = (layer.x as f32, layer.y as f32);
    let (w, h) = (layer.width as f32, layer.height as f32);
    let (left, top, right, bottom) = (lx - pad, ly - pad, lx + w + pad, ly + h + pad);
    let view = layer.view.unwrap_or(crate::effects::FrameView::STILL);
    let (x0, y0, x1, y1) = match layer.tilt {
        None => (
            left * view.scale + view.shift[0],
            top * view.scale + view.shift[1],
            right * view.scale + view.shift[0],
            bottom * view.scale + view.shift[1],
        ),
        Some(tilt) => {
            let corners = [(left, top), (right, top), (left, bottom), (right, bottom)]
                .map(|(x, y)| tilt.project(x, y))
                .map(|(x, y, w)| {
                    (
                        x * view.scale + view.shift[0],
                        y * view.scale + view.shift[1],
                        w,
                    )
                });
            let fold = |pick: fn(&(f32, f32, f32)) -> f32, min: bool| {
                corners.iter().map(pick).fold(
                    if min {
                        f32::INFINITY
                    } else {
                        f32::NEG_INFINITY
                    },
                    |a, b| if min { a.min(b) } else { a.max(b) },
                )
            };
            (
                fold(|c| c.0, true),
                fold(|c| c.1, true),
                fold(|c| c.0, false),
                fold(|c| c.1, false),
            )
        }
    };
    let (lo_x, lo_y) = (-pad / w, -pad / h);
    let (hi_x, hi_y) = (1.0 + pad / w, 1.0 + pad / h);
    let rows = (y0.floor().max(0.0) as u32)..(y1.ceil().min(dest_h as f32).max(0.0) as u32);
    let columns = (x0.floor().max(0.0) as u32)..(x1.ceil().min(dest_w as f32).max(0.0) as u32);
    for y in rows {
        for x in columns.clone() {
            let (cx, cy) = (
                (x as f32 + 0.5 - view.shift[0]) / view.scale,
                (y as f32 + 0.5 - view.shift[1]) / view.scale,
            );
            let (px, py) = match layer.tilt {
                None => (cx, cy),
                Some(tilt) => match tilt.unproject(cx, cy) {
                    Some(point) => point,
                    None => continue,
                },
            };
            let (local_x, local_y) = ((px - lx) / w, (py - ly) / h);
            if local_x < lo_x || local_x > hi_x || local_y < lo_y || local_y > hi_y {
                continue;
            }
            each(x, y, local_x, local_y);
        }
    }
}

/// Samples `frame` at normalized `(u, v)` like a clamp-to-edge bilinear GPU sampler.
/// A camera matte at `u`, `v` of its picture, 0 to 1, filtered as the GPU samples it.
fn sample_matte(matte: &[u8], u: f32, v: f32) -> f32 {
    let side = crate::face::matte::SIZE;
    if matte.len() != side * side {
        return 1.0;
    }
    let x = u * side as f32 - 0.5;
    let y = v * side as f32 - 0.5;
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let clamp = |value: f32| (value as i64).clamp(0, side as i64 - 1) as usize;
    let (xa, xb, ya, yb) = (clamp(x0), clamp(x0 + 1.0), clamp(y0), clamp(y0 + 1.0));
    let at = |sx: usize, sy: usize| matte[sy * side + sx] as f32 / 255.0;
    let top = at(xa, ya) * (1.0 - fx) + at(xb, ya) * fx;
    let bottom = at(xa, yb) * (1.0 - fx) + at(xb, yb) * fx;
    top * (1.0 - fy) + bottom * fy
}

fn sample_bilinear(frame: &VideoFrame, u: f32, v: f32) -> [u8; 4] {
    let x = u * frame.width as f32 - 0.5;
    let y = v * frame.height as f32 - 0.5;
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let clamp_x = |value: i64| value.clamp(0, frame.width as i64 - 1) as u32;
    let clamp_y = |value: i64| value.clamp(0, frame.height as i64 - 1) as u32;
    let (xa, xb) = (clamp_x(x0 as i64), clamp_x(x0 as i64 + 1));
    let (ya, yb) = (clamp_y(y0 as i64), clamp_y(y0 as i64 + 1));
    let texel =
        |sx: u32, sy: u32, c: usize| frame.data[(sy * frame.stride + sx * 4) as usize + c] as f32;
    let mut out = [0u8; 4];
    for (c, slot) in out.iter_mut().enumerate() {
        let top = texel(xa, ya, c) * (1.0 - fx) + texel(xb, ya, c) * fx;
        let bottom = texel(xa, yb, c) * (1.0 - fx) + texel(xb, yb, c) * fx;
        *slot = (top * (1.0 - fy) + bottom * fy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

fn blit_bilinear(dest: &mut VideoFrame, layer: &Layer) -> Result<(), String> {
    if layer.width == 0 || layer.height == 0 {
        return Err("Layer size is empty".into());
    }
    let stride = dest.stride;
    let data = &mut dest.data;
    layer_pixels(
        dest.width,
        dest.height,
        layer,
        0.0,
        |x, y, local_x, local_y| {
            if layer_sdf(layer, local_x, local_y, false) > 0.0 {
                return;
            }
            let u = layer.uv_x + layer.uv_w * local_x;
            let v = layer.uv_y + layer.uv_h * local_y;
            let mut src = sample_bilinear(&layer.frame, u, v);
            if let Some(lut) = &layer.grade {
                src = lut.apply_bgra(src);
            }
            let di = (y * stride + x * 4) as usize;
            let opacity = layer.opacity.clamp(0.0, 1.0);
            if opacity < 1.0 {
                // A fading layer: its picture is opaque except where it carries alpha.
                let straight = matches!(
                    layer.role,
                    LayerRole::Caption | LayerRole::Overlay | LayerRole::WebcamBorder
                );
                let alpha = if straight { src[3] as f32 / 255.0 } else { 1.0 } * opacity;
                for (dst, s) in data[di..di + 3].iter_mut().zip(src) {
                    *dst = (s as f32 * alpha + *dst as f32 * (1.0 - alpha)).round() as u8;
                }
                return;
            }
            if matches!(
                layer.role,
                LayerRole::Caption | LayerRole::Overlay | LayerRole::WebcamBorder
            ) {
                // Same blend as the GPU pipeline: source over, straight alpha (torn paper's
                // edge is in its picture's alpha).
                let alpha = src[3] as u32;
                for c in 0..3 {
                    let dst = data[di + c] as u32;
                    data[di + c] =
                        ((src[c] as u32 * alpha + dst * (255 - alpha) + 127) / 255) as u8;
                }
                return;
            }
            data[di..di + 4].copy_from_slice(&src);
        },
    );
    Ok(())
}

/// A BGR colour (0 to 255) through a layer's grade, as the shader's `graded` (no rounding).
fn graded(grade: &Option<std::sync::Arc<grade::Lut>>, bgr: [f32; 3]) -> [f32; 3] {
    match grade {
        Some(lut) => {
            let [r, g, b] = lut.sample([bgr[2], bgr[1], bgr[0]]);
            [b, g, r]
        }
        None => bgr,
    }
}

/// The CPU twin of the shader's blur and dim passes (see `composite.wgsl`).
fn blit_effect(dest: &mut VideoFrame, layer: &Layer) -> Result<(), String> {
    if layer.width == 0 || layer.height == 0 {
        return Err("Layer size is empty".into());
    }
    let opacity = layer.opacity.clamp(0.0, 1.0);
    let (w, h) = (layer.width as f32, layer.height as f32);
    let block_mean = |cu: f32, cv: f32, block: [f32; 2]| {
        let mut sum = [0f32; 3];
        for i in 0..4 {
            for j in 0..4 {
                let du = ((i as f32 + 0.5) / 4.0 - 0.5) * block[0];
                let dv = ((j as f32 + 0.5) / 4.0 - 0.5) * block[1];
                let s = sample_bilinear(&layer.frame, cu + du, cv + dv);
                for (total, value) in sum.iter_mut().zip(s) {
                    *total += value as f32;
                }
            }
        }
        sum.map(|s| s / 16.0)
    };
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    // How much the block before, this one and the next count, `t` of the way through this one.
    let spline = |t: f32| {
        [
            0.5 * (1.0 - t) * (1.0 - t),
            0.5 + t * (1.0 - t),
            0.5 * t * t,
        ]
    };
    let stride = dest.stride;
    let data = &mut dest.data;
    layer_pixels(
        dest.width,
        dest.height,
        layer,
        0.0,
        |x, y, local_x, local_y| {
            if layer_sdf(layer, local_x, local_y, false) > 0.0 {
                return;
            }
            let v = layer.uv_y + layer.uv_h * local_y;
            let u = layer.uv_x + layer.uv_w * local_x;
            let blurred = |block: [f32; 2]| {
                let (gx, gy) = (u / block[0] - 0.5, v / block[1] - 0.5);
                let (ix, iy) = (gx.floor(), gy.floor());
                let (fx, fy) = (smooth(gx - ix), smooth(gy - iy));
                let at =
                    |a: f32, b: f32| block_mean((ix + a) * block[0], (iy + b) * block[1], block);
                let (c00, c10) = (at(0.5, 0.5), at(1.5, 0.5));
                let (c01, c11) = (at(0.5, 1.5), at(1.5, 1.5));
                let mut color = [0f32; 3];
                for (c, out) in color.iter_mut().enumerate() {
                    let top = c00[c] + (c10[c] - c00[c]) * fx;
                    let bottom = c01[c] + (c11[c] - c01[c]) * fx;
                    *out = top + (bottom - top) * fy;
                }
                color
            };
            let finely_blurred = |block: [f32; 2]| {
                let (gx, gy) = (u / block[0], v / block[1]);
                let (ix, iy) = (gx.floor(), gy.floor());
                let (wx, wy) = (spline(gx - ix), spline(gy - iy));
                let mut color = [0f32; 3];
                for (b, wy) in wy.iter().enumerate() {
                    for (a, wx) in wx.iter().enumerate() {
                        let mean = block_mean(
                            (ix + a as f32 - 0.5) * block[0],
                            (iy + b as f32 - 0.5) * block[1],
                            block,
                        );
                        for (total, value) in color.iter_mut().zip(mean) {
                            *total += value * wx * wy;
                        }
                    }
                }
                color
            };
            let (color, alpha) = match layer.effect {
                LayerEffect::Blur {
                    block,
                    soft,
                    dim,
                    fine,
                } => {
                    let from = |edge: f32, share: f32| {
                        if share > 0.0 {
                            smooth((edge / share).clamp(0.0, 1.0))
                        } else {
                            1.0
                        }
                    };
                    let shown = from(local_x, soft[0])
                        * from(local_y, soft[1])
                        * from(1.0 - local_x, soft[2])
                        * from(1.0 - local_y, soft[3]);
                    let color = {
                        let color = if fine {
                            finely_blurred(block)
                        } else {
                            blurred(block)
                        };
                        graded(&layer.grade, color).map(|c| c * (1.0 - dim))
                    };
                    (color, opacity * shown)
                }
                LayerEffect::Backdrop {
                    mode,
                    block,
                    color,
                    strength,
                } => {
                    let m = layer
                        .matte
                        .as_deref()
                        .map_or(1.0, |matte| sample_matte(matte, u, v));
                    let m = 1.0 - strength * (1.0 - m);
                    let own = sample_bilinear(&layer.frame, u, v);
                    let own = [own[0] as f32, own[1] as f32, own[2] as f32];
                    let own = graded(&layer.grade, own);
                    if mode == 2 {
                        (own, m * opacity)
                    } else {
                        // The frame is BGRA; the colour is RGB.
                        let behind = if mode == 1 {
                            graded(&layer.grade, blurred(block))
                        } else {
                            [color[2] * 255.0, color[1] * 255.0, color[0] * 255.0]
                        };
                        let mut out = [0f32; 3];
                        for c in 0..3 {
                            out[c] = behind[c] + (own[c] - behind[c]) * m;
                        }
                        (out, opacity)
                    }
                }
                LayerEffect::Dim {
                    hole,
                    radius,
                    feather,
                    amount,
                } => {
                    let mut alpha = amount;
                    if hole[2] > 0.0 && hole[3] > 0.0 {
                        let (px, py) = ((local_x - 0.5) * w, (local_y - 0.5) * h);
                        let (hw, hh) = (hole[2] / 2.0, hole[3] / 2.0);
                        let (cx, cy) = (hole[0] + hw - w / 2.0, hole[1] + hh - h / 2.0);
                        let d = sdf_rounded_rect(px - cx, py - cy, hw, hh, radius);
                        alpha *= (d / feather.max(1.0) + 0.5).clamp(0.0, 1.0);
                    }
                    ([0.0; 3], alpha * opacity)
                }
                LayerEffect::None => return,
            };
            let di = (y * stride + x * 4) as usize;
            for (dst, s) in data[di..di + 3].iter_mut().zip(color) {
                *dst = (s * alpha + *dst as f32 * (1.0 - alpha))
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        },
    );
    Ok(())
}

fn padded_bytes_per_row(width: u32) -> u32 {
    aligned_row(width * 4)
}

/// `bytes` rounded up to the row alignment of a texture-to-buffer copy.
fn aligned_row(bytes: u32) -> u32 {
    bytes.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
}

fn quad_vertices(canvas_w: u32, canvas_h: u32, layer: &Layer, pad: f32) -> [Vertex; 6] {
    // A corner of the (padded) layer in clip space, through its tilt when it has one: the
    // GPU divides by `w`, so the picture and `local` follow the perspective.
    let corner = |x: f32, y: f32| -> [f32; 4] {
        let (x, y, w) = match layer.tilt {
            Some(tilt) => tilt.project(x, y),
            None => (x, y, 1.0),
        };
        // Then the whole frame's move (HYP-2).
        let (x, y) = match layer.view {
            Some(v) => (x * v.scale + v.shift[0], y * v.scale + v.shift[1]),
            None => (x, y),
        };
        let nx = x / canvas_w as f32 * 2.0 - 1.0;
        let ny = 1.0 - y / canvas_h as f32 * 2.0;
        [nx * w, ny * w, 0.0, w]
    };
    let (left, top) = (layer.x as f32 - pad, layer.y as f32 - pad);
    let right = layer.x as f32 + layer.width as f32 + pad;
    let bottom = layer.y as f32 + layer.height as f32 + pad;
    let (p00, p10) = (corner(left, top), corner(right, top));
    let (p01, p11) = (corner(left, bottom), corner(right, bottom));
    let u0 = layer.uv_x;
    let v0 = layer.uv_y;
    let u1 = layer.uv_x + layer.uv_w;
    let v1 = layer.uv_y + layer.uv_h;
    let lx0 = -pad / layer.width as f32;
    let lx1 = 1.0 + pad / layer.width as f32;
    let ly0 = -pad / layer.height as f32;
    let ly1 = 1.0 + pad / layer.height as f32;
    [
        Vertex {
            pos: p00,
            uv: [u0, v0],
            local: [lx0, ly0],
        },
        Vertex {
            pos: p10,
            uv: [u1, v0],
            local: [lx1, ly0],
        },
        Vertex {
            pos: p01,
            uv: [u0, v1],
            local: [lx0, ly1],
        },
        Vertex {
            pos: p10,
            uv: [u1, v0],
            local: [lx1, ly0],
        },
        Vertex {
            pos: p11,
            uv: [u1, v1],
            local: [lx1, ly1],
        },
        Vertex {
            pos: p01,
            uv: [u0, v1],
            local: [lx0, ly1],
        },
    ]
}

pub fn run_parity(
    dir: &std::path::Path,
    gate: &crate::media::EncoderGate,
) -> Result<crate::media::MediaParityReport, String> {
    use crate::fixtures::generate_pcm16_wav;
    use crate::media::{
        compare_frames, decode_h264_frame, decode_pcm, encode_h264_frames, region_mean_delta,
        write_solid_h264, COMPOSITOR_BACKEND, COMPOSITOR_MAX_TOLERANCE, COMPOSITOR_MEAN_TOLERANCE,
        CONCURRENT_ENCODER_LIMIT, COPIES_DECODE, COPIES_ENCODE, PARITY_MEAN_TOLERANCE,
        PARITY_REGION_MEAN_TOLERANCE,
    };
    use crate::project::pcm::channel_peak_rms;
    use std::fs;

    let compositor = Compositor::new()?;
    let screen_path = dir.join("f2-screen.mp4");
    write_solid_h264(&screen_path, 64, 64, 0.92, 0.12, 0.10)?;
    let screen = decode_h264_frame(&screen_path, 0)?;
    let webcam = VideoFrame::solid(16, 16, 32, 200, 48, 0)?;
    let scene = Scene::styled_preview(screen, Some(webcam))?;
    let preview = compositor.composite(&scene)?;
    let cpu = Compositor::composite_cpu(&scene)?;
    let (compositor_max_delta, compositor_mean_delta) = compare_frames(&preview, &cpu)?;
    let _slot = gate.try_acquire()?;
    if gate.try_acquire().is_ok() {
        return Err("Encoder gate allowed a second concurrent encode".into());
    }
    let export_path = dir.join("f2-export.mp4");
    encode_h264_frames(&export_path, &[preview.clone(), preview.clone()], 30)?;
    drop(_slot);
    let exported = decode_h264_frame(&export_path, 0)?;
    let (max_abs_delta, mean_abs_delta) = compare_frames(&preview, &exported)?;
    let region_mean_delta = region_mean_delta(&preview, &exported);
    let wav_path = dir.join("f2-mic.wav");
    let pcm_bytes = generate_pcm16_wav(48_000, 1, &[16384i16; 480]);
    fs::write(&wav_path, pcm_bytes).map_err(|e| e.to_string())?;
    let audio = decode_pcm(&wav_path, 64)?;
    let (pcm_peak, pcm_rms) = channel_peak_rms(&audio.samples);
    let matched = compositor_mean_delta <= COMPOSITOR_MEAN_TOLERANCE
        && compositor_max_delta <= COMPOSITOR_MAX_TOLERANCE
        && mean_abs_delta <= PARITY_MEAN_TOLERANCE
        && region_mean_delta <= PARITY_REGION_MEAN_TOLERANCE;
    let mut diagnostics = vec![
        format!("adapter={}", compositor.adapter_name()),
        format!("ffmpeg_pinned=false"),
        format!("software_fallback=none"),
    ];
    if !matched {
        diagnostics.push(format!(
            "parity missed tolerance compositor_mean={compositor_mean_delta:.2} compositor_max={compositor_max_delta} encode_mean={mean_abs_delta:.2} region={region_mean_delta:.2}"
        ));
    }
    Ok(crate::media::MediaParityReport {
        matched,
        preview_width: preview.width,
        preview_height: preview.height,
        export_width: exported.width,
        export_height: exported.height,
        preview_pts_us: preview.pts_us,
        export_pts_us: exported.pts_us,
        max_abs_delta,
        mean_abs_delta,
        region_mean_delta,
        compositor_mean_delta,
        compositor_max_delta,
        copies_decode: COPIES_DECODE,
        copies_composite: compositor.copies(),
        copies_encode: COPIES_ENCODE,
        concurrent_encoder_limit: CONCURRENT_ENCODER_LIMIT,
        decoder_backend: crate::media::decoder_backend().into(),
        compositor_backend: COMPOSITOR_BACKEND.into(),
        encoder_backend: crate::media::encoder_backend(),
        ffmpeg_pinned: false,
        color_space: "rec709_full".into(),
        pcm_peak,
        pcm_rms,
        diagnostics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::VideoFrame;

    #[test]
    fn focus_uv_frames_the_face_and_stays_inside_the_picture() {
        use crate::face::FocusPoint;
        let face = |x: f32, eye_y: f32| {
            Some(FocusPoint {
                x,
                eye_y,
                face_h: 0.3,
            })
        };
        // A 16:9 webcam in a 9:16 frame: a window 0.316 of the width, the full height.
        let (_, _, w, h) = cover_uv(1920, 1080, 1080, 1920);
        assert!((w - 0.3164).abs() < 1e-3 && h == 1.0);
        // No face: the centre crop.
        assert_eq!(
            focus_uv(None, 1920, 1080, 1080, 1920, (0.0, 0.0)),
            cover_uv(1920, 1080, 1080, 1920)
        );
        // Sitting right of centre: the window is centred on the face.
        let (x, y, ..) = focus_uv(face(0.7, 0.4), 1920, 1080, 1080, 1920, (0.0, 0.0));
        assert!((x + w / 2.0 - 0.7).abs() < 1e-6 && y == 0.0);
        // Too near the edge to centre with the whole height: it zooms in just enough, and the
        // face is centred with no empty room beside it.
        let (x, _, zw, zh) = focus_uv(face(0.12, 0.4), 1920, 1080, 1080, 1920, (0.0, 0.0));
        assert!(
            (zw - 0.24).abs() < 1e-5 && (zh - 0.24 / w).abs() < 1e-4,
            "{zw} {zh}"
        );
        assert!(x.abs() < 1e-6 && (x + zw / 2.0 - 0.12).abs() < 1e-5);
        assert!((zw / zh - w / h).abs() < 1e-4, "same shape");
        // At most 1.5x: past that it stops at the picture's edge rather than showing past it.
        let (x, _, zw, _) = focus_uv(face(0.95, 0.4), 1920, 1080, 1080, 1920, (0.0, 0.0));
        assert!((zw - w / MAX_FACE_ZOOM).abs() < 1e-6 && (x - (1.0 - zw)).abs() < 1e-6);
        let (x, ..) = focus_uv(face(0.02, 0.4), 1920, 1080, 1080, 1920, (0.0, 0.0));
        assert_eq!(x, 0.0);
        // Enough room either side: no zoom.
        let (_, _, zw, _) = focus_uv(face(0.3, 0.4), 1920, 1080, 1080, 1920, (0.0, 0.0));
        assert_eq!(zw, w);
        // A wide strip (the camera across the top of a short): eyes a third of the way down.
        let (_, _, sw, sh) = cover_uv(1920, 1080, 1080, 384);
        let (sx, sy, ..) = focus_uv(face(0.5, 0.4), 1920, 1080, 1080, 384, (0.0, 0.0));
        assert!((sw - 1.0).abs() < 1e-6 && sx == 0.0, "no room across");
        assert!((sy - (0.4 - sh / 3.0)).abs() < 1e-6, "{sy}");
        let (_, sy, ..) = focus_uv(face(0.5, 0.95), 1920, 1080, 1080, 384, (0.0, 0.0));
        assert!((sy - (1.0 - sh)).abs() < 1e-6, "kept inside: {sy}");
        // Off to the side in the strip, it zooms in to bring the face to the middle.
        let (sx, _, zw, _) = focus_uv(face(0.35, 0.4), 1920, 1080, 1080, 384, (0.0, 0.0));
        assert!((zw - 0.7).abs() < 1e-5 && sx.abs() < 1e-6);
        // Offsets: with no face they span the whole picture, and they nudge a face's framing
        // without ever leaving the picture.
        let (x, ..) = focus_uv(None, 1920, 1080, 1080, 1920, (-1.0, 0.0));
        assert_eq!(x, 0.0);
        let (x, ..) = focus_uv(None, 1920, 1080, 1080, 1920, (1.0, 0.0));
        assert!((x - (1.0 - w)).abs() < 1e-6);
        let (x, ..) = focus_uv(face(0.5, 0.4), 1920, 1080, 1080, 1920, (0.2, 0.0));
        assert!((x - (0.5 - w / 2.0 + 0.1 * (1.0 - w))).abs() < 1e-6);
        let (x, _, zw, _) = focus_uv(face(0.9, 0.4), 1920, 1080, 1080, 1920, (5.0, 5.0));
        assert!((x - (1.0 - zw)).abs() < 1e-6);
        // A square webcam in a square spot, face in the middle: nothing to move.
        assert_eq!(
            focus_uv(face(0.5, 0.5), 640, 640, 300, 300, (1.0, -1.0)),
            (0.0, 0.0, 1.0, 1.0)
        );
    }

    /// Nearest sampling at 60% scale skipped source column 3 entirely; bilinear keeps it.
    #[test]
    fn bilinear_sampling_keeps_thin_lines_when_scaling_down() {
        let mut frame = VideoFrame::solid(100, 4, 0, 0, 0, 255).unwrap();
        for y in 0..4u32 {
            let i = (y * frame.stride + 3 * 4) as usize;
            frame.data[i..i + 3].copy_from_slice(&[255, 255, 255]);
        }
        // Texel centres return the texel exactly.
        assert_eq!(sample_bilinear(&frame, 3.5 / 100.0, 0.5)[0], 255);
        assert_eq!(sample_bilinear(&frame, 2.5 / 100.0, 0.5)[0], 0);
        // Halfway between two texels is their average.
        assert_eq!(sample_bilinear(&frame, 3.0 / 100.0, 0.5)[0], 128);
        let brightest = (0..60)
            .map(|dx| sample_bilinear(&frame, (dx as f32 + 0.5) / 60.0, 0.5)[0])
            .max()
            .unwrap();
        assert!(brightest >= 64, "thin line vanished: {brightest}");
    }

    #[test]
    fn cpu_composite_crops_screen_uv_and_leaves_webcam() {
        let mut screen = VideoFrame::solid(8, 8, 0, 0, 255, 0).unwrap();
        for y in 0..8u32 {
            for x in 4..8u32 {
                let i = ((y * 8 + x) * 4) as usize;
                screen.data[i] = 255;
                screen.data[i + 1] = 0;
                screen.data[i + 2] = 0;
            }
        }
        let webcam = VideoFrame::solid(8, 8, 0, 255, 0, 0).unwrap();
        let mut scene = Scene {
            width: 8,
            height: 8,
            background: [0.0, 0.0, 0.0, 1.0],
            layers: vec![
                Layer::placed(screen, 0, 0, 8, 8),
                Layer::placed(webcam, 0, 0, 2, 2),
            ],
        };
        scene.layers[0].uv_x = 0.5;
        scene.layers[0].uv_w = 0.5;
        let out = Compositor::composite_cpu(&scene).unwrap();
        let center = ((4 * 8 + 4) * 4) as usize;
        assert!(
            out.data[center] > 200 && out.data[center + 2] < 40,
            "screen UV crop should sample the blue half"
        );
        assert!(
            out.data[1] > 200 && out.data[2] < 40,
            "webcam layer must keep identity UV"
        );
    }

    fn split_frame(width: u32, height: u32, left: [u8; 3], right: [u8; 3]) -> VideoFrame {
        let mut frame = VideoFrame::solid(width, height, left[0], left[1], left[2], 0).unwrap();
        for y in 0..height {
            for x in width / 2..width {
                let i = (y * frame.stride + x * 4) as usize;
                frame.data[i] = right[0];
                frame.data[i + 1] = right[1];
                frame.data[i + 2] = right[2];
            }
        }
        frame
    }

    #[test]
    fn layout_letterboxes_without_stretching() {
        let screen = VideoFrame::solid(16, 8, 0, 0, 255, 0).unwrap();
        let mut landscape = EditLayout::plain();
        landscape.background_type = "solid".into();
        landscape.color_start = "#000000".into();
        landscape.padding_px = 0;
        let fit = Layout::ScreenOnly(crate::layouts::ScreenOnly {
            screen: crate::layouts::ScreenFit::Fit,
        });
        let wide = Scene::from_layout(16, 8, &landscape, &fit, Some(screen.clone()), None).unwrap();
        let screen_layer = wide
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        assert_eq!((screen_layer.width, screen_layer.height), (16, 8));

        let mut portrait = landscape.clone();
        portrait.aspect_ratio = "9:16".into();
        let tall = Scene::from_layout(8, 16, &portrait, &fit, Some(screen), None).unwrap();
        let placed = tall
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        let placed_aspect = placed.width as f32 / placed.height as f32;
        assert!(
            (placed_aspect - 2.0).abs() < 0.05,
            "9:16 canvas must letterbox a 16:9 source, got {placed_aspect}"
        );
        assert_eq!(placed.width, 8);
        assert_eq!(placed.height, 4);
    }

    #[test]
    fn webcam_mirror_flips_only_webcam_pixels() {
        let screen = split_frame(16, 16, [0, 0, 255], [255, 0, 0]);
        let webcam = split_frame(16, 8, [0, 255, 0], [255, 255, 255]);
        let mut layout = EditLayout::plain();
        layout.background_type = "solid".into();
        layout.color_start = "#000000".into();
        layout.padding_px = 0;
        layout.webcam_mirror = true;
        layout.webcam_border_width = 0;
        let top_left = bubble(|b| {
            b.spot = crate::layouts::BubbleSpot::TopLeft;
            b.size_pct = 36.0;
            // Clear of the canvas corner read below, on a canvas this small.
            b.edge_gap_pct = 20.0;
        });
        let scene =
            Scene::from_layout(16, 16, &layout, &top_left, Some(screen), Some(webcam)).unwrap();
        let cam = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap();
        // Mirrored: read right to left (the tiny bubble cuts the middle of the picture).
        assert!(
            cam.uv_w < 0.0 && cam.uv_x > 0.5,
            "uv {} {}",
            cam.uv_x,
            cam.uv_w
        );
        let screen_layer = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        assert_eq!(screen_layer.uv_w, 1.0);
        let out = Compositor::composite_cpu(&scene).unwrap();
        let screen_left = out.data[0];
        assert!(
            out.data[2] > 200 && screen_left < 40,
            "screen left must stay red (unmirrored)"
        );
        let cx = cam.x;
        let cy = cam.y;
        let left = (cy * out.stride + cx * 4) as usize;
        let right = (cy * out.stride + (cx + cam.width - 1) * 4) as usize;
        assert!(
            out.data[left] > 200 && out.data[left + 1] > 200 && out.data[left + 2] > 200,
            "mirrored webcam should put the white half on the left"
        );
        assert!(
            out.data[right + 1] > 200 && out.data[right + 2] < 40,
            "mirrored webcam should put the green half on the right"
        );
    }

    #[test]
    fn styled_solid_background_differs_from_identity() {
        let screen = VideoFrame::solid(8, 8, 0, 0, 255, 0).unwrap();
        let mut identity = EditLayout::plain();
        identity.background_type = "solid".into();
        identity.color_start = "#000000".into();
        identity.padding_px = 2;
        let mut styled = identity.clone();
        styled.color_start = "#ff0000".into();
        let a = Compositor::composite_cpu(
            &Scene::from_layout(
                16,
                16,
                &identity,
                &screen_only(),
                Some(screen.clone()),
                None,
            )
            .unwrap(),
        )
        .unwrap();
        let b = Compositor::composite_cpu(
            &Scene::from_layout(16, 16, &styled, &screen_only(), Some(screen), None).unwrap(),
        )
        .unwrap();
        assert_ne!(a.data[0..4], b.data[0..4], "padding should show background");
        assert!(b.data[2] > 200 && a.data[2] < 40);
    }

    fn pixel(frame: &VideoFrame, x: u32, y: u32) -> [u8; 4] {
        let i = (y * frame.stride + x * 4) as usize;
        [
            frame.data[i],
            frame.data[i + 1],
            frame.data[i + 2],
            frame.data[i + 3],
        ]
    }

    fn full_frame_delta(a: &VideoFrame, b: &VideoFrame) -> (u8, f32) {
        let mut max = 0u8;
        let mut sum = 0u64;
        let mut count = 0u64;
        for y in 0..a.height {
            for x in 0..a.width {
                let i = (y * a.stride + x * 4) as usize;
                for c in 0..3 {
                    let d = a.data[i + c].abs_diff(b.data[i + c]);
                    max = max.max(d);
                    sum += u64::from(d);
                    count += 1;
                }
            }
        }
        (max, sum as f32 / count as f32)
    }

    fn solid_layout() -> EditLayout {
        let mut layout = EditLayout::plain();
        layout.background_type = "solid".into();
        layout.color_start = "#00ff00".into();
        layout.padding_px = 4;
        layout.corner_radius_px = 0;
        layout.shadow_blur_px = 0;
        layout
    }

    /// A bubble layout: the plain one, changed by `change`.
    fn bubble(change: impl FnOnce(&mut crate::layouts::Bubble)) -> Layout {
        let mut bubble = crate::layouts::Bubble::plain();
        change(&mut bubble);
        Layout::Bubble(bubble)
    }

    fn screen_only() -> Layout {
        Layout::ScreenOnly(Default::default())
    }

    /// `from` moving to `to`, `t` of the way, as the evaluator draws it: the screen showing
    /// its crop, the camera its middle.
    fn blended_scene(
        style: &EditLayout,
        from: &Layout,
        to: &Layout,
        t: f32,
        screen: VideoFrame,
        webcam: VideoFrame,
        (width, height): (u32, u32),
    ) -> Scene {
        use crate::layouts::arrange::{arrange, blend, Canvas, Sources};
        let canvas = Canvas {
            width,
            height,
            unit: 1.0,
        };
        let sources = Sources {
            screen: Some((screen.width, screen.height)),
            camera: Some((webcam.width, webcam.height)),
        };
        let parts = blend(
            &arrange(from, style, canvas, sources),
            &arrange(to, style, canvas, sources),
            t,
        );
        let mut scene = Scene::backdrop(width, height, style, None, 1.0).unwrap();
        if let Some(slot) = parts.screen {
            scene.push_screen(screen, &slot, style.screen_crop_uv(), style, 1.0);
        }
        if let Some(slot) = parts.camera {
            let uv = camera_uv((webcam.width, webcam.height), &slot, None, (0.0, 0.0));
            scene.push_camera(webcam, &slot, uv, style, 1.0, 0).unwrap();
        }
        scene
    }

    #[test]
    fn screen_crop_keeps_scale_and_recentres() {
        // Left half red, right half blue; cropping 45% from the left leaves mostly blue.
        let screen = split_frame(32, 16, [0, 0, 255], [255, 0, 0]);
        let mut layout = solid_layout();
        layout.padding_px = 0;
        let full = Scene::from_layout(32, 32, &layout, &screen_only(), Some(screen.clone()), None)
            .unwrap();
        let full = full
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        assert_eq!((full.x, full.y, full.width, full.height), (0, 8, 32, 16));

        layout.screen_crop_left = 45.0;
        let scene = Scene::from_layout(32, 32, &layout, &screen_only(), Some(screen.clone()), None)
            .unwrap();
        let layer = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        assert!((layer.uv_x - 0.45).abs() < 1e-6 && (layer.uv_w - 0.55).abs() < 1e-6);
        // Same scale as uncropped (18 of 32 px kept), centred horizontally.
        assert_eq!(
            (layer.x, layer.y, layer.width, layer.height),
            (7, 8, 18, 16)
        );
        let out = Compositor::composite_cpu(&scene).unwrap();
        let [b, _, r, _] = pixel(&out, 23, 16);
        assert!(b > 200 && r < 40, "right side shows the blue half");
        let [_, _, r, _] = pixel(&out, 7, 16);
        assert!(r > 200, "new left edge shows the red sliver the crop kept");
        assert_eq!(
            pixel(&out, 3, 16)[1],
            255,
            "background shows either side of the centred crop"
        );

        // Cropping right and bottom shrinks the region and centres it both ways.
        layout.screen_crop_left = 0.0;
        layout.screen_crop_right = 25.0;
        layout.screen_crop_bottom = 25.0;
        let scene =
            Scene::from_layout(32, 32, &layout, &screen_only(), Some(screen), None).unwrap();
        let layer = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        assert_eq!(
            (layer.x, layer.y, layer.width, layer.height),
            (4, 10, 24, 12)
        );
    }

    #[test]
    fn screen_scale_shrinks_and_centers_the_screen() {
        let screen = VideoFrame::solid(32, 32, 0, 0, 255, 0).unwrap();
        let mut layout = solid_layout();
        layout.padding_px = 0;
        layout.screen_scale_pct = 50.0;
        let scene =
            Scene::from_layout(32, 32, &layout, &screen_only(), Some(screen), None).unwrap();
        let layer = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        assert_eq!(
            (layer.x, layer.y, layer.width, layer.height),
            (8, 8, 16, 16)
        );
        let out = Compositor::composite_cpu(&scene).unwrap();
        assert_eq!(
            pixel(&out, 2, 2)[1],
            255,
            "background shows around the scaled screen"
        );
        assert_eq!(pixel(&out, 16, 16)[2], 255);
    }

    #[test]
    fn webcam_size_percent_and_roundness_apply() {
        let screen = VideoFrame::solid(32, 32, 0, 0, 255, 0).unwrap();
        let webcam = VideoFrame::solid(16, 16, 255, 0, 0, 0).unwrap();
        let mut layout = solid_layout();
        layout.webcam_mirror = false;
        layout.webcam_border_width = 2;
        let round = bubble(|b| {
            b.size_pct = 50.0;
            b.roundness_pct = 50.0;
        });
        let scene =
            Scene::from_layout(64, 64, &layout, &round, Some(screen), Some(webcam)).unwrap();
        let cam = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap();
        assert_eq!((cam.width, cam.height), (32, 32));
        assert_eq!(cam.clip, ClipMode::RoundedRect);
        assert!((cam.radius_px - 16.0).abs() < 1e-6);
        let ring = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::WebcamBorder)
            .unwrap();
        assert!(
            (ring.radius_px - 18.0).abs() < 1e-6,
            "ring stays concentric"
        );
        let out = Compositor::composite_cpu(&scene).unwrap();
        let (cx, cy) = (cam.x, cam.y);
        assert_ne!(
            pixel(&out, cx, cy)[0],
            255,
            "rounded corner hides the webcam"
        );
        assert_eq!(pixel(&out, cx + 16, cy + 16)[0], 255);
    }

    #[test]
    fn a_torn_border_is_paper_with_a_ragged_edge_round_the_camera() {
        let screen = VideoFrame::solid(32, 32, 0, 0, 255, 0).unwrap();
        let webcam = VideoFrame::solid(16, 16, 255, 0, 0, 0).unwrap();
        let mut layout = solid_layout();
        layout.webcam_mirror = false;
        layout.webcam_border_width = crate::project::layout::MAX_BORDER_WIDTH;
        layout.webcam_border_color = "#22D3EE".into();
        layout.webcam_border_edge = crate::style::BorderEdge::Torn;
        let square = bubble(|b| {
            b.size_pct = 50.0;
            b.roundness_pct = 0.0;
        });
        let scene = Scene::from_layout(
            160,
            160,
            &layout,
            &square,
            Some(screen),
            Some(webcam.clone()),
        )
        .unwrap();
        let cam = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap()
            .clone();
        let paper = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::WebcamBorder)
            .unwrap();
        // Paper needs room: wider than a straight border of the same width.
        let reach = cam.x - paper.x;
        assert!(reach >= 8, "{reach}");
        assert_eq!(paper.clip, ClipMode::None);
        assert!(paper.shadow_opacity == 0.0);
        let out = Compositor::composite_cpu(&scene).unwrap();
        // Paper right outside the camera, the camera inside.
        let [b, g, r, _] = pixel(&out, cam.x - 2, cam.y + cam.height / 2);
        assert!(r < 80 && g > 170 && b > 190, "cyan paper {r} {g} {b}");
        assert_eq!(pixel(&out, cam.x + 4, cam.y + 4)[0], 255);
        // The outer edge is ragged: along the paper's top row some pixels are paper, some not.
        let row: Vec<bool> = (paper.x..paper.x + paper.width)
            .map(|x| pixel(&out, x, paper.y + reach / 3)[1] > 150)
            .collect();
        assert!(row.iter().any(|&p| p) && row.iter().any(|&p| !p));
        // The same every time.
        let tear = |tear| {
            let (size, shape) = ((paper.width, paper.height), (ClipMode::None, 0.0));
            torn_paper([0x22, 0xD3, 0xEE], size, shape, reach, tear)
                .unwrap()
                .data
        };
        assert_eq!(tear(0), paper.frame.data);
        // It moves: another tear a moment later, back to the first after all of them.
        assert_eq!((tear_at(0, 1.0), tear_at(TEAR_HOLD_US, 1.0)), (0, 1));
        assert_eq!(tear_at(TEAR_HOLD_US * TEARS, 1.0), 0);
        // Its hold follows the speed, and still never changes the edge (UI-25).
        assert_eq!(tear_at(TEAR_HOLD_US, 0.5), 0);
        assert_eq!(tear_at(TEAR_HOLD_US * 2, 0.5), 1);
        assert_eq!(tear_at(TEAR_HOLD_US / 2, 2.0), 1);
        assert!((0..100).all(|i| tear_at(i * 50_000, 0.0) == 0));
        assert_eq!(tear_at(50_000, 99.0), tear_at(50_000, MAX_TEAR_SPEED));
        assert_ne!(tear(1), tear(0));
        // Each has a picture of its own on the GPU.
        let slot = CameraSlot {
            rect: crate::layouts::arrange::Rect::of((cam.x, cam.y, cam.width, cam.height)),
            corners: Corners::Round(0.0),
            border: 1.0,
            shadow: 0.0,
            opacity: 1.0,
            punch_in: 1.0,
            bubble: true,
            cutout: 0.0,
        };
        let key = |tear| {
            let uv = (0.0, 0.0, 1.0, 1.0);
            camera_layers(160, 160, webcam.clone(), &slot, uv, &layout, 1.0, tear).unwrap()[0]
                .cache_key
        };
        assert_ne!(key(0), key(1));
    }

    #[test]
    fn torn_paper_follows_the_camera_shape() {
        let alpha = |clip, radius: f32| {
            let paper = torn_paper([90, 230, 240], (200, 200), (clip, radius), 12, 0).unwrap();
            move |x: u32, y: u32| paper.data[((y * 200 + x) * 4 + 3) as usize]
        };
        let square = alpha(ClipMode::None, 0.0);
        assert_eq!(square(14, 14), 255);
        for (clip, radius, corner) in [
            (ClipMode::Circle, 0.0, 25),
            (ClipMode::Squircle, 0.0, 12),
            (ClipMode::RoundedRect, 60.0, 14),
        ] {
            let at = alpha(clip, radius);
            for (x, y) in [
                (corner, corner),
                (199 - corner, corner),
                (corner, 199 - corner),
                (199 - corner, 199 - corner),
            ] {
                assert_eq!(at(x, y), 0, "{clip:?}: no paper in the corner {x},{y}");
            }
            // Paper all round, right up to the camera (12 px in).
            for (x, y) in [(100, 12), (100, 187), (12, 100), (187, 100)] {
                assert!(at(x, y) > 200, "{clip:?} {x},{y}");
            }
            let row: Vec<u8> = (80..120).map(|x| at(x, 5)).collect();
            assert!(
                row.iter().any(|&a| a > 200) && row.iter().any(|&a| a < 60),
                "{clip:?}: ragged {row:?}"
            );
        }
    }

    /// Every camera shape in torn paper, one PNG each, to look at:
    /// `AEROEDITS_TORN_SHEET=<folder>`.
    #[test]
    #[ignore]
    fn torn_paper_sheet() {
        let folder = std::path::PathBuf::from(std::env::var("AEROEDITS_TORN_SHEET").unwrap());
        let mut layout = solid_layout();
        layout.webcam_mirror = false;
        layout.webcam_border_width = crate::project::layout::MAX_BORDER_WIDTH;
        layout.webcam_border_color = "#5EE6F0".into();
        layout.webcam_border_edge = crate::style::BorderEdge::Torn;
        use crate::layouts::CameraShape::*;
        for (name, shape, roundness) in [
            ("square", Square, 0.0),
            ("rounded", Square, 40.0),
            ("rect", Rect, 20.0),
            ("circle", Circle, 0.0),
            ("squircle", Squircle, 0.0),
            ("tall", Tall, 30.0),
        ] {
            let card = bubble(|b| {
                b.shape = shape;
                b.size_pct = 50.0;
                b.roundness_pct = roundness;
            });
            let screen = VideoFrame::solid(32, 32, 40, 50, 45, 0).unwrap();
            let webcam = VideoFrame::solid(640, 360, 120, 60, 150, 0).unwrap();
            let scene =
                Scene::from_layout(720, 720, &layout, &card, Some(screen), Some(webcam)).unwrap();
            let out = Compositor::composite_cpu(&scene).unwrap();
            let rgba: Vec<u8> = out
                .data
                .chunks_exact(4)
                .flat_map(|p| [p[2], p[1], p[0], 255])
                .collect();
            image::save_buffer(
                folder.join(format!("{name}.png")),
                &rgba,
                out.width,
                out.height,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }

    /// The circle bubble and camera-only (at `size_pct`) layouts the move tests blend.
    fn move_layouts(size_pct: f32) -> (EditLayout, Layout, Layout) {
        let mut style = solid_layout();
        style.webcam_border_width = 2;
        style.webcam_shadow = true;
        let circle = bubble(|b| {
            b.shape = crate::layouts::CameraShape::Circle;
            b.size_pct = 30.0;
        });
        let camera = Layout::CameraOnly(crate::layouts::CameraOnly {
            size_pct,
            ..Default::default()
        });
        (style, circle, camera)
    }

    fn move_scene(size_pct: f32, t: f32) -> Scene {
        let (style, circle, camera) = move_layouts(size_pct);
        let screen = VideoFrame::solid(32, 32, 0, 0, 255, 0).unwrap();
        let webcam = VideoFrame::solid(16, 12, 255, 0, 0, 0).unwrap();
        blended_scene(&style, &circle, &camera, t, screen, webcam, (64, 48))
    }

    #[test]
    fn a_move_leaves_the_bubble_at_zero_and_fills_the_canvas_at_one() {
        let (style, circle, _) = move_layouts(100.0);
        let screen = VideoFrame::solid(32, 32, 0, 0, 255, 0).unwrap();
        let webcam = VideoFrame::solid(16, 12, 255, 0, 0, 0).unwrap();
        let plain =
            Scene::from_layout(64, 48, &style, &circle, Some(screen), Some(webcam)).unwrap();
        assert_eq!(move_scene(100.0, 0.0), plain);

        let full = move_scene(100.0, 1.0);
        let cam = full
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap();
        assert_eq!((cam.x, cam.y, cam.width, cam.height), (0, 0, 64, 48));
        assert_eq!(cam.clip, ClipMode::None);
        assert_eq!(cam.shadow_opacity, 0.0);
        // Cover crop of a 4:3 source into a 4:3 canvas uses the whole frame, mirrored.
        assert!((cam.uv_x - 1.0).abs() < 1e-6 && (cam.uv_w + 1.0).abs() < 1e-6);
        assert!(
            !full
                .layers
                .iter()
                .any(|l| l.role == LayerRole::WebcamBorder),
            "the border is gone"
        );
        assert!(
            !full.layers.iter().any(|l| l.role == LayerRole::Screen),
            "the screen is covered and dropped"
        );
        let out = Compositor::composite_cpu(&full).unwrap();
        assert_eq!(pixel(&out, 0, 0)[0], 255, "webcam covers the corner");
        assert_eq!(pixel(&out, 32, 24)[0], 255, "webcam covers the screen");
    }

    #[test]
    fn a_move_interpolates_size_position_and_radius() {
        let start = move_scene(80.0, 0.0)
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap()
            .clone();
        let mut previous = (start.width, start.x);
        for step in 1..=10 {
            let scene = move_scene(80.0, step as f32 / 10.0);
            let cam = scene
                .layers
                .iter()
                .find(|l| l.role == LayerRole::Webcam)
                .unwrap();
            assert!(cam.width >= previous.0, "grows monotonically");
            assert!(cam.radius_px <= cam.width.min(cam.height) as f32 / 2.0 + 1e-3);
            previous = (cam.width, cam.x);
        }
        let focused = move_scene(80.0, 1.0);
        let cam = focused
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap();
        // 80% of 64x48, centred.
        assert_eq!((cam.x, cam.y, cam.width, cam.height), (6, 5, 51, 38));
        // The circle opens up as a rounded rectangle on the first frame.
        let first = move_scene(80.0, 0.01);
        let cam = first
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap();
        assert_eq!(cam.clip, ClipMode::RoundedRect);
        assert!((cam.radius_px - cam.width.min(cam.height) as f32 / 2.0).abs() < 1.0);
    }

    #[test]
    fn preset_background_renders_without_an_asset() {
        let mut layout = solid_layout();
        layout.background_type = "preset".into();
        layout.background_preset = "sunset".into();
        let scene = Scene::from_layout(48, 27, &layout, &screen_only(), None, None).unwrap();
        assert_eq!(scene.layers[0].role, LayerRole::Background);
        let out = Compositor::composite_cpu(&scene).unwrap();
        assert_ne!(
            pixel(&out, 2, 2),
            pixel(&out, 45, 24),
            "preset is not a flat fill"
        );
        assert!(preset_frame(8, 8, "plaid").is_err());
    }

    #[test]
    fn pixel_values_scale_with_canvas_size() {
        let screen = VideoFrame::solid(16, 9, 0, 0, 255, 0).unwrap();
        let mut layout = solid_layout();
        layout.padding_px = 54;
        let small = Scene::from_layout_scaled(
            640,
            360,
            &layout,
            &screen_only(),
            Some(screen.clone()),
            None,
            None,
            layout_px_unit(640, 360),
        )
        .unwrap();
        let large = Scene::from_layout_scaled(
            1920,
            1080,
            &layout,
            &screen_only(),
            Some(screen),
            None,
            None,
            layout_px_unit(1920, 1080),
        )
        .unwrap();
        let s = small
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        let l = large
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        assert_eq!(s.y, 18);
        assert_eq!(l.y, 54);
        assert_eq!(s.width * 3, l.width);
    }

    #[test]
    fn zoom_stays_inside_the_crop() {
        let crop = (0.2, 0.1, 0.6, 0.8);
        assert_eq!(zoom_within_crop(crop, (0.0, 0.0, 1.0, 1.0)), crop);
        // A 2x zoom near the top-left corner of the full frame clamps to the crop's corner.
        let (x, y, w, h) = zoom_within_crop(crop, (0.0, 0.0, 0.5, 0.5));
        assert!((x - 0.2).abs() < 1e-6 && (y - 0.1).abs() < 1e-6);
        assert!((w - 0.3).abs() < 1e-6 && (h - 0.4).abs() < 1e-6);
        // A zoom centered inside the crop keeps its center.
        let (x, _, w, _) = zoom_within_crop(crop, (0.25, 0.25, 0.5, 0.5));
        assert!((x + w * 0.5 - 0.5).abs() < 1e-6);
    }

    #[test]
    fn rounded_rect_reveals_background_in_screen_corners() {
        let screen = VideoFrame::solid(24, 24, 0, 0, 255, 0).unwrap();
        let mut layout = solid_layout();
        layout.corner_radius_px = 12;
        let scene =
            Scene::from_layout(32, 32, &layout, &screen_only(), Some(screen), None).unwrap();
        let out = Compositor::composite_cpu(&scene).unwrap();
        let corner = pixel(&out, 4, 4);
        assert!(
            corner[1] > 200 && corner[2] < 40,
            "rounded clip must show green background in the screen AABB corner, got {corner:?}"
        );
        let center = pixel(&out, 16, 16);
        assert!(
            center[2] > 200 && center[1] < 40,
            "screen interior stays red"
        );
    }

    #[test]
    fn circle_and_squircle_clip_webcam_only() {
        let screen = VideoFrame::solid(32, 32, 0, 0, 255, 0).unwrap();
        let webcam = VideoFrame::solid(16, 16, 0, 255, 0, 0).unwrap();
        let mut layout = solid_layout();
        layout.padding_px = 0;
        layout.webcam_border_width = 0;
        layout.webcam_mirror = false;
        let shaped = |shape| {
            bubble(|b| {
                b.shape = shape;
                b.spot = crate::layouts::BubbleSpot::TopLeft;
                b.size_pct = 36.0;
            })
        };
        let circle = shaped(crate::layouts::CameraShape::Circle);
        let scene = Scene::from_layout(
            32,
            32,
            &layout,
            &circle,
            Some(screen.clone()),
            Some(webcam.clone()),
        )
        .unwrap();
        let cam = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap();
        assert_eq!(cam.clip, ClipMode::Circle);
        assert_eq!(cam.width, cam.height);
        let out = Compositor::composite_cpu(&scene).unwrap();
        let cam_corner = pixel(&out, cam.x, cam.y);
        assert!(
            cam_corner[2] > 200 && cam_corner[1] < 40,
            "circle clip must not cover the webcam AABB corner, got {cam_corner:?}"
        );
        let cx = cam.x + cam.width / 2;
        let cy = cam.y + cam.height / 2;
        let cam_center = pixel(&out, cx, cy);
        assert!(
            cam_center[1] > 200 && cam_center[2] < 40,
            "circle interior is webcam"
        );
        let screen_far = pixel(&out, 30, 30);
        assert!(screen_far[2] > 200, "screen layer is not circle-clipped");

        let squircle = Scene::from_layout(
            32,
            32,
            &layout,
            &shaped(crate::layouts::CameraShape::Squircle),
            Some(screen),
            Some(webcam),
        )
        .unwrap();
        let cam = squircle
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap();
        assert_eq!(cam.clip, ClipMode::Squircle);
        let out = Compositor::composite_cpu(&squircle).unwrap();
        let cam_corner = pixel(&out, cam.x, cam.y);
        assert!(
            cam_corner[2] > 200 && cam_corner[1] < 40,
            "squircle clip must drop the webcam AABB corner"
        );
    }

    #[test]
    fn circle_webcam_cover_crops_nonsquare_source() {
        let screen = VideoFrame::solid(32, 32, 0, 0, 255, 0).unwrap();
        let webcam = VideoFrame::solid(32, 16, 0, 255, 0, 0).unwrap();
        let mut layout = solid_layout();
        layout.padding_px = 0;
        layout.webcam_border_width = 0;
        layout.webcam_mirror = false;
        let circle = bubble(|b| {
            b.shape = crate::layouts::CameraShape::Circle;
            b.spot = crate::layouts::BubbleSpot::TopLeft;
            b.size_pct = 36.0;
        });
        let scene =
            Scene::from_layout(32, 32, &layout, &circle, Some(screen), Some(webcam)).unwrap();
        let cam = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Webcam)
            .unwrap();
        assert_eq!(cam.width, cam.height);
        assert!(
            (cam.uv_w - 0.5).abs() < 0.05 && (cam.uv_x - 0.25).abs() < 0.05 && cam.uv_h == 1.0,
            "16:9 source in a square bubble must cover-crop, got uv=({}, {}, {}, {})",
            cam.uv_x,
            cam.uv_y,
            cam.uv_w,
            cam.uv_h
        );
    }

    #[test]
    fn shadow_does_not_punch_a_hole_in_background() {
        let screen = VideoFrame::solid(16, 16, 0, 0, 255, 0).unwrap();
        let mut layout = solid_layout();
        layout.padding_px = 8;
        layout.corner_radius_px = 6;
        layout.shadow_blur_px = 8;
        layout.shadow_opacity = 0.8;
        let scene =
            Scene::from_layout(32, 32, &layout, &screen_only(), Some(screen), None).unwrap();
        let screen_layer = scene
            .layers
            .iter()
            .find(|l| l.role == LayerRole::Screen)
            .unwrap();
        let out = Compositor::composite_cpu(&scene).unwrap();
        let interior = pixel(
            &out,
            screen_layer.x + screen_layer.width / 2,
            screen_layer.y + screen_layer.height / 2,
        );
        assert!(
            interior[2] > 200 && interior[1] < 40,
            "opaque screen must cover its own shadow"
        );
        let below = pixel(
            &out,
            screen_layer.x + screen_layer.width / 2,
            (screen_layer.y + screen_layer.height).min(31),
        );
        assert!(
            below[1] > 20 && below[1] < 240 && below[2] < 80,
            "drop shadow should darken green padding, not replace it with a hole, got {below:?}"
        );
        let far = pixel(&out, 1, 1);
        assert!(
            far[1] > 200 && far[2] < 40,
            "background far from the screen must stay green"
        );
        let clip_corner = pixel(&out, screen_layer.x, screen_layer.y);
        assert!(
            clip_corner[1] > 0,
            "rounded corner must keep background (possibly shadowed), not a punched hole"
        );
    }

    #[test]
    fn wallpaper_decodes_project_asset_and_rejects_url() {
        let dir = tempfile::tempdir().unwrap();
        let assets = dir.path().join("assets");
        std::fs::create_dir_all(&assets).unwrap();
        let relative = "assets/wallpaper-test.png";
        let mut img = image::RgbaImage::new(8, 8);
        for p in img.pixels_mut() {
            *p = image::Rgba([255, 0, 255, 255]);
        }
        img.save(dir.path().join(relative)).unwrap();
        let mut layout = solid_layout();
        layout.background_type = "wallpaper".into();
        layout.wallpaper_asset = Some(relative.into());
        layout.color_start = "#00ff00".into();
        layout.padding_px = 4;
        let paper = load_wallpaper_frame(dir.path(), &layout, 16, 16)
            .unwrap()
            .expect("decoded wallpaper");
        let screen = VideoFrame::solid(8, 8, 0, 0, 255, 0).unwrap();
        let scene = Scene::from_layout_with_wallpaper(
            16,
            16,
            &layout,
            &screen_only(),
            Some(screen),
            None,
            Some(paper),
        )
        .unwrap();
        let out = Compositor::composite_cpu(&scene).unwrap();
        let pad = pixel(&out, 0, 0);
        assert!(
            pad[0] > 200 && pad[2] > 200 && pad[1] < 40,
            "padding must blit the magenta wallpaper, not the green clear color, got {pad:?}"
        );

        let mut url = layout.clone();
        url.wallpaper_asset = Some("https://example.com/bg.png".into());
        assert!(load_wallpaper_frame(dir.path(), &url, 16, 16)
            .unwrap_err()
            .contains("URL"));
    }

    /// The in-app media check: compositor vs CPU, and an encode/decode round trip.
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter and FFmpeg; run with --ignored on a machine that has them"
    )]
    fn gpu_media_parity_report_matches() {
        let dir = tempfile::tempdir().unwrap();
        let report = run_parity(dir.path(), &crate::media::EncoderGate::new()).unwrap();
        assert!(report.matched, "parity failed: {:?}", report.diagnostics);
        crate::media::release_decoders();
    }

    /// Textures are kept between frames: a new screen picture, a new canvas size and a new
    /// background key must all show up, and an unchanged key may skip the upload.
    /// The preview beside an export: two compositors at once each get their own frames, and
    /// how long a 1080p frame takes each (printed).
    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_two_compositors_at_once_keep_their_own_frames() {
        let run = |level: u8, frames: u32| {
            let compositor = Compositor::new().unwrap();
            let scene = |shade: u8| Scene {
                width: 1920,
                height: 1080,
                background: [0.0, 0.0, 0.0, 1.0],
                layers: vec![Layer::placed(
                    VideoFrame::solid(1920, 1080, shade, shade, shade, 255).unwrap(),
                    0,
                    0,
                    1920,
                    1080,
                )],
            };
            let scenes = [scene(level), scene(level + 20)];
            let started = std::time::Instant::now();
            for i in 0..frames as usize {
                let frame = compositor.composite(&scenes[i % 2]).unwrap();
                let middle = frame.data[(540 * frame.stride + 960 * 4) as usize];
                assert!(middle.abs_diff(level + 20 * (i % 2) as u8) <= 2);
            }
            started.elapsed().as_secs_f64() * 1000.0 / f64::from(frames)
        };
        let alone = run(40, 30);
        let both = std::thread::scope(|s| {
            let other = s.spawn(|| run(150, 30));
            (run(40, 30), other.join().unwrap())
        });
        eprintln!("1080p frame: {alone:.1} ms alone, {both:.1?} ms two at once");
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_reused_textures_never_show_a_stale_frame() {
        let compositor = Compositor::new().unwrap();
        let scene = |size: u32, background: u8, key: u64, screen: u8| {
            let paper =
                VideoFrame::solid(size, size, background, background, background, 0).unwrap();
            let mut paper = Layer::placed(paper, 0, 0, size, size).with_role(LayerRole::Background);
            paper.cache_key = Some(key);
            let shot = VideoFrame::solid(8, 8, screen, screen, screen, 0).unwrap();
            Scene {
                width: size,
                height: size,
                background: [0.0, 0.0, 0.0, 1.0],
                layers: vec![paper, Layer::placed(shot, 0, 0, size / 2, size / 2)],
            }
        };
        let level =
            |frame: &VideoFrame, x: u32, y: u32| frame.data[(y * frame.stride + x * 4) as usize];
        let first = compositor.composite(&scene(32, 40, 1, 200)).unwrap();
        assert!(level(&first, 4, 4).abs_diff(200) <= 2);
        assert!(level(&first, 28, 28).abs_diff(40) <= 2);
        // Same key: the background is not uploaded again, the screen is.
        let second = compositor.composite(&scene(32, 40, 1, 90)).unwrap();
        assert!(level(&second, 4, 4).abs_diff(90) <= 2);
        assert!(level(&second, 28, 28).abs_diff(40) <= 2);
        // A new key uploads the new background.
        let third = compositor.composite(&scene(32, 160, 2, 90)).unwrap();
        assert!(level(&third, 28, 28).abs_diff(160) <= 2);
        // A new canvas size gets a new target and readback buffer.
        let fourth = compositor.composite(&scene(48, 160, 2, 10)).unwrap();
        assert_eq!((fourth.width, fourth.height), (48, 48));
        assert!(level(&fourth, 4, 4).abs_diff(10) <= 2);
        assert!(level(&fourth, 44, 44).abs_diff(160) <= 2);
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_clip_shadow_wallpaper_within_tolerance() {
        let compositor = match Compositor::new() {
            Ok(c) => c,
            Err(err) => panic!("A1 GPU compositor required for contract tests: {err}"),
        };
        let screen = VideoFrame::solid(24, 24, 0, 0, 255, 0).unwrap();
        let webcam = VideoFrame::solid(16, 16, 32, 200, 48, 0).unwrap();
        let mut layout = solid_layout();
        layout.corner_radius_px = 8;
        layout.shadow_blur_px = 6;
        layout.shadow_opacity = 0.6;
        layout.webcam_border_width = 0;
        layout.webcam_shadow = true;
        layout.webcam_mirror = false;
        let paper = VideoFrame::solid(16, 8, 180, 40, 40, 0).unwrap();
        layout.background_type = "wallpaper".into();
        layout.wallpaper_asset = Some("assets/unused.png".into());
        let circle = bubble(|b| {
            b.shape = crate::layouts::CameraShape::Circle;
            b.size_pct = 28.0;
        });
        let scene = Scene::from_layout_with_wallpaper(
            32,
            32,
            &layout,
            &circle,
            Some(screen),
            Some(webcam),
            Some(paper),
        )
        .unwrap();
        let cpu = Compositor::composite_cpu(&scene).unwrap();
        let gpu = compositor.composite(&scene).unwrap();
        let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
        assert!(
            mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE,
            "GPU vs CPU mean {mean} max {max}"
        );
        assert!(
            max <= crate::media::COMPOSITOR_MAX_TOLERANCE,
            "GPU vs CPU max {max} mean {mean}"
        );
        let (full_max, full_mean) = full_frame_delta(&gpu, &cpu);
        assert!(
            full_mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE + 2.0,
            "full-frame GPU vs CPU mean {full_mean} max {full_max}"
        );
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_crop_scale_roundness_preset_within_tolerance() {
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        let screen = split_frame(48, 24, [0, 0, 255], [255, 0, 0]);
        let webcam = VideoFrame::solid(16, 12, 32, 200, 48, 0).unwrap();
        let mut layout = solid_layout();
        layout.background_type = "preset".into();
        layout.background_preset = "ocean".into();
        layout.screen_crop_left = 20.0;
        layout.screen_crop_top = 10.0;
        layout.screen_scale_pct = 80.0;
        layout.corner_radius_px = 6;
        layout.webcam_mirror = false;
        layout.webcam_border_width = 2;
        let round = bubble(|b| {
            b.size_pct = 40.0;
            b.roundness_pct = 30.0;
        });
        let scene =
            Scene::from_layout(48, 32, &layout, &round, Some(screen), Some(webcam)).unwrap();
        let cpu = Compositor::composite_cpu(&scene).unwrap();
        let gpu = compositor.composite(&scene).unwrap();
        let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
        assert!(
            mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE
                && max <= crate::media::COMPOSITOR_MAX_TOLERANCE,
            "GPU vs CPU mean {mean} max {max}"
        );
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_moves_mid_transition_within_tolerance() {
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        let screen = VideoFrame::solid(32, 32, 0, 0, 255, 0).unwrap();
        let webcam = VideoFrame::solid(16, 12, 255, 0, 0, 0).unwrap();
        let (style, circle, camera) = move_layouts(90.0);
        let side = Layout::SideBySide(crate::layouts::SideBySide {
            overlap: true,
            ..Default::default()
        });
        for (from, to) in [(&circle, &camera), (&circle, &side), (&side, &camera)] {
            let scene = blended_scene(
                &style,
                from,
                to,
                0.5,
                screen.clone(),
                webcam.clone(),
                (64, 48),
            );
            let cpu = Compositor::composite_cpu(&scene).unwrap();
            let gpu = compositor.composite(&scene).unwrap();
            let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
            assert!(
                mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE
                    && max <= crate::media::COMPOSITOR_MAX_TOLERANCE,
                "GPU vs CPU mean {mean} max {max}"
            );
        }
    }

    /// A screen with fine stripes (text-like detail), placed half-size and zoomed 2x.
    fn effects_scene() -> Scene {
        let mut stripes = VideoFrame::solid(64, 32, 255, 255, 255, 0).unwrap();
        let mut data = stripes.data.clone().into_vec();
        for y in 0..32u32 {
            for x in 0..64u32 {
                if (x / 2 + y / 3) % 2 == 0 {
                    let i = (y * stripes.stride + x * 4) as usize;
                    data[i..i + 3].copy_from_slice(&[20, 30, 40]);
                }
            }
        }
        stripes.data = crate::media::PixelBuffer::from(data);
        let mut scene = Scene {
            width: 64,
            height: 48,
            background: [0.2, 0.2, 0.2, 1.0],
            layers: Vec::new(),
        };
        let mut screen = Layer::placed(stripes, 0, 8, 64, 32);
        (screen.uv_x, screen.uv_y, screen.uv_w, screen.uv_h) = (0.25, 0.25, 0.5, 0.5);
        scene.layers.push(screen);
        scene
    }

    /// Light words on a white page: the page is dark behind them, untouched away from them,
    /// and the camera beside them is never touched.
    #[test]
    fn a_word_shade_darkens_the_page_and_stops_at_the_camera() {
        let mut scene = Scene {
            width: 200,
            height: 100,
            background: [0.0, 0.0, 0.0, 1.0],
            layers: vec![Layer::placed(
                VideoFrame::solid(64, 32, 255, 255, 255, 0).unwrap(),
                0,
                0,
                200,
                100,
            )
            .with_clip(ClipMode::RoundedRect, 6.0)],
        };
        scene.layers.push(
            Layer::placed(
                VideoFrame::solid(8, 8, 200, 100, 50, 0).unwrap(),
                142,
                0,
                50,
                100,
            )
            .with_role(LayerRole::Webcam),
        );
        let bare = Compositor::composite_cpu(&scene).unwrap();
        scene.push_word_shade((60, 60, 80, 16), 1.0).unwrap();
        let shaded = Compositor::composite_cpu(&scene).unwrap();
        let red = |f: &VideoFrame, x: u32, y: u32| f.data[(y * f.stride + x * 4 + 2) as usize];
        assert!(red(&shaded, 100, 68) < 120, "{}", red(&shaded, 100, 68));
        for (x, y) in [(100, 20), (20, 68), (143, 68), (170, 68)] {
            assert_eq!(red(&shaded, x, y), red(&bare, x, y), "{x},{y}");
        }
        // Words that lie on the camera get no shade.
        let layers = scene.layers.len();
        scene.push_word_shade((120, 60, 60, 16), 1.0).unwrap();
        assert_eq!(scene.layers.len(), layers);
    }

    #[test]
    fn a_blur_behind_covers_the_screen_under_the_graphic_and_keeps_a_round_camera_whole() {
        let mut scene = effects_scene();
        let camera = VideoFrame::solid(8, 8, 200, 100, 50, 0).unwrap();
        scene.layers.push(
            Layer::placed(camera, 48, 0, 16, 16)
                .with_role(LayerRole::Webcam)
                .with_clip(ClipMode::Circle, 0.0),
        );
        // The left half of the canvas: half the screen and none of the camera.
        scene.push_blur_behind((0, 0, 32, 48), 0.5, 1.0).unwrap();
        assert_eq!(scene.layers.len(), 3);
        let blur = scene.layers.last().unwrap();
        assert_eq!((blur.x, blur.y, blur.width, blur.height), (0, 8, 32, 32));
        assert_eq!(blur.shares, Some(0));
        assert!((blur.uv_x - 0.25).abs() < 1e-6 && (blur.uv_w - 0.25).abs() < 1e-6);
        assert!(matches!(blur.effect, LayerEffect::Blur { .. }));
        // Part of the camera is under it: a round camera isn't cut square.
        let mut part = effects_scene();
        part.layers.push(scene.layers[1].clone());
        part.push_blur_behind((40, 0, 24, 8), 0.5, 1.0).unwrap();
        assert_eq!(part.layers.len(), 2);
        // All of it is: blurred whole, still round.
        part.push_blur_behind((0, 0, 64, 48), 0.5, 0.5).unwrap();
        let round = part.layers.last().unwrap();
        assert_eq!(
            (round.clip, round.shares, round.opacity),
            (ClipMode::Circle, Some(1), 0.5)
        );
        // Nothing when it hasn't eased in.
        let count = part.layers.len();
        part.push_blur_behind((0, 0, 64, 48), 0.5, 0.0).unwrap();
        assert_eq!(part.layers.len(), count);
    }

    #[test]
    fn a_blur_covers_its_box_on_the_screen_and_flattens_detail() {
        use crate::effects::EffectKind;
        let mut scene = effects_scene();
        // The middle of the picture: [0.4, 0.6] across is canvas x 19.2..44.8.
        scene
            .push_screen_effect(EffectKind::Blur, [0.4, 0.4, 0.2, 0.2], 1.0, 1.0, 1.0)
            .unwrap();
        let blur = scene.layers.last().unwrap();
        assert_eq!((blur.x, blur.width), (19, 26));
        assert_eq!(blur.shares, Some(0));
        let before = Compositor::composite_cpu(&effects_scene()).unwrap();
        let after = Compositor::composite_cpu(&scene).unwrap();
        let spread = |f: &VideoFrame| {
            let row = 24 * f.stride as usize;
            let values: Vec<u8> = (22..42).map(|x| f.data[row + x * 4]).collect();
            values.iter().max().unwrap() - values.iter().min().unwrap()
        };
        assert!(spread(&before) > 150, "the stripes show before");
        assert!(
            spread(&after) < 60,
            "the blur flattens them: {}",
            spread(&after)
        );
        // Outside the box the screen is as it was.
        let i = (24 * after.stride + 4 * 4) as usize;
        assert_eq!(after.data[i..i + 3], before.data[i..i + 3]);
    }

    #[test]
    fn a_spotlight_dims_around_its_box_and_a_box_off_screen_draws_nothing() {
        use crate::effects::EffectKind;
        let mut scene = effects_scene();
        scene
            .push_screen_effect(EffectKind::Spotlight, [0.4, 0.4, 0.2, 0.2], 0.6, 1.0, 0.5)
            .unwrap();
        let lit = Compositor::composite_cpu(&scene).unwrap();
        let plain = Compositor::composite_cpu(&effects_scene()).unwrap();
        let at = |f: &VideoFrame, x: u32, y: u32| f.data[(y * f.stride + x * 4) as usize + 1];
        assert_eq!(at(&lit, 32, 24), at(&plain, 32, 24), "the hole is bright");
        assert!(at(&lit, 2, 10) < at(&plain, 2, 10), "the rest dims");
        let mut off = effects_scene();
        // Zoomed in on the middle half, the picture's corner isn't on the canvas.
        off.push_screen_effect(EffectKind::Blur, [0.0, 0.0, 0.1, 0.1], 1.0, 1.0, 1.0)
            .unwrap();
        assert_eq!(off.layers.len(), 1);
    }

    /// A grey 320x180 screen filling the canvas, spotlit on its middle with a freeze's arrow
    /// `weight` of the way in (HYP-6).
    fn arrow_scene(weight: f32) -> Scene {
        use crate::effects::EffectKind;
        let grey = VideoFrame::solid(64, 36, 128, 128, 128, 0).unwrap();
        let mut scene = Scene {
            width: 320,
            height: 180,
            background: [0.0, 0.0, 0.0, 1.0],
            layers: vec![Layer::placed(grey, 0, 0, 320, 180)],
        };
        let area = [0.4, 0.4, 0.2, 0.2];
        scene
            .push_screen_effect(EffectKind::Spotlight, area, 0.6, weight, 1.0)
            .unwrap();
        scene
            .push_arrow(area, crate::effects::ARROW_YELLOW, weight, 1.0)
            .unwrap();
        scene
    }

    #[test]
    fn a_freeze_arrow_points_at_its_box_from_the_most_room() {
        let sc = arrow_scene(1.0);
        let frame = Compositor::composite_cpu(&sc).unwrap();
        // BGRA at canvas (x, y).
        let at = |f: &VideoFrame, x: u32, y: u32| {
            let i = (y * f.stride + x * 4) as usize;
            [f.data[i], f.data[i + 1], f.data[i + 2]]
        };
        let yellow = |p: [u8; 3]| p[2] > 200 && p[1] > 170 && p[0] < 90;
        // The box (128..192 x 72..108) has most room right and below: the tip sits 14 px off
        // its lower right corner, the shaft runs down and right from there.
        let (tip_x, tip_y) = (206.0f32, 122.0f32);
        let along = |t: f32| ((tip_x + t * 0.707) as u32, (tip_y + t * 0.707) as u32);
        for t in [8.0, 30.0, 60.0] {
            let (x, y) = along(t);
            assert!(
                yellow(at(&frame, x, y)),
                "yellow {t} px back: {:?}",
                at(&frame, x, y)
            );
        }
        // Across the shaft, past its 14 px half-width, the outline is dark.
        let (x, y) = along(60.0);
        let edge = at(
            &frame,
            (x as f32 + 16.0 * 0.707) as u32,
            (y as f32 - 16.0 * 0.707) as u32,
        );
        assert!(edge.iter().all(|&v| v < 40), "outline {edge:?}");
        // The box itself stays as the spotlight left it; up and left of it nothing is drawn.
        assert_eq!(at(&frame, 160, 90), [128, 128, 128]);
        assert!(!yellow(at(&frame, 100, 50)));
        // Half in, it is fainter and further back.
        let half = Compositor::composite_cpu(&arrow_scene(0.5)).unwrap();
        let (x, y) = along(8.0);
        assert!(!yellow(at(&half, x, y)));
        // Nothing when the box isn't on screen.
        let mut off = effects_scene();
        off.push_arrow([0.0, 0.0, 0.1, 0.1], [255, 0, 0], 1.0, 1.0)
            .unwrap();
        assert_eq!(off.layers.len(), 1);
    }

    /// A camera of vertical stripes over the whole canvas (red on the left, blue on the
    /// right) whose matte says the left half is the person, over a green backdrop.
    fn backdrop_scene(backdrop: crate::style::CameraBackdrop) -> Scene {
        backdrop_scene_at(backdrop, 1.0)
    }

    fn backdrop_scene_at(backdrop: crate::style::CameraBackdrop, strength: f32) -> Scene {
        let side = crate::face::matte::SIZE;
        let mut camera = VideoFrame::solid(32, 16, 0, 0, 0, 0).unwrap();
        for y in 0..16u32 {
            for x in 0..32u32 {
                let i = (y * camera.stride + x * 4) as usize;
                let stripe = if (x / 2) % 2 == 0 { 255 } else { 0 };
                // BGRA: left half red stripes, right half blue stripes.
                camera.data[i..i + 4].copy_from_slice(&if x < 16 {
                    [0, 0, stripe, 255]
                } else {
                    [stripe, 0, 0, 255]
                });
            }
        }
        let mut scene = Scene {
            width: 64,
            height: 32,
            background: [0.0, 1.0, 0.0, 1.0],
            layers: vec![Layer::placed(camera, 0, 0, 64, 32).with_role(LayerRole::Webcam)],
        };
        let matte: Vec<u8> = (0..side * side)
            .map(|i| if i % side < side / 2 { 255 } else { 0 })
            .collect();
        scene
            .camera_backdrop(backdrop, "#FFFFFF", std::sync::Arc::new(matte), strength)
            .unwrap();
        scene
    }

    /// A grey-ramp camera over a green screen, graded warmer, brighter and through a LUT that
    /// swaps red and blue.
    fn graded_scene(backdrop: Option<crate::style::CameraBackdrop>) -> Scene {
        let mut scene = match backdrop {
            Some(backdrop) => backdrop_scene(backdrop),
            None => {
                let mut camera = VideoFrame::solid(32, 16, 0, 0, 0, 0).unwrap();
                for y in 0..16u32 {
                    for x in 0..32u32 {
                        let i = (y * camera.stride + x * 4) as usize;
                        let v = (x * 8) as u8;
                        camera.data[i..i + 4].copy_from_slice(&[v / 2, v, v, 255]);
                    }
                }
                Scene {
                    width: 64,
                    height: 32,
                    background: [0.0, 1.0, 0.0, 1.0],
                    layers: vec![
                        Layer::placed(
                            VideoFrame::solid(64, 32, 0, 200, 0, 255).unwrap(),
                            0,
                            0,
                            64,
                            32,
                        ),
                        Layer::placed(camera, 16, 8, 32, 16).with_role(LayerRole::Webcam),
                    ],
                }
            }
        };
        let swap = grade::parse_cube(
            "LUT_3D_SIZE 2\n0 0 0\n0 0 1\n0 1 0\n0 1 1\n1 0 0\n1 0 1\n1 1 0\n1 1 1\n",
        )
        .unwrap();
        let look = crate::style::Grade {
            exposure: 0.5,
            warmth: 0.6,
            tint: 0.4,
            contrast: 0.2,
            saturation: 0.3,
            lut: "swap.cube".into(),
            lut_amount: 0.7,
        };
        scene.grade_camera(std::sync::Arc::new(
            grade::bake(&look, Some(&swap)).unwrap(),
        ));
        scene
    }

    #[test]
    fn a_graded_camera_changes_colour_and_the_screen_under_it_does_not() {
        let plain = {
            let mut scene = graded_scene(None);
            scene.layers[1].grade = None;
            Compositor::composite_cpu(&scene).unwrap()
        };
        let graded = Compositor::composite_cpu(&graded_scene(None)).unwrap();
        // The screen around the camera is untouched; the camera's grey ramp changed.
        assert_eq!(pixel(&plain, 2, 2), pixel(&graded, 2, 2));
        let (a, b) = (pixel(&plain, 40, 16), pixel(&graded, 40, 16));
        assert_ne!(a, b);
        // Its red was mostly swapped into blue: blue rises over red where it was below it.
        assert!(b[0] > b[2], "graded BGRA {b:?} from {a:?}");
    }

    /// A dark screen with `kind` on it under a camera, the screen a stop brighter.
    fn brighter_screen_scene(kind: crate::effects::EffectKind) -> Scene {
        let mut scene = effects_scene();
        scene.layers[0].role = LayerRole::Screen;
        scene
            .push_screen_effect(kind, [0.4, 0.4, 0.2, 0.2], 0.6, 1.0, 0.5)
            .unwrap();
        let look = crate::style::Grade {
            exposure: 1.0,
            ..Default::default()
        };
        scene.grade_screen(std::sync::Arc::new(grade::bake(&look, None).unwrap()));
        let camera = VideoFrame::solid(16, 16, 60, 60, 60, 255).unwrap();
        scene
            .layers
            .push(Layer::placed(camera, 0, 0, 8, 8).with_role(LayerRole::Webcam));
        scene
    }

    #[test]
    fn a_brighter_screen_takes_its_blur_and_lens_along_and_leaves_the_camera() {
        use crate::effects::EffectKind;
        for kind in [EffectKind::Blur, EffectKind::Magnify] {
            let scene = brighter_screen_scene(kind);
            for layer in &scene.layers {
                let of_screen = layer.role == LayerRole::Screen || layer.shares.is_some();
                assert_eq!(
                    layer.grade.is_some(),
                    of_screen,
                    "{kind:?} {:?}",
                    layer.role
                );
            }
            let mut plain = scene.clone();
            plain.layers.iter_mut().for_each(|l| l.grade = None);
            let (a, b) = (
                Compositor::composite_cpu(&plain).unwrap(),
                Compositor::composite_cpu(&scene).unwrap(),
            );
            let light = |f: &VideoFrame, x, y| {
                let p = pixel(f, x, y);
                p[0] as u32 + p[1] as u32 + p[2] as u32
            };
            assert_eq!(pixel(&a, 3, 3), pixel(&b, 3, 3), "the camera changed");
            let (w, h) = (scene.width, scene.height);
            assert!(light(&b, w / 2, h / 2) >= light(&a, w / 2, h / 2));
            let sum = |f: &VideoFrame| f.data.iter().map(|v| *v as u64).sum::<u64>();
            assert!(sum(&b) > sum(&a), "{kind:?}: no brighter");
        }
        // A `blur` background is the screen too.
        let mut scene = blurred_fill_scene();
        let look = crate::style::Grade {
            saturation: -1.0,
            ..Default::default()
        };
        scene.grade_screen(std::sync::Arc::new(grade::bake(&look, None).unwrap()));
        assert_eq!(scene.layers.iter().filter(|l| l.grade.is_some()).count(), 2);
    }

    /// A 16:9 screen, left blue and right red (BGRA), letterboxed on a square canvas with the
    /// `blur` background (GAM-4).
    fn blurred_fill_scene() -> Scene {
        let mut layout = solid_layout();
        layout.padding_px = 0;
        layout.background_type = "blur".into();
        let screen = split_frame(32, 18, [255, 0, 0], [0, 0, 255]);
        Scene::from_layout(32, 32, &layout, &screen_only(), Some(screen), None).unwrap()
    }

    #[test]
    fn a_blur_background_fills_the_bars_with_the_screen_darkened() {
        let scene = blurred_fill_scene();
        let roles: Vec<LayerRole> = scene.layers.iter().map(|l| l.role).collect();
        assert_eq!(
            roles,
            [
                LayerRole::Background,
                LayerRole::Background,
                LayerRole::Screen
            ]
        );
        let out = Compositor::composite_cpu(&scene).unwrap();
        let px = |x: u32, y: u32| {
            let i = (y * out.stride + x * 4) as usize;
            [out.data[i], out.data[i + 1], out.data[i + 2]]
        };
        // In the bar above the screen: no green background, the game's colour, darker.
        let bar = px(2, 1);
        assert!(bar[1] < 40, "{bar:?}");
        assert!(bar[0] > 60 && bar[0] < 220, "{bar:?}");
        // The screen itself as it is.
        assert!(px(2, 16)[0] > 240, "{:?}", px(2, 16));
        // Any other background leaves the bars alone.
        let mut layout = solid_layout();
        layout.padding_px = 0;
        let plain = Scene::from_layout(
            32,
            32,
            &layout,
            &screen_only(),
            Some(split_frame(32, 18, [255, 0, 0], [0, 0, 255])),
            None,
        )
        .unwrap();
        assert_eq!(plain.layers.len(), 1);
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_blur_background_within_tolerance() {
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        let scene = blurred_fill_scene();
        let cpu = Compositor::composite_cpu(&scene).unwrap();
        let gpu = compositor.composite(&scene).unwrap();
        let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
        assert!(
            mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE
                && max <= crate::media::COMPOSITOR_MAX_TOLERANCE,
            "GPU vs CPU mean {mean} max {max}"
        );
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_soft_shade_within_tolerance() {
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        let mut scene = effects_scene();
        let bare = Compositor::composite_cpu(&scene).unwrap();
        let (w, h) = (scene.width, scene.height);
        scene
            .push_soft_shade((0, h / 2, w, h - h / 2), 1.0)
            .unwrap();
        let cpu = Compositor::composite_cpu(&scene).unwrap();
        let gpu = compositor.composite(&scene).unwrap();
        let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
        assert!(
            mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE
                && max <= crate::media::COMPOSITOR_MAX_TOLERANCE,
            "GPU vs CPU mean {mean} max {max}"
        );
        // Darker at the bottom, untouched above the shade.
        let sum = |f: &VideoFrame, y: u32| -> u32 {
            (0..w)
                .map(|x| f.data[(y * f.stride + x * 4) as usize] as u32)
                .sum()
        };
        assert_eq!(sum(&bare, h / 4), sum(&cpu, h / 4));
        assert!(sum(&cpu, h * 7 / 10) < sum(&bare, h * 7 / 10));
    }

    #[test]
    fn the_camera_person_stays_and_the_backdrop_blurs_goes_or_turns_one_colour() {
        use crate::style::CameraBackdrop;
        let px = |f: &VideoFrame, x: u32, y: u32| {
            let i = (y * f.stride + x * 4) as usize;
            [f.data[i], f.data[i + 1], f.data[i + 2]]
        };
        for backdrop in [
            CameraBackdrop::Blur,
            CameraBackdrop::Remove,
            CameraBackdrop::Color,
        ] {
            let out = Compositor::composite_cpu(&backdrop_scene(backdrop)).unwrap();
            // The person (left) is the camera as it is: red stripes.
            assert_eq!(px(&out, 4, 16)[0], 0, "{backdrop:?}");
            assert!(px(&out, 9, 16)[2] > 200, "{backdrop:?}");
            let right = px(&out, 56, 16);
            match backdrop {
                // Blurred: the blue stripes flatten to their mean.
                CameraBackdrop::Blur => {
                    let row: Vec<u8> = (48..60).map(|x| px(&out, x, 16)[0]).collect();
                    let spread = row.iter().max().unwrap() - row.iter().min().unwrap();
                    assert!(spread < 128, "blurred (the stripes span 255): {row:?}");
                }
                // Left out: the canvas's green shows.
                CameraBackdrop::Remove => assert_eq!(right, [0, 255, 0]),
                // One colour: white.
                CameraBackdrop::Color => assert_eq!(right, [255, 255, 255]),
                CameraBackdrop::None => unreachable!(),
            }
        }
        // Half way into a presenter, the room is half gone: blue stripes over the green.
        let half =
            Compositor::composite_cpu(&backdrop_scene_at(CameraBackdrop::Remove, 0.5)).unwrap();
        let [b, g, _] = px(&half, 56, 16);
        assert!((120..=135).contains(&g), "half the green: {g}");
        assert!(b <= 130, "at most half a blue stripe: {b}");
        assert_eq!(px(&half, 4, 16)[1], 0, "the person stays whole");
        // Without a camera nothing changes.
        let mut empty = effects_scene();
        let before = empty.layers.clone();
        empty
            .camera_backdrop(
                CameraBackdrop::Blur,
                "#000000",
                std::sync::Arc::new(Vec::new()),
                1.0,
            )
            .unwrap();
        assert_eq!(empty.layers, before);
    }

    /// The striped camera (its person the left half) filling the canvas, a half-see-through
    /// white graphic over it, and the person drawn again over the graphic (LAY-5).
    fn person_over_scene() -> Scene {
        let mut scene = backdrop_scene(crate::style::CameraBackdrop::None);
        let side = crate::face::matte::SIZE;
        let matte: Vec<u8> = (0..side * side)
            .map(|i| if i % side < side / 2 { 255 } else { 0 })
            .collect();
        let graphic = VideoFrame::solid(8, 8, 255, 255, 255, 255).unwrap();
        scene.push_graphic(graphic, (0, 0, 64, 32), None);
        scene.person_over(Some(std::sync::Arc::new(matte)));
        scene
    }

    #[test]
    fn a_graphic_behind_the_person_shows_only_where_the_room_was() {
        let px = |f: &VideoFrame, x: u32, y: u32| {
            let i = (y * f.stride + x * 4) as usize;
            [f.data[i], f.data[i + 1], f.data[i + 2]]
        };
        let scene = person_over_scene();
        let person = scene.layers.last().unwrap();
        assert_eq!(
            (person.role, person.shares, person.shadow_opacity),
            (LayerRole::Webcam, Some(0), 0.0)
        );
        let out = Compositor::composite_cpu(&scene).unwrap();
        // The person (left) is the camera as it is: red stripes over the white graphic.
        assert_eq!(px(&out, 1, 16), [0, 0, 255]);
        assert_eq!(px(&out, 6, 16), [0, 0, 0]);
        // The room (right) is under the graphic.
        assert_eq!(px(&out, 56, 16), [255, 255, 255]);
        assert_eq!(px(&out, 58, 16), [255, 255, 255]);
        // No matte at all: nothing is drawn again.
        let mut bare = backdrop_scene(crate::style::CameraBackdrop::None);
        let before = bare.layers.len();
        bare.person_over(None);
        assert_eq!(bare.layers.len(), before);
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_graphic_behind_the_person_within_tolerance() {
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        let scene = person_over_scene();
        let cpu = Compositor::composite_cpu(&scene).unwrap();
        let gpu = compositor.composite(&scene).unwrap();
        let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
        assert!(
            mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE + 1.0,
            "GPU vs CPU mean {mean} max {max}"
        );
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_camera_backdrops_within_tolerance() {
        use crate::style::CameraBackdrop;
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        for backdrop in [
            CameraBackdrop::Blur,
            CameraBackdrop::Remove,
            CameraBackdrop::Color,
        ] {
            for strength in [1.0, 0.5] {
                let scene = backdrop_scene_at(backdrop, strength);
                let cpu = Compositor::composite_cpu(&scene).unwrap();
                let gpu = compositor.composite(&scene).unwrap();
                let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
                assert!(
                    mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE + 1.0,
                    "{backdrop:?} at {strength}: GPU vs CPU mean {mean} max {max}"
                );
            }
        }
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_graded_camera_within_tolerance() {
        use crate::style::CameraBackdrop;
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        for backdrop in [
            None,
            Some(CameraBackdrop::Blur),
            Some(CameraBackdrop::Remove),
        ] {
            let scene = graded_scene(backdrop);
            let cpu = Compositor::composite_cpu(&scene).unwrap();
            let gpu = compositor.composite(&scene).unwrap();
            let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
            assert!(
                mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE,
                "{backdrop:?}: GPU vs CPU mean {mean} max {max}"
            );
        }
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_screen_effects_within_tolerance() {
        use crate::effects::EffectKind;
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        for kind in [EffectKind::Blur, EffectKind::Magnify] {
            let scene = brighter_screen_scene(kind);
            let cpu = Compositor::composite_cpu(&scene).unwrap();
            let gpu = compositor.composite(&scene).unwrap();
            let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
            assert!(
                mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE + 1.0,
                "brighter {kind:?}: GPU vs CPU mean {mean} max {max}"
            );
        }
        for kind in [
            EffectKind::Blur,
            EffectKind::Hide,
            EffectKind::Spotlight,
            EffectKind::Magnify,
        ] {
            let mut scene = effects_scene();
            scene
                .push_screen_effect(kind, [0.4, 0.4, 0.2, 0.2], 0.6, 1.0, 0.5)
                .unwrap();
            scene.push_dim((0, 0, 64, 8), 0.5).unwrap();
            let cpu = Compositor::composite_cpu(&scene).unwrap();
            let gpu = compositor.composite(&scene).unwrap();
            let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
            assert!(
                mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE + 1.0,
                "{kind:?}: GPU vs CPU mean {mean} max {max}"
            );
        }
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_freeze_arrow_within_tolerance() {
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        for weight in [0.5, 1.0] {
            let scene = arrow_scene(weight);
            let cpu = Compositor::composite_cpu(&scene).unwrap();
            let gpu = compositor.composite(&scene).unwrap();
            let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
            assert!(
                mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE,
                "arrow {weight}: GPU vs CPU mean {mean} max {max}"
            );
        }
    }

    /// A screen at the middle of a 96x64 canvas with a gradient picture, a shadow, a blur
    /// on part of it and a cursor-sized overlay, all tilted together.
    fn tilted_scene(turn: f32, lean: f32) -> Scene {
        let mut picture = VideoFrame::solid(64, 40, 0, 0, 0, 0).unwrap();
        let mut data = picture.data.clone().into_vec();
        for y in 0..40u32 {
            for x in 0..64u32 {
                let i = (y * picture.stride + x * 4) as usize;
                data[i..i + 4].copy_from_slice(&[(x * 4) as u8, (y * 6) as u8, 200, 255]);
            }
        }
        picture.data = crate::media::PixelBuffer::from(data);
        let mut scene = Scene {
            width: 96,
            height: 64,
            background: [0.1, 0.1, 0.1, 1.0],
            layers: Vec::new(),
        };
        let screen = Layer::placed(picture.clone(), 16, 12, 64, 40)
            .with_clip(ClipMode::RoundedRect, 4.0)
            .with_shadow(6.0, 0.6);
        scene.layers.push(screen);
        let dot = VideoFrame::solid(4, 4, 255, 255, 255, 255).unwrap();
        scene
            .layers
            .push(Layer::placed(dot, 40, 30, 4, 4).with_role(LayerRole::Overlay));
        scene
            .push_screen_effect(
                crate::effects::EffectKind::Blur,
                [0.1, 0.1, 0.3, 0.3],
                1.0,
                1.0,
                1.0,
            )
            .unwrap();
        scene.tilt_screen(turn, lean);
        scene
    }

    #[test]
    fn a_tilt_projects_and_comes_back() {
        let tilt = Tilt::about([16.0, 12.0, 64.0, 40.0], 96, 64, 20.0, -10.0).unwrap();
        // The pivot stays put, at the canvas's depth.
        let (x, y, w) = tilt.project(48.0, 32.0);
        assert!((x - 48.0).abs() < 1e-3 && (y - 32.0).abs() < 1e-3 && (w - 1.0).abs() < 1e-4);
        for (px, py) in [
            (16.0, 12.0),
            (80.0, 12.0),
            (16.0, 52.0),
            (80.0, 52.0),
            (30.0, 40.0),
        ] {
            let (x, y, _) = tilt.project(px, py);
            let (bx, by) = tilt.unproject(x, y).unwrap();
            assert!(
                (bx - px).abs() < 1e-2 && (by - py).abs() < 1e-2,
                "{px},{py} -> {bx},{by}"
            );
        }
        // Turned right edge away: the right edge is farther (w > 1) and shorter.
        let height = |x: f32| tilt.project(x, 52.0).1 - tilt.project(x, 12.0).1;
        assert!(tilt.project(80.0, 32.0).2 > 1.0);
        assert!(height(80.0) < height(16.0));
        assert_eq!(Tilt::about([0.0, 0.0, 10.0, 10.0], 96, 64, 0.0, 0.0), None);
    }

    #[test]
    fn a_tilted_screen_narrows_on_its_far_side_and_carries_what_is_on_it() {
        let flat = Compositor::composite_cpu(&tilted_scene(0.0, 0.0)).unwrap();
        let tilted = Compositor::composite_cpu(&tilted_scene(20.0, 0.0)).unwrap();
        // How many rows the screen's blue covers in a column.
        let covered = |frame: &VideoFrame, x: u32| {
            (0..frame.height)
                .filter(|&y| pixel(frame, x, y)[2] > 150)
                .count()
        };
        assert_eq!(covered(&flat, 20), covered(&flat, 76));
        assert!(
            covered(&tilted, 22) > covered(&tilted, 72) + 2,
            "near {} far {}",
            covered(&tilted, 22),
            covered(&tilted, 72)
        );
        assert_ne!(flat.data, tilted.data);
        // Every layer over the background took the screen's tilt.
        let scene = tilted_scene(20.0, 0.0);
        assert!(scene.layers.iter().all(|l| l.tilt.is_some()));
        assert!(tilted_scene(0.0, 0.0)
            .layers
            .iter()
            .all(|l| l.tilt.is_none()));
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_tilted_screen_within_tolerance() {
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        for (turn, lean) in [(18.0, 0.0), (-12.0, 8.0), (0.0, -20.0)] {
            let scene = tilted_scene(turn, lean);
            let cpu = Compositor::composite_cpu(&scene).unwrap();
            let gpu = compositor.composite(&scene).unwrap();
            let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
            assert!(
                mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE
                    && max <= crate::media::COMPOSITOR_MAX_TOLERANCE,
                "turn {turn} lean {lean}: GPU vs CPU mean {mean} max {max}"
            );
        }
    }

    /// A 96x64 canvas filled by a picture whose red rises across and green down, under a
    /// caption-sized white square pushed after the frame moves.
    fn moving_scene(view: crate::effects::FrameView, flash: Option<f32>) -> Scene {
        let mut picture = VideoFrame::solid(96, 64, 0, 0, 0, 0).unwrap();
        let mut data = picture.data.clone().into_vec();
        for y in 0..64u32 {
            for x in 0..96u32 {
                let i = (y * picture.stride + x * 4) as usize;
                data[i..i + 4].copy_from_slice(&[60, (y * 4) as u8, (x * 2) as u8, 255]);
            }
        }
        picture.data = crate::media::PixelBuffer::from(data);
        let mut scene = Scene {
            width: 96,
            height: 64,
            background: [0.0, 0.0, 0.0, 1.0],
            layers: vec![Layer::placed(picture, 0, 0, 96, 64)
                .with_clip(ClipMode::RoundedRect, 6.0)
                .with_shadow(4.0, 0.5)],
        };
        scene
            .push_screen_effect(
                crate::effects::EffectKind::Spotlight,
                [0.2, 0.2, 0.6, 0.6],
                0.6,
                1.0,
                1.0,
            )
            .unwrap();
        scene.move_frame(view);
        if let Some(opacity) = flash {
            scene.push_flash([1.0, 1.0, 1.0], opacity).unwrap();
        }
        let white = VideoFrame::solid(8, 8, 255, 255, 255, 255).unwrap();
        scene
            .layers
            .push(Layer::placed(white, 4, 4, 8, 8).with_role(LayerRole::Caption));
        scene
    }

    /// The moving scene with a camera in its top right, punched `punch` times bigger, and a red
    /// tint at `tint`.
    fn tinted_scene(punch: f32, tint: f32) -> Scene {
        use crate::effects::FrameView;
        let mut scene = moving_scene(FrameView::STILL, None);
        let caption = scene.layers.pop().unwrap();
        let face = VideoFrame::solid(16, 16, 40, 200, 40, 0).unwrap();
        let border = VideoFrame::solid(8, 8, 250, 200, 40, 0).unwrap();
        scene
            .layers
            .push(Layer::placed(border, 66, 6, 24, 20).with_role(LayerRole::WebcamBorder));
        scene
            .layers
            .push(Layer::placed(face, 68, 8, 20, 16).with_role(LayerRole::Webcam));
        scene.move_frame(crate::effects::zoom_on([48.0, 32.0], 1.1, 96.0, 64.0));
        scene.punch_camera(punch);
        scene.push_tint([0.9, 0.15, 0.18], tint).unwrap();
        scene.layers.push(caption);
        scene
    }

    #[test]
    fn a_camera_punch_grows_the_camera_and_a_tint_reddens_the_edges_most() {
        let plain = Compositor::composite_cpu(&tinted_scene(1.0, 0.0)).unwrap();
        let both = Compositor::composite_cpu(&tinted_scene(1.4, 0.8)).unwrap();
        // The camera reaches past where it was drawn (its left edge moved out).
        let green = |f: &VideoFrame, x: u32, y: u32| pixel(f, x, y)[1] > 120;
        assert!(!green(&plain, 64, 17) && green(&both, 64, 17));
        // Red at the edge far more than in the middle; the caption stays white.
        let red_gain =
            |x: u32, y: u32| pixel(&both, x, y)[2] as i32 - pixel(&plain, x, y)[2] as i32;
        assert!(red_gain(1, 60) > 60, "{}", red_gain(1, 60));
        assert!(
            red_gain(40, 34) < red_gain(1, 60) / 2,
            "{}",
            red_gain(40, 34)
        );
        assert_eq!(pixel(&both, 6, 6)[..3], [255, 255, 255]);
    }

    #[test]
    fn a_frame_move_zooms_what_is_drawn_but_not_what_comes_after() {
        use crate::effects::{zoom_on, FrameView};
        let still = Compositor::composite_cpu(&moving_scene(FrameView::STILL, None)).unwrap();
        let zoomed =
            Compositor::composite_cpu(&moving_scene(zoom_on([48.0, 32.0], 1.5, 96.0, 64.0), None))
                .unwrap();
        // The middle stays; a point 12 px right of it shows what was 8 px right.
        let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= 2);
        assert!(near(pixel(&zoomed, 48, 32), pixel(&still, 48, 32)));
        let (a, b) = (pixel(&zoomed, 60, 40)[2], pixel(&still, 56, 37)[2]);
        assert!(a.abs_diff(b) <= 2, "{a} vs {b}");
        // The caption pushed after stays where it was.
        assert_eq!(pixel(&zoomed, 6, 6)[..3], [255, 255, 255]);
        // A flash whitens the moved frame, not the caption.
        let flashed =
            Compositor::composite_cpu(&moving_scene(FrameView::STILL, Some(0.8))).unwrap();
        assert!(pixel(&flashed, 48, 50)[0] > 200);
    }

    #[test]
    #[cfg_attr(
        not(target_os = "macos"),
        ignore = "needs a GPU adapter; run with --ignored on a machine that has one"
    )]
    fn gpu_cpu_snap_zoom_shake_and_flash_within_tolerance() {
        use crate::effects::{zoom_on, FrameView};
        let compositor = Compositor::new().expect("GPU compositor required for contract tests");
        let shaken = FrameView {
            scale: 1.08,
            shift: [-1.5, -4.0],
        };
        for (name, scene) in [
            (
                "zoom",
                moving_scene(zoom_on([20.0, 50.0], 1.6, 96.0, 64.0), None),
            ),
            ("shake", moving_scene(shaken, None)),
            ("flash", moving_scene(FrameView::STILL, Some(0.7))),
            ("tilted zoom", {
                let mut scene = tilted_scene(18.0, 0.0);
                scene.move_frame(zoom_on([48.0, 32.0], 1.3, 96.0, 64.0));
                scene.push_flash([1.0, 0.2, 0.2], 0.4).unwrap();
                scene
            }),
            ("tint and camera punch", tinted_scene(1.3, 0.6)),
        ] {
            let cpu = Compositor::composite_cpu(&scene).unwrap();
            let gpu = compositor.composite(&scene).unwrap();
            let (max, mean) = crate::media::compare_frames(&gpu, &cpu).unwrap();
            assert!(
                mean <= crate::media::COMPOSITOR_MEAN_TOLERANCE
                    && max <= crate::media::COMPOSITOR_MAX_TOLERANCE,
                "{name}: GPU vs CPU mean {mean} max {max}"
            );
        }
    }
}
