//! The parts a style joins (KIT-1): colours, type and surface, and motion, with the graphics in
//! the library as the fourth. A part reaches a graphic only through a published contract, so
//! any one can be swapped without touching the others or the graphics:
//!
//! - **Colours**: roles, never hex. `--color-ground`, `--color-surface`, `--color-ink`,
//!   `--color-muted`, `--color-line`, `--color-accent`, `--color-accent-2`,
//!   `--color-on-accent`, `--color-good`, `--color-bad`. A palette has a light and a dark set;
//!   a video uses one of them throughout (the project's `colorSet`).
//! - **Type and surface**: `--type-*` (fonts, sizes, weights, tracking, leading, alignment),
//!   `--surface-*` (corners, border, shadow, padding, gaps, margin) and `--ground` (a texture
//!   or wash, from a ground file).
//! - **Motion**: the verbs of `motion.js` (`enter`, `exit`, `reveal`, `emphasize`, `stagger`,
//!   `count`, `draw`, `turn`, `idle`) on one paused GSAP timeline, reading a motion pack's
//!   numbers; `--motion-*` carries the same numbers for CSS and the Web Animations API.
//!
//! Parts are built in (`graphics/parts/`), or the user's in the styles folder:
//! `parts/colours/<name>.json`, `parts/type/<name>/type.json` with its font files beside it,
//! `parts/motion/<name>.json` with an optional `<name>.js` of verbs of its own, and
//! `parts/grounds/<name>.css`.
use super::Fonts;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The colour roles, in the order the contract lists them.
pub const ROLES: [&str; 10] = [
    "ground",
    "surface",
    "ink",
    "muted",
    "line",
    "accent",
    "accent-2",
    "on-accent",
    "good",
    "bad",
];

/// The verbs `motion.js` gives every graphic, and a motion pack may implement its own way.
pub const VERBS: [&str; 9] = [
    "enter",
    "exit",
    "reveal",
    "emphasize",
    "stagger",
    "count",
    "draw",
    "turn",
    "idle",
];

/// How a motion pack brings things in.
pub const ENTRIES: [&str; 4] = ["rise", "fade", "scale", "blur"];

/// The shapes a graphic may lay itself out for.
pub const LAYOUTS: [&str; 3] = ["wide", "tall", "split"];

/// The helper every graphic animated with the verbs loads (`<script src="motion.js">`).
pub const MOTION_JS: &str = include_str!("../../graphics/motion.js");
/// Flat things that look solid (blocks, slabs, tiles, light): a graphic that uses one of its
/// classes gets it in its look.
pub const DEPTH_CSS: &str = include_str!("../../graphics/depth.css");
pub const MOTION_FILE: &str = "motion.js";
/// The script block a render adds with the motion pack's numbers.
pub const MOTION_ID: &str = "aeroedits-motion";

pub const DEFAULT_COLOURS: &str = "app";
pub const DEFAULT_TYPE: &str = "app";
pub const DEFAULT_MOTION: &str = "calm";
pub const DEFAULT_GROUND: &str = "plain";

/// Which of a palette's two sets a video uses.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum ColorSet {
    #[default]
    Light,
    Dark,
}

pub fn is_light(set: &ColorSet) -> bool {
    *set == ColorSet::Light
}

impl ColorSet {
    pub fn as_str(self) -> &'static str {
        match self {
            ColorSet::Light => "light",
            ColorSet::Dark => "dark",
        }
    }

    pub fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "light" => Ok(ColorSet::Light),
            "dark" => Ok(ColorSet::Dark),
            other => Err(format!("A colour set is light or dark, not \"{other}\"")),
        }
    }
}

/// The parts a style names, one of each.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct PartNames {
    /// A palette: `app`, `broadsheet` or one of the user's.
    pub colours: String,
    /// A type and surface: `app`, `bold`, `broadsheet` or one of the user's.
    #[serde(rename = "type")]
    pub type_: String,
    /// A motion pack: `calm`, `snappy`, `firm` or one of the user's.
    pub motion: String,
}

impl Default for PartNames {
    fn default() -> Self {
        Self {
            colours: DEFAULT_COLOURS.into(),
            type_: DEFAULT_TYPE.into(),
            motion: DEFAULT_MOTION.into(),
        }
    }
}

/// One set of colour roles, `#RRGGBB`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub struct Roles {
    /// What everything sits on.
    pub ground: String,
    /// Cards and panels on the ground.
    pub surface: String,
    /// Text and strong marks.
    pub ink: String,
    /// Secondary text: labels, captions under a title.
    pub muted: String,
    /// Hairlines, borders, rules.
    pub line: String,
    /// The one thing that matters in a frame.
    pub accent: String,
    /// A second accent, for a second series or a contrast.
    pub accent_2: String,
    /// Text on the accent.
    pub on_accent: String,
    /// Right, up, kept.
    pub good: String,
    /// Wrong, down, removed.
    pub bad: String,
}

impl Roles {
    /// Every role by its contract name.
    pub fn named(&self) -> [(&'static str, &str); 10] {
        [
            ("ground", &self.ground),
            ("surface", &self.surface),
            ("ink", &self.ink),
            ("muted", &self.muted),
            ("line", &self.line),
            ("accent", &self.accent),
            ("accent-2", &self.accent_2),
            ("on-accent", &self.on_accent),
            ("good", &self.good),
            ("bad", &self.bad),
        ]
    }

    fn named_mut(&mut self) -> [&mut String; 10] {
        [
            &mut self.ground,
            &mut self.surface,
            &mut self.ink,
            &mut self.muted,
            &mut self.line,
            &mut self.accent,
            &mut self.accent_2,
            &mut self.on_accent,
            &mut self.good,
            &mut self.bad,
        ]
    }
}

/// Colours: a palette with a light and a dark set of the same roles.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Palette {
    #[serde(skip)]
    pub name: String,
    pub label: String,
    pub description: String,
    pub light: Roles,
    pub dark: Roles,
}

