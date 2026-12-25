//! `plan`: the agent's plan for the edit, kept as `plan.md` in the project folder, so what was
//! planned and what the user locked survives between turns and chats (PLAN-1). Rows name
//! moments by word ids; reading the plan says where each of those words plays now, so a later
//! cut moves the row without the file changing.
use super::tools::{clock, params, schema, text, with_reader, Ctx, Output, ToolDef};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;
use std::path::Path;

pub const PLAN_FILE: &str = "plan.md";
const MAX_CHARS: usize = 24_000;

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "plan",
    description: "The plan for this edit, a Markdown file kept in the project (`plan.md`): \
        per moment the words (ids from `transcript_get`), purpose, what the viewer sees, \
        treatment and reason, then what the user locked. `op`: `read` (the default) gives it \
        and where its words play now (a range `w-1..w-9` as the stretch its kept words play, \
        or `cut`); `write` with `text` \
        replaces it; `edit` with `edits` (`[{oldText, newText}]`, each old text found once) \
        changes parts. Write what you will do as `- [ ]` lines and tick them (`- [x]`) as you \
        finish: the user sees them as a checklist. Read it at the start of a turn when `status` names one, keep it \
        current as the user decides, and follow what it locks.",
    schema: schema::<PlanArgs>,
    read_only: false,
    run: plan,
}];

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum PlanOp {
    #[default]
    Read,
    Write,
    Edit,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlanArgs {
    /// read (default), write or edit.
    #[serde(default)]
    pub op: PlanOp,
    /// write: the whole plan, Markdown.
    #[serde(default)]
    pub text: Option<String>,
    /// edit: each `oldText` (found once in the plan) becomes its `newText`, in order.
    #[serde(default)]
    pub edits: Vec<PlanEdit>,
}

#[derive(Deserialize, JsonSchema, Clone)]
#[serde(rename_all = "camelCase")]
pub struct PlanEdit {
    pub old_text: String,
    pub new_text: String,
}

/// The plan in project folder `root`, if one was written.
pub fn load(root: &Path) -> Result<Option<String>, String> {
    match std::fs::read_to_string(root.join(PLAN_FILE)) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("Could not read the plan: {e}")),
    }
}

/// The plan's checklist: its `- [ ]` and `- [x]` lines, as (text, done).
pub fn steps(plan: &str) -> Vec<(String, bool)> {
    plan.lines()
        .filter_map(|line| {
            let line = line.trim_start();
            let rest = ["- [", "* [", "+ ["]
                .iter()
                .find_map(|bullet| line.strip_prefix(bullet))?;
            let (mark, text) = rest.split_once(']')?;
            let done = match mark {
                " " | "" => false,
                "x" | "X" => true,
                _ => return None,
            };
            // Shown as plain text: without Markdown's bold and code marks.
            let text = text.replace("**", "").replace('`', "").trim().to_string();
            (!text.is_empty()).then_some((text, done))
        })
        .collect()
}

fn save(root: &Path, plan: &str) -> Result<(), String> {
    crate::files::write_atomic(&root.join(PLAN_FILE), plan.as_bytes())
}

/// `plan` with each `old_text` replaced once by its `new_text`, in order.
pub fn apply_edits(plan: &str, edits: &[PlanEdit]) -> Result<String, String> {
    if edits.is_empty() {
        return Err("Give `edits`: `[{oldText, newText}]`".into());
    }
    let mut out = plan.to_string();
    for (n, edit) in edits.iter().enumerate() {
        let found = if edit.old_text.is_empty() {
            0
        } else {
            out.matches(edit.old_text.as_str()).count()
        };
        if found != 1 {
            return Err(format!(
                "Edit {}: its `oldText` is in the plan {found} times; it must be there once \
                 (nothing was changed)",
                n + 1
            ));
        }
        out = out.replacen(edit.old_text.as_str(), &edit.new_text, 1);
    }
    Ok(out)
}

/// The word id (`w-12`, `w-c3`) starting at byte `at`, when one starts there as a whole word.
fn id_at(plan: &str, at: usize) -> Option<&str> {
    let bytes = plan.as_bytes();
    if !plan[at..].starts_with("w-") || (at > 0 && bytes[at - 1].is_ascii_alphanumeric()) {
        return None;
    }
    let mut end = at + 2;
    if bytes.get(end) == Some(&b'c') {
        end += 1;
    }
    let digits = bytes[end..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    let ends_word = bytes
        .get(end + digits)
        .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'-');
    (digits > 0 && ends_word).then(|| &plan[at..end + digits])
}

