//! Which graphics a genre uses and when (KIT-13, KIT-15): a preset's scene types, each a job and
//! the words that call for it, and the playbook of the video they were read from. How they look
//! is the style's: a style may bring a graphic of its own for a few of them
//! ([`crate::style::Style::own_graphics`]), so any genre can wear any style.
use serde::{Deserialize, Serialize};

const MAX_KINDS: usize = 24;
const MAX_KIND_GRAPHICS: usize = 8;
const MAX_EXAMPLES: usize = 3;
/// The most graphics a playbook's timeline holds (a long reference, every graphic).
const MAX_STRETCHES: usize = 400;
const MAX_ITEMS: usize = 12;
const MAX_LINE_CHARS: usize = 240;
const MAX_NAME_CHARS: usize = 40;

/// A scene type of a genre (KIT-13, KIT-15): the reason a graphic is there first, then how it looks.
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

/// `lines` (the preset's `what`) within the limits.
fn lines(what: &str, lines: &[String]) -> Result<(), String> {
    if lines.len() > MAX_ITEMS {
        return Err(format!("Keep at most {MAX_ITEMS} {what}"));
    }
    match lines
        .iter()
        .find(|l| l.trim().is_empty() || l.chars().count() > MAX_LINE_CHARS)
    {
        Some(_) => Err(format!(
            "Each of the preset's {what} is one line of 1 to {MAX_LINE_CHARS} characters"
        )),
        None => Ok(()),
    }
}

fn short_text(what: &str, value: &str, max: usize) -> Result<(), String> {
    if value.chars().count() > max {
        Err(format!(
            "The preset's {what} must be at most {max} characters"
        ))
    } else {
        Ok(())
    }
}

/// Checks a preset's scene types and playbook.
pub fn validate(kinds: &[GraphicKind], playbook: &Playbook) -> Result<(), String> {
    check_kinds(kinds)?;
    check_playbook(playbook, kinds)
}

/// The scene type called `name` (any case).
pub fn find<'a>(kinds: &'a [GraphicKind], name: &str) -> Option<&'a GraphicKind> {
    kinds
        .iter()
        .find(|k| k.name.eq_ignore_ascii_case(name.trim()))
}

fn kind(name: &str, graphics: &[&str], trigger: &str) -> GraphicKind {
    GraphicKind {
        name: name.into(),
        trigger: trigger.into(),
        graphics: graphics.iter().map(|g| g.to_string()).collect(),
        ..Default::default()
    }
}

/// A gaming myth video's graphics (the GTA 6 preset).
pub(super) fn myths() -> Vec<GraphicKind> {
    vec![
        kind("myth opener", &["swoosh-title"], "Each myth's start, on the cut into it: its number."),
        kind("myth", &["myth-card"], "Each myth as it is first said: its number and the myth typed in step with the voice, beside the action. One card a myth."),
        kind("verdict", &["myth-verdict"], "The word that settles a myth: busted or confirmed, with a tint before it."),
        kind("quick verdict", &["check-verdict"], "A myth settled in passing or over the camera, the background flashing behind the person."),
        kind("reaction", &["sticker"], "A joke, fail or shock: a reaction picture or one word, at most one every 10 seconds."),
        kind("cut hit", &["flash-cut", "energy-burst"], "A cut to a new place, its covered moment on the cut (energy-burst on the first frame)."),
        kind("buttons", &["pad-buttons"], "A how-to: the controller buttons as they are said."),
        kind("big hit", &["lightning", "scratch-hit"], "The biggest hits: a crash or a fall (scratch-hit under a cross)."),
    ]
}

/// An explaining video's graphics (the tutorial preset).
pub(super) fn explains() -> Vec<GraphicKind> {
    vec![
        kind("map", &["video-map"], "The parts of the video, said early (`current` 0), then back at the start of each part with its number."),
        kind("part", &["title", "scene-title"], "A new section, where there is no map."),
        kind("step", &["step"], "A numbered step."),
        kind("process", &["steps-link"], "A process told step by step."),
        kind("in and out", &["in-and-out"], "What a tool is given and what it makes from it."),
        kind("levels", &["levels"], "Levels, tiers or places."),
        kind("parts of a picture", &["labelled-picture"], "The parts of one thing explained one by one: a screen, a machine, a plan."),
        kind("comparison", &["this-or-that"], "Two things set against each other, a way chosen."),
        kind("table", &["table"], "A few things described by the same questions: price, use, limits."),
        kind("change", &["before-after"], "One thing in a new state: before and after."),
        kind("proof", &["proof-around"], "A claim with many real examples of it."),
        kind("not needed", &["crossed-out"], "Things the viewer can drop."),
        kind("share", &["share-grid"], "How rare or common something is: one in a hundred."),
        kind("number", &["count-up"], "One number worth seeing."),
        kind("person", &["profile-card"], "A person named for the first time, with real values about them."),
        kind("stack", &["items-stack"], "Things that add up."),
        kind("chat", &["prompt-reply"], "What the speaker asks an agent or app."),
        kind("key point", &["key-point"], "A rule worth remembering."),
        kind("recap", &["recap", "end-card"], "The end: what was covered."),
        kind("ask", &["video-page"], "The speaker asks for a like or a subscribe, once a video."),
    ]
}

