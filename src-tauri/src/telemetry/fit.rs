//! Where the recorded screen sits in the video. The recorder fits a screen of another shape
//! into the picture with black bars (its `fit_letterbox`), but counts mouse, caret and window
//! positions across the screen alone. Every reader turns them into positions in the picture
//! here, so zooms, the pointer and crops land where the viewer sees them.
use crate::project::reader::{open_regular, safe_path};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;

/// Shapes this close are the same: 1366x768 is 16:9 to within a pixel.
const SAME_SHAPE: f64 = 0.003;
const LIMIT: u64 = 1_048_576;

/// The screen's box in the picture, 0..1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Default for Fit {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        }
    }
}

impl Fit {
    /// A `screen` fitted whole and centred into a `picture`, both (width, height).
    pub fn new(screen: (f64, f64), picture: (f64, f64)) -> Self {
        let sides = [screen.0, screen.1, picture.0, picture.1];
        if sides.iter().any(|v| !v.is_finite() || *v <= 0.0) {
            return Self::default();
        }
        let ratio = (screen.0 / screen.1) / (picture.0 / picture.1);
        if (ratio - 1.0).abs() < SAME_SHAPE {
            return Self::default();
        }
        let (w, h) = (ratio.min(1.0), (1.0 / ratio).min(1.0));
        Self {
            x: (1.0 - w) / 2.0,
            y: (1.0 - h) / 2.0,
            w,
            h,
        }
    }

    /// A position on the screen, as a position in the picture.
    pub fn point(&self, x: f64, y: f64) -> (f64, f64) {
        (self.x + x * self.w, self.y + y * self.h)
    }

    /// A box (x, y, w, h) on the screen, as a box in the picture.
    pub fn rect(&self, (x, y, w, h): (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
        let (x, y) = self.point(x, y);
        (x, y, w * self.w, h * self.h)
    }
}

/// The fit of each geometry a recording names (`telemetry/geometry.jsonl`). A screen can change
/// its shape while recording, so there can be more than one.
#[derive(Clone, Debug, Default)]
pub struct Fits {
    by_id: BTreeMap<String, Fit>,
    /// (from when, fit), in time order: for records that name no geometry.
    by_time: Vec<(u64, Fit)>,
}

#[derive(Deserialize)]
struct Bounds {
    width: f64,
    height: f64,
}

#[derive(Deserialize)]
struct Record {
    geometry_id: String,
    #[serde(default)]
    t_us: u64,
    bounds: Bounds,
    output_width: f64,
    output_height: f64,
}

impl Fits {
    /// Lines that hold no screen and picture size (older recorders) leave positions as they are.
    pub fn read(root: &Path) -> Self {
        let mut fits = Self::default();
        let Ok(path) = safe_path(root, "telemetry/geometry.jsonl") else {
            return fits;
        };
        if !path.exists() {
            return fits;
        }
        let Ok(file) = open_regular(&path) else {
            return fits;
        };
        for line in BufReader::new(file.take(LIMIT))
            .lines()
            .map_while(Result::ok)
        {
            let Ok(record) = serde_json::from_str::<Record>(&line) else {
                continue;
            };
            let fit = Fit::new(
                (record.bounds.width, record.bounds.height),
                (record.output_width, record.output_height),
            );
            fits.by_time.push((record.t_us, fit));
            fits.by_id.insert(record.geometry_id, fit);
        }
        fits.by_time.sort_by_key(|f| f.0);
        fits
    }

    /// The fit of geometry `id`, else the one in use at `t_us`.
    pub fn get(&self, id: Option<&str>, t_us: u64) -> Fit {
        if let Some(fit) = id.and_then(|id| self.by_id.get(id)) {
            return *fit;
        }
        let next = self.by_time.partition_point(|f| f.0 <= t_us);
        self.by_time
            .get(next.saturating_sub(1))
            .map(|f| f.1)
            .unwrap_or_default()
    }
}

/// Whether the recording in `root` was made on a Mac, by how it counts positions on the screen.
pub fn on_a_mac(root: &Path) -> bool {
    #[derive(Deserialize)]
    struct Space {
        coordinate_space: String,
    }
    let Ok(file) = safe_path(root, "telemetry/geometry.jsonl").and_then(|p| open_regular(&p))
    else {
        return false;
    };
    BufReader::new(file.take(LIMIT))
        .lines()
        .map_while(Result::ok)
        .find_map(|line| serde_json::from_str::<Space>(&line).ok())
        .is_some_and(|s| s.coordinate_space == "quartz_global")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn a_16_10_screen_sits_between_bars_left_and_right() {
        // 1728 of 1920 pixels wide: 96 px of black on each side.
        let fit = Fit::new((1440.0, 900.0), (1920.0, 1080.0));
        assert!(close(fit.point(0.0, 0.0), (0.05, 0.0)));
        assert!(close(fit.point(1.0, 1.0), (0.95, 1.0)));
        assert!(close(fit.point(0.5, 0.5), (0.5, 0.5)));
    }

    #[test]
    fn an_ultrawide_screen_sits_between_bars_above_and_below() {
        let fit = Fit::new((3440.0, 1440.0), (1920.0, 1080.0));
        let (x, y) = fit.point(0.0, 0.0);
        assert_eq!(x, 0.0);
        assert!((y - 0.1279).abs() < 1e-3, "{y}");
    }

    #[test]
    fn the_same_shape_moves_nothing() {
        for screen in [(1920.0, 1080.0), (3840.0, 2160.0), (1366.0, 768.0)] {
            assert_eq!(Fit::new(screen, (1920.0, 1080.0)), Fit::default());
        }
        assert_eq!(Fit::new((0.0, 900.0), (1920.0, 1080.0)), Fit::default());
    }
}
