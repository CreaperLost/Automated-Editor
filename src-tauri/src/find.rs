//! FIND-1: one search over every project and recording, not only the open one. A moment is
//! found by what was said (the transcripts, through [`crate::source_search`]), by the program
//! in front (the window telemetry names its executable, never a window's title) and by the
//! clicks made in it. Everything is read from disk as it is; nothing is opened or changed, and
//! nothing is paid for. A place with no transcript is named, so its words are known unsearched.
use crate::project::revision::{load_edit_document, EditDocument};
use crate::sequence::AssetKind;
use crate::source_search::{self, find_in, normalize};
use crate::telemetry::reader::CanonicalKind;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Hits returned unless told otherwise, and at most.
pub const LIMIT_DEFAULT: usize = 30;
pub const LIMIT_MAX: usize = 100;
/// Words said, at most, from one project (before the overall limit).
const SAID_PER_PLACE: usize = 40;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// Words said.
    Said,
    /// A program came to the front.
    Window,
    /// Clicks made while that program was in front.
    Click,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub kind: Kind,
    /// The project or recording folder it is in, and its name.
    pub path: String,
    pub name: String,
    /// `path` is a project (else a recording no project uses).
    pub project: bool,
    /// Where to open it: in a project, where it plays in the edit (a cut line: where the edit
    /// joins over it); in a recording, its time. None: its media isn't on the timeline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at_us: Option<u64>,
    /// Its time in the recording or media it was found in.
    pub source_us: u64,
    /// What was found: the words around it (the hit in `[ ]`), or the program and the clicks.
    pub text: String,
    /// The words were cut out of the edit, or their media isn't on the timeline.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<source_search::Status>,
    pub exact: bool,
}

#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Results {
    pub hits: Vec<Hit>,
    /// Hits found, before the limit.
    pub total: usize,
    pub projects: usize,
    pub recordings: usize,
    /// Projects and recordings searched with nothing transcribed: their words weren't searched.
    pub not_transcribed: Vec<String>,
}

/// Plain names for programs whose executable doesn't say what they are.
const KNOWN_APPS: &[(&str, &str)] = &[
    ("systemsettings", "Settings"),
    ("comsystempreferences", "System Settings"),
    ("comapplesystempreferences", "System Settings"),
    ("code", "Visual Studio Code"),
    ("comicrosoftvscode", "Visual Studio Code"),
    ("commicrosoftvscode", "Visual Studio Code"),
    ("chrome", "Google Chrome"),
    ("comgooglechrome", "Google Chrome"),
    ("msedge", "Microsoft Edge"),
    ("explorer", "File Explorer"),
    ("comapplefinder", "Finder"),
    ("winword", "Word"),
    ("excel", "Excel"),
    ("powerpnt", "PowerPoint"),
    ("windowsterminal", "Terminal"),
    ("devenv", "Visual Studio"),
    ("obs64", "OBS Studio"),
    ("gta5", "GTA V"),
    ("gta5enhanced", "GTA V"),
    ("taskmgr", "Task Manager"),
    ("mmc", "Management Console"),
    ("control", "Control Panel"),
    ("notepad", "Notepad"),
];

/// The program as the user knows it: `SystemSettings.exe` is Settings, `Code.exe` Visual
/// Studio Code, `com.apple.Safari` Safari, `blender.exe` Blender.
pub fn app_name(app: &str) -> String {
    let file = app.rsplit(['/', '\\']).next().unwrap_or(app).trim();
    let lower = file.to_lowercase();
    let stem = [".exe", ".app"]
        .iter()
        .find_map(|ext| lower.strip_suffix(ext).map(|s| &file[..s.len()]))
        .unwrap_or(file);
    let key = normalize(stem);
    if let Some((_, name)) = KNOWN_APPS.iter().find(|(k, _)| *k == key) {
        return (*name).to_string();
    }
    // A bundle id (`com.apple.Safari`): its last part.
    let last = if stem.matches('.').count() >= 2 {
        stem.rsplit('.').next().unwrap_or(stem)
    } else {
        stem
    };
    let mut words = String::new();
    let mut previous: Option<char> = None;
    for c in last.chars() {
        let split = matches!(c, '_' | '-' | ' ' | '.');
        if split {
            if !words.ends_with(' ') && !words.is_empty() {
                words.push(' ');
            }
        } else {
            if c.is_uppercase() && previous.is_some_and(|p| p.is_lowercase()) {
                words.push(' ');
            }
            words.push(c);
        }
        previous = Some(c);
    }
    let words = words.trim();
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => app.to_string(),
    }
}

