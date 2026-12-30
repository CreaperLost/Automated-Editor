//! A written guide from a tutorial (GUIDE-1): the video's steps as text, one step per click
//! the recording's telemetry holds, each with a screenshot and its time, as a web page, as
//! Markdown and as a comment to pin under the video. The steps' words are what was said
//! around each click, so the guide reads as the video does.
use crate::project::revision::EditDocument;
use crate::transcript::edit::TranscriptViewWord;
use crate::transcript::{Language, WordKind};

/// Clicks closer than this are one step (a double click, a menu and its item).
const SAME_STEP_US: u64 = 1_000_000;
/// A pause this long after a word ends a sentence, as punctuation does.
const SENTENCE_PAUSE_US: u64 = 800_000;
/// Most steps one guide holds: more clicks join their nearest neighbour.
pub const MAX_STEPS: usize = 40;
/// Most words a step's text keeps (its last sentences), and the opening paragraph.
const MAX_WORDS: usize = 45;
/// Most characters of one pinned-comment line, after its time.
const COMMENT_LINE_CHARS: usize = 80;
/// YouTube's limit for one comment.
const COMMENT_MAX_CHARS: usize = 10_000;

/// One step: the moment of its first click on the video's timeline, what was said, and the
/// chapter it opens (if one starts with it).
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub at_us: u64,
    pub text: String,
    pub chapter: Option<String>,
    /// Where its first click landed on the recorded screen (0..1), for the screenshot's ring.
    pub point: Option<(f64, f64)>,
}

/// A whole guide: the words said before the first click, then the steps, in the language
/// they were said in (the guide's own words follow it, as a Greek graphic's do).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guide {
    pub title: String,
    pub intro: String,
    pub steps: Vec<Step>,
    pub language: Language,
}

/// The guide's own words in its language.
struct Words {
    step: &'static str,
    /// Between a step and its time in a screenshot's description.
    at: &'static str,
    click: &'static str,
    steps_in_video: &'static str,
}

fn words_of(language: Language) -> Words {
    match language {
        Language::English => Words {
            step: "Step",
            at: "at",
            click: "Click as shown.",
            steps_in_video: "Steps in this video:",
        },
        Language::Greek => Words {
            step: "Βήμα",
            at: "στο",
            click: "Κάντε κλικ όπως φαίνεται.",
            steps_in_video: "Τα βήματα του βίντεο:",
        },
    }
}

/// Every click of the edit's recordings that is still in the video: its time on the
/// timeline and where it landed on the recorded screen (0..1), in order.
pub fn clicks(document: &EditDocument) -> Vec<(u64, (f64, f64))> {
    let mut out = Vec::new();
    for asset in document
        .assets
        .iter()
        .filter(|a| a.kind == crate::sequence::AssetKind::Recording)
    {
        let activity =
            crate::telemetry::activity::recording_activity(std::path::Path::new(&asset.path));
        let clock = document.picture_clock(&asset.id);
        out.extend(
            activity
                .presses
                .iter()
                .filter_map(|p| Some((clock.source_to_edited_us(p.t_us)?, (p.x, p.y)))),
        );
    }
    out.sort_by_key(|c| c.0);
    out
}

/// Draws a ring around (`x`, `y`) of `image`: where the step clicks. Dark under light, so it
/// reads on any screen.
pub fn mark(image: &mut image::RgbImage, x: f64, y: f64) {
    let radius = (image.width().min(image.height()) as f64 * 0.045).max(8.0);
    let thickness = (radius * 0.22).max(2.0);
    let reach = (radius + thickness * 2.0).ceil() as i64;
    let (cx, cy) = (x.round() as i64, y.round() as i64);
    for py in (cy - reach).max(0)..(cy + reach + 1).min(image.height() as i64) {
        for px in (cx - reach).max(0)..(cx + reach + 1).min(image.width() as i64) {
            let d = (((px - cx).pow(2) + (py - cy).pow(2)) as f64).sqrt();
            let off = (d - radius).abs();
            let colour = if off <= thickness / 2.0 {
                [255, 214, 10]
            } else if off <= thickness / 2.0 + thickness * 0.6 {
                [20, 20, 20]
            } else {
                continue;
            };
            image.put_pixel(px as u32, py as u32, image::Rgb(colour));
        }
    }
}

