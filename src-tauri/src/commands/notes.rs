//! The timed notes' commands (NOTE-1), shared by the app and the agent's `notes` tool. Notes
//! are no part of the edit, so nothing here makes an undo step or a new revision.
use super::{require_handle, AppState};
use crate::notes::{self, Anchor, Closed, Mark, Note, NoteView};

/// Reads the open project's notes, changes them with `change`, and saves them when it did.
/// Under the command lock, so the window and an agent never overwrite each other's.
fn with_notes(
    state: &AppState,
    project_handle: &str,
    change: impl FnOnce(
        &mut Vec<Note>,
        &crate::project::revision::EditDocument,
        &std::path::Path,
    ) -> Result<bool, String>,
) -> Result<Vec<NoteView>, String> {
    let _guard = state.command_lock.lock();
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let mut list = notes::load(reader.root())?;
    let spoken = notes::add_spoken(reader.root(), reader.document(), &mut list);
    if change(&mut list, reader.document(), reader.root())? || spoken {
        notes::save(reader.root(), &list)?;
    }
    Ok(notes::placed(list, reader.document()))
}

/// The user's script (SCR-1), "" when there is none.
pub fn project_script_impl(state: &AppState, project_handle: String) -> Result<String, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    Ok(crate::script::load(reader.root())?.unwrap_or_default())
}

pub fn project_script_save_impl(
    state: &AppState,
    project_handle: String,
    text: String,
) -> Result<(), String> {
    let _guard = state.command_lock.lock();
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    crate::script::save(reader.root(), &text)
}

fn find<'n>(list: &'n mut [Note], id: &str) -> Result<&'n mut Note, String> {
    list.iter_mut()
        .find(|n| n.id == id)
        .ok_or_else(|| format!("No note {id}"))
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// Every note of the project, with where each plays now.
pub fn project_notes_impl(
    state: &AppState,
    project_handle: String,
) -> Result<Vec<NoteView>, String> {
    with_notes(state, &project_handle, |_, _, _| Ok(false))
}

/// What plays at `edited_us`, for a note to be held to. Asked when the user starts writing, so
/// an agent's cut meanwhile doesn't move the note to another moment.
pub fn project_note_anchor_impl(
    state: &AppState,
    project_handle: String,
    edited_us: u64,
) -> Result<Anchor, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    notes::anchor(reader.document(), edited_us)
        .ok_or_else(|| "Nothing plays there to note".to_string())
}

/// Adds a note at a moment `project_note_anchor` gave.
pub fn project_note_add_impl(
    state: &AppState,
    project_handle: String,
    at: Anchor,
    text: String,
    mark: Option<Mark>,
) -> Result<Vec<NoteView>, String> {
    let text = notes::cleaned(&text)?;
    let mark = mark.map(Mark::checked).transpose()?;
    with_notes(state, &project_handle, |list, document, root| {
        if list.len() >= notes::MAX_NOTES {
            return Err(format!(
                "A project keeps {} notes at most; delete some done ones",
                notes::MAX_NOTES
            ));
        }
        document
            .asset(&at.media)
            .ok_or("That media is no longer in the project")?;
        let screen = mark.as_ref().and_then(|m| {
            let edited = document
                .asset_clock(&at.media)
                .source_to_edited_us(at.source_us)?;
            notes::on_screen(root, document, edited, m)
        });
        list.push(Note {
            id: notes::next_id(list),
            text,
            at,
            mark,
            screen,
            created_at: now(),
            spoken: None,
            closed: None,
        });
        Ok(true)
    })
}

/// Adds a note at `edited_us`, for tests.
#[cfg(test)]
pub(crate) fn add_at(
    state: &AppState,
    handle: &str,
    edited_us: u64,
    text: &str,
    mark: Option<Mark>,
) -> Result<Vec<NoteView>, String> {
    let at = project_note_anchor_impl(state, handle.into(), edited_us)?;
    project_note_add_impl(state, handle.into(), at, text.into(), mark)
}

/// Changes a note's words.
pub fn project_note_edit_impl(
    state: &AppState,
    project_handle: String,
    id: String,
    text: String,
) -> Result<Vec<NoteView>, String> {
    let text = notes::cleaned(&text)?;
    with_notes(state, &project_handle, |list, _, _| {
        find(list, &id)?.text = text;
        Ok(true)
    })
}

