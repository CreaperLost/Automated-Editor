//! Styles: how a video looks. One style joins three parts ([`parts`]: colours, type and
//! surface, motion) and the graphics it prefers for each kind, with a logo, a tuning of the
//! parts (`graphics::look`), how captions look, how the frame is dressed (background, screen
//! corners and shadow, camera border), what changes on a 9:16 canvas and its `design.md`.
//!
//! Styles are kept by the app, not a project: the built-in ones in code ([`builtin`]) and the
//! user's in `<config>/AeroEdits/styles/<name>/style.json` with their font and logo files beside
//! it ([`store`]). A project names one style; a graphic may name another. Nothing of a style is
//! stored in a project: [`dress`] puts the style's frame and caption look onto a document as it
//! is drawn, and graphics take theirs as they render (`graphics::render`).
pub mod brand;
pub mod intake;
pub mod measure;
pub mod parts;
pub mod request;
pub mod store;
pub mod transfer;

use crate::captions::CaptionStyle;
use crate::graphics::look::{Look, ShortsLook};
use crate::project::layout::{BACKGROUND_PRESETS, MAX_BORDER_WIDTH};
use crate::project::revision::EditDocument;
use serde::{Deserialize, Serialize};

/// The style a new project uses, and the one a missing style falls back to.
pub const DEFAULT: &str = "App";
/// The file in a style's folder that says how it looks and why, in words.
pub const DESIGN_FILE: &str = "design.md";

/// What `style.json` holds. Every part may be left out and takes the Light style's.
/// The most a screen may be tilted in 3D, degrees (FX-6).
pub const MAX_TILT_DEG: f32 = 25.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Style {
    /// Its folder's name (or the built-in's).
    #[serde(skip)]
    pub name: String,
    /// The parts it joins: one palette, one type and surface, one motion pack.
    pub parts: parts::PartNames,
    /// A logo file in the style's folder.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// How its graphics take the parts: sizes, corners, speed, energy and spacing as multiples,
    /// and tokens set by hand.
    pub graphics: Look,
    pub captions: CaptionsLook,
    pub frame: Frame,
    /// What changes on a 9:16 canvas (a short).
    pub portrait: Portrait,
    /// How its graphics move, in a few rules: how things enter and leave, what moves and what
    /// holds, how one graphic hands over to the next, its signature move. The look's motion
    /// tokens (`ease`, `duration`...) are the numbers; these are the words.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub motion: Vec<String>,
    /// Its scene types (KIT-13): each graphic's job and what in the words calls for it, then its
    /// look, with examples from the reference and its saved graphics.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<GraphicKind>,
    /// How the reference uses its scene types over a whole video (KIT-13).
    #[serde(skip_serializing_if = "Playbook::is_empty")]
    pub playbook: Playbook,
    /// Rules about the look ("never an opaque card over the face"). Workflow rules are the
    /// preset's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    /// The images and clips it was made from, files in its folder.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<Reference>,
    /// Its design in words (`design.md` in its folder): what it takes from its references,
    /// what it leaves out and why, how its kinds look and move.
    #[serde(skip)]
    pub design: String,
    /// What its graphics sound like.
    #[serde(skip_serializing_if = "StyleSound::is_empty")]
    pub sound: StyleSound,
    /// How a generated thumbnail looks, in a few rules ("paper ground, one red word, at most
    /// four words"). Its examples are the references marked `thumbnail` (PUB-1).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub thumbnail: Vec<String>,
}

impl StyleSound {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The least time between two sound hits.
    pub fn gap_us(&self) -> u64 {
        (self.gap_s.max(0.0) as f64 * 1e6).round() as u64
    }
}

impl Default for StyleSound {
    fn default() -> Self {
        Self {
            policy: String::new(),
            cues: Vec::new(),
            per_minute: DEFAULT_PER_MINUTE,
            gap_s: DEFAULT_GAP_S,
        }
    }
}

/// Sound hits (graphic cues, the hype pass) in any minute, at most, unless the style says.
pub const DEFAULT_PER_MINUTE: u32 = 6;
/// Seconds between two sound hits, at least, unless the style says.
pub const DEFAULT_GAP_S: f32 = 1.5;

fn is_default_per_minute(n: &u32) -> bool {
    *n == DEFAULT_PER_MINUTE
}

fn is_default_gap(s: &f32) -> bool {
    *s == DEFAULT_GAP_S
}

/// A scene type of a style (KIT-13): the reason a graphic is there first, then how it looks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct GraphicKind {
    /// Like "app mock-up", "quote card", "count-up".
    pub name: String,
    /// Its job for the viewer ("pin a number", "show the thing named", "signpost a part").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub job: String,
    /// What in the words calls for it ("a number the speaker gives", "a list starting").
    pub trigger: String,
    /// When it comes against the speech and for how long ("on the number, 3 s").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub timing: String,
    /// Its look and motion in a line.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub look: String,
    /// 2 or 3 moments of the reference: "4:12 \"three ways\": three cards count in".
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<String>,
    /// Where it shows in a short.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shorts: Option<crate::shorts::GraphicSlot>,
    /// Its graphics: library items (id or name) or bundled templates, the first the usual.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub graphics: Vec<String>,
}

/// How a reference uses its scene types over the whole video (KIT-13): its graphics timeline
/// (which gives the rhythm), its running devices and what it never does.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Playbook {
    /// The researched video it was read from (a `video_research` id): its shot types and shot
    /// length join the rhythm.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// The reference's running time, seconds.
    #[serde(skip_serializing_if = "is_zero")]
    pub length_s: f64,
    /// Every graphic stretch of the reference, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub timeline: Vec<Stretch>,
    /// Where graphics cluster, in a line ("dense in the first minute, none in stories").
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rhythm: String,
    /// Running devices: a diagram that grows, a recurring character, a colour that always
    /// means one thing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<String>,
    /// What the video never does.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub never: Vec<String>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// One graphic of the reference: when, its scene type, and whether it filled the frame.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Stretch {
    pub start_s: f64,
    pub end_s: f64,
    /// A scene type's `name`.
    pub kind: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub full: bool,
}

impl Playbook {
    pub fn is_empty(&self) -> bool {
        self == &Playbook::default()
    }

    /// Its timeline as [`rhythm`] reads it.
    pub fn spans(&self) -> Vec<(f64, f64, String, bool)> {
        self.timeline
            .iter()
            .map(|s| (s.start_s, s.end_s, s.kind.clone(), s.full))
            .collect()
    }
}

/// A graphics timeline's rhythm: graphics a minute, the share of the time a graphic fills the
/// frame, and the longest stretch with none.
#[derive(Clone, Debug, PartialEq)]
pub struct Rhythm {
    pub per_minute: f64,
    pub full_share: f64,
    pub longest_gap_s: f64,
    /// Per scene type: its name and graphics a minute, most used first.
    pub by_kind: Vec<(String, f64)>,
}