impl Palette {
    pub fn set(&self, set: ColorSet) -> &Roles {
        match set {
            ColorSet::Light => &self.light,
            ColorSet::Dark => &self.dark,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        short("palette's label", &self.label, 40)?;
        short("palette's description", &self.description, 240)?;
        for (set, roles) in [("light", &self.light), ("dark", &self.dark)] {
            for (role, value) in roles.named() {
                hex(&format!("{set} {role}"), value)?;
            }
        }
        Ok(())
    }

    pub fn normalized(mut self) -> Self {
        for roles in [&mut self.light, &mut self.dark] {
            for value in roles.named_mut() {
                *value = value.trim().to_uppercase();
            }
        }
        self
    }
}

/// Type and surface: fonts, the type scale, corners, borders, shadows, spacing and the ground.
/// Sizes are vmin, tracking em, `shadow` a percent of ink.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct TypePart {
    #[serde(skip)]
    pub name: String,
    pub label: String,
    pub description: String,
    /// Titles, body text and data (labels, numbers, attribution). An empty family is the
    /// system's; a `file` is one beside the part's `type.json`.
    #[serde(skip_serializing_if = "fonts_empty")]
    pub fonts: Fonts,
    pub title: f32,
    pub heading: f32,
    pub text: f32,
    pub label_size: f32,
    pub title_weight: u16,
    pub text_weight: u16,
    pub title_tracking: f32,
    pub label_tracking: f32,
    /// `none` or `uppercase`.
    pub label_case: String,
    pub leading: f32,
    /// `center` or `left`.
    pub align: String,
    pub radius: f32,
    pub radius_small: f32,
    pub border: f32,
    /// How dark a card's shadow is, 0 (none) to 40.
    pub shadow: u8,
    pub pad: f32,
    pub gap: f32,
    /// The frame's side margin, in vw.
    pub margin: f32,
    /// A ground's name: `plain`, `wash`, `dot-grid` or one of the user's.
    pub ground: String,
}

fn fonts_empty(fonts: &Fonts) -> bool {
    fonts.each().into_iter().all(super::Font::is_empty)
}

impl TypePart {
    pub fn validate(&self) -> Result<(), String> {
        short("type's label", &self.label, 40)?;
        short("type's description", &self.description, 240)?;
        for (what, font) in [
            ("title", &self.fonts.title),
            ("body", &self.fonts.body),
            ("data", &self.fonts.data),
            ("marked", &self.fonts.marked),
        ] {
            super::family(what, &font.family)?;
            if let Some(file) = &font.file {
                if !super::store::plain_file(file) || file == TYPE_FILE {
                    return Err(format!("\"{file}\" is not a file beside the type part"));
                }
            }
        }
        for (what, value, lo, hi) in [
            ("title", self.title, 2.0, 30.0),
            ("heading", self.heading, 1.5, 20.0),
            ("text", self.text, 1.5, 12.0),
            ("labelSize", self.label_size, 1.5, 10.0),
            ("titleTracking", self.title_tracking, -0.2, 0.3),
            ("labelTracking", self.label_tracking, -0.2, 0.3),
            ("leading", self.leading, 0.8, 2.0),
            ("radius", self.radius, 0.0, 10.0),
            ("radiusSmall", self.radius_small, 0.0, 10.0),
            ("border", self.border, 0.0, 1.0),
            ("pad", self.pad, 0.0, 10.0),
            ("gap", self.gap, 0.0, 10.0),
            ("margin", self.margin, 0.0, 25.0),
        ] {
            range(&format!("type's {what}"), value, lo, hi)?;
        }
        for (what, weight) in [
            ("titleWeight", self.title_weight),
            ("textWeight", self.text_weight),
        ] {
            if !(100..=900).contains(&weight) {
                return Err(format!("The type's {what} must be 100 to 900"));
            }
        }
        if self.shadow > 40 {
            return Err("The type's shadow must be 0 to 40".into());
        }
        one_of("type's labelCase", &self.label_case, &["none", "uppercase"])?;
        one_of("type's align", &self.align, &["center", "left"])?;
        ground(&self.ground).map(|_| ())
    }
}

/// Motion: the feel every verb takes. Times are ms, distances vmin; eases are GSAP's names,
/// `cssEase` the same curve for CSS and the Web Animations API.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct MotionPack {
    #[serde(skip)]
    pub name: String,
    pub label: String,
    pub description: String,
    pub duration: f32,
    pub out: f32,
    pub stagger: f32,
    pub ease: String,
    pub ease_in: String,
    pub css_ease: String,
    /// `rise`, `fade`, `scale` or `blur`.
    pub entry: String,
    pub distance: f32,
    pub blur: f32,
    /// The scale a `scale` entry starts at (1 is none).
    pub overshoot: f32,
    /// How much `emphasize` grows a thing.
    pub emphasis: f32,
    pub draw: f32,
    pub count: f32,
    pub turn: f32,
    pub turn_deg: f32,
    /// How far `idle` floats a thing (0 holds it still).
    pub idle: f32,
    pub idle_period: f32,
    /// Verbs of its own: a user's `<name>.js` beside its numbers.
    #[serde(skip)]
    pub script: Option<String>,
}

