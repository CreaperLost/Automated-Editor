//! `video_research` `op: handEdit` (RES-9): an edit made by hand, read from its timeline file,
//! measured, compared with the open project's cut and drafted into a preset.
use super::tools::Ctx;
use crate::hand_edit::{self, Edit};
use std::path::Path;

pub(super) fn hand_edit(ctx: &Ctx, path: &str) -> Result<String, String> {
    let path = Path::new(path.trim().trim_matches('"'));
    let edit = hand_edit::read(path)?;
    if edit.pieces.is_empty() {
        return Err(format!("{} has no clips on its tracks.", path.display()));
    }
    let mut m = hand_edit::measure(&edit);
    // Its files may sit beside it (a folder copied from another computer).
    let beside = path.parent();
    hand_edit::measure_loudness(
        &mut m,
        beside,
        &|share, what| ctx.progress(share * 0.8, what),
        &|| ctx.stopped(),
    );
    let (mut said, preset) = hand_edit::draft(&m);
    if m.sound
        .iter()
        .any(|t| t.role.is_some() && t.loudness.is_none())
    {
        said.push(
            "  Loudness not measured where a file is not on this computer (as written, or \
             beside the timeline file)."
                .into(),
        );
    }
    match super::frames::document(ctx.state, None) {
        Ok((document, root, _)) => {
            ctx.progress(0.9, "Comparing with this project's cut");
            let canvas = document.layout.preview_dimensions().unwrap_or((1920, 1080));
            let ours = crate::export::handoff::build(&root, &document, "project", canvas, 30, &[])?;
            let lines = hand_edit::against(&edit, &Edit::from_handoff(&ours));
            if lines.is_empty() {
                said.push(
                    "\nThe open project uses none of its files, so the cuts are not compared."
                        .into(),
                );
            } else {
                said.push(String::new());
                said.extend(lines);
                said.push(
                    "See a stretch with `frame_render` at its project time, or play it to the \
                     user; what the hand edit keeps or cuts that the app doesn't is what to \
                     change: the gap strength, a kept pause, a retake."
                        .into(),
                );
            }
        }
        Err(_) => said.push(
            "\nNo project is open: open the one cut from the same recording to compare cut by cut."
                .into(),
        ),
    }
    said.push(format!(
        "\nDraft preset, for `library` `kind: preset` `op: set` `set` (name: the preset to start \
         from; `saveAs`: a new name):\n{}",
        serde_json::to_string_pretty(&preset).unwrap_or_default()
    ));
    said.push(
        "\nShow the user these numbers and the draft, and change what they say. Save nothing \
         before their yes."
            .into(),
    );
    Ok(said.join("\n"))
}
