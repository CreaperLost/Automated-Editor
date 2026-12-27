//! Presets: what the app and the agent do for one kind of video. A preset holds the edit's
//! behaviour settings (canvas, captions behaviour, zooms, sound, layouts and how they are
//! picked), the defaults a new short takes, the choices the agent's method asks about (cleanup
//! depth and passes, graphics, export), the style a new project wears, and the method itself:
//! the agent's steps (`method.md`) and the user's own rules (`rules.md`).
//!
//! Presets are kept by the app: built-in ones in code (Tutorial, Gaming, Shorts, Clips) and the user's in
//! `<config>/AeroEdits/presets/<name>/` (`preset.json`, `method.md`, `rules.md`). A project names
//! one preset (and one for its shorts) and stores only what it changed from it ([`stored`]): a
//! value the project never changed follows the preset, also when the preset changes later.
//!
//! A saved workflow (AUTO-3) is a preset the user approved on a real edit: the same settings,
//! choices, method and rules, with its exceptions, its checks before export and where it was
//! approved. Each change to a preset of the user's is a new version that can be restored.
pub mod scenes;
pub mod settings;
pub mod store;
pub mod workflow;

use crate::project::revision::EditDocument;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::Path;

/// The preset a new project follows, and the one a missing preset falls back to.
pub const DEFAULT: &str = "Tutorial";
/// The preset for story gameplay walkthroughs (GAM-3).
pub const GAMING: &str = "Gaming";
/// The preset for GTA 6 gaming videos (myths first): Gaming cut tighter, with the GTA 6 style's
/// graphics and a pace check.
pub const GTA6: &str = "GTA 6";
/// The preset a project's shorts (made from a take) follow unless it picks another.
pub const SHORTS: &str = "Shorts";
/// The preset a project's clips (cut from the video) follow unless it picks another.
pub const CLIPS: &str = "Clips";
/// The presets a faceless production follows (FCL-3).
pub const FACELESS_LONG: &str = "Faceless long";
pub const FACELESS_SHORT: &str = "Faceless short";
/// The stickman genre (GEN-5): a made-up story acted by the stickman shot maker.
pub const STICKMAN_LONG: &str = "Stickman long";
pub const STICKMAN_SHORT: &str = "Stickman short";

/// The parts of the edit document a preset sets, by their names in it. Everything else (media,
/// the edit, chapters, shorts, graphics...) is the project's own.
pub const KEYS: [&str; 7] = [
    "layout",
    "captions",
    "zoomSettings",
    "audio",
    "layouts",
    "cleanup",
    "export",
];

/// Values in those parts that are always the project's own: they are never saved into a
/// preset (they name this project's files, clips and stretches).
const OWN: [(&str, &str); 6] = [
    ("layout", "wallpaperAsset"),
    ("layout", "cameraClips"),
    ("layout", "windowCropOff"),
    ("captions", "trackId"),
    ("layouts", "sections"),
    ("audio", "tracks"),
];

/// What `preset.json` holds. Every part may be left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Preset {
    /// Its folder's name (or the built-in's).
    #[serde(skip)]
    pub name: String,
    /// One line on what kind of video it is for.
    pub description: String,
    /// The style a project made with it wears.
    pub style: String,
    /// Edit settings, by part of the edit document (`layout`, `captions`, `zoomSettings`,
    /// `audio`, `layouts`, `cleanup`, `export`), only the fields that differ from the app's
    /// defaults.
    #[schemars(with = "Map<String, Value>")]
    pub values: Map<String, Value>,
    /// What a new short of a project whose shorts follow this preset starts with (fields of a
    /// short's look: captions, captionSpot, captionMaxWords, screenZoom, followZooms, pushIns...).
    #[schemars(with = "Map<String, Value>")]
    pub short: Map<String, Value>,
    /// The choices the method asks about (cleanup passes and depth, graphics, export), in the
    /// shape the method gives: the agent reads and saves them here.
    #[schemars(with = "Map<String, Value>")]
    pub choices: Map<String, Value>,
    /// Its scene types (KIT-15): which graphics the genre uses and what in the words calls for
    /// each. Their look is the style's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub kinds: Vec<scenes::GraphicKind>,
    /// What each kind of the video's parts gets from the `parts` list (AUTO-4).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<crate::parts::PartGets>,
    /// How the video they were read from uses them (KIT-13).
    #[serde(skip_serializing_if = "scenes::Playbook::is_empty")]
    pub playbook: scenes::Playbook,
    /// A faceless genre's part (GEN-1): story, script kind, voices, shot makers, pace. A
    /// production made with the preset runs the stages it picks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub faceless: Option<crate::faceless::genre::Genre>,
    /// The agent's steps for this kind of video (Markdown, `method.md`).
    #[serde(skip)]
    pub method: String,
    /// The user's own rules for this kind of video (Markdown, `rules.md`).
    #[serde(skip)]
    pub rules: String,
    /// Which save of it this is; the store counts them (built-ins have none).
    #[serde(skip_serializing_if = "is_zero")]
    pub version: u32,
    /// When this save was made.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub saved_at: String,
    /// When the usual steps don't apply, one each ("a take under a minute gets no chapters").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<String>,
    /// What must hold before export, one each ("the intro is under 20 s").
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<String>,
    /// The edit the user approved it on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved: Option<workflow::Approved>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The choices the tutorial method starts from: the gap pass is the jump cut, the audio
