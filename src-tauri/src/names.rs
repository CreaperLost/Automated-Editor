//! A names list per channel (NAM-1): the names its videos keep saying (Jason, Lucia, Vice City,
//! Λος Σάντος), spelled the user's way. A video of the channel is transcribed with them as hints
//! and respelled after (the `vocabulary`), its title and description take their spelling when
//! saved, and the check finds a caption or title that spells one another way, with a fix.
//!
//! The list only grows at the user's word. When a fixed word reads like a name (the user's fix
//! or an agent's, in a transcript or a caption), the app keeps it waiting on the channel;
//! Settings › Channels asks "Add it?", and a no is never asked again.
use crate::channels::{self, Channel};
use crate::transcript::vocabulary::{self, letters};
use crate::transcript::{TranscriptWord, WordKind};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// Names a channel keeps at most: Scribe takes 100 hints a transcription.
pub const MAX_NAMES: usize = 100;
/// Scribe's own limits for a hint.
const MAX_CHARS: usize = 50;
const MAX_WORDS: usize = 5;
/// Fewer letters than this is never respelled (`vocabulary` skips it).
const MIN_LETTERS: usize = 3;
/// Names waiting for an answer at most; past it, new ones are not noticed until some are answered.
const MAX_WAITING: usize = 20;
/// Refused names remembered, newest.
const MAX_REFUSED: usize = 300;

/// A name the app noticed, waiting for the user's yes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Waiting {
    /// As it was written in the fix.
    pub name: String,
    /// What the transcript said before ("lusia"); empty for a word that was added.
    pub heard: String,
    /// The video it was fixed in, by its folder's name.
    pub video: String,
}

