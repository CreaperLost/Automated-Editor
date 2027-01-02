//! The edit history on disk, so undo and redo survive closing the project.
//!
//! `history/states/<hash>.json.gz` holds one edit document each, named by the SHA-256 of its
//! stored JSON with `revision` zeroed, so going back and forth writes nothing new.
//! `history/log.jsonl` is append-only: a header, then one line per commit, undo, redo or drop.
//! Opening replays it, checks it against `project.json` and rewrites it compactly.
//! Design: `docs/architecture.md`, "History on disk".
use super::reader::{open_regular, safe_path};
use super::revision::{stored_form, EditDocument, MAX_EDIT_BYTES};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;

pub const HISTORY_DIR: &str = "history";
const STATES_DIR: &str = "history/states";
/// Graphic source files kept for checkpoints, by the hash of their bytes.
const FILES_DIR: &str = "history/files";
/// Checkpoints made automatically before agent runs that are kept.
const MAX_AUTO_CHECKPOINTS: usize = 5;
const MAX_CHECKPOINTS: usize = 200;
const MAX_CHECKPOINT_NAME_CHARS: usize = 80;
const LOG_FILE: &str = "history/log.jsonl";
const LOG_SCHEMA_VERSION: u32 = 1;
/// Saved states a project keeps before its oldest steps go (George, 23 Oct).
pub const MAX_HISTORY_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_LABEL_CHARS: usize = 120;
const MAX_LOG_LINE_BYTES: usize = 64 * 1024;

/// Who made a step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Author {
    #[default]
    User,
    Agent,
}

/// What the caller says about the step it is about to make.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StepMeta {
    /// Said by the caller; without it the step is named from what changed ([`describe`]).
    pub label: Option<String>,
    pub by: Author,
    /// The MCP client's name, for an agent's step.
    pub agent: Option<String>,
    /// The MCP tool that made it.
    pub tool: Option<String>,
    /// The proposal batch the step accepted.
    pub batch: Option<String>,
    /// An agent's step that belongs to its run, so the run can be undone as one.
    pub joins_run: bool,
    /// The run this step undoes.
    pub undoes_run: Option<String>,
    /// The version this step goes back to.
    pub back_to: Option<u32>,
    /// Steps in a row with the same group are one undo step (layout keys pressed while
    /// playing, LAY-2).
    pub group: Option<String>,
    /// The graphic files (hashes) the step changes, kept while the step is (SAFE-3).
    pub files: Vec<String>,
}

impl StepMeta {
    /// Who is making a step on this thread: the agent while one of its calls runs, else the
    /// user.
    pub fn for_this_thread() -> Self {
        let mut meta = AGENT_CALL.with(|call| match &*call.borrow() {
            Some((agent, tool)) => Self {
                by: Author::Agent,
                agent: Some(agent.clone()),
                tool: Some(tool.clone()),
                joins_run: true,
                ..Self::default()
            },
            None => Self::default(),
        });
        meta.group = ONE_STEP.with(|group| group.borrow().clone());
        meta
    }
}

