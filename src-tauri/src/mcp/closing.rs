//! The closing summary (AUTO-4, candidate 9): what the agent did is in the app's own history,
//! so the app writes that part and the agent adds only what the app can't know (what is not
//! heard yet, what the user approved in the chat). It comes with the whole video's `check`.
use super::tools::{with_reader, Ctx};
use crate::check::{clock, CheckReport, Severity};

/// Findings listed under **Still open** at most; the rest are counted.
const MOST_OPEN: usize = 8;
/// Steps listed under **Done** at most; the rest are counted.
const MOST_DONE: usize = 20;

/// `labels` in order, one repeated in a row said once with how many times.
fn grouped(labels: &[String]) -> Vec<String> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for label in labels {
        match out.last_mut() {
            Some((last, n)) if last == label => *n += 1,
            _ => out.push((label.clone(), 1)),
        }
    }
    out.into_iter()
        .map(|(label, n)| match n {
            1 => label,
            n => format!("{label} ({n} times)"),
        })
        .collect()
}

fn listed(items: Vec<String>, most: usize) -> String {
    let more = items.len().saturating_sub(most);
    let mut shown: Vec<String> = items.into_iter().take(most).collect();
    if more > 0 {
        shown.push(format!("and {more} more"));
    }
    shown.join("; ")
}

/// A step's label with the pass that made it, so two cuts read apart: "Cut 2.0 s (fillers)".
fn by_pass(step: &crate::project::history::Step) -> String {
    match step.tool.as_deref() {
        Some(tool) if !tool.is_empty() && tool != "more" => {
            format!("{} ({})", step.label, tool.replace('_', " "))
        }
        _ => step.label.clone(),
    }
}

/// The summary's lines for `report`, or none when this agent changed nothing yet.
pub fn summary(ctx: &Ctx, report: &CheckReport) -> Option<String> {
    with_reader(ctx.state, |reader| {
        let history = reader.history();
        let Some((mine, users)) = history.steps().run_of(&ctx.agent) else {
            return Ok(None);
        };
        let Some(first) = mine.first() else {
            return Ok(None);
        };
        let now = reader.document().duration_us();
        let length = match history.steps().load_state(reader.root(), &first.before) {
            Ok(before) if before.duration_us() != now => {
                format!("; length {} → {}", clock(before.duration_us()), clock(now))
            }
            _ => String::new(),
        };
        let done: Vec<String> = mine.iter().copied().map(by_pass).collect();
        let mut lines = vec![
            "For your closing summary, written by the app from its history: send it as it is. \
             Add **Not heard** (the joins and moments to play first), **Approved by you** (what \
             the user said yes to), what else you read under **Looked at**, and what you were \
             unsure of under **Still open**."
                .to_string(),
            format!("**Done:** {}{length}.", listed(grouped(&done), MOST_DONE)),
        ];
        if !users.is_empty() {
            let theirs: Vec<String> = users.iter().map(|s| s.label.clone()).collect();
            lines.push(format!(
                "**Changed by you meanwhile:** {}.",
                listed(grouped(&theirs), MOST_DONE)
            ));
        }
        lines.push("**Looked at:** the storyboard of the edit as it stands.".into());
        let open: Vec<String> = report
            .findings
            .iter()
            .filter(|f| f.severity != Severity::Info)
            .map(|f| match f.start_us {
                Some(at) => format!("{} at {}", f.title, clock(at)),
                None => f.title.clone(),
            })
            .collect();
        lines.push(match open.is_empty() {
            true => "**Still open:** nothing the check finds.".into(),
            false => format!("**Still open:** {}.", listed(open, MOST_OPEN)),
        });
        Ok(Some(lines.join("\n")))
    })
    .ok()
    .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tools::{call, find, Output};
    use serde_json::json;

    fn said(ctx: &mut Ctx, name: &str, args: serde_json::Value) -> String {
        call(find(name).unwrap(), ctx, args)
            .unwrap()
            .into_iter()
            .filter_map(|o| match o {
                Output::Text(text) => Some(text),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_check_ends_with_the_summary_of_this_agents_run() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let mut other = Ctx::new(&host, "codex", false);
        // An agent that changed nothing gets no summary.
        assert!(!said(&mut other, "check", json!({})).contains("**Done:**"));
        let mut ctx = Ctx::new(&host, "claude-code", false);
        said(&mut ctx, "fillers", json!({}));
        let out = said(&mut ctx, "check", json!({}));
        assert!(out.contains("written by the app from its history"), "{out}");
        let done = out.lines().find(|l| l.starts_with("**Done:**")).unwrap();
        assert!(done.contains("length 0:0"), "{done}");
        assert!(done.contains(" (fillers)"), "{done}");
        assert!(out.contains("**Still open:**"), "{out}");
        assert!(!said(&mut other, "check", json!({})).contains("**Done:**"));
    }

    #[test]
    fn repeated_steps_are_said_once_with_a_count() {
        let labels: Vec<String> = ["Cut", "Cut", "Add a zoom", "Cut"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(grouped(&labels), ["Cut (2 times)", "Add a zoom", "Cut"]);
        assert_eq!(
            listed(vec!["a".into(), "b".into(), "c".into()], 2),
            "a; b; and 1 more"
        );
    }
}
