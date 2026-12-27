//! Shot makers (GEN-3, docs/ROADMAP.md#gen-3): one contract, a shot spec in and a timeline clip
//! out. A spec is a script's planned shot (what is seen, who, the camera, its seconds) with where
//! it starts and each character's block for the maker. Two makers are built over today's
//! graphics: `graphics` (a template, its main text the shot's `what` and its other example text
//! cleared, rewritten after with `graphic_set`) and `still` (the
//! `picture` template, a library or drawn picture with the FCL-11 depth push). `stickman`
//! ([`super::stickman`]) acts the shot with stick figures on the voice. `scene3d` and `aivideo`
//! are named by genres but not built yet: they refuse.
//!
//! The visuals check reads the genre's pace through [`hold_us`] and [`shortest_us`] and which
//! maker made a graphic through [`maker_of`].
use super::genre::Genre;
use super::script::Shot;
use crate::commands::graphics::{ShortGraphicFrom, VideoGraphic};
use serde_json::{Map, Value};

/// The template the `still` maker draws with.
pub const STILL_TEMPLATE: &str = "picture";

/// One character in a shot, with its block for this maker (GEN-2), if it has one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShotCharacter {
    pub name: String,
    pub block: Option<Value>,
}

/// A word of the voice on the timeline, and who says it ("narrator" for narration).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SpokenWord {
    pub text: String,
    pub start_us: u64,
    pub end_us: u64,
    pub speaker: String,
}

/// What a maker is asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShotSpec {
    pub shot: Shot,
    /// Where it starts on the timeline.
    pub at_us: u64,
    pub characters: Vec<ShotCharacter>,
    /// The voice's words from where it starts (a maker keeps those inside its length).
    pub words: Vec<SpokenWord>,
}

/// A maker of shots: a spec in, a clip to place out.
pub trait ShotMaker {
    fn name(&self) -> &'static str;
    fn make(&self, spec: &ShotSpec, length_us: u64) -> Result<VideoGraphic, String>;
}

/// Today's graphics templates.
pub struct Graphics;
/// A picture with the depth push.
pub struct Still;

/// The text a template leads with, first found: the graphics maker writes the shot's `what` there.
const MAIN_TEXT: [&str; 8] = [
    "statement",
    "headline",
    "claim",
    "quote",
    "title",
    "prompt",
    "action",
    "label",
];

/// A template's text with none of its example left: the shot's `what` in its main text, every
/// other example text cleared. None for a template this build doesn't ship.
fn template_text(template: &str, what: &str) -> Map<String, Value> {
    let mut variables = Map::new();
    let Ok(found) = crate::graphics::templates::find(template) else {
        return variables;
    };
    let texts: Vec<_> = crate::graphics::parse_declarations(found.html())
        .unwrap_or_default()
        .into_iter()
        .filter(|d| d.kind == "string")
        .collect();
    let main = MAIN_TEXT
        .iter()
        .find(|id| texts.iter().any(|d| d.id == **id))
        .copied()
        .or_else(|| texts.first().map(|d| d.id.as_str()));
    for d in &texts {
        if Some(d.id.as_str()) == main {
            variables.insert(d.id.clone(), Value::from(what.trim()));
        } else if d.default.as_str().is_some_and(|t| !t.is_empty()) {
            variables.insert(d.id.clone(), Value::from(""));
        }
    }
    variables
}

fn named(spec: &ShotSpec) -> String {
    spec.shot.what.trim().chars().take(60).collect()
}

impl ShotMaker for Graphics {
    fn name(&self) -> &'static str {
        "graphics"
    }

    fn make(&self, spec: &ShotSpec, length_us: u64) -> Result<VideoGraphic, String> {
        let template = spec
            .shot
            .template
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .ok_or("A graphics shot names its `template`")?;
        match template {
            "blank" => return Err("A graphics shot uses a template, not `blank`".into()),
            STILL_TEMPLATE => return Err("A picture is the `still` maker's shot".into()),
            super::stickman::TEMPLATE => {
                return Err("Stick figures are the `stickman` maker's shot".into())
            }
            _ => {}
        }
        Ok(VideoGraphic {
            from: ShortGraphicFrom::Template {
                template: template.to_string(),
            },
            at_us: spec.at_us,
            length_us: Some(length_us),
            name: Some(named(spec)),
            // No template example text on screen (PR #107's check): the shot's own words.
            variables: template_text(template, &spec.shot.what),
            html: None,
        })
    }
}

