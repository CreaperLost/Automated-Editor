//! The stickman shot maker (GEN-3, docs/ROADMAP.md#gen-3): a shot's figures, what they do, their
//! mouths and the camera, written into the `stickman` template, which draws a rig of joint angles
//! every frame. The rules with a number in them live here: where the figures stand, which words
//! of a shot's `what` start which action and when, the mouth shapes from each word's letters,
//! the hand gestures on the voice, and the camera from the shot's `camera`.
//!
//! The look and the way of moving (line, head, face, pace of poses, drawing on twos, wobble) are
//! the genre's [`Settings`], left at the template's own until a reference video sets them (GEN-4).
use super::shots::{ShotSpec, SpokenWord};
use crate::commands::graphics::{ShortGraphicFrom, VideoGraphic};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

/// The template the stickman maker draws with.
pub const TEMPLATE: &str = "stickman";

/// Most figures in one shot.
const MOST_FIGURES: usize = 4;
/// Talk gestures at least this far apart, by default.
const GESTURE_GAP_S: f64 = 1.4;
/// A pause this long or longer closes the mouth.
const MOUTH_REST_S: f64 = 0.12;
/// A talker this long without a word goes back to its own pose.
const TALK_DONE_S: f64 = 0.8;
/// Mouth shapes at most this often in a word.
const SHAPE_S: f64 = 0.07;
/// The gestures a talker cycles through, in order.
const GESTURES: [&str; 5] = ["talk", "explain", "open", "talk", "point"];

/// How the stick figures look and move: what a reference video sets (GEN-4). Every field left
/// out keeps the template's own.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Line thickness, in % of the figure's height (template: 3.2).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<f64>,
    /// Head size, 1 the rig's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<f64>,
    /// `dots` (eyes and mouth) or `none`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    /// A filled head (no face).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<bool>,
    /// The ground line.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ground: Option<bool>,
    /// The figures' size, 1 the template's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<f64>,
    /// Seconds to move from one pose to the next.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blend: Option<f64>,
    /// `smooth`, `snap`, `back` (overshoot) or `linear`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ease: Option<String>,
    /// Breathing, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bob: Option<f64>,
    /// Drawings a second (12: on twos, like hand animation); 0 every frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fps: Option<f64>,
    /// Hand-drawn wobble, 0 to 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boil: Option<f64>,
    /// Seconds between talk gestures at least (default 1.4).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gesture_gap: Option<f64>,
    /// The narrator's words move the first figure's mouth, as if it tells the story.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub narrator_talks: bool,
}

impl Settings {
    pub fn is_empty(&self) -> bool {
        self == &Settings::default()
    }

    pub fn validate(&self) -> Result<(), String> {
        let range = |name: &str, v: Option<f64>, low: f64, high: f64| match v {
            Some(v) if !(low..=high).contains(&v) => Err(format!(
                "The stickman's {name} is {low} to {high} (not {v})"
            )),
            _ => Ok(()),
        };
        range("line", self.line, 0.5, 10.0)?;
        range("head", self.head, 0.5, 2.5)?;
        range("size", self.size, 0.3, 2.5)?;
        range("blend", self.blend, 0.0, 2.0)?;
        range("bob", self.bob, 0.0, 1.0)?;
        range("fps", self.fps, 0.0, 60.0)?;
        range("boil", self.boil, 0.0, 1.0)?;
        range("gestureGap", self.gesture_gap, 0.2, 10.0)?;
        if let Some(face) = &self.face {
            if !matches!(face.as_str(), "dots" | "none") {
                return Err(format!(
                    "The stickman's face is dots or none (not \"{face}\")"
                ));
            }
        }
        if let Some(ease) = &self.ease {
            if !matches!(ease.as_str(), "smooth" | "snap" | "back" | "linear") {
                return Err(format!(
                    "The stickman's ease is smooth, snap, back or linear (not \"{ease}\")"
                ));
            }
        }
        Ok(())
    }

    /// The template's variables these set.
    fn variables(&self, into: &mut Map<String, Value>) {
        let mut put = |id: &str, v: Option<Value>| {
            if let Some(v) = v {
                into.insert(id.into(), v);
            }
        };
        put("line", self.line.map(Value::from));
        put("head", self.head.map(Value::from));
        put("face", self.face.clone().map(Value::from));
        put("fill", self.fill.map(Value::from));
        put("ground", self.ground.map(Value::from));
        put("size", self.size.map(Value::from));
        put("blend", self.blend.map(Value::from));
        put("ease", self.ease.clone().map(Value::from));
        put("bob", self.bob.map(Value::from));
        put("fps", self.fps.map(Value::from));
        put("boil", self.boil.map(Value::from));
    }
}

