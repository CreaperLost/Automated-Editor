//! Channels (STU-9): The Aero and Aero, each a YouTube channel with its own topic. A channel is
//! the top level of the app: Home, Ideas and uploads show the one picked. It keeps its name,
//! topic, language and colour, and points to things that exist already: the preset and style a
//! new video starts with, the research profile its ideas come from and the accounts its videos
//! go to. A project says its channel in its `aeroedits.json`.
use crate::project::folder::{load_project_file, save_project_file};
use crate::transcript::SpokenLanguage;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILE: &str = "channels.json";
const MAX_CHANNELS: usize = 20;
const MAX_NAME: usize = 40;
const MAX_TOPIC: usize = 80;
/// The colours a channel can wear, so the two names are told apart at a glance.
pub const COLOURS: [&str; 8] = [
    "#e0533d", "#3d8be0", "#43b06b", "#d6a12b", "#9b5de5", "#e05497", "#2bb3c0", "#8a8f98",
];

/// Where its videos go. Each is a Zernio account id; none: the one picked in Accounts.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Accounts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub youtube: Option<String>,
    /// The YouTube channel's name when it was picked, to say it without asking Zernio.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub youtube_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiktok: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub instagram: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    /// Fixed once made: projects keep it.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub topic: String,
    /// What its videos speak: transcripts and AI passes follow it.
    #[serde(default)]
    pub language: SpokenLanguage,
    /// One of [`COLOURS`].
    #[serde(default)]
    pub colour: String,
    /// The preset a new video follows.
    pub preset: String,
    /// The style a new video wears; empty: its preset's.
    #[serde(default)]
    pub style: String,
    /// The research profile its ideas come from (`tracking`), by slug.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(default)]
    pub accounts: Accounts,
    /// Names spelled the channel's way (NAM-1), such as Jason or Λος Σάντος: transcripts,
    /// captions, titles and descriptions of its videos take this spelling ([`crate::names`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names: Vec<String>,
    /// Names the app noticed in a fixed word, waiting for the user's yes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names_waiting: Vec<crate::names::Waiting>,
    /// Names the user said no to: never asked again (as [`crate::names`] compares them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub names_refused: Vec<String>,
}

fn path(config: &Path) -> PathBuf {
    config.join(FILE)
}

/// George's two channels (23 Dec), written the first time.
fn starting() -> Vec<Channel> {
    vec![
        Channel {
            id: "the-aero".into(),
            name: "The Aero".into(),
            topic: "GTA 6 and myths".into(),
            language: SpokenLanguage::Greek,
            colour: COLOURS[0].into(),
            preset: crate::preset::GTA6.into(),
            style: String::new(),
            profile: Some("gta6".into()),
            accounts: Accounts::default(),
            names: Vec::new(),
            names_waiting: Vec::new(),
            names_refused: Vec::new(),
        },
        Channel {
            id: "aero".into(),
            name: "Aero".into(),
            topic: "AI education".into(),
            language: SpokenLanguage::English,
            colour: COLOURS[1].into(),
            preset: crate::preset::DEFAULT.into(),
            style: String::new(),
            profile: None,
            accounts: Accounts::default(),
            names: Vec::new(),
            names_waiting: Vec::new(),
            names_refused: Vec::new(),
        },
    ]
}

/// Every channel, in the order they were made. The first read writes The Aero and Aero.
pub fn list(config: &Path) -> Vec<Channel> {
    let file = path(config);
    if let Some(channels) = crate::files::load_json::<Vec<Channel>>(&file) {
        return channels;
    }
    if file.exists() {
        // A damaged file is not overwritten: the user may want it back.
        return Vec::new();
    }
    let channels = starting();
    let _ = crate::files::save_json(&file, &channels);
    channels
}

/// The channels to change. A file that can't be read is refused rather than written over, so
/// what it held can still be put back.
fn editable(config: &Path) -> Result<Vec<Channel>, String> {
    let file = path(config);
    if file.exists() && crate::files::load_json::<Vec<Channel>>(&file).is_none() {
        return Err(format!(
            "The channels file {} can't be read, so it was left as it is. Fix it or delete it \
             (The Aero and Aero come back), then try again",
            file.display()
        ));
    }
    Ok(list(config))
}

pub fn get(config: &Path, id: &str) -> Option<Channel> {
    list(config).into_iter().find(|c| c.id == id)
}

/// Channel `key`, by id or name (any case).
pub fn find(config: &Path, key: &str) -> Result<Channel, String> {
    let all = list(config);
    let key = key.trim();
    all.iter()
        .find(|c| c.id == key || c.name.eq_ignore_ascii_case(key))
        .cloned()
        .ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|c| c.name.as_str()).collect();
            format!(
                "There is no channel \"{key}\" (there are: {})",
                names.join(", ")
            )
        })
}

fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.trim().to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c);
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-').to_string();
    if slug.is_empty() {
        "channel".into()
    } else {
        slug
    }
}

