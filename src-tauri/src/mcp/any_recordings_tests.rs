//! REC-1: an edit made of six recordings, in mixed order. Every pass finds what was planted in
//! each of them, and a word is always one word.
use super::actions::{speech, word_edited_us};
use super::tests_support::{recordings, BareHost};
use super::tools::{with_reader, Ctx, Output};
use crate::transcript::store;
use serde_json::{json, Value};

const S: u64 = 1_000_000;
/// The order the six play in, by their number.
const ORDER: [usize; 6] = [3, 0, 5, 1, 4, 2];
const NAMES: [&str; 6] = ["Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot"];

fn call(ctx: &Ctx, name: &str, args: Value) -> Result<String, String> {
    let tool = super::tools::find(name).unwrap();
    (tool.run)(ctx, args).map(|outputs| {
        outputs
            .into_iter()
            .filter_map(|o| match o {
                Output::Text(text) => Some(text),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// The host and each recording's sound, by its number; `None` without FFmpeg.
fn six(dir: &std::path::Path) -> Option<(BareHost, Vec<String>)> {
    crate::media::ffmpeg::available().then(|| recordings(dir, &NAMES, &ORDER))
}

fn length(ctx: &Ctx) -> u64 {
    with_reader(ctx.state, |r| Ok(r.document().duration_us())).unwrap()
}

fn revision(ctx: &Ctx) -> u64 {
    with_reader(ctx.state, |r| Ok(r.document().revision)).unwrap()
}

#[test]
fn the_transcript_is_all_of_it_in_play_order_with_each_words_recording() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, keys)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", false);
    let said = call(&ctx, "transcript_get", json!({})).unwrap();
    let at: Vec<usize> = ORDER
        .iter()
        .map(|&n| {
            let line = format!("{}:w-0..w-2 {} um there.", keys[n], NAMES[n]);
            said.find(&line)
                .unwrap_or_else(|| panic!("no {line} in\n{said}"))
        })
        .collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{said}");
    assert!(said.contains("6 recordings"), "{said}");
    // One alone keeps its words' names, which work everywhere else.
    let one = call(&ctx, "transcript_get", json!({ "stream": keys[4] })).unwrap();
    assert!(
        one.contains(&format!("{}:w-0", keys[4])) && !one.contains("Alpha"),
        "{one}"
    );
}

#[test]
fn a_bare_word_that_fits_several_is_refused_with_the_choices() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, keys)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", false);
    let refused = word_edited_us(&ctx, None, "w-0").unwrap_err();
    assert!(refused.contains("6 recordings"), "{refused}");
    for (key, name) in keys.iter().zip(NAMES) {
        assert!(
            refused.contains(&format!("{key}:w-0 (\"{name}\")")),
            "{refused}"
        );
    }
    // Named, each is where its recording plays; `stream` still narrows a bare one.
    for (place, &n) in ORDER.iter().enumerate() {
        let start = place as u64 * 4 * S;
        assert_eq!(
            word_edited_us(&ctx, None, &format!("{}:w-0", keys[n])),
            Ok(start)
        );
        assert_eq!(word_edited_us(&ctx, Some(&keys[n]), "w-0"), Ok(start));
    }
    let speech = speech(&ctx, None).unwrap();
    assert!(speech
        .find("nowhere.mic:w-0")
        .err()
        .unwrap()
        .contains(&keys[0]));
    let across = (format!("{}:w-0", keys[0]), format!("{}:w-6", keys[1]));
    assert!(speech.find_span(&across.0, &across.1).is_err());
}

#[test]
fn fillers_are_cut_from_every_recording_in_one_undo_step() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, keys)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", false);
    let before = length(&ctx);
    let list = json!({ "apply": false, "review": "in-house" });
    let found = call(&ctx, "fillers", list).unwrap();
    for key in &keys {
        assert!(
            found.contains(&format!("Found 1 filler and 0 retakes in {key}")),
            "{found}"
        );
    }
    assert_eq!(length(&ctx), before);
    let cut = call(&ctx, "fillers", json!({ "review": "in-house" })).unwrap();
    assert!(cut.contains("Cut them all."), "{cut}");
    let left = speech(&ctx, None).unwrap().words();
    assert!(left.iter().all(|w| w.3 != "um"), "{left:?}");
    assert_eq!(left.len(), 6 * 6);
    assert!(length(&ctx) < before);
    call(&ctx, "undo", json!({})).unwrap();
    assert_eq!(length(&ctx), before, "one undo brings all six back");
}

