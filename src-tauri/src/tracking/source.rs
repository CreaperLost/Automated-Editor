//! Where a refresh reads a channel's uploads (TRK-1). [`Keyless`] uses only public answers: the
//! channel's RSS feed (its latest 15 uploads, exact views and dates, under a second) and
//! yt-dlp's flat listings of its videos and shorts tabs (rounded views, about-right dates, a
//! second each). A short's listing has no views or date: new shorts are looked up one by one
//! (2 to 3 s each), a few a channel, and kept from then on. The plain channel page is never
//! read: from Greece it is YouTube's consent page. An API source would sit beside it behind the
//! same trait, once there is a `youtubeApiKey` setting.
use super::{Channel, ChannelSnap, Profile, Snapshot, Tag, Video};
use crate::tied::Tied;
use chrono::{DateTime, Utc};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Channels read at the same time.
pub const AT_ONCE: usize = 4;
/// Long videos listed per channel (the median uses the last 30).
pub const LONG_LISTED: usize = 40;
pub const SHORTS_LISTED: usize = 30;
/// New shorts looked up one by one per channel and refresh.
pub const LOOKUPS: usize = 8;
/// Videos older than this leave the snapshots once the listings no longer give them.
pub const KEEP_DAYS: i64 = 90;
const YTDLP_TIMEOUT: Duration = Duration::from_secs(90);

/// What a source is asked for; tests answer it from saved files.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ask {
    /// The RSS feed of a channel id.
    Feed(String),
    /// yt-dlp's flat listing of a channel's tab (`videos` or `shorts`).
    Listing {
        channel: String,
        tab: &'static str,
        count: usize,
    },
    /// yt-dlp's full answer for one video id.
    Video(String),
    /// YouTube's oEmbed answer for a video link (names its channel).
    Oembed(String),
    /// yt-dlp's answer about a channel link, without its videos.
    About(String),
}

pub trait Fetch: Sync {
    fn fetch(&self, ask: &Ask, stop: &AtomicBool) -> Result<String, String>;
}

/// Reads a channel's uploads.
pub trait ChannelSource: Sync {
    /// Said beside the numbers.
    fn name(&self) -> &'static str;
    /// The channel now, starting from what the last snapshot knew of it.
    fn uploads(
        &self,
        channel: &Channel,
        known: Option<&ChannelSnap>,
        now: DateTime<Utc>,
        stop: &AtomicBool,
    ) -> Result<ChannelSnap, String>;
    /// The channel of any link: the channel's own, an `@name`, or one of its videos.
    fn resolve(&self, link: &str, stop: &AtomicBool) -> Result<Channel, String>;
}

/// The keyless source over a fetcher.
pub struct Keyless<F: Fetch> {
    pub fetch: F,
    /// YouTube asked to sign in on a lookup: no more lookups this refresh.
    blocked: AtomicBool,
}

impl<F: Fetch> Keyless<F> {
    pub fn new(fetch: F) -> Self {
        Keyless {
            fetch,
            blocked: AtomicBool::new(false),
        }
    }
}

