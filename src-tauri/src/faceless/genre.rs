//! Genres (GEN-1, docs/ROADMAP.md#gen). A genre is a preset with a `faceless` part: where the
//! story comes from, how the script is written, who speaks, what makes the shots, the pace, and
//! from those the stages a production runs. The explainer is the first genre and the default.
//! A production copies its genre when it is made, so a preset changed later doesn't move it.
//!
//! A cast genre adds the cast stage: `faceless/cast.json` maps each speaker of the script to a
//! voice, and the stage is done once every speaker has one. A library character (GEN-2) casts
//! itself: its name is the speaker, its voice the voice, so a series reuses its cast.
use super::{StageDef, STAGES};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The speaker of narration: a narrated script has only this one.
pub const NARRATOR: &str = "narrator";
/// The shot makers a genre may name. Only `graphics` and `still` are built (GEN-3 adds the rest).
pub const SHOT_MAKERS: [&str; 5] = ["graphics", "still", "stickman", "scene3d", "aivideo"];
const CAST: &str = "cast.json";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Story {
    /// News, every fact checked against its page.
    #[default]
    Facts,
    /// Researched facts (a documentary), checked the same way.
    Research,
    /// Made up: no research stage, no fact checks.
    Fiction,
}

impl Story {
    /// The production researches, and the script cites the research's facts.
    pub fn needs_research(self) -> bool {
        self != Story::Fiction
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum ScriptKind {
    /// One narrator says it all.
    #[default]
    Narrated,
    /// Lines by character.
    Lines,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum Voices {
    /// One voice, the channel's.
    #[default]
    Narrator,
    /// A voice per speaker, set in the cast stage.
    Cast,
}

/// A preset's `faceless` part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", default)]
pub struct Genre {
    /// facts, research or fiction.
    pub story: Story,
    /// narrated or lines.
    pub script: ScriptKind,
    /// narrator or cast.
    pub voices: Voices,
    /// What makes the shots: graphics, still, stickman, scene3d, aivideo.
    pub shot_makers: Vec<String>,
    /// Seconds a shot, shortest and longest.
    pub pace: [f64; 2],
    /// How stick figures look and move, for the `stickman` maker (a reference video sets it).
    #[serde(skip_serializing_if = "super::stickman::Settings::is_empty")]
    pub stickman: super::stickman::Settings,
}

impl Default for Genre {
    /// The explainer: checked news, narrated, graphics and pictures, 5 to 8 s a shot.
    fn default() -> Self {
        Genre {
            story: Story::Facts,
            script: ScriptKind::Narrated,
            voices: Voices::Narrator,
            shot_makers: vec!["graphics".into(), "still".into()],
            pace: [5.0, 8.0],
            stickman: Default::default(),
        }
    }
}

impl Genre {
    pub fn validate(&self) -> Result<(), String> {
        if self.shot_makers.is_empty() {
            return Err("A genre needs at least one shot maker".into());
        }
        if let Some(bad) = self
            .shot_makers
            .iter()
            .find(|m| !SHOT_MAKERS.contains(&m.as_str()))
        {
            return Err(format!(
                "Shot makers are {} (not \"{bad}\")",
                SHOT_MAKERS.join(", ")
            ));
        }
        let [low, high] = self.pace;
        if !(0.5..=60.0).contains(&low) || !(low..=60.0).contains(&high) {
            return Err("A genre's pace is [shortest, longest] seconds a shot, 0.5 to 60".into());
        }
        self.stickman.validate()
    }

    /// The stages a production of this genre runs, in order: fiction skips research, a cast
    /// adds the cast stage.
    pub fn stages(&self) -> Vec<&'static StageDef> {
        STAGES
            .iter()
            .filter(|s| match s.id {
                "research" => self.story.needs_research(),
                "cast" => self.voices == Voices::Cast,
                _ => true,
            })
            .collect()
    }

    /// What the guide says before a genre's method, when the genre isn't the explainer the
    /// built-in methods are written for: a copy of "Faceless short" made fiction keeps the
    /// explainer's research and fact steps, and this note wins over them.
    pub fn guide_note(&self) -> Option<String> {
        let mut said = Vec::new();
        if self.story == Story::Fiction {
            said.push(
                "The story is made up: skip finding stories, research, facts, fact ids and \
                 source tags in the method below. Write it from the production's topic with a \
                 hook, a turn and an ending worth repeating; the method's rules on attention \
                 and endings still hold.",
            );
        }
        if self.script == ScriptKind::Lines {
            said.push("The script is lines: each scene's `lines` say who speaks each line.");
        }
        if self.voices == Voices::Cast {
            said.push(
                "Give every speaker a voice (`faceless` `op: cast`) before `voice`; the \
                 narrator reads in the channel's voice unless cast.",
            );
        }
        (!said.is_empty()).then(|| {
            format!(
                "## This genre\n\n{}. It wins over the method where they differ.\n\n{}",
                self.summary(),
                said.join("\n\n")
            )
        })
    }

    /// One line for a preset's summary.
    pub fn summary(&self) -> String {
        format!(
            "{} story, {} script, {} voice{}, shots by {}, {}-{} s a shot",
            name(&self.story),
            name(&self.script),
            name(&self.voices),
            if self.voices == Voices::Cast { "s" } else { "" },
            self.shot_makers.join(", "),
            self.pace[0],
            self.pace[1]
        )
    }
}

/// The name an enum value is written with in JSON.
fn name<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// `faceless/cast.json`: a voice for each speaker.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cast {
    pub voices: BTreeMap<String, String>,
    /// Speakers cast from the character library: speaker → character id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub characters: BTreeMap<String, String>,
}

/// Where the cast stands.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CastStatus {
    pub voices: BTreeMap<String, String>,
    /// Who speaks in the script, in order of first line.
    pub speakers: Vec<String>,
    /// Speakers with no voice yet (the narrator reads in the channel's voice unless cast).
    pub missing: Vec<String>,
    /// The stage is done.
    pub done: bool,
}

