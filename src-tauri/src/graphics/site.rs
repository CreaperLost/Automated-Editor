//! A website as B-roll (WEB-1): a public page's picture, taken with the renderer's own browser
//! and no sign-in, with where each line of its text is. The `website` template scrolls it,
//! zooms to the part being talked about and boxes it; when the speaker reads the page aloud,
//! each line lights up as its first word is said. The app finds the part and times the lines
//! from the transcript, so the agent only says which page and which part.
//!
//! The page is fetched once, when it comes in; the graphic renders from its picture, offline
//! like every graphic. The address and the day it was taken are kept beside it ([`FILE`]) and
//! shown in the window's bar.
use super::runtime;
use crate::tied::Tied;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::path::Path;
use std::process::{Command, Stdio};

/// The page's record in the graphic's folder.
pub const FILE: &str = "site.json";
/// The width the page is opened at, in pixels: a laptop's.
pub const WIDTH: u32 = 1280;
/// The most of a page taken, from its top, in pixels.
pub const MOST_HEIGHT: u32 = 6000;
/// The fewest words read in a row that count as reading the page aloud.
pub const FEWEST_READ: usize = 4;
const SCRIPT: &str = include_str!("site.js");
const SCRIPT_FILE: &str = "aeroedits-site.mjs";

/// One line of text on the page, in the picture's pixels.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Line {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// What was taken of a page.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    pub url: String,
    #[serde(default)]
    pub title: String,
    /// The day it was taken, `YYYY-MM-DD`.
    pub taken: String,
    pub width: u32,
    pub height: u32,
    /// Its picture in the graphic's folder.
    pub picture: String,
    pub lines: Vec<Line>,
}

/// A box on the page, in its pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    fn of(line: &Line) -> Self {
        Self {
            x: line.x,
            y: line.y,
            w: line.w,
            h: line.h,
        }
    }

    fn join(self, other: Self) -> Self {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        Self {
            x,
            y,
            w: (self.x + self.w).max(other.x + other.w) - x,
            h: (self.y + self.h).max(other.y + other.h) - y,
        }
    }

    fn text(&self) -> String {
        format!(
            "{} {} {} {}",
            self.x.round(),
            self.y.round(),
            self.w.round(),
            self.h.round()
        )
    }
}

/// `url` if it is a public web address: http or https, a host that is not this computer or a
/// private network's, by its name and by every address the name stands for.
pub fn public_address(url: &str) -> Result<url::Url, String> {
    public_address_by(url, |host| {
        use std::net::ToSocketAddrs;
        // A name that can't be looked up is left to the browser, which says so.
        (host, 80)
            .to_socket_addrs()
            .map(|found| found.map(|a| a.ip()).collect())
            .unwrap_or_default()
    })
}

/// [`public_address`] with the name lookup given.
fn public_address_by(
    url: &str,
    look_up: impl Fn(&str) -> Vec<std::net::IpAddr>,
) -> Result<url::Url, String> {
    let parsed = url::Url::parse(url.trim()).map_err(|_| format!("{url} is not a web address"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!("{url} is not a web page (http or https)"));
    }
    let private = match parsed.host() {
        None => true,
        Some(url::Host::Domain(host)) => {
            let host = host.to_ascii_lowercase();
            host == "localhost"
                || host.ends_with(".local")
                || host.ends_with(".localhost")
                || host.ends_with(".internal")
                || look_up(&host).into_iter().any(private_ip)
        }
        Some(url::Host::Ipv4(ip)) => private_ip(ip.into()),
        Some(url::Host::Ipv6(ip)) => private_ip(ip.into()),
    };
    if private {
        return Err(format!(
            "{url} is not a public page: only pages anyone can open come in"
        ));
    }
    Ok(parsed)
}

/// An address of this computer or a private network: loopback, private, shared (carrier),
/// link-local, unspecified or broadcast; IPv6 unique-local and link-local; an IPv4 address
/// written as IPv6.
pub fn private_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_unspecified()
                || ip.is_broadcast()
                || a == 0
                || (a == 100 && (64..128).contains(&b))
        }
        std::net::IpAddr::V6(ip) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return private_ip(v4.into());
            }
            let first = ip.segments()[0];
            ip.is_loopback()
                || ip.is_unspecified()
                || (first & 0xfe00) == 0xfc00
                || (first & 0xffc0) == 0xfe80
        }
    }
}

