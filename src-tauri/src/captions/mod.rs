//! Captions burned into preview and export. The words come from a track's transcript, so
//! captions follow every cut and undo; where they sit and how many words they hold live in the
//! edit document, how they look (colours, outline, box, pop / karaoke / static, the typeface and
//! accent) in the project's style ([`crate::style`], [`CaptionLook`]).
//!
//! Cues are groups of a few kept words in edited time. Each word of a cue is rasterized once
//! into coverage masks, then composed for the moment shown: popping in, lit as it is said, or
//! still ([`CaptionStyle`]). Everything depends on the edited time alone, so the preview and
//! the export draw the same frame.
pub mod fonts;
pub mod pop;

use crate::media::{ColorInfo, PixelFormat, VideoFrame};
use crate::project::layout::parse_hex_rgb;
use crate::timeline::TimelineMapper;
use crate::transcript::{Transcript, WordKind};
pub use fonts::Typeface;
use serde::{Deserialize, Serialize};

pub const FONT_SIZE_PCT_RANGE: (f32, f32) = (2.0, 15.0);
pub const OFFSET_PCT_RANGE: (f32, f32) = (0.0, 45.0);
pub const MAX_WORDS_RANGE: (u32, u32) = (1, 12);
/// A pause this long between words starts a new caption.
const CUE_PAUSE_US: u64 = 700_000;
/// No caption stays up longer than this, however few words it has.
const MAX_CUE_US: u64 = 5_000_000;
/// A caption lingers this long after its last word unless the next one starts sooner.
const LINGER_US: u64 = 400_000;
/// Lines wrap at this fraction of the canvas width.
const MAX_LINE_WIDTH: f32 = 0.86;
const MAX_LINES: usize = 3;
/// How long a word takes to pop in at the look's speed 1.
const POP_US: f32 = 240_000.0;
/// How far a popping word grows past its size before it settles (back-out easing).
const POP_OVERSHOOT: f32 = 1.70158;
/// How bright a word not yet said is in karaoke, as a share of its full opacity.
const UNSAID: f32 = 0.45;
/// The emphasis word's size, as a multiple of the caption's.
pub const EMPHASIS_SIZE_RANGE: (f32, f32) = (1.0, 1.6);
/// A stacked emphasis line's size, as a multiple of the caption's; 1 is no stacking.
pub const STACK_SIZE_RANGE: (f32, f32) = (1.0, 2.2);
/// The outline's width, as a multiple of the usual (a twelfth of the letters' size).
pub const OUTLINE_WIDTH_RANGE: (f32, f32) = (0.5, 3.0);
/// How long the word being said takes to change colour, at either end.
const ACTIVE_FADE_US: f32 = 60_000.0;
/// Where the mouth is in a camera's picture, as a share of its height from the top: a
/// face-centred webcam crop puts the eyes near 0.4.
const MOUTH_AT: f32 = 0.62;
/// How far a rising word starts below its place, as a share of its line, at energy 1.
const RISE_DROP: f32 = 0.45;
/// How blurred a rising word starts, as a share of its line.
const RISE_BLUR: f32 = 0.08;

/// How a caption's words come on screen.
#[derive(
    Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, schemars::JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum CaptionStyle {
    /// Each word pops in as it is said: it grows from a little smaller and fades in.
    Pop,
    /// The whole caption shows at once, dim, and each word lights up as it is said.
    #[default]
    Karaoke,
    /// The whole caption shows at once and stays still.
    Static,
    /// Each word rises into place as it is said, sharpening and fading in, timed by the
    /// style's motion pack.
    Rise,
    /// The whole caption shows at once and the word being said takes the active colour
    /// (GAM-4, "word colour").
    Highlight,
}

impl CaptionStyle {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pop => "pop",
            Self::Karaoke => "karaoke",
            Self::Static => "static",
            Self::Rise => "rise",
            Self::Highlight => "highlight",
        }
    }
}

fn default_position() -> String {
    "bottom".into()
}
fn default_offset_pct() -> f32 {
    8.0
}
fn default_font_size_pct() -> f32 {
    5.5
}
fn default_text_color() -> String {
    "#FFFFFF".into()
}
fn default_true() -> bool {
    true
}
fn default_background_color() -> String {
    "#000000".into()
}
fn default_background_opacity() -> f32 {
    0.55
}
fn default_one() -> f32 {
    1.0
}
fn default_active_color() -> String {
    "#FACC15".into()
}
fn default_max_words() -> u32 {
    6
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CaptionSettings {
    #[serde(default)]
    pub enabled: bool,
    /// Transcript to caption. `None` picks the microphone, then system audio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_id: Option<String>,
    /// `bottom`, `middle`, `top`, or `layout` (over the mouth where the camera fills the
    /// frame, else bottom).
    #[serde(default = "default_position")]
    pub position: String,
    /// Distance from the top or bottom edge, as a percentage of the canvas height.
    #[serde(default = "default_offset_pct")]
    pub offset_pct: f32,
    /// Font size as a percentage of the canvas height.
    #[serde(default = "default_font_size_pct")]
    pub font_size_pct: f32,
    #[serde(default)]
    pub uppercase: bool,
    /// Commas, full stops and colons as said; off, captions show without them (question and
    /// exclamation marks stay) and still break where they were.
    #[serde(default = "default_true")]
    pub punctuation: bool,
    /// Most words shown at once.
    #[serde(default = "default_max_words")]
    pub max_words: u32,
    /// Most lines a caption takes; a longer one is drawn smaller to fit.
    #[serde(default = "default_max_lines")]
    pub max_lines: u32,
    /// A caption stays at least this long, ms (GAM-4): held over the pause after it, or joined
    /// to the next one when that starts sooner. 0 turns it off.
    #[serde(default)]
    pub min_on_screen_ms: u32,
    /// Moved off the camera wherever the layout puts it (GAM-4): beside it, else above or
    /// below it. A camera filling most of the frame is left alone.
    #[serde(default = "default_true")]
    pub clear_camera: bool,
    /// Only the key lines show: the captions with an emphasis word. The rest stay as they are
    /// and come back when this is turned off.
    #[serde(default)]
    pub key_lines_only: bool,
    // How they look: never stored, put on from the project's style as the document is drawn
    // (`style::dress`).
    #[serde(skip, default = "default_text_color")]
    pub text_color: String,
    /// How the words come on screen.
    #[serde(skip)]
    pub style: CaptionStyle,
    /// Draw the emphasis words (picked per caption, kept on the transcript) in the accent.
    #[serde(skip, default = "default_true")]
    pub emphasis: bool,
    /// The emphasis colour; empty takes the style's accent.
    #[serde(skip)]
    pub emphasis_color: String,
    /// The emphasis word's size, a multiple of the caption's (1 to 1.6).
    #[serde(skip, default = "default_one")]
    pub emphasis_size: f32,
    /// A pill in the emphasis colour behind the emphasis word, its letters in the palette's
    /// on-accent colour.
    #[serde(skip)]
    pub emphasis_pill: bool,
    /// The picture behind the words softly blurred and darkened; where the camera fills the
    /// frame, the words are also kept off the face.
    #[serde(skip)]
    pub soft_shade: bool,
    /// Stacked lines of different sizes: above 1, the emphasis words take a line of their own
    /// at this multiple of the caption's size (1 to 2.2), the words around them lines at 1.
    #[serde(skip, default = "default_one")]
    pub stack_size: f32,
    /// The font weight (100 to 900); 0 takes the graphics' title weight.
    #[serde(skip)]
    pub weight: u16,
    /// A dark outline around the letters.
    #[serde(skip, default = "default_true")]
    pub outline: bool,
    /// The outline's width, a multiple of the usual (0.5 to 3).
    #[serde(skip, default = "default_one")]
    pub outline_width: f32,
    /// The colour of the word being said in a highlight caption.
    #[serde(skip, default = "default_active_color")]
    pub active_color: String,
    /// A box behind the text.
    #[serde(skip)]
    pub background: bool,
    #[serde(skip, default = "default_background_color")]
    pub background_color: String,
    #[serde(skip, default = "default_background_opacity")]
    pub background_opacity: f32,
    /// A short's own caption marks, by transcript and word, over the transcript's: put on as
    /// its document is built (`shorts::short_timeline`), never stored here.
    #[serde(skip)]
    pub own_marks: crate::shorts::CaptionMarks,
}

/// One line: easier to read, and what a caption turned on starts with.
fn default_max_lines() -> u32 {
    1
}

impl Default for CaptionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            track_id: None,
            position: default_position(),
            offset_pct: default_offset_pct(),
            font_size_pct: default_font_size_pct(),
            text_color: default_text_color(),
            style: CaptionStyle::default(),
            emphasis: true,
            emphasis_color: String::new(),
            emphasis_size: 1.0,
            emphasis_pill: false,
            soft_shade: false,
            stack_size: 1.0,
            weight: 0,
            outline: true,
            outline_width: 1.0,
            active_color: default_active_color(),
            background: false,
            background_color: default_background_color(),
            background_opacity: default_background_opacity(),
            uppercase: false,
            punctuation: true,
            max_words: default_max_words(),
            max_lines: default_max_lines(),
            min_on_screen_ms: 0,
            clear_camera: true,
            key_lines_only: false,
            own_marks: Default::default(),
        }
    }
}

impl CaptionSettings {
    /// How word `word_id` of `transcript` sits in these captions: a short's own mark, else
    /// the one the video's captions have.
    pub fn mark(&self, transcript: &Transcript, word_id: &str) -> crate::transcript::CaptionMark {
        self.own_marks
            .get(&transcript.track_id)
            .and_then(|marks| marks.get(word_id))
            .copied()
            .unwrap_or_else(|| transcript.caption_mark(word_id))
    }

    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn validate(&self) -> Result<(), String> {
        let check = |name: &str, value: f32, (lo, hi): (f32, f32)| {
            if value.is_finite() && (lo..=hi).contains(&value) {
                Ok(())
            } else {
                Err(format!("{name} must be between {lo} and {hi}"))
            }
        };
        check("Caption size", self.font_size_pct, FONT_SIZE_PCT_RANGE)?;
        check("Caption offset", self.offset_pct, OFFSET_PCT_RANGE)?;
        if !(MAX_WORDS_RANGE.0..=MAX_WORDS_RANGE.1).contains(&self.max_words) {
            return Err(format!(
                "Words per caption must be between {} and {}",
                MAX_WORDS_RANGE.0, MAX_WORDS_RANGE.1
            ));
        }
        if self.min_on_screen_ms > 3_000 {
            return Err("A caption's shortest time on screen is 0 to 3000 ms".into());
        }
        if !(1..=MAX_LINES as u32).contains(&self.max_lines) {
            return Err(format!("A caption takes 1 to {MAX_LINES} lines"));
        }
        if !matches!(
            self.position.as_str(),
            "bottom" | "middle" | "top" | "layout"
        ) {
            return Err("Caption position must be bottom, middle, top or layout".into());
        }
        // A sound's key, `<asset>.<stream>`; that it names a sound of the project is checked
        // where the assets are known.
        if let Some(track) = &self.track_id {
            if track.len() > 160
                || track.contains("..")
                || crate::sequence::StreamRef::parse(track).is_none()
                || !track
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            {
                return Err("Invalid caption track id".into());
            }
        }
        Ok(())
    }
}

/// What captions take from the style beyond their settings: the typeface (the type part's
/// title font at the caption weight), the accent the emphasis words are drawn in (the
/// palette's, in the video's colour set), and how fast and far a word pops (the graphics
/// look's speed and energy).
#[derive(Clone)]
pub struct CaptionLook {
    pub face: Typeface,
    /// The emphasis word's own typeface, when the type part gives marked words one.
    pub marked: Option<Typeface>,
    /// The emphasis colour, `#RRGGBB`.
    pub accent: String,
    /// The letters on the emphasis pill, `#RRGGBB`: the palette's on-accent.
    pub on_accent: String,
    pub weight: u16,
    pop_us: f32,
    /// How long a rising word takes: the motion pack's duration at the look's speed.
    rise_us: f32,
    /// How far it rises, as a multiple of [`RISE_DROP`]: the look's energy.
    rise_energy: f32,
    /// The size a popping word starts at, as a share of its own.
    pop_from: f32,
}

impl CaptionLook {
    /// `settings` as dressed by `style` (its weight and emphasis colour), with `look`'s motion,
    /// in colour set `set`.
    pub fn new(
        settings: &CaptionSettings,
        style: &crate::style::Style,
        look: &crate::graphics::look::Look,
        set: crate::style::parts::ColorSet,
    ) -> Self {
        let kit = style.kit();
        let weight = if settings.weight > 0 {
            settings.weight
        } else {
            look.values(&kit)
                .get("title-weight")
                .and_then(|w| w.trim().parse::<u16>().ok())
                .unwrap_or(700)
        }
        .clamp(fonts::WEIGHT_RANGE.0, fonts::WEIGHT_RANGE.1);
        let set = style.set(set);
        let face = fonts::resolve(&kit, weight);
        let marked = fonts::marked(&kit).map(|font| face.with(font));
        let accent = if !settings.emphasis_color.is_empty() {
            settings.emphasis_color.clone()
        } else {
            // A marked word in a font of its own takes the second accent, as in the graphics.
            let roles = kit.colours.set(set);
            Some(
                if marked.is_some() {
                    &roles.accent_2
                } else {
                    &roles.accent
                }
                .clone(),
            )
            .filter(|a| parse_hex_rgb(a).is_ok())
            .unwrap_or_else(|| crate::graphics::look::ACCENT.into())
        };
        let on_accent = Some(kit.colours.set(set).on_accent.clone())
            .filter(|a| parse_hex_rgb(a).is_ok())
            .unwrap_or_else(|| "#FFFFFF".into());
        Self {
            face,
            marked,
            accent,
            on_accent,
            weight,
            pop_us: POP_US / look.speed.max(0.1),
            rise_us: kit.motion.duration.max(60.0) * 1000.0 / look.speed.max(0.1),
            rise_energy: look.energy.clamp(0.0, 2.0),
            pop_from: (1.0 - 0.15 * look.energy).clamp(0.6, 1.0),
        }
    }

    /// The typeface `text` is drawn in, how much bigger, and how far it leans; `marked` for an
    /// emphasis word. One whose letters the marked font lacks (Greek, in Newsreader) keeps the
    /// caption's own font, slanted, so a word is never drawn in two fonts.
    fn drawn(&self, text: &str, marked: bool) -> (&Typeface, f32, f32) {
        match &self.marked {
            Some(font) if marked && font.borrowed(text).is_empty() => {
                (font, crate::style::parts::MARKED_SIZE, 0.0)
            }
            Some(_) if marked => (&self.face, 1.0, fonts::SLANT),
            _ => (&self.face, 1.0, 0.0),
        }
    }

    /// The look of `document`'s captions, from its style.
    pub fn of(document: &crate::project::revision::EditDocument) -> Self {
        let style = crate::style::of(document);
        let portrait = crate::style::is_portrait(document);
        let mut settings = document.captions.clone();
        crate::style::dress_captions(&mut settings, &style, portrait);
        Self::new(
            &settings,
            &style,
            &style.graphics_for(portrait),
            document.color_set,
        )
    }

    /// The Light style's look, for `settings` as they are.
    pub fn plain(settings: &CaptionSettings) -> Self {
        Self::new(
            settings,
            &crate::style::Style::default(),
            &crate::graphics::look::Look::default(),
            Default::default(),
        )
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CueWord {
    /// The transcript word it shows.
    pub id: String,
    pub text: String,
    pub start_us: u64,
    pub end_us: u64,
    /// Drawn in the accent: the word picked to stand out in its caption.
    pub emphasis: bool,
}

/// One caption on screen, in edited time.
#[derive(Clone, Debug, PartialEq)]
pub struct CaptionCue {
    pub start_us: u64,
    pub end_us: u64,
    pub words: Vec<CueWord>,
    /// What the caption marks and `minOnScreenMs` made of it.
    pub counts: CueCounts,
}

/// How captions were split, joined or hidden: for one caption, or summed over a track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CueCounts {
    /// Captions that start at a break made by hand.
    pub split: u32,
    /// Words kept by hand in the caption before them where it would have broken.
    pub joined: u32,
    /// Short captions joined to the one before them so it stays `minOnScreenMs` on screen.
    pub held: u32,
    /// Heard words hidden from the captions (counted with the caption after them).
    pub hidden: u32,
}

impl CueCounts {
    pub fn is_zero(&self) -> bool {
        *self == Self::default()
    }
}

impl std::ops::AddAssign for CueCounts {
    fn add_assign(&mut self, other: Self) {
        self.split += other.split;
        self.joined += other.joined;
        self.held += other.held;
        self.hidden += other.hidden;
    }
}

impl std::iter::Sum for CueCounts {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        let mut total = Self::default();
        for counts in iter {
            total += counts;
        }
        total
    }
}

fn ends_sentence(text: &str) -> bool {
    // `;` and U+037E are the Greek question mark.
    text.ends_with(['.', '?', '!', '\u{2026}', ';', '\u{37E}'])
}

/// Ends `kept` with `dropped`'s sentence stop when `dropped` ended a sentence and `kept` ends
/// a clause (a comma or colon, replaced). A kept word with no stop is left alone: the cut may
/// have taken the middle of a sentence ("open the [settings. Then click] save").
fn take_sentence_end(kept: &mut String, dropped: &str) {
    let is_stop = |c: char| matches!(c, '.' | '?' | '!' | '\u{2026}' | ';' | '\u{37E}');
    if !ends_sentence(dropped) || !kept.ends_with([',', ':']) {
        return;
    }
    let stop: String = dropped
        .chars()
        .rev()
        .take_while(|&c| is_stop(c))
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let trimmed = kept.trim_end_matches([',', ':']).len();
    kept.truncate(trimmed);
    kept.push_str(&stop);
}