/// A told story's graphics (both faceless presets).
pub(super) fn story() -> Vec<GraphicKind> {
    vec![
        kind("headline", &["headline"], "The opening and each turn of the story: what happened in one line, one word marked."),
        kind("source", &["quote"], "A report's own words, the key clause marked and a margin note on what it means."),
        kind("claim", &["verdict"], "A claim the story tests: its evidence, then the verdict stamp on the spoken word."),
        kind("comparison", &["bars"], "Numbers side by side, bars growing on the spoken word."),
        kind("trend", &["chart"], "A number over time, the line drawing to the point that matters."),
        kind("history", &["dates"], "When things happened: dated events, each landing in turn."),
        kind("number", &["count-up"], "One number the narration gives, counted up with its unit and source."),
        kind("sequence", &["steps-link"], "Events in order or a process, each step joined as it is said."),
        kind("stack", &["items-stack"], "Things that add up, landing one on another."),
        kind("change", &["before-after"], "One object in a new state: before and after."),
        kind("person", &["profile-card"], "A person named for the first time, with real values about them."),
        kind("two sides", &["this-or-that"], "Two things that exist together, set side by side."),
        kind("share", &["share-grid"], "How rare or common something is: one in a hundred."),
        kind("picture", &["picture"], "What something looks like: a library illustration, a sourced logo, flag, map or portrait, a screenshot (`file`), or a drawn one (`draw`) only where none fits."),
        kind("consequence", &["key-point"], "The ending: the consequence or the open question, worth repeating."),
    ]
}

fn check_kinds(kinds: &[GraphicKind]) -> Result<(), String> {
    if kinds.len() > MAX_KINDS {
        return Err(format!("Keep at most {MAX_KINDS} kinds"));
    }
    for kind in kinds {
        if kind.name.trim().is_empty() || kind.name.chars().count() > MAX_NAME_CHARS {
            return Err(format!(
                "Name each kind of graphic in 1 to {MAX_NAME_CHARS} characters"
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

fn check_playbook(p: &Playbook, kinds: &[GraphicKind]) -> Result<(), String> {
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
                "\"{}\" is not one of the preset's kinds",
                s.kind
            )));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preset::Preset;
    use serde_json::{json, Value};

    fn preset(value: Value) -> Result<Preset, String> {
        let preset: Preset = serde_json::from_value(value).map_err(|e| e.to_string())?;
        preset.validate().map(|_| preset)
    }

    /// Every graphic a built-in preset names is one the app ships.
    #[test]
    fn the_builtins_name_graphics_that_are_there() {
        for preset in crate::preset::builtin() {
            for kind in &preset.kinds {
                assert!(!kind.graphics.is_empty(), "{}: {}", preset.name, kind.name);
                for graphic in &kind.graphics {
                    crate::graphics::templates::find(graphic).unwrap();
                }
            }
        }
    }

    #[test]
    fn a_playbook_names_its_kinds_and_gives_its_rhythm() {
        let kinds = json!([
            { "name": "count-up", "job": "pin a number", "trigger": "a number" },
            { "name": "card", "trigger": "a rule" }
        ]);
        let made = preset(json!({
            "kinds": kinds,
            "playbook": {
                "lengthS": 60.0,
                "timeline": [
                    { "startS": 10.0, "endS": 13.0, "kind": "count-up" },
                    { "startS": 40.0, "endS": 46.0, "kind": "Card", "full": true }
                ],
                "devices": ["the same bar grows all video"],
                "never": ["two graphics at once"]
            }
        }))
        .unwrap();
        let r = rhythm(&made.playbook.spans(), made.playbook.length_s);
        assert_eq!(r.per_minute, 2.0);
        assert!((r.full_share - 0.1).abs() < 1e-9);
        assert_eq!(r.longest_gap_s, 27.0);
        for bad in [
            json!({ "lengthS": 60.0, "timeline": [{ "startS": 1.0, "endS": 2.0, "kind": "map" }] }),
            json!({ "lengthS": 0.0, "timeline": [{ "startS": 1.0, "endS": 2.0, "kind": "card" }] }),
            json!({ "lengthS": 60.0, "timeline": [{ "startS": 3.0, "endS": 2.0, "kind": "card" }] }),
        ] {
            assert!(preset(json!({ "kinds": kinds, "playbook": bad })).is_err());
        }
    }

    #[test]
    fn kinds_are_kept_within_limits() {
        let many = |n: usize| -> Vec<Value> {
            (0..n)
                .map(|i| json!({ "name": format!("k{i}"), "trigger": "x" }))
                .collect()
        };
        assert!(preset(json!({ "kinds": many(24) })).is_ok());
        for bad in [
            json!(many(25)),
            json!([{ "name": "", "trigger": "x" }]),
            json!([{ "name": "a", "trigger": "x", "graphics": [""] }]),
            json!([{ "name": "a", "trigger": "x", "graphics": vec!["g"; 9] }]),
            json!([{ "name": "a", "trigger": "x", "examples": ["1", "2", "3", "4"] }]),
        ] {
            assert!(preset(json!({ "kinds": bad })).is_err());
        }
    }
}
