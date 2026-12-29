//! The local MCP server: AI agents the user runs themselves (the Claude app, Claude Code,
//! Codex, Gemini CLI, Cursor, ...) connect to AeroEdits here and work on the open project.
//! AeroEdits calls no model of its own on this path; the agent's own plan pays for it.
//!
//! An agent starts `aeroedits --mcp-stdio` ([`bridge`]), which reaches this app over a
//! private pipe ([`ipc`]): only this computer's account that runs the app can open it, and
//! no network port is involved, so there is no token to keep. No tool runs scripts or
//! touches files outside the project. It is off until the user turns it on.
mod actions;
mod activity;
#[cfg(test)]
mod any_recordings_tests;
pub mod bridge;
pub mod cli;
pub mod clients;
mod clips;
mod closing;
mod colour;
mod effects;
mod faceless;
pub mod first_steps;
pub(crate) mod frames;
mod graphic_board;
pub(crate) mod graphic_checks;
mod hand_edit;
pub mod headless;
pub mod ipc;
mod layouts;
mod library;
pub(crate) mod look_check;
mod moments;
mod notes;
mod parts;
pub(crate) mod plan;
mod pop_words;
mod presets;
mod propose;
mod publish;
mod review;
mod script;
mod search;
pub mod skill;
pub mod storyboard;
#[cfg(test)]
pub(crate) mod tests_support;
pub mod tool_groups;
pub mod tools;
pub mod tracking;
mod video_research;
mod views;

use crate::commands::AppState;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;

const SETTINGS_FILE: &str = "mcp.json";
const ACTIVITY_KEPT: usize = 50;

/// What the server needs from the app around it.
pub trait Host: Send + Sync + 'static {
    fn state(&self) -> &AppState;
    /// Transcription and AI passes: one at a time, shared with the windows.
    fn transcripts(&self) -> &crate::commands::transcript::TranscriptState;
    /// The agent opened or created a project: the editor window shows it.
    fn project_opened(&self, _path: &str) {}
    /// A transcript changed (transcribed again): the windows reload words and captions.
    fn transcript_changed(&self) {}
    /// What agents are doing changed (a call started, progressed or ended).
    fn activity_changed(&self) {}
    /// The agent changed the project: the windows show the new revision.
    fn project_changed(&self) {}
    /// The agent proposed, withdrew or undid something: the Agent panel reloads.
    fn proposals_changed(&self) {}
    /// The agent started an export (of a short when `short`): the editor shows its progress as
    /// if started there.
    fn export_started(&self, _status: &crate::export::ExportStatus, _short: bool) {}
    /// The agent changed the joins to listen to: the Joins panel reloads and comes forward.
    fn joins_changed(&self) {}
    /// The agent closed one of the user's notes: the Notes panel reloads.
    fn notes_changed(&self) {}
    /// The agent moved the user's preview to `_at_us` to show them a moment: the editor
    /// leaves Shorts for the video and brings the playhead into view.
    fn show_moment(&self, _at_us: u64) {}
    /// The agent rewrote graphic `_id`: the preview says so once it shows it (AGT-6).
    fn graphic_updated(&self, _id: &str, _name: &str) {}
    /// The agent wrote `_target`'s title, description, tags or thumbnail: the Export page shows it.
    fn package_changed(&self, _target: &str) {}
    /// The retention review's guesses or a posted video's retention changed: the timeline's
    /// marks reload (VIEW-1).
    fn viewers_changed(&self) {}
    /// The agent wants to upload: the page to look it over opens (PUB-4).
    fn upload_asked(&self, _ask: &crate::commands::publish::UploadAsk) {}
    /// Accept proposals as they arrive.
    fn autopilot(&self) -> bool {
        false
    }
    /// Someone can accept proposals in an Agent panel (false for `aeroedits serve`).
    fn has_window(&self) -> bool {
        true
    }
    /// The app's AI review can run (a key is set): fillers use it unless told not to.
    fn ai_review_ready(&self) -> bool {
        actions::ai_key_ready()
    }
    /// The built-in local model is downloaded: fillers use it when no AI key is set.
    fn local_review_ready(&self) -> bool {
        crate::ai::local::ready()
    }
    /// The app's settings folder.
    fn config_dir(&self) -> std::path::PathBuf {
        crate::transcript::settings::config_dir()
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct McpSettings {
    pub enabled: bool,
    /// Agents' proposals are accepted as they arrive, without the user's review.
    pub autopilot: bool,
}

pub fn load_settings(dir: &Path) -> McpSettings {
    crate::files::load_json(&dir.join(SETTINGS_FILE)).unwrap_or_default()
}

fn save_settings(dir: &Path, settings: &McpSettings) -> Result<(), String> {
    crate::files::save_json(&dir.join(SETTINGS_FILE), settings)
}

/// One tool call, for the activity list in the app.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    /// The running call's id.
    pub id: u64,
    pub at: String,
    /// When it ended, in ms since 1970.
    pub ended_at_ms: u64,
    /// The agent's name for itself, such as `claude-ai` or `codex`.
    pub client: Option<String>,
    pub tool: String,
    /// What it did, in plain words ([`activity::label`]).
    pub label: String,
    pub ok: bool,
    /// The user stopped it, or the agent hung up: not a failure.
    pub stopped: bool,
    pub millis: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub enabled: bool,
    pub autopilot: bool,
    pub running: bool,
    /// The pipe (or socket) agents reach through the bridge.
    pub endpoint: Option<String>,
    pub error: Option<String>,
    /// Agents connected now, by the name each gave.
    pub connected: Vec<String>,
    /// Newest first.
    pub activity: Vec<Activity>,
    /// Calls still running, oldest first.
    pub working: Vec<Working>,
    /// This program; agents start it as `<it> --mcp-stdio`.
    pub bridge_command: Option<String>,
    /// The agent apps AeroEdits can add itself to.
    pub apps: Vec<clients::AppState>,
    /// The `aeroedits` skill in agents that read skills from disk.
    pub skills: Vec<skill::SkillState>,
}

/// A call an agent is waiting on, for the Agent panel.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Working {
    /// What [`stop_call`] takes.
    pub id: u64,
    pub client: Option<String>,
    pub tool: String,
    /// What it is doing, in plain words ([`activity::label`]).
    pub label: String,
    /// When it started, and when it last said how far it got, in ms since 1970.
    pub started_at_ms: u64,
    pub news_at_ms: u64,
    /// It may say nothing for long (rendering, exporting): never shown as stuck.
    pub may_be_quiet: bool,
    /// 0 to 1, once the call has said.
    pub fraction: Option<f64>,
    pub message: Option<String>,
    /// Asked to stop, and not finished yet.
    pub stopping: bool,
    #[serde(skip)]
    stop: Arc<tools::Stop>,
}

impl PartialEq for Working {
    fn eq(&self, other: &Self) -> bool {
        (
            self.id,
            &self.client,
            &self.tool,
            &self.label,
            self.started_at_ms,
            self.news_at_ms,
            self.fraction,
            &self.message,
            self.stopping,
        ) == (
            other.id,
            &other.client,
            &other.tool,
            &other.label,
            other.started_at_ms,
            other.news_at_ms,
            other.fraction,
            &other.message,
            other.stopping,
        )
    }
}