thread_local! {
    /// While set, the steps made on this thread are one undo step ([`as_one_step`]).
    static ONE_STEP: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Runs `change` with every step it makes on this thread joined into one undo step: one call
/// that changes several things at once.
pub fn as_one_step<T>(change: impl FnOnce() -> T) -> T {
    // Inside one already, its steps stay that one.
    if ONE_STEP.with(|g| g.borrow().is_some()) {
        return change();
    }
    struct Reset(Option<String>);
    impl Drop for Reset {
        fn drop(&mut self) {
            ONE_STEP.with(|g| *g.borrow_mut() = self.0.take());
        }
    }
    let id = format!("call-{}", uuid::Uuid::new_v4().simple());
    let previous = ONE_STEP.with(|g| g.borrow_mut().replace(id));
    let _reset = Reset(previous);
    change()
}

thread_local! {
    /// The agent and tool of the MCP call running on this thread. Tool calls run start to
    /// end on one blocking thread, so every step they make is theirs.
    static AGENT_CALL: std::cell::RefCell<Option<(String, String)>> = const { std::cell::RefCell::new(None) };
}

/// The longest a part of a version's note may be.
const MAX_NOTE_CHARS: usize = 400;

/// An agent's run ends after this long without one of its steps.
const RUN_GAP_SECONDS: i64 = 15 * 60;

/// Whether an agent's tool call runs on this thread ([`as_agent`]).
pub fn in_agent_call() -> bool {
    AGENT_CALL.with(|c| c.borrow().is_some())
}

/// Runs `call` with the steps it makes on this thread marked as `agent`'s, by `tool`.
pub fn as_agent<T>(agent: &str, tool: &str, call: impl FnOnce() -> T) -> T {
    struct Reset(Option<(String, String)>);
    impl Drop for Reset {
        fn drop(&mut self) {
            AGENT_CALL.with(|c| *c.borrow_mut() = self.0.take());
        }
    }
    let previous = AGENT_CALL.with(|c| c.borrow_mut().replace((agent.into(), tool.into())));
    let _reset = Reset(previous);
    call()
}

/// A short name for the change from `before` to `after`, from the parts that differ.
pub fn describe(before: &EditDocument, after: &EditDocument) -> String {
    let mut parts: Vec<String> = Vec::new();
    // Media added or taken out names the step; placing it on the timeline goes without saying.
    let had = |doc: &EditDocument, id: &str| doc.assets.iter().any(|a| a.id == id);
    let added: Vec<_> = after
        .assets
        .iter()
        .filter(|a| !had(before, &a.id))
        .collect();
    let removed: Vec<_> = before
        .assets
        .iter()
        .filter(|a| !had(after, &a.id))
        .collect();
    let media = |assets: &[&crate::sequence::Asset], verb: &str| -> Option<String> {
        if assets.is_empty() {
            return None;
        }
        let graphics = assets
            .iter()
            .all(|a| a.kind == crate::sequence::AssetKind::Graphic);
        let what = if graphics { "graphic" } else { "media file" };
        Some(match assets.len() {
            1 => format!("{verb} a {what}"),
            n => format!("{verb} {n} {what}s"),
        })
    };
    parts.extend(media(&added, "Added"));
    parts.extend(media(&removed, "Removed"));
    let placed = !parts.is_empty();
    if before.sequence != after.sequence {
        let (was, now) = (before.duration_us(), after.duration_us());
        // A blip is a few hundredths of a second: "0.0 s" would say nothing was cut.
        let seconds = |us: u64| match us {
            0..=99_999 => format!("{:.2} s", us as f64 / 1e6),
            _ => format!("{:.1} s", us as f64 / 1e6),
        };
        if now < was {
            parts.push(format!("Cut {}", seconds(was - now)));
        } else if now > was {
            parts.push(format!("Added {}", seconds(now - was)));
        } else if !placed {
            parts.push("Timeline edit".into());
        }
    }
    let (clips, shorts) = changed_kinds(&before.shorts, &after.shorts);
    let named: [(bool, &str); 17] = [
        (!placed && before.assets != after.assets, "Media"),
        (before.noise_mutes != after.noise_mutes, "Mouth noises"),
        (
            !same_zooms(&before.zooms, &after.zooms)
                || before.dismissed_zoom_ids != after.dismissed_zoom_ids
                || before.zoom_settings != after.zoom_settings,
            "Zooms",
        ),
        (before.layout != after.layout, "Layout"),
        (before.layouts != after.layouts, "Layout sections"),
        (before.audio != after.audio, "Sound"),
        (before.captions != after.captions, "Captions"),
        (before.chapters != after.chapters, "Chapters"),
        (before.markers != after.markers, "Markers"),
        (before.parts != after.parts, "Parts"),
        (clips, "Clips"),
        (shorts, "Shorts"),
        (before.style != after.style, "Style"),
        (before.cleanup != after.cleanup, "Cleanup settings"),
        (
            before.export != after.export || before.confirmed_format != after.confirmed_format,
            "Export settings",
        ),
        (
            before.preset != after.preset
                || before.shorts_preset != after.shorts_preset
                || before.clips_preset != after.clips_preset,
            "Preset",
        ),
        (before.short_layout != after.short_layout, "Short layout"),
    ];
    parts.extend(
        named
            .iter()
            .filter(|(changed, _)| *changed)
            .map(|(_, n)| n.to_string()),
    );
    finish(parts)
}

/// Whether clips cut from the video, and shorts made from a take, changed from `before` to
/// `after`.
fn changed_kinds(before: &[crate::shorts::Short], after: &[crate::shorts::Short]) -> (bool, bool) {
    let (mut clips, mut shorts) = (false, false);
    fn find<'a>(list: &'a [crate::shorts::Short], id: &str) -> Option<&'a crate::shorts::Short> {
        list.iter().find(|s| s.id == id)
    }
    for short in before.iter().chain(after) {
        if find(before, &short.id) != find(after, &short.id) {
            *if short.take.is_some() {
                &mut shorts
            } else {
                &mut clips
            } = true;
        }
    }
    if before != after && !clips && !shorts {
        // Only their order changed.
        clips = after.iter().any(|s| s.take.is_none());
        shorts = after.iter().any(|s| s.take.is_some());
    }
    (clips, shorts)
}

/// The same zooms, leaving out where they fall on the edited video: a cut moves that, and
/// a cut is not a zoom edit.
fn same_zooms(a: &[crate::zoom::ZoomKeyframe], b: &[crate::zoom::ZoomKeyframe]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a == &crate::zoom::ZoomKeyframe {
                edited_ranges: a.edited_ranges.clone(),
                ..b.clone()
            }
        })
}

fn finish(parts: Vec<String>) -> String {
    match parts.len() {
        0 => "Edit".into(),
        1 | 2 => parts.join(", "),
        n => format!("{}, {} and {} more", parts[0], parts[1], n - 2),
    }
}

/// One undoable change: the states on either side and what made it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub before: String,
    pub after: String,
    pub label: String,
    #[serde(default)]
    pub by: Author,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<String>,
    /// The agent run it was part of (`r-<n>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// The run this step undid as one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes_run: Option<String>,
    /// The version it is part of: every agent run is one, and so is going back to one (AGT-7).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    /// The version this step went back to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back_to: Option<u32>,
    /// The edit revision the step made.
    #[serde(default)]
    pub revision: u64,
    pub at: String,
    /// The next step with the same group joins this one ([`StepMeta::group`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// The graphic files (hashes in `history/files`) undoing or redoing it puts back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
}

/// The newest agent run in the undo history, as the Agent panel shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunView {
    pub agent: String,
    /// Its steps still in the history.
    pub changes: usize,
    pub started_at: String,
    pub ended_at: String,
    /// Nothing came after it, so it can be undone as one step.
    pub can_undo: bool,
    /// It was undone as one step (Undo brings it back while nothing came after).
    pub undone: bool,
    /// Why it cannot: the changes made after it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocked_by: Option<String>,
}

/// What an agent says about its run: the app can't see the chat it came from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionNote {
    /// What the user asked for, in their own words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// What was done, in a line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

/// One version of the edit, as the History popover lists it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionView {
    pub number: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(flatten)]
    pub note: VersionNote,
    pub ended_at: String,
    /// What changed, each change once with how often it was made.
    pub changes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub back_to: Option<u32>,
    /// The edit is this version now, with nothing done to it since.
    pub current: bool,
    /// Taken back with Undo (Redo brings it back).
    pub undone: bool,
}

/// What undoing a run takes back.
#[derive(Clone, Debug, PartialEq)]
pub struct RunUndo {
    pub run: String,
    pub agent: String,
    pub changes: usize,
    /// The state from before its first step.
    pub before: String,
    /// The revisions its steps made are above this one.
    pub since_revision: u64,
}

