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
    /// "Inworld", "ElevenLabs" or "Free draft".
    pub provider: String,
    /// The speech model that reads it.
    pub model: String,
    /// Gender and accent, where known: "male, British".
    pub about: String,
}

/// A paid voice: id, gender (`Some(true)` male, `None` neither) and accent.
type Known = (&'static str, Option<bool>, &'static str);

/// Inworld's TTS-2: reads a line the way its emotion says.
pub const INWORLD_MODEL: &str = "inworld/inworld-tts-2";
/// A few of its 499 voices, tried on 23 Dec 2026. OpenRouter wants the names spelled just so.
const INWORLD: [Known; 13] = [
    ("Alex", Some(true), "American"),
    ("Ashley", Some(false), "American"),
    ("Blake", Some(true), "American"),
    ("Craig", Some(true), "British"),
    ("Deborah", Some(false), "American"),
    ("Edward", Some(true), "American"),
    ("Hades", Some(true), "American"),
    ("Luna", Some(false), "American"),
    ("Mark", Some(true), "American"),
    ("Olivia", Some(false), "British"),
    ("Ronald", Some(true), "British"),
    ("Theodore", Some(true), "American"),
    ("Wendy", Some(false), "British"),
];
/// The model ElevenLabs' voices are read with.
pub const ELEVEN_MODEL: &str = "elevenlabs/eleven-v4-turbo";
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
/// listed or with no clear gender. A full id like `inworld/Hades` names the same voice.
pub fn paid_kind(voice: &str) -> Option<(bool, bool)> {
    let voice = exact(voice);
    let (_, male, accent) = INWORLD
        .iter()
        .chain(&ELEVEN)
        .find(|(id, ..)| *id == voice)?;
    Some(((*male)?, *accent == "British"))
}

/// `voice` spelled as its service wants it: "hades" and `inworld/Hades` are "Hades". One not
/// listed stays as it was given.
pub fn exact(voice: &str) -> &str {
    let voice = voice.trim();
    let name = voice.rsplit('/').next().unwrap_or_default();
    INWORLD
        .iter()
        .chain(&ELEVEN)
        .find(|(id, ..)| id.eq_ignore_ascii_case(name))
        .map_or(voice, |(id, ..)| id)
}

/// The model a character's `voice` is read with: a listed voice's own, whatever the narrator's
/// is, so a cast can mix them. The free draft and voices not listed stay on `model`.
pub fn model_for<'a>(voice: &str, model: &'a str) -> &'a str {
    let voice = exact(voice);
    let has = |list: &[Known]| list.iter().any(|(id, ..)| *id == voice);
    if model == super::kokoro::MODEL {
        model
    } else if has(&INWORLD) {
        INWORLD_MODEL
    } else if has(&ELEVEN) && !model.starts_with("elevenlabs/") {
        ELEVEN_MODEL
    } else {
        model
    }
}

/// The model that reads a line with an emotion in the voice `model` has: Inworld's TTS-2
/// Flash ignores an emotion, so TTS-2 reads it (the same voices); an ElevenLabs model before
/// v3 has no audio tags, so v4 Turbo reads it. Others stay as they are.
pub fn model_for_emotion(model: &str) -> &str {
    if model == "inworld/inworld-tts-2-flash" {
        INWORLD_MODEL
    } else if model.starts_with("elevenlabs/") && !super::voice::takes_emotion(model) {
        ELEVEN_MODEL
    } else {
        model
    }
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

/// Every voice to pick from: ElevenLabs (the channel's default model), Inworld, then the free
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
    let mut out = paid(&ELEVEN, "ElevenLabs", ELEVEN_MODEL);
    out.extend(paid(&INWORLD, "Inworld", INWORLD_MODEL));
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
            ("ElevenLabs", ELEVEN_MODEL, "male, American")
        );
        let craig = all.iter().find(|v| v.id == "Craig").unwrap();
        assert_eq!(
            (craig.name.as_str(), craig.about.as_str()),
            ("Craig", "male, British")
        );
        let draft: Vec<&VoiceChoice> = all.iter().filter(|v| v.provider == "Free draft").collect();
        assert_eq!(draft.len(), 1 + super::super::kokoro::CAST_VOICES.len());
        let lewis = draft.iter().find(|v| v.id == "bm_lewis").unwrap();
        assert_eq!(
            (lewis.name.as_str(), lewis.about.as_str()),
            ("Lewis", "male, British")
        );
        assert_eq!(
            all.iter().find(|v| v.id == "river").unwrap().about,
            "American"
        );
    }

    #[test]
    fn a_line_with_an_emotion_goes_to_a_model_that_says_it() {
        assert_eq!(
            model_for_emotion("inworld/inworld-tts-2-flash"),
            INWORLD_MODEL
        );
        assert_eq!(model_for_emotion(INWORLD_MODEL), INWORLD_MODEL);
        assert_eq!(
            model_for_emotion("elevenlabs/eleven-turbo-v2.5"),
            ELEVEN_MODEL
        );
        assert_eq!(
            model_for_emotion("elevenlabs/eleven-v3"),
            "elevenlabs/eleven-v3"
        );
        assert_eq!(
            model_for_emotion(super::super::kokoro::MODEL),
            super::super::kokoro::MODEL
        );
        for voice in ["Mark", "will"] {
            let model = model_for(voice, super::super::voice::MODEL);
            assert!(
                super::super::voice::takes_emotion(model_for_emotion(model)),
                "{voice}"
            );
        }
    }

    #[test]
    fn a_paid_voice_has_a_gender_and_accent() {
        assert_eq!(paid_kind("inworld/hades"), Some((true, false)));
        assert_eq!(paid_kind("CRAIG"), Some((true, true)));
        assert_eq!(paid_kind("lily"), Some((false, true)));
        assert_eq!(paid_kind("river"), None);
        assert_eq!(paid_kind("x1"), None);
        let narrator = crate::faceless::voice::MODEL;
        assert_eq!(model_for("hades", narrator), INWORLD_MODEL);
        assert_eq!(model_for("will", narrator), ELEVEN_MODEL);
        assert_eq!(
            model_for("will", "elevenlabs/eleven-v4"),
            "elevenlabs/eleven-v4"
        );
        assert_eq!(model_for("x1", "some/model"), "some/model");
        let draft = crate::faceless::kokoro::MODEL;
        assert_eq!(model_for("hades", draft), draft);
        assert_eq!(
            (exact("hades"), exact("Will"), exact("x1")),
            ("Hades", "will", "x1")
        );
    }
}
