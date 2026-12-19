//! The voices a character can speak in (GEN-2), listed from the code: no key, no network.
//! A character's voice is read by the channel's speech model, so each voice names its model.
//! The free draft's Kokoro voices are listed too; only the draft reads them.
use serde::Serialize;

/// A voice to pick for a character.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceChoice {
    /// What the character's `voice` holds.
    pub id: String,
    pub name: String,
    /// "OpenAI", "ElevenLabs" or "Free draft".
    pub provider: String,
    /// The speech model that reads it.
    pub model: String,
    /// Gender and accent, where known: "male, British".
    pub about: String,
}

/// A paid voice: id, gender (`Some(true)` male, `None` neither) and accent.
type Known = (&'static str, Option<bool>, &'static str);

const OPENAI_MODEL: &str = "openai/gpt-4o-mini-tts";
/// OpenAI gpt-4o-mini-tts.
const OPENAI: [Known; 11] = [
    ("alloy", None, "American"),
    ("ash", Some(true), "American"),
    ("ballad", Some(true), "American"),
    ("coral", Some(false), "American"),
    ("echo", Some(true), "American"),
    ("fable", Some(true), "British"),
    ("nova", Some(false), "American"),
    ("onyx", Some(true), "American"),
    ("sage", Some(false), "American"),
    ("shimmer", Some(false), "American"),
    ("verse", Some(true), "American"),
];
/// ElevenLabs' voices on OpenRouter (the same for every Eleven model).
const ELEVEN: [Known; 21] = [
    ("adam", Some(true), "American"),
    ("alice", Some(false), "British"),
    ("bella", Some(false), "American"),
    ("bill", Some(true), "American"),
    ("brian", Some(true), "American"),
    ("callum", Some(true), "Transatlantic"),
    ("charlie", Some(true), "Australian"),
    ("chris", Some(true), "American"),
    ("daniel", Some(true), "British"),
    ("eric", Some(true), "American"),
    ("george", Some(true), "British"),
    ("harry", Some(true), "American"),
    ("jessica", Some(false), "American"),
    ("laura", Some(false), "American"),
    ("liam", Some(true), "American"),
    ("lily", Some(false), "British"),
    ("matilda", Some(false), "American"),
    ("river", None, "American"),
    ("roger", Some(true), "American"),
    ("sarah", Some(false), "American"),
    ("will", Some(true), "American"),
];

/// A paid voice's gender (`true` for male) and whether it is British; `None` for one not
/// listed or with no clear gender. A full id like `openai/onyx` names the same voice.
pub fn paid_kind(voice: &str) -> Option<(bool, bool)> {
    let voice = voice.trim().to_ascii_lowercase();
    let voice = voice.rsplit('/').next().unwrap_or_default();
    let (_, male, accent) = OPENAI.iter().chain(&ELEVEN).find(|(id, ..)| *id == voice)?;
    Some(((*male)?, *accent == "British"))
}

fn about(male: Option<bool>, accent: &str) -> String {
    match male {
        Some(true) => format!("male, {accent}"),
        Some(false) => format!("female, {accent}"),
        None => accent.to_string(),
    }
}

fn title(id: &str) -> String {
    let mut chars = id.chars();
    chars
        .next()
        .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
        .unwrap_or_default()
}

/// Every voice to pick from: ElevenLabs (the channel's default model), OpenAI, then the free
/// draft's, each in name order.
pub fn choices() -> Vec<VoiceChoice> {
    let paid = |list: &[Known], provider: &str, model: &str| -> Vec<VoiceChoice> {
        list.iter()
            .map(|(id, male, accent)| VoiceChoice {
                id: id.to_string(),
                name: title(id),
                provider: provider.into(),
                model: model.into(),
                about: about(*male, accent),
            })
            .collect()
    };
    let mut out = paid(&ELEVEN, "ElevenLabs", super::voice::MODEL);
    out.extend(paid(&OPENAI, "OpenAI", OPENAI_MODEL));
    let mut draft: Vec<&str> = std::iter::once(super::kokoro::VOICE)
        .chain(super::kokoro::CAST_VOICES)
        .collect();
    draft.sort_by_key(|id| &id[3..]);
    out.extend(draft.into_iter().map(|id| {
        let bytes = id.as_bytes();
        let accent = if bytes[0] == b'b' {
            "British"
        } else {
            "American"
        };
        VoiceChoice {
            id: id.to_string(),
            name: title(&id[3..]),
            provider: "Free draft".into(),
            model: super::kokoro::MODEL.into(),
            about: about(Some(bytes[1] == b'm'), accent),
        }
    }));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn the_voice_list_names_each_voice_once_with_its_model() {
        let all = choices();
        let ids: BTreeSet<&str> = all.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids.len(), all.len(), "an id is listed twice");
        let will = all.iter().find(|v| v.id == "will").unwrap();
        assert_eq!(
            (
                will.provider.as_str(),
                will.model.as_str(),
                will.about.as_str()
            ),
            ("ElevenLabs", super::super::voice::MODEL, "male, American")
        );
        let fable = all.iter().find(|v| v.id == "fable").unwrap();
        assert_eq!(
            (fable.name.as_str(), fable.about.as_str()),
            ("Fable", "male, British")
        );
        let draft: Vec<&VoiceChoice> = all.iter().filter(|v| v.provider == "Free draft").collect();
        assert_eq!(draft.len(), 1 + super::super::kokoro::CAST_VOICES.len());
        let lewis = draft.iter().find(|v| v.id == "bm_lewis").unwrap();
        assert_eq!(
            (lewis.name.as_str(), lewis.about.as_str()),
            ("Lewis", "male, British")
        );
        assert_eq!(
            all.iter().find(|v| v.id == "alloy").unwrap().about,
            "American"
        );
    }

    #[test]
    fn a_paid_voice_has_a_gender_and_accent() {
        assert_eq!(paid_kind("openai/onyx"), Some((true, false)));
        assert_eq!(paid_kind("Fable"), Some((true, true)));
        assert_eq!(paid_kind("lily"), Some((false, true)));
        assert_eq!(paid_kind("alloy"), None);
        assert_eq!(paid_kind("x1"), None);
    }
}