/// Whether a word ends with a sentence's stop (a closing quote or bracket after it is fine).
fn ends_with_stop(word: &str) -> bool {
    word.trim()
        .trim_end_matches(['"', '\'', ')', '”', '’'])
        .ends_with(['.', '?', '!', ';', '…'])
}

fn ends_sentence(words: &[(u64, u64, String)], i: usize) -> bool {
    ends_with_stop(&words[i].2)
        || words
            .get(i + 1)
            .is_none_or(|next| next.0 >= words[i].1 + SENTENCE_PAUSE_US)
}

/// The index of the last word of the sentence said at `at_us` (the first word ending at or
/// after it, then on to its sentence's end), or `None` when nothing is said after it.
fn sentence_end(words: &[(u64, u64, String)], at_us: u64) -> Option<usize> {
    let mut i = words.iter().position(|w| w.1 >= at_us)?;
    while !ends_sentence(words, i) {
        i += 1;
    }
    Some(i)
}

/// The sentences of `words[from..=to]`, the last ones only when they hold more than
/// `MAX_WORDS`, joined and starting with a capital.
fn said(words: &[(u64, u64, String)], from: usize, to: usize) -> String {
    if from > to || to >= words.len() {
        return String::new();
    }
    // The earliest sentence start that keeps the text within MAX_WORDS.
    let start = std::iter::once(from)
        .chain(
            (from..to)
                .filter(|&i| ends_sentence(words, i))
                .map(|i| i + 1),
        )
        .find(|&s| to + 1 - s <= MAX_WORDS)
        .unwrap_or_else(|| to + 1 - MAX_WORDS);
    let text = words[start..=to]
        .iter()
        .map(|w| w.2.trim())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    capitalised(&text)
}

/// `text` with its first letter a capital (after a leading quote or bracket).
fn capitalised(text: &str) -> String {
    match text.char_indices().find(|(_, c)| c.is_alphabetic()) {
        Some((at, c)) => format!(
            "{}{}{}",
            &text[..at],
            c.to_uppercase(),
            &text[at + c.len_utf8()..]
        ),
        None => text.to_string(),
    }
}

/// One voice's words for [`build`], from all of them in playing order (cut ones where they
/// were): the kept spoken words as (start, end, text) on the timeline. A sentence whose first
/// words were cut starts with a capital ("Um, today" cut reads "Today"), as captions do.
pub fn kept_words(view: Vec<TranscriptViewWord>) -> Vec<(u64, u64, String)> {
    let mut out = Vec::new();
    let mut sentence_start = true;
    let mut capital = false;
    for word in view {
        // "(laughter)" is no step's words.
        let text = word.word.text.trim();
        if word.word.kind != WordKind::Word || text.is_empty() {
            continue;
        }
        let starts = std::mem::replace(&mut sentence_start, ends_with_stop(text));
        match word.edited_start_us.zip(word.edited_end_us) {
            Some((start, end)) => {
                let text = if std::mem::take(&mut capital) && !starts {
                    capitalised(text)
                } else {
                    text.to_string()
                };
                out.push((start, end, text));
            }
            None => capital |= starts,
        }
    }
    out
}