/// Closes a note (`by` an agent, with what it `did`; or by the user), or opens it again.
pub fn project_note_close_impl(
    state: &AppState,
    project_handle: String,
    id: String,
    done: bool,
    by: Option<String>,
    did: Option<String>,
) -> Result<Vec<NoteView>, String> {
    let did = did.map(|d| notes::cleaned(&d)).transpose()?;
    with_notes(state, &project_handle, |list, _, _| {
        find(list, &id)?.closed = done.then(|| Closed { by, did, at: now() });
        Ok(true)
    })
}

/// Deletes a note.
pub fn project_note_delete_impl(
    state: &AppState,
    project_handle: String,
    id: String,
) -> Result<Vec<NoteView>, String> {
    with_notes(state, &project_handle, |list, _, _| {
        // A spoken direction stays on file, unseen: its words would only be found again.
        match &mut find(list, &id)?.spoken {
            Some(spoken) => spoken.ignored = true,
            None => list.retain(|n| n.id != id),
        }
        Ok(true)
    })
}

#[cfg(test)]
mod tests {
    use super::super::{project_sequence_edit_impl, project_undo_impl};
    use super::*;
    use crate::notes::Shape;
    use crate::project::OpenedProject;
    use crate::sequence::edit::SequenceEdit;
    use crate::zoom::EditedRange;

    const S: u64 = 1_000_000;

    /// A 6 s recording's project.
    fn opened(dir: &std::path::Path) -> (AppState, OpenedProject) {
        let recording = crate::smoke::recording(dir);
        let (state, project, _, _) = crate::smoke::open(dir, &recording);
        (state, project)
    }

    fn cut(state: &AppState, project: &OpenedProject, from_s: u64, to_s: u64) -> OpenedProject {
        project_sequence_edit_impl(
            state,
            project.project_handle.clone(),
            project.revision,
            SequenceEdit::DeleteRange {
                ranges: vec![EditedRange {
                    start_us: from_s * S,
                    end_us: to_s * S,
                }],
                ripple: Some(true),
            },
            None,
        )
        .unwrap()
    }

    #[test]
    fn a_note_moves_with_its_words_and_says_when_they_are_cut() {
        let dir = tempfile::tempdir().unwrap();
        let (state, project) = opened(dir.path());
        let handle = project.project_handle.clone();
        let mark = Mark {
            shape: Shape::Circle,
            x: 0.5,
            y: 0.25,
            w: 0.125,
            h: 0.25,
        };
        add_at(&state, &handle, 4 * S, " Too fast ", Some(mark)).unwrap();
        // A cut before it moves it.
        let project = cut(&state, &project, 0, 1);
        let notes = project_notes_impl(&state, handle.clone()).unwrap();
        assert_eq!(notes[0].edited_us, Some(3 * S));
        assert_eq!(
            (notes[0].note.text.as_str(), notes[0].note.at.source_us),
            ("Too fast", 4 * S)
        );
        assert_eq!(notes[0].note.mark, Some(mark));
        // A moment picked before a cut stays that moment when the note is saved after it.
        let at = project_note_anchor_impl(&state, handle.clone(), 4 * S).unwrap();
        assert_eq!(at.source_us, 5 * S);
        // Its own moment cut: still listed, playing nowhere; undo brings it back.
        let project = cut(&state, &project, 2, 4);
        let notes = project_notes_impl(&state, handle.clone()).unwrap();
        assert_eq!(notes[0].edited_us, None);
        project_undo_impl(&state, handle.clone(), project.revision, None).unwrap();
        let notes = project_notes_impl(&state, handle.clone()).unwrap();
        assert_eq!(notes[0].edited_us, Some(3 * S));
        // The very end of the video is a moment too.
        let notes = add_at(&state, &handle, 600 * S, "End", None).unwrap();
        assert!(notes[1].edited_us.is_some());
    }

