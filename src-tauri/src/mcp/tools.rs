//! The tools an agent can call. Each one is a plain function over the app state, so the
//! same code answers the MCP server and the tests.
//!
//! Times an agent sees are on the edited timeline (what plays after every cut), in
//! microseconds, with a readable `m:ss.cc` beside them. Rectangles are in canvas pixels at
//! full size (1920x1080 for a 16:9 canvas), the space a HyperFrames composition is drawn in.
use crate::commands::AppState;
use crate::project::ProjectReader;
use crate::render::LayerRole;
use crate::sequence::StreamKind;
use crate::transcript::{edit::TranscriptViewWord, speech::Speech, store, WordKind};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

pub const NO_PROJECT_MESSAGE: &str = "No project is open in Aero Studio. Ask the user to open one.";

/// A call bound to a project that isn't the one open now.
pub const OTHER_PROJECT_MESSAGE: &str = "This call was for another project: the project open in \
    Aero Studio changed (or was closed and opened again) since you read it. Nothing was changed. \
    Read project_info or status again, check it is the project the user means, and use its \
    `project` id.";

/// What a tool hands back.
#[derive(Debug)]
pub enum Output {
    Text(String),
    Png(Vec<u8>),
    /// A review board: many small frames, where JPEG is a fraction of PNG's bytes.
    Jpeg(Vec<u8>),
}

/// Where a long tool call reports how far it got: a fraction (0 to 1) and a short message.
pub type Progress<'a> = Box<dyn Fn(f64, &str) + Send + Sync + 'a>;

/// What a stopped call answers.
pub const STOPPED_MESSAGE: &str = "Stopped before it finished (the user, or your client, \
    cancelled the call). Nothing was changed by it.";

/// How a running call is stopped: by the agent's client (`notifications/cancelled`, or hanging
/// up) or by the user in the Agent panel. Long calls look at it between steps.
#[derive(Debug, Default)]
pub struct Stop {
    stopped: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The call is running one of the app's transcription jobs (transcription, the AI review,
    /// chapters, shorts), which stop through the jobs' own flag.
    transcript_job: std::sync::atomic::AtomicBool,
}

impl Stop {
    pub fn stop(&self, transcripts: &crate::commands::transcript::TranscriptState) {
        use std::sync::atomic::Ordering;
        self.stopped.store(true, Ordering::SeqCst);
        if self.transcript_job.load(Ordering::SeqCst) {
            crate::commands::transcript::transcript_cancel_impl(transcripts);
        }
    }

    pub fn stopped(&self) -> bool {
        self.stopped.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// What a tool call knows about its caller, and what it changed.
pub struct Ctx<'a> {
    pub state: &'a AppState,
    /// The app around the server: transcription state, and the windows to tell.
    pub host: &'a dyn super::Host,
    /// The agent's name for itself, from its handshake.
    pub agent: String,
    /// Proposals are accepted as they arrive.
    pub autopilot: bool,
    /// The project the call was meant for (its `project` id), when it said.
    pub project: Option<String>,
    progress: Option<Progress<'a>>,
    stop: std::sync::Arc<Stop>,
    project_changed: std::cell::Cell<bool>,
    proposals_changed: std::cell::Cell<bool>,
}

impl<'a> Ctx<'a> {
    pub fn new(host: &'a dyn super::Host, agent: impl Into<String>, autopilot: bool) -> Self {
        Self {
            state: host.state(),
            host,
            agent: agent.into(),
            autopilot,
            project: None,
            progress: None,
            stop: Default::default(),
            project_changed: Default::default(),
            proposals_changed: Default::default(),
        }
    }

    pub fn with_progress(mut self, progress: Progress<'a>) -> Self {
        self.progress = Some(progress);
        self
    }

    pub fn with_stop(mut self, stop: std::sync::Arc<Stop>) -> Self {
        self.stop = stop;
        self
    }

    /// The call was stopped: a long call gives up at its next step.
    pub fn stopped(&self) -> bool {
        self.stop.stopped()
    }

    /// Err([`STOPPED_MESSAGE`]) once the call was stopped.
    pub fn stop_point(&self) -> Result<(), String> {
        if self.stopped() {
            return Err(STOPPED_MESSAGE.into());
        }
        Ok(())
    }

    /// The flag a render or a job given one looks at.
    pub fn stop_flag(&self) -> &std::sync::atomic::AtomicBool {
        &self.stop.stopped
    }

    /// Runs one of the app's transcription jobs: stopping the call stops it too, and its error
    /// then reads as stopped.
    pub fn transcript_job<T>(&self, job: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
        use std::sync::atomic::Ordering;
        self.stop_point()?;
        self.stop.transcript_job.store(true, Ordering::SeqCst);
        let result = job();
        self.stop.transcript_job.store(false, Ordering::SeqCst);
        match result {
            Err(_) if self.stopped() => Err(STOPPED_MESSAGE.into()),
            other => other,
        }
    }

    /// Tells the caller how far a long call got.
    pub fn progress(&self, fraction: f64, message: &str) {
        if let Some(progress) = &self.progress {
            progress(fraction.clamp(0.0, 1.0), message);
        }
    }

    /// The edit changed: the windows reload the project.
    pub fn changed_project(&self) {
        self.project_changed.set(true);
    }

    /// The proposals changed: the Agent panel reloads them.
    pub fn changed_proposals(&self) {
        self.proposals_changed.set(true);
    }

    pub fn project_was_changed(&self) -> bool {
        self.project_changed.get()
    }

    pub fn proposals_were_changed(&self) -> bool {
        self.proposals_changed.get()
    }
}

pub type Run = fn(&Ctx, Value) -> Result<Vec<Output>, String>;

#[derive(Clone, Copy)]
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    pub schema: fn() -> Value,
    /// Changes nothing: not the project, its proposals, or any file (renders and reports
    /// included). Sent to clients as `readOnlyHint`.
    pub read_only: bool,
    pub run: Run,
}

/// Tools that overwrite or delete something the app's undo can't bring back: a file on disk,
/// graphic source, the shared library, styles and presets. Sent to clients as `destructiveHint`;
/// every other writing tool only makes changes that are one undo step, or adds new files.
pub const DESTRUCTIVE: &[&str] = &[
    "export",
    "graphic_set",
    "graphic_write_file",
    "library",
    "library_remove",
    "library_save",
    "library_tag",
    "transcript_fix",
    "captions",
];

pub fn destructive(name: &str) -> bool {
    DESTRUCTIVE.contains(&name)
}

/// Tools that may reach the internet: online transcription, the filler and retake review,
/// downloading the graphics renderer or a video to study. Sent to clients as
/// `openWorldHint: true`, so a client can ask the user to allow these once.
pub const ONLINE: &[&str] = &[
    "transcribe",
    "fillers",
    "graphics_install",
    "video_research",
    "moments",
];

pub fn online(name: &str) -> bool {
    ONLINE.contains(&name)
}

/// Every tool: the reading and proposing ones here, then the app's actions.
pub fn all() -> &'static [ToolDef] {
    static ALL: std::sync::OnceLock<Vec<ToolDef>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        super::skill::TOOLS
            .iter()
            .chain(TOOLS.iter())
            .chain(super::library::TOOLS.iter())
            .chain(super::effects::TOOLS.iter())
            .chain(super::actions::ACTIONS.iter())
            .chain(super::clips::TOOLS.iter())
            .chain(super::moments::TOOLS.iter())
            .chain(super::parts::TOOLS.iter())
            .chain(super::review::TOOLS.iter())
            .chain(super::search::TOOLS.iter())
            .chain(super::plan::TOOLS.iter())
            .chain(super::notes::TOOLS.iter())
            .chain(super::script::TOOLS.iter())
            .chain(super::colour::TOOLS.iter())
            .chain(super::faceless::TOOLS.iter())
            .chain(super::publish::TOOLS.iter())
            .chain(super::video_research::TOOLS.iter())
            .copied()
            .collect()
    })
}