#[test]
fn one_batch_cuts_words_of_several_recordings() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, keys)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", true);
    let cuts: Vec<Value> = keys
        .iter()
        .map(|key| json!({ "fromWord": format!("{key}:w-3"), "toWord": "w-5" }))
        .collect();
    let ask = |cuts: Value| {
        call(
            &ctx,
            "propose_cuts",
            json!({ "expectedRevision": revision(&ctx), "reason": "Said before", "cuts": cuts }),
        )
    };
    let refused = ask(json!([{ "fromWord": "w-3" }])).unwrap_err();
    assert!(refused.contains("6 recordings"), "{refused}");
    let said = ask(json!(cuts)).unwrap();
    for key in &keys {
        assert!(said.contains(&format!("{key}:w-3..w-5")), "{said}");
    }
    // Autopilot cut them at once.
    let left = speech(&ctx, None).unwrap().words();
    assert_eq!(left.len(), 6 * 4, "{left:?}");
    assert!(left.iter().all(|w| w.3 != "next"), "{left:?}");
}

/// 25 Dec: a cut over graphics said 0:37 and left 2:46, as it never goes through one.
#[test]
fn a_cut_over_a_graphic_says_what_it_really_takes() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, _)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", true);
    let graphic = json!({ "template": "key-point", "atUs": 5 * S, "lengthUs": 2 * S });
    call(&ctx, "graphic_add", json!({ "items": [graphic] })).unwrap();
    let before = length(&ctx);
    let said = call(
        &ctx,
        "propose_cuts",
        json!({ "expectedRevision": revision(&ctx), "reason": "r",
                "cuts": [{ "startUs": 4 * S, "endUs": 12 * S }] }),
    )
    .unwrap();
    assert!(
        said.contains("6.0 s shorter") && said.contains("2.0 s of that stays"),
        "{said}"
    );
    // CUT-2: and which words stay under it.
    assert!(said.contains("These words stay and play: \""), "{said}");
    assert_eq!(length(&ctx), before - 6 * S);
}

#[test]
fn chapters_fixes_and_the_plan_take_words_of_every_recording() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, keys)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", false);
    let named = |n: usize, id: &str| format!("{}:{id}", keys[n]);
    let set: Vec<Value> = ORDER
        .iter()
        .map(|&n| json!({ "title": NAMES[n], "atWord": named(n, "w-0") }))
        .collect();
    let said = call(&ctx, "chapters", json!({ "set": set })).unwrap();
    for (place, &n) in ORDER.iter().enumerate() {
        assert!(
            said.contains(&format!("0:{:02}.00 {}", place * 4, NAMES[n])),
            "{said}"
        );
    }
    // A fix in each, together; one wrong name and none is made.
    let fix = |id: &str| -> Vec<Value> {
        (0..6)
            .map(|n| json!({ "word": named(n, id), "text": format!("Fixed{n}") }))
            .collect()
    };
    let mut wrong = fix("w-6");
    wrong.push(json!({ "word": named(2, "w-99"), "text": "x" }));
    assert!(call(&ctx, "transcript_fix", json!({ "fixes": wrong })).is_err());
    let texts = |ctx: &Ctx| -> Vec<String> {
        with_reader(ctx.state, |reader| {
            keys.iter()
                .map(|key| {
                    let words = store::load_transcript(reader.root(), key)?.unwrap().words;
                    Ok(words[6].text.clone())
                })
                .collect()
        })
        .unwrap()
    };
    assert!(texts(&ctx).iter().all(|t| t == "now."));
    call(&ctx, "transcript_fix", json!({ "fixes": fix("w-6") })).unwrap();
    assert_eq!(
        texts(&ctx),
        (0..6).map(|n| format!("Fixed{n}")).collect::<Vec<_>>()
    );
    let rows: Vec<String> = (0..6)
        .map(|n| format!("| {}..w-2 |", named(n, "w-0")))
        .collect();
    call(
        &ctx,
        "plan",
        json!({ "op": "write", "text": rows.join("\n") }),
    )
    .unwrap();
    let plan = call(&ctx, "plan", json!({})).unwrap();
    for (place, &n) in ORDER.iter().enumerate() {
        let at = format!("{}..w-2 0:{:02}.00-", named(n, "w-0"), place * 4);
        assert!(plan.contains(&at), "{at} in {plan}");
    }
}