/// A named moment to go back to: the edit, each graphic's source files and the caption marks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Checkpoint {
    /// `c-<n>`.
    pub id: String,
    pub name: String,
    /// The edit's state (`history/states/`).
    pub state: String,
    #[serde(default)]
    pub by: Author,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// Made by the app before an agent run.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto: bool,
    pub at: String,
    /// Each graphic's source files: graphic id → path in its folder → file hash.
    #[serde(default)]
    pub graphics: BTreeMap<String, BTreeMap<String, String>>,
    /// Each transcript's caption marks, by sound key.
    #[serde(default)]
    pub captions: BTreeMap<String, CaptionSnapshot>,
}

/// One transcript's caption marks and the words they hang on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptionSnapshot {
    /// The transcript's word ids, hashed: marks come back only onto the same words.
    pub stamp: String,
    pub marks: BTreeMap<String, crate::transcript::CaptionMark>,
}

impl Checkpoint {
    /// The same edit, graphics and captions: saving it again would add nothing.
    pub fn same_as(&self, other: &Checkpoint) -> bool {
        self.state == other.state
            && self.graphics == other.graphics
            && self.captions == other.captions
    }
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase")]
enum Line {
    Header {
        #[serde(rename = "schemaVersion")]
        schema_version: u32,
        /// The highest version number given so far.
        #[serde(rename = "lastVersion", default)]
        last_version: u32,
    },
    Commit {
        step: Step,
    },
    /// `step` takes the place of the top undo step, which it joined.
    Join {
        step: Step,
    },
    Undo,
    Redo,
    /// The oldest `n` undo steps were let go to stay under the size limit.
    Drop {
        n: usize,
    },
    Checkpoint {
        checkpoint: Checkpoint,
    },
    CheckpointRename {
        id: String,
        name: String,
    },
    CheckpointDelete {
        id: String,
    },
    /// What the agent said about version `version`.
    VersionNote {
        version: u32,
        note: VersionNote,
    },
}

/// The undo and redo stacks as steps; the documents stay on disk until one is needed.
#[derive(Clone, Debug, Default)]
pub struct History {
    undo: Vec<Step>,
    redo: Vec<Step>,
    /// The hash of the current document, once it has been saved as a state.
    current: Option<String>,
    /// Size on disk of each saved state.
    sizes: HashMap<String, u64>,
    limit_bytes: u64,
    /// The next agent step starts a new run even if its agent's last one was recent
    /// (the agent began a new workflow).
    run_ended: bool,
    /// Oldest first.
    checkpoints: Vec<Checkpoint>,
    /// Size on disk of each kept graphic file.
    file_sizes: HashMap<String, u64>,
    /// The agent whose coming run already has its checkpoint: the calls before its first step
    /// (transcribing, say) change things but should not each save another.
    run_saved_for: Option<String>,
    /// The highest version number given, so a number is never used twice.
    last_version: u32,
    version_notes: BTreeMap<u32, VersionNote>,
}

impl History {
    pub fn empty() -> Self {
        Self {
            limit_bytes: MAX_HISTORY_BYTES,
            ..Self::default()
        }
    }

    pub fn undo_step(&self) -> Option<&Step> {
        self.undo.last()
    }

    pub fn redo_step(&self) -> Option<&Step> {
        self.redo.last()
    }

    pub fn undo_len(&self) -> usize {
        self.undo.len()
    }

    /// Ends the agents' current run: their next step starts another.
    pub fn end_run(&mut self) {
        self.run_ended = true;
    }

    /// The steps at the top of the undo stack that belong to the same run as the top one.
    fn top_run(&self) -> Option<&[Step]> {
        let run = self.undo.last()?.run.as_ref()?;
        let start = self
            .undo
            .iter()
            .rposition(|s| s.run.as_ref() != Some(run))
            .map_or(0, |i| i + 1);
        Some(&self.undo[start..])
    }

    /// The run an agent's next step belongs to: the top step's, while it is the same agent's,
    /// recent, and no workflow began since; else a new one.
    fn run_for(&mut self, agent: Option<&str>) -> String {
        let continues = self.continues_run(agent);
        self.run_ended = false;
        if continues {
            return self
                .undo
                .last()
                .and_then(|s| s.run.clone())
                .expect("checked above");
        }
        let next = self
            .undo
            .iter()
            .chain(self.redo.iter())
            .filter_map(|s| s.run.as_deref()?.strip_prefix("r-")?.parse::<u64>().ok())
            .max()
            .map_or(1, |n| n + 1);
        format!("r-{next}")
    }

    /// Whether `agent`'s next step would join the run on top rather than start one.
    pub fn continues_run(&self, agent: Option<&str>) -> bool {
        let now = chrono::Utc::now();
        !self.run_ended
            && self.undo.last().is_some_and(|top| {
                top.run.is_some()
                    && top.agent.as_deref() == agent
                    && chrono::DateTime::parse_from_rfc3339(&top.at).is_ok_and(|at| {
                        (now - at.with_timezone(&chrono::Utc)).num_seconds() < RUN_GAP_SECONDS
                    })
            })
    }

    /// The versions still in the history, newest first.
    pub fn versions(&self) -> Vec<VersionView> {
        let mut out: Vec<VersionView> = Vec::new();
        let steps = self
            .undo
            .iter()
            .map(|s| (s, false))
            .chain(self.redo.iter().rev().map(|s| (s, true)));
        let mut counts: Vec<(String, usize)> = Vec::new();
        for (step, undone) in steps {
            let Some(number) = step.version else { continue };
            if out.last().map(|v| v.number) != Some(number) {
                counts.clear();
                out.push(VersionView {
                    number,
                    agent: step.agent.clone(),
                    note: self.version_notes.get(&number).cloned().unwrap_or_default(),
                    ended_at: String::new(),
                    changes: Vec::new(),
                    back_to: step.back_to,
                    current: false,
                    undone,
                });
            }
            match counts.iter_mut().find(|(label, _)| *label == step.label) {
                Some((_, n)) => *n += 1,
                None => counts.push((step.label.clone(), 1)),
            }
            let version = out.last_mut().expect("pushed above");
            version.ended_at = step.at.clone();
            version.undone = undone;
            version.current = !undone && self.current.as_deref() == Some(step.after.as_str());
            version.changes = counts
                .iter()
                .map(|(label, n)| match n {
                    1 => label.clone(),
                    n => format!("{label} ({n} times)"),
                })
                .collect();
        }
        out.reverse();
        out
    }