/// The address as the window's bar shows it: no `https://`, no `www.`, no ending slash.
pub fn shown_address(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let rest = rest.strip_prefix("www.").unwrap_or(rest);
    let rest = rest.split('#').next().unwrap_or(rest);
    rest.trim_end_matches('/').to_string()
}

/// `YYYY-MM-DD` as the bar says it: "27 Dec 2026".
pub fn shown_date(taken: &str) -> String {
    chrono::NaiveDate::parse_from_str(taken, "%Y-%m-%d")
        .map(|d| d.format("%-d %b %Y").to_string())
        .unwrap_or_else(|_| taken.to_string())
}

/// The page at `url` taken into `dir` as `picture` (a JPEG) with its lines, by the renderer's
/// browser. Takes up to a minute; needs the graphics renderer.
pub fn capture(url: &str, dir: &Path, picture: &str) -> Result<Site, String> {
    let address = public_address(url)?;
    let paths = runtime::paths()?;
    let packages = paths
        .cli
        .parent()
        .and_then(Path::parent)
        .ok_or("No renderer")?
        .join("package.json");
    let work = tempfile::tempdir().map_err(|e| e.to_string())?;
    let script = work.path().join(SCRIPT_FILE);
    std::fs::write(&script, SCRIPT).map_err(|e| e.to_string())?;
    let out = work.path().join("page.jpg");
    let mut command = Command::new(&paths.node);
    command
        .arg(&script)
        .arg(&packages)
        .arg(&paths.chrome)
        .arg(address.as_str())
        .arg(&out)
        .arg(WIDTH.to_string())
        .arg(MOST_HEIGHT.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    runtime::hide_window(&mut command);
    let output = command.output_tied().map_err(|e| e.to_string())?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        let line = said
            .lines()
            .rev()
            .find(|l| l.contains("Error") || l.contains("net::"))
            .or_else(|| said.lines().rev().find(|l| !l.trim().is_empty()))
            .unwrap_or("it did not open");
        return Err(format!(
            "The page {address} could not be taken: {}",
            plain_failure(line)
        ));
    }
    #[derive(Deserialize)]
    struct Seen {
        #[serde(default)]
        title: String,
        width: u32,
        height: u32,
        lines: Vec<Line>,
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let seen: Seen = serde_json::from_str(text.lines().last().unwrap_or_default())
        .map_err(|e| format!("The page's lines could not be read: {e}"))?;
    // A page with no words is not the one asked for (an empty shell, a block that drew
    // nothing): never a white picture as B-roll.
    if seen.lines.is_empty() {
        return Err(format!(
            "The page {address} shows no text, so it was not taken: open it in a browser to see what it shows"
        ));
    }
    let bytes = std::fs::read(&out).map_err(|e| format!("No picture of the page: {e}"))?;
    super::write_file(dir, picture, &bytes)?;
    Ok(Site {
        url: address.to_string(),
        title: seen.title.trim().to_string(),
        taken: chrono::Local::now().format("%Y-%m-%d").to_string(),
        width: seen.width,
        height: seen.height,
        picture: picture.to_string(),
        lines: seen.lines,
    })
}

/// The browser's last error line in plain words: Chrome's codes (`net::ERR_NAME_NOT_RESOLVED
/// at https://…`) say what went wrong; the script's own reasons are kept as they are.
fn plain_failure(line: &str) -> String {
    let line = line.trim();
    let line = line.strip_prefix("Error: ").unwrap_or(line);
    let Some(code) = line
        .split_whitespace()
        .find_map(|w| w.strip_prefix("net::ERR_"))
    else {
        return line.to_string();
    };
    let said = match code {
        "INTERNET_DISCONNECTED" => "this computer is offline",
        "NAME_NOT_RESOLVED" | "NAME_RESOLUTION_FAILED" => "no site has that name (check the address)",
        "CONNECTION_REFUSED" | "CONNECTION_RESET" | "CONNECTION_CLOSED" | "CONNECTION_TIMED_OUT"
        | "TIMED_OUT" | "EMPTY_RESPONSE" | "ADDRESS_UNREACHABLE" => "the site did not answer",
        "PROXY_CONNECTION_FAILED" | "TUNNEL_CONNECTION_FAILED" => {
            "the connection's proxy did not let it through"
        }
        code if code.starts_with("CERT_") || code.starts_with("SSL_") => {
            "its security certificate was refused (a firewall or antivirus that checks web pages can do this)"
        }
        "BLOCKED_BY_CLIENT" | "BLOCKED_BY_ADMINISTRATOR" => "it was blocked on this computer",
        "TOO_MANY_REDIRECTS" => "it sends the browser round in circles",
        _ => return format!("the browser said {}", code.to_lowercase().replace('_', " ")),
    };
    said.to_string()
}

pub fn read(dir: &Path) -> Option<Site> {
    let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
    serde_json::from_str(&text).ok()
}

/// A word as it is compared: lower case letters and digits only.
fn token(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The page's words in order, each with its line.
fn page_tokens(site: &Site) -> Vec<(String, usize)> {
    site.lines
        .iter()
        .enumerate()
        .flat_map(|(n, line)| {
            line.text
                .split_whitespace()
                .map(token)
                .filter(|t| !t.is_empty())
                .map(move |t| (t, n))
        })
        .collect()
}

/// The best run of `said` found in `page` (a local alignment: a word the same scores, one
/// skipped or wrong costs): each said word matched, with the page word it matched.
fn align(said: &[String], page: &[(String, usize)]) -> Vec<(usize, usize)> {
    const SAME: i32 = 2;
    const OFF: i32 = -1;
    let (n, m) = (said.len(), page.len());
    if n == 0 || m == 0 {
        return Vec::new();
    }
    let width = m + 1;
    let mut score = vec![0i32; (n + 1) * width];
    let mut best = (0, 0, 0);
    for i in 1..=n {
        for j in 1..=m {
            let same = said[i - 1] == page[j - 1].0;
            let diagonal = score[(i - 1) * width + j - 1] + if same { SAME } else { OFF };
            let value = diagonal
                .max(score[(i - 1) * width + j] + OFF)
                .max(score[i * width + j - 1] + OFF)
                .max(0);
            score[i * width + j] = value;
            if value > best.0 {
                best = (value, i, j);
            }
        }
    }
    let (mut i, mut j) = (best.1, best.2);
    let mut pairs = Vec::new();
    while i > 0 && j > 0 && score[i * width + j] > 0 {
        let here = score[i * width + j];
        let same = said[i - 1] == page[j - 1].0;
        if same && here == score[(i - 1) * width + j - 1] + SAME {
            pairs.push((i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if here == score[(i - 1) * width + j - 1] + OFF {
            i -= 1;
            j -= 1;
        } else if here == score[(i - 1) * width + j] + OFF {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    pairs.reverse();
    pairs
}

/// The lines read aloud by `words` (time, text; times from the graphic's start): each line
/// with the time its first word read is said, in order. None when fewer than [`FEWEST_READ`]
/// words match the page.
pub fn read_aloud(site: &Site, words: &[(u64, String)]) -> Vec<(usize, u64)> {
    let said: Vec<(u64, String)> = words
        .iter()
        .map(|(at, w)| (*at, token(w)))
        .filter(|(_, t)| !t.is_empty())
        .collect();
    let tokens: Vec<String> = said.iter().map(|(_, t)| t.clone()).collect();
    let page = page_tokens(site);
    let pairs = align(&tokens, &page);
    if pairs.len() < FEWEST_READ {
        return Vec::new();
    }
    let mut out: Vec<(usize, u64)> = Vec::new();
    for (s, p) in pairs {
        let line = page[p].1;
        if out.last().is_none_or(|(l, _)| *l != line) && !out.iter().any(|(l, _)| *l == line) {
            out.push((line, said[s].0));
        }
    }
    out
}

/// Where `words` are on the page: the lines from the first to the last word found. None when
/// fewer than half of them are there.
pub fn find(site: &Site, words: &str) -> Option<Rect> {
    let wanted: Vec<String> = words
        .split_whitespace()
        .map(token)
        .filter(|t| !t.is_empty())
        .collect();
    let page = page_tokens(site);
    let pairs = align(&wanted, &page);
    if wanted.is_empty() || pairs.len() * 2 < wanted.len() {
        return None;
    }
    let first = page[pairs.first()?.1].1;
    let last = page[pairs.last()?.1].1;
    site.lines[first..=last]
        .iter()
        .map(Rect::of)
        .reduce(Rect::join)
}

/// The website graphic's values for `site`: its picture, address, date, the part to box
/// (`focus`, words on the page; else the lines read) and the lines read aloud in `words` (times
/// from the graphic's start) with when each lights up. Says what it found in `notes`.
pub fn values(
    site: &Site,
    focus: Option<&str>,
    words: &[(u64, String)],
    notes: &mut Vec<String>,
) -> Result<Map<String, Value>, String> {
    let read = read_aloud(site, words);
    let boxed = match focus.map(str::trim).filter(|f| !f.is_empty()) {
        Some(focus) => Some(find(site, focus).ok_or_else(|| {
            format!(
                "\"{focus}\" is not on the page {} (its words are as the page writes them)",
                shown_address(&site.url)
            )
        })?),
        None => read
            .iter()
            .map(|(line, _)| Rect::of(&site.lines[*line]))
            .reduce(Rect::join),
    };
    let seconds = |us: u64| (us as f64 / 10_000.0).round() / 100.0;
    let lines: Vec<String> = read
        .iter()
        .map(|(line, at)| format!("{} {}", seconds(*at), Rect::of(&site.lines[*line]).text()))
        .collect();
    if read.is_empty() {
        notes.push("No line of the page is read aloud here: none lights up.".into());
    } else {
        notes.push(format!(
            "{} read aloud {} up, the first at {} s.",
            if read.len() == 1 {
                "1 line".to_string()
            } else {
                format!("{} lines", read.len())
            },
            if read.len() == 1 { "lights" } else { "light" },
            seconds(read[0].1)
        ));
    }
    match (&boxed, focus) {
        (Some(_), Some(focus)) => notes.push(format!("Boxed: \"{}\".", focus.trim())),
        (Some(_), None) => notes.push("Boxed: the lines read.".into()),
        (None, _) => notes.push(
            "Nothing boxed: it scrolls down the top of the page (`focus` boxes a part).".into(),
        ),
    }
    // The camera goes to the part a moment before the first line is read, else at 1 s.
    let cue = read
        .first()
        .map_or(1.0, |(_, at)| (seconds(*at) - 0.6).max(0.4));
    Ok(Map::from_iter([
        ("picture".to_string(), json!(site.picture)),
        ("address".to_string(), json!(shown_address(&site.url))),
        ("taken".to_string(), json!(shown_date(&site.taken))),
        (
            "focus".to_string(),
            json!(boxed.map(|r| r.text()).unwrap_or_default()),
        ),
        ("lines".to_string(), json!(lines.join(";"))),
        ("cue".to_string(), json!(cue)),
        ("pageWidth".to_string(), json!(site.width)),
        ("pageHeight".to_string(), json!(site.height)),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site {
        let line = |text: &str, y: f32| Line {
            text: text.into(),
            x: 100.0,
            y,
            w: 600.0,
            h: 24.0,
        };
        Site {
            url: "https://www.example.com/pricing/".into(),
            title: "Pricing".into(),
            taken: "2026-12-27".into(),
            width: WIDTH,
            height: 2000,
            picture: "images/site-example-com.jpg".into(),
            lines: vec![
                line("Pricing", 80.0),
                line("The free plan gives you three projects", 400.0),
                line("and one gigabyte of storage. Pro costs", 430.0),
                line("$12 a month, billed every year.", 460.0),
                line("Contact sales", 1500.0),
            ],
        }
    }

    fn said(words: &str, from_us: u64) -> Vec<(u64, String)> {
        words
            .split_whitespace()
            .enumerate()
            .map(|(n, w)| (from_us + n as u64 * 300_000, w.to_string()))
            .collect()
    }

    #[test]
    fn each_line_lights_when_its_first_word_is_said() {
        // "So it says" is not on the page; "the free plan" starts line 1 at 0.9 s.
        let words = said(
            "so it says the free plan gives you three projects and one gigabyte of storage pro costs twelve dollars a month",
            0,
        );
        let read = read_aloud(&site(), &words);
        assert_eq!(read.iter().map(|r| r.0).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!(read[0].1, 900_000);
        // "and" is the 11th word said.
        assert_eq!(read[1].1, 10 * 300_000);
        // "twelve dollars" is not "$12": line 3 lights at "a", the first word matching it.
        assert_eq!(read[2].1, 19 * 300_000);
    }

    #[test]
    fn talking_about_a_page_is_not_reading_it() {
        let words = said("this page has a plan for you", 0);
        assert!(read_aloud(&site(), &words).is_empty());
    }

    #[test]
    fn a_part_is_found_by_its_words_and_spans_its_lines() {
        let found = find(&site(), "one gigabyte of storage. Pro costs $12").unwrap();
        assert_eq!((found.y, found.h), (430.0, 54.0));
        assert!(find(&site(), "enterprise discount codes").is_none());
    }

    #[test]
    fn the_values_box_the_read_lines_and_keep_the_address_and_date() {
        let words = said("the free plan gives you three projects", 2_000_000);
        let mut notes = Vec::new();
        let values = values(&site(), None, &words, &mut notes).unwrap();
        assert_eq!(values["address"], "example.com/pricing");
        assert_eq!(values["taken"], "27 Dec 2026");
        assert_eq!(values["focus"], "100 400 600 24");
        assert_eq!(values["lines"], "2 100 400 600 24");
        assert_eq!(values["cue"], 1.4);
        assert!(notes[0].starts_with("1 line read aloud"), "{notes:?}");
        let error = super::values(&site(), Some("no such words"), &words, &mut notes);
        assert!(error.unwrap_err().contains("is not on the page"));
    }

    #[test]
    fn only_public_pages_come_in() {
        // Names looked up as a fake resolver says, so the test needs no network.
        let look_up = |host: &str| -> Vec<std::net::IpAddr> {
            match host {
                "example.com" => vec!["93.184.215.14".parse().unwrap()],
                "home.example.net" => vec!["8.8.8.8".parse().unwrap(), "10.0.0.1".parse().unwrap()],
                "me.example.org" => vec!["::1".parse().unwrap()],
                _ => Vec::new(),
            }
        };
        assert!(public_address_by("https://example.com/a", look_up).is_ok());
        // A name that can't be looked up is left to the browser.
        assert!(public_address_by("https://unknown.example/", look_up).is_ok());
        assert!(public_address_by("http://[2606:4700::1111]/", look_up).is_ok());
        for refused in [
            "file:///etc/passwd",
            "http://localhost:3000",
            "http://192.168.1.4/admin",
            "http://127.0.0.1/",
            "http://2130706433/",
            "http://0.0.0.0/",
            "http://100.100.1.1/",
            "http://169.254.169.254/latest",
            "http://[::ffff:192.168.1.1]/",
            "http://[fd12:3456::1]/",
            "http://[fe80::1]/",
            "http://router.internal/",
            "https://home.example.net/",
            "https://me.example.org/",
            "not an address",
        ] {
            assert!(public_address_by(refused, look_up).is_err(), "{refused}");
        }
    }

    /// A real page taken by the renderer's browser: `AEROEDITS_GRAPHICS_RUNTIME` set,
    /// `SITE_URL` the page, `SITE_OUT` a folder that keeps the picture and its lines.
    #[test]
    fn a_failed_load_is_said_in_plain_words() {
        assert_eq!(
            plain_failure("Error: net::ERR_NAME_NOT_RESOLVED at https://aeroedits-test.invalid/"),
            "no site has that name (check the address)"
        );
        assert!(
            plain_failure("Error: net::ERR_CERT_AUTHORITY_INVALID at https://x.com/")
                .starts_with("its security certificate was refused")
        );
        assert_eq!(
            plain_failure("Error: net::ERR_INTERNET_DISCONNECTED at https://x.com/"),
            "this computer is offline"
        );
        assert_eq!(
            plain_failure("Error: net::ERR_QUIC_PROTOCOL_ERROR at https://x.com/"),
            "the browser said quic protocol error"
        );
        // The script's own reasons stay as written.
        assert_eq!(
            plain_failure("  Error: the site answered 404 Not Found"),
            "the site answered 404 Not Found"
        );
    }

    /// A page that does not open is refused, never taken as Chrome's error page (30 Dec: a
    /// certificate the browser refused gave a white picture and "not on the page").
    /// `AEROEDITS_GRAPHICS_RUNTIME=<dir> cargo test --lib a_page_that_does_not_open -- --ignored`
    #[test]
    #[ignore]
    fn a_page_that_does_not_open_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let error = capture("https://aeroedits-test.invalid/", dir.path(), "page.jpg").unwrap_err();
        // "no site has that name"; behind a proxy (the cloud), "the connection's proxy…".
        assert!(error.contains("could not be taken: "), "{error}");
        assert!(!error.contains("net::"), "{error}");
        assert!(!dir.path().join("page.jpg").exists());
    }

    #[test]
    #[ignore]
    fn a_real_page_is_taken() {
        let url = std::env::var("SITE_URL").unwrap_or("https://example.com/".into());
        let out = std::path::PathBuf::from(std::env::var("SITE_OUT").unwrap_or("/tmp/site".into()));
        let site = capture(&url, &out, "images/page.jpg").unwrap();
        std::fs::write(out.join(FILE), serde_json::to_vec_pretty(&site).unwrap()).unwrap();
        println!(
            "{} lines, {}x{}: {}",
            site.lines.len(),
            site.width,
            site.height,
            site.title
        );
        assert!(!site.lines.is_empty());
        assert!(out.join("images/page.jpg").is_file());
    }

    /// WEB-1's "done when": a real page in a website graphic, a few of its lines read aloud,
    /// passes the graphics gate (16:9, 9:16, a short's split) and draws each line lit at its
    /// word. `SITE_URL`, `SITE_OUT` (keeps the gate's sheet and stills), `SITE_FROM` (the line
    /// the reading starts at, default 20) and the renderer as above.
    #[test]
    #[ignore]
    fn a_real_page_passes_the_gate() {
        use std::sync::atomic::AtomicBool;
        let url = std::env::var("SITE_URL").unwrap_or("https://example.com/".into());
        let out = std::path::PathBuf::from(std::env::var("SITE_OUT").unwrap_or("/tmp/site".into()));
        let from: usize = std::env::var("SITE_FROM")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(20);
        std::fs::create_dir_all(&out).unwrap();
        let root = tempfile::tempdir().unwrap();
        let asset = super::super::create(root.path(), "website", None, &Map::new()).unwrap();
        let dir = super::super::folder(root.path(), &asset.id);
        let site = capture(&url, &dir, "images/site.jpg").unwrap();
        // Three lines read, a word every 0.3 s from 2 s, after "so here it says".
        let mut words = said("so here it says", 1_000_000);
        let read: Vec<&str> = site.lines[from..]
            .iter()
            .take(3)
            .flat_map(|l| l.text.split_whitespace())
            .collect();
        words.extend(said(&read.join(" "), 2_200_000));
        let mut notes = Vec::new();
        let values = values(&site, None, &words, &mut notes).unwrap();
        println!("{notes:?}\n{}", values["lines"]);
        let mut source = super::super::read_source(&dir).unwrap();
        source.variables.extend(values.clone());
        super::super::write_source(&dir, &source).unwrap();
        let cancel = AtomicBool::new(false);
        let cache = super::super::cache_folder(root.path(), &asset.id);
        let report = super::super::gate::run(&dir, &cache, &cancel, &mut |_, _| {}).unwrap();
        println!("{}", report.lines().join("\n"));
        std::fs::copy(report.sheet.as_deref().unwrap(), out.join("gate.png")).unwrap();
        let times: Vec<f64> =
            std::iter::once(0.3)
                .chain(
                    values["lines"].as_str().unwrap().split(';').map(|l| {
                        l.split_whitespace().next().unwrap().parse::<f64>().unwrap() + 0.2
                    }),
                )
                .chain(std::iter::once(7.5))
                .collect();
        for (w, h) in [(1920, 1080), (1080, 1920)] {
            let spec = super::super::render::Spec::new(root.path(), &asset, (w, h), 8_000_000);
            let stills = super::super::render::stills(&spec, &times, &cancel).unwrap();
            for (n, png) in stills.iter().enumerate() {
                std::fs::write(out.join(format!("{w}x{h}-{n}-{:.1}s.png", times[n])), png).unwrap();
            }
        }
        assert!(report.passed, "the website graphic fails the gate");
    }
}
