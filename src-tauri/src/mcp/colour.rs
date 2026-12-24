//! `camera_colour`: what the camera footage needs to look right, measured (GRD-1).
use super::tools::{schema, text, with_reader, Ctx, Output, ToolDef};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "camera_colour",
    description: "Measures the camera footage and answers the correction it needs (brightness, \
        contrast, white balance) as values for the style's `frame.camera.grade`. Changes \
        nothing: set them on the style, then compare a face before and after with \
        `frame_render`. Styles are shared by every project that uses them. With `clipId`: the \
        values for that clip alone, for a `setColour` edit; `matchCamera` makes a second \
        camera's clip look like the main camera.",
    schema: schema::<ColourArgs>,
    read_only: true,
    run,
}];

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ColourArgs {
    /// Measure this clip only, over the stretch it plays.
    clip_id: Option<String>,
    /// With `clipId`: match it to the main camera.
    match_camera: Option<bool>,
}

fn run(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ColourArgs = serde_json::from_value(args).map_err(|e| e.to_string())?;
    with_reader(ctx.state, |_| Ok(()))?;
    if let Some(clip) = &args.clip_id {
        use crate::commands::style::{clip_colour_impl, ColourFrom};
        let from = if args.match_camera.unwrap_or(false) {
            ColourFrom::MainCamera
        } else {
            ColourFrom::Auto
        };
        let found = clip_colour_impl(ctx.state, None, clip, from)?;
        let grade = serde_json::to_string(&found.grade).map_err(|e| e.to_string())?;
        let unsure = if found.balanced {
            ""
        } else {
            "\nToo little of the picture is grey to judge the white balance, so check it by eye."
        };
        return text(format!(
            "{{\"kind\": \"setColour\", \"clipIds\": [\"{clip}\"], \"grade\": {grade}}}{unsure}"
        ));
    }
    if args.match_camera.is_some() {
        return Err("`matchCamera` needs a `clipId`".into());
    }
    let found = crate::commands::style::camera_colour_impl(ctx.state, None)?;
    if found.is_neutral() {
        return text("The camera needs no correction.");
    }
    let mut out = format!(
        "frame.camera.grade: {{\"exposure\": {}, \"contrast\": {}, \"warmth\": {}, \"tint\": {}}}",
        found.exposure, found.contrast, found.warmth, found.tint
    );
    if !found.balanced {
        out.push_str(
            "\nToo little of the picture is grey to judge the white balance, so it is left alone.",
        );
    }
    text(out)
}
