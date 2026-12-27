//! `aeroedits serve`: the app's MCP server with no window, for cloud sessions, CI and scripts.
//! It listens on the same private socket or pipe as the app ([`super::ipc`]), so
//! `aeroedits do` and `--mcp-stdio` reach it as they would reach the running editor. It runs
//! until stopped (Ctrl-C). Every tool works as in the app; nothing redraws. Nobody can accept a
//! proposal with no Agent panel, so `--autopilot` accepts them as they arrive (never a rule or
//! a stock download, which wait for the user in the app).
use super::Host;
use crate::commands::{transcript::TranscriptState, AppState};
use std::sync::Arc;

const USAGE: &str = "Usage: aeroedits serve [--autopilot]";

struct Headless {
    state: AppState,
    transcripts: TranscriptState,
    autopilot: bool,
}

impl Host for Headless {
    fn state(&self) -> &AppState {
        &self.state
    }

    fn transcripts(&self) -> &TranscriptState {
        &self.transcripts
    }

    /// No local model is downloaded in a headless run.
    fn local_review_ready(&self) -> bool {
        false
    }

    fn autopilot(&self) -> bool {
        self.autopilot
    }

    fn has_window(&self) -> bool {
        false
    }
}

/// `--autopilot` or nothing.
fn autopilot_flag(args: &[String]) -> Option<bool> {
    match args {
        [] => Some(false),
        [flag] if flag == "--autopilot" => Some(true),
        _ => None,
    }
}

pub fn run(args: &[String]) -> i32 {
    let Some(autopilot) = autopilot_flag(args) else {
        eprintln!("{USAGE}");
        return 2;
    };
    let host: Arc<dyn Host> = Arc::new(Headless {
        state: AppState::new(),
        transcripts: TranscriptState::default(),
        autopilot,
    });
    let endpoint = match super::ipc::default_endpoint() {
        Ok(endpoint) => endpoint,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };
    if let Err(error) = super::start(host, endpoint.clone()) {
        eprintln!("{error}");
        return 1;
    }
    let accepting = if autopilot {
        "proposals are accepted as they arrive"
    } else {
        "proposals wait: nobody can accept them here, see --autopilot"
    };
    eprintln!(
        "Aero Studio is serving agents on {} ({accepting}; Ctrl-C stops it)",
        endpoint.0
    );
    loop {
        std::thread::park();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tools::{find, with_reader, Ctx, Output};
    use serde_json::json;

    fn propose_cut(host: &Headless) -> String {
        let ctx = Ctx::new(host, "claude-code", host.autopilot());
        let revision = with_reader(ctx.state, |r| Ok(r.document().revision)).unwrap();
        let outputs = (find("propose_cuts").unwrap().run)(
            &ctx,
            json!({ "expectedRevision": revision, "reason": "The filler",
                    "cuts": [{ "fromWord": "w-1", "toWord": "w-1" }] }),
        )
        .unwrap();
        outputs
            .into_iter()
            .filter_map(|o| match o {
                Output::Text(text) => Some(text),
                _ => None,
            })
            .collect()
    }

    fn headless(dir: &std::path::Path, autopilot: bool) -> Headless {
        let (bare, _) = crate::mcp::tests_support::lesson(dir);
        Headless {
            state: bare.state,
            transcripts: bare.transcripts,
            autopilot,
        }
    }

    /// With no Agent panel a proposal could wait forever: the answer says so and how to go on;
    /// `--autopilot` accepts it.
    #[test]
    fn serve_says_nobody_can_accept_and_autopilot_accepts() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let waiting = propose_cut(&headless(dir.path(), false));
        assert!(waiting.contains("nobody can accept it here"), "{waiting}");
        assert!(waiting.contains("aeroedits serve --autopilot"), "{waiting}");

        let dir = tempfile::tempdir().unwrap();
        let accepted = propose_cut(&headless(dir.path(), true));
        assert!(accepted.contains("autopilot accepted it"), "{accepted}");
        assert!(
            accepted.contains("`undo_batch` takes it back"),
            "{accepted}"
        );

        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(autopilot_flag(&args(&[])), Some(false));
        assert_eq!(autopilot_flag(&args(&["--autopilot"])), Some(true));
        assert_eq!(autopilot_flag(&args(&["--auto"])), None);
    }
}