fn rfc3339(at: DateTime<Utc>) -> String {
    at.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let c = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| name.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match c {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The feed's entries: exact views and dates.
pub fn parse_feed(xml: &str, today: &str) -> Vec<Video> {
    let tag = |entry: &str, name: &str| -> Option<String> {
        let open = format!("<{name}>");
        let start = entry.find(&open)? + open.len();
        let end = entry[start..].find(&format!("</{name}>"))? + start;
        Some(unescape(entry[start..end].trim()))
    };
    let attr = |entry: &str, element: &str, name: &str| -> Option<String> {
        let at = entry.find(&format!("<{element} "))?;
        let rest = &entry[at..];
        let rest = &rest[..rest.find('>')?];
        let key = format!("{name}=\"");
        let start = rest.find(&key)? + key.len();
        let end = rest[start..].find('"')? + start;
        Some(unescape(&rest[start..end]))
    };
    xml.split("<entry>")
        .skip(1)
        .filter_map(|entry| {
            let entry = entry.split("</entry>").next()?;
            let id = tag(entry, "yt:videoId")?;
            let link = attr(entry, "link", "href").unwrap_or_default();
            let published = tag(entry, "published")
                .and_then(|p| DateTime::parse_from_rfc3339(&p).ok())
                .map(|p| rfc3339(p.with_timezone(&Utc)));
            Some(Video {
                title: tag(entry, "title").unwrap_or_default(),
                date_exact: published.is_some(),
                published,
                views: attr(entry, "media:statistics", "views").and_then(|v| v.parse().ok()),
                views_exact: true,
                seen: today.to_string(),
                duration_s: None,
                short: link.contains("/shorts/"),
                id,
            })
        })
        .collect()
}

/// A flat listing's entries: rounded views and about-right dates for long videos, only the id
/// and title for shorts.
pub fn parse_listing(json: &str, shorts: bool, today: &str) -> Vec<Video> {
    let Ok(info) = serde_json::from_str::<Value>(json) else {
        return Vec::new();
    };
    info.get("entries")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|e| {
            let id = e.get("id")?.as_str()?.to_string();
            let views = e.get("view_count").and_then(Value::as_u64);
            Some(Video {
                title: e.get("title").and_then(Value::as_str).unwrap_or("").into(),
                published: e
                    .get("timestamp")
                    .and_then(Value::as_i64)
                    .and_then(|t| DateTime::from_timestamp(t, 0))
                    .map(rfc3339),
                date_exact: false,
                // The listing rounds to "16K" from a thousand up.
                views_exact: views.is_some_and(|v| v < 1000),
                views,
                seen: today.to_string(),
                duration_s: e
                    .get("duration")
                    .and_then(Value::as_f64)
                    .map(|d| d.round() as u32),
                short: shorts,
                id,
            })
        })
        .collect()
}

/// One video's full answer, and the channel's subscribers it names.
pub fn parse_video(json: &str, today: &str) -> Option<(Video, Option<u64>)> {
    let info: Value = serde_json::from_str(json).ok()?;
    let id = info.get("id")?.as_str()?.to_string();
    let published = info
        .get("timestamp")
        .and_then(Value::as_i64)
        .and_then(|t| DateTime::from_timestamp(t, 0))
        .map(rfc3339)
        .or_else(|| {
            let day = info.get("upload_date")?.as_str()?;
            let day = chrono::NaiveDate::parse_from_str(day, "%Y%m%d").ok()?;
            Some(rfc3339(day.and_hms_opt(12, 0, 0)?.and_utc()))
        });
    let video = Video {
        title: info
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .into(),
        date_exact: published.is_some(),
        published,
        views: info.get("view_count").and_then(Value::as_u64),
        views_exact: true,
        seen: today.to_string(),
        duration_s: info
            .get("duration")
            .and_then(Value::as_f64)
            .map(|d| d.round() as u32),
        short: true,
        id,
    };
    let subscribers = info.get("channel_follower_count").and_then(Value::as_u64);
    Some((video, subscribers))
}

/// Puts what was read now over what was known: an exact date stays, the newest views win and,
/// read the same day, exact views over rounded ones.
fn merge(into: &mut HashMap<String, Video>, order: &mut Vec<String>, fresh: Video) {
    match into.get_mut(&fresh.id) {
        None => {
            order.push(fresh.id.clone());
            into.insert(fresh.id.clone(), fresh);
        }
        Some(old) => {
            if !fresh.title.is_empty() {
                old.title = fresh.title;
            }
            if fresh.published.is_some() && (fresh.date_exact || !old.date_exact) {
                old.published = fresh.published;
                old.date_exact = fresh.date_exact;
            }
            if fresh.views.is_some()
                && (fresh.seen > old.seen
                    || old.views.is_none()
                    || (fresh.views_exact && !old.views_exact))
            {
                old.views = fresh.views;
                old.views_exact = fresh.views_exact;
                old.seen = fresh.seen;
            }
            old.duration_s = fresh.duration_s.or(old.duration_s);
            old.short |= fresh.short;
        }
    }
}

impl<F: Fetch> ChannelSource for Keyless<F> {
    fn name(&self) -> &'static str {
        "YouTube's public feed and listings"
    }

    fn uploads(
        &self,
        channel: &Channel,
        known: Option<&ChannelSnap>,
        now: DateTime<Utc>,
        stop: &AtomicBool,
    ) -> Result<ChannelSnap, String> {
        let today = now.format("%Y-%m-%d").to_string();
        let mut all: HashMap<String, Video> = HashMap::new();
        let mut order = Vec::new();
        for v in known.map(|k| k.videos.clone()).unwrap_or_default() {
            merge(&mut all, &mut order, v);
        }
        let listing = |tab: &'static str, count: usize| {
            self.fetch.fetch(
                &Ask::Listing {
                    channel: channel.id.clone(),
                    tab,
                    count,
                },
                stop,
            )
        };
        // The long videos' listing is the one that must work; a channel may have no shorts.
        let long = listing("videos", LONG_LISTED)?;
        for v in parse_listing(&long, false, &today) {
            merge(&mut all, &mut order, v);
        }
        let shorts = listing("shorts", SHORTS_LISTED).unwrap_or_default();
        let shorts = parse_listing(&shorts, true, &today);
        let short_ids: Vec<String> = shorts.iter().map(|v| v.id.clone()).collect();
        for v in shorts {
            merge(&mut all, &mut order, v);
        }
        match self.fetch.fetch(&Ask::Feed(channel.id.clone()), stop) {
            Ok(xml) => {
                for v in parse_feed(&xml, &today) {
                    merge(&mut all, &mut order, v);
                }
            }
            Err(e) if e == "Stopped" => return Err(e),
            Err(_) => {} // the listings still gave the long videos
        }
        let mut subscribers = known.and_then(|k| k.subscribers);
        let mut looked = 0;
        for id in &short_ids {
            if looked >= LOOKUPS || self.blocked.load(Ordering::Relaxed) {
                break;
            }
            if stop.load(Ordering::Relaxed) {
                return Err("Stopped".into());
            }
            if all.get(id).is_some_and(|v| v.published.is_some()) {
                continue;
            }
            looked += 1;
            match self.fetch.fetch(&Ask::Video(id.clone()), stop) {
                Ok(json) => {
                    if let Some((v, subs)) = parse_video(&json, &today) {
                        subscribers = subs.or(subscribers);
                        merge(&mut all, &mut order, v);
                    }
                }
                Err(e) if e == "Stopped" => return Err(e),
                Err(e) if e.contains("Sign in") || e.contains("bot") => {
                    self.blocked.store(true, Ordering::Relaxed);
                }
                Err(_) => {}
            }
        }
        let oldest = rfc3339(now - chrono::Duration::days(KEEP_DAYS));
        let mut videos: Vec<Video> = order
            .into_iter()
            .filter_map(|id| all.remove(&id))
            // What the listings gave today stays however old: the medians need the last 30.
            .filter(|v| v.seen == today || v.published.as_ref().is_none_or(|p| *p >= oldest))
            .collect();
        // Newest first; a short with no date yet after the dated ones, in listing order.
        videos.sort_by(|a, b| b.published.cmp(&a.published));
        Ok(ChannelSnap {
            id: channel.id.clone(),
            name: channel.name.clone(),
            subscribers,
            videos,
            problem: None,
        })
    }

    fn resolve(&self, link: &str, stop: &AtomicBool) -> Result<Channel, String> {
        let link = link.trim();
        let page = if let Some(handle) = link.strip_prefix('@') {
            format!("https://www.youtube.com/@{handle}")
        } else if link.starts_with("UC") && !link.contains('/') && link.len() == 24 {
            format!("https://www.youtube.com/channel/{link}")
        } else {
            crate::web_video::check_link(link)?;
            let host = url::Url::parse(link)
                .ok()
                .and_then(|u| u.host_str().map(str::to_lowercase))
                .unwrap_or_default();
            if !host.ends_with("youtube.com") && host != "youtu.be" {
                return Err(
                    "Give a YouTube link: the channel's, its @name or one of its videos".into(),
                );
            }
            let video = host == "youtu.be"
                || link.contains("/watch")
                || link.contains("/shorts/")
                || link.contains("/live/");
            if video {
                let answer = self.fetch.fetch(&Ask::Oembed(link.to_string()), stop)?;
                let about: Value = serde_json::from_str(&answer)
                    .map_err(|_| "YouTube did not say whose video that is".to_string())?;
                about["author_url"]
                    .as_str()
                    .ok_or("YouTube did not say whose video that is")?
                    .to_string()
            } else {
                link.to_string()
            }
        };
        let answer = self.fetch.fetch(&Ask::About(page), stop)?;
        let about: Value = serde_json::from_str(&answer)
            .map_err(|_| "yt-dlp gave no answer about it".to_string())?;
        let text = |key: &str| about.get(key).and_then(Value::as_str).map(str::to_string);
        let id = text("channel_id")
            .filter(|i| i.starts_with("UC"))
            .ok_or("That link has no YouTube channel")?;
        Ok(Channel {
            handle: text("uploader_id")
                .map(|h| h.trim_start_matches('@').to_string())
                .unwrap_or_default(),
            name: text("channel")
                .or(text("uploader"))
                .unwrap_or_else(|| id.clone()),
            id,
            tag: Tag::Peer,
            language: None,
            note: None,
        })
    }
}