pub fn find(name: &str) -> Option<&'static ToolDef> {
    all().iter().find(|tool| tool.name == name)
}

/// Tools an edit rarely needs, left out of the list agents are sent on every connection (each
/// one's schema is paid for on every edit); `more` names them, gives their parameters and runs
/// them. The CLI and direct calls reach them as before. Name each in `more`'s description.
pub const MORE: &[&str] = &[
    // COST-2 (24 Oct): what a tutorial edit doesn't use, about a third of the list: the
    // layouts (only when the user raises them) and the shorts' tools.
    "layouts",
    "media_import",
    "short_from_take",
    "shorts",
    "clips",
    "faces",
    "short_footage",
    "timeline_get",
    "undo_batch",
    "redo",
    "checkpoint",
    "playhead",
    "source_search",
    "layout_get",
    "telemetry_get",
    "speed",
    "transcript_fix",
    "captions",
    "propose_edit",
    "proposal_withdraw",
    "graphics_install",
    "graphic_write_file",
    "graphic_templatize",
    "graphic_check",
    "library_save",
    "library_tag",
    "library_remove",
    "plan",
    // NOTE-1 (23 Dec): `status` names the open ones.
    "notes",
    // SCR-1 (23 Dec): `status` names the script.
    "script",
    // GRD-1 (23 Dec): the style is what it is set on.
    "camera_colour",
    // FCL-0 (7 Nov): faceless videos, not part of a tutorial edit.
    "faceless",
    "faceless_research",
    "faceless_script",
    "faceless_sources",
    // RES-1 (7 Dec): studying someone else's video, not part of an edit.
    "video_research",
    // HYP-1 (13 Dec): moments for high-energy edits.
    "moments",
    // AUTO-4 (24 Dec): only for presets with parts, whose method names it.
    "parts",
    // PUB-1/2 (7 Nov) put `publish` here; on 8 Nov it went to the main list: every video
    // is packaged at export (George: "app wide").
];

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoreArgs {
    /// One of the tools named in the description.
    pub tool: String,
    /// Its arguments, as if called directly. Without them: its description and parameters.
    #[serde(default)]
    pub args: Option<Value>,
}

/// `more`: a tool behind it, run as if called directly (a `project` beside `tool` goes to it),
/// or, without `args`, what it does and takes.
fn more(ctx: &mut Ctx, mut args: Value) -> Result<Vec<Output>, String> {
    let project = args.as_object_mut().and_then(|a| a.remove("project"));
    let args: MoreArgs = params(args)?;
    let name = args.tool.trim();
    let tool = MORE
        .iter()
        .find(|n| **n == name)
        .and_then(|n| find(n))
        .ok_or_else(|| {
            format!(
                "No tool {name} behind `more`; they are: {}",
                MORE.join(", ")
            )
        })?;
    let Some(mut inner) = args.args else {
        let entry = super::tool_entry(tool);
        let schema = serde_json::to_string(&entry.input_schema).unwrap_or_default();
        return text(format!(
            "{}: {}\nArguments (JSON schema): {schema}\nCall `more` with `tool: \"{}\"` and \
             `args`.",
            tool.name, tool.description, tool.name
        ));
    };
    if inner.is_null() {
        inner = json!({});
    }
    if let (Some(project), Some(map)) = (project, inner.as_object_mut()) {
        map.entry("project").or_insert(project);
    }
    call(tool, ctx, inner)
}

/// Tools whose change rests on what the agent read before (a revision, a batch id): they must
/// say which project that was, so a project switch can't send them to another one.
pub const NEEDS_PROJECT: &[&str] = &["propose_cuts", "propose_edit", "undo_batch"];

/// Whether a tool takes a `project` argument: every tool that changes something, except the
/// ones that open or make a project.
pub fn takes_project(tool: &ToolDef) -> bool {
    !tool.read_only && !matches!(tool.name, "open" | "create")
}

/// Runs a tool as the server does. A `project` argument (the id project_info and status give)
/// is taken out of `args` and must be the project open now, else nothing runs; tools in
/// [`NEEDS_PROJECT`] refuse to run without one. Proposals check the id again under the
/// command lock, as the UI's commands do.
pub fn call(tool: &ToolDef, ctx: &mut Ctx, mut args: Value) -> Result<Vec<Output>, String> {
    if tool.name == "more" {
        return more(ctx, args);
    }
    let project = match args.as_object_mut().and_then(|args| args.remove("project")) {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) => Some(id),
        Some(_) => return Err("`project` is the id project_info or status gives.".into()),
    };
    match &project {
        Some(id) => {
            let open = with_reader(ctx.state, |reader| {
                Ok(reader.summary.project_handle.clone())
            })?;
            if *id != open {
                return Err(OTHER_PROJECT_MESSAGE.into());
            }
        }
        None if NEEDS_PROJECT.contains(&tool.name) => {
            return Err(format!(
                "{} needs `project`: the id project_info or status gives for the project you \
                 read the revision from.",
                tool.name
            ))
        }
        None => {}
    }
    unknown_arguments(tool, &args)?;
    // The decoder names only the first required argument left out: name them all.
    let missing = missing_arguments(tool, &args);
    ctx.project = project;
    let agent = ctx.agent.clone();
    crate::project::history::as_agent(&agent, tool.name, || {
        if tool.read_only {
            return (tool.run)(ctx, args);
        }
        // Before an agent's run changes anything, the app saves where things are.
        let before = ctx.state.opened_project.lock().as_mut().map(|reader| {
            if tool.name != "checkpoint" {
                reader.checkpoint_before_agent(&agent);
            }
            reader.document().clone()
        });
        // One call is one undo step, with what the app redoes after a cut.
        crate::project::history::as_one_step(|| {
            let mut out = (tool.run)(ctx, args)?;
            if let Some(line) = before.and_then(|b| after_cut(ctx.state, tool.name, &b)) {
                out.push(Output::Text(line));
            }
            Ok(out)
        })
    })
    .map_err(|error| match missing {
        Err(all) if error.starts_with("Invalid arguments: missing field") => all,
        _ => error,
    })
}

/// When the call cut something and the video has parts, they are placed again from the list
/// the edit keeps, in the call's undo step, and the line says what moved ([`crate::stale`]).
fn after_cut(
    state: &AppState,
    tool: &str,
    before: &crate::project::revision::EditDocument,
) -> Option<String> {
    if tool == "parts" {
        return None;
    }
    let (after, handle) = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref()?;
        (
            reader.document().clone(),
            reader.summary.project_handle.clone(),
        )
    };
    if after.parts.is_empty() || !crate::stale::cut(before, &after) {
        return None;
    }
    let list = crate::stale::parts_now(&after);
    // The cut's own step takes these too, under its name.
    let label = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref()?;
        let cut = reader.history().undo_label().unwrap_or("Cut").to_string();
        format!("{cut}, and the parts placed again")
    };
    match crate::commands::parts::place_named(state, handle, after.revision, list, label) {
        Ok(placed) => crate::stale::parts_line(&placed),
        Err(error) => Some(format!(
            "After the cut the video's parts could not be placed again ({error}): send `parts` \
             with the list."
        )),
    }
}

