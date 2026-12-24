//! The agent's tools in plain-word groups, for the Presets page of Settings (UI-15): what an
//! agent can do in the app, without reading tool names.

use serde::Serialize;

/// The groups, in the order the page shows them, and the tools in each. A tool missing here
/// still shows, under [`OTHER`].
const GROUPS: &[(&str, &[&str])] = &[
    (
        "Open and look around",
        &[
            "status",
            "project_info",
            "scan",
            "open",
            "create",
            "preset",
            "settings",
            "more",
        ],
    ),
    (
        "Read the video",
        &[
            "transcript_get",
            "timeline_get",
            "timeline_view",
            "storyboard",
            "frame_render",
            "layout_get",
            "telemetry_get",
            "source_search",
            "playhead",
        ],
    ),
    (
        "Editing",
        &[
            "propose_cuts",
            "propose_edit",
            "proposals_list",
            "proposal_withdraw",
            "plan",
            "notes",
            "script",
            "camera_colour",
            "moments",
            "parts",
            "joins",
            "speed",
            "undo",
            "undo_batch",
            "redo",
            "checkpoint",
        ],
    ),
    (
        "Speech and sound",
        &[
            "transcribe",
            "transcript_fix",
            "mouth_noises",
            "silence",
            "fillers",
            "fillers_review",
        ],
    ),
    (
        "Look and layout",
        &[
            "layouts",
            "faces",
            "zooms",
            "captions",
            "chapters",
            "effects",
            "media_import",
        ],
    ),
    (
        "Graphics",
        &[
            "graphics",
            "graphic_add",
            "graphic_set",
            "graphic_write_file",
            "graphic_render",
            "graphic_templatize",
            "graphic_check",
            "graphics_install",
            "library",
            "library_save",
            "library_tag",
            "library_remove",
        ],
    ),
    (
        "Shorts and clips",
        &["short_from_take", "short_footage", "shorts", "clips"],
    ),
    (
        "Faceless videos",
        &[
            "faceless",
            "faceless_sources",
            "faceless_research",
            "faceless_script",
        ],
    ),
    (
        "Review and export",
        &["check", "export", "export_status", "publish"],
    ),
    ("Research", &["video_research"]),
];

/// Where a tool no group names goes.
const OTHER: &str = "Other";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolGroup {
    pub group: String,
    pub tools: Vec<ToolLine>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolLine {
    pub name: String,
    /// The first sentence of its description.
    pub summary: String,
    /// Goes online (transcription, the review, downloads).
    pub online: bool,
}

/// Every tool, grouped: each once, in [`GROUPS`]' order, the ones it misses last.
pub fn tool_groups() -> Vec<ToolGroup> {
    let all = super::tools::all();
    let line = |tool: &super::tools::ToolDef| ToolLine {
        name: tool.name.into(),
        summary: first_sentence(tool.description),
        online: super::tools::online(tool.name),
    };
    let mut groups: Vec<ToolGroup> = GROUPS
        .iter()
        .map(|(group, names)| ToolGroup {
            group: (*group).into(),
            tools: names
                .iter()
                .filter_map(|name| all.iter().find(|t| t.name == *name))
                .map(line)
                .collect(),
        })
        .filter(|g| !g.tools.is_empty())
        .collect();
    let other: Vec<ToolLine> = all
        .iter()
        .filter(|t| !GROUPS.iter().any(|(_, names)| names.contains(&t.name)))
        .map(line)
        .collect();
    if !other.is_empty() {
        groups.push(ToolGroup {
            group: OTHER.into(),
            tools: other,
        });
    }
    groups
}

/// Up to the first full stop that ends a sentence (not one inside `a.b` or a parenthesis),
/// with the description's line wrapping undone.
fn first_sentence(description: &str) -> String {
    let text = description.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut depth = 0i32;
    let mut code = false;
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            '`' => code = !code,
            '.' | '?' | '!'
                if depth <= 0 && !code && chars.get(i + 1).is_none_or(|n| *n == ' ') =>
            {
                let sentence: String = chars[..=i].iter().collect();
                if !sentence.ends_with("e.g.") && !sentence.ends_with("i.e.") {
                    return sentence;
                }
            }
            _ => {}
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_shows_once_and_every_group_name_is_a_tool() {
        let groups = tool_groups();
        let shown: Vec<&str> = groups
            .iter()
            .flat_map(|g| g.tools.iter().map(|t| t.name.as_str()))
            .collect();
        let all = crate::mcp::tools::all();
        assert_eq!(shown.len(), all.len(), "a tool shows twice or not at all");
        for tool in all {
            assert!(shown.contains(&tool.name), "{} not shown", tool.name);
        }
        for (group, names) in GROUPS {
            for name in *names {
                assert!(
                    crate::mcp::tools::find(name).is_some(),
                    "{group} names {name}, which is no tool"
                );
            }
        }
        assert!(groups
            .iter()
            .all(|g| g.tools.iter().all(|t| !t.summary.is_empty())));
    }

    #[test]
    fn a_summary_is_the_first_sentence() {
        assert_eq!(
            first_sentence("Reads the plan (`plan.md`, kept\n   here). Then more."),
            "Reads the plan (`plan.md`, kept here)."
        );
        assert_eq!(first_sentence("No stop at all"), "No stop at all");
        assert_eq!(first_sentence("Use e.g. this. Next."), "Use e.g. this.");
    }
}