/// The template's pose table, which the app reads too.
pub fn poses() -> Map<String, Value> {
    let html = crate::graphics::templates::find(TEMPLATE)
        .map(|t| t.html())
        .unwrap_or_default();
    let start = html
        .find("id=\"stickman-poses\">")
        .map(|i| i + "id=\"stickman-poses\">".len());
    let table = start
        .and_then(|s| html[s..].find("</script>").map(|e| &html[s..s + e]))
        .unwrap_or("{}");
    serde_json::from_str(table).unwrap_or_default()
}

/// What a figure does in a shot, from the words of its `what`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Action {
    Wave,
    Point,
    PointUp,
    WalkIn,
    WalkOut,
    Walk,
    RunIn,
    RunOut,
    Run,
    Jump,
    Sit,
    Think,
    Shrug,
    Cheer,
    Sad,
    Angry,
    Scared,
    Fall,
    Laugh,
    Nod,
    Facepalm,
    HandsOnHips,
    Crouch,
}

/// The word stems that start an action, first found wins.
const ACTIONS: &[(&[&str], Action)] = &[
    (&["facepalm"], Action::Facepalm),
    (
        &[
            "hands on hips",
            "hands on his hips",
            "hands on her hips",
            "confident",
        ],
        Action::HandsOnHips,
    ),
    (
        &["points up", "pointing up", "points at the sky"],
        Action::PointUp,
    ),
    (
        &["walks in", "walks on", "comes in", "enters", "arrives"],
        Action::WalkIn,
    ),
    (
        &["walks off", "walks out", "walks away", "leaves", "exits"],
        Action::WalkOut,
    ),
    (&["runs in", "rushes in"], Action::RunIn),
    (
        &["runs off", "runs out", "runs away", "flees", "escapes"],
        Action::RunOut,
    ),
    (&["wave", "waving", "hello", "greet"], Action::Wave),
    (&["point", "shows", "presents"], Action::Point),
    (&["walk", "steps", "strolls", "paces"], Action::Walk),
    (&["run", "sprint", "rush", "chase"], Action::Run),
    (&["jump", "leap", "hop "], Action::Jump),
    (&["sit ", "sits", "sitting", "seated"], Action::Sit),
    (
        &["think", "wonder", "ponder", "confused", "puzzled"],
        Action::Think,
    ),
    (&["shrug"], Action::Shrug),
    (
        &[
            "cheer", "celebrat", "win ", "wins ", "won ", "victory", "yay", "happy",
        ],
        Action::Cheer,
    ),
    (
        &[
            "sad", "cry ", "cries", "crying", "upset", "lonely", "lose ", "loses", "lost ",
        ],
        Action::Sad,
    ),
    (
        &["angry", "mad ", "furious", "rage", "yell", "shout"],
        Action::Angry,
    ),
    (
        &[
            "scared",
            "afraid",
            "fear",
            "shock",
            "surprise",
            "panic",
            "terrified",
        ],
        Action::Scared,
    ),
    (&["fall", "falls", "trip", "slip", "collapse"], Action::Fall),
    (&["laugh", "giggle", "lol "], Action::Laugh),
    (&["nod ", "nods", "nodding", "agree"], Action::Nod),
    (&["crouch", "hide", "sneak", "duck"], Action::Crouch),
];

/// The first action the words name: each stem starts a word.
fn action_in(words: &str) -> Option<Action> {
    let padded = format!(
        " {} ",
        words.to_lowercase().replace(['.', ',', '!', '?', ';'], " ")
    );
    ACTIONS
        .iter()
        .flat_map(|(stems, action)| stems.iter().map(move |s| (*s, *action)))
        .filter_map(|(stem, action)| {
            padded
                // A stem ending in a space is a whole word ("win " is not "window").
                .find(&format!(" {stem}"))
                .map(|at| (at, stem.len(), action))
        })
        // The earliest in the sentence; at one place the longest stem ("walks in" over "walk").
        .min_by_key(|(at, len, _)| (*at, std::cmp::Reverse(*len)))
        .map(|(_, _, action)| action)
}

/// Where `word` first stands as a whole word in `text`.
fn word_at(text: &str, word: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(found) = text[from..].find(word) {
        let at = from + found;
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        if !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric) {
            return Some(at);
        }
        from = at + word.len();
    }
    None
}

