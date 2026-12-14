//! The script and its review (FCL-3), checked by code, ported from the explainer's `script.py`.
//! The agent writes; the app refuses a script whose scenes cite no fact, cite facts that don't
//! exist, or say a number none of their cited quotes has, and notes what a program can judge of
//! the style (long sentences, a long first sentence, tired phrases, length).
use super::evidence::{normalize, numbers, Dossier};
use super::genre::{Genre, ScriptKind, NARRATOR};
use super::Format;
use serde::{Deserialize, Serialize};

/// Measured on the explainer's Codex Short: 123 words in 50.7 s before speeding up.
pub const WORDS_PER_SECOND: f64 = 2.43;
/// The channel's narration pace (the voice is sped up after it is made).
pub const DEFAULT_SPEED: f64 = 1.2;
const MAX_HOOK_WORDS: usize = 20;
const MAX_SENTENCE_WORDS: usize = 28;
const FRAGMENT_WORDS: usize = 4;
const LENGTH_TOLERANCE: f64 = 0.05;
/// FCL-15: a chapter opens its question within this many seconds.
const CHAPTER_QUESTION_S: f64 = 10.0;
/// FCL-15: where a long video re-hooks (and at its middle), give or take [`REHOOK_SLACK_S`].
const REHOOK_AT_S: f64 = 120.0;
const REHOOK_SLACK_S: f64 = 20.0;
/// FCL-15: a chapter this much over its word budget is noted.
const BUDGET_OVER: f64 = 0.25;
/// Words that open a turn in the story: a sentence starting with one re-hooks.
const TURNS: [&str; 8] = [
    "but", "yet", "however", "except", "instead", "until", "still", "unless",
];

pub fn seconds(format: Format) -> (f64, f64) {
    match format {
        Format::Long => (300.0, 480.0),
        Format::Short => (30.0, 58.0),
    }
}

/// The words a script of `format` may have at `speed`.
pub fn word_limits(format: Format, speed: f64) -> (usize, usize) {
    let (low, high) = seconds(format);
    let pace = WORDS_PER_SECOND * speed;
    (
        (low * pace).round() as usize,
        (high * pace).round() as usize,
    )
}

/// One thing a speaker says (GEN-1).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    /// Who says it: a character, or "narrator".
    pub speaker: String,
    pub text: String,
    /// How it is said ("angry", "whispered"), if it matters.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub emotion: String,
}

/// One shot of a scene (GEN-1).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    /// What is seen.
    pub what: String,
    /// Who is in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub characters: Vec<String>,
    /// The camera move ("push in", "pan left"), if any.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub camera: String,
    /// Its length in seconds, if planned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// The shot maker (`faceless` `shots` places it); default the genre's first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub maker: Option<String>,
    /// A graphics shot's template.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    /// What the narrator says: one line by "narrator" (give it or `lines`). Measured numbers
    /// in digits ("40%", "$6.34 billion").
    #[serde(default)]
    pub narration: String,
    /// Lines by speaker, for a genre whose script is lines.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Line>,
    /// The shots, when planned in the script.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<Shot>,
    /// Facts this scene states (ids from the research). Empty only for analysis.
    #[serde(default)]
    pub fact_ids: Vec<String>,
    /// Your own inference, worded as inference. May not state new facts.
    #[serde(default)]
    pub analysis: bool,
    /// Words on screen, adding to the spoken line rather than repeating it.
    #[serde(default)]
    pub on_screen: String,
    /// "Source: <publisher>" when the scene states a specific claim, number or quote.
    #[serde(default)]
    pub source: String,
    /// Long: this scene starts a chapter, called this.
    #[serde(default)]
    pub chapter: String,
    /// With `chapter`: its planned length in seconds (else the video's target, split evenly).
    #[serde(default)]
    pub chapter_seconds: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Script {
    pub title: String,
    /// Other titles considered.
    #[serde(default)]
    pub title_options: Vec<String>,
    /// The facts the title rests on.
    #[serde(default)]
    pub title_fact_ids: Vec<String>,
    /// The hooks considered, before choosing.
    #[serde(default)]
    pub hooks: Vec<String>,
    /// One plain question the video answers (long), or the one idea "X, but Y" (short).
    #[serde(default)]
    pub spine: String,
    /// What the first frame shows, readable with the sound off.
    #[serde(default)]
    pub first_frame: String,
    pub scenes: Vec<Scene>,
    /// Facts deliberately left out, and why.
    #[serde(default)]
    pub left_out: Vec<String>,
}

impl Scene {
    /// Its lines: `lines`, or the narration as one line by the narrator.
    pub fn all_lines(&self) -> Vec<Line> {
        if self.lines.is_empty() && !self.narration.trim().is_empty() {
            vec![Line {
                speaker: NARRATOR.into(),
                text: self.narration.clone(),
                emotion: String::new(),
            }]
        } else {
            self.lines.clone()
        }
    }

