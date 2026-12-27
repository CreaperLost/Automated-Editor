//! Lets the editor drive the recorder over a private local connection (its Record page), while
//! recording stays in this process: an editor that hangs or closes never costs a recording.
//!
//! The editor starts its recorder as `aeroedits record --from-editor`. No window opens and no
//! camera or microphone is touched until the page turns the preview on or a recording starts. One
//! connection stays open for as long as the editor runs (`hold`); every other request is a
//! connection of its own, one JSON line each way. When the editor goes away, an idle recorder
//! quits, and one that is recording carries on: with the global keys on, Page Down ends it;
//! without them the recorder opens the editor again, whose Record page shows the recording.
//!
//! The protocol is described in `docs/architecture.md#recorder-control`.
#[cfg(windows)]
pub mod pipe;

use crate::capture;
use crate::commands::{self, AppState, StartRecordingOptions};
use crate::session::SessionState;
use parking_lot::Mutex;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub const PROTOCOL: u32 = 1;
/// Starts the recorder for the editor, without a window.
pub const FLAG: &str = "--from-editor";
/// How long an idle recorder without a window waits for the editor to come back.
const GRACE: Duration = Duration::from_secs(5);
/// How long a recorder just started waits for the editor's first connection.
const FIRST: Duration = Duration::from_secs(20);

/// What the editor sends.
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "camelCase")]
pub enum Request {
    Hello,
    /// The connection stays open for as long as the editor runs.
    Hold,
    /// Screens, windows, cameras and microphones.
    Devices,
    Status,
    /// Page Up starts this recording from any app, until `disarm`.
    Arm(Box<Take>),
    Disarm,
    /// Answers once it records, after the countdown.
    Start(Box<Take>),
    Pause,
    Resume,
    Stop,
    /// Opens the editor again, when it went away during a recording.
    Show,
    /// Turns the live preview and sound meters on or off. A recording owns them while it runs.
    Preview(Box<Watch>),
    /// Whether the NVIDIA app can record the game here (`gameplay::check`).
    Nvidia,
    /// The newest preview picture (when it changed since `since`) and sound levels.
    Look {
        #[serde(default)]
        since: Option<u64>,
    },
}

/// What the Record page's preview shows.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watch {
    pub on: bool,
    #[serde(default)]
    pub source_id: Option<String>,
    #[serde(default = "yes")]
    pub capture_screen: bool,
    #[serde(default)]
    pub capture_system_audio: bool,
    #[serde(default)]
    pub camera_id: Option<String>,
    #[serde(default)]
    pub mic_id: Option<String>,
    #[serde(default)]
    pub mic_gain_db: f64,
}

fn yes() -> bool {
    true
}

/// A recording to make.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Take {
    pub options: StartRecordingOptions,
    /// The video it is for: the recording is called "<video> - Part N", the first free N.
    #[serde(default)]
    pub part_of: Option<String>,
    /// Page Up pauses and resumes it, Page Down ends it, from any app.
    #[serde(default)]
    pub keys: bool,
}

/// A press of a global recording key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Record,
    Stop,
}

/// What the recorder's shell (its window, keys and process) does for the controller.
pub trait Host: Send + Sync + 'static {
    fn state(&self) -> &AppState;
    fn has_window(&self) -> bool;
    fn show(&self) -> Result<(), String>;
    /// Registers exactly these global keys; a press comes back through [`Controller::press`].
    fn set_keys(&self, record: bool, stop: bool) -> Result<(), String>;
    /// The session changed without the window asking for it.
    fn changed(&self);
    fn quit(&self);
}

pub struct Controller<H: Host> {
    host: H,
    /// What Page Up starts.
    armed: Mutex<Option<Take>>,
    /// The keys belong to the recording the editor started.
    keys: AtomicBool,
    /// Why the keys, or a recording they started, did not work.
    problem: Mutex<Option<String>>,
    /// One key press at a time: a second one during a transition does nothing.
    pressing: Mutex<()>,
    /// The editors connected now, and whether one ever was.
    holders: AtomicUsize,
    held: AtomicBool,
}

impl<H: Host> Controller<H> {
    pub fn new(host: H) -> Arc<Self> {
        Arc::new(Self {
            host,
            armed: Mutex::new(None),
            keys: AtomicBool::new(false),
            problem: Mutex::new(None),
            pressing: Mutex::new(()),
            holders: AtomicUsize::new(0),
            held: AtomicBool::new(false),
        })
    }

