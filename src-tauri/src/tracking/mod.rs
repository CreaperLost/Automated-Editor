//! The channels a niche follows (TRK-1, TRK-2, TRK-6): research profiles, their daily snapshots of
//! every channel's latest uploads, the formats several channels repeat and the ideas kept from
//! them. The app reads and counts; the user's own agent names formats and writes ideas
//! (`video_research` `profiles` .. `idea`, [`crate::mcp::tracking`]). Kept beside
//! [`crate::video_research`]'s downloads, in its folder's `profiles/`.
pub mod numbers;
pub mod page;
pub mod source;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The folder under the research folder.
pub const DIR: &str = "profiles";
/// The profile every computer starts with.
const BUILT_IN: &str = include_str!("../../assets/research-gta6.json");
/// Niches ready to add (TRK-7): channels and formats picked on 27 Dec. Added when the user asks,
/// by `profiles` with the niche's title or from the Ideas page.
const STARTERS: [&str; 3] = [
    include_str!("../../assets/research-stickman.json"),
    include_str!("../../assets/research-mini-drama.json"),
    include_str!("../../assets/research-automations.json"),
];

/// How a channel counts: its owner's own is compared, never ranked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tag {
    /// The user's own channel.
    Mine,
    /// About the user's size.
    #[default]
    Peer,
    /// Sets the trends.
    Big,
}