    /// Everything said in it, in order: the narration itself for a narrated scene.
    pub fn spoken(&self) -> String {
        if self.lines.is_empty() {
            self.narration.clone()
        } else {
            self.lines
                .iter()
                .map(|l| l.text.trim())
                .collect::<Vec<_>>()
                .join(" ")
        }
    }
}

impl Script {
    /// Who speaks, in order of their first line.
    pub fn speakers(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for line in self.scenes.iter().flat_map(Scene::all_lines) {
            let speaker = line.speaker.trim().to_string();
            if !speaker.is_empty() && !out.contains(&speaker) {
                out.push(speaker);
            }
        }
        out
    }
}

fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        current.push(*c);
        if matches!(c, '.' | '!' | '?') {
            let next = chars.get(i + 1);
            let after = chars.get(i + 2);
            if next.is_none_or(|n| n.is_whitespace())
                && after.is_none_or(|a| {
                    a.is_uppercase() || a.is_ascii_digit() || *a == '"' || *a == '$'
                })
            {
                let s = current.trim().to_string();
                if !s.is_empty() {
                    out.push(s);
                }
                current.clear();
            }
        }
    }
    let rest = current.trim();
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    out
}

fn words(text: &str) -> usize {
    text.split_whitespace().count()
}

fn number_set(text: &str) -> Vec<String> {
    let mut found: Vec<String> = numbers(&normalize(text))
        .into_iter()
        .map(|n| n.replace(',', ""))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The words that carry meaning, cut to a 5-letter stem so "cost" meets "costs".
fn content_stems(text: &str) -> std::collections::BTreeSet<String> {
    const COMMON: [&str; 32] = [
        "about", "after", "again", "being", "could", "does", "doing", "from", "have", "into",
        "just", "more", "much", "only", "over", "some", "than", "that", "their", "them", "then",
        "they", "this", "what", "when", "where", "which", "while", "will", "with", "would", "your",
    ];
    normalize(text)
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 4 && !COMMON.contains(w))
        .map(|w| w.chars().take(5).collect())
        .collect()
}

/// FCL-13: the ending shares no meaning words with the question the opening asks (the spine,
/// else the first question the narration asks), so it may not pay the opening off.
fn payoff_note(script: &Script) -> Option<String> {
    let opening = if script.spine.trim().is_empty() {
        let first = &script.scenes.first()?.spoken();
        sentences(first).into_iter().find(|s| s.ends_with('?'))?
    } else {
        script.spine.trim().to_string()
    };
    let asked = content_stems(&opening);
    if asked.len() < 2 || script.scenes.len() < 2 {
        return None;
    }
    let last = sentences(&script.scenes.last()?.spoken());
    let ending = last[last.len().saturating_sub(2)..].join(" ");
    if content_stems(&ending).is_disjoint(&asked) {
        Some(format!(
            "The ending shares no words with the opening question \"{opening}\": make sure it \
             answers it (the attention review's `payoff`)."
        ))
    } else {
        None
    }
}

/// FCL-15: the story's shape, as far as code can see it, at `speed`. Chapters (scenes with
/// `chapter`; the first chapter runs from the first scene) each open a question within
/// [`CHAPTER_QUESTION_S`] (the first is the opening's, judged by the payoff check) and keep to
/// a word budget; a long video re-hooks near 2:00 and at its middle. Notes only.
fn shape_notes(script: &Script, format: Format, speed: f64) -> Vec<String> {
    let pace = WORDS_PER_SECOND * speed;
    let mut notes = Vec::new();
    // Every sentence with the second it starts at and its scene.
    let mut said = Vec::new();
    let mut at = 0usize;
    for (i, scene) in script.scenes.iter().enumerate() {
        for s in sentences(&scene.spoken()) {
            said.push((at as f64 / pace, i, s.clone()));
            at += words(&s);
        }
    }
    let total = at;
    if format == Format::Long && total > 0 {
        let length = total as f64 / pace;
        let mut marks = vec![("2:00", REHOOK_AT_S)];
        if length / 2.0 - REHOOK_AT_S > REHOOK_SLACK_S * 2.0 {
            marks.push(("the middle", length / 2.0));
        }
        for (name, mark) in marks {
            if mark + REHOOK_SLACK_S > length {
                continue;
            }
            let near: Vec<&(f64, usize, String)> = said
                .iter()
                .filter(|(t, _, _)| (t - mark).abs() <= REHOOK_SLACK_S)
                .collect();
            let rehooks = near.iter().any(|(_, _, s)| {
                let first = s
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase();
                s.trim_end().ends_with('?') || TURNS.contains(&first.as_str())
            });
            if let (false, Some((t, scene, s))) = (rehooks, near.first()) {
                notes.push(format!(
                    "No re-hook near {name} (about {}:{:02}, scene {}, \"{}\"): a new question or a turn from the story there (a sentence asking, or opening with \"but\").",
                    (*t as u64) / 60,
                    (*t as u64) % 60,
                    scene + 1,
                    s.split_whitespace().take(8).collect::<Vec<_>>().join(" ")
                ));
            }
        }
    }
    // Chapters: the scenes each starts at.
    let starts: Vec<usize> = script
        .scenes
        .iter()
        .enumerate()
        .filter(|(i, s)| *i == 0 || !s.chapter.trim().is_empty())
        .map(|(i, _)| i)
        .collect();
    if starts.len() < 2 {
        return notes;
    }
    let (low, high) = word_limits(format, speed);
    let even = (low + high) as f64 / 2.0 / starts.len() as f64;
    for (n, &start) in starts.iter().enumerate() {
        let end = starts.get(n + 1).copied().unwrap_or(script.scenes.len());
        let name = match script.scenes[start].chapter.trim() {
            "" => format!("Chapter {}", n + 1),
            title => format!("Chapter {} (\"{title}\")", n + 1),
        };
        let lines: Vec<&(f64, usize, String)> = said
            .iter()
            .filter(|(_, scene, _)| (start..end).contains(scene))
            .collect();
        if n > 0 {
            let opened = lines.first().map_or(0.0, |l| l.0);
            let asks = lines
                .iter()
                .any(|(t, _, s)| t - opened <= CHAPTER_QUESTION_S && s.trim_end().ends_with('?'));
            if !asks {
                notes.push(format!(
                    "{name} opens no question in its first {CHAPTER_QUESTION_S:.0} s: ask what it answers (or what the last one left open) early."
                ));
            }
        }
        let used: usize = lines.iter().map(|(_, _, s)| words(s)).sum();
        let budget = script.scenes[start]
            .chapter_seconds
            .filter(|s| *s > 0.0)
            .map_or(even, |s| s * pace);
        if used as f64 > budget * (1.0 + BUDGET_OVER) {
            notes.push(format!(
                "{name} has {used} words, {:.0}% over its budget of {:.0} (about {:.0} s at this pace): cut it, or give the time back elsewhere.",
                (used as f64 / budget - 1.0) * 100.0,
                budget,
                budget / pace
            ));
        }
    }
    notes
}