/// Reads every channel of `profile`, [`AT_ONCE`] at a time. A channel that fails keeps what was
/// known of it, with the problem said. Stopping returns `Err("Stopped")` and saves nothing.
pub fn refresh(
    source: &dyn ChannelSource,
    profile: &Profile,
    known: Option<&Snapshot>,
    now: DateTime<Utc>,
    progress: &dyn Fn(f64, &str),
    stop: &AtomicBool,
) -> Result<Snapshot, String> {
    let channels = &profile.channels;
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<ChannelSnap>>> = Mutex::new(vec![None; channels.len()]);
    let (tell, heard) = std::sync::mpsc::channel::<String>();
    progress(0.0, &format!("Reading {} channels", channels.len()));
    std::thread::scope(|scope| {
        for _ in 0..AT_ONCE.min(channels.len()) {
            let tell = tell.clone();
            let (next, done, results) = (&next, &done, &results);
            scope.spawn(move || loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= channels.len() || stop.load(Ordering::Relaxed) {
                    break;
                }
                let channel = &channels[i];
                let before = known.and_then(|k| k.channels.iter().find(|c| c.id == channel.id));
                let snap = match source.uploads(channel, before, now, stop) {
                    Ok(snap) => snap,
                    Err(problem) => {
                        let mut kept = before.cloned().unwrap_or_else(|| ChannelSnap {
                            id: channel.id.clone(),
                            name: channel.name.clone(),
                            ..Default::default()
                        });
                        kept.problem = Some(problem);
                        kept
                    }
                };
                results.lock().unwrap_or_else(|e| e.into_inner())[i] = Some(snap);
                done.fetch_add(1, Ordering::SeqCst);
                let _ = tell.send(channel.name.clone());
            });
        }
        drop(tell);
        for name in heard {
            let n = done.load(Ordering::SeqCst);
            progress(
                n as f64 / channels.len().max(1) as f64,
                &format!("Read {name} ({n} of {})", channels.len()),
            );
        }
    });
    if stop.load(Ordering::Relaxed) {
        return Err("Stopped".into());
    }
    let channels = results
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .into_iter()
        .flatten()
        .collect();
    Ok(Snapshot {
        profile: profile.slug.clone(),
        date: now.format("%Y-%m-%d").to_string(),
        taken: rfc3339(now),
        source: source.name().into(),
        channels,
    })
}