impl MotionPack {
    pub fn validate(&self) -> Result<(), String> {
        short("motion's label", &self.label, 40)?;
        short("motion's description", &self.description, 240)?;
        for (what, value, lo, hi) in [
            ("duration", self.duration, 50.0, 4000.0),
            ("out", self.out, 50.0, 3000.0),
            ("stagger", self.stagger, 0.0, 1000.0),
            ("distance", self.distance, 0.0, 20.0),
            ("blur", self.blur, 0.0, 5.0),
            ("overshoot", self.overshoot, 0.5, 1.0),
            ("emphasis", self.emphasis, 1.0, 1.5),
            ("draw", self.draw, 50.0, 6000.0),
            ("count", self.count, 50.0, 6000.0),
            ("turn", self.turn, 50.0, 6000.0),
            ("turnDeg", self.turn_deg, 0.0, 90.0),
            ("idle", self.idle, 0.0, 5.0),
            ("idlePeriod", self.idle_period, 500.0, 10000.0),
        ] {
            range(&format!("motion's {what}"), value, lo, hi)?;
        }
        gsap_ease("ease", &self.ease)?;
        gsap_ease("easeIn", &self.ease_in)?;
        css_value("motion's cssEase", &self.css_ease)?;
        one_of("motion's entry", &self.entry, &ENTRIES)?;
        if let Some(script) = &self.script {
            if script.len() > MAX_SCRIPT_BYTES || script.contains("</script") {
                return Err(format!(
                    "A motion pack's script is at most {} KB of plain JavaScript",
                    MAX_SCRIPT_BYTES / 1024
                ));
            }
        }
        Ok(())
    }

    /// The numbers `motion.js` reads, with a style's speed and energy applied.
    pub fn numbers(&self, speed: f32, energy: f32) -> serde_json::Value {
        let ms = |v: f32| (v / speed.max(0.1)).round();
        serde_json::json!({
            "name": self.name,
            "duration": ms(self.duration),
            "out": ms(self.out),
            "stagger": ms(self.stagger),
            "ease": self.ease,
            "easeIn": self.ease_in,
            "cssEase": self.css_ease,
            "entry": self.entry,
            "distance": round(self.distance * energy),
            "blur": round(self.blur * energy),
            "overshoot": round(1.0 - (1.0 - self.overshoot) * energy.min(2.0)).max(0.5),
            "emphasis": round(1.0 + (self.emphasis - 1.0) * energy),
            "draw": ms(self.draw),
            "count": ms(self.count),
            "turn": ms(self.turn),
            "turnDeg": round(self.turn_deg * energy.min(1.5)),
            "idle": round(self.idle * energy),
            "idlePeriod": ms(self.idle_period),
        })
    }

    /// The block a render puts in a graphic's head: the numbers, then the pack's own verbs.
    pub fn script_block(&self, speed: f32, energy: f32) -> String {
        let mut js = format!(
            "window.__aeroMotion = {};\nwindow.__aeroMotionVerbs = window.__aeroMotionVerbs || {{}};\n",
            self.numbers(speed, energy)
        );
        if let Some(own) = &self.script {
            js.push_str(own);
            js.push('\n');
        }
        js
    }
}

/// A ground: a texture or wash behind a graphic, as a CSS `background` value that may use the
/// colour roles. A graphic draws it with `background: var(--ground); background-color:
/// var(--color-ground)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Ground {
    pub name: String,
    pub css: String,
}

/// The parts a style joins, read: what a render and the captions take.
#[derive(Clone, Debug, PartialEq)]
pub struct Kit {
    pub colours: Palette,
    pub type_: TypePart,
    pub motion: MotionPack,
    pub ground: Ground,
}

impl Kit {
    /// The kit of `names`; a part that is missing (deleted, renamed) takes the default's.
    pub fn of(names: &PartNames) -> Kit {
        let type_ = type_part(&names.type_)
            .unwrap_or_else(|_| builtin_type(DEFAULT_TYPE).expect("built in"));
        let ground = ground(&type_.ground)
            .unwrap_or_else(|_| ground(DEFAULT_GROUND).expect("the plain ground is built in"));
        Kit {
            colours: palette(&names.colours)
                .unwrap_or_else(|_| palette(DEFAULT_COLOURS).expect("built in")),
            type_,
            motion: motion(&names.motion)
                .unwrap_or_else(|_| builtin_motion(DEFAULT_MOTION).expect("built in")),
            ground,
        }
    }

    /// The folder the type part's font files are in (none for a built-in).
    pub fn type_folder(&self) -> Option<PathBuf> {
        type_folder(&self.type_.name)
    }

    /// A font's CSS stack: its family, then the system's.
    pub fn stack(family: &str, mono: bool) -> String {
        let system = if mono { SYSTEM_MONO } else { SYSTEM_SANS };
        match family.trim() {
            "" => system.to_string(),
            family => format!("\"{family}\", {system}"),
        }
    }

    /// The three font stacks: title, body (the title's when empty), data (the body's).
    pub fn font_stacks(&self) -> [String; 3] {
        let f = &self.type_.fonts;
        let title = Self::stack(&f.title.family, false);
        let body = if f.body.family.trim().is_empty() {
            title.clone()
        } else {
            Self::stack(&f.body.family, false)
        };
        let data = if f.data.family.trim().is_empty() {
            body.clone()
        } else {
            Self::stack(&f.data.family, true)
        };
        [title, body, data]
    }

    /// The font stack of a title's marked word, when the type part gives it a font of its own.
    pub fn marked_stack(&self) -> Option<String> {
        let marked = &self.type_.fonts.marked.family;
        (!marked.trim().is_empty())
            .then(|| format!("\"{}\", {}", marked.trim(), self.font_stacks()[0]))
    }
}

/// A marked word in a slanted serif is drawn this much bigger than its title, so it looks as
/// big as the sans beside it.
pub const MARKED_SIZE: f32 = 1.12;