/// `text` with its first letter a capital.
fn capitalized(text: &str) -> String {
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

/// Groups the transcript's kept words into cues. Cut words never appear; a cue breaks at a
/// sentence end, a pause, `max_words`, or after [`MAX_CUE_US`].
pub fn build_cues(
    transcript: &Transcript,
    mapper: &TimelineMapper,
    settings: &CaptionSettings,
) -> Vec<CaptionCue> {
    build_cues_with(transcript, mapper, settings, &[])
}

/// A moment the video's parts make a key line of (AUTO-4): where a myth's claim is said, with
/// its title, or where it is answered.
#[derive(Clone, Debug, PartialEq)]
pub struct KeyMoment {
    /// Edited time.
    pub at_us: u64,
    /// The claim's title: its longest word in the line stands out. None for an answer: the
    /// word said there stands out.
    pub title: Option<String>,
}

/// The key moments of `document`'s myths, in edited time.
pub fn key_moments(document: &crate::project::revision::EditDocument) -> Vec<KeyMoment> {
    let mut moments = Vec::new();
    for part in document
        .parts
        .iter()
        .filter(|p| p.kind == crate::parts::PartKind::Myth)
    {
        if let Some(at_us) = part.said.as_ref().unwrap_or(&part.at).edited(document) {
            moments.push(KeyMoment {
                at_us,
                title: Some(part.title.clone()),
            });
        }
        for answer in &part.answers {
            if let Some(at_us) = answer.at.edited(document) {
                moments.push(KeyMoment { at_us, title: None });
            }
        }
    }
    moments
}

/// A key moment this far before a line's first word still makes it the key line.
const KEY_REACH_US: u64 = 1_000_000;

/// The word of `cue` a key moment gives the emphasis to, if the moment falls in its line.
fn key_word(cue: &CaptionCue, moment: &KeyMoment) -> Option<usize> {
    let first = cue.words.first()?;
    let last = cue.words.last()?;
    if moment.at_us + KEY_REACH_US < first.start_us || moment.at_us >= last.end_us {
        return None;
    }
    match &moment.title {
        Some(title) => {
            let said: Vec<String> = title.split_whitespace().map(bare).collect();
            let in_title = cue
                .words
                .iter()
                .enumerate()
                .filter(|(_, w)| said.contains(&bare(&w.text)))
                .max_by_key(|(n, w)| (bare(&w.text).chars().count(), usize::MAX - n))
                .map(|(n, _)| n);
            Some(in_title.unwrap_or(0))
        }
        None => Some(
            cue.words
                .iter()
                .position(|w| w.end_us > moment.at_us)
                .unwrap_or(0),
        ),
    }
}

/// The lines `keys` make key lines of, each with the word that stands out in it: each moment
/// makes one line, the first that holds it, unless that line has an emphasis word already.
pub fn key_words(cues: &[CaptionCue], keys: &[KeyMoment]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    for key in keys {
        let found = cues
            .iter()
            .enumerate()
            .find_map(|(c, cue)| Some((c, key_word(cue, key)?)));
        if let Some((c, n)) = found {
            let marked = cues[c].words.iter().any(|word| word.emphasis);
            if !marked && !out.iter().any(|&(line, _)| line == c) {
                out.push((c, n));
            }
        }
    }
    out
}

/// [`build_cues`] where the lines holding `keys` are key lines too: with key lines only they
/// show, a line with no emphasis word taking one from the moment ([`key_word`]).
pub fn build_cues_with(
    transcript: &Transcript,
    mapper: &TimelineMapper,
    settings: &CaptionSettings,
    keys: &[KeyMoment],
) -> Vec<CaptionCue> {
    let max_words = settings
        .max_words
        .clamp(MAX_WORDS_RANGE.0, MAX_WORDS_RANGE.1) as usize;
    // In playback order once clips are reordered.
    let mut words: Vec<ShownWord> = Vec::new();
    // Whether the transcript's next word starts a sentence, and whether a sentence's first
    // words were cut or hidden: the first one kept then starts it with a capital ("Um, today"
    // cut to "Today", not "today").
    let mut sentence_start = true;
    let mut capitalize = false;
    // Heard words hidden since the last shown one: counted with the next shown word.
    let mut hidden = 0;
    for word in &transcript.words {
        if word.kind != WordKind::Word || word.text.trim().is_empty() {
            continue;
        }
        let starts = std::mem::replace(&mut sentence_start, ends_sentence(word.text.trim()));
        let mark = settings.mark(transcript, &word.id);
        let span = mapper.edited_span_of(word.source_start_us, word.source_end_us);
        let Some((start_us, end_us)) = span.filter(|_| !mark.hidden) else {
            capitalize |= starts;
            // A dropped word that ended a sentence hands its stop to the word kept before it:
            // "So, so. First" with the second "so." cut reads "So. First", not "So, First".
            if let Some((last, _, _, _)) = words.last_mut() {
                take_sentence_end(&mut last.text, word.text.trim());
            }
            hidden += u32::from(span.is_some());
            continue;
        };
        let text = if settings.uppercase {
            crate::transcript::language::to_caps(word.text.trim())
        } else if std::mem::take(&mut capitalize) && !starts {
            capitalized(word.text.trim())
        } else {
            word.text.trim().to_string()
        };
        // Punctuation given as a word of its own joins the word before ("video" "." → "video.").
        if text.chars().all(|c| !c.is_alphanumeric()) {
            if let Some((last, _, _, _)) = words.last_mut() {
                let last: &mut CueWord = last;
                last.text.push_str(&text);
                continue;
            }
        }
        words.push((
            CueWord {
                id: word.id.clone(),
                text,
                start_us,
                end_us: end_us.max(start_us + 1),
                emphasis: mark.emphasis,
            },
            word.source_start_us,
            word.source_end_us,
            std::mem::take(&mut hidden),
        ));
    }
    words.sort_by_key(|(word, _, _, _)| word.start_us);
    let marks: Vec<crate::transcript::CaptionMark> = words
        .iter()
        .map(|(word, _, _, _)| settings.mark(transcript, &word.id))
        .collect();
    let groups = grouped(&words, &marks, max_words);
    // The same words grouped as if no caption were split or joined by hand: where the two
    // differ is what the hand marks did.
    let unmarked: Vec<_> = marks
        .iter()
        .map(|m| crate::transcript::CaptionMark {
            cue_break: false,
            cue_join: false,
            ..*m
        })
        .collect();
    let mut auto_cue = vec![0; words.len()];
    for (n, group) in grouped(&words, &unmarked, max_words).iter().enumerate() {
        for &i in group {
            auto_cue[i] = n;
        }
    }
    let mut cues: Vec<CaptionCue> = groups
        .iter()
        .map(|group| {
            let mut cue = cue_from(group.iter().map(|&i| words[i].0.clone()).collect());
            let first = group[0];
            // Only the marked words count: lines that moved to fit around them are not
            // splits or joins of their own.
            cue.counts = CueCounts {
                split: u32::from(
                    first > 0 && marks[first].cue_break && auto_cue[first - 1] == auto_cue[first],
                ),
                joined: group
                    .windows(2)
                    .filter(|w| marks[w[1]].cue_join && auto_cue[w[0]] != auto_cue[w[1]])
                    .count() as u32,
                held: 0,
                hidden: group.iter().map(|&i| words[i].3).sum(),
            };
            cue
        })
        .collect();
    // Hidden words after the last caption count with it.
    if let Some(last) = cues.last_mut() {
        last.counts.hidden += hidden;
    }
    let hand_breaks: Vec<bool> = groups.iter().map(|g| marks[g[0]].cue_break).collect();
    cues = held_on_screen(
        cues,
        &hand_breaks,
        u64::from(settings.min_on_screen_ms) * 1_000,
        max_words,
    );
    // After the lines are made, so a key line reads the same with the others gone; it may
    // then stay up into their time.
    if settings.key_lines_only {
        for (c, n) in key_words(&cues, keys) {
            cues[c].words[n].emphasis = true;
        }
        cues.retain(|cue| cue.words.iter().any(|word| word.emphasis));
        for cue in &mut cues {
            let least = cue.start_us + u64::from(settings.min_on_screen_ms) * 1_000;
            cue.end_us = cue.end_us.max(least);
        }
    }
    // Each cue lingers briefly but never overlaps the next one.
    for i in 0..cues.len() {
        let next_start = cues.get(i + 1).map(|c| c.start_us).unwrap_or(u64::MAX);
        let cue = &mut cues[i];
        cue.end_us = (cue.end_us + LINGER_US)
            .min(next_start)
            .max(cue.start_us + 1);
    }
    // Last, since the lines above break and join by them.
    if !settings.punctuation {
        for word in cues.iter_mut().flat_map(|cue| &mut cue.words) {
            word.text = without_stops(&word.text);
        }
    }
    cues
}

/// `text` without the commas, full stops, colons and ellipses around it: "ATM," is "ATM",
/// "3.5" and "bro;" (a Greek question) stay. A word of nothing else is left alone.
fn without_stops(text: &str) -> String {
    let bare = text.trim_matches([',', '.', ':', '\u{2026}', '\u{387}']);
    if bare.is_empty() { text } else { bare }.to_string()
}

/// A shown word: the word, its source start and end, and the heard words hidden before it.
type ShownWord = (CueWord, u64, u64, u32);

/// `words` (in edited order) grouped into captions by `marks` (one per word): a caption always
/// ends at a sentence end, a pause, a hand break or a jump back in the source; between those it
/// breaks where [`chunked`] reads best within `max_words` and [`MAX_CUE_US`].
fn grouped(
    words: &[ShownWord],
    marks: &[crate::transcript::CaptionMark],
    max_words: usize,
) -> Vec<Vec<usize>> {
    // Whether a caption must end before word `i` whatever its length: a user's break, a
    // reordered clip, a sentence end or a pause before it.
    let natural_break = |i: usize| -> bool {
        let Some(prev) = i.checked_sub(1).map(|p| &words[p]) else {
            return true;
        };
        let (word, source_start, _, _) = &words[i];
        let mark = &marks[i];
        mark.cue_break
            || *source_start < prev.2
            || (!mark.cue_join
                && (ends_sentence(&prev.0.text)
                    || (word.start_us.saturating_sub(prev.0.end_us) >= CUE_PAUSE_US
                        && !denies_next(&prev.0.text))))
    };
    let mut groups = Vec::new();
    let mut start = 0;
    for end in 1..=words.len() {
        if end == words.len() || natural_break(end) {
            // A line joined by hand stays one line: its run may hold twice the words.
            let joined = (start + 1..end).any(|i| marks[i].cue_join);
            let most = if joined { max_words * 2 } else { max_words };
            groups.extend(chunked(words, marks, start..end, most));
            start = end;
        }
    }
    groups
}

/// The word with its outer punctuation off, in lower case, for the word lists below.
fn bare(text: &str) -> String {
    text.trim_matches(|c: char| !c.is_alphanumeric())
        .replace('\u{2019}', "'")
        .to_lowercase()
}

/// Words that lean on the word after them: a caption never ends on one when it can help it
/// ("I | got", "the | thing", "a | lot").
const LEANS_ON_NEXT: &[&str] = &[
    "a", "an", "the", "i", "we", "they", "he", "she", "my", "your", "our", "their", "his", "its",
    "to", "of", "i'm", "i'll", "i've", "i'd", "we're", "we'll", "we've", "they're", "you're",
    "you'll", "it's", "that's", "there's", "let's", "don't", "can't", "won't", "didn't", "doesn't",
    "ο", "η", "το", "τα", "οι", "τον", "την", "του", "της", "των", "στο", "στη", "στην", "στον",
    "στα",
];
/// Words that deny what follows: a caption never ends on one, so a line never reads the
/// opposite of what was said (a key line would show "it works" with its "not" left behind).
const DENIES: &[&str] = &[
    "not",
    "no",
    "never",
    "nor",
    "cannot",
    "don't",
    "doesn't",
    "didn't",
    "can't",
    "won't",
    "isn't",
    "aren't",
    "wasn't",
    "weren't",
    "haven't",
    "hasn't",
    "hadn't",
    "wouldn't",
    "shouldn't",
    "couldn't",
    "mustn't",
    "ain't",
    "δεν",
    "δε",
    "ούτε",
    "ουτε",
    "μην",
    "μη",
    "όχι",
    "οχι",
    "ποτέ",
    "ποτε",
    "κανείς",
    "τίποτα",
];

/// `text` denies the word after it and is not the end of a clause ("not," may end a line).
fn denies_next(text: &str) -> bool {
    !ends_sentence(text) && !ends_clause(text) && DENIES.contains(&bare(text).as_str())
}

/// Particles that belong to the verb before them ("set up", "log out").
const PARTICLES: &[&str] = &["up", "out", "off", "down", "back", "away"];
/// Conjunctions and prepositions: a caption breaks well before one.
const JOINERS: &[&str] = &[
    "and",
    "but",
    "or",
    "so",
    "because",
    "then",
    "when",
    "while",
    "if",
    "which",
    "where",
    "until",
    "unless",
    "although",
    "though",
    "since",
    "after",
    "before",
    "in",
    "on",
    "at",
    "for",
    "with",
    "from",
    "into",
    "onto",
    "about",
    "through",
    "by",
    "under",
    "without",
    "between",
    "across",
    "during",
    "within",
    "και",
    "αλλά",
    "αλλα",
    "ή",
    "γιατί",
    "ότι",
    "που",
    "σε",
    "με",
    "για",
    "από",
];
/// Words that start a phrase: a fair place to break.
const STARTS_PHRASE: &[&str] = &[
    "i", "we", "you", "they", "he", "she", "the", "a", "an", "this", "these", "those", "my",
    "your", "our", "their",
];

/// Ends on a comma, colon, semicolon or dash: a pause in the sentence.
fn ends_clause(text: &str) -> bool {
    text.ends_with([',', ':', ';', '\u{2014}', '\u{2013}', '\u{37E}', '\u{387}'])
}

/// Describing words that come before their word ("the green | button"): colours, sizes, order
/// and other common ones. A caption line never ends on one when its word comes next.
const DESCRIBING: &[&str] = &[
    "red",
    "green",
    "blue",
    "yellow",
    "orange",
    "purple",
    "pink",
    "black",
    "white",
    "grey",
    "gray",
    "brown",
    "gold",
    "silver",
    "dark",
    "light",
    "bright",
    "big",
    "small",
    "little",
    "large",
    "huge",
    "tiny",
    "long",
    "short",
    "tall",
    "wide",
    "new",
    "old",
    "first",
    "second",
    "third",
    "last",
    "next",
    "previous",
    "main",
    "whole",
    "full",
    "empty",
    "same",
    "other",
    "another",
    "own",
    "best",
    "better",
    "worst",
    "good",
    "bad",
    "great",
    "nice",
    "quick",
    "simple",
    "easy",
    "hard",
    "free",
    "top",
    "bottom",
    "left",
    "right",
    "upper",
    "lower",
    "middle",
    "final",
    "real",
    "entire",
    "default",
    "blank",
    "hidden",
    "few",
    "many",
    "several",
    "every",
    "each",
    "this",
    "these",
    "those",
    "following",
    "missing",
    "existing",
    "loading",
    "fast",
    "slow",
    "high",
    "low",
    "hot",
    "cold",
    "secret",
    "favorite",
    "favourite",
    "special",
];
/// Words that start or join a phrase rather than end one: never the word a describing word
/// describes ("the last | of", "this | is").
const NOT_DESCRIBED: &[&str] = &[
    "is",
    "are",
    "was",
    "were",
    "be",
    "been",
    "being",
    "am",
    "has",
    "have",
    "had",
    "will",
    "would",
    "can",
    "could",
    "should",
    "may",
    "might",
    "must",
    "do",
    "does",
    "did",
    "it",
    "that",
    "there",
    "here",
    "now",
    "again",
    "too",
    "also",
    "just",
    "really",
    "one",
    "ones",
    "time",
    "είναι",
    "ειναι",
    "έχει",
    "εχει",
    "θα",
    "να",
    "ήταν",
    "ηταν",
    "αυτό",
    "αυτο",
];
/// Determiners: a word right after one that ends like a describing word describes the next.
const DETERMINERS: &[&str] = &[
    "a", "an", "the", "this", "that", "these", "those", "my", "your", "our", "their", "his", "her",
    "its", "each", "every", "any", "some",
];
/// English endings of describing words ("useful", "the selected | file"), read only after a
/// determiner.
const DESCRIBING_ENDINGS: &[&str] = &[
    "ful", "less", "ous", "ive", "able", "ible", "ical", "ic", "ed", "est", "ish",
];
/// Greek articles (with σε joined), and "ένα/μια".
const GREEK_ARTICLES: &[&str] = &[
    "ο",
    "η",
    "το",
    "τα",
    "οι",
    "τον",
    "την",
    "του",
    "της",
    "των",
    "τους",
    "τις",
    "στο",
    "στη",
    "στην",
    "στον",
    "στα",
    "στους",
    "στις",
    "ενα",
    "ενας",
    "μια",
    "μιας",
    "ενος",
];
/// Stems of common Greek describing words, accents off ("πράσινο", "τελευταία").
const GREEK_DESCRIBING: &[&str] = &[
    "πρασιν",
    "κοκκιν",
    "μαυρ",
    "ασπρ",
    "λευκ",
    "κιτριν",
    "μπλε",
    "γκρι",
    "μωβ",
    "ροζ",
    "νε",
    "καινουργι",
    "καινουρι",
    "παλι",
    "μεγαλ",
    "μικρ",
    "πρωτ",
    "δευτερ",
    "τριτ",
    "τελευται",
    "επομεν",
    "προηγουμεν",
    "ιδι",
    "κυρι",
    "καλ",
    "κακ",
    "γρηγορ",
    "απλ",
    "δωρεαν",
    "σωστ",
    "ολοκληρ",
    "αδει",
    "γεματ",
    "κρυφ",
    "ψηλ",
    "χαμηλ",
    "μακρ",
    "κοντ",
    "πλατ",
    "αλλ",
];
/// Greek endings of describing words on their stem: -ικό, -ινο, -τερο, -τατο.
const GREEK_DESCRIBING_ENDINGS: &[&str] = &["ικ", "ιν", "τερ", "τατ"];

/// `text` lower case with its accents off ("Πράσινο" reads "πρασινο").
fn plain(text: &str) -> String {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    bare(text)
        .nfd()
        .filter(|c| !is_combining_mark(*c))
        .collect()
}

/// A Greek word's stem with its case ending off ("πρασινο" is "πρασιν").
fn greek_stem(word: &str) -> &str {
    for ending in [
        "ους", "ος", "ης", "ου", "ων", "ες", "οι", "ας", "η", "ο", "α", "ι", "ε",
    ] {
        if let Some(stem) = word.strip_suffix(ending) {
            if stem.chars().count() >= 2 {
                return stem;
            }
        }
    }
    word
}

/// Whether `word` (after `before`, if any) describes `next`, the word it comes before: "green"
/// in "the green button", "πράσινο" in "το πράσινο κουμπί". Read from word lists and endings,
/// so it errs toward no: a line that could end anywhere still ends at its width.
fn describes_next(before: Option<&str>, word: &str, next: &str) -> bool {
    if ends_sentence(word) || ends_clause(word) {
        return false;
    }
    let (word, next) = (plain(word), plain(next));
    let before = before.map(plain);
    static FUNCTION: std::sync::OnceLock<std::collections::HashSet<String>> =
        std::sync::OnceLock::new();
    let words = FUNCTION.get_or_init(|| {
        [
            JOINERS,
            STARTS_PHRASE,
            LEANS_ON_NEXT,
            DENIES,
            PARTICLES,
            NOT_DESCRIBED,
            GREEK_ARTICLES,
        ]
        .concat()
        .iter()
        .map(|w| plain(w))
        .collect()
    });
    let function = |w: &str| words.contains(w);
    if word.is_empty() || next.is_empty() || function(&next) {
        return false;
    }
    if word.chars().any(|c| ('α'..='ω').contains(&c) || c == 'ς') {
        let stem = greek_stem(&word);
        let after_article = before.is_some_and(|b| GREEK_ARTICLES.contains(&b.as_str()));
        // "μπλε" and "γκρι" never change, so their stem would lose a letter: read them whole.
        return GREEK_DESCRIBING.contains(&stem)
            || ["μπλε", "γκρι"].contains(&word.as_str())
            || (after_article
                && stem.chars().count() >= 4
                && GREEK_DESCRIBING_ENDINGS.iter().any(|e| stem.ends_with(e)));
    }
    if DESCRIBING.contains(&word.as_str()) {
        return true;
    }
    let after_determiner = before.is_some_and(|b| DETERMINERS.contains(&b.as_str()));
    after_determiner
        && word.len() >= 5
        && !function(&word)
        && DESCRIBING_ENDINGS.iter().any(|e| word.ends_with(e))
}

/// Whether a line break between `prev` (after `before`) and `next` parts two words that read
/// as one: a word that leans on the next ("the | thing", "not | fly"), a describing word from
/// its word ("green | button"), a verb from its particle ("set | up") or a name from its number
/// ("GTA | 6").
fn holds_next(before: Option<&str>, prev: &str, next: &str) -> bool {
    if ends_sentence(prev) || ends_clause(prev) {
        return false;
    }
    let (p, n) = (bare(prev), bare(next));
    let numbered = !n.is_empty() && n.chars().all(|c| c.is_ascii_digit());
    LEANS_ON_NEXT.contains(&p.as_str())
        || denies_next(prev)
        || PARTICLES.contains(&n.as_str())
        || numbered
        || describes_next(before, prev, next)
}

/// What a caption break between `prev` and `next` costs, `gap_us` apart: least at a sentence
/// end, then after a comma, then before a conjunction or preposition, then at a pause; more
/// where it would part a word from the one it leans on.
fn break_cost(before: Option<&str>, prev: &str, next: &str, gap_us: u64) -> f32 {
    if ends_sentence(prev) {
        return 0.0;
    }
    if ends_clause(prev) {
        return 0.5;
    }
    let describes = describes_next(before, prev, next);
    let (prev, next) = (bare(prev), bare(next));
    let pause = 4.0 - 2.5 * (gap_us as f32 / CUE_PAUSE_US as f32).min(1.0);
    let place: f32 = if JOINERS.contains(&next.as_str()) {
        1.0
    } else if STARTS_PHRASE.contains(&next.as_str()) {
        2.0
    } else {
        4.0
    };
    let mut cost = place.min(pause);
    // A name keeps its number: "GTA 6", never "GTA | 6".
    let numbered = next.chars().all(|c| c.is_ascii_digit()) && !next.is_empty();
    if LEANS_ON_NEXT.contains(&prev.as_str())
        || PARTICLES.contains(&next.as_str())
        || numbered
        || describes
    {
        cost += 8.0;
    } else if JOINERS.contains(&prev.as_str()) {
        cost += 3.0;
    }
    cost
}

/// The words `run` (with no natural break inside) split into captions of at most `max_words`
/// and [`MAX_CUE_US`] where the breaks cost least ([`break_cost`]), with captions of even
/// length (8 words at 6 a caption are 4 + 4, not 6 + 2), never a last caption of one word and
/// rarely of two. A word joined by hand, or the one after a "not" ([`DENIES`]), never starts a
/// caption.
fn chunked(
    words: &[ShownWord],
    marks: &[crate::transcript::CaptionMark],
    run: std::ops::Range<usize>,
    max_words: usize,
) -> Vec<Vec<usize>> {
    let (base, n) = (run.start, run.len());
    let word = |i: usize| &words[base + i].0;
    let breakable =
        |i: usize| i > 0 && !marks[base + i].cue_join && !denies_next(&word(i - 1).text);
    let max = max_words as f32;
    let chunk_cost = |i: usize, k: usize| -> f32 {
        let len = k - i;
        let short = (max - len as f32).max(0.0) / max;
        let mut cost = 16.0 * short * short;
        if len == 1 && n > 1 {
            cost += if k == n {
                40.0
            } else if ends_clause(&word(i).text) {
                1.0
            } else {
                12.0
            };
        }
        if len == 2 && k == n && n > 2 && max_words >= 4 {
            cost += 5.0;
        }
        cost
    };
    // `best[k]`: the least cost of captions over the first `k` words, and where the last starts.
    let mut best: Vec<Option<(f32, usize)>> = vec![None; n + 1];
    best[0] = Some((0.0, 0));
    for k in 1..=n {
        if k < n && !breakable(k) {
            continue;
        }
        // Whether a break could fall inside words `i..k`.
        let mut inner = false;
        for i in (0..k).rev() {
            if i == 0 || breakable(i) {
                let span = word(k - 1).end_us.saturating_sub(word(i).start_us);
                if (k - i > max_words || span > MAX_CUE_US) && inner {
                    break;
                }
                if let Some((before, _)) = best[i] {
                    let at = if i == 0 {
                        0.0
                    } else {
                        let gap = word(i).start_us.saturating_sub(word(i - 1).end_us);
                        let before = i.checked_sub(2).map(|b| word(b).text.as_str());
                        break_cost(before, &word(i - 1).text, &word(i).text, gap)
                    };
                    let cost = before + at + chunk_cost(i, k);
                    if best[k].is_none_or(|(b, _)| cost < b) {
                        best[k] = Some((cost, i));
                    }
                }
                inner |= i > 0;
            }
        }
    }
    let mut groups = Vec::new();
    let mut k = n;
    while k > 0 {
        let (_, i) = best[k].expect("every word can start a caption run");
        groups.push((base + i..base + k).collect());
        k = i;
    }
    groups.reverse();
    groups
}

/// Cues shorter than `min_us` joined to the next one when it starts before they would have
/// been on screen that long (and the two fit in [`MAX_CUE_US`]), unless that one starts at a
/// break made by hand (`hand_breaks`, one per cue) or the line would pass `max_words` by more
/// than one word; the rest are held by the linger and
/// `min_us` in [`build_cues`].
fn held_on_screen(
    cues: Vec<CaptionCue>,
    hand_breaks: &[bool],
    min_us: u64,
    max_words: usize,
) -> Vec<CaptionCue> {
    if min_us == 0 {
        return cues;
    }
    let mut out: Vec<CaptionCue> = Vec::with_capacity(cues.len());
    for (cue, &hand_break) in cues.into_iter().zip(hand_breaks) {
        if let Some(last) = out.last_mut() {
            let short = cue.start_us.saturating_sub(last.start_us) < min_us;
            let fits = last.words.len() + cue.words.len() <= max_words + 1
                && cue.end_us.saturating_sub(last.start_us) <= MAX_CUE_US;
            if short && !hand_break && fits {
                last.end_us = cue.end_us;
                last.words.extend(cue.words);
                last.counts += cue.counts;
                last.counts.held += 1;
                continue;
            }
        }
        out.push(cue);
    }
    // What is left short is held into the gap after it.
    for i in 0..out.len() {
        let next = out.get(i + 1).map_or(u64::MAX, |c| c.start_us);
        let cue = &mut out[i];
        cue.end_us = cue.end_us.max((cue.start_us + min_us).min(next));
    }
    out
}

/// Caption `(x, y)` of `w` x `h` moved off `camera` (x, y, w, h on the canvas) when it lies
/// over it: centred beside it when there is room, else above it (a low caption) or below it.
/// A camera over most of the frame (camera only, a presenter) is left alone.
pub fn clear_of_camera(
    (x, y): (u32, u32),
    (w, h): (u32, u32),
    (canvas_w, canvas_h): (u32, u32),
    camera: (f32, f32, f32, f32),
) -> (u32, u32) {
    let (cx, cy, cw, ch) = camera;
    let (cw_, ch_) = (canvas_w as f32, canvas_h as f32);
    if cw <= 0.0 || ch <= 0.0 || cw * ch > 0.5 * cw_ * ch_ {
        return (x, y);
    }
    let margin = (ch_ * 0.02).round();
    let over = |x: f32, y: f32| {
        x < cx + cw + margin
            && cx - margin < x + w as f32
            && y < cy + ch + margin
            && cy - margin < y + h as f32
    };
    let (fx, fy) = (x as f32, y as f32);
    if !over(fx, fy) {
        return (x, y);
    }
    // Beside it: the wider side, if the caption fits there.
    let left = cx - margin;
    let right = cw_ - (cx + cw + margin);
    let (band_x, band_w) = if left >= right {
        (0.0, left)
    } else {
        (cx + cw + margin, right)
    };
    if band_w >= w as f32 {
        let nx = band_x + (band_w - w as f32) / 2.0;
        return (nx.round().max(0.0) as u32, y);
    }
    // Above a low camera, below a high one.
    let low = cy + ch / 2.0 > ch_ / 2.0;
    let ny = if low {
        cy - margin - h as f32
    } else {
        cy + ch + margin
    };
    if ny >= 0.0 && ny + h as f32 <= ch_ {
        return (x, ny.round() as u32);
    }
    (x, y)
}

/// A box on the canvas, pixels: x, y, w, h.
type Boxed = (f32, f32, f32, f32);

/// Where a caption of `w` x `h` meant for `(x, y)` goes on a camera that fills the frame, and
/// the part of the picture to shade behind it: never on `face`. Below the face when it fits
/// there, else beside it, else above it.
pub fn off_the_face(
    (x, y): (u32, u32),
    (w, h): (u32, u32),
    (canvas_w, canvas_h): (u32, u32),
    face: Boxed,
) -> ((u32, u32), (u32, u32, u32, u32)) {
    let (cw, ch) = (canvas_w as f32, canvas_h as f32);
    let (wf, hf) = (w as f32, h as f32);
    let gap = ch * 0.025;
    let edge = ch * 0.04;
    let (left, top) = (face.0.max(0.0), face.1.max(0.0));
    let (right, bottom) = ((face.0 + face.2).min(cw), (face.1 + face.3).min(ch));
    let shade = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let (x0, y0) = (x0.max(0.0).round(), y0.max(0.0).round());
        let (x1, y1) = (x1.min(cw).round(), y1.min(ch).round());
        (x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32)
    };
    // Below: as low as it was meant, or just under the chin.
    let low = (y as f32).max(bottom + gap);
    if low + hf <= ch - edge {
        let from = (low - ch * 0.22).max(bottom);
        return ((x, low.round() as u32), shade(0.0, from, cw, ch));
    }
    // Beside: the wider side.
    let (room_left, room_right) = (left - gap - edge, cw - edge - right - gap);
    let (at, room) = if room_left >= room_right {
        (edge, room_left)
    } else {
        (right + gap, room_right)
    };
    if room >= wf {
        let nx = at + (room - wf) / 2.0;
        let ny = (y as f32).min(ch - edge - hf);
        let (from, to) = if room_left >= room_right {
            (0.0, left)
        } else {
            (right, cw)
        };
        return (
            (nx.round() as u32, ny.round() as u32),
            shade(from, ny - ch * 0.25, to, ch),
        );
    }
    let high = (top - gap - hf).max(0.0);
    (
        (x, high.round() as u32),
        shade(0.0, 0.0, cw, (high + hf + ch * 0.1).min(top.max(high + hf))),
    )
}

