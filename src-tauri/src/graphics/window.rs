//! A graphic with a window for the video (`video-page`): its root says where the hole is, and
//! the whole picture under it (screen, camera, captions) shrinks into it as the graphic comes
//! in and grows back as it leaves. The graphic moves its page by the same numbers
//! ([`progress`]), so page and picture stay together.
use crate::effects::FrameView;

/// Where the video goes: its left and top edge and its size, shares of the frame. The size is
/// one number, so the video keeps its shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

/// How long the picture takes into the window and back out, at most a quarter of the clip each.
pub const IN_US: u64 = 750_000;
pub const OUT_US: u64 = 600_000;

/// How far into its window the picture is at `local_us` of a graphic of `len_us`: 0 the whole
/// frame, 1 the window.
pub fn progress(local_us: u64, len_us: u64) -> f32 {
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let rise = IN_US.min(len_us / 4).max(1);
    let fall = OUT_US.min(len_us / 4).max(1);
    let left = len_us.saturating_sub(local_us);
    smooth(local_us as f32 / rise as f32).min(smooth(left as f32 / fall as f32))
}

impl Window {
    /// The window `html` declares: `data-window="x y size"`, and `data-window-tall` for a
    /// portrait frame. `None` without one, or with one that isn't inside the frame.
    pub fn of(html: &str, portrait: bool) -> Option<Self> {
        let name = if portrait {
            "data-window-tall=\""
        } else {
            "data-window=\""
        };
        let from = html.find(name)? + name.len();
        let value = &html[from..from + html[from..].find('"')?];
        let numbers: Vec<f32> = value
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        let [x, y, size] = numbers[..] else {
            return None;
        };
        let inside = x >= 0.0 && y >= 0.0 && x + size <= 1.0 && y + size <= 1.0;
        (inside && size >= 0.2).then_some(Self { x, y, size })
    }

    /// The move of the whole picture at `local_us` of a graphic of `len_us`, on a canvas of
    /// `size` pixels.
    pub fn view_at(&self, local_us: u64, len_us: u64, size: (f32, f32)) -> FrameView {
        let q = progress(local_us, len_us);
        FrameView {
            scale: 1.0 + (self.size - 1.0) * q,
            shift: [self.x * size.0 * q, self.y * size.1 * q],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_video_page_has_a_window_in_both_shapes_and_the_picture_goes_into_it_and_back() {
        let html = crate::graphics::templates::find("video-page")
            .unwrap()
            .html();
        for (portrait, (w, h)) in [(false, (1920.0, 1080.0)), (true, (1080.0, 1920.0))] {
            let window = Window::of(html, portrait).unwrap();
            let still = window.view_at(0, 5_000_000, (w, h));
            assert!(still.is_still(), "{still:?}");
            let inside = window.view_at(2_500_000, 5_000_000, (w, h));
            assert!((inside.scale - window.size).abs() < 1e-5);
            assert_eq!(inside.shift, [window.x * w, window.y * h]);
            assert!(window.view_at(5_000_000, 5_000_000, (w, h)).is_still());
        }
        assert_eq!(Window::of("<div id=root>", false), None);
        assert_eq!(Window::of("<div data-window=\"0.5 0.5 0.8\">", false), None);
    }
}