/// Where the name of the word id at `at` starts: at its sound (`rec.mic:w-12`) when it has one.
fn name_from(plan: &str, at: usize) -> usize {
    let Some(before) = plan[..at].strip_suffix(':') else {
        return at;
    };
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    let key = &before[before.trim_end_matches(part).len()..];
    // "a..b.mic:w-1" is a range's end: only what follows the dots is the sound.
    let key = key.rsplit("..").next().unwrap_or(key);
    match key.split_once('.') {
        Some((asset, stream)) if !asset.is_empty() && !stream.is_empty() => at - 1 - key.len(),
        _ => at,
    }
}

/// The word named from byte `from` on, with or without its sound.
fn named_at(plan: &str, from: usize) -> Option<&str> {
    if let Some(id) = id_at(plan, from) {
        return Some(id);
    }
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    let key = plan[from..].len() - plan[from..].trim_start_matches(part).len();
    let at = from + key + 1;
    if key == 0 || plan.as_bytes().get(from + key) != Some(&b':') || !plan.is_char_boundary(at) {
        return None;
    }
    let id = id_at(plan, at)?;
    (name_from(plan, at) == from).then(|| &plan[from..at + id.len()])
}

/// The words a plan names, each once, in the order they first appear: a range `w-1..w-12`
/// as `("w-1", Some("w-12"))`, a lone id as `("w-40", None)`, each with its sound where the
/// plan gives it.
pub fn word_refs(plan: &str) -> Vec<(&str, Option<&str>)> {
    let mut out: Vec<(&str, Option<&str>)> = Vec::new();
    let mut i = 0;
    while let Some(found) = plan[i..].find("w-") {
        let at = i + found;
        i = at + 2;
        let Some(id) = id_at(plan, at) else {
            continue;
        };
        let after = at + id.len();
        let first = &plan[name_from(plan, at)..after];
        let last = plan[after..]
            .strip_prefix("..")
            .and_then(|_| named_at(plan, after + 2));
        if let Some(last) = last {
            i = after + 2 + last.len();
        }
        let named = |id: &str| out.iter().any(|(a, b)| *a == id || *b == Some(id));
        let item = (first, last);
        if !out.contains(&item) && (last.is_some() || !named(first)) {
            out.push(item);
        }
    }
    out
}

fn plan(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: PlanArgs = params(args)?;
    let root = with_reader(ctx.state, |reader| Ok(reader.root().to_path_buf()))?;
    let had = load(&root)?;
    let next = match args.op {
        PlanOp::Read => return read(ctx, had),
        PlanOp::Write => args.text.ok_or("Give `text`: the whole plan, Markdown")?,
        PlanOp::Edit => apply_edits(
            had.as_deref()
                .ok_or("There is no plan yet: `op: write` with `text` makes one")?,
            &args.edits,
        )?,
    };
    if next.trim().is_empty() {
        return Err("A plan needs some text".into());
    }
    let chars = next.chars().count();
    if chars > MAX_CHARS {
        return Err(format!(
            "That plan is {chars} characters; keep it under {MAX_CHARS} (one row per moment)"
        ));
    }
    save(&root, &next)?;
    text(format!(
        "{} the plan ({} lines, {chars} characters), {PLAN_FILE} in the project.",
        if had.is_some() { "Saved" } else { "Wrote" },
        next.lines().count()
    ))
}

fn read(ctx: &Ctx, plan: Option<String>) -> Result<Vec<Output>, String> {
    let Some(plan) = plan else {
        return text(
            "No plan yet. Once the user agrees what to do, `plan` with `op: write` and `text` \
             keeps it in the project: a table with a row per moment (words, purpose, what the \
             viewer sees, treatment, reason), then what the user locked."
                .to_string(),
        );
    };
    let refs = word_refs(&plan);
    let mut out = plan.clone();
    if refs.is_empty() {
        return text(out);
    }
    // Where its words play now.
    let places = super::actions::speech(ctx, None).map(|speech| {
        refs.iter()
            .map(|&(first, last)| {
                let name = last.map_or(first.to_string(), |last| format!("{first}..{last}"));
                match speech.find_span(first, last.unwrap_or(first)) {
                    Ok((a, b)) if a.index <= b.index => {
                        let words = &a.voice.transcript.words[a.index..=b.index];
                        format!("{name} {}", place(words, &a.voice.clock))
                    }
                    Ok(_) => format!("{name} out of order"),
                    Err(why) => format!("{name}: {why}"),
                }
            })
            .collect::<Vec<_>>()
    });
    if let Ok(places) = places {
        out.push_str(&format!(
            "\n\n---\nWhere its words play now: {}.",
            places.join(", ")
        ));
    }
    text(out)
}

