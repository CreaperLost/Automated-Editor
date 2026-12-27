//! The recorder, driven from the Record page (STU-4, STU-5, REC-1). Recording always runs in a
//! process of its own: this app only says what to record and asks how it goes, so a frozen or
//! closed editor never costs a recording, and a game being recorded loses no frames to it.
//!
//! On Windows the recorder is part of this program (the `aero-recorder` crate, which came from
//! AeroShoot): this app starts itself again as `aeroedits record --from-editor`, which opens no
//! window and touches no camera before the page asks, and talks to it over a pipe of this Windows
//! account (`docs/architecture.md#recorder-control`). One connection stays open while the Record page shows or
//! something records ([`hold`]); each request is a connection of its own, one JSON line each way.
//! On a Mac an installed AeroShoot is only opened.
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};

/// The first version that can be driven.
#[cfg(target_os = "macos")]
const DRIVEN_SINCE: (u16, u16, u16) = (0, 2, 0);
const PROTOCOL: u64 = 1;
/// How long a started recorder may take to listen.
const START_WITHIN: Duration = Duration::from_secs(12);
/// How long an answer that waits for nothing may take.
const ANSWER_WITHIN: Duration = Duration::from_secs(8);

/// The recorder on this computer.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub installed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// It can be driven from the Record page; else it is only opened.
    pub driven: bool,
    #[serde(skip)]
    program: Option<PathBuf>,
}

/// The recorder as the window shows it.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecorderView {
    #[serde(flatten)]
    pub recorder: Installed,
    /// How its session stands, while connected (AeroShoot's `status`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session: Option<Value>,
}

/// Debug builds only: `AEROEDITS_RECORDER_DEV=<name>` drives the recorder's `fake_recorder`
/// (`cargo run -p aero-recorder --example fake_recorder -- <name> <folder>`), which
/// records nothing, or a development copy of it, on a pipe of its own.
fn dev_name() -> Option<String> {
    #[cfg(debug_assertions)]
    if let Ok(name) = std::env::var("AEROEDITS_RECORDER_DEV") {
        let name: String = name
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(16)
            .collect();
        return Some(name).filter(|n| !n.is_empty());
    }
    None
}

/// Where AeroShoot is installed on a Mac.
#[cfg(target_os = "macos")]
fn places() -> Vec<PathBuf> {
    let mut found = Vec::new();
    {
        found.push("/Applications/AeroShoot.app".into());
        if let Some(home) = dirs::home_dir() {
            found.push(home.join("Applications/AeroShoot.app"));
        }
    }
    found
}

/// The arguments this program records with, in a process of its own.
pub const RECORD_ARGS: [&str; 2] = ["record", "--from-editor"];

/// The recorder is this program, on Windows.
#[cfg(not(target_os = "macos"))]
pub fn installed() -> Installed {
    Installed {
        installed: true,
        version: Some(RECORDER_VERSION.into()),
        driven: cfg!(windows),
        program: std::env::current_exe().ok(),
    }
}

/// The recorder's version, for the page and the protocol check.
pub const RECORDER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The newest AeroShoot installed (a Mac).
#[cfg(target_os = "macos")]
pub fn installed() -> Installed {
    if dev_name().is_some() {
        return Installed {
            installed: true,
            version: Some("development".into()),
            driven: cfg!(windows),
            program: None,
        };
    }
    let newest = places()
        .into_iter()
        .filter(|path| path.exists())
        .map(|path| (file_version(&path), path))
        .max_by_key(|(version, _)| version.unwrap_or_default());
    let Some((version, program)) = newest else {
        return Installed::default();
    };
    Installed {
        installed: true,
        version: version.map(|(a, b, c)| format!("{a}.{b}.{c}")),
        driven: cfg!(windows) && version.is_some_and(|v| v >= DRIVEN_SINCE),
        program: Some(program),
    }
}

/// The version a Windows program carries in its file.
#[cfg(windows)]
#[allow(dead_code)]
fn file_version(path: &Path) -> Option<(u16, u16, u16)> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
    };
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(wide.as_ptr(), std::ptr::null_mut());
        if size == 0 {
            return None;
        }
        // u32s keep the block, which holds a VS_FIXEDFILEINFO, aligned.
        let mut block = vec![0u32; (size as usize).div_ceil(4)];
        if GetFileVersionInfoW(wide.as_ptr(), 0, size, block.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut info: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let root = [b'\\' as u16, 0];
        let found = VerQueryValueW(block.as_ptr().cast(), root.as_ptr(), &mut info, &mut len);
        if found == 0 || (len as usize) < std::mem::size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let info = &*(info as *const VS_FIXEDFILEINFO);
        let (high, low) = (info.dwFileVersionMS, info.dwFileVersionLS);
        Some(((high >> 16) as u16, high as u16, (low >> 16) as u16))
    }
}

