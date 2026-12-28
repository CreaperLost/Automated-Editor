//! `video_research`'s channel operations (TRK-1, TRK-2, TRK-6): `profiles`, `channels`,
//! `refresh`, `dashboard`, `formats`, `suggest` and `idea` over [`crate::tracking`]. The app
//! reads and counts; the agent names the formats and writes the ideas, citing real videos.
use super::video_research::Op;
use crate::tracking::numbers::{self, Row};
use crate::tracking::source::{self, ChannelSource};
use crate::tracking::{self as track, Format, Idea, Length, Profile, Snapshot, Tag};
use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::Deserialize;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// Lines of each list in an answer.
const LISTED: usize = 12;
/// A snapshot older than this is said to be old.
pub const STALE_DAYS: i64 = 2;
/// How many ideas `suggest` asks for (TRK-3).
const IDEAS: usize = 5;
/// The user's own titles shown as the style to write in.
const STYLE_EXAMPLES: usize = 8;

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct TrackArgs {
    /// The research profile (a niche), e.g. `gta6`; with one profile it is that one.
    #[serde(default)]
    pub profile: Option<String>,
    /// A new profile's title (`profiles`); an idea's title (`idea`).
    #[serde(default)]
    pub title: Option<String>,
    /// A new profile's topic words: a title with one is on the topic (`profiles`).
    #[serde(default)]
    pub keywords: Vec<String>,
    /// A channel's `mine`, `peer` (your size) or `big` (`channels` with `url`).
    #[serde(default)]
    pub tag: Option<String>,
    /// A channel (name or @name) to remove, or a format's name (`formats`).
    #[serde(default)]
    pub name: Option<String>,
    /// Takes the channel, format or idea off.
    #[serde(default)]
    pub remove: bool,
    /// The window in days (`dashboard` 21, `formats` and `suggest` 30).
    #[serde(default)]
    pub days: Option<u32>,
    /// A format's title phrases: each word, in order, starts a word of the title.
    #[serde(default)]
    pub words: Vec<String>,
    /// Video ids: a format's own (`formats`), an idea's sources (`idea`).
    #[serde(default)]
    pub videos: Vec<String>,
    /// What a format or channel is.
    #[serde(default)]
    pub note: Option<String>,
    /// The idea's format.
    #[serde(default)]
    pub format: Option<String>,
    /// Why now, with the numbers.
    #[serde(default)]
    pub why: Option<String>,
    /// What to record for the idea.
    #[serde(default)]
    pub record: Option<String>,
    /// `long` or `short`.
    #[serde(default)]
    pub length: Option<String>,
    /// idea, making, made or dropped.
    #[serde(default)]
    pub status: Option<String>,
}

/// Runs a channel operation. `url` is `video_research`'s own (`channels`: the one to add).
pub fn run(
    root: &Path,
    op: Op,
    args: &TrackArgs,
    url: Option<&str>,
    progress: &dyn Fn(f64, &str),
    stop: &AtomicBool,
) -> Result<String, String> {
    let now = Utc::now();
    match op {
        Op::Refresh => {
            let web = source::Keyless::new(source::Web::new()?);
            refresh(root, &web, args, now, progress, stop)
        }
        Op::Channels if url.is_some_and(|u| !u.trim().is_empty()) => {
            let web = source::Keyless::new(source::Web::new()?);
            add_channel(root, &web, args, url.unwrap_or_default(), stop)
        }
        _ => answer(root, op, args, now),
    }
}

/// The operations that need nothing from the web.
pub fn answer(root: &Path, op: Op, args: &TrackArgs, now: DateTime<Utc>) -> Result<String, String> {
    match op {
        Op::Profiles => profiles(root, args, now),
        Op::Channels => channels(root, args, now),
        Op::Dashboard => dashboard(root, args, now),
        Op::Formats => formats(root, args, now),
        Op::Suggest => suggest(root, args, now),
        Op::Idea => idea(root, args, now),
        _ => Err("Not a channel operation".into()),
    }
}

fn days(args: &TrackArgs, default: u32) -> f64 {
    args.days.unwrap_or(default).clamp(1, 90) as f64
}

fn views(v: Option<u64>, exact: bool) -> String {
    let Some(v) = v else {
        return "views not known".into();
    };
    let n = v as f64;
    // Each step starts where the one below would round up to it: never "1000K" or "10.0K".
    let short = if v >= 999_500 {
        format!("{:.1}M", n / 1e6)
    } else if v >= 9_950 {
        format!("{:.0}K", n / 1e3)
    } else if v >= 1_000 {
        format!("{:.1}K", n / 1e3)
    } else {
        v.to_string()
    };
    format!("{}{short} views", if exact { "" } else { "~" })
}

fn age(row: &Row) -> String {
    let Some(days) = row.age_days else {
        return "date not known".into();
    };
    let about = if row.video.date_exact { "" } else { "about " };
    match days {
        d if d < 1.0 => "today".into(),
        d if d < 2.0 => format!("{about}1 day ago"),
        d => format!("{about}{:.0} days ago", d.floor()),
    }
}

fn times(ratio: Option<f64>) -> String {
    match ratio {
        Some(r) if r >= 10.0 => format!("{r:.0}×"),
        Some(r) => format!("{r:.1}×"),
        None => "no median".into(),
    }
}

fn minutes(row: &Row) -> String {
    match row.video.duration_s {
        Some(s) if row.video.short => format!(", {s} s"),
        Some(s) => format!(", {} min", (s as f64 / 60.0).round().max(1.0)),
        None => String::new(),
    }
}

