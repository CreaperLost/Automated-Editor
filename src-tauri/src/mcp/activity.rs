//! What a tool call is doing, in plain words (AGT-6): the Agent panel, the pill in the top bar
//! and the activity list say "Cutting silences", not `silence`.
use super::tools;
use serde_json::Value;

/// The sentence for a call of `tool` with `args`. `name_of` gives a graphic's name by its id.
/// `None` for a tool this map doesn't know.
fn sentence(tool: &str, args: &Value, name_of: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let word = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|t| !t.is_empty())
    };
    let op = word("op").unwrap_or("");
    let is = |key: &str| args.get(key).and_then(Value::as_bool) == Some(true);
    let count = |key: &str| args.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    // "the graphic Prize pool", or "a graphic" while its name isn't known.
    let graphic = || match word("graphic").and_then(name_of) {
        Some(name) => format!("the graphic {name}"),
        None => "a graphic".into(),
    };
    let at = |us: u64| {
        let s = us / 1_000_000;
        format!("{}:{:02}", s / 60, s % 60)
    };
    let said = match tool {
        "status" => "Checking where things stand",
        "project_info" => "Looking at the project",
        "scan" => "Looking for recordings",
        "open" => "Opening a project",
        "create" => "Making a project",
        "preset" => "Reading the preset",
        "settings" if args.get("set").is_some() => "Changing settings",
        "settings" => "Reading settings",
        "more" => "Looking at its other tools",
        "transcribe" => "Transcribing the speech",
        "transcript_get" => "Reading the transcript",
        "transcript_fix" => "Fixing words in the transcript",
        "timeline_get" | "timeline_view" => "Looking at the timeline",
        "storyboard" => "Looking through the video",
        "frame_render" if word("graphic").is_some() => {
            return Some(format!("Looking at {}", graphic()))
        }
        "frame_render" => match (args.get("atUs").and_then(Value::as_u64), count("moments")) {
            (Some(us), _) => return Some(format!("Rendering a frame at {}", at(us))),
            (None, n) if n > 1 => return Some(format!("Rendering {n} frames")),
            _ => "Rendering a frame",
        },
        "layout_get" => "Looking at the layout",
        "telemetry_get" => "Reading mouse and keyboard activity",
        "source_search" => "Searching what was said",
        "playhead" => "Showing you a moment",
        "propose_cuts" => "Proposing cuts",
        "propose_edit" => "Proposing an edit",
        "proposals_list" => "Checking its proposals",
        "proposal_withdraw" => "Taking back a proposal",
        "plan" if matches!(op, "write" | "edit") => "Updating the plan",
        "plan" => "Reading the plan",
        "notes" if op == "resolve" => "Closing a note",
        "notes" => "Reading your notes",
        "camera_colour" => "Measuring your camera's colours",
        "script" => "Reading the edit against your script",
        "moments" => match op {
            "find" => "Finding the big moments",
            "hype" => "Planning the hype pass",
            _ => "Reading the moments",
        },
        "joins" => match op {
            "find" | "add" => "Picking cuts for you to listen to",
            "clear" => "Clearing the joins",
            _ => "Reading what you marked on the joins",
        },
        "speed" => "Changing the speed",
        "undo" | "undo_batch" => "Undoing a change",
        "redo" => "Redoing a change",
        "checkpoint" if matches!(op, "restore") => "Going back to a checkpoint",
        "checkpoint" if matches!(op, "back") => "Going back to a version",
        "checkpoint" if matches!(op, "describe") => "Naming its version",
        "checkpoint" if matches!(op, "versions") => "Reading the versions",
        "checkpoint" => "Keeping a checkpoint",
        "mouth_noises" => "Muting mouth noises",
        "silence" => "Cutting silences",
        "fillers" => "Finding filler words",
        "fillers_review" => "Reviewing filler words",
        "layouts" => match op {
            "" | "list" => "Looking at the layouts",
            "pick" => "Picking layouts",
            _ => "Changing the layouts",
        },
        "faces" => "Finding faces",
        "zooms" => match op {
            "list" => "Looking at the zooms",
            "remove" | "dismiss" => "Removing zooms",
            "update" => "Changing zooms",
            _ => "Adding zooms",
        },
        "captions" => "Editing the captions",
        "chapters" => "Making chapters",
        "parts" => "Placing the video's parts",
        "effects" => match op {
            "list" => "Looking at the effects",
            "remove" => "Removing an effect",
            _ => "Adding effects",
        },
        "media_import" => "Importing media",
        "graphics" => "Looking at the graphics",
        "graphic_add" if is("plan") => "Planning graphics",
        "graphic_add" => match count("items") {
            0 | 1 => "Adding a graphic",
            n => return Some(format!("Adding {n} graphics")),
        },
        "graphic_set" => return Some(format!("Changing {}", graphic())),
        "graphic_write_file" => return Some(format!("Writing {}", graphic())),
        "graphic_render" if word("graphic").is_none() => "Rendering the graphics",
        "graphic_render" => return Some(format!("Rendering {}", graphic())),
        "graphic_templatize" => return Some(format!("Making a template of {}", graphic())),
        "graphic_check" => return Some(format!("Checking {}", graphic())),
        "graphics_install" => "Installing the graphics renderer",
        "library" => {
            let kind = match word("kind").unwrap_or("") {
                "style" => "styles",
                "preset" => "presets",
                "layout" => "layouts",
                "sound" => "sounds",
                "meme" => "memes",
                "music" => "music",
                "image" => "pictures",
                "photo" => "your photos",
                "character" => "characters",
                _ => "the library",
            };
            return Some(match op {
                "" | "list" | "show" | "versions" | "preview" | "look" | "check" => {
                    format!("Looking through {kind}")
                }
                "use" => format!("Adding from {kind}"),
                "draw" => "Drawing a picture".into(),
                "cues" => "Placing sounds on graphics".into(),
                "propose" | "kit" => "Making a style".into(),
                "propose_rule" | "proposeRule" => "Proposing a rule".into(),
                "remove" => format!("Removing from {kind}"),
                _ => format!("Changing {kind}"),
            });
        }
        "library_save" => return Some(format!("Saving {} to the library", graphic())),
        "library_tag" => "Tagging library graphics",
        "library_remove" => "Removing a library graphic",
        "short_from_take" => "Making a short from a take",
        "short_footage" => match op {
            "" | "list" => "Looking at a short's footage",
            _ => "Putting footage under a short",
        },
        "shorts" => match op {
            "" | "list" => "Looking at the shorts",
            _ => "Changing a short",
        },
        "clips" => match op {
            "" | "list" => "Looking at the clips",
            "find" | "lively" => "Finding clips",
            "create" => "Making clips",
            _ => "Changing a clip",
        },
        "faceless" => match op {
            "" | "status" | "list" | "made" => "Looking at the faceless video",
            "discover" | "ideas" | "demand" => "Looking for topics",
            "voice" | "acceptVoice" => "Making the voice",
            "visuals" | "shots" => "Making the visuals",
            _ => "Working on the faceless video",
        },
        "faceless_sources" => "Looking at the topic sources",
        "faceless_research" => "Researching the topic",
        "faceless_script" => match op {
            "write" => "Writing the script",
            "review" | "resolve" => "Reviewing the script",
            "check" => "Checking the script",
            _ => "Reading the script",
        },
        "check" if is("retention") => "Looking for where viewers may leave",
        "check" if args.get("fix").is_some() => "Fixing what the check found",
        "check" => "Checking the video",
        "export" => "Exporting",
        "export_status" => "Waiting for the export",
        "publish" => match op {
            "thumbnail" => "Making thumbnails",
            "upload" => "Uploading the video",
            "keywords" => "Looking up search words",
            "english" => "Translating the subtitles into English",
            "set" => "Writing the title and description",
            _ => "Looking at the video's package",
        },
        "video_research" if op == "recipe" => "Drafting a preset from researched videos",
        "video_research" if op == "refresh" => "Reading the channels' latest uploads",
        "video_research" if op == "copy" => "Laying out how to copy a video",
        "video_research" => "Studying a video",
        _ => return None,
    };
    Some(said.into())
}