    /// Keeps what `agent` says about its newest run. Parts left out stay as they were.
    pub fn note_version(
        &mut self,
        root: &Path,
        agent: &str,
        note: VersionNote,
    ) -> Result<u32, String> {
        let version = self
            .undo
            .iter()
            .rev()
            .find(|s| s.run.is_some() && s.agent.as_deref() == Some(agent))
            .and_then(|s| s.version)
            .ok_or("You have changed nothing yet, so there is no version to describe")?;
        let clean = |text: Option<String>| {
            text.map(|t| {
                t.split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(MAX_NOTE_CHARS)
                    .collect::<String>()
            })
            .filter(|t| !t.is_empty())
        };
        let kept = self.version_notes.entry(version).or_default();
        for (part, said) in [
            (&mut kept.words, note.words),
            (&mut kept.model, note.model),
            (&mut kept.summary, note.summary),
        ] {
            if let Some(said) = clean(said) {
                *part = Some(said);
            }
        }
        let note = kept.clone();
        self.append(root, &Line::VersionNote { version, note });
        Ok(version)
    }

    /// The edit's state as version `number` left it.
    pub fn version_state(&self, number: u32) -> Result<String, String> {
        self.undo
            .iter()
            .chain(self.redo.iter().rev())
            .rfind(|s| s.version == Some(number))
            .map(|s| s.after.clone())
            .ok_or_else(|| format!("No version {number} in the history any more"))
    }

    /// Whether `agent`'s coming run already has its checkpoint.
    pub fn run_saved(&self, agent: &str) -> bool {
        self.run_saved_for.as_deref() == Some(agent)
    }

    /// `agent`'s coming run has its checkpoint, until a step is made.
    pub fn saved_before_run(&mut self, agent: &str) {
        self.run_saved_for = Some(agent.to_string());
    }

    /// Oldest first.
    pub fn checkpoints(&self) -> &[Checkpoint] {
        &self.checkpoints
    }

    pub fn checkpoint(&self, id: &str) -> Result<&Checkpoint, String> {
        self.checkpoints
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("No checkpoint {id}"))
    }

    /// The steps newest first, at most `limit`, each with whether it is undone (waiting on
    /// the redo stack).
    pub fn recent_steps(&self, limit: usize) -> Vec<(&Step, bool)> {
        self.redo
            .iter()
            .map(|s| (s, true))
            .chain(self.undo.iter().rev().map(|s| (s, false)))
            .take(limit)
            .collect()
    }

    /// Keeps `checkpoint` (its state and files already saved), giving it an id and a clean
    /// name. Automatic ones beyond the newest few go.
    pub fn add_checkpoint(&mut self, root: &Path, mut checkpoint: Checkpoint) -> Checkpoint {
        let next = self
            .checkpoints
            .iter()
            .filter_map(|c| c.id.strip_prefix("c-")?.parse::<u64>().ok())
            .max()
            .map_or(1, |n| n + 1);
        checkpoint.id = format!("c-{next}");
        checkpoint.name = clean_name(&checkpoint.name);
        self.checkpoints.push(checkpoint.clone());
        self.append(
            root,
            &Line::Checkpoint {
                checkpoint: checkpoint.clone(),
            },
        );
        let autos: Vec<String> = self
            .checkpoints
            .iter()
            .filter(|c| c.auto)
            .map(|c| c.id.clone())
            .collect();
        let extra = autos.len().saturating_sub(MAX_AUTO_CHECKPOINTS);
        let mut gone: Vec<String> = autos.into_iter().take(extra).collect();
        // Past the cap, the oldest go whoever made them.
        let over = (self.checkpoints.len() - gone.len()).saturating_sub(MAX_CHECKPOINTS);
        let oldest: Vec<String> = self
            .checkpoints
            .iter()
            .filter(|c| !gone.contains(&c.id))
            .take(over)
            .map(|c| c.id.clone())
            .collect();
        gone.extend(oldest);
        for id in gone {
            self.checkpoints.retain(|c| c.id != id);
            self.append(root, &Line::CheckpointDelete { id });
        }
        self.prune(root);
        checkpoint
    }

