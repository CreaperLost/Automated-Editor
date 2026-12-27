//! `video_research`: study a video from a link (RES-1, [`crate::video_research`]): what it
//! says, how it is cut, what is on screen, and notes kept for later.
use super::tools::{clock, params, schema, text, Ctx, Output, ToolDef};
use crate::media::transitions::{Kind, Move, MoveKind, Transition};
use crate::video_research::{self as research, Line, Research};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{json, Value};

mod copy;

/// Videos up to this long get their shots found by `get`; longer ones when frames ask.
const SHOTS_IN_GET_US: u64 = 20 * 60 * 1_000_000;
/// A transcript this short comes with `get`'s answer.
const TRANSCRIPT_IN_GET: usize = 8_000;
/// The most transcript one `transcript` call gives.
const TRANSCRIPT_PAGE: usize = 24_000;
const MAX_FRAMES: usize = 24;

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "video_research",
    description: "Study a video from a link (YouTube and the other sites yt-dlp reads) to \
        understand what it says and how it is made. Nothing goes into the project. `op`: `get` \
        with `url` downloads it (720p, kept in the app's research folder) and answers in \
        layers: title, chapters, description, the rhythm (shots, changes a minute, shot lengths, \
        dissolves, zooms and pans, how much the picture changes), your notes' `card`, the \
        transcript when it is \
        short, and a map of what else is kept with rough token sizes: open only what the task \
        needs. Asking again for the same link reuses it. The transcript is the site's own \
        subtitles, else Parakeet on this computer; with neither, `online: true` uses Scribe \
        (about $0.20 an hour of sound): ask the user first. `transcript` with `id` gives `[m:ss]` \
        lines (`fromS`, `toS` for a part). `rhythm` with `id` gives the cuts, dissolves, fast transitions by name \
        (white flash, dip to black, graphic wipe, slide left, whip left, zoom in), zooms (how \
        far, toward where, eased or not), pans and the change every half second (`fromS`, `toS`). `colours` with `id` and `atS` gives the \
        main colours and the palette roles they likely play (`region` [left, top, width, \
        height] as shares: one box only). `compare` with `id`, `atS` and `atUs` (the open \
        project's same moments; `short`) shows each reference frame beside ours, a pair a \
        row. `captions` with `id` and `region` (where captions sit; `fromS`, `toS`, up to 2 \
        min) measures them: place, size, lines, words at once, colours, word by word or by \
        phrase. `sound` with `id` (`fromS`, `toS`) measures the voice, a bed under it (how \
        far under, ducked or not) and where short sounds hit; with `split: true` (`recipe` too) \
        the sound effects are split from the voice and music first, which finds far more of \
        them: ask the user before the first time, it downloads 447 MB. `graphics` with `id` (`fromS`, \
        `toS`, up to 5 min) lists the graphics over the picture: when, how long, where, how \
        big, how each comes in; it reads no words and misses ones that never hold still. `recipe` with `id` (`region` for \
        its captions), or `ids` for several (medians), drafts a preset and caption look to \
        edit like it, for the user to approve. `frames` with `id` shows a board of `count` \
        frames (default 12, up to 24) spread over `fromS`..`toS`, each with what is said then; \
        `shots: true` one per shot; `atS: [s, ...]` exact moments, e.g. where the transcript \
        points at something on screen or the change peaks; `sharp: true` 1024 px frames (at \
        most 2) to read text on screen. `notes` with `id` keeps what you learned in sections: \
        `card` (what it is, how it is made, how sure you are; under 10 lines), `shots` (one \
        line per shot: time, what is seen, camera, overlay), others as you need. `text` \
        replaces the `section` (no `section`: all notes); without `text` it reads them. \
        `list`: every video researched. `shots` with `id` lists the shots of `fromS`..`toS` \
        to name from a `frames` `shots: true` board of the same part; with `types` (one per \
        shot, in order: talking head, screen, card, word card, map, picture, diagram, b-roll, \
        other) it keeps them and counts each type's shots, share of the time and length. \
        Channels a niche follows (research profiles, GTA 6 built in; `profile` picks one): \
        `profiles` lists them (`title`, `keywords` adds one); `channels` lists a profile's, \
        `url` (the channel's link, its @name or one of its videos; `tag` mine, peer or big) adds \
        one, `remove: true` with `name` drops one; `refresh` reads every channel's latest uploads \
        from YouTube's public lists (no key, about a minute; once a day is enough); `dashboard` \
        ranks uploads by views against their channel's median, long and shorts apart (`days`, \
        default 21), and compares the user's own; `formats` scores the formats (ideas several \
        channels repeat) and lists big hits with none: `name` with `words` (title phrases, each \
        word starting a title word, in order) or `videos` (ids) keeps one, `remove: true` drops \
        it; `suggest` gives what to make next from; `idea` keeps one (`title`, `videos` it comes \
        from, known ids only, `format`, `why`, `record`, `length` long or short, `status` idea, \
        making, made or dropped), without `title` lists them. \
        `copy` with `id` lays out how to make a video like it: beats with times (what each \
        holds and says), the first 30 s in full, pictures per beat, the recipe, the title \
        against the channel's, the thumbnail; `atS` redraws the beats; `steps` [{`beat`, `do`}] \
        keeps what to do in the game, refused while a beat has none. \
        `handEdit` with `path` (a Premiere or Final Cut 7 `.xml`, Final Cut `.fcpxml`/`.fcpxmld` \
        or `.otio` timeline someone cut by hand) reads its exact cuts, jump cuts, speeds, levels \
        and markers, compares them with the open project's cut of the same files, and drafts a \
        preset.",
    schema: schema::<VideoResearchArgs>,
    read_only: false,
    run: video_research,
}];

#[derive(Deserialize, JsonSchema, Default, Clone, Copy, PartialEq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Op {
    #[default]
    Get,
    List,
    Transcript,
    Frames,
    Notes,
    Rhythm,
    Colours,
    Compare,
    Captions,
    Sound,
    Recipe,
    Shots,
    Graphics,
    Profiles,
    Channels,
    Refresh,
    Dashboard,
    Formats,
    Suggest,
    Idea,
    HandEdit,
    Copy,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct VideoResearchArgs {
    #[serde(default)]
    pub op: Op,
    /// The video's link (`get`).
    #[serde(default)]
    pub url: Option<String>,
    /// The research id `get` gave (`transcript`, `frames`, `notes`; `get` without `url`).
    #[serde(default)]
    pub id: Option<String>,
    /// Several research ids (`recipe`: the medians of their measures).
    #[serde(default)]
    pub ids: Vec<String>,
    /// Seconds from the video's start.
    #[serde(default)]
    pub from_s: Option<f64>,
    #[serde(default)]
    pub to_s: Option<f64>,
    /// How many frames (`frames`).
    #[serde(default)]
    pub count: Option<u32>,
    /// One frame per shot (`frames`).
    #[serde(default)]
    pub shots: bool,
    /// Read sound effects from a split track (`sound`, `recipe`): downloads the model the first
    /// time (447 MB). Once here it is used by itself on an NVIDIA GPU; without one it is slow.
    #[serde(default)]
    pub split: bool,
    /// Transcribe online when there are no subtitles and no Parakeet (`get`).
    #[serde(default)]
    pub online: bool,
    /// The notes (`notes`).
    #[serde(default)]
    pub text: Option<String>,
    /// The notes' section, e.g. `card` or `shots` (`notes`).
    #[serde(default)]
    pub section: Option<String>,
    /// Exact moments, seconds from the start (`frames`).
    #[serde(default, deserialize_with = "one_or_many")]
    pub at_s: Vec<f64>,
    /// 1024 px frames, at most 2, to read text on screen (`frames`).
    #[serde(default)]
    pub sharp: bool,
    /// Measure only this part of each frame (`colours`): [left, top, width, height] as shares
    /// of the frame, e.g. a graphic's box.
    #[serde(default)]
    pub region: Option<[f64; 4]>,
    /// The open project's moments, edited microseconds, one per `atS` (`compare`).
    #[serde(default, deserialize_with = "one_or_many")]
    pub at_us: Vec<u64>,
    /// A short or clip of the open project (id or title) for `compare`.
    #[serde(default)]
    pub short: Option<String>,
    /// Each shot's type in `fromS`..`toS`, in order (`shots`).
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(flatten)]
    pub track: super::tracking::TrackArgs,
    /// A timeline file cut by hand (`handEdit`).
    #[serde(default)]
    pub path: Option<String>,
    /// What to do in the game, a step per beat or beats (`copy`).
    #[serde(default)]
    pub steps: Vec<copy::StepArg>,
}

/// A list, or one value for a list of one (`atS: 12` as well as `atS: [12]`).
fn one_or_many<'de, D, T>(d: D) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum OneOrMany<T> {
        Many(Vec<T>),
        One(T),
    }
    Ok(match OneOrMany::deserialize(d)? {
        OneOrMany::Many(v) => v,
        OneOrMany::One(v) => vec![v],
    })
}