/// What each figure does: the words after its name (to the next name), else the whole `what`
/// for the first figure.
fn actions(what: &str, names: &[String]) -> Vec<Option<Action>> {
    let lower = what.to_lowercase();
    let mut at: Vec<(usize, usize)> = names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| {
            let n = n.trim().to_lowercase();
            (!n.is_empty()).then(|| word_at(&lower, &n).map(|p| (p, i)))?
        })
        .collect();
    at.sort_unstable();
    let mut out = vec![None; names.len()];
    for (k, (pos, i)) in at.iter().enumerate() {
        let end = at.get(k + 1).map_or(lower.len(), |(p, _)| *p);
        out[*i] = action_in(&lower[*pos..end]);
    }
    if at.is_empty() && !out.is_empty() {
        out[0] = action_in(&lower);
    }
    out
}

/// A key pose: who, when, which pose, and where it walks to.
#[derive(Clone, Debug, PartialEq)]
struct Move {
    who: usize,
    at: f64,
    pose: String,
    x: Option<f64>,
}

impl Move {
    fn json(&self) -> Value {
        let mut v = json!({ "who": self.who, "at": round(self.at), "pose": self.pose });
        if let Some(x) = self.x {
            v["x"] = json!(round(x));
        }
        v
    }
}

fn round(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// The key poses of one figure's action over a shot `len` seconds long, from `rest` at `x`.
fn act(who: usize, action: Action, rest: &str, x: f64, len: f64) -> Vec<Move> {
    let m = |at: f64, pose: &str| Move {
        who,
        at: at.min(len).max(0.0),
        pose: pose.into(),
        x: None,
    };
    let walk = |at: f64, pose: &str, to: f64| Move {
        who,
        at,
        pose: pose.into(),
        x: Some(to),
    };
    // Off the frame on the side it comes from or goes to.
    let side = if x <= 0.5 { -0.15 } else { 1.15 };
    let start = 0.3_f64.min(len * 0.1);
    let mut out = Vec::new();
    match action {
        Action::Wave => {
            let mut t = start;
            let mut up = true;
            while t < (start + 1.6).min(len - 0.3) {
                out.push(m(t, if up { "wave1" } else { "wave2" }));
                up = !up;
                t += 0.35;
            }
            out.push(m(t, rest));
        }
        Action::Point => out.push(m(start, "point")),
        Action::PointUp => out.push(m(start, "point_up")),
        Action::Sit => out.push(m(0.0, "sit")),
        Action::Think => out.push(m(0.0, "think")),
        Action::Sad => out.push(m(0.0, "sad")),
        Action::Angry => out.push(m(start, "angry")),
        Action::Scared => out.push(m(start, "scared")),
        Action::Facepalm => out.push(m(start, "facepalm")),
        Action::HandsOnHips => out.push(m(0.0, "hands_hips")),
        Action::Crouch => out.push(m(0.0, "crouch")),
        Action::Shrug => {
            out.push(m(start, "shrug"));
            out.push(m(start + 1.2, rest));
        }
        Action::Cheer | Action::Laugh | Action::Nod => {
            let (a, b, beat) = match action {
                Action::Cheer => ("cheer", "open", 0.45),
                Action::Laugh => ("laugh", "stand", 0.3),
                _ => ("nod", "stand", 0.4),
            };
            let mut t = start;
            let mut first = true;
            // A burst of two seconds at most, then it holds the first pose.
            while t < (start + 2.0).min(len - 0.2) {
                out.push(m(t, if first { a } else { b }));
                first = !first;
                t += beat;
            }
            out.push(m(t, a));
        }
        Action::Jump => {
            out.push(m(start, "crouch"));
            out.push(m(start + 0.3, "jump"));
            out.push(m(start + 0.75, "crouch"));
            out.push(m(start + 1.0, rest));
        }
        Action::Fall => {
            out.push(m(start, "scared"));
            out.push(m(start + 0.35, "fall"));
            out.push(m(start + 0.7, "lie"));
        }
        Action::WalkIn | Action::RunIn => {
            let pose = if action == Action::WalkIn {
                "walk"
            } else {
                "run"
            };
            let arrive = (len * if action == Action::WalkIn { 0.45 } else { 0.25 }).max(0.5);
            // It starts off the frame, walks to its place, then stands.
            out.push(walk(0.0, pose, side));
            out.push(walk(0.001, pose, x));
            out.push(m(arrive, rest));
        }
        Action::WalkOut | Action::RunOut => {
            let pose = if action == Action::WalkOut {
                "walk"
            } else {
                "run"
            };
            let off = len * 0.3;
            out.push(walk(off, pose, side));
            out.push(m(len, rest));
        }
        Action::Walk | Action::Run => {
            let pose = if action == Action::Walk {
                "walk"
            } else {
                "run"
            };
            let to = if x < 0.5 { x + 0.25 } else { x - 0.25 };
            out.push(walk(0.0, pose, to));
            out.push(m(len, rest));
        }
    }
    out
}

/// Where `n` figures stand across the frame, and which way each faces (1 right, -1 left, 0 the
/// viewer): one faces the viewer, two face each other, more face the middle.
pub fn places(n: usize) -> Vec<(f64, i8)> {
    match n {
        0 => Vec::new(),
        1 => vec![(0.5, 0)],
        2 => vec![(0.34, 1), (0.66, -1)],
        _ => (0..n)
            .map(|i| {
                let x = (i as f64 + 1.0) / (n as f64 + 1.0);
                let facing = if (x - 0.5).abs() < 0.05 {
                    0
                } else if x < 0.5 {
                    1
                } else {
                    -1
                };
                (x, facing)
            })
            .collect(),
    }
}

/// The mouth shapes a word's letters make, in order, at most one every [`SHAPE_S`] of it.
pub fn mouth_shapes(word: &str, seconds: f64) -> Vec<&'static str> {
    let mut shapes: Vec<&'static str> = Vec::new();
    let mut chars = word.chars().flat_map(char::to_lowercase).peekable();
    while let Some(c) = chars.next() {
        let shape = match c {
            'a' | 'á' | 'α' | 'ά' => "a",
            'e' | 'i' | 'y' | 'é' | 'í' | 'ε' | 'έ' | 'η' | 'ή' | 'ι' | 'ί' | 'υ' => "e",
            'o' | 'ó' | 'ο' | 'ό' | 'ω' | 'ώ' => "o",
            'u' | 'w' | 'ú' => "u",
            'm' | 'b' | 'p' | 'μ' | 'π' | 'β' => "m",
            'f' | 'v' | 'φ' => "f",
            _ => continue,
        };
        // "oo", "ee": one shape.
        if shapes.last() != Some(&shape) {
            shapes.push(shape);
        }
        if c == 'o' && chars.peek() == Some(&'u') {
            chars.next();
        }
    }
    if shapes.is_empty() {
        shapes.push("e");
    }
    let most = ((seconds / SHAPE_S).floor() as usize).max(1);
    if shapes.len() > most {
        // Keep the open ones first: a short word still opens.
        let step = shapes.len() as f64 / most as f64;
        shapes = (0..most)
            .map(|k| shapes[(k as f64 * step) as usize])
            .collect();
    }
    shapes
}