pub fn cast_path(root: &Path) -> PathBuf {
    root.join(super::DIR).join(CAST)
}

pub fn load_cast(root: &Path) -> Option<Cast> {
    crate::files::load_json(&cast_path(root))
}

/// Gives speakers voices (an empty voice takes one away) and casts library `characters` (each
/// the speaker of its own name, in its own voice), and records the cast stage when every
/// speaker of the reviewed script has one.
pub fn set_cast(
    root: &Path,
    voices: BTreeMap<String, String>,
    characters: &[crate::character_library::Character],
) -> Result<CastStatus, String> {
    let production = super::load(root).ok_or("The open project is not a faceless video")?;
    if production.genre.voices != Voices::Cast {
        return Err("This production's genre has one narrator, not a cast".into());
    }
    let mut cast = load_cast(root).unwrap_or_default();
    for (speaker, voice) in voices {
        let speaker = speaker.trim().to_string();
        if speaker.is_empty() {
            return Err("Name each speaker".into());
        }
        cast.characters.remove(&speaker);
        match voice.trim() {
            "" => cast.voices.remove(&speaker),
            voice => cast.voices.insert(speaker, voice.to_string()),
        };
    }
    for character in characters {
        if character.voice.trim().is_empty() {
            return Err(format!(
                "{} has no voice yet: give it one (`library` `kind: character` `op: save`)",
                character.name
            ));
        }
        cast.voices
            .insert(character.name.clone(), character.voice.clone());
        cast.characters
            .insert(character.name.clone(), character.id.clone());
    }
    crate::files::save_json(&cast_path(root), &cast)?;
    cast_status(root)
}