/// The rhythm of graphics at `spans` (start, end, kind, full) over `length_s` seconds.
pub fn rhythm(spans: &[(f64, f64, String, bool)], length_s: f64) -> Rhythm {
    let minutes = (length_s / 60.0).max(1.0 / 60.0);
    let mut by_kind: Vec<(String, f64)> = Vec::new();
    for (_, _, kind, _) in spans {
        match by_kind
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(kind))
        {
            Some((_, n)) => *n += 1.0,
            None => by_kind.push((kind.clone(), 1.0)),
        }
    }
    for (_, n) in &mut by_kind {
        *n /= minutes;
    }
    by_kind.sort_by(|a, b| b.1.total_cmp(&a.1));
    let full: f64 = spans
        .iter()
        .filter(|s| s.3)
        .map(|s| (s.1.min(length_s) - s.0).max(0.0))
        .sum();
    let mut sorted: Vec<(f64, f64)> = spans.iter().map(|s| (s.0, s.1)).collect();
    sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut longest, mut covered) = (0f64, 0f64);
    for (start, end) in sorted {
        longest = longest.max(start - covered);
        covered = covered.max(end);
    }
    longest = longest.max(length_s - covered);
    Rhythm {
        per_minute: spans.len() as f64 / minutes,
        full_share: if length_s > 0.0 { full / length_s } else { 0.0 },
        longest_gap_s: longest.max(0.0),
        by_kind,
    }
}

/// An image or clip the style was made from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Reference {
    /// A file in the style's folder (a full path is copied in as it is saved).
    pub file: String,
    /// What it is and what the style takes from it.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// A thumbnail in this style: shown to the image model when one is generated.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub thumbnail: bool,
}

/// The sounds a style's graphics make.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct StyleSound {
    /// In words: "minimal and subtle, no heavy risers".
    #[serde(skip_serializing_if = "String::is_empty")]
    pub policy: String,
    /// The sound for each graphic moment.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cues: Vec<Cue>,
    /// Sound hits a minute at most (1-30, default 6).
    #[serde(skip_serializing_if = "is_default_per_minute")]
    pub per_minute: u32,
    /// Least seconds between hits (0.5-10, default 1.5).
    #[serde(skip_serializing_if = "is_default_gap")]
    pub gap_s: f32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Cue {
    /// The moment it is for: whoosh, click, pop, hit...
    pub role: String,
    /// A sound of the sound library, by id.
    pub sound: String,
}

const MAX_ITEMS: usize = 12;
const MAX_KINDS: usize = 24;
const MAX_KIND_GRAPHICS: usize = 8;
const MAX_EXAMPLES: usize = 3;
/// The most graphics a playbook's timeline holds (a long reference, every graphic).
const MAX_STRETCHES: usize = 400;
const MAX_LINE_CHARS: usize = 240;
const MAX_NAME_CHARS: usize = 40;
pub const MAX_DESIGN_CHARS: usize = 12_000;

/// `lines` (the style's `what`) within the limits.
fn lines(what: &str, lines: &[String]) -> Result<(), String> {
    if lines.len() > MAX_ITEMS {
        return Err(format!("Keep at most {MAX_ITEMS} {what}"));
    }
    match lines
        .iter()
        .find(|l| l.trim().is_empty() || l.chars().count() > MAX_LINE_CHARS)
    {
        Some(_) => Err(format!(
            "Each of the style's {what} is one line of 1 to {MAX_LINE_CHARS} characters"
        )),
        None => Ok(()),
    }
}

fn short_text(what: &str, value: &str, max: usize) -> Result<(), String> {
    if value.chars().count() > max {
        Err(format!(
            "The style's {what} must be at most {max} characters"
        ))
    } else {
        Ok(())
    }
}

fn kinds(which: &str, kinds: &[GraphicKind]) -> Result<(), String> {
    if kinds.len() > MAX_KINDS {
        return Err(format!("Keep at most {MAX_KINDS} {which}kinds"));
    }
    for kind in kinds {
        if kind.name.trim().is_empty() || kind.name.chars().count() > MAX_NAME_CHARS {
            return Err(format!(
                "Name each {which}kind of graphic in 1 to {MAX_NAME_CHARS} characters"
            ));
        }
        for (what, text) in [
            ("job", &kind.job),
            ("trigger", &kind.trigger),
            ("timing", &kind.timing),
            ("look", &kind.look),
        ] {
            short_text(&format!("kind's `{what}`"), text, MAX_LINE_CHARS)?;
        }
        if kind.examples.len() > MAX_EXAMPLES {
            return Err(format!(
                "Keep at most {MAX_EXAMPLES} examples for the kind {}",
                kind.name
            ));
        }
        lines(&format!("kind {}'s examples", kind.name), &kind.examples)?;
        if kind.graphics.len() > MAX_KIND_GRAPHICS {
            return Err(format!(
                "Keep at most {MAX_KIND_GRAPHICS} graphics for the kind {}",
                kind.name
            ));
        }
        if kind
            .graphics
            .iter()
            .any(|g| g.trim().is_empty() || g.chars().count() > 80)
        {
            return Err(format!(
                "Each of the kind {}'s graphics is a library item's id or name, or a template",
                kind.name
            ));
        }
    }
    Ok(())
}