/// silence pass an option.
fn tutorial_choices() -> Map<String, Value> {
    serde_json::json!({
        "review": "fast",
        "mouthNoises": { "apply": true, "preset": "balanced" },
        "gaps": { "apply": true, "preset": "balanced" },
        "silence": { "apply": false, "preset": "balanced", "microphones": "all" },
        "fillers": { "apply": true },
        "zooms": { "apply": true, "settings": { "minHoldMs": 5000, "mergeGapMs": 5000, "clickScale": 1.6 } },
        "graphics": { "apply": false, "perMinute": 1, "fullScreenShare": 0.25 },
        "export": { "resolution": "1080p", "quality": "high" }
    })
    .as_object()
    .cloned()
    .unwrap_or_default()
}

/// The choices a faceless video starts from: a calm bed under the narration and a short hit on
/// the first frame (the narration leaves it [`crate::faceless::voice::LEAD_US`]).
fn faceless_choices() -> Map<String, Value> {
    object(serde_json::json!({
        "music": { "apply": true, "query": "calm" },
        "opening": { "apply": true, "sound": "hit-soft" },
        "export": { "resolution": "1080p", "quality": "high" }
    }))
}

/// The stickman genre: made up, narrated by one voice, every shot by the stickman maker, 2 to 4
/// s a shot (a picture change about every 3 s). Its `stickman` look is the template's own until a
/// reference sets it.
pub fn stickman_genre() -> crate::faceless::genre::Genre {
    use crate::faceless::genre::{Genre, ScriptKind, Story, Voices};
    Genre {
        story: Story::Fiction,
        script: ScriptKind::Narrated,
        voices: Voices::Narrator,
        shot_makers: vec!["stickman".into()],
        pace: [2.0, 4.0],
        stickman: Default::default(),
    }
}

/// A faceless video's sound: loudness-normalized, with music kept this far under the narration.
fn faceless_audio() -> Value {
    serde_json::json!({
        "normalize": true,
        "musicUnderSpeechDb": crate::music_library::DEFAULT_UNDER_SPEECH_DB
    })
}

