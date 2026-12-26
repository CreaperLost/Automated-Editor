//! Said against shown (SAY-1): what is spoken over each graphic (its time and two seconds each
//! side) next to the words the graphic puts on screen. Notes only, each with both texts:
//! - a number said and another one shown for the same thing ("20 dollars", "$25");
//! - "three steps" over a graphic that shows six;
//! - a graphic whose words land after they were said;
//! - captions that repeat a graphic which leaves the picture showing (over a whole-frame one
//!   captions already step aside).
//!
//! What a graphic shows is read from its files (its variables as set, the text and the cards
//! written into it), never rendered: text a script makes up is not seen.
use super::{clock, comparable, Builder, Kind, Severity};
use crate::project::revision::EditDocument;
use crate::timeline::TimelineMapper;
use crate::transcript::{store, Transcript, WordKind};
use std::path::Path;

/// Words this far before and after a graphic still belong to it.
const AROUND_US: u64 = 2_000_000;
/// A graphic lands late when its words ended this long before it shows them. Less is a
/// natural beat behind the voice.
const LATE_US: u64 = 500_000;
/// Said and shown may differ this much when the said number is a round one for the shown.
const ROUND_SHARE: f64 = 0.06;
/// The least words in a row a caption shares with a graphic before it counts as repeating it,
/// and the share of the graphic's line they must make up.
const REPEAT_WORDS: usize = 3;
const REPEAT_SHARE: f64 = 0.6;
/// Counts said ("three steps") compared with a list; more than this is not a list on screen.
const MAX_COUNT: f64 = 12.0;
/// The most of a text quoted in a note.
const QUOTE_CHARS: usize = 90;

/// What "three …" counts when it is about a list ("three minutes" is not).
const LIST_NOUNS: [&str; 45] = [
    "app",
    "benefit",
    "change",
    "error",
    "example",
    "fact",
    "feature",
    "habit",
    "idea",
    "item",
    "kind",
    "lesson",
    "level",
    "method",
    "mistake",
    "myth",
    "option",
    "part",
    "phase",
    "place",
    "plan",
    "point",
    "principle",
    "problem",
    "prompt",
    "question",
    "reason",
    "rule",
    "secret",
    "setting",
    "sign",
    "skill",
    "stage",
    "step",
    "strategy",
    "thing",
    "tip",
    "tool",
    "topic",
    "trick",
    "type",
    "way",
    "win",
    "word",
    "file",
];
/// Words that are never what a number counts, nor what a graphic is about.
const STOP: [&str; 74] = [
    "a", "about", "after", "again", "all", "an", "and", "are", "as", "at", "be", "because", "been",
    "before", "but", "by", "can", "do", "does", "for", "from", "get", "had", "has", "have", "here",
    "how", "i", "if", "in", "into", "is", "it", "its", "just", "like", "more", "my", "not", "of",
    "on", "one", "or", "our", "out", "over", "so", "than", "that", "the", "their", "them", "then",
    "there", "these", "they", "this", "those", "to", "up", "was", "we", "what", "when", "where",
    "which", "who", "why", "will", "with", "you", "your", "very", "were",
];
/// Words before a number that say it is not exact.
const ABOUT: [&str; 9] = [
    "about",
    "almost",
    "around",
    "nearly",
    "over",
    "roughly",
    "under",
    "approximately",
    "than",
];

/// A word that plays on the edited timeline.
pub(super) struct Said {
    pub(super) start_us: u64,
    pub(super) end_us: u64,
    pub(super) text: String,
}

/// One text a graphic shows.
#[derive(Debug, PartialEq)]
struct Shown {
    /// The variable it comes from; empty for text written into the composition.
    id: String,
    text: String,
}

/// What one graphic shows.
#[derive(Debug, Default)]
struct Card {
    texts: Vec<Shown>,
    /// List lines or repeated cards; 0 when it shows no list.
    items: usize,
    /// The second its `cue` variable names.
    cue_us: Option<u64>,
}

