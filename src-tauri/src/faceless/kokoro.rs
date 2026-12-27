//! The free local draft voice (FCL-12): Kokoro 82M (Apache-2.0) reads a faceless script on
//! this computer, with no key and nothing paid, so timing and visuals can be checked before a
//! paid take. Text to speech only. The model (quantized, 92 MB), nine voices (0.5 MB each) and
//! misaki's US English pronunciation lists (Apache-2.0, 6 MB) download on first use, each
//! checked by its hash. The narrator reads in [`VOICE`]; each other speaker of a cast gets the
//! one of [`CAST_VOICES`] nearest their own voice ([`draft_cast`]). Words become phonemes from those lists (numbers spelled out, endings
//! like -s, -ed and -ing built from their stem, acronyms spelled, unknown words pieced from
//! known ones); the model runs through ONNX Runtime on the CPU (the `parakeet` feature).
use crate::models::Part;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// What the narration records as its model and voice.
pub const MODEL: &str = "kokoro-82m";
pub const VOICE: &str = "am_michael";
/// The voices a cast's other speakers read in, in the draft: four men and four women.
pub const CAST_VOICES: [&str; 8] = [
    "af_heart",
    "bm_george",
    "af_bella",
    "am_adam",
    "bf_emma",
    "am_fenrir",
    "bm_lewis",
    "af_nicole",
];
/// The model's sample rate.
pub const RATE: u32 = 24_000;
/// Phoneme tokens one run takes (the model's 512 less its two pads).
const MAX_TOKENS: usize = 510;
macro_rules! hf {
    ($($path:literal),+) => {
        concat!(
            "https://huggingface.co/onnx-community/Kokoro-82M-v1.0-ONNX/resolve/",
            "1939ad2a8e416c0acfeecc08a694d14ef25f2231",
            $($path),+
        )
    };
}
macro_rules! misaki {
    ($path:literal) => {
        concat!(
            "https://raw.githubusercontent.com/hexgrad/misaki/",
            "e820629b96334db28227df37f280e4836d46fadb/misaki/data",
            $path
        )
    };
}

macro_rules! voice {
    ($name:literal, $sha256:literal) => {
        Part {
            url: hf!("/voices/", $name, ".bin"),
            file: concat!($name, ".bin"),
            bytes: 522_240,
            sha256: $sha256,
        }
    };
}

fn parts() -> [Part; 12] {
    [
        Part {
            url: hf!("/onnx/model_quantized.onnx"),
            file: "model_quantized.onnx",
            bytes: 92_361_116,
            sha256: "fbae9257e1e05ffc727e951ef9b9c98418e6d79f1c9b6b13bd59f5c9028a1478",
        },
        voice!(
            "am_michael",
            "1d1f21dd8da39c30705cd4c75d039d265e9bc4a2a93ed09bc9e1b1225eb95ba1"
        ),
        voice!(
            "af_heart",
            "d583ccff3cdca2f7fae535cb998ac07e9fcb90f09737b9a41fa2734ec44a8f0b"
        ),
        voice!(
            "bm_george",
            "c4b235a4c1f2cd3b939fed08b899ce9385638b763f7b73a59616c4fc9bd6c9bc"
        ),
        voice!(
            "af_bella",
            "f69d836209b78eb8c66e75e3cda491e26ea838a3674257e9d4e5703cbaf55c8b"
        ),
        voice!(
            "am_adam",
            "162b035ed91cfc48b6046982184c645f72edcdd1b82843347f605d7bf7b15716"
        ),
        voice!(
            "bf_emma",
            "669fe0647f9dd04fcab92f1439a40eeb4c8b4ab1f82e4996fe3d918ce4a63b73"
        ),
        voice!(
            "am_fenrir",
            "c27989f741f7ee34d273a39d8a595cc0837d35f5ced9a29b7cc162614616df43"
        ),
        voice!(
            "bm_lewis",
            "b8f671cef828c30e66fdf0b0756a76bba58f6bb3398cbbf27058642acbcedb97"
        ),
        voice!(
            "af_nicole",
            "cd2191ab31b914ed7b318416b0e4440fdf392ddad9106a060819aa600a64f59a"
        ),
        Part {
            url: misaki!("/us_gold.json"),
            file: "us_gold.json",
            bytes: 3_000_469,
            sha256: "dc414872a49a28ae6c141463d502fd945f3b2fde040484fdc47d00cc4612686f",
        },
        Part {
            url: misaki!("/us_silver.json"),
            file: "us_silver.json",
            bytes: 3_099_517,
            sha256: "de8f67be911bb6c659187b4a65fd966b6a30e56350e0f790d763210b053ac475",
        },
    ]
}

