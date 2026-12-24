//! Where the screen and the camera go for a layout on a canvas, and how two of those blend
//! during a move. Pure geometry in canvas pixels; the evaluator turns it into layers and fills
//! in what changes every frame (the zoom, the face).
use super::{
    Bubble, CameraOnly, CameraShape, Layout, Presenter, ScreenFit, ScreenOnly, SideBySide,
};
use crate::project::EditLayout;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn of((x, y, w, h): (u32, u32, u32, u32)) -> Self {
        Self::new(x as f32, y as f32, w as f32, h as f32)
    }

    pub fn lerp(self, to: Rect, t: f32) -> Rect {
        let l = |a: f32, b: f32| a + (b - a) * t;
        Rect::new(
            l(self.x, to.x),
            l(self.y, to.y),
            l(self.w, to.w),
            l(self.h, to.h),
        )
    }

    /// Grown or shrunk by `factor` about its centre.
    pub fn scaled(self, factor: f32) -> Rect {
        let (w, h) = (self.w * factor, self.h * factor);
        Rect::new(
            self.x + (self.w - w) / 2.0,
            self.y + (self.h - h) / 2.0,
            w,
            h,
        )
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// Whole pixels inside a `canvas_w` x `canvas_h` canvas, at least one each way.
    pub fn pixels(&self, canvas_w: u32, canvas_h: u32) -> (u32, u32, u32, u32) {
        let x = self.x.round().clamp(0.0, canvas_w.saturating_sub(1) as f32) as u32;
        let y = self.y.round().clamp(0.0, canvas_h.saturating_sub(1) as f32) as u32;
        let w = (self.w.round().max(1.0) as u32).min(canvas_w - x);
        let h = (self.h.round().max(1.0) as u32).min(canvas_h - y);
        (x, y, w.max(1), h.max(1))
    }
}

/// How a camera's corners are cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Corners {
    /// Rounded by this radius in canvas pixels; 0 is square.
    Round(f32),
    Circle,
    Squircle,
}

