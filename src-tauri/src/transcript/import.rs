//! A word transcript made in another tool (FTG-5): JSON with timed words (ElevenLabs, Deepgram,
//! AssemblyAI, WhisperX, OpenAI, Rev, Google and most others), or SRT/VTT subtitles. Times are
//! from the start of the sound. A file timed by line instead of by word gets each line's time
//! shared out over its words by length.
use super::{TranscriptWord, WordKind, MAX_WORDS, MAX_WORD_CHARS};
use serde_json::Value;

pub const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024;

/// Words read from a file, timed from the sound's start.
#[derive(Debug, Default)]
pub struct Imported {
    pub words: Vec<TranscriptWord>,
    pub language: Option<String>,
    /// What the user should know: line times shared out, milliseconds assumed.
    pub notes: Vec<String>,
}

/// The language code a transcript keeps: the file's own when the app knows it (`el-GR` is
/// Greek), else Greek when most letters are Greek, else what the file said. A file saying
/// nothing reads as English, as every transcript without a code does.
pub fn language(file_code: Option<&str>, words: &[TranscriptWord]) -> Option<String> {
    if let Some(known) = file_code.and_then(super::Language::from_code) {
        return Some(known.code().to_string());
    }
    let (mut greek, mut other) = (0usize, 0usize);
    for c in words.iter().flat_map(|w| w.text.chars()) {
        if ('\u{0370}'..='\u{03FF}').contains(&c) || ('\u{1F00}'..='\u{1FFF}').contains(&c) {
            greek += 1;
        } else if c.is_alphabetic() {
            other += 1;
        }
    }
    if greek > other {
        return Some(super::Language::Greek.code().to_string());
    }
    file_code.map(str::to_string)
}

/// Reads `text` as a transcript. `sound_us` is the sound's length: it tells seconds from
/// milliseconds when a file's numbers could be either.
pub fn parse(text: &str, sound_us: u64) -> Result<Imported, String> {
    let text = text.trim_start_matches('\u{feff}');
    let trimmed = text.trim_start();
    let mut imported = if trimmed.starts_with('{') || trimmed.starts_with('[') {
        let value: Value =
            serde_json::from_str(text).map_err(|e| format!("The file isn't valid JSON: {e}"))?;
        from_json(&value, sound_us)?
    } else if text.contains("-->") {
        from_subtitles(text)?
    } else {
        return Err("The file is neither JSON with timed words nor SRT/VTT subtitles".into());
    };
    if imported.words.is_empty() {
        return Err("The file has no timed words".into());
    }
    if imported.words.len() > MAX_WORDS {
        return Err("The file has too many words".into());
    }
    imported
        .words
        .sort_by_key(|w| (w.source_start_us, w.source_end_us));
    // A file listing words both at the top and inside its segments (WhisperX) has each twice.
    imported.words.dedup_by(|b, a| {
        a.source_start_us == b.source_start_us
            && a.source_end_us == b.source_end_us
            && a.text == b.text
    });
    Ok(imported)
}

/// One timed piece: a word, or a line to share out.
struct Piece {
    text: String,
    start: f64,
    end: f64,
    kind: WordKind,
    confidence: Option<f32>,
    speaker: Option<String>,
    /// Found in a list named `words`: a file with such lists also has lines, sentences or
    /// names timed over the same words (Deepgram's paragraphs, OpenAI's segments, AssemblyAI's
    /// entities), and only the words count.
    in_words: bool,
}

const TEXT_KEYS: [&str; 5] = ["punctuated_word", "word", "text", "value", "transcript"];
const START_KEYS: [&str; 6] = ["start", "start_time", "startTime", "ts", "begin", "from"];
const END_KEYS: [&str; 5] = ["end", "end_time", "endTime", "end_ts", "to"];