/// The cast against the script now; records or clears the cast stage to match.
pub fn cast_status(root: &Path) -> Result<CastStatus, String> {
    let production = super::load(root).ok_or("The open project is not a faceless video")?;
    let cast = load_cast(root).unwrap_or_default();
    let speakers = super::script::load_script(root)
        .map(|s| s.speakers())
        .unwrap_or_default();
    let missing: Vec<String> = speakers
        .iter()
        .filter(|s| s.as_str() != NARRATOR && !cast.voices.contains_key(*s))
        .cloned()
        .collect();
    let reviewed = super::stage_states(root, &production)
        .iter()
        .any(|s| s.id == "review" && s.state == super::StageState::Done);
    let done = reviewed && !speakers.is_empty() && missing.is_empty() && cast_path(root).is_file();
    if done {
        super::record_stage(root, "cast")?;
    } else {
        super::clear_stage(root, "cast")?;
    }
    Ok(CastStatus {
        voices: cast.voices,
        speakers,
        missing,
        done,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_explainer_runs_every_stage_but_the_cast() {
        let ids: Vec<&str> = Genre::default().stages().iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            ["research", "script", "review", "voice", "visuals", "package", "publish"]
        );
        Genre::default().validate().unwrap();
        let fiction = Genre {
            story: Story::Fiction,
            voices: Voices::Cast,
            ..Genre::default()
        };
        let ids: Vec<&str> = fiction.stages().iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            ["script", "review", "cast", "voice", "visuals", "package", "publish"]
        );
        assert!(Genre {
            shot_makers: vec!["puppets".into()],
            ..Genre::default()
        }
        .validate()
        .is_err());
        assert!(Genre {
            pace: [8.0, 5.0],
            ..Genre::default()
        }
        .validate()
        .is_err());
        assert_eq!(
            fiction.summary(),
            "fiction story, narrated script, cast voices, shots by graphics, still, 5-8 s a shot"
        );
    }

    fn cast_genre() -> Genre {
        Genre {
            story: Story::Fiction,
            script: ScriptKind::Lines,
            voices: Voices::Cast,
            shot_makers: vec!["stickman".into()],
            pace: [2.0, 4.0],
            ..Default::default()
        }
    }

    fn lines_script(speakers: &[&str]) -> crate::faceless::script::Script {
        use crate::faceless::script::{Line, Scene, Script, Shot};
        let line = |i: usize| Line {
            speaker: speakers[i % speakers.len()].into(),
            text: format!("Line {i} tells the keeper something new about the old lighthouse."),
            emotion: if i == 0 {
                "worried".into()
            } else {
                String::new()
            },
        };
        Script {
            title: "The keeper hears the lighthouse talk at night".into(),
            first_frame: "A lighthouse in a storm".into(),
            scenes: (0..3)
                .map(|scene| Scene {
                    lines: (scene * 4..scene * 4 + 4).map(line).collect(),
                    shots: vec![Shot {
                        what: "The keeper at the lamp".into(),
                        characters: vec![speakers[0].into()],
                        camera: "push in".into(),
                        seconds: Some(3.0),
                        ..Default::default()
                    }],
                    ..Scene::default()
                })
                .collect(),
            ..Script::default()
        }
    }

    /// GEN-1's acceptance: a fiction genre with a cast skips research (no facts needed, its
    /// stage gone) and holds the voice until every speaker of the reviewed script has a voice.
    #[test]
    fn a_fiction_genre_with_a_cast_skips_research_and_needs_a_cast() {
        use crate::faceless::{self as fl, script, StageState::*};
        let dir = tempfile::tempdir().unwrap();
        let root = fl::create_in(
            dir.path(),
            "Lighthouse",
            fl::Format::Short,
            &[],
            &cast_genre(),
        )
        .unwrap();
        let made = fl::summary(&root).unwrap();
        let ids: Vec<&str> = made.stages.iter().map(|s| s.id).collect();
        assert_eq!(
            ids,
            ["script", "review", "cast", "voice", "visuals", "package", "publish"]
        );
        assert_eq!(made.next, Some("script"));
        assert!(fl::record_stage(&root, "research")
            .unwrap_err()
            .contains("no research stage"));
        let states = |root: &Path| -> Vec<fl::StageState> {
            fl::stage_states(root, &fl::load(root).unwrap())
                .into_iter()
                .map(|s| s.state)
                .collect()
        };

        // Written with no research and no fact ids; two speakers and the narrator, who reads
        // in the channel's voice and so needs no cast.
        let mut written = lines_script(&["Mara", "Lamp"]);
        written.scenes[0].lines.insert(
            0,
            script::Line {
                speaker: NARRATOR.into(),
                text: "On a rock in the sea, a keeper and her lamp keep watch.".into(),
                emotion: String::new(),
            },
        );
        let check = script::write(&root, written, 1.2).unwrap();
        assert!(check.errors.is_empty(), "{:?}", check.errors);
        // Before the review the cast can't be done.
        let early = set_cast(
            &root,
            BTreeMap::from([("Mara".into(), "alloy".into())]),
            &[],
        )
        .unwrap();
        assert!(!early.done);
        script::save_review(&root, vec![], serde_json::Value::Null).unwrap();
        assert_eq!(states(&root)[..3], [Done, Done, Todo]);
        let half = cast_status(&root).unwrap();
        assert_eq!(half.speakers, [NARRATOR, "Mara", "Lamp"]);
        assert_eq!(half.missing, ["Lamp"]);
        assert!(!half.done);
        assert_eq!(fl::summary(&root).unwrap().next, Some("cast"));
        assert!(fl::ready_inputs(&root, "voice").is_none());

        let full = set_cast(&root, BTreeMap::from([("Lamp".into(), "onyx".into())]), &[]).unwrap();
        assert!(full.done && full.missing.is_empty());
        assert_eq!(states(&root)[..4], [Done, Done, Done, Todo]);
        assert_eq!(fl::summary(&root).unwrap().next, Some("voice"));
        assert!(fl::ready_inputs(&root, "voice").is_some());

        // Taking a voice away undoes the stage.
        let less = set_cast(&root, BTreeMap::from([("Lamp".into(), " ".into())]), &[]).unwrap();
        assert!(!less.done);
        assert_eq!(states(&root)[2], Todo);

        // An explainer has no cast.
        let explainer = fl::create(dir.path(), "News", fl::Format::Short, &[]).unwrap();
        assert!(set_cast(&explainer, BTreeMap::new(), &[]).is_err());
    }
}
