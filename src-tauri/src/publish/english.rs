//! English for a video spoken in another language (SUB-1, George 28 Dec: English subtitles for
//! the Greek videos). A text model translates each caption line on its own, so the English track
//! keeps the captions' own timing; a line is kept by its source text, so after a cut only the
//! new lines are translated again. The upload sends both tracks (the spoken one as written, and
//! English) and the English title and description. Not dubbing.
use crate::ai::client::JsonModel;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The language the subtitles and title are translated into.
pub const TO: &str = "en";
/// Lines sent to the model at once: small enough that it never drops one.
const CHUNK: usize = 60;
/// Lines before a chunk sent as context, not translated again.
const CONTEXT: usize = 3;

/// The English title and description, beside the spoken language's own.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct English {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
}

/// The translated lines of one video, saved as `publish/<target>.en.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Subtitles {
    /// The spoken language's code (`el`).
    pub from: String,
    /// Each caption line as written in the spoken language, and its English.
    pub lines: BTreeMap<String, String>,
}

/// One caption: start and end on the video's timeline, microseconds, and its text as written.
pub type Line = (u64, u64, String);

/// A subtitle track an upload sends.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// BCP-47: `el`, `en`.
    pub language: String,
    pub srt: String,
}

pub fn path(root: &Path, target: &str) -> PathBuf {
    super::dir(root).join(format!("{target}.{TO}.json"))
}