fn from_json(value: &Value, sound_us: u64) -> Result<Imported, String> {
    let mut pieces = Vec::new();
    collect(value, false, &mut pieces);
    if pieces.iter().any(|p| p.in_words) {
        pieces.retain(|p| p.in_words);
    }
    if pieces.is_empty() {
        return Err("The JSON has no words with start and end times".into());
    }
    let mut notes = Vec::new();
    // AssemblyAI counts milliseconds: numbers far past the sound's end, that fit it in ms.
    let last = pieces.iter().map(|p| p.end).fold(0.0, f64::max);
    let sound_s = sound_us as f64 / 1e6;
    let whole = pieces
        .iter()
        .all(|p| p.start.fract() == 0.0 && p.end.fract() == 0.0);
    let ms = whole
        && if sound_us > 0 {
            last > sound_s * 1.5 + 5.0 && last / 1000.0 <= sound_s * 1.5 + 5.0
        } else {
            last > 36_000.0
        };
    if ms {
        notes.push("The file's times are in milliseconds.".into());
        for p in &mut pieces {
            p.start /= 1000.0;
            p.end /= 1000.0;
        }
    }
    let language = ["language_code", "language", "detected_language"]
        .iter()
        .find_map(|k| find_string(value, k))
        .filter(|l| !l.is_empty() && l.len() <= 16);
    let mut imported = Imported {
        words: Vec::new(),
        language,
        notes,
    };
    add_pieces(&mut imported, pieces);
    Ok(imported)
}

/// Timed objects in document order. An object holding timed objects (a segment holding its
/// words) is a container, not a word.
fn collect(value: &Value, in_words: bool, out: &mut Vec<Piece>) {
    match value {
        Value::Array(items) => items.iter().for_each(|v| collect(v, in_words, out)),
        Value::Object(map) => {
            let before = out.len();
            for (key, v) in map {
                let words = ["words", "word_segments"]
                    .iter()
                    .any(|k| key.eq_ignore_ascii_case(k));
                collect(v, words, out);
            }
            if out.len() > before {
                return;
            }
            if let Some(mut piece) = piece(map) {
                piece.in_words = in_words;
                out.push(piece);
            }
        }
        _ => {}
    }
}

fn piece(map: &serde_json::Map<String, Value>) -> Option<Piece> {
    let kind = map.get("type").and_then(Value::as_str).unwrap_or("word");
    if matches!(kind, "spacing" | "punct") {
        return None;
    }
    let text = TEXT_KEYS
        .iter()
        .find_map(|k| map.get(*k).and_then(Value::as_str))?;
    let start = START_KEYS.iter().find_map(|k| seconds(map.get(*k)?))?;
    let end = END_KEYS
        .iter()
        .find_map(|k| seconds(map.get(*k)?))
        // Azure and Google-style offset + duration.
        .or_else(|| Some(start + seconds(map.get("duration")?)?))?;
    if !start.is_finite() || !end.is_finite() || start < 0.0 || end > 1e9 {
        return None;
    }
    let speaker = ["speaker", "speaker_id", "speakerTag", "speaker_label"]
        .iter()
        .find_map(|k| match map.get(*k)? {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
        .filter(|s| s.len() <= 64);
    let confidence = ["confidence", "probability", "score"]
        .iter()
        .find_map(|k| map.get(*k)?.as_f64())
        .map(|c| c.clamp(0.0, 1.0) as f32);
    Some(Piece {
        text: text.to_string(),
        start,
        end: end.max(start),
        kind: if kind == "audio_event" {
            WordKind::AudioEvent
        } else {
            WordKind::Word
        },
        confidence,
        speaker,
        in_words: false,
    })
}

/// A number, or a string such as "1.200s" (Google) or "12.5".
fn seconds(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().trim_end_matches('s').parse().ok(),
        _ => None,
    }
}

fn find_string(value: &Value, key: &str) -> Option<String> {
    match value {
        Value::Object(map) => map
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| map.values().find_map(|v| find_string(v, key))),
        Value::Array(items) => items.iter().take(4).find_map(|v| find_string(v, key)),
        _ => None,
    }
}

