//! `notes`: what the user wrote at moments of the video for the agent to deal with (NOTE-1),
//! read here and closed with a line on what was done. The app's Notes panel makes them.
use super::tools::{clock, params, schema, text, with_reader, Ctx, Output, ToolDef};
use crate::notes::{NoteView, Shape};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "notes",
    description: "The user's notes for you, each at a moment of the video, some with a circle \
        or box on the frame, some said while recording (cut those words, then do what they \
        ask). `op`: `list` (the default) gives the open ones, `all` the done \
        ones too; `resolve` with `id` and `did` (one line: what you changed) closes one. Look \
        at a note's moment with `frame_render`.",
    schema: schema::<NotesArgs>,
    read_only: false,
    run: notes,
}];

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum NotesOp {
    #[default]
    List,
    Resolve,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct NotesArgs {
    /// list (default) or resolve.
    #[serde(default)]
    pub op: NotesOp,
    /// list: the done ones too.
    #[serde(default)]
    pub all: bool,
    /// resolve: the note's id.
    #[serde(default)]
    pub id: Option<String>,
    /// resolve: what you did about it, one line for the user.
    #[serde(default)]
    pub did: Option<String>,
}

fn notes(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: NotesArgs = params(args)?;
    let handle = with_reader(ctx.state, |r| Ok(r.summary.project_handle.clone()))?;
    if args.op == NotesOp::Resolve {
        let id = args.id.ok_or("Give the note's `id`")?;
        let did = args
            .did
            .ok_or("Give `did`: one line on what you did about it")?;
        let left = crate::commands::notes::project_note_close_impl(
            ctx.state,
            handle,
            id.clone(),
            true,
            Some(ctx.agent.clone()),
            Some(did),
        )?;
        ctx.host.notes_changed();
        let open = left.iter().filter(|n| n.note.closed.is_none()).count();
        return text(format!("Closed {id}. {open} open."));
    }
    let list = crate::commands::notes::project_notes_impl(ctx.state, handle)?;
    let shown: Vec<&NoteView> = list
        .iter()
        .filter(|n| args.all || n.note.closed.is_none())
        .collect();
    if shown.is_empty() {
        return text("No open notes.");
    }
    text(shown.iter().map(|n| line(n)).collect::<Vec<_>>().join("\n"))
}

/// `n2 at 1:02.50 (62500000), circle at x 40-52%, y 10-30% of the frame: text`.
fn line(view: &NoteView) -> String {
    let note = &view.note;
    let at = match view.edited_us {
        Some(us) => format!("at {} ({us})", clock(us)),
        None => "cut (its moment is no longer in the video)".into(),
    };
    let mark = note.mark.map_or(String::new(), |m| {
        let shape = match m.shape {
            Shape::Circle => "circle",
            Shape::Box => "box",
        };
        let pct = |v: f32| (v * 100.0).round();
        format!(
            ", {shape} at x {}-{}%, y {}-{}% of the frame",
            pct(m.x),
            pct(m.x + m.w),
            pct(m.y),
            pct(m.y + m.h)
        )
    });
    let said = match (&note.spoken, view.heard) {
        (None, _) => String::new(),
        (Some(_), Some((a, b))) => format!(", said aloud: cut its words {a}-{b}"),
        (Some(_), None) => ", said aloud, its words are cut".into(),
    };
    let done = note.closed.as_ref().map_or(String::new(), |c| {
        format!(" [done: {}]", c.did.as_deref().unwrap_or("by the user"))
    });
    format!(
        "{} {at}{mark}{said}: {}{done}",
        note.id,
        note.text.replace('\n', " ")
    )
}

/// The line `status` gives when notes wait for the agent.
pub(super) fn status_line(
    root: &std::path::Path,
    document: &crate::project::revision::EditDocument,
) -> Option<String> {
    match crate::notes::load(root) {
        Ok(mut list) => {
            crate::notes::add_spoken(root, document, &mut list);
            let open = crate::notes::placed(list, document)
                .iter()
                .filter(|n| n.note.closed.is_none())
                .count();
            (open > 0).then(|| {
                format!(
                    "Notes: {open} open from the user; read them first (`more` `tool: notes`) \
                     and close each once it is done."
                )
            })
        }
        Err(e) => Some(format!("The user's notes can't be read: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::notes::add_at;
    use crate::mcp::{tests_support::lesson, tools};
    use crate::notes::Mark;
    use serde_json::json;

    #[test]
    fn an_agent_reads_open_notes_and_closes_them_with_a_line() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let mut ctx = Ctx::new(&host, "claude-code", false);
        let mut run = |tool: &str, args: Value| {
            let tool = tools::find(tool).unwrap();
            tools::call(tool, &mut ctx, args).map(|out| match &out[0] {
                Output::Text(text) => text.clone(),
                _ => panic!("not text"),
            })
        };
        let notes = |args: Value| json!({ "tool": "notes", "args": args });
        assert_eq!(run("more", notes(json!({}))).unwrap(), "No open notes.");
        assert!(!run("status", json!({})).unwrap().contains("Notes:"));

        let handle = with_reader(&host.state, |r| Ok(r.summary.project_handle.clone())).unwrap();
        let add = |at: u64, text: &str, mark: Option<Mark>| {
            add_at(&host.state, &handle, at, text, mark).unwrap()
        };
        add(500_000, "Too slow", None);
        let mark = Mark {
            shape: Shape::Circle,
            x: 0.4,
            y: 0.1,
            w: 0.12,
            h: 0.2,
        };
        add(1_600_000, "Blur\nthis", Some(mark));

        assert!(run("status", json!({})).unwrap().contains("Notes: 2 open"));
        assert_eq!(
            run("more", notes(json!({}))).unwrap(),
            "n1 at 0:00.50 (500000): Too slow\n\
             n2 at 0:01.60 (1600000), circle at x 40-52%, y 10-30% of the frame: Blur this"
        );
        // Closing one needs its id and a line on what was done.
        assert!(run("more", notes(json!({ "op": "resolve", "id": "n2" }))).is_err());
        assert!(run(
            "more",
            notes(json!({ "op": "resolve", "id": "n9", "did": "x" }))
        )
        .is_err());
        assert_eq!(
            run(
                "more",
                notes(json!({ "op": "resolve", "id": "n2", "did": "Blurred the key" }))
            )
            .unwrap(),
            "Closed n2. 1 open."
        );
        let open = run("more", notes(json!({}))).unwrap();
        assert!(open.contains("n1") && !open.contains("n2"), "{open}");
        let all = run("more", notes(json!({ "all": true }))).unwrap();
        assert!(all.contains("[done: Blurred the key]"), "{all}");
        let kept = crate::commands::notes::project_notes_impl(&host.state, handle.clone()).unwrap();
        let closed = kept[1].note.closed.as_ref().unwrap();
        assert_eq!(closed.by.as_deref(), Some("claude-code"));
    }
}
