//! The numbers of a snapshot (TRK-1, TRK-2), long videos and shorts apart: views against the
//! channel's median of its last 30 (from 8 uploads), views a day, growth since the snapshot
//! before, views per subscriber, and what each format scores across channels.
use super::{Format, Profile, Snapshot, Tag, Video};
use chrono::{DateTime, Utc};

/// The median is of the channel's last this many long videos (or shorts).
pub const MEDIAN_OF: usize = 30;
/// Fewer uploads with views give no median.
pub const MEDIAN_MIN: usize = 8;
/// A hit is this many times its channel's median.
pub const HIT: f64 = 3.0;
/// A format the user made within this many days is not suggested again (TRK-3).
pub const MADE_LATELY_DAYS: f64 = 30.0;

/// One video with its numbers.
#[derive(Clone, Debug)]
pub struct Row<'a> {
    pub channel: &'a str,
    /// The channel's YouTube id: two channels can have the same name.
    pub channel_id: &'a str,
    pub tag: Tag,
    pub video: &'a Video,
    /// Views ÷ the channel's median for its kind (long or short).
    pub ratio: Option<f64>,
    pub age_days: Option<f64>,
    /// Views a day since it came out: from its second day, and for a rounded date only past 30
    /// days (when "1 month ago" no longer hides weeks).
    pub per_day: Option<f64>,
    /// Views a day between the snapshot before and this one.
    pub growth: Option<f64>,
    pub per_subscriber: Option<f64>,
    pub on_topic: bool,
}

pub fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    Some(if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    })
}

fn days_between(a: &str, b: &str) -> Option<f64> {
    let a = chrono::NaiveDate::parse_from_str(a, "%Y-%m-%d").ok()?;
    let b = chrono::NaiveDate::parse_from_str(b, "%Y-%m-%d").ok()?;
    Some((b - a).num_days() as f64)
}

/// A channel's usual views for a long video or a short: the median of its last 30 of that kind,
/// once it has at least 8.
pub fn usual(channel: &super::ChannelSnap, short: bool) -> Option<f64> {
    let mut views: Vec<f64> = channel
        .videos
        .iter()
        .filter(|v| v.short == short)
        .filter_map(|v| v.views)
        .take(MEDIAN_OF)
        .map(|v| v as f64)
        .collect();
    (views.len() >= MEDIAN_MIN)
        .then(|| median(&mut views))
        .flatten()
        .filter(|m| *m > 0.0)
}

/// Every video of the snapshot with its numbers, channel by channel, newest first.
pub fn rows<'a>(
    profile: &Profile,
    snap: &'a Snapshot,
    before: Option<&Snapshot>,
    now: DateTime<Utc>,
) -> Vec<Row<'a>> {
    let mut out = Vec::new();
    for channel in &snap.channels {
        let tag = profile
            .channel(&channel.id)
            .map(|c| c.tag)
            .unwrap_or_default();
        let (long_median, short_median) = (usual(channel, false), usual(channel, true));
        for video in &channel.videos {
            let views = video.views.map(|v| v as f64);
            let age_days = video
                .published
                .as_deref()
                .and_then(|p| DateTime::parse_from_rfc3339(p).ok())
                .map(|p| (now - p.with_timezone(&Utc)).num_seconds() as f64 / 86_400.0);
            let per_day = match (views, age_days) {
                (Some(v), Some(age)) if age >= 1.0 && (video.date_exact || age > 30.0) => {
                    Some(v / age)
                }
                _ => None,
            };
            let growth = before.and_then(|b| {
                let (_, old) = b.video(&video.id)?;
                let days = days_between(&old.seen, &video.seen)?;
                let (new, old) = (video.views? as f64, old.views? as f64);
                (days >= 1.0).then(|| ((new - old) / days).max(0.0))
            });
            let median = if video.short {
                short_median
            } else {
                long_median
            };
            out.push(Row {
                channel: &channel.name,
                channel_id: &channel.id,
                tag,
                video,
                ratio: views.zip(median).map(|(v, m)| v / m),
                age_days,
                per_day,
                growth,
                per_subscriber: views
                    .zip(channel.subscribers.filter(|s| *s > 0))
                    .map(|(v, s)| v / s as f64),
                on_topic: profile.on_topic(&video.title),
            });
        }
    }
    out
}

/// Out within the last `days`.
pub fn within(row: &Row, days: f64) -> bool {
    row.age_days.is_some_and(|a| a <= days)
}