/// The keyless source on the web: RSS and oEmbed over HTTP, the rest through yt-dlp.
pub struct Web {
    client: reqwest::blocking::Client,
    ytdlp: std::sync::OnceLock<Result<(PathBuf, Option<PathBuf>), String>>,
}

impl Web {
    pub fn new() -> Result<Web, String> {
        Ok(Web {
            client: reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(20))
                .user_agent("Mozilla/5.0 (AeroEdits research)")
                .build()
                .map_err(|e| e.to_string())?,
            ytdlp: std::sync::OnceLock::new(),
        })
    }

    fn get(&self, url: &str) -> Result<String, String> {
        let answer = self
            .client
            .get(url)
            .send()
            .map_err(|e| format!("Could not reach YouTube: {e}"))?;
        if !answer.status().is_success() {
            return Err(format!("YouTube answered {}", answer.status()));
        }
        answer.text().map_err(|e| e.to_string())
    }

    fn ytdlp(&self, args: &[String], stop: &AtomicBool) -> Result<String, String> {
        let (program, node) = self
            .ytdlp
            .get_or_init(|| {
                crate::web_video::with_ytdlp(&|_, _| {}, |program, node| {
                    Ok((program.to_path_buf(), node.map(|n| n.to_path_buf())))
                })
            })
            .clone()?;
        let mut command = Command::new(&program);
        command.args(["--ignore-config", "--no-warnings", "-J"]);
        if let Some(node) = node {
            command
                .arg("--js-runtimes")
                .arg(format!("node:{}", node.display()));
        }
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        crate::graphics::runtime::hide_window(&mut command);
        let mut child = command
            .spawn_tied()
            .map_err(|e| format!("Could not start yt-dlp: {e}"))?;
        let mut out = child.stdout.take().expect("piped");
        let mut err = child.stderr.take().expect("piped");
        let reading = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = out.read_to_string(&mut text);
            text
        });
        let errors = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = err.read_to_string(&mut text);
            text
        });
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                break status;
            }
            if stop.load(Ordering::Relaxed) || started.elapsed() > YTDLP_TIMEOUT {
                let _ = child.kill();
                let _ = child.wait();
                return Err(if stop.load(Ordering::Relaxed) {
                    "Stopped".into()
                } else {
                    "yt-dlp took too long".into()
                });
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let text = reading.join().unwrap_or_default();
        let errors = errors.join().unwrap_or_default();
        if status.success() {
            Ok(text)
        } else {
            Err(errors
                .lines()
                .rev()
                .find(|l| l.contains("ERROR"))
                .unwrap_or("yt-dlp failed")
                .trim()
                .to_string())
        }
    }
}

