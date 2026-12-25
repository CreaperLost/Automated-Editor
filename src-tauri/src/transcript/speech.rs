//! Everything said in an edit, however many recordings it is made of. A pass that reads speech
//! reads it here, so it gets every recording's words in the order they play, each with the
//! recording it is from.
//!
//! Word ids repeat between recordings (each has its own `w-12`), so a word's name has its sound
//! in front, `<asset>.<stream>:w-12`, wherever the edit has more than one voice. A bare id is
//! fine while it fits one voice only; one that fits several is refused with the choices.
use super::edit::TranscriptViewWord;
use super::{store, Transcript, TranscriptWord, WordKind};
use crate::project::revision::EditDocument;
use crate::sequence::{clip_role, Role, StreamKind, StreamRef};
use crate::timeline::TimelineMapper;
use std::path::Path;

/// One transcribed sound of the project.
pub struct Voice {
    /// `<asset>.<stream>`.
    pub key: String,
    /// The recording or file it is a sound of.
    pub asset: String,
    pub transcript: Transcript,
    /// Where its words play in the edit.
    pub clock: TimelineMapper,
    /// Part of what a pass reads; the rest can only be named.
    pub read: bool,
}

/// A word found by its name.
#[derive(Clone, Copy)]
pub struct Named<'a> {
    pub voice: &'a Voice,
    /// Its place in the transcript's list.
    pub index: usize,
}

impl Named<'_> {
    pub fn word(&self) -> &TranscriptWord {
        &self.voice.transcript.words[self.index]
    }
}

/// The transcribed speech of an edit.
pub struct Speech {
    pub voices: Vec<Voice>,
    revision: u64,
    /// More than one voice plays in the edit, so words are named with theirs.
    several: bool,
}

pub const NOTHING: &str = "Nothing is transcribed yet: run `transcribe` first.";

/// `<asset>.<stream>:<word>` as its two parts; a bare id has no sound.
pub fn split_name(name: &str) -> (Option<&str>, &str) {
    match name.rsplit_once(':') {
        Some((key, id)) => (Some(key), id),
        None => (None, name),
    }
}

impl Speech {
    /// The speech of `document`'s timeline (a short's own, when it is that). `only` narrows it
    /// to one sound. With no transcribed microphone on the timeline it is the first transcribed
    /// sound there is, one on the timeline before one that isn't.
    pub fn read(root: &Path, document: &EditDocument, only: Option<&str>) -> Result<Self, String> {
        if let Some(key) = only {
            let known = sounds(document);
            if !known.iter().any(|s| s.key == key) {
                let all: Vec<_> = known.into_iter().map(|s| s.key).collect();
                return Err(format!("No sound {key}. Sounds: {}", all.join(", ")));
            }
        }
        let mut voices = Vec::new();
        let mut ranks = Vec::new();
        for sound in sounds(document) {
            let key = sound.key.clone();
            let Some(transcript) = store::load_transcript(root, &key)? else {
                continue;
            };
            ranks.push(sound);
            voices.push(Voice {
                asset: StreamRef::parse(&key).map(|r| r.asset).unwrap_or_default(),
                clock: document.transcript_clock(&key)?,
                transcript,
                read: false,
                key,
            });
        }
        let several = ranks.iter().filter(|r| r.heard_as_speech).count() > 1;
        match only {
            Some(key) => {
                let voice = voices.iter_mut().find(|v| v.key == key);
                voice.ok_or(format!("{key} has no transcript"))?.read = true;
            }
            None if ranks.iter().any(|r| r.heard_as_speech) => {
                for (voice, rank) in voices.iter_mut().zip(&ranks) {
                    voice.read = rank.heard_as_speech;
                }
            }
            None => {
                let best = (0..voices.len()).min_by_key(|&i| (!ranks[i].mic, !ranks[i].placed, i));
                voices[best.ok_or(NOTHING)?].read = true;
            }
        }
        Ok(Self {
            voices,
            revision: document.revision,
            several,
        })
    }

    /// The voices a pass reads.
    pub fn read_voices(&self) -> impl Iterator<Item = &Voice> {
        self.voices.iter().filter(|v| v.read)
    }

    /// Words are named with their sound.
    pub fn several(&self) -> bool {
        self.several
    }

    /// What an agent calls word `id` of `voice`.
    pub fn name(&self, voice: &Voice, id: &str) -> String {
        if self.several {
            format!("{}:{id}", voice.key)
        } else {
            id.to_string()
        }
    }

    /// Every word of `voice` in the order it plays, the cut ones where they were, named.
    pub fn view(&self, voice: &Voice) -> Vec<TranscriptViewWord> {
        let mut words = super::edit::view(&voice.transcript, &voice.clock, self.revision).words;
        for word in &mut words {
            word.word.id = self.name(voice, &word.word.id);
        }
        words
    }