/// Every note, for each graphic on `document`'s timeline.
pub(super) fn find(
    out: &mut Builder,
    root: &Path,
    document: &EditDocument,
    speech: &[(Transcript, TimelineMapper)],
) {
    let clips: Vec<_> = document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .flat_map(|t| &t.clips)
        .filter_map(|c| Some((c, document.asset(&c.asset).filter(|a| a.is_graphic())?)))
        .collect();
    if clips.is_empty() || speech.is_empty() {
        return;
    }
    let said = said_words(speech);
    let captions = caption_words(root, document);
    for &(clip, asset) in &clips {
        let dir = crate::graphics::folder(root, &asset.id);
        // Its example text is a finding of its own.
        if super::template_example_left(&dir).is_some() {
            continue;
        }
        let card = card_of(&dir);
        if card.texts.is_empty() {
            continue;
        }
        let (start, end) = (clip.start_us, clip.end_us());
        let around: Vec<&Said> = said
            .iter()
            .filter(|w| w.end_us + AROUND_US > start && w.start_us < end + AROUND_US)
            .collect();
        // Words around it that play over another graphic are about that one.
        let mine = |w: &Said| {
            let mid = w.start_us + (w.end_us - w.start_us) / 2;
            (start..end).contains(&mid)
                || !clips
                    .iter()
                    .any(|(c, _)| (c.start_us..c.end_us()).contains(&mid))
        };
        let words: Vec<&str> = around.iter().map(|w| w.text.as_str()).collect();
        let spoken = numbers(&words);
        let own: Vec<&Number> = spoken
            .iter()
            .filter(|n| (n.from..n.to).all(|i| mine(around[i])))
            .collect();
        let quote = |from: usize, to: usize| {
            let a = from.saturating_sub(3);
            let b = (to + 5).min(words.len());
            shorten(&words[a..b].join(" "))
        };
        let shown_text = shorten(
            &card
                .texts
                .iter()
                .map(|t| t.text.replace('\n', " / "))
                .collect::<Vec<_>>()
                .join(" · "),
        );

        if let Some((n, shown)) = other_number(&card, &spoken, &own) {
            out.push(
                Kind::SaidNumberDiffers,
                Severity::Info,
                format!("\"{}\" shows another number than is said", asset.name),
                format!(
                    "At {} you say \"{}\"; it shows \"{shown}\" (\"{shown_text}\"). Correct \
                     whichever is wrong.",
                    clock(around[n.from].start_us),
                    quote(n.from, n.to)
                ),
            )
            .at(start, end);
        }
        if let Some((n, count)) = other_count(&card, &words, &spoken, &own) {
            out.push(
                Kind::SaidCountDiffers,
                Severity::Info,
                format!("\"{}\" shows {} items, not {count}", asset.name, card.items),
                format!(
                    "At {} you say \"{}\"; it lists {}: \"{shown_text}\". Make them the same.",
                    clock(around[n.from].start_us),
                    quote(n.from, n.to),
                    card.items
                ),
            )
            .at(start, end);
        }
        let speed = if clip.speed > 0.0 { clip.speed } else { 1.0 };
        let cue_at = card
            .cue_us
            .map(|cue| start + (cue.saturating_sub(clip.in_us) as f64 / speed) as u64)
            .filter(|&at| at < end);
        if let Some((text, spoken_at, lands)) = late(&card, &around, start, cue_at) {
            out.push(
                Kind::GraphicLate,
                Severity::Info,
                format!("\"{}\" lands after its words", asset.name),
                format!(
                    "\"{}\" is said by {} and shown at {}, {:.1} s later. Start it (or its \
                     `cue`) on the word.",
                    shorten(&text),
                    clock(spoken_at),
                    clock(lands),
                    (lands - spoken_at) as f64 / 1e6
                ),
            )
            .at(start, end);
        }
        let under: Vec<&Said> = captions
            .iter()
            .filter(|w| w.start_us < end && w.end_us > start)
            .collect();
        if let Some((line, caption, from, to)) = repeated(&card, &under) {
            out.push(
                Kind::CaptionsRepeatGraphic,
                Severity::Info,
                format!("Captions repeat \"{}\"", asset.name),
                format!(
                    "It shows \"{}\" while the captions read \"{}\" at {}. Hide those words \
                     from the captions (`captions` `hide`), or change the graphic's text.",
                    shorten(&line),
                    shorten(&caption),
                    clock(from)
                ),
            )
            .at(from, to);
        }
    }
}

/// The words that play, in edited time.
pub(super) fn said_words(speech: &[(Transcript, TimelineMapper)]) -> Vec<Said> {
    let mut out: Vec<Said> = speech
        .iter()
        .flat_map(|(transcript, mapper)| {
            transcript
                .words
                .iter()
                .filter(|w| w.kind == WordKind::Word)
                .filter_map(|w| {
                    let (start_us, end_us) =
                        mapper.edited_span_of(w.source_start_us, w.source_end_us)?;
                    Some(Said {
                        start_us,
                        end_us,
                        text: w.text.trim().to_string(),
                    })
                })
        })
        .collect();
    out.sort_by_key(|w| w.start_us);
    out
}

/// The words captions show, each for its caption's whole time, without the stretches where a
/// whole-frame graphic already hides them.
fn caption_words(root: &Path, document: &EditDocument) -> Vec<Said> {
    let settings = &document.captions;
    if !settings.enabled {
        return Vec::new();
    }
    let hidden = crate::graphics::render::caption_free_ranges(root, document);
    crate::export::caption_track_cues(document, settings, |key| {
        store::load_transcript(root, key).ok().flatten()
    })
    .unwrap_or_default()
    .into_iter()
    .filter(|(_, cue)| {
        !crate::graphics::render::in_ranges(&hidden, cue.start_us + (cue.end_us - cue.start_us) / 2)
    })
    .flat_map(|(_, cue)| {
        let (start_us, end_us) = (cue.start_us, cue.end_us);
        cue.words.into_iter().map(move |w| Said {
            start_us,
            end_us,
            text: w.text,
        })
    })
    .collect()
}

