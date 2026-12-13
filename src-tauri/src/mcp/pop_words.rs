//! Pop words (HYP-4) through the `captions` tool: `pop` adds, `unpop` removes, and the list
//! ends with them.
use super::actions::{applied, opened, word_edited_us};
use super::tools::{clock, with_reader, Ctx};
use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PopAdd {
    /// A short punch word or two ("NO WAY", "+1 STAR"), at most 24 characters.
    pub text: String,
    #[serde(default)]
    pub at_us: Option<u64>,
    /// A transcript word id: it pops as that word is said.
    #[serde(default)]
    pub at_word: Option<String>,
}

/// Adds `pop` and removes `unpop` as one undo step.
pub(super) fn edit(ctx: &Ctx, pop: &[PopAdd], unpop: &[String]) -> Result<String, String> {
    let mut add = Vec::with_capacity(pop.len());
    for p in pop {
        let at = match (p.at_us, &p.at_word) {
            (Some(at), _) => at,
            (None, Some(word)) => word_edited_us(ctx, None, word)?,
            (None, None) => return Err(format!("Give \"{}\" `atUs` or `atWord`", p.text)),
        };
        add.push((p.text.clone(), at));
    }
    let before = opened(ctx)?;
    crate::commands::pop_words::project_pop_words_edit_impl(
        ctx.state,
        before.handle.clone(),
        before.revision,
        add,
        unpop.to_vec(),
    )?;
    let mut lines = vec![format!(
        "{} pop words added, {} removed.",
        pop.len(),
        unpop.len()
    )];
    lines.extend(listed(ctx)?);
    applied(ctx, "captions", &before, lines)
}

/// The pop words as they play: id, time and words; cut ones last.
pub(super) fn listed(ctx: &Ctx) -> Result<Vec<String>, String> {
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        if document.pop_words.is_empty() {
            return Ok(Vec::new());
        }
        let mut lines = vec![format!("Pop words ({}):", document.pop_words.len())];
        for word in &document.pop_words {
            let when = crate::captions::pop::edited_at(word, document)
                .map_or_else(|| "cut".to_string(), clock);
            lines.push(format!("{} {when} {}", word.id, word.text));
        }
        Ok(lines)
    })
}
