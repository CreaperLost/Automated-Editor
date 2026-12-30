//! Window telemetry, `telemetry/windows.jsonl` version 1, as specified in the editor's
//! `docs/architecture.md#window-telemetry`: which program's window is in front on the recorded
//! display, and its box. The editor crops a big display to it and Home's search finds a program
//! by it (FIND-1).
//!
//! Privacy: never a window's title or contents. Only an opaque id, the executable's file name,
//! the window's kind and its box.
//!
//! The platform part only looks at the front window now and then and hands it to
//! [`WindowTelemetry::observe`]; the rules for what is written (a new window at once, a moving
//! one at most 4 times a second, paused stretches as gaps) live here so they are tested on
//! every platform.
use serde_json::json;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;

pub const VERSION: u64 = 1;
/// A box that changes is written at most this often (4 a second while dragged).
pub const MOVE_INTERVAL_US: u64 = 250_000;
/// Box changes smaller than this (a share of the display) are not a change.
const BOX_EPSILON: f64 = 0.002;

/// The kind of window in front.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Window,
    Dialog,
    Popup,
    Menu,
    Tooltip,
    Fullscreen,
}

impl Role {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Window => "window",
            Self::Dialog => "dialog",
            Self::Popup => "popup",
            Self::Menu => "menu",
            Self::Tooltip => "tooltip",
            Self::Fullscreen => "fullscreen",
        }
    }
}

/// What the platform knows of a window, for [`classify`].
#[derive(Debug, Clone, Default)]
pub struct WindowTraits<'a> {
    /// The window class (`#32768` is a menu on Windows).
    pub class: &'a str,
    /// A popup window (`WS_POPUP`).
    pub popup: bool,
    /// It has a title bar (`WS_CAPTION`).
    pub caption: bool,
    /// Another window owns it (a Save As dialog).
    pub owned: bool,
}

/// The window's kind, from the contract's platform notes: `menu` for `#32768`, `tooltip` for
/// tooltips, `popup` for a popup without a title bar, `dialog` for an owned window,
/// `fullscreen` when its box covers the display.
pub fn classify(traits: &WindowTraits, bounds: Bounds) -> Role {
    let class = traits.class.to_ascii_lowercase();
    if class == "#32768" {
        Role::Menu
    } else if class.contains("tooltips_class") {
        Role::Tooltip
    } else if bounds.covers_display() {
        Role::Fullscreen
    } else if traits.popup && !traits.caption {
        Role::Popup
    } else if traits.owned {
        Role::Dialog
    } else {
        Role::Window
    }
}

/// A box as a share of the recorded display: its top-left and size. It may reach past 0..1
/// where the window is partly off the display.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Bounds {
    /// `rect` (left, top, right, bottom) on the display at `display` (x, y, width, height),
    /// both in the same pixels. `None` for an empty window or one whose middle is off the
    /// display (it is on another one).
    pub fn on_display(rect: (f64, f64, f64, f64), display: (f64, f64, f64, f64)) -> Option<Self> {
        let (left, top, right, bottom) = rect;
        let (dx, dy, dw, dh) = display;
        if right <= left || bottom <= top || dw <= 0.0 || dh <= 0.0 {
            return None;
        }
        let bounds = Self {
            x: (left - dx) / dw,
            y: (top - dy) / dh,
            w: (right - left) / dw,
            h: (bottom - top) / dh,
        };
        let (mx, my) = (bounds.x + bounds.w / 2.0, bounds.y + bounds.h / 2.0);
        ((0.0..1.0).contains(&mx) && (0.0..1.0).contains(&my)).then_some(bounds)
    }

    fn covers_display(self) -> bool {
        self.x <= BOX_EPSILON
            && self.y <= BOX_EPSILON
            && self.x + self.w >= 1.0 - BOX_EPSILON
            && self.y + self.h >= 1.0 - BOX_EPSILON
    }

    fn near(self, other: Self) -> bool {
        (self.x - other.x).abs() < BOX_EPSILON
            && (self.y - other.y).abs() < BOX_EPSILON
            && (self.w - other.w).abs() < BOX_EPSILON
            && (self.h - other.h).abs() < BOX_EPSILON
    }
}