/// What the graphic in `dir` shows, from its files.
fn card_of(dir: &Path) -> Card {
    let html = std::fs::read_to_string(dir.join(crate::graphics::ENTRY)).unwrap_or_default();
    let set = crate::graphics::read_source(dir)
        .map(|s| s.variables)
        .unwrap_or_default();
    let mut card = Card::default();
    let mut around_number = (String::new(), String::new());
    for d in crate::graphics::parse_declarations(&html).unwrap_or_default() {
        let value = set.get(&d.id).unwrap_or(&d.default);
        match d.kind.as_str() {
            "string" => {
                let Some(text) = value.as_str().map(str::trim).filter(|t| !t.is_empty()) else {
                    continue;
                };
                match d.id.as_str() {
                    "prefix" => around_number.0 = text.into(),
                    "suffix" => around_number.1 = text.into(),
                    _ => {
                        let lines = text.lines().filter(|l| !l.trim().is_empty()).count();
                        if lines > 1 {
                            card.items = card.items.max(lines);
                        }
                        card.texts.push(Shown {
                            id: d.id,
                            text: text.into(),
                        });
                    }
                }
            }
            "number" => {
                let Some(value) = value.as_f64() else {
                    continue;
                };
                if d.id == "cue" {
                    card.cue_us = Some((value.max(0.0) * 1e6) as u64);
                } else if ["step", "rank", "level", "part"].contains(&d.id.as_str()) {
                    // A numbered card: "Step 3", as it is said.
                    card.texts.push(Shown {
                        text: format!("{} {value}", d.id),
                        id: d.id,
                    });
                }
            }
            _ => {}
        }
    }
    // A number's own prefix and suffix are read with it: "$", "USDC".
    if let Some(number) = card.texts.iter_mut().find(|t| t.id == "number") {
        let glue = if around_number.0.chars().all(|c| !c.is_alphanumeric()) {
            ""
        } else {
            " "
        };
        number.text = format!(
            "{}{glue}{} {}",
            around_number.0, number.text, around_number.1
        )
        .trim()
        .to_string();
    }
    card.texts.extend(
        crate::graphics::gate::fixed_text(&html)
            .into_iter()
            .filter(|t| !t.trim().is_empty())
            .map(|text| Shown {
                id: String::new(),
                text,
            }),
    );
    if card.items == 0 {
        card.items = repeated_cards(&html);
    }
    card
}

/// The most list items or cards written side by side into a composition: `<li>`s, or elements
/// whose first class says it is one (`step`, `item card`), each told by that name.
fn repeated_cards(html: &str) -> usize {
    let lower = html.to_ascii_lowercase();
    let body = &lower[lower.find("<body").unwrap_or(0)..];
    let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
    let mut rest = body;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        for (name, close) in [("script", "</script"), ("style", "</style"), ("!--", "-->")] {
            if rest.starts_with(name) {
                rest = rest.find(close).map_or("", |e| &rest[e..]);
            }
        }
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        if tag == "li" || tag.starts_with("li ") {
            *counts.entry("li".into()).or_default() += 1;
            continue;
        }
        let Some(class) = tag.split_once("class=").map(|(_, c)| c) else {
            continue;
        };
        let quote = class.chars().next().filter(|c| *c == '"' || *c == '\'');
        let class = match quote {
            Some(q) => class[1..].split(q).next().unwrap_or(""),
            None => class.split(' ').next().unwrap_or(""),
        };
        let first = class.split_whitespace().next().unwrap_or("");
        if ["item", "card", "step", "box", "tile", "point", "row"].contains(&first) {
            *counts.entry(first.into()).or_default() += 1;
        }
    }
    counts.into_values().filter(|n| *n > 1).max().unwrap_or(0)
}

/// A number in a run of words.
#[derive(Clone, Debug, PartialEq)]
struct Number {
    value: f64,
    /// What it counts: "%", "money", a noun ("step"), or "#step" for the step with that number.
    unit: Option<String>,
    /// The words it takes, `from..to`.
    from: usize,
    to: usize,
    /// "about", "nearly": not exact.
    about: bool,
    /// "third": it may match a number, but says none of its own.
    ordinal: bool,
}

/// A number word's value, and whether it multiplies what came before.
fn number_word(word: &str) -> Option<(f64, bool)> {
    const SMALL: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 8] = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    if let Some(i) = SMALL.iter().position(|w| *w == word) {
        return Some((i as f64, false));
    }
    if let Some(i) = TENS.iter().position(|w| *w == word) {
        return Some(((i as f64 + 2.0) * 10.0, false));
    }
    match word {
        "hundred" => Some((1e2, true)),
        "thousand" => Some((1e3, true)),
        "million" => Some((1e6, true)),
        "billion" => Some((1e9, true)),
        _ => None,
    }
}