/// The guide of a video `duration_us` long from its `clicks` (timeline, in order), its kept
/// `words` (start, end, text, in order) and `chapters` (start, title).
pub fn build(
    title: &str,
    clicks: &[u64],
    words: &[(u64, u64, String)],
    chapters: &[(u64, String)],
) -> Guide {
    // Clicks a moment apart, or said in one sentence, are one step.
    let mut groups: Vec<(u64, Option<usize>)> = Vec::new();
    for &at in clicks {
        let end = sentence_end(words, at);
        match groups.last() {
            Some(&(first, last_end))
                if at < first + SAME_STEP_US || (end.is_some() && end == last_end) => {}
            _ => groups.push((at, end)),
        }
    }
    // Too many: the two steps closest together become one, until it fits.
    while groups.len() > MAX_STEPS {
        let i = (1..groups.len())
            .min_by_key(|&i| groups[i].0 - groups[i - 1].0)
            .unwrap_or(1);
        let later = groups.remove(i);
        groups[i - 1].1 = later.1.or(groups[i - 1].1);
    }
    // Where the first step's sentence starts.
    let mut first_said = groups.first().map_or(words.len(), |g| {
        words.iter().position(|w| w.1 >= g.0).unwrap_or(words.len())
    });
    while first_said > 0 && first_said < words.len() && !ends_sentence(words, first_said - 1) {
        first_said -= 1;
    }
    // The opening: what was said before the first click, its first sentences.
    let intro = {
        // Whole sentences from the start while they fit, else the first words.
        let mut end = 0;
        for i in 0..first_said {
            if i + 1 > MAX_WORDS {
                break;
            }
            if ends_sentence(words, i) || i + 1 == first_said {
                end = i + 1;
            }
        }
        if end == 0 {
            end = first_said.min(MAX_WORDS);
        }
        let text = words[..end]
            .iter()
            .map(|w| w.2.trim())
            .collect::<Vec<_>>()
            .join(" ");
        capitalised(&text)
    };
    let mut steps = Vec::with_capacity(groups.len());
    let mut next_word = first_said;
    let mut chapter = 0;
    for &(at, end) in &groups {
        let text = match end {
            Some(end) if end + 1 > next_word => {
                let text = said(words, next_word, end);
                next_word = end + 1;
                text
            }
            _ => String::new(),
        };
        let mut opens = None;
        while chapter < chapters.len() && chapters[chapter].0 <= at {
            // A chapter with no step of its own goes on the next step.
            opens = Some(chapters[chapter].1.clone());
            chapter += 1;
        }
        steps.push(Step {
            at_us: at,
            text,
            chapter: opens,
            point: None,
        });
    }
    Guide {
        title: title.trim().to_string(),
        intro,
        steps,
        language: Language::English,
    }
}

/// `h:mm:ss` over the hour, `m:ss` under it, as YouTube links times in a comment.
pub fn clock(us: u64) -> String {
    let s = us / 1_000_000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The file name of step `n`'s screenshot (from 1).
pub fn image_name(n: usize) -> String {
    format!("step-{n:02}.jpg")
}

/// What a step says, or a plain line when nothing was said at it.
fn step_text<'a>(step: &'a Step, words: &Words) -> &'a str {
    if step.text.is_empty() {
        words.click
    } else {
        &step.text
    }
}