/// One figure's mouth over the words it says, in shot seconds: [[who, at, shape], ...].
fn talk(who: usize, words: &[(f64, f64, &str)]) -> Vec<Value> {
    let mut out = Vec::new();
    for (k, (start, end, text)) in words.iter().enumerate() {
        let shapes = mouth_shapes(text, end - start);
        let each = (end - start) / shapes.len() as f64;
        for (j, shape) in shapes.iter().enumerate() {
            out.push(json!([who, round(start + each * j as f64), shape]));
        }
        let next = words.get(k + 1).map_or(f64::INFINITY, |w| w.0);
        if next - end >= MOUTH_REST_S {
            out.push(json!([who, round(*end), "rest"]));
        }
    }
    out
}

/// Hand gestures on a talker's words: one at the first word and then on a long word or after a
/// pause, at least `gap` apart; back to `rest` once it stops talking.
fn gestures(who: usize, words: &[(f64, f64, &str)], rest: &str, gap: f64) -> Vec<Move> {
    let mut out: Vec<Move> = Vec::new();
    let mut last = f64::NEG_INFINITY;
    let mut k = 0;
    for (i, (start, end, text)) in words.iter().enumerate() {
        let after_pause = i == 0 || start - words[i - 1].1 > 0.25;
        let long = text.chars().filter(|c| c.is_alphanumeric()).count() >= 5;
        if start - last >= gap && (after_pause || long) {
            out.push(Move {
                who,
                at: (start - 0.1).max(0.0),
                pose: GESTURES[k % GESTURES.len()].into(),
                x: None,
            });
            k += 1;
            last = *start;
        }
        let next = words.get(i + 1).map_or(f64::INFINITY, |w| w.0);
        if next - end > TALK_DONE_S && out.last().is_some_and(|m| m.pose != rest) {
            out.push(Move {
                who,
                at: end + 0.3,
                pose: rest.into(),
                x: None,
            });
            // Talking again after a rest starts with a gesture.
            last = f64::NEG_INFINITY;
        }
    }
    out
}