/// Stops the running call `id` (the user's Stop in the Agent panel). The call answers its agent
/// that it was stopped at its next step; calls that don't run long simply finish.
pub fn stop_call(dir: &Path, host: &dyn Host, id: u64) -> McpStatus {
    let stop = {
        let mut server = SERVER.lock();
        server.working.iter_mut().find(|w| w.id == id).map(|w| {
            w.stopping = true;
            w.stop.clone()
        })
    };
    if let Some(stop) = stop {
        stop.stop(host.transcripts());
        host.activity_changed();
    }
    status(dir)
}

struct Running {
    endpoint: ipc::Endpoint,
    stop: CancellationToken,
}

struct Server {
    running: Option<Running>,
    error: Option<String>,
    /// One entry per open connection: the agent's name once it has said it.
    connected: Vec<(u64, Option<String>)>,
    next_connection: u64,
    activity: VecDeque<Activity>,
    working: Vec<Working>,
    next_call: u64,
}

static SERVER: Mutex<Server> = Mutex::new(Server {
    running: None,
    error: None,
    connected: Vec::new(),
    next_connection: 0,
    activity: VecDeque::new(),
    working: Vec::new(),
    next_call: 0,
});

/// Now, in ms since 1970 (what the windows' clocks count in).
fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis().max(0) as u64
}

/// The name of graphic `id` in the open project.
fn graphic_name(state: &AppState, id: &str) -> Option<String> {
    let opened = state.opened_project.lock();
    let asset = opened.as_ref()?.document().asset(id)?;
    asset.is_graphic().then(|| asset.name.clone())
}

/// The tool a call runs, as the app shows it: `more` calls show the tool behind them, so the
/// app can tell what is working (the Faceless panel marks the stage being worked on).
fn shown_tool_name(name: &str, args: &serde_json::Value) -> String {
    if name == "more" {
        if let Some(inner) = args.get("tool").and_then(|t| t.as_str()) {
            let inner = inner.trim();
            if tools::MORE.contains(&inner) {
                return inner.to_string();
            }
        }
    }
    name.to_string()
}

fn this_program() -> Option<std::path::PathBuf> {
    std::env::current_exe().ok()
}

pub fn status(dir: &Path) -> McpStatus {
    let settings = load_settings(dir);
    let exe = this_program();
    let apps = exe.as_deref().map(clients::states).unwrap_or_default();
    let server = SERVER.lock();
    McpStatus {
        enabled: settings.enabled,
        autopilot: settings.autopilot,
        running: server.running.is_some(),
        endpoint: server.running.as_ref().map(|r| r.endpoint.to_string()),
        error: server.error.clone(),
        connected: server
            .connected
            .iter()
            .map(|(_, name)| name.clone().unwrap_or_else(|| "agent".into()))
            .collect(),
        activity: server.activity.iter().cloned().collect(),
        working: server.working.clone(),
        bridge_command: exe.map(|p| p.to_string_lossy().into_owned()),
        apps,
        skills: skill::states(),
    }
}

/// Turns the server on or off, and remembers it for the next launch.
pub fn set_enabled(dir: &Path, host: Arc<dyn Host>, enabled: bool) -> Result<McpStatus, String> {
    save_settings(
        dir,
        &McpSettings {
            enabled,
            ..load_settings(dir)
        },
    )?;
    if enabled {
        start(host, ipc::default_endpoint()?)?;
    } else {
        stop();
    }
    Ok(status(dir))
}

/// Turns autopilot on or off: agents' proposals are accepted as they arrive.
pub fn set_autopilot(dir: &Path, autopilot: bool) -> Result<McpStatus, String> {
    save_settings(
        dir,
        &McpSettings {
            autopilot,
            ..load_settings(dir)
        },
    )?;
    Ok(status(dir))
}

/// Adds AeroEdits to an agent app's settings, or takes it out.
pub fn set_app_connected(
    dir: &Path,
    app: clients::App,
    connected: bool,
) -> Result<McpStatus, String> {
    let exe = this_program().ok_or("Could not find this program's path")?;
    if connected {
        clients::connect(app, &exe)?;
    } else {
        clients::disconnect(app, &exe)?;
    }
    Ok(status(dir))
}

/// Installs the `aeroedits` skill for an agent that reads skills from disk, or takes it out.
pub fn set_skill_installed(
    dir: &Path,
    home: skill::SkillHome,
    installed: bool,
) -> Result<McpStatus, String> {
    skill::set_installed(home, installed)?;
    Ok(status(dir))
}

/// Starts the server if the settings say so, and brings installed skills up to date; for app
/// launch.
pub fn start_if_enabled(dir: &Path, host: Arc<dyn Host>) {
    skill::refresh_installed();
    if load_settings(dir).enabled {
        if let Err(error) = ipc::default_endpoint().and_then(|endpoint| start(host, endpoint)) {
            eprintln!("[mcp] {error}");
        }
    }
}

pub fn stop() {
    if let Some(running) = SERVER.lock().running.take() {
        running.stop.cancel();
    }
}

fn start(host: Arc<dyn Host>, endpoint: ipc::Endpoint) -> Result<(), String> {
    stop();
    let result = serve(host, endpoint);
    let mut server = SERVER.lock();
    match result {
        Ok(running) => {
            server.running = Some(running);
            server.error = None;
            Ok(())
        }
        Err(error) => {
            server.error = Some(error.clone());
            Err(error)
        }
    }
}

/// Listens on `endpoint` on a thread of its own until stopped.
fn serve(host: Arc<dyn Host>, endpoint: ipc::Endpoint) -> Result<Running, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .map_err(|e| format!("Could not start the agent server: {e}"))?;
    // Bound here, so a taken pipe is reported to the user rather than on a thread.
    let listener = {
        let _entered = runtime.enter();
        ipc::Listener::bind(&endpoint)?
    };
    let stop = CancellationToken::new();
    let cancelled = stop.clone();
    std::thread::Builder::new()
        .name("aeroedits-mcp".into())
        .spawn(move || runtime.block_on(accept(listener, host, cancelled)))
        .map_err(|e| format!("Could not start the agent server thread: {e}"))?;
    Ok(Running { endpoint, stop })
}