/// The draft's voice for each speaker of a cast (speaker → their own voice): the narrator
/// reads in [`VOICE`]; a speaker whose own voice is one of [`CAST_VOICES`] gets it; one whose
/// own voice is a known paid one ([`super::voices::paid_kind`]) gets a free voice of the same
/// gender (British first for a British voice), and anyone else one picked by a hash of their
/// name. A taken voice moves on to the next free one (draft voices first, then known voices,
/// then in name order), so speakers differ while voices last; past them, voices repeat. The
/// same cast gets the same voices on every draft.
pub fn draft_cast<'a>(
    cast: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> BTreeMap<String, String> {
    use sha2::{Digest, Sha256};
    let speakers: BTreeMap<&str, &str> = cast
        .into_iter()
        .map(|(name, voice)| (name.trim(), voice))
        .collect();
    let mut taken = [false; CAST_VOICES.len()];
    let mut out = BTreeMap::new();
    let hash = |name: &str| Sha256::digest(name.as_bytes())[0] as usize;
    // Speakers with their own draft voice choose first, then those with a known voice, so a
    // hashed one can't take their only match.
    let mut order: Vec<(&str, Option<usize>, Option<(bool, bool)>)> = speakers
        .iter()
        .filter(|(name, _)| **name != super::genre::NARRATOR)
        .map(|(name, voice)| {
            let own = CAST_VOICES
                .iter()
                .position(|v| v.eq_ignore_ascii_case(voice.trim()));
            let kind = match own {
                Some(i) => Some((
                    CAST_VOICES[i].as_bytes()[1] == b'm',
                    CAST_VOICES[i].starts_with('b'),
                )),
                None => super::voices::paid_kind(voice),
            };
            (*name, own, kind)
        })
        .collect();
    order.sort_by_key(|(_, own, kind)| (own.is_none(), kind.is_none()));
    for (name, own, kind) in order {
        let mut pool: Vec<usize> = (0..CAST_VOICES.len())
            .filter(|&i| {
                kind.is_none_or(|(male, _)| {
                    CAST_VOICES[i].as_bytes()[1] == if male { b'm' } else { b'f' }
                })
            })
            .collect();
        let start = hash(name) % pool.len();
        pool.rotate_left(start);
        if let Some((_, true)) = kind {
            pool.sort_by_key(|&i| !CAST_VOICES[i].starts_with('b'));
        }
        let slot = own
            .filter(|&i| !taken[i])
            .or_else(|| pool.iter().copied().find(|&i| !taken[i]))
            .unwrap_or(pool[0]);
        taken[slot] = true;
        out.insert(name.to_string(), CAST_VOICES[slot].to_string());
    }
    if speakers.contains_key(super::genre::NARRATOR) {
        out.insert(super::genre::NARRATOR.to_string(), VOICE.to_string());
    }
    out
}

pub fn model_dir() -> PathBuf {
    crate::transcript::parakeet::sibling_model_dir("kokoro-82m")
}

/// Kokoro runs with ONNX Runtime, which comes with the `parakeet` feature.
pub fn compiled_in() -> bool {
    cfg!(feature = "parakeet")
}

/// Whether every file is here at its size.
pub fn present(dir: &Path) -> bool {
    crate::models::present(dir, &parts())
}

/// Downloads the files not here yet into `dir`, each checked against its hash.
pub fn download(dir: &Path, progress: &dyn Fn(f64)) -> Result<(), String> {
    crate::models::download(dir, &parts(), "the draft voice", progress)
}

/// The model's phoneme vocabulary (its `tokenizer.json`).
const VOCAB: [(char, i64); 114] = [
    (';', 1),
    (':', 2),
    (',', 3),
    ('.', 4),
    ('!', 5),
    ('?', 6),
    ('—', 9),
    ('…', 10),
    ('"', 11),
    ('(', 12),
    (')', 13),
    ('“', 14),
    ('”', 15),
    (' ', 16),
    ('\u{303}', 17),
    ('ʣ', 18),
    ('ʥ', 19),
    ('ʦ', 20),
    ('ʨ', 21),
    ('ᵝ', 22),
    ('ꭧ', 23),
    ('A', 24),
    ('I', 25),
    ('O', 31),
    ('Q', 33),
    ('S', 35),
    ('T', 36),
    ('W', 39),
    ('Y', 41),
    ('ᵊ', 42),
    ('a', 43),
    ('b', 44),
    ('c', 45),
    ('d', 46),
    ('e', 47),
    ('f', 48),
    ('h', 50),
    ('i', 51),
    ('j', 52),
    ('k', 53),
    ('l', 54),
    ('m', 55),
    ('n', 56),
    ('o', 57),
    ('p', 58),
    ('q', 59),
    ('r', 60),
    ('s', 61),
    ('t', 62),
    ('u', 63),
    ('v', 64),
    ('w', 65),
    ('x', 66),
    ('y', 67),
    ('z', 68),
    ('ɑ', 69),
    ('ɐ', 70),
    ('ɒ', 71),
    ('æ', 72),
    ('β', 75),
    ('ɔ', 76),
    ('ɕ', 77),
    ('ç', 78),
    ('ɖ', 80),
    ('ð', 81),
    ('ʤ', 82),
    ('ə', 83),
    ('ɚ', 85),
    ('ɛ', 86),
    ('ɜ', 87),
    ('ɟ', 90),
    ('ɡ', 92),
    ('ɥ', 99),
    ('ɨ', 101),
    ('ɪ', 102),
    ('ʝ', 103),
    ('ɯ', 110),
    ('ɰ', 111),
    ('ŋ', 112),
    ('ɳ', 113),
    ('ɲ', 114),
    ('ɴ', 115),
    ('ø', 116),
    ('ɸ', 118),
    ('θ', 119),
    ('œ', 120),
    ('ɹ', 123),
    ('ɾ', 125),
    ('ɻ', 126),
    ('ʁ', 128),
    ('ɽ', 129),
    ('ʂ', 130),
    ('ʃ', 131),
    ('ʈ', 132),
    ('ʧ', 133),
    ('ʊ', 135),
    ('ʋ', 136),
    ('ʌ', 138),
    ('ɣ', 139),
    ('ɤ', 140),
    ('χ', 142),
    ('ʎ', 143),
    ('ʒ', 147),
    ('ʔ', 148),
    ('ˈ', 156),
    ('ˌ', 157),
    ('ː', 158),
    ('ʰ', 162),
    ('ʲ', 164),
    ('↓', 169),
    ('→', 171),
    ('↗', 172),
    ('↘', 173),
    ('ᵻ', 177),
];