fn ordinal_word(word: &str) -> Option<f64> {
    [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth",
    ]
    .iter()
    .position(|w| *w == word)
    .map(|i| i as f64 + 1.0)
}

/// A number written in digits: `18,888`, `$20`, `20%`, `1.5k`, `#3`, `3rd`. Its value, unit and
/// whether it is an ordinal. Times, versions and names ("1:12", "v2", "1.2.3") are none.
fn digits(token: &str) -> Option<(f64, Option<&'static str>, bool)> {
    let token = token.trim_matches(|c: char| {
        !c.is_alphanumeric() && !['$', '€', '£', '#', '%', '+', '-'].contains(&c)
    });
    let token = token.trim_matches(|c| c == '+' || c == '-');
    let (token, mut unit) = match token.chars().next()? {
        c @ ('$' | '€' | '£') => (&token[c.len_utf8()..], Some("money")),
        '#' => (&token[1..], Some("#number")),
        _ => (token, None),
    };
    let end = token
        .find(|c: char| !c.is_ascii_digit() && c != ',' && c != '.')
        .unwrap_or(token.len());
    let (figure, tail) = token.split_at(end);
    if !figure.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let mut ordinal = false;
    let mut times = 1.0;
    match tail.to_lowercase().as_str() {
        "" => {}
        "%" => unit = Some("%"),
        "€" | "£" | "$" => unit = Some("money"),
        "x" => unit = Some("time"),
        "k" => times = 1e3,
        "m" => times = 1e6,
        "b" => times = 1e9,
        "st" | "nd" | "rd" | "th" => ordinal = true,
        _ => return None,
    }
    // Commas group thousands; a single one before other than three digits is a decimal's.
    let groups: Vec<&str> = figure.split(',').collect();
    let figure = if groups[1..]
        .iter()
        .all(|g| g.split('.').next().map(str::len) == Some(3))
    {
        groups.concat()
    } else if groups.len() == 2 {
        groups.join(".")
    } else {
        return None;
    };
    Some((figure.parse::<f64>().ok()? * times, unit, ordinal))
}

/// A noun as compared: lower case, one of them ("steps" → "step").
fn single(word: &str) -> String {
    let word = comparable(word);
    if let Some(stem) = word.strip_suffix("ies").filter(|s| s.len() > 2) {
        return format!("{stem}y");
    }
    match word.strip_suffix('s') {
        Some(stem) if stem.len() > 2 && !stem.ends_with('s') => stem.into(),
        _ => word,
    }
}

