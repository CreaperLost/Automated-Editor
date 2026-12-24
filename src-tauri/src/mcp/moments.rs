//! `moments`: the moment finder pass (HYP-1). Finds the jokes, fails, wins, shocks and
//! reactions of the edit and keeps them in the project for the hype pass; changes nothing in
//! the edit.
use super::actions::{plural, transcribed_speech};
use super::tools::{clock, params, schema, text, with_reader, Ctx, Output, ToolDef};
use crate::moments::{Inputs, Moment, Speech, Stored};
use crate::sequence::Role;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "moments",
    description: "Moments for a high-energy edit: jokes, fails, wins, shocks and reactions, \
        each with its time in the edit and a strength 0-1, from loud lines and reaction words, \
        game loudness spikes, sudden quiet, laughter, key and mouse bursts and one cheap AI \
        pass for punchlines (when a key is set; `ai: false` skips it). `op`: `list` (the \
        default, the kept ones), `find` (run the pass and keep them; changes nothing in the \
        edit) or `hype` (propose a sound, zoom or shake, some pop words and a few freezes, \
        music drops and voice effects on them, as dense as the style's `sound` says; replaces \
        the last hype). A cut clears them.",
    schema: schema::<MomentsArgs>,
    read_only: false,
    run: moments,
}];

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum MomentsOp {
    #[default]
    List,
    Find,
    Hype,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct MomentsArgs {
    /// list (default), find or hype.
    #[serde(default)]
    pub op: MomentsOp,
    /// find: the AI pass for punchlines. Default true when a key is set.
    #[serde(default)]
    pub ai: Option<bool>,
}

/// At most this many moments are listed in a reply.
const SHOWN: usize = 80;

fn moments(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: MomentsArgs = params(args)?;
    super::actions::opened(ctx)?;
    match args.op {
        MomentsOp::List => {
            let stored = with_reader(ctx.state, |reader| {
                Ok(crate::moments::load(reader.root(), reader.document()))
            })?;
            match stored {
                Some(stored) => text(describe(&stored, None)),
                None => text("No moments kept for this edit: `op: find` finds them."),
            }
        }
        MomentsOp::Find => find(ctx, args),
        MomentsOp::Hype => hype(ctx),
    }
}

fn hype(ctx: &Ctx) -> Result<Vec<Output>, String> {
    let sounds = crate::sound_library::list(&crate::sound_library::dir())?;
    let agent = ctx.agent.clone();
    // The speech's words, for voice effects; none when nothing is transcribed.
    let speech = transcribed_speech(ctx)?;
    super::propose::propose(ctx, |reader, proposals| {
        let document = reader.document();
        let stored = crate::moments::load(reader.root(), document)
            .ok_or("No moments kept for this edit: `op: find` first.")?;
        let sound = crate::style::of(document).sound;
        let mut words: Vec<_> = speech
            .iter()
            .filter_map(|key| spoken(reader, key))
            .flatten()
            .collect();
        words.sort_by_key(|w| w.from_us);
        let hits = crate::hype::plan(
            document,
            &stored.moments,
            &sounds,
            &words,
            sound.per_minute as usize,
            sound.gap_us(),
        );
        let reason = format!(
            "Hype pass: {} on {} (at most {} a minute, {} s apart)",
            plural(hits.len(), "hit"),
            plural(
                stored.moments.iter().filter(|m| !m.unsure).count(),
                "moment"
            ),
            sound.per_minute,
            sound.gap_s
        );
        crate::proposals::propose_hype(reader, proposals, &agent, hits, &reason)
    })
}

/// The words of transcribed sound `key` still in the edit, on the edited timeline.
fn spoken(reader: &crate::project::ProjectReader, key: &str) -> Option<Vec<crate::hype::Word>> {
    let document = reader.document();
    let transcript = crate::transcript::store::load_transcript(reader.root(), key).ok()??;
    let clock = document.transcript_clock(key).ok()?;
    let view = crate::transcript::edit::view(&transcript, &clock, document.revision);
    Some(
        view.words
            .into_iter()
            .filter(|w| w.word.kind == crate::transcript::WordKind::Word)
            .filter_map(|w| {
                Some(crate::hype::Word {
                    from_us: w.edited_start_us?,
                    to_us: w.edited_end_us?,
                    text: w.word.text,
                })
            })
            .collect(),
    )
}

/// A game sound to scan: its waveform and its clips.
type GameSound = (
    crate::project::WaveformTrackContext,
    Vec<crate::sequence::Clip>,
);

fn find(ctx: &Ctx, args: MomentsArgs) -> Result<Vec<Output>, String> {
    let (root, stamp, revision, games, bursts) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let mut games: Vec<GameSound> = Vec::new();
        for asset in &document.assets {
            for stream in asset.streams.iter().filter(|s| s.role == Role::Background) {
                let clips: Vec<_> = document
                    .sequence
                    .tracks
                    .iter()
                    .filter(|t| !t.muted)
                    .flat_map(|t| &t.clips)
                    .filter(|c| c.asset == asset.id && c.stream == stream.id)
                    .cloned()
                    .collect();
                if clips.is_empty() {
                    continue;
                }
                let key = format!("{}.{}", asset.id, stream.id);
                let sound = crate::commands::sound_context(reader, &key, false)?;
                games.push((sound, clips));
            }
        }
        let mut bursts = Vec::new();
        for (clips, found) in crate::commands::recording_action_bursts(document) {
            for (a, b) in found {
                bursts.extend(clips.iter().filter_map(|c| c.timeline_range(a, b)));
            }
        }
        Ok((
            reader.root().to_path_buf(),
            crate::moments::stamp(document),
            document.revision,
            games,
            crate::ranges::merge(bursts),
        ))
    })?;
    let mut inputs = Inputs {
        speech: Vec::new(),
        spikes: Vec::new(),
        quiet: Vec::new(),
        bursts,
    };
    for (n, (sound, clips)) in games.iter().enumerate() {
        ctx.progress(
            0.1 + 0.4 * n as f64 / games.len() as f64,
            "Listening to the game sound",
        );
        let scan = crate::project::silence::scan_game_sound(sound)?;
        inputs.spikes.extend(
            scan.spikes
                .iter()
                .filter_map(|&(at, db)| Some((crate::moments::on_timeline(clips, at)?, db))),
        );
        inputs.quiet.extend(
            scan.quiet_drops
                .iter()
                .filter_map(|&at| crate::moments::on_timeline(clips, at)),
        );
    }
    let speech = transcribed_speech(ctx)?
        .iter()
        .map(|key| super::clips::speech(ctx, key))
        .collect::<Result<Vec<_>, _>>()?;
    let levels: Vec<_> = speech
        .iter()
        .map(|(_, l)| move |from, to| l.level(from, to))
        .collect();
    inputs.speech = speech
        .iter()
        .zip(&levels)
        .map(|((words, _), level)| Speech { words, level })
        .collect();
    let nothing_said = inputs.speech.iter().all(|s| s.words.is_empty());
    let use_ai = !nothing_said && args.ai.unwrap_or(true) && ctx.host.ai_review_ready();
    let mut client = if use_ai {
        Some(crate::ai::client_from_settings(&ctx.host.config_dir())?)
    } else {
        None
    };
    ctx.progress(0.7, "Finding moments");
    let (found, failed) = crate::moments::find(
        &inputs,
        client
            .as_mut()
            .map(|c| c as &mut dyn crate::ai::client::JsonModel),
    );
    let model = client.as_ref().map(|c| {
        crate::spend::record_pass(
            &root,
            "Moments",
            c.provider_label(),
            c.spent(),
            "punchlines",
        );
        crate::ai::client::JsonModel::describe(c)
    });
    let stored = crate::moments::save(&root, stamp, revision, found, model)?;
    let note = match (&failed, use_ai, nothing_said) {
        (Some(e), _, _) => Some(format!("The AI pass failed ({e}); the rest stand.")),
        (None, false, false) => Some("No AI pass (no key, or `ai: false`).".to_string()),
        (None, _, true) => Some("Nothing is transcribed: no lines, laughter or AI pass.".into()),
        _ => None,
    };
    text(describe(&stored, note))
}