/// Each system's own sans: San Francisco on a Mac, Segoe UI on Windows. Only families
/// HyperFrames resolves by itself, or its check stops the render ("SF Pro Display" and
/// "Segoe UI Variable Display" are not among them, nor "Cascadia Mono").
const SYSTEM_SANS: &str = "-apple-system, BlinkMacSystemFont, \"Segoe UI\", system-ui, sans-serif";
const SYSTEM_MONO: &str = "ui-monospace, \"SF Mono\", Consolas, monospace";
const MAX_SCRIPT_BYTES: usize = 64 * 1024;
const MAX_PARTS: usize = 200;
pub const TYPE_FILE: &str = "type.json";

fn round(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

fn short(what: &str, value: &str, max: usize) -> Result<(), String> {
    if value.chars().count() > max {
        Err(format!("The {what} must be at most {max} characters"))
    } else {
        Ok(())
    }
}

fn hex(what: &str, value: &str) -> Result<(), String> {
    let digits = value.trim().strip_prefix('#').unwrap_or("");
    if digits.len() == 6 && digits.chars().all(|c| c.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(format!(
            "The palette's {what} must be like #0F172A, not \"{value}\""
        ))
    }
}

fn range(what: &str, value: f32, lo: f32, hi: f32) -> Result<(), String> {
    if value.is_finite() && (lo..=hi).contains(&value) {
        Ok(())
    } else {
        Err(format!("The {what} must be {lo} to {hi}"))
    }
}

fn one_of(what: &str, value: &str, allowed: &[&str]) -> Result<(), String> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(format!(
            "The {what} is one of {}, not \"{value}\"",
            allowed.join(", ")
        ))
    }
}

/// A plain CSS value: nothing that ends a declaration or a block.
fn css_value(what: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty()
        || value.chars().count() > 400
        || value.contains([';', '{', '}', '<', '>', '"', '\\', '@'])
    {
        Err(format!("\"{value}\" is not a value for the {what}"))
    } else {
        Ok(())
    }
}

/// A GSAP ease by name: `expo.out`, `back.out(1.6)`, `none`.
fn gsap_ease(what: &str, value: &str) -> Result<(), String> {
    let (name, args) = match value.split_once('(') {
        Some((name, rest)) => (name, rest.strip_suffix(')').unwrap_or("x")),
        None => (value, ""),
    };
    let (family, kind) = name.split_once('.').unwrap_or((name, ""));
    let name_ok = GSAP_EASES.contains(&family) && ["", "in", "out", "inOut"].contains(&kind);
    let args_ok = args
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | ' ' | '-'));
    if name_ok && args_ok {
        Ok(())
    } else {
        Err(format!(
            "The motion's {what} is a GSAP ease like expo.out or back.out(1.6), not \"{value}\""
        ))
    }
}

/// GSAP's ease families.
const GSAP_EASES: [&str; 17] = [
    "none", "linear", "power0", "power1", "power2", "power3", "power4", "quad", "cubic", "quart",
    "quint", "strong", "back", "bounce", "circ", "expo", "sine",
];

/// A part's name is also a file or folder name.
pub fn check_name(name: &str) -> Result<(), String> {
    super::store::check_folder_name(name, "part")
}

// ---- Built-in parts, from `graphics/parts/`. ----

macro_rules! files {
    ($dir:literal: $($name:literal),*) => {
        &[$(($name, include_str!(concat!("../../graphics/parts/", $dir, "/", $name)))),*]
    };
}

static BUILTIN_COLOURS: &[(&str, &str)] = files!("colours": "app.json", "broadsheet.json", "slate.json", "gta6.json",
        "afterglow-green.json", "afterglow-orange.json",
        "workbench.json");
static BUILTIN_TYPE: &[(&str, &str)] =
    files!("type": "app.json", "bold.json", "broadsheet.json", "afterglow.json", "workbench.json");
static BUILTIN_MOTION: &[(&str, &str)] =
    files!("motion": "calm.json", "snappy.json", "firm.json", "kinetic.json", "ember.json");
static BUILTIN_GROUNDS: &[(&str, &str)] = files!("grounds": "plain.css", "wash.css", "dot-grid.css", "glow.css", "afterglow.css", "squares.css");

fn builtin_file(files: &[(&str, &'static str)], name: &str, ext: &str) -> Option<&'static str> {
    let wanted = format!("{}.{ext}", name.trim().to_ascii_lowercase());
    files.iter().find(|(f, _)| *f == wanted).map(|(_, t)| *t)
}

fn builtin_names(files: &[(&str, &str)]) -> Vec<String> {
    files
        .iter()
        .map(|(f, _)| f.rsplit_once('.').map_or(*f, |(n, _)| n).to_string())
        .collect()
}

fn builtin_type(name: &str) -> Option<TypePart> {
    let text = builtin_file(BUILTIN_TYPE, name, "json")?;
    let mut part: TypePart = serde_json::from_str(text).ok()?;
    part.name = name.trim().to_ascii_lowercase();
    Some(part)
}

fn builtin_motion(name: &str) -> Option<MotionPack> {
    let text = builtin_file(BUILTIN_MOTION, name, "json")?;
    let mut pack: MotionPack = serde_json::from_str(text).ok()?;
    pack.name = name.trim().to_ascii_lowercase();
    Some(pack)
}

// ---- The user's parts, in the styles folder. ----

/// The kinds of part, as the folders they live in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Colours,
    Type,
    Motion,
    Ground,
}

impl Kind {
    pub fn parse(value: &str) -> Result<Kind, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "colours" | "colors" | "palette" => Ok(Kind::Colours),
            "type" => Ok(Kind::Type),
            "motion" => Ok(Kind::Motion),
            "ground" | "grounds" => Ok(Kind::Ground),
            other => Err(format!(
                "A part is colours, type, motion or ground, not \"{other}\""
            )),
        }
    }

    fn folder(self) -> &'static str {
        match self {
            Kind::Colours => "colours",
            Kind::Type => "type",
            Kind::Motion => "motion",
            Kind::Ground => "grounds",
        }
    }

    fn builtins(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Kind::Colours => BUILTIN_COLOURS,
            Kind::Type => BUILTIN_TYPE,
            Kind::Motion => BUILTIN_MOTION,
            Kind::Ground => BUILTIN_GROUNDS,
        }
    }
}