fn object(value: Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

/// The presets the app ships. They are read-only: changing one saves a copy.
pub fn builtin() -> Vec<Preset> {
    let mut all = vec![
        Preset {
            name: DEFAULT.into(),
            description: "A screen-recorded tutorial, long form (16:9): clean speech, steady \
                pacing, zooms where they help, no captions, chapters."
                .into(),
            style: crate::style::DEFAULT.into(),
            // A new project's sound is loudness-normalized (`AudioSettings::for_new_project`).
            // The screen fills 95% of the frame (George, 8 Dec). Scenes change with a hard cut,
            // never an animated move (George, 9 Dec).
            values: object(serde_json::json!({
                "audio": { "normalize": true, "matchTakes": true },
                "layout": { "screenScalePct": 95.0 },
                "layouts": { "transitionMs": 0 }
            })),
            short: Map::new(),
            choices: tutorial_choices(),
            kinds: scenes::explains(),
            method: include_str!("methods/tutorial.md").replace("\r\n", "\n"),
            rules: String::new(),
            ..Preset::default()
        },
        Preset {
            name: GAMING.into(),
            description: "A story gameplay walkthrough, long form (16:9): the player's talk \
                cleaned up, no zooms, no captions, chapters."
                .into(),
            style: crate::style::DEFAULT.into(),
            // The game is the picture: the whole frame, never zoomed. Captions stay off and
            // chapters on, said outright so the summary shows them.
            values: object(serde_json::json!({
                "audio": { "normalize": true, "matchTakes": true, "voiceOnTopDb": 15 },
                "layout": { "screenScalePct": 100.0 },
                "layouts": {
                    "transitionMs": 0,
                    "moveFaces": true,
                    "pick": { "rest": false, "quiet": true, "quietMinMs": 4000 }
                },
                "captions": { "enabled": false, "minOnScreenMs": 800 }
            })),
            short: Map::new(),
            choices: object(serde_json::json!({
                "review": "fast",
                "mouthNoises": { "apply": true, "preset": "balanced" },
                "gaps": { "apply": true, "preset": "balanced" },
                "silence": { "apply": false },
                "fillers": { "apply": true },
                "layouts": { "apply": true },
                "zooms": { "apply": false },
                "chapters": { "apply": true },
                "graphics": { "apply": false, "sounds": true, "clearFace": true },
                "export": { "resolution": "1080p", "quality": "high" }
            })),
            method: include_str!("methods/gaming.md").replace("\r\n", "\n"),
            rules: String::new(),
            ..Preset::default()
        },
        Preset {
            name: SHORTS.into(),
            description: "A vertical short recorded in a new take (camera and microphone): the \
                long video's footage and graphics under each sentence, captions on."
                .into(),
            style: crate::style::DEFAULT.into(),
            values: object(serde_json::json!({
                "layout": { "aspectRatio": "9:16" },
                "captions": { "enabled": true, "maxWords": 3 },
                "audio": { "normalize": true, "matchTakes": true }
            })),
            short: object(serde_json::json!({ "captions": true, "captionMaxWords": 3 })),
            choices: object(serde_json::json!({
                "graphics": { "apply": true },
                "export": { "resolution": "1080p", "quality": "high" }
            })),
            method: include_str!("methods/shorts.md").replace("\r\n", "\n"),
            rules: String::new(),
            ..Preset::default()
        },
        Preset {
            name: CLIPS.into(),
            description: "Vertical clips cut from the edited video: the best moments of its \
                transcript in the split-screen look, captions on."
                .into(),
            style: crate::style::DEFAULT.into(),
            values: object(serde_json::json!({
                "layout": { "aspectRatio": "9:16" },
                "captions": { "enabled": true, "maxWords": 3 },
                "audio": { "normalize": true, "matchTakes": true }
            })),
            short: object(serde_json::json!({ "captions": true })),
            choices: object(serde_json::json!({
                "export": { "resolution": "1080p", "quality": "high" }
            })),
            method: include_str!("methods/clips.md").replace("\r\n", "\n"),
            rules: String::new(),
            ..Preset::default()
        },
        Preset {
            name: FACELESS_LONG.into(),
            description: "A faceless long video (16:9, 5 to 8 minutes) made from one story: \
                checked research, a reviewed script, generated narration and graphics."
                .into(),
            style: crate::style::AFTERGLOW.into(),
            values: object(serde_json::json!({ "audio": faceless_audio() })),
            short: Map::new(),
            choices: faceless_choices(),
            kinds: scenes::story(),
            faceless: Some(crate::faceless::genre::Genre::default()),
            method: include_str!("methods/faceless-long.md").replace("\r\n", "\n"),
            rules: String::new(),
            ..Preset::default()
        },
        Preset {
            name: FACELESS_SHORT.into(),
            description: "A faceless short (9:16, 30 to 58 seconds): one surprising idea from \
                checked research, generated narration, graphics and captions."
                .into(),
            style: crate::style::AFTERGLOW.into(),
            values: object(serde_json::json!({
                "layout": { "aspectRatio": "9:16" },
                "captions": { "enabled": true, "maxWords": 3 },
                "audio": faceless_audio()
            })),
            short: Map::new(),
            choices: faceless_choices(),
            kinds: scenes::story(),
            faceless: Some(crate::faceless::genre::Genre::default()),
            method: include_str!("methods/faceless-short.md").replace("\r\n", "\n"),
            rules: String::new(),
            ..Preset::default()
        },
        Preset {
            name: STICKMAN_LONG.into(),
            description: "A faceless story told by stick figures (16:9, 5 to 8 minutes): a \
                made-up story, one narrator, every shot acted by the app's stick figures."
                .into(),
            style: crate::style::WORKBENCH.into(),
            values: object(serde_json::json!({
                "layout": { "aspectRatio": "16:9" },
                "audio": faceless_audio()
            })),
            short: Map::new(),
            choices: faceless_choices(),
            faceless: Some(stickman_genre()),
            method: include_str!("methods/stickman.md").replace("\r\n", "\n"),
            rules: String::new(),
            ..Preset::default()
        },
        Preset {
            name: STICKMAN_SHORT.into(),
            description:
                "A faceless short told by stick figures (9:16, 30 to 58 seconds): a \
                made-up story, one narrator, every shot acted by the app's stick figures, captions."
                    .into(),
            style: crate::style::WORKBENCH.into(),
            values: object(serde_json::json!({
                "layout": { "aspectRatio": "9:16" },
                "captions": { "enabled": true, "maxWords": 3 },
                "audio": faceless_audio()
            })),
            short: Map::new(),
            choices: faceless_choices(),
            faceless: Some(stickman_genre()),
            method: include_str!("methods/stickman.md").replace("\r\n", "\n"),
            rules: String::new(),
            ..Preset::default()
        },
    ];
    all.push(gta6());
    all
}

/// Gaming, then quicker: the camera takes the frame once the hands rest 2 s while the player
/// talks (game keys count, the mouse moving doesn't) and punches in, up to 6 shots a minute; a
/// hit on each moment and a music bed. With the GTA 6 style, its graphics on, and the pace the
/// five channels studied keep: something new on screen every 4 s, no 8 s without talking left
/// at normal speed.
fn gta6() -> Preset {
    Preset {
        name: GTA6.into(),
        description: "A GTA 6 gameplay video (myths first), long form (16:9), Greek or \
            English: a tight cut by the speech, captions and hits, with a swoosh wipe and a typed card \
            for each myth, a verdict stamp or blinking check, stickers, and a change on screen \
            every few seconds."
            .into(),
        style: crate::style::GTA6.into(),
        values: object(serde_json::json!({
            "audio": {
                "normalize": true, "matchTakes": true,
                "voiceOnTopDb": 15, "musicUnderSpeechDb": 24
            },
            // The game fills the screen: nothing of it is cropped, by the sides or to its window.
            "layout": {
                "screenScalePct": 100.0,
                "screenCropLeft": 0.0,
                "screenCropTop": 0.0,
                "screenCropRight": 0.0,
                "screenCropBottom": 0.0,
                "windowCrop": false
            },
            "layouts": {
                "transitionMs": 0,
                "moveFaces": true,
                "pick": {
                    "rest": false,
                    "reactions": true,
                    "rotate": true,
                    "shotsPerMinute": 3,
                    "quiet": true,
                    "quietMinMs": 3500
                }
            },
            // Key lines only: short lines of capitals, always centred, no commas or full stops.
            "captions": {
                "enabled": true, "keyLinesOnly": true, "maxWords": 4, "minOnScreenMs": 600, "fontSizePct": 4.5,
                "uppercase": true, "punctuation": false, "clearCamera": false
            }
        })),
        choices: object(serde_json::json!({
            "review": "fast",
            "mouthNoises": { "apply": true, "preset": "tight" },
            "gaps": { "apply": true, "preset": "tight" },
            "silence": { "apply": false },
            "fillers": { "apply": true },
            "layouts": { "apply": true },
            "zooms": { "apply": false },
            "moments": { "apply": true, "ai": true },
            "music": { "apply": true, "query": "energetic" },
            "chapters": { "apply": true },
            "graphics": {
                "apply": true, "perMinute": 10, "placements": ["full", "overlay"], "sounds": true
            },
            "pace": { "changeEveryS": 4, "quietS": 8 },
            // Kept by the app when the agent places them (AUTO-4, George 26 Dec).
            "limits": { "stickerGapS": 10, "zoomsPerMinute": 6, "memesPerMinute": 2, "freezeFrames": false },
            "export": { "resolution": "1080p", "quality": "high" }
        })),
        kinds: scenes::myths(),
        parts: vec![crate::parts::PartGets {
            kind: crate::parts::PartKind::Myth,
            opener: Some("myth opener".into()),
            card: Some("myth".into()),
            build_up: true,
            verdict: Some("verdict".into()),
            quick_verdict: Some("quick verdict".into()),
            chapter: true,
        }],
        method: include_str!("methods/gta6.md").replace("\r\n", "\n"),
        ..Preset::default()
    }
}

pub fn is_builtin(name: &str) -> bool {
    builtin()
        .iter()
        .any(|p| p.name.eq_ignore_ascii_case(name.trim()))
}

/// The app's defaults for each part a preset sets, every field written out.
fn app_defaults() -> Map<String, Value> {
    let document = EditDocument::default();
    let value = |v: serde_json::Result<Value>| v.unwrap_or_default();
    Map::from_iter([
        (
            "layout".into(),
            value(serde_json::to_value(&document.layout)),
        ),
        (
            "captions".into(),
            value(serde_json::to_value(&document.captions)),
        ),
        (
            "zoomSettings".into(),
            value(serde_json::to_value(&document.zoom_settings)),
        ),
        ("audio".into(), value(serde_json::to_value(&document.audio))),
        (
            "layouts".into(),
            value(serde_json::to_value(&document.layouts)),
        ),
        (
            "cleanup".into(),
            value(serde_json::to_value(&document.cleanup)),
        ),
        (
            "export".into(),
            value(serde_json::to_value(&document.export)),
        ),
    ])
}

/// JSON merge patch: objects merge, `null` removes a value (its default comes back), anything
/// else replaces.
pub fn merge(target: &mut Value, patch: &Value) {
    match (target, patch) {
        (Value::Object(target), Value::Object(patch)) => {
            for (key, value) in patch {
                if value.is_null() {
                    target.remove(key);
                    continue;
                }
                match target.get_mut(key) {
                    Some(slot) if slot.is_object() && value.is_object() => merge(slot, value),
                    _ => {
                        target.insert(key.clone(), value.clone());
                    }
                }
            }
        }
        (target, patch) => *target = patch.clone(),
    }
}

/// What `now` changed from `base`, as a merge patch (`null` for a value `now` left out).
pub fn diff(now: &Value, base: &Value) -> Option<Value> {
    match (now, base) {
        (Value::Object(now), Value::Object(base)) => {
            let mut out = Map::new();
            for (key, value) in now {
                match base.get(key) {
                    Some(was) if was == value => {}
                    Some(was) if was.is_object() && value.is_object() => {
                        if let Some(changed) = diff(value, was) {
                            out.insert(key.clone(), changed);
                        }
                    }
                    _ => {
                        out.insert(key.clone(), value.clone());
                    }
                }
            }
            for key in base.keys() {
                if !now.contains_key(key) {
                    out.insert(key.clone(), Value::Null);
                }
            }
            (!out.is_empty()).then_some(Value::Object(out))
        }
        _ if now == base => None,
        _ => Some(now.clone()),
    }
}

impl Preset {
    /// What a project following this preset starts from, part by part.
    pub fn inherited(&self) -> Map<String, Value> {
        let mut out = app_defaults();
        for key in KEYS {
            if let (Some(base), Some(values)) = (out.get_mut(key), self.values.get(key)) {
                merge(base, values);
            }
        }
        out
    }

    /// Checks that its values make a valid edit.
    pub fn validate(&self) -> Result<(), String> {
        for key in self.values.keys() {
            if !KEYS.contains(&key.as_str()) {
                return Err(format!("A preset sets {} (not \"{key}\")", KEYS.join(", ")));
            }
        }
        let mut document =
            serde_json::to_value(EditDocument::default()).map_err(|e| e.to_string())?;
        for (key, value) in self.inherited() {
            document[key.as_str()] = value;
        }
        let document: EditDocument =
            serde_json::from_value(document).map_err(|e| format!("The preset's values: {e}"))?;
        document
            .validate()
            .map_err(|e| format!("The preset's values: {e}"))?;
        let mut short = serde_json::to_value(crate::shorts::ShortLayout::default())
            .map_err(|e| e.to_string())?;
        merge(&mut short, &Value::Object(self.short.clone()));
        serde_json::from_value::<crate::shorts::ShortLayout>(short)
            .map_err(|e| format!("The preset's short: {e}"))?
            .validate()
            .map_err(|e| format!("The preset's short: {e}"))?;
        if self.method.len() > 200_000 || self.rules.len() > 100_000 {
            return Err("A preset's method or rules are too long".into());
        }
        if let Some(genre) = &self.faceless {
            genre
                .validate()
                .map_err(|e| format!("The preset's faceless part: {e}"))?;
        }
        scenes::validate(&self.kinds, &self.playbook)?;
        crate::parts::validate_gets(&self.parts, &self.kinds)?;
        workflow::validate(self)?;
        self.check_placements()?;
        Ok(())
    }

    /// The placements its graphics may take (`choices.graphics.placements`, KIT-6): `None` when
    /// it names none, so every placement is allowed.
    pub fn placements(&self) -> Option<Vec<String>> {
        let listed = self
            .choices
            .get("graphics")?
            .get("placements")?
            .as_array()?;
        Some(
            listed
                .iter()
                .filter_map(|p| p.as_str().map(str::to_string))
                .collect(),
        )
    }

    /// Whether a graphic that appears gets a sound of its own (SND-14): the choices'
    /// `graphics.sounds`, else for a gaming preset.
    pub fn graphic_sounds(&self) -> bool {
        self.choices
            .get("graphics")
            .and_then(|g| g.get("sounds"))
            .and_then(Value::as_bool)
            .unwrap_or_else(|| self.is_gaming())
    }

    /// Whether graphics are kept off the speaker's face (GFX-12): the choices'
    /// `graphics.clearFace`, else always, in videos and shorts alike (George, 23 and 24 Dec).
    pub fn clear_face(&self) -> bool {
        self.choices
            .get("graphics")
            .and_then(|g| g.get("clearFace"))
            .and_then(Value::as_bool)
            .unwrap_or(true)
    }

    /// A gaming preset with graphics: one that hunts the video's jokes, fails and wins.
    fn is_gaming(&self) -> bool {
        self.choices.contains_key("moments")
    }

    fn check_placements(&self) -> Result<(), String> {
        let Some(given) = self
            .choices
            .get("graphics")
            .and_then(|g| g.get("placements"))
        else {
            return Ok(());
        };
        let known = crate::graphics::PLACEMENTS;
        let bad = || {
            format!(
                "The choices' `graphics.placements` list one or more of {} (leave it out for all)",
                known.join(", ")
            )
        };
        let listed = given.as_array().ok_or_else(bad)?;
        let mut seen = Vec::new();
        for name in listed {
            match name.as_str() {
                Some(n) if known.contains(&n) && !seen.contains(&n) => seen.push(n),
                _ => return Err(bad()),
            }
        }
        if seen.is_empty() {
            return Err(bad());
        }
        Ok(())
    }

    /// The look a new short starts with.
    pub fn short_layout(&self) -> crate::shorts::ShortLayout {
        let mut short =
            serde_json::to_value(crate::shorts::ShortLayout::default()).unwrap_or_default();
        merge(&mut short, &Value::Object(self.short.clone()));
        serde_json::from_value(short).unwrap_or_default()
    }
}

/// The preset `document` follows (Tutorial when it is missing).
pub fn of(document: &EditDocument) -> Preset {
    store::resolve(&document.preset)
}

/// What `document` changed from its preset, part by part (only the parts it changed).
pub fn changes(document: &EditDocument) -> Map<String, Value> {
    changes_from(document, &of(document))
}

pub fn changes_from(document: &EditDocument, preset: &Preset) -> Map<String, Value> {
    let Ok(value) = serde_json::to_value(document) else {
        return Map::new();
    };
    let inherited = preset.inherited();
    let mut out = Map::new();
    for key in KEYS {
        let now = value.get(key).cloned().unwrap_or(Value::Null);
        let base = inherited.get(key).cloned().unwrap_or(Value::Null);
        // A part the document leaves out is its default (both are written the same way: empty
        // lists and absent options left out).
        let now = if now.is_null() {
            app_defaults().remove(key).unwrap_or_default()
        } else {
            now
        };
        if let Some(changed) = diff(&now, &base) {
            out.insert(key.into(), changed);
        }
    }
    out
}

/// How many values `document` changed from its preset, by part, not counting what is always
/// the project's own.
pub fn changed_count(document: &EditDocument) -> usize {
    let mut changes = changes(document);
    strip_not_chosen(document, &mut changes);
    fn count(value: &Value) -> usize {
        match value {
            Value::Object(map) => map.values().map(count).sum(),
            _ => 1,
        }
    }
    changes.values().map(count).sum()
}

/// `changes` without what is always the project's own.
pub fn strip_own(changes: &mut Map<String, Value>) {
    for (part, field) in OWN {
        if let Some(Value::Object(map)) = changes.get_mut(part) {
            map.remove(field);
            if map.is_empty() {
                changes.remove(part);
            }
        }
    }
}

/// The JSON a document is stored as: the parts a preset sets as `presetChanges`, what differs
/// from the preset only.
pub fn stored(document: &EditDocument) -> Result<Value, String> {
    let mut value = serde_json::to_value(document).map_err(|e| e.to_string())?;
    let changes = changes(document);
    if let Value::Object(map) = &mut value {
        for key in KEYS {
            map.remove(key);
        }
        if !changes.is_empty() {
            map.insert("presetChanges".into(), Value::Object(changes));
        }
    }
    Ok(value)
}

/// The document stored as `value`: its preset's values with its changes over them.
pub fn read(mut value: Value) -> Result<EditDocument, String> {
    let preset = store::resolve(
        value
            .get("preset")
            .and_then(Value::as_str)
            .unwrap_or(DEFAULT),
    );
    let changes = value
        .as_object_mut()
        .and_then(|map| map.remove("presetChanges"))
        .unwrap_or(Value::Null);
    let mut inherited = preset.inherited();
    for key in KEYS {
        if let (Some(part), Some(patch)) = (inherited.get_mut(key), changes.get(key)) {
            merge(part, patch);
        }
    }
    if let Value::Object(map) = &mut value {
        for (key, part) in inherited {
            map.insert(key, part);
        }
    }
    serde_json::from_value(value).map_err(|e| format!("Invalid edit document: {e}"))
}

/// `document` following `preset` instead, keeping what it changed from its own preset.
pub fn switch(document: &EditDocument, preset: &str) -> Result<EditDocument, String> {
    let mut value = stored(document)?;
    value["preset"] = Value::String(preset.to_string());
    read(value)
}

/// `document` with every value it changed from its preset taken back (what is always its own
/// stays), or only `part`'s.
pub fn reset(document: &EditDocument, part: Option<&str>) -> Result<EditDocument, String> {
    let mut value = stored(document)?;
    if let Some(Value::Object(changes)) = value.get_mut("presetChanges") {
        let mut kept = Map::new();
        for (key, own) in OWN {
            if part.is_some_and(|p| p != key) {
                continue;
            }
            if let Some(v) = changes.get(key).and_then(|c| c.get(own)) {
                kept.entry(key.to_string())
                    .or_insert_with(|| Value::Object(Map::new()))[own] = v.clone();
            }
        }
        match part {
            Some(part) => {
                changes.remove(part);
                if let Some(v) = kept.remove(part) {
                    changes.insert(part.into(), v);
                }
            }
            None => *changes = kept,
        }
    }
    let mut next = read(value)?;
    if part.is_none_or(|p| p == "layout") {
        show_the_dock(&mut next);
    }
    Ok(next)
}

/// Whether nothing is cropped off the bottom because the first recording is a Mac's: the
/// default crop there hides the Windows taskbar, and on a Mac it cuts the Dock in half
/// (MAC-17). A preset with a crop of its own decides instead.
fn shows_the_dock(document: &EditDocument) -> bool {
    let first = document.assets.iter().find(|a| a.is_recording());
    first.is_some_and(|a| crate::telemetry::fit::on_a_mac(Path::new(&a.path)))
        && of(document)
            .values
            .get("layout")
            .and_then(|l| l.get("screenCropBottom"))
            .is_none()
}

pub fn show_the_dock(document: &mut EditDocument) {
    if shows_the_dock(document) {
        document.layout.screen_crop_bottom = 0.0;
    }
}

/// [`strip_own`], and the Mac's own framing, which is not a change the user made.
pub fn strip_not_chosen(document: &EditDocument, changes: &mut Map<String, Value>) {
    strip_own(changes);
    if document.layout.screen_crop_bottom != 0.0 || !shows_the_dock(document) {
        return;
    }
    if let Some(Value::Object(layout)) = changes.get_mut("layout") {
        layout.remove("screenCropBottom");
        if layout.is_empty() {
            changes.remove("layout");
        }
    }
}

/// The preset `document`'s changes would make: its preset's values with them, without what is
/// always the project's own (to save the project's settings as a preset).
pub fn captured(document: &EditDocument) -> Map<String, Value> {
    let preset = of(document);
    let mut values = preset.values.clone();
    let mut changes = changes(document);
    strip_not_chosen(document, &mut changes);
    for (key, patch) in changes {
        let slot = values
            .entry(key)
            .or_insert_with(|| Value::Object(Map::new()));
        merge(slot, &patch);
    }
    // Only what differs from the app's defaults.
    let defaults = app_defaults();
    let mut out = Map::new();
    for (key, value) in values {
        let mut full = defaults.get(&key).cloned().unwrap_or_default();
        merge(&mut full, &value);
        if let Some(changed) = diff(&full, &defaults[&key]) {
            out.insert(key, changed);
        }
    }
    out
}

/// What the editor and agents see of a preset.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetView {
    pub name: String,
    pub builtin: bool,
    pub preset: Preset,
    pub method: String,
    pub rules: String,
    pub folder: Option<String>,
    /// All of it in a few readable lines.
    pub summary: String,
}