    pub fn rename_checkpoint(&mut self, root: &Path, id: &str, name: &str) -> Result<(), String> {
        let name = clean_name(name);
        let checkpoint = self
            .checkpoints
            .iter_mut()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("No checkpoint {id}"))?;
        checkpoint.name = name.clone();
        // A checkpoint someone named is theirs to keep.
        checkpoint.auto = false;
        self.append(
            root,
            &Line::CheckpointRename {
                id: id.into(),
                name,
            },
        );
        Ok(())
    }

    pub fn delete_checkpoint(&mut self, root: &Path, id: &str) -> Result<(), String> {
        self.checkpoint(id)?;
        self.checkpoints.retain(|c| c.id != id);
        self.append(root, &Line::CheckpointDelete { id: id.into() });
        self.prune(root);
        Ok(())
    }

    /// Keeps a graphic file for checkpoints and returns its hash.
    pub fn save_file(&mut self, root: &Path, bytes: &[u8]) -> Result<String, String> {
        let hash = hex(&Sha256::digest(bytes));
        if self.file_sizes.contains_key(&hash) {
            return Ok(hash);
        }
        let size = write_packed(root, FILES_DIR, &file_path(root, &hash)?, bytes)?;
        self.file_sizes.insert(hash.clone(), size);
        Ok(hash)
    }

    /// A graphic file kept for checkpoints.
    pub fn load_file(&self, root: &Path, hash: &str) -> Result<Vec<u8>, String> {
        let file = open_regular(&file_path(root, hash)?)
            .map_err(|_| "A file this checkpoint kept is missing")?;
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(file)
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("A file this checkpoint kept could not be read: {e}"))?;
        if bytes.len() as u64 > MAX_FILE_BYTES {
            return Err("A file this checkpoint kept is too big".into());
        }
        Ok(bytes)
    }

    /// The newest agent run still in the undo history, and whether it can be undone. A run
    /// undone as one step is reported as such rather than the run before it.
    pub fn last_run(&self) -> Option<RunView> {
        let end = self
            .undo
            .iter()
            .rposition(|s| s.run.is_some() || s.undoes_run.is_some())?;
        let (run, undone) = match &self.undo[end].undoes_run {
            Some(run) => (run, true),
            None => (self.undo[end].run.as_ref()?, false),
        };
        let steps: Vec<&Step> = self.undo[..=end]
            .iter()
            .filter(|s| s.run.as_ref() == Some(run))
            .collect();
        let first = steps.first()?;
        let last = steps.last()?;
        let after = &self.undo[end + 1..];
        Some(RunView {
            agent: first.agent.clone().unwrap_or_else(|| "agent".into()),
            changes: steps.len(),
            started_at: first.at.clone(),
            ended_at: last.at.clone(),
            can_undo: !undone && after.is_empty(),
            undone,
            blocked_by: match after {
                [] => None,
                [one] => Some(format!("\"{}\"", one.label)),
                [.., last] => Some(format!("\"{}\" and {} more", last.label, after.len() - 1)),
            },
        })
    }

    /// `agent`'s newest run still in the undo history: its steps, then the user's own steps
    /// made since it began, oldest first.
    pub fn run_of(&self, agent: &str) -> Option<(Vec<&Step>, Vec<&Step>)> {
        let agent = clean_label(agent);
        let run = self
            .undo
            .iter()
            .rev()
            .find(|s| s.agent.as_deref() == Some(agent.as_str()) && s.run.is_some())?
            .run
            .clone();
        let first = self.undo.iter().position(|s| s.run == run)?;
        let (mine, users): (Vec<&Step>, Vec<&Step>) = self.undo[first..]
            .iter()
            .filter(|s| s.run == run || s.by == Author::User)
            .partition(|s| s.run == run);
        Some((mine, users))
    }

    /// What undoing the newest run would take back, or why it cannot be.
    pub fn run_to_undo(&self) -> Result<RunUndo, String> {
        let Some(steps) = self.top_run() else {
            return Err(match self.last_run() {
                Some(RunView {
                    blocked_by: Some(after),
                    ..
                }) => format!(
                    "The agent's last run cannot be undone as one step: {after} came after it. \
                     Undo those first."
                ),
                Some(run) if run.undone => {
                    "The agent's last run is already undone; `undo` brings it back".into()
                }
                _ => "No agent run to undo".into(),
            });
        };
        Ok(RunUndo {
            run: steps[0].run.clone().unwrap_or_default(),
            agent: steps[0].agent.clone().unwrap_or_else(|| "agent".into()),
            changes: steps.len(),
            before: steps[0].before.clone(),
            since_revision: steps
                .iter()
                .map(|s| s.revision)
                .min()
                .unwrap_or(0)
                .saturating_sub(1),
        })
    }

    #[cfg(test)]
    pub fn set_limit_bytes(&mut self, limit: u64) {
        self.limit_bytes = limit;
    }

    #[cfg(test)]
    pub fn stored_bytes(&self) -> u64 {
        self.sizes.values().sum()
    }

    #[cfg(test)]
    pub fn kept_files(&self) -> usize {
        self.file_sizes.len()
    }

    /// The history saved beside `current` (the document just read from `project.json`), with
    /// a note when something had to be repaired. Never fails: a history that cannot be read
    /// is set aside and the project starts with none, as before this existed.
    pub fn open(root: &Path, current: &EditDocument) -> (Self, Option<String>) {
        let mut history = Self::empty();
        let replayed = match read_log(root) {
            Ok(Some(lines)) => lines,
            Ok(None) => return (history, None),
            Err(error) => {
                let note = set_aside_log(root)
                    .map(|kept| {
                        format!(
                            "The undo history could not be read ({error}); it was kept as {kept}"
                        )
                    })
                    .unwrap_or_else(|e| {
                        format!("The undo history could not be read ({error}) or set aside ({e})")
                    });
                return (history, Some(note));
            }
        };
        for line in replayed {
            history.replay(line);
        }
        let sizes = state_sizes(root);
        let have = |hash: &String| sizes.contains_key(hash);
        trim_unreachable(&mut history.undo, &have);
        trim_unreachable(&mut history.redo, &have);
        let known = history.current.clone().filter(|h| have(h));
        history.checkpoints.retain(|c| have(&c.state));
        history.sizes = sizes;
        history.file_sizes = file_sizes(root);
        let mut note = None;
        match state_hash(current) {
            Ok((hash, _))
                if Some(&hash) != history.current.as_ref()
                    && !same_document(root, history.current.as_deref(), current) =>
            {
                // A crash between saving the edit and the log, or a change made elsewhere:
                // the edit on disk wins and becomes a step, so nothing is lost either way.
                if let Some(before) = known {
                    if store_state(root, current, &mut history.sizes).is_ok() {
                        history.redo.clear();
                        history.undo.push(Step {
                            before,
                            after: hash.clone(),
                            label: "Change made outside Aero Studio".into(),
                            by: Author::User,
                            agent: None,
                            tool: None,
                            batch: None,
                            run: None,
                            undoes_run: None,
                            version: None,
                            back_to: None,
                            revision: current.revision,
                            at: now(),
                            group: None,
                            files: Vec::new(),
                        });
                        note = Some(
                            "The edit had changed since its undo history was saved; the change \
                             is kept as an undo step"
                                .into(),
                        );
                    }
                } else {
                    history.undo.clear();
                    history.redo.clear();
                }
                history.current = Some(hash).filter(|h| history.sizes.contains_key(h));
            }
            Ok(_) => {}
            Err(_) => {
                history.undo.clear();
                history.redo.clear();
                history.current = None;
            }
        }
        if let Err(error) = history.compact(root) {
            eprintln!("history: could not rewrite the log: {error}");
        }
        history.prune(root);
        (history, note)
    }

    /// The steps saved in `root`'s log, only read: nothing on disk is repaired or rewritten,
    /// so another project's history can be looked at while it is closed (LOOP-1). A log that
    /// cannot be read gives none.
    pub fn read(root: &Path) -> Self {
        let mut history = Self::empty();
        for line in read_log(root).ok().flatten().unwrap_or_default() {
            history.replay(line);
        }
        history
    }

    fn replay(&mut self, line: Line) {
        if let Line::Commit { step } | Line::Join { step } = &line {
            self.last_version = self.last_version.max(step.version.unwrap_or(0));
        }
        match line {
            Line::Header { last_version, .. } => self.last_version = last_version,
            Line::Commit { step } => {
                self.current = Some(step.after.clone());
                self.undo.push(step);
                self.redo.clear();
            }
            Line::Join { step } => {
                self.undo.pop();
                self.current = Some(step.after.clone());
                self.undo.push(step);
                self.redo.clear();
            }
            Line::Undo => {
                if let Some(step) = self.undo.pop() {
                    self.current = Some(step.before.clone());
                    self.redo.push(step);
                }
            }
            Line::Redo => {
                if let Some(step) = self.redo.pop() {
                    self.current = Some(step.after.clone());
                    self.undo.push(step);
                }
            }
            Line::Drop { n } => {
                self.undo.drain(..n.min(self.undo.len()));
            }
            Line::Checkpoint { checkpoint } => {
                self.checkpoints.retain(|c| c.id != checkpoint.id);
                self.checkpoints.push(checkpoint);
            }
            Line::CheckpointRename { id, name } => {
                if let Some(c) = self.checkpoints.iter_mut().find(|c| c.id == id) {
                    c.name = name;
                    c.auto = false;
                }
            }
            Line::CheckpointDelete { id } => self.checkpoints.retain(|c| c.id != id),
            Line::VersionNote { version, note } => {
                self.version_notes.insert(version, note);
            }
        }
    }

    /// Saves `document` as a state if it is new and returns its hash.
    pub fn save_state(&mut self, root: &Path, document: &EditDocument) -> Result<String, String> {
        store_state(root, document, &mut self.sizes)
    }

    /// The current document is now the state `hash` (saved already), without a step.
    pub fn adopt_current(&mut self, hash: String) {
        self.current = Some(hash);
    }

    /// The hash of the current document, saving it first when history starts with it.
    pub fn current_state(
        &mut self,
        root: &Path,
        document: &EditDocument,
    ) -> Result<String, String> {
        if let Some(hash) = self.current.clone().filter(|h| self.sizes.contains_key(h)) {
            return Ok(hash);
        }
        let hash = self.save_state(root, document)?;
        self.current = Some(hash.clone());
        Ok(hash)
    }

    /// The document saved as `hash`.
    pub fn load_state(&self, root: &Path, hash: &str) -> Result<EditDocument, String> {
        load_state(root, hash)
    }

    /// Records a step whose edit is already saved in `project.json`; `label` is used when
    /// `meta` has none.
    pub fn record_commit(
        &mut self,
        root: &Path,
        before: String,
        after: String,
        meta: StepMeta,
        revision: u64,
        label: impl FnOnce() -> String,
    ) {
        let joins_run = meta.by == Author::Agent && meta.joins_run;
        let same = (joins_run && self.continues_run(meta.agent.as_deref()))
            .then(|| self.undo.last().and_then(|s| s.version))
            .flatten();
        let run = joins_run.then(|| self.run_for(meta.agent.as_deref()));
        let version = (joins_run || meta.back_to.is_some()).then(|| {
            same.unwrap_or_else(|| {
                self.last_version += 1;
                self.last_version
            })
        });
        self.run_saved_for = None;
        if meta.by == Author::User {
            self.run_ended = false;
        }
        // A step of the top one's group joins it: it undoes back to before the first.
        let joins = meta.group.is_some()
            && self
                .undo
                .last()
                .is_some_and(|top| top.group == meta.group && top.after == before);
        let mut files = meta.files;
        let before = if joins {
            let top = self.undo.pop().expect("checked above");
            files.extend(top.files);
            files.sort();
            files.dedup();
            top.before
        } else {
            before
        };
        let step = Step {
            before,
            after: after.clone(),
            label: clean_label(&meta.label.unwrap_or_else(label)),
            by: meta.by,
            agent: meta.agent.map(|a| clean_label(&a)),
            tool: meta.tool.map(|t| clean_label(&t)),
            batch: meta.batch,
            run,
            undoes_run: meta.undoes_run,
            version,
            back_to: meta.back_to,
            revision,
            at: now(),
            group: meta.group,
            files,
        };
        self.current = Some(after);
        self.undo.push(step.clone());
        self.redo.clear();
        if joins {
            self.append(root, &Line::Join { step });
        } else {
            self.append(root, &Line::Commit { step });
        }
        self.prune(root);
    }

    pub fn record_undo(&mut self, root: &Path) {
        if let Some(step) = self.undo.pop() {
            self.current = Some(step.before.clone());
            self.redo.push(step);
            self.append(root, &Line::Undo);
        }
    }

    pub fn record_redo(&mut self, root: &Path) {
        if let Some(step) = self.redo.pop() {
            self.current = Some(step.after.clone());
            self.undo.push(step);
            self.append(root, &Line::Redo);
        }
    }

    /// The edit is already saved, so a log that cannot be written is repaired at the next
    /// open (the change comes back as one step) rather than failing the edit.
    fn append(&self, root: &Path, line: &Line) {
        if let Err(error) = append_line(root, line) {
            eprintln!("history: could not write the log: {error}");
        }
    }

    /// Lets the oldest steps go while the saved states are over the limit, and deletes states
    /// nothing refers to any more.
    fn prune(&mut self, root: &Path) {
        let mut uses: HashMap<&str, usize> = HashMap::new();
        for step in self.undo.iter().chain(self.redo.iter()) {
            *uses.entry(&step.before).or_default() += 1;
            *uses.entry(&step.after).or_default() += 1;
        }
        if let Some(current) = &self.current {
            *uses.entry(current).or_default() += 1;
        }
        // A checkpoint's state is never let go.
        for checkpoint in &self.checkpoints {
            *uses.entry(&checkpoint.state).or_default() += 1;
        }
        let mut total: u64 = self
            .sizes
            .iter()
            .filter(|(hash, _)| uses.contains_key(hash.as_str()))
            .map(|(_, size)| size)
            .sum();
        let mut dropped = 0;
        while total > self.limit_bytes && dropped < self.undo.len() {
            let step = &self.undo[dropped];
            for hash in [step.before.as_str(), step.after.as_str()] {
                let count = uses.get_mut(hash).expect("counted above");
                *count -= 1;
                if *count == 0 {
                    total = total.saturating_sub(self.sizes.get(hash).copied().unwrap_or(0));
                }
            }
            dropped += 1;
        }
        let unused: Vec<String> = self
            .sizes
            .keys()
            .filter(|hash| uses.get(hash.as_str()).copied().unwrap_or(0) == 0)
            .cloned()
            .collect();
        if dropped > 0 {
            self.undo.drain(..dropped);
            self.append(root, &Line::Drop { n: dropped });
        }
        for hash in unused {
            if let Ok(path) = state_path(root, &hash) {
                if fs::remove_file(path).is_ok() {
                    self.sizes.remove(&hash);
                }
            }
        }
        // Kept: a checkpoint's graphic files, and those a step still held puts back.
        let kept: std::collections::HashSet<&String> = self
            .checkpoints
            .iter()
            .flat_map(|c| c.graphics.values().flat_map(|files| files.values()))
            .chain(
                self.undo
                    .iter()
                    .chain(self.redo.iter())
                    .flat_map(|s| &s.files),
            )
            .collect();
        let unused: Vec<String> = self
            .file_sizes
            .keys()
            .filter(|hash| !kept.contains(hash))
            .cloned()
            .collect();
        for hash in unused {
            if let Ok(path) = file_path(root, &hash) {
                if fs::remove_file(path).is_ok() {
                    self.file_sizes.remove(&hash);
                }
            }
        }
    }

    /// Rewrites the log as just the steps it still holds.
    fn compact(&self, root: &Path) -> Result<(), String> {
        let mut text = line_text(&Line::Header {
            schema_version: LOG_SCHEMA_VERSION,
            last_version: self.last_version,
        })?;
        // Commit every step in order, then undo back to where the edit is now.
        for step in self.undo.iter().chain(self.redo.iter().rev()) {
            text.push_str(&line_text(&Line::Commit { step: step.clone() })?);
        }
        for _ in &self.redo {
            text.push_str(&line_text(&Line::Undo)?);
        }
        for checkpoint in &self.checkpoints {
            text.push_str(&line_text(&Line::Checkpoint {
                checkpoint: checkpoint.clone(),
            })?);
        }
        for (version, note) in &self.version_notes {
            if self.version_state(*version).is_ok() {
                text.push_str(&line_text(&Line::VersionNote {
                    version: *version,
                    note: note.clone(),
                })?);
            }
        }
        ensure_dirs(root)?;
        let path = safe_path(root, LOG_FILE)?;
        crate::files::write_durable(&path, text.as_bytes())?;
        Ok(())
    }
}