/// The camera keys for a shot's `camera` words, looking at figure `on` (its head for a close
/// one): none for a held camera or no words.
fn camera(words: &str, len: f64, focus: f64) -> (Vec<Value>, f64) {
    let words = words.to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| words.contains(w));
    let shake = if has(&["shake", "shaky", "handheld", "hand-held"]) {
        0.35
    } else {
        0.0
    };
    let keys = if words.trim().is_empty() || has(&["held", "hold", "static", "still", "locked"]) {
        Vec::new()
    } else if has(&["close", "face"]) {
        vec![
            json!({"at": 0, "zoom": 1.9, "on": 0}),
            json!({"at": round(len), "zoom": 2.0, "on": 0}),
        ]
    } else if has(&["push", "zoom in", "dolly in", "move in"]) {
        vec![
            json!({"at": 0, "zoom": 1, "x": round(focus), "y": 0.5}),
            json!({"at": round(len), "zoom": 1.3, "x": round(focus), "y": 0.5}),
        ]
    } else if has(&["pull", "zoom out", "dolly out", "reveal"]) {
        vec![
            json!({"at": 0, "zoom": 1.35, "x": round(focus), "y": 0.5}),
            json!({"at": round(len), "zoom": 1, "x": 0.5, "y": 0.5}),
        ]
    } else if has(&["pan left"]) {
        vec![
            json!({"at": 0, "zoom": 1.15, "x": 0.6, "y": 0.5}),
            json!({"at": round(len), "zoom": 1.15, "x": 0.4, "y": 0.5}),
        ]
    } else if has(&["pan", "track", "follow"]) {
        vec![
            json!({"at": 0, "zoom": 1.15, "x": 0.4, "y": 0.5}),
            json!({"at": round(len), "zoom": 1.15, "x": 0.6, "y": 0.5}),
        ]
    } else if has(&["wide"]) {
        vec![json!({"at": 0, "zoom": 0.9, "x": 0.5, "y": 0.5})]
    } else {
        Vec::new()
    };
    (keys, shake)
}

/// One figure as the template takes it, from its place and the character's block (GEN-2:
/// `color` a role, `line`, `head`, `scale`, `pose`, `x`, `facing`).
fn figure(name: &str, place: (f64, i8), block: Option<&Value>) -> (Value, String, f64) {
    let mut out = json!({ "name": name, "x": place.0, "facing": place.1 });
    let mut rest = "stand".to_string();
    let mut x = place.0;
    if let Some(Value::Object(block)) = block {
        for key in ["color", "line", "head", "scale", "facing"] {
            if let Some(v) = block.get(key) {
                out[key] = v.clone();
            }
        }
        if let Some(bx) = block.get("x").and_then(Value::as_f64) {
            x = bx.clamp(0.0, 1.0);
            out["x"] = json!(x);
        }
        if let Some(pose) = block.get("pose").and_then(Value::as_str) {
            let key = pose.trim().to_lowercase().replace([' ', '-'], "_");
            let key = if key == "hands_on_hips" {
                "hands_hips".into()
            } else {
                key
            };
            // A still pose of the table; a cycle (walk, run) is not a pose to stand in.
            if poses().get(&key).is_some_and(|p| p.get("cycle").is_none()) {
                rest = key;
            }
        }
    }
    if rest != "stand" {
        out["pose"] = json!(rest);
    }
    (out, rest, x)
}