/// Turns pieces into words: a piece of several words shares its time out by length.
fn add_pieces(imported: &mut Imported, pieces: Vec<Piece>) {
    let mut shared = false;
    for piece in pieces {
        let tokens: Vec<&str> = piece.text.split_whitespace().collect();
        if tokens.len() > 1 {
            shared = true;
        }
        let start = (piece.start * 1e6).round() as u64;
        let end = ((piece.end * 1e6).round() as u64).max(start);
        let weights: Vec<u64> = tokens
            .iter()
            .map(|t| t.chars().count() as u64 + 1)
            .collect();
        let total: u64 = weights.iter().sum::<u64>().max(1);
        let mut done = 0;
        let mut cursor = start;
        for (token, weight) in tokens.iter().zip(weights) {
            done += weight;
            let word_end = start + (end - start) * done / total;
            imported.words.push(TranscriptWord {
                id: String::new(),
                text: token.chars().take(MAX_WORD_CHARS).collect(),
                kind: piece.kind,
                source_start_us: cursor,
                source_end_us: word_end.max(cursor),
                confidence: if tokens.len() == 1 {
                    piece.confidence
                } else {
                    None
                },
                speaker: piece.speaker.clone(),
            });
            cursor = word_end;
        }
    }
    if shared {
        imported.notes.push(
            "The file is timed by line, not by word: each line's time is shared out over its \
             words, so cuts by word are rough."
                .into(),
        );
    }
}

/// SRT or VTT. VTT's inline `<00:00:01.500>` times (YouTube's word-by-word captions) start
/// the words after them.
fn from_subtitles(text: &str) -> Result<Imported, String> {
    let mut cues: Vec<(f64, f64, Vec<&str>)> = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((from, to)) = line.split_once("-->") else {
            continue;
        };
        let to = to.split_whitespace().next().unwrap_or("");
        let (Some(start), Some(end)) = (clock(from), clock(to)) else {
            continue;
        };
        let mut rows = Vec::new();
        while let Some(next) = lines.next_if(|l| !l.trim().is_empty()) {
            rows.push(next);
        }
        cues.push((start, end.max(start), rows));
    }
    // With word times (YouTube's), a cue also repeats the line before as plain text, and short
    // cues repeat whole lines: only rows holding word times are new words.
    let timed = |row: &str| {
        row.split('<')
            .skip(1)
            .any(|tag| tag.split_once('>').is_some_and(|(t, _)| clock(t).is_some()))
    };
    let word_timed = cues
        .iter()
        .any(|(_, _, rows)| rows.iter().any(|r| timed(r)));
    let mut pieces = Vec::new();
    for (start, end, rows) in cues {
        if word_timed {
            for row in rows.into_iter().filter(|r| timed(r)) {
                cue_pieces(row, start, end, &mut pieces);
            }
        } else {
            cue_pieces(&rows.join(" "), start, end, &mut pieces);
        }
    }
    if pieces.is_empty() {
        return Err("The subtitles have no timed lines".into());
    }
    let mut imported = Imported::default();
    add_pieces(&mut imported, pieces);
    Ok(imported)
}

fn cue_pieces(cue: &str, start: f64, end: f64, out: &mut Vec<Piece>) {
    // Pieces between inline times, each with the time it starts at.
    let mut parts: Vec<(f64, String)> = vec![(start, String::new())];
    let mut rest = cue;
    while let Some(open) = rest.find('<') {
        parts.last_mut().unwrap().1.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            rest = "";
            break;
        };
        let tag = &rest[open + 1..open + close];
        if let Some(at) = clock(tag) {
            parts.push((at.clamp(start, end), String::new()));
        }
        rest = &rest[open + close + 1..];
    }
    parts.last_mut().unwrap().1.push_str(rest);
    let parts: Vec<(f64, String)> = parts
        .into_iter()
        .map(|(at, t)| (at, plain(&t)))
        .filter(|(_, t)| !t.is_empty())
        .collect();
    for (i, (at, text)) in parts.iter().enumerate() {
        let until = parts.get(i + 1).map_or(end, |p| p.0).max(*at);
        out.push(Piece {
            text: text.clone(),
            start: *at,
            end: until,
            kind: WordKind::Word,
            confidence: None,
            speaker: None,
            in_words: false,
        });
    }
}