/// Whether the state saved as `hash` is `document` (its revision aside), for when their hashes
/// differ although nothing changed: a number read back one bit off, say.
fn same_document(root: &Path, hash: Option<&str>, document: &EditDocument) -> bool {
    let Some(saved) = hash.and_then(|h| load_state(root, h).ok()) else {
        return false;
    };
    let (mut saved, mut document) = (stored_form(&saved), stored_form(document));
    saved.revision = 0;
    document.revision = 0;
    saved == document
}

/// Drops steps that can no longer be reached because a state they need is missing: on the
/// undo stack everything older than such a step, on the redo stack everything after it.
fn trim_unreachable(steps: &mut Vec<Step>, have: &impl Fn(&String) -> bool) {
    if let Some(i) = steps
        .iter()
        .rposition(|s| !have(&s.before) || !have(&s.after))
    {
        steps.drain(..=i);
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn clean_label(label: &str) -> String {
    let label: String = label
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_LABEL_CHARS)
        .collect();
    let label = label.trim();
    if label.is_empty() {
        "Edit".into()
    } else {
        label.to_string()
    }
}

fn clean_name(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_CHECKPOINT_NAME_CHARS)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        "Checkpoint".into()
    } else {
        name.to_string()
    }
}

/// The largest graphic file a checkpoint keeps (a graphic's whole source is capped at this).
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;

