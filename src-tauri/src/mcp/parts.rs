//! `parts` (AUTO-4): the list of the video's parts, from the agent. Words become times here (a
//! cut one moves to the next kept word); `commands::parts` places what the preset gives each.
use super::actions::{applied, opened};
use super::tools::{clock, params, schema, text, with_reader, Ctx, Output, ToolDef};
use crate::commands::parts::{project_parts_place_impl, PartPlaced};
use crate::parts::{AnswerInput, PartInput, PartKind, SAME_US};
use crate::transcript::{kept::next_kept, speech::Speech};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

pub const TOOLS: &[ToolDef] = &[ToolDef {
    name: "parts",
    description: "Places what the preset gives each part of the video (its myths; missions and \
        steps where a preset has something for them) from one list, as one undo step: a myth's \
        opening, card, build-up, verdict, sounds and chapter, each timed by the app. Send the \
        whole list each time: a corrected one replaces what the one before placed, leaves what \
        was changed or taken out by hand, and `parts: []` takes it all away. Without `parts`: \
        the list as it is.",
    schema: schema::<PartsArgs>,
    read_only: false,
    run: parts,
}];

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct PartsArgs {
    /// Every part of the video, in order.
    #[serde(default)]
    pub parts: Option<Vec<PartArg>>,
    /// Only this sound's words; default everything said in the edit.
    #[serde(default)]
    pub stream: Option<String>,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct PartArg {
    /// Default `myth`.
    #[serde(default)]
    pub kind: PartKind,
    /// A short line in the video's language, without its number.
    pub title: String,
    /// Its first word (id from `transcript_get`)...
    #[serde(default)]
    pub at_word: Option<String>,
    /// ...or microseconds on the edited timeline.
    #[serde(default)]
    pub at_us: Option<u64>,
    /// Default one after the part before it: give the first when the video doesn't start at 1.
    #[serde(default)]
    pub number: Option<u32>,
    /// The word its title is first said at, when that is later than its start.
    #[serde(default)]
    pub said_word: Option<String>,
    /// A myth's verdicts: each moment that settles it.
    #[serde(default)]
    pub answers: Vec<AnswerArg>,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnswerArg {
    /// The word that settles it...
    #[serde(default)]
    pub at_word: Option<String>,
    /// ...or microseconds on the edited timeline.
    #[serde(default)]
    pub at_us: Option<u64>,
    /// Whether the myth holds.
    pub is_true: bool,
    /// Settled in passing: the small mark, not the stamp.
    #[serde(default)]
    pub quick: bool,
}

/// A moment the list names, on the edited timeline.
#[derive(Clone, Copy)]
struct At {
    us: u64,
    /// Its word was cut, so it is at the next kept one; where the cut word was said.
    moved: Option<u64>,
}

fn at(
    speech: Option<&Speech>,
    word: Option<&str>,
    us: Option<u64>,
) -> Result<Option<(At, String)>, String> {
    match (word, us) {
        (None, Some(us)) => Ok(Some((At { us, moved: None }, String::new()))),
        (Some(word), None) => {
            let speech = speech.ok_or(crate::transcript::speech::NOTHING)?;
            let asked = speech.find(word)?;
            let voice = asked.voice;
            let Some(kept) = next_kept(&voice.transcript, &voice.clock, &asked.word().id)? else {
                return Ok(None);
            };
            let found = &voice.transcript.words[kept.index];
            // Where the cut word would have been, to tell which of two marks was said first.
            let said = asked.word().source_start_us;
            Ok(Some((
                At {
                    us: kept.start_us,
                    moved: kept.moved.then_some(said),
                },
                format!(
                    "{word} was cut, so it is at the next word kept, {} \"{}\"",
                    speech.name(voice, &found.id),
                    found.text
                ),
            )))
        }
        _ => Err("give one of `atWord` or `atUs`".into()),
    }
}

/// `wanted` with its words as times, and what moved or was left out for a cut, a line each.
fn on_the_timeline(
    ctx: &Ctx,
    wanted: Vec<PartArg>,
    stream: Option<String>,
) -> Result<(Vec<PartInput>, Vec<String>), String> {
    let by_word = wanted.iter().any(|p| {
        p.at_word.is_some()
            || p.said_word.is_some()
            || p.answers.iter().any(|a| a.at_word.is_some())
    });
    let speech = match by_word {
        true => Some(super::actions::speech(ctx, stream.as_deref())?),
        false => None,
    };
    let speech = speech.as_ref();
    let mut notes = Vec::new();
    let mut starts: Vec<At> = Vec::new();
    let mut read: Vec<(PartInput, Vec<At>)> = Vec::new();
    for part in wanted {
        let title = part.title.trim().to_string();
        let named = |e: String| format!("\"{title}\": {e}");
        let Some((start, why)) = at(speech, part.at_word.as_deref(), part.at_us).map_err(named)?
        else {
            notes.push(named(
                "left out, nothing said from its first word on is kept".into(),
            ));
            continue;
        };
        if start.moved.is_some() {
            notes.push(named(why));
        }
        // Where the title is said only shapes the card: a cut word just moves.
        let said_us = match &part.said_word {
            Some(word) => at(speech, Some(word), None)
                .map_err(named)?
                .map(|(said, _)| said.us.max(start.us)),
            None => None,
        };
        let (mut answers, mut answers_at) = (Vec::new(), Vec::new());
        for answer in &part.answers {
            match at(speech, answer.at_word.as_deref(), answer.at_us).map_err(named)? {
                Some((when, why)) => {
                    if when.moved.is_some() {
                        notes.push(named(format!("its answer: {why}")));
                    }
                    answers.push(AnswerInput {
                        at_us: when.us,
                        is_true: answer.is_true,
                        quick: answer.quick,
                    });
                    answers_at.push(when);
                }
                None => notes.push(named(
                    "an answer left out, nothing said from its word on is kept".into(),
                )),
            }
        }
        starts.push(start);
        read.push((
            PartInput {
                kind: part.kind,
                number: part.number,
                title: title.clone(),
                at_us: start.us,
                said_us,
                answers,
            },
            answers_at,
        ));
    }
    // A part whose words are gone up to where another starts is gone too; an answer moved past
    // the next part's start would settle the wrong one.
    let mut out = Vec::with_capacity(read.len());
    for (n, (mut part, answers_at)) in read.into_iter().enumerate() {
        let gone = starts[n].moved.is_some_and(|said| {
            starts.iter().enumerate().any(|(o, other)| {
                o != n
                    && other.us.abs_diff(starts[n].us) < SAME_US
                    && other.moved.is_none_or(|later| later > said)
            })
        });
        if gone {
            notes.push(format!(
                "\"{}\": left out, it was cut up to where the next part starts",
                part.title
            ));
            continue;
        }
        let next = starts
            .iter()
            .map(|s| s.us)
            .filter(|&us| us > part.at_us)
            .min()
            .unwrap_or(u64::MAX);
        let mut whens = answers_at.iter();
        let title = part.title.clone();
        part.answers.retain(|_| {
            let ok = whens
                .next()
                .is_none_or(|w| w.moved.is_none() || (w.us < next && w.us > part.at_us));
            if !ok {
                notes.push(format!(
                    "\"{title}\": its answer was cut up to another part's words, so it was left out"
                ));
            }
            ok
        });
        out.push(part);
    }
    Ok((out, notes))
}

fn line(part: &PartPlaced) -> String {
    let mut pieces: Vec<String> = part
        .pieces
        .iter()
        .map(|p| {
            format!(
                "{} {}{}{}",
                p.name,
                clock(p.at_us),
                p.sound
                    .as_ref()
                    .map_or(String::new(), |s| format!(" (sound {s})")),
                if p.kept { " (as it was)" } else { "" }
            )
        })
        .collect();
    if pieces.is_empty() {
        pieces.push("nothing placed".into());
    }
    let mut line = format!(
        "{} \"{}\" {}: {}.",
        part.label,
        part.title,
        clock(part.at_us),
        pieces.join(", ")
    );
    for note in &part.notes {
        line.push_str(&format!(" {note}."));
    }
    line
}

fn parts(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: PartsArgs = params(args)?;
    let before = opened(ctx)?;
    let Some(wanted) = args.parts else {
        return text(listed(ctx)?);
    };
    let had = with_reader(ctx.state, |r| Ok(r.document().parts.len()))?;
    let count = wanted.len();
    let (list, notes) = on_the_timeline(ctx, wanted, args.stream)?;
    if count > 0 && list.is_empty() {
        return Err(format!("No part was placed. {}.", notes.join(". ")));
    }
    if count == 0 && had == 0 {
        return Err("The list is empty and no part was placed before".into());
    }
    let placed = project_parts_place_impl(ctx.state, before.handle.clone(), before.revision, list)?;
    let mut lines: Vec<String> = match placed.parts.is_empty() {
        true => vec!["Took away what the parts had placed.".into()],
        false => placed.parts.iter().map(line).collect(),
    };
    lines.extend(notes.into_iter().map(|n| format!("{n}.")));
    lines.extend(placed.notes);
    if before.revision == placed.project.revision {
        lines.push("Nothing changed: the list is the same as before.".into());
        return text(lines.join("\n"));
    }
    text(applied(ctx, "parts", &before, lines)?)
}

/// The list as it is, a line each, and what the preset gives.
fn listed(ctx: &Ctx) -> Result<String, String> {
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        let preset = crate::preset::of(document);
        let kinds: Vec<&str> = preset.parts.iter().map(|p| p.kind.plural()).collect();
        let mut lines = vec![match kinds.is_empty() {
            true => format!("The preset {} gives nothing for parts.", preset.name),
            false => format!(
                "The preset {} places things for {}.",
                preset.name,
                kinds.join(", ")
            ),
        }];
        let when = |a: &crate::parts::Anchor| a.edited(document).map_or("cut".into(), clock);
        for part in &document.parts {
            let answers: Vec<String> = part
                .answers
                .iter()
                .map(|a| {
                    format!(
                        ", {} {}",
                        if a.is_true { "confirmed" } else { "busted" },
                        when(&a.at)
                    )
                })
                .collect();
            lines.push(format!(
                "{} {} \"{}\" {}{}",
                part.kind.name(),
                part.number,
                part.title,
                when(&part.at),
                answers.concat()
            ));
        }
        if document.parts.is_empty() {
            lines.push("No parts yet.".into());
        }
        Ok(lines.join("\n"))
    })
}