/// The user's parts folder for `kind`.
pub fn dir(kind: Kind) -> PathBuf {
    super::store::dir().join("parts").join(kind.folder())
}

pub fn is_builtin(kind: Kind, name: &str) -> bool {
    builtin_names(kind.builtins())
        .iter()
        .any(|n| n.eq_ignore_ascii_case(name.trim()))
}

/// The file a user's part of `kind` is read from.
fn file_of(kind: Kind, name: &str) -> PathBuf {
    let dir = dir(kind);
    match kind {
        Kind::Colours | Kind::Motion => dir.join(format!("{name}.json")),
        Kind::Type => dir.join(name).join(TYPE_FILE),
        Kind::Ground => dir.join(format!("{name}.css")),
    }
}

/// The folder of a user's type part, where its font files are (none for a built-in).
pub fn type_folder(name: &str) -> Option<PathBuf> {
    (!name.is_empty() && !is_builtin(Kind::Type, name)).then(|| dir(Kind::Type).join(name))
}

/// A file's text, read again only when the file changed, so drawing a frame can ask for it.
fn read_cached(path: &Path) -> Option<String> {
    type Cache = BTreeMap<PathBuf, (std::time::SystemTime, String)>;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let modified = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    let cache = CACHE.get_or_init(Default::default);
    if let Some((when, text)) = cache.lock().ok().and_then(|c| c.get(path).cloned()) {
        if when == modified {
            return Some(text);
        }
    }
    let text = std::fs::read_to_string(path).ok()?;
    if let Ok(mut cache) = cache.lock() {
        cache.insert(path.to_path_buf(), (modified, text.clone()));
    }
    Some(text)
}

fn user_text(kind: Kind, name: &str) -> Result<String, String> {
    check_name(name.trim()).map_err(|_| no_part(kind, name))?;
    read_cached(&file_of(kind, name.trim())).ok_or_else(|| no_part(kind, name))
}

fn no_part(kind: Kind, name: &str) -> String {
    format!(
        "There is no {} part \"{name}\" (there are: {})",
        kind.folder(),
        names(kind).join(", ")
    )
}

/// Palette `name`.
pub fn palette(name: &str) -> Result<Palette, String> {
    let text = match builtin_file(BUILTIN_COLOURS, name, "json") {
        Some(text) => text.to_string(),
        None => user_text(Kind::Colours, name)?,
    };
    let mut part: Palette =
        serde_json::from_str(&text).map_err(|e| format!("Palette \"{name}\": {e}"))?;
    part.name = name.trim().to_string();
    part.validate()
        .map_err(|e| format!("Palette \"{name}\": {e}"))?;
    Ok(part.normalized())
}

/// Type and surface `name`.
pub fn type_part(name: &str) -> Result<TypePart, String> {
    let mut part = match builtin_type(name) {
        Some(part) => part,
        None => {
            let text = user_text(Kind::Type, name)?;
            let mut part: TypePart =
                serde_json::from_str(&text).map_err(|e| format!("Type \"{name}\": {e}"))?;
            part.name = name.trim().to_string();
            part
        }
    };
    part.fonts.title.family = part.fonts.title.family.trim().into();
    part.fonts.body.family = part.fonts.body.family.trim().into();
    part.fonts.data.family = part.fonts.data.family.trim().into();
    part.fonts.marked.family = part.fonts.marked.family.trim().into();
    part.validate()
        .map_err(|e| format!("Type \"{name}\": {e}"))?;
    Ok(part)
}

/// Motion pack `name`, with its own verbs when it has a script.
pub fn motion(name: &str) -> Result<MotionPack, String> {
    let mut pack = match builtin_motion(name) {
        Some(pack) => pack,
        None => {
            let text = user_text(Kind::Motion, name)?;
            let mut pack: MotionPack =
                serde_json::from_str(&text).map_err(|e| format!("Motion \"{name}\": {e}"))?;
            pack.name = name.trim().to_string();
            pack.script = read_cached(&dir(Kind::Motion).join(format!("{}.js", name.trim())));
            pack
        }
    };
    if pack.label.is_empty() {
        pack.label = pack.name.clone();
    }
    pack.validate()
        .map_err(|e| format!("Motion \"{name}\": {e}"))?;
    Ok(pack)
}

/// Ground `name`.
pub fn ground(name: &str) -> Result<Ground, String> {
    let css = match builtin_file(BUILTIN_GROUNDS, name, "css") {
        Some(text) => text.to_string(),
        None => user_text(Kind::Ground, name)?,
    };
    let css = css.trim().to_string();
    css_value("ground", &css).map_err(|e| format!("Ground \"{name}\": {e}"))?;
    Ok(Ground {
        name: name.trim().to_string(),
        css,
    })
}

/// Every part of `kind` by name: the built-ins, then the user's.
pub fn names(kind: Kind) -> Vec<String> {
    let mut out = builtin_names(kind.builtins());
    let dir = dir(kind);
    let mut own: Vec<String> = match kind {
        Kind::Type => super::store::folders_with(&dir, TYPE_FILE),
        _ => {
            let ext = match kind {
                Kind::Ground => "css",
                _ => "json",
            };
            std::fs::read_dir(&dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter_map(|e| {
                    let path = e.path();
                    (path.extension().is_some_and(|x| x == ext))
                        .then(|| path.file_stem()?.to_str().map(str::to_string))
                        .flatten()
                })
                .collect()
        }
    };
    own.retain(|n| check_name(n).is_ok() && !is_builtin(kind, n));
    own.sort_by_key(|n| n.to_lowercase());
    out.extend(own);
    out
}

/// A part as the editor or an agent saves it: its JSON (or, for a ground, its CSS value), and
/// for a motion pack the verbs of its own.
#[derive(Clone, Debug, Default, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PartInput {
    /// colours, type, motion or ground.
    pub kind: String,
    pub name: String,
    /// The part: a palette, a type and surface or a motion pack as JSON; a ground's CSS value
    /// as a string.
    pub part: serde_json::Value,
    /// A motion pack's own verbs (JavaScript setting `__aeroMotionVerbs.<verb>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
}