    /// The kept words of each voice a pass reads, in the order they play, named. Kept apart so
    /// that two people talking at once stay two sentences; [`in_order`] joins what is made of
    /// them.
    pub fn kept(&self) -> Vec<(&Voice, Vec<TranscriptViewWord>)> {
        self.read_voices()
            .map(|voice| {
                let mut words = self.view(voice);
                words.retain(|w| w.edited_start_us.is_some());
                (voice, words)
            })
            .collect()
    }

    /// Every kept spoken word, all voices together in the order they play: start, end, name
    /// and text.
    pub fn words(&self) -> Vec<(u64, u64, String, String)> {
        let mut out: Vec<_> = self
            .kept()
            .into_iter()
            .flat_map(|(_, words)| words)
            .filter(|w| w.word.kind == WordKind::Word)
            .filter_map(|w| Some((w.edited_start_us?, w.edited_end_us?, w.word.id, w.word.text)))
            .collect();
        out.sort_by_key(|w| w.0);
        out
    }

    /// The word called `name`: with its sound, or a bare id that fits one of the voices read.
    pub fn find(&self, name: &str) -> Result<Named<'_>, String> {
        let at = |voice: &Voice, id: &str| voice.transcript.words.iter().position(|w| w.id == id);
        let (key, id) = split_name(name);
        if let Some(key) = key {
            let voice = self.voices.iter().find(|v| v.key == key).ok_or_else(|| {
                let all: Vec<&str> = self.voices.iter().map(|v| v.key.as_str()).collect();
                format!(
                    "{key} is not a transcribed sound here. They are: {}",
                    all.join(", ")
                )
            })?;
            let index =
                at(voice, id).ok_or_else(|| format!("No word {id} in the transcript of {key}"))?;
            return Ok(Named { voice, index });
        }
        let fits: Vec<Named> = self
            .read_voices()
            .filter_map(|voice| {
                Some(Named {
                    voice,
                    index: at(voice, id)?,
                })
            })
            .collect();
        match fits.as_slice() {
            [one] => Ok(*one),
            [] => {
                let read: Vec<&str> = self.read_voices().map(|v| v.key.as_str()).collect();
                Err(format!(
                    "No word {id} in the transcript of {}",
                    read.join(", ")
                ))
            }
            several => Err(format!(
                "{id} is a word in {} recordings: name it with its own, {}",
                several.len(),
                several
                    .iter()
                    .map(|n| format!("{}:{id} (\"{}\")", n.voice.key, n.word().text.trim()))
                    .collect::<Vec<_>>()
                    .join(" or ")
            )),
        }
    }

    /// The words from `first` to `last`, both in one recording. When only one of them has its
    /// sound, the other is of the same one.
    pub fn find_span(&self, first: &str, last: &str) -> Result<(Named<'_>, Named<'_>), String> {
        let with = |name: &str, other: &str| match (split_name(name).0, split_name(other).0) {
            (None, Some(key)) => format!("{key}:{name}"),
            _ => name.to_string(),
        };
        let from = self.find(&with(first, last))?;
        let to = self.find(&with(last, first))?;
        if from.voice.key != to.voice.key {
            return Err(format!(
                "{first} and {last} are in two different recordings: give each its own stretch"
            ));
        }
        Ok((from, to))
    }
}

/// "a.mic:w-1..w-9": two named words of one sound, its name said once.
pub fn span(first: &str, last: &str) -> String {
    let last = match (split_name(first).0, split_name(last)) {
        (Some(a), (Some(b), id)) if a == b => id,
        _ => last,
    };
    format!("{first}..{last}")
}

/// A sound of the project.
struct Sound {
    key: String,
    /// Recorded as speech.
    mic: bool,
    placed: bool,
    /// Plays on the timeline as speech.
    heard_as_speech: bool,
}

fn sounds(document: &EditDocument) -> Vec<Sound> {
    let mut out: Vec<Sound> = Vec::new();
    for asset in &document.assets {
        for stream in asset.streams.iter().filter(|s| s.kind == StreamKind::Sound) {
            let mut clips = document.sequence.clips_of(&asset.id, &stream.id).peekable();
            out.push(Sound {
                key: StreamRef::new(&asset.id, &stream.id).key(),
                mic: stream.role == Role::Mic,
                placed: clips.peek().is_some(),
                heard_as_speech: clips.any(|(track, clip)| {
                    clip_role(&document.assets, track, clip) == Some(Role::Mic)
                }),
            });
        }
    }
    out
}

/// The sounds the timeline plays as speech, transcribed or not.
pub fn speech_keys(document: &EditDocument) -> Vec<String> {
    sounds(document)
        .into_iter()
        .filter(|s| s.heard_as_speech)
        .map(|s| s.key)
        .collect()
}

/// What was made from each voice's own words, joined in the order it plays.
pub fn in_order<T>(parts: impl IntoIterator<Item = Vec<T>>, start: impl Fn(&T) -> u64) -> Vec<T> {
    let mut all: Vec<T> = parts.into_iter().flatten().collect();
    all.sort_by_key(|t| start(t));
    all
}
