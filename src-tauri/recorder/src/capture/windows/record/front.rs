//! Window telemetry on Windows (`telemetry/windows.jsonl`, rules in `telemetry::windows`): which
//! program's window is in front on the recorded display, looked at every 100 ms on its own
//! thread, like the mouse stream's cadence. A poll and not a hook: a switch shorter than that
//! never moves the editor's crop anyway, and nothing runs inside the user's input.
//!
//! Never a window's title: only its handle as an opaque id, the executable's file name, its
//! kind and its box.
use super::clock::RecordingClock;
use super::mouse::SharedGeometry;
use crate::capture::windows::sources::process_file_name;
use crate::telemetry::windows::{classify, Bounds, Front, WindowTelemetry, WindowTraits};
use ::windows::Win32::Foundation::{HWND, RECT};
use ::windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use ::windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    GetAncestor, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongPtrW,
    GetWindowThreadProcessId, IsZoomed, GA_ROOT, GWL_STYLE, GW_OWNER, WS_CAPTION, WS_POPUP,
};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

const POLL_INTERVAL: Duration = Duration::from_millis(100);
/// The file is flushed this often, like the mouse stream.
const FLUSH_EVERY: u32 = 10;

pub struct FrontTracker {
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<(), String>>>,
}

impl FrontTracker {
    /// Create `windows.jsonl` and start looking. Only for a display: the crop means nothing
    /// for a recorded window or area, and the contract says to write no file then. Boxes are
    /// shares of the display the mouse stream normalizes against (`geometry`).
    pub fn start(
        project: &Path,
        geometry: SharedGeometry,
        clock: RecordingClock,
        paused: Arc<AtomicBool>,
    ) -> Result<Self, String> {
        let telemetry = WindowTelemetry::create(project, "windows")?;
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker = std::thread::Builder::new()
            .name("aeroshoot-windows".into())
            .spawn(move || {
                // Window boxes in physical pixels, like the mouse geometry.
                unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
                run(telemetry, &geometry, &clock, &paused, &worker_stop)
            })
            .map_err(|e| format!("Could not start window tracking: {e}"))?;
        Ok(Self {
            stop,
            worker: Some(worker),
        })
    }

    /// Write the last records and close the file.
    pub fn stop(mut self) -> Result<(), String> {
        self.shutdown()
    }

    fn shutdown(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::SeqCst);
        match self.worker.take() {
            Some(worker) => worker
                .join()
                .map_err(|_| "Window telemetry stopped unexpectedly".to_string())?,
            None => Ok(()),
        }
    }
}

impl Drop for FrontTracker {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn run(
    mut telemetry: WindowTelemetry,
    geometry: &SharedGeometry,
    clock: &RecordingClock,
    paused: &AtomicBool,
    stop: &AtomicBool,
) -> Result<(), String> {
    // Nothing is recorded during the countdown.
    while clock.started_ago_us().is_none() {
        if stop.load(Ordering::SeqCst) {
            return telemetry.finish(0);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let own_pid = std::process::id();
    let mut ticks = 0u32;
    while !stop.load(Ordering::SeqCst) {
        let now = clock.started_ago_us().unwrap_or(0);
        if paused.load(Ordering::SeqCst) {
            telemetry.pause(now);
        } else {
            telemetry.resume(now)?;
            let display = geometry
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|(_, bounds)| *bounds));
            if let Some(display) = display {
                match front_window(display, own_pid) {
                    // Our own window (the recording bar): the program under it stays in front.
                    Seen::Own => {}
                    Seen::Front(front) => telemetry.observe(now, front)?,
                }
            }
        }
        ticks += 1;
        if ticks.is_multiple_of(FLUSH_EVERY) {
            telemetry.flush()?;
        }
        std::thread::sleep(POLL_INTERVAL);
    }
    telemetry.finish(clock.started_ago_us().unwrap_or(0))
}

enum Seen {
    Own,
    Front(Option<Front>),
}

/// The window in front, on the display at `display` (x, y, width, height in physical pixels).
fn front_window(display: (f64, f64, f64, f64), own_pid: u32) -> Seen {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_invalid() {
        return Seen::Front(None);
    }
    let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
    let hwnd = if root.is_invalid() { hwnd } else { root };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid == own_pid {
        return Seen::Own;
    }
    Seen::Front(describe(hwnd, pid, display))
}

fn describe(hwnd: HWND, pid: u32, display: (f64, f64, f64, f64)) -> Option<Front> {
    let mut cloaked: u32 = 0;
    let cloaked_read = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        )
    };
    if cloaked_read.is_ok() && cloaked != 0 {
        return None;
    }
    let mut rect = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    let (x, y, w, h) = display;
    let bounds = Bounds::on_display(
        (
            f64::from(rect.left),
            f64::from(rect.top),
            f64::from(rect.right),
            f64::from(rect.bottom),
        ),
        (x, y, w, h),
    )?;
    let mut buffer = [0u16; 256];
    let class_len = unsafe { GetClassNameW(hwnd, &mut buffer) }.max(0) as usize;
    let class = String::from_utf16_lossy(&buffer[..class_len]);
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let owned = unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
    let traits = WindowTraits {
        class: &class,
        popup: style & WS_POPUP.0 != 0,
        caption: style & WS_CAPTION.0 == WS_CAPTION.0,
        owned,
    };
    Some(Front {
        id: format!("0x{:08X}", hwnd.0 as usize),
        app: process_file_name(pid),
        role: classify(&traits, bounds),
        bounds,
        maximized: unsafe { IsZoomed(hwnd) }.as_bool(),
    })
}