fn is_hash(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn file_path(root: &Path, hash: &str) -> Result<std::path::PathBuf, String> {
    if !is_hash(hash) {
        return Err("Invalid kept file".into());
    }
    safe_path(root, &format!("{FILES_DIR}/{hash}.gz"))
}

/// Writes `bytes` gzip-compressed to `path` (in `dir`) atomically; returns its size on disk.
fn write_packed(root: &Path, dir: &str, path: &Path, bytes: &[u8]) -> Result<u64, String> {
    if let Ok(meta) = fs::symlink_metadata(path) {
        if meta.is_file() {
            return Ok(meta.len());
        }
    }
    let dir = safe_path(root, dir)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).map_err(|e| e.to_string())?;
    let packed = encoder.finish().map_err(|e| e.to_string())?;
    crate::files::write_durable(path, &packed)?;
    Ok(packed.len() as u64)
}

fn file_sizes(root: &Path) -> HashMap<String, u64> {
    hashed_sizes(root, FILES_DIR, ".gz")
}

/// The size of each file named by a hash in folder `dir`.
fn hashed_sizes(root: &Path, dir: &str, suffix: &str) -> HashMap<String, u64> {
    let mut sizes = HashMap::new();
    let Ok(dir) = safe_path(root, dir) else {
        return sizes;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return sizes;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(hash) = name.to_str().and_then(|n| n.strip_suffix(suffix)) else {
            continue;
        };
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() && is_hash(hash) {
                sizes.insert(hash.to_string(), meta.len());
            }
        }
    }
    sizes
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn ensure_dirs(root: &Path) -> Result<(), String> {
    let states = safe_path(root, STATES_DIR)?;
    fs::create_dir_all(states).map_err(|e| e.to_string())
}