/// What blocks a script (`errors`) and what only asks for a look (`notes`).
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub errors: Vec<String>,
    pub notes: Vec<String>,
    pub words: usize,
    pub estimated_seconds: f64,
}

/// Checks an explainer's script against the research.
pub fn check(script: &Script, dossier: &Dossier, format: Format, speed: f64) -> Check {
    check_in(script, Some(dossier), &Genre::default(), format, speed)
}

/// Checks a script of `genre`'s: against the research (`dossier`) only when its story needs
/// research; its lines against its script kind; its shots against its pace.
pub fn check_in(
    script: &Script,
    dossier: Option<&Dossier>,
    genre: &Genre,
    format: Format,
    speed: f64,
) -> Check {
    let mut errors = Vec::new();
    let mut notes = Vec::new();
    let researched = genre.story.needs_research();
    let empty = Dossier::new("");
    let dossier = dossier.unwrap_or(&empty);
    let facts: std::collections::BTreeMap<&str, &str> = dossier
        .facts
        .iter()
        .map(|f| (f.id.as_str(), f.input.quote.as_str()))
        .collect();
    if script.scenes.is_empty() {
        errors.push("The script has no scenes.".into());
    }
    if script
        .scenes
        .first()
        .is_some_and(|s| s.spoken().trim().is_empty())
    {
        errors.push("The opening scene must have narration.".into());
    }
    for (i, scene) in script.scenes.iter().enumerate() {
        let n = i + 1;
        if !scene.narration.trim().is_empty() && !scene.lines.is_empty() {
            errors.push(format!("Scene {n} has narration and lines: give one."));
        }
        if scene
            .lines
            .iter()
            .any(|l| l.speaker.trim().is_empty() || l.text.trim().is_empty())
        {
            errors.push(format!("Scene {n} has a line with no speaker or no text."));
        }
        if genre.script == ScriptKind::Narrated
            && scene.lines.iter().any(|l| l.speaker.trim() != NARRATOR)
        {
            errors.push(format!(
                "Scene {n} has a line by someone other than the narrator: this genre's script \
                 is narrated."
            ));
        }
        let [low, high] = genre.pace;
        for (k, shot) in scene.shots.iter().enumerate() {
            match shot.seconds {
                Some(s) if s.is_nan() || s <= 0.0 => {
                    errors.push(format!("Scene {n} shot {} has no length.", k + 1))
                }
                Some(s) if s < low || s > high => notes.push(format!(
                    "Scene {n} shot {} is {s} s; this genre's pace is {low} to {high} s a shot.",
                    k + 1
                )),
                _ => {}
            }
            let maker = crate::faceless::shots::maker_name(shot, genre);
            if !genre.shot_makers.iter().any(|m| m == maker) {
                errors.push(format!(
                    "Scene {n} shot {} is made by {maker}; this genre's shots are made by {}.",
                    k + 1,
                    genre.shot_makers.join(", ")
                ));
            }
            if shot.what.trim().is_empty() {
                errors.push(format!(
                    "Scene {n} shot {} says nothing of what is seen.",
                    k + 1
                ));
            }
        }
    }
    if script.first_frame.trim().is_empty() {
        errors.push("Say what the first frame shows (it must make sense on mute).".into());
    }

    // Title.
    let title = script.title.trim();
    let max = if format == Format::Short { 70 } else { 55 };
    let chars = title.chars().count();
    if title.is_empty() || chars > 100 {
        errors.push(format!(
            "The title has {chars} characters: YouTube takes 1 to 100."
        ));
    } else if !(30..=max).contains(&chars) {
        notes.push(format!(
            "The title has {chars} characters; aim for 30 to {max}."
        ));
    }
    if title.matches('!').count() > 1 || title.contains("...") || title.contains('…') {
        notes.push("At most one exclamation mark, at the end; no ellipses.".into());
    }
    let title_ids: Vec<&String> = if script.title_fact_ids.is_empty() {
        script
            .scenes
            .first()
            .map(|s| s.fact_ids.iter().collect())
            .unwrap_or_default()
    } else {
        script.title_fact_ids.iter().collect()
    };
    if !researched {
        // Fiction: nothing to rest on.
    } else if title_ids.is_empty() || title_ids.iter().any(|id| !facts.contains_key(id.as_str())) {
        errors.push("The title must rest on existing facts: give titleFactIds.".into());
    } else {
        let quotes = title_ids
            .iter()
            .filter_map(|id| facts.get(id.as_str()))
            .copied()
            .collect::<Vec<_>>()
            .join(" ");
        let quoted = number_set(&quotes);
        for n in number_set(title) {
            if !quoted.contains(&n) {
                errors.push(format!(
                    "The title says {n}, which is in none of its facts' quotes."
                ));
            }
        }
    }

    // Scenes: evidence.
    let all_quoted: Vec<String> = number_set(
        &dossier
            .facts
            .iter()
            .map(|f| f.input.quote.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    );
    let spelled = regex::Regex::new(
        r"(?i)\b(?:one|two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|\w+teen|twenty|thirty|forty|fifty|sixty|seventy|eighty|ninety|hundred|thousand)[\s-]+(?:hundred|thousand|million|billion|trillion|percent)\b",
    )
    .unwrap();
    let tired = regex::Regex::new(
        r"(?i)here's the thing|the takeaway|let's dive|in conclusion|at the end of the day|buckle up|game.chang|what does this mean|make no mistake|it's worth noting|the bottom line",
    )
    .unwrap();
    let mut said: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, scene) in script.scenes.iter().enumerate() {
        let n = i + 1;
        let spoken = scene.spoken();
        if researched {
            let unknown: Vec<&String> = scene
                .fact_ids
                .iter()
                .filter(|id| !facts.contains_key(id.as_str()))
                .collect();
            if !unknown.is_empty() {
                errors.push(format!(
                    "Scene {n} cites facts that don't exist: {}.",
                    unknown
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            }
            let known: Vec<&str> = scene
                .fact_ids
                .iter()
                .filter_map(|id| facts.get(id.as_str()).copied())
                .collect();
            if known.is_empty() && !scene.analysis {
                errors.push(format!(
                    "Scene {n} cites no fact and isn't marked analysis."
                ));
            }
            let quoted = number_set(&known.join(" "));
            for number in number_set(&spoken) {
                if quoted.contains(&number) {
                    continue;
                }
                // Analysis may use a number any fact has, never a new one.
                if scene.analysis && all_quoted.contains(&number) {
                    continue;
                }
                let holders: Vec<&str> = dossier
                    .facts
                    .iter()
                    .filter(|f| number_set(&f.input.quote).contains(&number))
                    .map(|f| f.id.as_str())
                    .take(5)
                    .collect();
                errors.push(if holders.is_empty() {
                format!("Scene {n} says {number}, which no fact has: cut it.")
            } else {
                format!(
                    "Scene {n} says {number}, which is in none of the quotes it cites. {} {} it: cite one only if it supports this sentence.",
                    holders.join(", "),
                    if holders.len() == 1 { "has" } else { "have" }
                )
            });
            }
            if let Some(m) = spelled.find(&spoken) {
                errors.push(format!(
                    "Scene {n} spells out \"{}\": write it in digits so it can be checked.",
                    m.as_str()
                ));
            }
        }
        // Style: notes, not refusals.
        let ss = sentences(&spoken);
        if n == 1 {
            if let Some(first) = ss.first() {
                if words(first) > MAX_HOOK_WORDS {
                    notes.push(format!(
                        "The first sentence has {} words; keep it to {MAX_HOOK_WORDS}.",
                        words(first)
                    ));
                }
                let lower = first.to_lowercase();
                if [
                    "hey",
                    "hi ",
                    "welcome",
                    "in this video",
                    "imagine",
                    "have you ever",
                ]
                .iter()
                .any(|p| lower.starts_with(p))
                    || first.trim_end().ends_with('?')
                {
                    notes.push(
                        "Don't open with a greeting, \"in this video\", \"imagine\" or a question: open on the news.".into(),
                    );
                }
            }
        }
        let mut run = 0;
        for s in &ss {
            if words(s) > MAX_SENTENCE_WORDS {
                notes.push(format!(
                    "Scene {n} has a {}-word sentence; split it: \"{s}\"",
                    words(s)
                ));
            }
            run = if words(s) <= FRAGMENT_WORDS {
                run + 1
            } else {
                0
            };
            if run == 3 {
                notes.push(format!(
                    "Scene {n} has three fragments in a row, ending \"{s}\": join them."
                ));
            }
            let key: String = s
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric() || c.is_whitespace())
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if words(&key) >= 5 {
                match said.get(&key) {
                    Some(&other) if other != n => errors.push(format!(
                        "Scene {n} repeats a sentence from scene {other}: \"{s}\". Say it once."
                    )),
                    _ => {
                        said.insert(key, n);
                    }
                }
            }
        }
        if let Some(m) = tired.find(&spoken) {
            notes.push(format!(
                "Scene {n} says \"{}\": say it plainly or cut it.",
                m.as_str()
            ));
        }
    }
    if let Some(note) = payoff_note(script) {
        notes.push(note);
    }
    notes.extend(shape_notes(script, format, speed));
    let analysis = script.scenes.iter().filter(|s| s.analysis).count();
    if researched && format == Format::Long && analysis < 2 && !script.scenes.is_empty() {
        notes.push("A long video should have at least two analysis passages.".into());
    }

    // Length.
    let total: usize = script.scenes.iter().map(|s| words(&s.spoken())).sum();
    let (low, high) = word_limits(format, speed);
    let ceiling = if format == Format::Short {
        high as f64
    } else {
        high as f64 * (1.0 + LENGTH_TOLERANCE)
    };
    if (total as f64) < low as f64 * (1.0 - LENGTH_TOLERANCE) || total as f64 > ceiling {
        errors.push(format!(
            "Its narration and lines speak {total} words; a {} video needs {low} to {high} at this pace.{}",
            format.label(),
            if total > high {
                " Cut the longest scenes first."
            } else if format == Format::Long {
                " If the story lacks three real shifts, make it a short instead of stretching it."
            } else {
                ""
            }
        ));
    }
    Check {
        errors,
        notes,
        words: total,
        estimated_seconds: (total as f64 / (WORDS_PER_SECOND * speed) * 10.0).round() / 10.0,
    }
}

/// One review finding.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// `attention`, `coldReader` or `fairness`.
    pub review: String,
    /// The script's exact words.
    pub claim: String,
    /// For fairness: unsupported, overstated, lostLimit, misattributed or misleadingOrder.
    #[serde(default)]
    pub problem: String,
    /// `blocker` holds the video until fixed; `minor` gets one revision.
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub why: String,
    /// The words to use instead.
    #[serde(default)]
    pub change: String,
    /// Fixed in the script since.
    #[serde(default)]
    pub resolved: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    /// The script the reviews read (its hash), so a changed script needs a new review.
    pub script: String,
    pub findings: Vec<Finding>,
    /// The cold reader's answers, to compare with the evidence.
    #[serde(default)]
    pub cold_reader: serde_json::Value,
}

