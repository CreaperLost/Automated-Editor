//! The recorder as `aeroedits record --from-editor` runs it: a process with no window of its own,
//! driven over the control pipe. The editor's Record page is its window.
use crate::commands::AppState;
use crate::control::{self, pipe, Controller, Host, Key};
use crate::hotkeys::{self, HotkeyAction};
use std::sync::{Arc, OnceLock};

type Remote = Arc<Controller<Headless>>;

static REMOTE: OnceLock<Remote> = OnceLock::new();

struct Headless {
    state: AppState,
    /// Starts the editor again; its Record page then finds the recording.
    open_editor: Box<dyn Fn() -> Result<(), String> + Send + Sync>,
}

impl Host for Headless {
    fn state(&self) -> &AppState {
        &self.state
    }

    fn has_window(&self) -> bool {
        false
    }

    fn show(&self) -> Result<(), String> {
        (self.open_editor)()
    }

    fn set_keys(&self, record: bool, stop: bool) -> Result<(), String> {
        hotkeys::set(record, stop, |action| {
            let Some(remote) = REMOTE.get().cloned() else {
                return;
            };
            let key = match action {
                HotkeyAction::Record => Key::Record,
                HotkeyAction::Stop => Key::Stop,
            };
            // Starting and stopping take a while, and the key thread waits for the next press.
            std::thread::spawn(move || remote.press(key));
        })
    }

    fn changed(&self) {}

    fn quit(&self) {
        // Quitting now would leave the project without its gameplay. An import that hangs ends
        // by itself.
        while self.state.gameplay.is_importing() {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        std::process::exit(0);
    }
}

/// Serves the editor until nothing needs this process. Returns at once when another recorder
/// listens already: that one is the editor's.
pub fn run(open_editor: impl Fn() -> Result<(), String> + Send + Sync + 'static) {
    // Screen sizes and pointer positions in real pixels, as a window of its own would have them.
    unsafe {
        let _ = ::windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            ::windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    let remote = Controller::new(Headless {
        state: AppState::default(),
        open_editor: Box::new(open_editor),
    });
    if REMOTE.set(remote.clone()).is_err() {
        return;
    }
    let listening = pipe::endpoint().and_then(|name| pipe::serve(name, remote.clone()));
    if let Err(error) = listening {
        eprintln!("[recorder] {error}");
        return;
    }
    remote.expect_editor();
    loop {
        std::thread::park();
    }
}

/// The flag the editor starts its recorder with.
pub const FLAG: &str = control::FLAG;