/// Subtitle text without SRT's `{\an8}` codes or entities.
fn plain(text: &str) -> String {
    let mut out = String::new();
    let mut in_code = false;
    for c in text.chars() {
        match c {
            '{' => in_code = true,
            '}' => in_code = false,
            _ if !in_code => out.push(c),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// `HH:MM:SS,mmm`, `HH:MM:SS.mmm` or `MM:SS.mmm`, in seconds.
fn clock(text: &str) -> Option<f64> {
    let text = text.trim().replace(',', ".");
    let parts: Vec<&str> = text.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut total = 0.0;
    for (i, part) in parts.iter().enumerate() {
        let n: f64 = part.parse().ok()?;
        if n < 0.0 || (i + 1 < parts.len() && n.fract() != 0.0) {
            return None;
        }
        total = total * 60.0 + n;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(i: &Imported) -> Vec<&str> {
        i.words.iter().map(|w| w.text.as_str()).collect()
    }

    #[test]
    fn reads_elevenlabs_words_without_spacing() {
        let json = r#"{"language_code":"en","words":[
            {"text":"Hello","start":0.1,"end":0.5,"type":"word","speaker_id":"speaker_0"},
            {"text":" ","start":0.5,"end":0.6,"type":"spacing"},
            {"text":"(laughs)","start":0.6,"end":1.0,"type":"audio_event"},
            {"text":"world.","start":1.0,"end":1.4,"type":"word","logprob":-0.1}]}"#;
        let i = parse(json, 2_000_000).unwrap();
        assert_eq!(texts(&i), ["Hello", "(laughs)", "world."]);
        assert_eq!(i.words[1].kind, WordKind::AudioEvent);
        assert_eq!(i.words[0].source_start_us, 100_000);
        assert_eq!(i.words[2].source_end_us, 1_400_000);
        assert_eq!(i.words[0].speaker.as_deref(), Some("speaker_0"));
        assert_eq!(i.language.as_deref(), Some("en"));
        assert!(i.notes.is_empty());
    }

    #[test]
    fn whisperx_segments_give_their_words_once() {
        let json = r#"{"segments":[{"start":0.0,"end":1.0,"text":" Hi there","words":[
            {"word":"Hi","start":0.0,"end":0.4,"score":0.9},
            {"word":"there","start":0.5,"end":1.0,"score":0.8}]}],
            "word_segments":[{"word":"Hi","start":0.0,"end":0.4,"score":0.9},
            {"word":"there","start":0.5,"end":1.0,"score":0.8}],"language":"en"}"#;
        let i = parse(json, 1_000_000).unwrap();
        assert_eq!(texts(&i), ["Hi", "there"]);
        assert_eq!(i.words[0].confidence, Some(0.9));
        assert!(i.notes.is_empty());
    }

    #[test]
    fn deepgram_prefers_the_punctuated_word() {
        let json = r#"{"results":{"channels":[{"alternatives":[{"transcript":"so yes",
            "words":[{"word":"so","punctuated_word":"So","start":0.2,"end":0.4,"speaker":0},
            {"word":"yes","punctuated_word":"yes.","start":0.4,"end":0.9,"speaker":0}]}]}]}}"#;
        let i = parse(json, 1_000_000).unwrap();
        assert_eq!(texts(&i), ["So", "yes."]);
        assert_eq!(i.words[0].speaker.as_deref(), Some("0"));
    }

    #[test]
    fn assemblyai_milliseconds_are_told_from_seconds_by_the_sound_length() {
        let json = r#"{"words":[{"text":"One","start":250,"end":600},
            {"text":"two","start":700,"end":1200}]}"#;
        let i = parse(json, 2_000_000).unwrap();
        assert_eq!(i.words[1].source_end_us, 1_200_000);
        assert_eq!(i.notes.len(), 1);
        // A long sound: the same numbers are seconds.
        let i = parse(json, 3_600_000_000).unwrap();
        assert_eq!(i.words[1].source_end_us, 1_200_000_000);
    }

    #[test]
    fn google_string_times_and_line_only_json() {
        let json = r#"{"words":[{"word":"ok","startTime":"1.200s","endTime":"1.500s"}]}"#;
        assert_eq!(parse(json, 0).unwrap().words[0].source_start_us, 1_200_000);
        let lines = r#"[{"start":0,"end":3,"text":"a bb ccc"}]"#;
        let i = parse(lines, 3_000_000).unwrap();
        assert_eq!(texts(&i), ["a", "bb", "ccc"]);
        assert_eq!(i.words[0].source_start_us, 0);
        assert_eq!(i.words[2].source_end_us, 3_000_000);
        assert_eq!(i.notes.len(), 1);
    }

    #[test]
    fn srt_lines_are_shared_out() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\n{\\an8}Hello <i>big</i>\nworld\n\n2\n\
                   00:00:03,000 --> 00:00:04,000\nAgain\n";
        let i = parse(srt, 0).unwrap();
        assert_eq!(texts(&i), ["Hello", "big", "world", "Again"]);
        assert_eq!(i.words[0].source_start_us, 1_000_000);
        assert_eq!(i.words[2].source_end_us, 2_000_000);
        assert_eq!(i.words[3].source_start_us, 3_000_000);
    }

    #[test]
    fn vtt_inline_times_start_each_word() {
        let vtt = "WEBVTT\n\n00:00:00.000 --> 00:00:02.000 align:start\n\
                   so<00:00:00.500><c> this</c><00:00:01.200><c> works</c>\n\n\
                   00:00:02.000 --> 00:00:02.010\nso this works\n\n\
                   00:00:02.010 --> 00:00:03.000\nso this works\nagain<00:00:02.500><c> yes</c>\n";
        let i = parse(vtt, 0).unwrap();
        assert_eq!(texts(&i), ["so", "this", "works", "again", "yes"]);
        assert_eq!(i.words[1].source_start_us, 500_000);
        assert_eq!(i.words[2].source_start_us, 1_200_000);
        assert!(i.notes.is_empty());
    }

    #[test]
    fn lines_and_names_timed_over_the_words_are_not_words_again() {
        // Deepgram with smart_format: paragraphs of sentences beside the words.
        let deepgram = r#"{"results":{"channels":[{"alternatives":[{"transcript":"So yes.",
            "words":[{"word":"so","punctuated_word":"So","start":0.2,"end":0.4},
            {"word":"yes","punctuated_word":"yes.","start":0.4,"end":0.9}],
            "paragraphs":{"transcript":"So yes.","paragraphs":[{"sentences":[
            {"text":"So yes.","start":0.2,"end":0.9}],"start":0.2,"end":0.9}]}}]}]}}"#;
        let i = parse(deepgram, 1_000_000).unwrap();
        assert_eq!(texts(&i), ["So", "yes."]);
        assert!(i.notes.is_empty(), "{:?}", i.notes);
        // OpenAI verbose_json with word and segment times.
        let openai = r#"{"language":"english","text":"Hi there.","words":[
            {"word":"Hi","start":0.0,"end":0.4},{"word":"there.","start":0.5,"end":1.0}],
            "segments":[{"id":0,"start":0.0,"end":1.0,"text":" Hi there."}]}"#;
        assert_eq!(texts(&parse(openai, 1_000_000).unwrap()), ["Hi", "there."]);
        // AssemblyAI with entities and sentiment.
        let assembly = r#"{"words":[{"text":"Visit","start":0,"end":400},
            {"text":"Paris,","start":400,"end":900}],
            "entities":[{"entity_type":"location","text":"Paris","start":400,"end":900}],
            "sentiment_analysis_results":[{"text":"Visit Paris,","start":0,"end":900}]}"#;
        assert_eq!(
            texts(&parse(assembly, 1_000_000).unwrap()),
            ["Visit", "Paris,"]
        );
    }

    #[test]
    fn the_language_is_the_files_or_its_letters() {
        let words = |t: &str| {
            parse(&format!("1\n00:00:00,000 --> 00:00:01,000\n{t}\n"), 0)
                .unwrap()
                .words
        };
        let greek = words("Καλησπέρα σε όλους, GTA 6");
        let english = words("Good evening");
        assert_eq!(language(None, &greek).as_deref(), Some("el"));
        assert_eq!(language(None, &english), None);
        assert_eq!(language(Some("el-GR"), &english).as_deref(), Some("el"));
        assert_eq!(language(Some("english"), &greek).as_deref(), Some("en"));
        assert_eq!(language(Some("fr"), &english).as_deref(), Some("fr"));
        assert_eq!(language(Some("fr"), &greek).as_deref(), Some("el"));
    }

    #[test]
    fn refuses_files_without_timed_words() {
        assert!(parse("just some words", 0).is_err());
        assert!(parse(r#"{"text":"no times"}"#, 0).is_err());
        assert!(parse("{broken", 0).is_err());
    }
}