impl Review {
    /// Blockers still open: the video holds until each is fixed in the script.
    pub fn open_blockers(&self) -> Vec<&Finding> {
        self.findings
            .iter()
            .filter(|f| f.severity == "blocker" && !f.resolved)
            .collect()
    }
}

/// A blocker's words still in the script: marking it resolved is refused.
pub fn still_says(script: &Script, finding: &Finding) -> bool {
    let claim = normalize(&finding.claim);
    claim.chars().count() >= 12
        && (script
            .scenes
            .iter()
            .any(|s| normalize(&s.spoken()).contains(&claim))
            || normalize(&script.title).contains(&claim))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceless::evidence::{Fact, FactInput};

    fn dossier() -> Dossier {
        let mut d = Dossier::new("t");
        let fact = |id: &str, quote: &str| Fact {
            id: id.into(),
            input: FactInput {
                statement: "s".into(),
                quote: quote.into(),
                url: "https://a.com".into(),
                kind: None,
                scope: None,
                uncertainty: None,
                counterpoint: None,
                number_context: None,
            },
            domain: "a.com".into(),
            primary: false,
            source_date: None,
        };
        d.facts = vec![
            fact("f1", "Binance said $6.34 billion in assets were affected"),
            fact(
                "f2",
                "the installer reached 1,200 employees in 40 countries",
            ),
        ];
        d
    }

    /// The review certifies the saved file: a script saved before a field was added (the
    /// fixture's had no `chapter`) is still the reviewed one (14 Dec dogfood).
    #[test]
    fn script_hash_is_of_the_saved_file() {
        use sha2::Digest;
        let dir = tempfile::tempdir().unwrap();
        let path = script_path(dir.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let old = r#"{"title": "T", "scenes": [{"narration": "It walks.", "factIds": ["f1"]}]}"#;
        std::fs::write(&path, old).unwrap();
        let hash = script_hash(dir.path());
        let digest = sha2::Sha256::digest(old.as_bytes());
        let expected: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
        assert_eq!(hash, expected);
        // Today's struct writes more fields; the hash must not come from re-saving it.
        let resaved = serde_json::to_vec(&load_script(dir.path()).unwrap()).unwrap();
        assert_ne!(resaved, old.as_bytes());
    }

    fn scene(narration: &str, ids: &[&str], analysis: bool) -> Scene {
        Scene {
            narration: narration.into(),
            fact_ids: ids.iter().map(|s| s.to_string()).collect(),
            analysis,
            ..Default::default()
        }
    }

    fn short(scenes: Vec<Scene>) -> Script {
        Script {
            title: "Binance Says $6.34 Billion Was Hit by One Installer".into(),
            title_fact_ids: vec!["f1".into()],
            first_frame: "A cracked installer box".into(),
            scenes,
            ..Default::default()
        }
    }

    fn padded(text: &str, total: usize) -> String {
        let mut words: Vec<String> = text.split_whitespace().map(str::to_string).collect();
        while words.len() < total {
            words.push("so".into());
        }
        words.join(" ")
    }

    /// GEN-1: narration is one line by the narrator; a narrated genre refuses other speakers;
    /// fiction drops the fact checks but keeps the rest.
    #[test]
    fn narration_is_the_narrators_line_and_fiction_checks_no_facts() {
        let narrated = scene("Binance said $6.34 billion was hit.", &["f1"], false);
        assert_eq!(narrated.all_lines()[0].speaker, NARRATOR);
        assert_eq!(narrated.spoken(), narrated.narration);
        let line = |speaker: &str, text: &str| Line {
            speaker: speaker.into(),
            text: text.into(),
            emotion: String::new(),
        };
        let by_lines = Scene {
            lines: vec![line("Ana", "It costs 9 dollars."), line("Bo", "No way.")],
            ..Default::default()
        };
        assert_eq!(by_lines.spoken(), "It costs 9 dollars. No way.");
        let script = short(vec![narrated.clone(), by_lines.clone()]);
        assert_eq!(script.speakers(), ["narrator", "Ana", "Bo"]);

        // The explainer: other speakers refused, the unsourced 9 refused.
        let explainer = check(&script, &dossier(), Format::Short, 1.2);
        assert!(explainer
            .errors
            .iter()
            .any(|e| e.contains("other than the narrator")));
        assert!(explainer.errors.iter().any(|e| e.contains("says 9")));
        // Fiction with lines: neither, and no fact ids needed; the length still counts.
        let fiction = Genre {
            story: crate::faceless::genre::Story::Fiction,
            script: ScriptKind::Lines,
            ..Genre::default()
        };
        let mut uncited = script.clone();
        uncited.title_fact_ids.clear();
        uncited.scenes.iter_mut().for_each(|s| s.fact_ids.clear());
        uncited.scenes[1].shots = vec![Shot {
            what: "Ana laughs".into(),
            seconds: Some(20.0),
            ..Default::default()
        }];
        let mut unlisted = uncited.clone();
        unlisted.scenes[1].shots[0].maker = Some("stickman".into());
        let refused = check_in(&unlisted, None, &fiction, Format::Short, 1.2);
        assert!(refused.errors.iter().any(
            |e| e.contains("made by stickman; this genre's shots are made by graphics, still")
        ));
        let made_up = check_in(&uncited, None, &fiction, Format::Short, 1.2);
        assert!(
            made_up.errors.iter().all(|e| e.contains("words;")),
            "{:?}",
            made_up.errors
        );
        assert!(made_up.notes.iter().any(|n| n.contains("pace is 5 to 8")));
        // A scene gives narration or lines, never both.
        let mut both = uncited.clone();
        both.scenes[1].narration = "And more.".into();
        let refused = check_in(&both, None, &fiction, Format::Short, 1.2);
        assert!(refused
            .errors
            .iter()
            .any(|e| e.contains("narration and lines")));
    }

    /// FCL-15 acceptance: a chapter that opens no question and runs 40% over its budget gets
    /// both notes; a long video with no turn near 2:00 gets the re-hook note.
    #[test]
    fn a_chapter_with_no_question_over_its_budget_and_a_missing_re_hook_are_noted() {
        // 1.2× speed: 2.916 words a second. Chapter 2 is planned at 60 s (175 words).
        let pace = WORDS_PER_SECOND * DEFAULT_SPEED;
        let mut opening = scene(
            &padded("Binance said one installer hit $6.34 billion.", 300),
            &["f1"],
            false,
        );
        opening.chapter = "The breach".into();
        let mut middle = scene(
            &padded("The installer reached staff in 40 countries.", 245),
            &["f2"],
            false,
        );
        middle.chapter = "How it spread".into();
        middle.chapter_seconds = Some(60.0);
        let mut last = scene(
            &padded("Who pays for it? The answer is not known yet.", 300),
            &[],
            true,
        );
        last.chapter = "Who pays".into();
        let script = short(vec![opening, middle, last]);
        let notes = shape_notes(&script, Format::Long, DEFAULT_SPEED);
        let chapter: Vec<&String> = notes.iter().filter(|n| n.contains("Chapter 2")).collect();
        assert_eq!(chapter.len(), 2, "{notes:#?}");
        assert!(chapter[0].contains("opens no question"), "{}", chapter[0]);
        assert!(
            chapter[1].contains("40% over its budget of 175"),
            "{}",
            chapter[1]
        );
        // Chapter 3 asks at once and keeps to its even share; chapter 1 is the opening's.
        assert!(
            !notes
                .iter()
                .any(|n| n.contains("Chapter 3") || n.contains("Chapter 1")),
            "{notes:#?}"
        );
        // Nothing turns near 2:00 (word 350, inside chapter 2's padding).
        assert!(
            notes.iter().any(|n| n.starts_with("No re-hook near 2:00")),
            "{notes:#?}"
        );
        assert!(350.0 / pace > 100.0 && 350.0 / pace < 140.0);
        // A question there clears it.
        let mut fixed = script.clone();
        let mut words: Vec<String> = fixed.scenes[1]
            .narration
            .split_whitespace()
            .map(str::to_string)
            .collect();
        words[40] = "so. But why did nobody notice?".into();
        words[0] = "How did it spread? The installer reached staff in 40 countries.".into();
        fixed.scenes[1].narration = words.join(" ");
        let notes = shape_notes(&fixed, Format::Long, DEFAULT_SPEED);
        assert!(
            !notes.iter().any(|n| n.contains("re-hook near 2:00")),
            "{notes:#?}"
        );
        assert!(
            !notes.iter().any(|n| n.contains("opens no question")),
            "{notes:#?}"
        );
        // Shorts and scripts without chapters get none of the chapter notes.
        assert!(shape_notes(
            &short(vec![scene("A line.", &[], true)]),
            Format::Short,
            1.2
        )
        .is_empty());
    }

    #[test]
    fn an_ending_that_never_meets_the_opening_question_is_flagged() {
        let mut script = short(vec![
            scene(
                "Why did one installer reach $6.34 billion in assets? Binance says it did.",
                &["f1"],
                false,
            ),
            scene("Then the market moved on. Stay tuned.", &[], true),
        ]);
        let note = payoff_note(&script).expect("the ending says nothing of the question");
        assert!(note.contains("Why did one installer"), "{note}");
        script.scenes[1].narration =
            "Then the market moved on. One installer was enough to put the assets at risk.".into();
        assert_eq!(payoff_note(&script), None);
        // The spine, when written, is the question.
        script.spine = "Who pays for the breach?".into();
        assert!(payoff_note(&script).is_some_and(|n| n.contains("Who pays")));
        script.scenes[1].narration = "In the end the customers pay for the breach.".into();
        assert_eq!(payoff_note(&script), None);
    }

    #[test]
    fn numbers_must_come_from_the_cited_quotes() {
        let d = dossier();
        let script = short(vec![
            scene(
                &padded("Binance says $6.34 billion was affected.", 60),
                &["f1"],
                false,
            ),
            scene(
                &padded("It reached 1,200 staff in 41 countries.", 60),
                &["f2"],
                false,
            ),
            scene(
                &padded("That means about 1,200 people, so it spread fast.", 20),
                &[],
                true,
            ),
        ]);
        let c = check(&script, &d, Format::Short, DEFAULT_SPEED);
        assert_eq!(c.errors.len(), 1, "{:?}", c.errors);
        assert!(c.errors[0].contains("Scene 2 says 41"));
        // A planted number in the title.
        let mut bad = script.clone();
        bad.title = "Binance Says $6.43 Billion Was Hit by One Installer".into();
        assert!(check(&bad, &d, Format::Short, DEFAULT_SPEED)
            .errors
            .iter()
            .any(|e| e.contains("6.43")));
    }

    #[test]
    fn scenes_cite_real_facts_or_are_analysis() {
        let d = dossier();
        let script = short(vec![
            scene(
                &padded("Binance says $6.34 billion was affected.", 70),
                &["f9"],
                false,
            ),
            scene(&padded("Nobody knows who did it.", 70), &[], false),
        ]);
        let c = check(&script, &d, Format::Short, DEFAULT_SPEED);
        assert!(c.errors.iter().any(|e| e.contains("f9")));
        assert!(c.errors.iter().any(|e| e.contains("Scene 2 cites no fact")));
    }

    #[test]
    fn length_follows_the_format_and_the_pace() {
        assert_eq!(word_limits(Format::Short, 1.2), (87, 169));
        assert_eq!(word_limits(Format::Long, 1.2), (875, 1400));
        let d = dossier();
        let script = short(vec![scene(
            "Binance says $6.34 billion was affected.",
            &["f1"],
            false,
        )]);
        let c = check(&script, &d, Format::Short, DEFAULT_SPEED);
        assert!(c.errors.iter().any(|e| e.contains("needs 87 to 169")));
        assert_eq!(c.words, 6);
    }

    #[test]
    fn style_is_noted_not_refused() {
        let d = dossier();
        let script = short(vec![
            scene(
                &padded(
                    "Have you ever wondered why Binance says $6.34 billion was affected? Here's the thing.",
                    100,
                ),
                &["f1"],
                false,
            ),
            scene(&padded("It reached 1,200 staff.", 30), &["f2"], false),
        ]);
        let c = check(&script, &d, Format::Short, DEFAULT_SPEED);
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        assert!(c.notes.iter().any(|n| n.contains("open on the news")));
        assert!(c
            .notes
            .iter()
            .any(|n| n.to_lowercase().contains("here's the thing")));
    }

    #[test]
    fn a_blocker_cannot_be_resolved_while_the_script_still_says_it() {
        let script = short(vec![scene(
            "Binance lost everything to one installer.",
            &["f1"],
            false,
        )]);
        let f = Finding {
            review: "fairness".into(),
            claim: "lost everything to one installer".into(),
            severity: "blocker".into(),
            ..Default::default()
        };
        assert!(still_says(&script, &f));
        let review = Review {
            script: "h".into(),
            findings: vec![f],
            cold_reader: serde_json::Value::Null,
        };
        assert_eq!(review.open_blockers().len(), 1);
    }
}

// ----------------------------------------------------------------------------------- files

pub fn script_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join(super::DIR).join("script.json")
}