pub fn load(root: &Path, target: &str) -> Option<Subtitles> {
    let bytes = std::fs::read(path(root, target)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn save(root: &Path, target: &str, subtitles: &Subtitles) -> Result<(), String> {
    crate::files::save_json(&path(root, target), subtitles)
}

/// Each distinct caption text with no English yet, in the order they play.
pub fn missing(subtitles: Option<&Subtitles>, lines: &[Line]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, _, text) in lines {
        let known = subtitles.is_some_and(|s| s.lines.contains_key(text));
        if !known && !out.contains(text) {
            out.push(text.clone());
        }
    }
    out
}

/// The tracks to upload: the spoken one and English, or none when nothing was translated.
/// Fails when the edit has lines the English doesn't have yet.
pub fn tracks(subtitles: Option<&Subtitles>, lines: &[Line]) -> Result<Vec<Track>, String> {
    let Some(subtitles) = subtitles else {
        return Ok(Vec::new());
    };
    let behind = missing(Some(subtitles), lines).len();
    if behind > 0 {
        return Err(format!(
            "The English subtitles are behind the edit: {behind} caption line{} changed since \
             they were made. Make them again (only those lines are translated)",
            if behind == 1 { "" } else { "s" }
        ));
    }
    let english: Vec<Line> = lines
        .iter()
        .map(|(start, end, text)| (*start, *end, subtitles.lines[text].clone()))
        .collect();
    Ok(vec![
        Track {
            language: subtitles.from.clone(),
            srt: crate::export::files::srt_lines(lines),
        },
        Track {
            language: TO.into(),
            srt: crate::export::files::srt_lines(&english),
        },
    ])
}

fn system(from: &str, with_package: bool) -> String {
    let mut s = format!(
        "You translate a video's {from} subtitles into English for viewers who read along. \
         Each numbered line is one caption shown for a second or two: translate each line on \
         its own number, as short natural spoken English, the meaning rather than word for \
         word. Keep names of people, games, places and products as their English spelling, and \
         numbers as digits. Never join, split, add or drop a line; a line that is only a sound \
         or a name stays as it is. Lines under \"Before\" are only context: don't translate them. "
    );
    if with_package {
        s.push_str(
            "Also translate the video's title (at most 100 characters, worded the way an \
             English viewer would search it) and its description: keep every line's start time \
             (0:00), every link, hashtag and name as they are, translating only the words; no \
             < or >. ",
        );
        s.push_str(
            "Answer JSON: {\"lines\": {\"1\": \"...\"}, \"title\": \"...\", \"description\": \"...\"}.",
        );
    } else {
        s.push_str("Answer JSON: {\"lines\": {\"1\": \"...\"}}.");
    }
    s
}

fn ask(before: &[String], lines: &[String], package: Option<(&str, &str)>) -> String {
    let mut out = String::new();
    if !before.is_empty() {
        out.push_str("Before:\n");
        for line in before {
            out.push_str(line);
            out.push('\n');
        }
        out.push('\n');
    }
    out.push_str("Lines:\n");
    for (i, line) in lines.iter().enumerate() {
        out.push_str(&format!("{}. {line}\n", i + 1));
    }
    if let Some((title, description)) = package {
        out.push_str(&format!(
            "\nTitle: {title}\n\nDescription:\n{description}\n"
        ));
    }
    out
}

/// The numbered lines of a reply, 1-based.
fn numbered(reply: &Value, count: usize) -> BTreeMap<usize, String> {
    let mut out = BTreeMap::new();
    let lines = &reply["lines"];
    for n in 1..=count {
        let text = lines[n.to_string()]
            .as_str()
            .or_else(|| lines.get(n - 1).and_then(Value::as_str))
            .map(str::trim)
            .filter(|t| !t.is_empty());
        if let Some(text) = text {
            out.insert(n, text.to_string());
        }
    }
    out
}

/// What a translation made, and what it cost when the service said.
#[derive(Debug, Default, PartialEq)]
pub struct Translated {
    pub lines: BTreeMap<String, String>,
    pub english: Option<English>,
}

/// Translates `lines` (texts in `from`, by its English name) and, when given, the title and
/// description. Asks again once for lines a reply left out; fails when it still leaves one out.
pub fn translate(
    model: &mut dyn JsonModel,
    from: &str,
    lines: &[String],
    package: Option<(&str, &str)>,
    before: &[String],
) -> Result<Translated, String> {
    let mut out = Translated::default();
    let mut package = package;
    let mut context: Vec<String> = before.iter().rev().take(CONTEXT).rev().cloned().collect();
    // Nothing to translate in the lines still sends the title and description.
    let chunks: Vec<&[String]> = if lines.is_empty() {
        vec![&[]]
    } else {
        lines.chunks(CHUNK).collect()
    };
    for chunk in chunks {
        let reply = model.complete_json(
            &system(from, package.is_some()),
            &ask(&context, chunk, package),
        )?;
        if let Some((title, description)) = package.take() {
            let english = English {
                title: reply["title"].as_str().unwrap_or(title).trim().to_string(),
                description: reply["description"]
                    .as_str()
                    .unwrap_or(description)
                    .trim()
                    .replace(['<', '>'], ""),
            };
            out.english = Some(english);
        }
        let mut got = numbered(&reply, chunk.len());
        let left: Vec<usize> = (1..=chunk.len()).filter(|n| !got.contains_key(n)).collect();
        if !left.is_empty() {
            let again: Vec<String> = left.iter().map(|n| chunk[n - 1].clone()).collect();
            let reply = model.complete_json(&system(from, false), &ask(&context, &again, None))?;
            let more = numbered(&reply, again.len());
            for (i, n) in left.iter().enumerate() {
                if let Some(text) = more.get(&(i + 1)) {
                    got.insert(*n, text.clone());
                }
            }
        }
        if got.len() < chunk.len() {
            return Err(format!(
                "The model left {} of {} lines untranslated twice: try again",
                chunk.len() - got.len(),
                chunk.len()
            ));
        }
        for (n, text) in got {
            out.lines.insert(chunk[n - 1].clone(), text);
        }
        context = chunk.iter().rev().take(CONTEXT).rev().cloned().collect();
    }
    Ok(out)
}

/// Why the English title and description can't go up as they are, or `None`.
pub fn problem(english: &English) -> Option<String> {
    let title = english.title.trim();
    if title.is_empty() {
        return Some("Give the English version a title".into());
    }
    if title.chars().count() > super::MAX_TITLE {
        return Some(format!(
            "Keep the English title to {} characters",
            super::MAX_TITLE
        ));
    }
    if english.description.chars().count() > super::MAX_DESCRIPTION {
        return Some(format!(
            "Keep the English description to {} characters",
            super::MAX_DESCRIPTION
        ));
    }
    if english.description.contains('<') || english.description.contains('>') {
        return Some("YouTube refuses < and > in the English description".into());
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Scripted {
        replies: Vec<Value>,
        asked: Vec<String>,
    }

    impl JsonModel for Scripted {
        fn complete_json(&mut self, _system: &str, user: &str) -> Result<Value, String> {
            self.asked.push(user.to_string());
            Ok(self.replies.remove(0))
        }
        fn describe(&self) -> String {
            "test/model".into()
        }
    }

    fn line(start_s: u64, text: &str) -> Line {
        (
            start_s * 1_000_000,
            start_s * 1_000_000 + 900_000,
            text.into(),
        )
    }

    #[test]
    fn each_line_keeps_its_timing_and_both_tracks_go_up() {
        let lines = vec![line(0, "Γεια σας"), line(2, "Πάμε στο Vice City")];
        let mut model = Scripted {
            replies: vec![json!({
                "lines": {"1": "Hi all", "2": "Let's go to Vice City"},
                "title": "GTA 6: Vice City map",
                "description": "0:00 Intro <b>"
            })],
            asked: vec![],
        };
        let texts = missing(None, &lines);
        let made = translate(
            &mut model,
            "Greek",
            &texts,
            Some(("Τίτλος", "0:00 Αρχή")),
            &[],
        )
        .unwrap();
        assert_eq!(made.english.as_ref().unwrap().title, "GTA 6: Vice City map");
        // A < or > would make YouTube refuse the description.
        assert_eq!(made.english.unwrap().description, "0:00 Intro b");
        let subtitles = Subtitles {
            from: "el".into(),
            lines: made.lines,
        };
        let tracks = tracks(Some(&subtitles), &lines).unwrap();
        assert_eq!(tracks[0].language, "el");
        assert!(tracks[0].srt.contains("Γεια σας"));
        assert_eq!(tracks[1].language, "en");
        assert_eq!(
            tracks[1].srt,
            "1\r\n00:00:00,000 --> 00:00:00,900\r\nHi all\r\n\r\n\
             2\r\n00:00:02,000 --> 00:00:02,900\r\nLet's go to Vice City\r\n\r\n"
        );
        assert!(model.asked[0].contains("1. Γεια σας\n2. Πάμε στο Vice City"));
    }

    #[test]
    fn after_a_cut_only_new_lines_are_missing_and_the_upload_waits_for_them() {
        let subtitles = Subtitles {
            from: "el".into(),
            lines: BTreeMap::from([("Γεια σας".to_string(), "Hi all".to_string())]),
        };
        let lines = vec![
            line(0, "Γεια σας"),
            line(2, "Νέα γραμμή"),
            line(4, "Γεια σας"),
        ];
        assert_eq!(missing(Some(&subtitles), &lines), vec!["Νέα γραμμή"]);
        let err = tracks(Some(&subtitles), &lines).unwrap_err();
        assert!(err.contains("1 caption line changed"), "{err}");
        assert!(tracks(None, &lines).unwrap().is_empty());
    }

    #[test]
    fn a_dropped_line_is_asked_again_and_a_second_drop_fails() {
        let texts: Vec<String> = vec!["α".into(), "β".into(), "γ".into()];
        let mut model = Scripted {
            replies: vec![
                json!({"lines": {"1": "a", "3": "c"}}),
                json!({"lines": {"1": "b"}}),
            ],
            asked: vec![],
        };
        let made = translate(&mut model, "Greek", &texts, None, &[]).unwrap();
        assert_eq!(made.lines["β"], "b");
        assert_eq!(model.asked[1].trim_end(), "Lines:\n1. β");
        let mut model = Scripted {
            replies: vec![json!({"lines": {"1": "a"}}), json!({"lines": {}})],
            asked: vec![],
        };
        let err = translate(&mut model, "Greek", &texts, None, &[]).unwrap_err();
        assert!(err.contains("2 of 3"), "{err}");
    }

    #[test]
    fn long_videos_go_in_chunks_with_the_lines_before_as_context() {
        let texts: Vec<String> = (0..CHUNK + 2).map(|i| format!("γραμμή {i}")).collect();
        let first: serde_json::Map<String, Value> = (1..=CHUNK)
            .map(|n| (n.to_string(), json!(format!("line {}", n - 1))))
            .collect();
        let mut model = Scripted {
            replies: vec![
                json!({ "lines": first }),
                json!({"lines": {"1": "last but one", "2": "last"}}),
            ],
            asked: vec![],
        };
        let made = translate(&mut model, "Greek", &texts, None, &[]).unwrap();
        assert_eq!(made.lines.len(), CHUNK + 2);
        let second = &model.asked[1];
        assert!(
            second.starts_with("Before:\nγραμμή 57\nγραμμή 58\nγραμμή 59\n"),
            "{second}"
        );
        assert!(second.contains("1. γραμμή 60\n2. γραμμή 61"));
    }

    /// A real translation of a few Greek captions, on OPENROUTER_API_KEY (well under a cent):
    /// `cargo test --lib live_greek_lines -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_greek_lines() {
        let key = std::env::var("OPENROUTER_API_KEY").expect("OPENROUTER_API_KEY");
        let provider = crate::ai::AiProvider::OpenRouter;
        let model = provider.default_model().to_string();
        let mut model = crate::ai::client::ChatClient::new(provider, key, model).unwrap();
        let lines: Vec<String> = [
            "Καλησπέρα παιδιά, καλώς ήρθατε στο κανάλι",
            "σήμερα θα δούμε τον χάρτη του GTA 6",
            "και πόσο μεγάλο είναι το Vice City",
            "σε σχέση με το Λος Σάντος",
            "πατάτε εδώ, στις ρυθμίσεις",
            "εεε",
        ]
        .map(String::from)
        .to_vec();
        let made = translate(
            &mut model,
            "Greek",
            &lines,
            Some((
                "GTA 6: Πόσο μεγάλος είναι ο χάρτης;",
                "Ο χάρτης του GTA 6 σε σχέση με το GTA 5.\n\n0:00 Αρχή\n0:42 Vice City\n\n#GTA6",
            )),
            &[],
        )
        .unwrap();
        for line in &lines {
            println!("{line}  ->  {}", made.lines[line]);
        }
        let english = made.english.unwrap();
        println!(
            "title: {}\ndescription:\n{}",
            english.title, english.description
        );
        println!("cost: {:?}", model.spent_usd());
        assert_eq!(made.lines.len(), lines.len());
        assert!(english.description.contains("0:42"));
        assert_eq!(problem(&english), None);
    }

    #[test]
    fn an_english_title_is_checked_like_the_main_one() {
        let ok = English {
            title: "Vice City map".into(),
            description: "All of it.".into(),
        };
        assert_eq!(problem(&ok), None);
        let long = English {
            title: "x".repeat(101),
            ..ok.clone()
        };
        assert!(problem(&long).unwrap().contains("100"));
        assert!(problem(&English::default()).is_some());
    }
}