/// How far in the shade behind the words is at `edited_us`, 0 to 1: it comes and goes over a
/// quarter of a second, and stays while one caption follows another.
pub fn shade_weight(cues: &[CaptionCue], index: usize, edited_us: u64) -> f32 {
    const FADE_US: f32 = 250_000.0;
    const NEXT_US: u64 = 60_000;
    let cue = &cues[index];
    let follows = index > 0 && cues[index - 1].end_us + NEXT_US >= cue.start_us;
    let goes_on = cues
        .get(index + 1)
        .is_some_and(|next| cue.end_us + NEXT_US >= next.start_us);
    let since = edited_us.saturating_sub(cue.start_us) as f32 / FADE_US;
    let until = cue.end_us.saturating_sub(edited_us) as f32 / FADE_US;
    let a = if follows { 1.0 } else { since };
    let b = if goes_on { 1.0 } else { until };
    a.min(b).clamp(0.0, 1.0)
}

fn cue_from(words: Vec<CueWord>) -> CaptionCue {
    CaptionCue {
        start_us: words[0].start_us,
        end_us: words.last().map(|w| w.end_us).unwrap_or(words[0].end_us),
        words,
        counts: CueCounts::default(),
    }
}

/// The cue on screen at `edited_us`, by index.
pub fn cue_at(cues: &[CaptionCue], edited_us: u64) -> Option<usize> {
    let i = cues.partition_point(|c| c.start_us <= edited_us);
    let index = i.checked_sub(1)?;
    (edited_us < cues[index].end_us).then_some(index)
}

/// How one word of a caption is drawn at a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WordState {
    /// 0 is not drawn.
    pub alpha: f32,
    /// Its size as a share of its own, around its middle.
    pub scale: f32,
    /// How much of it, from the left, is lit (karaoke): 0 to 1.
    pub lit: f32,
    /// How far it is from its place, lowered and blurred (rise): 0 in place, 1 the start.
    pub rise: f32,
    /// How much it takes the active colour (highlight): 0 to 1.
    pub active: f32,
}

impl WordState {
    const SHOWN: Self = Self {
        alpha: 1.0,
        scale: 1.0,
        lit: 1.0,
        rise: 0.0,
        active: 0.0,
    };

    /// Rounded, so frames a hair apart compare equal and a still caption is drawn once.
    fn quantized(self) -> Self {
        Self {
            alpha: (self.alpha * 255.0).round() / 255.0,
            scale: (self.scale * 1000.0).round() / 1000.0,
            lit: (self.lit * 1000.0).round() / 1000.0,
            rise: (self.rise * 1000.0).round() / 1000.0,
            active: (self.active * 1000.0).round() / 1000.0,
        }
    }
}

/// Back-out easing: past 1 a little, then settles at 1.
fn back_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + (POP_OVERSHOOT + 1.0) * t * t * t + POP_OVERSHOOT * t * t
}

/// How each word of `cue` is drawn at `edited_us`.
pub fn word_states(
    cue: &CaptionCue,
    style: CaptionStyle,
    look: &CaptionLook,
    edited_us: u64,
) -> Vec<WordState> {
    cue.words
        .iter()
        .map(|word| {
            let since = edited_us as f32 - word.start_us as f32;
            match style {
                CaptionStyle::Static => WordState::SHOWN,
                CaptionStyle::Highlight => {
                    // On while it is said, fading in and out over a few frames.
                    let until = word.end_us as f32 - edited_us as f32;
                    let active = (since / ACTIVE_FADE_US + 1.0)
                        .min(until / ACTIVE_FADE_US + 1.0)
                        .clamp(0.0, 1.0);
                    // Only its colour changes: grown, it would eat the space between words.
                    WordState {
                        active,
                        ..WordState::SHOWN
                    }
                }
                CaptionStyle::Karaoke => WordState {
                    lit: (since / (word.end_us - word.start_us).max(1) as f32).clamp(0.0, 1.0),
                    ..WordState::SHOWN
                },
                CaptionStyle::Pop => {
                    let t = (since / look.pop_us).clamp(0.0, 1.0);
                    WordState {
                        alpha: if since < 0.0 { 0.0 } else { (t * 3.0).min(1.0) },
                        scale: look.pop_from + (1.0 - look.pop_from) * back_out(t),
                        lit: 1.0,
                        rise: 0.0,
                        active: 0.0,
                    }
                }
                CaptionStyle::Rise => {
                    let t = (since / look.rise_us).clamp(0.0, 1.0);
                    // Ease out: quick at first, settling into place.
                    let eased = 1.0 - (1.0 - t).powi(3);
                    WordState {
                        alpha: if since < 0.0 { 0.0 } else { eased.sqrt() },
                        scale: 1.0,
                        lit: 1.0,
                        rise: (1.0 - eased) * look.rise_energy,
                        active: 0.0,
                    }
                }
            }
            .quantized()
        })
        .collect()
}

/// The bundled caption font at its usual weight, for other text the app draws.
pub(crate) fn font() -> &'static fontdue::Font {
    fonts::bundled(700)
}

/// One word drawn once: its text and outline coverage in a box of the cue's.
#[derive(Clone, Debug)]
struct WordRaster {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    fill: Vec<u8>,
    outline: Vec<u8>,
    /// Where its letters start and how wide they are, in its box (for karaoke's wipe).
    ink_x: f32,
    ink_w: f32,
    emphasis: bool,
    /// The pill behind it (an emphasis word with a pill); empty without.
    pill: Vec<u8>,
    /// Its line's height, for how far a rising word drops.
    line_h: f32,
    /// Its line, where it starts on it and the line's whole width: a line shown in part is
    /// centred on the words shown so far.
    line: usize,
    line_x: f32,
    line_w: f32,
}

/// A cue drawn once: each word's coverage and the background box's.
#[derive(Clone, Debug)]
pub struct CueRaster {
    pub width: u32,
    pub height: u32,
    /// The background box's coverage; empty without one.
    boxed: Vec<u8>,
    words: Vec<WordRaster>,
}

struct PlacedWord {
    index: usize,
    x: f32,
    /// Its slot on the line, its pill's padding included.
    width: f32,
    /// Its letters' own width and size.
    ink_w: f32,
    px: f32,
    /// Where its letters start in its slot (after a pill's padding).
    pad: f32,
    line: usize,
}

fn word_width(face: &Typeface, text: &str, px: f32) -> f32 {
    let mut width = 0.0;
    let mut previous: Option<(char, *const fontdue::Font)> = None;
    for ch in text.chars() {
        let font = face.font_for(ch);
        if let Some((prev, prev_font)) = previous {
            if std::ptr::eq(prev_font, font) {
                width += font.horizontal_kern(prev, ch, px).unwrap_or(0.0);
            }
        }
        width += font.metrics(ch, px).advance_width;
        previous = Some((ch, font));
    }
    width
}

/// A cue laid out for a canvas: its text size, where each word goes and the box it takes.
struct CueFit {
    px: f32,
    placed: Vec<PlacedWord>,
    line_widths: Vec<f32>,
    /// Each line's ascent, height and top (from the box's top).
    line_ascents: Vec<f32>,
    line_heights: Vec<f32>,
    line_tops: Vec<f32>,
    outline_px: f32,
    pad_y: f32,
    width: u32,
    height: u32,
}

/// The size `cue` takes on a canvas of `canvas_w` x `canvas_h`, without drawing it.
pub fn cue_size(
    cue: &CaptionCue,
    settings: &CaptionSettings,
    look: &CaptionLook,
    canvas_w: u32,
    canvas_h: u32,
) -> Option<(u32, u32)> {
    fit_cue(cue, settings, look, canvas_w, canvas_h).map(|fit| (fit.width, fit.height))
}

/// The smallest a caption's text gets, of its size, to keep a phrase on one line.
const PHRASE_SHRINK: f32 = 0.85;

/// Whether a line of `lines` (one per word of `texts`) ends on a word holding the next.
fn parts_a_phrase(texts: &[&str], lines: &[usize]) -> bool {
    (1..texts.len()).any(|b| {
        lines[b] != lines[b - 1]
            && holds_next(b.checked_sub(2).map(|i| texts[i]), texts[b - 1], texts[b])
    })
}

/// The line of each word, `widths` wide with `space` between: filled up to `max_line`, at most
/// `max_lines` (the last takes the rest), a new line wherever `forced` says. Then a line that
/// ends on a word holding the next ([`holds_next`]: "the green | button") hands that word, and
/// any holding it, to the next line when that line still fits and keeps a word behind.
fn wrap_lines(
    texts: &[&str],
    widths: &[f32],
    space: f32,
    max_line: f32,
    max_lines: usize,
    forced: impl Fn(usize) -> bool,
) -> Vec<usize> {
    let mut lines = Vec::with_capacity(widths.len());
    let (mut line, mut current) = (0usize, 0.0f32);
    for (index, &width) in widths.iter().enumerate() {
        if current > 0.0
            && line + 1 < max_lines
            && (forced(index) || current + space + width > max_line)
        {
            line += 1;
            current = 0.0;
        }
        current += if current > 0.0 { space + width } else { width };
        lines.push(line);
    }
    let width_of = |lines: &[usize], line: usize, extra: std::ops::Range<usize>| {
        let mut words = extra.map(|i| widths[i]).collect::<Vec<_>>();
        words.extend(
            (0..widths.len())
                .filter(|&i| lines[i] == line)
                .map(|i| widths[i]),
        );
        words.iter().sum::<f32>() + space * words.len().saturating_sub(1) as f32
    };
    for b in 1..widths.len() {
        if lines[b] == lines[b - 1] || forced(b) {
            continue;
        }
        let first = lines.iter().position(|&l| l == lines[b - 1]).unwrap_or(0);
        let mut m = b;
        while m > first + 1
            && !forced(m - 1)
            && holds_next(m.checked_sub(2).map(|i| texts[i]), texts[m - 1], texts[m])
        {
            m -= 1;
        }
        // Stopped on a word that still holds the next: moving would end the line as badly.
        let still_held =
            m < b && holds_next(m.checked_sub(2).map(|i| texts[i]), texts[m - 1], texts[m]);
        if m < b && !still_held && width_of(&lines, lines[b], m..b) <= max_line {
            let to = lines[b];
            lines[m..b].iter_mut().for_each(|l| *l = to);
        }
    }
    lines
}

