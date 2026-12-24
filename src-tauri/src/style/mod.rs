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
    /// The one colour set it is made for (a dark room has no light set): its videos are drawn
    /// in it whatever the project's own set is. Absent, the project's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color_set: Option<parts::ColorSet>,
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
    /// The few graphics it brings of its own, each for one of a preset's kinds (KIT-15): which
    /// graphics a video uses and when is the preset's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub own_graphics: Vec<OwnGraphic>,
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

/// A graphic a style uses for one of a preset's kinds, in place of the preset's own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct OwnGraphic {
    /// The kind's name, as presets write it.
    pub kind: String,
    /// A library item (id or name) or a bundled template.
    pub graphic: String,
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
/// Graphics a style brings of its own (KIT-15): more would be a second list to keep.
const MAX_OWN_GRAPHICS: usize = 4;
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
    /// The one marked word of a title or a caption (a slanted serif, say); an empty family
    /// takes the title's.
    #[serde(skip_serializing_if = "Font::is_empty")]
    pub marked: Font,
}

impl Fonts {
    pub fn each(&self) -> [&Font; 4] {
        [&self.title, &self.body, &self.data, &self.marked]
    }

    pub fn each_mut(&mut self) -> [&mut Font; 4] {
        [
            &mut self.title,
            &mut self.body,
            &mut self.data,
            &mut self.marked,
        ]
    }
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
    /// Where the camera fills the frame, the picture behind the words softly blurred and
    /// darkened, and the words kept off the face.
    pub soft_shade: bool,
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

impl Grade {
    /// Every control within its range.
    pub fn clamped(mut self) -> Self {
        self.exposure = self.exposure.clamp(-2.0, 2.0);
        for v in [
            &mut self.contrast,
            &mut self.saturation,
            &mut self.warmth,
            &mut self.tint,
        ] {
            *v = v.clamp(-1.0, 1.0);
        }
        self.lut_amount = self.lut_amount.clamp(0.0, 1.0);
        self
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
}

impl Default for Portrait {
    fn default() -> Self {
        Self {
            graphics: ShortsLook::default(),
            // Words popping in as they are said suit a phone.
            caption_style: Some(CaptionStyle::Pop),
            background: None,
            motion: Vec::new(),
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
            soft_shade: false,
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
            color_set: None,
            logo: None,
            graphics: Look::default(),
            captions: CaptionsLook::default(),
            frame: Frame::default(),
            portrait: Portrait::default(),
            motion: Vec::new(),
            own_graphics: Vec::new(),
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
    vec![
        Style::default(),
        broadsheet(),
        gta6(),
        afterglow(AFTERGLOW, "afterglow-green"),
        afterglow(AFTERGLOW_ORANGE, "afterglow-orange"),
        workbench(),
    ]
}

/// The name of the GTA 6 style.
pub const GTA6: &str = "GTA 6";

/// GTA 6 gaming videos (myths first), from five channels studied 20 Dec (their notes in the
/// research folder): the best of each, as lookalikes of the idea and none of their assets. A
/// swoosh wipe with the myth's number, a paper card typing the myth as it is said, a stamp or a
/// blinking check for the verdict with a tint before it, the camera in torn paper punching in
/// on a shock, heavy outlined words. Words on screen in the video's language.
fn gta6() -> Style {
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
            "Titles sweep in on a wipe over a cut; cards unfold beside the action and type as they are said.",
            "Before a verdict a tint builds for about 2 s; the verdict lands on its word as a hit.",
            "Reactions are hits: a sticker pops for about 1.5 s, the camera punches in on a shock, a glitch on an impact.",
        ]),
        rules: lines(&[
            "A card sits beside the action, never over the thing being shown, and never two at once.",
            "Bad news in the accent gradient, good news in the good colour.",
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

/// Graphics a style brings of its own: for each of a preset's kinds, a template.
fn own_graphics(own: &[(&str, &str)]) -> Vec<OwnGraphic> {
    own.iter()
        .map(|(kind, graphic)| OwnGraphic {
            kind: kind.to_string(),
            graphic: graphic.to_string(),
        })
        .collect()
}

/// The name of the dark style for long explainers, in green.
pub const AFTERGLOW: &str = "Afterglow";
/// The same in orange.
pub const AFTERGLOW_ORANGE: &str = "Afterglow Orange";

/// A dark room that lights up (STY-2), in palette `colours`: Inter with one slanted Newsreader
/// word, and a glow from below that rises with each finished part ([`crate::graphics::place`]
/// works out how far). Its `design` says the rest.
fn afterglow(name: &str, colours: &str) -> Style {
    let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    Style {
        name: name.into(),
        parts: parts::PartNames {
            colours: colours.into(),
            type_: "afterglow".into(),
            motion: "ember".into(),
        },
        color_set: Some(parts::ColorSet::Dark),
        captions: CaptionsLook {
            style: crate::captions::CaptionStyle::Static,
            weight: 600,
            soft_shade: true,
            text_color: "#F7F4F0".into(),
            // Off a full camera there is no soft shade: a thin edge keeps the words readable.
            outline_width: 0.6,
            ..CaptionsLook::default()
        },
        frame: Frame {
            background: Background {
                kind: "solid".into(),
                color_start: "#0B0C0D".into(),
                color_end: "#0B0C0D".into(),
                ..Background::default()
            },
            camera: CameraLook {
                border_width: 0,
                ..CameraLook::default()
            },
            ..Frame::default()
        },
        motion: lines(&[
            "Things come up out of the dark: they fade in, sharpen and settle. Nothing slides far, nothing bounces.",
            "The glow rises once, as a part is finished; it never pulses.",
            "Hold still while the viewer reads.",
        ]),
        own_graphics: own_graphics(&[
            ("map", "glow-path"),
            ("key point", "glow-line"),
            ("consequence", "glow-line"),
            ("proof", "glow-proof"),
        ]),
        rules: lines(&[
            "The glow says how far the video is: the app works it out from the chapters. Never draw a second one.",
            "One marked word a title, never a whole line: it is the slanted one, in the paler accent.",
            "The accent is for the glow, what is lit and the marked word. Parts still to come are grey.",
            "Real screens as proof, in a dark window with a thin edge.",
            "No white cards, white flashes or hard shadows.",
        ]),
        sound: StyleSound {
            policy: "The music stays at least 13 dB under the voice. A soft swell suits the glow \
                     rising, only when sounds are wanted."
                .into(),
            ..StyleSound::default()
        },
        thumbnail: lines(&[
            "Near-black, one glow from the bottom edge in the accent, one real subject lit by it.",
            "At most four words in heavy white Inter, one of them slanted in a serif and in the paler accent.",
            "No white background, no arrows, no second glow.",
        ]),
        design: include_str!("../../graphics/styles/afterglow.md").trim().into(),
        ..Style::default()
    }
}

/// The name of the light style for long explainers.
pub const WORKBENCH: &str = "Workbench";

/// One big board on squared paper (STY-2): each part of the video has its place on it and
/// fills in as it is explained ([`crate::graphics::place`] works out which). Inter, with small
/// typewriter labels. Its `design` says the rest.
fn workbench() -> Style {
    let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    Style {
        name: WORKBENCH.into(),
        parts: parts::PartNames {
            colours: "workbench".into(),
            type_: "workbench".into(),
            motion: "firm".into(),
        },
        captions: CaptionsLook {
            style: crate::captions::CaptionStyle::Static,
            weight: 700,
            text_color: "#20242B".into(),
            outline: false,
            boxed: CaptionBox {
                on: true,
                color: "#FFFFFF".into(),
                opacity: 0.94,
            },
            ..CaptionsLook::default()
        },
        frame: Frame {
            background: Background {
                kind: "solid".into(),
                color_start: "#F2EFE7".into(),
                color_end: "#F2EFE7".into(),
                ..Background::default()
            },
            screen: ScreenLook {
                corner_radius_px: 10,
                shadow_blur_px: 14,
                shadow_opacity: 0.22,
                ..ScreenLook::default()
            },
            camera: CameraLook {
                border_color: "#FFFFFF".into(),
                border_width: MAX_BORDER_WIDTH,
                ..CameraLook::default()
            },
        },
        motion: lines(&[
            "The camera travels over the board; the cards themselves stay where they are.",
            "A card lands on its word and stays. Nothing bounces, tilts or floats.",
            "At the end the camera stands back and shows the whole board.",
        ]),
        own_graphics: own_graphics(&[
            ("map", "bench-board"),
            ("recap", "bench-board"),
            ("comparison", "bench-compare"),
            ("key point", "bench-note"),
        ]),
        rules: lines(&[
            "The board comes in for a map, a comparison or a recap, then the normal picture returns. Never the background of a whole video.",
            "Which places are filled is worked out by the app from the chapters: never fill them by hand.",
            "Indigo is for the part or word that matters now; green ticks what is done; amber is only tape.",
            "Typewriter labels name real things: a file, a price, a part number. Never a sentence.",
            "Cards lie straight, on squared paper, with tight corners.",
        ]),
        sound: StyleSound {
            policy: "The music stays at least 13 dB under the voice. A paper tap suits a card \
                     landing, only when sounds are wanted."
                .into(),
            ..StyleSound::default()
        },
        thumbnail: lines(&[
            "Squared warm paper, one white card held by amber tape, one real subject beside it.",
            "At most four words in heavy dark Inter, one on an indigo marker stripe.",
            "No gradients, no glow, no tilted cards.",
        ]),
        design: include_str!("../../graphics/styles/workbench.md").trim().into(),
        ..Style::default()
    }
}

/// The name of the faceless channel's style.
pub const BROADSHEET: &str = "Broadsheet";

/// The explainer's one style (its `style/frame.md`): a printed newspaper that moves. Paper,
/// ink and one vermilion; Newsreader for what is said, IBM Plex Mono for data (both shipped);
/// square corners, ink rules, no shadows; things land hard and never bounce.
fn broadsheet() -> Style {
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
        rules: lines(&[
            "Paper ground always, ink for text; vermilion is the only accent, for the one thing that matters in a frame, never decoration.",
            "Newsreader for what is said, one word in red italic for emphasis; IBM Plex Mono for data, labels and attribution. No other fonts.",
            "Square corners, ink rules, no shadows, no gradients.",
            "A source tag only where a specific claim, number or quote is on screen; scenes that only explain carry none.",
            "Real material wherever possible: real logos, screenshots and product shapes. Every name and number comes from a checked fact.",
            "A card shows what the sentence says, never merely names the topic; with the text removed, the motion still says something.",
            "Allow about three words a second of reading time.",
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
        if self.own_graphics.len() > MAX_OWN_GRAPHICS {
            return Err(format!(
                "A style brings at most {MAX_OWN_GRAPHICS} graphics of its own: the rest are the \
                 preset's `kinds`"
            ));
        }
        for own in &self.own_graphics {
            if own.kind.trim().is_empty()
                || own.kind.chars().count() > MAX_NAME_CHARS
                || own.graphic.trim().is_empty()
                || own.graphic.chars().count() > 80
            {
                return Err(
                    "Each of `ownGraphics` names a preset's `kind` and its `graphic`".into(),
                );
            }
        }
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

    /// Its own graphic for a preset's `kind`, if it brings one (KIT-15).
    pub fn own_for<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a String> {
        self.own_graphics
            .iter()
            .filter(move |own| own.kind.trim().eq_ignore_ascii_case(kind.trim()))
            .map(|own| &own.graphic)
    }

    /// Its parts, read (a missing one takes the default's).
    pub fn kit(&self) -> parts::Kit {
        parts::Kit::of(&self.parts)
    }

    /// The colour set it is drawn in, in a project that wears `project`'s.
    pub fn set(&self, project: parts::ColorSet) -> parts::ColorSet {
        self.color_set.unwrap_or(project)
    }

    /// Its colour roles in a project that wears colour set `set`.
    pub fn roles(&self, set: parts::ColorSet) -> parts::Roles {
        self.kit().colours.set(self.set(set)).clone()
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
    captions.soft_shade = look.soft_shade;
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

    /// STY-2: Afterglow is dark in every project, marks one word in Newsreader, and its glow
    /// waits for how far the video is. No other style's page changes.
    #[test]
    fn afterglow_is_always_dark_and_marks_a_word_its_own_way() {
        for (name, accent) in [(AFTERGLOW, "#2EC4B6"), (AFTERGLOW_ORANGE, "#FF7A3D")] {
            let style = store::load(name).unwrap();
            for set in [parts::ColorSet::Light, parts::ColorSet::Dark] {
                assert_eq!(style.set(set), parts::ColorSet::Dark);
                assert_eq!(style.roles(set).accent, accent);
            }
            let css = style
                .graphics
                .css(&style.kit(), parts::ColorSet::Dark, &Default::default());
            assert!(css.contains("--type-font-marked: \"Newsreader\", \"Inter Display\""));
            assert!(css.contains("--color-marked: var(--color-accent-2)"));
            assert!(css.contains("--progress: "));
            assert!(!style.design.is_empty());
        }
        let app = Style::default();
        let css = app
            .graphics
            .css(&app.kit(), parts::ColorSet::Light, &Default::default());
        assert!(!css.contains("marked") && !css.contains("--progress"));
        assert_eq!(app.set(parts::ColorSet::Light), parts::ColorSet::Light);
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
    fn motion_own_graphics_and_rules_are_kept_within_limits() {
        let style = Style::default()
            .patched(&serde_json::json!({
                "motion": ["Enter with ease-out, never linear", "Hold the result two seconds"],
                "ownGraphics": [{ "kind": "Quote card", "graphic": "quote" }],
                "rules": ["Never an opaque card over the face"],
                "sound": { "policy": "Minimal, no heavy risers", "cues": [{ "role": "pop", "sound": "pop" }] }
            }))
            .unwrap();
        assert_eq!(style.own_for("quote card").collect::<Vec<_>>(), ["quote"]);
        assert_eq!(style.own_for("map").count(), 0);
        // At most four of its own (KIT-15): the rest are the preset's.
        let own =
            |n: usize| vec![serde_json::json!({ "kind": "quote card", "graphic": "quote" }); n];
        assert!(style
            .patched(&serde_json::json!({ "ownGraphics": own(4) }))
            .is_ok());
        // Saved as written, and an empty part is left out of the file.
        let text = serde_json::to_string(&style).unwrap();
        assert!(text.contains("\"motion\"") && !text.contains("\"references\""));
        assert!(!serde_json::to_string(&Style::default())
            .unwrap()
            .contains("\"ownGraphics\""));
        for bad in [
            serde_json::json!({ "motion": [""] }),
            serde_json::json!({ "rules": ["x".repeat(300)] }),
            serde_json::json!({ "ownGraphics": own(5) }),
            serde_json::json!({ "ownGraphics": [{ "kind": "a", "graphic": "" }] }),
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