#[cfg(test)]
mod tests {
    use crate::mcp::tests_support::lesson;
    use crate::mcp::tools::{find, Ctx, Output};
    use serde_json::{json, Value};

    fn call(ctx: &Ctx, name: &str, args: Value) -> Result<String, String> {
        let out = (find(name).unwrap().run)(ctx, args)?;
        Ok(out
            .into_iter()
            .filter_map(|o| match o {
                Output::Text(text) => Some(text),
                _ => None,
            })
            .collect())
    }

    /// "Hello um there. So next step now.", 4 s, on the GTA 6 preset with "um" cut.
    #[test]
    fn an_agent_places_the_myths_by_word_and_hears_what_moved() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let place = |parts: Value| call(&ctx, "parts", json!({ "parts": parts }));
        // On a preset with nothing for parts it says so and changes nothing.
        let none = place(json!([{ "title": "A", "atWord": "w-0" }])).unwrap_err();
        assert!(none.contains("gives nothing for myths"), "{none}");
        call(
            &ctx,
            "library",
            json!({ "kind": "preset", "op": "use", "name": "GTA 6" }),
        )
        .unwrap();
        call(&ctx, "fillers", json!({})).unwrap();

        let out = place(json!([
            { "title": "There", "atWord": "w-1", "number": 3,
              "answers": [{ "atWord": "w-6", "isTrue": false }] },
        ]))
        .unwrap();
        assert!(out.contains("Myth #3 \"There\""), "{out}");
        assert!(
            out.contains("w-1 was cut, so it is at the next word kept, w-2 \"there.\""),
            "{out}"
        );
        assert!(out.contains("verdict busted"), "{out}");
        // No screen plays in this project: the build-up can't go anywhere and that is told.
        assert!(out.contains("no build-up: no screen recording"), "{out}");
        let list = call(&ctx, "parts", json!({})).unwrap();
        assert!(
            list.contains("places things for myths") && list.contains("myth 3 \"There\""),
            "{list}"
        );
        let same = place(json!([
            { "title": "There", "atWord": "w-2", "number": 3,
              "answers": [{ "atWord": "w-6", "isTrue": false }] },
        ]))
        .unwrap();
        assert!(same.contains("(as it was)"), "{same}");