/// Where `words` play on the edited timeline: the start of a single word, or the stretch from
/// the first kept word to the last with a count when some are cut; `cut` when none are kept.
fn place(
    words: &[crate::transcript::TranscriptWord],
    clock_of: &crate::timeline::TimelineMapper,
) -> String {
    let kept: Vec<_> = words
        .iter()
        .filter(|w| crate::transcript::edit::kept(w, clock_of))
        .collect();
    let (Some(first), Some(last)) = (kept.first(), kept.last()) else {
        return "cut".into();
    };
    let start = clock_of.source_to_edited_us(first.source_start_us);
    let Some(start) = start.or_else(|| {
        let mid = first.source_start_us + (first.source_end_us - first.source_start_us) / 2;
        clock_of.source_to_edited_us(mid)
    }) else {
        return "cut".into();
    };
    if words.len() == 1 {
        return clock(start);
    }
    let end = clock_of
        .source_to_edited_us(last.source_end_us)
        .or_else(|| clock_of.source_to_edited_us(last.source_start_us))
        .unwrap_or(start);
    let span = format!("{}-{}", clock(start), clock(end));
    if kept.len() == words.len() {
        span
    } else {
        format!("{span} ({} of {} words kept)", kept.len(), words.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(old: &str, new: &str) -> PlanEdit {
        PlanEdit {
            old_text: old.into(),
            new_text: new.into(),
        }
    }

    #[test]
    fn edits_change_text_found_once_and_nothing_else() {
        let plan = "| w-1..w-9 | title card | locked |\n| w-20..w-31 | steps |\n";
        assert_eq!(
            apply_edits(plan, &[edit("steps", "steps-link"), edit("locked", "")]).unwrap(),
            "| w-1..w-9 | title card |  |\n| w-20..w-31 | steps-link |\n"
        );
        // Twice, or not at all: refused whole.
        assert!(apply_edits(plan, &[edit("| w-", "x")]).is_err());
        assert!(apply_edits(plan, &[edit("steps", "a"), edit("nowhere", "b")]).is_err());
        assert!(apply_edits(plan, &[edit("", "b")]).is_err());
        assert!(apply_edits(plan, &[]).is_err());
    }

    #[test]
    fn the_checklist_is_the_plans_box_lines() {
        let plan = "# Plan\r\n- [x] Cut the silences\r\n  - [ ] **Zooms** on `Settings`\r\n\
                    * [X] Chapters\n- a note\n- [link](x) no\n- [ ]\n| w-1 | [ ] no |\n";
        let step = |text: &str, done| (text.to_string(), done);
        assert_eq!(
            steps(plan),
            vec![
                step("Cut the silences", true),
                step("Zooms on Settings", false),
                step("Chapters", true)
            ]
        );
        assert!(steps("").is_empty());
    }

    #[test]
    fn word_refs_are_found_once_each_and_only_whole() {
        let plan = "w-1..w-12 hook; w-12 again; w-c3 fixed; aw-5 no; w-7x no; w- no; (w-40)";
        assert_eq!(
            word_refs(plan),
            vec![("w-1", Some("w-12")), ("w-c3", None), ("w-40", None)]
        );
        // With their sounds, in an edit of several recordings.
        assert_eq!(
            word_refs(
                "| rec-1.mic:w-3..w-9 | rec-2.mic:w-3 | rec-3.mic:w-1..rec-3.mic:w-4; see:w-8"
            ),
            vec![
                ("rec-1.mic:w-3", Some("w-9")),
                ("rec-2.mic:w-3", None),
                ("rec-3.mic:w-1", Some("rec-3.mic:w-4")),
                ("w-8", None)
            ]
        );
        assert!(word_refs("").is_empty());
        assert_eq!(word_refs("w-9"), vec![("w-9", None)]);
        // A lone id named before its range stays; the same range twice is listed once.
        assert_eq!(
            word_refs("w-3, then w-3..w-5 and w-3..w-5..x"),
            vec![("w-3", None), ("w-3", Some("w-5"))]
        );
    }

    #[test]
    fn a_range_plays_from_its_first_kept_word_to_its_last() {
        use crate::transcript::edit::tests::{mapper, transcript};
        // Words at 0-0.4 s, 1-1.4 s, 2-2.4 s, 3-3.4 s; the first 0.9 s is cut.
        let t = transcript(&[
            ("um", 0, 400),
            ("open", 1000, 1400),
            ("the", 2000, 2400),
            ("menu", 3000, 3400),
        ]);
        let m = mapper(&[(900, 10_000)]);
        assert_eq!(place(&t.words[1..=1], &m), "0:00.10");
        assert_eq!(place(&t.words[1..=3], &m), "0:00.10-0:02.50");
        assert_eq!(
            place(&t.words[0..=3], &m),
            "0:00.10-0:02.50 (3 of 4 words kept)"
        );
        assert_eq!(place(&t.words[0..=0], &m), "cut");
    }

    #[test]
    fn the_plan_is_kept_in_the_project_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()).unwrap(), None);
        save(dir.path(), "# Plan\n").unwrap();
        assert_eq!(load(dir.path()).unwrap().as_deref(), Some("# Plan\n"));
    }
}
