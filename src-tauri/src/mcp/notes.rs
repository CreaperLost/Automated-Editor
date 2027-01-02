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
        ones too; `resolve` with `id` and `did` (one line: what you changed) closes one; \
        `arrow` with `id` points an `arrow` graphic at its circle or box, placed by the app \
        where that spot holds still. Look at a note's moment with `frame_render`.",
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
    Arrow,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct NotesArgs {
    /// list (default), resolve or arrow.
    #[serde(default)]
    pub op: NotesOp,
    /// list: the done ones too.
    #[serde(default)]
    pub all: bool,
    /// resolve, arrow: the note's id.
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
    if args.op == NotesOp::Arrow {
        let id = args.id.ok_or("Give the note's `id`")?;
        let view = list
            .iter()
            .find(|n| n.note.id == id)
            .ok_or_else(|| format!("No note {id}"))?;
        return arrow(ctx, view);
    }
    let shown: Vec<&NoteView> = list
        .iter()
        .filter(|n| args.all || n.note.closed.is_none())
        .collect();
    if shown.is_empty() {
        return text("No open notes.");
    }
    text(shown.iter().map(|n| line(n)).collect::<Vec<_>>().join("\n"))
}

/// The width the finished picture is read at to find where a note's spot holds still.
const ARROW_READ_W: u32 = 320;

/// Places an `arrow` graphic at `view`'s mark where that spot of the finished picture holds
/// still near the note's moment (`crate::notes::arrow`).
fn arrow(ctx: &Ctx, view: &NoteView) -> Result<Vec<Output>, String> {
    use crate::notes::arrow as a;
    let id = &view.note.id;
    let mark = view
        .note
        .mark
        .ok_or_else(|| format!("{id} has no circle or box to point at"))?;
    let at = view
        .edited_us
        .ok_or_else(|| format!("{id}'s moment is cut from the video"))?;
    let end = with_reader(ctx.state, |r| Ok(r.document().sequence.duration_us()))?;
    let from = at.saturating_sub(a::LOOK_BEFORE_US);
    let to = (at + a::LOOK_AFTER_US).min(end.saturating_sub(1));
    let times: Vec<u64> = (from..=to.max(from)).step_by(a::STEP_US as usize).collect();
    let (frames, canvas) = super::frames::footage_at(ctx.state, ARROW_READ_W, &times)?;
    let mut changes = Vec::with_capacity(frames.len());
    let mut last: Option<Vec<u8>> = None;
    for frame in &frames {
        let (w, h) = (frame.width as usize, frame.height as usize);
        let grey = grey(frame)?;
        if let Some(before) = &last {
            changes.push(a::change(before, &grey, w, h, &mark));
        }
        last = Some(grey);
    }
    let stretches = a::still_stretches(&times, &changes);
    let Some((start, length)) = a::when(&stretches, at) else {
        return Err(format!(
            "The spot {id} marks keeps moving from {} to {}: no {} s still to point at. Leave \
             the arrow out, or ask the user.",
            clock(times.first().copied().unwrap_or(at)),
            clock(times.last().copied().unwrap_or(at)),
            a::STILL_US as f64 / 1e6
        ));
    };
    let aim = a::aim(&mark, canvas);
    let placed = super::actions::graphic_add(
        ctx,
        serde_json::json!({ "items": [{
            "template": "arrow",
            "atUs": start,
            "lengthUs": length,
            "name": format!("Arrow for {id}"),
            "variables": { "x": aim.x, "y": aim.y, "angle": aim.angle, "size": aim.size },
        }] }),
    )?;
    let mut out = vec![Output::Text(format!(
        "Arrow for {id} at {} for {:.1} s, from {}, where the spot holds still. Close {id} once \
         it is what they asked.",
        clock(start),
        length as f64 / 1e6,
        aim.from
    ))];
    out.extend(placed);
    Ok(out)
}

/// A BGRA frame in grey, row after row with no padding.
fn grey(frame: &crate::media::VideoFrame) -> Result<Vec<u8>, String> {
    if frame.format != crate::media::PixelFormat::Bgra8888 {
        return Err("Only BGRA frames can be read".into());
    }
    let (w, h, stride) = (
        frame.width as usize,
        frame.height as usize,
        frame.stride as usize,
    );
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        let row = frame
            .data
            .get(y * stride..y * stride + w * 4)
            .ok_or("The frame buffer is truncated")?;
        out.extend(
            row.chunks_exact(4)
                .map(|p| ((p[2] as u32 * 77 + p[1] as u32 * 150 + p[0] as u32 * 29) >> 8) as u8),
        );
    }
    Ok(out)
}