/// Adds `channel` (an empty id) or changes the one with its id; returns them all.
pub fn save(config: &Path, mut channel: Channel) -> Result<Vec<Channel>, String> {
    channel.name = channel.name.trim().to_string();
    channel.topic = channel.topic.trim().to_string();
    if channel.name.is_empty() {
        return Err("Give the channel a name".into());
    }
    if channel.name.chars().count() > MAX_NAME {
        return Err(format!("Keep the name under {MAX_NAME} characters"));
    }
    if channel.topic.chars().count() > MAX_TOPIC {
        return Err(format!("Keep the topic under {MAX_TOPIC} characters"));
    }
    crate::preset::store::load(&channel.preset)?;
    if !channel.style.is_empty() {
        crate::style::store::load(&channel.style)?;
    }
    if !COLOURS.contains(&channel.colour.as_str()) {
        channel.colour = COLOURS[0].into();
    }
    let mut channels = editable(config)?;
    // The waiting and refused names change only by `names::notice` and `names::answer`: a page
    // opened before the app noticed a name must not drop it when it saves.
    let stored = channels
        .iter()
        .find(|c| c.id == channel.id && !c.id.is_empty());
    channel.names_waiting = stored.map(|c| c.names_waiting.clone()).unwrap_or_default();
    channel.names_refused = stored.map(|c| c.names_refused.clone()).unwrap_or_default();
    crate::names::tidy(&mut channel)?;
    if channels
        .iter()
        .any(|c| c.id != channel.id && c.name.eq_ignore_ascii_case(&channel.name))
    {
        return Err(format!(
            "There is a channel called {} already",
            channel.name
        ));
    }
    if channel.id.is_empty() {
        if channels.len() >= MAX_CHANNELS {
            return Err(format!("{MAX_CHANNELS} channels is the most"));
        }
        let base = slug(&channel.name);
        channel.id = (1..)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base}-{n}")
                }
            })
            .find(|id| channels.iter().all(|c| &c.id != id))
            .unwrap_or(base);
        channels.push(channel);
    } else {
        let at = channels
            .iter()
            .position(|c| c.id == channel.id)
            .ok_or("That channel is not there any more")?;
        channels[at] = channel;
    }
    crate::files::save_json(&path(config), &channels)?;
    Ok(channels)
}

/// Changes channel `id` with `change` and saves it, refusing a file that can't be read.
pub fn update(
    config: &Path,
    id: &str,
    change: impl FnOnce(&mut Channel) -> Result<(), String>,
) -> Result<Vec<Channel>, String> {
    let mut channels = editable(config)?;
    let channel = channels
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or("That channel is not there any more")?;
    change(channel)?;
    crate::names::tidy(channel)?;
    crate::files::save_json(&path(config), &channels)?;
    Ok(channels)
}

/// Removes channel `id`. Its videos stay, with no channel.
pub fn remove(config: &Path, id: &str) -> Result<Vec<Channel>, String> {
    let mut channels = editable(config)?;
    channels.retain(|c| c.id != id);
    crate::files::save_json(&path(config), &channels)?;
    Ok(channels)
}

/// The channel a project belongs to, by id.
pub fn of_project(root: &Path) -> Option<String> {
    load_project_file(root).ok().flatten()?.channel
}

/// Puts a project in channel `id` (`None`: in none). Only the label changes: its look and
/// preset stay as they are.
pub fn set_project(root: &Path, id: Option<&str>) -> Result<(), String> {
    let mut file = load_project_file(root)?.ok_or("That folder is not an Aero Studio project")?;
    file.channel = id.map(str::to_string);
    save_project_file(root, &file)
}

/// A new video's edit dressed for `channel`: its preset, and its style (else the preset's).
pub fn dress(
    document: &crate::project::revision::EditDocument,
    channel: &Channel,
) -> Result<crate::project::revision::EditDocument, String> {
    let presets = crate::preset::store::dir();
    let name = crate::preset::store::current_name(&presets, &channel.preset);
    let Ok(preset) = crate::preset::store::load(&name) else {
        // A preset taken away since: the video starts as any other.
        return Ok(document.clone());
    };
    let mut next = crate::preset::switch(document, &preset.name)?;
    let style = if channel.style.is_empty() {
        preset.style.clone()
    } else {
        channel.style.clone()
    };
    if let Ok(style) = crate::style::store::load(&style) {
        next.style = style.name;
    }
    Ok(next)
}

/// The language a project's speech is in, from its channel, when the channel sets one.
pub fn language_of(config: &Path, root: &Path) -> Option<SpokenLanguage> {
    let channel = get(config, &of_project(root)?)?;
    (channel.language != SpokenLanguage::Auto).then_some(channel.language)
}