fn spaced(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Makes `channel`'s lists tidy: names trimmed and checked, one of each spelling (as letters,
/// without case or accents), and nothing waiting that was already answered.
pub fn tidy(channel: &mut Channel) -> Result<(), String> {
    let mut names: Vec<String> = Vec::new();
    for name in &channel.names {
        let name = spaced(name);
        if name.is_empty() {
            continue;
        }
        if name.chars().count() > MAX_CHARS || name.split(' ').count() > MAX_WORDS {
            return Err(format!(
                "Keep each name to {MAX_WORDS} words and {MAX_CHARS} characters: {name}"
            ));
        }
        if letters(&name).chars().count() < MIN_LETTERS {
            return Err(format!(
                "A name needs {MIN_LETTERS} letters or more: {name}"
            ));
        }
        if !names.iter().any(|n| letters(n) == letters(&name)) {
            names.push(name);
        }
    }
    if names.len() > MAX_NAMES {
        return Err(format!("A channel keeps {MAX_NAMES} names at most"));
    }
    channel.names = names;
    let mut refused: Vec<String> = Vec::new();
    for name in channel.names_refused.iter().rev() {
        let name = spaced(name);
        let key = letters(&name);
        if !key.is_empty()
            && !refused.iter().any(|r| letters(r) == key)
            && !channel.names.iter().any(|n| letters(n) == key)
        {
            refused.push(name);
        }
    }
    refused.truncate(MAX_REFUSED);
    refused.reverse();
    channel.names_refused = refused;
    let known = |key: &str, channel: &Channel| {
        channel
            .names
            .iter()
            .chain(&channel.names_refused)
            .any(|n| letters(n) == key)
    };
    let mut waiting: Vec<Waiting> = Vec::new();
    for ask in std::mem::take(&mut channel.names_waiting) {
        let key = letters(&ask.name);
        if key.chars().count() >= MIN_LETTERS
            && !known(&key, channel)
            && !waiting.iter().any(|w| letters(&w.name) == key)
        {
            waiting.push(ask);
        }
    }
    waiting.truncate(MAX_WAITING);
    channel.names_waiting = waiting;
    Ok(())
}

/// The names list of the channel the project at `root` is in; empty when it is in none.
pub fn of_project(config: &Path, root: &Path) -> Vec<String> {
    channels::of_project(root)
        .and_then(|id| channels::get(config, &id))
        .map(|c| c.names)
        .unwrap_or_default()
}

/// The user's answer to waiting name `name` of channel `id`: yes adds it to the list, no
/// remembers it so it is never asked again.
pub fn answer(config: &Path, id: &str, name: &str, yes: bool) -> Result<Vec<Channel>, String> {
    let key = letters(name);
    channels::update(config, id, |channel| {
        let at = channel
            .names_waiting
            .iter()
            .position(|w| letters(&w.name) == key)
            .ok_or("That name is not waiting any more")?;
        let ask = channel.names_waiting.remove(at);
        if yes {
            if channel.names.len() >= MAX_NAMES {
                return Err(format!("A channel keeps {MAX_NAMES} names at most"));
            }
            channel.names.push(ask.name);
        } else {
            channel.names_refused.push(ask.name);
        }
        Ok(())
    })
}

/// A word without the punctuation around it.
fn bare(text: &str) -> &str {
    text.trim_matches(|c: char| !c.is_alphanumeric())
}

/// Words that read like a name in a fix: the runs of words whose text changed from `before`
/// to `after` (or that are new), when every word starts with a capital. A word that only got
/// its capital at the start of a sentence is not a name. Each comes with what was there before.
pub fn noticed(before: &[TranscriptWord], after: &[TranscriptWord]) -> Vec<(String, String)> {
    let old: HashMap<&str, &str> = before
        .iter()
        .map(|w| (w.id.as_str(), w.text.as_str()))
        .collect();
    let mut runs: Vec<Vec<usize>> = Vec::new();
    let mut run: Vec<usize> = Vec::new();
    for (i, word) in after.iter().enumerate() {
        let changed = word.kind == WordKind::Word
            && old
                .get(word.id.as_str())
                .is_none_or(|was| bare(was) != bare(&word.text));
        if changed {
            run.push(i);
        } else if !run.is_empty() {
            runs.push(std::mem::take(&mut run));
        }
    }
    if !run.is_empty() {
        runs.push(run);
    }
    let mut found: Vec<(String, String)> = Vec::new();
    for run in runs {
        let name = run
            .iter()
            .map(|&i| bare(&after[i].text))
            .collect::<Vec<_>>()
            .join(" ");
        let name = spaced(&name);
        let heard = run
            .iter()
            .filter_map(|&i| old.get(after[i].id.as_str()).map(|t| bare(t)))
            .collect::<Vec<_>>()
            .join(" ");
        let capitals = name
            .split(' ')
            .all(|w| w.chars().next().is_some_and(char::is_uppercase));
        let fits = capitals
            && name.chars().count() <= MAX_CHARS
            && name.split(' ').count() <= MAX_WORDS
            && letters(&name).chars().count() >= MIN_LETTERS;
        if !fits {
            continue;
        }
        let only_capital = heard.to_lowercase() == name.to_lowercase();
        let sentence_start = run[0] == 0
            || after[run[0] - 1]
                .text
                .trim_end()
                .ends_with(['.', '?', '!', ';', '…', ':']);
        if only_capital && sentence_start && run.len() == 1 {
            continue;
        }
        if !found.iter().any(|(n, _)| letters(n) == letters(&name)) {
            found.push((name, heard));
        }
    }
    found
}

/// Keeps the names noticed in a fix of the project at `root` waiting on its channel; returns
/// the ones that are new. Nothing when the project is in no channel or the name is known.
pub fn notice(config: &Path, root: &Path, found: Vec<(String, String)>) -> Vec<String> {
    let Some(id) = channels::of_project(root) else {
        return Vec::new();
    };
    let Some(channel) = channels::get(config, &id) else {
        return Vec::new();
    };
    let video = root
        .file_name()
        .map(|n| {
            n.to_string_lossy()
                .trim_end_matches(".aeroedit")
                .to_string()
        })
        .unwrap_or_default();
    let mut next = channel.clone();
    for (name, heard) in found {
        next.names_waiting.push(Waiting {
            name,
            heard,
            video: video.clone(),
        });
    }
    if crate::names::tidy(&mut next).is_err() || next.names_waiting == channel.names_waiting {
        return Vec::new();
    }
    let added: Vec<String> = next
        .names_waiting
        .iter()
        .filter(|w| !channel.names_waiting.contains(w))
        .map(|w| w.name.clone())
        .collect();
    let waiting = next.names_waiting;
    match channels::update(config, &id, |c| {
        c.names_waiting = waiting;
        Ok(())
    }) {
        Ok(_) => added,
        Err(_) => Vec::new(),
    }
}

/// The waiting names line an agent reads after a fix.
pub fn noticed_line(added: &[String]) -> Option<String> {
    (!added.is_empty()).then(|| {
        format!(
            "Asked the user to add {} to the channel's names list (Settings, Channels); not added \
             until they say yes.",
            added.join(", ")
        )
    })
}

/// Gives the names their spelling in a package's title, description and own captions;
/// returns what changed. Tags keep their spelling variants: that is what they are for.
pub fn respell_package(package: &mut crate::publish::Package, names: &[String]) -> Vec<String> {
    if names.is_empty() {
        return Vec::new();
    }
    let mut changes = Vec::new();
    let mut one = |text: &mut String| {
        let (next, changed) = vocabulary::respell_text(text, names);
        *text = next;
        for change in changed {
            if !changes.contains(&change) {
                changes.push(change);
            }
        }
    };
    one(&mut package.title);
    one(&mut package.description);
    for caption in package.captions.values_mut() {
        one(caption);
    }
    changes
}

/// What the project's words would take from the names list: per transcript of the speech in
/// `document`, then per publish package. `save` writes them. Each line says where and what.
pub fn respell_project(
    names: &[String],
    root: &Path,
    document: &crate::project::revision::EditDocument,
    save: bool,
) -> Result<Vec<String>, String> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let mut lines = Vec::new();
    for key in crate::transcript::speech::speech_keys(document) {
        let Some(mut transcript) = crate::transcript::store::load_transcript(root, &key)? else {
            continue;
        };
        let changes = vocabulary::apply_exact(&mut transcript.words, names);
        if changes.is_empty() {
            continue;
        }
        lines.push(format!("captions: {}", changes.join(", ")));
        if save {
            crate::transcript::store::save_transcript(root, &transcript)?;
        }
    }
    for (target, mut package) in crate::publish::packages(root) {
        let changes = respell_package(&mut package, names);
        if changes.is_empty() {
            continue;
        }
        let whose = if target == "video" {
            "title and description".to_string()
        } else {
            format!("{target}'s title and description")
        };
        lines.push(format!("{whose}: {}", changes.join(", ")));
        if save {
            crate::publish::save_package(root, &target, package)?;
        }
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<TranscriptWord> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| TranscriptWord {
                id: format!("w-{i}"),
                text: w.into(),
                kind: WordKind::Word,
                source_start_us: i as u64 * 1_000,
                source_end_us: i as u64 * 1_000 + 900,
                confidence: None,
                speaker: None,
            })
            .collect()
    }

    fn fixed(before: &str, after: &str) -> Vec<(String, String)> {
        noticed(&words(before), &words(after))
    }

    #[test]
    fn a_fixed_word_that_reads_like_a_name_is_noticed() {
        assert_eq!(
            fixed(
                "then lusia drives to vice sity.",
                "then Lucia drives to Vice City."
            ),
            [
                ("Lucia".to_string(), "lusia".to_string()),
                ("Vice City".to_string(), "vice sity".to_string())
            ]
        );
        // Greek, with its accents.
        assert_eq!(
            fixed("στο λος σαντος", "στο Λος Σάντος"),
            [("Λος Σάντος".to_string(), "λος σαντος".to_string())]
        );
        // A plain word fixed, a capital at a sentence's start and punctuation are not names.
        assert!(fixed("the red car", "the blue car").is_empty());
        assert!(fixed("done. then we go", "done. Then we go").is_empty());
        assert!(fixed("so jason", "so jason,").is_empty());
        // A capital in the middle of a sentence is.
        assert_eq!(fixed("so jason left", "so Jason left")[0].0, "Jason");
    }

    fn channel() -> Channel {
        let config = tempfile::tempdir().unwrap();
        channels::get(config.path(), "the-aero").unwrap()
    }

    #[test]
    fn the_lists_keep_one_of_each_spelling_and_refuse_odd_names() {
        let mut c = channel();
        c.names = vec![
            " Jason ".into(),
            "jason".into(),
            "Λος  Σάντος".into(),
            "".into(),
        ];
        c.names_refused = vec!["Lucio".into(), "Jason".into()];
        c.names_waiting = vec![
            Waiting {
                name: "JASON".into(),
                ..Default::default()
            },
            Waiting {
                name: "Lucía".into(),
                ..Default::default()
            },
            Waiting {
                name: "Lucia".into(),
                ..Default::default()
            },
        ];
        tidy(&mut c).unwrap();
        assert_eq!(c.names, ["Jason", "Λος Σάντος"]);
        assert_eq!(c.names_refused, ["Lucio"]);
        let waiting: Vec<&str> = c.names_waiting.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(waiting, ["Lucía"]);
        c.names = vec!["GT".into()];
        assert!(tidy(&mut c).is_err());
        c.names = vec!["one two three four five six".into()];
        assert!(tidy(&mut c).is_err());
    }

    #[test]
    fn a_noticed_name_waits_until_the_user_says_yes_and_a_no_is_never_asked_again() {
        let config = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let root =
            crate::project::folder::create_project_folder(work.path(), "Myths 3", None).unwrap();
        // In no channel, nothing is kept.
        let found = || vec![("Lucia".to_string(), "lusia".to_string())];
        assert!(notice(config.path(), &root, found()).is_empty());
        channels::set_project(&root, Some("the-aero")).unwrap();
        assert_eq!(notice(config.path(), &root, found()), ["Lucia"]);
        // Asked once only.
        assert!(notice(config.path(), &root, found()).is_empty());
        let c = channels::get(config.path(), "the-aero").unwrap();
        assert_eq!(c.names_waiting[0].heard, "lusia");
        assert!(c.names_waiting[0].video.starts_with("Myths 3"));
        assert!(of_project(config.path(), &root).is_empty());
        answer(config.path(), "the-aero", "Lucia", true).unwrap();
        assert_eq!(of_project(config.path(), &root), ["Lucia"]);
        // Known now: not asked again.
        assert!(notice(config.path(), &root, found()).is_empty());
        let jason = vec![("Jasen".to_string(), "jason".to_string())];
        assert_eq!(notice(config.path(), &root, jason.clone()), ["Jasen"]);
        answer(config.path(), "the-aero", "jasen", false).unwrap();
        assert!(notice(config.path(), &root, jason).is_empty());
        let c = channels::get(config.path(), "the-aero").unwrap();
        assert_eq!(
            (c.names_waiting.len(), c.names_refused.as_slice()),
            (0, ["Jasen".to_string()].as_slice())
        );
        assert!(answer(config.path(), "the-aero", "Jasen", true).is_err());
    }

    /// Settings › Channels saves the whole channel: a copy opened before the app noticed a name
    /// (or before a no) keeps what is waiting and refused; a waiting name typed in goes on the list.
    #[test]
    fn saving_a_channel_opened_earlier_keeps_the_waiting_and_refused_names() {
        let config = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let root =
            crate::project::folder::create_project_folder(work.path(), "Myths 4", None).unwrap();
        channels::set_project(&root, Some("the-aero")).unwrap();
        let opened = channels::get(config.path(), "the-aero").unwrap();
        let lucia = vec![("Lucia".to_string(), "lusia".to_string())];
        let jasen = vec![("Jasen".to_string(), "jason".to_string())];
        notice(config.path(), &root, lucia);
        notice(config.path(), &root, jasen.clone());
        answer(config.path(), "the-aero", "Jasen", false).unwrap();
        let mut edited = opened.clone();
        edited.topic = "GTA 6".into();
        let saved = channels::save(config.path(), edited).unwrap();
        let c = saved.iter().find(|c| c.id == "the-aero").unwrap();
        assert_eq!(c.topic, "GTA 6");
        let waiting: Vec<&str> = c.names_waiting.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(waiting, ["Lucia"]);
        assert_eq!(c.names_refused, ["Jasen"]);
        assert!(notice(config.path(), &root, jasen).is_empty());
        // Typing a waiting name into the list answers it.
        let mut edited = opened;
        edited.names = vec!["Lucia".into()];
        let saved = channels::save(config.path(), edited).unwrap();
        let c = saved.iter().find(|c| c.id == "the-aero").unwrap();
        assert_eq!(c.names, ["Lucia"]);
        assert!(c.names_waiting.is_empty());
        // A new channel starts with nothing waiting or refused, whatever it was sent with.
        let mut new = c.clone();
        new.id = String::new();
        new.name = "Third".into();
        new.names_refused = vec!["Lucio".into()];
        let saved = channels::save(config.path(), new).unwrap();
        let third = saved.iter().find(|c| c.name == "Third").unwrap();
        assert!(third.names_refused.is_empty());
    }

    #[test]
    fn titles_and_descriptions_take_the_names_spelling_but_tags_keep_theirs() {
        let names = vec![
            "Lucia".to_string(),
            "Vice City".to_string(),
            "Λος Σάντος".to_string(),
        ];
        let mut p = crate::publish::Package {
            title: "lucía in vicecity: GTA 6 LUCIA".into(),
            description: "Where is Λος Σαντος?\n\n#vicecity (lucia's car)".into(),
            tags: vec!["vicecity".into(), "lucia".into()],
            ..Default::default()
        };
        let changes = respell_package(&mut p, &names);
        assert_eq!(p.title, "Lucia in Vice City: GTA 6 LUCIA");
        assert_eq!(
            p.description,
            "Where is Λος Σάντος?\n\n#vicecity (lucia's car)"
        );
        assert_eq!(p.tags, ["vicecity", "lucia"]);
        assert_eq!(changes.len(), 3, "{changes:?}");
    }
}
