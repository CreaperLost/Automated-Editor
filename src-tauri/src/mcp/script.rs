//! `script`: the user's script, and what the edit keeps read against it (SCR-1).
use super::tools::{clock, params, schema, text, with_reader, Ctx, Output, ToolDef};
use crate::script::{self, Heard, Take};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "script",
    description: "The script the user recorded from, kept in the project. `text` saves it \
        (headings and [notes in brackets] are not spoken lines; \"\" removes it). Always answers \
        with the words the edit keeps read against it: takes of a line to cut (word ids for \
        `propose_cuts`; the last complete take stays), lines never said, and what was said \
        outside it, which stays unless the user says otherwise.",
    schema: schema::<ScriptArgs>,
    read_only: false,
    run,
}];

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScriptArgs {
    /// The whole script, to save it.
    #[serde(default)]
    pub text: Option<String>,
}

fn run(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ScriptArgs = params(args)?;
    let (script, heard) = with_reader(ctx.state, |r| {
        if let Some(text) = &args.text {
            script::save(r.root(), text)?;
        }
        Ok((
            script::load(r.root())?,
            crate::check::script_words(r.root(), r.document()),
        ))
    })?;
    let Some(script) = script else {
        return text("No script in this project. Save one with `text`.");
    };
    if heard.is_empty() {
        return text("The script is saved. Transcribe the microphone, then read it again.");
    }
    text(report(&script, &heard))
}

fn quote(heard: &[Heard], take: Take) -> String {
    let words: Vec<&str> = heard[take.from..=take.to]
        .iter()
        .map(|w| w.text.as_str())
        .collect();
    if words.len() > 12 {
        format!(
            "{} … {}",
            words[..6].join(" "),
            words[words.len() - 5..].join(" ")
        )
    } else {
        words.join(" ")
    }
}

/// `w-3..w-9 at 0:12.50 "..."`.
fn place(heard: &[Heard], take: Take) -> String {
    let (a, b) = (&heard[take.from], &heard[take.to]);
    format!(
        "{}..{} at {} \"{}\"",
        a.id,
        b.id,
        clock(a.start_us),
        quote(heard, take)
    )
}

fn report(script: &str, heard: &[Heard]) -> String {
    let report = script::compare(script, heard);
    let said = report.lines.iter().filter(|l| l.keep.is_some()).count();
    let mut out = vec![format!("{said} of {} lines are said.", report.lines.len())];
    let mut section = |title: &str, rows: Vec<String>| {
        if !rows.is_empty() {
            out.push(format!("{title}:"));
            out.extend(rows.into_iter().map(|r| format!("- {r}")));
        }
    };
    section(
        "Cut, said again later",
        report
            .lines
            .iter()
            .flat_map(|l| &l.again)
            .map(|&t| place(heard, t))
            .collect(),
    );
    section(
        "Not finished in any take",
        report
            .lines
            .iter()
            .filter_map(|l| Some((l, l.keep.filter(|t| !t.complete)?)))
            .map(|(l, t)| format!("\"{}\", only {}", l.text, place(heard, t)))
            .collect(),
    );
    section(
        "Never said (or cut)",
        report
            .lines
            .iter()
            .filter(|l| l.keep.is_none())
            .map(|l| format!("\"{}\"", l.text))
            .collect(),
    );
    section(
        "Outside the script",
        report.off_script.iter().map(|&t| place(heard, t)).collect(),
    );
    out.join("\n")
}

/// The line `status` gives when the project has a script.
pub(super) fn status_line(root: &std::path::Path) -> Option<String> {
    script::load(root).ok()??;
    Some(
        "Script: the user's is in the project; after transcribing, and again before you finish, \
         read the edit against it (`more` `tool: script`)."
            .into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_names_takes_to_cut_missing_lines_and_asides() {
        let heard: Vec<Heard> =
            "Open the settings page now. Open the settings page now. This one is \
             just for you my friends."
                .split_whitespace()
                .enumerate()
                .map(|(i, w)| Heard {
                    id: format!("w-{i}"),
                    text: w.into(),
                    start_us: i as u64 * 500_000,
                    end_us: i as u64 * 500_000 + 400_000,
                })
                .collect();
        let answer = report("Open the settings page now. Paste the key here.", &heard);
        assert_eq!(
            answer,
            "1 of 2 lines are said.\n\
             Cut, said again later:\n\
             - w-0..w-4 at 0:00.00 \"Open the settings page now.\"\n\
             Never said (or cut):\n\
             - \"Paste the key here.\"\n\
             Outside the script:\n\
             - w-10..w-17 at 0:05.00 \"This one is just for you my friends.\""
        );
    }
}