/// The depth push for a camera move: none for a held camera, slow or fast as said, else the
/// template's own.
fn push(camera: &str) -> Option<f64> {
    let camera = camera.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| camera.contains(w));
    if camera.trim().is_empty() {
        None
    } else if has(&["still", "static", "hold", "held", "locked", "none"]) {
        Some(0.0)
    } else if has(&["slow", "gentle"]) {
        Some(0.5)
    } else if has(&["fast", "quick"]) {
        Some(1.5)
    } else {
        None
    }
}

impl ShotMaker for Still {
    fn name(&self) -> &'static str {
        "still"
    }

    fn make(&self, spec: &ShotSpec, length_us: u64) -> Result<VideoGraphic, String> {
        let mut variables = Map::new();
        // No template example text on screen: the label and caption are the agent's to write.
        variables.insert("label".into(), Value::from(""));
        variables.insert("caption".into(), Value::from(""));
        if let Some(push) = push(&spec.shot.camera) {
            variables.insert("push".into(), Value::from(push));
        }
        Ok(VideoGraphic {
            from: ShortGraphicFrom::Template {
                template: STILL_TEMPLATE.into(),
            },
            at_us: spec.at_us,
            length_us: Some(length_us),
            name: Some(named(spec)),
            variables,
            html: None,
        })
    }
}

/// The maker of `name`; the ones not built refuse.
pub fn maker(name: &str) -> Result<&'static dyn ShotMaker, String> {
    match name {
        "graphics" => Ok(&Graphics),
        "still" => Ok(&Still),
        "stickman" => Err("The stickman maker needs the genre's settings: use `make`".into()),
        "scene3d" | "aivideo" => Err(format!(
            "The {name} shot maker is not built yet: use graphics or still"
        )),
        _ => Err(format!(
            "No shot maker \"{name}\": {}",
            super::genre::SHOT_MAKERS.join(", ")
        )),
    }
}

/// The maker a shot asks for: its own, else the genre's first.
pub fn maker_name<'a>(shot: &'a Shot, genre: &'a Genre) -> &'a str {
    shot.maker
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .or(genre.shot_makers.first().map(String::as_str))
        .unwrap_or("graphics")
}

/// A shot's clip from its maker: one the genre lists, for the shot's seconds (else the middle
/// of the genre's pace).
pub fn make(spec: &ShotSpec, genre: &Genre) -> Result<VideoGraphic, String> {
    let name = maker_name(&spec.shot, genre);
    if !genre.shot_makers.iter().any(|m| m == name) {
        return Err(format!(
            "This genre's shots are made by {}, not {name}",
            genre.shot_makers.join(", ")
        ));
    }
    let seconds = spec
        .shot
        .seconds
        .filter(|s| s.is_finite() && *s > 0.0)
        .unwrap_or((genre.pace[0] + genre.pace[1]) / 2.0);
    let length_us = (seconds * 1e6).round() as u64;
    if name == "stickman" {
        return super::stickman::make(spec, length_us, &genre.stickman);
    }
    maker(name)?.make(spec, length_us)
}

/// The clips for the planned shots of `scenes` (1-based; none: every scene with shots), back to
/// back from where each scene starts (`starts`, one per scene). `block`: a character's block
/// for a maker (character name, maker name). `words`: the voice on the timeline, in order.
pub fn plan(
    script: &super::script::Script,
    genre: &Genre,
    starts: &[u64],
    scenes: &[usize],
    words: &[SpokenWord],
    block: impl Fn(&str, &str) -> Option<Value>,
) -> Result<Vec<VideoGraphic>, String> {
    let wanted: Vec<usize> = if scenes.is_empty() {
        (1..=script.scenes.len())
            .filter(|n| !script.scenes[n - 1].shots.is_empty())
            .collect()
    } else {
        scenes.to_vec()
    };
    let mut clips = Vec::new();
    for n in wanted {
        let scene = n
            .checked_sub(1)
            .and_then(|i| script.scenes.get(i))
            .ok_or_else(|| format!("No scene {n}"))?;
        if scene.shots.is_empty() {
            return Err(format!("Scene {n} plans no shots"));
        }
        let mut at_us = *starts
            .get(n - 1)
            .ok_or_else(|| format!("Scene {n} is not voiced"))?;
        for (k, shot) in scene.shots.iter().enumerate() {
            let maker = maker_name(shot, genre);
            let spec = ShotSpec {
                shot: shot.clone(),
                at_us,
                characters: shot
                    .characters
                    .iter()
                    .map(|name| ShotCharacter {
                        name: name.clone(),
                        block: block(name, maker),
                    })
                    .collect(),
                words: words.iter().filter(|w| w.end_us > at_us).cloned().collect(),
            };
            let clip = make(&spec, genre).map_err(|e| format!("Scene {n} shot {}: {e}", k + 1))?;
            at_us += clip.length_us.unwrap_or_default();
            clips.push(clip);
        }
    }
    Ok(clips)
}