/// The phonemes as the model's token ids; anything outside its vocabulary is left out.
pub fn token_ids(phonemes: &str) -> Vec<i64> {
    phonemes
        .chars()
        .filter_map(|c| VOCAB.iter().find(|(v, _)| *v == c).map(|(_, id)| *id))
        .collect()
}

/// misaki's US pronunciations: a word, its phonemes (the default where a word has several).
pub struct Lexicon {
    words: HashMap<String, String>,
}

impl Lexicon {
    /// The gold list over the silver one, from `dir`.
    pub fn load(dir: &Path) -> Result<Self, String> {
        let mut words = HashMap::new();
        for file in ["us_silver.json", "us_gold.json"] {
            let path = dir.join(file);
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let list: HashMap<String, serde_json::Value> =
                serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            for (word, value) in list {
                let phonemes = match value {
                    serde_json::Value::String(s) => Some(s),
                    serde_json::Value::Object(o) => {
                        o.get("DEFAULT").and_then(|v| v.as_str()).map(String::from)
                    }
                    _ => None,
                };
                if let Some(p) = phonemes {
                    words.insert(word, p);
                }
            }
        }
        Ok(Self { words })
    }

    #[cfg(test)]
    pub fn of(pairs: &[(&str, &str)]) -> Self {
        Self {
            words: pairs
                .iter()
                .map(|(w, p)| (w.to_string(), p.to_string()))
                .collect(),
        }
    }

    fn get(&self, word: &str) -> Option<String> {
        if let Some(p) = self.words.get(word) {
            return Some(p.clone());
        }
        let lower = word.to_lowercase();
        if let Some(p) = self.words.get(&lower) {
            return Some(p.clone());
        }
        let mut chars = lower.chars();
        let capital: String = chars
            .next()
            .map(|c| c.to_uppercase().chain(chars).collect())
            .unwrap_or_default();
        self.words.get(&capital).cloned()
    }

    /// `word`'s phonemes: as listed, built from its stem, spelled, or pieced from known words.
    fn word(&self, word: &str) -> String {
        if let Some(p) = self.get(word).or_else(|| self.stemmed(word)) {
            return p;
        }
        // An acronym not listed: its letters.
        let letters: Vec<char> = word.chars().filter(|c| c.is_alphanumeric()).collect();
        if letters.len() <= 5 && letters.iter().all(|c| c.is_ascii_uppercase()) {
            return self.spelled(word);
        }
        // Joined words ("OpenRouter"): each part.
        let humps = camel_parts(word);
        if humps.len() > 1 {
            return humps
                .iter()
                .map(|p| self.word(p))
                .collect::<Vec<_>>()
                .join(" ");
        }
        self.pieced(&word.to_lowercase())
            .unwrap_or_else(|| self.spelled(word))
    }

    /// `word` as a known stem with an ending: -'s, -s, -es, -ed, -ing.
    fn stemmed(&self, word: &str) -> Option<String> {
        let lower = word.to_lowercase();
        let stem = |s: &str| {
            self.get(s)
                .or_else(|| (s.len() > 2).then(|| self.get(&format!("{s}e"))).flatten())
        };
        if let Some(base) = lower.strip_suffix("'s") {
            return self.get(base).map(|p| with_s(&p));
        }
        if let Some(base) = lower.strip_suffix("ies") {
            if let Some(p) = self.get(&format!("{base}y")) {
                return Some(with_s(&p));
            }
        }
        if let Some(base) = lower.strip_suffix("es") {
            if let Some(p) = self.get(base) {
                return Some(with_s(&p));
            }
        }
        if let Some(base) = lower.strip_suffix('s').filter(|b| !b.ends_with('s')) {
            if let Some(p) = self.get(base) {
                return Some(with_s(&p));
            }
        }
        if let Some(base) = lower.strip_suffix("ed") {
            if let Some(p) = stem(base).or_else(|| undoubled(base).and_then(|b| self.get(&b))) {
                return Some(with_ed(&p));
            }
        }
        if let Some(base) = lower.strip_suffix("ing") {
            if let Some(p) = stem(base).or_else(|| undoubled(base).and_then(|b| self.get(&b))) {
                return Some(format!("{p}ɪŋ"));
            }
        }
        None
    }