/// Refuses an argument `tool` does not take, naming the ones it does: a misspelt or guessed
/// name (`fromWord` on `speed`, `aply`) would otherwise be dropped without a word and the tool
/// run as if it were not given. Only the top level is checked, and only for an object schema.
pub(crate) fn unknown_arguments(tool: &ToolDef, args: &Value) -> Result<(), String> {
    let Some(given) = args.as_object() else {
        return Ok(());
    };
    let published = (tool.schema)();
    let none = serde_json::Map::new();
    let known = match published.get("properties").and_then(Value::as_object) {
        Some(known) => known,
        // A plain object with no properties takes nothing (`NoParams`).
        None if published.get("type") == Some(&json!("object"))
            && ["anyOf", "oneOf", "allOf", "additionalProperties"]
                .iter()
                .all(|k| published.get(*k).is_none()) =>
        {
            &none
        }
        None => return Ok(()),
    };
    // `graphic_add` still reads one graphic's fields at the top level (unpublished).
    let legacy = (tool.name == "graphic_add").then(schema::<super::actions::GraphicItem>);
    let legacy = legacy
        .as_ref()
        .and_then(|s| s.get("properties"))
        .and_then(Value::as_object);
    let unknown: Vec<&str> = given
        .keys()
        .filter(|k| !known.contains_key(*k) && !legacy.is_some_and(|l| l.contains_key(*k)))
        .map(String::as_str)
        .collect();
    if unknown.is_empty() {
        return Ok(());
    }
    let mut takes: Vec<&str> = known.keys().map(String::as_str).collect();
    takes.retain(|k| *k != "project");
    Err(format!(
        "{} takes no {}; it takes {}.",
        tool.name,
        unknown
            .iter()
            .map(|k| format!("`{k}`"))
            .collect::<Vec<_>>()
            .join(", "),
        if takes.is_empty() {
            "no arguments".to_string()
        } else {
            takes
                .iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", ")
        }
    ))
}

/// Every required argument left out, named at once: the decoder stops at the first, so an
/// agent found `expectedRevision` and then `reason` missing one call at a time. Used only
/// once the decoder has refused the arguments.
pub(crate) fn missing_arguments(tool: &ToolDef, args: &Value) -> Result<(), String> {
    let given = args.as_object();
    let published = (tool.schema)();
    let missing: Vec<String> = published
        .get("required")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|k| *k != "project" && !given.is_some_and(|g| g.contains_key(*k)))
        .map(|k| format!("`{k}`"))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!("{} needs {}.", tool.name, missing.join(", ")))
}

static TOOLS: [ToolDef; 14] = [
    ToolDef {
        name: "more",
        description: "Tools an edit rarely needs, left out of this list to save tokens: `tool` \
            alone gives one's description and arguments; with `args` it runs, as if called \
            directly. plan (the edit's plan, kept in the project: read it first when \
            `status` names one). notes (the user's timed notes: read them first). \
            script (the user's script: takes to cut, lines missing). \
            camera_colour (what colour correction the camera needs). \
            Shorts (made from a take, the Shorts tab): media_import (bring the take's \
            files in), short_from_take (make one), short_footage (the video's footage, B-roll \
            and graphics under it), shorts (list, rename, remove them). Clips (cut from the \
            video, the Clips tab): clips (list, create, find, range, rename, remove). Both: \
            faces (frame the camera on the face). moments (jokes, fails, wins to \
            hit in a hype edit). parts (the video's myths, placed from one list). layouts (camera and screen \
            sections, only when the user raises them); timeline_get (every clip); undo_batch \
            (undo one of your batches); redo (the undo taken back); checkpoint (named moments to go back to); playhead (where the user's playhead is, or show them a moment); source_search (a phrase in every transcript, cut parts too); \
            layout_get (a layout's details); telemetry_get (mouse and keys at a time); speed \
            (play a stretch faster or slower, only when asked); transcript_fix (a misheard \
            word); captions (the caption lines and their emphasis words); propose_edit (timeline edits as a batch for the user); proposal_withdraw \
            (take back your batch); \
            graphics_install (the graphics renderer, \
            ask first); graphic_write_file, graphic_templatize, graphic_check, library_save, library_tag, \
            library_remove (writing a graphic of your own and keeping it in the library). \
            faceless (videos made from a topic with narration and graphics, no camera: \
            stories found on the web, productions, their stages, videos already made); \
            faceless_research (the open production's sources and checked facts); \
            faceless_script (its script and reviews, checked against the facts); \
            faceless_sources (the research watchlist: X accounts, YouTube, TikTok, Instagram). \
            video_research (research a video from a link: what is said, shots, frames; a recipe to edit like it; a hand-made edit read from its Premiere, Final Cut or OTIO file; a niche's channels, what to make next).",
        schema: schema::<MoreArgs>,
        read_only: false,
        // Runs through `call`, which hands the call to the tool named.
        run: |_, _| Err("`more` runs through `tools::call`".into()),
    },
    ToolDef {
        name: "project_info",
        description: "The open project: name, revision, length, canvas size, tracks (V1 is the \
            bottom video track), and media with their streams. A stream key is \
            `<asset>.<stream>`; streams with `transcribed: true` can be read with \
            transcript_get. Call this first.",
        schema: schema::<NoParams>,
        read_only: true,
        run: project_info,
    },
    ToolDef {
        name: "transcript_get",
        description: "What is said, as lines of phrases on the edited timeline: \
            `[start-end] w-<first>..w-<last> text`. Word ids are stable, so graphics and cuts \
            can refer to them. Every recording in the edit is read, in play order; with several, a \
            word is named with its own (`rec-1.mic:w-12`), here and in every tool that takes a \
            word. Gaps longer than a second are shown; words already cut are left out.",
        schema: schema::<TranscriptParams>,
        read_only: true,
        run: transcript_get,
    },
    ToolDef {
        name: "timeline_get",
        description: "The clips on every track, on the edited timeline: id, track (V1, V2, A1, \
            ...), start and end, the media and stream it plays, and from where in it.",
        schema: schema::<RangeParams>,
        read_only: true,
        run: timeline_get,
    },
    ToolDef {
        name: "frame_render",
        description: "The finished frame at a moment of the edited timeline as it will export \
            (layout, zooms, cursor, overlays, captions), as a PNG; for motion, one sheet of \
            `moments` or across a `graphic`.",
        schema: schema::<FrameParams>,
        read_only: true,
        run: frame_render,
    },
    ToolDef {
        name: "layout_get",
        description: "Where things are on the canvas at a moment, in canvas pixels: the screen \
            recording, the webcam bubble, overlays and captions. Keep graphics clear of the \
            webcam and caption rectangles unless they are meant to cover them.",
        schema: schema::<AtParams>,
        read_only: true,
        run: layout_get,
    },
    ToolDef {
        name: "telemetry_get",
        description: "What the mouse and keyboard did, on the edited timeline: clicks and \
            scrolls with their positions on the recorded screen (0-1, x right, y down), typing \
            stretches (key count and caret position, never the text) and shortcuts pressed, \
            when the recorder recorded the keyboard, and the zooms in the edit. Clicks and \
            typing show where the tutorial's action is; use them to place callouts and to \
            judge cuts. Shortcut badges are the layout setting `shortcutBadges`.",
        schema: schema::<RangeParams>,
        read_only: true,
        run: super::views::telemetry_get,
    },
    ToolDef {
        name: "timeline_view",
        description: "A PNG of a stretch of the edited timeline: a filmstrip of frames, the \
            voice's waveform and the words with their ids, on one time ruler, with pending \
            cut proposals shaded. Good for judging cuts and pauses; keep the range under a \
            minute for readable words.",
        schema: schema::<super::views::ViewParams>,
        read_only: true,
        run: super::views::timeline_view,
    },
    ToolDef {
        name: "storyboard",
        description: "One small PNG contact sheet of the whole edit (or `fromUs`-`toUs`, or a \
            short with `short`): a tile per scene, split where the camera or a short's scene, \
            a zoom, a graphic, a chapter or a long silence starts, short stretches merged. \
            Each tile is a finished frame with its time, what it shows, zoom, graphic, chapter \
            and words; the JSON lists the same per tile number. Use it to check an edit after \
            your passes and before export, instead of many frame_render calls. `board`: \
            `coarse` first, `fine` on a stretch in doubt.",
        schema: schema::<super::storyboard::StoryboardArgs>,
        read_only: true,
        run: super::storyboard::storyboard,
    },
    ToolDef {
        name: "propose_cuts",
        description: "Proposes cutting time out of the video or a take `short` (every track, \
            closing the gap, as word cuts do). Give runs of words by id (`fromWord`..`toWord` \
            from transcript_get) or edited-time ranges, each with a short reason. Nothing \
            changes until the user accepts the batch in the Agent panel (or autopilot is on); \
            word cuts stay valid through later edits. Returns the batch id and what it would do.",
        schema: schema::<super::propose::CutsParams>,
        read_only: false,
        run: super::propose::propose_cuts,
    },
    ToolDef {
        name: "propose_edit",
        description: "Proposes timeline edits, applied in order as one undo step once the user \
            accepts (media only placed at or after the end is applied at once): addTrack, removeTrack, setTrack, moveTrack, placeAsset, moveClips, \
            trimClip, split, delete, deleteRange, rippleTrim, link, unlink, setMagnetic, \
            setClip, setSpeed, restoreCuts, closeGaps (the schema lists each one's fields). For B-roll over \
            the video use `broll`; to put imported takes together, `assemble`; elsewhere give \
            placeAsset `streams`. They are checked now on \
            a copy and the result's diff is returned; they hold only for this revision. For \
            removing speech prefer propose_cuts.",
        schema: schema::<super::propose::EditParams>,
        read_only: false,
        run: super::propose::propose_edit,
    },
    ToolDef {
        name: "proposals_list",
        description: "The proposal batches and what became of them: pending, accepted (and by \
            autopilot), rejected or withdrawn, item by item for cuts. Check it to learn what \
            the user decided before proposing more.",
        schema: schema::<super::propose::ListParams>,
        read_only: true,
        run: super::propose::proposals_list,
    },
    ToolDef {
        name: "proposal_withdraw",
        description: "Takes back one of your batches that is still waiting for the user.",
        schema: schema::<super::propose::BatchParams>,
        read_only: false,
        run: super::propose::proposal_withdraw,
    },
    ToolDef {
        name: "undo_batch",
        description: "Undoes one of your accepted batches, while nothing has changed the edit \
            after it. The batch is then withdrawn. Needs `expectedRevision`.",
        schema: schema::<super::propose::UndoParams>,
        read_only: false,
        run: super::propose::undo_batch,
    },
];