#[test]
fn the_review_goes_through_every_recording_and_knows_cuts_by_their_stamp() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, keys)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", false);
    let mut args = json!({ "review": "thorough" });
    let mut stamps = Vec::new();
    for (n, key) in keys.iter().enumerate() {
        let page = call(&ctx, "fillers_review", args.clone()).unwrap();
        assert!(
            page.contains(&format!("{key} (recording {} of 6)", n + 1)),
            "{page}"
        );
        let stamp = page.split("stamp ").nth(1).unwrap();
        stamps.push(stamp.split([')', ',']).next().unwrap().to_string());
        match keys.get(n + 1) {
            Some(next) => {
                assert!(page.contains(&format!("`stream: \"{next}\"`")), "{page}");
                args = json!({ "review": "thorough", "stream": next });
            }
            None => assert!(!page.contains("next recording"), "{page}"),
        }
    }
    let cut = json!({ "type": "filler", "from": 0, "to": 0, "why": "a test" });
    let saved = call(
        &ctx,
        "fillers_review",
        json!({ "cuts": [cut], "stamp": stamps[4] }),
    )
    .unwrap();
    assert!(
        saved.contains(&format!("in-house review of {}", keys[4])),
        "{saved}"
    );
}

#[test]
fn a_clip_gathers_words_and_time_from_any_of_them() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, keys)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", false);
    let asset = |n: usize| keys[n].split('.').next().unwrap().to_string();
    let pieces: Vec<Value> = [5, 0, 2]
        .iter()
        .map(|&n| json!({ "fromWord": format!("{}:w-0", keys[n]), "toWord": "w-5" }))
        .collect();
    let made = json!({ "op": "create", "title": "Three", "pieces": pieces, "scenes": false });
    call(&ctx, "clips", made).unwrap();
    // By time over the joins of three recordings: a piece of each.
    let made = json!({ "op": "create", "title": "Over", "fromUs": 3 * S, "toUs": 9 * S,
                       "scenes": false });
    call(&ctx, "clips", made).unwrap();
    let played = |title: &str| -> Vec<String> {
        with_reader(ctx.state, |reader| {
            let document = reader.document();
            let clip = document.shorts.iter().find(|s| s.title == title).unwrap();
            Ok(clip
                .pieces
                .iter()
                .map(|p| {
                    crate::shorts::piece_asset(document, clip, p)
                        .unwrap()
                        .to_string()
                })
                .collect())
        })
        .unwrap()
    };
    assert_eq!(played("Three"), [asset(5), asset(0), asset(2)]);
    assert_eq!(played("Over"), [asset(3), asset(0), asset(5)]);
    // GAM-1: another in between, and one piece shorter; the others stay as they were.
    let length = |title: &str| -> u64 {
        with_reader(ctx.state, |reader| {
            let shorts = &reader.document().shorts;
            let clip = shorts.iter().find(|s| s.title == title).unwrap();
            Ok(clip.edit.as_ref().unwrap().sequence.duration_us())
        })
        .unwrap()
    };
    let before = length("Three");
    let add = json!({ "op": "add", "clip": "Three", "piece": 2,
                      "fromWord": format!("{}:w-3", keys[4]), "toWord": "w-6" });
    call(&ctx, "clips", add).unwrap();
    assert_eq!(played("Three"), [asset(5), asset(4), asset(0), asset(2)]);
    let grown = length("Three");
    assert_eq!(grown, before + 2_300_000);
    let trim = json!({ "op": "trim", "clip": "Three", "piece": 3,
                       "fromWord": format!("{}:w-3", keys[0]), "toWord": "w-5" });
    call(&ctx, "clips", trim).unwrap();
    assert_eq!(played("Three"), [asset(5), asset(4), asset(0), asset(2)]);
    assert_eq!(length("Three"), grown - 1_600_000);
    // Longer than it was: the rest comes from the video. Words another piece plays are refused.
    let trim = json!({ "op": "trim", "clip": "Three", "piece": 3,
                       "fromWord": format!("{}:w-1", keys[0]), "toWord": "w-6" });
    call(&ctx, "clips", trim).unwrap();
    assert_eq!(
        length("Three"),
        grown - (2_390_000 - 0) + (3_900_000 - 350_000)
    );
    let twice = json!({ "op": "trim", "clip": "Three", "piece": 1,
                        "fromWord": format!("{}:w-2", keys[2]), "toWord": "w-6" });
    let refused = call(&ctx, "clips", twice).unwrap_err();
    assert!(refused.contains("Another piece"), "{refused}");
    // Something loud or a reaction is looked for in each.
    let fixes: Vec<Value> = keys
        .iter()
        .map(|key| json!({ "word": format!("{key}:w-6"), "text": "wow." }))
        .collect();
    call(&ctx, "transcript_fix", json!({ "fixes": fixes })).unwrap();
    let lively = call(&ctx, "clips", json!({ "op": "lively" })).unwrap();
    for key in &keys {
        assert!(lively.contains(&format!("{key}:")), "{key} in {lively}");
    }
}