/// Whether `wanted` (normalized query words) names program `app`: in its plain name, its
/// executable, or written as one word ("systemsettings").
fn names_app(app: &str, wanted: &[String]) -> Option<bool> {
    let name = app_name(app);
    let words: Vec<String> = name
        .split_whitespace()
        .chain(app.split(|c: char| !c.is_alphanumeric()))
        .map(normalize)
        .filter(|w| !w.is_empty() && w != "exe" && w != "app")
        .collect();
    if let Some(&(_, _, exact)) = find_in(&words, wanted).first() {
        return Some(exact);
    }
    let joined: String = wanted.concat();
    let file = app.rsplit(['/', '\\']).next().unwrap_or(app);
    let stem = normalize(file.split('.').next().unwrap_or(file));
    let exact = normalize(&name) == joined || stem == joined;
    (joined.chars().count() >= 3 && (exact || stem.starts_with(&joined))).then_some(exact)
}

/// A stretch with one program in front.
struct Stretch {
    app: String,
    start_us: u64,
    end_us: u64,
}

fn stretches(folder: &Path) -> Vec<Stretch> {
    let windows = crate::telemetry::windows::recording_windows(folder);
    let Some(stream) = windows.as_ref() else {
        return Vec::new();
    };
    let mut out: Vec<Stretch> = Vec::new();
    let mut current: Option<Stretch> = None;
    for front in &stream.fronts {
        // A menu or popup over the window, not named, keeps the program in front.
        let transient = front.window.as_ref().is_some_and(|w| w.role.is_transient());
        if transient && front.app.is_none() {
            continue;
        }
        if current.as_ref().map(|c| Some(c.app.as_str())) == Some(front.app.as_deref()) {
            continue;
        }
        if let Some(mut done) = current.take() {
            done.end_us = front.t_us;
            out.push(done);
        }
        current = front.app.as_ref().map(|app| Stretch {
            app: app.clone(),
            start_us: front.t_us,
            end_us: u64::MAX,
        });
    }
    out.extend(current);
    out
}

/// The clicks of the recording in `folder`, in order.
fn clicks(folder: &Path) -> Vec<u64> {
    let Ok(stream) = crate::telemetry::reader::read_telemetry(folder) else {
        return Vec::new();
    };
    stream
        .events
        .iter()
        .filter(|e| {
            matches!(
                e.kind,
                CanonicalKind::ButtonDown { .. } | CanonicalKind::Click { .. }
            )
        })
        .map(|e| e.t_us)
        .collect()
}

/// Where the recording `folder` was used and how its time reaches the place it opens in.
struct Place<'a> {
    path: &'a Path,
    name: &'a str,
    project: bool,
    /// The project's edit and the recording's asset in it.
    edit: Option<(&'a EditDocument, &'a str)>,
}

impl Place<'_> {
    fn at(&self, recording_us: u64) -> Option<u64> {
        match self.edit {
            Some((document, asset)) => document
                .picture_clock(asset)
                .source_to_edited_us(recording_us),
            None => Some(recording_us),
        }
    }

    fn hit(&self, kind: Kind, source_us: u64, text: String, exact: bool) -> Hit {
        Hit {
            kind,
            path: self.path.to_string_lossy().into_owned(),
            name: self.name.to_string(),
            project: self.project,
            at_us: self.at(source_us),
            source_us,
            text,
            status: None,
            exact,
        }
    }
}