/// The words of each line `cue` is drawn in, as [`rasterize_cue`] lays them out.
pub fn cue_lines(
    cue: &CaptionCue,
    settings: &CaptionSettings,
    look: &CaptionLook,
    canvas_w: u32,
    canvas_h: u32,
) -> Vec<String> {
    let Some(fit) = fit_cue(cue, settings, look, canvas_w, canvas_h) else {
        return Vec::new();
    };
    let mut lines = vec![Vec::new(); fit.line_widths.len()];
    for placed in &fit.placed {
        lines[placed.line].push(cue.words[placed.index].text.as_str());
    }
    lines.iter().map(|words| words.join(" ")).collect()
}

fn fit_cue(
    cue: &CaptionCue,
    settings: &CaptionSettings,
    look: &CaptionLook,
    canvas_w: u32,
    canvas_h: u32,
) -> Option<CueFit> {
    if cue.words.is_empty() || canvas_w < 16 || canvas_h < 16 {
        return None;
    }
    let face = &look.face;
    let main = face.main();
    let max_line = canvas_w as f32 * MAX_LINE_WIDTH;
    // Stacked: the emphasis words take a line of their own at the stack size.
    let stacked = settings.emphasis
        && settings.stack_size > 1.0
        && cue.words.iter().any(|word| word.emphasis);
    let max_lines = if stacked {
        MAX_LINES
    } else {
        (settings.max_lines as usize).clamp(1, MAX_LINES)
    };
    // An emphasis word may be bigger, and have a pill with room either side.
    let standout = |word: &CueWord| settings.emphasis && word.emphasis;
    let size_of = |word: &CueWord| {
        let own = look.drawn(&word.text, standout(word)).1;
        own * if !standout(word) {
            1.0
        } else if stacked {
            settings
                .stack_size
                .clamp(STACK_SIZE_RANGE.0, STACK_SIZE_RANGE.1)
        } else {
            settings
                .emphasis_size
                .clamp(EMPHASIS_SIZE_RANGE.0, EMPHASIS_SIZE_RANGE.1)
        }
    };
    let pad_of = |word: &CueWord, px: f32| {
        if standout(word) && settings.emphasis_pill {
            px * size_of(word) * 0.28
        } else {
            0.0
        }
    };
    let slot = |word: &CueWord, px: f32| {
        let (font, _, slant) = look.drawn(&word.text, standout(word));
        // A leaning word's last letter reaches past its own width.
        let lean = px * size_of(word) * slant * 0.5;
        word_width(font, &word.text, px * size_of(word)) + lean + 2.0 * pad_of(word, px)
    };
    // Stacked, a line ends where the words change between emphasis and not.
    let breaks_before = |index: usize| {
        stacked && index > 0 && standout(&cue.words[index]) != standout(&cue.words[index - 1])
    };
    let tallest = cue.words.iter().map(size_of).fold(1.0f32, f32::max);
    // Lines the words need at `px`, wrapping greedily.
    let lines_at = |px: f32| {
        let space = main.metrics(' ', px).advance_width;
        let mut lines = 1;
        let mut current = 0.0f32;
        for (index, word) in cue.words.iter().enumerate() {
            let width = slot(word, px);
            if current > 0.0 && (breaks_before(index) || current + space + width > max_line) {
                lines += 1;
                current = width;
            } else {
                current += if current > 0.0 { space + width } else { width };
            }
        }
        lines
    };
    // The lines a stack needs at any size, wrapping aside.
    let runs = 1 + (1..cue.words.len()).filter(|&i| breaks_before(i)).count();
    let limit = max_lines.max(runs.min(MAX_LINES));
    let wanted = (settings.font_size_pct / 100.0 * canvas_h as f32).clamp(6.0, 400.0);
    let mut px = wanted;
    // Too many lines for the limit: smaller text, down to half size.
    while lines_at(px) > limit && px > (wanted * 0.5).max(6.0) {
        px *= 0.92;
    }
    // Wrapped by width at whole phrases; the widths of each line center it later.
    let texts: Vec<&str> = cue.words.iter().map(|word| word.text.as_str()).collect();
    let wrap_at = |px: f32| {
        let space = main.metrics(' ', px).advance_width;
        let widths: Vec<f32> = cue.words.iter().map(|word| slot(word, px)).collect();
        let lines = wrap_lines(&texts, &widths, space, max_line, max_lines, breaks_before);
        (space, widths, lines)
    };
    // A line that still ends on a word holding the next: a little smaller text, down to
    // [`PHRASE_SHRINK`], when that keeps the phrase whole.
    let mut fit = wrap_at(px);
    let mut smaller = px;
    while smaller * 0.96 >= wanted * PHRASE_SHRINK && parts_a_phrase(&texts, &fit.2) {
        smaller *= 0.96;
        let tried = wrap_at(smaller);
        if !parts_a_phrase(&texts, &tried.2) {
            (px, fit) = (smaller, tried);
            break;
        }
    }
    let (space, widths, lines) = fit;
    let mut placed = Vec::with_capacity(cue.words.len());
    let mut line_widths = vec![0.0f32; lines.last().map_or(1, |line| line + 1)];
    for (index, word) in cue.words.iter().enumerate() {
        let (width, line) = (widths[index], lines[index]);
        let current = line_widths[line];
        let x = if current == 0.0 { 0.0 } else { current + space };
        line_widths[line] = x + width;
        let pad = pad_of(word, px);
        placed.push(PlacedWord {
            index,
            x,
            width,
            ink_w: width - 2.0 * pad,
            px: px * size_of(word),
            pad,
            line,
        });
    }
    // A line holds its biggest word: the others sit on the same baseline. Stacked, each line
    // is as tall as its own words; otherwise every line is as tall as the cue's biggest.
    let mut line_ascents = Vec::with_capacity(line_widths.len());
    let mut line_heights = Vec::with_capacity(line_widths.len());
    let mut line_tops = Vec::with_capacity(line_widths.len());
    let mut lines_h = 0.0f32;
    for line in 0..line_widths.len() {
        let scale = if stacked {
            placed
                .iter()
                .filter(|p| p.line == line)
                .map(|p| size_of(&cue.words[p.index]))
                .fold(1.0f32, f32::max)
        } else {
            tallest
        };
        let metrics = main.horizontal_line_metrics(px * scale)?;
        let height = (metrics.ascent - metrics.descent) * 1.12;
        line_ascents.push(metrics.ascent);
        line_tops.push(lines_h);
        line_heights.push(height);
        lines_h += height;
    }
    let line_height = line_heights.iter().cloned().fold(0.0f32, f32::max);
    let text_w = line_widths.iter().cloned().fold(0.0f32, f32::max);
    let outline_px = if settings.outline {
        (px * 0.085).clamp(1.0, 12.0)
            * settings
                .outline_width
                .clamp(OUTLINE_WIDTH_RANGE.0, OUTLINE_WIDTH_RANGE.1)
    } else {
        0.0
    };
    // Room for a popping word to grow past its size, or a rising one to start below it.
    let pop = if settings.style == CaptionStyle::Rise {
        line_height * RISE_DROP * 2.0 + line_height * RISE_BLUR * 2.0
    } else if settings.style == CaptionStyle::Pop {
        let widest = placed.iter().map(|p| p.width).fold(0.0f32, f32::max);
        (widest * 0.04).max(px * 0.1)
    } else {
        0.0
    };
    let pad_x = if settings.background { px * 0.45 } else { 0.0 } + outline_px + 2.0 + pop;
    let pad_y = if settings.background { px * 0.22 } else { 0.0 } + outline_px + 2.0 + pop;
    let width = ((text_w + pad_x * 2.0).ceil() as u32).clamp(1, canvas_w);
    let height = ((lines_h + pad_y * 2.0).ceil() as u32).clamp(1, canvas_h);
    Some(CueFit {
        px,
        placed,
        line_widths,
        line_ascents,
        line_heights,
        line_tops,
        outline_px,
        pad_y,
        width,
        height,
    })
}

/// Lays out and rasterizes `cue` for a canvas of `canvas_w` x `canvas_h`.
pub fn rasterize_cue(
    cue: &CaptionCue,
    settings: &CaptionSettings,
    look: &CaptionLook,
    canvas_w: u32,
    canvas_h: u32,
) -> Option<CueRaster> {
    let CueFit {
        px: cue_px,
        placed,
        line_widths,
        line_ascents,
        line_heights,
        line_tops,
        outline_px,
        pad_y,
        width,
        height,
    } = fit_cue(cue, settings, look, canvas_w, canvas_h)?;
    let mut words = Vec::with_capacity(placed.len());
    for word in &placed {
        let said = &cue.words[word.index];
        let (face, _, slant) = look.drawn(&said.text, settings.emphasis && said.emphasis);
        // Each word's box holds its outline (or its pill) and a little more.
        let margin = outline_px.ceil().max(word.pad.ceil()) + (word.px * slant).ceil() + 2.0;
        let px = word.px;
        let line_w = line_widths[word.line];
        let origin_x = (width as f32 - line_w) / 2.0 + word.x + word.pad;
        let (ascent, line_height) = (line_ascents[word.line], line_heights[word.line]);
        let top = pad_y + line_tops[word.line];
        let box_x = (origin_x - margin).floor();
        let box_y = (top - margin).floor();
        let (bw, bh) = (
            (word.ink_w + margin * 2.0 + 2.0).ceil() as u32,
            (line_height + margin * 2.0 + 2.0).ceil() as u32,
        );
        let ink_x = origin_x - box_x;
        let baseline = top - box_y + ascent;
        let mut fill = vec![0u8; (bw * bh) as usize];
        let mut pen = ink_x;
        let mut previous: Option<(char, *const fontdue::Font)> = None;
        for ch in said.text.chars() {
            let font = face.font_for(ch);
            if let Some((prev, prev_font)) = previous {
                if std::ptr::eq(prev_font, font) {
                    pen += font.horizontal_kern(prev, ch, px).unwrap_or(0.0);
                }
            }
            let (metrics, bitmap) = font.rasterize(ch, px);
            let gx = (pen + metrics.xmin as f32).round() as i64;
            let gy = (baseline - metrics.height as f32 - metrics.ymin as f32).round() as i64;
            for row in 0..metrics.height {
                let y = gy + row as i64;
                if y < 0 || y >= bh as i64 {
                    continue;
                }
                // Leaning, a row moves right by its height over the baseline, between pixels.
                let lean = (baseline - y as f32 - 0.5) * slant;
                let (shift, part) = (lean.floor(), lean - lean.floor());
                let ink = |col: i64| match usize::try_from(col) {
                    Ok(col) if col < metrics.width => bitmap[row * metrics.width + col] as f32,
                    _ => 0.0,
                };
                for col in 0..=metrics.width as i64 {
                    let x = gx + col + shift as i64;
                    if x < 0 || x >= bw as i64 {
                        continue;
                    }
                    let coverage = (ink(col) * (1.0 - part) + ink(col - 1) * part).round() as u8;
                    let i = y as usize * bw as usize + x as usize;
                    if coverage > fill[i] {
                        fill[i] = coverage;
                    }
                }
            }
            pen += metrics.advance_width;
            previous = Some((ch, font));
        }
        let pill = if word.pad > 0.0 {
            pill(
                bw,
                bh,
                ink_x - word.pad,
                top - box_y + line_height * 0.06,
                word.ink_w + 2.0 * word.pad,
                line_height * 0.88,
            )
        } else {
            Vec::new()
        };
        // A word on a pill needs no outline: the pill is its ground.
        let outline = if outline_px > 0.0 && pill.is_empty() {
            dilate(&fill, bw, bh, outline_px)
        } else {
            Vec::new()
        };
        words.push(WordRaster {
            x: box_x as i32,
            y: box_y as i32,
            width: bw,
            height: bh,
            fill,
            outline,
            ink_x,
            ink_w: word.ink_w.max(1.0),
            emphasis: said.emphasis,
            pill,
            line_h: line_height,
            line: word.line,
            line_x: word.x + word.pad,
            line_w,
        });
    }
    let boxed = if settings.background {
        rounded_box(width, height, cue_px * 0.3)
    } else {
        Vec::new()
    };
    Some(CueRaster {
        width,
        height,
        boxed,
        words,
    })
}

/// Coverage in a `width` x `height` box of a pill (fully round ends) at `x`, `y`, `w` x `h`.
fn pill(width: u32, height: u32, x: f32, y: f32, w: f32, h: f32) -> Vec<u8> {
    let inner = rounded_box(w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32, h / 2.0);
    let (iw, ih) = (w.ceil().max(1.0) as u32, h.ceil().max(1.0) as u32);
    let mut out = vec![0u8; (width * height) as usize];
    let (ox, oy) = (x.round() as i64, y.round() as i64);
    for row in 0..ih as i64 {
        for col in 0..iw as i64 {
            let (tx, ty) = (ox + col, oy + row);
            if tx < 0 || ty < 0 || tx >= width as i64 || ty >= height as i64 {
                continue;
            }
            out[(ty * width as i64 + tx) as usize] = inner[(row * iw as i64 + col) as usize];
        }
    }
    out
}