/// The numbers in `words`, spoken or written.
fn numbers(words: &[&str]) -> Vec<Number> {
    // "twenty-five" is two words, kept with the place of the one it came from.
    let mut parts: Vec<(usize, String)> = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let pieces: Vec<&str> = word.split('-').collect();
        let spelled =
            pieces.len() > 1 && pieces.iter().all(|p| number_word(&comparable(p)).is_some());
        if spelled {
            parts.extend(pieces.iter().map(|p| (i, p.to_string())));
        } else {
            parts.push((i, word.to_string()));
        }
    }
    let plain: Vec<String> = parts.iter().map(|(_, w)| comparable(w)).collect();
    let ends = |i: usize| parts[i].1.ends_with([',', '.', '!', '?', ';', ':']);
    let mut out: Vec<Number> = Vec::new();
    let mut i = 0;
    while i < parts.len() {
        let from = i;
        let mut unit: Option<String> = None;
        let mut ordinal = false;
        let value;
        if let Some((figure, sign, nth)) = digits(&parts[i].1) {
            unit = sign.map(String::from);
            ordinal = nth;
            let mut v = figure;
            i += 1;
            while let Some((by, true)) = plain.get(i).and_then(|w| number_word(w)) {
                v *= by;
                i += 1;
            }
            value = v;
        } else if let Some(nth) = ordinal_word(&plain[i]) {
            ordinal = true;
            value = nth;
            i += 1;
        } else if number_word(&plain[i]).is_some() {
            // `total` holds the thousands already closed, `now` what is still being said.
            let (mut total, mut now, mut last) = (0.0f64, 0.0f64, f64::INFINITY);
            let mut any = false;
            while let Some((v, by)) = plain.get(i).and_then(|w| number_word(w)) {
                if by {
                    let base = if now == 0.0 { 1.0 } else { now };
                    if v == 100.0 {
                        now = base * v;
                    } else {
                        total += base * v;
                        now = 0.0;
                    }
                    last = v;
                } else {
                    // "two three" and "twenty twelve" are two numbers.
                    let fits = !any || last >= 100.0 || (last >= 20.0 && v < 10.0 && v > 0.0);
                    if !fits {
                        break;
                    }
                    now += v;
                    last = v;
                }
                any = true;
                i += 1;
                let more = plain.get(i + 1).and_then(|w| number_word(w));
                if last >= 100.0 && plain.get(i).is_some_and(|w| w == "and") && more.is_some() {
                    i += 1;
                }
                if ends(i - 1) {
                    break;
                }
            }
            let mut v = total + now;
            if plain.get(i).is_some_and(|w| w == "point") {
                let mut place = 0.1;
                while let Some((d, false)) = plain.get(i + 1).and_then(|w| number_word(w)) {
                    if d > 9.0 {
                        break;
                    }
                    v += d * place;
                    place /= 10.0;
                    i += 1;
                }
                if place < 0.1 {
                    i += 1;
                    if let Some((by, true)) = plain.get(i).and_then(|w| number_word(w)) {
                        v *= by;
                        i += 1;
                    }
                }
            }
            // "one" by itself is rarely a count ("this one").
            if v == 1.0 && i == from + 1 {
                continue;
            }
            // A year said in two halves: "twenty twenty-six".
            if let Some(before) = out.last_mut() {
                let halves = (19.0..=20.0).contains(&before.value) && (10.0..100.0).contains(&v);
                if halves && before.unit.is_none() && before.to == parts[from].0 {
                    before.value = before.value * 100.0 + v;
                    before.to = parts[i - 1].0 + 1;
                    continue;
                }
            }
            value = v;
        } else {
            i += 1;
            continue;
        }
        let next = (!ends(i - 1))
            .then(|| plain.get(i).map(String::as_str))
            .flatten()
            .unwrap_or("");
        let before = from
            .checked_sub(1)
            .filter(|&b| !ends(b))
            .map_or("", |b| plain[b].as_str());
        if unit.is_none() {
            unit = match next {
                "percent" => Some("%".into()),
                "dollar" | "dollars" | "euro" | "euros" | "pound" | "pounds" | "bucks" | "usd"
                | "usdc" | "eur" => Some("money".into()),
                _ if [
                    "step", "number", "part", "level", "rank", "tip", "rule", "reason", "myth",
                ]
                .contains(&before) =>
                {
                    Some(format!("#{before}"))
                }
                _ if next.chars().all(char::is_alphabetic)
                    && !next.is_empty()
                    && !STOP.contains(&next)
                    && number_word(next).is_none() =>
                {
                    Some(single(next))
                }
                _ => None,
            };
        }
        out.push(Number {
            value,
            unit,
            from: parts[from].0,
            to: parts[i - 1].0 + 1,
            about: ABOUT.contains(&before),
            ordinal,
        });
    }
    out
}

/// Whether the shown number is the one said: the same, or what a round one stands for.
fn same(said: &Number, shown: f64) -> bool {
    let most = said.value.abs().max(shown.abs());
    let off = (said.value - shown).abs();
    if off <= most * 1e-6 {
        return true;
    }
    let round = {
        let size = 10f64.powf(most.max(1.0).log10().floor() - 1.0);
        (said.value / size).fract().abs() < 1e-9
    };
    round && (said.about || shown >= 100.0) && off <= most * ROUND_SHARE
}

/// A number said over the graphic, about the same thing as one it shows, that it doesn't show;
/// with the shown one as written.
fn other_number<'n>(
    card: &Card,
    spoken: &[Number],
    own: &[&'n Number],
) -> Option<(&'n Number, String)> {
    struct Written {
        number: Number,
        text: String,
        /// Its text is nothing but this number.
        alone: bool,
    }
    let mut shown: Vec<Written> = Vec::new();
    for line in card.texts.iter().flat_map(|t| t.text.lines()) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let found = numbers(&words);
        let one = found.len() == 1;
        shown.extend(found.into_iter().map(|number| {
            let unit_words = usize::from(number.unit.is_some());
            Written {
                text: words[number.from..(number.to + unit_words).min(words.len())].join(" "),
                alone: one && words.len() <= number.to - number.from + unit_words,
                number,
            }
        }));
    }
    let all = shown.len();
    let unsaid: Vec<&Written> = shown
        .iter()
        .filter(|w| !w.number.ordinal && !spoken.iter().any(|s| same(s, w.number.value)))
        .collect();
    let unshown: Vec<&'n Number> = own
        .iter()
        .copied()
        .filter(|s| !s.ordinal && !shown.iter().any(|w| same(s, w.number.value)))
        .collect();
    for said in unshown.iter().filter(|s| s.unit.is_some()) {
        let nearest = unsaid
            .iter()
            .filter(|w| w.number.unit == said.unit)
            .min_by(|a, b| {
                let off = |w: &Written| (w.number.value - said.value).abs();
                off(a).total_cmp(&off(b))
            });
        if let Some(w) = nearest {
            return Some((said, w.text.clone()));
        }
    }
    // One number is the whole graphic, and one is said over it.
    match (unsaid.as_slice(), unshown.as_slice()) {
        ([w], [said])
            if all == 1
                && w.alone
                && said.value >= 10.0
                && match (&said.unit, &w.number.unit) {
                    (None, _) => true,
                    (Some(unit), None) => card
                        .texts
                        .iter()
                        .flat_map(|t| t.text.split_whitespace())
                        .any(|word| single(word) == *unit),
                    _ => false,
                } =>
        {
            Some((said, w.text.clone()))
        }
        _ => None,
    }
}