impl Fetch for Web {
    fn fetch(&self, ask: &Ask, stop: &AtomicBool) -> Result<String, String> {
        if stop.load(Ordering::Relaxed) {
            return Err("Stopped".into());
        }
        let flat = |url: String, extra: &[&str]| {
            let mut args: Vec<String> = vec!["--flat-playlist".into()];
            args.extend(extra.iter().map(|a| a.to_string()));
            args.push("--".into());
            args.push(url);
            self.ytdlp(&args, stop)
        };
        match ask {
            Ask::Feed(id) => self.get(&format!(
                "https://www.youtube.com/feeds/videos.xml?channel_id={id}"
            )),
            Ask::Oembed(link) => {
                let mut url = url::Url::parse("https://www.youtube.com/oembed").expect("fixed");
                url.query_pairs_mut()
                    .append_pair("format", "json")
                    .append_pair("url", link);
                self.get(url.as_str())
            }
            Ask::Listing {
                channel,
                tab,
                count,
            } => flat(
                format!("https://www.youtube.com/channel/{channel}/{tab}"),
                &[
                    "--playlist-end",
                    &count.to_string(),
                    "--extractor-args",
                    "youtubetab:approximate_date",
                ],
            ),
            Ask::About(page) => flat(page.clone(), &["--playlist-items", "0"]),
            Ask::Video(id) => self.ytdlp(
                &[
                    "--skip-download".into(),
                    "--".into(),
                    format!("https://www.youtube.com/shorts/{id}"),
                ],
                stop,
            ),
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Answers from files saved on 26 Dec 2026 (`src/tracking/fixtures/`), with what was asked.
    pub struct Saved {
        pub answers: HashMap<Ask, Result<String, String>>,
        pub asked: Mutex<Vec<Ask>>,
    }

    impl Fetch for Saved {
        fn fetch(&self, ask: &Ask, _stop: &AtomicBool) -> Result<String, String> {
            self.asked.lock().unwrap().push(ask.clone());
            self.answers
                .get(ask)
                .cloned()
                .unwrap_or_else(|| Err(format!("not saved: {ask:?}")))
        }
    }

    pub const HJ: &str = "UCh37exjsK8dS54bsm3iUxPg";
    pub const AERO: &str = "UCE6Q3MsE_sct7dApmuAszAg";

    pub fn saved() -> Saved {
        let mut answers = HashMap::new();
        for (id, feed, long, shorts) in [
            (
                HJ,
                include_str!("fixtures/hj.xml"),
                include_str!("fixtures/hj.videos.json"),
                include_str!("fixtures/hj.shorts.json"),
            ),
            (
                AERO,
                include_str!("fixtures/aero.xml"),
                include_str!("fixtures/aero.videos.json"),
                include_str!("fixtures/aero.shorts.json"),
            ),
        ] {
            answers.insert(Ask::Feed(id.into()), Ok(feed.to_string()));
            for (tab, count, text) in [
                ("videos", LONG_LISTED, long),
                ("shorts", SHORTS_LISTED, shorts),
            ] {
                answers.insert(
                    Ask::Listing {
                        channel: id.into(),
                        tab,
                        count,
                    },
                    Ok(text.to_string()),
                );
            }
        }
        Saved {
            answers,
            asked: Mutex::new(Vec::new()),
        }
    }

    pub fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-27T00:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    fn channel(id: &str, name: &str) -> Channel {
        Channel {
            id: id.into(),
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn the_feed_gives_exact_views_and_dates_and_tells_shorts() {
        let feed = parse_feed(include_str!("fixtures/aero.xml"), "2026-12-27");
        assert_eq!(feed.len(), 15);
        assert!(feed
            .iter()
            .all(|v| v.views_exact && v.date_exact && v.views.is_some()));
        assert!(feed.iter().any(|v| v.short) && feed.iter().any(|v| !v.short));
        assert!(feed.iter().any(|v| v.title.contains("GTA 6")));
        assert_eq!(
            unescape("Tom &amp; Jerry &#39;s &quot;x&quot; &bogus"),
            "Tom & Jerry 's \"x\" &bogus"
        );
    }

    #[test]
    fn a_channel_is_read_from_its_listings_and_feed() {
        let source = Keyless::new(saved());
        let stop = AtomicBool::new(false);
        let snap = source
            .uploads(&channel(HJ, "HJDoogan"), None, now(), &stop)
            .unwrap();
        let long: Vec<_> = snap.videos.iter().filter(|v| !v.short).collect();
        assert_eq!(long.len(), LONG_LISTED);
        // The feed's latest 15 are exact over the listing's rounded numbers.
        let exact = long
            .iter()
            .filter(|v| v.views_exact && v.date_exact)
            .count();
        assert!(exact >= 14, "{exact} exact");
        let prison = long
            .iter()
            .find(|v| v.title.contains("Breached The Prison"))
            .unwrap();
        assert_eq!(prison.views, Some(5_000_000));
        assert!(!prison.views_exact && prison.duration_s == Some(1499));
        // Shorts are listed; their lookups failed (not saved), so they wait without a date.
        assert!(snap.videos.iter().filter(|v| v.short).count() >= 25);
        let lookups = source
            .fetch
            .asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| matches!(a, Ask::Video(_)))
            .count();
        assert_eq!(lookups, LOOKUPS);
    }

    #[test]
    fn what_was_known_stays_and_a_failed_channel_says_so() {
        let mut fetch = saved();
        fetch.answers.insert(
            Ask::Video("jxttawtSqLM".into()),
            Ok(r#"{"id":"jxttawtSqLM","title":"Jason saying Yeah","view_count":812345,"timestamp":1798300000,"duration":39,"channel_follower_count":2100000}"#.into()),
        );
        let source = Keyless::new(fetch);
        let stop = AtomicBool::new(false);
        let profile = Profile {
            slug: "gta6".into(),
            channels: vec![
                channel(HJ, "HJDoogan"),
                channel("UCnothingsavedhere000000", "Gone"),
            ],
            ..Default::default()
        };
        let first = refresh(&source, &profile, None, now(), &|_, _| {}, &stop).unwrap();
        let hj = &first.channels[0];
        assert_eq!(hj.subscribers, Some(2_100_000));
        let short = hj.videos.iter().find(|v| v.id == "jxttawtSqLM").unwrap();
        assert!(short.short && short.date_exact && short.views == Some(812_345));
        assert!(first.channels[1].problem.is_some());
        // Next day: the short is not looked up again, and keeps its date and views.
        let later = now() + chrono::Duration::days(1);
        let source = Keyless::new(saved());
        let second = refresh(&source, &profile, Some(&first), later, &|_, _| {}, &stop).unwrap();
        let short = second.channels[0]
            .videos
            .iter()
            .find(|v| v.id == "jxttawtSqLM")
            .unwrap();
        assert_eq!(short.views, Some(812_345));
        assert!(!source
            .fetch
            .asked
            .lock()
            .unwrap()
            .contains(&Ask::Video("jxttawtSqLM".into())));
    }

    #[test]
    fn stopping_saves_nothing() {
        let source = Keyless::new(saved());
        let stop = AtomicBool::new(true);
        let profile = Profile {
            slug: "gta6".into(),
            channels: vec![channel(HJ, "HJDoogan")],
            ..Default::default()
        };
        assert_eq!(
            refresh(&source, &profile, None, now(), &|_, _| {}, &stop).unwrap_err(),
            "Stopped"
        );
    }

    #[test]
    fn any_link_finds_its_channel() {
        let mut fetch = saved();
        let about = r#"{"channel_id":"UCh37exjsK8dS54bsm3iUxPg","channel":"HJDoogan","uploader_id":"@HJDoogan"}"#;
        fetch.answers.insert(
            Ask::About("https://www.youtube.com/@HJDoogan".into()),
            Ok(about.into()),
        );
        fetch.answers.insert(
            Ask::Oembed("https://www.youtube.com/watch?v=iqsCwcoySGo".into()),
            Ok(
                r#"{"author_name":"HJDoogan","author_url":"https://www.youtube.com/@HJDoogan"}"#
                    .into(),
            ),
        );
        let source = Keyless::new(fetch);
        let stop = AtomicBool::new(false);
        for link in [
            "@HJDoogan",
            "https://www.youtube.com/@HJDoogan",
            "https://www.youtube.com/watch?v=iqsCwcoySGo",
        ] {
            let found = source.resolve(link, &stop).unwrap();
            assert_eq!(
                (found.id.as_str(), found.handle.as_str()),
                (HJ, "HJDoogan"),
                "{link}"
            );
        }
        assert!(source.resolve("https://vimeo.com/123", &stop).is_err());
    }
}