/// Saves one of the user's parts (new or changed); a built-in is never changed. A type part's
/// font files are each the part's own file (kept) or a full path (copied in).
pub fn save(input: &PartInput) -> Result<String, String> {
    let kind = Kind::parse(&input.kind)?;
    let name = input.name.trim();
    check_name(name)?;
    if is_builtin(kind, name) {
        return Err(format!(
            "\"{name}\" is a built-in part: save it under a name of your own"
        ));
    }
    let existing = names(kind);
    if !existing.iter().any(|n| n.eq_ignore_ascii_case(name))
        && existing.len() >= MAX_PARTS + kind.builtins().len()
    {
        return Err(format!("Keep at most {MAX_PARTS} {} parts", kind.folder()));
    }
    let dir = dir(kind);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // Whole or not at all: a reader never sees half a part.
    let write = |path: &Path, text: &str| {
        crate::files::write_atomic(path, text.as_bytes())
            .map_err(|e| format!("{}: {e}", path.display()))
    };
    match kind {
        Kind::Colours => {
            let mut part: Palette = serde_json::from_value(input.part.clone())
                .map_err(|e| format!("Not a palette: {e}"))?;
            part = part.normalized();
            part.validate()?;
            write(&file_of(kind, name), &pretty(&part))?;
        }
        Kind::Motion => {
            let mut pack: MotionPack = serde_json::from_value(input.part.clone())
                .map_err(|e| format!("Not a motion pack: {e}"))?;
            pack.script = input.script.clone().filter(|s| !s.trim().is_empty());
            pack.validate()?;
            write(&file_of(kind, name), &pretty(&pack))?;
            let js = dir.join(format!("{name}.js"));
            match &pack.script {
                Some(script) => write(&js, script)?,
                None => {
                    let _ = std::fs::remove_file(&js);
                }
            }
        }
        Kind::Ground => {
            let css = input
                .part
                .as_str()
                .ok_or("A ground is its CSS background value, as a string")?
                .trim()
                .to_string();
            css_value("ground", &css)?;
            write(&file_of(kind, name), &format!("{css}\n"))?;
        }
        Kind::Type => {
            let mut part: TypePart = serde_json::from_value(input.part.clone())
                .map_err(|e| format!("Not a type part: {e}"))?;
            let folder = dir.join(name);
            std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            let fonts = &mut part.fonts;
            for (stem, font) in [
                ("title-font", &mut fonts.title),
                ("body-font", &mut fonts.body),
                ("data-font", &mut fonts.data),
                ("marked-font", &mut fonts.marked),
            ] {
                font.file = super::store::take_part_file(font.file.as_deref(), &folder, stem)?;
            }
            part.validate()?;
            write(&folder.join(TYPE_FILE), &pretty(&part))?;
        }
    }
    crate::graphics::render::sources_changed();
    Ok(name.to_string())
}

fn pretty<T: Serialize>(value: &T) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}