/// "Three steps" said over a graphic whose list has another count, when its own count isn't
/// said too.
fn other_count<'n>(
    card: &Card,
    words: &[&str],
    spoken: &[Number],
    own: &[&'n Number],
) -> Option<(&'n Number, u64)> {
    if card.items < 2 {
        return None;
    }
    let counts = |n: &Number| {
        let whole = n.value.fract() == 0.0 && (2.0..=MAX_COUNT).contains(&n.value);
        // "The first two steps" is part of a list.
        let part = n.from > 0
            && ["first", "last", "next", "other", "final", "more"]
                .contains(&comparable(words[n.from - 1]).as_str());
        // The noun, or up to two words before it ("three simple steps").
        let list = || {
            for word in &words[n.to.min(words.len())..(n.to + 3).min(words.len())] {
                if LIST_NOUNS.contains(&single(word).as_str()) {
                    return true;
                }
                if STOP.contains(&comparable(word).as_str())
                    || word.ends_with([',', '.', '!', '?', ';', ':'])
                {
                    return false;
                }
            }
            false
        };
        let open = !words[n.to - 1].ends_with([',', '.', '!', '?', ';', ':']);
        !n.ordinal && !part && whole && open && list()
    };
    if spoken.iter().any(|n| n.value == card.items as f64) {
        return None;
    }
    let n = own.iter().copied().find(|n| counts(n))?;
    Some((n, n.value as u64))
}

/// The graphic's main text when most of it was said, and none of it again, well before the
/// graphic shows it: the text, when its words ended, when it lands.
fn late(
    card: &Card,
    around: &[&Said],
    start: u64,
    cue_at: Option<u64>,
) -> Option<(String, u64, u64)> {
    let of = |id: &str| card.texts.iter().find(|t| t.id == id);
    // What the `cue` brings on: the list's first line, the number, what comes after.
    let cued = cue_at.and_then(|at| {
        let text = card
            .texts
            .iter()
            .find(|t| t.text.lines().count() > 1)
            .or_else(|| of("number"))
            .or_else(|| of("after"))?;
        Some((text, at))
    });
    let (text, lands) = cued.or_else(|| {
        let text = ["title", "statement", "headline", "number", "word", "text"]
            .iter()
            .find_map(|id| of(id))
            .or_else(|| {
                card.texts
                    .iter()
                    .find(|t| !["label", "kicker", "detail", "subtitle"].contains(&t.id.as_str()))
            })?;
        Some((text, start))
    })?;
    let line = text.text.lines().find(|l| !l.trim().is_empty())?.trim();
    let mut keys: Vec<String> = Vec::new();
    let parts: Vec<&str> = line.split_whitespace().collect();
    for word in &parts {
        let key = single(word);
        let content = key.chars().count() >= 4 && !STOP.contains(&key.as_str());
        if content && key.chars().any(char::is_alphabetic) && !keys.contains(&key) {
            keys.push(key);
        }
    }
    let figures = numbers(&parts);
    let words: Vec<&str> = around.iter().map(|w| w.text.as_str()).collect();
    let spoken = numbers(&words);
    // When each was last said, by its end.
    let mut ends: Vec<Option<u64>> = keys
        .iter()
        .map(|key| {
            around
                .iter()
                .filter(|w| single(&w.text) == *key)
                .map(|w| w.end_us)
                .max()
        })
        .collect();
    ends.extend(figures.iter().map(|f| {
        spoken
            .iter()
            .filter(|s| same(s, f.value))
            .map(|s| around[s.to - 1].end_us)
            .max()
    }));
    let heard: Vec<u64> = ends.iter().copied().flatten().collect();
    let last = heard.iter().copied().max()?;
    (heard.len() * 2 > ends.len() && last + LATE_US < lands).then(|| (line.into(), last, lands))
}