    /// Answers one request with one JSON line. `hold` is the connection's own business.
    pub fn answer(self: &Arc<Self>, line: &str) -> Value {
        let answer = serde_json::from_str::<Request>(line)
            .map_err(|e| format!("Not a request this recorder knows: {e}"))
            .and_then(|request| self.handle(request));
        match answer {
            Ok(value) => json!({ "ok": value }),
            Err(message) => json!({ "error": message }),
        }
    }

    fn handle(self: &Arc<Self>, request: Request) -> Result<Value, String> {
        let state = self.host.state();
        match request {
            Request::Hello | Request::Hold => Ok(json!({
                "protocol": PROTOCOL,
                "version": env!("CARGO_PKG_VERSION"),
            })),
            Request::Devices => {
                let devices = commands::list_devices_impl();
                Ok(json!({
                    "sources": commands::list_capture_sources_impl(),
                    "cameras": devices.cameras,
                    "mics": devices.mics,
                    "permissions": commands::get_permission_status_impl(state),
                }))
            }
            Request::Status => self.status(),
            Request::Arm(take) => {
                // The window has keys and settings of its own.
                if self.host.has_window() {
                    return Err("The recorder's own window is open: its own keys work there".into());
                }
                *self.armed.lock() = Some(*take);
                self.apply_keys();
                self.status()
            }
            Request::Disarm => {
                *self.armed.lock() = None;
                self.apply_keys();
                self.status()
            }
            Request::Start(take) => {
                self.start(*take)?;
                self.status()
            }
            Request::Pause => {
                let done = commands::pause_recording_impl(state).map(|_| ());
                self.after(done)
            }
            Request::Resume => {
                let done = commands::resume_recording_impl(state).map(|_| ());
                self.after(done)
            }
            Request::Stop => {
                let done = self.stop();
                self.after(done)
            }
            Request::Show => {
                *self.armed.lock() = None;
                self.apply_keys();
                self.host.show()?;
                self.status()
            }
            Request::Preview(watch) => {
                self.preview(&watch)?;
                Ok(json!({ "on": watch.on }))
            }
            Request::Nvidia => crate::gameplay::check()
                .and_then(|check| serde_json::to_value(check).map_err(|e| e.to_string())),
            Request::Look { since } => {
                serde_json::to_value(crate::look::look(since)).map_err(|e| e.to_string())
            }
        }
    }

    fn preview(&self, watch: &Watch) -> Result<(), String> {
        let state = self.host.state();
        let _one = state.command_lock.lock();
        // A recording owns the devices and feeds the same picture itself.
        if state.active_session.read().is_some() {
            return Ok(());
        }
        if !watch.on {
            capture::preview::stop();
            return Ok(());
        }
        let source = watch.source_id.as_deref().filter(|s| !s.is_empty());
        if watch.capture_screen && source.is_none() {
            return Err("Pick a screen or window to see it".into());
        }
        capture::preview::start(
            source.unwrap_or_default(),
            watch.capture_screen,
            watch.capture_system_audio,
            watch.camera_id.as_deref().filter(|c| !c.is_empty()),
            watch.mic_id.as_deref().filter(|m| !m.is_empty()),
            watch.mic_gain_db,
        )
    }

    fn after(&self, done: Result<(), String>) -> Result<Value, String> {
        self.host.changed();
        done?;
        self.status()
    }

    fn status(&self) -> Result<Value, String> {
        let state = self.host.state();
        let mut status = serde_json::to_value(commands::get_session_status_impl(state))
            .map_err(|e| e.to_string())?;
        status["window"] = json!(self.host.has_window());
        status["armed"] = json!(self.armed.lock().is_some());
        status["keys"] = json!(self.keys.load(Ordering::SeqCst));
        status["problem"] = json!(*self.problem.lock());
        // The recording that ended last.
        status["finished"] = json!(*state.last_stop_result.read());
        // NVIDIA's gameplay being added to the recording that ended.
        status["gameplay"] = json!(state.gameplay.status());
        Ok(status)
    }

    fn active(&self) -> bool {
        self.host.state().active_session.read().is_some()
    }

    fn start(&self, take: Take) -> Result<(), String> {
        *self.problem.lock() = None;
        let state = self.host.state();
        if self.active() {
            return Err("The recorder is recording already".into());
        }
        let mut options = take.options;
        if let Some(video) = take.part_of.as_deref().filter(|v| !v.trim().is_empty()) {
            let parent = commands::resolve_project_parent(
                options.project_dir.as_deref(),
                &state.project_base_dir,
            )?;
            options.project_name = Some(next_part(&parent, video.trim()));
        }
        let started = commands::start_recording_impl(state, options);
        if started.is_ok() {
            self.keys.store(take.keys, Ordering::SeqCst);
        }
        self.apply_keys();
        self.host.changed();
        started.map(|_| ())
    }