/// What the recording in `folder` shows of `wanted`: each stretch a named program was in
/// front, and the clicks made in it.
fn telemetry_hits(folder: &Path, place: &Place, wanted: &[String], out: &mut Vec<Hit>) {
    let found: Vec<(Stretch, bool)> = stretches(folder)
        .into_iter()
        .filter_map(|s| names_app(&s.app, wanted).map(|exact| (s, exact)))
        .collect();
    if found.is_empty() {
        return;
    }
    let clicks = clicks(folder);
    for (stretch, exact) in found {
        let name = app_name(&stretch.app);
        let long = match stretch.end_us {
            u64::MAX => String::new(),
            end => format!(" for {}", length(end.saturating_sub(stretch.start_us))),
        };
        out.push(place.hit(
            Kind::Window,
            stretch.start_us,
            format!("{name} in front{long}"),
            exact,
        ));
        let inside: Vec<u64> = clicks
            .iter()
            .copied()
            .filter(|t| *t >= stretch.start_us && *t < stretch.end_us)
            .collect();
        if let Some(&first) = inside.first() {
            let count = match inside.len() {
                1 => "A click".to_string(),
                n => format!("{n} clicks"),
            };
            out.push(place.hit(Kind::Click, first, format!("{count} in {name}"), exact));
        }
    }
}

