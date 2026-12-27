//! Live, before and after (STU-11). A stream is a project like any video, with a plan beside
//! it in `stream.json`: when it starts, the run list and notes. Its title is the project's name
//! and its thumbnail is the project's, made on the Thumbnails page. After the stream, its
//! recording comes into the project (from AeroShoot, or the finished stream's link) and the
//! clip pass finds its best moments, a part at a time (`ai::shorts::parts`).
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "stream.json";
/// The most steps a run list keeps.
const MAX_STEPS: usize = 40;
/// The longest a step's words are.
const MAX_STEP_TEXT: usize = 120;
/// The longest one step lasts, in minutes.
const MAX_STEP_MINUTES: u32 = 600;
const MAX_NOTES: usize = 4000;

/// One part of a stream, in the order it comes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Step {
    pub text: String,
    /// How long it is meant to last.
    pub minutes: u32,
}

/// What is planned for a stream.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Plan {
    /// When it starts, the computer's own time: `2026-12-30T20:00`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub starts_at: Option<String>,
    /// The run list.
    pub steps: Vec<Step>,
    pub notes: String,
    /// The stream's page once it is on YouTube, to bring its recording in from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

impl Plan {
    /// The plan as kept: words trimmed, empty steps dropped, the time and link checked.
    pub fn cleaned(mut self) -> Result<Self, String> {
        self.steps = self
            .steps
            .into_iter()
            .filter_map(|step| {
                let text: String = step
                    .text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .chars()
                    .take(MAX_STEP_TEXT)
                    .collect();
                (!text.is_empty()).then(|| Step {
                    text,
                    minutes: step.minutes.min(MAX_STEP_MINUTES),
                })
            })
            .collect();
        if self.steps.len() > MAX_STEPS {
            return Err(format!("A run list holds at most {MAX_STEPS} steps"));
        }
        self.notes = self.notes.trim().chars().take(MAX_NOTES).collect();
        self.starts_at = match self.starts_at.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(text) => {
                // A browser's date and time field may add seconds.
                let at = chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M")
                    .or_else(|_| chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S"))
                    .map_err(|_| "Give the start as a date and a time".to_string())?;
                Some(at.format("%Y-%m-%dT%H:%M").to_string())
            }
        };
        self.link = match self.link.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(link) if link.starts_with("https://") || link.starts_with("http://") => {
                Some(link.to_string())
            }
            Some(_) => return Err("The stream's link starts with https://".into()),
        };
        Ok(self)
    }

    /// The run list's length in all, in minutes.
    pub fn minutes(&self) -> u32 {
        self.steps.iter().map(|s| s.minutes).sum()
    }
}

/// The plan of the stream in `project`, if it is one.
pub fn load(project: &Path) -> Option<Plan> {
    crate::files::load_json(&project.join(FILE))
}

pub fn save(project: &Path, plan: Plan) -> Result<Plan, String> {
    if !project.join(crate::project::folder::PROJECT_FILE).is_file() {
        return Err("That folder is not a video's project".into());
    }
    let plan = plan.cleaned()?;
    crate::files::save_json(&project.join(FILE), &plan)?;
    Ok(plan)
}

/// A new stream: a project in `parent` named `title`, holding `plan`.
pub fn create(
    parent: &Path,
    title: &str,
    plan: Plan,
    channel: Option<&str>,
) -> Result<std::path::PathBuf, String> {
    if title.trim().is_empty() {
        return Err("Give the stream a title".into());
    }
    let plan = plan.cleaned()?;
    let folder = crate::project::folder::create_project_folder_in(parent, title, None, channel)?;
    if let Err(why) = crate::files::save_json(&folder.join(FILE), &plan) {
        let _ = std::fs::remove_dir_all(&folder);
        return Err(why);
    }
    Ok(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(text: &str, minutes: u32) -> Step {
        Step {
            text: text.into(),
            minutes,
        }
    }

    #[test]
    fn a_plan_is_kept_clean() {
        let plan = Plan {
            starts_at: Some("2026-12-30T20:00:00".into()),
            steps: vec![
                step("  Hello   and the news ", 10),
                step("   ", 5),
                step("Rob every shop", 9_999),
            ],
            notes: "  Ask chat for myths  ".into(),
            link: Some(" https://youtu.be/x ".into()),
        }
        .cleaned()
        .unwrap();
        assert_eq!(plan.starts_at.as_deref(), Some("2026-12-30T20:00"));
        assert_eq!(
            plan.steps,
            vec![step("Hello and the news", 10), step("Rob every shop", 600)]
        );
        assert_eq!(plan.minutes(), 610);
        assert_eq!(plan.notes, "Ask chat for myths");
        assert_eq!(plan.link.as_deref(), Some("https://youtu.be/x"));

        let bad_time = Plan {
            starts_at: Some("Saturday".into()),
            ..Default::default()
        };
        assert!(bad_time.cleaned().is_err());
        let bad_link = Plan {
            link: Some("youtu.be/x".into()),
            ..Default::default()
        };
        assert!(bad_link.cleaned().is_err());
        let long = Plan {
            steps: (0..41).map(|n| step(&format!("Step {n}"), 1)).collect(),
            ..Default::default()
        };
        assert!(long.cleaned().is_err());
    }

    #[test]
    fn a_stream_is_a_project_with_its_plan_and_shows_on_home() {
        let dir = tempfile::tempdir().unwrap();
        let plan = Plan {
            starts_at: Some("2026-12-30T20:00".into()),
            steps: vec![step("Intro", 10)],
            ..Default::default()
        };
        let folder = create(dir.path(), "GTA 6 myths live", plan.clone(), Some("aero")).unwrap();
        assert_eq!(load(&folder), Some(plan.clone()));
        let video = crate::home::video(&folder).unwrap();
        assert_eq!(video.name, "GTA 6 myths live");
        assert_eq!(video.stage, crate::home::Stage::Idea);
        assert_eq!(video.stream, Some(plan));
        assert_eq!(video.channel.as_deref(), Some("aero"));

        let changed = Plan {
            notes: "Bring the map".into(),
            ..Default::default()
        };
        save(&folder, changed.clone()).unwrap();
        assert_eq!(load(&folder), Some(changed));
        // Only a project's folder takes a plan.
        assert!(save(dir.path(), Plan::default()).is_err());
        assert!(create(dir.path(), "  ", Plan::default(), None).is_err());
    }
}
