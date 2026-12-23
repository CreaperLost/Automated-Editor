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
        `frame_render`. Styles are shared by every project that uses them.",
    schema: schema::<ColourArgs>,
    read_only: true,
    run,
}];

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ColourArgs {}

fn run(ctx: &Ctx, _args: Value) -> Result<Vec<Output>, String> {
    with_reader(ctx.state, |_| Ok(()))?;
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