/// The tool a call runs and its arguments: `more` calls are the tool behind them.
pub(super) fn behind_more<'a>(name: &'a str, args: &'a Value) -> (&'a str, &'a Value) {
    if name == "more" {
        let inner = args.get("tool").and_then(Value::as_str).map(str::trim);
        if let Some(inner) = inner.filter(|t| tools::MORE.contains(t)) {
            // Without `args` it only asks what the tool does.
            if let Some(inner_args) = args.get("args").filter(|a| a.is_object()) {
                return (inner, inner_args);
            }
        }
    }
    (name, args)
}

/// What a call is doing: its sentence, or "Using <tool>".
pub(super) fn label(name: &str, args: &Value, name_of: &dyn Fn(&str) -> Option<String>) -> String {
    let (tool, args) = behind_more(name, args);
    sentence(tool, args, name_of).unwrap_or_else(|| format!("Using {tool}"))
}

/// The graphic a call rewrites, for the preview's "Updated: <name>". Not one it removes, nor one
/// it only copies into a new version (what plays stays as it was).
pub(super) fn rewritten_graphic(name: &str, args: &Value) -> Option<String> {
    let (tool, args) = behind_more(name, args);
    let given = |key: &str| args.get(key).is_some_and(|v| !v.is_null());
    let rewrites = match tool {
        "graphic_write_file" => true,
        "graphic_set" => {
            args.get("remove").and_then(Value::as_bool) != Some(true) && !given("newVersion")
        }
        _ => false,
    };
    let graphic = args.get("graphic").and_then(Value::as_str);
    graphic.filter(|_| rewrites).map(str::to_string)
}