pub(super) fn schema<T: JsonSchema>() -> Value {
    serde_json::to_value(schemars::schema_for!(T)).unwrap_or_else(|_| json!({"type": "object"}))
}

pub(super) fn params<T: for<'de> Deserialize<'de>>(value: Value) -> Result<T, String> {
    let value = if value.is_null() { json!({}) } else { value };
    serde_json::from_value(value).map_err(|e| format!("Invalid arguments: {e}"))
}

pub(super) fn text(value: impl Into<String>) -> Result<Vec<Output>, String> {
    Ok(vec![Output::Text(value.into())])
}

pub(super) fn pretty(value: &Value) -> Result<Vec<Output>, String> {
    text(serde_json::to_string_pretty(value).map_err(|e| e.to_string())?)
}

/// `m:ss.cc`, or `h:mm:ss.cc` from an hour.
pub fn clock(us: u64) -> String {
    let centis = us / 10_000;
    let (h, m, s, c) = (
        centis / 360_000,
        centis / 6_000 % 60,
        centis / 100 % 60,
        centis % 100,
    );
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{c:02}")
    } else {
        format!("{m}:{s:02}.{c:02}")
    }
}

pub(super) fn with_reader<T>(
    state: &AppState,
    read: impl FnOnce(&ProjectReader) -> Result<T, String>,
) -> Result<T, String> {
    let opened = state.opened_project.lock();
    read(opened.as_ref().ok_or(NO_PROJECT_MESSAGE)?)
}

#[derive(Deserialize, JsonSchema)]
pub struct NoParams {}

