//! The Ideas page (TRK-5): one profile's videos, formats, ideas and channels as the window shows
//! them, from the same numbers the agent reads ([`super::numbers`]). "Make it" turns an idea into
//! a project with its record list ([`IDEA_FILE`]).
use super::numbers::{self, Row};
use super::{Idea, Length, Profile, Snapshot, Tag};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The idea a project was made from, in its folder: what to record.
pub const IDEA_FILE: &str = "idea.json";
/// The window of the videos table and the format scores, in days.
pub const WINDOW_DAYS: f64 = 30.0;
/// The most rows the videos table shows.
const MAX_VIDEOS: usize = 150;
/// The user's own newest long videos, and newest shorts, shown per channel.
const YOURS_SHOWN: usize = 15;
/// Best videos shown on a format's card.
const FORMAT_VIDEOS: usize = 3;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileItem {
    pub slug: String,
    pub title: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refreshed {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub days_ago: i64,
    /// Old enough to refresh first.
    pub old: bool,
    pub source: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageVideo {
    pub id: String,
    pub url: String,
    pub title: String,
    pub channel: String,
    pub tag: Tag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub views: Option<u64>,
    pub views_exact: bool,
    /// Views ÷ the channel's median.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ratio: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub age_days: Option<f64>,
    pub date_exact: bool,
    pub short: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<u32>,
    pub formats: Vec<String>,
    pub on_topic: bool,
    /// Views a day since it came out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub per_day: Option<f64>,
    /// Views a day between the refresh before and the latest.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub growth: Option<f64>,
}

/// One of the user's own channels (STU-7): its usual views and how its newest videos do.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YourChannel {
    pub name: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscribers: Option<u64>,
    /// The median of its last 30 long videos (8 at least).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub long_usual: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub short_usual: Option<u64>,
    /// Newest first.
    pub long: Vec<PageVideo>,
    pub shorts: Vec<PageVideo>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MadeByYou {
    pub title: String,
    pub url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub age_days: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageFormat {
    pub name: String,
    pub note: String,
    /// The median × of other channels' videos in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub score: Option<f64>,
    pub channels: usize,
    pub videos: usize,
    pub last_week: usize,
    /// 3 videos on 2 channels or more: the score says something.
    pub sure: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_length: Option<String>,
    pub best: Vec<PageVideo>,
    /// The user made one lately, so it is not suggested.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub made_by_you: Option<MadeByYou>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageIdea {
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    pub why: String,
    pub record: Vec<String>,
    pub length: Length,
    pub status: String,
    pub added: String,
    /// Its videos as the latest refresh has them; an id it no longer has is left out.
    pub sources: Vec<PageVideo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageChannel {
    pub id: String,
    pub name: String,
    pub handle: String,
    pub url: String,
    pub tag: Tag,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subscribers: Option<u64>,
    /// The median views of its last long videos.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub long_median: Option<u64>,
    pub long_read: usize,
    pub on_topic: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub newest_days: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeasPage {
    pub profiles: Vec<ProfileItem>,
    /// Niches ready to add (TRK-7).
    pub starters: Vec<ProfileItem>,
    /// Its ideas become faceless videos, not recordings.
    pub faceless: bool,
    pub slug: String,
    pub title: String,
    /// The user's channel's language, in English (`Greek`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refreshed: Option<Refreshed>,
    /// Other channels' videos on the topic in the window, best × first.
    pub videos: Vec<PageVideo>,
    /// The user's own channels, each against its own usual.
    pub yours: Vec<YourChannel>,
    pub formats: Vec<PageFormat>,
    pub ideas: Vec<PageIdea>,
    pub channels: Vec<PageChannel>,
}

fn video(profile: &Profile, row: &Row) -> PageVideo {
    PageVideo {
        id: row.video.id.clone(),
        url: row.video.url(),
        title: row.video.title.clone(),
        channel: row.channel.to_string(),
        tag: row.tag,
        views: row.video.views,
        views_exact: row.video.views_exact,
        ratio: row.ratio.map(|r| (r * 10.0).round() / 10.0),
        age_days: row.age_days.map(|a| a.max(0.0).floor()),
        date_exact: row.video.date_exact,
        short: row.video.short,
        duration_s: row.video.duration_s,
        formats: profile
            .formats
            .iter()
            .filter(|f| f.has(row.video))
            .map(|f| f.name.clone())
            .collect(),
        on_topic: row.on_topic,
        per_day: row.per_day.map(f64::round),
        growth: row.growth.map(f64::round),
    }
}

fn channel_url(c: &super::Channel) -> String {
    if c.handle.is_empty() {
        format!("https://www.youtube.com/channel/{}", c.id)
    } else {
        format!("https://www.youtube.com/@{}", c.handle)
    }
}

/// The user's own channels with their newest videos, long and short apart.
fn yours(profile: &Profile, latest: Option<&Snapshot>, rows: &[Row]) -> Vec<YourChannel> {
    profile
        .channels
        .iter()
        .filter(|c| c.tag == Tag::Mine)
        .map(|c| {
            let snap = latest.and_then(|s| s.channels.iter().find(|x| x.id == c.id));
            let newest = |short: bool| {
                rows.iter()
                    .filter(|r| r.channel_id == c.id && r.video.short == short)
                    .take(YOURS_SHOWN)
                    .map(|r| video(profile, r))
                    .collect()
            };
            YourChannel {
                name: c.name.clone(),
                url: channel_url(c),
                subscribers: snap.and_then(|s| s.subscribers),
                long_usual: snap
                    .and_then(|s| numbers::usual(s, false))
                    .map(|m| m as u64),
                short_usual: snap.and_then(|s| numbers::usual(s, true)).map(|m| m as u64),
                long: newest(false),
                shorts: newest(true),
            }
        })
        .collect()
}

fn idea(profile: &Profile, rows: &[Row], idea: &Idea) -> PageIdea {
    PageIdea {
        title: idea.title.clone(),
        format: idea.format.clone(),
        why: idea.why.clone(),
        record: idea.record_list(),
        length: idea.length,
        status: idea.status.clone(),
        added: idea.added.clone(),
        sources: idea
            .sources
            .iter()
            .filter_map(|id| rows.iter().find(|r| &r.video.id == id))
            .map(|r| video(profile, r))
            .collect(),
        project: idea.project.clone(),
    }
}

/// The page of one profile (or the only one), as of the latest refresh.
pub fn build(root: &Path, slug: Option<&str>, now: DateTime<Utc>) -> Result<IdeasPage, String> {
    let profile = super::pick(root, slug).or_else(|e| {
        // With several profiles and none named, the first one shows: the page has a picker.
        super::list(root).into_iter().next().ok_or(e)
    })?;
    let (latest, before) = super::latest_two(root, &profile.slug);
    Ok(page(root, &profile, latest.as_ref(), before.as_ref(), now))
}

fn page(
    root: &Path,
    profile: &Profile,
    latest: Option<&Snapshot>,
    before: Option<&Snapshot>,
    now: DateTime<Utc>,
) -> IdeasPage {
    let rows = latest
        .map(|s| numbers::rows(profile, s, before, now))
        .unwrap_or_default();
    let mut videos: Vec<&Row> = rows
        .iter()
        .filter(|r| r.tag != Tag::Mine && r.on_topic && numbers::within(r, WINDOW_DAYS))
        .collect();
    videos.sort_by(|a, b| {
        b.ratio
            .unwrap_or(0.0)
            .total_cmp(&a.ratio.unwrap_or(0.0))
            .then(b.video.views.cmp(&a.video.views))
    });
    let made = numbers::made_lately(profile, &rows);
    let formats = numbers::formats(profile, &rows, WINDOW_DAYS)
        .iter()
        .map(|s| PageFormat {
            name: s.format.name.clone(),
            note: s.format.note.clone(),
            score: s.median.map(|m| (m * 10.0).round() / 10.0),
            channels: s.channels,
            videos: s.rows.len(),
            last_week: s.last_week,
            sure: s.channels >= 2 && s.rows.len() >= 3,
            best_length: numbers::lengths(&s.rows)
                .first()
                .map(|(name, _, _)| name.to_string()),
            best: s
                .rows
                .iter()
                .take(FORMAT_VIDEOS)
                .map(|r| video(profile, r))
                .collect(),
            made_by_you: made
                .iter()
                .find(|(f, _)| f.name == s.format.name)
                .map(|(_, r)| MadeByYou {
                    title: r.video.title.clone(),
                    url: r.video.url(),
                    age_days: r.age_days.map(|a| a.max(0.0).floor()),
                }),
        })
        .collect();
    let channels = profile
        .channels
        .iter()
        .map(|c| {
            let snap = latest.and_then(|s| s.channels.iter().find(|x| x.id == c.id));
            let own: Vec<&Row> = rows.iter().filter(|r| r.channel_id == c.id).collect();
            let long: Vec<&&Row> = own
                .iter()
                .filter(|r| !r.video.short)
                .take(numbers::MEDIAN_OF)
                .collect();
            let mut views: Vec<f64> = long
                .iter()
                .filter_map(|r| r.video.views)
                .map(|v| v as f64)
                .collect();
            PageChannel {
                id: c.id.clone(),
                name: c.name.clone(),
                handle: c.handle.clone(),
                url: channel_url(c),
                tag: c.tag,
                note: c.note.clone(),
                subscribers: snap.and_then(|s| s.subscribers),
                long_median: numbers::median(&mut views).map(|m| m as u64),
                long_read: long.len(),
                on_topic: long.iter().filter(|r| r.on_topic).count(),
                newest_days: own
                    .iter()
                    .filter_map(|r| r.age_days)
                    .min_by(f64::total_cmp)
                    .map(|a| a.max(0.0).floor()),
                problem: snap.and_then(|s| s.problem.clone()),
            }
        })
        .collect();
    IdeasPage {
        profiles: super::list(root)
            .into_iter()
            .map(|p| ProfileItem {
                slug: p.slug,
                title: p.title,
            })
            .collect(),
        starters: super::starters(root)
            .into_iter()
            .map(|p| ProfileItem {
                slug: p.slug,
                title: p.title,
            })
            .collect(),
        faceless: profile.faceless.is_some(),
        slug: profile.slug.clone(),
        title: profile.title.clone(),
        language: profile.language().map(super::language_name),
        refreshed: latest.map(|s| {
            let days_ago = chrono::NaiveDate::parse_from_str(&s.date, "%Y-%m-%d")
                .map(|d| (now.date_naive() - d).num_days())
                .unwrap_or(0);
            Refreshed {
                date: s.date.clone(),
                days_ago,
                old: days_ago >= crate::mcp::tracking::STALE_DAYS,
                source: s.source.clone(),
            }
        }),
        videos: videos
            .iter()
            .take(MAX_VIDEOS)
            .map(|r| video(profile, r))
            .collect(),
        yours: yours(profile, latest, &rows),
        formats,
        ideas: profile
            .ideas
            .iter()
            .rev()
            .map(|i| idea(profile, &rows, i))
            .collect(),
        channels,
    }
}

/// A project's record list, as "Make it" wrote it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectIdea {
    pub title: String,
    pub profile: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default)]
    pub why: String,
    /// What to record, in order.
    #[serde(default)]
    pub record: Vec<String>,
    #[serde(default)]
    pub length: Length,
    /// The videos it comes from.
    #[serde(default)]
    pub sources: Vec<String>,
    /// The places in `record` ticked off on the Record page, in order (STU-6).
    #[serde(default)]
    pub done: Vec<usize>,
}

/// The idea a project was made from, if it was.
pub fn project_idea(project: &Path) -> Option<ProjectIdea> {
    crate::files::load_json(&project.join(IDEA_FILE))
}

/// Ticks a thing to record off, or back on, in the project's record list.
pub fn tick(project: &Path, index: usize, done: bool) -> Result<ProjectIdea, String> {
    let mut idea = project_idea(project).ok_or("This video was not made from an idea")?;
    if index >= idea.record.len() {
        return Err(format!(
            "The record list has {} things to record",
            idea.record.len()
        ));
    }
    idea.done.retain(|&i| i != index && i < idea.record.len());
    if done {
        idea.done.push(index);
    }
    idea.done.sort_unstable();
    crate::files::save_json(&project.join(IDEA_FILE), &idea)?;
    Ok(idea)
}

/// Changes an idea's status: `idea`, `making`, `made` or `dropped`.
pub fn set_status(root: &Path, slug: &str, title: &str, status: &str) -> Result<(), String> {
    let status = status.trim().to_lowercase();
    if !super::STATUSES.contains(&status.as_str()) {
        return Err(format!("A status is one of {}", super::STATUSES.join(", ")));
    }
    let mut profile = super::load(root, slug)?;
    let idea = profile
        .ideas
        .iter_mut()
        .find(|i| i.title == title)
        .ok_or_else(|| format!("No idea \"{title}\""))?;
    idea.status = status;
    super::save(root, &profile)
}

/// Writes the record list into a new project folder and notes the project on the idea, which
/// is being made from now on.
pub fn made_into(
    root: &Path,
    slug: &str,
    title: &str,
    project: &Path,
) -> Result<ProjectIdea, String> {
    let mut profile = super::load(root, slug)?;
    let idea = profile
        .ideas
        .iter_mut()
        .find(|i| i.title == title)
        .ok_or_else(|| format!("No idea \"{title}\""))?;
    let written = ProjectIdea {
        title: idea.title.clone(),
        profile: slug.into(),
        format: idea.format.clone(),
        why: idea.why.clone(),
        record: idea.record_list(),
        length: idea.length,
        sources: idea.sources.clone(),
        done: Vec::new(),
    };
    crate::files::save_json(&project.join(IDEA_FILE), &written)?;
    idea.project = Some(project.to_string_lossy().into_owned());
    if idea.status == "idea" {
        idea.status = "making".into();
    }
    super::save(root, &profile)?;
    Ok(written)
}

/// The idea's own project, when "Make it" made one and it is still there.
pub fn made_project(root: &Path, slug: &str, title: &str) -> Option<std::path::PathBuf> {
    let profile = super::load(root, slug).ok()?;
    let path = profile
        .ideas
        .iter()
        .find(|i| i.title == title)?
        .project
        .as_deref()
        .map(std::path::PathBuf::from)?;
    path.is_dir().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::super::source::{refresh, tests as saved, Keyless};
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn refreshed() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut gta = super::super::pick(dir.path(), None).unwrap();
        gta.channels
            .retain(|c| c.id == saved::HJ || c.id == saved::AERO);
        let source = Keyless::new(saved::saved());
        let snap = refresh(
            &source,
            &gta,
            None,
            saved::now(),
            &|_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap();
        super::super::save_snapshot(dir.path(), &snap).unwrap();
        let prison = snap
            .channels
            .iter()
            .flat_map(|c| &c.videos)
            .find(|v| v.title.contains("Breached The Prison"))
            .unwrap()
            .id
            .clone();
        gta.ideas.push(Idea {
            title: "ΜΠΗΚΑ ΚΡΥΦΑ ΣΤΗ ΦΥΛΑΚΗ".into(),
            format: Some("Break in unseen".into()),
            sources: vec![prison, "goneVideo01".into()],
            record: "Drive to the prison\nClimb the wall".into(),
            status: "idea".into(),
            ..Default::default()
        });
        super::super::save(dir.path(), &gta).unwrap();
        dir
    }

    #[test]
    fn the_page_has_videos_formats_ideas_and_channels() {
        let dir = refreshed();
        let page = build(dir.path(), None, saved::now()).unwrap();
        assert_eq!(page.slug, "gta6");
        assert_eq!(page.language.as_deref(), Some("Greek"));
        assert!(!page.refreshed.as_ref().unwrap().old);
        let first = &page.videos[0];
        assert!(first.title.contains("Breached The Prison"), "{first:?}");
        assert_eq!(first.formats, ["Break in unseen"]);
        assert!(page.videos.iter().all(|v| v.tag != Tag::Mine));
        let aero = &page.yours[0];
        assert_eq!(page.yours.len(), 1);
        assert!(
            aero.long
                .iter()
                .chain(&aero.shorts)
                .any(|v| v.title == "ΣΠΑΩ 20 ΜΥΘΟΥΣ ΣΤΟ GTA 6!"),
            "{aero:?}"
        );
        assert!(aero.long.iter().all(|v| !v.short) && aero.shorts.iter().all(|v| v.short));
        assert!(aero.long.len() <= YOURS_SHOWN && aero.shorts.len() <= YOURS_SHOWN);
        assert!(
            aero.long_usual.is_some() && aero.short_usual.is_some(),
            "{aero:?}"
        );
        // Each against the channel's own usual.
        for v in aero.long.iter().chain(&aero.shorts) {
            let usual = if v.short {
                aero.short_usual
            } else {
                aero.long_usual
            };
            if let (Some(views), Some(usual)) = (v.views, usual) {
                let ratio = views as f64 / usual as f64;
                assert!((v.ratio.unwrap() - ratio).abs() < 0.06, "{v:?} {usual}");
            }
        }
        let myths = page
            .formats
            .iter()
            .find(|f| f.name == "Myths with a count")
            .unwrap();
        assert_eq!(myths.made_by_you.as_ref().unwrap().age_days, Some(0.0));
        let idea = &page.ideas[0];
        assert_eq!(idea.sources.len(), 1, "the gone id is left out");
        assert_eq!(idea.record, ["Drive to the prison", "Climb the wall"]);
        assert_eq!(page.channels.len(), 2);
        assert!(page.channels.iter().any(|c| c.tag == Tag::Mine));
    }

    #[test]
    fn two_channels_with_one_name_keep_their_own_videos() {
        let dir = refreshed();
        let (latest, _) = super::super::latest_two(dir.path(), "gta6");
        let mut snap = latest.unwrap();
        let mut gta = super::super::load(dir.path(), "gta6").unwrap();
        // HJDoogan's videos stay HJDoogan's when The Aero is called the same.
        for c in &mut gta.channels {
            c.name = "Same name".into();
        }
        for c in &mut snap.channels {
            c.name = "Same name".into();
        }
        // HJDoogan read first, so a match by name would hand The Aero its videos.
        snap.channels.sort_by_key(|c| c.id != saved::HJ);
        super::super::save(dir.path(), &gta).unwrap();
        super::super::save_snapshot(dir.path(), &snap).unwrap();
        let page = build(dir.path(), Some("gta6"), saved::now()).unwrap();
        let ids_of = |id: &str| -> Vec<String> {
            let c = snap.channels.iter().find(|c| c.id == id).unwrap();
            c.videos.iter().map(|v| v.id.clone()).collect()
        };
        let aero = &page.yours[0];
        assert!(!aero.long.is_empty());
        let theirs = ids_of(saved::HJ);
        assert!(
            aero.long
                .iter()
                .chain(&aero.shorts)
                .all(|v| !theirs.contains(&v.id)),
            "{aero:?}"
        );
        let hj = page.channels.iter().find(|c| c.id == saved::HJ).unwrap();
        let mine = page.channels.iter().find(|c| c.id == saved::AERO).unwrap();
        let read = |id: &str| {
            snap.channels
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .videos
                .iter()
                .filter(|v| !v.short)
                .count()
                .min(numbers::MEDIAN_OF)
        };
        assert_eq!(hj.long_read, read(saved::HJ));
        assert_eq!(mine.long_read, read(saved::AERO));
    }

    /// The page of a real research folder as JSON (the preview build's `mock/ideas.json`):
    /// `AEROEDITS_RESEARCH_DIR=<dir> AEROEDITS_IDEAS_JSON=<file> cargo test --lib ideas_page_json -- --ignored`
    /// (`AEROEDITS_IDEAS_PROFILE=stickman` for another niche: `mock/ideas-stickman.json`).
    #[test]
    #[ignore]
    fn ideas_page_json() {
        let root = std::env::var(crate::video_research::ENV).expect("AEROEDITS_RESEARCH_DIR");
        let out = std::env::var("AEROEDITS_IDEAS_JSON").expect("AEROEDITS_IDEAS_JSON");
        let profile = std::env::var("AEROEDITS_IDEAS_PROFILE").ok();
        let page = build(Path::new(&root), profile.as_deref(), Utc::now()).unwrap();
        std::fs::write(out, serde_json::to_string_pretty(&page).unwrap() + "\n").unwrap();
    }

    #[test]
    fn make_it_writes_the_record_list_and_marks_the_idea() {
        let dir = refreshed();
        let project = tempfile::tempdir().unwrap();
        let title = "ΜΠΗΚΑ ΚΡΥΦΑ ΣΤΗ ΦΥΛΑΚΗ";
        let made = made_into(dir.path(), "gta6", title, project.path()).unwrap();
        assert_eq!(made.record.len(), 2);
        assert_eq!(project_idea(project.path()).unwrap(), made);
        let page = build(dir.path(), Some("gta6"), saved::now()).unwrap();
        assert_eq!(page.ideas[0].status, "making");
        assert_eq!(
            made_project(dir.path(), "gta6", title).as_deref(),
            Some(project.path())
        );
        set_status(dir.path(), "gta6", title, "dropped").unwrap();
        assert!(set_status(dir.path(), "gta6", title, "gone").is_err());
        assert!(made_into(dir.path(), "gta6", "nothing", project.path()).is_err());
    }

    #[test]
    fn the_record_list_is_ticked_off_and_kept() {
        let dir = refreshed();
        let project = tempfile::tempdir().unwrap();
        made_into(dir.path(), "gta6", "ΜΠΗΚΑ ΚΡΥΦΑ ΣΤΗ ΦΥΛΑΚΗ", project.path()).unwrap();
        assert_eq!(tick(project.path(), 1, true).unwrap().done, [1]);
        assert_eq!(tick(project.path(), 0, true).unwrap().done, [0, 1]);
        assert_eq!(tick(project.path(), 0, true).unwrap().done, [0, 1]);
        assert_eq!(tick(project.path(), 1, false).unwrap().done, [0]);
        assert_eq!(project_idea(project.path()).unwrap().done, [0]);
        assert!(tick(project.path(), 2, true).is_err());
        let other = tempfile::tempdir().unwrap();
        assert!(tick(other.path(), 0, true).is_err());
    }
}