/// Calls that may say nothing for long while they work: rendering and exporting. The panel
/// never calls them stuck.
pub(super) fn may_be_quiet(tool: &str) -> bool {
    matches!(tool, "export" | "export_status" | "graphic_render")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_tool_has_a_sentence() {
        for tool in tools::all() {
            let said = sentence(tool.name, &json!({}), &|_| None);
            let said = said.unwrap_or_else(|| panic!("{} has no sentence", tool.name));
            assert!(!said.contains('_') && !said.ends_with('.'), "{said}");
        }
        assert_eq!(label("brand_new", &json!({}), &|_| None), "Using brand_new");
    }

    #[test]
    fn only_a_rewrite_of_what_plays_counts_as_updated() {
        let of = |tool: &str, args: Value| rewritten_graphic(tool, &args);
        let g1 = Some("g1".to_string());
        assert_eq!(of("graphic_write_file", json!({ "graphic": "g1" })), g1);
        assert_eq!(
            of("graphic_set", json!({ "graphic": "g1", "use": true })),
            g1
        );
        assert_eq!(
            of("graphic_set", json!({ "graphic": "g1", "remove": true })),
            None
        );
        assert_eq!(
            of(
                "graphic_set",
                json!({ "graphic": "g1", "newVersion": "bolder" })
            ),
            None
        );
        assert_eq!(of("graphic_render", json!({ "graphic": "g1" })), None);
    }

    #[test]
    fn a_sentence_names_the_op_the_graphic_and_the_moment() {
        let name_of = |id: &str| (id == "g1").then(|| "Prize pool".to_string());
        let say = |tool: &str, args: Value| label(tool, &args, &name_of);
        assert_eq!(say("silence", json!({})), "Cutting silences");
        assert_eq!(
            say("graphic_write_file", json!({ "graphic": "g1" })),
            "Writing the graphic Prize pool"
        );
        assert_eq!(
            say("graphic_write_file", json!({ "graphic": "gone" })),
            "Writing a graphic"
        );
        assert_eq!(
            say("frame_render", json!({ "atUs": 72_400_000 })),
            "Rendering a frame at 1:12"
        );
        assert_eq!(say("clips", json!({ "op": "find" })), "Finding clips");
        // Behind `more`, the tool it runs; without `args` it only reads about it.
        assert_eq!(
            say("more", json!({ "tool": "plan", "args": { "op": "write" } })),
            "Updating the plan"
        );
        assert_eq!(
            say("more", json!({ "tool": "plan" })),
            "Looking at its other tools"
        );
    }
}
