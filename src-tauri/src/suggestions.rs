//! Suggested changes to presets and styles, learned from the user's corrections across
//! projects (LOOP-1). The app adds one for every setting the user changed the same way in
//! several projects of a preset ([`crate::corrections::Across::repeated`]); an agent adds one
//! for a pattern it read in the corrections (`library` `op: suggest`). Nothing changes until
//! the user accepts it, one at a time, in Settings › Suggestions; a skipped one never comes
//! back. Kept app-wide in `suggestions.json` beside the presets and styles.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Waiting suggestions at most: past it, a new one is refused until some are decided.
pub const MAX_WAITING: usize = 20;
/// Decided ones kept, newest; older ones go, except that skipped ones are remembered by key.
const MAX_DECIDED: usize = 50;
const MAX_WHY_CHARS: usize = 300;
const MAX_RULE_CHARS: usize = 300;

pub fn file() -> PathBuf {
    crate::style::store::config().join("suggestions.json")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    #[default]
    Preset,
    Style,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    #[default]
    Waiting,
    Accepted,
    Skipped,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Suggestion {
    /// `s-<n>`.
    pub id: String,
    pub kind: Kind,
    /// The preset or style it changes.
    pub name: String,
    /// The fields to change, as `library` `show` gives them (a merge patch).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub set: Option<Value>,
    /// Or a rule for a preset's rules, in the user's words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// What changes, one line each, in plain words.
    pub lines: Vec<String>,
    /// Why: what the user did, and where.
    pub why: String,
    /// The projects it was learned from.
    pub projects: Vec<String>,
    /// `app`, or the agent's name.
    pub by: String,
    pub state: State,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<String>,
    /// Where it went when accepted: a built-in's change goes into a copy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved_in: Option<String>,
}

impl Suggestion {
    /// The same change, whoever suggested it.
    pub fn key(&self) -> String {
        let kind = match self.kind {
            Kind::Preset => "preset",
            Kind::Style => "style",
        };
        let what = match (&self.set, &self.rule) {
            (Some(set), _) => set.to_string(),
            (None, Some(rule)) => rule.trim().to_lowercase(),
            (None, None) => String::new(),
        };
        format!("{kind}:{}:{what}", self.name.to_lowercase())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Suggestions {
    pub next_id: u64,
    pub list: Vec<Suggestion>,
    /// Keys of skipped ones, so the app never suggests them again.
    pub skipped: Vec<String>,
}

pub fn load_in(path: &Path) -> Suggestions {
    crate::files::load_json(path).unwrap_or_default()
}

pub fn save_in(path: &Path, suggestions: &Suggestions) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    crate::files::save_json(path, suggestions)
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// `wordsPerLine` → "words per line".
fn words(key: &str) -> String {
    let mut out = String::new();
    for (i, c) in key.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push(' ');
            }
            out.push(c.to_ascii_lowercase());
        } else if c == '_' {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

/// A value as a line shows it.
fn shown(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "not set".into(),
        Some(Value::Bool(true)) => "on".into(),
        Some(Value::Bool(false)) => "off".into(),
        Some(Value::String(s)) => format!("\"{s}\""),
        Some(other) => {
            let text = other.to_string();
            if text.chars().count() > 60 {
                format!("{}…", text.chars().take(59).collect::<String>())
            } else {
                text
            }
        }
    }
}

/// One line per field `patch` changes in `before`: "captions › max words per line: 4 → 3".
/// A preset's `values` level is left out of the names.
pub fn describe(before: &Value, patch: &Value) -> Vec<String> {
    fn walk(before: Option<&Value>, patch: &Value, path: &mut Vec<String>, out: &mut Vec<String>) {
        match patch {
            Value::Object(map) if !map.is_empty() => {
                for (key, value) in map {
                    path.push(key.clone());
                    walk(before.and_then(|b| b.get(key)), value, path, out);
                    path.pop();
                }
            }
            _ if before == Some(patch) => {}
            _ => {
                let name = path
                    .iter()
                    .filter(|p| p.as_str() != "values")
                    .map(|p| words(p))
                    .collect::<Vec<_>>()
                    .join(" › ");
                let mut name = name;
                if let Some(first) = name.get(..1) {
                    name = first.to_uppercase() + &name[1..];
                }
                out.push(format!(
                    "{name}: {} → {}",
                    shown(before),
                    shown(Some(patch))
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(Some(before), patch, &mut Vec::new(), &mut out);
    out
}

/// What a new suggestion asks: checked against the preset or style as it is now.
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub kind: Kind,
    pub name: String,
    pub set: Option<Value>,
    pub rule: Option<String>,
    pub why: String,
    pub projects: Vec<String>,
    pub by: String,
}

/// The suggestion `ask` would make, its lines written, or why it can't be one.
fn made(ask: Ask) -> Result<Suggestion, String> {
    let why: String = ask.why.trim().chars().take(MAX_WHY_CHARS).collect();
    if why.is_empty() {
        return Err("Give the `example`: what the user did, and in which projects.".into());
    }
    let rule = ask
        .rule
        .map(|r| r.trim().chars().take(MAX_RULE_CHARS).collect::<String>())
        .filter(|r| !r.is_empty());
    let set = ask
        .set
        .filter(|s| s.as_object().is_some_and(|m| !m.is_empty()));
    let (name, lines) = match ask.kind {
        Kind::Preset => {
            let preset = crate::preset::store::load(&ask.name)?;
            let lines = match (&set, &rule) {
                (Some(_), Some(_)) => {
                    return Err("Give `set` or `rule`, one per suggestion.".into())
                }
                (Some(set), None) => {
                    let mut value = serde_json::to_value(&preset).map_err(|e| e.to_string())?;
                    let before = value.clone();
                    crate::preset::merge(&mut value, set);
                    let next: crate::preset::Preset =
                        serde_json::from_value(value).map_err(|e| format!("Not a preset: {e}"))?;
                    next.validate()?;
                    // Values are shown as the edit has them (app defaults included).
                    let mut shown = before;
                    shown["values"] = Value::Object(preset.inherited());
                    describe(&shown, set)
                }
                (None, Some(rule)) => {
                    if preset.rules.contains(rule.as_str()) {
                        return Err(format!("{}'s rules already say that.", preset.name));
                    }
                    vec![format!("Add to the rules: {rule}")]
                }
                (None, None) => return Err("Give `set` (fields as in `show`) or `rule`.".into()),
            };
            (preset.name, lines)
        }
        Kind::Style => {
            if rule.is_some() {
                return Err("A style takes `set`; rules belong to a preset.".into());
            }
            let Some(set) = &set else {
                return Err("Give `set`: the style's fields to change, as in `show`.".into());
            };
            let style = crate::style::store::load(&ask.name)?;
            style.patched(set)?;
            let before = serde_json::to_value(&style).map_err(|e| e.to_string())?;
            (style.name, describe(&before, set))
        }
    };
    if lines.is_empty() {
        return Err("That changes nothing.".into());
    }
    Ok(Suggestion {
        id: String::new(),
        kind: ask.kind,
        name,
        set,
        rule,
        lines,
        why,
        projects: ask.projects,
        by: ask.by,
        state: State::Waiting,
        created_at: now(),
        decided_at: None,
        saved_in: None,
    })
}

impl Suggestions {
    pub fn waiting(&self) -> impl Iterator<Item = &Suggestion> {
        self.list.iter().filter(|s| s.state == State::Waiting)
    }

    /// Adds the suggestion `ask` makes and returns its id. The same change waiting, or once
    /// skipped, is refused.
    pub fn add(&mut self, ask: Ask) -> Result<String, String> {
        let mut suggestion = made(ask)?;
        let key = suggestion.key();
        if self.skipped.contains(&key) {
            return Err("The user skipped that change before: don't suggest it again.".into());
        }
        if let Some(same) = self.waiting().find(|s| s.key() == key) {
            return Err(format!("{} suggests that already.", same.id));
        }
        if self.waiting().count() >= MAX_WAITING {
            return Err(format!(
                "{MAX_WAITING} suggestions wait for the user already: let them decide first."
            ));
        }
        self.next_id += 1;
        suggestion.id = format!("s-{}", self.next_id);
        let id = suggestion.id.clone();
        self.list.push(suggestion);
        Ok(id)
    }

    /// Adds the app's own: each setting changed the same way in several projects, unless it
    /// waits already, was skipped, or the preset has it now. Returns how many were added.
    pub fn add_repeated(&mut self, repeated: &[crate::corrections::Repeated]) -> usize {
        let mut added = 0;
        for r in repeated {
            let ask = Ask {
                kind: Kind::Preset,
                name: r.preset.clone(),
                set: Some(r.patch()),
                rule: None,
                why: format!(
                    "You changed this in {} videos made with {}.",
                    r.projects.len(),
                    r.preset
                ),
                projects: r.projects.clone(),
                by: "app".into(),
            };
            if self.add(ask).is_ok() {
                added += 1;
            }
        }
        added
    }

    pub fn get(&self, id: &str) -> Result<&Suggestion, String> {
        self.list
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| format!("No suggestion {id}"))
    }

    fn decide(&mut self, id: &str, state: State, saved_in: Option<String>) -> Result<(), String> {
        let suggestion = self
            .list
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or_else(|| format!("No suggestion {id}"))?;
        if suggestion.state != State::Waiting {
            return Err(format!("{id} is already decided"));
        }
        suggestion.state = state;
        suggestion.decided_at = Some(now());
        suggestion.saved_in = saved_in;
        if state == State::Skipped {
            let key = suggestion.key();
            if !self.skipped.contains(&key) {
                self.skipped.push(key);
            }
        }
        // Keep the newest decided ones.
        let decided = self
            .list
            .iter()
            .filter(|s| s.state != State::Waiting)
            .count();
        let mut extra = decided.saturating_sub(MAX_DECIDED);
        self.list.retain(|s| {
            if extra > 0 && s.state != State::Waiting {
                extra -= 1;
                return false;
            }
            true
        });
        Ok(())
    }

    pub fn accepted(&mut self, id: &str, saved_in: &str) -> Result<(), String> {
        self.decide(id, State::Accepted, Some(saved_in.to_string()))
    }

    pub fn skip(&mut self, id: &str) -> Result<(), String> {
        self.decide(id, State::Skipped, None)
    }

    /// The waiting ones for the agent, one line each.
    pub fn text(&self) -> String {
        let waiting: Vec<String> = self
            .waiting()
            .map(|s| {
                format!(
                    "- {} ({} {}): {}",
                    s.id,
                    kind_word(s.kind),
                    s.name,
                    s.lines.join("; ")
                )
            })
            .collect();
        if waiting.is_empty() {
            return "No suggestion waits for the user.".into();
        }
        format!(
            "Waiting for the user in Settings › Suggestions:\n{}",
            waiting.join("\n")
        )
    }
}

fn kind_word(kind: Kind) -> &'static str {
    match kind {
        Kind::Preset => "preset",
        Kind::Style => "style",
    }
}

/// The patch a suggestion applies to its preset: its `set`, or its rule added to the rules.
pub fn preset_patch(suggestion: &Suggestion) -> Result<Value, String> {
    match (&suggestion.set, &suggestion.rule) {
        (Some(set), _) => Ok(set.clone()),
        (None, Some(rule)) => {
            let current = crate::preset::store::load(&suggestion.name)?;
            let mut why = suggestion.why.clone();
            if !suggestion.projects.is_empty() {
                why = format!("{} ({})", why, suggestion.projects.join(", "));
            }
            Ok(Value::Object(Map::from_iter([(
                "rules".into(),
                Value::String(crate::proposals::rules_with(&current.rules, rule, &why)),
            )])))
        }
        (None, None) => Err("It changes nothing".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ask(kind: Kind, name: &str, set: Option<Value>, rule: Option<&str>) -> Ask {
        Ask {
            kind,
            name: name.into(),
            set,
            rule: rule.map(String::from),
            why: "Turned the captions down in 3 videos".into(),
            projects: vec!["A".into(), "B".into()],
            by: "claude-code".into(),
        }
    }

    #[test]
    fn a_change_is_described_in_plain_words() {
        let before = json!({"values": {"captions": {"maxWordsPerLine": 4, "enabled": false}}});
        let patch = json!({"values": {"captions": {"maxWordsPerLine": 3, "enabled": true}}});
        assert_eq!(
            describe(&before, &patch),
            vec![
                "Captions › enabled: off → on".to_string(),
                "Captions › max words per line: 4 → 3".to_string(),
            ]
        );
        assert_eq!(
            describe(&json!({}), &json!({"parts": {"motion": "snappy"}})),
            vec!["Parts › motion: not set → \"snappy\"".to_string()]
        );
    }

    #[test]
    fn suggestions_are_checked_kept_once_and_a_skipped_one_never_returns() {
        let mut all = Suggestions::default();
        // A preset setting, written in the edit's own names.
        let set = json!({"values": {"captions": {"enabled": true}}});
        let id = all
            .add(ask(Kind::Preset, "Tutorial", Some(set.clone()), None))
            .unwrap();
        assert_eq!(id, "s-1");
        let first = all.get(&id).unwrap();
        assert_eq!(first.name, "Tutorial");
        assert!(
            first.lines[0].starts_with("Captions › enabled:"),
            "{:?}",
            first.lines
        );
        assert!(all
            .add(ask(Kind::Preset, "Tutorial", Some(set.clone()), None))
            .unwrap_err()
            .contains("s-1"));
        // Wrong ones are refused with what to give.
        assert!(all.add(ask(Kind::Preset, "Tutorial", None, None)).is_err());
        assert!(all
            .add(ask(
                Kind::Preset,
                "Tutorial",
                Some(json!({"values": {"captions": {"enabled": "yes"}}})),
                None
            ))
            .is_err());
        assert!(all
            .add(ask(Kind::Style, "Workbench", None, Some("Fewer cards")))
            .is_err());
        let mut no_why = ask(Kind::Preset, "Tutorial", None, Some("Keep the ums"));
        no_why.why = " ".into();
        assert!(all.add(no_why).is_err());
        // A rule.
        let rule = all
            .add(ask(
                Kind::Preset,
                "Tutorial",
                None,
                Some("Keep my \"so\" at a sentence start"),
            ))
            .unwrap();
        let patch = preset_patch(all.get(&rule).unwrap()).unwrap();
        assert!(patch["rules"].as_str().unwrap().contains("Keep my \"so\""));
        // Skipped: never again, from anyone.
        all.skip(&id).unwrap();
        assert!(all.skip(&id).is_err());
        assert!(all
            .add(ask(Kind::Preset, "Tutorial", Some(set), None))
            .unwrap_err()
            .contains("skipped"));
        all.accepted(&rule, "My tutorial").unwrap();
        assert_eq!(
            all.get(&rule).unwrap().saved_in.as_deref(),
            Some("My tutorial")
        );
        assert!(all.text().starts_with("No suggestion waits"));
        // Saved and read back.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("suggestions.json");
        save_in(&path, &all).unwrap();
        assert_eq!(load_in(&path), all);
    }

    #[test]
    fn a_style_change_is_checked_against_the_style() {
        let mut all = Suggestions::default();
        let id = all
            .add(ask(
                Kind::Style,
                "Workbench",
                Some(json!({"parts": {"motion": "snappy"}})),
                None,
            ))
            .unwrap();
        assert!(all.get(&id).unwrap().lines[0].starts_with("Parts › motion:"));
        // What it has already is no change.
        let same = crate::style::store::load("Workbench").unwrap().parts.motion;
        assert!(all
            .add(ask(
                Kind::Style,
                "Workbench",
                Some(json!({"parts": {"motion": same}})),
                None
            ))
            .unwrap_err()
            .contains("changes nothing"));
        assert!(all
            .add(ask(
                Kind::Style,
                "No such style",
                Some(json!({"parts": {"motion": "snappy"}})),
                None
            ))
            .is_err());
    }
}