fn line(m: &Moment) -> String {
    let said = if m.text.is_empty() {
        String::new()
    } else {
        format!(": \"{}\"", m.text)
    };
    format!(
        "{} {} {:.2} ({}){said}",
        clock(m.at_us),
        m.kind.label(),
        m.strength,
        m.why.join(", ")
    )
}

fn describe(stored: &Stored, note: Option<String>) -> String {
    if stored.moments.is_empty() {
        // A calm talk: no loud lines, laughs, sudden quiet or game spikes.
        return std::iter::once("No moments found in this edit.".to_string())
            .chain(note)
            .collect::<Vec<_>>()
            .join("\n");
    }
    let (unsure, sure): (Vec<&Moment>, Vec<&Moment>) =
        stored.moments.iter().partition(|m| m.unsure);
    let mut lines = vec![format!(
        "{} in this edit (time, kind, strength 0-1, why):",
        plural(sure.len(), "moment")
    )];
    lines.extend(sure.iter().take(SHOWN).map(|m| line(m)));
    if sure.len() > SHOWN {
        lines.push(format!("...and {} more.", sure.len() - SHOWN));
    }
    if !unsure.is_empty() {
        let times: Vec<_> = unsure.iter().take(SHOWN).map(|m| clock(m.at_us)).collect();
        lines.push(format!(
            "Only a loud game sound, often an engine or a door; `hype` leaves them out, look \
             first: {}",
            times.join(", ")
        ));
    }
    lines.extend(note);
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::super::tests_support::lesson;
    use super::super::tools::{call, find as tool, Ctx, Output};
    use serde_json::{json, Value};

    /// Dogfood 19 Dec: a calm talk listed a header with nothing under it.
    #[test]
    fn no_moments_says_so() {
        let stored = crate::moments::Stored {
            stamp: String::new(),
            revision: 1,
            moments: Vec::new(),
            ai: None,
        };
        assert_eq!(
            super::describe(&stored, None),
            "No moments found in this edit."
        );
    }

    fn run(ctx: &mut Ctx, args: Value) -> String {
        let out = call(tool("moments").unwrap(), ctx, args).unwrap();
        match &out[0] {
            Output::Text(t) => t.clone(),
            _ => panic!("text expected"),
        }
    }

    #[test]
    fn find_keeps_them_status_names_them_and_a_cut_clears_them() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _key) = lesson(dir.path());
        let mut ctx = Ctx::new(&host, "test", false);
        assert!(run(&mut ctx, json!({})).starts_with("No moments kept"));
        let found = run(&mut ctx, json!({ "op": "find" }));
        assert!(found.contains("in this edit"), "{found}");
        assert!(found.contains("No AI pass"), "{found}");
        let status = run_status(&mut ctx);
        assert!(status.contains("Moments: "), "{status}");
        // A cut moves the edit's times: the moments go.
        crate::commands::project_sequence_edit_impl(
            &host.state,
            current_handle(&host),
            current_revision(&host),
            serde_json::from_value(json!({
                "kind": "deleteRange", "ranges": [{ "startUs": 0, "endUs": 500_000 }], "ripple": true
            }))
            .unwrap(),
            None,
        )
        .unwrap();
        assert!(run(&mut ctx, json!({})).starts_with("No moments kept"));
        assert!(!run_status(&mut ctx).contains("Moments: "));
    }

    /// The hype pass is one batch; autopilot accepts it as one step, and running it again
    /// replaces its own clips.
    #[test]
    fn hype_proposes_one_batch_and_again_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _key) = lesson(dir.path());
        let mut ctx = Ctx::new(&host, "test", true);
        assert!(
            call(tool("moments").unwrap(), &mut ctx, json!({ "op": "hype" }))
                .unwrap_err()
                .contains("`op: find` first")
        );
        {
            let opened = host.state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            let document = reader.document();
            let moment = |at_us: u64, kind: crate::moments::Kind| crate::moments::Moment {
                at_us,
                from_us: at_us,
                to_us: at_us + 500_000,
                kind,
                strength: 0.9,
                why: Vec::new(),
                text: String::new(),
                unsure: false,
            };
            crate::moments::save(
                reader.root(),
                crate::moments::stamp(document),
                document.revision,
                vec![
                    moment(1_000_000, crate::moments::Kind::Shock),
                    moment(3_000_000, crate::moments::Kind::Win),
                ],
                None,
            )
            .unwrap();
        }
        let revision = current_revision(&host);
        for _ in 0..2 {
            let reply = run(&mut ctx, json!({ "op": "hype" }));
            assert!(reply.contains("autopilot accepted it"), "{reply}");
            assert!(reply.contains("0:01.00 shock 0.90: hit-boom"), "{reply}");
        }
        assert_eq!(current_revision(&host), revision + 2);
        let opened = host.state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        let tracks: Vec<_> = document
            .sequence
            .audio_tracks()
            .filter(|t| t.name == crate::hype::TRACK_NAME)
            .collect();
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].clips.len(), 2);
        assert!(
            document.pop_words.is_empty(),
            "no recording to anchor a word in"
        );
    }

    fn run_status(ctx: &mut Ctx) -> String {
        match &call(tool("status").unwrap(), ctx, json!({})).unwrap()[0] {
            Output::Text(t) => t.clone(),
            _ => panic!("text expected"),
        }
    }

    fn current_handle(host: &super::super::tests_support::BareHost) -> String {
        host.state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .summary
            .project_handle
            .clone()
    }

    fn current_revision(host: &super::super::tests_support::BareHost) -> u64 {
        host.state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .revision
    }
}