    /// Each letter (and digit) said on its own.
    fn spelled(&self, word: &str) -> String {
        word.chars()
            .filter(|c| c.is_alphanumeric())
            .filter_map(|c| {
                let c = c.to_ascii_uppercase().to_string();
                self.words.get(&c).cloned().or_else(|| self.get(&c))
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// `word` as the fewest known words of three letters or more end to end.
    fn pieced(&self, word: &str) -> Option<String> {
        let chars: Vec<char> = word.chars().collect();
        let n = chars.len();
        if !(4..=30).contains(&n) {
            return None;
        }
        // best[i]: the fewest pieces covering chars[..i], and where the last starts.
        let mut best: Vec<Option<(usize, usize)>> = vec![None; n + 1];
        best[0] = Some((0, 0));
        for end in 3..=n {
            for start in 0..=end - 3 {
                let Some((count, _)) = best[start] else {
                    continue;
                };
                let piece: String = chars[start..end].iter().collect();
                if self.words.contains_key(&piece) && best[end].is_none_or(|(c, _)| count + 1 < c) {
                    best[end] = Some((count + 1, start));
                }
            }
        }
        let mut pieces = Vec::new();
        let mut end = n;
        while end > 0 {
            let (_, start) = best[end]?;
            pieces.push(self.words[&chars[start..end].iter().collect::<String>()].clone());
            end = start;
        }
        pieces.reverse();
        Some(pieces.join(""))
    }

    /// `text` as the model's phonemes: words between spaces, the punctuation it knows kept.
    pub fn phonemes(&self, text: &str) -> String {
        let tokens = tokens(&spoken(text));
        let mut out = String::new();
        for (i, token) in tokens.iter().enumerate() {
            match token {
                Token::Punct(p) => out.push(*p),
                Token::Word(word) => {
                    let next_vowel = tokens[i + 1..]
                        .iter()
                        .find_map(|t| match t {
                            Token::Word(w) => Some(starts_with_vowel(w)),
                            Token::Punct(_) => None,
                        })
                        .unwrap_or(false);
                    let lower = word.to_lowercase();
                    let phonemes = match lower.as_str() {
                        "the" if next_vowel => "ði".to_string(),
                        "the" => "ðə".to_string(),
                        "a" if word == "a" => "ɐ".to_string(),
                        _ => self.word(word),
                    };
                    if !out.is_empty() && !out.ends_with(' ') && !out.ends_with(['(', '"', '“']) {
                        out.push(' ');
                    }
                    out.push_str(&phonemes);
                }
            }
            if matches!(token, Token::Punct(p) if !matches!(p, '(' | '"' | '“')) {
                out.push(' ');
            }
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// `p` with a plural or possessive ending, voiced after its last sound.
fn with_s(p: &str) -> String {
    let last = p.chars().rev().find(|c| !matches!(c, 'ˈ' | 'ˌ'));
    match last {
        Some('s' | 'z' | 'ʃ' | 'ʒ' | 'ʧ' | 'ʤ') => format!("{p}ᵻz"),
        Some('p' | 't' | 'k' | 'f' | 'θ') => format!("{p}s"),
        _ => format!("{p}z"),
    }
}

/// `p` with a past ending, voiced after its last sound.
fn with_ed(p: &str) -> String {
    let last = p.chars().rev().find(|c| !matches!(c, 'ˈ' | 'ˌ'));
    match last {
        Some('t' | 'd') => format!("{p}ᵻd"),
        Some('p' | 'k' | 'f' | 'θ' | 'ʃ' | 's' | 'ʧ') => format!("{p}t"),
        _ => format!("{p}d"),
    }
}

/// "runn" → "run": a doubled last consonant before -ed or -ing.
fn undoubled(base: &str) -> Option<String> {
    let chars: Vec<char> = base.chars().collect();
    let n = chars.len();
    (n >= 3 && chars[n - 1] == chars[n - 2] && !"aeiou".contains(chars[n - 1]))
        .then(|| chars[..n - 1].iter().collect())
}

/// "OpenRouter" → ["Open", "Router"], "GPTModel" → ["GPT", "Model"].
fn camel_parts(word: &str) -> Vec<String> {
    let chars: Vec<char> = word.chars().collect();
    let mut parts = Vec::new();
    let mut current = String::new();
    for (i, &c) in chars.iter().enumerate() {
        let lower_before = i > 0 && chars[i - 1].is_lowercase();
        let upper_run_ends = i > 0
            && chars[i - 1].is_uppercase()
            && chars.get(i + 1).is_some_and(|n| n.is_lowercase());
        if c.is_uppercase() && (lower_before || upper_run_ends) && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
        current.push(c);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn starts_with_vowel(word: &str) -> bool {
    let lower = word.to_lowercase();
    // Said with a consonant first, or a vowel first though spelled otherwise.
    if lower.starts_with("uni") || lower.starts_with("one") || lower.starts_with("eu") {
        return false;
    }
    if lower.starts_with("hour") || lower.starts_with("honest") {
        return true;
    }
    let first = lower.chars().next().unwrap_or('x');
    if word.chars().all(|c| c.is_ascii_uppercase()) && word.len() > 1 {
        // An acronym, by its first letter's name.
        return "aefhilmnorsx".contains(first);
    }
    "aeiou".contains(first)
}

enum Token {
    Word(String),
    Punct(char),
}

fn tokens(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut word = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let inner = |c: char| {
            matches!(c, '\'' | '’' | '-')
                && i > 0
                && chars[i - 1].is_alphanumeric()
                && chars.get(i + 1).is_some_and(|n| n.is_alphanumeric())
        };
        if c.is_alphanumeric() || inner(c) {
            if c == '-' {
                // Hyphenated words are said as their parts.
                if !word.is_empty() {
                    out.push(Token::Word(std::mem::take(&mut word)));
                }
                continue;
            }
            word.push(if c == '’' { '\'' } else { c });
            continue;
        }
        if !word.is_empty() {
            out.push(Token::Word(std::mem::take(&mut word)));
        }
        let punct = match c {
            ',' | '.' | '!' | '?' | ';' | ':' | '—' | '…' | '(' | ')' | '"' | '“' | '”' => {
                Some(c)
            }
            '–' | '-' => Some('—'),
            _ => None,
        };
        if let Some(p) = punct {
            out.push(Token::Punct(p));
        }
    }
    if !word.is_empty() {
        out.push(Token::Word(word));
    }
    out
}

/// `text` with numbers, money, percentages and symbols written as words.
pub fn spoken(text: &str) -> String {
    let text = text.replace('&', " and ").replace('+', " plus ");
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let dollar = c == '$' && chars.get(i + 1).is_some_and(|d| d.is_ascii_digit());
        if !(c.is_ascii_digit() || dollar) || (i > 0 && chars[i - 1].is_alphabetic()) {
            out.push(c);
            i += 1;
            continue;
        }
        let start = if dollar { i + 1 } else { i };
        let mut end = start;
        while end < chars.len()
            && (chars[end].is_ascii_digit()
                || (matches!(chars[end], ',' | '.')
                    && chars.get(end + 1).is_some_and(|d| d.is_ascii_digit())))
        {
            end += 1;
        }
        let number: String = chars[start..end].iter().filter(|&&c| c != ',').collect();
        let had_commas = chars[start..end].contains(&',');
        let suffix: String = chars[end..]
            .iter()
            .take_while(|c| c.is_ascii_alphabetic())
            .collect();
        let ordinal = matches!(suffix.as_str(), "st" | "nd" | "rd" | "th");
        let mut words = match number.split_once('.') {
            Some((whole, fraction)) => format!(
                "{} point {}",
                cardinal(whole.parse().unwrap_or(0)),
                fraction
                    .chars()
                    .map(|d| DIGIT_WORDS[d.to_digit(10).unwrap_or(0) as usize])
                    .collect::<Vec<_>>()
                    .join(" ")
            ),
            None => {
                let n: u64 = number.parse().unwrap_or(0);
                if ordinal {
                    ordinal_words(n)
                } else if !dollar && !had_commas && number.len() == 4 && (1100..2100).contains(&n) {
                    year(n)
                } else {
                    cardinal(n)
                }
            }
        };
        if dollar {
            words.push_str(if number == "1" { " dollar" } else { " dollars" });
        }
        let mut next = end + if ordinal { suffix.len() } else { 0 };
        if chars.get(next) == Some(&'%') {
            words.push_str(" percent");
            next += 1;
        }
        out.push(' ');
        out.push_str(&words);
        out.push(' ');
        i = next;
    }
    out
}

const DIGIT_WORDS: [&str; 10] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];
const TEENS: [&str; 10] = [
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
const TENS: [&str; 10] = [
    "", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

fn below_thousand(n: u64) -> String {
    let (hundreds, rest) = (n / 100, n % 100);
    let mut words = Vec::new();
    if hundreds > 0 {
        words.push(format!("{} hundred", DIGIT_WORDS[hundreds as usize]));
    }
    if rest > 0 || hundreds == 0 {
        words.push(match rest {
            0..=9 => DIGIT_WORDS[rest as usize].to_string(),
            10..=19 => TEENS[rest as usize - 10].to_string(),
            _ if rest % 10 == 0 => TENS[rest as usize / 10].to_string(),
            _ => format!(
                "{}-{}",
                TENS[rest as usize / 10],
                DIGIT_WORDS[rest as usize % 10]
            ),
        });
    }
    words.join(" ")
}

/// `n` in words: "one thousand two hundred".
pub fn cardinal(n: u64) -> String {
    if n < 1000 {
        return below_thousand(n);
    }
    let mut words = Vec::new();
    let mut rest = n;
    for (size, name) in [
        (1_000_000_000_000, "trillion"),
        (1_000_000_000, "billion"),
        (1_000_000, "million"),
        (1_000, "thousand"),
    ] {
        if rest >= size {
            words.push(format!("{} {name}", cardinal(rest / size)));
            rest %= size;
        }
    }
    if rest > 0 {
        words.push(below_thousand(rest));
    }
    words.join(" ")
}

/// A year as said: "nineteen ninety-nine", "twenty twenty-four", "two thousand five".
fn year(n: u64) -> String {
    let (high, low) = (n / 100, n % 100);
    if n % 1000 < 10 && n >= 2000 {
        return cardinal(n);
    }
    match low {
        0 => format!("{} hundred", below_thousand(high)),
        1..=9 => format!("{} oh {}", below_thousand(high), DIGIT_WORDS[low as usize]),
        _ => format!("{} {}", below_thousand(high), below_thousand(low)),
    }
}

fn ordinal_words(n: u64) -> String {
    let words = cardinal(n);
    let split = words.rfind([' ', '-']).map_or(0, |i| i + 1);
    let (head, last) = words.split_at(split);
    let last = match last {
        "one" => "first".to_string(),
        "two" => "second".to_string(),
        "three" => "third".to_string(),
        "five" => "fifth".to_string(),
        "eight" => "eighth".to_string(),
        "nine" => "ninth".to_string(),
        "twelve" => "twelfth".to_string(),
        w if w.ends_with('y') => format!("{}ieth", &w[..w.len() - 1]),
        w => format!("{w}th"),
    };
    format!("{head}{last}")
}

/// Phonemes cut into runs the model takes whole: at sentence ends where it can, then at
/// commas, then at spaces.
pub fn runs(phonemes: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = phonemes.trim();
    while token_ids(rest).len() > MAX_TOKENS {
        let chars: Vec<(usize, char)> = rest.char_indices().collect();
        // The longest start that fits.
        let mut fit = 0;
        let mut count = 0;
        for (k, (_, c)) in chars.iter().enumerate() {
            if token_ids(&c.to_string()).is_empty() {
                continue;
            }
            count += 1;
            if count > MAX_TOKENS {
                break;
            }
            fit = k;
        }
        let window = &chars[..=fit];
        let cut = [&['.', '!', '?', ';'][..], &[',', ':', '—'][..], &[' '][..]]
            .iter()
            .find_map(|set| {
                window
                    .iter()
                    .rposition(|(_, c)| set.contains(c))
                    .filter(|&k| k > 0)
            })
            .unwrap_or(fit);
        let at = window[cut].0 + window[cut].1.len_utf8();
        out.push(rest[..at].trim().to_string());
        rest = rest[at..].trim();
    }
    if !rest.is_empty() {
        out.push(rest.to_string());
    }
    out
}

/// Mono 16-bit WAV bytes of `samples` at [`RATE`].
pub fn wav(samples: &[f32]) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&RATE.to_le_bytes());
    out.extend_from_slice(&(RATE * 2).to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32_767.0).round() as i16).to_le_bytes());
    }
    out
}

/// The voices, ready to read: their style tables, the pronunciations and the model.
pub struct Kokoro {
    lexicon: Lexicon,
    /// Each voice's styles: one 256-value style per phoneme count, 0 to 509.
    styles: HashMap<&'static str, Vec<f32>>,
    #[cfg(feature = "parakeet")]
    session: parking_lot::Mutex<ort::session::Session>,
}

impl Kokoro {
    /// Loads the voice from `dir`, downloading what is missing first.
    pub fn load(dir: &Path, progress: &dyn Fn(f64)) -> Result<Self, String> {
        if !compiled_in() {
            return Err("This build of Aero Studio does not include the draft voice".into());
        }
        if !present(dir) {
            download(dir, progress)?;
        }
        let mut styles = HashMap::new();
        for name in std::iter::once(VOICE).chain(CAST_VOICES) {
            let bytes =
                std::fs::read(dir.join(format!("{name}.bin"))).map_err(|e| e.to_string())?;
            let table: Vec<f32> = bytes
                .chunks_exact(4)
                .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
                .collect();
            if table.len() < MAX_TOKENS * 256 {
                return Err(format!("The draft voice file {name}.bin is too short"));
            }
            styles.insert(name, table);
        }
        let lexicon = Lexicon::load(dir)?;
        #[cfg(feature = "parakeet")]
        {
            let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
            let session = parakeet_rs::ExecutionConfig::new()
                .with_intra_threads(threads)
                .with_inter_threads(1)
                .build_session(&dir.join("model_quantized.onnx"))
                .map_err(|e| format!("Could not load the draft voice: {e}"))?;
            Ok(Self {
                lexicon,
                styles,
                session: parking_lot::Mutex::new(session),
            })
        }
        #[cfg(not(feature = "parakeet"))]
        {
            let _ = (lexicon, styles);
            Err("This build of Aero Studio does not include the draft voice".into())
        }
    }

    /// `text` read aloud in `voice` (one of [`VOICE`] and [`CAST_VOICES`]): samples at
    /// [`RATE`].
    pub fn read(&self, text: &str, voice: &str) -> Result<Vec<f32>, String> {
        let styles = self
            .styles
            .get(voice)
            .ok_or_else(|| format!("The draft voice has no voice {voice}"))?;
        let phonemes = self.lexicon.phonemes(text);
        let mut samples = Vec::new();
        for run in runs(&phonemes) {
            let ids = token_ids(&run);
            if ids.is_empty() {
                continue;
            }
            let style = &styles[ids.len().min(MAX_TOKENS - 1) * 256..][..256];
            samples.extend(self.run(&ids, style)?);
        }
        if samples.is_empty() {
            return Err("Nothing to read".into());
        }
        Ok(samples)
    }

    #[cfg(feature = "parakeet")]
    fn run(&self, ids: &[i64], style: &[f32]) -> Result<Vec<f32>, String> {
        let mut padded = Vec::with_capacity(ids.len() + 2);
        padded.push(0);
        padded.extend_from_slice(ids);
        padded.push(0);
        let input = ort::value::Tensor::from_array(([1usize, padded.len()], padded))
            .map_err(|e| e.to_string())?;
        let style = ort::value::Tensor::from_array(([1usize, 256], style.to_vec()))
            .map_err(|e| e.to_string())?;
        let speed =
            ort::value::Tensor::from_array(([1usize], vec![1.0f32])).map_err(|e| e.to_string())?;
        let mut session = self.session.lock();
        let outputs = session
            .run(ort::inputs!["input_ids" => input, "style" => style, "speed" => speed])
            .map_err(|e| format!("The draft voice failed: {e}"))?;
        let (_, audio) = outputs["waveform"]
            .try_extract_tensor::<f32>()
            .map_err(|e| e.to_string())?;
        Ok(audio.to_vec())
    }

    #[cfg(not(feature = "parakeet"))]
    fn run(&self, _ids: &[i64], _style: &[f32]) -> Result<Vec<f32>, String> {
        Err("This build of Aero Studio does not include the draft voice".into())
    }
}

impl super::voice::Speak for Kokoro {
    fn speak(&self, _model: &str, voice: &str, text: &str, _how: &str) -> Result<Vec<u8>, String> {
        Ok(wav(&self.read(text, voice)?))
    }

    fn price_per_char(&self, _model: &str) -> Option<f64> {
        Some(0.0)
    }

    fn extension(&self) -> &'static str {
        "wav"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn lexicon() -> Lexicon {
        Lexicon::of(&[
            ("hello", "həlˈO"),
            ("the", "ði"),
            ("model", "mˈɑdᵊl"),
            ("run", "ɹˈʌn"),
            ("watch", "wˈɑʧ"),
            ("open", "ˈOpᵊn"),
            ("router", "ɹˈWɾəɹ"),
            ("talk", "tˈɔk"),
            ("A", "ˈA"),
            ("I", "ˈI"),
            ("G", "ʤˈi"),
            ("P", "pˈi"),
            ("T", "tˈi"),
            ("twenty", "twˈɛnti"),
            ("four", "fˈɔɹ"),
            ("percent", "pəɹsˈɛnt"),
            ("dollars", "dˈɑləɹz"),
            ("apple", "ˈæpᵊl"),
            ("pie", "pˈI"),
        ])
    }

    #[test]
    fn words_become_phonemes_with_their_endings_and_punctuation() {
        let l = lexicon();
        assert_eq!(l.phonemes("Hello, the model."), "həlˈO, ðə mˈɑdᵊl.");
        assert_eq!(l.phonemes("the apple"), "ði ˈæpᵊl");
        assert_eq!(l.phonemes("models"), "mˈɑdᵊlz");
        assert_eq!(l.phonemes("watches"), "wˈɑʧᵻz");
        assert_eq!(l.phonemes("talked"), "tˈɔkt");
        assert_eq!(l.phonemes("running"), "ɹˈʌnɪŋ");
        assert_eq!(l.phonemes("model's"), "mˈɑdᵊlz");
        // An acronym spelled, joined words in parts, an unknown word from known pieces.
        assert_eq!(l.phonemes("GPT"), "ʤˈi pˈi tˈi");
        assert_eq!(l.phonemes("OpenRouter"), "ˈOpᵊn ɹˈWɾəɹ");
        assert_eq!(l.phonemes("applepie"), "ˈæpᵊlpˈI");
        assert_eq!(l.phonemes("OpenAI"), "ˈOpᵊn ˈA ˈI");
        // Everything it gives is in the model's vocabulary.
        let p = l.phonemes("Hello, the model's OpenRouter (GPT)!");
        assert_eq!(token_ids(&p).len(), p.chars().count());
    }

    #[test]
    fn numbers_money_and_years_are_said_in_words() {
        assert_eq!(cardinal(0), "zero");
        assert_eq!(cardinal(42), "forty-two");
        assert_eq!(cardinal(1_200), "one thousand two hundred");
        assert_eq!(cardinal(3_000_017), "three million seventeen");
        let said = |t: &str| spoken(t).split_whitespace().collect::<Vec<_>>().join(" ");
        assert_eq!(
            said("In 2024 it cost $1,500."),
            "In twenty twenty-four it cost one thousand five hundred dollars ."
        );
        assert_eq!(
            said("up 3.5% in 2005"),
            "up three point five percent in two thousand five"
        );
        assert_eq!(
            said("the 21st try, 1999"),
            "the twenty-first try, nineteen ninety-nine"
        );
        assert_eq!(said("GPT4 and $1"), "GPT4 and one dollar");
        assert_eq!(lexicon().phonemes("24%"), "twˈɛnti fˈɔɹ pəɹsˈɛnt");
    }

    #[test]
    fn long_text_is_cut_into_runs_the_model_takes() {
        let sentence = "həlˈO ðə mˈɑdᵊl, ðə mˈɑdᵊl. ";
        let long = sentence.repeat(40);
        let runs = runs(&long);
        assert!(runs.len() > 1);
        assert!(runs.iter().all(|r| token_ids(r).len() <= MAX_TOKENS));
        assert!(
            runs[..runs.len() - 1].iter().all(|r| r.ends_with('.')),
            "{runs:?}"
        );
        assert_eq!(
            runs.join(" ").split_whitespace().collect::<Vec<_>>(),
            long.split_whitespace().collect::<Vec<_>>()
        );
    }

    /// GEN-2: each speaker of a cast gets their own draft voice, the same on every draft.
    #[test]
    fn each_speaker_of_a_cast_gets_their_own_draft_voice() {
        let cast = draft_cast([
            ("narrator", "river"),
            ("Mara", "x1"),
            ("Lamp", "x2"),
            ("Old Tom", "x3"),
        ]);
        assert_eq!(cast.len(), 4);
        assert_eq!(cast["narrator"], VOICE);
        let others: BTreeSet<&str> = ["Mara", "Lamp", "Old Tom"]
            .iter()
            .map(|s| cast[*s].as_str())
            .collect();
        assert_eq!(others.len(), 3, "three speakers, three voices: {cast:?}");
        assert!(others.iter().all(|v| CAST_VOICES.contains(v)));
        // Stable: the same cast in another order gets the same voices.
        let again = draft_cast([
            ("Old Tom", "x3"),
            ("Lamp", "x2"),
            ("Mara", "x1"),
            ("narrator", "river"),
        ]);
        assert_eq!(again, cast);
        // Every voice is one the download brings.
        let files: Vec<&str> = parts().iter().map(|p| p.file).collect();
        for voice in std::iter::once(VOICE).chain(CAST_VOICES) {
            assert!(files.contains(&format!("{voice}.bin").as_str()), "{voice}");
        }
        // Past the draft's voices, voices repeat rather than fail.
        let crowd: Vec<String> = (0..10).map(|i| format!("Speaker {i}")).collect();
        let many = draft_cast(crowd.iter().map(|s| (s.as_str(), "")));
        let distinct: BTreeSet<&String> = many.values().collect();
        assert_eq!((many.len(), distinct.len()), (10, CAST_VOICES.len()));
    }

    /// A cast of four men and four women gets eight different draft voices, each of the
    /// speaker's own gender.
    #[test]
    fn four_men_and_four_women_get_distinct_draft_voices() {
        let men = [
            ("A", "Craig"),
            ("B", "Hades"),
            ("C", "Edward"),
            ("D", "Mark"),
        ];
        let women = [
            ("E", "coral"),
            ("F", "Luna"),
            ("G", "sage"),
            ("H", "Ashley"),
        ];
        let cast = draft_cast(men.into_iter().chain(women));
        let distinct: BTreeSet<&String> = cast.values().collect();
        assert_eq!(distinct.len(), 8, "{cast:?}");
        for (name, _) in men {
            assert_eq!(cast[name].as_bytes()[1], b'm', "{cast:?}");
        }
        for (name, _) in women {
            assert_eq!(cast[name].as_bytes()[1], b'f', "{cast:?}");
        }
        assert!(cast["A"].starts_with('b'), "Craig is British: {cast:?}");
    }

    #[test]
    fn the_draft_follows_each_characters_own_voice() {
        let male = |v: &str| v.as_bytes()[1] == b'm';
        // The dogfood's cast: Mara in a male voice came out af_bella.
        let cast = draft_cast([("Mara", "Hades"), ("Lamp", "Luna"), ("narrator", "Mark")]);
        assert!(male(&cast["Mara"]), "{cast:?}");
        assert!(!male(&cast["Lamp"]), "{cast:?}");
        assert_eq!(cast["narrator"], VOICE);
        // A British voice gets a British one first.
        let cast = draft_cast([("A", "inworld/Edward"), ("B", "Craig"), ("C", "Ashley")]);
        assert!(cast["B"].starts_with("bm_"), "{cast:?}");
        assert!(male(&cast["A"]), "{cast:?}");
        assert!(!male(&cast["C"]));
        // A fifth man shares a male voice rather than read as a woman; a speaker with an
        // unknown voice takes what is left.
        let men = [
            ("A", "Edward"),
            ("B", "Hades"),
            ("C", "Theodore"),
            ("D", "Mark"),
        ];
        let cast = draft_cast(men.into_iter().chain([("E", "Blake"), ("F", "?")]));
        assert!(
            ["A", "B", "C", "D", "E"].iter().all(|s| male(&cast[*s])),
            "{cast:?}"
        );
        assert!(!male(&cast["F"]), "{cast:?}");
        // A character whose voice is a draft voice reads in it; an ElevenLabs voice counts
        // like an Inworld one.
        let cast = draft_cast([("A", "bm_lewis"), ("B", "lily"), ("C", "AF_NICOLE")]);
        assert_eq!(cast["A"], "bm_lewis");
        assert_eq!(cast["B"], "bf_emma");
        assert_eq!(cast["C"], "af_nicole");
    }

    #[test]
    fn samples_become_a_wav() {
        let bytes = wav(&[0.0, 0.5, -1.0]);
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(bytes.len(), 44 + 6);
        assert_eq!(i16::from_le_bytes([bytes[46], bytes[47]]), 16_384);
    }

    /// The real voice on this computer:
    /// `KOKORO_OUT=<file.wav> cargo test --lib --features parakeet kokoro_probe -- --ignored --nocapture`
    /// (downloads about 100 MB on first use).
    #[test]
    #[ignore]
    fn kokoro_probe() {
        let out = std::env::var("KOKORO_OUT").expect("KOKORO_OUT");
        let text = std::env::var("KOKORO_TEXT").unwrap_or_else(|_| {
            "OpenAI shipped a new model on Tuesday. It costs $20 a month, and it's 3.5 times \
             faster than last year's version. Here's what changed, and why it matters for you."
                .into()
        });
        let started = std::time::Instant::now();
        let voice = Kokoro::load(&model_dir(), &|_| {}).unwrap();
        println!("loaded in {:?}", started.elapsed());
        println!("{}", voice.lexicon.phonemes(&text));
        let started = std::time::Instant::now();
        let which = std::env::var("KOKORO_VOICE").unwrap_or_else(|_| VOICE.into());
        let samples = voice.read(&text, &which).unwrap();
        println!(
            "{:.1} s of speech in {:?}",
            samples.len() as f64 / RATE as f64,
            started.elapsed()
        );
        std::fs::write(&out, wav(&samples)).unwrap();
    }
}