/// A line of the graphic that the captions under it read out: the line, the caption words that
/// repeat it and the time those captions are up.
fn repeated(card: &Card, captions: &[&Said]) -> Option<(String, String, u64, u64)> {
    let heard: Vec<(String, &Said)> = captions
        .iter()
        .map(|w| (comparable(&w.text), *w))
        .filter(|(t, _)| !t.is_empty())
        .collect();
    for line in card.texts.iter().flat_map(|t| t.text.lines()) {
        let words: Vec<String> = line
            .split_whitespace()
            .map(comparable)
            .filter(|w| !w.is_empty())
            .collect();
        let needed = REPEAT_WORDS.max((words.len() as f64 * REPEAT_SHARE).ceil() as usize);
        let mut best = (0, 0);
        for a in 0..words.len() {
            for b in 0..heard.len() {
                let run = words[a..]
                    .iter()
                    .zip(&heard[b..])
                    .take_while(|(w, (h, _))| *w == h)
                    .count();
                if run > best.0 {
                    best = (run, b);
                }
            }
        }
        if best.0 >= needed {
            let run = &heard[best.1..best.1 + best.0];
            return Some((
                line.trim().into(),
                run.iter()
                    .map(|(_, w)| w.text.trim())
                    .collect::<Vec<_>>()
                    .join(" "),
                run[0].1.start_us,
                run[run.len() - 1].1.end_us,
            ));
        }
    }
    None
}

/// A text as a note quotes it.
pub(super) fn shorten(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= QUOTE_CHARS {
        return text;
    }
    let cut: String = text.chars().take(QUOTE_CHARS).collect();
    let cut = cut.rsplit_once(' ').map_or(cut.as_str(), |(a, _)| a);
    format!("{cut}…")
}

#[cfg(test)]
mod tests {
    use super::super::tests::{document, save_words, S};
    use super::super::{run, Finding};
    use super::*;
    use crate::sequence::edit::SequenceEdit;
    use serde_json::{json, Map, Value};

