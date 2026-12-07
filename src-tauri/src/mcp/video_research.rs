//! `video_research`: study a video from a link (RES-1, [`crate::video_research`]): what it
//! says, how it is cut, what is on screen, and notes kept for later.
use super::tools::{clock, params, schema, text, Ctx, Output, ToolDef};
use crate::video_research::{self as research, Line, Research};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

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
        with `url` downloads it (720p, kept in the app's research folder) and answers with its \
        title, channel, chapters, description, shot count and pace, and the transcript when it \
        is short; asking again for the same link reuses it. The transcript is the site's own \
        subtitles, else Parakeet on this computer; with neither, `online: true` uses Scribe \
        (about $0.40 an hour of sound): ask the user first. `transcript` with `id` gives \
        `[m:ss]` lines (`fromS`, `toS` for a part). `frames` with `id` shows a board of \
        `count` frames (default 12, up to 24) spread over `fromS`..`toS` (default the whole \
        video), each with what is said then; `shots: true` shows one frame per shot instead. \
        `notes` with `id` and `text` keeps what you learned (it replaces earlier notes; `get` \
        shows them). `list`: every video researched.",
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
    /// Transcribe online when there are no subtitles and no Parakeet (`get`).
    #[serde(default)]
    pub online: bool,
    /// The notes (`notes`).
    #[serde(default)]
    pub text: Option<String>,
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
        Op::Frames => frames(&root, id()?, &args),
        Op::Notes => {
            let id = id()?;
            let notes = args
                .text
                .as_deref()
                .filter(|t| !t.trim().is_empty())
                .ok_or("Give the notes as `text`")?;
            let path = research::save_notes(&root, id, notes)?;
            text(format!("Notes kept in {}.", path.display()))
        }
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
    match &r.shots {
        Some(shots) => out.push(pace(shots, r.duration_us)),
        None => out.push("Shots: not found yet (`frames` with `shots: true` finds them).".into()),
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
    if let Some(notes) = notes {
        out.push(format!("Your notes:\n{}", notes.trim()));
    }
    if let Some(lines) = lines {
        let page = transcript_page(lines, 0, r.duration_us.max(1), TRANSCRIPT_IN_GET + 1);
        if page.len() <= TRANSCRIPT_IN_GET {
            out.push(format!("Transcript:\n{page}"));
        } else {
            out.push("`transcript` reads it (fromS/toS for a part).".into());
        }
    }
    out.push(
        "`frames` shows moments (shots: true, one per shot); `notes` keeps what you learned."
            .into(),
    );
    out.join("\n")
}

/// How the video is cut: shots, their average length, and cuts a minute.
fn pace(shots: &[u64], duration_us: u64) -> String {
    let count = shots.len() + 1;
    let minutes = (duration_us as f64 / 60e6).max(1.0 / 60.0);
    format!(
        "Shots: {count} (one every {:.1} s on average, {:.1} cuts a minute).",
        duration_us as f64 / 1e6 / count as f64,
        shots.len() as f64 / minutes
    )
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

fn frames(
    root: &std::path::Path,
    id: &str,
    args: &VideoResearchArgs,
) -> Result<Vec<Output>, String> {
    let found = research::load(root, id)?;
    let (from, to) = range(args, found.duration_us)?;
    let shots = if args.shots {
        Some(research::shots(root, id)?)
    } else {
        None
    };
    let count = args
        .count
        .map(|c| c as usize)
        .unwrap_or(12)
        .clamp(1, MAX_FRAMES);
    let times = research::frame_times(from, to, count, shots.as_deref());
    let (width, height, columns) = match times.len() {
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
        let label = short_clock(*at);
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
        for (name, args) in [
            ("even", serde_json::json!({ "op": "frames", "id": id })),
            (
                "shots",
                serde_json::json!({ "op": "frames", "id": id, "shots": true, "toS": 120 }),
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
    fn pace_counts_shots_and_cuts_a_minute() {
        assert_eq!(
            pace(&[10_000_000, 20_000_000, 30_000_000], 120_000_000),
            "Shots: 4 (one every 30.0 s on average, 1.5 cuts a minute)."
        );
    }

    #[test]
    fn ranges_stay_inside_the_video() {
        let args = |from: Option<f64>, to: Option<f64>| VideoResearchArgs {
            op: Op::Transcript,
            url: None,
            id: None,
            from_s: from,
            to_s: to,
            count: None,
            shots: false,
            online: false,
            text: None,
        };
        assert_eq!(range(&args(None, None), 9_000_000), Ok((0, 9_000_000)));
        assert_eq!(
            range(&args(Some(2.0), Some(99.0)), 9_000_000),
            Ok((2_000_000, 9_000_000))
        );
        assert!(range(&args(Some(5.0), Some(1.0)), 9_000_000).is_err());
        assert!(range(&args(Some(-1.0), None), 9_000_000).is_err());
    }
}