/// The window in front.
#[derive(Debug, Clone, PartialEq)]
pub struct Front {
    /// Opaque and stable while the window lives (the HWND in hex on Windows).
    pub id: String,
    /// The executable's file name (`Code.exe`) or bundle id.
    pub app: Option<String>,
    pub role: Role,
    pub bounds: Bounds,
    pub maximized: bool,
}

impl Front {
    /// The same window in the same state; its box may differ.
    fn same_window(&self, other: &Self) -> bool {
        self.id == other.id
            && self.app == other.app
            && self.role == other.role
            && self.maximized == other.maximized
    }
}

/// Writes `windows.jsonl`. Every call takes the recording clock's time.
pub struct WindowTelemetry {
    file: BufWriter<File>,
    seq: u64,
    /// What the file says is in front now (`Some(None)`: no window), and when it was written.
    written: Option<(Option<Front>, u64)>,
    /// A newer box of the written window, held back by [`MOVE_INTERVAL_US`].
    held: Option<Front>,
    /// Since when the recording is paused.
    paused_since: Option<u64>,
}

impl WindowTelemetry {
    /// Creates `telemetry/windows.jsonl` under `project` with its `capture` record.
    pub fn create(project: &Path, platform: &str) -> Result<Self, String> {
        let dir = project.join("telemetry");
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {dir:?}: {e}"))?;
        let path = dir.join("windows.jsonl");
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&path)
            .map_err(|e| format!("Could not create {path:?}: {e}"))?;
        let mut telemetry = Self {
            file: BufWriter::new(file),
            seq: 0,
            written: None,
            held: None,
            paused_since: None,
        };
        telemetry.write(json!({"t_us": 0, "kind": "capture", "platform": platform}))?;
        telemetry.flush()?;
        Ok(telemetry)
    }

    fn write(&mut self, mut record: serde_json::Value) -> Result<(), String> {
        record["version"] = json!(VERSION);
        record["seq"] = json!(self.seq);
        self.seq += 1;
        let line = serde_json::to_string(&record).map_err(|e| e.to_string())?;
        writeln!(self.file, "{line}").map_err(|e| format!("Could not write windows.jsonl: {e}"))
    }

    fn write_front(&mut self, t_us: u64, front: Option<Front>) -> Result<(), String> {
        let record = match &front {
            None => json!({"t_us": t_us, "kind": "front", "window": null}),
            Some(f) => {
                let mut record = json!({
                    "t_us": t_us,
                    "kind": "front",
                    "window": f.id,
                    "role": f.role.as_str(),
                    "bounds": {
                        "norm_x": f.bounds.x,
                        "norm_y": f.bounds.y,
                        "norm_w": f.bounds.w,
                        "norm_h": f.bounds.h,
                    },
                    "maximized": f.maximized,
                });
                if let Some(app) = &f.app {
                    record["app"] = json!(app);
                }
                record
            }
        };
        self.write(record)?;
        self.written = Some((front, t_us));
        self.held = None;
        Ok(())
    }

    /// What is in front at `t_us` (`None`: no app window on the recorded display). A new
    /// window is written at once; a box that changed waits until [`MOVE_INTERVAL_US`] after
    /// the last line, so a drag gives at most 4 lines a second and ends on where it settled.
    pub fn observe(&mut self, t_us: u64, front: Option<Front>) -> Result<(), String> {
        if self.paused_since.is_some() {
            return Ok(());
        }
        let Some((written, written_us)) = &self.written else {
            return self.write_front(t_us, front);
        };
        let written_us = *written_us;
        match (written, &front) {
            (None, None) => Ok(()),
            (Some(old), Some(new)) if old.same_window(new) => {
                if old.bounds.near(new.bounds) {
                    // Back where the file says: nothing held is newer.
                    self.held = None;
                } else {
                    self.held = front;
                }
                self.flush_held(t_us, written_us)
            }
            _ => self.write_front(t_us, front),
        }
    }

    fn flush_held(&mut self, t_us: u64, written_us: u64) -> Result<(), String> {
        if self.held.is_some() && t_us.saturating_sub(written_us) >= MOVE_INTERVAL_US {
            let held = self.held.take();
            self.write_front(t_us, held)?;
        }
        Ok(())
    }

    /// The recording paused at `t_us`: nothing is written until [`resume`](Self::resume).
    pub fn pause(&mut self, t_us: u64) {
        self.paused_since.get_or_insert(t_us);
    }

    /// The recording goes on at `t_us`: the paused stretch is a `gap`, and the window in front
    /// is written again from here.
    pub fn resume(&mut self, t_us: u64) -> Result<(), String> {
        if let Some(start) = self.paused_since.take() {
            self.gap(start, t_us, "recording_paused")?;
            self.written = None;
            self.held = None;
        }
        Ok(())
    }

    /// A stretch where the front window was not seen.
    pub fn gap(&mut self, start_us: u64, end_us: u64, reason: &str) -> Result<(), String> {
        self.write(json!({
            "t_us": end_us,
            "kind": "gap",
            "reason": reason,
            "start_us": start_us,
            "end_us": end_us.max(start_us),
        }))
    }

    pub fn flush(&mut self) -> Result<(), String> {
        self.file
            .flush()
            .map_err(|e| format!("Could not write windows.jsonl: {e}"))
    }

    /// The recording ended at `t_us`: a held box is written, a pause closed, the file flushed.
    pub fn finish(mut self, t_us: u64) -> Result<(), String> {
        self.resume(t_us)?;
        if let Some(held) = self.held.take() {
            self.write_front(t_us, Some(held))?;
        }
        self.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn front(id: &str, x: f64) -> Option<Front> {
        Some(Front {
            id: id.into(),
            app: Some("Code.exe".into()),
            role: Role::Window,
            bounds: Bounds {
                x,
                y: 0.1,
                w: 0.5,
                h: 0.6,
            },
            maximized: false,
        })
    }

    fn lines(project: &Path) -> Vec<serde_json::Value> {
        std::fs::read_to_string(project.join("telemetry/windows.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    #[test]
    fn writes_a_new_window_at_once_and_a_drag_four_times_a_second() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = WindowTelemetry::create(dir.path(), "windows").unwrap();
        t.observe(0, front("0x1", 0.1)).unwrap();
        t.observe(100_000, front("0x1", 0.1)).unwrap();
        // A drag, seen every 100 ms: held, then written 250 ms after the last line.
        for (i, x) in [0.12, 0.14, 0.16, 0.18, 0.2].iter().enumerate() {
            t.observe(200_000 + i as u64 * 100_000, front("0x1", *x))
                .unwrap();
        }
        // Another program comes in front: at once.
        t.observe(700_000, front("0x2", 0.3)).unwrap();
        t.observe(800_000, None).unwrap();
        t.observe(900_000, None).unwrap();
        t.finish(1_000_000).unwrap();
        let lines = lines(dir.path());
        let kinds: Vec<(&str, u64)> = lines
            .iter()
            .map(|l| (l["kind"].as_str().unwrap(), l["t_us"].as_u64().unwrap()))
            .collect();
        assert_eq!(
            kinds,
            [
                ("capture", 0),
                ("front", 0),
                ("front", 300_000),
                ("front", 600_000),
                ("front", 700_000),
                ("front", 800_000),
            ]
        );
        assert!(lines
            .iter()
            .enumerate()
            .all(|(i, l)| l["seq"] == i as u64 && l["version"] == 1));
        assert_eq!(lines[1]["window"], "0x1");
        assert_eq!(lines[1]["app"], "Code.exe");
        assert_eq!(lines[1]["role"], "window");
        assert_eq!(lines[1]["bounds"]["norm_w"], 0.5);
        assert_eq!(lines[3]["bounds"]["norm_x"], 0.2);
        assert_eq!(lines[4]["window"], "0x2");
        assert!(lines[5]["window"].is_null());
        assert!(lines[5].get("app").is_none());
    }

    #[test]
    fn a_drag_that_ends_is_written_where_it_settled() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = WindowTelemetry::create(dir.path(), "windows").unwrap();
        t.observe(0, front("0x1", 0.1)).unwrap();
        t.observe(100_000, front("0x1", 0.3)).unwrap();
        t.finish(150_000).unwrap();
        let lines = lines(dir.path());
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[2]["bounds"]["norm_x"], 0.3);
        // Moved and back within one interval: nothing new.
        let dir = tempfile::tempdir().unwrap();
        let mut t = WindowTelemetry::create(dir.path(), "windows").unwrap();
        t.observe(0, front("0x1", 0.1)).unwrap();
        t.observe(100_000, front("0x1", 0.3)).unwrap();
        t.observe(200_000, front("0x1", 0.1)).unwrap();
        t.observe(400_000, front("0x1", 0.1)).unwrap();
        t.finish(500_000).unwrap();
        assert_eq!(super::tests::lines(dir.path()).len(), 2);
    }

    #[test]
    fn a_pause_is_a_gap_and_the_window_is_written_again_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = WindowTelemetry::create(dir.path(), "windows").unwrap();
        t.observe(0, front("0x1", 0.1)).unwrap();
        t.pause(1_000_000);
        t.observe(2_000_000, front("0x2", 0.1)).unwrap();
        t.resume(3_000_000).unwrap();
        t.observe(3_000_000, front("0x1", 0.1)).unwrap();
        t.finish(4_000_000).unwrap();
        let lines = lines(dir.path());
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[2]["kind"], "gap");
        assert_eq!(lines[2]["reason"], "recording_paused");
        assert_eq!(lines[2]["start_us"], 1_000_000);
        assert_eq!(lines[2]["end_us"], 3_000_000);
        assert_eq!(lines[3]["window"], "0x1");
        assert_eq!(lines[3]["t_us"], 3_000_000);
    }

    #[test]
    fn boxes_are_shares_of_the_display_and_another_display_is_none() {
        let display = (1920.0, 0.0, 1920.0, 1080.0);
        let b = Bounds::on_display((2112.0, 108.0, 3072.0, 972.0), display).unwrap();
        assert!((b.x - 0.1).abs() < 1e-9 && (b.y - 0.1).abs() < 1e-9);
        assert!((b.w - 0.5).abs() < 1e-9 && (b.h - 0.8).abs() < 1e-9);
        // Partly off the display: kept, past 0..1.
        let b = Bounds::on_display((1800.0, 0.0, 2400.0, 500.0), display).unwrap();
        assert!(b.x < 0.0);
        // On the display to the left.
        assert!(Bounds::on_display((100.0, 100.0, 900.0, 700.0), display).is_none());
        assert!(Bounds::on_display((2000.0, 100.0, 2000.0, 700.0), display).is_none());
    }

    #[test]
    fn windows_get_their_kind() {
        let window = Bounds {
            x: 0.1,
            y: 0.1,
            w: 0.5,
            h: 0.5,
        };
        let whole = Bounds {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
        };
        let traits = |class, popup, caption, owned| WindowTraits {
            class,
            popup,
            caption,
            owned,
        };
        assert_eq!(
            classify(&traits("#32768", true, false, false), window),
            Role::Menu
        );
        assert_eq!(
            classify(&traits("tooltips_class32", true, false, false), window),
            Role::Tooltip
        );
        assert_eq!(
            classify(&traits("Chrome_WidgetWin_1", false, true, false), whole),
            Role::Fullscreen
        );
        assert_eq!(
            classify(&traits("X", true, false, false), window),
            Role::Popup
        );
        assert_eq!(
            classify(&traits("#32770", true, true, true), window),
            Role::Dialog
        );
        assert_eq!(
            classify(&traits("Notepad", false, true, false), window),
            Role::Window
        );
    }

    /// The editor's reader takes what this writes (the same contract, its own crate).
    #[test]
    fn the_file_follows_the_contract() {
        let dir = tempfile::tempdir().unwrap();
        let mut t = WindowTelemetry::create(dir.path(), "windows").unwrap();
        t.observe(0, front("0x000A12F4", 0.052)).unwrap();
        t.finish(10).unwrap();
        let lines = lines(dir.path());
        assert_eq!(lines[0]["platform"], "windows");
        for key in [
            "version",
            "seq",
            "t_us",
            "kind",
            "window",
            "app",
            "role",
            "bounds",
            "maximized",
        ] {
            assert!(lines[1].get(key).is_some(), "{key}");
        }
    }
}