fn project_info(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let state = ctx.state;
    params::<NoParams>(args)?;
    let info = with_reader(state, |reader| {
        let document = &reader.history().current;
        let summary = &reader.summary;
        let (width, height) = document.layout.preview_dimensions()?;
        let tracks: Vec<Value> = document
            .sequence
            .tracks
            .iter()
            .map(|track| {
                json!({
                    "id": track.id,
                    "number": document.sequence.number(&track.id),
                    "kind": track.kind,
                    "name": track.name,
                    "hidden": track.hidden,
                    "muted": track.muted,
                    "locked": track.locked,
                    "clips": track.clips.len(),
                })
            })
            .collect();
        let assets: Vec<Value> = summary
            .assets
            .iter()
            .map(|asset| {
                let streams: Vec<Value> = asset
                    .streams
                    .iter()
                    .map(|stream| {
                        let key = format!("{}.{}", asset.id, stream.id);
                        let transcribed = stream.kind == StreamKind::Sound
                            && store::load_transcript(reader.root(), &key)
                                .ok()
                                .flatten()
                                .is_some();
                        json!({
                            "key": key,
                            "kind": stream.kind,
                            "role": stream.role,
                            "name": stream.name,
                            "transcribed": transcribed,
                        })
                    })
                    .collect();
                json!({
                    "id": asset.id,
                    "name": asset.name,
                    "kind": asset.kind,
                    "durationUs": asset.duration_us,
                    "width": asset.width,
                    "height": asset.height,
                    "missing": asset.missing,
                    "streams": streams,
                })
            })
            .collect();
        Ok(json!({
            "project": summary.project_handle,
            "name": summary.name,
            "path": summary.project_path,
            "revision": document.revision,
            "durationUs": document.sequence.duration_us(),
            "duration": clock(document.sequence.duration_us()),
            "fps": summary.fps,
            "canvas": {
                "aspect": document.layout.aspect_ratio,
                "width": width,
                "height": height,
            },
            "captions": document.captions.enabled,
            "tracks": tracks,
            "media": assets,
        }))
    })?;
    pretty(&info)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptParams {
    /// Stream key such as `rec-1234.mic`, from project_info, to read that
    /// sound alone. Default: everything said in the edit.
    #[serde(default)]
    pub stream: Option<String>,
    /// Only words from here on (edited microseconds).
    #[serde(default)]
    pub from_us: Option<u64>,
    /// Only words before this (edited microseconds).
    #[serde(default)]
    pub to_us: Option<u64>,
    /// A short or clip (id or title): times on its own timeline, and a take short's voice
    /// unless `stream`. A take's voice is read on its short's timeline without it.
    #[serde(default)]
    pub short: Option<String>,
}

/// A new line starts after a sentence end, a pause this long, or this many words.
const LINE_PAUSE_US: u64 = 600_000;
const LINE_MAX_WORDS: usize = 18;
/// Pauses this long get a line of their own.
const SHOWN_GAP_US: u64 = 1_000_000;

fn transcript_get(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let state = ctx.state;
    let args: TranscriptParams = params(args)?;
    // A short by id or title; a take short's words are its voice's unless a stream is named.
    let asked = args
        .short
        .as_deref()
        .map(|wanted| super::clips::named(ctx, wanted))
        .transpose()?;
    let stream = args.stream.or_else(|| {
        asked
            .as_ref()
            .and_then(|s| s.take.as_ref())
            .map(|t| t.voice.clone())
    });
    let (speech, on_short, also_short, revision) = with_reader(state, |reader| {
        let document = &reader.history().current;
        let root = reader.root();
        // A sound with a transcript that plays only in a take short is read there (AGT-9); one
        // the video plays is read there, a take short of it or not.
        let take_of = |key: &str| {
            document
                .shorts
                .iter()
                .find(|s| s.take.as_ref().is_some_and(|t| t.voice == key))
        };
        let mut speech = Speech::read(root, document, stream.as_deref())?;
        let one = match speech.read_voices().collect::<Vec<_>>().as_slice() {
            [voice] => Some((
                voice.key.clone(),
                voice.clock.total_edited_duration_us() > 0,
            )),
            _ => None,
        };
        let short = match (&asked, &one) {
            (Some(asked), _) => Some(
                document
                    .shorts
                    .iter()
                    .find(|s| s.id == asked.id)
                    .ok_or_else(|| format!("No short {}", asked.id))?,
            ),
            (None, Some((key, false))) => take_of(key),
            _ => None,
        };
        let also_short = match (short, &one) {
            (None, Some((key, _))) => take_of(key).map(|s| s.id.clone()),
            _ => None,
        };
        if let Some(short) = short {
            let own = crate::shorts::short_timeline(document, short)?;
            let only = stream.clone().or(one.map(|(key, _)| key));
            speech = Speech::read(
                root,
                &own,
                only.as_deref()
                    .filter(|_| stream.is_some() || short.take.is_some()),
            )?;
        }
        Ok((
            speech,
            short.map(|s| s.id.clone()),
            also_short,
            document.revision,
        ))
    })?;
    let from = args.from_us.unwrap_or(0);
    let to = args.to_us.unwrap_or(u64::MAX);
    let mut cut = 0;
    let mut lines: Vec<SaidLine> = Vec::new();
    let mut shown = 0;
    for voice in speech.read_voices() {
        let view = speech.view(voice);
        cut += view.iter().filter(|w| w.edited_start_us.is_none()).count();
        let words: Vec<&TranscriptViewWord> = view
            .iter()
            .filter(|w| w.edited_start_us.is_some_and(|s| s >= from && s < to))
            .collect();
        shown += words.len();
        lines.extend(said_lines(&words));
    }
    let keys: Vec<&str> = speech.read_voices().map(|v| v.key.as_str()).collect();
    let mut out = format!(
        "Transcript of {}{}, revision {revision}. {shown} words shown, {cut} cut out. \
         Lines: [start-end] first..last word id, text.{}\n",
        match keys.as_slice() {
            [key] => key.to_string(),
            several => format!("{} recordings ({})", several.len(), several.join(", ")),
        },
        on_short
            .map(|id| format!(" on short {id}'s timeline"))
            .unwrap_or_default(),
        match speech.several() {
            true =>
                " A word is named with its recording, `<sound>:w-1`: each has a w-1 of its \
                     own. In a line the last word is of the same one.",
            false => "",
        }
    );
    out.push_str(&pack_lines(lines));
    if let Some(id) = also_short {
        out.push_str(&format!(
            "These are its words in the video; short {id} is made from it too (give `short`).\n"
        ));
    }
    text(out)
}

/// A line of the transcript as it is shown.
struct SaidLine {
    start_us: u64,
    end_us: u64,
    text: String,
}

/// One voice's kept `words`, in lines.
fn said_lines(words: &[&TranscriptViewWord]) -> Vec<SaidLine> {
    let mut out: Vec<SaidLine> = Vec::new();
    let mut line: Vec<&TranscriptViewWord> = Vec::new();
    let flush = |line: &mut Vec<&TranscriptViewWord>, out: &mut Vec<SaidLine>| {
        let (Some(first), Some(last)) = (line.first(), line.last()) else {
            return;
        };
        let text: Vec<String> = line
            .iter()
            .map(|w| match w.word.kind {
                WordKind::Word => w.word.text.trim().to_string(),
                WordKind::AudioEvent => {
                    format!("({})", w.word.text.trim().trim_matches(['(', ')']))
                }
            })
            .collect();
        let (start_us, end_us) = (
            first.edited_start_us.unwrap_or(0),
            last.edited_end_us.unwrap_or(0),
        );
        out.push(SaidLine {
            start_us,
            end_us,
            text: format!(
                "[{}-{}] {} {}\n",
                clock(start_us),
                clock(end_us),
                crate::transcript::speech::span(&first.word.id, &last.word.id),
                text.join(" ")
            ),
        });
        line.clear();
    };
    for word in words {
        if let Some(previous) = line.last() {
            let gap = word
                .edited_start_us
                .unwrap_or(0)
                .saturating_sub(previous.edited_end_us.unwrap_or(0));
            let sentence = previous.word.text.trim_end().ends_with(['.', '?', '!']);
            if gap >= LINE_PAUSE_US || sentence || line.len() >= LINE_MAX_WORDS {
                flush(&mut line, &mut out);
            }
        }
        line.push(word);
    }
    flush(&mut line, &mut out);
    out
}

/// Every voice's lines in the order they play, with the pauses in which nobody speaks.
fn pack_lines(mut lines: Vec<SaidLine>) -> String {
    lines.sort_by_key(|l| l.start_us);
    let mut out = String::new();
    let mut said_until: Option<u64> = None;
    for line in &lines {
        if let Some(until) = said_until {
            let gap = line.start_us.saturating_sub(until);
            if gap >= SHOWN_GAP_US {
                out.push_str(&format!("  (pause {:.1}s)\n", gap as f64 / 1e6));
            }
        }
        out.push_str(&line.text);
        said_until = said_until.max(Some(line.end_us));
    }
    out
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RangeParams {
    /// Only clips that play after this (edited microseconds).
    #[serde(default)]
    pub from_us: Option<u64>,
    /// Only clips that play before this (edited microseconds).
    #[serde(default)]
    pub to_us: Option<u64>,
}

fn timeline_get(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let state = ctx.state;
    let args: RangeParams = params(args)?;
    let from = args.from_us.unwrap_or(0);
    let to = args.to_us.unwrap_or(u64::MAX);
    let value = with_reader(state, |reader| {
        let document = &reader.history().current;
        let sequence = &document.sequence;
        // Top video track first, as the timeline shows them.
        let mut order: Vec<_> = sequence.video_tracks().rev().collect();
        order.extend(sequence.audio_tracks());
        let tracks: Vec<Value> = order
            .into_iter()
            .map(|track| {
                let clips: Vec<Value> = track
                    .clips
                    .iter()
                    .filter(|c| c.end_us() > from && c.start_us < to)
                    .map(|clip| {
                        let asset = document.assets.iter().find(|a| a.id == clip.asset);
                        json!({
                            "id": clip.id,
                            "start": clock(clip.start_us),
                            "end": clock(clip.end_us()),
                            "startUs": clip.start_us,
                            "endUs": clip.end_us(),
                            "stream": format!("{}.{}", clip.asset, clip.stream),
                            "media": asset.map(|a| a.name.as_str()),
                            "inUs": clip.in_us,
                            "outUs": clip.out_us(),
                            "speed": clip.speed,
                            "linkedTo": clip.link,
                        })
                    })
                    .collect();
                json!({
                    "id": track.id,
                    "number": sequence.number(&track.id),
                    "kind": track.kind,
                    "hidden": track.hidden,
                    "muted": track.muted,
                    "locked": track.locked,
                    "clips": clips,
                })
            })
            .collect();
        Ok(json!({
            "revision": document.revision,
            "durationUs": sequence.duration_us(),
            "magnetic": sequence.magnetic,
            "tracks": tracks,
        }))
    })?;
    pretty(&value)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FrameParams {
    /// The moment, in edited microseconds.
    #[serde(default)]
    pub at_us: Option<u64>,
    /// Up to 24.
    #[serde(default)]
    pub moments: Option<Vec<u64>>,
    /// A graphic's id.
    #[serde(default)]
    pub graphic: Option<String>,
    /// With `graphic` (or `moments`: first to last, up to 20 s): also a playable clip of it in
    /// place, with sound, for the user to watch.
    #[serde(default)]
    pub sample: bool,
    /// One frame's width in pixels, 240 to 1920. Default 960. A sheet sizes its own tiles.
    #[serde(default)]
    pub width: Option<u32>,
    /// A short or clip (id or title): its 9:16 frame at `atUs` on the short's own timeline.
    /// "vertical": the video's 9:16 version.
    #[serde(default)]
    pub short: Option<String>,
    /// With `graphic`: it and its versions at one moment, numbered on one board.
    #[serde(default)]
    pub options: bool,
}

/// The longest sample clip of `moments` (a style trial of a few beats).
const SAMPLE_MAX_US: u64 = 20_000_000;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AtParams {
    /// The moment, in edited microseconds.
    pub at_us: u64,
}

fn frame_render(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: FrameParams = params(args)?;
    if args.options {
        return options_of(ctx, &args);
    }
    // A version that doesn't play yet is shown in place of the graphic of its family that does.
    if let Some(version) = args.graphic.clone() {
        let (document, root, _) = super::frames::document(ctx.state, args.short.as_deref())?;
        if let Some(used) = crate::graphics::versions::playing_instead(&document, &root, &version) {
            return super::frames::trying(&version, || {
                let (document, root, _) =
                    super::frames::document(ctx.state, args.short.as_deref())?;
                let canvas = document.layout.preview_dimensions()?;
                let specs: Vec<_> = crate::graphics::render::specs_for(
                    &root,
                    &document,
                    canvas,
                    Default::default(),
                )
                .into_iter()
                .filter(|s| s.asset_id == version)
                .collect();
                crate::graphics::render::ensure(
                    &specs,
                    ctx.stop_flag(),
                    &mut |fraction, label, _| ctx.progress(fraction, label),
                )?;
                let mut out = frames_of(ctx, args)?;
                out.push(Output::Text(format!(
                    "Shown in place of {used}, which still plays; graphic_set `use: true` on \
                     {version} puts it there."
                )));
                Ok(out)
            });
        }
    }
    frames_of(ctx, args)
}

/// Where an options board looks into a graphic: after it has come in, before it goes.
const OPTIONS_AT: f64 = 0.6;

/// A graphic's options (KIT-3): every graphic of its family drawn at the same moment where
/// the family plays, numbered on one board.
fn options_of(ctx: &Ctx, args: &FrameParams) -> Result<Vec<Output>, String> {
    let graphic = args
        .graphic
        .as_deref()
        .ok_or("`options` goes with `graphic`")?;
    if args.sample || args.moments.is_some() {
        return Err("`options` takes only `graphic` (and `short`)".into());
    }
    let short = args.short.as_deref();
    let (document, root, _) = super::frames::document(ctx.state, short)?;
    let family = crate::graphics::versions::family(&document, &root, graphic);
    if family.len() < 2 {
        return Err(format!(
            "Graphic {graphic} has no options: graphic_add `options`, or graphic_set `newVersion`"
        ));
    }
    let clip = document
        .sequence
        .video_tracks()
        .flat_map(|t| &t.clips)
        .filter(|c| family.contains(&c.asset))
        .min_by_key(|c| c.start_us)
        .ok_or_else(|| format!("No graphic of {graphic}'s family is on the timeline"))?;
    let at = clip.start_us + (clip.duration_us as f64 * OPTIONS_AT) as u64;
    let canvas = document.layout.preview_dimensions()?;
    // Read at phone width: two across for a wide video, three for a tall one.
    let (width, cols) = if canvas.1 > canvas.0 {
        (360, 3)
    } else {
        (640, 2)
    };
    let mut frames = Vec::with_capacity(family.len());
    let mut lines = Vec::with_capacity(family.len());
    for (n, id) in family.iter().enumerate() {
        let source = crate::graphics::read_source(&crate::graphics::folder(&root, id))?;
        let note = match (&source.colours, &source.motion) {
            (None, None) if n == 0 => "as made".to_string(),
            (None, None) => source.note.clone().unwrap_or_else(|| "a version".into()),
            (c, m) => [
                c.as_ref().map(|c| format!("palette {c}")),
                m.as_ref().map(|m| format!("motion {m}")),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", "),
        };
        let (frame, _) = super::frames::trying(id, || {
            super::frames::wait_for_graphics(ctx.state, short, at, at)?;
            super::frames::render(ctx.state, short, at, width)
        })?;
        let plays = crate::graphics::versions::plays(&document, id);
        lines.push(format!(
            "{}: {id}, {note}{}",
            n + 1,
            if plays { " (plays now)" } else { "" }
        ));
        frames.push((frame, note));
    }
    let png = super::storyboard::options_board(&frames, cols)?;
    lines.push(format!(
        "All at {}. Motion differs too: a frame shows only its colours and layout, so a \
         `sample` of the one picked shows it moving. The user picks by number: graphic_set \
         `use: true` on it; the others stay as versions.",
        clock(at)
    ));
    Ok(vec![Output::Png(png), Output::Text(lines.join("\n"))])
}

fn frames_of(ctx: &Ctx, args: FrameParams) -> Result<Vec<Output>, String> {
    let state = ctx.state;
    let short = args.short.as_deref();
    if args.sample && args.graphic.is_none() && args.moments.is_none() {
        return Err("`sample` goes with `graphic` or `moments`".into());
    }
    let mut sample = None;
    let moments = match (&args.moments, &args.graphic) {
        (Some(moments), None) => {
            if args.sample {
                let from = moments.iter().copied().min().unwrap_or(0);
                let to = moments.iter().copied().max().unwrap_or(0);
                // At least a few seconds to watch; a trial longer than 20 s is a draft.
                let to = to.max(from + 3_000_000);
                if to - from > SAMPLE_MAX_US {
                    return Err(format!(
                        "A sample is at most {} s: give moments closer together",
                        SAMPLE_MAX_US / 1_000_000
                    ));
                }
                sample = Some((from, to, "Style trial".to_string()));
            }
            Some(moments.clone())
        }
        (None, Some(graphic)) => {
            let (document, _, _) = super::frames::document(state, short)?;
            let clip = document
                .sequence
                .video_tracks()
                .flat_map(|t| &t.clips)
                .filter(|c| c.asset == *graphic)
                .min_by_key(|c| c.start_us)
                .ok_or_else(|| format!("Graphic {graphic} is not on the timeline"))?;
            if args.sample {
                let name = document
                    .asset(graphic)
                    .map_or(graphic.as_str(), |a| a.name.as_str());
                sample = Some((
                    clip.start_us
                        .saturating_sub(super::frames::SAMPLE_MARGIN_US),
                    (clip.end_us() + super::frames::SAMPLE_MARGIN_US).min(document.duration_us()),
                    name.to_string(),
                ));
            }
            // A frame a second, 4 to 12.
            let count = (clip.duration_us / 1_000_000).clamp(4, 12) as usize;
            Some(super::storyboard::spread(
                clip.start_us,
                clip.end_us(),
                count,
            ))
        }
        (Some(_), Some(_)) => return Err("Give moments or graphic, not both".into()),
        (None, None) => None,
    };
    if let Some(moments) = moments {
        let (png, width, height, cols, drawn) = super::storyboard::sheet(state, short, &moments)?;
        let times: Vec<String> = drawn.iter().map(|&at| clock(at)).collect();
        let mut text = format!(
            "{} frames, {width}x{height}, left to right in rows of {cols}: {}.",
            drawn.len(),
            times.join(", ")
        );
        // Across a graphic, what its frames show that the sheet can hide.
        if let Some(graphic) = &args.graphic {
            match super::graphic_checks::run(state, short, graphic, &drawn) {
                Ok(lines) => text.push_str(&format!("\n{}", lines.join("\n"))),
                Err(error) => text.push_str(&format!("\nThe checks could not run: {error}")),
            }
        }
        if let Some((from, to, name)) = sample {
            let path = super::frames::sample_clip(state, short, from, to, &name)?;
            text.push_str(&format!(
                "\nA clip of it in place ({} to {}, with sound) for the user to watch: {}. \
                 Look at the frames yourself first; give the user the path.",
                clock(from),
                clock(to),
                path.display()
            ));
        }
        return Ok(vec![Output::Png(png), Output::Text(text)]);
    }
    let at_us = args
        .at_us
        .ok_or("Give atUs, or moments, or a graphic's id")?;
    // A 9:16 short is narrow: its default width keeps about the same pixel count.
    let width = args
        .width
        .unwrap_or(if args.short.is_some() { 540 } else { 960 })
        .clamp(240, 1920);
    super::frames::wait_for_graphics(state, short, at_us, at_us)?;
    let (frame, at) = super::frames::render(state, short, at_us, width)?;
    let png = super::frames::png(&frame)?;
    Ok(vec![
        Output::Png(png),
        Output::Text(format!(
            "Frame at {} ({}x{}).",
            clock(at),
            frame.width,
            frame.height
        )),
    ])
}

fn layout_get(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let state = ctx.state;
    let args: AtParams = params(args)?;
    let (scene, at, canvas) = super::frames::scene(state, args.at_us)?;
    let scale = canvas.0 as f64 / scene.width.max(1) as f64;
    let rect = |l: &crate::render::Layer| {
        let s = |v: u32| (v as f64 * scale).round() as u32;
        json!({ "x": s(l.x), "y": s(l.y), "width": s(l.width), "height": s(l.height) })
    };
    let of = |role: LayerRole| -> Vec<Value> {
        scene
            .layers
            .iter()
            .filter(|l| l.role == role)
            .map(rect)
            .collect()
    };
    pretty(&json!({
        "at": clock(at),
        "atUs": at,
        "canvas": { "width": canvas.0, "height": canvas.1 },
        "screen": of(LayerRole::Screen),
        "webcam": of(LayerRole::Webcam),
        "overlays": of(LayerRole::Overlay),
        "captions": of(LayerRole::Caption),
        "note": "Overlays include the cursor. Captions are listed only while one is shown.",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_argument_a_tool_does_not_take_is_refused_by_name() {
        let host = crate::mcp::tests_support::BareHost::default();
        let mut ctx = Ctx::new(&host, "agent", false);
        let speed = find("speed").unwrap();
        let error = call(
            speed,
            &mut ctx,
            json!({ "fromWord": "w-1", "toWord": "w-3", "speed": 2 }),
        )
        .unwrap_err();
        assert!(
            error.starts_with("speed takes no `fromWord`, `toWord`; it takes `clips`, `fromUs`, "),
            "{error}"
        );
        // Through `more` too, and `project` is not listed as missing.
        let error = call(
            find("more").unwrap(),
            &mut ctx,
            json!({ "tool": "speed", "args": { "aply": true } }),
        )
        .unwrap_err();
        assert!(error.starts_with("speed takes no `aply`;") && !error.contains("`project`"));
        // graphic_add still reads one graphic's fields at the top level.
        let add = find("graphic_add").unwrap();
        unknown_arguments(add, &json!({ "template": "title", "atUs": 0 })).unwrap();
        assert!(unknown_arguments(add, &json!({ "templat": "title" })).is_err());
        // A tool with no arguments.
        assert_eq!(
            unknown_arguments(find("project_info").unwrap(), &json!({ "x": 1 })).unwrap_err(),
            "project_info takes no `x`; it takes no arguments."
        );
        unknown_arguments(find("status").unwrap(), &json!({})).unwrap();
        // Dogfood 19 Dec: every required argument left out is named in one answer.
        let propose = find("propose_edit").unwrap();
        let error = missing_arguments(propose, &json!({ "edits": [] })).unwrap_err();
        assert!(
            error.contains("`expectedRevision`") && error.contains("`reason`"),
            "{error}"
        );
        missing_arguments(find("status").unwrap(), &json!({})).unwrap();
    }
    use crate::transcript::TranscriptWord;

    fn word(index: usize, text: &str, start_ms: u64, end_ms: u64) -> TranscriptViewWord {
        TranscriptViewWord {
            word: TranscriptWord {
                id: format!("w-{index}"),
                text: text.into(),
                kind: WordKind::Word,
                source_start_us: start_ms * 1000,
                source_end_us: end_ms * 1000,
                confidence: None,
                speaker: None,
            },
            edited_start_us: Some(start_ms * 1000),
            edited_end_us: Some(end_ms * 1000),
            caption_hidden: false,
            caption_break: false,
            caption_join: false,
        }
    }

    #[test]
    fn a_stopped_call_stops_its_transcription_job_and_says_so() {
        use super::super::Host;
        use std::sync::atomic::Ordering;
        let host = super::super::tests_support::BareHost::default();
        let stop = std::sync::Arc::new(Stop::default());
        let ctx = Ctx::new(&host, "agent", false).with_stop(stop.clone());
        // Stopped while the job runs: the job's own flag is set, and its error reads as stopped.
        let out: Result<(), String> = ctx.transcript_job(|| {
            stop.stop(host.transcripts());
            assert!(host.transcripts().cancel.load(Ordering::SeqCst));
            Err("Transcription cancelled".into())
        });
        assert_eq!(out.unwrap_err(), STOPPED_MESSAGE);
        // Once stopped, the next job doesn't start.
        let ran = std::cell::Cell::new(false);
        let next: Result<(), String> = ctx.transcript_job(|| {
            ran.set(true);
            Ok(())
        });
        assert!(next.is_err() && !ran.get());
        // A stop outside a job leaves the app's own transcription alone.
        let other = std::sync::Arc::new(Stop::default());
        host.transcripts().cancel.store(false, Ordering::SeqCst);
        other.stop(host.transcripts());
        assert!(!host.transcripts().cancel.load(Ordering::SeqCst));
    }

    #[test]
    fn a_call_for_another_project_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let (first, folder) = {
            let opened = host.state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.root().to_string_lossy().to_string(),
            )
        };
        let revision = |host: &crate::mcp::tests_support::BareHost| {
            host.state
                .opened_project
                .lock()
                .as_ref()
                .unwrap()
                .document()
                .revision
        };
        let start = revision(&host);
        let edit = |project: Option<&str>| {
            let mut args = json!({
                "expectedRevision": start,
                "reason": "A track for a lower third",
                "edits": [{ "kind": "addTrack", "trackKind": "video" }],
            });
            if let Some(project) = project {
                args["project"] = json!(project);
            }
            args
        };
        let propose = find("propose_edit").unwrap();
        let mut ctx = Ctx::new(&host, "test", false);
        // Reopening gives the same project (same revision, same clip ids) a new id: a proposal
        // read before is refused, and nothing is stored.
        crate::commands::open_project_impl(&host.state, folder.clone()).unwrap();
        assert_eq!(revision(&host), start);
        let error = call(propose, &mut ctx, edit(Some(&first))).unwrap_err();
        assert_eq!(error, OTHER_PROJECT_MESSAGE);
        let proposals = std::path::Path::new(&folder)
            .join("agent")
            .join("proposals.json");
        assert!(!proposals.exists(), "nothing was proposed");
        // So is a direct action meant for the old one.
        let error = call(find("undo").unwrap(), &mut ctx, json!({ "project": first })).unwrap_err();
        assert_eq!(error, OTHER_PROJECT_MESSAGE);
        assert_eq!(revision(&host), start);
        // Without an id a proposal is refused too.
        assert!(call(propose, &mut ctx, edit(None))
            .unwrap_err()
            .contains("needs `project`"));
        // With the open project's id it goes through.
        let now = host
            .state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .summary
            .project_handle
            .clone();
        assert_ne!(now, first);
        let out = call(propose, &mut ctx, edit(Some(&now))).unwrap();
        let Output::Text(text) = &out[0] else {
            panic!("text expected")
        };
        assert!(text.starts_with("Proposed b-1"), "{text}");
        // project_info reports the id to use.
        let Output::Text(info) =
            &call(find("project_info").unwrap(), &mut ctx, json!({})).unwrap()[0]
        else {
            panic!("text expected")
        };
        assert!(info.contains(&now), "{info}");
    }

    #[test]
    fn destructive_tools_exist_and_write() {
        for name in DESTRUCTIVE {
            let tool = find(name).unwrap_or_else(|| panic!("no tool {name}"));
            assert!(
                !tool.read_only,
                "{name} is destructive, so it can't be read-only"
            );
        }
        // Tools that write files are not read-only.
        for name in [
            "export",
            "graphic_render",
            "graphic_check",
            "graphic_write_file",
        ] {
            assert!(!find(name).unwrap().read_only, "{name} writes files");
        }
    }

    #[test]
    fn propose_edit_publishes_every_edit_kind() {
        let schema = schema::<super::super::propose::EditParams>().to_string();
        for kind in [
            "addTrack",
            "removeTrack",
            "setTrack",
            "moveTrack",
            "placeAsset",
            "moveClips",
            "trimClip",
            "split",
            "delete",
            "deleteRange",
            "rippleTrim",
            "link",
            "unlink",
            "setMagnetic",
            "setClip",
            "setSpeed",
            "restoreCuts",
            "closeGaps",
        ] {
            assert!(schema.contains(&format!("\"{kind}\"")), "{kind} missing");
        }
        // Fields are camelCase, as the edits are parsed.
        assert!(schema.contains("clipIds") && schema.contains("assetId"));
        assert!(!schema.contains("clip_ids"));
    }

    #[test]
    fn clock_reads_minutes_and_hours() {
        assert_eq!(clock(0), "0:00.00");
        assert_eq!(clock(3_250_000), "0:03.25");
        assert_eq!(clock(61_000_000), "1:01.00");
        assert_eq!(clock(3_725_500_000), "1:02:05.50");
    }

    #[test]
    fn lines_break_at_sentences_and_pauses_and_show_long_gaps() {
        let words = [
            word(0, "Hello", 0, 300),
            word(1, "there.", 320, 700),
            word(2, "Today", 800, 1100),
            word(3, "we", 1150, 1300),
            word(4, "start", 2600, 3000),
        ];
        let refs: Vec<&TranscriptViewWord> = words.iter().collect();
        assert_eq!(
            pack_lines(said_lines(&refs)),
            "[0:00.00-0:00.70] w-0..w-1 Hello there.\n\
             [0:00.80-0:01.30] w-2..w-3 Today we\n  (pause 1.3s)\n\
             [0:02.60-0:03.00] w-4..w-4 start\n"
        );
    }

    #[test]
    fn every_tool_has_an_object_schema_and_reports_a_missing_project() {
        let host = super::super::tests_support::BareHost::default();
        let ctx = Ctx::new(&host, "test", false);
        for tool in all() {
            let schema = (tool.schema)();
            assert_eq!(schema["type"], "object", "{}", tool.name);
            assert!(find(tool.name).is_some());
            let args = match tool.name {
                "frame_render" | "layout_get" => json!({ "atUs": 0 }),
                "timeline_view" => json!({ "fromUs": 0, "toUs": 1_000_000 }),
                "propose_cuts" => json!({ "expectedRevision": 0, "reason": "r",
                    "cuts": [{ "fromWord": "w-0" }] }),
                "propose_edit" => json!({ "expectedRevision": 0, "reason": "r",
                    "edits": [{ "kind": "addTrack", "trackKind": "video" }] }),
                "proposal_withdraw" => json!({ "batchId": "b-1" }),
                "undo_batch" => json!({ "batchId": "b-1", "expectedRevision": 0 }),
                "checkpoint" => json!({ "op": "list" }),
                "settings" => json!({ "area": "captions" }),
                "media_import" => json!({ "paths": ["a.mp4"] }),
                "short_from_take" => json!({ "title": "t", "camera": "m1" }),
                "short_footage" => json!({ "short": "s1" }),
                "graphic_add" => json!({ "template": "title", "atUs": 0 }),
                "graphic_set" => json!({ "graphic": "g", "name": "n" }),
                "graphic_templatize" | "graphic_check" => json!({ "graphic": "g" }),
                "library_save" => json!({ "graphic": "g", "useWhen": "always" }),
                "library" => json!({ "kind": "style", "op": "use", "name": "Light" }),
                "graphic_write_file" => {
                    json!({ "graphic": "g", "path": "index.html", "contents": "" })
                }
                // These work without a project open (and installing would download).
                "transcript_fix" => json!({ "fixes": [{ "word": "w-0", "text": "x" }] }),
                "source_search" => json!({ "query": "x" }),
                "open" | "create" | "status" | "export_status" | "preset" | "graphics"
                | "graphics_install" | "library_remove" | "library_tag" | "more" | "faceless"
                | "faceless_sources" | "video_research" => continue,
                _ => json!({}),
            };
            // Every name used here is one the tool takes.
            unknown_arguments(tool, &args).unwrap();
            let error = (tool.run)(&ctx, args).unwrap_err();
            assert_eq!(error, NO_PROJECT_MESSAGE, "{}", tool.name);
        }
        // Status says what the computer is ready for instead.
        let Output::Text(status) = (find("status").unwrap().run)(&ctx, json!({}))
            .unwrap()
            .remove(0)
        else {
            panic!("status answers in text");
        };
        for part in [
            "No project is open",
            "Readiness: Aero Studio ",
            "Transcription local (Parakeet, English): ",
            "AI key (",
            "Graphics renderer (HyperFrames ",
            "FFmpeg: ",
        ] {
            assert!(status.contains(part), "{part} missing: {status}");
        }
        assert!(params::<FrameParams>(json!({ "atUs": "soon" })).is_err());
    }
}