pub fn view(preset: &Preset) -> PresetView {
    PresetView {
        summary: workflow::summary(preset),
        name: preset.name.clone(),
        builtin: is_builtin(&preset.name),
        preset: preset.clone(),
        method: preset.method.clone(),
        rules: preset.rules.clone(),
        folder: store::folder_of(preset).map(|f| f.display().to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_builtins_are_valid() {
        for preset in builtin() {
            preset.validate().unwrap();
            assert!(!preset.method.is_empty(), "{}", preset.name);
        }
        assert!(is_builtin("tutorial") && is_builtin("Clips") && is_builtin("gaming"));
        assert!(!is_builtin("Racing"));
    }

    /// GEN-1: the explainer is the first genre; a genre's part is checked like the rest.
    #[test]
    fn the_faceless_presets_are_the_explainer_genre() {
        use crate::faceless::genre::Genre;
        for preset in builtin() {
            let faceless = [FACELESS_LONG, FACELESS_SHORT].contains(&preset.name.as_str());
            let stickman = [STICKMAN_LONG, STICKMAN_SHORT].contains(&preset.name.as_str());
            let want = if stickman {
                Some(stickman_genre())
            } else {
                faceless.then(Genre::default)
            };
            assert_eq!(preset.faceless, want, "{}", preset.name);
        }
        let short = builtin()
            .into_iter()
            .find(|p| p.name == FACELESS_SHORT)
            .unwrap();
        assert!(workflow::summary(&short).contains("Faceless genre: facts story, narrated"));
        let mut value = serde_json::to_value(&short).unwrap();
        value["faceless"] = serde_json::json!({ "story": "fiction", "voices": "cast" });
        let fiction: Preset = serde_json::from_value(value.clone()).unwrap();
        fiction.validate().unwrap();
        assert_eq!(fiction.faceless.unwrap().pace, [5.0, 8.0]);
        value["faceless"]["pace"] = serde_json::json!([0, 3]);
        let bad: Preset = serde_json::from_value(value).unwrap();
        assert!(bad.validate().unwrap_err().contains("faceless part"));
    }

    #[test]
    fn graphics_placements_are_checked_and_read() {
        let mut preset = builtin().into_iter().next().unwrap();
        assert_eq!(preset.placements(), None);
        preset.choices["graphics"]["apply"] = Value::Bool(true);
        preset.choices["graphics"]["placements"] = serde_json::json!(["overlay"]);
        preset.validate().unwrap();
        assert_eq!(preset.placements(), Some(vec!["overlay".to_string()]));
        assert!(workflow::summary(&preset).contains("placements overlay"));
        for bad in [
            serde_json::json!([]),
            serde_json::json!(["lower"]),
            serde_json::json!(["full", "full"]),
            serde_json::json!("full"),
        ] {
            preset.choices["graphics"]["placements"] = bad;
            let error = preset.validate().unwrap_err();
            assert!(error.contains("full, overlay"), "{error}");
        }
    }

    #[test]
    fn gaming_states_its_defaults() {
        let gaming = builtin().into_iter().find(|p| p.name == GAMING).unwrap();
        let document = reset(&switch(&EditDocument::default(), GAMING).unwrap(), None).unwrap();
        assert!(gaming.graphic_sounds() && gaming.clear_face());
        assert!(!document.cleanup.mute_only);
        assert!(!document.captions.enabled);
        assert_eq!(document.layout.screen_scale_pct, 100.0);
        // The facecam shows only while the player talks.
        assert!(document.layouts.pick.quiet && !document.layouts.pick.rest);
        // Tutorial is unchanged by it.
        let tutorial = switch(&EditDocument::default(), DEFAULT).unwrap();
        let tutorial = of(&tutorial);
        assert!(!tutorial.graphic_sounds() && tutorial.clear_face());
        let summary = workflow::summary(&gaming);
        assert!(summary.starts_with("Gaming (built in)"), "{summary}");
        assert!(
            summary.contains("zooms") && summary.contains("chapters"),
            "{summary}"
        );
    }

    /// George's own GTA 6 preset was saved before `graphics.sounds` and `graphics.clearFace`.
    #[test]
    fn a_saved_gaming_preset_keeps_its_sounds_and_the_face_clear() {
        let mut saved = builtin().into_iter().find(|p| p.name == GTA6).unwrap();
        let graphics = saved.choices["graphics"].as_object_mut().unwrap();
        graphics.remove("sounds");
        graphics.remove("clearFace");
        // A setting that is gone since is left alone.
        saved.values.insert(
            "cleanup".into(),
            serde_json::json!({ "secondaryGuard": "keepGameMoments", "actionSensitivity": 0.5 }),
        );
        saved.validate().unwrap();
        assert!(saved.graphic_sounds() && saved.clear_face());
    }

    #[test]
    fn gta_6_crops_nothing_of_the_game() {
        let switched = switch(&EditDocument::default(), GTA6).unwrap();
        let layout = reset(&switched, None).unwrap().layout;
        assert_eq!(
            [
                layout.screen_crop_left,
                layout.screen_crop_top,
                layout.screen_crop_right,
                layout.screen_crop_bottom
            ],
            [0.0; 4]
        );
        assert!(!layout.window_crop);
        assert_eq!(layout.screen_scale_pct, 100.0);
    }

    #[test]
    fn gta_6_cuts_by_the_speech_and_not_the_game_sound() {
        let preset = builtin().into_iter().find(|p| p.name == GTA6).unwrap();
        assert_eq!(preset.choices["gaps"]["preset"], "tight");
        assert!(preset.method.contains("never `protect` the game sound"));
    }

    /// KIT-14: the High energy preset GTA 6 was built on is gone, and nothing GTA 6 sets moved but the music, 24 dB under the voice since 26 Dec, and no freeze frames (26 Dec).
    #[test]
    fn gta_6_is_what_it_was_on_the_high_energy_preset() {
        let preset = builtin().into_iter().find(|p| p.name == GTA6).unwrap();
        preset.validate().unwrap();
        let before: Value =
            serde_json::from_str(include_str!("../../../test/fixtures/gta6-preset.json")).unwrap();
        let now = serde_json::to_value(&preset).unwrap();
        for part in ["values", "choices", "short", "style"] {
            assert_eq!(now[part], before[part], "{part}");
        }
        assert!(!is_builtin("high energy"));
        // The moment passes come after the last cut.
        let find = preset.method.find("op: find").unwrap();
        assert!(preset.method.find("**Fillers").unwrap() < find);
        assert!(find < preset.method.find("op: hype").unwrap());
        let document = reset(&switch(&EditDocument::default(), GTA6).unwrap(), None).unwrap();
        let pick = &document.layouts.pick;
        assert!(pick.reactions && pick.rotate && pick.quiet && !pick.rest && !pick.paced);
        assert_eq!((pick.quiet_min_ms, pick.shots_per_minute), (3_500, 3));
        assert!(document.layouts.move_faces);
        // His choice of 22 Dec, missed in the edit of 26 Dec while it was only in the notes.
        assert!(document.captions.key_lines_only);
    }

    #[test]
    fn a_new_tutorial_cuts_gaps_between_words_and_not_audio_silence() {
        let presets = tempfile::tempdir().unwrap();
        let name = EditDocument::default().preset;
        assert_eq!(name, DEFAULT);
        let tutorial = store::load_in(presets.path(), &name).unwrap();
        let apply = |p: &Preset, part: &str| p.choices[part]["apply"].as_bool();
        assert_eq!(apply(&tutorial, "gaps"), Some(true));
        assert_eq!(tutorial.choices["gaps"]["preset"], "balanced");
        assert_eq!(apply(&tutorial, "silence"), Some(false));
        // A copy saved with the old choices keeps them.
        let mut old = tutorial.clone();
        old.choices["gaps"]["apply"] = Value::Bool(false);
        old.choices["silence"]["apply"] = Value::Bool(true);
        let input = store::PresetInput {
            name: "My tutorials".into(),
            previous: None,
            method: old.method.clone(),
            rules: String::new(),
            preset: old,
        };
        store::save_in(presets.path(), &input).unwrap();
        let mine = store::load_in(presets.path(), "My tutorials").unwrap();
        assert_eq!(apply(&mine, "gaps"), Some(false));
        assert_eq!(apply(&mine, "silence"), Some(true));
    }

    #[test]
    fn a_document_stores_only_what_it_changed_and_follows_its_preset() {
        // A new project is as its preset: nothing changed here, the screen at 95%.
        let fresh = reset(
            &EditDocument {
                audio: crate::project::AudioSettings::for_new_project(),
                ..EditDocument::default()
            },
            None,
        )
        .unwrap();
        assert_eq!(changed_count(&fresh), 0);
        assert_eq!(fresh.layout.screen_scale_pct, 95.0);
        assert_eq!(EditDocument::default().layout.screen_scale_pct, 84.0);
        // Scenes change with a hard cut: a move takes no time unless a section sets its own.
        assert_eq!(fresh.layouts.transition_ms, 0);
        let mut document = fresh.clone();
        let stored_plain = stored(&document).unwrap();
        assert!(
            stored_plain.get("presetChanges").is_none(),
            "{stored_plain}"
        );
        assert!(stored_plain.get("captions").is_none() && stored_plain.get("layout").is_none());
        assert_eq!(read(stored_plain).unwrap(), document);
        document.captions.font_size_pct = 7.0;
        document.layout.wallpaper_asset = Some("assets/wallpapers/a.png".into());
        let value = stored(&document).unwrap();
        assert_eq!(value["presetChanges"]["captions"]["fontSizePct"], 7.0);
        assert_eq!(read(value).unwrap(), document);
        assert_eq!(
            changed_count(&document),
            1,
            "the wallpaper is the project's own"
        );
        // Following Shorts: its values, and the change made here stays.
        let short = switch(&document, SHORTS).unwrap();
        assert_eq!(short.layout.aspect_ratio, "9:16");
        assert!(short.captions.enabled);
        assert_eq!(short.captions.font_size_pct, 7.0);
        // Reset: back to the preset's, the project's own kept.
        let back = reset(&short, None).unwrap();
        assert_eq!(back.captions.font_size_pct, 5.5);
        assert_eq!(
            back.layout.wallpaper_asset.as_deref(),
            Some("assets/wallpapers/a.png")
        );
        // A value set back to the app default while the preset sets another stays changed.
        let mut tall = switch(&EditDocument::default(), SHORTS).unwrap();
        tall.layout.aspect_ratio = "16:9".into();
        let value = stored(&tall).unwrap();
        assert_eq!(value["presetChanges"]["layout"]["aspectRatio"], "16:9");
        assert_eq!(read(value).unwrap().layout.aspect_ratio, "16:9");
    }

    #[test]
    fn graphics_keep_off_the_face_in_every_preset() {
        for name in [DEFAULT, SHORTS, GTA6] {
            assert!(store::resolve(name).clear_face(), "{name}");
        }
    }

    #[test]
    fn captured_values_are_the_preset_with_the_changes() {
        let mut document = switch(&EditDocument::default(), SHORTS).unwrap();
        document.captions.max_words = 4;
        document.layout.camera_clips.insert(
            "c1".into(),
            crate::shorts::ClipFraming {
                offset_x: 0.1,
                offset_y: 0.0,
            },
        );
        let values = captured(&document);
        assert_eq!(values["captions"]["maxWords"], 4);
        assert_eq!(values["layout"]["aspectRatio"], "9:16");
        assert!(values["layout"].get("cameraClips").is_none());
    }
}