/// What the editor and agents see of the parts.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartsView {
    pub colours: Vec<PartView<Palette>>,
    #[serde(rename = "type")]
    pub type_: Vec<PartView<TypePart>>,
    pub motion: Vec<PartView<MotionPack>>,
    pub grounds: Vec<String>,
    pub roles: [&'static str; 10],
    pub verbs: [&'static str; 9],
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartView<T> {
    pub name: String,
    pub builtin: bool,
    pub part: T,
}

pub fn view() -> PartsView {
    fn all<T>(kind: Kind, read: fn(&str) -> Result<T, String>) -> Vec<PartView<T>> {
        names(kind)
            .into_iter()
            .filter_map(|name| {
                let part = read(&name).ok()?;
                Some(PartView {
                    builtin: is_builtin(kind, &name),
                    name,
                    part,
                })
            })
            .collect()
    }
    PartsView {
        colours: all(Kind::Colours, palette),
        type_: all(Kind::Type, type_part),
        motion: all(Kind::Motion, motion),
        grounds: names(Kind::Ground),
        roles: ROLES,
        verbs: VERBS,
    }
}

/// The contract's custom properties for `kit` in colour set `set`, with a style's tuning: the
/// roles, the type and surface tokens, the ground and the motion numbers.
pub fn contract(kit: &Kit, set: ColorSet, values: &BTreeMap<&'static str, String>) -> String {
    let mut css = String::new();
    // A graphic's own role (`color-accent` in `values`) over the palette's.
    for (role, value) in kit.colours.set(set).named() {
        let own = values.get(format!("color-{role}").as_str());
        css.push_str(&format!(
            "  --color-{role}: {};\n",
            own.map_or(value, String::as_str)
        ));
    }
    let [title, body, data] = kit.font_stacks();
    let t = &kit.type_;
    let get = |name: &str| values.get(name).cloned().unwrap_or_default();
    for (name, value) in [
        ("type-font-title", title),
        ("type-font-body", body),
        ("type-font-data", data),
        ("type-title", get("title")),
        ("type-heading", get("heading")),
        ("type-text", get("body")),
        ("type-label", get("label")),
        ("type-title-weight", get("title-weight")),
        ("type-text-weight", t.text_weight.to_string()),
        ("type-title-tracking", get("title-tracking")),
        ("type-label-tracking", get("label-tracking")),
        ("type-label-case", get("label-case")),
        ("type-leading", get("leading")),
        ("type-align", get("align")),
        ("surface-radius", get("radius")),
        ("surface-radius-small", get("radius-small")),
        ("surface-border", get("border")),
        ("surface-pad", get("pad")),
        ("surface-gap", get("gap")),
        ("surface-margin", get("margin")),
        (
            "surface-shadow",
            format!(
                "0 1vmin 3vmin color-mix(in srgb, var(--color-ink) {}, transparent)",
                get("shadow-mix")
            ),
        ),
        ("ground", kit.ground.css.clone()),
        ("motion-duration", get("duration")),
        ("motion-out", get("out")),
        ("motion-stagger", get("stagger")),
        ("motion-ease", get("ease")),
        ("motion-gsap-ease", get("gsap-ease")),
        ("motion-entry", get("entry")),
        ("motion-distance", get("distance")),
    ] {
        css.push_str(&format!("  --{name}: {value};\n"));
    }
    // A title's one marked word in a font of its own, in the second accent; without one the
    // word keeps the title's font and takes the accent (each graphic's own fallback).
    if let Some(marked) = kit.marked_stack() {
        css.push_str(&format!(
            "  --type-font-marked: {marked};\n  --type-marked-weight: 400;\n  \
             --type-marked-size: {MARKED_SIZE}em;\n  --color-marked: var(--color-accent-2);\n"
        ));
    }
    // A ground that shows how far along the video is: a middling value until a clip gives its
    // own (`graphics::place`). It is the light, so graphics add none in the corners.
    if kit.ground.css.contains("--progress") {
        css.push_str("  --progress: 0.6;\n  --corner-light: 0%;\n");
    }
    css
}

/// `html` with the motion pack's block in its head, before the graphic's own scripts run.
pub fn inject_motion(html: &str, block: &str) -> String {
    let script = format!("<script id=\"{MOTION_ID}\">\n{block}</script>\n");
    let lower = html.to_ascii_lowercase();
    // Before the first script, so `motion.js` and the graphic's code see the numbers.
    let at = lower
        .find("<script")
        .filter(|at| lower.find("</head>").is_none_or(|head| *at < head))
        .or_else(|| lower.find("</head>"));
    match at {
        Some(at) => format!("{}{script}{}", &html[..at], &html[at..]),
        None => format!("{script}{html}"),
    }
}

/// Puts `motion.js` beside a staged graphic that loads it.
pub fn stage_motion(stage: &Path) -> Result<(), String> {
    let entry = stage.join(crate::graphics::ENTRY);
    let Ok(html) = std::fs::read_to_string(&entry) else {
        return Ok(());
    };
    if loads_motion(&html) && !stage.join(MOTION_FILE).is_file() {
        std::fs::write(stage.join(MOTION_FILE), MOTION_JS).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// The verbs a composition that loads `motion.js` calls (`m.enter(`, `.stagger(`...).
pub fn verbs_in(html: &str) -> Vec<&'static str> {
    if !loads_motion(html) {
        return Vec::new();
    }
    let code = without_comments(html);
    VERBS
        .iter()
        .copied()
        .filter(|verb| code.contains(&format!(".{verb}(")))
        .collect()
}

/// `text` without its `<!-- -->`, `/* */` and `//` line comments (a usage note in one names
/// verbs the graphic doesn't call).
fn without_comments(text: &str) -> String {
    let mut out = text.to_string();
    for (open, close) in [("<!--", "-->"), ("/*", "*/")] {
        while let Some(at) = out.find(open) {
            let end = out[at..]
                .find(close)
                .map_or(out.len(), |e| at + e + close.len());
            out.replace_range(at..end, " ");
        }
    }
    out.lines()
        .map(|line| match line.find("//") {
            Some(at) if line[..at].chars().last().is_none_or(char::is_whitespace) => &line[..at],
            _ => line,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Whether a composition loads the verbs.
pub fn loads_motion(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("src=\"motion.js\"") || lower.contains("src='motion.js'")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtin_parts_are_valid_and_listed() {
        for name in names(Kind::Colours) {
            let p = palette(&name).unwrap();
            assert_eq!(p.clone().normalized(), p, "{name}");
        }
        for name in names(Kind::Type) {
            type_part(&name).unwrap();
        }
        for name in names(Kind::Motion) {
            motion(&name).unwrap();
        }
        for name in names(Kind::Ground) {
            ground(&name).unwrap();
        }
        assert_eq!(names(Kind::Colours)[..2], ["app", "broadsheet"]);
        assert_eq!(names(Kind::Motion)[..3], ["calm", "snappy", "firm"]);
        assert!(palette("neon")
            .unwrap_err()
            .contains("there are: app, broadsheet"));
    }

    #[test]
    fn every_palette_has_every_role_in_both_sets() {
        let p = palette("app").unwrap();
        assert_eq!(p.set(ColorSet::Light).ink, "#1D1D1F");
        assert_eq!(p.set(ColorSet::Dark).ground, "#111114");
        let names: Vec<&str> = p.light.named().iter().map(|(n, _)| *n).collect();
        assert_eq!(names, ROLES);
        let mut bad = p.clone();
        bad.dark.good = "green".into();
        assert!(bad.validate().unwrap_err().contains("dark good"));
        // A role left out is refused, not guessed.
        let missing = serde_json::json!({ "light": { "ink": "#000000" } });
        let read: Palette = serde_json::from_value(missing).unwrap_or_default();
        assert!(read.validate().is_err());
    }

    #[test]
    fn the_motion_numbers_take_the_styles_speed_and_energy() {
        let calm = motion("calm").unwrap();
        let n = calm.numbers(1.0, 1.0);
        assert_eq!(n["duration"], 700.0);
        assert_eq!(n["ease"], "expo.out");
        assert_eq!(n["entry"], "rise");
        let fast = calm.numbers(2.0, 0.0);
        assert_eq!(fast["duration"], 350.0);
        assert_eq!(fast["distance"], 0.0);
        assert_eq!(fast["emphasis"], 1.0);
        let block = calm.script_block(1.0, 1.0);
        assert!(block.starts_with("window.__aeroMotion = {"));
        assert!(block.contains("__aeroMotionVerbs"));
    }

    #[test]
    fn eases_and_values_that_could_break_out_are_refused() {
        let mut pack = motion("calm").unwrap();
        assert!(pack.validate().is_ok());
        pack.ease = "back.out(1.6)".into();
        assert!(pack.validate().is_ok());
        for bad in ["expo.out; }", "alert(1)", "x)", "expo.sideways"] {
            pack.ease = bad.into();
            assert!(pack.validate().is_err(), "{bad}");
        }
        pack.ease = "expo.out".into();
        pack.css_ease = "linear; } body { display: none".into();
        assert!(pack.validate().is_err());
        pack.css_ease = "linear".into();
        pack.script = Some("</script><script>".into());
        assert!(pack.validate().is_err());
        assert!(css_value("ground", "url(\"x\")").is_err());
    }

    #[test]
    fn the_contract_names_every_role_and_token() {
        let kit = Kit::of(&PartNames::default());
        let values = crate::graphics::look::Look::default().values(&kit);
        let css = contract(&kit, ColorSet::Light, &values);
        for role in ROLES {
            assert!(css.contains(&format!("--color-{role}: #")), "{role}");
        }
        assert!(css.contains("--color-ground: #FFFFFF;"));
        assert!(css.contains("--type-title: 8vmin;"));
        assert!(css.contains("--surface-radius: 2.6vmin;"));
        assert!(css.contains("--ground: radial-gradient("), "{css}");
        assert!(css.contains("--motion-gsap-ease: expo.out;"));
        let dark = contract(&kit, ColorSet::Dark, &values);
        assert!(dark.contains("--color-ground: #111114;"));
    }

    #[test]
    fn the_motion_block_goes_before_the_first_script() {
        let html = "<html><head><script src=\"gsap.min.js\"></script><script src=\"motion.js\"></script></head><body><script>go()</script></body></html>";
        let out = inject_motion(html, "window.__aeroMotion = {};\n");
        assert!(out.find(MOTION_ID).unwrap() < out.find("gsap.min.js").unwrap());
        let none = inject_motion(
            "<html><head></head><body><script>go()</script></body></html>",
            "x",
        );
        assert!(none.find(MOTION_ID).unwrap() < none.find("</head>").unwrap());
        assert!(loads_motion(html) && !loads_motion("<script src=\"gsap.min.js\">"));
    }

    #[test]
    fn a_users_parts_are_saved_read_and_listed_and_builtins_kept() {
        let mut light = palette("app").unwrap();
        light.light.accent = "#ff5500".into();
        let input = |kind: &str, name: &str, part: serde_json::Value| PartInput {
            kind: kind.into(),
            name: name.into(),
            part,
            script: None,
        };
        save(&input(
            "colours",
            "Ember",
            serde_json::to_value(&light).unwrap(),
        ))
        .unwrap();
        assert_eq!(palette("Ember").unwrap().light.accent, "#FF5500");
        assert!(names(Kind::Colours).contains(&"Ember".to_string()));
        assert!(save(&input(
            "colours",
            "app",
            serde_json::to_value(&light).unwrap()
        ))
        .unwrap_err()
        .contains("built-in"));
        let mut pack = motion("snappy").unwrap();
        pack.duration = 300.0;
        let mut with_script = input("motion", "Zip", serde_json::to_value(&pack).unwrap());
        with_script.script = Some("__aeroMotionVerbs.enter = (tl, t, at) => at;".into());
        save(&with_script).unwrap();
        let zip = motion("Zip").unwrap();
        assert_eq!(zip.duration, 300.0);
        assert!(zip
            .script_block(1.0, 1.0)
            .contains("__aeroMotionVerbs.enter"));
        save(&input(
            "ground",
            "Lines",
            serde_json::json!(
                "repeating-linear-gradient(0deg, var(--color-line) 0 1px, transparent 1px 4vmin)"
            ),
        ))
        .unwrap();
        assert!(ground("Lines").unwrap().css.contains("var(--color-line)"));
        let mut part = type_part("app").unwrap();
        part.ground = "Lines".into();
        part.fonts.title.family = "Mine Sans".into();
        let font = tempfile::NamedTempFile::with_suffix(".woff2").unwrap();
        std::fs::write(font.path(), b"font").unwrap();
        part.fonts.title.file = Some(font.path().display().to_string());
        save(&input("type", "Mine", serde_json::to_value(&part).unwrap())).unwrap();
        let mine = type_part("Mine").unwrap();
        assert_eq!(mine.fonts.title.file.as_deref(), Some("title-font.woff2"));
        assert!(type_folder("Mine")
            .unwrap()
            .join("title-font.woff2")
            .is_file());
        // Saved again with its own file name, the file is kept.
        save(&input("type", "Mine", serde_json::to_value(&mine).unwrap())).unwrap();
        assert!(type_folder("Mine")
            .unwrap()
            .join("title-font.woff2")
            .is_file());
        let kit = Kit::of(&PartNames {
            colours: "Ember".into(),
            type_: "Mine".into(),
            motion: "Zip".into(),
        });
        assert_eq!(kit.ground.name, "Lines");
        assert!(kit.font_stacks()[0].starts_with("\"Mine Sans\""));
        // A part that is gone takes the default's.
        let gone = Kit::of(&PartNames {
            colours: "Nope".into(),
            ..PartNames::default()
        });
        assert_eq!(gone.colours.name, "app");
    }
}