/// One video, the same everywhere: `27.9× · ~5.0M views · about 14 days ago · 25 min · HJDoogan:
/// "…" [id] (Break in unseen)`.
fn line(profile: &Profile, row: &Row) -> String {
    let formats: Vec<&str> = profile
        .formats
        .iter()
        .filter(|f| f.has(row.video))
        .map(|f| f.name.as_str())
        .collect();
    format!(
        "- {} · {} · {}{} · {}: \"{}\" [{}]{}",
        times(row.ratio),
        views(row.video.views, row.video.views_exact),
        age(row),
        minutes(row),
        row.channel,
        row.video.title,
        row.video.id,
        if formats.is_empty() {
            String::new()
        } else {
            format!(" ({})", formats.join(", "))
        }
    )
}

/// Text ending with a full stop, or nothing.
fn sentence(text: &str) -> String {
    let text = text.trim();
    match text.chars().last() {
        None => String::new(),
        Some('.' | '!' | '?') => text.into(),
        Some(_) => format!("{text}."),
    }
}

fn plural(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn when(snap: &Snapshot, now: DateTime<Utc>) -> String {
    let days = chrono::NaiveDate::parse_from_str(&snap.date, "%Y-%m-%d")
        .map(|d| (now.date_naive() - d).num_days())
        .unwrap_or(0);
    let ago = match days {
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        d => format!("{d} days ago"),
    };
    let old = if days >= STALE_DAYS {
        " Old: `refresh` first."
    } else {
        ""
    };
    format!("Refreshed {ago} ({}) from {}.{old}", snap.date, snap.source)
}

/// The profile, its newest snapshot and the one before.
fn read(root: &Path, args: &TrackArgs) -> Result<(Profile, Snapshot, Option<Snapshot>), String> {
    let profile = track::pick(root, args.profile.as_deref())?;
    let (latest, before) = track::latest_two(root, &profile.slug);
    let latest = latest.ok_or_else(|| {
        format!(
            "{} has no refresh yet: `refresh` reads its {} channels (about a minute).",
            profile.title,
            profile.channels.len()
        )
    })?;
    Ok((profile, latest, before))
}

fn profiles(root: &Path, args: &TrackArgs, now: DateTime<Utc>) -> Result<String, String> {
    if let Some(title) = args
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        if let Ok(starter) = track::add_starter(root, title) {
            return Ok(format!(
                "Profile `{}` added from the starter: {} channels, {} formats{}. Next: `refresh`.",
                starter.slug,
                starter.channels.len(),
                starter.formats.len(),
                if starter.faceless.is_some() {
                    "; its ideas become faceless videos"
                } else {
                    ""
                }
            ));
        }
        let slug = track::slug_of(title);
        if slug.is_empty() {
            return Err("Give the profile a title with letters or digits".into());
        }
        if track::list(root).iter().any(|p| p.slug == slug) {
            return Err(format!("There is a profile \"{slug}\" already"));
        }
        let profile = Profile {
            slug: slug.clone(),
            title: title.into(),
            keywords: args
                .keywords
                .iter()
                .map(|k| k.trim().to_lowercase())
                .filter(|k| !k.is_empty())
                .collect(),
            ..Default::default()
        };
        track::save(root, &profile)?;
        return Ok(format!(
            "Profile `{slug}` added. Add its channels with `channels` `url` (any link of the channel, `tag` mine for yours)."
        ));
    }
    let lines: Vec<String> = track::list(root)
        .iter()
        .map(|p| {
            let (latest, _) = track::latest_two(root, &p.slug);
            format!(
                "`{}`: {}, {} channels ({} yours), {} formats, {} ideas. {}",
                p.slug,
                p.title,
                p.channels.len(),
                p.channels.iter().filter(|c| c.tag == Tag::Mine).count(),
                p.formats.len(),
                p.ideas.len(),
                latest
                    .map(|s| when(&s, now))
                    .unwrap_or_else(|| "Never refreshed.".into())
            )
        })
        .collect();
    let mut lines = lines;
    let starters = track::starters(root);
    if !starters.is_empty() {
        lines.push(format!(
            "Starter niches, added by `profiles` with the title: {}.",
            starters
                .iter()
                .map(|p| p.title.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    Ok(lines.join("\n"))
}

fn channels(root: &Path, args: &TrackArgs, now: DateTime<Utc>) -> Result<String, String> {
    let mut profile = track::pick(root, args.profile.as_deref())?;
    if args.remove {
        let name = args
            .name
            .as_deref()
            .map(|n| n.trim().trim_start_matches('@').to_lowercase())
            .filter(|n| !n.is_empty())
            .ok_or("Give the channel's `name` (or @name) to remove")?;
        let before = profile.channels.len();
        profile.channels.retain(|c| {
            c.name.to_lowercase() != name
                && c.handle.to_lowercase() != name
                && c.id.to_lowercase() != name
        });
        if profile.channels.len() == before {
            return Err(format!("{} has no channel \"{name}\"", profile.title));
        }
        track::save(root, &profile)?;
        return Ok(format!(
            "Removed. {} follows {} channels.",
            profile.title,
            profile.channels.len()
        ));
    }
    let (latest, _) = track::latest_two(root, &profile.slug);
    let rows = latest
        .as_ref()
        .map(|s| numbers::rows(&profile, s, None, now))
        .unwrap_or_default();
    let mut out = vec![format!(
        "{}: {} channels. {}",
        profile.title,
        profile.channels.len(),
        latest
            .as_ref()
            .map(|s| when(s, now))
            .unwrap_or_else(|| "Never refreshed: `refresh`.".into())
    )];
    for channel in &profile.channels {
        let snap = latest
            .as_ref()
            .and_then(|s| s.channels.iter().find(|c| c.id == channel.id));
        let mine: Vec<&Row> = rows.iter().filter(|r| r.channel_id == channel.id).collect();
        let long: Vec<&&Row> = mine
            .iter()
            .filter(|r| !r.video.short)
            .take(numbers::MEDIAN_OF)
            .collect();
        let mut long_views: Vec<f64> = long
            .iter()
            .filter_map(|r| r.video.views)
            .map(|v| v as f64)
            .collect();
        let on_topic = long.iter().filter(|r| r.on_topic).count();
        let numbers = match snap {
            None => String::new(),
            Some(_) if long.is_empty() => " No long videos read.".into(),
            Some(s) => format!(
                " Long median {} of the last {}; {} of them on the topic{}{}.",
                numbers::median(&mut long_views)
                    .map(|m| views(Some(m as u64), false))
                    .unwrap_or_else(|| "not known".into()),
                long.len(),
                on_topic,
                s.subscribers
                    .map(|n| format!(
                        "; {} subscribers",
                        views(Some(n), true).trim_end_matches(" views")
                    ))
                    .unwrap_or_default(),
                s.problem
                    .as_deref()
                    .map(|p| format!(". Not read this time: {p}"))
                    .unwrap_or_default()
            ),
        };
        out.push(format!(
            "- {} (@{}, {}){}{}",
            channel.name,
            channel.handle,
            channel.tag.word(),
            channel
                .note
                .as_deref()
                .map(|n| format!(": {n}."))
                .unwrap_or_else(|| ".".into()),
            numbers
        ));
    }
    Ok(out.join("\n"))
}

fn add_channel(
    root: &Path,
    source: &dyn ChannelSource,
    args: &TrackArgs,
    url: &str,
    stop: &AtomicBool,
) -> Result<String, String> {
    let mut profile = track::pick(root, args.profile.as_deref())?;
    let tag = args
        .tag
        .as_deref()
        .map(Tag::parse)
        .transpose()?
        .unwrap_or_default();
    let mut channel = source.resolve(url, stop)?;
    if let Some(known) = profile.channels.iter_mut().find(|c| c.id == channel.id) {
        known.tag = tag;
        if let Some(note) = args.note.as_deref().filter(|n| !n.trim().is_empty()) {
            known.note = Some(note.trim().into());
        }
        let name = known.name.clone();
        track::save(root, &profile)?;
        return Ok(format!(
            "{name} was followed already; now tagged {}.",
            tag.word()
        ));
    }
    channel.tag = tag;
    channel.note = args
        .note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(String::from);
    let said = format!(
        "Added {} (@{}, {}). {} follows {} channels; the next `refresh` reads it.",
        channel.name,
        channel.handle,
        tag.word(),
        profile.title,
        profile.channels.len() + 1
    );
    profile.channels.push(channel);
    track::save(root, &profile)?;
    Ok(said)
}

pub fn refresh(
    root: &Path,
    source: &dyn ChannelSource,
    args: &TrackArgs,
    now: DateTime<Utc>,
    progress: &dyn Fn(f64, &str),
    stop: &AtomicBool,
) -> Result<String, String> {
    let profile = track::pick(root, args.profile.as_deref())?;
    if profile.channels.is_empty() {
        return Err(format!(
            "{} follows no channel yet: `channels` with `url`",
            profile.title
        ));
    }
    let (known, _) = track::latest_two(root, &profile.slug);
    let started = std::time::Instant::now();
    let snap = source::refresh(source, &profile, known.as_ref(), now, progress, stop)?;
    track::save_snapshot(root, &snap)?;
    let videos: usize = snap.channels.iter().map(|c| c.videos.len()).sum();
    let shorts: usize = snap
        .channels
        .iter()
        .flat_map(|c| &c.videos)
        .filter(|v| v.short)
        .count();
    let undated = snap
        .channels
        .iter()
        .flat_map(|c| &c.videos)
        .filter(|v| v.short && v.published.is_none())
        .count();
    let problems: Vec<String> = snap
        .channels
        .iter()
        .filter_map(|c| c.problem.as_deref().map(|p| format!("{}: {p}", c.name)))
        .collect();
    let mut out = format!(
        "Read {} channels in {:.0} s: {videos} videos, {shorts} of them shorts.",
        snap.channels.len(),
        started.elapsed().as_secs_f64()
    );
    if undated > 0 {
        out.push_str(&format!(
            " {undated} shorts have no date or views yet (each is looked up once, {} a channel each refresh).",
            source::LOOKUPS
        ));
    }
    if !problems.is_empty() {
        out.push_str(&format!(
            " Not read, kept as before: {}.",
            problems.join("; ")
        ));
    }
    out.push_str(" Next: `dashboard`, `formats` or `suggest`.");
    Ok(out)
}

fn dashboard(root: &Path, args: &TrackArgs, now: DateTime<Utc>) -> Result<String, String> {
    let (profile, snap, before) = read(root, args)?;
    let window = days(args, 21);
    let rows = numbers::rows(&profile, &snap, before.as_ref(), now);
    let theirs = |short: bool| -> Vec<&Row> {
        let mut list: Vec<&Row> = rows
            .iter()
            .filter(|r| r.tag != Tag::Mine && r.video.short == short && r.on_topic)
            .filter(|r| numbers::within(r, if short { window.max(30.0) } else { window }))
            .collect();
        list.sort_by(|a, b| {
            b.ratio
                .unwrap_or(0.0)
                .total_cmp(&a.ratio.unwrap_or(0.0))
                .then(b.video.views.cmp(&a.video.views))
        });
        list
    };
    let mut out = vec![
        format!(
            "{}. {} × is views ÷ the channel's median of its last {} (long videos and shorts apart, from {} uploads); ~ is rounded by YouTube's listing. Ids in [ ].",
            profile.title,
            when(&snap, now),
            numbers::MEDIAN_OF,
            numbers::MEDIAN_MIN
        ),
        String::new(),
        format!("Long videos on the topic, last {window:.0} days, best first:"),
    ];
    let long = theirs(false);
    out.extend(long.iter().take(LISTED).map(|r| line(&profile, r)));
    if long.is_empty() {
        out.push("- none".into());
    }
    let shorts = theirs(true);
    out.push(String::new());
    out.push(format!(
        "Shorts on the topic, last {:.0} days:",
        window.max(30.0)
    ));
    out.extend(shorts.iter().take(LISTED).map(|r| line(&profile, r)));
    if shorts.is_empty() {
        out.push("- none with a date yet".into());
    }
    if let Some(before) = &before {
        let mut growing: Vec<&Row> = rows
            .iter()
            .filter(|r| r.tag != Tag::Mine && r.growth.is_some())
            .collect();
        growing.sort_by(|a, b| b.growth.unwrap_or(0.0).total_cmp(&a.growth.unwrap_or(0.0)));
        if !growing.is_empty() {
            out.push(String::new());
            out.push(format!("Gaining most views a day since {}:", before.date));
            for r in growing.iter().take(5) {
                out.push(format!(
                    "{} (+{:.0} a day)",
                    line(&profile, r),
                    r.growth.unwrap_or(0.0)
                ));
            }
        }
    }
    let lengths = numbers::lengths(&long);
    if !lengths.is_empty() {
        out.push(String::new());
        out.push(format!(
            "Which length works (long, last {window:.0} days, median ×): {}.",
            lengths
                .iter()
                .map(|(name, n, m)| format!("{name} {} ({n})", times(Some(*m))))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    out.push(String::new());
    out.extend(yours(&profile, &rows));
    Ok(out.join("\n"))
}

/// The user's own channel: compared with its own median, never ranked with the others.
fn yours(profile: &Profile, rows: &[Row]) -> Vec<String> {
    let mut out = Vec::new();
    for channel in profile.channels.iter().filter(|c| c.tag == Tag::Mine) {
        let own: Vec<&Row> = rows.iter().filter(|r| r.channel_id == channel.id).collect();
        out.push(format!("Yours, {} (against its own median):", channel.name));
        let recent: Vec<&&Row> = own.iter().filter(|r| numbers::within(r, 30.0)).collect();
        if recent.is_empty() {
            out.push("- nothing in the last 30 days".into());
        }
        out.extend(recent.iter().take(LISTED).map(|r| {
            format!(
                "{}{}",
                line(profile, r),
                if r.on_topic { "" } else { " (off the topic)" }
            )
        }));
        match own
            .iter()
            .filter(|r| r.on_topic)
            .find(|r| r.age_days.is_some())
        {
            Some(last) => out.push(format!(
                "Last on the topic: {}, {}.",
                last.video
                    .published
                    .as_deref()
                    .unwrap_or("")
                    .get(..10)
                    .unwrap_or(""),
                age(last)
            )),
            None => out.push("Nothing on the topic in what was read.".into()),
        }
    }
    out
}

fn formats(root: &Path, args: &TrackArgs, now: DateTime<Utc>) -> Result<String, String> {
    let name = args
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty());
    if let Some(name) = name {
        return keep_format(root, args, name, now);
    }
    let (profile, snap, before) = read(root, args)?;
    let window = days(args, 30);
    let rows = numbers::rows(&profile, &snap, before.as_ref(), now);
    let scores = numbers::formats(&profile, &rows, window);
    let mut out = vec![format!(
        "{} formats, last {window:.0} days. {} The score is the median × of other channels' videos in it.",
        profile.title,
        when(&snap, now)
    )];
    for s in &scores {
        let lengths = numbers::lengths(&s.rows);
        out.push(String::new());
        out.push(format!(
            "{}: {} across {} channel{}, {} video{} ({} this week){}. {}Words: {}.",
            s.format.name,
            s.median
                .map(|m| format!("{m:.1}×"))
                .unwrap_or_else(|| "no score".into()),
            s.channels,
            if s.channels == 1 { "" } else { "s" },
            s.rows.len(),
            if s.rows.len() == 1 { "" } else { "s" },
            s.last_week,
            lengths
                .first()
                .map(|(n, c, m)| format!(", best length {n} ({c}, {})", times(Some(*m))))
                .unwrap_or_default(),
            if s.format.note.is_empty() {
                String::new()
            } else {
                format!("{}. ", s.format.note.trim_end_matches('.'))
            },
            if s.format.words.is_empty() {
                "none (videos by id)".into()
            } else {
                s.format.words.join(", ")
            }
        ));
        out.extend(s.rows.iter().take(3).map(|r| line(&profile, r)));
        out.push(match s.mine.len() {
            0 => "Yours: none in the window.".into(),
            n => format!("Yours: {n} in the window."),
        });
    }
    let left = numbers::hits_without_format(&profile, &rows, window);
    out.push(String::new());
    if left.is_empty() {
        out.push(format!(
            "Every video at {}× its median or more has a format.",
            numbers::HIT
        ));
    } else {
        out.push(format!(
            "{} videos at {}× their median or more have no format: name what repeats with `formats` `name` and `words` (or `videos`).",
            left.len(),
            numbers::HIT
        ));
        out.extend(left.iter().take(LISTED * 2).map(|r| line(&profile, r)));
    }
    Ok(out.join("\n"))
}

fn keep_format(
    root: &Path,
    args: &TrackArgs,
    name: &str,
    now: DateTime<Utc>,
) -> Result<String, String> {
    let mut profile = track::pick(root, args.profile.as_deref())?;
    let at = profile
        .formats
        .iter()
        .position(|f| f.name.eq_ignore_ascii_case(name));
    if args.remove {
        let at = at.ok_or_else(|| format!("No format \"{name}\""))?;
        profile.formats.remove(at);
        track::save(root, &profile)?;
        return Ok(format!("Format \"{name}\" removed."));
    }
    let known = track::known_ids(root, &profile.slug);
    if let Some(id) = args.videos.iter().find(|id| !known.contains(id.trim())) {
        return Err(format!(
            "No refresh has the video [{id}]: give ids `dashboard` or `formats` listed"
        ));
    }
    let words: Vec<String> = args
        .words
        .iter()
        .map(|w| w.trim().to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    let videos: Vec<String> = args.videos.iter().map(|v| v.trim().to_string()).collect();
    let format = match at {
        Some(at) => &mut profile.formats[at],
        None => {
            if words.is_empty() && videos.is_empty() {
                return Err("A new format needs `words` or `videos`".into());
            }
            profile.formats.push(Format {
                name: name.into(),
                added: now.format("%Y-%m-%d").to_string(),
                ..Default::default()
            });
            profile.formats.last_mut().expect("pushed")
        }
    };
    for w in words {
        if !format.words.contains(&w) {
            format.words.push(w);
        }
    }
    for v in videos {
        if !format.videos.contains(&v) {
            format.videos.push(v);
        }
    }
    if let Some(note) = args
        .note
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
    {
        format.note = note.into();
    }
    let format = format.clone();
    track::save(root, &profile)?;
    let (latest, before) = track::latest_two(root, &profile.slug);
    let count = latest
        .as_ref()
        .map(|s| {
            let rows = numbers::rows(&profile, s, before.as_ref(), now);
            let scores = numbers::formats(&profile, &rows, days(args, 30));
            let score = scores.iter().find(|x| x.format.name == format.name);
            score
                .map(|s| {
                    format!(
                        " It has {} on {} in the last {:.0} days ({}).",
                        plural(s.rows.len(), "video"),
                        plural(s.channels, "channel"),
                        days(args, 30),
                        s.median
                            .map(|m| format!("median {m:.1}×"))
                            .unwrap_or_else(|| "no score".into())
                    )
                })
                .unwrap_or_default()
        })
        .unwrap_or_default();
    Ok(format!("Format \"{}\" kept.{count}", format.name))
}

fn suggest(root: &Path, args: &TrackArgs, now: DateTime<Utc>) -> Result<String, String> {
    let (profile, snap, before) = read(root, args)?;
    let window = days(args, 30);
    let rows = numbers::rows(&profile, &snap, before.as_ref(), now);
    let scores = numbers::formats(&profile, &rows, window);
    let mut out = vec![format!(
        "What to make next in {}: the material. {} × is views ÷ the channel's median. Ids in [ ].",
        profile.title,
        when(&snap, now)
    )];
    let made = numbers::made_lately(&profile, &rows);
    let made_it = |name: &str| made.iter().any(|(f, _)| f.name == name);
    out.push(String::new());
    out.push(format!(
        "Formats that work now (last {window:.0} days), best first:"
    ));
    for s in scores
        .iter()
        .filter(|s| !s.rows.is_empty() && !made_it(&s.format.name))
        .take(5)
    {
        out.push(format!(
            "{}: {} across {} channels, {} videos ({} this week); yours: {}.",
            s.format.name,
            s.median
                .map(|m| format!("{m:.1}×"))
                .unwrap_or_else(|| "no score".into()),
            s.channels,
            s.rows.len(),
            s.last_week,
            s.mine.len()
        ));
        out.extend(s.rows.iter().take(3).map(|r| line(&profile, r)));
    }
    let left = numbers::hits_without_format(&profile, &rows, window);
    if !left.is_empty() {
        out.push(String::new());
        out.push("Big hits with no format yet:".into());
        out.extend(left.iter().take(6).map(|r| line(&profile, r)));
    }
    let mut shorts: Vec<&Row> = rows
        .iter()
        .filter(|r| r.tag != Tag::Mine && r.video.short && r.on_topic && numbers::within(r, window))
        .collect();
    shorts.sort_by(|a, b| b.video.views.cmp(&a.video.views));
    if !shorts.is_empty() {
        out.push(String::new());
        out.push("Most watched shorts on the topic:".into());
        out.extend(shorts.iter().take(5).map(|r| line(&profile, r)));
    }
    out.push(String::new());
    out.extend(yours(&profile, &rows));
    let open: Vec<&Idea> = profile
        .ideas
        .iter()
        .filter(|i| i.status != "dropped")
        .collect();
    if !open.is_empty() {
        out.push(String::new());
        out.push("Ideas kept already:".into());
        out.extend(open.iter().map(|i| format!("- {} ({})", i.title, i.status)));
    }
    if !made.is_empty() {
        out.push(String::new());
        out.push(format!(
            "Made by the user in the last {:.0} days, so not suggested (`idea` refuses them):",
            numbers::MADE_LATELY_DAYS
        ));
        out.extend(
            made.iter()
                .map(|(f, r)| format!("- {}: \"{}\", {}", f.name, r.video.title, age(r))),
        );
    }
    let language = profile.language().map(track::language_name);
    let examples = own_titles(&rows);
    if !examples.is_empty() {
        out.push(String::new());
        out.push("The user's own titles, newest first (write in this style):".into());
        out.extend(examples.iter().map(|t| format!("- {t}")));
    }
    out.push(String::new());
    out.push(format!(
        "Answer with {IDEAS} videos to make. Each has a title{}, cites the ids it comes from, says why now with the numbers, long or short ({}), and what to record, one thing a line. Keep the ones the user likes with `idea`.",
        language
            .map(|l| format!(" in {l}, in the user's style"))
            .unwrap_or_default(),
        if profile.makes.is_empty() {
            "the user's choice".to_string()
        } else {
            format!("the user makes {}", profile.makes.join(" and "))
        }
    ));
    Ok(out.join("\n"))
}

/// The user's newest titles on the topic: how the user writes them.
fn own_titles(rows: &[Row]) -> Vec<String> {
    rows.iter()
        .filter(|r| r.tag == Tag::Mine && r.on_topic)
        .take(STYLE_EXAMPLES)
        .map(|r| r.video.title.clone())
        .collect()
}

/// Each source of an idea with its numbers, as the latest refresh has it.
fn sources_line(rows: &[Row], idea: &Idea) -> String {
    idea.sources
        .iter()
        .map(|id| match rows.iter().find(|r| &r.video.id == id) {
            Some(r) => format!(
                "{} {} · {} [{id}]",
                r.channel,
                times(r.ratio),
                views(r.video.views, r.video.views_exact)
            ),
            None => format!("[{id}], not in the latest refresh"),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn idea(root: &Path, args: &TrackArgs, now: DateTime<Utc>) -> Result<String, String> {
    let mut profile = track::pick(root, args.profile.as_deref())?;
    let Some(title) = args
        .title
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    else {
        if profile.ideas.is_empty() {
            return Ok(
                "No idea kept yet: `suggest`, then `idea` with `title` and `videos`.".into(),
            );
        }
        let (latest, before) = track::latest_two(root, &profile.slug);
        let rows = latest
            .as_ref()
            .map(|s| numbers::rows(&profile, s, before.as_ref(), now))
            .unwrap_or_default();
        return Ok(profile
            .ideas
            .iter()
            .map(|i| {
                format!(
                    "- {} ({}, {}{}). From {}. {}{}",
                    i.title,
                    i.status,
                    match i.length {
                        Length::Long => "long",
                        Length::Short => "short",
                    },
                    i.format
                        .as_deref()
                        .map(|f| format!(", {f}"))
                        .unwrap_or_default(),
                    sources_line(&rows, i),
                    sentence(&i.why),
                    match i.record_list() {
                        list if list.is_empty() => String::new(),
                        list => format!(" Record: {}.", list.join("; ").trim_end_matches('.')),
                    }
                )
            })
            .collect::<Vec<_>>()
            .join("\n"));
    };
    let at = profile
        .ideas
        .iter()
        .position(|i| i.title.eq_ignore_ascii_case(title));
    if args.remove {
        let at = at.ok_or_else(|| format!("No idea \"{title}\""))?;
        profile.ideas.remove(at);
        track::save(root, &profile)?;
        return Ok(format!("Idea \"{title}\" removed."));
    }
    let known = track::known_ids(root, &profile.slug);
    let sources: Vec<String> = args
        .videos
        .iter()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect();
    if let Some(id) = sources.iter().find(|id| !known.contains(id.as_str())) {
        return Err(format!(
            "No refresh has the video [{id}], so the idea is not kept: cite only ids `dashboard`, `formats` or `suggest` gave"
        ));
    }
    if at.is_none() && sources.is_empty() {
        return Err("An idea cites the videos it comes from: give their ids in `videos`".into());
    }
    // The format as the profile names it, however the agent wrote it.
    let format_name = match &args.format {
        None => None,
        Some(format) => Some(
            profile
                .formats
                .iter()
                .find(|f| f.name.eq_ignore_ascii_case(format.trim()))
                .map(|f| f.name.clone())
                .ok_or_else(|| format!("No format \"{format}\": `formats` lists them"))?,
        ),
    };
    if at.is_none() {
        if let Some(code) = profile.language() {
            if !track::written_in(code, title) {
                return Err(format!(
                    "Write the title in {}, as the user's channel is: the idea is not kept",
                    track::language_name(code)
                ));
            }
        }
    }
    let old_format = at.and_then(|i| profile.ideas[i].format.clone());
    let new_format = format_name
        .as_deref()
        .filter(|f| old_format.as_deref() != Some(*f));
    if let Some(format) = new_format {
        let (latest, before) = track::latest_two(root, &profile.slug);
        if let Some(snap) = &latest {
            let rows = numbers::rows(&profile, snap, before.as_ref(), now);
            if let Some((f, r)) = numbers::made_lately(&profile, &rows)
                .into_iter()
                .find(|(f, _)| f.name.eq_ignore_ascii_case(format))
            {
                return Err(format!(
                    "The user made a \"{}\" video {} (\"{}\"): formats made in the last {:.0} days are skipped, so the idea is not kept",
                    f.name,
                    age(r),
                    r.video.title,
                    numbers::MADE_LATELY_DAYS
                ));
            }
        }
    }
    let length = match args.length.as_deref().map(|l| l.trim().to_lowercase()) {
        None => None,
        Some(l) if l == "long" => Some(Length::Long),
        Some(l) if l == "short" || l == "shorts" => Some(Length::Short),
        Some(l) => return Err(format!("`length` is long or short, not \"{l}\"")),
    };
    let status = args.status.as_deref().map(|s| s.trim().to_lowercase());
    if let Some(s) = &status {
        if !track::STATUSES.contains(&s.as_str()) {
            return Err(format!("`status` is one of {}", track::STATUSES.join(", ")));
        }
    }
    let idea = match at {
        Some(at) => &mut profile.ideas[at],
        None => {
            profile.ideas.push(Idea {
                title: title.into(),
                status: "idea".into(),
                added: now.format("%Y-%m-%d").to_string(),
                ..Default::default()
            });
            profile.ideas.last_mut().expect("pushed")
        }
    };
    if !sources.is_empty() {
        idea.sources = sources;
    }
    if let Some(f) = format_name {
        idea.format = Some(f);
    }
    if let Some(why) = args.why.as_deref().filter(|w| !w.trim().is_empty()) {
        idea.why = why.trim().into();
    }
    if let Some(record) = args.record.as_deref().filter(|w| !w.trim().is_empty()) {
        idea.record = record.trim().into();
    }
    if let Some(length) = length {
        idea.length = length;
    }
    if let Some(status) = status {
        idea.status = status;
    }
    let said = format!("Idea \"{}\" kept ({}).", idea.title, idea.status);
    track::save(root, &profile)?;
    Ok(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tracking::source::{tests as saved, Keyless};

    fn root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let mut gta = track::pick(dir.path(), None).unwrap();
        gta.channels
            .retain(|c| c.id == saved::HJ || c.id == saved::AERO);
        track::save(dir.path(), &gta).unwrap();
        dir
    }

    fn refreshed() -> tempfile::TempDir {
        let dir = root();
        let source = Keyless::new(saved::saved());
        let said = refresh(
            dir.path(),
            &source,
            &TrackArgs::default(),
            saved::now(),
            &|_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(said.starts_with("Read 2 channels"), "{said}");
        dir
    }

    fn ask(dir: &Path, op: Op, args: TrackArgs) -> Result<String, String> {
        answer(dir, op, &args, saved::now())
    }

    #[test]
    fn the_dashboard_ranks_theirs_and_compares_mine() {
        let dir = refreshed();
        let page = ask(dir.path(), Op::Dashboard, TrackArgs::default()).unwrap();
        let first = page
            .lines()
            .skip_while(|l| !l.starts_with("Long videos"))
            .nth(1)
            .unwrap();
        assert!(
            first.contains("Breached The Prison") && first.contains("(Break in unseen)"),
            "{first}"
        );
        assert!(page.contains("Yours, The Aero (against its own median):"));
        assert!(!page.contains("Old: `refresh` first"));
        // The Aero is never in the ranked lists.
        let ranked: String = page.split("Yours,").next().unwrap().into();
        assert!(!ranked.contains("The Aero:"));
    }

    #[test]
    fn an_idea_citing_an_unknown_video_is_refused() {
        let dir = refreshed();
        let idea = |videos: Vec<&str>| TrackArgs {
            title: Some("ΜΠΗΚΑ ΚΡΥΦΑ ΣΤΗ ΦΥΛΑΚΗ ΤΟΥ GTA 6".into()),
            videos: videos.into_iter().map(String::from).collect(),
            format: Some("Break in unseen".into()),
            why: Some("28× for HJDoogan".into()),
            length: Some("long".into()),
            ..Default::default()
        };
        let refused = ask(dir.path(), Op::Idea, idea(vec!["notAVideo11"])).unwrap_err();
        assert!(refused.contains("[notAVideo11]"), "{refused}");
        assert!(ask(dir.path(), Op::Idea, idea(vec![])).is_err());
        let prison = track::latest_two(dir.path(), "gta6")
            .0
            .unwrap()
            .channels
            .iter()
            .flat_map(|c| c.videos.clone())
            .find(|v| v.title.contains("Breached The Prison"))
            .unwrap()
            .id;
        let kept = ask(dir.path(), Op::Idea, idea(vec![&prison])).unwrap();
        assert!(kept.contains("kept (idea)"));
        let listed = ask(dir.path(), Op::Idea, TrackArgs::default()).unwrap();
        assert!(
            listed.contains(&format!("From HJDoogan 28× · ~5.0M views [{prison}]")),
            "{listed}"
        );
        assert!(ask(dir.path(), Op::Suggest, TrackArgs::default())
            .unwrap()
            .contains("Ideas kept already:\n- ΜΠΗΚΑ ΚΡΥΦΑ ΣΤΗ ΦΥΛΑΚΗ ΤΟΥ GTA 6 (idea)"));
    }

    #[test]
    fn views_never_read_1000k() {
        assert_eq!(views(Some(999_700), true), "1.0M views");
        assert_eq!(views(Some(999_400), true), "999K views");
        assert_eq!(views(Some(9_970), false), "~10K views");
        assert_eq!(views(Some(9_940), true), "9.9K views");
        assert_eq!(views(Some(830), true), "830 views");
    }

    #[test]
    fn an_idea_keeps_the_formats_own_name() {
        let dir = refreshed();
        let prison = track::latest_two(dir.path(), "gta6")
            .0
            .unwrap()
            .channels
            .iter()
            .flat_map(|c| c.videos.clone())
            .find(|v| v.title.contains("Breached The Prison"))
            .unwrap()
            .id;
        let args = TrackArgs {
            title: Some("ΜΠΗΚΑ ΚΡΥΦΑ ΣΤΗ ΦΥΛΑΚΗ ΤΟΥ GTA 6".into()),
            videos: vec![prison],
            format: Some(" break IN unseen ".into()),
            ..Default::default()
        };
        ask(dir.path(), Op::Idea, args).unwrap();
        let gta = track::load(dir.path(), "gta6").unwrap();
        assert_eq!(gta.ideas[0].format.as_deref(), Some("Break in unseen"));
    }

    #[test]
    fn ideas_are_in_the_users_language_and_skip_what_the_user_made_lately() {
        let dir = refreshed();
        // The Aero busted 20 myths on 26 Dec.
        let page = ask(dir.path(), Op::Suggest, TrackArgs::default()).unwrap();
        let made = page
            .split("Made by the user in the last 30 days")
            .nth(1)
            .unwrap();
        assert!(
            made.contains("- Myths with a count: \"ΣΠΑΩ 20 ΜΥΘΟΥΣ ΣΤΟ GTA 6!\""),
            "{made}"
        );
        let working = page.split("Made by the user").next().unwrap();
        assert!(!working.contains("Myths with a count:"));
        assert!(page.contains("The user's own titles, newest first (write in this style):\n- ΣΠΑΩ 20 ΜΥΘΟΥΣ ΣΤΟ GTA 6!"));
        assert!(page.contains(
            "Answer with 5 videos to make. Each has a title in Greek, in the user's style,"
        ));
        let source = track::known_ids(dir.path(), "gta6")
            .into_iter()
            .next()
            .unwrap();
        let idea = |title: &str, format: &str| TrackArgs {
            title: Some(title.into()),
            videos: vec![source.clone()],
            format: Some(format.into()),
            ..Default::default()
        };
        let english = ask(dir.path(), Op::Idea, idea("Busting 40 myths", "24 hours")).unwrap_err();
        assert!(english.starts_with("Write the title in Greek"), "{english}");
        let myths = ask(
            dir.path(),
            Op::Idea,
            idea("ΣΠΑΩ 40 ΜΥΘΟΥΣ ΣΤΟ GTA 6", "Myths with a count"),
        )
        .unwrap_err();
        assert!(
            myths.contains("\"Myths with a count\" video today"),
            "{myths}"
        );
        assert!(ask(dir.path(), Op::Idea, idea("24 ΩΡΕΣ ΣΤΟ GTA 6", "24 hours")).is_ok());
    }

    #[test]
    fn a_named_format_is_kept_between_refreshes() {
        let dir = refreshed();
        let said = ask(
            dir.path(),
            Op::Formats,
            TrackArgs {
                name: Some("Prison".into()),
                words: vec!["prison".into()],
                note: Some("Anything set in the prison".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(said.starts_with("Format \"Prison\" kept. It has"), "{said}");
        let source = Keyless::new(saved::saved());
        refresh(
            dir.path(),
            &source,
            &TrackArgs::default(),
            saved::now() + chrono::Duration::days(1),
            &|_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap();
        let page = ask(dir.path(), Op::Formats, TrackArgs::default()).unwrap();
        assert!(page.contains("Prison: "), "{page}");
        assert!(ask(
            dir.path(),
            Op::Formats,
            TrackArgs {
                name: Some("Nothing".into()),
                ..Default::default()
            }
        )
        .is_err());
    }

    #[test]
    fn suggest_cites_real_videos_and_asks_for_ideas() {
        let dir = refreshed();
        let page = ask(dir.path(), Op::Suggest, TrackArgs::default()).unwrap();
        assert!(page.contains("Formats that work now"));
        assert!(page.contains("Break in unseen:"));
        let known = track::known_ids(dir.path(), "gta6");
        let cited: Vec<&str> = page
            .split('[')
            .skip(1)
            .filter_map(|s| s.split(']').next())
            .filter(|s| s.len() == 11)
            .collect();
        assert!(!cited.is_empty() && cited.iter().all(|id| known.contains(*id)));
        assert!(page.contains("Keep the ones the user likes with `idea`."));
    }

    #[test]
    fn profiles_and_channels_are_listed_and_changed() {
        let dir = refreshed();
        let list = ask(dir.path(), Op::Profiles, TrackArgs::default()).unwrap();
        assert!(
            list.starts_with("`gta6`: GTA 6 creators, 2 channels (1 yours)"),
            "{list}"
        );
        let channels = ask(dir.path(), Op::Channels, TrackArgs::default()).unwrap();
        assert!(
            channels.contains("- HJDoogan (@HJDoogan, big)"),
            "{channels}"
        );
        assert!(channels.contains("Long median ~"));
        ask(
            dir.path(),
            Op::Channels,
            TrackArgs {
                remove: true,
                name: Some("@hjdoogan".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            track::pick(dir.path(), Some("gta6"))
                .unwrap()
                .channels
                .len(),
            1
        );
        ask(
            dir.path(),
            Op::Profiles,
            TrackArgs {
                title: Some("Stickman".into()),
                keywords: vec!["Stickman".into()],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(ask(dir.path(), Op::Dashboard, TrackArgs::default())
            .unwrap_err()
            .starts_with("Say which `profile`"));
        assert!(ask(
            dir.path(),
            Op::Dashboard,
            TrackArgs {
                profile: Some("stickman".into()),
                ..Default::default()
            }
        )
        .unwrap_err()
        .contains("no refresh yet"));
    }

    #[test]
    fn a_channel_is_added_from_a_video_link() {
        let dir = root();
        let mut fetch = saved::saved();
        fetch.answers.insert(
            source::Ask::Oembed("https://youtu.be/abcdefghijk".into()),
            Ok(r#"{"author_url":"https://www.youtube.com/@Nemsk"}"#.into()),
        );
        fetch.answers.insert(
            source::Ask::About("https://www.youtube.com/@Nemsk".into()),
            Ok(r#"{"channel_id":"UC9q7SVpXWT-ARQQreqyqRug","channel":"Nemsk","uploader_id":"@Nemsk"}"#.into()),
        );
        let source = Keyless::new(fetch);
        let args = TrackArgs {
            tag: Some("big".into()),
            ..Default::default()
        };
        let said = add_channel(
            dir.path(),
            &source,
            &args,
            "https://youtu.be/abcdefghijk",
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(said.starts_with("Added Nemsk (@Nemsk, big)"), "{said}");
        let again = add_channel(
            dir.path(),
            &source,
            &args,
            "https://youtu.be/abcdefghijk",
            &AtomicBool::new(false),
        )
        .unwrap();
        assert!(again.contains("followed already"));
        assert_eq!(track::pick(dir.path(), None).unwrap().channels.len(), 3);
    }
}