/// The status line for a project of a channel: its name, topic and language.
pub fn status_line(config: &Path, root: &Path) -> Option<String> {
    let channel = get(config, &of_project(root)?)?;
    let mut line = format!("Channel: {}", channel.name);
    if !channel.topic.is_empty() {
        line.push_str(&format!(" ({})", channel.topic));
    }
    if let Some(language) = channel.language.fixed() {
        line.push_str(&format!(", spoken in {}", language.label()));
    }
    line.push('.');
    if !channel.names.is_empty() {
        const SHOWN: usize = 20;
        let mut names = channel.names[..channel.names.len().min(SHOWN)].join(", ");
        if channel.names.len() > SHOWN {
            names.push_str(&format!(" and {} more", channel.names.len() - SHOWN));
        }
        line.push_str(&format!(
            " Its names, spelled this way (the app respells them in transcripts, titles and \
             descriptions): {names}."
        ));
    }
    Some(line)
}

/// The channel whose ideas come from research profile `slug`.
pub fn with_profile(config: &Path, slug: &str) -> Option<Channel> {
    list(config)
        .into_iter()
        .find(|c| c.profile.as_deref() == Some(slug))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn channel(name: &str) -> Channel {
        Channel {
            id: String::new(),
            name: name.into(),
            topic: "Cooking".into(),
            language: SpokenLanguage::English,
            colour: COLOURS[2].into(),
            preset: crate::preset::DEFAULT.into(),
            style: String::new(),
            profile: None,
            accounts: Accounts::default(),
            names: Vec::new(),
            names_waiting: Vec::new(),
            names_refused: Vec::new(),
        }
    }

    #[test]
    fn the_two_channels_are_there_the_first_time_and_kept() {
        let dir = tempfile::tempdir().unwrap();
        let first = list(dir.path());
        let names: Vec<&str> = first.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["The Aero", "Aero"]);
        assert_eq!(first[0].language, SpokenLanguage::Greek);
        assert_eq!(first[0].profile.as_deref(), Some("gta6"));
        assert_eq!(with_profile(dir.path(), "gta6").unwrap().id, "the-aero");
        // Removing both leaves none: they are not written again.
        remove(dir.path(), "the-aero").unwrap();
        remove(dir.path(), "aero").unwrap();
        assert!(list(dir.path()).is_empty());
    }

    #[test]
    fn a_channel_is_added_changed_and_refused_when_wrong() {
        let dir = tempfile::tempdir().unwrap();
        let all = save(dir.path(), channel("Aero Kitchen")).unwrap();
        let made = all.last().unwrap().clone();
        assert_eq!(made.id, "aero-kitchen");
        let again = save(dir.path(), channel("Aero kitchen")).unwrap_err();
        assert!(again.contains("already"), "{again}");
        let mut changed = made.clone();
        changed.topic = "Baking".into();
        changed.colour = "pink".into();
        let all = save(dir.path(), changed).unwrap();
        let kept = all.iter().find(|c| c.id == "aero-kitchen").unwrap();
        assert_eq!(
            (kept.topic.as_str(), kept.colour.as_str()),
            ("Baking", COLOURS[0])
        );
        assert!(save(dir.path(), channel("  ")).is_err());
        let mut bad = channel("Other");
        bad.preset = "No such preset".into();
        assert!(save(dir.path(), bad).is_err());
    }

    #[test]
    fn a_damaged_channels_file_is_never_written_over() {
        let dir = tempfile::tempdir().unwrap();
        let file = path(dir.path());
        std::fs::write(&file, "[{\"id\": \"the-aero\", \"name\": ").unwrap();
        assert!(list(dir.path()).is_empty());
        let added = save(dir.path(), channel("Aero Kitchen")).unwrap_err();
        assert!(added.contains("can't be read"), "{added}");
        let removed = remove(dir.path(), "the-aero").unwrap_err();
        assert!(removed.contains("can't be read"), "{removed}");
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "[{\"id\": \"the-aero\", \"name\": "
        );
        // Deleted, the two channels come back and saving works again.
        std::fs::remove_file(&file).unwrap();
        assert_eq!(save(dir.path(), channel("Aero Kitchen")).unwrap().len(), 3);
    }

    #[test]
    fn a_project_says_its_channel_and_its_language_follows() {
        let config = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let folder =
            crate::project::folder::create_project_folder(work.path(), "Myths", None).unwrap();
        assert_eq!(of_project(&folder), None);
        assert_eq!(language_of(config.path(), &folder), None);
        set_project(&folder, Some("the-aero")).unwrap();
        assert_eq!(of_project(&folder).as_deref(), Some("the-aero"));
        assert_eq!(
            language_of(config.path(), &folder),
            Some(SpokenLanguage::Greek)
        );
        set_project(&folder, None).unwrap();
        assert_eq!(of_project(&folder), None);
    }

    #[test]
    fn a_new_video_in_a_channel_wears_its_preset_and_style() {
        let config = tempfile::tempdir().unwrap();
        let aero = get(config.path(), "the-aero").unwrap();
        let dressed = dress(&crate::project::revision::EditDocument::default(), &aero).unwrap();
        assert_eq!(dressed.preset, crate::preset::GTA6);
        assert_eq!(dressed.style, crate::style::GTA6);
        let mut own = aero.clone();
        own.style = crate::style::AFTERGLOW.into();
        let dressed = dress(&crate::project::revision::EditDocument::default(), &own).unwrap();
        assert_eq!(dressed.style, crate::style::AFTERGLOW);
    }
}