pub fn markdown(guide: &Guide) -> String {
    let words = words_of(guide.language);
    let mut out = format!("# {}\n\n", guide.title);
    if !guide.intro.is_empty() {
        out.push_str(&guide.intro);
        out.push_str("\n\n");
    }
    for (i, step) in guide.steps.iter().enumerate() {
        if let Some(chapter) = &step.chapter {
            out.push_str(&format!("## {chapter}\n\n"));
        }
        out.push_str(&format!(
            "### {} {} ({})\n\n{}\n\n![{} {}]({})\n\n",
            words.step,
            i + 1,
            clock(step.at_us),
            step_text(step, &words),
            words.step,
            i + 1,
            image_name(i + 1)
        ));
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The guide as one web page; the screenshots sit beside it.
pub fn html(guide: &Guide) -> String {
    let words = words_of(guide.language);
    let title = escape(&guide.title);
    let mut body = format!("<h1>{title}</h1>\n");
    if !guide.intro.is_empty() {
        body.push_str(&format!(
            "<p class=\"intro\">{}</p>\n",
            escape(&guide.intro)
        ));
    }
    for (i, step) in guide.steps.iter().enumerate() {
        if let Some(chapter) = &step.chapter {
            body.push_str(&format!("<h2>{}</h2>\n", escape(chapter)));
        }
        body.push_str(&format!(
            "<section>\n<h3><span class=\"n\">{n}</span> {label} {n} <span class=\"t\">{t}</span></h3>\n\
             <p>{text}</p>\n<img src=\"{img}\" alt=\"{label} {n} {at} {t}\" loading=\"lazy\">\n</section>\n",
            label = words.step,
            at = words.at,
            n = i + 1,
            t = clock(step.at_us),
            text = escape(step_text(step, &words)),
            img = image_name(i + 1),
        ));
    }
    format!(
        "<!DOCTYPE html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <title>{title}</title>\n<style>\n\
         body{{font:17px/1.55 system-ui,sans-serif;max-width:860px;margin:0 auto;padding:24px 18px 64px;color:#1d1d1f;background:#fafafa}}\n\
         h1{{font-size:30px;line-height:1.2}}h2{{margin-top:40px;font-size:22px;border-bottom:1px solid #ddd;padding-bottom:6px}}\n\
         h3{{font-size:18px;margin:0 0 6px}}.n{{display:inline-block;min-width:28px;height:28px;border-radius:14px;background:#2f6bff;color:#fff;text-align:center;font-size:15px;line-height:28px;margin-right:6px}}\n\
         .t{{color:#777;font-weight:400;font-size:15px;margin-left:6px}}section{{margin:28px 0}}p{{margin:0 0 10px}}.intro{{font-size:18px;color:#333}}\n\
         img{{width:100%;border-radius:8px;border:1px solid #ddd}}\n\
         </style>\n</head>\n<body>\n{body}</body>\n</html>\n",
        lang = guide.language.code(),
    )
}

/// The sentences of `text`, each without its stop. A mark inside a word ("settings.json",
/// "3.5", "Node.js") does not end one.
fn sentences(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut from = 0;
    for (i, c) in text.char_indices() {
        let after = i + c.len_utf8();
        if matches!(c, '.' | '?' | '!')
            && text[after..].chars().next().is_none_or(char::is_whitespace)
        {
            out.push(&text[from..i]);
            from = after;
        }
    }
    out.push(&text[from..]);
    out.retain(|s| s.chars().any(char::is_alphanumeric));
    out
}

/// A step's line in the pinned comment: the sentence said at its click, which a step's text
/// ends on (what was said since the step before comes first), cut at a word to
/// `COMMENT_LINE_CHARS`. A sentence of a word or two ("Like this.") gives way to the one before.
fn short_line(text: &str) -> String {
    let said = sentences(text);
    let first = match said.as_slice() {
        [] => text,
        [.., before, last] if last.split_whitespace().count() < 3 => before,
        [.., last] => last,
    };
    let first = capitalised(first.trim());
    if first.chars().count() <= COMMENT_LINE_CHARS {
        return first;
    }
    let mut out = String::new();
    for word in first.split_whitespace() {
        if out.chars().count() + word.chars().count() + 1 > COMMENT_LINE_CHARS - 1 {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out.push('…');
    out
}

/// A comment to pin under the video: each step's time and the sentence said at it, one a
/// line. YouTube turns the times into links to that moment.
pub fn comment(guide: &Guide) -> String {
    let words = words_of(guide.language);
    let mut out = format!("{}\n", words.steps_in_video);
    for (i, step) in guide.steps.iter().enumerate() {
        let line = if step.text.is_empty() {
            format!("{} {}", words.step, i + 1)
        } else {
            short_line(&step.text)
        };
        let line = format!("{} {line}\n", clock(step.at_us));
        if out.chars().count() + line.chars().count() > COMMENT_MAX_CHARS {
            break;
        }
        out.push_str(&line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    /// Words a third of a second apart from `at` seconds, a sentence each `.`.
    fn spoken(at: f64, text: &str) -> Vec<(u64, u64, String)> {
        text.split_whitespace()
            .enumerate()
            .map(|(i, w)| {
                let start = ((at + i as f64 / 3.0) * S as f64) as u64;
                (start, start + 300_000, w.to_string())
            })
            .collect()
    }

    fn words() -> Vec<(u64, u64, String)> {
        let mut out = spoken(0.0, "today we change the theme.");
        out.extend(spoken(3.0, "first open the menu up here."));
        out.extend(spoken(7.0, "then pick settings and click appearance."));
        out.extend(spoken(12.0, "that is it. thanks for watching."));
        out
    }

    #[test]
    fn each_click_takes_the_sentence_said_at_it() {
        // Clicks during "the menu", during "settings" and "appearance" (one sentence).
        let guide = build(
            "Change the theme",
            &[4 * S, 8 * S, 8 * S + 500_000],
            &words(),
            &[],
        );
        assert_eq!(guide.intro, "Today we change the theme.");
        let texts: Vec<_> = guide.steps.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "First open the menu up here.",
                "Then pick settings and click appearance."
            ]
        );
        assert_eq!(guide.steps[1].at_us, 8 * S);
    }

    #[test]
    fn a_double_click_is_one_step() {
        let guide = build("x", &[4 * S, 4 * S + 200_000], &words(), &[]);
        assert_eq!(guide.steps.len(), 1);
    }

    #[test]
    fn a_click_after_the_last_words_has_no_text() {
        let guide = build("x", &[20 * S], &words(), &[]);
        assert_eq!(guide.steps.len(), 1);
        assert_eq!(guide.steps[0].text, "");
        assert!(markdown(&guide).contains("Click as shown."));
    }

    #[test]
    fn no_transcript_still_gives_a_step_per_click() {
        let guide = build("x", &[S, 5 * S, 9 * S], &[], &[]);
        assert_eq!(guide.steps.len(), 3);
        assert_eq!(guide.intro, "");
    }

    #[test]
    fn many_clicks_join_their_nearest_until_they_fit() {
        let clicks: Vec<u64> = (0..100).map(|i| i * 2 * S).collect();
        let guide = build("x", &clicks, &[], &[]);
        assert_eq!(guide.steps.len(), MAX_STEPS);
        assert_eq!(guide.steps[0].at_us, 0);
    }

    #[test]
    fn a_long_stretch_keeps_its_last_sentences() {
        // Sixty words in short sentences, then the click's sentence straight after.
        let mut words = spoken(0.0, &"one two. ".repeat(30));
        words.extend(spoken(20.0, "now click the blue button."));
        let guide = build("x", &[100_000, 21 * S], &words, &[]);
        assert_eq!(guide.steps[0].text, "One two.");
        let text = &guide.steps[1].text;
        assert!(
            text.ends_with("one two. now click the blue button."),
            "{text}"
        );
        assert!(text.starts_with("One two."), "{text}");
        assert!(text.split_whitespace().count() <= MAX_WORDS, "{text}");
    }

    #[test]
    fn chapters_open_on_their_first_step() {
        let chapters = vec![(0, "Start".to_string()), (7 * S, "Settings".to_string())];
        let guide = build("x", &[4 * S, 8 * S], &words(), &chapters);
        assert_eq!(guide.steps[0].chapter.as_deref(), Some("Start"));
        assert_eq!(guide.steps[1].chapter.as_deref(), Some("Settings"));
        let md = markdown(&guide);
        assert!(md.contains("## Settings\n\n### Step 2 (0:08)"), "{md}");
    }

    #[test]
    fn a_greek_guide_says_its_own_words_in_greek() {
        let mut guide = build("Αλλαγή θέματος", &[4 * S, 20 * S], &words(), &[]);
        guide.language = Language::Greek;
        let md = markdown(&guide);
        assert!(
            md.contains("### Βήμα 2 (0:20)\n\nΚάντε κλικ όπως φαίνεται."),
            "{md}"
        );
        assert!(md.contains("![Βήμα 1](step-01.jpg)"), "{md}");
        let page = html(&guide);
        assert!(page.contains("<html lang=\"el\">"));
        assert!(page.contains("alt=\"Βήμα 1 στο 0:04\""), "{page}");
        let pinned = comment(&guide);
        assert!(
            pinned.starts_with("Τα βήματα του βίντεο:\n0:04 "),
            "{pinned}"
        );
        assert!(pinned.ends_with("0:20 Βήμα 2\n"), "{pinned}");
        // English stays as it was.
        assert!(html(&build("x", &[4 * S], &words(), &[])).contains("<html lang=\"en\">"));
    }

    fn view_word(i: usize, text: &str, kept: bool) -> TranscriptViewWord {
        let us = i as u64 * 400_000;
        TranscriptViewWord {
            word: crate::transcript::TranscriptWord {
                id: format!("w-{i}"),
                text: text.into(),
                kind: if text.starts_with('(') {
                    WordKind::AudioEvent
                } else {
                    WordKind::Word
                },
                source_start_us: us,
                source_end_us: us + 300_000,
                confidence: None,
                speaker: None,
            },
            edited_start_us: kept.then_some(us),
            edited_end_us: kept.then_some(us + 300_000),
            caption_hidden: false,
            caption_break: false,
            caption_join: false,
        }
    }

    #[test]
    fn a_sentence_whose_first_words_were_cut_starts_with_a_capital() {
        // 30 Dec dogfood: "Um," cut left "Hi everyone. today I will show you".
        let said = [
            ("Hi", true),
            ("everyone.", true),
            ("Um,", false),
            ("today", true),
            ("we", true),
            ("start.", true),
            ("(laughter)", true),
            ("iPhone", true),
            ("first,", true),
            ("uh,", false),
            ("then", true),
        ];
        let view = said
            .iter()
            .enumerate()
            .map(|(i, (text, kept))| view_word(i, text, *kept))
            .collect();
        let texts: Vec<String> = kept_words(view).into_iter().map(|w| w.2).collect();
        // A cut mid-sentence leaves the next word as it was; a sentence starting as written
        // keeps its own case; a sound tag is no word.
        assert_eq!(
            texts,
            [
                "Hi",
                "everyone.",
                "Today",
                "we",
                "start.",
                "iPhone",
                "first,",
                "then"
            ]
        );
        assert_eq!(capitalised("\"éna"), "\"Éna");
    }

    #[test]
    fn the_mark_rings_the_click_and_leaves_its_middle() {
        let mut image = image::RgbImage::from_pixel(400, 200, image::Rgb([0, 0, 255]));
        mark(&mut image, 100.0, 100.0);
        // 4.5% of 200 is a 9 px ring around the click; its middle and far pixels stay.
        assert_eq!(image.get_pixel(100, 100).0, [0, 0, 255]);
        assert_eq!(image.get_pixel(109, 100).0, [255, 214, 10]);
        assert_eq!(image.get_pixel(300, 100).0, [0, 0, 255]);
        // At an edge it is cut, not a panic.
        mark(&mut image, 0.0, 199.0);
    }

    #[test]
    fn the_page_escapes_words_and_links_each_screenshot() {
        let guide = Guide {
            title: "A <b> & C".into(),
            intro: String::new(),
            steps: vec![Step {
                at_us: 75 * S,
                text: "Type <script> here.".into(),
                chapter: None,
                point: None,
            }],
            ..Default::default()
        };
        let page = html(&guide);
        assert!(page.contains("<title>A &lt;b&gt; &amp; C</title>"));
        assert!(page.contains("Type &lt;script&gt; here."));
        assert!(page.contains("src=\"step-01.jpg\""));
        assert!(page.contains("1:15"));
    }

    #[test]
    fn the_comment_has_a_time_and_the_clicks_sentence_a_line() {
        let guide = build("x", &[4 * S, 8 * S], &words(), &[]);
        assert_eq!(
            comment(&guide),
            "Steps in this video:\n0:04 First open the menu up here\n0:08 Then pick settings and click appearance\n"
        );
        // A step's text opens with what was said since the step before; its line is the
        // sentence said at its click (30 Dec dogfood: "It costs nothing" stood for "open
        // settings.json").
        let mut words = spoken(0.0, "pick the dark theme.");
        words.extend(spoken(3.0, "it costs nothing at all."));
        words.extend(spoken(
            6.0,
            "next open settings.json and set it to 14. like this.",
        ));
        let guide = build("x", &[S, 7 * S], &words, &[]);
        assert!(guide.steps[1].text.starts_with("It costs nothing"));
        assert_eq!(
            comment(&guide),
            "Steps in this video:\n0:01 Pick the dark theme\n0:07 Next open settings.json and set it to 14\n"
        );
        let long = Guide {
            steps: vec![Step {
                at_us: 3_725 * S,
                text: "word ".repeat(40),
                chapter: None,
                point: None,
            }],
            ..Default::default()
        };
        let line = comment(&long).lines().nth(1).unwrap().to_string();
        // A file name or a number is not a sentence's end.
        assert_eq!(
            short_line("Open settings.json and set it to 3.5. Then save."),
            "Open settings.json and set it to 3.5"
        );
        assert!(line.starts_with("1:02:05 Word"));
        assert!(line.ends_with('…') && line.chars().count() <= COMMENT_LINE_CHARS + 9);
    }
}