fn state_path(root: &Path, hash: &str) -> Result<std::path::PathBuf, String> {
    if !is_hash(hash) {
        return Err("Invalid history state".into());
    }
    safe_path(root, &format!("{STATES_DIR}/{hash}.json.gz"))
}

/// The JSON a state is saved as, and its hash.
fn state_hash(document: &EditDocument) -> Result<(String, Vec<u8>), String> {
    let mut stored = stored_form(document);
    stored.revision = 0;
    let json = serde_json::to_vec(&crate::preset::stored(&stored)?).map_err(|e| e.to_string())?;
    let hash = hex(&Sha256::digest(&json));
    Ok((hash, json))
}

fn store_state(
    root: &Path,
    document: &EditDocument,
    sizes: &mut HashMap<String, u64>,
) -> Result<String, String> {
    let (hash, json) = state_hash(document)?;
    if sizes.contains_key(&hash) {
        return Ok(hash);
    }
    ensure_dirs(root)?;
    let path = state_path(root, &hash)?;
    if let Ok(meta) = fs::symlink_metadata(&path) {
        if meta.is_file() {
            sizes.insert(hash.clone(), meta.len());
            return Ok(hash);
        }
    }
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&json).map_err(|e| e.to_string())?;
    let packed = encoder.finish().map_err(|e| e.to_string())?;
    crate::files::write_durable(&path, &packed)?;
    sizes.insert(hash.clone(), packed.len() as u64);
    Ok(hash)
}

fn load_state(root: &Path, hash: &str) -> Result<EditDocument, String> {
    let path = state_path(root, hash)?;
    let file = open_regular(&path).map_err(|_| "That step's saved edit is missing")?;
    let mut json = Vec::new();
    flate2::read::GzDecoder::new(file)
        .take(MAX_EDIT_BYTES + 1)
        .read_to_end(&mut json)
        .map_err(|e| format!("That step's saved edit could not be read: {e}"))?;
    if json.len() as u64 > MAX_EDIT_BYTES {
        return Err("That step's saved edit exceeds the size limit".into());
    }
    // No migration: a state from an earlier AeroEdits simply cannot be gone back to.
    let mut document = serde_json::from_slice(&json)
        .map_err(|e| e.to_string())
        .and_then(crate::preset::read)
        .map_err(|_| "That step was saved by an earlier Aero Studio and cannot be restored")?;
    document.validate()?;
    document.attach_zoom_ranges();
    Ok(document)
}

fn state_sizes(root: &Path) -> HashMap<String, u64> {
    hashed_sizes(root, STATES_DIR, ".json.gz")
}

fn line_text(line: &Line) -> Result<String, String> {
    let mut text = serde_json::to_string(line).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

fn append_line(root: &Path, line: &Line) -> Result<(), String> {
    ensure_dirs(root)?;
    let path = safe_path(root, LOG_FILE)?;
    let fresh = !path.is_file();
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    let mut text = String::new();
    if fresh {
        text.push_str(&line_text(&Line::Header {
            schema_version: LOG_SCHEMA_VERSION,
            last_version: 0,
        })?);
    }
    text.push_str(&line_text(line)?);
    file.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    file.sync_data().map_err(|e| e.to_string())
}

/// The log's lines, `None` when there is none. A last line cut short by a crash is ignored.
fn read_log(root: &Path) -> Result<Option<Vec<Line>>, String> {
    let path = safe_path(root, LOG_FILE)?;
    if !path.is_file() {
        return Ok(None);
    }
    let file = open_regular(&path)?;
    let mut lines = Vec::new();
    let mut raw: Vec<String> = Vec::new();
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.len() > MAX_LOG_LINE_BYTES {
            return Err("a line is too long".into());
        }
        if !line.trim().is_empty() {
            raw.push(line);
        }
    }
    let count = raw.len();
    for (i, text) in raw.into_iter().enumerate() {
        match serde_json::from_str::<Line>(&text) {
            Ok(Line::Header { schema_version, .. }) if schema_version != LOG_SCHEMA_VERSION => {
                return Err(format!("unsupported version {schema_version}"));
            }
            Ok(line) => lines.push(line),
            Err(_) if i + 1 == count => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(Some(lines))
}

fn set_aside_log(root: &Path) -> Result<String, String> {
    let path = safe_path(root, LOG_FILE)?;
    for n in 1..1000 {
        let name = format!("log.unreadable-{n}.jsonl");
        let target = safe_path(root, &format!("{HISTORY_DIR}/{name}"))?;
        if fs::symlink_metadata(&target).is_ok() {
            continue;
        }
        fs::rename(&path, &target).map_err(|e| e.to_string())?;
        return Ok(format!("{HISTORY_DIR}/{name}"));
    }
    Err("There are too many set-aside histories".into())
}