/// `us` as people say it: "15 s", "2 min 5 s".
fn length(us: u64) -> String {
    let s = (us + 500_000) / 1_000_000;
    match (s / 60, s % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// The same folder written two ways is one.
fn key(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Searches every project in `projects` and every recording in `recordings` no project uses.
/// `replaced` gives up with [`source_search::REPLACED`].
pub fn search(
    projects: &[(PathBuf, String)],
    recordings: &[(PathBuf, String)],
    query: &str,
    limit: usize,
    replaced: &dyn Fn() -> bool,
) -> Result<Results, String> {
    let wanted: Vec<String> = query
        .split_whitespace()
        .map(normalize)
        .filter(|w| !w.is_empty())
        .collect();
    if wanted.is_empty() {
        return Err("Give a word or phrase to look for.".into());
    }
    let mut results = Results::default();
    let mut hits = Vec::new();
    let mut used: HashSet<PathBuf> = HashSet::new();
    for (root, name) in projects {
        if replaced() {
            return Err(source_search::REPLACED.into());
        }
        let Ok(document) = load_edit_document(root) else {
            continue;
        };
        results.projects += 1;
        let Some(document) = document else {
            // Never edited: only the recording it starts from, at its own time.
            let file = crate::project::folder::load_project_file(root)
                .ok()
                .flatten();
            if let Some(folder) = file.and_then(|f| f.recording).map(PathBuf::from) {
                used.insert(key(&folder));
                let place = Place {
                    path: root,
                    name,
                    project: true,
                    edit: None,
                };
                telemetry_hits(&folder, &place, &wanted, &mut hits);
            }
            results.not_transcribed.push(name.clone());
            continue;
        };
        let said =
            source_search::search_until(root, &document, query, None, SAID_PER_PLACE, replaced)?;
        if said.streams == 0 {
            results.not_transcribed.push(name.clone());
        }
        for h in said.hits {
            hits.push(Hit {
                kind: Kind::Said,
                path: root.to_string_lossy().into_owned(),
                name: name.clone(),
                project: true,
                at_us: h.edited_us,
                source_us: h.source_start_us,
                text: h.excerpt,
                status: (h.status != source_search::Status::Plays).then_some(h.status),
                exact: h.exact,
            });
        }
        for asset in document
            .assets
            .iter()
            .filter(|a| a.kind == AssetKind::Recording)
        {
            let folder = PathBuf::from(&asset.path);
            used.insert(key(&folder));
            let place = Place {
                path: root,
                name,
                project: true,
                edit: Some((&document, &asset.id)),
            };
            telemetry_hits(&folder, &place, &wanted, &mut hits);
        }
    }
    for (folder, name) in recordings {
        if replaced() {
            return Err(source_search::REPLACED.into());
        }
        if !used.insert(key(folder)) {
            continue;
        }
        results.recordings += 1;
        results.not_transcribed.push(name.clone());
        let place = Place {
            path: folder,
            name,
            project: false,
            edit: None,
        };
        telemetry_hits(folder, &place, &wanted, &mut hits);
    }
    results.total = hits.len();
    // Exact first; then in the order the places came (Home's), each in time.
    hits.sort_by_key(|h| !h.exact);
    hits.truncate(limit.clamp(1, LIMIT_MAX));
    results.hits = hits;
    Ok(results)
}

/// The results as lines, for agents and the CLI.
pub fn text(results: &Results, query: &str) -> String {
    let clock = crate::mcp::tools::clock;
    let searched = format!(
        "{} project{} and {} recording{}",
        results.projects,
        if results.projects == 1 { "" } else { "s" },
        results.recordings,
        if results.recordings == 1 { "" } else { "s" }
    );
    let mut out = if results.hits.is_empty() {
        format!("\"{query}\" is nowhere in {searched}.\n")
    } else {
        format!(
            "{} hit{} for \"{query}\" in {searched}{}. Lines: what, where, time to open at \
             (edit time in a project, recording time in a recording), what was found.\n",
            results.total,
            if results.total == 1 { "" } else { "s" },
            if results.total > results.hits.len() {
                format!(" (first {} shown)", results.hits.len())
            } else {
                String::new()
            }
        )
    };
    for h in &results.hits {
        let what = match h.kind {
            Kind::Said => "said",
            Kind::Window => "window",
            Kind::Click => "click",
        };
        let at = match (h.at_us, h.status) {
            (Some(at), Some(source_search::Status::Cut)) => {
                format!("cut, the join at {}", clock(at))
            }
            (Some(at), _) => clock(at),
            (None, _) => format!("not on the timeline ({} in its media)", clock(h.source_us)),
        };
        out.push_str(&format!(
            "{what} {} \"{}\" {at} {}{}\n",
            if h.project { "project" } else { "recording" },
            h.name,
            h.text,
            if h.exact { "" } else { " (close match)" }
        ));
    }
    if !results.not_transcribed.is_empty() {
        out.push_str(&format!(
            "Not transcribed, so their words weren't searched: {}.\n",
            results.not_transcribed.join(", ")
        ));
    }
    out
}

/// Home's projects and the recordings folder, as [`search`] takes them.
pub fn everywhere(recent: &[String]) -> (Vec<(PathBuf, String)>, Vec<(PathBuf, String)>) {
    let projects = crate::commands::home::home_videos_impl(recent.to_vec())
        .into_iter()
        .filter(|v| !v.missing)
        .map(|v| (PathBuf::from(v.path), v.name))
        .collect();
    let recordings = crate::home::recordings(&crate::home::recordings_dir())
        .into_iter()
        .map(|r| (PathBuf::from(r.path), r.name))
        .collect();
    (projects, recordings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_have_their_plain_names() {
        assert_eq!(app_name("SystemSettings.exe"), "Settings");
        assert_eq!(
            app_name("C:\\Program Files\\Code.exe"),
            "Visual Studio Code"
        );
        assert_eq!(app_name("com.apple.Safari"), "Safari");
        assert_eq!(app_name("blender.exe"), "Blender");
        assert_eq!(app_name("RockstarLauncher.exe"), "Rockstar Launcher");
        let q = |s: &str| -> Vec<String> { s.split_whitespace().map(normalize).collect() };
        assert_eq!(names_app("SystemSettings.exe", &q("settings")), Some(true));
        assert_eq!(
            names_app("SystemSettings.exe", &q("system settings")),
            Some(true)
        );
        assert_eq!(names_app("Code.exe", &q("visual studio")), Some(true));
        assert_eq!(
            names_app("RockstarLauncher.exe", &q("rockstarlauncher")),
            Some(true)
        );
        assert_eq!(names_app("chrome.exe", &q("settings")), None);
    }

    /// A recording folder with Settings in front from 5 s to 20 s (two clicks in it), then
    /// Chrome.
    fn recording_with_settings(parent: &Path, name: &str) -> PathBuf {
        let rec = crate::fixtures::TestProject::create(parent, name);
        let root = rec.root_path().to_path_buf();
        let bounds = r#""bounds":{"norm_x":0.1,"norm_y":0.1,"norm_w":0.5,"norm_h":0.5}"#;
        std::fs::write(
            root.join("telemetry/windows.jsonl"),
            [
                r#"{"version":1,"seq":0,"t_us":0,"kind":"capture","platform":"windows"}"#.to_string(),
                format!(r#"{{"version":1,"seq":1,"t_us":5000000,"kind":"front","window":"0x1","app":"SystemSettings.exe","role":"window",{bounds}}}"#),
                format!(r#"{{"version":1,"seq":2,"t_us":9000000,"kind":"front","window":"0x9","role":"menu",{bounds}}}"#),
                format!(r#"{{"version":1,"seq":3,"t_us":20000000,"kind":"front","window":"0x2","app":"chrome.exe","role":"window",{bounds}}}"#),
            ]
            .join("\n"),
        )
        .unwrap();
        std::fs::write(
            root.join("telemetry/geometry.jsonl"),
            r#"{"geometry_id":"g1","t_us":0,"physical_width":1920,"physical_height":1080,"scale_factor":1.0,"crop_x":0,"crop_y":0,"crop_width":1920,"crop_height":1080}
"#,
        )
        .unwrap();
        let click = |seq: u32, t: u64| {
            format!(
                r#"{{"version":1,"seq":{seq},"t_us":{t},"geometry_id":"g1","kind":"click","norm_x":0.4,"norm_y":0.5,"inside_source":true,"visible":true}}"#
            )
        };
        std::fs::write(
            root.join("telemetry/events.jsonl"),
            [
                click(0, 2_000_000),
                click(1, 7_000_000),
                click(2, 12_000_000),
                click(3, 25_000_000),
            ]
            .join("\n")
                + "\n",
        )
        .unwrap();
        root
    }

    /// A project of `recording` (as asset `rec`), its first `cut_us` cut away, with `said`
    /// transcribed from 1 s on.
    fn project(parent: &Path, name: &str, recording: &Path, said: &[&str], cut_us: u64) -> PathBuf {
        use crate::sequence::edit::SequenceEdit;
        use crate::transcript::{test_word, ProviderKind, Transcript};
        let root =
            crate::project::folder::create_project_folder_in(parent, name, None, None).unwrap();
        let mut asset = crate::sequence::tests::recording("rec", 60_000_000, &[]);
        asset.path = recording.to_string_lossy().into_owned();
        let mut document = EditDocument::from_recording(asset).unwrap();
        if cut_us > 0 {
            let (sequence, _) = crate::sequence::edit::apply(
                &document.sequence,
                &document.assets,
                &SequenceEdit::DeleteRange {
                    ranges: vec![crate::zoom::EditedRange {
                        start_us: 0,
                        end_us: cut_us,
                    }],
                    ripple: Some(true),
                },
            )
            .unwrap();
            document.sequence = sequence;
        }
        crate::project::revision::save_edit_document(&root, &document).unwrap();
        if !said.is_empty() {
            let words = said
                .iter()
                .enumerate()
                .map(|(i, w)| test_word(w, 1000 + i as u64 * 400, 1300 + i as u64 * 400))
                .collect();
            let t = Transcript::new(
                "rec.mic".into(),
                ProviderKind::Parakeet,
                "m".into(),
                None,
                words,
            );
            crate::transcript::store::save_transcript(&root, &t).unwrap();
        }
        root
    }

    #[test]
    fn finds_words_a_program_and_clicks_across_projects_and_recordings() {
        let dir = tempfile::tempdir().unwrap();
        let recs = dir.path().join("recordings");
        let projects_dir = dir.path().join("projects");
        let rec_a = recording_with_settings(&recs, "talk");
        let rec_b = recording_with_settings(&recs, "settings-walkthrough");
        let loose = recording_with_settings(&recs, "unused");
        std::fs::remove_file(loose.join("telemetry/events.jsonl")).unwrap();
        let a = project(
            &projects_dir,
            "Vice City",
            &rec_a,
            &["fly", "to", "the", "Vice", "City", "airport"],
            0,
        );
        // B's first 3 s are cut: its Settings window comes in at 0:02 of the edit.
        let b = project(&projects_dir, "Walkthrough", &rec_b, &[], 3_000_000);
        let projects = vec![
            (a.clone(), "Vice City".into()),
            (b.clone(), "Walkthrough".into()),
        ];
        let recordings: Vec<(PathBuf, String)> = [&rec_a, &rec_b, &loose]
            .iter()
            .map(|p| {
                (
                    p.to_path_buf(),
                    p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .trim_end_matches(".aero")
                        .to_string(),
                )
            })
            .collect();

        let said = search(&projects, &recordings, "vice city airport", 30, &|| false).unwrap();
        assert_eq!((said.projects, said.recordings), (2, 1));
        assert_eq!(said.hits.len(), 1, "{:?}", said.hits);
        let hit = &said.hits[0];
        assert_eq!(
            (hit.kind, hit.name.as_str(), hit.project),
            (Kind::Said, "Vice City", true)
        );
        assert_eq!(hit.at_us, Some(2_200_000));
        assert!(hit.text.contains("[Vice City airport]"), "{}", hit.text);
        assert_eq!(
            said.not_transcribed,
            vec!["Walkthrough".to_string(), "unused".to_string()]
        );

        let found = search(&projects, &recordings, "settings", 30, &|| false).unwrap();
        let line = |h: &Hit| (h.kind, h.name.clone(), h.at_us, h.text.clone());
        let lines: Vec<_> = found.hits.iter().map(line).collect();
        assert_eq!(
            lines,
            vec![
                (
                    Kind::Window,
                    "Vice City".into(),
                    Some(5_000_000),
                    "Settings in front for 15 s".into()
                ),
                (
                    Kind::Click,
                    "Vice City".into(),
                    Some(7_000_000),
                    "2 clicks in Settings".into()
                ),
                (
                    Kind::Window,
                    "Walkthrough".into(),
                    Some(2_000_000),
                    "Settings in front for 15 s".into()
                ),
                (
                    Kind::Click,
                    "Walkthrough".into(),
                    Some(4_000_000),
                    "2 clicks in Settings".into()
                ),
                (
                    Kind::Window,
                    "unused".into(),
                    Some(5_000_000),
                    "Settings in front for 15 s".into()
                ),
            ]
        );
        assert!(!found.hits[4].project);
        let lines = text(&found, "settings");
        assert!(
            lines.starts_with("5 hits for \"settings\" in 2 projects and 1 recording."),
            "{lines}"
        );
        assert!(
            lines
                .contains("Not transcribed, so their words weren't searched: Walkthrough, unused."),
            "{lines}"
        );
        assert!(search(&projects, &recordings, "  ", 30, &|| false).is_err());
        assert!(search(&projects, &recordings, "notepad", 30, &|| false)
            .unwrap()
            .hits
            .is_empty());
    }
}