pub fn length_name(video: &Video) -> &'static str {
    if video.short {
        return "shorts";
    }
    match video.duration_s {
        None => "length not known",
        Some(s) if s < 600 => "under 10 min",
        Some(s) if s < 1200 => "10 to 20 min",
        Some(s) if s < 2400 => "20 to 40 min",
        Some(_) => "over 40 min",
    }
}

/// Which length works: each length's long videos in the window, with their median ×.
pub fn lengths(rows: &[&Row]) -> Vec<(&'static str, usize, f64)> {
    let mut by: Vec<(&'static str, Vec<f64>)> = Vec::new();
    for row in rows {
        let Some(ratio) = row.ratio else { continue };
        let name = length_name(row.video);
        match by.iter_mut().find(|(n, _)| *n == name) {
            Some((_, list)) => list.push(ratio),
            None => by.push((name, vec![ratio])),
        }
    }
    let mut out: Vec<_> = by
        .into_iter()
        .filter_map(|(name, mut list)| Some((name, list.len(), median(&mut list)?)))
        .collect();
    out.sort_by(|a, b| b.2.total_cmp(&a.2));
    out
}

/// A format's numbers over other people's videos on the topic out in the window.
#[derive(Debug)]
pub struct FormatScore<'a> {
    pub format: &'a Format,
    /// Best first.
    pub rows: Vec<&'a Row<'a>>,
    pub channels: usize,
    /// The median × of its videos: the score.
    pub median: Option<f64>,
    /// Made in the last 7 days.
    pub last_week: usize,
    /// The user's own in the window.
    pub mine: Vec<&'a Row<'a>>,
}

/// Every format, best first: those with 3 videos on 2 channels or more before the rest, then by
/// median ×.
pub fn formats<'a>(profile: &'a Profile, rows: &'a [Row<'a>], days: f64) -> Vec<FormatScore<'a>> {
    let mut out: Vec<FormatScore> = profile
        .formats
        .iter()
        .map(|format| {
            let mut theirs: Vec<&Row> = rows
                .iter()
                .filter(|r| {
                    r.tag != Tag::Mine && r.on_topic && within(r, days) && format.has(r.video)
                })
                .collect();
            theirs.sort_by(|a, b| b.ratio.unwrap_or(0.0).total_cmp(&a.ratio.unwrap_or(0.0)));
            let mut channels: Vec<&str> = theirs.iter().map(|r| r.channel_id).collect();
            channels.sort();
            channels.dedup();
            let mut ratios: Vec<f64> = theirs.iter().filter_map(|r| r.ratio).collect();
            FormatScore {
                format,
                channels: channels.len(),
                median: median(&mut ratios),
                last_week: theirs.iter().filter(|r| within(r, 7.0)).count(),
                mine: rows
                    .iter()
                    .filter(|r| r.tag == Tag::Mine && within(r, days) && format.has(r.video))
                    .collect(),
                rows: theirs,
            }
        })
        .collect();
    // A score from one channel or two videos says little: those come after.
    let sure = |s: &FormatScore| s.channels >= 2 && s.rows.len() >= 3;
    out.sort_by(|a, b| {
        sure(b)
            .cmp(&sure(a))
            .then(b.median.unwrap_or(0.0).total_cmp(&a.median.unwrap_or(0.0)))
    });
    out
}

/// The formats the user made within [`MADE_LATELY_DAYS`], each with its newest video of the user's.
pub fn made_lately<'a>(
    profile: &'a Profile,
    rows: &'a [Row<'a>],
) -> Vec<(&'a Format, &'a Row<'a>)> {
    profile
        .formats
        .iter()
        .filter_map(|format| {
            rows.iter()
                .filter(|r| {
                    r.tag == Tag::Mine && within(r, MADE_LATELY_DAYS) && format.has(r.video)
                })
                .min_by(|a, b| {
                    a.age_days
                        .unwrap_or(f64::MAX)
                        .total_cmp(&b.age_days.unwrap_or(f64::MAX))
                })
                .map(|row| (format, row))
        })
        .collect()
}

/// Other people's videos on the topic in the window at [`HIT`] times their median or more that no format
/// has, best first: the ones to name.
pub fn hits_without_format<'a>(
    profile: &Profile,
    rows: &'a [Row<'a>],
    days: f64,
) -> Vec<&'a Row<'a>> {
    let mut out: Vec<&Row> = rows
        .iter()
        .filter(|r| r.tag != Tag::Mine && r.on_topic && within(r, days))
        .filter(|r| r.ratio.is_some_and(|x| x >= HIT))
        .filter(|r| !profile.formats.iter().any(|f| f.has(r.video)))
        .collect();
    out.sort_by(|a, b| b.ratio.unwrap_or(0.0).total_cmp(&a.ratio.unwrap_or(0.0)));
    out
}