    fn stop(&self) -> Result<(), String> {
        let done = commands::stop_recording_impl(self.host.state()).map(|_| ());
        if !self.active() {
            self.keys.store(false, Ordering::SeqCst);
        }
        self.apply_keys();
        done
    }

    /// Whether the global keys are the editor's now; the window leaves them alone then.
    pub fn owns_keys(&self) -> bool {
        self.keys.load(Ordering::SeqCst) || self.armed.lock().is_some()
    }

    /// Takes the keys that have a use now; whether they could be taken.
    fn apply_keys(&self) -> bool {
        let (keys, armed) = (
            self.keys.load(Ordering::SeqCst),
            self.armed.lock().is_some(),
        );
        // Registered keys do nothing in other apps, so each is taken only while it has a use.
        match self.host.set_keys(keys || armed, keys) {
            Ok(()) => true,
            Err(message) => {
                *self.problem.lock() = Some(message);
                false
            }
        }
    }

    /// A global key was pressed while [`Self::owns_keys`].
    pub fn press(self: &Arc<Self>, key: Key) {
        let Some(_one) = self.pressing.try_lock() else {
            return;
        };
        let state = self.host.state();
        let done = match (state.state_machine.current(), key) {
            (SessionState::Recording, Key::Record) => {
                commands::pause_recording_impl(state).map(|_| ())
            }
            (SessionState::Paused, Key::Record) => {
                commands::resume_recording_impl(state).map(|_| ())
            }
            (SessionState::Recording | SessionState::Paused, Key::Stop) => self.stop(),
            (SessionState::Idle | SessionState::Completed | SessionState::Error, Key::Record)
                if !self.active() =>
            {
                let armed = self.armed.lock().clone();
                match armed {
                    // Already in the game: no countdown.
                    Some(mut take) => {
                        take.options.start_delay_ms = 0;
                        self.start(take)
                    }
                    None => Ok(()),
                }
            }
            _ => Ok(()),
        };
        if let Err(message) = done {
            *self.problem.lock() = Some(message);
        }
        self.host.changed();
        self.rest();
    }

    /// The editor connected.
    pub fn hold(&self) {
        self.held.store(true, Ordering::SeqCst);
        self.holders.fetch_add(1, Ordering::SeqCst);
    }

    /// The editor's connection ended: it closed, or it was ended by force.
    pub fn let_go(self: &Arc<Self>) {
        if self.holders.fetch_sub(1, Ordering::SeqCst) > 1 {
            return;
        }
        *self.armed.lock() = None;
        // Nobody looks at the preview now, and the camera's light should go off.
        if !self.active() {
            let _one = self.host.state().command_lock.lock();
            capture::preview::stop();
        }
        let registered = self.apply_keys();
        // A recording goes on. There must be a way to end it: the keys, or a window.
        let busy =
            self.active() || self.host.state().state_machine.current() == SessionState::Preparing;
        let keys = registered && self.keys.load(Ordering::SeqCst);
        if busy && !keys && !self.host.has_window() {
            if let Err(message) = self.host.show() {
                eprintln!("[recorder] Opening the editor again after it closed failed: {message}");
            }
        }
        self.rest();
    }

    /// Quits when nothing needs this process: no window, no recording and no editor.
    fn rest(self: &Arc<Self>) {
        let me = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(GRACE);
            me.quit_if_idle();
        });
    }

    fn quit_if_idle(&self) {
        let needed = self.host.has_window()
            || self.holders.load(Ordering::SeqCst) > 0
            || self.active()
            || self.host.state().state_machine.current() == SessionState::Preparing;
        if !needed {
            self.host.quit();
        }
    }

    /// Without a window, an editor must connect soon after the start.
    pub fn expect_editor(self: &Arc<Self>) {
        let me = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(FIRST);
            if !me.held.load(Ordering::SeqCst) {
                me.quit_if_idle();
            }
        });
    }
}

/// The first "<video> - Part N" with no folder in `parent`, with or without `.aero`.
fn next_part(parent: &Path, video: &str) -> String {
    let taken: std::collections::HashSet<String> = std::fs::read_dir(parent)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().to_lowercase())
                .map(|name| name.trim_end_matches(".aero").to_string())
                .collect()
        })
        .unwrap_or_default();
    // Compared as the folder will be named, and short enough to keep the number.
    let video: String = video.chars().take(60).collect();
    (1..)
        .map(|n| format!("{} - Part {n}", video.trim()))
        .find(|name| {
            let folder = crate::project::bundle_folder_name(name).to_lowercase();
            !taken.contains(folder.trim_end_matches(".aero"))
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