        // One whose words are gone up to another's start is left out, not put on top of it.
        let out = place(json!([
            { "title": "Um", "atWord": "w-1" },
            { "title": "There", "atWord": "w-2" },
        ]))
        .unwrap();
        assert!(out.contains("\"Um\": left out, it was cut up to"), "{out}");
        assert!(place(json!([{ "title": "A", "atWord": "w-99" }]))
            .unwrap_err()
            .contains("No word w-99"));
        assert!(place(json!([{ "title": "A" }]))
            .unwrap_err()
            .contains("give one of"));
        let gone = place(json!([])).unwrap();
        assert!(gone.contains("Took away"), "{gone}");
        assert!(place(json!([])).is_err(), "nothing left to take away");
    }

    /// With key lines only, the lines a myth is said and answered on show in the video, and
    /// the caption list and the timeline's track say so, though no word on them is marked.
    #[test]
    fn the_caption_list_shows_a_myths_key_lines() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(
            &ctx,
            "library",
            json!({ "kind": "preset", "op": "use", "name": "GTA 6" }),
        )
        .unwrap();
        let before = call(&ctx, "captions", json!({})).unwrap();
        assert!(before.contains("Key lines only: 0 of"), "{before}");
        assert!(!before.contains("(key)"), "{before}");
        call(
            &ctx,
            "parts",
            json!({ "parts": [{ "title": "Next step", "atWord": "w-3",
                "answers": [{ "atWord": "w-6", "isTrue": true }] }] }),
        )
        .unwrap();
        let after = call(&ctx, "captions", json!({})).unwrap();
        assert!(
            after.contains("where a myth is said or answered"),
            "{after}"
        );
        assert!(after.contains("(key)"), "{after}");
        let handle = super::opened(&ctx).unwrap().handle;
        let track =
            crate::commands::transcript::project_caption_cues_impl(&host.state, handle, None)
                .unwrap();
        let keys: Vec<&str> = track
            .cues
            .iter()
            .filter(|c| c.key)
            .map(|c| c.text.as_str())
            .collect();
        assert!(!keys.is_empty(), "{:?}", track.cues);
        assert!(track.cues.iter().all(|c| c.emphasis.is_none()));
    }

    /// A cut after the parts were placed places them again, in the cut's own undo step.
    #[test]
    fn a_cut_places_the_parts_again_in_its_own_step() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let mut ctx = Ctx::new(&host, "claude-code", false);
        let run = |ctx: &mut Ctx, name: &str, args: Value| -> String {
            crate::mcp::tools::call(find(name).unwrap(), ctx, args)
                .unwrap()
                .into_iter()
                .filter_map(|o| match o {
                    Output::Text(text) => Some(text),
                    _ => None,
                })
                .collect()
        };
        run(
            &mut ctx,
            "library",
            json!({ "kind": "preset", "op": "use", "name": "GTA 6" }),
        );
        run(
            &mut ctx,
            "parts",
            json!({ "parts": [{ "title": "Next step", "atWord": "w-4",
                "answers": [{ "atWord": "w-6", "isTrue": false }] }] }),
        );
        let placed = ctx
            .state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .clone();
        let out = run(&mut ctx, "fillers", json!({}));
        assert!(!out.contains("could not be placed again"), "{out}");
        let opened = ctx.state.opened_project.lock();
        let reader = opened.as_ref().unwrap();
        assert!(reader.document().duration_us() < placed.duration_us());
        assert!(!reader.document().parts.is_empty());
        drop(opened);
        // One undo takes the cut and what came of it back together.
        run(&mut ctx, "undo", json!({}));
        let back = ctx
            .state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .clone();
        assert_eq!(back.sequence, placed.sequence);
        assert_eq!(back.parts, placed.parts);
        // Redo brings the cut back as it was, and makes no new step of its own: undo still
        // goes back to before the cut, and the redo after it still works.
        let out = run(&mut ctx, "redo", json!({}));
        assert!(!out.contains("placed the video's parts again"), "{out}");
        let redone = |ctx: &Ctx| {
            let opened = ctx.state.opened_project.lock();
            opened.as_ref().unwrap().document().clone()
        };
        let cut = redone(&ctx);
        assert!(cut.duration_us() < placed.duration_us());
        run(&mut ctx, "undo", json!({}));
        assert_eq!(redone(&ctx).sequence, placed.sequence);
        run(&mut ctx, "redo", json!({}));
        assert_eq!(redone(&ctx).sequence, cut.sequence);
        assert_eq!(redone(&ctx).parts, cut.parts);
    }

    /// A proposed cut under a myth's verdict is cut whole when accepted, and its answer says no
    /// part of it stays: the verdict the app placed comes back after the cut.
    #[test]
    fn a_proposed_cut_under_a_placed_verdict_is_cut_whole() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(
            &ctx,
            "library",
            json!({ "kind": "preset", "op": "use", "name": "GTA 6" }),
        )
        .unwrap();
        call(
            &ctx,
            "parts",
            json!({ "parts": [{ "title": "Next step", "atWord": "w-4",
                "answers": [{ "atWord": "w-6", "isTrue": false }] }] }),
        )
        .unwrap();
        let document = || {
            let opened = ctx.state.opened_project.lock();
            opened.as_ref().unwrap().document().clone()
        };
        let placed = document();
        let card = placed.parts[0]
            .placed
            .iter()
            .find(|p| p.piece == crate::parts::Piece::Verdict)
            .unwrap();
        let (_, clip) = placed.sequence.clip(&card.id).unwrap();
        let (start, end) = (clip.start_us + 500_000, clip.start_us + 900_000);
        let proposed = call(
            &ctx,
            "propose_cuts",
            json!({ "expectedRevision": placed.revision, "reason": "A filler",
                    "cuts": [{ "startUs": start, "endUs": end }] }),
        )
        .unwrap();
        assert!(!proposed.contains("stays"), "{proposed}");
        let batch = proposed
            .split_whitespace()
            .find(|w| w.starts_with("b-"))
            .unwrap()
            .trim_end_matches('.')
            .to_string();
        let handle = super::opened(&ctx).unwrap().handle;
        crate::commands::proposals::proposal_accept_impl(
            &host.state,
            handle,
            placed.revision,
            batch,
            None,
            false,
        )
        .unwrap();
        let after = document();
        // The recording's own track: the verdict back at full length may end where it did.
        let recording = placed
            .sequence
            .tracks
            .iter()
            .find(|t| t.clips.first().is_some_and(|c| c.start_us == 0))
            .unwrap()
            .id
            .clone();
        let played = |d: &crate::project::revision::EditDocument| {
            let track = d.sequence.track(&recording).unwrap();
            track.clips.iter().map(|c| c.duration_us).sum::<u64>()
        };
        assert_eq!(played(&after), played(&placed) - (end - start));
        let card = after.parts[0]
            .placed
            .iter()
            .find(|p| p.piece == crate::parts::Piece::Verdict)
            .expect("the verdict is back");
        assert!(after.sequence.clip(&card.id).is_some() && !card.lifted);
    }

    /// The list on a COPY of a real project: `AEROEDITS_PARTS_PROJECT=<copy>
    /// AEROEDITS_PARTS_LIST=<the tool's arguments, a JSON file> AEROEDITS_SMOKE_DIR=<out>`, and
    /// `AEROEDITS_GRAPHICS_RUNTIME` for the frames. The copy ends as it began, by undo.
    #[test]
    #[ignore]
    fn probe_parts_on_a_copy() {
        let project = std::env::var("AEROEDITS_PARTS_PROJECT").unwrap();
        let list = std::fs::read(std::env::var("AEROEDITS_PARTS_LIST").unwrap()).unwrap();
        let list: Value = serde_json::from_slice(&list).unwrap();
        let out = std::path::PathBuf::from(std::env::var("AEROEDITS_SMOKE_DIR").unwrap());
        let host = crate::mcp::tests_support::BareHost::default();
        crate::commands::open_project_impl(&host.state, project).unwrap();
        let ctx = Ctx::new(&host, "claude-code", false);
        let preset = json!({ "kind": "preset", "op": "use", "name": "GTA 6" });
        eprintln!("{}", call(&ctx, "library", preset).unwrap());
        let state = || {
            let opened = host.state.opened_project.lock();
            opened.as_ref().unwrap().document().clone()
        };
        let before = state();
        // Measured once per computer; here the settings folder is always new.
        let began = std::time::Instant::now();
        crate::sound_library::list(&crate::sound_library::dir()).unwrap();
        eprintln!("the sounds, measured in {:.1?}", began.elapsed());
        for _ in 0..2 {
            let began = std::time::Instant::now();
            eprintln!("{}", call(&ctx, "parts", list.clone()).unwrap());
            eprintln!("in {:.1?}", began.elapsed());
        }
        let placed = state();
        let ids = placed.parts.iter().flat_map(|p| &p.placed).map(|p| &p.id);
        let clips = ids.filter_map(|id| placed.sequence.clip(id));
        let shown = clips.filter(|(t, _)| t.kind == crate::sequence::TrackKind::Video);
        let mut moments: Vec<u64> = shown.map(|(_, c)| c.start_us + c.duration_us / 2).collect();
        moments.sort_unstable();
        for short in [None, Some("vertical")] {
            let args = json!({ "moments": moments, "short": short });
            match (find("frame_render").unwrap().run)(&ctx, args) {
                Ok(made) => {
                    for (n, o) in made.into_iter().enumerate() {
                        let name = format!("parts-copy-{}-{n}", short.unwrap_or("wide"));
                        match o {
                            Output::Text(text) => eprintln!("{text}"),
                            Output::Png(b) => std::fs::write(out.join(name + ".png"), b).unwrap(),
                            Output::Jpeg(b) => std::fs::write(out.join(name + ".jpg"), b).unwrap(),
                        }
                    }
                }
                Err(why) => eprintln!("{short:?}: {why}"),
            }
        }
        eprintln!("check: {}", call(&ctx, "check", json!({})).unwrap());
        // `AEROEDITS_PARTS_AT=<microseconds, by comma>`: those moments whole.
        let at = std::env::var("AEROEDITS_PARTS_AT").unwrap_or_default();
        for at in at.split(',').filter_map(|at| at.parse::<u64>().ok()) {
            let args = json!({ "atUs": at, "width": 1600 });
            for o in (find("frame_render").unwrap().run)(&ctx, args).unwrap() {
                if let Output::Png(b) | Output::Jpeg(b) = o {
                    std::fs::write(out.join(format!("parts-copy-at-{at}.png")), b).unwrap();
                }
            }
        }
        eprintln!("{}", call(&ctx, "undo", json!({})).unwrap());
        assert_eq!(
            state().sequence,
            before.sequence,
            "one undo takes it all back"
        );
    }
}