/// `n2 at 1:02.50 (62500000), circle at x 40-52%, y 10-30% of the frame: text`.
fn line(view: &NoteView) -> String {
    let note = &view.note;
    let at = match view.edited_us {
        Some(us) => format!("at {} ({us})", clock(us)),
        None => "cut (its moment is no longer in the video)".into(),
    };
    let pct = |v: f32| (v * 100.0).round();
    let span = |m: &crate::notes::Mark| {
        format!(
            "x {}-{}%, y {}-{}%",
            pct(m.x),
            pct(m.x + m.w),
            pct(m.y),
            pct(m.y + m.h)
        )
    };
    let mark = note.mark.map_or(String::new(), |m| {
        let shape = match m.shape {
            Shape::Circle => "circle",
            Shape::Box => "box",
        };
        let screen = note.screen.map_or(String::new(), |s| {
            format!(
                " = {} of the screen recording (for zooms and effects)",
                span(&s)
            )
        });
        format!(", {shape} at {} of the frame{screen}", span(&m))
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

    #[test]
    fn a_line_gives_the_mark_on_the_screen_recording_for_zooms_and_effects() {
        let mark = |x: f32, y: f32, side: f32| Mark {
            shape: Shape::Box,
            x,
            y,
            w: side,
            h: side,
        };
        let view = NoteView {
            note: crate::notes::Note {
                id: "n1".into(),
                text: "Zoom here".into(),
                at: crate::notes::Anchor {
                    media: "m".into(),
                    source_us: 0,
                },
                mark: Some(mark(0.4, 0.4, 0.2)),
                screen: Some(mark(0.2, 0.2, 0.1)),
                created_at: String::new(),
                spoken: None,
                closed: None,
            },
            edited_us: Some(2_000_000),
            heard: None,
        };
        assert_eq!(
            line(&view),
            "n1 at 0:02.00 (2000000), box at x 40-60%, y 40-60% of the frame = x 20-30%, \
             y 20-30% of the screen recording (for zooms and effects): Zoom here"
        );
    }

    #[test]
    fn an_arrow_goes_where_the_noted_spot_holds_still() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        // A white square slides right for 3 s, then stays; a dark one never moves.
        let screen = dir.path().join("moving.mp4");
        let made = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg("color=c=0x808080:s=320x180:d=6:r=30,drawbox=x=240:y=100:w=40:h=40:color=black:t=fill")
            .args(["-f", "lavfi", "-i", "color=c=white:s=40x40:d=6:r=30", "-filter_complex"])
            .arg("[0][1]overlay=x='if(lt(t,3),20+t*30,110)':y=40,format=yuv420p")
            .args(["-c:v", "libx264", "-crf", "18"])
            .arg(&screen)
            .status()
            .unwrap();
        assert!(made.success());
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/fixtures");
        let voice = std::fs::read(fixtures.join("voice.wav")).unwrap();
        let recording = crate::smoke::recording_with(dir.path(), &screen, &voice, false);
        let folder =
            crate::project::folder::create_project_folder(dir.path(), "Arrow", Some(&recording))
                .unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let opened =
            crate::commands::open_project_impl(&host.state, folder.to_string_lossy().into())
                .unwrap();
        let handle = opened.project_handle.clone();
        let mut ctx = Ctx::new(&host, "claude-code", true);
        // The footage's format, as an agent confirms it before the first graphic.
        let settings = tools::find("settings").unwrap();
        tools::call(
            settings,
            &mut ctx,
            json!({ "area": "export", "set": { "resolution": "720p", "fps": 30 } }),
        )
        .unwrap();
        let mut run = |args: Value| {
            let tool = tools::find("more").unwrap();
            tools::call(tool, &mut ctx, json!({ "tool": "notes", "args": args })).map(|out| {
                match &out[0] {
                    Output::Text(text) => text.clone(),
                    _ => panic!("not text"),
                }
            })
        };
        let moving = Mark {
            shape: Shape::Circle,
            x: 0.05,
            y: 0.2,
            w: 0.45,
            h: 0.3,
        };
        let still = Mark {
            shape: Shape::Box,
            x: 0.74,
            y: 0.54,
            w: 0.14,
            h: 0.25,
        };
        add_at(
            &host.state,
            &handle,
            1_000_000,
            "Point at this",
            Some(moving),
        )
        .unwrap();
        add_at(&host.state, &handle, 1_000_000, "And this", Some(still)).unwrap();
        add_at(&host.state, &handle, 2_000_000, "No mark", None).unwrap();

        // The sliding square is still only from 3 s: the arrow waits for it.
        let first = run(json!({ "op": "arrow", "id": "n1" })).unwrap();
        assert!(first.starts_with("Arrow for n1 at 0:03"), "{first}");
        // The dark one is still all along: in a little before the note.
        let second = run(json!({ "op": "arrow", "id": "n2" })).unwrap();
        assert!(
            second.starts_with("Arrow for n2 at 0:00.50 for 2.5 s, from the top left"),
            "{second}"
        );
        assert!(run(json!({ "op": "arrow", "id": "n3" }))
            .unwrap_err()
            .contains("no circle"));

        let listed =
            crate::commands::graphics::project_graphics_list_impl(&host.state, handle).unwrap();
        let mut arrows: Vec<(u64, u64)> = listed
            .iter()
            .flat_map(|g| g.clips.iter().map(|c| (c.1, c.2)))
            .collect();
        arrows.sort_unstable();
        assert_eq!(arrows.len(), 2, "{arrows:?}");
        assert_eq!(arrows[0], (500_000, 2_500_000));
        assert!((2_900_000..=3_300_000).contains(&arrows[1].0), "{arrows:?}");
        assert!(arrows[1].1 >= crate::notes::arrow::STILL_US, "{arrows:?}");
    }
}