    /// A circle drawn while zoomed in is kept on the screen recording too, with the zoom taken
    /// out, so an agent's zoom or blur lands on what it circles.
    #[test]
    fn a_mark_made_during_a_zoom_is_kept_on_the_screen_recording() {
        let dir = tempfile::tempdir().unwrap();
        let (state, project) = opened(dir.path());
        let handle = project.project_handle.clone();
        let centre = |m: &Mark| (m.x + m.w / 2.0, m.y + m.h / 2.0);
        let mark = Mark {
            shape: Shape::Circle,
            x: 0.4375,
            y: 0.4375,
            w: 0.125,
            h: 0.125,
        };
        // No zoom: the middle of the frame is the middle of the screen as framed, which leaves
        // out the recording's bottom strip (the taskbar crop), so a little above its middle.
        let notes = add_at(&state, &handle, S, "Here", Some(mark)).unwrap();
        let plain = notes[0].note.screen.expect("over the screen");
        let (x, y) = centre(&plain);
        assert!(
            (x - 0.5).abs() < 0.01 && (0.44..0.5).contains(&y),
            "{plain:?}"
        );
        // Zoomed in 2x on the top left quarter: the frame's middle is that quarter's middle.
        super::super::project_zoom_add_impl(
            &state,
            handle.clone(),
            project.revision,
            crate::commands::ManualZoomInput {
                edited_start_us: 2 * S,
                edited_end_us: 5 * S,
                center_x: 0.25,
                center_y: 0.25,
                scale: 2.0,
            },
        )
        .unwrap();
        let notes = add_at(&state, &handle, 7 * S / 2, "Zoomed", Some(mark)).unwrap();
        let zoomed = notes[1].note.screen.expect("over the screen");
        let (x, y) = centre(&zoomed);
        assert!(
            (x - 0.25).abs() < 0.03 && (y - 0.25).abs() < 0.03,
            "{zoomed:?}"
        );
        assert!(zoomed.w < plain.w * 0.6, "{zoomed:?} vs {plain:?}");
        // The frame's mark itself is kept as drawn; a note with none has no screen mark.
        assert_eq!(notes[1].note.mark, Some(mark));
        let notes = add_at(&state, &handle, 7 * S / 2, "No mark", None).unwrap();
        assert_eq!(notes[2].note.screen, None);
    }

    #[test]
    fn notes_close_open_again_and_go() {
        let dir = tempfile::tempdir().unwrap();
        let (state, project) = opened(dir.path());
        let handle = project.project_handle;
        let add = |text: &str| add_at(&state, &handle, S, text, None);
        add("One").unwrap();
        add("Two").unwrap();
        assert!(add("  ").is_err());
        let close = |id: &str, done: bool| {
            project_note_close_impl(
                &state,
                handle.clone(),
                id.into(),
                done,
                Some("claude-code".into()),
                Some("Slowed it down".into()),
            )
        };
        let closed = close("n1", true).unwrap()[0].note.closed.clone().unwrap();
        assert_eq!(closed.did.as_deref(), Some("Slowed it down"));
        assert_eq!(close("n1", false).unwrap()[0].note.closed, None);
        assert!(close("n9", true).is_err());
        let left = project_note_delete_impl(&state, handle.clone(), "n1".into()).unwrap();
        assert_eq!(left.len(), 1);
        // A deleted note's id is not given again while a later one is there.
        assert_eq!(add("Three").unwrap()[1].note.id, "n3");
        assert!(project_notes_impl(&state, "other".into()).is_err());
        // The script is kept the same way, and only in the project it was written for.
        assert_eq!(project_script_impl(&state, handle.clone()).unwrap(), "");
        project_script_save_impl(&state, handle.clone(), "Open the page.".into()).unwrap();
        assert_eq!(
            project_script_impl(&state, handle.clone()).unwrap(),
            "Open the page."
        );
        assert!(project_script_save_impl(&state, "other".into(), "No".into()).is_err());
    }

    #[test]
    fn a_mark_stays_inside_the_frame() {
        let mark = |x: f32, w: f32| Mark {
            shape: Shape::Box,
            x,
            y: 0.2,
            w,
            h: 0.2,
        };
        let kept = mark(-0.1, 0.3).checked().unwrap();
        assert!(kept.x == 0.0 && (kept.w - 0.2).abs() < 1e-6);
        assert!(mark(1.2, 0.3).checked().is_err());
        assert!(mark(f32::NAN, 0.3).checked().is_err());
    }

    #[test]
    fn a_broken_file_is_not_wiped() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(notes::FILE), "{oops").unwrap();
        assert!(notes::load(dir.path()).is_err());
    }
}
