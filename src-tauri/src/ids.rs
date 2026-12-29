//! Ids and names made from a name, kept apart from the ones already in use.

/// The first of `base`, `base-2`, `base-3`... that `taken` doesn't claim.
pub fn free_id(base: &str, taken: impl Fn(&str) -> bool) -> String {
    first_free(base, "-", taken)
}

/// The first of `base`, `base 2`, `base 3`... that `taken` doesn't claim: for names people read.
pub fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    first_free(base, " ", taken)
}

fn first_free(base: &str, separator: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..)
        .map(|n| match n {
            1 => base.to_string(),
            n => format!("{base}{separator}{n}"),
        })
        .find(|id| !taken(id))
        .expect("an id is free")
}

/// A safe id for a file name or a reference: 1 to 128 ASCII letters, digits, `-` or `_`.
pub fn is_plain_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The words of `text` in plain lowercase ASCII, for ids and file names: accents dropped
/// (`Ünïcode` → `unicode`) and Greek written in Latin letters (`Ο Αέρας` → `o`, `aeras`), so a
/// Greek name gives a readable id instead of none. Anything else that is not a letter or digit
/// splits words.
pub fn ascii_words(text: &str) -> Vec<String> {
    use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};
    // Each letter with whether a diaeresis sat on it: `ϋ` keeps `ευ` from reading as one sound.
    let mut letters: Vec<(char, bool)> = Vec::new();
    for c in text.nfd() {
        if is_combining_mark(c) {
            if c == '\u{0308}' {
                if let Some(last) = letters.last_mut() {
                    last.1 = true;
                }
            }
            continue;
        }
        letters.extend(c.to_lowercase().map(|c| (c, false)));
    }
    let mut words = Vec::new();
    let mut word = String::new();
    let mut i = 0;
    while i < letters.len() {
        let (c, _) = letters[i];
        let (next, next_split) = letters.get(i + 1).copied().unwrap_or((' ', false));
        let pair = match (c, next) {
            _ if next_split => None,
            ('ο', 'υ') => Some("ou"),
            ('α', 'υ') => Some("av"),
            ('ε', 'υ') => Some("ev"),
            ('η', 'υ') => Some("iv"),
            ('γ', 'γ') => Some("ng"),
            _ => None,
        };
        if let Some(pair) = pair {
            word.push_str(pair);
            i += 2;
            continue;
        }
        let latin = match c {
            'α' => "a",
            'β' => "v",
            'γ' => "g",
            'δ' => "d",
            'ε' => "e",
            'ζ' => "z",
            'η' | 'ι' => "i",
            'θ' => "th",
            'κ' => "k",
            'λ' => "l",
            'μ' => "m",
            'ν' => "n",
            'ξ' => "x",
            'ο' | 'ω' => "o",
            'π' => "p",
            'ρ' => "r",
            'σ' | 'ς' => "s",
            'τ' => "t",
            'υ' => "y",
            'φ' => "f",
            'χ' => "ch",
            'ψ' => "ps",
            'ß' => "ss",
            'æ' => "ae",
            'ø' => "o",
            'đ' => "d",
            'ł' => "l",
            _ => "",
        };
        if !latin.is_empty() {
            word.push_str(latin);
        } else if c.is_ascii_alphanumeric() {
            word.push(c);
        } else if !word.is_empty() {
            words.push(std::mem::take(&mut word));
        }
        i += 1;
    }
    if !word.is_empty() {
        words.push(word);
    }
    words
}

/// `text` as an id: [`ascii_words`] joined with `-`, at most `max` characters, never ending in
/// `-`. Empty when `text` has no letter or digit.
pub fn slug(text: &str, max: usize) -> String {
    let joined: String = ascii_words(text).join("-").chars().take(max).collect();
    joined.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greek_and_accented_names_give_readable_ids() {
        assert_eq!(slug("Ο Αέρας", 40), "o-aeras");
        assert_eq!(slug("Ελληνικό GTA 6!", 40), "elliniko-gta-6");
        assert_eq!(slug("Ευχαριστώ, Άγγελε", 40), "evcharisto-angele");
        assert_eq!(slug("Μουσική", 40), "mousiki");
        assert_eq!(slug("Προϋπόθεση", 40), "proypothesi");
        assert_eq!(slug("  Ünïcode & Straße  ", 40), "unicode-strasse");
        assert_eq!(slug("!!!", 40), "");
        assert_eq!(slug("abc def", 4), "abc");
    }

    #[test]
    fn the_first_free_id_is_the_base_then_numbered_from_two() {
        assert_eq!(free_id("clip-5", |_| false), "clip-5");
        let used = ["clip-5", "clip-5-2"];
        assert_eq!(free_id("clip-5", |id| used.contains(&id)), "clip-5-3");
        assert_eq!(
            free_name("My tutorial", |n| n == "My tutorial"),
            "My tutorial 2"
        );
    }

    #[test]
    fn a_plain_id_has_no_path_in_it() {
        assert!(is_plain_id("clip-5_a"));
        assert!(!is_plain_id(""));
        assert!(!is_plain_id("../clip"));
        assert!(!is_plain_id(&"a".repeat(129)));
    }
}