#[cfg(test)]
mod tests {
    use super::super::source::{refresh, tests as saved, Keyless};
    use super::super::Channel;
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn profile() -> Profile {
        let mut gta: Profile = serde_json::from_str(super::super::BUILT_IN).unwrap();
        gta.channels
            .retain(|c| c.id == saved::HJ || c.id == saved::AERO);
        gta
    }

    fn snapshot(profile: &Profile) -> Snapshot {
        let source = Keyless::new(saved::saved());
        refresh(
            &source,
            profile,
            None,
            saved::now(),
            &|_, _| {},
            &AtomicBool::new(false),
        )
        .unwrap()
    }

    #[test]
    fn views_are_against_the_channels_median_and_kinds_apart() {
        let profile = profile();
        let snap = snapshot(&profile);
        let rows = rows(&profile, &snap, None, saved::now());
        let prison = rows
            .iter()
            .find(|r| r.video.title.contains("Breached The Prison"))
            .unwrap();
        // 5,000,000 against HJDoogan's median of his last 30 long videos.
        let ratio = prison.ratio.unwrap();
        assert!(ratio > 20.0 && ratio < 40.0, "{ratio}");
        // A rounded "2 weeks ago" gives no views a day; an exact date does.
        assert!(prison.per_day.is_none());
        assert!(rows
            .iter()
            .any(|r| r.video.date_exact && r.per_day.is_some()));
        // A channel whose long videos are months old keeps its median (The Aero's are from
        // August on).
        let aero: Vec<_> = rows
            .iter()
            .filter(|r| r.channel == "The Aero" && !r.video.short)
            .collect();
        let with_views: Vec<_> = aero.iter().filter(|r| r.video.views.is_some()).collect();
        assert!(with_views.len() >= 30 && with_views.iter().all(|r| r.ratio.is_some()));
        // Shorts with no views have no ×; HJDoogan's shorts give no median yet.
        assert!(rows
            .iter()
            .filter(|r| r.video.short && r.channel == "HJDoogan")
            .all(|r| r.ratio.is_none()));
    }

    #[test]
    fn formats_count_their_videos_and_the_hits_left_are_listed() {
        let profile = profile();
        let snap = snapshot(&profile);
        let rows = rows(&profile, &snap, None, saved::now());
        let scores = formats(&profile, &rows, 30.0);
        let unseen = scores
            .iter()
            .find(|s| s.format.name == "Break in unseen")
            .unwrap();
        assert!(unseen.rows.len() >= 6, "{}", unseen.rows.len());
        assert!(unseen.rows[0].video.title.contains("Prison"));
        assert_eq!(unseen.channels, 1);
        let left = hits_without_format(&profile, &rows, 30.0);
        assert!(left.iter().all(|r| r.ratio.unwrap() >= HIT));
        assert!(left
            .iter()
            .any(|r| r.video.title.contains("Snuck A Prisoner")));
        // Naming one takes it off the list.
        let mut named = profile.clone();
        named.formats.push(Format {
            name: "Prison".into(),
            words: vec!["prison".into()],
            ..Default::default()
        });
        let left = hits_without_format(&named, &rows, 30.0);
        assert!(!left
            .iter()
            .any(|r| r.video.title.contains("Snuck A Prisoner")));
    }

    #[test]
    fn growth_is_views_a_day_between_snapshots() {
        let profile = Profile {
            channels: vec![Channel {
                id: "c".into(),
                name: "C".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let video = |views: u64, seen: &str| Video {
            id: "v".into(),
            views: Some(views),
            seen: seen.into(),
            ..Default::default()
        };
        let snap = |v: Video, date: &str| Snapshot {
            date: date.into(),
            channels: vec![super::super::ChannelSnap {
                id: "c".into(),
                name: "C".into(),
                videos: vec![v],
                ..Default::default()
            }],
            ..Default::default()
        };
        let before = snap(video(1_000, "2026-12-20"), "2026-12-20");
        let now = snap(video(5_000, "2026-12-22"), "2026-12-22");
        let rows = rows(&profile, &now, Some(&before), saved::now());
        assert_eq!(rows[0].growth, Some(2_000.0));
    }
}