    /// Words said one after another from `at_s`, each 0.3 s.
    fn line(at_s: f64, text: &str) -> Vec<(String, u64, u64)> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| {
                let at = (at_s * 1000.0) as u64 + i as u64 * 300;
                (w.to_string(), at, at + 280)
            })
            .collect()
    }

    fn vars(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    /// The notes for `template` with `variables` shown from 10 s to 16 s over `said`.
    fn notes(template: &str, variables: Value, said: &[(f64, &str)]) -> Vec<Finding> {
        notes_with(template, variables, said, false, false)
    }

    fn notes_with(
        template: &str,
        variables: Value,
        said: &[(f64, &str)],
        overlay: bool,
        captions: bool,
    ) -> Vec<Finding> {
        let dir = tempfile::tempdir().unwrap();
        let words: Vec<_> = said.iter().flat_map(|(at, t)| line(*at, t)).collect();
        let words: Vec<_> = words.iter().map(|(t, a, b)| (t.as_str(), *a, *b)).collect();
        save_words(dir.path(), &words);
        let asset =
            crate::graphics::create(dir.path(), template, Some("Card"), &vars(variables)).unwrap();
        if overlay {
            let entry = crate::graphics::folder(dir.path(), &asset.id).join(crate::graphics::ENTRY);
            let html = std::fs::read_to_string(&entry).unwrap();
            let html = html.replacen(
                "data-composition-id=",
                "data-overlay=\"true\" data-composition-id=",
                1,
            );
            std::fs::write(&entry, html).unwrap();
        }
        let mut doc = document(60);
        doc.captions.enabled = captions;
        doc.assets.push(asset.clone());
        let edit = SequenceEdit::OnNewTrack {
            track_kind: crate::sequence::TrackKind::Video,
            edit: Box::new(SequenceEdit::PlaceAsset {
                asset_id: asset.id.clone(),
                at_us: 10 * S,
                track_id: None,
                streams: Vec::new(),
                range: Some(crate::sequence::SourceRange {
                    start_us: 0,
                    end_us: 6 * S,
                }),
            }),
        };
        doc.sequence = crate::sequence::edit::apply(&doc.sequence, &doc.assets, &edit)
            .unwrap()
            .0;
        run(dir.path(), &doc, &[])
            .findings
            .into_iter()
            .filter(|f| {
                matches!(
                    f.kind,
                    Kind::SaidNumberDiffers
                        | Kind::SaidCountDiffers
                        | Kind::GraphicLate
                        | Kind::CaptionsRepeatGraphic
                )
            })
            .collect()
    }

    #[test]
    fn numbers_are_read_spoken_and_written() {
        let read = |text: &str| -> Vec<(f64, Option<String>)> {
            numbers(&text.split_whitespace().collect::<Vec<_>>())
                .into_iter()
                .map(|n| (n.value, n.unit))
                .collect()
        };
        let one = |text: &str, value: f64, unit: Option<&str>| {
            assert_eq!(read(text), vec![(value, unit.map(String::from))], "{text}");
        };
        one(
            "eighteen thousand eight hundred and eighty-eight dollars",
            18_888.0,
            Some("money"),
        );
        one("$18,888", 18_888.0, Some("money"));
        one("two point five million", 2_500_000.0, None);
        one("2.5M", 2_500_000.0, None);
        one("a hundred percent", 100.0, Some("%"));
        one("100%", 100.0, Some("%"));
        one("three steps", 3.0, Some("step"));
        one("step 3", 3.0, Some("#step"));
        one("in twenty twenty-six,", 2026.0, None);
        one("1.5k views", 1_500.0, Some("view"));
        assert_eq!(read("two, three things").len(), 2);
        for none in ["this one is it", "at 1:12", "version 1.2.3", "v2", "GPT-5"] {
            assert!(read(none).is_empty(), "{none}: {:?}", read(none));
        }
    }

    #[test]
    fn another_number_than_the_said_one_is_noted() {
        let card = |number: &str| {
            json!({ "label": "Prize pool", "number": number, "suffix": "USDC",
                "detail": "For all of it", "cue": 0.5 })
        };
        let said = [(9.6, "you share twenty thousand dollars in all")];
        let found = notes("count-up", card("25,000"), &said);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].kind, Kind::SaidNumberDiffers);
        assert_eq!(found[0].severity, Severity::Info);
        assert_eq!(found[0].start_us, Some(10 * S));
        assert!(found[0].detail.contains("25,000 USDC"), "{:?}", found[0]);
        assert!(
            found[0].detail.contains("twenty thousand"),
            "{:?}",
            found[0]
        );
        assert!(notes("count-up", card("20,000"), &said).is_empty());
        // Said round for the exact one.
        assert!(notes("count-up", card("19,870"), &said).is_empty());
        // Another thing counted is no mismatch.
        let other = [(9.6, "wait ten minutes and then you see it")];
        assert!(notes("count-up", card("25,000"), &other).is_empty());
    }

    #[test]
    fn a_step_card_with_another_step_is_noted() {
        let card = |step: u64| json!({ "step": step, "total": 5, "title": "Press the button" });
        let said = [(10.1, "step three is easy to do")];
        let found = notes("step", card(4), &said);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].kind, Kind::SaidNumberDiffers);
        assert!(notes("step", card(3), &said).is_empty());
    }

    #[test]
    fn three_steps_over_six_items_is_noted() {
        let card = |items: &str| json!({ "title": "Recap", "items": items });
        let said = [(9.0, "there are three simple steps to it")];
        let found = notes("recap", card("One\nTwo\nThree\nFour\nFive\nSix"), &said);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].kind, Kind::SaidCountDiffers);
        assert!(found[0].title.contains("6 items, not 3"), "{:?}", found[0]);
        assert!(found[0].detail.contains("three simple steps"));
        assert!(notes("recap", card("One\nTwo\nThree"), &said).is_empty());
        // Minutes aren't a list, and "the first three" is part of one.
        for other in ["it takes three minutes to do", "the first three steps are"] {
            assert!(notes("recap", card("Aa\nBb\nCc\nDd"), &[(9.0, other)]).is_empty());
        }
    }

    #[test]
    fn cards_written_into_a_graphic_are_counted() {
        let html = r#"<style>.step{}</style><body><div class="steps"><div class="step on">A</div>
            <div class='step'>B</div><!-- <div class="step">no</div> --><div class="step">C</div>
            </div><script>var a = '<div class="step">';</script></body>"#;
        assert_eq!(repeated_cards(html), 3);
        assert_eq!(repeated_cards("<ul><li>A</li><li>B</li></ul>"), 2);
        assert_eq!(
            repeated_cards("<body><div class=\"card\">A</div></body>"),
            0
        );
    }

    #[test]
    fn a_graphic_after_its_words_is_noted() {
        let card = json!({ "statement": "Reset the chat" });
        let found = notes("key-point", card.clone(), &[(8.2, "so reset the chat")]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].kind, Kind::GraphicLate);
        assert!(found[0].detail.contains("Reset the chat"), "{:?}", found[0]);
        // On the word, or said again once it shows.
        assert!(notes("key-point", card.clone(), &[(9.8, "so reset the chat")]).is_empty());
        let again = [(8.2, "so reset the chat"), (11.0, "reset the chat")];
        assert!(notes("key-point", card, &again).is_empty());
        // A cue inside the graphic is when its first item shows.
        let items =
            |cue: f64| json!({ "title": "Flow", "steps": "Record it\nEdit it", "cue": cue });
        let said = [(10.2, "you record it and later you edit it")];
        assert_eq!(notes("steps-link", items(3.0), &said).len(), 1);
        assert!(notes("steps-link", items(0.6), &said).is_empty());
    }

    #[test]
    fn captions_that_repeat_a_graphic_are_noted_only_where_both_show() {
        let card = json!({ "statement": "Keep the plan file" });
        let said = [(10.2, "always keep the plan file around")];
        let found = notes_with("key-point", card.clone(), &said, true, true);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].kind, Kind::CaptionsRepeatGraphic);
        assert!(found[0].detail.contains("Keep the plan file"));
        // Over the whole frame the captions already step aside; off, there are none.
        assert!(notes_with("key-point", card.clone(), &said, false, true).is_empty());
        assert!(notes_with("key-point", card, &said, true, false).is_empty());
        let other = json!({ "statement": "Context wins" });
        assert!(notes_with("key-point", other, &said, true, true).is_empty());
    }
}