/// Six screen-and-camera recordings of 10 s, playing one after another in [`ORDER`].
fn six_recordings() -> crate::project::revision::EditDocument {
    let recording = |n: usize| crate::sequence::tests::recording(&format!("rec-{n}"), 10 * S, &[]);
    let mut document =
        crate::project::revision::EditDocument::from_recording(recording(ORDER[0])).unwrap();
    let first = document.sequence.clone();
    for (place, &n) in ORDER.iter().enumerate().skip(1) {
        document.assets.push(recording(n));
        for (track, from) in document.sequence.tracks.iter_mut().zip(&first.tracks) {
            for clip in &from.clips {
                let mut clip = clip.clone();
                clip.asset = format!("rec-{n}");
                clip.id = format!("{}-{n}", clip.id);
                clip.link = clip.link.map(|l| format!("{l}-{n}"));
                clip.start_us += place as u64 * 10 * S;
                track.clips.push(clip);
            }
        }
    }
    document
}

#[test]
fn a_stretch_by_time_has_a_piece_of_every_recording_it_runs_over() {
    let document = six_recordings();
    let over = crate::shorts::recordings_over(&document, "rec-0", 5 * S, 55 * S).unwrap();
    let whole = |n: usize| (format!("rec-{n}"), 0, 10 * S);
    assert_eq!(
        over,
        [
            ("rec-3".to_string(), 5 * S, 10 * S),
            whole(0),
            whole(5),
            whole(1),
            whole(4),
            ("rec-2".to_string(), 0, 5 * S)
        ]
    );
    assert!(crate::shorts::recordings_over(&document, "rec-0", 55 * S, 65 * S).is_none());
}

/// Layouts are picked in each recording a clip or the video plays, not in the first one only,
/// and only what it opens on gets the opening shot.
#[test]
fn layouts_are_picked_in_every_recording() {
    let document = six_recordings();
    let picked = crate::commands::picked_in(&document, None);
    let video: Vec<&str> = picked.iter().map(|(media, _)| media.as_str()).collect();
    assert_eq!(
        video,
        ["rec-3", "rec-0", "rec-5", "rec-1", "rec-4", "rec-2"]
    );
    assert!(
        picked.iter().all(|(_, sections)| *sections > 0),
        "{picked:?}"
    );
    let mut clip = crate::shorts::new_clip(&document, "rec-4".into(), S, 5 * S, "Any".into());
    for n in [2, 4, 0] {
        let (a, b) = if n == 4 {
            (6 * S, 9 * S)
        } else {
            (2 * S, 6 * S)
        };
        crate::shorts::add_piece(&document, &mut clip, &format!("rec-{n}"), a, b).unwrap();
    }
    let picked = crate::commands::picked_in(&document, Some(&clip));
    let media: Vec<&str> = picked.iter().map(|(media, _)| media.as_str()).collect();
    assert_eq!(media, ["rec-4", "rec-2", "rec-0"]);
    assert!(
        picked.iter().all(|(_, sections)| *sections > 0),
        "{picked:?}"
    );
}