impl Corners {
    /// The rounded rectangle closest to it on `rect`.
    fn radius_on(self, rect: Rect) -> f32 {
        match self {
            Corners::Round(r) => r,
            Corners::Circle => rect.w.min(rect.h) / 2.0,
            // The shapes differ by a hair at the start of a move.
            Corners::Squircle => rect.w.min(rect.h) * 0.3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenSlot {
    pub rect: Rect,
    /// Cut to the slot's shape (following the zooms) rather than fitted inside it.
    pub fill: bool,
    pub radius: f32,
    /// How much of the style's screen shadow it has, 0 to 1.
    pub shadow: f32,
    pub opacity: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraSlot {
    pub rect: Rect,
    pub corners: Corners,
    /// How much of the style's border and shadow it has, 0 to 1.
    pub border: f32,
    pub shadow: f32,
    pub opacity: f32,
    /// How much closer on the face, 1 or more.
    pub punch_in: f32,
    /// A bubble over the screen (the kind that hides while you work under it).
    pub bubble: bool,
    /// How much the person is cut out of their room (a presenter), 0 to 1.
    pub cutout: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Arrangement {
    pub screen: Option<ScreenSlot>,
    pub camera: Option<CameraSlot>,
    /// Camera and screen stacked on a portrait canvas: the line between them, where a short's
    /// captions can sit.
    pub seam: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    /// Style pixel values times this (see [`crate::render::layout_px_unit`]).
    pub unit: f32,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            unit: crate::render::layout_px_unit(width, height),
        }
    }

    fn rect(&self) -> Rect {
        Rect::new(0.0, 0.0, self.width as f32, self.height as f32)
    }

    fn landscape(&self) -> bool {
        self.width >= self.height
    }

    fn short_side(&self) -> f32 {
        self.width.min(self.height) as f32
    }
}

/// The pictures there are to place, by their pixel size.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sources {
    pub screen: Option<(u32, u32)>,
    pub camera: Option<(u32, u32)>,
}

/// What `layout` becomes when a picture is missing: the screen alone without a camera, the
/// camera alone without a screen.
pub fn available(layout: &Layout, sources: Sources) -> Option<Layout> {
    let fit = match layout {
        Layout::Bubble(b) => b.screen,
        Layout::SideBySide(s) => s.screen,
        Layout::ScreenOnly(s) => s.screen,
        Layout::Presenter(p) => p.screen,
        Layout::CameraOnly(_) => ScreenFit::Auto,
    };
    match (sources.screen.is_some(), sources.camera.is_some()) {
        (false, false) => None,
        (true, false) if layout.shows_camera() => {
            Some(Layout::ScreenOnly(ScreenOnly { screen: fit }))
        }
        (false, true) if layout.shows_screen() => Some(Layout::CameraOnly(CameraOnly::default())),
        _ => Some(layout.clone()),
    }
}

pub fn arrange(
    layout: &Layout,
    style: &EditLayout,
    canvas: Canvas,
    sources: Sources,
) -> Arrangement {
    let Some(layout) = available(layout, sources) else {
        return Arrangement::default();
    };
    let screen_src = sources.screen.unwrap_or((16, 9));
    let camera_src = sources.camera.unwrap_or((16, 9));
    let style_radius = style.corner_radius_px as f32 * canvas.unit;
    let style_shadow = if style.shadow_blur_px > 0 && style.shadow_opacity > 0.0 {
        1.0
    } else {
        0.0
    };
    // The screen in `area`: cut to it, or fitted inside it with the style's scale and corners.
    let screen_in = |area: Rect, fill: bool, fill_radius: f32| ScreenSlot {
        rect: if fill {
            area
        } else {
            fitted_screen(area, style, screen_src, canvas.unit)
        },
        fill,
        radius: if fill { fill_radius } else { style_radius },
        shadow: if fill { 0.0 } else { style_shadow },
        opacity: 1.0,
    };
    let full = canvas.rect();
    match &layout {
        Layout::ScreenOnly(s) => Arrangement {
            screen: Some(screen_in(
                full,
                s.screen.fills(canvas.width, canvas.height),
                0.0,
            )),
            ..Default::default()
        },
        Layout::Bubble(b) => {
            let mut camera = bubble_slot(b, style, canvas, camera_src);
            let fill = b.screen.fills(canvas.width, canvas.height);
            let screen = if stands_beside(b, canvas) {
                // Nothing lies under a card with the screen beside it: it never hides for the
                // mouse.
                camera.bubble = false;
                level(b, style, canvas, &mut camera, |area| {
                    screen_in(area, false, 0.0)
                })
            } else {
                screen_in(full, fill, 0.0)
            };
            Arrangement {
                screen: Some(screen),
                camera: Some(camera),
                seam: None,
            }
        }
        Layout::CameraOnly(c) => {
            let frac = c.size_pct.clamp(super::MIN_CAMERA_ONLY_PCT, 100.0) / 100.0;
            let rect = if frac >= 1.0 { full } else { full.scaled(frac) };
            Arrangement {
                camera: Some(CameraSlot {
                    rect,
                    corners: Corners::Round(if frac < 1.0 { style_radius } else { 0.0 }),
                    border: 0.0,
                    shadow: 0.0,
                    opacity: 1.0,
                    punch_in: c.punch_in.max(1.0),
                    bubble: false,
                    cutout: 0.0,
                }),
                ..Default::default()
            }
        }
        Layout::SideBySide(s) => side_by_side(s, style, canvas, &screen_in, style_radius),
        Layout::Presenter(p) => Arrangement {
            screen: Some(screen_in(
                full,
                p.screen.fills(canvas.width, canvas.height),
                0.0,
            )),
            camera: Some(presenter_slot(p, canvas, camera_src)),
            seam: None,
        },
    }
}

/// The presenter's picture: `size_pct` of the height, standing on the bottom edge a little in
/// from its side, in the camera's shape (no wider than 60 % of the canvas, cut round the face).
fn presenter_slot(p: &Presenter, canvas: Canvas, src: (u32, u32)) -> CameraSlot {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let frac = p
        .size_pct
        .clamp(super::MIN_PRESENTER_PCT, super::MAX_PRESENTER_PCT)
        / 100.0;
    let tall = (h * frac).round();
    let aspect = src.0.max(1) as f32 / src.1.max(1) as f32;
    let wide = (tall * aspect).min(w * 0.6).round();
    let margin = (canvas.short_side() * 0.02).round();
    let x = if p.right { w - wide - margin } else { margin };
    CameraSlot {
        rect: Rect::new(x, h - tall, wide, tall),
        corners: Corners::Round(0.0),
        border: 0.0,
        shadow: 0.0,
        opacity: 1.0,
        punch_in: 1.0,
        bubble: false,
        cutout: 1.0,
    }
}

fn side_by_side(
    s: &SideBySide,
    style: &EditLayout,
    canvas: Canvas,
    screen_in: &dyn Fn(Rect, bool, f32) -> ScreenSlot,
    style_radius: f32,
) -> Arrangement {
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    let landscape = canvas.landscape();
    let side = if landscape { w } else { h };
    let cam = (side * s.camera_pct.clamp(super::MIN_SIDE_PCT, super::MAX_SIDE_PCT) / 100.0).round();
    // The screen's panel is never the whole canvas, so `Auto` fills it (cropped) on any canvas.
    let fill = s.screen != ScreenFit::Fit;
    // Along the split: (camera start, camera length, screen start, screen length).
    let (cam_at, cam_len, screen_at, screen_len) = if s.overlap {
        let margin = (canvas.short_side() * 0.04).round();
        let inner = (cam * 0.5).round();
        if s.camera_first {
            (margin, cam - margin, inner, side - inner)
        } else {
            (side - cam, cam - margin, 0.0, side - inner)
        }
    } else if s.camera_first {
        (0.0, cam, cam, side - cam)
    } else {
        (side - cam, cam, 0.0, side - cam)
    };
    let across_margin = if s.overlap {
        (canvas.short_side() * 0.04).round()
    } else {
        0.0
    };
    let (camera_rect, screen_area) = if landscape {
        (
            Rect::new(cam_at, across_margin, cam_len, h - 2.0 * across_margin),
            Rect::new(screen_at, 0.0, screen_len, h),
        )
    } else {
        (
            Rect::new(across_margin, cam_at, w - 2.0 * across_margin, cam_len),
            Rect::new(0.0, screen_at, w, screen_len),
        )
    };
    let has_border = style.webcam_border_width > 0;
    let camera = CameraSlot {
        rect: camera_rect,
        corners: Corners::Round(if s.overlap { style_radius } else { 0.0 }),
        border: if s.overlap && has_border { 1.0 } else { 0.0 },
        shadow: if s.overlap && style.webcam_shadow {
            1.0
        } else {
            0.0
        },
        opacity: 1.0,
        punch_in: 1.0,
        bubble: false,
        cutout: 0.0,
    };
    let seam = (!landscape).then(|| {
        if s.camera_first {
            camera_rect.bottom()
        } else {
            camera_rect.y
        }
    });
    Arrangement {
        screen: Some(screen_in(
            screen_area,
            fill,
            if s.overlap { style_radius } else { 0.0 },
        )),
        camera: Some(camera),
        seam,
    }
}

/// The screen fitted inside `area` as the style frames it: scaled, cropped and centred.
pub fn fitted_screen(area: Rect, style: &EditLayout, src: (u32, u32), unit: f32) -> Rect {
    let (x, y, w, h) = (
        area.x.round() as u32,
        area.y.round() as u32,
        area.w.round().max(1.0) as u32,
        area.h.round().max(1.0) as u32,
    );
    let (rx, ry, rw, rh) = crate::render::screen_layer_rect(w, h, style, src.0, src.1, unit);
    Rect::of((x + rx, y + ry, rw, rh))
}

/// A bubble's size on the canvas, for a camera picture of `src`.
pub fn bubble_size(b: &Bubble, canvas_w: u32, canvas_h: u32, src: (u32, u32)) -> (u32, u32) {
    let frac = b.size_pct.clamp(super::MIN_BUBBLE_PCT, b.shape.max_pct()) / 100.0;
    let target = (((canvas_w.min(canvas_h) as f32) * frac).round() as u32).max(8);
    if b.shape == CameraShape::Tall {
        return ((target as f32 * 9.0 / 16.0).round() as u32, target);
    }
    let (src_w, src_h) = src;
    if src_w == 0 || src_h == 0 {
        return (target, target);
    }
    let (w, h) = if src_w >= src_h {
        let h = ((target as f64 * src_h as f64 / src_w as f64).round() as u32).max(8);
        (target.min(canvas_w).max(1), h.min(canvas_h).max(1))
    } else {
        let w = ((target as f64 * src_w as f64 / src_h as f64).round() as u32).max(8);
        (w.min(canvas_w).max(1), target.min(canvas_h).max(1))
    };
    if b.shape != CameraShape::Rect {
        let side = w.min(h).max(8);
        return (side.min(canvas_w).max(1), side.min(canvas_h).max(1));
    }
    (w, h)
}

/// Where a `bubble_w` x `bubble_h` bubble sits: its grid spot, its gap from the edges measured
/// outside a border reaching `border` pixels out, or its custom spot.
pub fn bubble_origin(
    b: &Bubble,
    canvas_w: u32,
    canvas_h: u32,
    bubble_w: u32,
    bubble_h: u32,
    border: u32,
) -> (u32, u32) {
    let max_x = canvas_w.saturating_sub(bubble_w);
    let max_y = canvas_h.saturating_sub(bubble_h);
    let gap =
        b.edge_gap_pct.clamp(0.0, super::MAX_EDGE_GAP_PCT) / 100.0 * canvas_w.min(canvas_h) as f32;
    let margin = gap.round() as u32 + border;
    // A bubble with no room for its gap sits in the middle of what there is.
    let place = |cell: u8, max: u32| match cell {
        0 => margin.min(max / 2),
        1 => max / 2,
        _ => max - margin.min(max / 2),
    };
    match b.spot.cell() {
        Some((col, row)) => (place(col, max_x), place(row, max_y)),
        None => {
            let x = (b.custom_x.clamp(0.0, 100.0) / 100.0 * max_x as f32).round() as u32;
            let y = (b.custom_y.clamp(0.0, 100.0) / 100.0 * max_y as f32).round() as u32;
            (x.min(max_x), y.min(max_y))
        }
    }
}

/// The bubble's corners: its shape, or a rectangle or square rounded by its roundness.
pub fn bubble_corners(b: &Bubble, bubble_w: u32, bubble_h: u32) -> Corners {
    match b.shape {
        CameraShape::Circle => Corners::Circle,
        CameraShape::Squircle => Corners::Squircle,
        CameraShape::Rect | CameraShape::Square | CameraShape::Tall => Corners::Round(
            b.roundness_pct.clamp(0.0, super::MAX_ROUNDNESS_PCT) / 100.0
                * bubble_w.min(bubble_h) as f32,
        ),
    }
}

/// Whether the screen sits beside this card instead of under it, so nothing is hidden by it.
pub fn stands_beside(b: &Bubble, canvas: Canvas) -> bool {
    !b.screen.fills(canvas.width, canvas.height) && beside_card(b, canvas, canvas.rect()).is_some()
}

/// The part of a landscape canvas left beside a big tall card at a side, for the screen.
fn beside_card(b: &Bubble, canvas: Canvas, card: Rect) -> Option<Rect> {
    let big = b.shape == CameraShape::Tall && b.size_pct > super::MAX_BUBBLE_PCT;
    if !big || !canvas.landscape() {
        return None;
    }
    let (w, h) = (canvas.width as f32, canvas.height as f32);
    match b.spot.cell()?.0 {
        0 => Some(Rect::new(card.x + card.w, 0.0, w - card.x - card.w, h)),
        2 => Some(Rect::new(0.0, 0.0, card.x, h)),
        _ => None,
    }
}

/// How much of its width the screen beside a card may lose, half at each side, to stand taller.
const BESIDE_TRIM: f32 = 0.10;

/// Makes a big tall card and the screen beside it end at the same height: the card shrinks (its
/// border counts), which gives the screen room, and the screen loses a little at its sides.
/// `fit` fits the screen in a part of the canvas; the answer is where it goes.
fn level(
    b: &Bubble,
    style: &EditLayout,
    canvas: Canvas,
    camera: &mut CameraSlot,
    fit: impl Fn(Rect) -> ScreenSlot,
) -> ScreenSlot {
    let most = camera.rect;
    let left = b.spot.cell().is_some_and(|(col, _)| col == 0);
    // The card whose height with its border is `tall`, its outer side where it was, and the
    // screen beside it.
    let at = |tall: f32| {
        let (mut card, mut border) = (most, 0.0);
        // Torn paper's border depends on the card's size: a few passes settle it.
        for _ in 0..5 {
            let h = (tall - 2.0 * border).max(8.0);
            let w = (h * 9.0 / 16.0).round();
            let x = if left { most.x } else { most.x + most.w - w };
            card = Rect::new(x, most.y, w, h);
            border = crate::render::border_reach(style, canvas.unit, w as u32, h as u32) as f32;
        }
        let paper = Rect::new(card.x - border, card.y, card.w + 2.0 * border, card.h);
        let screen = fit(beside_card(b, canvas, paper).unwrap_or(canvas.rect()));
        (card, border, screen)
    };
    let border = crate::render::border_reach(style, canvas.unit, most.w as u32, most.h as u32);
    // The tallest at which the screen still reaches the card's height.
    let (mut low, mut high) = (8u32, (most.h as u32 + 2 * border).min(canvas.height).max(8));
    while low < high {
        let mid = (low + high).div_ceil(2);
        if at(mid as f32).2.rect.h / (1.0 - BESIDE_TRIM) >= mid as f32 {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    let (mut card, border, mut screen) = at(low as f32);
    let middle = screen.rect.y + screen.rect.h / 2.0;
    if screen.rect.h < low as f32 {
        screen.rect.h = low as f32;
        screen.rect.y = (middle - screen.rect.h / 2.0).round();
        screen.fill = true;
    }
    card.y = (middle - low as f32 / 2.0).round() + border;
    camera.rect = card;
    camera.corners = bubble_corners(b, card.w as u32, card.h as u32);
    screen
}

/// The bubble on the canvas, its border and shadow the style's.
fn bubble_slot(b: &Bubble, style: &EditLayout, canvas: Canvas, src: (u32, u32)) -> CameraSlot {
    let (w, h) = bubble_size(b, canvas.width, canvas.height, src);
    let border = crate::render::border_reach(style, canvas.unit, w, h);
    let (x, y) = bubble_origin(b, canvas.width, canvas.height, w, h, border);
    CameraSlot {
        rect: Rect::of((x, y, w, h)),
        corners: bubble_corners(b, w, h),
        border: if style.webcam_border_width > 0 {
            1.0
        } else {
            0.0
        },
        shadow: if style.webcam_shadow { 1.0 } else { 0.0 },
        opacity: 1.0,
        punch_in: 1.0,
        bubble: true,
        cutout: 0.0,
    }
}

/// Where a picture comes from or goes to when only one side of a move has it: a little
/// smaller, in place, faded out.
const APPEAR_SCALE: f32 = 0.85;

/// `from` moving to `to`, `t` of the way.
pub fn blend(from: &Arrangement, to: &Arrangement, t: f32) -> Arrangement {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        1.0
    };
    if t <= 0.0 {
        return *from;
    }
    if t >= 1.0 {
        return *to;
    }
    let l = |a: f32, b: f32| a + (b - a) * t;
    let screen = match (from.screen, to.screen) {
        (Some(a), Some(b)) => Some(ScreenSlot {
            rect: a.rect.lerp(b.rect, t),
            fill: if t < 0.5 { a.fill } else { b.fill },
            radius: l(a.radius, b.radius),
            shadow: l(a.shadow, b.shadow),
            opacity: l(a.opacity, b.opacity),
        }),
        (Some(a), None) => Some(ScreenSlot {
            opacity: a.opacity * (1.0 - t),
            ..a
        }),
        (None, Some(b)) => Some(ScreenSlot {
            opacity: b.opacity * t,
            ..b
        }),
        (None, None) => None,
    };
    let camera = match (from.camera, to.camera) {
        (Some(a), Some(b)) => {
            let rect = a.rect.lerp(b.rect, t);
            let corners = if a.corners == b.corners {
                a.corners
            } else {
                Corners::Round(l(a.corners.radius_on(a.rect), b.corners.radius_on(b.rect)))
            };
            Some(CameraSlot {
                rect,
                corners,
                border: l(a.border, b.border),
                shadow: l(a.shadow, b.shadow),
                opacity: l(a.opacity, b.opacity),
                punch_in: l(a.punch_in, b.punch_in),
                bubble: if t < 0.5 { a.bubble } else { b.bubble },
                cutout: l(a.cutout, b.cutout),
            })
        }
        (Some(a), None) => Some(CameraSlot {
            rect: a.rect.scaled(l(1.0, APPEAR_SCALE)),
            opacity: a.opacity * (1.0 - t),
            ..a
        }),
        (None, Some(b)) => Some(CameraSlot {
            rect: b.rect.scaled(l(APPEAR_SCALE, 1.0)),
            opacity: b.opacity * t,
            ..b
        }),
        (None, None) => None,
    };
    let seam = match (from.seam, to.seam) {
        (Some(a), Some(b)) => Some(l(a, b)),
        (a, b) => {
            if t < 0.5 {
                a
            } else {
                b
            }
        }
    };
    Arrangement {
        screen,
        camera,
        seam,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layouts::BubbleSpot;

    fn style() -> EditLayout {
        EditLayout::plain()
    }

    const BOTH: Sources = Sources {
        screen: Some((1920, 1080)),
        camera: Some((1280, 720)),
    };

    #[test]
    fn bubble_spots_cover_a_three_by_three_grid() {
        let canvas = Canvas::new(1920, 1080);
        let at = |spot| {
            let layout = Layout::Bubble(Bubble {
                spot,
                size_pct: 20.0,
                shape: CameraShape::Rect,
                ..Bubble::default()
            });
            let camera = arrange(&layout, &style(), canvas, BOTH).camera.unwrap();
            (camera.rect.x, camera.rect.y, camera.rect.w, camera.rect.h)
        };
        let (x, y, w, h) = at(BubbleSpot::Center);
        assert_eq!((w, h), (216.0, 122.0));
        assert_eq!((x, y), ((1920.0 - w) / 2.0, ((1080.0 - h) / 2.0).floor()));
        let (x, y, ..) = at(BubbleSpot::TopLeft);
        // 3 % of the short side from both edges.
        assert_eq!((x, y), (32.0, 32.0));
        let (x, y, ..) = at(BubbleSpot::Right);
        assert_eq!((x, y), (1920.0 - w - 32.0, ((1080.0 - h) / 2.0).floor()));
    }

    #[test]
    fn a_square_bubble_has_equal_sides_and_its_own_roundness() {
        let square = Bubble {
            shape: CameraShape::Square,
            size_pct: 40.0,
            roundness_pct: 10.0,
            ..Bubble::default()
        };
        let camera = arrange(
            &Layout::Bubble(square),
            &style(),
            Canvas::new(1920, 1080),
            BOTH,
        )
        .camera
        .unwrap();
        assert_eq!((camera.rect.w, camera.rect.h), (243.0, 243.0));
        assert!(matches!(camera.corners, Corners::Round(r) if (r - 24.3).abs() < 0.01));
    }

    /// Big at a side the screen moves over beside it; in a corner it sits over the screen.
    #[test]
    fn a_tall_card_is_9_16_and_the_screen_sits_beside_a_big_one() {
        let wide = Canvas::new(1920, 1080);
        let made = |name: &str, canvas| {
            let layout = crate::layouts::built_in(name).unwrap();
            layout.validate().unwrap();
            arrange(&layout, &style(), canvas, BOTH)
        };
        let big = made("Tall card", wide);
        let camera = big.camera.unwrap();
        assert_eq!(camera.rect.w, (camera.rect.h * 9.0 / 16.0).round());
        assert_eq!(camera.rect.x + camera.rect.w, 1920.0 - 32.0);
        assert!(!camera.bubble);
        let screen = big.screen.unwrap().rect;
        assert!(screen.x + screen.w <= camera.rect.x, "{screen:?}");
        // They end at the same height, the screen a little cut at its sides, never stretched.
        assert_eq!(
            (screen.y, screen.h),
            (camera.rect.y, camera.rect.h),
            "{screen:?}"
        );
        let shape = screen.w / screen.h / (16.0 / 9.0);
        assert!((0.895..1.0).contains(&shape), "{shape}");
        assert!(big.screen.unwrap().fill);
        // Its border counts, straight or torn, at either side.
        let mut bordered = style();
        bordered.webcam_border_width = crate::project::layout::MAX_BORDER_WIDTH;
        for edge in [
            crate::style::BorderEdge::Straight,
            crate::style::BorderEdge::Torn,
        ] {
            bordered.webcam_border_edge = edge;
            for spot in [BubbleSpot::Left, BubbleSpot::Right] {
                let Layout::Bubble(card) = crate::layouts::built_in("Tall card").unwrap() else {
                    unreachable!()
                };
                let made = arrange(
                    &Layout::Bubble(Bubble { spot, ..card }),
                    &bordered,
                    wide,
                    BOTH,
                );
                let (screen, camera) = (made.screen.unwrap().rect, made.camera.unwrap().rect);
                let reach = crate::render::border_reach(
                    &bordered,
                    wide.unit,
                    camera.w as u32,
                    camera.h as u32,
                ) as f32;
                assert!(reach > 0.0);
                // Its border lies on nothing.
                assert!(
                    camera.x + camera.w + reach <= screen.x
                        || screen.x + screen.w <= camera.x - reach,
                    "{camera:?} {screen:?}"
                );
                assert!(
                    (camera.y - reach - screen.y).abs() <= 1.0,
                    "{camera:?} {screen:?}"
                );
                assert!(
                    (camera.bottom() + reach - screen.bottom()).abs() <= 2.0,
                    "{camera:?} {screen:?}"
                );
            }
        }
        let corner = made("Tall card, corner", wide);
        let camera = corner.camera.unwrap();
        assert_eq!((camera.rect.w, camera.rect.h), (304.0, 540.0));
        assert!(camera.bubble);
        assert_eq!(corner.screen.unwrap().rect.x, 0.0);
        // On 9:16 it stands over the screen, inside the frame.
        let phone = made("Tall card", Canvas::new(1080, 1920)).camera.unwrap();
        assert_eq!((phone.rect.w, phone.rect.h), (559.0, 994.0));
        assert!(phone.bubble);
        // Only a tall card goes past 60 %.
        assert!(Layout::Bubble(Bubble {
            size_pct: 92.0,
            ..Bubble::default()
        })
        .validate()
        .is_err());
    }

    /// The whole border shows: the gap starts outside it, torn paper included.
    #[test]
    fn a_bubble_keeps_its_gap_outside_its_border() {
        let canvas = Canvas::new(1920, 1080);
        let mut style = style();
        style.webcam_border_width = crate::project::layout::MAX_BORDER_WIDTH;
        for edge in [
            crate::style::BorderEdge::Straight,
            crate::style::BorderEdge::Torn,
        ] {
            style.webcam_border_edge = edge;
            for (spot, gap) in [
                (BubbleSpot::BottomLeft, 32),
                (BubbleSpot::TopRight, 32),
                (BubbleSpot::BottomLeft, 0),
            ] {
                let bubble = Bubble {
                    spot,
                    size_pct: 40.0,
                    edge_gap_pct: if gap == 0 { 0.0 } else { 3.0 },
                    ..Bubble::default()
                };
                let (x, y, w, h) = crate::render::webcam_bubble_rect(
                    canvas.width,
                    canvas.height,
                    1280,
                    720,
                    &style,
                    &bubble,
                );
                let (side, end) = if spot == BubbleSpot::BottomLeft {
                    (x, canvas.height - y - h)
                } else {
                    (canvas.width - x - w, y)
                };
                assert_eq!((side, end), (gap, gap), "{edge:?} {spot:?}");
            }
        }
    }

    #[test]
    fn side_by_side_splits_across_on_landscape_and_down_on_portrait() {
        let layout = Layout::SideBySide(SideBySide {
            camera_pct: 30.0,
            ..SideBySide::default()
        });
        let wide = arrange(&layout, &style(), Canvas::new(1920, 1080), BOTH);
        let camera = wide.camera.unwrap();
        assert_eq!(camera.rect, Rect::new(0.0, 0.0, 576.0, 1080.0));
        let screen = wide.screen.unwrap();
        // `Auto` fills the rest, cropped: no background around the screen.
        assert!(screen.fill);
        assert_eq!(screen.rect, Rect::new(576.0, 0.0, 1344.0, 1080.0));
        assert_eq!(wide.seam, None);
        // `Fit` still letterboxes the whole 16:9 screen in the 1344 px wide part.
        let fit = Layout::SideBySide(SideBySide {
            camera_pct: 30.0,
            screen: ScreenFit::Fit,
            ..SideBySide::default()
        });
        let screen = arrange(&fit, &style(), Canvas::new(1920, 1080), BOTH)
            .screen
            .unwrap();
        assert!(!screen.fill);
        assert!(screen.rect.h < 1080.0);
        let tall = arrange(&layout, &style(), Canvas::new(1080, 1920), BOTH);
        assert_eq!(
            tall.camera.unwrap().rect,
            Rect::new(0.0, 0.0, 1080.0, 576.0)
        );
        let screen = tall.screen.unwrap();
        assert!(screen.fill);
        assert_eq!(screen.rect, Rect::new(0.0, 576.0, 1080.0, 1344.0));
        assert_eq!(tall.seam, Some(576.0));
    }

    #[test]
    fn missing_pictures_resolve_down() {
        let layout = Layout::SideBySide(SideBySide::default());
        let canvas = Canvas::new(1920, 1080);
        let no_camera = Sources {
            camera: None,
            ..BOTH
        };
        let only_screen = arrange(&layout, &style(), canvas, no_camera);
        assert!(only_screen.camera.is_none());
        assert_eq!(only_screen.screen.unwrap().rect.w, 1920.0);
        let no_screen = Sources {
            screen: None,
            ..BOTH
        };
        let only_camera = arrange(&layout, &style(), canvas, no_screen);
        assert!(only_camera.screen.is_none());
        assert_eq!(
            only_camera.camera.unwrap().rect,
            Rect::new(0.0, 0.0, 1920.0, 1080.0)
        );
    }

    #[test]
    fn a_presenter_stands_on_the_bottom_edge_cut_out_in_front_of_the_screen() {
        let layout = Layout::Presenter(Presenter::default());
        let wide = arrange(&layout, &style(), Canvas::new(1920, 1080), BOTH);
        let camera = wide.camera.unwrap();
        // 60 % of the height in the camera's 16:9, on the right, 2 % of the short side in.
        assert_eq!(
            camera.rect,
            Rect::new(1920.0 - 1152.0 - 22.0, 432.0, 1152.0, 648.0)
        );
        assert_eq!(
            (camera.cutout, camera.border, camera.shadow),
            (1.0, 0.0, 0.0)
        );
        assert!(!camera.bubble);
        assert!(!wide.screen.unwrap().fill, "fitted on 16:9");
        // On 9:16 no wider than 60 % of the canvas, on the left when asked.
        let left = Layout::Presenter(Presenter {
            right: false,
            ..Presenter::default()
        });
        let tall = arrange(&left, &style(), Canvas::new(1080, 1920), BOTH)
            .camera
            .unwrap();
        assert_eq!(tall.rect, Rect::new(22.0, 768.0, 648.0, 1152.0));
        // Moving there from a bubble, the room goes half way through.
        let bubble = arrange(&Layout::default(), &style(), Canvas::new(1920, 1080), BOTH);
        let mid = blend(&bubble, &wide, 0.5).camera.unwrap();
        assert_eq!(mid.cutout, 0.5);
        assert!(Layout::Presenter(Presenter::default()).validate().is_ok());
        assert!(Layout::Presenter(Presenter {
            size_pct: 95.0,
            ..Presenter::default()
        })
        .validate()
        .is_err());
    }

    #[test]
    fn a_move_blends_rects_and_fades_what_only_one_side_has() {
        let canvas = Canvas::new(1920, 1080);
        let bubble = arrange(&Layout::default(), &style(), canvas, BOTH);
        let camera = arrange(
            &Layout::CameraOnly(CameraOnly::default()),
            &style(),
            canvas,
            BOTH,
        );
        assert_eq!(blend(&bubble, &camera, 0.0), bubble);
        assert_eq!(blend(&bubble, &camera, 1.0), camera);
        let mid = blend(&bubble, &camera, 0.5);
        let (a, b, m) = (
            bubble.camera.unwrap().rect,
            camera.camera.unwrap().rect,
            mid.camera.unwrap().rect,
        );
        assert!(m.w > a.w && m.w < b.w);
        assert!(matches!(mid.camera.unwrap().corners, Corners::Round(_)));
        // The screen fades out under the growing camera.
        assert_eq!(mid.screen.unwrap().opacity, 0.5);
        // Coming in from nothing, the camera grows from a little smaller, faded.
        let screen_only = arrange(
            &Layout::ScreenOnly(ScreenOnly::default()),
            &style(),
            canvas,
            BOTH,
        );
        let appearing = blend(&screen_only, &bubble, 0.0001).camera.unwrap();
        assert!(appearing.opacity < 0.01 && appearing.rect.w < a.w);
    }
}