/// The stickman shot: the figures, their key poses from the shot's `what` and gestures on the
/// voice, each mouth on its words, and the camera.
pub fn make(spec: &ShotSpec, length_us: u64, settings: &Settings) -> Result<VideoGraphic, String> {
    settings.validate()?;
    let len = length_us as f64 / 1e6;
    let mut names: Vec<String> = spec.characters.iter().map(|c| c.name.clone()).collect();
    if names.len() > MOST_FIGURES {
        return Err(format!(
            "A stickman shot has {MOST_FIGURES} figures at most (this one names {})",
            names.len()
        ));
    }
    let unnamed = names.is_empty();
    if unnamed {
        names.push(String::new());
    }
    let places = places(names.len());
    let mut figures = Vec::new();
    let mut rests = Vec::new();
    let mut xs = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let block = spec.characters.get(i).and_then(|c| c.block.as_ref());
        let (fig, rest, x) = figure(name, places[i], block);
        figures.push(fig);
        rests.push(rest);
        xs.push(x);
    }
    let acted = actions(&spec.shot.what, &names);
    let gap = settings.gesture_gap.unwrap_or(GESTURE_GAP_S);
    let mut moves = Vec::new();
    let mut mouths = Vec::new();
    for (i, name) in names.iter().enumerate() {
        // Its words: its own lines, or the narrator's through the first figure when set.
        let said: Vec<(f64, f64, &str)> = spec
            .words
            .iter()
            .filter(|w| {
                (!name.is_empty() && w.speaker.eq_ignore_ascii_case(name))
                    || (i == 0
                        && settings.narrator_talks
                        && w.speaker.eq_ignore_ascii_case(super::genre::NARRATOR))
            })
            .filter_map(|w| shot_time(w, spec.at_us, len))
            .collect();
        mouths.extend(talk(i, &said));
        match acted[i] {
            Some(action) => moves.extend(act(i, action, &rests[i], xs[i], len)),
            None => moves.extend(gestures(i, &said, &rests[i], gap)),
        }
    }
    let focus = xs.iter().sum::<f64>() / xs.len() as f64;
    let (keys, shake) = camera(&spec.shot.camera, len, focus);
    let mut variables = Map::new();
    variables.insert(
        "figures".into(),
        Value::from(Value::Array(figures).to_string()),
    );
    variables.insert(
        "moves".into(),
        Value::from(Value::Array(moves.iter().map(Move::json).collect()).to_string()),
    );
    variables.insert("talk".into(), Value::from(Value::Array(mouths).to_string()));
    variables.insert("camera".into(), Value::from(Value::Array(keys).to_string()));
    if shake > 0.0 {
        variables.insert("shake".into(), Value::from(shake));
    }
    settings.variables(&mut variables);
    Ok(VideoGraphic {
        from: ShortGraphicFrom::Template {
            template: TEMPLATE.into(),
        },
        at_us: spec.at_us,
        length_us: Some(length_us),
        name: Some(spec.shot.what.trim().chars().take(60).collect()),
        variables,
        html: None,
    })
}