impl Tag {
    pub fn parse(text: &str) -> Result<Tag, String> {
        match text.trim().to_lowercase().as_str() {
            "mine" => Ok(Tag::Mine),
            "peer" => Ok(Tag::Peer),
            "big" => Ok(Tag::Big),
            other => Err(format!("`tag` is mine, peer or big, not \"{other}\"")),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Tag::Mine => "mine",
            Tag::Peer => "peer",
            Tag::Big => "big",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    /// YouTube's channel id, `UC...`.
    pub id: String,
    /// The `@` name, without the `@`.
    #[serde(default)]
    pub handle: String,
    pub name: String,
    #[serde(default)]
    pub tag: Tag,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// What the channel makes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// An idea several channels repeat. The agent names it; its videos are those whose title has
/// one of its `words`, and those named in `videos`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Format {
    pub name: String,
    #[serde(default)]
    pub note: String,
    /// Title phrases: each word, in order, starts a word of the title (`rob every` finds
    /// "Robbing EVERY Bank").
    #[serde(default)]
    pub words: Vec<String>,
    /// Video ids given by hand.
    #[serde(default)]
    pub videos: Vec<String>,
    /// `YYYY-MM-DD`.
    #[serde(default)]
    pub added: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Length {
    #[default]
    Long,
    Short,
}

/// A video to make, with the videos it comes from.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Idea {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// Video ids, each in one of the profile's snapshots.
    pub sources: Vec<String>,
    #[serde(default)]
    pub why: String,
    /// What to record.
    #[serde(default)]
    pub record: String,
    #[serde(default)]
    pub length: Length,
    /// idea, making, made or dropped.
    pub status: String,
    #[serde(default)]
    pub added: String,
    /// The project "Make it" made for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

impl Idea {
    /// What to record, one thing a line: the agent writes lines, or a sentence with `;`.
    pub fn record_list(&self) -> Vec<String> {
        self.record
            .split(['\n', ';'])
            .map(|l| l.trim().trim_start_matches(['-', '*', '•']).trim())
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect()
    }
}

pub const STATUSES: [&str; 4] = ["idea", "making", "made", "dropped"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    /// Its file's name: `a-z`, `0-9` and `-`.
    pub slug: String,
    pub title: String,
    /// A title with one of these is on the topic.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// What the user makes in it: `long`, `shorts`.
    #[serde(default)]
    pub makes: Vec<String>,
    #[serde(default)]
    pub channels: Vec<Channel>,
    #[serde(default)]
    pub formats: Vec<Format>,
    #[serde(default)]
    pub ideas: Vec<Idea>,
    /// A faceless niche's genre: "Make it" starts a faceless production of it, not a recording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faceless: Option<crate::faceless::genre::Genre>,
}

impl Profile {
    pub fn on_topic(&self, title: &str) -> bool {
        let title = title.to_lowercase();
        self.keywords.is_empty()
            || self
                .keywords
                .iter()
                .any(|k| title.contains(&k.to_lowercase()))
    }

    pub fn channel(&self, id: &str) -> Option<&Channel> {
        self.channels.iter().find(|c| c.id == id)
    }

    /// The language of the user's own channel (`el`), which idea titles are written in.
    pub fn language(&self) -> Option<&str> {
        self.channels
            .iter()
            .find(|c| c.tag == Tag::Mine)
            .and_then(|c| c.language.as_deref())
            .map(str::trim)
            .filter(|l| !l.is_empty())
    }
}

/// A language's name in English: `el` → Greek.
pub fn language_name(code: &str) -> String {
    match code.trim().to_lowercase().as_str() {
        "el" => "Greek".into(),
        "en" => "English".into(),
        "de" => "German".into(),
        "es" => "Spanish".into(),
        "fr" => "French".into(),
        "it" => "Italian".into(),
        "ru" => "Russian".into(),
        other => other.into(),
    }
}

/// False when the language has its own letters and the text has none of them (an English title
/// for a Greek channel). Languages written in Latin letters always pass.
pub fn written_in(code: &str, text: &str) -> bool {
    let own: fn(char) -> bool = match code.trim().to_lowercase().as_str() {
        "el" => |c| matches!(c, '\u{0370}'..='\u{03FF}' | '\u{1F00}'..='\u{1FFF}'),
        "ru" | "uk" | "bg" | "sr" => |c| matches!(c, '\u{0400}'..='\u{04FF}'),
        _ => return true,
    };
    text.chars().any(own)
}

/// One video as a refresh read it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Video {
    pub id: String,
    pub title: String,
    /// RFC 3339, UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub published: Option<String>,
    /// False when YouTube's listing gave it as "3 weeks ago".
    #[serde(default)]
    pub date_exact: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub views: Option<u64>,
    /// False when the listing rounded it ("16K").
    #[serde(default)]
    pub views_exact: bool,
    /// The day the views were read, `YYYY-MM-DD`.
    #[serde(default)]
    pub seen: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<u32>,
    #[serde(default)]
    pub short: bool,
}

impl Video {
    pub fn url(&self) -> String {
        if self.short {
            format!("https://www.youtube.com/shorts/{}", self.id)
        } else {
            format!("https://www.youtube.com/watch?v={}", self.id)
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelSnap {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subscribers: Option<u64>,
    /// Newest first.
    pub videos: Vec<Video>,
    /// What went wrong reading it; the videos are then those known before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
}

/// Every channel of a profile on one day; a second refresh that day replaces it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub profile: String,
    /// `YYYY-MM-DD`.
    pub date: String,
    /// RFC 3339.
    pub taken: String,
    /// Where the numbers came from.
    #[serde(default)]
    pub source: String,
    pub channels: Vec<ChannelSnap>,
}

impl Snapshot {
    pub fn video(&self, id: &str) -> Option<(&ChannelSnap, &Video)> {
        self.channels
            .iter()
            .find_map(|c| c.videos.iter().find(|v| v.id == id).map(|v| (c, v)))
    }
}

pub fn dir(root: &Path) -> PathBuf {
    root.join(DIR)
}

/// A slug from a title: `GTA 6 creators` → `gta-6-creators`.
pub fn slug_of(title: &str) -> String {
    let mut slug = String::new();
    for c in title.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    slug.trim_end_matches('-').chars().take(40).collect()
}

fn checked(slug: &str) -> Result<&str, String> {
    let slug = slug.trim();
    if slug.is_empty()
        || slug.len() > 40
        || !slug
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(format!("No profile \"{slug}\": `profiles` lists them"));
    }
    Ok(slug)
}

/// Every profile, by title. The built-in GTA 6 one is written the first time.
pub fn list(root: &Path) -> Vec<Profile> {
    let dir = dir(root);
    let read = || -> Vec<Profile> {
        std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .filter_map(|p| crate::files::load_json::<Profile>(&p))
            .collect()
    };
    let mut all = read();
    if all.is_empty() {
        if let Ok(built_in) = serde_json::from_str::<Profile>(BUILT_IN) {
            if save(root, &built_in).is_ok() {
                all = read();
            }
        }
    }
    all.sort_by(|a, b| a.title.cmp(&b.title));
    all
}

/// The starter niches not added yet.
pub fn starters(root: &Path) -> Vec<Profile> {
    let have: Vec<String> = list(root).into_iter().map(|p| p.slug).collect();
    STARTERS
        .iter()
        .filter_map(|json| serde_json::from_str::<Profile>(json).ok())
        .filter(|p| !have.contains(&p.slug))
        .collect()
}

/// Adds the starter niche with this slug or title.
pub fn add_starter(root: &Path, name: &str) -> Result<Profile, String> {
    let slug = slug_of(name);
    let starter = starters(root)
        .into_iter()
        .find(|p| p.slug == slug || slug_of(&p.title) == slug)
        .ok_or_else(|| format!("No starter niche \"{name}\" left to add"))?;
    save(root, &starter)?;
    Ok(starter)
}

pub fn load(root: &Path, slug: &str) -> Result<Profile, String> {
    let slug = checked(slug)?;
    list(root)
        .into_iter()
        .find(|p| p.slug == slug)
        .ok_or_else(|| format!("No profile \"{slug}\": `profiles` lists them"))
}

/// The profile named, or the only one there is.
pub fn pick(root: &Path, slug: Option<&str>) -> Result<Profile, String> {
    if let Some(slug) = slug.map(str::trim).filter(|s| !s.is_empty()) {
        return load(root, &slug.to_lowercase());
    }
    let mut all = list(root);
    match all.len() {
        1 => Ok(all.remove(0)),
        0 => Err("No profile yet: `profiles` with `title` adds one".into()),
        _ => Err(format!(
            "Say which `profile`: {}",
            all.iter()
                .map(|p| p.slug.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        )),
    }
}

pub fn save(root: &Path, profile: &Profile) -> Result<(), String> {
    let slug = checked(&profile.slug)?;
    let dir = dir(root);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    crate::files::save_json(&dir.join(format!("{slug}.json")), profile)
}

fn snapshot_dir(root: &Path, slug: &str) -> PathBuf {
    dir(root).join(slug).join("snapshots")
}

/// The days with a snapshot, oldest first.
pub fn snapshot_days(root: &Path, slug: &str) -> Vec<String> {
    let mut days: Vec<String> = std::fs::read_dir(snapshot_dir(root, slug))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let day = name.strip_suffix(".json")?;
            chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok()?;
            Some(day.to_string())
        })
        .collect();
    days.sort();
    days
}

pub fn snapshot(root: &Path, slug: &str, day: &str) -> Option<Snapshot> {
    crate::files::load_json(&snapshot_dir(root, slug).join(format!("{day}.json")))
}

/// The newest snapshot, and the one of the day before it (for growth).
pub fn latest_two(root: &Path, slug: &str) -> (Option<Snapshot>, Option<Snapshot>) {
    let days = snapshot_days(root, slug);
    let mut newest = days.iter().rev();
    let latest = newest.next().and_then(|d| snapshot(root, slug, d));
    let before = newest.next().and_then(|d| snapshot(root, slug, d));
    (latest, before)
}

pub fn save_snapshot(root: &Path, snapshot: &Snapshot) -> Result<PathBuf, String> {
    let dir = snapshot_dir(root, checked(&snapshot.profile)?);
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let path = dir.join(format!("{}.json", snapshot.date));
    crate::files::save_json(&path, snapshot)?;
    Ok(path)
}

/// Every video id any snapshot of the profile has.
pub fn known_ids(root: &Path, slug: &str) -> std::collections::HashSet<String> {
    snapshot_days(root, slug)
        .iter()
        .filter_map(|d| snapshot(root, slug, d))
        .flat_map(|s| s.channels.into_iter().flat_map(|c| c.videos))
        .map(|v| v.id)
        .collect()
}

/// The words of a title, lower case, split on what is not a letter or digit.
fn title_words(title: &str) -> Vec<String> {
    title
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

/// Each word of `phrase`, in order, starts a word of `title` (not necessarily next to each other).
pub fn phrase_matches(phrase: &str, title: &str) -> bool {
    let wanted = title_words(phrase);
    if wanted.is_empty() {
        return false;
    }
    let words = title_words(title);
    let mut at = 0;
    for w in &wanted {
        match words[at..].iter().position(|t| t.starts_with(w.as_str())) {
            Some(i) => at += i + 1,
            None => return false,
        }
    }
    true
}

impl Format {
    pub fn has(&self, video: &Video) -> bool {
        self.videos.iter().any(|id| id == &video.id)
            || self.words.iter().any(|p| phrase_matches(p, &video.title))
    }
}

pub fn today() -> String {
    chrono::Utc::now().format("%Y-%m-%d").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_niches_are_added_by_title_once() {
        let dir = tempfile::tempdir().unwrap();
        let starters = starters(dir.path());
        assert_eq!(starters.len(), 3);
        for niche in &starters {
            assert!(niche.channels.len() >= 10, "{}", niche.slug);
            assert!(niche.formats.len() >= 5, "{}", niche.slug);
            assert!(niche.channels.iter().all(|c| c.id.starts_with("UC")));
            assert!(niche.channels.iter().all(|c| c.tag != Tag::Mine));
            if let Some(genre) = &niche.faceless {
                genre.validate().unwrap();
            }
        }
        let faceless: Vec<&str> = starters
            .iter()
            .filter(|p| p.faceless.is_some())
            .map(|p| p.slug.as_str())
            .collect();
        assert_eq!(faceless, ["stickman", "mini-drama"]);
        let added = add_starter(dir.path(), "Stickman stories").unwrap();
        assert_eq!(added.slug, "stickman");
        assert_eq!(load(dir.path(), "stickman").unwrap(), added);
        assert!(add_starter(dir.path(), "stickman").is_err(), "added once");
        add_starter(dir.path(), "mini-drama").unwrap();
        assert_eq!(super::starters(dir.path()).len(), 1);
        assert!(add_starter(dir.path(), "Knitting").is_err());
        // The built-in GTA 6 profile is still written first.
        assert!(list(dir.path()).iter().any(|p| p.slug == "gta6"));
    }

    #[test]
    fn the_built_in_profile_reads_and_is_written_once() {
        let dir = tempfile::tempdir().unwrap();
        let all = list(dir.path());
        assert_eq!(all.len(), 1);
        let gta = &all[0];
        assert_eq!(gta.slug, "gta6");
        assert_eq!(gta.channels.len(), 18);
        assert_eq!(
            gta.channels.iter().filter(|c| c.tag == Tag::Mine).count(),
            1
        );
        // The six of the first read (12 Dec), then those named on 27 Dec until every hit had one.
        for name in [
            "Break in unseen",
            "Rob every X",
            "Myths with a count",
            "24 hours",
            "Hunting rare animals",
            "Animal chaos in public",
        ] {
            assert!(gta.formats.iter().any(|f| f.name == name), "{name}");
        }
        // Changes stay: the built-in is not written over them.
        let mut changed = gta.clone();
        changed.channels.pop();
        save(dir.path(), &changed).unwrap();
        assert_eq!(pick(dir.path(), None).unwrap().channels.len(), 17);
        assert!(pick(dir.path(), Some("../x")).is_err());
    }

    #[test]
    fn a_phrase_finds_its_words_in_order_at_word_starts() {
        assert!(phrase_matches("rob every", "Robbing EVERY BANK in GTA 6"));
        assert!(phrase_matches(
            "follow 24 hours",
            "I Followed A COP In GTA 6 For 24 Hours."
        ));
        assert!(phrase_matches("myth", "Busting 33 MYTHS In GTA 6!"));
        assert!(!phrase_matches("every rob", "Robbing EVERY BANK"));
        assert!(!phrase_matches("hunt", "Shunting yard"));
        assert!(!phrase_matches("  ", "anything"));
    }

    #[test]
    fn a_title_is_checked_for_its_languages_letters() {
        assert!(written_in("el", "ΣΠΑΩ 20 ΜΥΘΟΥΣ ΣΤΟ GTA 6!"));
        assert!(!written_in("el", "Busting 20 myths in GTA 6"));
        assert!(written_in("en", "Anything"));
        assert_eq!(language_name("el"), "Greek");
        let idea = Idea {
            record: "- Drive to the prison\n- Climb the wall; hide from the guards".into(),
            ..Default::default()
        };
        assert_eq!(
            idea.record_list(),
            [
                "Drive to the prison",
                "Climb the wall",
                "hide from the guards"
            ]
        );
    }

    #[test]
    fn slugs_are_plain() {
        assert_eq!(slug_of("GTA 6 creators!"), "gta-6-creators");
        assert_eq!(slug_of("  Stickman  "), "stickman");
    }
}