#[cfg(target_os = "macos")]
fn file_version(_: &Path) -> Option<(u16, u16, u16)> {
    None
}

/// `aeroedits record --from-editor`: serves the Record page until nothing needs the recorder.
/// When the editor goes away during a recording that no key can end, it opens the editor again.
pub fn run_recorder() -> i32 {
    #[cfg(windows)]
    {
        aero_recorder::editor::run(|| {
            let editor = std::env::current_exe().map_err(|e| e.to_string())?;
            start(&editor, &[])
        });
        0
    }
    #[cfg(not(windows))]
    {
        eprintln!("Recording from Aero Studio works on Windows only for now.");
        1
    }
}

/// Opens AeroShoot's own window (a Mac). On Windows the Record page is the recorder's window.
pub fn open_window() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let program = installed()
            .program
            .ok_or("AeroShoot is not installed on this computer")?;
        start(&program, &[])
    }
    #[cfg(not(target_os = "macos"))]
    Err("The recorder has no window of its own: the Record page shows it".into())
}

/// Starts the recorder as a program of its own: it must outlive this app, so it is never tied to it
/// ([`crate::tied`]).
fn start(program: &Path, args: &[&str]) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut command = std::process::Command::new("open");
        command.arg(program);
        command
    };
    #[cfg(not(target_os = "macos"))]
    let mut command = std::process::Command::new(program);
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("The recorder did not start: {e}"))
}

fn endpoint() -> Result<crate::mcp::ipc::Endpoint, String> {
    let mut endpoint = crate::mcp::ipc::account_endpoint("aeroedits-recorder")?;
    if let Some(name) = dev_name() {
        endpoint.0 = format!("{}-{name}", endpoint.0);
    }
    Ok(endpoint)
}

/// The connection that tells the recorder this app is there.
struct Held {
    open: Arc<AtomicBool>,
    reader: tokio::task::JoinHandle<()>,
}

impl Drop for Held {
    fn drop(&mut self) {
        self.reader.abort();
    }
}

static HELD: tokio::sync::Mutex<Option<Held>> = tokio::sync::Mutex::const_new(None);

/// One request and its answer on a connection of its own, which is handed back.
async fn converse(
    endpoint: &crate::mcp::ipc::Endpoint,
    request: &Value,
) -> Result<(Value, impl crate::mcp::ipc::Stream), String> {
    let mut pipe = crate::mcp::ipc::connect(endpoint)
        .await
        .map_err(|_| NOT_RUNNING.to_string())?;
    let gone = |e: std::io::Error| format!("The recorder did not answer: {e}");
    pipe.write_all(format!("{request}\n").as_bytes())
        .await
        .map_err(gone)?;
    let mut line = String::new();
    BufReader::new(&mut pipe)
        .read_line(&mut line)
        .await
        .map_err(gone)?;
    let answer: Value =
        serde_json::from_str(&line).map_err(|_| "The recorder did not answer".to_string())?;
    if let Some(error) = answer["error"].as_str() {
        return Err(error.to_string());
    }
    Ok((answer["ok"].clone(), pipe))
}

const NOT_RUNNING: &str = "The recorder is not running";

/// Asks the recorder. Starting and stopping take as long as they take: the countdown, the files.
pub async fn ask(request: Value) -> Result<Value, String> {
    let waits = matches!(
        request["cmd"].as_str(),
        Some("start" | "stop" | "pause" | "resume")
    );
    let endpoint = endpoint()?;
    let talk = async {
        converse(&endpoint, &request)
            .await
            .map(|(answer, _)| answer)
    };
    if waits {
        return talk.await;
    }
    tokio::time::timeout(ANSWER_WITHIN, talk)
        .await
        .map_err(|_| "The recorder is not answering".to_string())?
}