async fn accept(mut listener: ipc::Listener, host: Arc<dyn Host>, stop: CancellationToken) {
    loop {
        let stream = tokio::select! {
            stream = listener.accept() => stream,
            _ = stop.cancelled() => return,
        };
        match stream {
            Ok(stream) => {
                tokio::spawn(session(stream, host.clone(), stop.child_token()));
            }
            Err(error) => {
                SERVER.lock().error = Some(format!("Agent connection failed: {error}"));
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
        }
    }
}

/// One agent's connection, until it hangs up or the server stops.
async fn session(stream: impl ipc::Stream, host: Arc<dyn Host>, stop: CancellationToken) {
    use rmcp::ServiceExt;
    let id = {
        let mut server = SERVER.lock();
        server.next_connection += 1;
        let id = server.next_connection;
        server.connected.push((id, None));
        id
    };
    let handler = Handler {
        host,
        connection: id,
    };
    if let Ok(running) = handler.serve_with_ct(stream, stop).await {
        let _ = running.waiting().await;
    }
    SERVER.lock().connected.retain(|(c, _)| *c != id);
}

/// Kept short: some clients repeat it in front of every tool they look up. The rules come
/// once, from `preset`.
const INSTRUCTIONS: &str = "AeroEdits edits screen-recorded tutorials, on the project the user \
has open. For an edit of a video, call `preset` first and follow it: it has the rules, the \
steps, what to ask and the export steps; never export before the user says go. The app's \
actions (scan, transcribe, silence, fillers, zooms, chapters, export, ...) do the work, each as \
one undo step answering in a line or two. Times are microseconds on the edited timeline. Pass \
the `project` id from `status` on every call that changes something.";

#[derive(Clone)]
struct Handler {
    host: Arc<dyn Host>,
    connection: u64,
}

impl rmcp::ServerHandler for Handler {
    fn get_info(&self) -> rmcp::model::ServerConfig {
        server_info()
    }

    async fn list_tools(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParams>,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListToolsResult, rmcp::ErrorData> {
        self.note_client(&context);
        Ok(rmcp::model::ListToolsResult {
            tools: tool_list(),
            ..Default::default()
        })
    }

    async fn list_prompts(
        &self,
        _request: Option<rmcp::model::PaginatedRequestParams>,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::ListPromptsResult, rmcp::ErrorData> {
        self.note_client(&context);
        Ok(rmcp::model::ListPromptsResult {
            prompts: skill::prompt_list(),
            ..Default::default()
        })
    }

    async fn get_prompt(
        &self,
        request: rmcp::model::GetPromptRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::GetPromptResponse, rmcp::ErrorData> {
        self.note_client(&context);
        skill::prompt_get(&request.name, request.arguments.as_ref())
            .map(Into::into)
            .map_err(|error| rmcp::ErrorData::invalid_params(error, None))
    }

    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Result<rmcp::model::CallToolResponse, rmcp::ErrorData> {
        use rmcp::model::{CallToolResult, ContentBlock};
        let client = self.note_client(&context);
        let Some(tool) = tools::find(&request.name) else {
            return Err(rmcp::ErrorData::invalid_params(
                format!("No tool named {}", request.name),
                None,
            ));
        };
        let args = request
            .arguments
            .map(serde_json::Value::Object)
            .unwrap_or(serde_json::Value::Null);
        let host = self.host.clone();
        let started = std::time::Instant::now();
        let agent = client.clone().unwrap_or_else(|| "agent".into());
        let stop = Arc::new(tools::Stop::default());
        let shown_name = shown_tool_name(tool.name, &args);
        // Without a graphic's name until the call runs: looking it up can wait on the project.
        let label = activity::label(tool.name, &args, &|_| None);
        let call = {
            let mut server = SERVER.lock();
            server.next_call += 1;
            let id = server.next_call;
            server.working.push(Working {
                id,
                client: client.clone(),
                tool: shown_name.clone(),
                label: label.clone(),
                started_at_ms: now_ms(),
                news_at_ms: now_ms(),
                may_be_quiet: activity::may_be_quiet(&shown_name),
                fraction: None,
                message: None,
                stopping: false,
                stop: stop.clone(),
            });
            id
        };
        self.host.activity_changed();
        // The client cancelled the call, or hung up: stop it.
        let cancelled = {
            let (ct, stop, host) = (context.ct.clone(), stop.clone(), self.host.clone());
            tokio::spawn(async move {
                ct.cancelled().await;
                stop.stop(host.transcripts());
            })
        };
        // Progress goes to the agent in order, through one task, when it asked for it.
        let (progress_tx, mut progress_rx) =
            tokio::sync::mpsc::unbounded_channel::<(f64, String)>();
        let token = context.meta.get_progress_token();
        let peer = context.peer.clone();
        let forward = tokio::spawn(async move {
            while let Some((fraction, message)) = progress_rx.recv().await {
                if let Some(token) = &token {
                    let mut param =
                        rmcp::model::ProgressNotificationParam::new(token.clone(), fraction);
                    param.total = Some(1.0);
                    param.message = Some(message);
                    let _ = peer.notify_progress(param).await;
                }
            }
        });
        let blocking_stop = stop.clone();
        let outcome = tokio::task::spawn_blocking(move || {
            let stop = blocking_stop;
            let named = activity::label(tool.name, &args, &|id| graphic_name(host.state(), id));
            let renamed = {
                let mut server = SERVER.lock();
                let entry = server.working.iter_mut().find(|w| w.id == call);
                entry.is_some_and(|w| std::mem::replace(&mut w.label, named.clone()) != named)
            };
            if renamed {
                host.activity_changed();
            }
            let rewritten = activity::rewritten_graphic(tool.name, &args);
            let progress_host = host.clone();
            let report = move |fraction: f64, message: &str| {
                if let Some(entry) = SERVER.lock().working.iter_mut().find(|w| w.id == call) {
                    entry.fraction = Some(fraction);
                    entry.message = Some(message.to_string());
                    entry.news_at_ms = now_ms();
                }
                progress_host.activity_changed();
                let _ = progress_tx.send((fraction, message.to_string()));
            };
            let mut ctx = tools::Ctx::new(host.as_ref(), agent, host.autopilot())
                .with_progress(Box::new(report))
                .with_stop(stop);
            let out = tools::call(tool, &mut ctx, args);
            if ctx.project_was_changed() {
                host.project_changed();
            }
            if ctx.proposals_were_changed() {
                host.proposals_changed();
            }
            if let (Ok(_), Some(id)) = (&out, rewritten) {
                if let Some(name) = graphic_name(host.state(), &id) {
                    host.graphic_updated(&id, &name);
                }
            }
            out
        })
        .await
        .unwrap_or_else(|e| Err(format!("The tool stopped: {e}")));
        // rmcp cancels the call's token once it answers, too.
        cancelled.abort();
        let _ = forward.await;
        {
            let mut server = SERVER.lock();
            let entry = server.working.iter().position(|w| w.id == call);
            let label = entry.map_or(label, |at| server.working.remove(at).label);
            server.activity.push_front(Activity {
                id: call,
                at: chrono::Local::now().format("%H:%M:%S").to_string(),
                ended_at_ms: now_ms(),
                client,
                tool: shown_name,
                label,
                ok: outcome.is_ok(),
                stopped: outcome.is_err() && stop.stopped(),
                millis: started.elapsed().as_millis() as u64,
                error: outcome.as_ref().err().cloned(),
            });
            server.activity.truncate(ACTIVITY_KEPT);
        }
        // After it is listed: the windows read the list when told.
        self.host.activity_changed();
        let image = |bytes: Vec<u8>, mime: &str| {
            use base64::Engine;
            ContentBlock::image(
                base64::engine::general_purpose::STANDARD.encode(bytes),
                mime,
            )
        };
        let result = match outcome {
            Ok(outputs) => CallToolResult::success(
                outputs
                    .into_iter()
                    .map(|output| match output {
                        tools::Output::Text(text) => ContentBlock::text(text),
                        tools::Output::Png(bytes) => image(bytes, "image/png"),
                        tools::Output::Jpeg(bytes) => image(bytes, "image/jpeg"),
                    })
                    .collect(),
            ),
            Err(error) => CallToolResult::error(vec![ContentBlock::text(error)]),
        };
        Ok(result.into())
    }
}

impl Handler {
    /// The agent's name from its handshake, kept for the connected list.
    fn note_client(
        &self,
        context: &rmcp::service::RequestContext<rmcp::RoleServer>,
    ) -> Option<String> {
        let name = context
            .peer
            .peer_info()
            .map(|info| info.client_info.name.clone())?;
        let mut server = SERVER.lock();
        if let Some(entry) = server
            .connected
            .iter_mut()
            .find(|(c, _)| *c == self.connection)
        {
            entry.1 = Some(name.clone());
        }
        Some(name)
    }
}

/// What the server says about itself in the handshake; the bridge says the same while the app
/// is closed.
pub(crate) fn server_info() -> rmcp::model::ServerConfig {
    use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
    ServerConfig::new(
        ServerCapabilities::builder()
            .enable_tools()
            .enable_prompts()
            .build(),
    )
    .with_server_info(Implementation::new("aeroedits", env!("CARGO_PKG_VERSION")))
    .with_instructions(INSTRUCTIONS)
}

/// Every tool as `tools/list` lists it: all but those behind `more`.
pub(crate) fn tool_list() -> Vec<rmcp::model::Tool> {
    tools::all()
        .iter()
        .filter(|tool| !tools::MORE.contains(&tool.name))
        .map(tool_entry)
        .collect()
}

pub(crate) fn tool_entry(tool: &tools::ToolDef) -> rmcp::model::Tool {
    let mut schema = match (tool.schema)() {
        serde_json::Value::Object(map) => map,
        _ => Default::default(),
    };
    lean(&mut schema);
    if tools::takes_project(tool) {
        bind_to_project(&mut schema, tools::NEEDS_PROJECT.contains(&tool.name));
    }
    let mut annotations = rmcp::model::ToolAnnotations::new()
        .read_only(tool.read_only)
        .destructive(tools::destructive(tool.name));
    // Only the tools that go online say so: `false` on every other one would cost the tool
    // list over a thousand characters on every connection.
    if tools::online(tool.name) {
        annotations = annotations.open_world(true);
    }
    rmcp::model::Tool::new(tool.name, tool.description, Arc::new(schema))
        .with_annotations(annotations)
}

/// What agents are sent of a tool's schema, without what changes nothing about a call: the
/// `$schema` and `title` labels, `format` hints, `default: null`, `default: false` and
/// `minimum: 0` (unsigned numbers say it; the call is checked anyway); "a string or null" said
/// the short way (`type: ["string", "null"]`, the same thing); and an argument that may be left
/// out (not `required`) without its "or null" at all (QUAL-6). Agents read every tool's schema
/// on each connection, so this is paid again and again. The `aeroedits do --help` text keeps
/// the full schema.
fn lean(schema: &mut serde_json::Map<String, serde_json::Value>) {
    use serde_json::Value;
    schema.remove("$schema");
    schema.remove("title");
    schema.remove("format");
    if matches!(
        schema.get("default"),
        Some(Value::Null | Value::Bool(false))
    ) {
        schema.remove("default");
    }
    if schema.get("minimum") == Some(&serde_json::json!(0)) {
        schema.remove("minimum");
    }
    for (key, value) in schema.iter_mut() {
        match (key.as_str(), value) {
            // Maps of names to schemas: the names stay, each schema is made lean.
            ("properties" | "$defs" | "definitions", Value::Object(named)) => {
                for value in named.values_mut() {
                    if let Value::Object(inner) = value {
                        lean(inner);
                    }
                }
            }
            ("items" | "additionalProperties" | "not", Value::Object(inner)) => lean(inner),
            ("anyOf" | "oneOf" | "allOf" | "prefixItems", Value::Array(list)) => {
                for value in list {
                    if let Value::Object(inner) = value {
                        lean(inner);
                    }
                }
            }
            _ => {}
        }
    }
    // Then: anyOf [{type: X}, {type: null}] → type [X, null].
    if let Some(Value::Array(options)) = schema.get("anyOf") {
        let null = serde_json::json!({ "type": "null" });
        if options.len() == 2 && options.contains(&null) {
            let other = options.iter().find(|o| **o != null).cloned();
            if let Some(Value::Object(other)) = other {
                if let (1, Some(Value::String(kind))) = (other.len(), other.get("type")) {
                    let kind = kind.clone();
                    schema.remove("anyOf");
                    schema.insert("type".into(), serde_json::json!([kind, "null"]));
                }
            }
        }
    }
    // Arguments that may be left out need no "or null": leaving one out is the same call.
    let required: Vec<String> = match schema.get("required") {
        Some(Value::Array(names)) => names
            .iter()
            .filter_map(|n| n.as_str().map(String::from))
            .collect(),
        _ => Vec::new(),
    };
    if let Some(Value::Object(properties)) = schema.get_mut("properties") {
        for (name, value) in properties.iter_mut() {
            if required.contains(name) {
                continue;
            }
            if let Value::Object(property) = value {
                without_null(property);
            }
        }
    }
}

/// `property` as a value that is never null: `type: [X, "null"]` → `type: X`, and
/// `anyOf: [S, {type: null}]` → S.
fn without_null(property: &mut serde_json::Map<String, serde_json::Value>) {
    use serde_json::Value;
    let null = serde_json::json!({ "type": "null" });
    if let Some(Value::Array(kinds)) = property.get("type") {
        let kept: Vec<Value> = kinds.iter().filter(|k| *k != "null").cloned().collect();
        if kept.len() == 1 && kinds.len() == 2 {
            property.insert("type".into(), kept[0].clone());
        }
    }
    if let Some(Value::Array(options)) = property.get("anyOf") {
        if options.len() == 2 && options.contains(&null) {
            if let Some(Value::Object(other)) = options.iter().find(|o| **o != null).cloned() {
                property.remove("anyOf");
                for (key, value) in other {
                    property.entry(key).or_insert(value);
                }
            }
        }
    }
}

/// Adds the `project` argument [`tools::call`] takes out before a tool sees its arguments.
fn bind_to_project(schema: &mut serde_json::Map<String, serde_json::Value>, required: bool) {
    use serde_json::{json, Value};
    let properties = schema
        .entry("properties")
        .or_insert_with(|| json!({}))
        .as_object_mut();
    if let Some(properties) = properties {
        properties.insert(
            "project".into(),
            json!({
                "type": "string",
                "description": "From status.",
            }),
        );
    }
    if required {
        let list = schema.entry("required").or_insert_with(|| json!([]));
        if let Value::Array(list) = list {
            list.push(json!("project"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;
    use serde_json::{json, Value};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    #[test]
    fn more_calls_show_the_tool_behind_them() {
        let more = |tool: &str| shown_tool_name("more", &json!({ "tool": tool, "args": {} }));
        assert_eq!(more("faceless_research"), "faceless_research");
        assert_eq!(more("no_such_tool"), "more");
        assert_eq!(shown_tool_name("more", &Value::Null), "more");
        assert_eq!(
            shown_tool_name("silence", &json!({ "tool": "faceless" })),
            "silence"
        );
    }

    struct TestHost(
        AppState,
        bool,
        std::sync::atomic::AtomicUsize,
        crate::commands::transcript::TranscriptState,
    );

    impl TestHost {
        fn new(state: AppState) -> Self {
            Self(state, false, Default::default(), Default::default())
        }
    }

    impl Host for TestHost {
        fn state(&self) -> &AppState {
            &self.0
        }

        fn transcripts(&self) -> &crate::commands::transcript::TranscriptState {
            &self.3
        }

        fn ai_review_ready(&self) -> bool {
            false
        }

        fn local_review_ready(&self) -> bool {
            false
        }

        fn autopilot(&self) -> bool {
            self.1
        }

        fn proposals_changed(&self) {
            self.2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
    }

    /// A project with one sound on the timeline and a transcript of it.
    fn project(dir: &Path) -> Arc<TestHost> {
        project_with(dir, false)
    }

    fn project_with(dir: &Path, autopilot: bool) -> Arc<TestHost> {
        let wav = dir.join("voice.wav");
        let samples = vec![0i16; 48_000 * 2];
        std::fs::write(
            &wav,
            crate::fixtures::generate_pcm16_wav(48_000, 1, &samples),
        )
        .unwrap();
        let folder = crate::project::folder::create_project_folder(dir, "Lesson", None).unwrap();
        let mut host = TestHost::new(AppState::new());
        host.1 = autopilot;
        let host = Arc::new(host);
        let state = host.state();
        let opened = commands::open_project_impl(state, folder.to_string_lossy().into()).unwrap();
        let opened = commands::project_media_import_impl(
            state,
            opened.project_handle.clone(),
            opened.revision,
            vec![wav.to_string_lossy().into()],
        )
        .unwrap();
        let asset = opened.assets[0].clone();
        commands::project_sequence_edit_impl(
            state,
            opened.project_handle.clone(),
            opened.revision,
            serde_json::from_value(json!({ "kind": "placeAsset", "assetId": asset.id, "atUs": 0 }))
                .unwrap(),
            None,
        )
        .unwrap();
        let key = format!("{}.{}", asset.id, asset.streams[0].id);
        let words = [("Hello", 0, 300), ("there.", 320, 700), ("Next", 900, 1200)];
        let transcript = crate::transcript::Transcript {
            schema_version: crate::transcript::TRANSCRIPT_SCHEMA_VERSION,
            track_id: key.clone(),
            provider: crate::transcript::ProviderKind::Parakeet,
            model: "test".into(),
            language: None,
            created_at: "2026-10-13T00:00:00Z".into(),
            words: words
                .iter()
                .enumerate()
                .map(
                    |(i, (text, start, end))| crate::transcript::TranscriptWord {
                        id: format!("w-{i}"),
                        text: (*text).into(),
                        kind: crate::transcript::WordKind::Word,
                        source_start_us: start * 1000,
                        source_end_us: end * 1000,
                        confidence: None,
                        speaker: None,
                    },
                )
                .collect(),
            dismissed_suggestions: Vec::new(),
            ai_suggestions: Vec::new(),
            ai_model: None,
            caption_marks: Default::default(),
        };
        crate::transcript::store::save_transcript(&folder, &transcript).unwrap();
        host
    }

    /// An endpoint of this test's own, so tests and a running app never meet.
    fn test_endpoint() -> ipc::Endpoint {
        let id = uuid::Uuid::new_v4().simple().to_string();
        #[cfg(windows)]
        return ipc::Endpoint(format!(r"\\.\pipe\aeroedits-mcp-test-{id}"));
        #[cfg(unix)]
        return ipc::Endpoint(
            std::env::temp_dir()
                .join(format!("aeroedits-{}", &id[..8]))
                .join("mcp.sock")
                .to_string_lossy()
                .into_owned(),
        );
    }

    /// Sends `messages` through the bridge as an agent would and returns `expect` replies.
    async fn talk(endpoint: &ipc::Endpoint, messages: &[Value], expect: usize) -> Vec<Value> {
        let stream = ipc::connect(endpoint).await.unwrap();
        let (mut agent_out, bridge_in) = tokio::io::duplex(1 << 20);
        let (bridge_out, agent_in) = tokio::io::duplex(1 << 20);
        let pump = tokio::spawn(bridge::pump(stream, bridge_in, bridge_out));
        for message in messages {
            agent_out
                .write_all(format!("{message}\n").as_bytes())
                .await
                .unwrap();
        }
        let mut lines = BufReader::new(agent_in).lines();
        let mut replies = Vec::new();
        while replies.len() < expect {
            let line = tokio::time::timeout(std::time::Duration::from_secs(20), lines.next_line())
                .await
                .expect("a reply in time")
                .unwrap()
                .expect("the pipe stays open");
            replies.push(serde_json::from_str(&line).unwrap());
        }
        drop(agent_out);
        let _ = pump.await;
        replies
    }

    #[test]
    fn agents_reach_the_open_project_through_the_bridge_and_pipe() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let host = project(dir.path());
        let endpoint = test_endpoint();
        let running = serve(host, endpoint.clone()).unwrap();
        // A second server on the same name is refused, so nothing can take it over.
        assert!(serve(Arc::new(TestHost::new(AppState::new())), endpoint.clone()).is_err());

        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let replies = runtime.block_on(talk(
            &endpoint,
            &[
                json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                    "protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": {"name": "pipe-test", "version": "1"}}}),
                json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
                json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                    "params": {"name": "transcript_get", "arguments": {}}}),
                json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call",
                    "params": {"name": "frame_render", "arguments": {"atUs": "soon"}}}),
                json!({"jsonrpc": "2.0", "id": 5, "method": "prompts/list"}),
                json!({"jsonrpc": "2.0", "id": 6, "method": "prompts/get",
                    "params": {"name": "tutorial"}}),
            ],
            6,
        ));
        let by_id = |id: u64| replies.iter().find(|r| r["id"] == id).unwrap().clone();
        assert_eq!(by_id(1)["result"]["serverInfo"]["name"], "aeroedits");
        let names: Vec<String> = by_id(2)["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect();
        assert!(names.iter().any(|n| n == "project_info"), "{names:?}");
        let text = by_id(3)["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(text.contains("w-0..w-1 Hello there."), "{text}");
        assert_eq!(by_id(4)["result"]["isError"], true);
        assert_eq!(by_id(5)["result"]["prompts"][0]["name"], "tutorial");
        let prompt = by_id(6)["result"]["messages"][0]["content"]["text"].clone();
        assert!(
            prompt
                .as_str()
                .unwrap()
                .starts_with("Edit the project open in Aero Studio"),
            "{prompt}"
        );
        let activity = SERVER.lock().activity.clone();
        assert!(activity.iter().any(|a| a.tool == "transcript_get"
            && a.label == "Reading the transcript"
            && a.ok
            && !a.stopped
            && a.id > 0
            && a.ended_at_ms > 0
            && a.client.as_deref() == Some("pipe-test")));

        running.stop.cancel();
    }

    fn handshake(name: &str) -> Vec<Value> {
        vec![
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
                "protocolVersion": "2025-06-18", "capabilities": {},
                "clientInfo": {"name": name, "version": "1"}}}),
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        ]
    }

    fn call(id: u64, name: &str, arguments: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": name, "arguments": arguments}})
    }

    fn reply_text(replies: &[Value], id: u64) -> String {
        let reply = replies.iter().find(|r| r["id"] == id).unwrap();
        reply["result"]["content"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn project_id(host: &TestHost) -> String {
        host.0
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .summary
            .project_handle
            .clone()
    }

    fn revision(host: &TestHost) -> u64 {
        host.0
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .revision
    }

    #[test]
    fn an_agents_cut_proposal_goes_through_the_pipe_and_the_user_accepts_it() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let host = project(dir.path());
        let endpoint = test_endpoint();
        let running = serve(host.clone(), endpoint.clone()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let start = revision(&host);

        let mut messages = handshake("claude-code");
        messages.push(call(
            2,
            "propose_cuts",
            json!({
                "project": project_id(&host),
                "expectedRevision": start,
                "reason": "Remove the false start",
                "cuts": [{ "fromWord": "w-0", "toWord": "w-1", "reason": "restarted" }],
            }),
        ));
        let replies = runtime.block_on(talk(&endpoint, &messages, 2));
        let proposed = reply_text(&replies, 2);
        assert!(
            proposed.starts_with("Proposed b-1. It waits for the user"),
            "{proposed}"
        );
        assert!(
            proposed.contains("c-1 w-0..w-1 \"Hello there.\""),
            "{proposed}"
        );
        assert_eq!(revision(&host), start, "proposing changes nothing");

        // Requests on one connection run side by side, so each step waits for the one before.
        let mut messages = handshake("claude-code");
        messages.push(call(3, "proposals_list", json!({ "pendingOnly": true })));
        messages.push(call(
            4,
            "timeline_view",
            json!({ "fromUs": 0, "toUs": 2_000_000, "width": 800 }),
        ));
        messages.push(call(5, "telemetry_get", json!({})));
        let replies = runtime.block_on(talk(&endpoint, &messages, 4));
        let listed = reply_text(&replies, 3);
        assert!(
            listed.contains("\"yours\": true") && listed.contains("\"status\": \"pending\""),
            "{listed}"
        );
        let view = replies.iter().find(|r| r["id"] == 4).unwrap();
        assert_eq!(view["result"]["content"][0]["type"], "image", "{view}");
        assert!(
            reply_text(&replies, 4).contains("1 pending cut shaded"),
            "{view}"
        );
        assert!(reply_text(&replies, 5).contains("Zooms in the edit (0)"));
        assert!(host.2.load(std::sync::atomic::Ordering::SeqCst) >= 1);

        // The user accepts it in the Agent panel.
        let handle = host
            .0
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .summary
            .project_handle
            .clone();
        let outcome = commands::proposals::proposal_accept_impl(
            &host.0,
            handle,
            start,
            "b-1".into(),
            None,
            true,
        )
        .unwrap();
        assert_eq!(outcome.project.unwrap().revision, start + 1);

        let mut messages = handshake("claude-code");
        messages.push(call(2, "proposals_list", json!({})));
        messages.push(call(3, "transcript_get", json!({})));
        let replies = runtime.block_on(talk(&endpoint, &messages, 3));
        assert!(reply_text(&replies, 2).contains("\"status\": \"accepted\""));
        let transcript = reply_text(&replies, 3);
        assert!(
            transcript.contains("2 cut out") && !transcript.contains("Hello"),
            "{transcript}"
        );

        let mut messages = handshake("claude-code");
        messages.push(call(
            2,
            "undo_batch",
            json!({ "project": project_id(&host), "batchId": "b-1", "expectedRevision": start + 1 }),
        ));
        let replies = runtime.block_on(talk(&endpoint, &messages, 2));
        assert!(
            reply_text(&replies, 2).starts_with("Undid b-1"),
            "{}",
            reply_text(&replies, 2)
        );
        assert_eq!(revision(&host), start + 2);

        running.stop.cancel();
    }

    /// Another part placed after the end needs no approval; one placed over the edit does.
    #[test]
    fn media_placed_at_the_end_is_applied_without_approval() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let host = project(dir.path());
        let (asset, end) = tools::with_reader(host.state(), |reader| {
            let document = reader.document();
            Ok((
                document.assets[0].id.clone(),
                document.sequence.duration_us(),
            ))
        })
        .unwrap();
        let start = revision(&host);
        let ctx = tools::Ctx::new(host.as_ref(), "codex", false);
        let place = |at: u64, revision: u64| {
            let args = json!({
                "project": project_id(&host),
                "expectedRevision": revision,
                "reason": "Part 2",
                "edits": [{ "kind": "placeAsset", "assetId": asset, "atUs": at }],
            });
            match &propose::propose_edit(&ctx, args).unwrap()[0] {
                tools::Output::Text(text) => text.clone(),
                _ => panic!("no text"),
            }
        };
        let placed = place(end, start);
        assert!(placed.contains("Placed at the end"), "{placed}");
        assert_eq!(revision(&host), start + 1);
        let waiting = place(0, start + 1);
        assert!(waiting.contains("waits for the user"), "{waiting}");
        assert_eq!(revision(&host), start + 1);
    }

    #[test]
    fn under_autopilot_a_proposal_is_accepted_as_it_arrives() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let host = project_with(dir.path(), true);
        let endpoint = test_endpoint();
        let running = serve(host.clone(), endpoint.clone()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let start = revision(&host);
        let mut messages = handshake("codex");
        messages.push(call(
            2,
            "propose_edit",
            json!({
                "project": project_id(&host),
                "expectedRevision": start,
                "reason": "A track for the lower third",
                "edits": [{ "kind": "addTrack", "trackKind": "video" }],
            }),
        ));
        messages.push(call(
            3,
            "propose_edit",
            json!({
                "project": project_id(&host),
                "expectedRevision": start,
                "reason": "stale",
                "edits": [{ "kind": "teleport" }],
            }),
        ));
        let replies = runtime.block_on(talk(&endpoint, &messages, 3));
        let accepted = reply_text(&replies, 2);
        assert!(accepted.contains("autopilot accepted it"), "{accepted}");
        assert_eq!(revision(&host), start + 1);
        let refused = replies.iter().find(|r| r["id"] == 3).unwrap();
        assert_eq!(refused["result"]["isError"], true);
        assert!(reply_text(&replies, 3).contains("Edit 1 is not a timeline edit"));
        running.stop.cancel();
    }

    #[test]
    fn the_cli_runs_an_action_over_the_pipe_with_progress() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = tests_support::lesson(dir.path());
        let host = Arc::new(host);
        let endpoint = test_endpoint();
        let running = serve(host.clone(), endpoint.clone()).unwrap();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let ask = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = runtime.block_on(async {
                let stream = ipc::connect(&endpoint).await.unwrap();
                cli::session(
                    stream,
                    cli::parse(&args).unwrap(),
                    "cli-test",
                    &mut out,
                    &mut err,
                )
                .await
            });
            (
                code,
                String::from_utf8(out).unwrap(),
                String::from_utf8(err).unwrap(),
            )
        };

        let (code, out, _) = ask(&[]);
        assert_eq!(code, 0);
        assert!(
            out.contains("  silence ") && out.contains("  transcript_get "),
            "{out}"
        );
        let (code, out, _) = ask(&["silence", "--help"]);
        assert_eq!(code, 0);
        assert!(
            out.contains("--preset <gentle|balanced|tight|aggressive>"),
            "{out}"
        );

        let revision = host
            .state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .revision;
        let (code, out, err) = ask(&["silence", "--preset", "tight"]);
        assert_eq!(code, 0, "{out}{err}");
        assert!(out.starts_with("Found 4 pauses"), "{out}");
        assert!(
            err.contains("Finding silence in"),
            "progress goes to stderr: {err}"
        );
        let after = host
            .state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .revision;
        assert_eq!(after, revision + 1);
        assert!(SERVER
            .lock()
            .activity
            .iter()
            .any(|a| a.tool == "silence" && a.client.as_deref() == Some("cli-test")));

        let (code, _, err) = ask(&["silence", "--loudness", "3"]);
        assert_eq!(code, 2);
        assert!(err.contains("Unknown option --loudness"), "{err}");
        let (code, out, _) = ask(&["fillers", "--stream", "nope.mic"]);
        assert_eq!(code, 1);
        assert!(out.contains("No sound nope.mic"), "{out}");
        running.stop.cancel();
    }

    #[test]
    fn the_bridge_keeps_the_tools_and_reconnects_whenever_the_app_comes_and_goes() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let host = project(dir.path());
        let endpoint = test_endpoint();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        // The agent's app starts the bridge once and keeps it, as the Claude app does.
        let (mut agent_out, bridge_in) = tokio::io::duplex(1 << 20);
        let (bridge_out, agent_in) = tokio::io::duplex(1 << 20);
        runtime.spawn(bridge::relay(bridge_in, bridge_out, endpoint.clone()));
        let mut lines = BufReader::new(agent_in).lines();
        let mut ask = |message: Value| {
            runtime.block_on(async {
                agent_out
                    .write_all(format!("{message}\n").as_bytes())
                    .await
                    .unwrap();
                let line =
                    tokio::time::timeout(std::time::Duration::from_secs(20), lines.next_line())
                        .await
                        .expect("a reply in time")
                        .unwrap()
                        .unwrap();
                serde_json::from_str::<Value>(&line).unwrap()
            })
        };
        let text = |reply: &Value| {
            reply["result"]["content"][0]["text"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        };
        let call = |id: u64| {
            json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {"name": "transcript_get", "arguments": {}}})
        };

        // A client that asks the newer discovery first is told it is unknown, so it does the
        // handshake (with its name) instead.
        let discover = ask(
            json!({"jsonrpc": "2.0", "id": "d-1", "method": "server/discover",
            "params": {"_meta": {"io.modelcontextprotocol/clientInfo": {"name": "claude-ai"}}}}),
        );
        assert_eq!(discover["error"]["code"], -32601, "{discover}");
        // The app is closed: the handshake and the tools still come, from the bridge.
        let hello = ask(
            json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
            "protocolVersion": "2025-06-18", "capabilities": {},
            "clientInfo": {"name": "claude-ai", "version": "1"}}}),
        );
        assert_eq!(hello["result"]["serverInfo"]["name"], "aeroedits");
        assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
        // Short, since some clients repeat it before every tool; the rules come from `preset`.
        let instructions = hello["result"]["instructions"].as_str().unwrap();
        assert!(instructions.contains("never export before the user says go"));
        assert!(instructions.len() < 700, "{}", instructions.len());
        let tools = ask(json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}));
        let names: Vec<&str> = tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(
            names.contains(&"silence") && names.contains(&"transcript_get"),
            "{names:?}"
        );
        // There is no one-call cleanup: agents run and report one pass at a time.
        assert!(!names.contains(&"cleanup"), "{names:?}");
        assert!(
            names.contains(&"preset") && names.contains(&"scan"),
            "{names:?}"
        );
        assert!(
            hello["result"]["capabilities"]["prompts"].is_object(),
            "{hello}"
        );
        assert!(hello["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("call `preset` first"));
        // Templates need no app either.
        let prompts = ask(json!({"jsonrpc": "2.0", "id": 20, "method": "prompts/list"}));
        assert_eq!(
            prompts["result"]["prompts"][0]["title"], "Tutorial",
            "{prompts}"
        );
        let prompt = ask(
            json!({"jsonrpc": "2.0", "id": 21, "method": "prompts/get", "params": {
            "name": "tutorial", "arguments": {"recording": r"C:\Rec\Lesson.aero"}}}),
        );
        let message = prompt["result"]["messages"][0]["content"]["text"]
            .as_str()
            .unwrap_or_default();
        assert!(
            message.starts_with(r"Edit the recording C:\Rec\Lesson.aero in Aero Studio"),
            "{prompt}"
        );
        assert!(message.contains("# Preset: Tutorial"), "{prompt}");
        let missing = ask(
            json!({"jsonrpc": "2.0", "id": 22, "method": "prompts/get", "params": {"name": "vlog"}}),
        );
        assert_eq!(missing["error"]["code"], -32602, "{missing}");
        let closed = ask(call(3));
        assert_eq!(closed["result"]["isError"], true);
        assert_eq!(text(&closed), bridge::NOT_RUNNING);

        // The app opens: the next call reaches it, under the agent's name.
        let running = serve(host.clone(), endpoint.clone()).unwrap();
        let answered = ask(call(4));
        assert!(
            text(&answered).contains("w-0..w-1 Hello there."),
            "{answered}"
        );
        assert!(SERVER
            .lock()
            .activity
            .iter()
            .any(|a| a.tool == "transcript_get" && a.client.as_deref() == Some("claude-ai")));

        // It closes (a reinstall), and opens again: the same bridge carries on.
        running.stop.cancel();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let gone = ask(call(5));
        assert_eq!(gone["result"]["isError"], true, "{gone}");
        let running = serve(host.clone(), endpoint.clone()).unwrap();
        let back = ask(call(6));
        assert!(text(&back).contains("Hello there."), "{back}");
        running.stop.cancel();
    }

    #[test]
    fn lean_schemas_keep_what_a_call_can_be() {
        let mut schema = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "title": "Args",
            "type": "object",
            "properties": {
                // Parameters named like schema words stay.
                "title": { "type": "string", "description": "kept" },
                "format": { "anyOf": [{ "type": "integer", "format": "uint64" }, { "type": "null" }],
                            "default": null, "minimum": 0 },
                "kind": { "anyOf": [{ "$ref": "#/$defs/Kind" }, { "type": "null" }], "default": null },
            },
            "required": ["title"],
            "$defs": { "Kind": { "title": "Kind", "enum": ["a", "b"], "default": "a" } },
        });
        let Value::Object(ref mut map) = schema else {
            unreachable!()
        };
        lean(map);
        assert_eq!(
            schema,
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "kept" },
                    // May be left out: no "or null", no `minimum: 0`.
                    "format": { "type": "integer" },
                    "kind": { "$ref": "#/$defs/Kind" },
                },
                "required": ["title"],
                "$defs": { "Kind": { "enum": ["a", "b"], "default": "a" } },
            })
        );
        let mut simple =
            json!({ "anyOf": [{ "type": "string" }, { "type": "null" }], "default": null });
        let Value::Object(ref mut map) = simple else {
            unreachable!()
        };
        lean(map);
        assert_eq!(simple, json!({ "type": ["string", "null"] }));
    }

    #[test]
    fn rarely_needed_tools_are_reached_through_more() {
        let listed: Vec<String> = tool_list().iter().map(|t| t.name.to_string()).collect();
        let more = tools::find("more").unwrap();
        for name in tools::MORE {
            assert!(tools::find(name).is_some(), "{name} is a tool");
            assert!(!listed.contains(&name.to_string()), "{name} is listed");
            assert!(
                more.description.contains(name),
                "`more` doesn't name {name}"
            );
        }
        assert!(listed.contains(&"more".to_string()));
        let host = tests_support::BareHost::default();
        let mut ctx = tools::Ctx::new(&host, "agent", false);
        let mut run = |args: serde_json::Value| {
            tools::call(more, &mut ctx, args).map(|out| match &out[0] {
                tools::Output::Text(text) => text.clone(),
                tools::Output::Png(_) | tools::Output::Jpeg(_) => String::new(),
            })
        };
        // Without `args`: what the tool does and takes.
        let help = run(serde_json::json!({ "tool": "speed" })).unwrap();
        assert!(help.starts_with("speed: "), "{help}");
        // With them: it runs as if called directly (here: no project open).
        let ran = run(serde_json::json!({ "tool": "redo", "args": {} })).unwrap_err();
        assert_eq!(ran, tools::NO_PROJECT_MESSAGE, "{ran}");
        // Only the tools behind it.
        assert!(run(serde_json::json!({ "tool": "status", "args": {} }))
            .unwrap_err()
            .contains("they are: layouts"));
    }

    #[test]
    fn the_tool_list_stays_small() {
        // Agents read it on every connection: 84,414 characters before 23 Oct 2026, 72,722
        // after, 53,828 with the rarely needed tools behind `more`. 24 Oct: about 60,100 with
        // `frame_render`'s sheets (COST-4: one call instead of a PNG per frame) and the online
        // tools' `openWorldHint`, so the budget moved from 60,000 to 61,000. COST-2 (24 Oct):
        // the layouts and the shorts' tools behind `more` too, 41,240. Measured in Claude
        // Code, the whole list was 23,868 tokens; with its ToolSearch only the names are sent.
        // 24 Oct, later: `more` names shorts and clips apart (the right tool and arguments
        // matter more than size now, George said), 42,036; the budget moved to 44,000.
        // REV-1 put `joins` in the list (the export steps use it); `source_search` and
        // `playhead` sit behind `more`.
        let list = tool_list();
        if std::env::var("TOOL_SIZES").is_ok() {
            for tool in &list {
                eprintln!(
                    "TOOL {} {}",
                    tool.name,
                    serde_json::to_string(tool).unwrap().len()
                );
            }
        }
        // 25 Oct (FIX-8): `short` on `propose_cuts` and `fillers_review`, 44,168; the budget
        // moved to 44,500. Later (COST-1, SND-3): `storyboard` `board` and `library`
        // `kind: sound` with `query`, `atUs`, `atWord`, 44,998; the budget moved to 45,500.
        // 25 Oct, later: `effects` (FX-2: blurring keys and emails is too important to sit
        // behind `more`) and `library` `kind: music`, 46,549; the budget moved to 47,000.
        // 31 Oct (STY-2, GFX-8): `library` `op: propose` with `references` and `brief`, and
        // `frame_render` `sample` (the sample clip in place), 47,127; the budget moved to 47,500.
        // 8 Nov (FCL-6): `graphic_add` `actionWord` (a part acts on the spoken word), 47,697;
        // the budget moved to 48,000. Then `publish` came out of `more` (every video is packaged
        // at export, George: "app wide"), 50,741; the budget moved to 51,000. 21 Nov (FCL-6):
        // `library` images take a `file` with its `source` and `op: draw`, 51,338; the budget
        // moved to 51,500. Later that day (SND-2, FTG-3, LOOP-1): `library` sound `op: cues`,
        // `source_search` `media` boards with `media_import` `notes`, and `proposals_list`
        // `corrections`, each paid for with trims elsewhere until the last, 51,610; the budget
        // moved to 52,000. 22 Nov (FTG-8, SND-6): `media_import` `url` with `fromS`/`toS`
        // and the silence pass's `speechGuard`, 52,046; the budget moved to 52,100. 29 Nov
        // (DLV-5): `short: "vertical"` on `frame_render`, `storyboard` and `check` (the 9:16
        // version seen and checked before export), 52,211; the budget moved to 52,300. 7 Dec
        // (KIT-1): `library` style `op: part` and `colorSet`, trimmed elsewhere to 52,359; the
        // budget moved to 52,400. 8 Dec (KIT-3): `graphic_add` `options`, `graphic_set`
        // `colours` and `motion`, `frame_render` `options`, 52,808; the budget moved to 52,900.
        // Then KIT-6: `graphic_add` items take a style's `kind`, 52,918; the budget moved to
        // 53,000. Then RES-2 and KIT-9: `more` names `video_research`'s recipe and `library`
        // style `op: look` (the look check at every video's start), 53,018; the budget moved
        // to 53,100. KIT-8's `op: kit` was trimmed to fit under it. Then QUAL-8: `status`
        // `selfTest` (a 4 s export proving a new computer works); the budget moved to 53,300.
        // Then LAY-5 and FCL-12: `effects` `behind_person` and faceless `voice` `draft`,
        // 53,332; the budget moved to 53,400. 9 Dec (KIT-13): `graphic_add` `kind` beside a
        // template or library item names its scene type; the budget moved to 53,500. 9 Dec
        // (PUB-1): `library` photos and `publish` `photos` for thumbnails, 53,667; 53,700.
        // 9 Dec (FCL-16): `library` image `page` (a web picture's licence) and draw `mark`,
        // 53,971; 54,000.
        // 12 Dec (GAM-6): `timeline_view` `slice` (a 20 s file for agents that hear), 54,323;
        // 54,400. 13 Dec (HYP-2): `effects` `snap_zoom`, `shake` and `flash` with their
        // settings, 54,710; 54,800. 13 Dec (RET-2): `check` `retention` (the retention
        // review), with the GAM-4 caption looks, 54,941; 55,000. 13 Dec (HYP-6): `effects`
        // `freeze`, `music_drop`, `bleep`, `pitch_up` and `echo`, 55,122; 55,200 (HYP-3's
        // `moments` `op: hype` is behind `more` and adds nothing). 14 Dec (KIT-12): `graphic_add`
        // item `html` (an own graphic drawn on the plan board), 55,216; 55,300. 14 Dec (GEN-2):
        // `library` characters and `faceless` `cast` `characters`, 55,442; 55,500. 14 Dec
        // (KIT-8): `library` style `op: kit` takes `video_research` ids, 55,515; 55,600.
        // 20 Dec (GTA-1): `effects` `tint`, `cam_punch` and `backdrop_flash`, about 55,780;
        // 55,850. 22 Dec: `library` `kind: meme` (reaction clips), 55,936; 56,000.
        // 23 Dec (NOTE-1, SCR-1): `more` names `notes` and `script`; 56,100.
        // 23 Dec (FX-7): a freeze's `arrow` in `color`, undimmed; 56,200.
        // 23 Dec (STY-3): `effects` `marker`, `verdict`, `fail_face`, `clear_in`, and the tall
        // cards in `layouts`, 56,439; 56,500.
        // 27 Dec (TRK-1): `more` names `video_research`'s channels, 56,513; 56,600.
        // 27 Dec (FTG-5): `transcribe` `from`; 56,700.
        // 27 Dec (LOOP-1): `library` presets and styles `op: suggest`; 56,800.
        // 27 Dec (WEB-1): `library` image `site` and `focus` (a website as B-roll), 57,050; 57,100.
        // 27 Dec (STU-10): `publish` `places` and `package.captions`, 57,550; 57,600.
        // 27 Dec (AUTO-4): `library` music `op: score` and its `moods`, 57,887; 57,900.
        // 27 Dec (STU-9): `create` `channel`; 58,000.
        // 28 Dec (SUB-1): `publish` `english`, `retitle` and `package.english`, 58,453; 58,500.
        // 28 Dec (VIEW-1): `publish` `viewers` and `link`; 58,700.
        // 29 Dec (GUIDE-1): `export` `file: guide`, 58,776; 58,800.
        let size = serde_json::to_string(&list).unwrap().len();
        assert!(size < 58_800, "the tool list grew to {size} characters");
    }
}