/// The check and the list of cuts to hear go through every recording's cuts.
#[test]
fn the_cuts_of_every_recording_are_checked() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, keys)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", true);
    // In each, all between "there." and "now." goes but 0.1 s of silence: a blip.
    let mut cuts = Vec::new();
    for place in 0..6u64 {
        let at = place * 4 * S;
        cuts.push(json!({ "startUs": at + 800_000, "endUs": at + 2_600_000 }));
        cuts.push(json!({ "startUs": at + 2_700_000, "endUs": at + 3_000_000 }));
    }
    let ask = json!({ "expectedRevision": revision(&ctx), "reason": "r", "cuts": cuts });
    call(&ctx, "propose_cuts", ask).unwrap();
    let (blips, risky) = with_reader(ctx.state, |reader| {
        let (root, document) = (reader.root(), reader.document());
        let blips = crate::check::run(root, document, &[])
            .findings
            .iter()
            .filter(|f| f.kind == crate::check::Kind::Fragment)
            .count();
        Ok((blips, crate::joins::risky(root, document, 50)))
    })
    .unwrap();
    assert_eq!(blips, 6, "one in each of {keys:?}");
    // Each has its cuts in the list, in the order they play.
    let each = |place: u64| {
        let from = place * 1_900_000;
        risky
            .iter()
            .any(|(at, _)| (from..from + 1_900_000).contains(at))
    };
    assert!((0..6).all(each), "{risky:?}");
}

/// `REC1_PROJECT=<a COPY of a project folder>`: what each pass finds in every recording of a
/// real edit, and how long it takes. It changes the copy's cached files at most, never the edit.
#[test]
#[ignore]
fn a_copy_of_a_real_edit() {
    let folder = std::env::var("REC1_PROJECT").expect("REC1_PROJECT: a copy of a project");
    let host = BareHost::default();
    crate::commands::open_project_impl(&host.state, folder).unwrap();
    let ctx = Ctx::new(&host, "test", false);
    let before = revision(&ctx);
    let timed = |what: &str, args: Value| {
        let start = std::time::Instant::now();
        let said = call(&ctx, what, args.clone());
        eprintln!("== {what} {args}: {} ms", start.elapsed().as_millis());
        match said {
            Ok(said) => eprintln!("{}", said.chars().take(4000).collect::<String>()),
            Err(why) => eprintln!("refused: {why}"),
        }
    };
    let start = std::time::Instant::now();
    let speech = speech(&ctx, None).unwrap();
    for (voice, words) in speech.kept() {
        eprintln!("{}: {} words kept", voice.key, words.len());
    }
    eprintln!("read in {} ms", start.elapsed().as_millis());
    timed("transcript_get", json!({ "toUs": 20 * S }));
    timed("fillers", json!({ "apply": false, "review": "in-house" }));
    timed("silence", json!({ "apply": false, "mode": "gaps" }));
    timed("clips", json!({ "op": "lively" }));
    timed("layouts", json!({ "op": "pick", "apply": false }));
    timed("check", json!({}));
    timed("moments", json!({ "op": "find", "ai": false }));
    assert_eq!(revision(&ctx), before);
}

/// Six recordings of an hour each (9,000 words): what reading all of them costs a pass.
#[test]
#[ignore]
fn six_long_recordings_are_read_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let (host, keys) = recordings(dir.path(), &NAMES, &ORDER);
    let ctx = Ctx::new(&host, "test", false);
    with_reader(ctx.state, |reader| {
        for key in &keys {
            let mut transcript = store::load_transcript(reader.root(), key)?.unwrap();
            let word = transcript.words[0].clone();
            transcript.words = (0..9_000u64)
                .map(|i| crate::transcript::TranscriptWord {
                    id: format!("w-{i}"),
                    source_start_us: i * 400_000,
                    source_end_us: i * 400_000 + 300_000,
                    ..word.clone()
                })
                .collect();
            store::save_transcript(reader.root(), &transcript)?;
        }
        Ok(())
    })
    .unwrap();
    let start = std::time::Instant::now();
    let speech = speech(&ctx, None).unwrap();
    let read = start.elapsed().as_millis();
    let words = speech.words().len();
    eprintln!(
        "{words} kept words of 54000: read in {read} ms, joined in {} ms",
        start.elapsed().as_millis() - read
    );
}