fn video_research(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: VideoResearchArgs = params(args)?;
    let root = research::root();
    let id = || {
        args.id
            .as_deref()
            .map(str::trim)
            .filter(|i| !i.is_empty())
            .ok_or_else(|| "Give `id`, from `get` or `list`".to_string())
    };
    match args.op {
        op @ (Op::Profiles
        | Op::Channels
        | Op::Refresh
        | Op::Dashboard
        | Op::Formats
        | Op::Suggest
        | Op::Idea) => text(super::tracking::run(
            &root,
            op,
            &args.track,
            args.url.as_deref(),
            &|f, m| ctx.progress(f, m),
            ctx.stop_flag(),
        )?),
        Op::List => {
            let all = research::list(&root);
            if all.is_empty() {
                return text("No video researched yet: `get` with `url`.");
            }
            text(
                all.iter()
                    .map(|r| {
                        format!(
                            "{}: \"{}\"{} ({}){}",
                            r.id,
                            r.title,
                            r.channel
                                .as_deref()
                                .map(|c| format!(" by {c}"))
                                .unwrap_or_default(),
                            clock(r.duration_us),
                            if root.join(&r.id).join("notes.md").is_file() {
                                ", has notes"
                            } else {
                                ""
                            }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        }
        Op::Get => {
            let got = match args.url.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
                Some(url) => research::get(
                    &root,
                    url,
                    args.online,
                    SHOTS_IN_GET_US,
                    &|f, m| ctx.progress(f, m),
                    &|| ctx.stopped(),
                    ctx.stop_flag(),
                )?,
                None => {
                    let found = research::load(&root, id()?)?;
                    let url = found.url.clone();
                    research::get(
                        &root,
                        &url,
                        args.online,
                        SHOTS_IN_GET_US,
                        &|f, m| ctx.progress(f, m),
                        &|| ctx.stopped(),
                        ctx.stop_flag(),
                    )?
                }
            };
            let lines = research::transcript(&root, &got.research.id)?;
            let notes = research::notes(&root, &got.research.id)?;
            text(summary(
                &got.research,
                &got.folder,
                got.reused,
                &got.problems,
                lines.as_deref(),
                notes.as_deref(),
            ))
        }
        Op::Transcript => {
            let id = id()?;
            let found = research::load(&root, id)?;
            let lines = research::transcript(&root, id)?.ok_or(
                "It has no transcript yet: `get` again (with `online: true` if the user agrees)",
            )?;
            let (from, to) = range(&args, found.duration_us)?;
            text(transcript_page(&lines, from, to, TRANSCRIPT_PAGE))
        }
        Op::Frames => frames(&root, id()?, &args, &|| ctx.stopped()),
        Op::Notes => {
            let id = id()?;
            let section = args
                .section
                .as_deref()
                .map(|s| s.trim().trim_start_matches('#').trim().to_lowercase())
                .filter(|s| !s.is_empty());
            let old = research::notes(&root, id)?.unwrap_or_default();
            let Some(new) = args.text.as_deref().filter(|t| !t.trim().is_empty()) else {
                return text(read_notes(&old, section.as_deref()));
            };
            let all = match &section {
                Some(name) => research::set_section(&old, name, new),
                None => new.to_string(),
            };
            let path = research::save_notes(&root, id, &all)?;
            text(format!(
                "{} kept in {}.",
                section
                    .map(|s| format!("Section `{s}`"))
                    .unwrap_or_else(|| "Notes".into()),
                path.display()
            ))
        }
        Op::Colours => text(colours(&root, id()?, &args)?),
        Op::Compare => compare(ctx, &root, id()?, &args),
        Op::Captions => text(captions(&root, id()?, &args, &|| ctx.stopped())?),
        Op::Sound => {
            split_model(ctx, &args)?;
            text(sound(&root, id()?, &args, &|| ctx.stopped())?)
        }
        Op::Recipe => {
            split_model(ctx, &args)?;
            let mut ids: Vec<&str> = Vec::new();
            for i in args.id.iter().chain(&args.ids).map(|i| i.trim()) {
                if !i.is_empty() && !ids.contains(&i) {
                    ids.push(i);
                }
            }
            if ids.is_empty() {
                ids.push(id()?);
            }
            let say = |share: f64, what: &str| ctx.progress(share, what);
            text(recipe(&root, &ids, &args, &say, &|| ctx.stopped())?)
        }
        Op::Graphics => text(graphics(&root, id()?, &args, &|| ctx.stopped())?),
        Op::HandEdit => {
            let path = args.path.as_deref().ok_or("`handEdit` needs `path`.")?;
            text(super::hand_edit::hand_edit(ctx, path)?)
        }
        Op::Copy => {
            split_model(ctx, &args)?;
            copy::copy(&root, id()?, &args, &|f, m| ctx.progress(f, m), &|| {
                ctx.stopped()
            })
        }
        Op::Shots => text(shots(&root, id()?, &args, &|| ctx.stopped())?),
        Op::Rhythm => {
            let id = id()?;
            let found = research::measured(&root, id, &|| ctx.stopped())?;
            let (from, to) = range(&args, found.duration_us)?;
            text(rhythm_page(
                found.transitions.as_deref().unwrap_or_default(),
                found.moves.as_deref().unwrap_or_default(),
                found.change.as_deref().unwrap_or_default(),
                from,
                to,
            ))
        }
    }
}

/// The notes, or one section of them; when it is missing, which sections there are.
fn read_notes(notes: &str, section: Option<&str>) -> String {
    if notes.trim().is_empty() {
        return "No notes yet: `notes` with `text` keeps them.".into();
    }
    let Some(name) = section else {
        return notes.trim().to_string();
    };
    let all = research::sections(notes);
    match all.iter().find(|(n, _)| n == name) {
        Some((_, body)) if !body.is_empty() => body.clone(),
        _ => format!(
            "No section `{name}`. Sections: {}.",
            all.iter()
                .map(|(n, _)| if n.is_empty() { "(untitled lead)" } else { n })
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// `fromS`..`toS` in µs, inside the video.
fn range(args: &VideoResearchArgs, duration_us: u64) -> Result<(u64, u64), String> {
    let us = |s: Option<f64>| -> Result<Option<u64>, String> {
        match s {
            Some(s) if !s.is_finite() || s < 0.0 => {
                Err("`fromS` and `toS` are seconds from the start".into())
            }
            Some(s) => Ok(Some((s * 1e6) as u64)),
            None => Ok(None),
        }
    };
    let end = duration_us.max(1);
    let from = us(args.from_s)?.unwrap_or(0).min(end);
    let to = us(args.to_s)?.unwrap_or(end).min(end);
    if to <= from {
        return Err(format!(
            "`toS` must be after `fromS`, inside the video ({})",
            clock(duration_us)
        ));
    }
    Ok((from, to))
}

fn summary(
    r: &Research,
    folder: &std::path::Path,
    reused: bool,
    problems: &[String],
    lines: Option<&[Line]>,
    notes: Option<&str>,
) -> String {
    let mut out = vec![format!(
        "{} \"{}\"{} ({}{}{}): id {}, in {}.",
        if reused {
            "Researched before:"
        } else {
            "Researched"
        },
        r.title,
        r.channel
            .as_deref()
            .map(|c| format!(" by {c}"))
            .unwrap_or_default(),
        clock(r.duration_us),
        r.views.map(|v| format!(", {v} views")).unwrap_or_default(),
        r.uploaded
            .as_deref()
            .map(|d| format!(", {d}"))
            .unwrap_or_default(),
        r.id,
        folder.display()
    )];
    if !r.chapters.is_empty() {
        out.push(format!(
            "Chapters: {}.",
            r.chapters
                .iter()
                .map(|c| format!("{} {}", clock(c.start_us), c.title))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    match &r.transitions {
        Some(transitions) => out.push(pace(transitions, r.duration_us)),
        None => out.push("Shots: not found yet (`rhythm` finds them).".into()),
    }
    if let Some(mix) = mix_line(r) {
        out.push(mix);
    }
    if let Some(moves) = &r.moves {
        out.push(camera_summary(moves));
    }
    if let Some(change) = &r.change {
        out.push(change_summary(change));
    }
    match (lines, &r.transcript) {
        (Some(lines), Some(source)) => {
            let words: usize = lines
                .iter()
                .map(|l| l.text.split_whitespace().count())
                .sum();
            let minutes = (r.duration_us as f64 / 60e6).max(1.0 / 60.0);
            out.push(format!(
                "Transcript: {source}, {words} words in {} lines ({:.0} words a minute).",
                lines.len(),
                words as f64 / minutes
            ));
        }
        _ => out.push("Transcript: none.".into()),
    }
    out.extend(problems.iter().cloned());
    let description = r.description.trim();
    if !description.is_empty() {
        let short: String = description.chars().take(600).collect();
        let more = if short.len() < description.len() {
            " …"
        } else {
            ""
        };
        out.push(format!("Description: {short}{more}"));
    }
    // Kept, not shown: (what, rough tokens, how to open it).
    let mut kept: Vec<(String, usize, &str)> = Vec::new();
    let sections = notes.map(research::sections).unwrap_or_default();
    let named = sections.iter().any(|(n, _)| !n.is_empty());
    for (name, body) in &sections {
        if named && name == "card" {
            out.push(format!("Your card:\n{body}"));
        } else if !named && body.len() <= NOTES_IN_GET {
            out.push(format!("Your notes (no sections yet):\n{body}"));
        } else {
            let what = if name.is_empty() {
                "notes, untitled lead".to_string()
            } else {
                format!("notes `{name}`")
            };
            kept.push((what, tokens(body.len()), "`notes` with `section`"));
        }
    }
    if named && !sections.iter().any(|(n, _)| n == "card") {
        out.push("No `card` yet: write one in `notes` once you know the video.".into());
    }
    if let Some(lines) = lines {
        let page = transcript_page(lines, 0, r.duration_us.max(1), TRANSCRIPT_IN_GET + 1);
        if page.len() <= TRANSCRIPT_IN_GET {
            out.push(format!("Transcript:\n{page}"));
        } else {
            let all: usize = lines.iter().map(|l| l.text.len() + 8).sum();
            kept.insert(
                0,
                (
                    "transcript".into(),
                    tokens(all),
                    "`transcript`, fromS/toS for a part",
                ),
            );
        }
    }
    if let Some(change) = &r.change {
        kept.push((
            "change every half second".into(),
            tokens(change.len() * 5 / 4),
            "`rhythm`, fromS/toS",
        ));
    }
    kept.push(("frames at any moment".into(), 0, "`frames`"));
    out.push(format!(
        "Kept, open what the task needs: {}.",
        kept.iter()
            .map(|(what, size, how)| if *size > 0 {
                format!("{what} ~{size} tokens ({how})")
            } else {
                format!("{what} ({how})")
            })
            .collect::<Vec<_>>()
            .join("; ")
    ));
    out.join("\n")
}

/// `shots` (RES-8): the shots of a part to name, or, with `types`, names them and answers with
/// the mix of shot types so far.
fn shots(
    root: &std::path::Path,
    id: &str,
    args: &VideoResearchArgs,
    stop: &dyn Fn() -> bool,
) -> Result<String, String> {
    let found = research::measured(root, id, stop)?;
    let spans = found.shot_spans().ok_or("Its shots are not found yet")?;
    let (from, to) = range(args, found.duration_us)?;
    let inside: Vec<usize> = (0..spans.len())
        .filter(|&n| spans[n].0 >= from && spans[n].0 < to)
        .collect();
    let (Some(&first), Some(&last)) = (inside.first(), inside.last()) else {
        return Err("No shot starts in that part".into());
    };
    if args.types.is_empty() {
        let named = found.shot_types.clone().unwrap_or_default();
        let mut out = vec![format!(
            "{} shots start in {}..{} (shots {}..{} of {}). Name each from a `frames` `shots: \
             true` board of the same part (one frame a shot up to 24; split a longer part), \
             then `shots` again with `types`, one per shot in this order:",
            inside.len(),
            short_clock(from),
            short_clock(to),
            first + 1,
            last + 1,
            spans.len()
        )];
        for &n in &inside {
            let (a, b) = spans[n];
            out.push(format!(
                "{}. {} ({:.1} s){}",
                n + 1,
                short_clock(a),
                (b - a) as f64 / 1e6,
                named
                    .get(n)
                    .cloned()
                    .flatten()
                    .map(|t| format!(": {t}"))
                    .unwrap_or_default()
            ));
        }
        return Ok(out.join("\n"));
    }
    if args.types.len() != inside.len() {
        return Err(format!(
            "{} shots start in {}..{} (shots {}..{}): give {} types, in order",
            inside.len(),
            short_clock(from),
            short_clock(to),
            first + 1,
            last + 1,
            inside.len()
        ));
    }
    let types = args
        .types
        .iter()
        .enumerate()
        .map(|(n, t)| research::shot_type(t).map_err(|e| format!("Shot {}: {e}", first + n + 1)))
        .collect::<Result<Vec<_>, _>>()?;
    let named = research::name_shots(root, id, first, &types)?;
    Ok(mix_line(&named).unwrap_or_default())
}

/// The mix of shot types named so far (RES-8), for KIT-13's playbook and the faceless pace.
pub(crate) fn mix_line(r: &Research) -> Option<String> {
    let types = r.shot_types.as_ref()?;
    let spans = r.shot_spans()?;
    let named = types.iter().filter(|t| t.is_some()).count();
    if named == 0 {
        return None;
    }
    let (mix, average) = research::shot_mix(&spans, types);
    Some(format!(
        "Shot types ({named} of {} shots named): {}. Average shot {:.1} s.",
        spans.len(),
        mix.iter()
            .map(|m| format!(
                "{} {} {}, {:.0}% of the time, {:.1} s each on average",
                m.kind,
                m.shots,
                if m.shots == 1 { "shot" } else { "shots" },
                m.share * 100.0,
                m.average_us as f64 / 1e6
            ))
            .collect::<Vec<_>>()
            .join("; "),
        average as f64 / 1e6
    ))
}

/// Notes without sections up to this long are shown whole by `get`.
const NOTES_IN_GET: usize = 4_000;
/// The most half-second values one `rhythm` call gives.
const RHYTHM_PAGE: usize = 240;

/// Rough tokens in `chars` characters of English.
fn tokens(chars: usize) -> usize {
    chars.div_ceil(4).max(1)
}

/// The named transitions of `kind`, counted, most first: `: 28 white flash, 21 graphic wipe`.
fn looks(transitions: &[Transition], kind: Kind) -> String {
    let named = transitions
        .iter()
        .filter(|t| t.kind == kind)
        .filter_map(|t| t.look?.words());
    let counts = most_first(named);
    if counts.is_empty() {
        String::new()
    } else {
        format!(": {}", counts.join(", "))
    }
}

/// Each name with its count, most first.
fn most_first(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut counts: Vec<(usize, String)> = Vec::new();
    for name in names {
        match counts.iter_mut().find(|c| c.1 == name) {
            Some(c) => c.0 += 1,
            None => counts.push((1, name)),
        }
    }
    counts.sort_by_key(|c| std::cmp::Reverse(c.0));
    counts
        .into_iter()
        .map(|(n, name)| format!("{n} {name}"))
        .collect()
}

/// How the video is cut: shots, cuts a minute, the spread of shot lengths, and dissolves.
fn pace(transitions: &[Transition], duration_us: u64) -> String {
    let mut edges = vec![0];
    edges.extend(
        transitions
            .iter()
            .map(Transition::shot_start)
            .filter(|&s| s > 0 && s < duration_us),
    );
    edges.push(duration_us.max(1));
    let mut lengths: Vec<f64> = edges
        .windows(2)
        .map(|w| (w[1] - w[0]) as f64 / 1e6)
        .collect();
    lengths.sort_by(f64::total_cmp);
    let count = lengths.len();
    let at = |share: f64| lengths[((count - 1) as f64 * share).round() as usize];
    let minutes = (duration_us as f64 / 60e6).max(1.0 / 60.0);
    let kinds: Vec<String> = [
        (Kind::Cut, "cut", "cuts"),
        (Kind::Dissolve, "dissolve or fade", "dissolves or fades"),
        (
            Kind::Fast,
            "fast transition (a whip, flash or very short shot)",
            "fast transitions (whips, flashes, very short shots)",
        ),
    ]
    .into_iter()
    .filter_map(|(kind, one, many)| {
        let name = |n: usize| if n == 1 { one } else { many };
        let lengths: Vec<f64> = transitions
            .iter()
            .filter(|t| t.kind == kind)
            .map(|t| (t.end_us - t.start_us) as f64 / 1e6)
            .collect();
        match lengths.len() {
            0 => None,
            n if kind == Kind::Cut => Some(format!("{n} {}", name(n))),
            n => Some(format!(
                "{n} {}, {:.1}–{:.1} s long{}",
                name(n),
                lengths.iter().copied().fold(f64::MAX, f64::min),
                lengths.iter().copied().fold(0.0, f64::max),
                looks(transitions, kind)
            )),
        }
    })
    .collect();
    let dissolved = if kinds.is_empty() {
        String::new()
    } else {
        format!(" Changes: {}.", kinds.join("; "))
    };
    format!(
        "Shots: {count} (one every {:.1} s on average, {:.1} changes a minute); lengths: median {:.1} s, middle half {:.1}–{:.1} s, shortest {:.1} s, longest {:.1} s.{dissolved}",
        duration_us as f64 / 1e6 / count as f64,
        (count - 1) as f64 / minutes,
        at(0.5),
        at(0.25),
        at(0.75),
        lengths[0],
        lengths[count - 1]
    )
}

/// `values` as digits 0 (still) to 9 (`scale` or more).
fn digits(values: impl Iterator<Item = f64>, scale: f64) -> String {
    values
        .map(|v| {
            char::from_digit(
                (9.0 * v / scale.max(1.0)).round().clamp(0.0, 9.0) as u32,
                10,
            )
            .unwrap_or('9')
        })
        .collect()
}

/// The value below which `share` of `values` lie.
fn level(values: &[f64], share: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted
        .get(((sorted.len().max(1) - 1) as f64 * share).round() as usize)
        .copied()
        .unwrap_or(0.0)
}

/// The change curve in about 60 digits (a stretch's mean, scaled to this video), rows of 12
/// with their start times, and the busiest moments.
fn change_summary(change: &[u8]) -> String {
    if change.len() < 2 {
        return "Picture change: too short to measure.".into();
    }
    let step_s = research::CHANGE_STEP_US as f64 / 1e6;
    // Values a digit: at least 5 s, a whole number of 5 s, about 60 digits in all.
    let per_5s = (5.0 / step_s) as usize;
    let per = change.len().div_ceil(60).div_ceil(per_5s).max(1) * per_5s;
    let means: Vec<f64> = change
        .chunks(per)
        .map(|c| c.iter().map(|&v| v as f64).sum::<f64>() / c.len() as f64)
        .collect();
    let row = digits(means.iter().copied(), level(&means, 0.9));
    let rows: Vec<String> = row
        .as_bytes()
        .chunks(12)
        .enumerate()
        .map(|(i, chunk)| {
            format!(
                "{} {}",
                short_clock((i * 12 * per) as u64 * research::CHANGE_STEP_US),
                String::from_utf8_lossy(chunk)
            )
        })
        .collect();
    let mut order: Vec<usize> = (1..change.len()).collect();
    order.sort_by(|a, b| change[*b].cmp(&change[*a]).then(a.cmp(b)));
    // A peak counts when it stands well above the video's usual change.
    let all: Vec<f64> = change.iter().map(|&v| v as f64).collect();
    let usual = level(&all, 0.5);
    let mut busiest: Vec<usize> = Vec::new();
    for i in order {
        if busiest.len() == 5 || (change[i] as f64) < (2.0 * usual).max(4.0) {
            break;
        }
        if busiest.iter().all(|&b| b.abs_diff(i) >= per) {
            busiest.push(i);
        }
    }
    busiest.sort_unstable();
    let peaks = if busiest.is_empty() {
        "No change stands out.".to_string()
    } else {
        format!(
            "Biggest changes at {}.",
            busiest
                .iter()
                .map(|&i| short_clock(i as u64 * research::CHANGE_STEP_US))
                .collect::<Vec<_>>()
                .join(", ")
        )
    };
    format!(
        "Picture change, 0 still to 9 busiest, one digit a {:.0} s:\n{}\n{peaks}",
        per as f64 * step_s,
        rows.join("\n"),
    )
}

/// The cuts in `from_us..to_us` and the change every half second there, 20 a row.
fn rhythm_page(
    transitions: &[Transition],
    moves: &[Move],
    change: &[u8],
    from_us: u64,
    to_us: u64,
) -> String {
    let step = research::CHANGE_STEP_US;
    let first = from_us.div_ceil(step) as usize;
    let end = (to_us.div_ceil(step) as usize).min(change.len());
    let last = end.min(first + RHYTHM_PAGE);
    let all: Vec<f64> = change.iter().map(|&v| v as f64).collect();
    let scale = level(&all, 0.98);
    let mut out = Vec::new();
    let page_end = if last < end {
        last as u64 * step
    } else {
        to_us
    };
    let inside = |kind: Kind| {
        transitions
            .iter()
            .filter(move |t| t.kind == kind && t.start_us >= from_us && t.start_us < page_end)
    };
    let span = |t: &Transition| format!("{}–{}", tenths(t.start_us), tenths(t.end_us));
    let cuts: Vec<String> = inside(Kind::Cut).map(|t| tenths(t.start_us)).collect();
    let dissolves: Vec<String> = inside(Kind::Dissolve).map(span).collect();
    let fast: Vec<String> = inside(Kind::Fast)
        .map(|t| match t.look.and_then(|l| l.words()) {
            Some(name) => format!("{} {name}", span(t)),
            None => span(t),
        })
        .collect();
    out.push(if cuts.is_empty() {
        "No cuts here.".to_string()
    } else {
        format!("Cuts at {}.", cuts.join(", "))
    });
    if !dissolves.is_empty() {
        out.push(format!("Dissolves or fades {}.", dissolves.join(", ")));
    }
    if !fast.is_empty() {
        out.push(format!(
            "Fast transitions (whips, flashes, very short shots) {}.",
            fast.join(", ")
        ));
    }
    out.extend(
        moves
            .iter()
            .filter(|m| m.start_us >= from_us && m.start_us < page_end)
            .map(move_line),
    );
    if first >= last {
        out.push("No change measured here.".into());
        return out.join("\n");
    }
    out.push("Change every half second, 0 still to 9 (this video's busiest), 10 s a row:".into());
    for start in (first..last).step_by(20) {
        let stop = (start + 20).min(last);
        out.push(format!(
            "{} {}",
            short_clock(start as u64 * step),
            digits(change[start..stop].iter().map(|&v| v as f64), scale)
        ));
    }
    if last < end {
        out.push(format!(
            "… more: `rhythm` with fromS: {:.0}",
            (last as u64 * step / 1_000_000) as f64
        ));
    }
    out.join("\n")
}

/// Where the camera went, in words.
fn direction((x, y): (f32, f32)) -> &'static str {
    let (side, up) = (x.abs(), y.abs());
    let h = if x < 0.0 { "left" } else { "right" };
    let v = if y < 0.0 { "up" } else { "down" };
    match (side >= 0.5 * up, up >= 0.5 * side) {
        (true, true) => match (v, h) {
            ("up", "left") => "up and left",
            ("up", _) => "up and right",
            (_, "left") => "down and left",
            _ => "down and right",
        },
        (true, false) => h,
        _ => v,
    }
}

/// One camera move: what, how far, when, how long, and how it moves.
fn move_line(m: &Move) -> String {
    let seconds = (m.end_us - m.start_us) as f64 / 1e6;
    let feel = if m.eased { ", eased" } else { "" };
    let when = format!("{}–{}", tenths(m.start_us), tenths(m.end_us));
    match m.kind {
        MoveKind::ZoomIn | MoveKind::ZoomOut => {
            let (word, by) = if m.kind == MoveKind::ZoomIn {
                ("in", m.scale)
            } else {
                ("out", 1.0 / m.scale.max(0.01))
            };
            let toward = m
                .toward
                .map(|(x, y)| format!(", toward {:.0}%, {:.0}% of the frame", x * 100.0, y * 100.0))
                .unwrap_or_default();
            format!("Zoom {word} {by:.2}× at {when} ({seconds:.1} s{feel}){toward}.")
        }
        MoveKind::Pan => format!(
            "Pan {} {:.0}% of the frame at {when} ({seconds:.1} s{feel}).",
            direction(m.shift),
            m.shift.0.hypot(m.shift.1) * 100.0
        ),
    }
}

/// The camera in one line: how many zooms and pans, how far, how long, how many eased.
fn camera_summary(moves: &[Move]) -> String {
    if moves.is_empty() {
        return "Camera: holds still in every shot (no zoom or pan found).".into();
    }
    let zooms: Vec<&Move> = moves.iter().filter(|m| m.kind != MoveKind::Pan).collect();
    let pans = moves.len() - zooms.len();
    let ins = zooms.iter().filter(|m| m.kind == MoveKind::ZoomIn).count();
    let mut parts = Vec::new();
    if !zooms.is_empty() {
        let by: Vec<f32> = zooms
            .iter()
            .map(|m| m.scale.max(1.0 / m.scale.max(0.01)))
            .collect();
        let long: Vec<f64> = zooms
            .iter()
            .map(|m| (m.end_us - m.start_us) as f64 / 1e6)
            .collect();
        parts.push(format!(
            "{} zooms ({ins} in, {} out; {:.2}–{:.2}×, {:.1}–{:.1} s)",
            zooms.len(),
            zooms.len() - ins,
            by.iter().copied().fold(f32::MAX, f32::min),
            by.iter().copied().fold(0.0, f32::max),
            long.iter().copied().fold(f64::MAX, f64::min),
            long.iter().copied().fold(0.0, f64::max)
        ));
    }
    if pans > 0 {
        parts.push(format!("{pans} pans"));
    }
    let eased = moves.iter().filter(|m| m.eased).count();
    format!(
        "Camera: {}; {eased} of {} eased. `rhythm` lists them.",
        parts.join(", "),
        moves.len()
    )
}

/// `m:ss.t`.
fn tenths(us: u64) -> String {
    format!("{}.{}", short_clock(us), us / 100_000 % 10)
}

/// The lines starting in `from_us..to_us`, at most `limit` characters; past it, where to go on.
fn transcript_page(lines: &[Line], from_us: u64, to_us: u64, limit: usize) -> String {
    let mut out = String::new();
    for line in lines
        .iter()
        .filter(|l| l.start_us >= from_us && l.start_us < to_us)
    {
        let row = format!("[{}] {}\n", short_clock(line.start_us), line.text);
        if out.len() + row.len() > limit {
            out.push_str(&format!(
                "… more: `transcript` with fromS: {:.0}",
                (line.start_us / 1_000_000) as f64
            ));
            return out;
        }
        out.push_str(&row);
    }
    if out.is_empty() {
        return "Nothing is said there.".into();
    }
    out.trim_end().to_string()
}

/// `m:ss`, or `h:mm:ss`.
fn short_clock(us: u64) -> String {
    let s = us / 1_000_000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// The most frames a `sharp` board shows.
const SHARP_FRAMES: usize = 2;

/// `atS` as µs inside the video, in order, at most `most`.
fn cue_times(at_s: &[f64], duration_us: u64, most: usize) -> Result<Vec<u64>, String> {
    if at_s.len() > most {
        return Err(format!("At most {most} moments in `atS` here"));
    }
    let mut times = Vec::new();
    for &s in at_s {
        if !s.is_finite() || s < 0.0 || s * 1e6 >= duration_us as f64 {
            return Err(format!(
                "`atS` {s} is not inside the video ({})",
                clock(duration_us)
            ));
        }
        times.push((s * 1e6) as u64);
    }
    times.sort_unstable();
    times.dedup();
    Ok(times)
}

/// An exact moment as `m:ss`, with tenths when it is not a whole second.
fn moment(at: u64) -> String {
    if at.is_multiple_of(1_000_000) {
        short_clock(at)
    } else {
        format!("{}.{}", short_clock(at), at / 100_000 % 10)
    }
}

/// The frames `colours` measures at most.
const COLOUR_FRAMES: usize = 12;

/// The main colours of the frames at `atS` (in `region`), with the palette roles they most
/// likely play: step 3 of copying a style (KIT-10).
fn colours(root: &std::path::Path, id: &str, args: &VideoResearchArgs) -> Result<String, String> {
    use crate::style::measure;
    let found = research::load(root, id)?;
    if args.at_s.is_empty() {
        return Err(
            "Give `atS`: moments where the graphics or captions to copy are on screen".into(),
        );
    }
    let times = cue_times(&args.at_s, found.duration_us, COLOUR_FRAMES)?;
    let region = args.region.unwrap_or([0.0, 0.0, 1.0, 1.0]);
    if region.iter().any(|v| !(0.0..=1.0).contains(v))
        || region[2] <= 0.0
        || region[3] <= 0.0
        || region[0] + region[2] > 1.0001
        || region[1] + region[3] > 1.0001
    {
        return Err("`region` is [left, top, width, height], shares of the frame inside it".into());
    }
    let (all, lines) = frame_pixels(root, &found, &times, region)?;
    let main = measure::swatches(all);
    let mut out = vec![format!(
        "Main colours of {} frame(s){}, biggest first:",
        times.len(),
        if args.region.is_some() {
            " in the region"
        } else {
            ""
        }
    )];
    for s in &main {
        out.push(format!(
            "- {} {:.1}% (lightness {:.0}, colourful {:.0})",
            s.hex(),
            s.share * 100.0,
            s.lightness(),
            s.chroma()
        ));
    }
    let roles = measure::guess_roles(&main);
    if !roles.is_empty() {
        out.push(format!(
            "Likely roles (a guess from area, contrast and colour: check by eye, and write it \
             as measured at {}): {}.",
            times
                .iter()
                .map(|t| moment(*t))
                .collect::<Vec<_>>()
                .join(", "),
            roles
                .iter()
                .map(|(role, i)| format!("{role} {}", main[*i].hex()))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out.push("Per frame:".into());
    out.extend(lines);
    Ok(out.join("\n"))
}

/// The pixels of `picture` inside `region` ([left, top, width, height] as shares).
/// The pixels of the frames at `times` in `region`, and each frame's main colours as a line.
fn frame_pixels(
    root: &std::path::Path,
    found: &Research,
    times: &[u64],
    region: [f64; 4],
) -> Result<(Vec<[u8; 3]>, Vec<String>), String> {
    use crate::style::measure;
    let mut all = Vec::new();
    let mut lines = Vec::new();
    for at in times {
        let jpeg = research::frame(root, found, *at, 480)?;
        let picture = image::load_from_memory(&jpeg)
            .map_err(|e| format!("Could not read a frame: {e}"))?
            .to_rgb8();
        let pixels = region_pixels(&picture, region);
        let main = measure::swatches(pixels.iter().copied());
        lines.push(format!(
            "{}: {}",
            moment(*at),
            main.iter()
                .take(5)
                .map(|s| format!("{} {:.0}%", s.hex(), s.share * 100.0))
                .collect::<Vec<_>>()
                .join(", ")
        ));
        all.extend(pixels);
    }
    Ok((all, lines))
}

/// Intake into parts from researched videos (KIT-8, `library` style `op: kit`): RES-2's
/// measures in the parts' terms. Colours are the main colours of frames where graphics show
/// (else spread over the shots) with their likely roles; motion is the measured moves and
/// dissolves (their median length's nearest pack) and how long graphics stay; fonts are not
/// measured. Nothing is saved.
pub(crate) fn kit_intake(
    root: &std::path::Path,
    ids: &[&str],
    stop: &dyn Fn() -> bool,
) -> Result<String, String> {
    use crate::media::graphics_read;
    use crate::style::{intake, measure};
    let frames_each = (COLOUR_FRAMES / ids.len().max(1)).max(2);
    let mut pixels = Vec::new();
    let mut at_graphics = 0;
    let mut shown = Vec::new();
    let mut graphics_minutes = 0.0;
    let mut unread = Vec::new();
    let mut moves = Vec::new();
    let mut eased = 0;
    let mut camera = 0;
    let mut titles = Vec::new();
    for id in ids {
        let found = research::measured(root, id, stop)?;
        titles.push(format!("{} ({})", found.title, found.id));
        let video = research::folder(root, id)?.join(&found.video);
        let starts = found.shot_starts().unwrap_or_default();
        let times = match graphics_read::read(&video, &starts, stop) {
            Ok(read) if read.passing().next().is_some() => {
                let on = read.shown();
                graphics_minutes += read.duration_us as f64 / 60e6;
                shown.extend(on.iter().map(|(a, b)| b - a));
                at_graphics += 1;
                // The middle of each graphic, evenly picked.
                let n = on.len();
                (0..frames_each.min(n))
                    .map(|i| {
                        let (a, b) = on[i * n / frames_each.min(n)];
                        (a + b) / 2
                    })
                    .collect()
            }
            found_none => {
                match found_none {
                    Ok(read) => graphics_minutes += read.duration_us as f64 / 60e6,
                    Err(_) => unread.push(found.id.clone()),
                }
                research::frame_times(0, found.duration_us, frames_each, Some(&starts))
            }
        };
        if stop() {
            return Err("Stopped".into());
        }
        pixels.extend(frame_pixels(root, &found, &times, [0.0, 0.0, 1.0, 1.0])?.0);
        for m in found.moves.iter().flatten() {
            moves.push(m.end_us.saturating_sub(m.start_us) as f32 / 1e6);
            eased += m.eased as usize;
            camera += 1;
        }
        moves.extend(
            found
                .transitions
                .iter()
                .flatten()
                .filter(|t| t.kind == Kind::Dissolve)
                .map(|t| t.end_us.saturating_sub(t.start_us) as f32 / 1e6),
        );
    }
    let total = ids.len();
    let mut lines = vec![format!("Intake of {}:", titles.join(", "))];
    let main = measure::swatches(pixels);
    let roles = measure::guess_roles(&main);
    lines.push(format!(
        "Colours (share of frames {}, likely role; a guess from area, contrast and colour): {}.",
        if at_graphics == total {
            "where graphics show"
        } else if at_graphics == 0 {
            "spread over the shots, no graphics found"
        } else {
            "where graphics show, else spread over the shots"
        },
        main.iter()
            .enumerate()
            .map(|(i, s)| {
                let role = roles.iter().find(|(_, j)| *j == i).map(|(r, _)| *r);
                format!(
                    "{} {:.0}%{}",
                    s.hex(),
                    s.share * 100.0,
                    role.map_or(String::new(), |r| format!(" {r}"))
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    ));
    lines.push(
        "Fonts: not measured from video. Read them by eye on `video_research` `frames` \
         `sharp: true`, or ask the user."
            .into(),
    );
    lines.push(match intake::median(&moves) {
        Some(d) => format!(
            "Motion: {} measured move(s) and dissolve(s), {d:.2} s at the median, {eased} of \
             {camera} zooms and pans eased; nearest motion pack `{}` (from the camera's moves \
             and dissolves: graphics' own entrances are not measured).",
            moves.len(),
            intake::nearest_pack(d, &intake::packs()).unwrap_or_default()
        ),
        None => "Motion: no moves or dissolves measured, so no pack named: pick one by eye \
                 from `frames`."
            .into(),
    });
    let median_shown = {
        let mut sorted = shown.clone();
        sorted.sort_unstable();
        sorted.get(sorted.len() / 2).map(|v| *v as f64 / 1e6)
    };
    lines.push(match median_shown {
        Some(s) => format!(
            "Graphics: {} found, about {:.1} a minute, on screen {s:.1} s at the median \
             (frames, an estimate).",
            shown.len(),
            shown.len() as f64 / graphics_minutes.max(1.0 / 60.0)
        ),
        None if unread.len() == total => {
            "Graphics: not measured (the frames could not be read).".into()
        }
        None => "Graphics: none found over the shots.".into(),
    });
    if !unread.is_empty() && unread.len() < total {
        lines.push(format!("Graphics not read in: {}.", unread.join(", ")));
    }
    lines.push(
        "Nothing is saved. Next: show the user the colours as roles (light and dark) and the \
         pack; on their yes save them with `op: part` (`colours`, `motion`, `type` once fonts \
         are named, `set`). A part not measured here is the user's choice, not a guess."
            .into(),
    );
    Ok(lines.join("\n"))
}

fn region_pixels(picture: &image::RgbImage, region: [f64; 4]) -> Vec<[u8; 3]> {
    let (w, h) = (picture.width() as f64, picture.height() as f64);
    let x0 = (region[0] * w) as u32;
    let y0 = (region[1] * h) as u32;
    let x1 = (((region[0] + region[2]) * w) as u32).min(picture.width());
    let y1 = (((region[1] + region[3]) * h) as u32).min(picture.height());
    (y0..y1)
        .flat_map(|y| (x0..x1).map(move |x| (x, y)))
        .map(|(x, y)| picture.get_pixel(x, y).0)
        .collect()
}

/// The most pairs a compare board shows.
const COMPARE_PAIRS: usize = 6;

/// The reference's frames at `atS` beside the open project's at `atUs`, a pair a row, on one
/// board: step 5 of copying a style (KIT-10), for the user to judge the copy.
fn compare(
    ctx: &Ctx,
    root: &std::path::Path,
    id: &str,
    args: &VideoResearchArgs,
) -> Result<Vec<Output>, String> {
    let found = research::load(root, id)?;
    if args.at_s.is_empty() || args.at_s.len() != args.at_us.len() {
        return Err(
            "Give `atS` (the reference's moments) and `atUs` (the same moments in the open \
             project, edited microseconds), as many of each"
                .into(),
        );
    }
    if args.at_s.len() > COMPARE_PAIRS {
        return Err(format!("At most {COMPARE_PAIRS} pairs"));
    }
    let times = cue_times(&args.at_s, found.duration_us, COMPARE_PAIRS)?;
    let short = args.short.as_deref();
    let tall = {
        let (document, _, _) = super::frames::document(ctx.state, short)?;
        let (w, h) = document.layout.preview_dimensions()?;
        h > w
    };
    let width = if tall { 360 } else { 640 };
    let mut tiles = Vec::with_capacity(times.len() * 2);
    let mut lines = Vec::new();
    for (n, (&reference, &ours)) in times.iter().zip(&args.at_us).enumerate() {
        let jpeg = research::frame(root, &found, reference, width)?;
        let picture = image::load_from_memory(&jpeg)
            .map_err(|e| format!("Could not read a frame: {e}"))?
            .to_rgba8();
        super::frames::wait_for_graphics(ctx.state, short, ours, ours)?;
        let (frame, at) = super::frames::render(ctx.state, short, ours, width)?;
        let mut copy = image::RgbaImage::new(frame.width, frame.height);
        super::views::blit_bgra(&mut copy, &frame, 0, 0);
        // The reference's tile takes the copy's size, so a pair lines up.
        let picture = image::imageops::resize(
            &picture,
            copy.width(),
            copy.height(),
            image::imageops::FilterType::Triangle,
        );
        let n = n + 1;
        tiles.push((
            picture,
            format!("{n}"),
            format!("reference {}", moment(reference)),
        ));
        tiles.push((copy, format!("{n}"), format!("ours {}", clock(at))));
        lines.push(format!(
            "{n}: reference {} beside ours {}",
            moment(reference),
            clock(at)
        ));
    }
    let png = super::storyboard::labelled_board(&tiles, 2)?;
    lines.push(
        "The reference on the left, ours on the right. Say what differs, fix it, and show the \
         user this board before the style is saved."
            .into(),
    );
    Ok(vec![Output::Png(png), Output::Text(lines.join("\n"))])
}

/// Captions read from the frames in `region` over `fromS`..`toS` (RES-6): where they sit, their
/// size, lines and words at once, colours and how words come on against what is said.
fn captions(
    root: &std::path::Path,
    id: &str,
    args: &VideoResearchArgs,
    stop: &dyn Fn() -> bool,
) -> Result<String, String> {
    use crate::media::caption_read;
    let found = research::load(root, id)?;
    let region = args.region.ok_or(
        "Give `region` [left, top, width, height] as shares: the part of the frame the \
         captions are in (look at `frames` first)",
    )?;
    if region.iter().any(|v| !(0.0..=1.0).contains(v))
        || region[2] <= 0.0
        || region[3] <= 0.0
        || region[0] + region[2] > 1.0001
        || region[1] + region[3] > 1.0001
    {
        return Err("`region` is [left, top, width, height], shares of the frame inside it".into());
    }
    let (from, to) = range(args, found.duration_us)?;
    let to = to.min(from + caption_read::MAX_US);
    let dir = research::folder(root, id)?;
    // When each word is said: a line's words spread evenly over it.
    let lines = research::transcript(root, id)?.unwrap_or_default();
    let said: Vec<u64> = lines
        .iter()
        .flat_map(|l| {
            let n = l.text.split_whitespace().count().max(1) as u64;
            let step = l.end_us.saturating_sub(l.start_us) / n;
            (0..n).map(move |i| l.start_us + i * step)
        })
        .collect();
    let read = caption_read::read(&dir.join(&found.video), region, from, to, &said, stop)?;
    let pct = |v: f32| format!("{:.0}%", v * 100.0);
    let mut out = vec![format!(
        "Captions in the region from {} to {} ({} frames at {} a second):",
        moment(from),
        moment(to),
        read.frames,
        caption_read::FPS
    )];
    if read.shown < 0.02 {
        out.push(
            "No caption found there: check the region on `frames`, or the captions may be \
             part of the footage (moving with it)."
                .into(),
        );
        return Ok(out.join("\n"));
    }
    out.push(format!(
        "- On screen {} of the time, centred at {}, {} of the frame; from {} to {} down.",
        pct(read.shown),
        pct(read.centre.0),
        pct(read.centre.1),
        pct(read.top),
        pct(read.bottom)
    ));
    out.push(format!(
        "- {} line(s) and about {} word(s) at once; a line {} of the frame's height.",
        read.lines,
        read.words,
        pct(read.line_height)
    ));
    let colour = |s: &Option<crate::style::measure::Swatch>| {
        s.as_ref().map_or("none".to_string(), |s| s.hex())
    };
    out.push(format!(
        "- Letters {}, outline {}, emphasis {}, box {}.",
        colour(&read.fill),
        colour(&read.outline),
        colour(&read.emphasis),
        colour(&read.boxed)
    ));
    // How words come on: changes against the words said while captions show.
    let (first, last) = (
        read.changes.first().copied().unwrap_or(from),
        read.changes.last().copied().unwrap_or(to),
    );
    let said: f64 = lines
        .iter()
        .filter(|l| l.end_us > first && l.start_us < last)
        .map(|l| {
            let length = l.end_us.saturating_sub(l.start_us).max(1) as f64;
            let inside = l.end_us.min(last).saturating_sub(l.start_us.max(first)) as f64;
            l.text.split_whitespace().count() as f64 * inside / length
        })
        .sum();
    let changes = read.changes.len().max(1) as f64;
    out.push(if said < 1.0 {
        format!(
            "- {} changes; no transcript words in that time to compare with.",
            read.changes.len()
        )
    } else {
        let per = said / changes;
        let way = if per <= 1.6 {
            "word by word"
        } else if per <= 4.0 {
            "a few words at a time"
        } else {
            "a phrase at a time"
        };
        format!(
            "- {} changes for about {said:.0} words said: {way} ({per:.1} words a change).",
            read.changes.len()
        )
    });
    out.push(format!(
        "Changes at: {}.",
        read.changes
            .iter()
            .take(40)
            .map(|t| moment(*t))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    out.push(
        "Measured, not read: the words come from `frames` `sharp: true`. Note it under the \
         `captions` section with the region and times."
            .into(),
    );
    Ok(out.join("\n"))
}

/// What `recipe` works from: one researched video's measures.
struct Measures {
    id: String,
    title: String,
    duration_us: u64,
    portrait: bool,
    /// Words said and the time from the first line's start to the last one's end.
    words: usize,
    spoken_us: u64,
    transitions: Vec<Transition>,
    moves: Vec<Move>,
    /// Captions read in the `region` given, with words said a change.
    captions: Option<(crate::media::caption_read::Reading, Option<f64>)>,
    sound: Option<crate::media::sound_read::Reading>,
    graphics: Option<crate::media::graphics_read::Reading>,
    /// The site files it under games.
    game: bool,
}

/// Edit like researched videos (RES-2): their measures as a draft preset (pace, zooms, captions,
/// music, sounds and graphics) and a draft caption look for the style, each number saying where
/// it came from; with several videos, the medians and how many videos each came from. Nothing
/// is saved: the agent shows the draft and saves it on the user's yes.
fn recipe(
    root: &std::path::Path,
    ids: &[&str],
    args: &VideoResearchArgs,
    say: &dyn Fn(f64, &str),
    stop: &dyn Fn() -> bool,
) -> Result<String, String> {
    let n = ids.len().max(1) as f64;
    let all = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            measures(
                root,
                id,
                args,
                &|share, what| say((i as f64 + share) / n, what),
                stop,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(recipe_text(&all))
}

/// Whether yt-dlp's info file in `dir` files the video under games (for research read before
/// its categories were kept).
fn info_says_game(dir: &std::path::Path) -> bool {
    std::fs::read_to_string(dir.join("video.info.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|info| {
            let found = info
                .get("categories")?
                .as_array()?
                .iter()
                .any(|c| c.as_str().is_some_and(|c| c.eq_ignore_ascii_case("gaming")));
            Some(found)
        })
        .unwrap_or(false)
}

/// One researched video's measures for `recipe`; `say` hears each step, with the share of
/// the video done.
fn measures(
    root: &std::path::Path,
    id: &str,
    args: &VideoResearchArgs,
    say: &dyn Fn(f64, &str),
    stop: &dyn Fn() -> bool,
) -> Result<Measures, String> {
    use crate::media::{caption_read, graphics_read, sound_read};
    let title = research::load(root, id).map_or_else(|_| id.to_string(), |r| r.title);
    say(0.0, &format!("Finding the cuts and zooms in {title}"));
    let found = research::measured(root, id, stop)?;
    let dir = research::folder(root, id)?;
    let game = found
        .categories
        .iter()
        .any(|c| c.eq_ignore_ascii_case("gaming"))
        || (found.categories.is_empty() && info_says_game(&dir));
    let video = dir.join(&found.video);
    let lines = research::transcript(root, id)?.unwrap_or_default();
    let words = lines
        .iter()
        .map(|l| l.text.split_whitespace().count())
        .sum();
    let spoken_us = match (lines.first(), lines.last()) {
        (Some(a), Some(b)) => b.end_us.saturating_sub(a.start_us),
        _ => 0,
    };
    let portrait = crate::media::ffmpeg::probe_video(&video)
        .map(|v| v.height > v.width)
        .unwrap_or(false);
    let captions = match args.region {
        Some(region) => {
            say(0.3, &format!("Reading the captions in {title}"));
            // The first two minutes with speech in them.
            let from = lines.first().map_or(0, |l| l.start_us);
            let to = (from + caption_read::MAX_US).min(found.duration_us);
            let said: Vec<u64> = lines
                .iter()
                .flat_map(|l| {
                    let n = l.text.split_whitespace().count().max(1) as u64;
                    let step = l.end_us.saturating_sub(l.start_us) / n;
                    (0..n).map(move |i| l.start_us + i * step)
                })
                .collect();
            let read = caption_read::read(&video, region, from, to, &said, stop)?;
            let (first, last) = (
                read.changes.first().copied().unwrap_or(from),
                read.changes.last().copied().unwrap_or(to),
            );
            let in_span = said.iter().filter(|&&t| t >= first && t < last).count();
            let per = (in_span > 0 && !read.changes.is_empty())
                .then(|| in_span as f64 / read.changes.len() as f64);
            Some((read, per))
        }
        None => None,
    };
    let speech: Vec<(u64, u64)> = lines.iter().map(|l| (l.start_us, l.end_us)).collect();
    say(
        0.5,
        &format!("Listening to the music and sounds in {title}"),
    );
    let sound = match sound_read::read(&video, 0, found.duration_us, &speech, stop) {
        Ok(mut read) => {
            split_hits(&dir, &video, &mut read, &speech, args.split, stop)?;
            Some(read)
        }
        Err(_) => None,
    };
    say(0.8, &format!("Looking for graphics in {title}"));
    let graphics = graphics_read::read(&video, &found.shot_starts().unwrap_or_default(), stop).ok();
    if stop() {
        return Err("Stopped".into());
    }
    Ok(Measures {
        id: id.to_string(),
        title: found.title.clone(),
        duration_us: found.duration_us,
        portrait,
        words,
        spoken_us,
        transitions: found.transitions.clone().unwrap_or_default(),
        moves: found.moves.clone().unwrap_or_default(),
        captions,
        sound,
        graphics,
        game,
    })
}

/// One video's numbers, as the recipe drafts from them.
struct Numbers {
    /// Words a minute, when the transcript has enough.
    wpm: Option<f64>,
    /// Cuts a minute, the median shot (s) and the dissolves; None for one shot.
    cuts: Option<(f64, f64, usize)>,
    /// Zoom-ins a minute, their median scale and whether most ease; None with none.
    zooms: Option<(f64, f64, bool)>,
    sound: Option<SoundNumbers>,
    /// Graphics a minute and their median time on screen (s).
    graphics: Option<(f64, Option<f64>)>,
}

/// One video's sound, as the recipe drafts from it.
#[derive(Clone, Copy)]
struct SoundNumbers {
    /// The share of the time a bed plays, and how far under the voice.
    bed: f64,
    under: Option<f64>,
    /// Sound hits a minute.
    hits: f64,
    /// Those that are likely the edit's a minute, and whether that is clear of chance; None when
    /// the picture is not measured.
    edits: Option<(f64, bool)>,
    /// Whether the effects were split from the voice and music.
    split: bool,
}

fn numbers(m: &Measures) -> Numbers {
    let minutes = (m.duration_us as f64 / 60e6).max(1.0 / 60.0);
    let wpm =
        (m.words >= 30 && m.spoken_us > 0).then(|| m.words as f64 / (m.spoken_us as f64 / 60e6));
    let starts: Vec<u64> = m.transitions.iter().map(Transition::shot_start).collect();
    let cuts = (!starts.is_empty()).then(|| {
        let mut lengths: Vec<f64> = std::iter::once(0)
            .chain(starts.iter().copied())
            .chain(std::iter::once(m.duration_us))
            .collect::<Vec<_>>()
            .windows(2)
            .map(|w| w[1].saturating_sub(w[0]) as f64 / 1e6)
            .collect();
        lengths.sort_by(f64::total_cmp);
        let dissolves = m
            .transitions
            .iter()
            .filter(|t| t.kind == Kind::Dissolve)
            .count();
        (
            starts.len() as f64 / minutes,
            lengths[lengths.len() / 2],
            dissolves,
        )
    });
    let zooms: Vec<&Move> = m
        .moves
        .iter()
        .filter(|v| v.kind == MoveKind::ZoomIn)
        .collect();
    let zooms = (!zooms.is_empty()).then(|| {
        let mut scales: Vec<f32> = zooms.iter().map(|v| v.scale).collect();
        scales.sort_by(f32::total_cmp);
        (
            zooms.len() as f64 / minutes,
            scales[scales.len() / 2] as f64,
            zooms.iter().filter(|v| v.eased).count() * 2 >= zooms.len(),
        )
    });
    let sound = m.sound.as_ref().map(|read| {
        let bed: u64 = read.bed.iter().map(|(a, b)| b - a).sum();
        let share = bed as f64 / read.to_us.saturating_sub(read.from_us).max(1) as f64;
        let shown: Vec<(u64, u64)> = m.graphics.as_ref().map_or(Vec::new(), |g| g.shown());
        // The part heard may be shorter than the video.
        let minutes = (read.to_us.saturating_sub(read.from_us) as f64 / 60e6).max(1e-6);
        let edits = (!m.transitions.is_empty() || !m.moves.is_empty()).then(|| {
            let on = OnPicture::of(read, &m.transitions, &m.moves, &shown);
            (on.edits() / minutes, on.clear())
        });
        SoundNumbers {
            bed: share,
            under: read.bed_under_voice_db().map(f64::from),
            hits: read.hits.len() as f64 / minutes,
            edits,
            split: read.split,
        }
    });
    let graphics = m.graphics.as_ref().map(|g| (g.per_minute(), g.median_s()));
    Numbers {
        wpm,
        cuts,
        zooms,
        sound,
        graphics,
    }
}

fn median(values: &[f64]) -> f64 {
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

/// For a recipe of several videos: how many videos a number came from, each one's value, and
/// whether they differ a lot (the largest over 1.5 times the smallest). Empty for one video.
fn across(values: &[f64], total: usize, decimals: usize) -> String {
    if total < 2 {
        return String::new();
    }
    let each: Vec<String> = values.iter().map(|v| format!("{v:.decimals$}")).collect();
    let (lo, hi) = values
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &v| (lo.min(v), hi.max(v)));
    let differ = values.len() > 1 && hi > lo.max(0.0) * 1.5 + 1e-9;
    format!(
        " Median of {} of {total} videos ({}){}.",
        values.len(),
        each.join(", "),
        if differ {
            "; they differ a lot: ask the user which to follow"
        } else {
            ""
        }
    )
}

/// For a recipe of several videos whose choice differs: how many chose each. Empty when they
/// agree.
fn split(choices: &[&str]) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for c in choices {
        match counts.iter_mut().find(|(name, _)| name == c) {
            Some((_, n)) => *n += 1,
            None => counts.push((c, 1)),
        }
    }
    if counts.len() < 2 {
        return String::new();
    }
    format!(
        " They differ: {}.",
        counts
            .iter()
            .map(|(c, n)| format!("`{c}` in {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn pace_preset(wpm: f64) -> &'static str {
    if wpm >= 190.0 {
        "tight"
    } else if wpm >= 155.0 {
        "balanced"
    } else {
        "gentle"
    }
}

/// Several caption readings as one: the medians of their numbers, the first one's colours.
fn merged_captions(
    reads: &[&(crate::media::caption_read::Reading, Option<f64>)],
) -> (crate::media::caption_read::Reading, Option<f64>) {
    let mut out = reads[0].clone();
    if reads.len() < 2 {
        return out;
    }
    let m = |f: &dyn Fn(&crate::media::caption_read::Reading) -> f64| {
        median(&reads.iter().map(|r| f(&r.0)).collect::<Vec<_>>())
    };
    let read = &mut out.0;
    read.shown = m(&|r| r.shown as f64) as f32;
    read.centre = (
        m(&|r| r.centre.0 as f64) as f32,
        m(&|r| r.centre.1 as f64) as f32,
    );
    read.top = m(&|r| r.top as f64) as f32;
    read.bottom = m(&|r| r.bottom as f64) as f32;
    read.line_height = m(&|r| r.line_height as f64) as f32;
    read.lines = m(&|r| r.lines as f64).round() as u32;
    read.words = m(&|r| r.words as f64).round() as u32;
    let pers: Vec<f64> = reads.iter().filter_map(|r| r.1).collect();
    out.1 = (!pers.is_empty()).then(|| median(&pers));
    out
}

/// The recipe's lines, its draft preset and its draft caption look (when captions were read).
fn recipe_draft(all: &[Measures]) -> (Vec<String>, Value, Option<Value>) {
    let total = all.len();
    let nums: Vec<Numbers> = all.iter().map(numbers).collect();
    let titles = all
        .iter()
        .map(|m| m.title.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let ids = all
        .iter()
        .map(|m| m.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let mut said = vec![if total == 1 {
        format!("Recipe from {} ({}):", all[0].title, all[0].id)
    } else {
        format!(
            "Recipe from {total} videos: {} (medians):",
            all.iter()
                .map(|m| format!("{} ({})", m.title, m.id))
                .collect::<Vec<_>>()
                .join(", ")
        )
    }];
    let mut values = serde_json::Map::new();
    let mut choices = serde_json::Map::new();
    let mut rules = vec![format!(
        "Edited like {titles} (`video_research` {ids}): pace, zooms, captions, sound and \
         graphics as measured there."
    )];
    let portraits = all.iter().filter(|m| m.portrait).count();
    if portraits * 2 > total {
        values.insert("layout".into(), json!({ "aspectRatio": "9:16" }));
        said.push(format!(
            "- Shape: portrait, so 9:16.{}",
            if portraits < total {
                format!(" They differ: portrait in {portraits} of {total}.")
            } else {
                String::new()
            }
        ));
    } else if portraits > 0 {
        said.push(format!(
            "- Shape: landscape in {} of {total}, so kept.",
            total - portraits
        ));
    }

    // Pace: words a minute picks how hard silence is cut.
    let wpms: Vec<f64> = nums.iter().filter_map(|n| n.wpm).collect();
    if wpms.is_empty() {
        said.push("- Pace: too few words in the transcript to say.".into());
    } else {
        let wpm = median(&wpms);
        let preset = pace_preset(wpm);
        said.push(format!(
            "- Pace: {wpm:.0} words a minute (transcript), so silence cuts `{preset}` (a guess \
             from the pace).{}{}",
            across(&wpms, total, 0),
            split(&wpms.iter().map(|&w| pace_preset(w)).collect::<Vec<_>>())
        ));
        choices.insert(
            "silence".into(),
            json!({ "apply": true, "preset": preset, "microphones": "all" }),
        );
    }

    // Cuts.
    let cut: Vec<(f64, f64, usize)> = nums.iter().filter_map(|n| n.cuts).collect();
    if cut.is_empty() {
        said.push("- Shots: one shot, no cuts.".into());
    } else {
        let per_minute: Vec<f64> = nums.iter().map(|n| n.cuts.map_or(0.0, |c| c.0)).collect();
        let shot = median(&cut.iter().map(|c| c.1).collect::<Vec<_>>());
        said.push(format!(
            "- Shots: {:.1} cuts a minute, a shot {shot:.1} s at the median ({} dissolves) \
             (rhythm). No setting holds this: match it with layout switches and b-roll.{}",
            median(&per_minute),
            cut.iter().map(|c| c.2).sum::<usize>(),
            across(&per_minute, total, 1)
        ));
        rules.push(format!(
            "A shot lasts about {:.0} s: switch layouts or cut to b-roll that often.",
            shot.max(1.0)
        ));
    }

    // Zooms.
    let zoomed: Vec<(f64, f64, bool)> = nums.iter().filter_map(|n| n.zooms).collect();
    if zoomed.len() * 2 < total || zoomed.is_empty() {
        said.push(if total == 1 {
            "- Zooms: none, so no zooms.".into()
        } else {
            format!(
                "- Zooms: in only {} of {total} videos, so no zooms.",
                zoomed.len()
            )
        });
        choices.insert("zooms".into(), json!({ "apply": false }));
    } else {
        let all_rates: Vec<f64> = nums.iter().map(|n| n.zooms.map_or(0.0, |z| z.0)).collect();
        let per_minute = median(&all_rates);
        let scale = median(&zoomed.iter().map(|z| z.1).collect::<Vec<_>>()).clamp(1.1, 2.5);
        let eased = zoomed.iter().filter(|z| z.2).count() * 2 >= zoomed.len();
        // A zoom is held at least until the next is due, at most 5 s.
        let hold_ms = ((60_000.0 / per_minute.max(0.1)) as u32 / 2).clamp(1500, 5000);
        said.push(format!(
            "- Zooms: {per_minute:.1} zoom-ins a minute to {scale:.2}x at the median, {} \
             (rhythm).{}",
            if eased { "eased" } else { "not eased" },
            across(&all_rates, total, 1)
        ));
        let games = all.iter().filter(|m| m.game).count();
        if games * 2 > total {
            // A game has no clicks to zoom on: snap zooms on its moments, as many a minute.
            let most = per_minute.ceil().max(1.0) as u64;
            said.push(format!(
                "  A game video{}, so no mouse zooms: snap zooms on the big moments (`moments` \
                 `hype`), at most {most} a minute (limits).",
                if games < total {
                    format!(" ({games} of {total})")
                } else {
                    String::new()
                }
            ));
            choices.insert("zooms".into(), json!({ "apply": false }));
            choices.insert("moments".into(), json!({ "apply": true }));
            choices.insert("limits".into(), json!({ "zoomsPerMinute": most }));
            rules.push(format!(
                "Snap zooms on the game's big moments, about {per_minute:.0} a minute{}.",
                if eased { ", easing out" } else { "" }
            ));
        } else {
            choices.insert(
                "zooms".into(),
                json!({ "apply": true, "settings": {
                    "clickScale": (scale * 100.0).round() / 100.0,
                    "minHoldMs": hold_ms,
                    "mergeGapMs": hold_ms
                }}),
            );
            rules.push(format!(
                "About {per_minute:.0} zooms a minute, one clean move each{}.",
                if eased { ", eased" } else { "" }
            ));
        }
    }

    // Captions.
    let mut style = None;
    let reads: Vec<_> = all.iter().filter_map(|m| m.captions.as_ref()).collect();
    let showing: Vec<_> = reads
        .iter()
        .copied()
        .filter(|r| r.0.shown >= 0.05)
        .collect();
    let from = |n: usize| {
        if total < 2 {
            String::new()
        } else {
            format!(" From {n} of {total} videos; colours from the first.")
        }
    };
    if reads.is_empty() {
        said.push(
            "- Captions: not measured; give `region` (where they sit, from `frames`) to measure them.".into(),
        );
    } else if showing.is_empty() || showing.len() * 2 < reads.len() {
        said.push(format!(
            "- Captions: none in the region, so captions off.{}",
            if total < 2 {
                String::new()
            } else {
                format!(" Captions in {} of {}.", showing.len(), reads.len())
            }
        ));
        values.insert("captions".into(), json!({ "enabled": false }));
    } else {
        let (read, per) = merged_captions(&showing);
        let (position, offset) = if read.centre.1 > 0.66 {
            ("bottom", (1.0 - read.bottom) * 100.0)
        } else if read.centre.1 < 0.33 {
            ("top", read.top * 100.0)
        } else {
            ("middle", 0.0)
        };
        // A line with its outline is about 1.25 of the font's size.
        let font = read.line_height * 100.0 / 1.25;
        let way_of = |per: Option<f64>| match per {
            Some(p) if p <= 1.6 => "pop",
            Some(_) => "static",
            None => "karaoke",
        };
        let way = way_of(per);
        said.push(format!(
            "- Captions: on {:.0}% of the time, {position} ({offset:.0}% from the edge), font \
             {font:.1}% of the height, {} line(s), about {} words at once, {} (captions).{}{}",
            read.shown * 100.0,
            read.lines,
            read.words,
            match per {
                Some(p) => format!("{p:.1} words a change, so `{way}`"),
                None => "no words to time changes against, so `karaoke` (a guess)".into(),
            },
            from(showing.len()),
            if total < 2 {
                String::new()
            } else {
                split(&showing.iter().map(|r| way_of(r.1)).collect::<Vec<_>>())
            }
        ));
        values.insert(
            "captions".into(),
            json!({
                "enabled": true,
                "position": position,
                "offsetPct": (offset * 10.0).round() / 10.0,
                "fontSizePct": (font * 10.0).round() / 10.0,
                "maxWords": read.words.clamp(1, 12),
                "maxLines": read.lines.clamp(1, 3)
            }),
        );
        let mut look = json!({ "style": way, "outline": read.outline.is_some() });
        if let Some(fill) = &read.fill {
            look["textColor"] = json!(fill.hex());
        }
        if let Some(emphasis) = &read.emphasis {
            look["emphasis"] = json!(true);
            look["emphasisColor"] = json!(emphasis.hex());
        }
        if let Some(boxed) = &read.boxed {
            look["boxed"] = json!({ "on": true, "color": boxed.hex(), "opacity": 1.0 });
        }
        style = Some(json!({ "captions": look }));
    }

    // Sound.
    let sounds: Vec<SoundNumbers> = nums.iter().filter_map(|n| n.sound).collect();
    if sounds.is_empty() {
        said.push("- Sound: not measured (no sound read).".into());
    } else {
        let shares: Vec<f64> = sounds.iter().map(|s| s.bed * 100.0).collect();
        let share = median(&shares) / 100.0;
        if share >= 0.5 {
            let unders: Vec<f64> = sounds.iter().filter_map(|s| s.under).collect();
            let under = (!unders.is_empty()).then(|| median(&unders));
            said.push(format!(
                "- Music: a bed {:.0}% of the time{} (sound).{}",
                share * 100.0,
                under.map_or(String::new(), |u| format!(", {u:.0} dB under the voice")),
                across(&shares, total, 0)
            ));
            choices.insert("music".into(), json!({ "apply": true }));
            if let Some(under) = under {
                values.insert(
                    "audio".into(),
                    json!({ "normalize": true,
                            "musicUnderSpeechDb": under.round().clamp(6.0, 30.0) }),
                );
            }
        } else {
            said.push(format!(
                "- Music: a bed only {:.0}% of the time, so none (sound).{}",
                share * 100.0,
                across(&shares, total, 0)
            ));
            choices.insert("music".into(), json!({ "apply": false }));
        }
        let all: Vec<f64> = sounds.iter().map(|s| s.hits).collect();
        let matched: Vec<f64> = sounds.iter().filter_map(|s| s.edits.map(|e| e.0)).collect();
        let hits = if matched.len() == sounds.len() {
            matched
        } else {
            all.clone()
        };
        let per_minute = median(&hits);
        said.push(if hits == all {
            format!(
                "- Sound effects: {per_minute:.1} a minute (sound), game and voice sounds \
                 included: the picture is not measured to tell them apart; look at their \
                 moments to say what they go with.{}",
                across(&hits, total, 1)
            )
        } else {
            format!(
                "- Sound effects: about {per_minute:.1} a minute are likely the edit's (they land \
                 on a cut, zoom or graphic more than chance would; sound and rhythm); {:.1} a \
                 minute hit in all, the rest likely the game's or the voice's.{}{}",
                median(&all),
                if !sounds.iter().all(|s| s.split) {
                    " Uncertain: the effects are not split from the voice and music (`split`)."
                } else if !sounds.iter().all(|s| s.edits.is_some_and(|e| e.1)) {
                    " Uncertain: the count is close to chance, as in a video full of game \
                     sounds; ask the user how many they hear."
                } else {
                    ""
                },
                across(&hits, total, 1)
            )
        });
        // A count that couldn't tell the edit's sounds from the game's is no reason to turn the
        // preset's own off: the draft leaves them alone (the RES-2 run, 24 Dec).
        let sure = hits != all
            && sounds
                .iter()
                .all(|s| s.split && s.edits.is_some_and(|e| e.1));
        if sure {
            choices.insert(
                "sounds".into(),
                json!({ "apply": per_minute >= 0.5,
                        "perMinute": (per_minute * 10.0).round() / 10.0 }),
            );
        } else if let Some(line) = said.last_mut() {
            line.push_str(" The draft leaves sounds as the preset has them.");
        }
    }

    // Graphics.
    let graphics: Vec<(f64, Option<f64>)> = nums.iter().filter_map(|n| n.graphics).collect();
    if graphics.is_empty() {
        said.push(
            "- Graphics: not measured (the frames could not be read): count them on `frames` \
             and set `choices.graphics.perMinute`."
                .into(),
        );
    } else {
        let rates: Vec<f64> = graphics.iter().map(|g| g.0).collect();
        let per_minute = median(&rates);
        let lengths: Vec<f64> = graphics.iter().filter_map(|g| g.1).collect();
        if lengths.is_empty() {
            said.push(format!(
                "- Graphics: none found over the shots (frames, an estimate), so none.{}",
                across(&rates, total, 1)
            ));
            choices.insert("graphics".into(), json!({ "apply": false }));
        } else {
            let length = median(&lengths);
            said.push(format!(
                "- Graphics: about {per_minute:.1} a minute, on screen {length:.1} s at the \
                 median (frames). An estimate: parts of the picture that appear over a shot \
                 and go; check a few on `frames`.{}",
                across(&rates, total, 1)
            ));
            choices.insert(
                "graphics".into(),
                json!({ "apply": per_minute >= 0.3,
                        "perMinute": (per_minute * 10.0).round() / 10.0 }),
            );
            rules.push(format!(
                "About {per_minute:.1} graphics a minute, each on screen about {:.0} s.",
                length.max(1.0)
            ));
        }
    }
    let preset = json!({
        "description": format!("Edited like {titles}."),
        "values": values,
        "choices": choices,
        "rules": rules.iter().map(|r| format!("- {r}")).collect::<Vec<_>>().join("\n"),
    });
    (said, preset, style)
}

fn recipe_text(all: &[Measures]) -> String {
    let (mut said, preset, style) = recipe_draft(all);
    said.push(format!(
        "\nDraft preset, for `library` `kind: preset` `op: set` `set` (name: the preset to start \
         from; `saveAs`: a new name):\n{}",
        serde_json::to_string_pretty(&preset).unwrap_or_default()
    ));
    if let Some(style) = style {
        said.push(format!(
            "\nDraft caption look, for `library` `kind: style` `op: set` `set` (`saveAs`):\n{}",
            serde_json::to_string_pretty(&style).unwrap_or_default()
        ));
    }
    said.push(
        "\nShow the user this recipe and change what they say. Save nothing before their yes; \
         then `library` `op: use` the preset, and edit with it."
            .into(),
    );
    said.join("\n")
}

/// The sound under the voice over `fromS`..`toS` (RES-7): the voice's level, a bed under it and
/// whether it ducks, and short sounds that hit, against when the transcript says someone speaks.
/// The most of a video one `graphics` call reads.
const GRAPHICS_US: u64 = 300_000_000;

fn graphics(
    root: &std::path::Path,
    id: &str,
    args: &VideoResearchArgs,
    stop: &dyn Fn() -> bool,
) -> Result<String, String> {
    use crate::media::graphics_read;
    let found = research::measured(root, id, stop)?;
    let (from, asked) = range(args, found.duration_us)?;
    let to = asked.min(from + GRAPHICS_US);
    let video = research::folder(root, id)?.join(&found.video);
    let cuts = found.shot_starts().unwrap_or_default();
    let mut read = graphics_read::read_part(&video, &cuts, (from, to), stop)?;
    graphics_read::entrances(&video, &mut read.found, stop)?;
    let mut said = graphics_text(&read, from, to);
    if to < asked {
        said.push_str(&format!(
            "\n… more: `graphics` with fromS: {}",
            to / 1_000_000
        ));
    }
    Ok(said)
}

/// Where an area sits and its size: `top left, 23×37% of the frame`.
fn place(area: &[f32; 4]) -> String {
    let third = |middle: f32| ((middle * 3.0) as usize).min(2);
    let across = ["left", "centre", "right"][third(area[0] + area[2] / 2.0)];
    let down = ["top", "middle", "bottom"][third(area[1] + area[3] / 2.0)];
    let at = match (down, across) {
        ("middle", "centre") => "centre".to_string(),
        _ => format!("{down} {across}"),
    };
    format!(
        "{at}, {:.0}×{:.0}% of the frame",
        area[2] * 100.0,
        area[3] * 100.0
    )
}

fn graphics_text(read: &crate::media::graphics_read::Reading, from: u64, to: u64) -> String {
    use crate::media::graphics_read::Graphic;
    let (standing, passing): (Vec<&Graphic>, Vec<&Graphic>) =
        read.found.iter().partition(|g| g.standing);
    let mut out = Vec::new();
    let stretch = format!("from {} to {}", moment(from), moment(to));
    if passing.is_empty() {
        out.push(format!("No graphics that come and go found {stretch}."));
    } else {
        let ways = most_first(
            passing
                .iter()
                .filter_map(|g| g.entrance)
                .map(|e| e.words().to_string()),
        );
        out.push(format!(
            "{} graphics {stretch}: {:.1} a minute, half stay under {:.1} s{}.",
            passing.len(),
            read.per_minute(),
            read.median_s().unwrap_or_default(),
            if ways.is_empty() {
                String::new()
            } else {
                format!("; {}", ways.join(", "))
            }
        ));
    }
    let mut places: Vec<[f32; 4]> = Vec::new();
    for g in &standing {
        let new = places.iter().all(|p| {
            let middle = |a: &[f32; 4], i: usize| a[i] + a[i + 2] / 2.0;
            (0..2).any(|i| (middle(p, i) - middle(&g.area, i)).abs() > p[i + 2] / 2.0)
        });
        if new {
            places.push(g.area);
        }
    }
    for area in &places {
        out.push(format!(
            "Part of the layout (a camera frame or a game's display): {}.",
            place(area)
        ));
    }
    for g in passing {
        let mut line = format!(
            "{}–{} ({:.1} s) {}",
            tenths(g.from_us),
            tenths(g.to_us),
            (g.to_us - g.from_us) as f64 / 1e6,
            place(&g.area)
        );
        if let Some(e) = g.entrance {
            line.push_str(&format!(", {}", e.words()));
        }
        if g.over_cut {
            line.push_str(", stays over a cut");
        }
        out.push(line);
    }
    out.push(
        "Look at them with `frames` `atS`; captions are measured by `captions`. Ones that move \
         all the time, faint or tiny ones are missed."
            .into(),
    );
    out.join("\n")
}

fn sound(
    root: &std::path::Path,
    id: &str,
    args: &VideoResearchArgs,
    stop: &dyn Fn() -> bool,
) -> Result<String, String> {
    use crate::media::sound_read;
    let found = research::load(root, id)?;
    let (from, to) = range(args, found.duration_us)?;
    let to = to.min(from + sound_read::MAX_US);
    let lines = research::transcript(root, id)?.unwrap_or_default();
    let speech: Vec<(u64, u64)> = lines.iter().map(|l| (l.start_us, l.end_us)).collect();
    let dir = research::folder(root, id)?;
    let video = dir.join(&found.video);
    let mut read = sound_read::read(&video, from, to, &speech, stop)?;
    split_hits(&dir, &video, &mut read, &speech, args.split, stop)?;
    let picture = (found.transitions.is_some() || found.moves.is_some()).then(|| {
        (
            found.transitions.clone().unwrap_or_default(),
            found.moves.clone().unwrap_or_default(),
        )
    });
    Ok(sound_text(&read, !lines.is_empty(), picture.as_ref()))
}

/// Gets the model that splits sound effects out when it is asked for and not here yet.
fn split_model(ctx: &Ctx, args: &VideoResearchArgs) -> Result<(), String> {
    use crate::media::sound_split;
    if !args.split {
        return Ok(());
    }
    sound_split::download(
        &sound_split::default_model_dir(),
        &|f| ctx.progress(f, "Downloading the sound split model"),
        &|| ctx.stopped(),
    )
}

/// Takes `read`'s hits from the video's sound effects alone and its bed from the music alone,
/// when the model for it is ready or `asked` for; kept beside the video. Left as they are when
/// it fails unasked.
fn split_hits(
    dir: &std::path::Path,
    video: &std::path::Path,
    read: &mut crate::media::sound_read::Reading,
    speech: &[(u64, u64)],
    asked: bool,
    stop: &dyn Fn() -> bool,
) -> Result<(), String> {
    use crate::media::sound_split;
    if !asked && !sound_split::ready() {
        return Ok(());
    }
    let split = sound_split::kept(
        &dir.join("split.json"),
        video,
        read.from_us,
        read.to_us,
        &|| sound_split::load(&sound_split::default_model_dir()),
        stop,
    );
    match split {
        Ok(split) => read.split(&split, speech),
        Err(e) if asked || stop() => return Err(e),
        Err(_) => {}
    }
    Ok(())
}

/// How many sounds land on a picture event, against how many would by chance. Chance is
/// measured around each event: a game in a loud fight puts many sounds near a cut placed there,
/// and edits cut most where the game is loudest, so the share of the time near an event
/// says too little (RES-12). On 3 minutes of GTA with 30 stock sounds placed, and cuts put
/// near the game's own sounds, the count was off by 2.6 this way and by 8.1 the old way.
struct OnPicture {
    on: usize,
    /// Each stretch near an event (events closer than that joined): its time, how many sounds
    /// would land in it by chance, judged by the sounds around it, and the sounds in it.
    windows: Vec<Window>,
}

struct Window {
    from: u64,
    to: u64,
    chance: f64,
    hits: usize,
}

/// The sounds this far around an event tell how busy the sound is there.
const AROUND_US: u64 = 2_000_000;

impl OnPicture {
    fn of(
        read: &crate::media::sound_read::Reading,
        transitions: &[Transition],
        moves: &[Move],
        graphics: &[(u64, u64)],
    ) -> OnPicture {
        let events: Vec<(u64, u64)> = transitions
            .iter()
            .flat_map(|t| [t.start_us, t.shot_start()])
            .chain(moves.iter().map(|m| m.start_us))
            .chain(graphics.iter().map(|g| g.0))
            .map(|at| {
                (
                    at.saturating_sub(ON_PICTURE_US).max(read.from_us),
                    (at + ON_PICTURE_US).min(read.to_us),
                )
            })
            .collect();
        let joined = crate::ranges::merge(events);
        let inside = |t: u64| joined.iter().any(|&(a, b)| t >= a && t <= b);
        let covered_in = |a: u64, b: u64| -> u64 {
            joined
                .iter()
                .map(|&(x, y)| y.min(b).saturating_sub(x.max(a)))
                .sum()
        };
        let windows = joined
            .iter()
            .map(|&(from, to)| {
                let (a, b) = (
                    from.saturating_sub(AROUND_US).max(read.from_us),
                    (to + AROUND_US).min(read.to_us),
                );
                let clear = (b - a).saturating_sub(covered_in(a, b));
                let around = read
                    .hits
                    .iter()
                    .filter(|h| h.at_us >= a && h.at_us < b && !inside(h.at_us))
                    .count();
                Window {
                    from,
                    to,
                    chance: if clear == 0 {
                        0.0
                    } else {
                        around as f64 * (to - from) as f64 / clear as f64
                    },
                    hits: read
                        .hits
                        .iter()
                        .filter(|h| h.at_us >= from && h.at_us <= to)
                        .count(),
                }
            })
            .collect();
        OnPicture {
            on: read.hits.iter().filter(|h| inside(h.at_us)).count(),
            windows,
        }
    }

    fn by_chance(&self) -> f64 {
        self.windows.iter().map(|w| w.chance).sum()
    }

    /// About how many are the edit's: those on the picture, less what would land there by
    /// chance.
    fn edits(&self) -> f64 {
        (self.on as f64 - self.by_chance()).max(0.0)
    }

    /// Whether the edit's sounds stand out from chance.
    fn clear(&self) -> bool {
        self.on >= 5 && self.on as f64 >= 1.5 * self.by_chance()
    }

    /// For a sound at `at`, whether it is likely the edit's: Some(true) when it lands on the
    /// picture where little else sounds, Some(false) where the sound around is so busy that it
    /// may be chance, None off the picture.
    fn likely(&self, at: u64) -> Option<bool> {
        self.windows
            .iter()
            .find(|w| at >= w.from && at <= w.to)
            .map(|w| w.chance / w.hits.max(1) as f64 <= LIKELY_CHANCE)
    }
}

/// A sound on the picture is likely the edit's when this or less of it would be there anyway.
const LIKELY_CHANCE: f64 = 0.3;

/// Within this of a picture event, a short sound is taken as the edit's sound effect.
const ON_PICTURE_US: u64 = 150_000;

/// The picture event a sound at `at` lands on: a cut or transition, a zoom or pan starting, a
/// graphic coming on. Edits put their sound effects there; a game's shots and bounces and the
/// voice's plosives mostly fall elsewhere.
fn picture_event(
    at: u64,
    transitions: &[Transition],
    moves: &[Move],
    graphics: &[(u64, u64)],
) -> Option<&'static str> {
    let near = |t: u64| t.abs_diff(at) <= ON_PICTURE_US;
    if transitions
        .iter()
        .any(|t| near(t.start_us) || near(t.shot_start()))
    {
        Some("a cut")
    } else if moves.iter().any(|m| near(m.start_us)) {
        Some(
            match moves.iter().find(|m| near(m.start_us)).map(|m| m.kind) {
                Some(MoveKind::ZoomIn | MoveKind::ZoomOut) => "a zoom",
                _ => "a pan",
            },
        )
    } else if graphics.iter().any(|g| near(g.0)) {
        Some("a graphic")
    } else {
        None
    }
}

fn sound_text(
    read: &crate::media::sound_read::Reading,
    transcript: bool,
    picture: Option<&(Vec<Transition>, Vec<Move>)>,
) -> String {
    let db = |v: Option<f32>| v.map_or("not measured".to_string(), |v| format!("{v:.0} dBFS"));
    let mut out = vec![format!(
        "Sound from {} to {}:",
        moment(read.from_us),
        moment(read.to_us)
    )];
    if !transcript {
        out.push("- No transcript, so speech and pauses are not told apart.".into());
    }
    out.push(format!(
        "- Voice {}, pauses {}, dips between words {}.",
        db(read.voice_db),
        db(read.pause_db),
        db(read.dip_db)
    ));
    let total = read.to_us.saturating_sub(read.from_us).max(1) as f64;
    let bed: u64 = read.bed.iter().map(|(a, b)| b - a).sum();
    out.push(if read.bed.is_empty() {
        "- No bed: the pauses are quiet.".into()
    } else {
        format!(
            "- A bed (music or a steady sound) plays {:.0}% of the time: {}.",
            bed as f64 * 100.0 / total,
            read.bed
                .iter()
                .take(12)
                .map(|(a, b)| format!("{}-{}", moment(*a), moment(*b)))
                .collect::<Vec<_>>()
                .join(", ")
        )
    });
    if let Some(under) = read.bed_under_voice_db() {
        out.push(format!("- The bed sits {under:.0} dB under the voice."));
    }
    if !read.changes.is_empty() {
        out.push(format!(
            "- The music changes at {} ({}).",
            read.changes
                .iter()
                .take(20)
                .map(|c| {
                    let level = if c.moved_db.abs() < 3.0 {
                        "as loud".to_string()
                    } else {
                        format!("{:+.0} dB", c.moved_db)
                    };
                    if c.new_song {
                        format!("{} (a new song, {level})", moment(c.at_us))
                    } else {
                        format!("{} ({level})", moment(c.at_us))
                    }
                })
                .collect::<Vec<_>>()
                .join(", "),
            if read.split {
                "the music split from the rest: a new song by its beat or its sound, levels away \
                 from speech"
            } else {
                "its level away from speech; a new song as loud is not found without `split`"
            }
        ));
    }
    match read.ducks_db() {
        Some(d) if d >= 3.0 => {
            out.push(format!("- It ducks about {d:.0} dB while someone speaks."))
        }
        Some(_) => out.push("- It does not duck while someone speaks.".into()),
        None => {}
    }
    if read.hits.is_empty() {
        out.push("- No short sounds hit.".into());
    } else {
        let on = |at: u64| picture.and_then(|(t, m)| picture_event(at, t, m, &[]));
        let marks = picture.map(|(t, m)| OnPicture::of(read, t, m, &[]));
        out.push(format!(
            "- {} {} ({} in pauses){}:",
            read.hits.len(),
            if read.split {
                "sound effect(s), split from the voice and music"
            } else {
                "short sound(s) hit"
            },
            read.hits.iter().filter(|h| !h.in_speech).count(),
            match picture {
                Some((t, m)) => {
                    let on = OnPicture::of(read, t, m, &[]);
                    format!(
                        "; {} land on a cut, zoom or pan, {:.0} would by chance, so {}",
                        on.on,
                        on.by_chance(),
                        if on.clear() {
                            format!(
                                "about {:.0} are likely the edit's, the rest the game's or the \
                                 voice's",
                                on.edits()
                            )
                        } else {
                            "which are the edit's is uncertain".into()
                        }
                    )
                }
                None => "; the picture is not measured (`rhythm`), so game sounds are not told \
                         apart from the edit's"
                    .into(),
            }
        ));
        for hit in read.hits.iter().take(30) {
            out.push(format!(
                "  {} for {:.1} s, {:+.0} dB against the voice{}{}",
                moment(hit.at_us),
                (hit.length_us as f64 / 1e6).max(0.1),
                hit.over_db,
                if hit.in_speech { ", over speech" } else { "" },
                on(hit.at_us).map_or(String::new(), |e| format!(
                    ", on {e}{}",
                    match marks.as_ref().and_then(|m| m.likely(hit.at_us)) {
                        Some(true) => ", likely the edit's",
                        Some(false) => ", maybe the game's: much else sounds around it",
                        None => "",
                    }
                ))
            ));
        }
    }
    if !read.split && crate::media::sound_split::compiled_in() {
        out.push(format!(
            "- Effects under the voice, music or game are mostly missed this way. `split: true` \
             reads them alone{}.",
            if crate::media::sound_split::model_present(
                &crate::media::sound_split::default_model_dir()
            ) {
                if cfg!(target_os = "macos") {
                    " (slow here: it runs on the processor)".to_string()
                } else {
                    " (slow here: no NVIDIA GPU ready)".to_string()
                }
            } else {
                format!(
                    "; the first time downloads {} MB: ask the user",
                    crate::media::sound_split::DOWNLOAD_MB
                )
            }
        ));
    }
    out.push(
        "Measured, not heard: look at a hit's moment with `frames` `atS` to see what it goes \
         with. Note it under the `sound` section."
            .into(),
    );
    out.join("\n")
}

fn frames(
    root: &std::path::Path,
    id: &str,
    args: &VideoResearchArgs,
    stop: &dyn Fn() -> bool,
) -> Result<Vec<Output>, String> {
    let found = if args.shots {
        research::measured(root, id, stop)?
    } else {
        research::load(root, id)?
    };
    let (from, to) = range(args, found.duration_us)?;
    let shots = if args.shots {
        found.shot_starts()
    } else {
        None
    };
    let most = if args.sharp { SHARP_FRAMES } else { MAX_FRAMES };
    let count = args.count.map(|c| c as usize).unwrap_or(12).clamp(1, most);
    let times = if args.at_s.is_empty() {
        research::frame_times(from, to, count, shots.as_deref())
    } else {
        cue_times(&args.at_s, found.duration_us, most)?
    };
    let (width, height, columns) = match times.len() {
        // Stacked, so a client shrinking the board to its longest side keeps them readable.
        _ if args.sharp => (1024, 576, 1),
        1 | 2 => (960, 540, times.len() as u32),
        3..=6 => (640, 360, 3),
        _ => (480, 270, 4),
    };
    let lines = research::transcript(root, id)?.unwrap_or_default();
    let mut tiles = Vec::new();
    let mut said = Vec::new();
    for at in &times {
        let jpeg = research::frame(root, &found, *at, width)?;
        let mut picture = image::load_from_memory(&jpeg)
            .map_err(|e| format!("Could not read a frame: {e}"))?
            .to_rgba8();
        if picture.height() > height {
            let w = (picture.width() as u64 * height as u64 / picture.height() as u64) as u32;
            picture = image::imageops::resize(
                &picture,
                w.max(1),
                height,
                image::imageops::FilterType::Triangle,
            );
        }
        let label = if args.at_s.is_empty() {
            short_clock(*at)
        } else {
            moment(*at)
        };
        let line = lines
            .iter()
            .rev()
            .find(|l| l.start_us <= *at && *at < l.end_us.max(l.start_us + 3_000_000))
            .map(|l| l.text.as_str())
            .unwrap_or("(nothing said)");
        said.push(format!("{label}: {line}"));
        tiles.push((label, picture));
    }
    let mut head = format!(
        "\"{}\" {}..{}: {} frames, left to right in rows of {columns}.",
        found.title,
        short_clock(from),
        short_clock(to),
        times.len()
    );
    if let Some(shots) = &shots {
        let inside = shots.iter().filter(|&&s| s > from && s < to).count();
        head.push_str(&format!(
            " {} shots in this part{}; one frame each.",
            inside + 1,
            if inside + 1 > times.len() {
                " (the longest shown)"
            } else {
                ""
            }
        ));
    }
    let board = super::search::board_sized(&tiles, height, columns)?;
    Ok(vec![
        Output::Text(format!("{head}\nSaid at each:\n{}", said.join("\n"))),
        Output::Jpeg(board),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real video: `RESEARCH_URL=<link> cargo test --lib research_probe -- --ignored
    /// --nocapture` (research kept in `AEROEDITS_RESEARCH_DIR`, else the app's folder). Prints
    /// each answer and saves the boards beside the research.
    /// Runs each `video_research` call in `RESEARCH_OPS` (a JSON list of arguments) on this
    /// computer's research folder and prints the answers.
    #[test]
    #[ignore]
    fn research_ops_probe() {
        let Ok(ops) = std::env::var("RESEARCH_OPS") else {
            return;
        };
        let host = super::super::tests_support::BareHost::default();
        let ctx = Ctx::new(&host, "probe", false);
        let ops: Vec<Value> = serde_json::from_str(&ops).unwrap();
        for args in ops {
            eprintln!("--- {args}");
            for out in video_research(&ctx, args).unwrap() {
                if let Output::Text(t) = out {
                    eprintln!("{t}");
                }
            }
        }
    }

    #[test]
    #[ignore]
    fn research_probe() {
        let Ok(url) = std::env::var("RESEARCH_URL") else {
            return;
        };
        let host = super::super::tests_support::BareHost::default();
        let ctx = Ctx::new(&host, "probe", false);
        let run = |args: Value| -> Vec<Output> {
            let started = std::time::Instant::now();
            let out = video_research(&ctx, args.clone()).unwrap();
            eprintln!("--- {args} ({:.1} s)", started.elapsed().as_secs_f64());
            out
        };
        let mut id = String::new();
        for out in run(serde_json::json!({ "op": "get", "url": url })) {
            if let Output::Text(t) = out {
                eprintln!("{t}");
                id = t
                    .split(": id ")
                    .nth(1)
                    .unwrap()
                    .split(',')
                    .next()
                    .unwrap()
                    .into();
            }
        }
        let dir = research::root().join(&id);
        for args in [
            serde_json::json!({ "op": "rhythm", "id": id }),
            serde_json::json!({ "op": "notes", "id": id, "section": "card", "text": "Probe card." }),
            serde_json::json!({ "op": "notes", "id": id, "section": "card" }),
        ] {
            for out in run(args) {
                if let Output::Text(t) = out {
                    eprintln!("{t}");
                }
            }
        }
        for (name, args) in [
            ("even", serde_json::json!({ "op": "frames", "id": id })),
            (
                "shots",
                serde_json::json!({ "op": "frames", "id": id, "shots": true, "toS": 120 }),
            ),
            (
                "sharp",
                serde_json::json!({ "op": "frames", "id": id, "atS": [4.5, 1.0], "sharp": true }),
            ),
        ] {
            for out in run(args) {
                match out {
                    Output::Text(t) => eprintln!("{t}"),
                    Output::Jpeg(j) => {
                        let path = dir.join(format!("probe-{name}.jpg"));
                        std::fs::write(&path, j).unwrap();
                        eprintln!("board: {}", path.display());
                    }
                    Output::Png(_) => {}
                }
            }
        }
    }

    fn cut(at_us: u64) -> Transition {
        Transition {
            kind: Kind::Cut,
            start_us: at_us,
            end_us: at_us,
            look: None,
        }
    }

    fn dissolve(start_us: u64, end_us: u64) -> Transition {
        Transition {
            kind: Kind::Dissolve,
            start_us,
            end_us,
            look: None,
        }
    }

    fn line(s: u64, text: &str) -> Line {
        Line {
            start_us: s * 1_000_000,
            end_us: s * 1_000_000 + 2_000_000,
            text: text.into(),
        }
    }

    #[test]
    fn a_long_transcript_is_paged_where_it_stops() {
        let lines: Vec<Line> = (0..100).map(|i| line(i * 5, "some words here")).collect();
        let page = transcript_page(&lines, 10_000_000, 400_000_000, 200);
        assert!(page.starts_with("[0:10] some words here"));
        assert!(page.ends_with("`transcript` with fromS: 50"), "{page}");
        assert_eq!(
            transcript_page(&lines, 3_600_000_000, 3_700_000_000, 200),
            "Nothing is said there."
        );
        assert_eq!(short_clock(3_725_000_000), "1:02:05");
    }

    #[test]
    fn pace_counts_shots_and_dissolves() {
        assert_eq!(
            pace(&[cut(10_000_000), cut(20_000_000), cut(30_000_000)], 120_000_000),
            "Shots: 4 (one every 30.0 s on average, 1.5 changes a minute); lengths: median 10.0 s, middle half 10.0–10.0 s, shortest 10.0 s, longest 90.0 s. Changes: 3 cuts."
        );
        let with_dissolve = pace(
            &[cut(10_000_000), dissolve(29_000_000, 31_000_000)],
            60_000_000,
        );
        assert!(
            with_dissolve.ends_with(
                "shortest 10.0 s, longest 30.0 s. Changes: 1 cut; 1 dissolve or fade, 2.0–2.0 s long."
            ),
            "{with_dissolve}"
        );
    }

    /// A 2 s reference: a cream ground with a red box, kept as research `made`.
    fn made_reference(root: &std::path::Path) -> Research {
        let dir = root.join("made");
        std::fs::create_dir_all(&dir).unwrap();
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args([
                "-y",
                "-loglevel",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=0xF4EEE2:s=640x360:d=2:r=10,drawbox=x=160:y=120:w=320:h=120:color=0xD62828:t=fill",
                "-pix_fmt",
                "yuv420p",
            ])
            .arg(dir.join("video.mp4"))
            .status()
            .unwrap();
        assert!(status.success());
        let research = Research {
            id: "made".into(),
            title: "Made".into(),
            duration_us: 2_000_000,
            video: "video.mp4".into(),
            ..Default::default()
        };
        crate::files::save_json(&dir.join("research.json"), &research).unwrap();
        research
    }

    fn args(op: Op) -> VideoResearchArgs {
        VideoResearchArgs {
            op,
            url: None,
            id: Some("made".into()),
            ids: Vec::new(),
            from_s: None,
            to_s: None,
            count: None,
            shots: false,
            online: false,
            split: false,
            text: None,
            section: None,
            at_s: vec![0.5, 1.5],
            sharp: false,
            region: None,
            at_us: Vec::new(),
            short: None,
            types: Vec::new(),
            track: Default::default(),
            path: None,
            steps: Vec::new(),
        }
    }

    /// A 2-minute reference's measures: `words` said over all of it, ten cuts, four zooms,
    /// captions, a bed and six 4 s graphics.
    fn tips(id: &str, words: usize) -> Measures {
        use crate::media::{caption_read, graphics_read, sound_read};
        use crate::style::measure::Swatch;
        let swatch = |rgb| Some(Swatch { rgb, share: 0.3 });
        let zoom = |at: u64| Move {
            kind: MoveKind::ZoomIn,
            start_us: at,
            end_us: at + 600_000,
            scale: 1.5,
            toward: Some((0.5, 0.5)),
            shift: (0.0, 0.0),
            eased: true,
        };
        Measures {
            id: id.into(),
            title: "Fast tips".into(),
            duration_us: 120_000_000,
            portrait: true,
            words,
            spoken_us: 120_000_000,
            transitions: (1..=10)
                .map(|i| Transition {
                    kind: Kind::Cut,
                    start_us: i * 11_000_000,
                    end_us: i * 11_000_000,
                    look: None,
                })
                .collect(),
            moves: (0..4).map(|i| zoom(5_000_000 + i * 25_000_000)).collect(),
            captions: Some((
                caption_read::Reading {
                    frames: 1200,
                    shown: 0.9,
                    centre: (0.5, 0.7),
                    top: 0.66,
                    bottom: 0.74,
                    line_height: 0.05,
                    lines: 1,
                    words: 2,
                    changes: vec![1_000_000, 2_000_000],
                    fill: swatch([255, 255, 255]),
                    outline: swatch([0, 0, 0]),
                    emphasis: swatch([255, 210, 0]),
                    boxed: None,
                },
                Some(1.1),
            )),
            sound: Some(sound_read::Reading {
                from_us: 0,
                to_us: 120_000_000,
                voice_db: Some(-20.0),
                pause_db: Some(-34.0),
                dip_db: None,
                bed: vec![(0, 120_000_000)],
                hits: Vec::new(),
                split: false,
                changes: Vec::new(),
                music: None,
            }),
            graphics: Some(graphics_read::Reading {
                duration_us: 120_000_000,
                found: (0..6)
                    .map(|i| i * 20_000_000)
                    .map(|at| graphics_read::Graphic::at(at, at + 4_000_000, [0.3, 0.3, 0.4, 0.4]))
                    .collect(),
            }),
            game: false,
        }
    }

    #[test]
    fn a_recipe_drafts_a_preset_and_caption_look_that_save() {
        let (said, preset, style) = recipe_draft(&[tips("abc", 400)]);
        let said = said.join("\n");
        for line in [
            "200 words a minute (transcript), so silence cuts `tight`",
            "5.0 cuts a minute, a shot 11.0 s",
            "2.0 zoom-ins a minute to 1.50x at the median, eased",
            "bottom (26% from the edge), font 4.0% of the height, 1 line(s), about 2 words",
            "1.1 words a change, so `pop`",
            "a bed 100% of the time, 14 dB under the voice",
            "Graphics: about 3.0 a minute, on screen 4.0 s at the median (frames). An estimate",
        ] {
            assert!(said.contains(line), "{line:?} in:\n{said}");
        }
        assert_eq!(preset["values"]["layout"]["aspectRatio"], "9:16");
        assert_eq!(preset["values"]["audio"]["musicUnderSpeechDb"], 14.0);
        assert_eq!(preset["choices"]["zooms"]["settings"]["clickScale"], 1.5);
        assert_eq!(preset["choices"]["graphics"]["perMinute"], 3.0);
        // Its sounds could not be told from the game's: nothing says to turn them off.
        assert!(preset["choices"].get("sounds").is_none());
        assert!(said.contains("leaves sounds as the preset has them"));
        assert!(!said.contains("Median of"), "{said}");

        // Both drafts save: the preset over the tutorial's, the look over the default style's.
        let tutorial = crate::preset::builtin().remove(0);
        let mut value = serde_json::to_value(&tutorial).unwrap();
        crate::preset::merge(&mut value, &preset);
        let saved: crate::preset::Preset = serde_json::from_value(value).unwrap();
        saved.validate().unwrap();
        assert_eq!(saved.values["captions"]["maxWords"], 2);
        assert_eq!(saved.choices["graphics"]["fullScreenShare"], 0.25);
        let mut look = serde_json::to_value(crate::style::builtin().remove(0)).unwrap();
        crate::preset::merge(&mut look, &style.expect("a caption look"));
        let look: crate::style::Style = serde_json::from_value(look).unwrap();
        look.validate().unwrap();
        assert_eq!(look.captions.style, crate::captions::CaptionStyle::Pop);
        assert_eq!(look.captions.text_color, "#FFFFFF");
    }

    #[test]
    fn a_game_recipe_drafts_snap_zooms_not_mouse_zooms() {
        let mut game = tips("g", 400);
        game.game = true;
        let (said, preset, _) = recipe_draft(&[game]);
        let said = said.join("\n");
        assert!(said.contains("A game video, so no mouse zooms"), "{said}");
        assert_eq!(preset["choices"]["zooms"]["apply"], false);
        assert_eq!(preset["choices"]["moments"]["apply"], true);
        assert_eq!(preset["choices"]["limits"]["zoomsPerMinute"], 2);
        let gaming = crate::preset::builtin()
            .into_iter()
            .find(|p| p.name == crate::preset::GTA6)
            .unwrap();
        let mut value = serde_json::to_value(&gaming).unwrap();
        crate::preset::merge(&mut value, &preset);
        let saved: crate::preset::Preset = serde_json::from_value(value).unwrap();
        saved.validate().unwrap();
        assert_eq!(saved.choices["limits"]["zoomsPerMinute"], 2);
        assert_eq!(
            saved.choices["limits"]["stickerGapS"], 10,
            "its other limits kept"
        );
    }

    #[test]
    fn a_recipe_of_several_videos_takes_medians_and_says_where_they_differ() {
        let mut slow = tips("b", 200);
        slow.portrait = false;
        slow.graphics = None;
        let (said, preset, _) = recipe_draft(&[tips("a", 400), slow, tips("c", 380)]);
        let said = said.join("\n");
        for line in [
            "Recipe from 3 videos: Fast tips (a), Fast tips (b), Fast tips (c) (medians):",
            "- Shape: portrait, so 9:16. They differ: portrait in 2 of 3.",
            "190 words a minute (transcript), so silence cuts `tight` (a guess from the pace). \
             Median of 3 of 3 videos (200, 100, 190); they differ a lot: ask the user which to \
             follow. They differ: `tight` in 2, `gentle` in 1.",
            "5.0 cuts a minute, a shot 11.0 s at the median (0 dissolves)",
            "Median of 3 of 3 videos (5.0, 5.0, 5.0).",
            "From 3 of 3 videos; colours from the first.",
            "Graphics: about 3.0 a minute",
            "Median of 2 of 3 videos (3.0, 3.0).",
        ] {
            assert!(said.contains(line), "{line:?} in:\n{said}");
        }
        assert_eq!(preset["choices"]["silence"]["preset"], "tight");
        assert!(preset["rules"].as_str().unwrap().starts_with(
            "- Edited like Fast tips, Fast tips, Fast tips (`video_research` a, b, c)"
        ));
    }

    #[test]
    fn sound_says_the_bed_its_ducking_and_the_hits() {
        use crate::media::sound_read::{Hit, Reading};
        let read = Reading {
            from_us: 0,
            to_us: 10_000_000,
            voice_db: Some(-20.0),
            pause_db: Some(-32.0),
            dip_db: Some(-44.0),
            bed: vec![(0, 10_000_000)],
            hits: vec![Hit {
                at_us: 4_000_000,
                over_db: 4.0,
                length_us: 300_000,
                in_speech: false,
            }],
            split: false,
            changes: vec![crate::media::sound_read::Change {
                at_us: 6_000_000,
                moved_db: -8.0,
                new_song: false,
            }],
            music: None,
        };
        let cut = Transition {
            kind: Kind::Cut,
            start_us: 4_100_000,
            end_us: 4_100_000,
            look: None,
        };
        let text = sound_text(&read, true, Some(&(vec![cut], Vec::new())));
        for said in [
            "Voice -20 dBFS, pauses -32 dBFS, dips between words -44 dBFS.",
            "plays 100% of the time: 0:00-0:10.",
            "sits 24 dB under the voice.",
            "ducks about 12 dB",
            "1 short sound(s) hit (1 in pauses); 1 land on a cut, zoom or pan, 0 would by chance, \
             so which are the edit's is uncertain:",
            "0:04 for 0.3 s, +4 dB against the voice, on a cut",
            "The music changes at 0:06 (-8 dB) (its level away from speech; a new song as loud \
             is not found without `split`).",
        ] {
            assert!(text.contains(said), "{said:?} in:\n{text}");
        }
    }

    #[test]
    fn sounds_on_the_picture_are_weighed_against_chance() {
        use crate::media::sound_read::{Hit, Reading};
        // A cut every 10 s for 100 s: 3% of the time is near one.
        let cuts: Vec<Transition> = (1..=10)
            .map(|n| Transition {
                kind: Kind::Cut,
                start_us: n * 10_000_000 - 5_000_000,
                end_us: n * 10_000_000 - 5_000_000,
                look: None,
            })
            .collect();
        let read = |on: u64, off: u64| {
            let hit = |at_us| Hit {
                at_us,
                over_db: 0.0,
                length_us: 100_000,
                in_speech: false,
            };
            Reading {
                from_us: 0,
                to_us: 100_000_000,
                voice_db: None,
                pause_db: None,
                dip_db: None,
                bed: Vec::new(),
                hits: (0..on)
                    .map(|n| hit(n * 10_000_000 + 5_000_000))
                    .chain((0..off).map(|n| hit(n * 100_000 + 6_000_000)))
                    .collect(),
                split: true,
                changes: Vec::new(),
                music: None,
            }
        };
        // The 12 sounds just after the first cut make it busy: about 0.9 would land on it
        // anyway (12 in the 4 s around it, 0.3 s of it near the cut).
        let clear = OnPicture::of(&read(8, 12), &cuts, &[], &[]);
        assert!(
            (clear.by_chance() - 0.9).abs() < 1e-9,
            "{}",
            clear.by_chance()
        );
        assert!((clear.edits() - 7.1).abs() < 1e-9, "{}", clear.edits());
        assert!(clear.clear());
        assert_eq!(clear.likely(5_000_000), Some(false));
        assert_eq!(clear.likely(15_000_000), Some(true));
        assert_eq!(clear.likely(6_000_000), None);
        // Nothing on the picture says nothing.
        assert!(!OnPicture::of(&read(0, 12), &cuts, &[], &[]).clear());
        // A loud game, and every cut in the middle of it: a sound every 0.1 s for 2 s on each
        // side of each cut, none of them the edit's. A third land near a cut, as chance would put
        // them there; the share of the time near a cut (3%) would have called 18 the edit's.
        let mut busy = read(0, 0);
        busy.hits = (1..=10u64)
            .flat_map(|n| (0..40).map(move |k| n * 10_000_000 - 7_000_000 + k * 100_000))
            .map(|at_us| Hit {
                at_us,
                over_db: 0.0,
                length_us: 50_000,
                in_speech: false,
            })
            .collect();
        let loud = OnPicture::of(&busy, &cuts, &[], &[]);
        assert_eq!(loud.on, 30);
        assert!(loud.edits() < 3.0, "{}", loud.edits());
        assert!(!loud.clear());
        let said = sound_text(&read(8, 12), true, Some(&(cuts, Vec::new())));
        for line in [
            "- 20 sound effect(s), split from the voice and music (20 in pauses); 8 land on a cut, \
             zoom or pan, 1 would by chance, so about 7 are likely the edit's",
            "0:05 for 0.1 s, +0 dB against the voice, on a cut, maybe the game's: much else \
             sounds around it",
            "0:15 for 0.1 s, +0 dB against the voice, on a cut, likely the edit's",
        ] {
            assert!(said.contains(line), "{line:?} in:\n{said}");
        }
        assert!(!said.contains("`split: true`"), "{said}");
    }

    #[test]
    fn colours_are_measured_with_their_likely_roles() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        made_reference(root.path());
        let out = colours(root.path(), "made", &args(Op::Colours)).unwrap();
        // The box is a sixth of the frame; video compression moves colours by a few steps.
        let role = |name: &str| {
            let at = out
                .find(&format!("{name} #"))
                .unwrap_or_else(|| panic!("{out}"));
            crate::project::layout::parse_hex_rgb(&out[at + name.len() + 1..at + name.len() + 8])
                .unwrap()
        };
        let near = |got: [u8; 3], want: [u8; 3]| {
            got.iter()
                .zip(want)
                .all(|(g, w)| (*g as i32 - w as i32).abs() <= 12)
        };
        assert!(near(role("ground"), [0xF4, 0xEE, 0xE2]), "{out}");
        assert!(near(role("accent"), [0xD6, 0x28, 0x28]), "{out}");
        assert!(out.contains("measured at 0:00.5, 0:01.5"), "{out}");
        // Only the box: red is all there is.
        let mut boxed = args(Op::Colours);
        boxed.region = Some([0.3, 0.38, 0.4, 0.24]);
        let inside = colours(root.path(), "made", &boxed).unwrap();
        assert!(inside.contains("in the region"), "{inside}");
        let first = inside.lines().nth(1).unwrap();
        assert!(first.contains("100") || first.contains(" 9"), "{inside}");
        boxed.region = Some([0.8, 0.0, 0.4, 1.0]);
        assert!(colours(root.path(), "made", &boxed).is_err());
    }

    #[test]
    fn a_researched_video_comes_in_as_parts_from_its_measures() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        // A cream shot with a red card on from 1.5 to 4 s: one graphic.
        let dir = root.path().join("card");
        std::fs::create_dir_all(&dir).unwrap();
        let status = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i"])
            .arg(
                "color=c=0xF4EEE2:s=640x360:d=6:r=25,drawbox=x=160:y=120:w=320:h=120:\
                 color=0xD62828:t=fill:enable='between(t,1.5,4)'",
            )
            .args(["-pix_fmt", "yuv420p"])
            .arg(dir.join("video.mp4"))
            .status()
            .unwrap();
        assert!(status.success());
        // Saved as measured: one shot and two eased 0.4 s zooms (RES-4's moves).
        let zoom = |at: u64| Move {
            kind: MoveKind::ZoomIn,
            start_us: at,
            end_us: at + 400_000,
            scale: 1.3,
            toward: Some((0.5, 0.5)),
            shift: (0.0, 0.0),
            eased: true,
        };
        let mut research = Research {
            id: "card".into(),
            title: "Card".into(),
            duration_us: 6_000_000,
            video: "video.mp4".into(),
            cut_finder: research::CUT_FINDER,
            transitions: Some(Vec::new()),
            moves: Some(vec![zoom(500_000), zoom(4_500_000)]),
            change: Some(Vec::new()),
            ..Default::default()
        };
        crate::files::save_json(&dir.join("research.json"), &research).unwrap();
        let said = kit_intake(root.path(), &["card"], &|| false).unwrap();
        let role = |name: &str| {
            let at = said
                .find(&format!("% {name}"))
                .unwrap_or_else(|| panic!("{name} in:\n{said}"));
            let hex = said[..at].rfind('#').unwrap();
            crate::project::layout::parse_hex_rgb(&said[hex..hex + 7]).unwrap()
        };
        let near = |got: [u8; 3], want: [u8; 3]| {
            got.iter()
                .zip(want)
                .all(|(g, w)| (*g as i32 - w as i32).abs() <= 12)
        };
        assert!(near(role("ground"), [0xF4, 0xEE, 0xE2]), "{said}");
        assert!(near(role("accent"), [0xD6, 0x28, 0x28]), "{said}");
        let pack = crate::style::intake::nearest_pack(0.4, &crate::style::intake::packs()).unwrap();
        for line in [
            "Intake of Card (card):",
            "share of frames where graphics show",
            "Fonts: not measured from video.",
            &format!(
                "2 measured move(s) and dissolve(s), 0.40 s at the median, 2 of 2 zooms and pans \
                 eased; nearest motion pack `{pack}`"
            ),
            "Graphics: 1 found",
            "save them with `op: part`",
        ] {
            assert!(said.contains(line), "{line:?} in:\n{said}");
        }
        // No moves: the pack is left to the user, not guessed.
        research.moves = Some(Vec::new());
        crate::files::save_json(&dir.join("research.json"), &research).unwrap();
        let said = kit_intake(root.path(), &["card"], &|| false).unwrap();
        assert!(
            said.contains("no moves or dissolves measured, so no pack named"),
            "{said}"
        );
        assert!(kit_intake(root.path(), &["missing"], &|| false).is_err());
    }

    #[test]
    fn compare_puts_each_reference_frame_beside_ours() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let root = tempfile::tempdir().unwrap();
        made_reference(root.path());
        let mut pair = args(Op::Compare);
        assert!(
            compare(&ctx, root.path(), "made", &pair).is_err(),
            "atUs is missing"
        );
        pair.at_us = vec![500_000, 1_500_000];
        let out = compare(&ctx, root.path(), "made", &pair).unwrap();
        let Output::Png(png) = &out[0] else {
            panic!("the board first")
        };
        if let Ok(path) = std::env::var("COMPARE_BOARD_OUT") {
            std::fs::write(path, png).unwrap();
        }
        let board = image::load_from_memory(png).unwrap();
        // Two 640-pixel tiles across, two rows.
        assert!(
            board.width() > 1280 && board.width() < 1400,
            "{}",
            board.width()
        );
        assert!(board.height() > 720, "{}", board.height());
        let Output::Text(lines) = &out[1] else {
            panic!("then the lines")
        };
        assert!(lines.contains("2: reference 0:01.5 beside ours"), "{lines}");
    }

    #[test]
    fn the_description_reads_as_one_paragraph() {
        assert!(
            !TOOLS[0].description.contains("  "),
            "{}",
            TOOLS[0].description
        );
    }

    /// RES-8's acceptance: on a video of known shots (hard cuts between plain pictures), the
    /// shots named part by part come back with their counts and lengths within 10%.
    #[test]
    fn shot_types_are_counted_with_their_share_and_length() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("cuts");
        std::fs::create_dir_all(&dir).unwrap();
        // (colour, seconds, type)
        let known = [
            ("0x202020", 3.0, "talking head"),
            ("0xF4EEE2", 2.0, "card"),
            ("0x1E6FD9", 4.0, "screen"),
            ("0x202020", 1.5, "talking head"),
            ("0xD62828", 2.5, "word card"),
            ("0x1E6FD9", 3.0, "screen"),
        ];
        let mut command = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap());
        command.args(["-y", "-loglevel", "error"]);
        for (colour, seconds, _) in &known {
            command.args([
                "-f",
                "lavfi",
                "-i",
                &format!("color=c={colour}:s=320x180:d={seconds}:r=25"),
            ]);
        }
        let inputs: String = (0..known.len()).map(|n| format!("[{n}:v]")).collect();
        command.args([
            "-filter_complex",
            &format!("{inputs}concat=n={}:v=1:a=0[v]", known.len()),
            "-map",
            "[v]",
            "-pix_fmt",
            "yuv420p",
        ]);
        assert!(command
            .arg(dir.join("video.mp4"))
            .status()
            .unwrap()
            .success());
        let total: f64 = known.iter().map(|s| s.1).sum();
        crate::files::save_json(
            &dir.join("research.json"),
            &Research {
                id: "cuts".into(),
                title: "Cuts".into(),
                duration_us: (total * 1e6) as u64,
                video: "video.mp4".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let mut ask = args(Op::Shots);
        ask.id = Some("cuts".into());
        // The first part lists its shots to name.
        ask.to_s = Some(8.0);
        let listed = shots_op(root.path(), &ask);
        assert!(listed.starts_with("3 shots start in"), "{listed}");
        ask.types = vec!["Talking head".into(), "card".into(), "screen".into()];
        shots_op(root.path(), &ask);
        // Then the rest; a wrong count or name is refused.
        ask.from_s = Some(8.0);
        ask.to_s = None;
        ask.types = vec!["talking_head".into(), "word card".into()];
        assert!(shots(root.path(), "cuts", &ask, &|| false)
            .unwrap_err()
            .contains("give 3 types"));
        ask.types = vec!["talking head".into(), "word card".into(), "slide".into()];
        assert!(shots(root.path(), "cuts", &ask, &|| false)
            .unwrap_err()
            .starts_with("Shot 6: \"slide\" is not a shot type"));
        ask.types = vec!["talking_head".into(), "word-card".into(), "screen".into()];
        let mix = shots_op(root.path(), &ask);
        assert!(mix.starts_with("Shot types (6 of 6 shots named)"), "{mix}");
        let found = research::load(root.path(), "cuts").unwrap();
        let (mix, average) = research::shot_mix(
            &found.shot_spans().unwrap(),
            found.shot_types.as_ref().unwrap(),
        );
        let near = |got: f64, want: f64| (got - want).abs() <= want * 0.1;
        assert!(near(average as f64 / 1e6, total / 6.0), "{average}");
        for kind in ["talking head", "card", "screen", "word card"] {
            let want: Vec<f64> = known.iter().filter(|s| s.2 == kind).map(|s| s.1).collect();
            let got = mix.iter().find(|m| m.kind == kind).unwrap();
            assert_eq!(got.shots, want.len(), "{kind}");
            let time: f64 = want.iter().sum();
            assert!(near(got.share, time / total), "{kind}: {got:?}");
            assert!(
                near(got.average_us as f64 / 1e6, time / want.len() as f64),
                "{kind}: {got:?}"
            );
        }
        // `get` shows the mix with the rhythm.
        let line = mix_line(&found).unwrap();
        assert!(
            line.contains("screen 2 shots, 44% of the time, 3.5 s each"),
            "{line}"
        );
    }

    fn shots_op(root: &std::path::Path, args: &VideoResearchArgs) -> String {
        shots(root, "cuts", args, &|| false).unwrap()
    }

    #[test]
    fn ranges_stay_inside_the_video() {
        let args = |from: Option<f64>, to: Option<f64>| VideoResearchArgs {
            op: Op::Transcript,
            url: None,
            id: None,
            ids: Vec::new(),
            from_s: from,
            to_s: to,
            count: None,
            shots: false,
            online: false,
            split: false,
            text: None,
            section: None,
            at_s: Vec::new(),
            sharp: false,
            region: None,
            at_us: Vec::new(),
            short: None,
            types: Vec::new(),
            track: Default::default(),
            path: None,
            steps: Vec::new(),
        };
        assert_eq!(range(&args(None, None), 9_000_000), Ok((0, 9_000_000)));
        assert_eq!(
            range(&args(Some(2.0), Some(99.0)), 9_000_000),
            Ok((2_000_000, 9_000_000))
        );
        assert!(range(&args(Some(5.0), Some(1.0)), 9_000_000).is_err());
        assert!(range(&args(Some(-1.0), None), 9_000_000).is_err());
    }

    #[test]
    fn the_change_curve_reads_as_rows_of_digits_with_its_peaks() {
        // Two minutes: still, a cut at 30 s, busy from 60 s to 75 s.
        let mut change = vec![2u8; 240];
        change[60] = 120;
        for v in &mut change[120..150] {
            *v = 40;
        }
        let summary = change_summary(&change);
        assert!(summary.starts_with(
            "Picture change, 0 still to 9 busiest, one digit a 5 s:
0:00 "
        ));
        let rows: Vec<&str> = summary.lines().skip(1).take(2).collect();
        assert_eq!(rows, ["0:00 000000300000", "1:00 999000000000"]);
        assert!(
            summary.ends_with("Biggest changes at 0:30, 1:00, 1:05, 1:10."),
            "{summary}"
        );
        assert_eq!(
            change_summary(&[0]),
            "Picture change: too short to measure."
        );
    }

    #[test]
    fn fast_transitions_are_said_by_name() {
        use crate::media::transition_looks::{Look, Tint, Way};
        let fast = |at: u64, look| Transition {
            kind: Kind::Fast,
            start_us: at * 1_000_000,
            end_us: at * 1_000_000 + 300_000,
            look,
        };
        let all = [
            fast(2, Some(Look::Slide(Way::Left))),
            fast(4, Some(Look::Flash(Tint::White))),
            fast(6, Some(Look::Flash(Tint::White))),
            fast(8, Some(Look::Unnamed)),
        ];
        let page = rhythm_page(&all, &[], &[0; 20], 0, 10_000_000);
        for said in ["–0:02.3 slide left, ", "–0:04.3 white flash, ", "–0:08.3."] {
            assert!(page.contains(said), "{page}");
        }
        let pace = pace(&all, 10_000_000);
        assert!(
            pace.contains("s long: 2 white flash, 1 slide left"),
            "{pace}"
        );
    }

    #[test]
    fn graphics_are_listed_with_their_place_and_entrance() {
        use crate::media::graphics_read::{Entrance, Graphic, Reading};
        let mut camera = Graphic::at(0, 60_000_000, [0.02, 0.02, 0.22, 0.34]);
        camera.standing = true;
        let mut badge = Graphic::at(5_100_000, 7_400_000, [0.25, 0.3, 0.5, 0.36]);
        badge.entrance = Some(Entrance::SlidesFromTop);
        badge.over_cut = true;
        let banner = Graphic::at(20_000_000, 23_000_000, [0.05, 0.78, 0.4, 0.18]);
        let read = Reading {
            duration_us: 60_000_000,
            found: vec![camera, badge, banner],
        };
        let said = graphics_text(&read, 0, 60_000_000);
        for line in [
            "2 graphics from",
            "2.0 a minute, half stay under 3.0 s; 1 slides in from the top.",
            "game's display): top left, 22×34% of the frame.",
            "0:05.1–0:07.4 (2.3 s) centre, 50×36% of the frame, slides in from the top, stays over a cut",
            "0:20.0–0:23.0 (3.0 s) bottom left, 40×18% of the frame\n",
        ] {
            assert!(said.contains(line), "{line}\n---\n{said}");
        }
    }

    #[test]
    fn rhythm_pages_cuts_and_half_seconds() {
        let change: Vec<u8> = (0..600)
            .map(|i| if i % 20 == 0 { 100 } else { 1 })
            .collect();
        let all = [
            cut(5_250_000),
            dissolve(9_000_000, 10_000_000),
            cut(200_000_000),
        ];
        let page = rhythm_page(&all, &[], &change, 0, 300_000_000);
        let lines: Vec<&str> = page.lines().collect();
        assert_eq!(lines[0], "Cuts at 0:05.2.");
        assert_eq!(lines[1], "Dissolves or fades 0:09.0–0:10.0.");
        assert_eq!(lines[3], "0:00 90000000000000000000");
        assert_eq!(lines.len(), 3 + 12 + 1);
        assert_eq!(lines[15], "… more: `rhythm` with fromS: 120");
        let tail = rhythm_page(&all, &[], &change, 190_000_000, 300_000_000);
        assert!(
            tail.starts_with(
                "Cuts at 3:20.0.
"
            ),
            "{tail}"
        );
        assert!(!tail.contains("more"));
    }

    #[test]
    fn camera_moves_read_as_words() {
        let zoom = Move {
            kind: MoveKind::ZoomIn,
            start_us: 1_400_000,
            end_us: 1_900_000,
            scale: 1.8,
            toward: Some((0.33, 0.4)),
            shift: (-0.25, -0.16),
            eased: true,
        };
        let pan = Move {
            kind: MoveKind::Pan,
            start_us: 57_500_000,
            end_us: 62_300_000,
            scale: 0.95,
            toward: None,
            shift: (-0.82, -0.01),
            eased: false,
        };
        let out = Move {
            kind: MoveKind::ZoomOut,
            scale: 1.0 / 1.8,
            toward: Some((0.8, 0.69)),
            eased: true,
            ..zoom
        };
        assert_eq!(
            move_line(&zoom),
            "Zoom in 1.80× at 0:01.4–0:01.9 (0.5 s, eased), toward 33%, 40% of the frame."
        );
        assert_eq!(
            move_line(&pan),
            "Pan left 82% of the frame at 0:57.5–1:02.3 (4.8 s)."
        );
        assert_eq!(
            camera_summary(&[zoom, out, pan]),
            "Camera: 2 zooms (1 in, 1 out; 1.80–1.80×, 0.5–0.5 s), 1 pans; 2 of 3 eased. `rhythm` lists them."
        );
        assert_eq!(direction((0.1, -0.3)), "up");
        assert_eq!(direction((0.2, 0.15)), "down and right");
        assert!(camera_summary(&[]).starts_with("Camera: holds still"));
        let page = rhythm_page(&[], &[zoom], &[0; 20], 0, 10_000_000);
        assert!(
            page.contains(
                "
Zoom in 1.80×"
            ),
            "{page}"
        );
    }

    #[test]
    fn notes_are_read_whole_or_by_section() {
        let notes = "Lead.

## card
A tutorial.

## shots
0:00 face
";
        assert_eq!(read_notes(notes, Some("shots")), "0:00 face");
        assert_eq!(
            read_notes(notes, Some("palette")),
            "No section `palette`. Sections: (untitled lead), card, shots."
        );
        assert_eq!(read_notes(notes, None), notes.trim());
        assert!(read_notes("", None).starts_with("No notes yet"));
    }

    #[test]
    fn one_moment_needs_no_list() {
        let one: VideoResearchArgs =
            serde_json::from_value(json!({ "op": "colours", "id": "x", "atS": 82.5 })).unwrap();
        let many: VideoResearchArgs =
            serde_json::from_value(json!({ "op": "colours", "id": "x", "atS": [1, 2.5] })).unwrap();
        assert_eq!(one.at_s, [82.5]);
        assert_eq!(many.at_s, [1.0, 2.5]);
    }

    #[test]
    fn cue_frames_stay_inside_and_in_order() {
        assert_eq!(
            cue_times(&[3.5, 1.0, 1.0], 9_000_000, 24),
            Ok(vec![1_000_000, 3_500_000])
        );
        assert!(cue_times(&[9.0], 9_000_000, 24).is_err());
        assert!(cue_times(&[1.0, 2.0, 3.0], 9_000_000, SHARP_FRAMES).is_err());
    }

    #[test]
    fn get_shows_the_card_and_maps_the_rest() {
        let r = Research {
            id: "abc".into(),
            title: "How to".into(),
            duration_us: 1_200_000_000,
            cut_finder: research::CUT_FINDER,
            transitions: Some(vec![cut(60_000_000)]),
            change: Some(vec![3; 240]),
            transcript: Some("subtitles".into()),
            ..Default::default()
        };
        let lines: Vec<Line> = (0..1000)
            .map(|i| line(i, "a fairly long line of words"))
            .collect();
        let notes = "## card
A calm tutorial.

## shots
0:00 screen, no zoom
";
        let out = summary(
            &r,
            std::path::Path::new("x"),
            true,
            &[],
            Some(&lines),
            Some(notes),
        );
        assert!(
            out.contains(
                "Your card:
A calm tutorial."
            ),
            "{out}"
        );
        assert!(!out.contains("screen, no zoom"));
        assert!(
            out.contains("Kept, open what the task needs: transcript ~"),
            "{out}"
        );
        assert!(
            out.contains("notes `shots` ~5 tokens (`notes` with `section`)"),
            "{out}"
        );
        assert!(out.contains("change every half second ~75 tokens (`rhythm`, fromS/toS)"));
        assert!(out.contains("No change stands out."), "{out}");
        let plain = summary(
            &r,
            std::path::Path::new("x"),
            true,
            &[],
            None,
            Some("Old notes."),
        );
        assert!(
            plain.contains(
                "Your notes (no sections yet):
Old notes."
            ),
            "{plain}"
        );
    }
}