/// Coverage of a rounded box filling `width` x `height`, anti-aliased at the corners.
fn rounded_box(width: u32, height: u32, radius: f32) -> Vec<u8> {
    let (w, h) = (width as f32, height as f32);
    let radius = radius.min(w / 2.0).min(h / 2.0);
    let (half_w, half_h) = (w / 2.0, h / 2.0);
    let mut out = vec![0u8; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let (qx, qy) = (
                (x as f32 + 0.5 - half_w).abs() - (half_w - radius),
                (y as f32 + 0.5 - half_h).abs() - (half_h - radius),
            );
            let outside =
                (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius;
            out[(y * width + x) as usize] = ((0.5 - outside).clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    out
}

/// Coverage grown by `radius` pixels in every direction (a disc), for the outline.
fn dilate(mask: &[u8], width: u32, height: u32, radius: f32) -> Vec<u8> {
    let (w, h) = (width as i64, height as i64);
    let r = radius.ceil() as i64;
    let offsets: Vec<(i64, i64, f32)> = (-r..=r)
        .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
        .filter_map(|(dx, dy)| {
            let distance = ((dx * dx + dy * dy) as f32).sqrt();
            // Soft edge over the last pixel keeps the outline anti-aliased.
            let weight = (radius + 0.5 - distance).clamp(0.0, 1.0);
            (weight > 0.0).then_some((dx, dy, weight))
        })
        .collect();
    let mut out = vec![0u8; mask.len()];
    for y in 0..h {
        for x in 0..w {
            let source = mask[(y * w + x) as usize];
            if source == 0 {
                continue;
            }
            for &(dx, dy, weight) in &offsets {
                let (nx, ny) = (x + dx, y + dy);
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let value = (source as f32 * weight).round() as u8;
                let i = (ny * w + nx) as usize;
                if value > out[i] {
                    out[i] = value;
                }
            }
        }
    }
    out
}

fn over(dst: [f32; 4], src: [f32; 3], alpha: f32) -> [f32; 4] {
    // Straight-alpha "source over destination".
    let out_a = alpha + dst[3] * (1.0 - alpha);
    if out_a <= 0.0 {
        return [0.0; 4];
    }
    let mix = |s: f32, d: f32| (s * alpha + d * dst[3] * (1.0 - alpha)) / out_a;
    [
        mix(src[0], dst[0]),
        mix(src[1], dst[1]),
        mix(src[2], dst[2]),
        out_a,
    ]
}

fn rgb(hex: &str) -> [f32; 3] {
    let [r, g, b] = parse_hex_rgb(hex).unwrap_or([255, 255, 255]);
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

/// Coverage of `mask` (`w` x `h`) at a point, read between pixels.
fn sample(mask: &[u8], w: u32, h: u32, x: f32, y: f32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let at = |xi: f32, yi: f32| -> f32 {
        if xi < 0.0 || yi < 0.0 || xi >= w as f32 || yi >= h as f32 {
            0.0
        } else {
            mask[yi as usize * w as usize + xi as usize] as f32
        }
    };
    if fx == 0.0 && fy == 0.0 {
        return at(x0, y0) / 255.0;
    }
    let top = at(x0, y0) * (1.0 - fx) + at(x0 + 1.0, y0) * fx;
    let bottom = at(x0, y0 + 1.0) * (1.0 - fx) + at(x0 + 1.0, y0 + 1.0) * fx;
    (top * (1.0 - fy) + bottom * fy) / 255.0
}

/// Lays `mask` of `word` over `out` (`width` x `height`), grown by `scale` around its middle;
/// `shade` gives the colour and opacity at a point of the word's own box (its x).
fn paint(
    out: &mut [[f32; 4]],
    width: u32,
    height: u32,
    word: &WordRaster,
    mask: &[u8],
    scale: f32,
    (dx, dy): (f32, f32),
    blur: f32,
    shade: impl Fn(f32) -> ([f32; 3], f32),
) {
    if mask.is_empty() || scale <= 0.01 {
        return;
    }
    let (half_w, half_h) = (word.width as f32 / 2.0, word.height as f32 / 2.0);
    let (cx, cy) = (word.x as f32 + dx + half_w, word.y as f32 + dy + half_h);
    let x0 = ((cx - half_w * scale).floor() as i64).max(0);
    let x1 = ((cx + half_w * scale).ceil() as i64).min(width as i64);
    let y0 = ((cy - (half_h + blur) * scale).floor() as i64).max(0);
    let y1 = ((cy + (half_h + blur) * scale).ceil() as i64).min(height as i64);
    // A blur along its way: the mean of five samples up and down.
    let taps: &[f32] = if blur >= 0.5 {
        &[-1.0, -0.5, 0.0, 0.5, 1.0]
    } else {
        &[0.0]
    };
    for y in y0..y1 {
        let sy = (y as f32 + 0.5 - cy) / scale + half_h - 0.5;
        for x in x0..x1 {
            let sx = (x as f32 + 0.5 - cx) / scale + half_w - 0.5;
            let coverage = taps
                .iter()
                .map(|t| sample(mask, word.width, word.height, sx, sy + t * blur))
                .sum::<f32>()
                / taps.len() as f32;
            if coverage <= 0.0 {
                continue;
            }
            let (color, alpha) = shade(sx);
            let i = y as usize * width as usize + x as usize;
            out[i] = over(out[i], color, coverage * alpha);
        }
    }
}

/// Colors `raster` into a straight-alpha BGRA frame with each word as `states` says.
pub fn colorize(
    raster: &CueRaster,
    settings: &CaptionSettings,
    look: &CaptionLook,
    states: &[WordState],
) -> VideoFrame {
    let (w, h) = (raster.width, raster.height);
    let text = rgb(&settings.text_color);
    let accent = rgb(&look.accent);
    let active_color = rgb(&settings.active_color);
    let on_accent = rgb(&look.on_accent);
    let background = rgb(&settings.background_color);
    let outline_color = [0.0, 0.0, 0.0];
    let mut px = vec![[0.0f32; 4]; (w * h) as usize];
    if !raster.boxed.is_empty() {
        for (p, &c) in px.iter_mut().zip(&raster.boxed) {
            if c > 0 {
                *p = over(
                    *p,
                    background,
                    settings.background_opacity * c as f32 / 255.0,
                );
            }
        }
    }
    let shown = |i: usize| states.get(i).copied().unwrap_or(WordState::SHOWN);
    // A line whose later words are still to come is centred on the words shown so far (as
    // popping captions do), moving by whole pixels so still words stay sharp.
    let mut shown_end: Vec<f32> = Vec::new();
    for (i, word) in raster.words.iter().enumerate() {
        if shown_end.len() <= word.line {
            shown_end.resize(word.line + 1, 0.0);
        }
        if shown(i).alpha > 0.0 {
            shown_end[word.line] = shown_end[word.line].max(word.line_x + word.ink_w);
        }
    }
    let shift = |word: &WordRaster| {
        ((word.line_w - shown_end[word.line]) / 2.0)
            .max(0.0)
            .round()
    };
    // A rising word is lower and softer until it settles.
    let moved = |word: &WordRaster, state: WordState| {
        (
            (shift(word), (state.rise * RISE_DROP * word.line_h).round()),
            state.rise.min(1.0) * RISE_BLUR * word.line_h,
        )
    };
    // Pills, then every outline, go under every word's letters.
    for (i, word) in raster.words.iter().enumerate() {
        let state = shown(i);
        if state.alpha > 0.0 && settings.emphasis {
            let (at, blur) = moved(word, state);
            paint(
                &mut px,
                w,
                h,
                word,
                &word.pill,
                state.scale,
                at,
                blur,
                |_| (accent, state.alpha),
            );
        }
    }
    for (i, word) in raster.words.iter().enumerate() {
        let state = shown(i);
        if state.alpha > 0.0 {
            let (at, blur) = moved(word, state);
            paint(
                &mut px,
                w,
                h,
                word,
                &word.outline,
                state.scale,
                at,
                blur,
                |_| (outline_color, 0.9 * state.alpha),
            );
        }
    }
    for (i, word) in raster.words.iter().enumerate() {
        let state = shown(i);
        if state.alpha <= 0.0 {
            continue;
        }
        let color = if settings.emphasis && word.emphasis && !word.pill.is_empty() {
            on_accent
        } else if settings.emphasis && word.emphasis {
            accent
        } else {
            text
        };
        let color = if state.active > 0.0 {
            let t = state.active;
            [0, 1, 2].map(|c| color[c] + (active_color[c] - color[c]) * t)
        } else {
            color
        };
        let (at, blur) = moved(word, state);
        // Lit up to here, with a soft edge of a pixel and a half. The emphasis word is bright
        // before it is said, so its accent reads on a dark screen.
        let edge = word.ink_x + state.lit * word.ink_w;
        let bright = settings.emphasis && word.emphasis;
        paint(
            &mut px,
            w,
            h,
            word,
            &word.fill,
            state.scale,
            at,
            blur,
            |sx| {
                let lit = if state.lit >= 1.0 || bright {
                    1.0
                } else if state.lit <= 0.0 {
                    0.0
                } else {
                    ((edge - sx) / 1.5 + 0.5).clamp(0.0, 1.0)
                };
                (color, state.alpha * (UNSAID + (1.0 - UNSAID) * lit))
            },
        );
    }
    let mut data = vec![0u8; (w * h * 4) as usize];
    for (p, o) in px.iter().zip(data.chunks_exact_mut(4)) {
        o[0] = (p[2] * 255.0).round() as u8;
        o[1] = (p[1] * 255.0).round() as u8;
        o[2] = (p[0] * 255.0).round() as u8;
        o[3] = (p[3] * 255.0).round() as u8;
    }
    VideoFrame {
        pts_us: 0,
        width: w,
        height: h,
        stride: w * 4,
        format: PixelFormat::Bgra8888,
        color: ColorInfo::rec709_full(),
        data: data.into(),
    }
}

/// A keyboard shortcut badge ("Ctrl + Shift + P") for a canvas, drawn like a caption in a
/// dark rounded box.
pub fn rasterize_badge(keys: &[String], canvas_w: u32, canvas_h: u32) -> Option<VideoFrame> {
    let mut words = Vec::new();
    for (i, key) in keys.iter().enumerate() {
        if i > 0 {
            words.push("+".to_string());
        }
        words.push(key.clone());
    }
    let cue = CaptionCue {
        start_us: 0,
        end_us: 1,
        words: words
            .into_iter()
            .enumerate()
            .map(|(i, text)| CueWord {
                id: i.to_string(),
                text,
                start_us: 0,
                end_us: 1,
                emphasis: false,
            })
            .collect(),
        counts: CueCounts::default(),
    };
    let settings = CaptionSettings {
        enabled: true,
        font_size_pct: 3.4,
        text_color: "#f8fafc".into(),
        style: CaptionStyle::Static,
        outline: false,
        background: true,
        background_color: "#0f172a".into(),
        background_opacity: 0.86,
        max_lines: 1,
        weight: 700,
        ..CaptionSettings::default()
    };
    let look = CaptionLook::plain(&settings);
    // The short side sets the size, so a 9:16 short's badge is as big as a video's.
    let short = canvas_w.min(canvas_h);
    let raster = rasterize_cue(&cue, &settings, &look, canvas_w, short)?;
    Some(colorize(&raster, &settings, &look, &[]))
}

/// The top of a caption `caption_h` high centred over the mouth of a camera at `camera` (x,
/// y, w, h) on the canvas, when the camera fills over half of it (a camera-only layout);
/// `None` otherwise (GAM-4, position `layout`).
pub fn over_mouth(
    caption_h: u32,
    (canvas_w, canvas_h): (u32, u32),
    (_, cy, cw, ch): (f32, f32, f32, f32),
) -> Option<u32> {
    if cw * ch <= canvas_w as f32 * canvas_h as f32 * 0.5 {
        return None;
    }
    let free = canvas_h.saturating_sub(caption_h) as f32;
    let y = cy + ch * MOUTH_AT - caption_h as f32 / 2.0;
    Some(y.clamp(0.0, free).round() as u32)
}

/// Where a caption of `w` x `h` sits on the canvas.
pub fn placement(
    settings: &CaptionSettings,
    canvas_w: u32,
    canvas_h: u32,
    w: u32,
    h: u32,
) -> (u32, u32) {
    let x = canvas_w.saturating_sub(w) / 2;
    let offset = (settings.offset_pct / 100.0 * canvas_h as f32).round() as u32;
    let free = canvas_h.saturating_sub(h);
    let y = match settings.position.as_str() {
        "top" => offset.min(free),
        "middle" => free / 2,
        _ => free.saturating_sub(offset),
    };
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transcript::edit::tests::{mapper, transcript};

    #[test]
    fn the_caption_font_draws_greek() {
        let font = font();
        for c in "αβγδεζηθικλμνξοπρσςτυφχψωάέήίόύώϊϋΐΰΑΩΆΈΉΊΌΎΏ;·".chars()
        {
            assert_ne!(font.lookup_glyph_index(c), 0, "no glyph for {c}");
        }
    }

    #[test]
    fn a_shorts_own_marks_win_over_the_videos_and_leave_them_alone() {
        let mut t = transcript(&[("one", 0, 200), ("two", 250, 450), ("three", 500, 700)]);
        t.set_caption_mark("w-1", |m| m.hidden = true).unwrap();
        let map = mapper(&[(0, 3000)]);
        let mut short = crate::shorts::tests::short(0, 3_000_000);
        // Show "two" in the short and break before "three"; the video's mark stays.
        crate::shorts::set_caption_mark(&mut short, &t, "w-1", |m| m.hidden = false).unwrap();
        crate::shorts::set_caption_mark(&mut short, &t, "w-2", |m| m.cue_break = true).unwrap();
        let settings = CaptionSettings {
            own_marks: short.caption_marks.clone(),
            ..Default::default()
        };
        let texts = |settings: &CaptionSettings| -> Vec<usize> {
            build_cues(&t, &map, settings)
                .iter()
                .map(|c| c.words.len())
                .collect()
        };
        assert_eq!(texts(&settings), [2, 1]);
        assert_eq!(texts(&CaptionSettings::default()), [2]);
        assert!(t.caption_mark("w-1").hidden);
        // Hiding it again in the short matches the video: the short's mark goes.
        crate::shorts::set_caption_mark(&mut short, &t, "w-1", |m| m.hidden = true).unwrap();
        assert_eq!(short.caption_marks[&t.track_id].len(), 1);
        crate::shorts::set_caption_mark(&mut short, &t, "w-2", |m| m.cue_break = false).unwrap();
        assert!(short.caption_marks.is_empty());
        assert!(crate::shorts::set_caption_mark(&mut short, &t, "w-9", |_| {}).is_err());
    }

    #[test]
    fn a_myths_claim_and_answer_are_key_lines_of_their_own() {
        let t = transcript(&[
            ("Can", 0, 100),
            ("you", 150, 250),
            ("fly", 300, 400),
            ("planes?", 450, 600),
            ("Some", 1500, 1600),
            ("filler", 1650, 1750),
            ("here.", 1800, 1900),
            ("Busted.", 3000, 3300),
        ]);
        let settings = CaptionSettings {
            key_lines_only: true,
            ..Default::default()
        };
        let keys = [
            KeyMoment {
                at_us: 0,
                title: Some("Fly planes".into()),
            },
            KeyMoment {
                at_us: 2_950_000,
                title: None,
            },
        ];
        let map = mapper(&[(0, 4000)]);
        let cues = build_cues_with(&t, &map, &settings, &keys);
        let marked: Vec<&str> = cues
            .iter()
            .map(|c| c.words.iter().find(|w| w.emphasis).unwrap().text.as_str())
            .collect();
        // The title's longest word, then the word the answer is said on; the filler stays out.
        assert_eq!(marked, ["planes?", "Busted."]);
        assert!(build_cues(&t, &map, &settings).is_empty());
        // Every line, as the timeline lists them: the same two are the key lines there.
        let every = build_cues(&t, &map, &CaptionSettings::default());
        let keyed: Vec<&str> = key_words(&every, &keys)
            .into_iter()
            .map(|(line, word)| every[line].words[word].text.as_str())
            .collect();
        assert_eq!(keyed, ["planes?", "Busted."]);
        assert_eq!(every.len(), 3, "the filler line is listed too");
    }

    #[test]
    fn a_caption_never_ends_on_a_not() {
        // "not" falls where four words a line would break, and a pause follows it.
        let t = transcript(&[
            ("You", 0, 100),
            ("can", 150, 250),
            ("still", 300, 400),
            ("not", 450, 550),
            ("fly", 1400, 1500),
            ("the", 1550, 1650),
            ("plane.", 1700, 1900),
        ]);
        let settings = CaptionSettings {
            max_words: 4,
            ..Default::default()
        };
        let cues = build_cues(&t, &mapper(&[(0, 3000)]), &settings);
        let lines: Vec<String> = cues
            .iter()
            .map(|c| {
                c.words
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        assert!(lines.iter().all(|l| !l.ends_with("not")), "{lines:?}");
        assert!(lines.iter().any(|l| l.contains("not fly")), "{lines:?}");
        // Greek too, and "not," with a comma may still end a line.
        assert!(denies_next("δεν") && denies_next("Ούτε"));
        assert!(!denies_next("not,") && !denies_next("No."));
    }

    #[test]
    fn a_describing_word_stays_with_its_word() {
        // English and Greek, with the word before it where an ending decides.
        assert!(describes_next(Some("the"), "green", "button"));
        assert!(describes_next(None, "Big", "file"));
        assert!(describes_next(Some("the"), "selected", "file"));
        assert!(describes_next(Some("το"), "πράσινο", "κουμπί"));
        assert!(describes_next(Some("την"), "Τελευταία", "ρύθμιση"));
        assert!(describes_next(Some("το"), "ελληνικό", "μενού"));
        assert!(describes_next(Some("το"), "μπλε", "κουμπί"));
        assert!(describes_next(Some("το"), "γκρι", "πλαίσιο"));
        assert!(!describes_next(None, "πάλι", "κλικ"));
        // A noun before its verb, a word before a function word, a clause end: no.
        assert!(!describes_next(Some("the"), "button", "appears"));
        assert!(!describes_next(Some("I"), "clicked", "save"));
        assert!(!describes_next(Some("the"), "last", "of"));
        assert!(!describes_next(Some("the"), "green,", "then"));
        assert!(!describes_next(Some("το"), "παράθυρο", "ανοίγει"));
        assert!(!describes_next(Some("this"), "is", "it"));
        assert!(holds_next(Some("the"), "green", "button") && holds_next(None, "the", "green"));
        assert!(!holds_next(Some("the"), "button", "to"));
    }

    fn cue_lines(texts: &[&str]) -> Vec<String> {
        let t: Vec<(&str, u64, u64)> = texts
            .iter()
            .enumerate()
            .map(|(i, w)| (*w, i as u64 * 300, i as u64 * 300 + 250))
            .collect();
        let settings = CaptionSettings {
            max_words: 4,
            ..Default::default()
        };
        build_cues(&transcript(&t), &mapper(&[(0, 60_000)]), &settings)
            .iter()
            .map(|c| {
                c.words
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    #[test]
    fn a_caption_never_ends_on_a_describing_word() {
        // At four a caption the width alone would end the first on "green" ("Now click the
        // green | button to open settings").
        let lines = cue_lines(&[
            "Now",
            "click",
            "the",
            "green",
            "button",
            "to",
            "open",
            "settings.",
        ]);
        assert!(lines.iter().all(|l| !l.ends_with("green")), "{lines:?}");
        assert!(
            lines.iter().any(|l| l.contains("green button")),
            "{lines:?}"
        );
        let lines = cue_lines(&[
            "Τώρα",
            "πάτα",
            "το",
            "πράσινο",
            "κουμπί",
            "για",
            "τις",
            "ρυθμίσεις.",
        ]);
        assert!(lines.iter().all(|l| !l.ends_with("πράσινο")), "{lines:?}");
        assert!(
            lines.iter().any(|l| l.contains("πράσινο κουμπί")),
            "{lines:?}"
        );
    }

    #[test]
    fn a_line_inside_a_caption_breaks_at_a_whole_phrase() {
        let wrap = |texts: &[&str], max_line: f32| {
            let widths = vec![10.0; texts.len()];
            let lines = wrap_lines(texts, &widths, 1.0, max_line, 3, |_| false);
            let mut out = vec![String::new(); lines.last().map_or(0, |l| l + 1)];
            for (text, line) in texts.iter().zip(&lines) {
                if !out[*line].is_empty() {
                    out[*line].push(' ');
                }
                out[*line].push_str(text);
            }
            out
        };
        // Four words fit a line: by width alone it would read "Click on the green | button".
        let english = ["Click", "on", "the", "green", "button", "now."];
        assert_eq!(wrap(&english, 43.0), ["Click on", "the green button now."]);
        let greek = ["Πάτα", "αμέσως", "το", "πράσινο", "κουμπί", "εδώ."];
        assert_eq!(
            wrap(&greek, 43.0),
            ["Πάτα αμέσως", "το πράσινο κουμπί εδώ."]
        );
        // No room on the next line: the width wins.
        assert_eq!(wrap(&english, 32.0), ["Click on the", "green button now."]);
        // A line keeps a word, and never moves one only to end on another that holds.
        let tight = ["the", "green", "button"];
        assert_eq!(wrap(&tight, 21.0), ["the green", "button"]);
        // Nothing to hold: the width alone.
        let plain = ["one", "two", "three", "four", "five"];
        assert_eq!(wrap(&plain, 21.0), ["one two", "three four", "five"]);
    }

    #[test]
    fn joining_short_captions_keeps_near_the_word_limit() {
        // Fast speech: every line of four is under 0.9 s, so joins would chain up.
        let words: Vec<(String, u64, u64)> = (0..24)
            .map(|i| (format!("w{i}"), i * 150, i * 150 + 140))
            .collect();
        let words: Vec<(&str, u64, u64)> =
            words.iter().map(|(t, a, b)| (t.as_str(), *a, *b)).collect();
        let settings = CaptionSettings {
            max_words: 4,
            min_on_screen_ms: 900,
            ..Default::default()
        };
        let cues = build_cues(&transcript(&words), &mapper(&[(0, 5000)]), &settings);
        assert_eq!(cues.iter().map(|c| c.words.len()).sum::<usize>(), 24);
        assert!(cues.iter().all(|c| c.words.len() <= 5));
    }

    #[test]
    fn short_captions_stay_long_enough_to_read() {
        // "Go!" then, 0.2 s later, a new sentence: "Go!" would flash for 0.2 s.
        let t = transcript(&[
            ("Go!", 0, 150),
            ("Now", 350, 500),
            ("we", 550, 650),
            ("run.", 700, 900),
            ("Wait.", 3000, 3200),
        ]);
        let map = mapper(&[(0, 5000)]);
        let spans = |min: u32| -> Vec<(u64, u64, usize)> {
            let settings = CaptionSettings {
                min_on_screen_ms: min,
                ..Default::default()
            };
            build_cues(&t, &map, &settings)
                .iter()
                .map(|c| (c.start_us / 1000, c.end_us / 1000, c.words.len()))
                .collect()
        };
        // Off: as before.
        assert_eq!(spans(0)[0], (0, 350, 1));
        // 0.8 s: "Go!" joins the next line; the lone "Wait." is held 0.8 s.
        let held = spans(800);
        assert_eq!(held[0].2, 4, "{held:?}");
        assert_eq!(held[1].0, 3000);
        assert!(held[1].1 >= 3800, "{held:?}");
        assert!(CaptionSettings {
            min_on_screen_ms: 4000,
            ..Default::default()
        }
        .validate()
        .is_err());
    }

    #[test]
    fn key_lines_only_shows_the_lines_with_an_emphasis_word_and_off_brings_all_back() {
        let mut t = transcript(&[
            ("We", 0, 200),
            ("try.", 250, 450),
            ("Not", 500, 600),
            ("true.", 650, 700),
            ("Next", 750, 950),
            ("one.", 1000, 1200),
            ("Wow!", 4000, 4200),
        ]);
        let map = mapper(&[(0, 5000)]);
        let all = CaptionSettings::default();
        assert!(!all.key_lines_only);
        let key = CaptionSettings {
            key_lines_only: true,
            min_on_screen_ms: 0,
            ..all.clone()
        };
        let texts = |t: &Transcript, map: &TimelineMapper, settings: &CaptionSettings| {
            build_cues(t, map, settings)
                .iter()
                .map(|c| {
                    let words: Vec<_> = c.words.iter().map(|w| w.text.as_str()).collect();
                    words.join(" ")
                })
                .collect::<Vec<_>>()
        };
        let every = ["We try.", "Not true.", "Next one.", "Wow!"];
        assert!(texts(&t, &map, &key).is_empty());
        t.set_caption_mark("w-3", |m| m.emphasis = true).unwrap();
        t.set_caption_mark("w-6", |m| m.emphasis = true).unwrap();
        assert_eq!(texts(&t, &map, &key), ["Not true.", "Wow!"]);
        assert_eq!(texts(&t, &map, &all), every);
        // It stays up past where the next, unshown line starts.
        assert_eq!(build_cues(&t, &map, &all)[1].end_us, 750_000);
        assert_eq!(build_cues(&t, &map, &key)[0].end_us, 700_000 + LINGER_US);
        let held = CaptionSettings {
            min_on_screen_ms: 700,
            max_words: 2,
            ..key.clone()
        };
        let cue = &build_cues(&t, &map, &held)[0];
        assert!(cue.end_us - cue.start_us >= 700_000, "{cue:?}");
        // A cut before it moves the line and keeps its mark.
        let cut = mapper(&[(500, 5000)]);
        assert_eq!(texts(&t, &cut, &key), ["Not true.", "Wow!"]);
        assert_eq!(build_cues(&t, &cut, &key)[0].start_us, 0);
        // Its mark taken off, the line goes; the setting off, every line is back.
        t.set_caption_mark("w-3", |m| m.emphasis = false).unwrap();
        assert_eq!(texts(&t, &map, &key), ["Wow!"]);
        assert_eq!(texts(&t, &map, &all), every);
        // Saved with the project; off when a project does not say.
        let saved = serde_json::to_value(&key).unwrap();
        assert_eq!(saved["keyLinesOnly"], true);
        let bare: CaptionSettings = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(!bare.key_lines_only);
    }

    #[test]
    fn key_lines_only_reads_each_recordings_own_marks() {
        // Recordings repeat word ids: only the marked one's line shows.
        let first = transcript(&[("Same", 0, 200), ("words.", 250, 450)]);
        let mut second = first.clone();
        second.track_id = "other.mic".into();
        second
            .set_caption_mark("w-0", |m| m.emphasis = true)
            .unwrap();
        let map = mapper(&[(0, 1000)]);
        let mut key = CaptionSettings {
            key_lines_only: true,
            ..Default::default()
        };
        assert!(build_cues(&first, &map, &key).is_empty());
        assert_eq!(build_cues(&second, &map, &key).len(), 1);
        // A short's own mark wins over the recording's.
        key.own_marks.insert(
            second.track_id.clone(),
            [("w-0".to_string(), Default::default())].into(),
        );
        assert!(build_cues(&second, &map, &key).is_empty());
    }

    #[test]
    fn a_line_joined_by_hand_stays_one_line_past_the_word_limit() {
        // "Then press Export" | "to make the video." (seven words, six a line); joined by
        // hand at "to", they show as one line, not re-split elsewhere.
        let mut t = transcript(&[
            ("Then", 0, 200),
            ("press", 300, 500),
            ("Export", 600, 900),
            ("to", 1000, 1100),
            ("make", 1200, 1400),
            ("the", 1500, 1600),
            ("video.", 1700, 2000),
        ]);
        let map = mapper(&[(0, 5000)]);
        let settings = CaptionSettings::default();
        assert!(build_cues(&t, &map, &settings).len() > 1);
        t.set_caption_mark("w-3", |m| m.cue_join = true).unwrap();
        let cues = build_cues(&t, &map, &settings);
        assert_eq!(cues.len(), 1, "{cues:?}");
        assert_eq!(cues[0].counts.joined, 1);
    }

    #[test]
    fn lines_that_move_to_fit_a_hand_split_are_not_counted_as_splits() {
        // Twelve words in one sentence make two lines of six; a break by hand at the fourth
        // word moves the lines after it too, but only the marked break counts.
        let words: Vec<(&str, u64, u64)> = [
            "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
            "eleven", "twelve.",
        ]
        .iter()
        .enumerate()
        .map(|(i, w)| (*w, i as u64 * 300, i as u64 * 300 + 200))
        .collect();
        let mut t = transcript(&words);
        let map = mapper(&[(0, 5000)]);
        let settings = CaptionSettings::default();
        let before = build_cues(&t, &map, &settings);
        t.set_caption_mark("w-3", |m| m.cue_break = true).unwrap();
        let after = build_cues(&t, &map, &settings);
        assert!(after.len() > before.len(), "{after:?}");
        let total = after.iter().map(|c| c.counts).sum::<CueCounts>();
        assert_eq!((total.split, total.joined), (1, 0));
    }

    #[test]
    fn captions_count_hand_splits_joins_hidden_words_and_held_lines() {
        let mut t = transcript(&[
            ("Go!", 0, 150),
            ("Now", 350, 500),
            ("we", 550, 650),
            ("run.", 700, 900),
            ("Then", 3000, 3200),
            ("um", 3250, 3400),
            ("we", 3450, 3600),
            ("stop.", 3650, 3900),
            ("And", 3950, 4100),
            ("rest.", 4150, 4400),
            ("Bye.", 4700, 4900),
            ("Gone", 8000, 8200),
        ]);
        t.set_caption_mark("w-5", |m| m.hidden = true).unwrap();
        // A new line at "we" 0.45 s after "Then": too soon for 0.8 s, but made by hand.
        t.set_caption_mark("w-6", |m| m.cue_break = true).unwrap();
        // "And" stays with "stop." over the sentence end.
        t.set_caption_mark("w-8", |m| m.cue_join = true).unwrap();
        // Hidden after the last line, and hidden but cut (never heard).
        t.set_caption_mark("w-10", |m| m.hidden = true).unwrap();
        t.set_caption_mark("w-11", |m| m.hidden = true).unwrap();
        let map = mapper(&[(0, 5000)]);
        let cues = |min: u32| {
            let settings = CaptionSettings {
                min_on_screen_ms: min,
                ..Default::default()
            };
            build_cues(&t, &map, &settings)
        };
        let texts = |cues: &[CaptionCue]| -> Vec<String> {
            cues.iter()
                .map(|c| {
                    c.words
                        .iter()
                        .map(|w| w.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect()
        };
        let off = cues(0);
        assert_eq!(
            texts(&off),
            ["Go!", "Now we run.", "Then", "we stop. And rest."]
        );
        let total = |cues: &[CaptionCue]| cues.iter().map(|c| c.counts).sum::<CueCounts>();
        let by_hand = CueCounts {
            split: 1,
            joined: 1,
            held: 0,
            hidden: 2,
        };
        assert_eq!(total(&off), by_hand);
        // "um" counts with the line after it, "Bye." with the last.
        assert_eq!(off[3].counts, by_hand);
        // 0.8 s: "Go!" joins the next line (one held); the hand break before "we" stays.
        let held = cues(800);
        assert_eq!(
            texts(&held),
            ["Go! Now we run.", "Then", "we stop. And rest."]
        );
        assert_eq!(held[0].counts.held, 1);
        assert_eq!(total(&held), CueCounts { held: 1, ..by_hand });
    }

    #[test]
    fn captions_move_off_the_camera() {
        let canvas = (1920, 1080);
        let caption = (800, 80);
        // A bubble bottom right, a low caption over it: it moves left of the bubble.
        let at = (560, 900);
        let bubble = (1500.0, 760.0, 380.0, 280.0);
        let (x, y) = clear_of_camera(at, caption, canvas, bubble);
        assert_eq!(y, 900);
        assert!(x + 800 <= 1500, "{x}");
        // A wide camera strip along the bottom: the caption goes above it.
        let strip = (0.0, 860.0, 1920.0, 220.0);
        let (x, y) = clear_of_camera(at, caption, canvas, strip);
        assert_eq!(x, 560);
        assert!(y + 80 <= 860, "{y}");
        // Clear already, or a camera filling the frame: left where it was.
        assert_eq!(
            clear_of_camera((560, 100), caption, canvas, bubble),
            (560, 100)
        );
        assert_eq!(
            clear_of_camera(at, caption, canvas, (0.0, 0.0, 1920.0, 1080.0)),
            at
        );
    }

    /// Dogfood 19 Dec (Greek): "Ε, λοιπόν, λοιπόν. Πρώτα" with "Ε," and the second
    /// "λοιπόν." cut read "Λοιπόν, Πρώτα".
    #[test]
    fn a_cut_sentence_end_moves_to_the_word_kept_before_it() {
        let t = transcript(&[
            ("Ε,", 0, 100),
            ("λοιπόν,", 150, 300),
            ("λοιπόν.", 350, 500),
            ("Πρώτα", 600, 700),
            ("πατάμε", 750, 900),
            ("open", 1000, 1100),
            ("the", 1150, 1200),
            ("settings.", 1250, 1400),
            ("Then", 1450, 1500),
            ("save.", 1550, 1700),
            ("Τι;", 1750, 1800),
        ]);
        // "Ε,", the second "λοιπόν." and "settings. Then" are cut.
        let map = mapper(&[(150, 300), (600, 1200), (1550, 1800)]);
        let settings = CaptionSettings {
            max_words: 8,
            ..Default::default()
        };
        let words: Vec<String> = build_cues(&t, &map, &settings)
            .iter()
            .flat_map(|c| c.words.iter().map(|w| w.text.clone()))
            .collect();
        // A kept word with no stop before a cut mid-sentence stays as it was.
        assert_eq!(
            words,
            ["Λοιπόν.", "Πρώτα", "πατάμε", "open", "the", "Save.", "Τι;"]
        );
        let mut kept = String::from("so:");
        take_sentence_end(&mut kept, "um?!");
        assert_eq!(kept, "so?!");
    }

    /// Dogfood 30 Nov: "Um, today I ..." with "Um," cut showed "today I ...".
    #[test]
    fn a_sentence_whose_first_words_are_cut_starts_with_a_capital() {
        let t = transcript(&[
            ("Um,", 0, 200),
            ("today", 300, 500),
            ("we", 550, 700),
            ("start.", 750, 900),
            ("Uh,", 1000, 1100),
            ("so,", 1150, 1250),
            ("so", 1300, 1400),
            ("next", 1450, 1600),
            ("and,", 1650, 1800),
            ("um,", 1850, 1950),
            ("then", 2000, 2100),
            ("éna.", 2150, 2300),
        ]);
        // "Um,", "Uh, so," and the "um," mid-sentence are cut.
        let map = mapper(&[(300, 1000), (1300, 1850), (1950, 2300)]);
        let settings = CaptionSettings {
            max_words: 8,
            ..Default::default()
        };
        let words = |settings: &CaptionSettings| -> Vec<String> {
            build_cues(&t, &map, settings)
                .iter()
                .flat_map(|c| c.words.iter().map(|w| w.text.clone()))
                .collect()
        };
        assert_eq!(
            words(&settings),
            ["Today", "we", "start.", "So", "next", "and,", "then", "éna."]
        );
        // Hiding a sentence's first word does the same; the transcript keeps its text.
        let mut t2 = t.clone();
        t2.set_caption_mark("w-6", |m| m.hidden = true).unwrap();
        let cues = build_cues(&t2, &map, &settings);
        assert_eq!(
            cues.iter().flat_map(|c| &c.words).nth(3).unwrap().text,
            "Next"
        );
        assert_eq!(t2.words[1].text, "today");
        assert_eq!(capitalized("\"éna"), "\"Éna");
    }

    #[test]
    fn caption_track_edits_split_merge_hide_retext_and_retime() {
        // Times in ms: "one two three four" in 1 s, then a pause and "five".
        let mut t = transcript(&[
            ("one", 0, 200),
            ("two", 250, 450),
            ("three", 500, 700),
            ("four", 750, 950),
            ("five", 2000, 2200),
        ]);
        let map = mapper(&[(0, 3000)]);
        let settings = CaptionSettings::default();
        let texts = |t: &Transcript| -> Vec<String> {
            build_cues(t, &map, &settings)
                .iter()
                .map(|c| {
                    c.words
                        .iter()
                        .map(|w| w.text.clone())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .collect()
        };
        assert_eq!(texts(&t), ["one two three four", "five"]);

        // Split before "three"; merge "five" back over the pause.
        t.set_caption_mark("w-2", |m| m.cue_break = true).unwrap();
        t.set_caption_mark("w-4", |m| m.cue_join = true).unwrap();
        assert_eq!(texts(&t), ["one two", "three four five"]);
        // Hide "two": still heard, not shown.
        t.set_caption_mark("w-1", |m| m.hidden = true).unwrap();
        assert_eq!(texts(&t), ["one", "three four five"]);
        t.set_caption_mark("w-1", |m| m.hidden = false).unwrap();
        assert!(
            !t.caption_marks.contains_key("w-1"),
            "an all-off mark is dropped"
        );
        // Emphasis reaches the cue's word.
        t.set_caption_mark("w-3", |m| m.emphasis = true).unwrap();
        let cues = build_cues(&t, &map, &settings);
        assert!(cues[1].words[1].emphasis && !cues[1].words[0].emphasis);

        // Same word count keeps the timing; a different count shares the old span.
        t.replace_words(&["w-0".into(), "w-1".into()], "One, two")
            .unwrap();
        assert_eq!(texts(&t)[0], "One, two");
        t.replace_words(&["w-0".into(), "w-1".into()], "Hello there everyone")
            .unwrap();
        assert_eq!(texts(&t)[0], "Hello there everyone");
        let words: Vec<_> = t
            .words
            .iter()
            .take(3)
            .map(|w| (w.source_start_us, w.source_end_us))
            .collect();
        assert_eq!(words.first().unwrap().0, 0);
        assert_eq!(words.last().unwrap().1, 450_000);
        t.validate().unwrap();

        // Retime "five" later; it cannot jump back over "four".
        let five = t.words.last().unwrap().id.clone();
        t.retime_words(&[five.clone()], 2_400_000, 2_800_000)
            .unwrap();
        assert_eq!(
            (
                t.words.last().unwrap().source_start_us,
                t.words.last().unwrap().source_end_us
            ),
            (2_400_000, 2_800_000)
        );
        assert!(t.retime_words(&[five], 100_000, 300_000).is_err());
    }

    #[test]
    fn defaults_validate_and_bad_values_fail() {
        CaptionSettings::default().validate().unwrap();
        let bad = CaptionSettings {
            font_size_pct: 40.0,
            ..Default::default()
        };
        assert!(bad.validate().is_err());
        for bad_key in ["../x", "a..b", "nodot", ".sound0", "a.", "a/b.sound0"] {
            let bad = CaptionSettings {
                track_id: Some(bad_key.into()),
                ..Default::default()
            };
            assert!(bad.validate().is_err(), "{bad_key}");
        }
        // Sounds are named `<asset>.<stream>`, as the captions inspector sends them.
        CaptionSettings {
            track_id: Some("rec-1.mic_0".into()),
            ..Default::default()
        }
        .validate()
        .unwrap();
        // How they look is the style's, never stored with them.
        let stored = serde_json::to_value(CaptionSettings::default()).unwrap();
        assert!(stored.get("style").is_none() && stored.get("textColor").is_none());
    }

    #[test]
    fn reordered_clips_give_sorted_cues_that_never_span_the_jump() {
        let t = transcript(&[
            ("early", 0, 300),
            ("words", 350, 600),
            ("late", 1000, 1300),
            ("words", 1350, 1600),
        ]);
        // Source 1000-2000 plays first, then 0-1000.
        let m = mapper(&[(1000, 2000), (0, 1000)]);
        let cues = build_cues(&t, &m, &CaptionSettings::default());
        assert!(cues.windows(2).all(|w| w[0].start_us < w[1].start_us));
        let texts: Vec<Vec<&str>> = cues
            .iter()
            .map(|c| c.words.iter().map(|w| w.text.as_str()).collect())
            .collect();
        assert_eq!(texts, vec![vec!["late", "words"], vec!["early", "words"]]);
        assert_eq!(cue_at(&cues, 100_000), Some(0));
        assert_eq!(cue_at(&cues, 1_100_000), Some(1));
    }

    #[test]
    fn cues_break_on_sentences_pauses_and_word_count() {
        let t = transcript(&[
            ("Hello", 0, 300),
            ("there.", 350, 600),
            ("This", 700, 900),
            ("is", 950, 1000),
            ("a", 1050, 1100),
            ("test", 1150, 1400),
            // long pause
            ("Again", 3000, 3300),
        ]);
        let settings = CaptionSettings {
            max_words: 3,
            ..Default::default()
        };
        let cues = build_cues(&t, &mapper(&[(0, 4000)]), &settings);
        let texts: Vec<Vec<&str>> = cues
            .iter()
            .map(|c| c.words.iter().map(|w| w.text.as_str()).collect())
            .collect();
        assert_eq!(
            texts,
            vec![
                vec!["Hello", "there."],
                // "test" alone before the pause would flash by: "a" goes with it.
                vec!["This", "is"],
                vec!["a", "test"],
                vec!["Again"]
            ]
        );
        // Lingering stops where the next cue starts.
        assert_eq!(cues[0].end_us, 700_000);
        assert_eq!(cues[2].end_us, 1_800_000);
    }

    #[test]
    fn a_sentence_never_ends_on_a_caption_of_one_word() {
        let words: Vec<(&str, u64, u64)> =
            "Here is one export tip you need. Then press Export and you are done"
                .split(' ')
                .enumerate()
                .map(|(i, w)| (w, i as u64 * 200, i as u64 * 200 + 150))
                .collect();
        let t = transcript(&words);
        let cues = build_cues(&t, &mapper(&[(0, 4000)]), &CaptionSettings::default());
        let texts: Vec<String> = cues
            .iter()
            .map(|c| {
                c.words
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect();
        assert_eq!(
            texts,
            [
                "Here is one",
                "export tip you need.",
                "Then press Export",
                "and you are done"
            ]
        );
        // With no sentence end, 12 words fill two captions.
        let t = transcript(
            &words[..6]
                .iter()
                .chain(&words[8..])
                .copied()
                .collect::<Vec<_>>(),
        );
        let cues = build_cues(&t, &mapper(&[(0, 4000)]), &CaptionSettings::default());
        let lengths: Vec<usize> = cues.iter().map(|c| c.words.len()).collect();
        assert_eq!(lengths, [6, 6]);
    }

    #[test]
    fn captions_drop_commas_and_stops_but_break_where_they_were() {
        assert_eq!(without_stops("ATM,"), "ATM");
        assert_eq!(without_stops("3.5"), "3.5");
        assert_eq!(
            without_stops("\u{3b1}\u{3c5}\u{3c4}\u{3cc};"),
            "\u{3b1}\u{3c5}\u{3c4}\u{3cc};"
        );
        assert_eq!(without_stops("..."), "...");
        assert_eq!(without_stops("What?"), "What?");
    }

    #[test]
    fn a_name_keeps_its_number() {
        let lines = lines_of("if you play GTA 6 and shoot it", 3);
        assert!(lines.iter().any(|l| l.contains("GTA 6")), "{lines:?}");
    }

    /// Captions of `text` said a word every 0.2 s, with `max_words` a caption.
    fn lines_of(text: &str, max_words: u32) -> Vec<String> {
        let words: Vec<(&str, u64, u64)> = text
            .split(' ')
            .enumerate()
            .map(|(i, w)| (w, i as u64 * 200, i as u64 * 200 + 150))
            .collect();
        let settings = CaptionSettings {
            max_words,
            ..Default::default()
        };
        build_cues(&transcript(&words), &mapper(&[(0, 20_000)]), &settings)
            .iter()
            .map(|c| {
                c.words
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    /// Dogfood: "set | up", "Okay, I | got him." and a two-word tail.
    #[test]
    fn captions_break_where_they_read_well() {
        // A verb keeps its particle.
        assert_eq!(
            lines_of("Then I think we should set up the project.", 6),
            ["Then I think", "we should set up the project."]
        );
        // After the comma, not after "I".
        assert_eq!(lines_of("Okay, I got him.", 3), ["Okay,", "I got him."]);
        // Before the conjunction, not "you | are".
        assert_eq!(
            lines_of("Then press Export and you are done.", 6),
            ["Then press Export", "and you are done."]
        );
        // An article stays with its noun.
        assert_eq!(
            lines_of("It saves a lot of time.", 4),
            ["It saves", "a lot of time."]
        );
        assert_eq!(
            lines_of("Now click the thing on the left.", 4),
            ["Now click the thing", "on the left."]
        );
    }

    #[test]
    fn the_last_captions_of_a_sentence_are_balanced() {
        // 8 words at 6 a caption: 4 + 4, not 6 + 2.
        assert_eq!(
            lines_of("We can now open this new project folder.", 6),
            ["We can now open", "this new project folder."]
        );
        // 14 words at 6: three captions of 4 to 6, none of one or two, and "big panel" and
        // "small buttons" kept whole over an even 5 + 4 + 5.
        let lines = lines_of(
            "Here we have one big panel full of small buttons that nobody ever uses.",
            6,
        );
        assert_eq!(
            lines,
            [
                "Here we have one big panel",
                "full of small buttons",
                "that nobody ever uses."
            ]
        );
        // Fits in one: never split.
        assert_eq!(lines_of("Okay, so I got him.", 6), ["Okay, so I got him."]);
    }

    #[test]
    fn a_greek_question_mark_ends_a_caption() {
        let t = transcript(&[("Τι", 0, 200), ("κάνεις;", 250, 600), ("Καλά", 700, 900)]);
        let cues = build_cues(&t, &mapper(&[(0, 2000)]), &CaptionSettings::default());
        assert_eq!(cues.len(), 2);
    }

    #[test]
    fn cut_words_leave_the_captions_and_times_follow_the_edit() {
        let t = transcript(&[("one", 0, 400), ("um", 500, 700), ("two", 800, 1200)]);
        // "um" cut: source 450-750 removed.
        let cues = build_cues(
            &t,
            &mapper(&[(0, 450), (750, 2000)]),
            &CaptionSettings::default(),
        );
        assert_eq!(cues.len(), 1);
        let words: Vec<_> = cues[0].words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(words, vec!["one", "two"]);
        assert_eq!(cues[0].words[1].start_us, 500_000);
        assert_eq!(cue_at(&cues, 600_000), Some(0));
        assert_eq!(cue_at(&cues, 5_000_000), None);
    }

    /// Opaque pixels of `frame` close to `rgb`.
    fn count(frame: &VideoFrame, rgb: [u8; 3]) -> usize {
        frame
            .data
            .chunks_exact(4)
            .filter(|p| {
                p[3] == 255
                    && (p[2] as i32 - rgb[0] as i32).abs() < 40
                    && (p[1] as i32 - rgb[1] as i32).abs() < 40
                    && (p[0] as i32 - rgb[2] as i32).abs() < 40
            })
            .count()
    }

    #[test]
    fn the_emphasis_word_takes_the_accent_and_the_outline_stays_dark() {
        let mut t = transcript(&[("Hi", 0, 300), ("you", 350, 600)]);
        t.set_caption_mark("w-1", |m| m.emphasis = true).unwrap();
        let settings = CaptionSettings {
            text_color: "#00FF00".into(),
            emphasis_color: "#FF0000".into(),
            style: CaptionStyle::Static,
            ..Default::default()
        };
        let cues = build_cues(&t, &mapper(&[(0, 1000)]), &settings);
        let look = CaptionLook::plain(&settings);
        let raster = rasterize_cue(&cues[0], &settings, &look, 1280, 720).unwrap();
        assert!(raster.width > 40 && raster.height > 20);
        let states = word_states(&cues[0], settings.style, &look, 0);
        let frame = colorize(&raster, &settings, &look, &states);
        assert!(count(&frame, [255, 0, 0]) > 50, "the emphasis word is red");
        assert!(count(&frame, [0, 255, 0]) > 50, "the other is green");
        let pixels: Vec<&[u8]> = frame.data.chunks_exact(4).collect();
        assert!(pixels
            .iter()
            .any(|p| p[3] > 100 && p[0] < 10 && p[1] < 10 && p[2] < 10));
        // Corners stay transparent without a background box.
        assert_eq!(pixels[0][3], 0);
        let (x, y) = placement(&settings, 1280, 720, raster.width, raster.height);
        assert!(y + raster.height <= 720 && y > 360);
        assert_eq!(x, (1280 - raster.width) / 2);
        // Emphasis off: both words in the text colour.
        let plain = CaptionSettings {
            emphasis: false,
            ..settings.clone()
        };
        let frame = colorize(&raster, &plain, &look, &states);
        assert_eq!(count(&frame, [255, 0, 0]), 0);
        // Without its own colour, the emphasis is the style's accent.
        let style = crate::style::store::load(crate::style::WORKBENCH).unwrap();
        let light = style.roles(Default::default()).accent;
        let look = CaptionLook::new(
            &CaptionSettings::default(),
            &style,
            &Default::default(),
            Default::default(),
        );
        assert_eq!(look.accent, light);
        let dark = CaptionLook::new(
            &CaptionSettings::default(),
            &style,
            &Default::default(),
            crate::style::parts::ColorSet::Dark,
        );
        assert_eq!(
            dark.accent,
            style.roles(crate::style::parts::ColorSet::Dark).accent
        );
        assert_ne!(dark.accent, light);
    }

    /// Afterglow: the key word is the slanted serif in the paler accent. Newsreader has no
    /// Greek letters, so a Greek word leans in the caption's own font, never in two fonts.
    #[test]
    fn a_marked_word_is_slanted_and_a_greek_one_keeps_the_captions_font() {
        let style = crate::style::store::load(crate::style::AFTERGLOW).unwrap();
        let settings = CaptionSettings {
            style: CaptionStyle::Static,
            outline: false,
            ..Default::default()
        };
        let look = CaptionLook::new(
            &settings,
            &style,
            &Default::default(),
            crate::style::parts::ColorSet::Light,
        );
        assert_eq!(look.accent, "#8FE9DD", "dark, whatever the project wears");
        let (font, size, slant) = look.drawn("anything", true);
        assert!(std::ptr::eq(font, look.marked.as_ref().unwrap()));
        assert!(size > 1.0 && slant == 0.0);
        for greek in [
            "\u{3ce}\u{3c1}\u{3b5}\u{3c2}",
            "AI-\u{3b5}\u{3c1}\u{3b3}\u{3b1}\u{3bb}\u{3b5}\u{3af}\u{3bf}",
        ] {
            let (font, size, slant) = look.drawn(greek, true);
            assert!(std::ptr::eq(font, &look.face), "{greek}");
            assert!(size == 1.0 && slant > 0.0);
        }
        let (font, _, slant) = look.drawn("anything", false);
        assert!(std::ptr::eq(font, &look.face) && slant == 0.0);
        // Leaning, the word's top is to the right of where it stands upright.
        let width_at = |emphasis: bool| {
            let mut t = transcript(&[("\u{399}\u{399}\u{399}", 0, 600)]);
            t.set_caption_mark("w-0", |m| m.emphasis = true).unwrap();
            let settings = CaptionSettings {
                emphasis,
                ..settings.clone()
            };
            let cues = build_cues(&t, &mapper(&[(0, 1000)]), &settings);
            let raster = rasterize_cue(&cues[0], &settings, &look, 1280, 720).unwrap();
            let states = word_states(&cues[0], settings.style, &look, 0);
            let frame = colorize(&raster, &settings, &look, &states);
            let columns: Vec<u32> = (0..frame.width)
                .filter(|x| {
                    (0..frame.height)
                        .any(|y| frame.data[((y * frame.width + x) * 4 + 3) as usize] > 60)
                })
                .collect();
            columns.last().unwrap() - columns[0]
        };
        assert!(width_at(true) > width_at(false) + 4);
    }

    #[test]
    fn a_popping_line_is_centred_and_the_emphasis_word_is_bright_before_it_is_said() {
        let mut t = transcript(&[
            ("one", 0, 400),
            ("wonderful", 500, 900),
            ("two", 1000, 1300),
        ]);
        t.set_caption_mark("w-2", |m| m.emphasis = true).unwrap();
        let settings = CaptionSettings {
            style: CaptionStyle::Pop,
            emphasis_color: "#FF0000".into(),
            ..Default::default()
        };
        let cues = build_cues(&t, &mapper(&[(0, 2000)]), &settings);
        let look = CaptionLook::plain(&settings);
        let raster = rasterize_cue(&cues[0], &settings, &look, 1280, 720).unwrap();
        // Ink across the frame's columns: its middle sits at the caption's middle.
        let middle = |frame: &VideoFrame| {
            let columns: Vec<u32> = (0..frame.width)
                .filter(|&x| {
                    (0..frame.height)
                        .any(|y| frame.data[((y * frame.width + x) * 4 + 3) as usize] > 128)
                })
                .collect();
            (columns[0] + columns[columns.len() - 1]) as f32 / 2.0
        };
        for at in [450_000, 950_000, 1_500_000] {
            let states = word_states(&cues[0], CaptionStyle::Pop, &look, at);
            let frame = colorize(&raster, &settings, &look, &states);
            assert!(
                (middle(&frame) - raster.width as f32 / 2.0).abs() < 3.0,
                "centred at {at}: {} of {}",
                middle(&frame),
                raster.width
            );
        }

        // Karaoke before "two" is said: the other words dim, "two" in its full accent.
        let karaoke = CaptionSettings {
            style: CaptionStyle::Karaoke,
            ..settings
        };
        let raster = rasterize_cue(&cues[0], &karaoke, &look, 1280, 720).unwrap();
        let states = word_states(&cues[0], CaptionStyle::Karaoke, &look, 0);
        let frame = colorize(&raster, &karaoke, &look, &states);
        assert!(
            count(&frame, [255, 0, 0]) > 50,
            "the emphasis word is bright red"
        );
        assert_eq!(count(&frame, [255, 255, 255]), 0, "the others are dim");
    }

    /// The mean row of `frame`'s pixels close to `rgb`, and how many there are.
    fn rows_of(frame: &VideoFrame, rgb: [u8; 3]) -> (f32, usize) {
        let mut sum = 0.0;
        let mut n = 0;
        for (i, p) in frame.data.chunks_exact(4).enumerate() {
            if p[3] > 120
                && (p[2] as i32 - rgb[0] as i32).abs() < 40
                && (p[1] as i32 - rgb[1] as i32).abs() < 40
                && (p[0] as i32 - rgb[2] as i32).abs() < 40
            {
                sum += (i as u32 / frame.width) as f32;
                n += 1;
            }
        }
        (sum / n.max(1) as f32, n)
    }

    #[test]
    fn a_rising_word_comes_up_into_place_as_the_motion_pack_times_it() {
        let t = transcript(&[("Rise", 0, 400), ("up", 500, 900)]);
        let settings = CaptionSettings {
            text_color: "#00FF00".into(),
            style: CaptionStyle::Rise,
            outline: false,
            ..Default::default()
        };
        let cues = build_cues(&t, &mapper(&[(0, 2000)]), &settings);
        let look = CaptionLook::plain(&settings);
        let at = |us| word_states(&cues[0], CaptionStyle::Rise, &look, us);
        // "up" is not there before it is said; "Rise" starts low and faint, then settles.
        assert_eq!(at(450_000)[1].alpha, 0.0);
        let start = at(20_000)[0];
        assert!(start.rise > 0.5 && start.alpha < 0.6, "{start:?}");
        let pack = crate::style::Style::default().kit().motion.duration;
        let settled = at((pack * 1000.0) as u64 + 1000)[0];
        assert_eq!((settled.rise, settled.alpha), (0.0, 1.0), "{pack}");

        // Drawn: the word is lower while it rises than once it has.
        let raster = rasterize_cue(&cues[0], &settings, &look, 1280, 720).unwrap();
        let rising = colorize(&raster, &settings, &look, &at((pack * 350.0) as u64));
        let still = colorize(&raster, &settings, &look, &at(1_500_000));
        let (low, _) = rows_of(&rising, [0, 255, 0]);
        let (high, n) = rows_of(&still, [0, 255, 0]);
        assert!(n > 50 && low > high + 2.0, "{low} vs {high}");
    }

    #[test]
    fn the_emphasis_word_can_be_bigger_and_sit_on_a_pill() {
        let mut t = transcript(&[("Hi", 0, 300), ("you", 350, 600)]);
        t.set_caption_mark("w-1", |m| m.emphasis = true).unwrap();
        let plain = CaptionSettings {
            text_color: "#00FF00".into(),
            emphasis_color: "#FF0000".into(),
            style: CaptionStyle::Static,
            ..Default::default()
        };
        let cues = build_cues(&t, &mapper(&[(0, 2000)]), &plain);
        let look = CaptionLook::plain(&plain);
        let small = rasterize_cue(&cues[0], &plain, &look, 1280, 720).unwrap();
        let bigger = CaptionSettings {
            emphasis_size: 1.4,
            ..plain.clone()
        };
        let big = rasterize_cue(&cues[0], &bigger, &look, 1280, 720).unwrap();
        assert!(big.height > small.height && big.width > small.width);

        let pilled = CaptionSettings {
            emphasis_pill: true,
            ..plain.clone()
        };
        let raster = rasterize_cue(&cues[0], &pilled, &look, 1280, 720).unwrap();
        let frame = colorize(&raster, &pilled, &look, &[]);
        let red = count(&frame, [255, 0, 0]);
        let on_red = count(&frame, [255, 255, 255]);
        let flat = colorize(&small, &plain, &look, &[]);
        // The pill is far more red than the word's letters alone, with white letters on it.
        assert!(red > count(&flat, [255, 0, 0]) * 3, "{red}");
        assert!(on_red > 30, "{on_red}");
        assert!(
            count(&frame, [0, 255, 0]) > 30,
            "the other word stays in the text colour"
        );
        assert!(raster.width > small.width, "room for the pill");
        if let Ok(dir) = std::env::var("CAPTIONS_OUT") {
            let both = CaptionSettings {
                emphasis_size: 1.3,
                ..pilled.clone()
            };
            let raster = rasterize_cue(&cues[0], &both, &look, 1280, 720).unwrap();
            let frame = colorize(&raster, &both, &look, &[]);
            let mut image = image::RgbaImage::from_pixel(
                frame.width,
                frame.height,
                image::Rgba([40, 44, 52, 255]),
            );
            for (i, p) in frame.data.chunks_exact(4).enumerate() {
                let (x, y) = (i as u32 % frame.width, i as u32 / frame.width);
                let a = p[3] as f32 / 255.0;
                let under = image.get_pixel(x, y).0;
                let mix = |c: u8, u: u8| (c as f32 * a + u as f32 * (1.0 - a)) as u8;
                image.put_pixel(
                    x,
                    y,
                    image::Rgba([
                        mix(p[2], under[0]),
                        mix(p[1], under[1]),
                        mix(p[0], under[2]),
                        255,
                    ]),
                );
            }
            image.save(format!("{dir}/pill.png")).unwrap();
        }
    }

    #[test]
    fn stacked_the_emphasis_word_takes_a_bigger_line_of_its_own() {
        let mut t = transcript(&[
            ("you", 0, 200),
            ("need", 250, 450),
            ("STOP", 500, 800),
            ("doing", 850, 1100),
            ("this", 1150, 1400),
        ]);
        t.set_caption_mark("w-2", |m| m.emphasis = true).unwrap();
        let flat = CaptionSettings {
            text_color: "#00FF00".into(),
            emphasis_color: "#FF0000".into(),
            style: CaptionStyle::Static,
            outline: false,
            ..Default::default()
        };
        let cues = build_cues(&t, &mapper(&[(0, 2000)]), &flat);
        assert_eq!(cues[0].words.len(), 5);
        let look = CaptionLook::plain(&flat);
        let stacked = CaptionSettings {
            stack_size: 1.8,
            ..flat.clone()
        };
        // Rows where a colour shows, top and bottom.
        let span = |settings: &CaptionSettings, rgb: [u8; 3]| {
            let raster = rasterize_cue(&cues[0], settings, &look, 1280, 720).unwrap();
            let frame = colorize(&raster, settings, &look, &[]);
            let rows: Vec<u32> = frame
                .data
                .chunks_exact(4)
                .enumerate()
                .filter(|(_, p)| {
                    p[3] > 120
                        && (p[2] as i32 - rgb[0] as i32).abs() < 40
                        && (p[1] as i32 - rgb[1] as i32).abs() < 40
                        && (p[0] as i32 - rgb[2] as i32).abs() < 40
                })
                .map(|(i, _)| i as u32 / frame.width)
                .collect();
            (*rows.iter().min().unwrap(), *rows.iter().max().unwrap())
        };
        let (red_top, red_bottom) = span(&stacked, [255, 0, 0]);
        let (green_top, green_bottom) = span(&stacked, [0, 255, 0]);
        // Words above it and below it, each on a line of their own.
        assert!(green_top < red_top && green_bottom > red_bottom);
        // "STOP" is drawn 1.8 times as tall as on one flat line.
        let (flat_top, flat_bottom) = span(&flat, [255, 0, 0]);
        let ratio = (red_bottom - red_top) as f32 / (flat_bottom - flat_top) as f32;
        assert!((1.6..2.0).contains(&ratio), "{ratio}");
        let one = rasterize_cue(&cues[0], &flat, &look, 1280, 720).unwrap();
        let three = rasterize_cue(&cues[0], &stacked, &look, 1280, 720).unwrap();
        assert!(
            three.height > one.height * 3,
            "{} vs {}",
            three.height,
            one.height
        );
        assert!(
            three.width < one.width,
            "the lines are shorter than one long one"
        );

        // No emphasis word in the caption: drawn as usual.
        let plain_cues = build_cues(
            &transcript(&[("just", 0, 300), ("words", 350, 600)]),
            &mapper(&[(0, 2000)]),
            &flat,
        );
        let a = rasterize_cue(&plain_cues[0], &flat, &look, 1280, 720).unwrap();
        let b = rasterize_cue(&plain_cues[0], &stacked, &look, 1280, 720).unwrap();
        assert_eq!((a.width, a.height), (b.width, b.height));
    }

    #[test]
    fn the_three_styles_over_time() {
        let t = transcript(&[("one", 0, 400), ("two", 500, 900)]);
        let settings = CaptionSettings::default();
        let cues = build_cues(&t, &mapper(&[(0, 2000)]), &settings);
        let look = CaptionLook::plain(&settings);
        let at = |style, us| word_states(&cues[0], style, &look, us);

        // Static: everything, all the time.
        assert!(at(CaptionStyle::Static, 0)
            .iter()
            .all(|s| *s == WordState::SHOWN));
        // Karaoke: all shown; "one" half lit at 200 ms, "two" not yet.
        let k = at(CaptionStyle::Karaoke, 200_000);
        assert_eq!((k[0].alpha, k[0].lit, k[1].lit), (1.0, 0.5, 0.0));
        assert_eq!(at(CaptionStyle::Karaoke, 950_000)[1].lit, 1.0);
        // Pop: "two" hidden until said, small as it starts, past its size, then settled.
        let p = at(CaptionStyle::Pop, 30_000);
        assert_eq!(at(CaptionStyle::Pop, 450_000)[1].alpha, 0.0);
        assert!(p[0].alpha > 0.0 && p[0].scale < 1.0);
        let peak = (0..24)
            .map(|i| at(CaptionStyle::Pop, i * 10_000)[0].scale)
            .fold(0.0f32, f32::max);
        assert!(peak > 1.0 && peak < 1.05, "{peak}");
        assert_eq!(at(CaptionStyle::Pop, 400_000)[0], WordState::SHOWN);
        // The look's speed makes it quicker.
        let quick = CaptionLook::new(
            &settings,
            &crate::style::Style::default(),
            &crate::graphics::look::Look {
                speed: 2.0,
                ..Default::default()
            },
            Default::default(),
        );
        assert_eq!(
            word_states(&cues[0], CaptionStyle::Pop, &quick, 130_000)[0],
            WordState::SHOWN
        );

        // Drawn: a karaoke caption half way is dimmer on the right of "one" than its left.
        let raster = rasterize_cue(&cues[0], &settings, &look, 1280, 720).unwrap();
        let frame = colorize(&raster, &settings, &look, &k);
        let word = &raster.words[0];
        let brightest = |x0: i32, x1: i32| {
            let mut best = 0u8;
            for y in word.y.max(0)..(word.y + word.height as i32).min(raster.height as i32) {
                for x in x0.max(0)..x1.min(raster.width as i32) {
                    let i = (y as usize * raster.width as usize + x as usize) * 4;
                    best = best.max(frame.data[i + 1]);
                }
            }
            best
        };
        let left = word.x + word.ink_x as i32;
        let mid = left + (word.ink_w / 2.0) as i32;
        let right = left + word.ink_w as i32;
        assert!(brightest(left, mid - 2) > 240);
        assert!(brightest(mid + 3, right) < 200);

        // A popping word grows inside the caption's box and never past it.
        let pop = CaptionSettings {
            style: CaptionStyle::Pop,
            ..settings.clone()
        };
        let raster = rasterize_cue(&cues[0], &pop, &look, 1280, 720).unwrap();
        let frame = colorize(&raster, &pop, &look, &at(CaptionStyle::Pop, 120_000));
        assert!(frame.data.chunks_exact(4).any(|p| p[3] > 0));
    }

    #[test]
    fn greek_with_tonos_and_final_sigma_draws_in_every_style() {
        let t = transcript(&[
            ("Καλημέρα", 0, 400),
            ("φίλοι", 450, 800),
            ("μας;", 850, 1100),
        ]);
        for style in [
            CaptionStyle::Pop,
            CaptionStyle::Karaoke,
            CaptionStyle::Static,
        ] {
            let settings = CaptionSettings {
                style,
                uppercase: style == CaptionStyle::Static,
                ..Default::default()
            };
            let cues = build_cues(&t, &mapper(&[(0, 2000)]), &settings);
            let look = CaptionLook::plain(&settings);
            for (w, h) in [(1920, 1080), (1080, 1920)] {
                let raster = rasterize_cue(&cues[0], &settings, &look, w, h).unwrap();
                assert!(raster.width <= w);
                let frame = colorize(
                    &raster,
                    &settings,
                    &look,
                    &word_states(&cues[0], style, &look, 1_000_000),
                );
                assert!(count(&frame, [255, 255, 255]) > 200, "{style:?} {w}x{h}");
            }
        }
    }

    /// The caption looks of GAM-4, each as a style would dress it: (name, settings, moment).
    fn looks() -> Vec<(&'static str, CaptionSettings, u64)> {
        let base = CaptionSettings {
            max_words: 6,
            max_lines: 2,
            ..Default::default()
        };
        vec![
            (
                "Clean (karaoke)",
                CaptionSettings {
                    style: CaptionStyle::Karaoke,
                    ..base.clone()
                },
                700_000,
            ),
            (
                "Thick outline",
                CaptionSettings {
                    style: CaptionStyle::Static,
                    outline_width: 3.0,
                    weight: 900,
                    uppercase: true,
                    ..base.clone()
                },
                700_000,
            ),
            (
                "Pop",
                CaptionSettings {
                    style: CaptionStyle::Pop,
                    emphasis_pill: true,
                    ..base.clone()
                },
                1_150_000,
            ),
            (
                "Word colour",
                CaptionSettings {
                    style: CaptionStyle::Highlight,
                    ..base.clone()
                },
                700_000,
            ),
            (
                "By layout",
                CaptionSettings {
                    style: CaptionStyle::Static,
                    position: "layout".into(),
                    ..base
                },
                700_000,
            ),
        ]
    }

    fn looks_cue(settings: &CaptionSettings) -> CaptionCue {
        let mut t = transcript(&[
            ("This", 0, 200),
            ("one", 250, 450),
            ("setting", 500, 900),
            ("doubles", 950, 1400),
            ("your", 1450, 1600),
            ("speed.", 1650, 2100),
        ]);
        t.set_caption_mark("w-3", |m| m.emphasis = true).unwrap();
        build_cues(&t, &mapper(&[(0, 4000)]), settings).remove(0)
    }

    fn draw_look(settings: &CaptionSettings, at: u64, (w, h): (u32, u32)) -> VideoFrame {
        let look = CaptionLook::plain(settings);
        let cue = looks_cue(settings);
        let raster = rasterize_cue(&cue, settings, &look, w, h).unwrap();
        let states = word_states(&cue, settings.style, &look, at);
        colorize(&raster, settings, &look, &states)
    }

    /// Pixels of `frame` mostly opaque and near black: the outline.
    fn dark(frame: &VideoFrame) -> usize {
        frame
            .data
            .chunks_exact(4)
            .filter(|p| p[3] > 160 && p[0] < 40 && p[1] < 40 && p[2] < 40)
            .count()
    }

    #[test]
    fn each_caption_look_differs_at_16x9_and_9x16() {
        for canvas in [(1920, 1080), (1080, 1920)] {
            let all = looks();
            let frame = |name: &str| {
                let (_, settings, at) = all.iter().find(|(n, ..)| *n == name).unwrap();
                draw_look(settings, *at, canvas)
            };
            let clean = frame("Clean (karaoke)");
            let thick = frame("Thick outline");
            let pop = frame("Pop");
            let colour = frame("Word colour");
            // A thick outline is far more dark edge.
            assert!(
                dark(&thick) * 2 > dark(&clean) * 3,
                "{canvas:?} {} {}",
                dark(&thick),
                dark(&clean)
            );
            // Word colour: the word being said ("setting") in yellow; the others never are.
            assert!(count(&colour, [0xFA, 0xCC, 0x15]) > 100, "{canvas:?}");
            assert_eq!(count(&clean, [0xFA, 0xCC, 0x15]), 0, "{canvas:?}");
            // Pop: "doubles" on its accent pill, the words after it not there yet.
            let accent = rgb(&CaptionLook::plain(&CaptionSettings::default()).accent)
                .map(|c| (c * 255.0).round() as u8);
            assert!(count(&pop, accent) > 200, "{canvas:?}");
            let lit = |f: &VideoFrame| count(f, [255, 255, 255]);
            assert!(lit(&pop) < lit(&frame("By layout")), "{canvas:?}");
        }
        // The active word fades in and out at its ends.
        let (_, settings, _) = &looks()[3];
        let look = CaptionLook::plain(settings);
        let cue = looks_cue(settings);
        let states = word_states(&cue, CaptionStyle::Highlight, &look, 700_000);
        assert_eq!(states[2].active, 1.0);
        assert_eq!((states[1].active, states[3].active), (0.0, 0.0));
        let edge = word_states(&cue, CaptionStyle::Highlight, &look, 470_000);
        assert!(edge[2].active > 0.0 && edge[2].active < 1.0);
    }

    #[test]
    fn a_key_line_stays_off_the_face_and_its_shade_too() {
        let canvas = (1920, 1080);
        let apart = |(x, y): (u32, u32), (w, h): (u32, u32), f: Boxed| {
            x as f32 >= f.0 + f.2
                || (x + w) as f32 <= f.0
                || y as f32 >= f.1 + f.3
                || (y + h) as f32 <= f.1
        };
        // Room under the chin, a face low in the frame (a short line, a long one).
        for (size, face, wanted) in [
            ((900, 90), (760.0, 150.0, 400.0, 500.0), (510, 900)),
            ((600, 90), (760.0, 300.0, 460.0, 680.0), (80, 900)),
            ((1400, 90), (760.0, 300.0, 460.0, 680.0), (260, 183)),
        ] {
            let meant = ((canvas.0 - size.0) / 2, 900);
            let (at, shade) = off_the_face(meant, size, canvas, face);
            assert!(
                at.0.abs_diff(wanted.0) < 25 && at.1.abs_diff(wanted.1) < 5,
                "{at:?}"
            );
            assert!(apart(at, size, face), "{at:?}");
            assert!(
                apart((shade.0, shade.1), (shade.2, shade.3), face),
                "{shade:?}"
            );
            // The words lie inside the shade.
            assert!(
                shade.0 <= at.0 && shade.0 + shade.2 >= at.0 + size.0,
                "{shade:?}"
            );
            assert!(
                shade.1 <= at.1 && shade.1 + shade.3 >= at.1 + size.1,
                "{shade:?}"
            );
        }
    }

    #[test]
    fn by_layout_a_caption_sits_over_the_mouth_of_a_camera_alone() {
        let settings = CaptionSettings {
            position: "layout".into(),
            ..Default::default()
        };
        assert!(settings.validate().is_ok());
        // Not the camera alone: at the bottom, like `bottom`.
        let bottom = CaptionSettings::default();
        assert_eq!(
            placement(&settings, 1080, 1920, 600, 100),
            placement(&bottom, 1080, 1920, 600, 100)
        );
        let full = (0.0, 0.0, 1080.0, 1920.0);
        let y = over_mouth(100, (1080, 1920), full).unwrap();
        assert_eq!(y, (1920.0 * MOUTH_AT - 50.0).round() as u32);
        // A bubble or half the frame is not the camera alone.
        assert_eq!(
            over_mouth(100, (1920, 1080), (1500.0, 760.0, 380.0, 280.0)),
            None
        );
        assert_eq!(
            over_mouth(100, (1080, 1920), (0.0, 0.0, 1080.0, 960.0)),
            None
        );
        // A camera lower than the frame keeps the caption on the canvas.
        let low = over_mouth(100, (1080, 1920), (0.0, 800.0, 1080.0, 1900.0)).unwrap();
        assert_eq!(low, 1820);
    }

    /// `AEROEDITS_CAPTION_LOOKS=<file.png> cargo test --lib caption_looks_sheet -- --ignored`:
    /// each GAM-4 look side by side, 16:9 over a screen recording on top, 9:16 below; "By
    /// layout" is the screen alone at 16:9 (bottom) and the camera alone at 9:16 (over the
    /// mouth).
    #[test]
    #[ignore]
    fn caption_looks_sheet() {
        let Some(out) = std::env::var_os("AEROEDITS_CAPTION_LOOKS") else {
            return;
        };
        let screen = |w: u32, h: u32| {
            image::RgbaImage::from_fn(w, h, |px, py| {
                let inside = px > w / 12 && px < w * 11 / 12 && py > h / 10 && py < h * 8 / 10;
                if inside {
                    image::Rgba([236, 238, 242, 255])
                } else {
                    let v = 40 + (py * 30 / h) as u8;
                    image::Rgba([v, v + 6, v + 18, 255])
                }
            })
        };
        // A camera alone: a face, its mouth at MOUTH_AT.
        let face = |w: u32, h: u32| {
            image::RgbaImage::from_fn(w, h, |px, py| {
                let (x, y) = (px as f32 / w as f32 - 0.5, py as f32 / h as f32);
                let head = (x / 0.3).powi(2) + ((y - 0.48) / 0.24).powi(2) < 1.0;
                let mouth = (x / 0.09).powi(2) + ((y - MOUTH_AT) / 0.012).powi(2) < 1.0;
                let eye = ((x.abs() - 0.1) / 0.03).powi(2) + ((y - 0.42) / 0.015).powi(2) < 1.0;
                if mouth {
                    image::Rgba([150, 40, 50, 255])
                } else if eye {
                    image::Rgba([30, 30, 30, 255])
                } else if head {
                    image::Rgba([224, 180, 150, 255])
                } else {
                    image::Rgba([70, 80, 100, 255])
                }
            })
        };
        let overlay = |canvas: &mut image::RgbaImage, frame: &VideoFrame, x: u32, y: u32| {
            for (i, p) in frame.data.chunks_exact(4).enumerate() {
                let (fx, fy) = (x + i as u32 % frame.width, y + i as u32 / frame.width);
                if fx >= canvas.width() || fy >= canvas.height() {
                    continue;
                }
                let dst = canvas.get_pixel_mut(fx, fy);
                let a = p[3] as u32;
                for (c, s) in [(0, p[2]), (1, p[1]), (2, p[0])] {
                    dst.0[c] = ((s as u32 * a + dst.0[c] as u32 * (255 - a)) / 255) as u8;
                }
            }
        };
        let all = looks();
        let (wide_tile, tall_tile) = ((480u32, 270u32), (270u32, 480u32));
        let gap = 12u32;
        let label_h = 60u32;
        let sheet_w = (wide_tile.0 + gap) * all.len() as u32 + gap;
        let sheet_h = label_h + wide_tile.1 + gap + tall_tile.1 + gap * 2;
        let mut sheet =
            image::RgbaImage::from_pixel(sheet_w, sheet_h, image::Rgba([18, 18, 22, 255]));
        for (col, (name, settings, at)) in all.iter().enumerate() {
            let x0 = gap + col as u32 * (wide_tile.0 + gap);
            if let Some(label) = rasterize_badge(&[name.to_string()], 1920, 1080) {
                let mut l = image::RgbaImage::from_pixel(
                    wide_tile.0,
                    label_h,
                    image::Rgba([18, 18, 22, 255]),
                );
                let x = wide_tile.0.saturating_sub(label.width) / 2;
                overlay(&mut l, &label, x, label_h.saturating_sub(label.height) / 2);
                image::imageops::overlay(&mut sheet, &l, x0 as i64, 0);
            }
            for (row, (cw, ch)) in [(1920u32, 1080u32), (1080, 1920)].into_iter().enumerate() {
                let frame = draw_look(settings, *at, (cw, ch));
                let camera_alone = settings.position == "layout" && cw < ch;
                let mut canvas = if camera_alone {
                    face(cw, ch)
                } else {
                    screen(cw, ch)
                };
                let (x, mut y) = placement(settings, cw, ch, frame.width, frame.height);
                if camera_alone {
                    y = over_mouth(frame.height, (cw, ch), (0.0, 0.0, cw as f32, ch as f32))
                        .unwrap();
                }
                overlay(&mut canvas, &frame, x, y);
                let (tw, th) = if row == 0 { wide_tile } else { tall_tile };
                let small =
                    image::imageops::resize(&canvas, tw, th, image::imageops::FilterType::Triangle);
                let y0 = if row == 0 {
                    label_h
                } else {
                    label_h + wide_tile.1 + gap
                };
                let xc = x0 + (wide_tile.0 - tw) / 2;
                image::imageops::overlay(&mut sheet, &small, xc as i64, y0 as i64);
            }
        }
        sheet.save(&out).unwrap();
        eprintln!("wrote {}", std::path::Path::new(&out).display());
    }

    /// `AEROEDITS_CAPTION_PROBE=<folder> cargo test --lib caption_sheet_probe -- --ignored`:
    /// writes a sheet per canvas (16:9, 9:16) with each style mid-word, English and Greek, an
    /// emphasis word in each, over a screen-like background, to look at by eye.
    #[test]
    #[ignore]
    fn caption_sheet_probe() {
        let Some(out) = std::env::var_os("AEROEDITS_CAPTION_PROBE") else {
            return;
        };
        let lines: [(&str, &[(&str, u64, u64)], &str); 2] = [
            (
                "en",
                &[
                    ("This", 0, 200),
                    ("one", 250, 450),
                    ("setting", 500, 900),
                    ("doubles", 950, 1400),
                    ("your", 1450, 1600),
                    ("speed.", 1650, 2100),
                ],
                "w-3",
            ),
            (
                "el",
                &[
                    ("Αυτή", 0, 250),
                    ("η", 300, 350),
                    ("ρύθμιση", 400, 900),
                    ("διπλασιάζει", 950, 1600),
                    ("την", 1650, 1750),
                    ("ταχύτητά", 1800, 2300),
                    ("σας;", 2350, 2700),
                ],
                "w-3",
            ),
        ];
        let styles = [
            (CaptionStyle::Pop, 1_050_000u64),
            (CaptionStyle::Karaoke, 1_200_000),
            (CaptionStyle::Static, 1_200_000),
        ];
        for (canvas_w, canvas_h, name) in [(1920u32, 1080u32, "16x9"), (1080, 1920, "9x16")] {
            let (tile_w, tile_h) = (canvas_w / 2, canvas_h / 2);
            let mut sheet = image::RgbaImage::new(tile_w * 2, tile_h * 3);
            for (row, (style, at)) in styles.iter().enumerate() {
                for (col, (_, words, emphasis)) in lines.iter().enumerate() {
                    let mut t = transcript(words);
                    t.set_caption_mark(emphasis, |m| m.emphasis = true).unwrap();
                    let settings = CaptionSettings {
                        style: *style,
                        max_words: if canvas_w < canvas_h { 4 } else { 7 },
                        max_lines: 2,
                        font_size_pct: if canvas_w < canvas_h { 4.2 } else { 5.5 },
                        ..Default::default()
                    };
                    let look = CaptionLook::plain(&settings);
                    let cues = build_cues(&t, &mapper(&[(0, 4000)]), &settings);
                    let index = cue_at(&cues, *at).unwrap();
                    let raster =
                        rasterize_cue(&cues[index], &settings, &look, canvas_w, canvas_h).unwrap();
                    let states = word_states(&cues[index], *style, &look, *at);
                    let frame = colorize(&raster, &settings, &look, &states);
                    let (x, y) =
                        placement(&settings, canvas_w, canvas_h, frame.width, frame.height);
                    // A light app window on a darker desktop, like a screen recording.
                    let mut canvas = image::RgbaImage::from_fn(canvas_w, canvas_h, |px, py| {
                        let inside = px > canvas_w / 12
                            && px < canvas_w * 11 / 12
                            && py > canvas_h / 10
                            && py < canvas_h * 8 / 10;
                        if inside {
                            image::Rgba([236, 238, 242, 255])
                        } else {
                            let v = 40 + (py * 30 / canvas_h) as u8;
                            image::Rgba([v, v + 6, v + 18, 255])
                        }
                    });
                    for (i, p) in frame.data.chunks_exact(4).enumerate() {
                        let (fx, fy) = (i as u32 % frame.width, i as u32 / frame.width);
                        let dst = canvas.get_pixel_mut(x + fx, y + fy);
                        let a = p[3] as u32;
                        for (c, s) in [(0, p[2]), (1, p[1]), (2, p[0])] {
                            dst.0[c] = ((s as u32 * a + dst.0[c] as u32 * (255 - a)) / 255) as u8;
                        }
                    }
                    let small = image::imageops::resize(
                        &canvas,
                        tile_w,
                        tile_h,
                        image::imageops::FilterType::Triangle,
                    );
                    image::imageops::overlay(
                        &mut sheet,
                        &small,
                        (col as u32 * tile_w) as i64,
                        (row as u32 * tile_h) as i64,
                    );
                }
            }
            let path = std::path::Path::new(&out).join(format!("captions-{name}.png"));
            sheet.save(&path).unwrap();
            eprintln!("wrote {}", path.display());
        }
    }

    #[test]
    fn long_captions_wrap_onto_more_lines() {
        let words: Vec<(&str, u64, u64)> = (0..10)
            .map(|i| ("wonderful", i * 100, i * 100 + 90))
            .collect();
        let t = transcript(&words);
        let settings = CaptionSettings {
            max_words: 10,
            font_size_pct: 10.0,
            max_lines: 3,
            ..Default::default()
        };
        let look = CaptionLook::plain(&settings);
        let cues = build_cues(&t, &mapper(&[(0, 2000)]), &settings);
        let one_line = rasterize_cue(
            &CaptionCue {
                words: cues[0].words[..1].to_vec(),
                ..cues[0].clone()
            },
            &settings,
            &look,
            1280,
            720,
        )
        .unwrap();
        let wrapped = rasterize_cue(&cues[0], &settings, &look, 1280, 720).unwrap();
        // Several lines, drawn smaller where three would not hold it, never past the edge.
        assert!(wrapped.height > one_line.height * 3 / 2);
        assert!(wrapped.width <= 1280);

        // One line allowed: the same words on one line, smaller.
        let single = CaptionSettings {
            max_lines: 1,
            ..settings.clone()
        };
        let one = rasterize_cue(&cues[0], &single, &look, 1280, 720).unwrap();
        assert!(one.height < wrapped.height);
    }
}