/// The parts of the code that may read one transcript by itself: they are given its sound by
/// name. Anything that reads "the speech" goes through `transcript::speech`, or an edit of
/// several recordings loses all but one.
#[test]
fn a_new_pass_reads_every_recording() {
    let allowed: std::collections::BTreeMap<&str, usize> = include_str!("one_transcript.txt")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once(' '))
        .map(|(n, file)| (file, n.parse().unwrap()))
        .collect();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = std::collections::BTreeMap::new();
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let name = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if !name.ends_with(".rs")
                || name == "transcript/store.rs"
                || name.ends_with("_tests.rs")
            {
                continue;
            }
            // Without the tests, wherever in the file they are.
            let mut code = std::fs::read_to_string(&path)
                .unwrap()
                .replace("\r\n", "\n");
            while let Some(from) = code
                .find("#[cfg(test)]\nmod ")
                .or(code.find("#[cfg(test)]\npub(crate) mod "))
            {
                let end = code[from..]
                    .find("\n}\n")
                    .map_or(code.len(), |n| from + n + 2);
                let line = code[from..]
                    .find(";\n")
                    .map_or(code.len(), |n| from + n + 1);
                // `mod x;` names a file; `mod x {` holds the tests.
                let first = code[from..].find('{').map_or(code.len(), |n| from + n);
                code.replace_range(from..if line < first { line } else { end }, "");
            }
            let reads = code.matches("load_transcript(").count();
            if reads > 0 {
                found.insert(name, reads);
            }
        }
    }
    for (file, reads) in &found {
        let may = allowed.get(file.as_str()).copied().unwrap_or(0);
        assert!(
            *reads <= may,
            "{file} reads a single transcript in {reads} places ({may} known). Read the edit's \
             speech with `transcript::speech::Speech::read`, which has every recording. When it \
             truly is one named sound, count it in src/mcp/one_transcript.txt."
        );
    }
}