/// Tells a running recorder that this app is there, until [`let_go`] or this app's end. Whether
/// one is there.
async fn hold() -> Result<bool, String> {
    let mut held = HELD.lock().await;
    if held.as_ref().is_some_and(|h| h.open.load(Ordering::SeqCst)) {
        return Ok(true);
    }
    *held = None;
    let endpoint = endpoint()?;
    let request = serde_json::json!({ "cmd": "hold" });
    let talk = converse(&endpoint, &request);
    let (hello, mut pipe) = match tokio::time::timeout(ANSWER_WITHIN, talk).await {
        Ok(Ok(connected)) => connected,
        Ok(Err(e)) if e == NOT_RUNNING => return Ok(false),
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err("The recorder is not answering".into()),
    };
    if hello["protocol"].as_u64() != Some(PROTOCOL) {
        return Err("The recorder and this app don't fit together: start Aero Studio again".into());
    }
    let open = Arc::new(AtomicBool::new(true));
    let still = open.clone();
    let reader = tokio::spawn(async move {
        let mut rest = [0u8; 64];
        while matches!(pipe.read(&mut rest).await, Ok(n) if n > 0) {}
        still.store(false, Ordering::SeqCst);
    });
    *held = Some(Held { open, reader });
    Ok(true)
}

/// How the recorder stands, without starting it: a recording made while this app was closed is
/// found again.
pub async fn view() -> RecorderView {
    let recorder = installed();
    let session = match recorder.driven && hold().await.unwrap_or(false) {
        true => ask(serde_json::json!({ "cmd": "status" })).await.ok(),
        false => None,
    };
    RecorderView { recorder, session }
}

/// Connects to the recorder, starting it (without a window) if it does not run.
pub async fn connect() -> Result<RecorderView, String> {
    let recorder = installed();
    if !recorder.driven {
        return Err("This AeroShoot can only be opened".into());
    }
    if !hold().await? {
        if let Some(program) = recorder.program.as_ref().filter(|_| dev_name().is_none()) {
            start(program, &RECORD_ARGS)?;
        }
        let since = Instant::now();
        while !hold().await? {
            if since.elapsed() > START_WITHIN {
                return Err("The recorder started, but did not answer. Close Aero Studio, open it again and try once more.".into());
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    Ok(view().await)
}

/// The Record page closed: an idle recorder may quit. While it records the connection stays.
pub async fn let_go() {
    let status = match ask(serde_json::json!({ "cmd": "status" })).await {
        Ok(status) => status,
        Err(_) => return,
    };
    if status["armed"].as_bool() == Some(true) {
        let _ = ask(serde_json::json!({ "cmd": "disarm" })).await;
    }
    if matches!(status["state"].as_str(), Some("idle" | "completed")) {
        *HELD.lock().await = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// This test program carries no version; Windows' own programs do.
    #[cfg(windows)]
    #[test]
    fn a_programs_version_is_read_from_its_file() {
        let explorer = PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("explorer.exe");
        assert!(file_version(&explorer).unwrap().0 >= 6);
        assert_eq!(file_version(Path::new("no such file.exe")), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_older_recorder_is_opened_not_driven() {
        assert!((0, 1, 9) < DRIVEN_SINCE && (0, 2, 0) >= DRIVEN_SINCE);
        assert!((1, 0, 0) >= DRIVEN_SINCE);
    }

    /// Against the recorder's `fake_recorder`, which records nothing:
    /// `AEROEDITS_RECORDER_DEV=test cargo test --lib recorder -- --ignored`
    #[test]
    #[ignore = "needs the recorder's fake_recorder running"]
    fn a_recorder_is_driven_from_start_to_end() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let view = connect().await.unwrap();
            assert_eq!(view.session.unwrap()["state"], "idle");
            let take = serde_json::json!({
                "cmd": "start", "partOf": "Test", "keys": false,
                "options": { "sourceId": "screen-main", "fps": 30, "resolution": "1080p" }
            });
            assert_eq!(ask(take).await.unwrap()["state"], "recording");
            // Leaving the page does not let go of a recording.
            let_go().await;
            assert!(HELD.lock().await.is_some());
            let ended = ask(serde_json::json!({ "cmd": "stop" })).await.unwrap();
            let folder = ended["finished"]["projectPath"].as_str().unwrap();
            assert!(crate::home::recording(Path::new(folder)).unwrap().finished);
            let_go().await;
            assert!(HELD.lock().await.is_none());
        });
    }
}