pub fn review_path(root: &std::path::Path) -> std::path::PathBuf {
    root.join(super::DIR).join("review.json")
}

pub fn load_script(root: &std::path::Path) -> Option<Script> {
    crate::files::load_json(&script_path(root))
}

pub fn load_review(root: &std::path::Path) -> Option<Review> {
    crate::files::load_json(&review_path(root))
}

/// The saved script, hashed as its file's bytes (as the stages hash files), so a field the
/// app adds later doesn't make every review look like one of another script.
pub fn script_hash(root: &std::path::Path) -> String {
    use sha2::Digest;
    let bytes = std::fs::read(script_path(root)).unwrap_or_default();
    sha2::Sha256::digest(&bytes)
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Checks a script against the production's research and keeps it when nothing blocks it.
/// Returns the check either way.
pub fn write(root: &std::path::Path, script: Script, speed: f64) -> Result<Check, String> {
    let production = super::load(root).ok_or("The open project is not a faceless video")?;
    let dossier = super::evidence::load(root);
    if production.genre.story.needs_research() && dossier.is_none() {
        return Err("Research the story first: there are no checked facts yet".into());
    }
    let check = check_in(
        &script,
        dossier.as_ref(),
        &production.genre,
        production.format,
        speed,
    );
    if check.errors.is_empty() {
        crate::files::save_json(&script_path(root), &script)?;
        super::record_stage(root, "script")?;
    }
    Ok(check)
}

/// Saves the three reviews of the current script. The review stage is done only when no
/// blocker is open.
pub fn save_review(
    root: &std::path::Path,
    findings: Vec<Finding>,
    cold_reader: serde_json::Value,
) -> Result<Review, String> {
    load_script(root).ok_or("Write the script first")?;
    for f in &findings {
        if !["attention", "coldReader", "fairness"].contains(&f.review.as_str()) {
            return Err(format!(
                "A finding's review is attention, coldReader or fairness, not {}",
                f.review
            ));
        }
        if f.claim.trim().is_empty() {
            return Err("Each finding quotes the script's exact words in `claim`".into());
        }
    }
    let review = Review {
        script: script_hash(root),
        findings,
        cold_reader,
    };
    crate::files::save_json(&review_path(root), &review)?;
    if !review.open_blockers().is_empty() {
        super::clear_stage(root, "review")?;
    } else {
        super::record_stage(root, "review")?;
    }
    Ok(review)
}

/// Marks findings fixed. A blocker whose words the script still says stays open.
pub fn resolve(root: &std::path::Path, indexes: &[usize]) -> Result<Review, String> {
    let script = load_script(root).ok_or("Write the script first")?;
    let mut review = load_review(root).ok_or("There is no review yet")?;
    for &i in indexes {
        let finding = review
            .findings
            .get_mut(i)
            .ok_or_else(|| format!("No finding {i}"))?;
        if finding.severity == "blocker" && still_says(&script, finding) {
            return Err(format!(
                "The script still says \"{}\": change it first",
                finding.claim
            ));
        }
        finding.resolved = true;
    }
    review.script = script_hash(root);
    crate::files::save_json(&review_path(root), &review)?;
    if !review.open_blockers().is_empty() {
        super::clear_stage(root, "review")?;
    } else {
        super::record_stage(root, "review")?;
    }
    Ok(review)
}