/// The maker a placed graphic came from, by its template.
pub fn maker_of(template: Option<&str>) -> &'static str {
    match template {
        Some(STILL_TEMPLATE) => "still",
        Some(super::stickman::TEMPLATE) => "stickman",
        _ => "graphics",
    }
}

/// The longest the picture may hold without a change: one and a half times the genre's longest
/// shot (the explainer's 8 s gives the 12 s it always had; an action inside a shot is a change).
pub fn hold_us(genre: &Genre) -> u64 {
    (genre.pace[1] * 1.5 * 1e6).round() as u64
}

/// A shot shorter than this is noted: half the genre's shortest (2.5 s for the explainer).
pub fn shortest_us(genre: &Genre) -> u64 {
    (genre.pace[0] * 0.5 * 1e6).round() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(what: &str, maker: Option<&str>, template: Option<&str>, camera: &str) -> ShotSpec {
        ShotSpec {
            shot: Shot {
                what: what.into(),
                camera: camera.into(),
                seconds: Some(6.0),
                maker: maker.map(Into::into),
                template: template.map(Into::into),
                characters: vec!["Ana".into()],
            },
            at_us: 2_000_000,
            characters: vec![ShotCharacter {
                name: "Ana".into(),
                block: Some(serde_json::json!({"rig": "thin"})),
            }],
            words: Vec::new(),
        }
    }

    #[test]
    fn graphics_and_still_makers_give_clips_for_shot_specs() {
        let explainer = Genre::default();
        let card = make(
            &spec("The price, in bars", Some("graphics"), Some("bars"), ""),
            &explainer,
        )
        .unwrap();
        assert!(
            matches!(&card.from, ShortGraphicFrom::Template { template } if template == "bars")
        );
        assert_eq!((card.at_us, card.length_us), (2_000_000, Some(6_000_000)));
        assert_eq!(card.name.as_deref(), Some("The price, in bars"));

        // The genre's first maker by default; a slow push from the camera; no length, the
        // middle of the pace.
        let mut slow = spec("A data centre at night", None, None, "slow push in");
        slow.shot.seconds = None;
        let still = make(
            &slow,
            &Genre {
                shot_makers: vec!["still".into(), "graphics".into()],
                ..Genre::default()
            },
        )
        .unwrap();
        assert!(
            matches!(&still.from, ShortGraphicFrom::Template { template } if template == "picture")
        );
        assert_eq!(still.length_us, Some(6_500_000));
        assert_eq!(still.variables["push"], 0.5);
        assert_eq!(still.variables["caption"], "");
        let held = make(&spec("x", Some("still"), None, "held"), &explainer).unwrap();
        assert_eq!(held.variables["push"], 0.0);
        let plain = make(&spec("x", Some("still"), None, ""), &explainer).unwrap();
        assert!(!plain.variables.contains_key("push"));

        // A graphics shot needs a real template.
        for template in [None, Some("blank"), Some("picture")] {
            assert!(make(&spec("x", Some("graphics"), template, ""), &explainer).is_err());
        }
    }

    /// A fresh graphics shot shows the shot's words, never a template's example ones.
    #[test]
    fn a_graphics_shot_leaves_no_template_example_text() {
        let dir = tempfile::tempdir().unwrap();
        let explainer = Genre::default();
        for template in crate::graphics::templates::all() {
            // The gaming overlays (a check mark, a stamp) are not explainer shots.
            if matches!(template.name, "blank" | STILL_TEMPLATE | "stickman")
                || crate::graphics::has_own_entrance(template.html())
            {
                continue;
            }
            let what = "Ana finds the letter";
            let made = make(
                &spec(what, Some("graphics"), Some(template.name), ""),
                &explainer,
            )
            .unwrap();
            let asset =
                crate::graphics::create(dir.path(), template.name, None, &made.variables).unwrap();
            let shown =
                crate::graphics::read_source(&crate::graphics::folder(dir.path(), &asset.id))
                    .unwrap()
                    .variables;
            let declared = crate::graphics::parse_declarations(template.html()).unwrap();
            let mut texts = declared.iter().filter(|d| d.kind == "string");
            assert!(
                texts
                    .clone()
                    .any(|d| shown.get(&d.id) == Some(&Value::from(what))),
                "{}: {shown:?}",
                template.name
            );
            let left = texts.find(|d| {
                d.default.as_str().is_some_and(|t| !t.is_empty())
                    && shown.get(&d.id).unwrap_or(&d.default) == &d.default
            });
            assert!(left.is_none(), "{}: {left:?}", template.name);
        }
        let point = make(
            &spec("Keep the plan", Some("graphics"), Some("key-point"), ""),
            &explainer,
        )
        .unwrap();
        assert_eq!(point.variables["statement"], "Keep the plan");
        assert_eq!(point.variables["label"], "");
    }

    #[test]
    fn a_scenes_shots_go_back_to_back_from_where_it_is_said() {
        use crate::faceless::script::{Scene, Script};
        let shot = |what: &str, template: Option<&str>, seconds: f64| Shot {
            what: what.into(),
            seconds: Some(seconds),
            template: template.map(Into::into),
            maker: Some(
                if template.is_some() {
                    "graphics"
                } else {
                    "still"
                }
                .into(),
            ),
            characters: vec!["Ana".into()],
            ..Default::default()
        };
        let script = Script {
            scenes: vec![
                Scene::default(),
                Scene {
                    shots: vec![
                        shot("Ana at her desk", None, 5.0),
                        shot("The bill", Some("bars"), 6.0),
                    ],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let seen = std::cell::RefCell::new(Vec::new());
        let clips = plan(
            &script,
            &Genre::default(),
            &[0, 9_000_000],
            &[],
            &[],
            |name, maker| {
                seen.borrow_mut().push(format!("{name}/{maker}"));
                None
            },
        )
        .unwrap();
        let starts: Vec<u64> = clips.iter().map(|c| c.at_us).collect();
        assert_eq!(starts, [9_000_000, 14_000_000]);
        assert_eq!(seen.into_inner(), ["Ana/still", "Ana/graphics"]);
        assert!(plan(
            &script,
            &Genre::default(),
            &[0, 9_000_000],
            &[1],
            &[],
            |_, _| { None }
        )
        .unwrap_err()
        .contains("Scene 1 plans no shots"));
    }

    #[test]
    fn an_unbuilt_or_unlisted_maker_is_refused() {
        let stickman = Genre {
            shot_makers: vec!["stickman".into()],
            ..Genre::default()
        };
        // Built since GEN-3's stickman: the genre's settings come with it.
        let waves = make(&spec("Ana waves", None, None, ""), &stickman).unwrap();
        assert!(
            matches!(&waves.from, ShortGraphicFrom::Template { template } if template == "stickman")
        );
        assert_eq!(maker_of(Some("stickman")), "stickman");
        for name in ["scene3d", "aivideo"] {
            assert!(maker(name).err().unwrap().contains("not built yet"));
        }
        assert!(maker("puppet").is_err());
        let unlisted = make(
            &spec("Ana waves", Some("stickman"), None, ""),
            &Genre::default(),
        )
        .unwrap_err();
        assert!(unlisted.contains("made by graphics, still"), "{unlisted}");
    }

    #[test]
    fn the_pace_check_comes_from_the_genre() {
        let explainer = Genre::default();
        assert_eq!(hold_us(&explainer), 12_000_000, "the explainer keeps 12 s");
        assert_eq!(shortest_us(&explainer), 2_500_000);
        let quick = Genre {
            pace: [2.0, 4.0],
            ..Genre::default()
        };
        assert_eq!(
            (hold_us(&quick), shortest_us(&quick)),
            (6_000_000, 1_000_000)
        );
        assert_eq!(maker_of(Some("picture")), "still");
        assert_eq!(maker_of(Some("bars")), "graphics");
        assert_eq!(maker_of(None), "graphics");
    }
}