fn playbook(p: &Playbook, kinds: &[GraphicKind]) -> Result<(), String> {
    lines("running devices", &p.devices)?;
    lines("things it never does", &p.never)?;
    short_text("playbook's rhythm", &p.rhythm, MAX_LINE_CHARS)?;
    if p.timeline.len() > MAX_STRETCHES {
        return Err(format!(
            "Keep at most {MAX_STRETCHES} graphics in the playbook's timeline"
        ));
    }
    if !(p.timeline.is_empty() || p.length_s.is_finite() && p.length_s > 0.0) {
        return Err("Give the playbook's `lengthS`, the reference's running time".into());
    }
    for (n, s) in p.timeline.iter().enumerate() {
        let at = |e: &str| format!("The playbook's graphic {}: {e}", n + 1);
        if !(s.start_s.is_finite() && s.end_s.is_finite() && 0.0 <= s.start_s)
            || s.end_s <= s.start_s
            || s.start_s >= p.length_s
        {
            return Err(at("give `startS` before `endS`, inside `lengthS`"));
        }
        if !kinds
            .iter()
            .any(|k| k.name.eq_ignore_ascii_case(s.kind.trim()))
        {
            return Err(at(&format!(
                "\"{}\" is not one of the style's kinds",
                s.kind
            )));
        }
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Fonts {
    /// Titles and captions.
    pub title: Font,
    /// Everything else; an empty family takes the title's.
    pub body: Font,
    /// Labels, numbers and attribution (a monospace, say); an empty family takes the body's.
    #[serde(skip_serializing_if = "Font::is_empty")]
    pub data: Font,
}

impl Font {
    pub fn is_empty(&self) -> bool {
        self.family.is_empty() && self.file.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Font {
    /// A font family, like Inter; empty is the system's.
    pub family: String,
    /// A font file in the style's folder for `family`, when it is not installed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// How captions look. Where they sit and how many words they hold is the project's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptionsLook {
    /// How the words come on screen.
    pub style: CaptionStyle,
    /// The font weight (100 to 900); 0 takes the graphics' title weight.
    pub weight: u16,
    /// Draw each caption's emphasis word in the emphasis colour.
    pub emphasis: bool,
    /// The emphasis colour; empty takes the brand's accent.
    pub emphasis_color: String,
    /// The emphasis word's size, a multiple of the caption's: 1 to 1.6.
    pub emphasis_size: f32,
    /// A pill in the emphasis colour behind the emphasis word.
    pub emphasis_pill: bool,
    /// Stacked lines of different sizes: above 1, the emphasis words get a line of their own
    /// at this multiple of the caption's size (1 to 2.2); 1 is off.
    pub stack_size: f32,
    pub text_color: String,
    /// A dark outline around the letters.
    pub outline: bool,
    /// The outline's width, a multiple of the usual: 0.5 to 3 (3 is a thick sticker edge).
    pub outline_width: f32,
    /// The colour of the word being said in a `highlight` caption.
    pub active_color: String,
    /// A box behind the text.
    #[serde(rename = "box")]
    pub boxed: CaptionBox,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct CaptionBox {
    pub on: bool,
    pub color: String,
    /// 0 to 1.
    pub opacity: f32,
}

/// How the frame is dressed: what is behind the screen and camera, and their edges.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Frame {
    pub background: Background,
    pub screen: ScreenLook,
    pub camera: CameraLook,
}

/// A background: `solid` (colorStart), `gradient` (colorStart to colorEnd), `preset` (one
/// of the app's) or `blur` (the screen itself, blurred and darkened, filling what it leaves).
/// A project's wallpaper image, when it has one, is shown instead.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Background {
    #[serde(rename = "type")]
    pub kind: String,
    /// aurora, sunset, ocean, forest, candy or graphite.
    pub preset: String,
    pub color_start: String,
    pub color_end: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct ScreenLook {
    /// At a 1080 px short side; 0 to 32.
    pub corner_radius_px: u32,
    /// 0 (no shadow) to 40.
    pub shadow_blur_px: u32,
    pub shadow_opacity: f32,
    /// A 3D tilt of a fitted screen, in degrees (FX-6), -25 to 25: `turn` about the
    /// vertical axis (positive takes the right edge away), `lean` about the horizontal one
    /// (positive takes the top edge away). The screen flattens as a zoom comes in.
    pub turn_deg: f32,
    pub lean_deg: f32,
    /// The screen picture's colour (FX-5): `exposure` brightens dark footage.
    pub grade: Grade,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct CameraLook {
    pub border_color: String,
    /// 0 (none) to 8.
    pub border_width: u32,
    /// The border's outer edge: `straight`, or `torn` (a sheet of paper torn round the
    /// camera, wider than the border width says).
    pub border_edge: BorderEdge,
    /// How fast torn paper moves: 0 (still) to 4 times its usual speed (1).
    pub border_speed: f32,
    pub shadow: bool,
    /// Behind the person in the camera (FX-1): `none`, `blur`, `remove` (what is behind the
    /// camera shows through) or `color` (`backgroundColor`).
    pub background: CameraBackdrop,
    pub background_color: String,
    /// The camera picture's colour (FX-5).
    pub grade: Grade,
}

/// The outer edge of the camera's border.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum BorderEdge {
    #[default]
    Straight,
    Torn,
}

/// A colour grade (FX-5): every control at 0 and no `lut` leaves the picture as filmed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Grade {
    /// Brighter or darker, in stops: -2 to 2.
    pub exposure: f32,
    /// -1 (flat grey) to 1.
    pub contrast: f32,
    /// -1 (black and white) to 1.
    pub saturation: f32,
    /// -1 (cooler, bluer) to 1 (warmer, more orange).
    pub warmth: f32,
    /// -1 (greener) to 1 (more magenta).
    pub tint: f32,
    /// A 3D `.cube` LUT imported into the project (`media_import`), by file name; empty for
    /// none. Applied after the controls above.
    pub lut: String,
    /// How much of the LUT: 0 to 1.
    pub lut_amount: f32,
}

impl Default for Grade {
    fn default() -> Self {
        Self {
            exposure: 0.0,
            contrast: 0.0,
            saturation: 0.0,
            warmth: 0.0,
            tint: 0.0,
            lut: String::new(),
            lut_amount: 1.0,
        }
    }
}

/// What is drawn behind the person in the camera, from their matte.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum CameraBackdrop {
    #[default]
    None,
    Blur,
    Remove,
    Color,
}

/// What a 9:16 canvas changes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Portrait {
    /// Multiples of the graphics look's size, energy and speed (bigger type reads on a phone).
    pub graphics: ShortsLook,
    /// Another caption style; absent keeps the captions' own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption_style: Option<CaptionStyle>,
    /// Another background; absent keeps the frame's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub background: Option<Background>,
    /// Motion rules a short adds to the style's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub motion: Vec<String>,
    /// Kinds of graphics only shorts use.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<GraphicKind>,
}

impl Default for Portrait {
    fn default() -> Self {
        Self {
            graphics: ShortsLook::default(),
            // Words popping in as they are said suit a phone.
            caption_style: Some(CaptionStyle::Pop),
            background: None,
            motion: Vec::new(),
            kinds: Vec::new(),
        }
    }
}

impl Default for CaptionsLook {
    fn default() -> Self {
        Self {
            style: CaptionStyle::default(),
            weight: 0,
            emphasis: true,
            emphasis_color: String::new(),
            emphasis_size: 1.0,
            emphasis_pill: false,
            stack_size: 1.0,
            text_color: "#FFFFFF".into(),
            outline: true,
            outline_width: 1.0,
            active_color: "#FACC15".into(),
            boxed: CaptionBox::default(),
        }
    }
}

impl Default for CaptionBox {
    fn default() -> Self {
        Self {
            on: false,
            color: "#000000".into(),
            opacity: 0.55,
        }
    }
}

impl Default for Background {
    fn default() -> Self {
        Self {
            kind: "preset".into(),
            preset: "forest".into(),
            color_start: "#312E81".into(),
            color_end: "#0F172A".into(),
        }
    }
}

impl Default for ScreenLook {
    fn default() -> Self {
        Self {
            corner_radius_px: 17,
            shadow_blur_px: 0,
            shadow_opacity: 0.5,
            turn_deg: 0.0,
            lean_deg: 0.0,
            grade: Grade::default(),
        }
    }
}

impl Default for CameraLook {
    fn default() -> Self {
        Self {
            border_color: "#6366F1".into(),
            border_width: MAX_BORDER_WIDTH,
            border_edge: BorderEdge::Straight,
            border_speed: 1.0,
            shadow: true,
            background: CameraBackdrop::None,
            background_color: "#1F2937".into(),
            grade: Grade::default(),
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        Self {
            name: DEFAULT.into(),
            parts: parts::PartNames::default(),
            logo: None,
            graphics: Look::default(),
            captions: CaptionsLook::default(),
            frame: Frame::default(),
            portrait: Portrait::default(),
            motion: Vec::new(),
            kinds: Vec::new(),
            playbook: Playbook::default(),
            rules: Vec::new(),
            references: Vec::new(),
            design: String::new(),
            sound: StyleSound::default(),
            thumbnail: Vec::new(),
        }
    }
}

/// The styles the app ships. They are read-only: changing one saves a copy.
pub fn builtin() -> Vec<Style> {
    vec![Style::default(), broadsheet(), high_energy(), gta6()]
}

/// The name of the GTA 6 style.
pub const GTA6: &str = "GTA 6";

/// GTA 6 gaming videos (myths first), from five channels studied 20 Dec (their notes in the
/// research folder): the best of each, as lookalikes of the idea and none of their assets. A
/// swoosh wipe with the myth's number, a paper card typing the myth as it is said, a stamp or a
/// blinking check for the verdict with a tint before it, the camera in torn paper punching in
/// on a shock, heavy outlined words. Words on screen in the video's language.
fn gta6() -> Style {
    let kind = |name: &str, trigger: &str| GraphicKind {
        name: name.into(),
        trigger: trigger.into(),
        ..Default::default()
    };
    let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    Style {
        name: GTA6.into(),
        parts: parts::PartNames {
            colours: "gta6".into(),
            type_: "bold".into(),
            motion: "kinetic".into(),
        },
        captions: CaptionsLook {
            // The whole line at once, so it stays centred; the word being said lights up.
            style: crate::captions::CaptionStyle::Highlight,
            active_color: "#FFB52E".into(),
            emphasis: false,
            weight: 900,
            text_color: "#FFFFFF".into(),
            outline: true,
            outline_width: 2.4,
            ..CaptionsLook::default()
        },
        frame: Frame {
            camera: CameraLook {
                border_color: "#5EE6F0".into(),
                border_width: MAX_BORDER_WIDTH,
                border_edge: BorderEdge::Torn,
                shadow: false,
                ..CameraLook::default()
            },
            // The game fills the frame: rounded corners would show the background behind it.
            screen: ScreenLook {
                corner_radius_px: 0,
                ..ScreenLook::default()
            },
            ..Frame::default()
        },
        motion: lines(&[
            "Each myth opens on a swoosh wipe with its number over the cut, then its card unfolds beside the action and types the myth as it is said.",
            "Before a verdict a tint builds for about 2 s (red for busted, green for confirmed); the verdict lands on its word as a stamp, or as a blinking check or cross with the background flashing behind the person.",
            "Reactions are hits: a sticker pops for about 1.5 s, the camera punches in on a shock, a glitch on an impact.",
        ]),
        kinds: vec![
            kind("myth opener", "Each myth's start, on the cut into it: its number (template swoosh-title, \"Μύθος #3\" or \"Myth #3\")."),
            kind("myth", "Each myth as it is first said: its number and the myth typed in step with the voice (template myth-card)."),
            kind("verdict", "The word that settles a myth: a stamp (template myth-verdict), busted or confirmed, with a tint before it."),
            kind("quick verdict", "A myth settled in passing or over the camera: a blinking check or cross (template check-verdict) with a backdrop_flash effect."),
            kind("reaction", "A joke, fail or shock: a reaction picture or one word on a sticker (template sticker)."),
            kind("energy", "A cut to a new place or the biggest hits: flash-cut on the cut, lightning on a crash or fall, scratch-hit under a cross, energy-burst on the first frame."),
        ],
        rules: lines(&[
            "Every word on screen in the video's language: Greek (\"Μύθος #1\", \"ΚΑΤΑΡΡΙΦΘΗΚΕ\", \"ΙΣΧΥΕΙ\") or English (\"Myth #1\", \"Busted\", \"Confirmed\").",
            "One myth card per myth, never two at once; it sits beside the action, never over the thing being tested.",
            "Verdicts are only busted or confirmed: the accent gradient or a cross for busted, the good colour or a check for confirmed.",
            "Stickers are hits, not decoration: at most one every 10 seconds.",
        ]),
        sound: StyleSound {
            policy: "A whoosh on each swoosh wipe, a pop on every sticker, a short riser under \
                     each tint, the wrong buzzer or right chime on each verdict, a glitch on an \
                     impact, a music bed under the voice."
                .into(),
            per_minute: 12,
            gap_s: 1.0,
            ..StyleSound::default()
        },
        ..Style::default()
    }
}

/// The name of the high-energy gameplay style (HYP-5).
pub const HIGH_ENERGY: &str = "High energy";

/// Loud and quick (HYP-5): words pop in heavy and outlined with a big emphasis word, and the
/// hype pass may hit 12 times a minute, a second apart. The numbers are first guesses from
/// editing guides; HYP-7 measures real videos to set them.
fn high_energy() -> Style {
    Style {
        name: HIGH_ENERGY.into(),
        captions: CaptionsLook {
            style: crate::captions::CaptionStyle::Pop,
            weight: 800,
            emphasis: true,
            emphasis_size: 1.3,
            outline_width: 2.0,
            ..CaptionsLook::default()
        },
        sound: StyleSound {
            policy: "Loud and frequent: a hit on every joke, fail, win, shock and reaction, \
                     a music bed under the voice."
                .into(),
            per_minute: 12,
            gap_s: 1.0,
            ..StyleSound::default()
        },
        ..Style::default()
    }
}

/// The name of the faceless channel's style.
pub const BROADSHEET: &str = "Broadsheet";

/// The explainer's one style (its `style/frame.md`): a printed newspaper that moves. Paper,
/// ink and one vermilion; Newsreader for what is said, IBM Plex Mono for data (both shipped);
/// square corners, ink rules, no shadows; things land hard and never bounce.
fn broadsheet() -> Style {
    let kind = |name: &str, trigger: &str| GraphicKind {
        name: name.into(),
        trigger: trigger.into(),
        ..Default::default()
    };
    let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    Style {
        name: BROADSHEET.into(),
        parts: parts::PartNames {
            colours: "broadsheet".into(),
            type_: "broadsheet".into(),
            motion: "firm".into(),
        },
        graphics: Look::default(),
        frame: Frame {
            background: Background {
                kind: "solid".into(),
                color_start: "#F0E9DA".into(),
                color_end: "#F0E9DA".into(),
                ..Background::default()
            },
            ..Frame::default()
        },
        motion: lines(&[
            "Never slides: things land hard, get struck out, fall away. Text never bounces or floats.",
            "Every cue lands on a spoken word: a part enters on its entry word and acts on its action word (its `cue`).",
            "Hold still while the viewer reads; a slow drift between reading holds never counts as a beat.",
            "A meaningful visual change every 5 to 8 seconds, never more than 12 seconds without one.",
        ]),
        kinds: vec![
            kind("headline", "The opening and each turn of the story: what happened in one line, one word in red italic (template headline)."),
            kind("source", "A report's own words, the key clause marked and a margin note on what it means (template quote)."),
            kind("claim", "A claim the story tests: its evidence, then the verdict stamp on the spoken word (template verdict)."),
            kind("comparison", "Numbers side by side, bars growing on the spoken word (template bars)."),
            kind("trend", "A number over time, the line drawing to the point that matters (template chart)."),
            kind("history", "When things happened: dated events on a rule, each marker landing in turn (template dates)."),
            kind("number", "One number the narration gives, counted up with its unit and source (template count-up)."),
            kind("sequence", "Events in order or a process, each step joined as it is said (template steps-link)."),
            kind("stack", "Things that add up, landing one on another (template items-stack)."),
            kind("change", "One object in a new state: before and after (template before-after)."),
            kind("picture", "What something looks like (template picture): a library illustration (look broadsheet) or sourced logo, flag, map or portrait, a screenshot (`file`), or a drawn illustration (`draw`) only where none fits."),
            kind("consequence", "The ending: the consequence or the open question, worth repeating (template key-point)."),
        ],
        rules: lines(&[
            "Paper ground always, ink for text; vermilion is the only accent, for the one thing that matters in a frame, never decoration.",
            "Newsreader for what is said, one word in red italic for emphasis; IBM Plex Mono for data, labels and attribution. No other fonts.",
            "Square corners, ink rules, no shadows, no gradients.",
            "A source tag only where a specific claim, number or quote is on screen; scenes that only explain carry none.",
            "Real material wherever possible: real logos, screenshots and product shapes. Every name and number comes from a checked fact.",
            "A card shows what the sentence says, never merely names the topic; with the text removed, the motion still says something.",
            "Allow about three words a second of reading time.",
            "Neighbouring graphics use different kinds unless the same kind explains better; a long video uses at least six kinds.",
        ]),
        sound: StyleSound {
            policy: "Quiet and in the background: a subtle opening whoosh or pop and one slow \
                     tech beat well under the voice. No sounds on graphics."
                .into(),
            ..StyleSound::default()
        },
        thumbnail: lines(&[
            "A front page: warm paper ground, ink-black serif headline, one word in vermilion.",
            "At most four words, huge, filling the left half; one real subject (the product, the person, the object) on the right.",
            "No gradients, glow, emoji, arrows or shocked faces; square edges, a thin ink rule at most.",
        ]),
        ..Style::default()
    }
}

pub fn is_builtin(name: &str) -> bool {
    builtin()
        .iter()
        .any(|s| s.name.eq_ignore_ascii_case(name.trim()))
}

fn color(what: &str, value: &str) -> Result<(), String> {
    let hex = value.strip_prefix('#').unwrap_or("");
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(format!(
            "The style's {what} colour must be like #0F172A, not \"{value}\""
        ))
    }
}

fn family(what: &str, value: &str) -> Result<(), String> {
    if value.chars().count() > 80 || value.contains(['"', '\'', ';', '{', '}', '<', '>', '\\']) {
        Err(format!("Give the {what} font as a family name, like Inter"))
    } else {
        Ok(())
    }
}

impl Background {
    pub fn validate(&self) -> Result<(), String> {
        match self.kind.as_str() {
            "solid" | "gradient" | "blur" => {}
            "preset" if BACKGROUND_PRESETS.contains(&self.preset.as_str()) => {}
            "preset" => {
                return Err(format!(
                    "There is no background \"{}\" (there are: {})",
                    self.preset,
                    BACKGROUND_PRESETS.join(", ")
                ))
            }
            other => {
                return Err(format!(
                    "A background is solid, gradient, preset or blur, not \"{other}\""
                ))
            }
        }
        color("background start", &self.color_start)?;
        color("background end", &self.color_end)
    }
}

impl Style {
    /// Every part valid, and its files are files in its folder.
    pub fn validate(&self) -> Result<(), String> {
        self.validate_parts()?;
        for file in self
            .logo
            .iter()
            .chain(self.references.iter().map(|r| &r.file))
        {
            if !store::plain_file(file) {
                return Err(format!("\"{file}\" is not a file in the style's folder"));
            }
        }
        Ok(())
    }

    /// Every part valid, its files aside (a full path is taken in as it is saved).
    pub fn validate_parts(&self) -> Result<(), String> {
        for name in [&self.parts.colours, &self.parts.type_, &self.parts.motion] {
            parts::check_name(name.trim())
                .map_err(|_| format!("\"{name}\" is not the name of a part"))?;
        }
        self.graphics.validate()?;
        let (lo, hi) = crate::graphics::look::SHORTS_RANGE;
        let p = &self.portrait.graphics;
        for (what, value) in [("size", p.size), ("energy", p.energy), ("speed", p.speed)] {
            if !value.is_finite() || !(lo..=hi).contains(&value) {
                return Err(format!("The 9:16 {what} must be {lo} to {hi}"));
            }
        }
        let cap = &self.captions;
        let (lo, hi) = crate::captions::fonts::WEIGHT_RANGE;
        if cap.weight != 0 && !(lo..=hi).contains(&cap.weight) {
            return Err(format!(
                "Caption weight must be {lo} to {hi}, or 0 for the graphics' title weight"
            ));
        }
        color("caption text", &cap.text_color)?;
        let (lo, hi) = crate::captions::EMPHASIS_SIZE_RANGE;
        if !cap.emphasis_size.is_finite() || !(lo..=hi).contains(&cap.emphasis_size) {
            return Err(format!("The emphasis word's size must be {lo} to {hi}"));
        }
        let (lo, hi) = crate::captions::STACK_SIZE_RANGE;
        if !cap.stack_size.is_finite() || !(lo..=hi).contains(&cap.stack_size) {
            return Err(format!("The stacked line's size must be {lo} to {hi}"));
        }
        if !cap.emphasis_color.is_empty() {
            color("caption emphasis", &cap.emphasis_color)?;
        }
        color("caption box", &cap.boxed.color)?;
        color("caption active word", &cap.active_color)?;
        let (lo, hi) = crate::captions::OUTLINE_WIDTH_RANGE;
        if !cap.outline_width.is_finite() || !(lo..=hi).contains(&cap.outline_width) {
            return Err(format!("The caption outline's width must be {lo} to {hi}"));
        }
        if !cap.boxed.opacity.is_finite() || !(0.0..=1.0).contains(&cap.boxed.opacity) {
            return Err("The caption box's opacity must be 0 to 1".into());
        }
        let f = &self.frame;
        f.background.validate()?;
        if let Some(background) = &self.portrait.background {
            background.validate()?;
        }
        if f.screen.corner_radius_px > crate::project::layout::MAX_CORNER_RADIUS_PX {
            return Err("The screen's corner radius must be 0 to 32".into());
        }
        if f.screen.shadow_blur_px > crate::project::layout::MAX_SHADOW_BLUR_PX {
            return Err("The screen's shadow blur must be 0 to 40".into());
        }
        if !f.screen.shadow_opacity.is_finite() || !(0.0..=1.0).contains(&f.screen.shadow_opacity) {
            return Err("The screen's shadow opacity must be 0 to 1".into());
        }
        for (name, value) in [("turn", f.screen.turn_deg), ("lean", f.screen.lean_deg)] {
            if !value.is_finite() || value.abs() > MAX_TILT_DEG {
                return Err(format!(
                    "The screen's 3D {name} must be -{MAX_TILT_DEG} to {MAX_TILT_DEG} degrees"
                ));
            }
        }
        if f.camera.border_width > MAX_BORDER_WIDTH {
            return Err(format!(
                "The camera border must be 0 to {MAX_BORDER_WIDTH} wide"
            ));
        }
        color("camera border", &f.camera.border_color)?;
        color("camera background", &f.camera.background_color)?;
        lines("motion rules", &self.motion)?;
        lines("look rules", &self.rules)?;
        lines("9:16 motion rules", &self.portrait.motion)?;
        kinds("", &self.kinds)?;
        kinds("9:16 ", &self.portrait.kinds)?;
        playbook(&self.playbook, &self.kinds)?;
        if self.references.len() > MAX_ITEMS {
            return Err(format!("Keep at most {MAX_ITEMS} references"));
        }
        for reference in &self.references {
            if reference.file.trim().is_empty() {
                return Err("Give each reference its `file`".into());
            }
            short_text("reference's note", &reference.note, MAX_LINE_CHARS)?;
        }
        short_text("design", &self.design, MAX_DESIGN_CHARS)?;
        short_text("sound policy", &self.sound.policy, MAX_LINE_CHARS)?;
        if !(1..=30).contains(&self.sound.per_minute) {
            return Err("The style's sound `perMinute` is 1 to 30".into());
        }
        if !(0.5..=10.0).contains(&self.sound.gap_s) {
            return Err("The style's sound `gapS` is 0.5 to 10 seconds".into());
        }
        if self.sound.cues.len() > MAX_ITEMS {
            return Err(format!("Keep at most {MAX_ITEMS} sound cues"));
        }
        for cue in &self.sound.cues {
            if cue.role.trim().is_empty() || cue.role.chars().count() > MAX_NAME_CHARS {
                return Err("Give each sound cue its `role` (whoosh, click, pop, hit...)".into());
            }
            if cue.sound.trim().is_empty() {
                return Err(format!(
                    "Give the {} cue its `sound`, a sound library id",
                    cue.role
                ));
            }
        }
        Ok(())
    }

    /// Colours as `#RRGGBB` in capitals.
    pub fn normalized(mut self) -> Self {
        let up = |s: &mut String| *s = s.trim().to_uppercase();
        up(&mut self.captions.text_color);
        up(&mut self.captions.emphasis_color);
        up(&mut self.captions.boxed.color);
        up(&mut self.captions.active_color);
        up(&mut self.frame.background.color_start);
        up(&mut self.frame.background.color_end);
        up(&mut self.frame.camera.border_color);
        up(&mut self.frame.camera.background_color);
        if let Some(b) = &mut self.portrait.background {
            up(&mut b.color_start);
            up(&mut b.color_end);
        }
        for name in [
            &mut self.parts.colours,
            &mut self.parts.type_,
            &mut self.parts.motion,
        ] {
            *name = name.trim().into();
        }
        self
    }

    /// Its parts, read (a missing one takes the default's).
    pub fn kit(&self) -> parts::Kit {
        parts::Kit::of(&self.parts)
    }

    /// Its colour roles in colour set `set`.
    pub fn roles(&self, set: parts::ColorSet) -> parts::Roles {
        self.kit().colours.set(set).clone()
    }

    /// The graphics look on a canvas of this shape.
    pub fn graphics_for(&self, portrait: bool) -> Look {
        if portrait {
            self.graphics.scaled(&self.portrait.graphics)
        } else {
            self.graphics.clone()
        }
    }

    /// `self` with `patch` merged in (JSON merge patch: objects merge, `null` takes a value
    /// back to the Light style's, anything else replaces).
    pub fn patched(&self, patch: &serde_json::Value) -> Result<Style, String> {
        let mut value = serde_json::to_value(self).map_err(|e| e.to_string())?;
        merge(
            &mut value,
            patch,
            &serde_json::to_value(Style::default()).unwrap_or_default(),
        );
        let mut out: Style =
            serde_json::from_value(value).map_err(|e| format!("Not a style: {e}"))?;
        out.name = self.name.clone();
        out.design = match patch.get("design") {
            Some(serde_json::Value::String(design)) => design.trim().to_string(),
            Some(serde_json::Value::Null) => String::new(),
            _ => self.design.clone(),
        };
        let out = out.normalized();
        // Its files may be full paths to take in: they are checked as it is saved.
        out.validate_parts()?;
        Ok(out)
    }

    /// Its files, each its own file name in its folder or a full path to take in.
    pub fn files_mut(&mut self) -> Vec<&mut String> {
        self.logo
            .iter_mut()
            .chain(self.references.iter_mut().map(|r| &mut r.file))
            .collect()
    }

    /// The weights each of its fonts is drawn at: the title's (and the captions'), the body's.
    pub fn font_weights(&self, kit: &parts::Kit) -> [(&'static str, Font, Vec<u16>); 2] {
        let title: u16 = self.graphics.values(kit)["title-weight"]
            .parse()
            .unwrap_or(700);
        let mut titles = vec![title];
        if self.captions.weight != 0 && self.captions.weight != title {
            titles.push(self.captions.weight);
        }
        [
            ("title", kit.type_.fonts.title.clone(), titles),
            (
                "body",
                kit.type_.fonts.body.clone(),
                vec![kit.type_.text_weight],
            ),
        ]
    }

    /// Whether each named font is there for a render: `Ok` says how, `Err` why not.
    pub fn fonts_status(&self) -> Vec<(&'static str, Result<String, String>)> {
        let kit = self.kit();
        let folder = kit.type_folder();
        self.font_weights(&kit)
            .into_iter()
            .filter(|(_, font, _)| !font.family.trim().is_empty())
            .map(|(which, font, weights)| {
                (
                    which,
                    crate::captions::fonts::availability(&font, folder.as_deref(), &weights),
                )
            })
            .collect()
    }
}

fn merge(target: &mut serde_json::Value, patch: &serde_json::Value, defaults: &serde_json::Value) {
    use serde_json::Value;
    match (target, patch) {
        (Value::Object(target), Value::Object(patch)) => {
            for (key, value) in patch {
                let default = defaults.get(key).cloned().unwrap_or(Value::Null);
                if value.is_null() {
                    if default.is_null() {
                        target.remove(key);
                    } else {
                        target.insert(key.clone(), default);
                    }
                    continue;
                }
                let slot = target.entry(key.clone()).or_insert(Value::Null);
                if value.is_object() && slot.is_object() {
                    merge(slot, value, &default);
                } else {
                    *slot = value.clone();
                }
            }
        }
        (target, patch) => *target = patch.clone(),
    }
}

/// Whether `document` draws on a 9:16 canvas: a short, or a tall video.
pub fn is_portrait(document: &EditDocument) -> bool {
    document.short_layout.is_some() || document.layout.aspect_ratio == "9:16"
}

/// The style `document` names (Light when it is missing).
pub fn of(document: &EditDocument) -> Style {
    store::resolve(&document.style)
}

/// Puts `document`'s style onto it, as it is drawn: the frame's look onto its layout (a
/// wallpaper of the project's own wins over the background) and the captions' look onto its
/// captions, the 9:16 variant on a tall canvas.
pub fn dress(document: &mut EditDocument) {
    let style = of(document);
    dress_with(document, &style);
}

pub fn dress_with(document: &mut EditDocument, style: &Style) {
    let portrait = is_portrait(document);
    let frame = &style.frame;
    let layout = &mut document.layout;
    let background = match (&style.portrait.background, portrait) {
        (Some(b), true) => b,
        _ => &frame.background,
    };
    layout.background_type = if layout.wallpaper_asset.is_some() {
        "wallpaper".into()
    } else {
        background.kind.clone()
    };
    layout.background_preset = background.preset.clone();
    layout.color_start = background.color_start.clone();
    layout.color_end = background.color_end.clone();
    layout.corner_radius_px = frame.screen.corner_radius_px;
    layout.shadow_blur_px = frame.screen.shadow_blur_px;
    layout.shadow_opacity = frame.screen.shadow_opacity;
    layout.screen_turn_deg = frame.screen.turn_deg;
    layout.screen_lean_deg = frame.screen.lean_deg;
    layout.screen_grade = frame.screen.grade.clone();
    layout.webcam_border_color = frame.camera.border_color.clone();
    layout.webcam_border_width = frame.camera.border_width;
    layout.webcam_border_edge = frame.camera.border_edge;
    layout.webcam_border_speed = frame.camera.border_speed;
    layout.webcam_shadow = frame.camera.shadow;
    layout.webcam_backdrop = frame.camera.background;
    layout.webcam_backdrop_color = frame.camera.background_color.clone();
    layout.webcam_grade = frame.camera.grade.clone();
    dress_captions(&mut document.captions, style, portrait);
}

/// Puts `style`'s caption look onto `captions`.
pub fn dress_captions(
    captions: &mut crate::captions::CaptionSettings,
    style: &Style,
    portrait: bool,
) {
    let look = &style.captions;
    captions.style = match (style.portrait.caption_style, portrait) {
        (Some(s), true) => s,
        _ => look.style,
    };
    captions.weight = look.weight;
    captions.emphasis = look.emphasis;
    captions.emphasis_color = look.emphasis_color.clone();
    captions.emphasis_size = look.emphasis_size;
    captions.emphasis_pill = look.emphasis_pill;
    captions.stack_size = look.stack_size;
    captions.text_color = look.text_color.clone();
    captions.outline = look.outline;
    captions.outline_width = look.outline_width;
    captions.active_color = look.active_color.clone();
    captions.background = look.boxed.on;
    captions.background_color = look.boxed.color.clone();
    captions.background_opacity = look.boxed.opacity;
}

/// What the editor and agents see of a style.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleView {
    pub name: String,
    pub builtin: bool,
    pub style: Style,
    /// Its folder (none for a built-in).
    pub folder: Option<String>,
    /// Full paths of its files, for thumbnails and font previews.
    pub logo_path: Option<String>,
    /// Its design in words (`design.md`).
    pub design: String,
}

pub fn view(style: &Style) -> StyleView {
    let folder = store::folder_of(style);
    StyleView {
        name: style.name.clone(),
        builtin: is_builtin(&style.name),
        style: style.clone(),
        design: style.design.clone(),
        logo_path: folder
            .as_ref()
            .zip(style.logo.as_ref())
            .map(|(f, l)| f.join(l).display().to_string()),
        folder: folder.map(|f| f.display().to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtins_are_valid_and_app_is_the_default() {
        for style in builtin() {
            style.validate().unwrap();
            assert_eq!(style.clone().normalized(), style, "{}", style.name);
            // Every part a built-in names is there.
            parts::palette(&style.parts.colours).unwrap();
            parts::type_part(&style.parts.type_).unwrap();
            parts::motion(&style.parts.motion).unwrap();
        }
        assert_eq!(Style::default().name, DEFAULT);
        assert!(is_builtin("app") && is_builtin("Broadsheet") && !is_builtin("Mine"));
        // An old style's fields are dropped, not migrated.
        let old: Style = serde_json::from_value(serde_json::json!({
            "brand": { "colors": { "accent": "#FF0000" } },
            "breakdown": "old",
            "graphics": { "preset": "bold", "size": 1.1 }
        }))
        .unwrap();
        assert_eq!(old.parts, parts::PartNames::default());
        assert_eq!(old.graphics.size, 1.1);
    }

    #[test]
    fn a_style_swaps_any_one_part() {
        let style = Style::default();
        let swapped = style
            .patched(&serde_json::json!({ "parts": { "motion": "snappy" } }))
            .unwrap();
        assert_eq!(swapped.parts.colours, "app");
        assert_eq!(swapped.kit().motion.ease, "back.out(1.6)");
        assert_eq!(swapped.kit().type_.name, style.kit().type_.name);
        assert_eq!(
            style.roles(parts::ColorSet::Dark).ground,
            "#111114",
            "one palette, two sets"
        );
        assert!(style
            .patched(&serde_json::json!({ "parts": { "colours": "../x" } }))
            .is_err());
        let designed = style
            .patched(&serde_json::json!({ "design": "  # Look\nCalm. " }))
            .unwrap();
        assert_eq!(designed.design, "# Look\nCalm.");
        assert!(style
            .patched(&serde_json::json!({ "design": "x".repeat(MAX_DESIGN_CHARS + 1) }))
            .is_err());
    }

    #[test]
    fn a_patch_merges_and_null_takes_the_default_back() {
        let style = Style::default();
        let dark = style
            .patched(&serde_json::json!({
                "parts": { "colours": "broadsheet" },
                "captions": { "box": { "on": true, "color": "#ff0000" } },
                "portrait": { "captionStyle": "pop" }
            }))
            .unwrap();
        assert_eq!(dark.parts.colours, "broadsheet");
        assert_eq!(dark.parts.motion, style.parts.motion);
        assert_eq!(dark.captions.boxed.color, "#FF0000");
        assert!(dark.captions.boxed.on);
        assert_eq!(dark.portrait.caption_style, Some(CaptionStyle::Pop));
        let back = dark
            .patched(&serde_json::json!({
                "parts": { "colours": null },
                "portrait": { "captionStyle": null }
            }))
            .unwrap();
        assert_eq!(back.parts.colours, style.parts.colours);
        assert_eq!(back.portrait.caption_style, style.portrait.caption_style);
        assert!(style
            .patched(&serde_json::json!({ "frame": { "background": { "preset": "mars" } } }))
            .is_err());
    }

    #[test]
    fn dressing_puts_the_frame_and_caption_look_on_and_a_wallpaper_wins() {
        let mut document = EditDocument::default();
        let dark = Style::default()
            .patched(&serde_json::json!({ "frame": {
                "background": { "preset": "graphite" },
                "screen": { "shadowBlurPx": 24 },
                "camera": { "borderColor": "#F5F5F7" }
            } }))
            .unwrap();
        dress_with(&mut document, &dark);
        assert_eq!(document.layout.background_preset, "graphite");
        assert_eq!(document.layout.webcam_border_color, "#F5F5F7");
        assert_eq!(document.layout.shadow_blur_px, 24);
        document.layout.wallpaper_asset = Some("assets/wallpapers/a.png".into());
        dress_with(&mut document, &dark);
        assert_eq!(document.layout.background_type, "wallpaper");
        // A short takes the 9:16 variant.
        let mut style = Style::default();
        style.portrait.caption_style = Some(CaptionStyle::Pop);
        style.portrait.background = Some(Background {
            kind: "solid".into(),
            ..Background::default()
        });
        let mut short = EditDocument::default();
        short.layout.aspect_ratio = "9:16".into();
        dress_with(&mut short, &style);
        assert_eq!(short.captions.style, CaptionStyle::Pop);
        assert_eq!(short.layout.background_type, "solid");
        let mut wide = EditDocument::default();
        dress_with(&mut wide, &style);
        assert_eq!(wide.captions.style, CaptionStyle::Karaoke);
        assert_eq!(wide.layout.background_type, "preset");
    }

    #[test]
    fn a_playbook_names_its_kinds_and_gives_its_rhythm() {
        let style = Style::default()
            .patched(&serde_json::json!({
                "kinds": [
                    { "name": "count-up", "job": "pin a number", "trigger": "a number said",
                      "timing": "on the number, 3 s", "examples": ["0:12 \"40%\": the 40 counts up"] },
                    { "name": "chapter card", "job": "signpost a part", "trigger": "a new part" }
                ],
                "playbook": {
                    "from": "abc", "lengthS": 120.0, "never": ["no stock footage"],
                    "timeline": [
                        { "startS": 0.0, "endS": 4.0, "kind": "Chapter card", "full": true },
                        { "startS": 10.0, "endS": 13.0, "kind": "count-up" },
                        { "startS": 70.0, "endS": 73.0, "kind": "count-up" }
                    ]
                }
            }))
            .unwrap();
        let p = &style.playbook;
        let r = rhythm(&p.spans(), p.length_s);
        assert_eq!(r.per_minute, 1.5);
        assert!((r.full_share - 4.0 / 120.0).abs() < 1e-9);
        assert_eq!(r.longest_gap_s, 57.0);
        assert_eq!(
            r.by_kind,
            [("count-up".into(), 1.0), ("Chapter card".into(), 0.5)]
        );
        for bad in [
            serde_json::json!({ "playbook": { "lengthS": 60.0, "timeline": [{ "startS": 1.0, "endS": 2.0, "kind": "map" }] } }),
            serde_json::json!({ "playbook": { "lengthS": 0.0, "timeline": [{ "startS": 1.0, "endS": 2.0, "kind": "count-up" }] } }),
            serde_json::json!({ "playbook": { "lengthS": 60.0, "timeline": [{ "startS": 3.0, "endS": 2.0, "kind": "count-up" }] } }),
            serde_json::json!({ "kinds": [{ "name": "a", "trigger": "x", "examples": ["1", "2", "3", "4"] }] }),
        ] {
            assert!(style.patched(&bad).is_err(), "{bad}");
        }
        assert!(!serde_json::to_string(&Style::default())
            .unwrap()
            .contains("playbook"));
    }

    #[test]
    fn motion_kinds_and_rules_are_kept_within_limits() {
        let style = Style::default()
            .patched(&serde_json::json!({
                "motion": ["Enter with ease-out, never linear", "Hold the result two seconds"],
                "kinds": [
                    { "name": "app mock-up", "trigger": "a step in the app", "shorts": "screen" },
                    { "name": "quote card", "trigger": "a line worth reading", "graphics": ["white-chat-reset", "quote"] }
                ],
                "rules": ["Never an opaque card over the face"],
                "sound": { "policy": "Minimal, no heavy risers", "cues": [{ "role": "pop", "sound": "pop" }] },
                "portrait": { "kinds": [{ "name": "hook", "trigger": "the first second", "graphics": ["x"] }] }
            }))
            .unwrap();
        assert_eq!(
            style.kinds[0].shorts,
            Some(crate::shorts::GraphicSlot::Screen)
        );
        assert_eq!(style.kinds[1].graphics, ["white-chat-reset", "quote"]);
        // Up to 24 kinds.
        let many: Vec<serde_json::Value> = (0..24)
            .map(|i| serde_json::json!({ "name": format!("kind {i}"), "trigger": "x" }))
            .collect();
        assert!(style.patched(&serde_json::json!({ "kinds": many })).is_ok());
        // Saved as written, and an empty part is left out of the file.
        let text = serde_json::to_string(&style).unwrap();
        assert!(text.contains("\"motion\"") && !text.contains("\"references\""));
        assert!(!serde_json::to_string(&Style::default())
            .unwrap()
            .contains("\"kinds\""));
        for bad in [
            serde_json::json!({ "motion": [""] }),
            serde_json::json!({ "rules": ["x".repeat(300)] }),
            serde_json::json!({ "kinds": [{ "name": "", "trigger": "x" }] }),
            serde_json::json!({ "kinds": [{ "name": "a", "trigger": "x", "graphics": [""] }] }),
            serde_json::json!({ "kinds": [{ "name": "a", "trigger": "x", "graphics": vec!["g"; 9] }] }),
            serde_json::json!({ "sound": { "cues": [{ "role": "pop", "sound": "" }] } }),
            serde_json::json!({ "references": [{ "file": "" }] }),
        ] {
            assert!(style.patched(&bad).is_err(), "{bad}");
        }
        // A reference is a file in the style's folder once saved.
        let mut with_path = style.clone();
        with_path.references = vec![Reference {
            file: r"C:\refs\a.png".into(),
            note: String::new(),
            ..Default::default()
        }];
        assert!(with_path.validate_parts().is_ok() && with_path.validate().is_err());
    }

    #[test]
    fn a_font_that_isnt_there_says_so() {
        let style = Style::default();
        assert!(style.fonts_status().is_empty(), "the system's font");
        let mut font = Font {
            family: "No Such Font Qzx".into(),
            file: None,
        };
        let why = crate::captions::fonts::availability(&font, None, &[700]).unwrap_err();
        assert!(why.contains("not installed"), "{why}");
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("title-font.ttf"), b"font").unwrap();
        font.file = Some("title-font.ttf".into());
        assert!(
            crate::captions::fonts::availability(&font, Some(dir.path()), &[700])
                .unwrap()
                .contains("the style's file")
        );
        // Broadsheet's fonts are shipped.
        assert!(builtin()[1].fonts_status().iter().all(|(_, s)| s.is_ok()));
    }

    #[test]
    fn a_tall_canvas_scales_the_graphics_look() {
        let style = Style::default();
        assert_eq!(style.graphics_for(true).size, 1.15);
        assert_eq!(style.graphics_for(false).size, 1.0);
    }
}