/// VAR-1: two hooks and two palettes make four versions of a clip over its one body; a change
/// to the body reaches all four, and each wears its palette as it plays.
#[test]
fn two_hooks_and_two_palettes_make_four_versions_of_one_body() {
    let dir = tempfile::tempdir().unwrap();
    let Some((host, keys)) = six(dir.path()) else {
        return;
    };
    let ctx = Ctx::new(&host, "test", false);
    let made = json!({ "op": "create", "title": "Body", "scenes": false,
                       "fromWord": format!("{}:w-0", keys[1]), "toWord": "w-6" });
    call(&ctx, "clips", made).unwrap();
    let hooks: Vec<Value> = [3, 4]
        .iter()
        .map(|&n| json!({ "fromWord": format!("{}:w-3", keys[n]), "toWord": "w-5" }))
        .collect();
    let asked = json!({ "op": "versions", "clip": "Body", "pieces": hooks,
                        "palettes": ["gta6", "workbench"] });
    let out = call(&ctx, "clips", asked).unwrap();
    assert!(out.contains("Made 4 versions"), "{out}");
    assert!(out.contains("\"hook 2, "), "{out}");
    let lengths = || -> (u64, Vec<(String, u64, Option<String>)>) {
        with_reader(ctx.state, |reader| {
            let document = reader.document();
            let clip = document.shorts.iter().find(|s| s.title == "Body").unwrap();
            let body = crate::shorts::short_timeline(document, clip)
                .unwrap()
                .duration_us();
            let versions = clip
                .versions
                .iter()
                .map(|v| {
                    let key = crate::shorts::version_key(clip, v);
                    let short = crate::shorts::find(document, &key).unwrap();
                    let timeline = crate::shorts::short_timeline(document, &short).unwrap();
                    (key, timeline.duration_us(), timeline.palette.clone())
                })
                .collect();
            Ok((body, versions))
        })
        .unwrap()
    };
    let (body, versions) = lengths();
    assert_eq!(versions.len(), 4);
    let palettes: Vec<_> = versions.iter().map(|v| v.2.clone().unwrap()).collect();
    assert_eq!(palettes, ["gta6", "workbench", "gta6", "workbench"]);
    // Each opens on its hook, then plays the body.
    let hooks: Vec<u64> = versions.iter().map(|v| v.1 - body).collect();
    assert!(hooks.iter().all(|&h| h > 500_000 && h < 3 * S), "{hooks:?}");
    assert_eq!(hooks[0], hooks[1]);
    assert_eq!(hooks[2], hooks[3]);
    // The palette is what the version is drawn in.
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        let short = crate::shorts::find(document, &versions[1].0).unwrap();
        let shown = crate::shorts::short_document(document, &short, true).unwrap();
        assert_eq!(crate::style::of(&shown).parts.colours, "workbench");
        Ok(())
    })
    .unwrap();
    // A change to the body reaches every version.
    let add = json!({ "op": "add", "clip": "Body",
                      "fromWord": format!("{}:w-0", keys[2]), "toWord": "w-5" });
    call(&ctx, "clips", add).unwrap();
    let (grown, after) = lengths();
    assert!(grown > body + S, "{body} {grown}");
    for (was, now) in versions.iter().zip(&after) {
        assert_eq!(now.1 - was.1, grown - body, "{}", now.0);
    }
    // Read by key like any clip: its words open on the hook, its captions and its check.
    let words = call(&ctx, "transcript_get", json!({ "short": versions[2].0 })).unwrap();
    assert!(
        words.contains(&format!("on short {}'s timeline", versions[2].0)),
        "{words}"
    );
    let first = words.lines().nth(1).unwrap();
    assert!(
        first.starts_with("[0:00.00-") && first.contains("w-3"),
        "{words}"
    );
    let lines = call(&ctx, "captions", json!({ "short": versions[2].0 })).unwrap();
    assert!(lines.contains("caption lines"), "{lines}");
    let checked = call(&ctx, "check", json!({ "short": versions[3].0 })).unwrap();
    assert!(checked.contains("(hook 2, workbench)\":"), "{checked}");
    let fixing = json!({ "short": versions[3].0, "fix": ["x"] });
    let refused = call(&ctx, "check", fixing).unwrap_err();
    assert!(refused.contains("fix the clip"), "{refused}");
    let edit = json!({ "short": versions[3].0, "join": [1] });
    assert!(
        call(&ctx, "captions", edit).is_err(),
        "a version's lines change on its clip"
    );
    let wrong = json!({ "op": "versions", "clip": "Body", "palettes": ["nope"] });
    let refused = call(&ctx, "clips", wrong).unwrap_err();
    assert!(
        refused.contains("`op: part` lists the colours"),
        "{refused}"
    );
    // Asked for by key in an export; removed by key.
    let listed = call(&ctx, "clips", json!({ "op": "versions", "clip": "Body" })).unwrap();
    assert!(listed.contains(&versions[3].0), "{listed}");
    let gone = json!({ "op": "remove", "clip": versions[0].0 });
    assert!(call(&ctx, "clips", gone)
        .unwrap()
        .contains("Removed 1 version"));
    let all = format!("{}~all", versions[0].0.split('~').next().unwrap());
    let gone = call(&ctx, "clips", json!({ "op": "remove", "clip": all })).unwrap();
    assert!(gone.contains("Removed 3 versions"), "{gone}");
    // Too many is refused before anything changes.
    let hooks: Vec<Value> = [0, 2, 3]
        .iter()
        .map(|&n| json!({ "fromWord": format!("{}:w-3", keys[n]), "toWord": "w-5" }))
        .collect();
    let many = json!({ "op": "versions", "clip": "Body", "pieces": hooks,
                       "palettes": ["gta6", "workbench", "app"] });
    let refused = call(&ctx, "clips", many).unwrap_err();
    assert!(refused.contains("9 versions"), "{refused}");
}