/// A word in the shot's own seconds, cut to the shot; none outside it.
fn shot_time(w: &SpokenWord, at_us: u64, len: f64) -> Option<(f64, f64, &str)> {
    let start = (w.start_us as f64 - at_us as f64) / 1e6;
    let end = (w.end_us as f64 - at_us as f64) / 1e6;
    (end > 0.0 && start < len).then(|| (start.max(0.0), end.min(len), w.text.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceless::script::Shot;
    use crate::faceless::shots::ShotCharacter;

    fn spec(what: &str, who: &[&str], camera: &str, words: Vec<SpokenWord>) -> ShotSpec {
        ShotSpec {
            shot: Shot {
                what: what.into(),
                camera: camera.into(),
                seconds: Some(5.0),
                maker: Some("stickman".into()),
                characters: who.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            at_us: 10_000_000,
            characters: who
                .iter()
                .map(|n| ShotCharacter {
                    name: n.to_string(),
                    block: None,
                })
                .collect(),
            words,
        }
    }

    fn word(text: &str, start: f64, end: f64, speaker: &str) -> SpokenWord {
        SpokenWord {
            text: text.into(),
            start_us: (start * 1e6) as u64,
            end_us: (end * 1e6) as u64,
            speaker: speaker.into(),
        }
    }

    fn parsed(clip: &VideoGraphic, id: &str) -> Value {
        serde_json::from_str(clip.variables[id].as_str().unwrap()).unwrap()
    }

    #[test]
    fn every_pose_the_maker_names_is_in_the_templates_table() {
        let table = poses();
        assert!(table.len() >= 20, "{table:?}");
        let mut named: Vec<String> = GESTURES.iter().map(|g| g.to_string()).collect();
        for action in ACTIONS.iter().map(|(_, a)| *a) {
            for m in act(0, action, "stand", 0.5, 6.0) {
                named.push(m.pose);
            }
        }
        for pose in named {
            assert!(table.contains_key(&pose), "{pose} is not in the template");
        }
    }

    #[test]
    fn the_words_of_a_shot_start_each_figures_action() {
        let names = ["Ana".to_string(), "Bo".to_string()];
        assert_eq!(
            actions("Ana waves at Bo, who shrugs", &names),
            [Some(Action::Wave), Some(Action::Shrug)]
        );
        assert_eq!(
            actions("A man walks in and sits", &[String::new()]),
            [Some(Action::WalkIn)]
        );
        assert_eq!(action_in("he runs away from the dog"), Some(Action::RunOut));
        assert_eq!(action_in("standing quietly"), None);
        // "win" is a word, not the start of "window".
        assert_eq!(action_in("looks out of the window"), None);
    }

    #[test]
    fn a_walk_in_starts_off_the_frame_and_ends_standing() {
        let clip = make(
            &spec("Ana walks in", &["Ana"], "", vec![]),
            5_000_000,
            &Settings::default(),
        )
        .unwrap();
        let moves = parsed(&clip, "moves");
        let moves = moves.as_array().unwrap();
        assert_eq!(moves[0]["x"], -0.15);
        assert_eq!(moves[1]["x"], 0.5);
        assert_eq!(moves.last().unwrap()["pose"], "stand");
        assert!(
            matches!(&clip.from, ShortGraphicFrom::Template { template } if template == TEMPLATE)
        );
    }

    #[test]
    fn mouths_follow_the_letters_of_each_word_and_close_in_pauses() {
        assert_eq!(mouth_shapes("mama", 0.5), ["m", "a", "m", "a"]);
        assert_eq!(mouth_shapes("food", 0.5), ["f", "o"]);
        assert_eq!(mouth_shapes("strength", 0.1), ["e"]);
        assert_eq!(mouth_shapes("Καλημέρα", 0.6), ["a", "e", "m", "e", "a"]);
        // A short word shows one shape however many letters it has.
        assert_eq!(mouth_shapes("beautiful", 0.08).len(), 1);
        let words = vec![
            word("Hello", 10.2, 10.6, "Ana"),
            word("there", 10.6, 10.9, "Ana"),
            word("Bo", 11.5, 11.8, "Bo"),
        ];
        let clip = make(
            &spec("Ana and Bo talk", &["Ana", "Bo"], "", words),
            5_000_000,
            &Settings::default(),
        )
        .unwrap();
        let talk = parsed(&clip, "talk");
        let talk = talk.as_array().unwrap();
        let ana: Vec<&Value> = talk.iter().filter(|k| k[0] == 0).collect();
        assert_eq!(ana[0][1], 0.2);
        // No pause between her two words; closed after the second.
        assert!(ana.iter().filter(|k| k[2] == "rest").count() == 1);
        assert_eq!(ana.last().unwrap()[1], 0.9);
        let bo: Vec<&Value> = talk.iter().filter(|k| k[0] == 1).collect();
        assert_eq!(bo[0][1], 1.5);
        // The narrator moves no mouth unless the genre says so.
        let told = vec![word("Once", 10.0, 10.4, "narrator")];
        let quiet = make(
            &spec("A man", &[], "", told.clone()),
            5_000_000,
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(parsed(&quiet, "talk"), json!([]));
        let telling = Settings {
            narrator_talks: true,
            ..Settings::default()
        };
        let speaks = make(&spec("A man", &[], "", told), 5_000_000, &telling).unwrap();
        assert_eq!(parsed(&speaks, "talk").as_array().unwrap().len(), 3);
    }

    #[test]
    fn a_talker_gestures_on_the_voice_and_rests_after() {
        let words: Vec<SpokenWord> = [
            ("So", 0.0),
            ("here", 0.2),
            ("is", 0.4),
            ("the", 0.5),
            ("problem", 0.6),
            ("nobody", 1.1),
            ("talks", 1.5),
            ("about", 1.8),
            ("anymore", 2.2),
        ]
        .iter()
        .map(|(w, s)| word(w, 10.0 + s, 10.0 + s + 0.18, "Ana"))
        .collect();
        let clip = make(
            &spec("Ana explains", &["Ana"], "", words),
            5_000_000,
            &Settings::default(),
        )
        .unwrap();
        let moves = parsed(&clip, "moves");
        let poses: Vec<(f64, &str)> = moves
            .as_array()
            .unwrap()
            .iter()
            .map(|m| (m["at"].as_f64().unwrap(), m["pose"].as_str().unwrap()))
            .collect();
        assert_eq!(poses[0], (0.0, "talk"));
        assert_eq!(poses[1].1, "explain");
        assert!(poses[1].0 - poses[0].0 >= 1.3);
        assert_eq!(poses.last().unwrap().1, "stand");
    }

    #[test]
    fn figures_face_each_other_and_take_their_blocks() {
        assert_eq!(places(1), [(0.5, 0)]);
        assert_eq!(places(2), [(0.34, 1), (0.66, -1)]);
        assert_eq!(places(3)[1], (0.5, 0));
        let mut s = spec("Ana and Bo", &["Ana", "Bo"], "", vec![]);
        s.characters[0].block =
            Some(json!({"color": "accent", "line": 5, "pose": "hands on hips"}));
        let clip = make(&s, 5_000_000, &Settings::default()).unwrap();
        let figures = parsed(&clip, "figures");
        assert_eq!(figures[0]["color"], "accent");
        assert_eq!(figures[0]["pose"], "hands_hips");
        assert_eq!(figures[1]["facing"], -1);
        let crowd = spec("x", &["a", "b", "c", "d", "e"], "", vec![]);
        assert!(make(&crowd, 5_000_000, &Settings::default()).is_err());
    }

    #[test]
    fn the_camera_and_the_look_come_from_the_shot_and_the_genre() {
        let close = make(
            &spec("Ana", &["Ana"], "close up", vec![]),
            4_000_000,
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(parsed(&close, "camera")[0]["on"], 0);
        let push = make(
            &spec("Ana", &["Ana"], "slow push in", vec![]),
            4_000_000,
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(parsed(&push, "camera")[1]["zoom"], 1.3);
        let held = make(
            &spec("Ana", &["Ana"], "held", vec![]),
            4_000_000,
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(parsed(&held, "camera"), json!([]));
        let shaky = make(
            &spec("Ana", &["Ana"], "handheld shake", vec![]),
            4_000_000,
            &Settings::default(),
        )
        .unwrap();
        assert_eq!(shaky.variables["shake"], 0.35);
        // Only what the genre sets reaches the template; the rest stays the template's.
        let drawn = Settings {
            fps: Some(12.0),
            boil: Some(0.4),
            ease: Some("snap".into()),
            ..Settings::default()
        };
        let clip = make(&spec("Ana", &["Ana"], "", vec![]), 4_000_000, &drawn).unwrap();
        assert_eq!(clip.variables["fps"], 12.0);
        assert_eq!(clip.variables["ease"], "snap");
        assert!(!clip.variables.contains_key("line"));
        let bad = Settings {
            ease: Some("bouncy".into()),
            ..Settings::default()
        };
        assert!(make(&spec("Ana", &["Ana"], "", vec![]), 4_000_000, &bad).is_err());
        // Every variable the maker writes is one the template declares.
        let declared: Vec<String> = crate::graphics::parse_declarations(
            crate::graphics::templates::find(TEMPLATE).unwrap().html(),
        )
        .unwrap()
        .into_iter()
        .map(|d| d.id)
        .collect();
        for key in clip.variables.keys().chain(shaky.variables.keys()) {
            assert!(declared.contains(key), "{key}");
        }
    }

    /// A two-figure talk to look at: `STICKMAN_VARS=<file> cargo test --lib
    /// stickman_demo_vars -- --ignored`, then render with `KIT4_ONLY=stickman KIT4_VARS=<file>`
    /// and the ignored `template_stills_real`.
    #[test]
    #[ignore]
    fn stickman_demo_vars() {
        let out = std::env::var("STICKMAN_VARS").expect("set STICKMAN_VARS");
        let lines = [
            (
                "Ana",
                "Did you see what happened to the bridge this morning",
                0.3,
            ),
            ("Bo", "No what happened", 3.4),
            ("Ana", "It folded up like paper", 4.9),
        ];
        let mut words = Vec::new();
        for (who, line, start) in lines {
            let mut t = 10.0 + start;
            for w in line.split(' ') {
                let len = 0.09 + 0.045 * w.len() as f64;
                words.push(word(w, t, t + len, who));
                t += len + 0.05;
            }
        }
        let mut s = spec(
            "Ana and Bo talk on the street",
            &["Ana", "Bo"],
            "slow push in",
            words,
        );
        s.characters[1].block = Some(json!({"color": "accent"}));
        let clip = make(&s, 7_000_000, &Settings::default()).unwrap();
        std::fs::write(&out, serde_json::to_vec_pretty(&clip.variables).unwrap()).unwrap();
    }
}
