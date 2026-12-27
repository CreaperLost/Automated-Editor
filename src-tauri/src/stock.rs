//! Stock footage and photos for B-roll from several free sites (FTG-6, MEM-3): Pexels and
//! Pixabay with the user's own free keys, and NASA, which needs none. One search asks every
//! connected site and gives one list, best fit first, each clip once. The agent sees previews
//! only; it proposes the ones it wants as a batch, and nothing is downloaded until the user
//! accepts it in the Agent panel. Each file is then saved in the project's `media/stock/`
//! folder and imported with its licence and where it came from.
//!
//! Keys live in the system keychain (`PEXELS_API_KEY`, `PIXABAY_API_KEY` override them), never
//! in a project. A site without a key, or one that fails, is left out and said; the others
//! still answer. Every API answer is kept for 24 hours (Pixabay asks for that), so the same
//! search again costs nothing.
use crate::sequence::{Licence, LicenceKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const PEXELS_API: &str = "https://api.pexels.com";
pub const PIXABAY_API: &str = "https://pixabay.com/api";
pub const NASA_API: &str = "https://images-api.nasa.gov";
pub const PEXELS_KEY: crate::secrets::KeySpec = crate::secrets::KeySpec {
    env: "PEXELS_API_KEY",
    name: "pexels-api-key",
};
pub const PIXABAY_KEY: crate::secrets::KeySpec = crate::secrets::KeySpec {
    env: "PIXABAY_API_KEY",
    name: "pixabay-api-key",
};
/// The project folder stock files are saved in.
pub const DIR: &str = "media/stock";
/// Results shown unless told otherwise, and at most.
pub const LIMIT_DEFAULT: usize = 8;
pub const LIMIT_MAX: usize = 20;
/// How long an API answer is kept and used again.
pub const CACHE_HOURS: u64 = 24;
/// The largest side a downloaded video is chosen at, when the site has one that size or smaller.
const VIDEO_MAX_SIDE: u32 = 1920;
/// A file larger than this is refused.
const MAX_FILE_BYTES: u64 = 1 << 30;

/// A site stock comes from.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    #[default]
    Pexels,
    Pixabay,
    Nasa,
}

impl Source {
    pub const ALL: [Source; 3] = [Source::Pexels, Source::Pixabay, Source::Nasa];

    /// Its name, as the user reads it beside each result.
    pub fn name(self) -> &'static str {
        match self {
            Source::Pexels => "Pexels",
            Source::Pixabay => "Pixabay",
            Source::Nasa => "NASA",
        }
    }

    /// The start of its ids: `pexels`, `pixabay`, `nasa`.
    fn prefix(self) -> &'static str {
        match self {
            Source::Pexels => "pexels",
            Source::Pixabay => "pixabay",
            Source::Nasa => "nasa",
        }
    }

    /// The key it needs, if any.
    pub fn key(self) -> Option<crate::secrets::KeySpec> {
        match self {
            Source::Pexels => Some(PEXELS_KEY),
            Source::Pixabay => Some(PIXABAY_KEY),
            Source::Nasa => None,
        }
    }

    /// Where the user makes a free key.
    pub fn keys_url(self) -> &'static str {
        match self {
            Source::Pexels => "https://www.pexels.com/api/",
            Source::Pixabay => "https://pixabay.com/api/docs/",
            Source::Nasa => "https://images.nasa.gov/",
        }
    }

    /// Its licence page.
    pub fn licence_url(self) -> &'static str {
        match self {
            Source::Pexels => "https://www.pexels.com/license/",
            Source::Pixabay => "https://pixabay.com/service/license-summary/",
            Source::Nasa => "https://www.nasa.gov/nasa-brand-center/images-and-media/",
        }
    }

    /// Its licence in a line, for the proposal the user accepts.
    pub fn licence_line(self) -> String {
        let terms = match self {
            Source::Pexels | Source::Pixabay => "free to use, no credit needed",
            Source::Nasa => {
                "free to use; name NASA as the source (in the description) and never suggest \
                 NASA backs the video"
            }
        };
        format!("{} licence ({}): {terms}.", self.name(), self.licence_url())
    }

    /// The site an API address belongs to.
    fn of_api(url: &str) -> Option<Source> {
        if url.starts_with(PEXELS_API) {
            Some(Source::Pexels)
        } else if url.starts_with(PIXABAY_API) {
            Some(Source::Pixabay)
        } else if url.starts_with(NASA_API) || url.starts_with("https://images-assets.nasa.gov/") {
            Some(Source::Nasa)
        } else {
            None
        }
    }

    /// The site a file's address belongs to: files come from the sites' own servers only.
    fn of_file(url: &str) -> Option<Source> {
        if !url.starts_with("https://") {
            return None;
        }
        let host = url_host(url);
        let under = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
        if under("pexels.com") {
            Some(Source::Pexels)
        } else if under("pixabay.com") {
            Some(Source::Pixabay)
        } else if host == "images-assets.nasa.gov" {
            Some(Source::Nasa)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub enum StockKind {
    #[default]
    Video,
    Photo,
}

impl StockKind {
    fn word(self) -> &'static str {
        match self {
            StockKind::Video => "video",
            StockKind::Photo => "photo",
        }
    }
}

/// One result: what the agent sees and what is downloaded once accepted.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StockItem {
    /// `<site>-video-<n>` or `<site>-photo-<n>`: `pexels-video-12`, `pixabay-photo-7`,
    /// `nasa-video-KSC-2023...`.
    pub id: String,
    pub source: Source,
    pub kind: StockKind,
    pub width: u32,
    pub height: u32,
    /// Seconds, for a video.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<u32>,
    pub author: String,
    pub page_url: String,
    pub preview_url: String,
    /// Empty in search results that are looked up again before downloading (NASA videos).
    pub file_url: String,
    /// What it shows: its title, alt text or tags, else the words of its page's address.
    pub about: String,
}

impl StockItem {
    /// landscape, portrait or square.
    pub fn shape(&self) -> &'static str {
        shape(self.width, self.height)
    }

    /// A line for the agent and the user: site, length, shape and size, who made it, what it
    /// shows.
    pub fn line(&self) -> String {
        let length = self
            .duration_s
            .map(|s| format!("{s} s, "))
            .unwrap_or_default();
        let credit = if self.licence().kind.needs_no_credit() {
            ""
        } else {
            " (credit NASA)"
        };
        format!(
            "{}: {}{credit}, {length}{} {}×{}, by {}: {}",
            self.id,
            self.source.name(),
            self.shape(),
            self.width,
            self.height,
            self.author,
            self.about
        )
    }

    /// Its licence, as the imported media keeps it.
    pub fn licence(&self) -> Licence {
        let (kind, name) = match self.source {
            Source::Pexels => (LicenceKind::NoCredit, "Pexels licence"),
            Source::Pixabay => (LicenceKind::NoCredit, "Pixabay Content License"),
            Source::Nasa => (LicenceKind::CreditRequired, "NASA media: credit NASA"),
        };
        Licence {
            kind,
            source: Some(format!(
                "{name} ({}), by {}: {}",
                self.source.licence_url(),
                self.author,
                self.page_url
            )),
        }
    }

    /// Its file name in [`DIR`].
    pub fn file_name(&self) -> String {
        let ext = match self.kind {
            StockKind::Video => "mp4",
            StockKind::Photo => {
                let path = self.file_url.split('?').next().unwrap_or_default();
                if path.to_ascii_lowercase().ends_with(".png") {
                    "png"
                } else {
                    "jpg"
                }
            }
        };
        format!("{}.{ext}", self.id)
    }
}

fn shape(width: u32, height: u32) -> &'static str {
    let (w, h) = (width as f64, height as f64);
    if w > h * 1.1 {
        "landscape"
    } else if h > w * 1.1 {
        "portrait"
    } else {
        "square"
    }
}

/// What reaches the sites; tests answer from fixtures.
pub trait Fetch: Sync {
    /// An API answer, as JSON.
    fn json(&self, url: &str) -> Result<Value, String>;
    /// A file's bytes saved at `to`.
    fn save(&self, url: &str, to: &Path) -> Result<u64, String>;
    /// A preview picture's bytes.
    fn preview(&self, url: &str) -> Result<Vec<u8>, String>;
    /// The sites it can ask, and a line for each it can't (no key).
    fn sources(&self) -> (Vec<Source>, Vec<String>) {
        (Source::ALL.to_vec(), Vec::new())
    }
}

pub struct Web {
    client: reqwest::blocking::Client,
    pexels: Option<String>,
    pixabay: Option<String>,
    /// Where API answers are kept for [`CACHE_HOURS`]; none in tests.
    cache: Option<PathBuf>,
}

impl Web {
    pub fn new(
        pexels: Option<String>,
        pixabay: Option<String>,
        cache: Option<PathBuf>,
    ) -> Result<Self, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(600))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            client,
            pexels,
            pixabay,
            cache,
        })
    }

    /// The keys in the keychain (or their environment variables), answers kept in the app's
    /// settings folder.
    pub fn from_keychain() -> Result<Self, String> {
        let config = crate::transcript::settings::config_dir();
        let key = |spec| crate::secrets::get(&config, spec).map(|(k, _)| k);
        Self::new(
            key(PEXELS_KEY),
            key(PIXABAY_KEY),
            Some(config.join("stock-cache")),
        )
    }

    fn key(&self, source: Source) -> Option<&str> {
        match source {
            Source::Pexels => self.pexels.as_deref(),
            Source::Pixabay => self.pixabay.as_deref(),
            Source::Nasa => None,
        }
    }

    fn get(&self, source: Source, url: &str) -> Result<Value, String> {
        let name = source.name();
        let request = match source {
            Source::Pexels => self.client.get(url).header(
                "Authorization",
                self.key(source).ok_or_else(|| no_key(source))?,
            ),
            Source::Pixabay => self.client.get(format!(
                "{url}&key={}",
                encode(self.key(source).ok_or_else(|| no_key(source))?)
            )),
            Source::Nasa => self.client.get(url),
        };
        let response = request.send().map_err(|e| format!("{name}: {e}"))?;
        let status = response.status().as_u16();
        if (status == 401 || status == 403) && source.key().is_some() {
            return Err(format!(
                "{name} refused the key: check it in Settings → Accounts"
            ));
        }
        if status == 429 {
            return Err(format!("{name}'s limit is reached: try again later"));
        }
        if !response.status().is_success() {
            let body = response.text().unwrap_or_default();
            if source == Source::Pixabay && body.to_lowercase().contains("api key") {
                return Err(format!(
                    "{name} refused the key: check it in Settings → Accounts"
                ));
            }
            return Err(format!("{name} answered {status}"));
        }
        response.json().map_err(|e| format!("{name}: {e}"))
    }
}

fn no_key(source: Source) -> String {
    format!(
        "No {} key: the user adds theirs (free, from {}) in Settings → Accounts",
        source.name(),
        source.keys_url()
    )
}

impl Fetch for Web {
    fn json(&self, url: &str) -> Result<Value, String> {
        let source = Source::of_api(url).ok_or_else(|| format!("Not a stock site: {url}"))?;
        if let Some(kept) = self.cache.as_deref().and_then(|dir| cache::read(dir, url)) {
            return Ok(kept);
        }
        let answer = self.get(source, url)?;
        if let Some(dir) = &self.cache {
            cache::write(dir, url, &answer);
        }
        Ok(answer)
    }

    fn preview(&self, url: &str) -> Result<Vec<u8>, String> {
        let source = Source::of_file(url).ok_or_else(|| format!("Not a stock file: {url}"))?;
        let name = source.name();
        let response = self
            .client
            .get(url)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("{name}: {e}"))?;
        Ok(response
            .bytes()
            .map_err(|e| format!("{name}: {e}"))?
            .to_vec())
    }

    fn save(&self, url: &str, to: &Path) -> Result<u64, String> {
        let source = Source::of_file(url).ok_or_else(|| format!("Not a stock file: {url}"))?;
        let name = source.name();
        let mut response = self
            .client
            .get(url)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("{name}: {e} (search again for a fresh link)"))?;
        if response
            .content_length()
            .is_some_and(|n| n > MAX_FILE_BYTES)
        {
            return Err("That file is over 1 GB".into());
        }
        let mut file = std::fs::File::create(to).map_err(|e| format!("{}: {e}", to.display()))?;
        response
            .copy_to(&mut file)
            .map_err(|e| format!("{name}: {e}"))
    }

    fn sources(&self) -> (Vec<Source>, Vec<String>) {
        let mut on = Vec::new();
        let mut off = Vec::new();
        for source in Source::ALL {
            if source.key().is_none() || self.key(source).is_some() {
                on.push(source);
            } else {
                off.push(format!(
                    "{}: not searched, no key (free from {}; add it in Settings → Accounts).",
                    source.name(),
                    source.keys_url()
                ));
            }
        }
        (on, off)
    }
}

/// API answers kept on disk for [`CACHE_HOURS`], by the address asked (never the key).
mod cache {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::time::SystemTime;

    fn file(dir: &Path, url: &str) -> PathBuf {
        let hash = format!("{:x}", Sha256::digest(url.as_bytes()));
        dir.join(format!("{}.json", &hash[..32]))
    }

    fn fresh(path: &Path) -> bool {
        std::fs::metadata(path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| SystemTime::now().duration_since(t).ok())
            .is_some_and(|age| age < Duration::from_secs(CACHE_HOURS * 3600))
    }

    pub fn read(dir: &Path, url: &str) -> Option<Value> {
        let path = file(dir, url);
        if !fresh(&path) {
            return None;
        }
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    /// Keeps `answer` and drops answers older than a day.
    pub fn write(dir: &Path, url: &str, answer: &Value) {
        if std::fs::create_dir_all(dir).is_err() {
            return;
        }
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                if !fresh(&entry.path()) {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
        let _ = std::fs::write(file(dir, url), answer.to_string());
    }
}

fn url_host(url: &str) -> &str {
    url.split("://")
        .nth(1)
        .and_then(|rest| rest.split(['/', '?', ':']).next())
        .unwrap_or_default()
}

/// The words of a page address: `.../video/aerial-view-of-a-harbour-123/` → "aerial view of a
/// harbour".
fn words_of_page(url: &str) -> String {
    let slug = url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or_default();
    slug.split('-')
        .filter(|w| !w.chars().all(|c| c.is_ascii_digit()))
        .collect::<Vec<_>>()
        .join(" ")
}

fn number(v: &Value) -> u32 {
    v.as_u64().unwrap_or(0).min(u32::MAX as u64) as u32
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            b' ' => "+".into(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Greek words are searched as Greek where the site can.
fn greek(text: &str) -> bool {
    text.chars()
        .any(|c| ('\u{0370}'..='\u{03FF}').contains(&c) || ('\u{1F00}'..='\u{1FFF}').contains(&c))
}

// ---- Pexels ----

fn pexels_video(v: &Value) -> Option<StockItem> {
    let files: Vec<&Value> = v["video_files"]
        .as_array()?
        .iter()
        .filter(|f| f["file_type"].as_str() == Some("video/mp4") && f["link"].is_string())
        .collect();
    let side = |f: &Value| number(&f["width"]).max(number(&f["height"]));
    // The largest up to 1920, else the smallest.
    let file = files
        .iter()
        .filter(|f| side(f) <= VIDEO_MAX_SIDE)
        .max_by_key(|f| side(f))
        .or_else(|| files.iter().min_by_key(|f| side(f)))?;
    let page = v["url"].as_str().unwrap_or_default().to_string();
    Some(StockItem {
        id: format!("pexels-video-{}", v["id"].as_u64()?),
        source: Source::Pexels,
        kind: StockKind::Video,
        width: number(&file["width"]),
        height: number(&file["height"]),
        duration_s: v["duration"].as_u64().map(|d| d as u32),
        author: v["user"]["name"].as_str().unwrap_or("unknown").to_string(),
        about: words_of_page(&page),
        page_url: page,
        preview_url: v["image"].as_str().unwrap_or_default().to_string(),
        file_url: file["link"].as_str()?.to_string(),
    })
}

fn pexels_photo(v: &Value) -> Option<StockItem> {
    let page = v["url"].as_str().unwrap_or_default().to_string();
    let alt = v["alt"].as_str().unwrap_or_default().trim().to_string();
    Some(StockItem {
        id: format!("pexels-photo-{}", v["id"].as_u64()?),
        source: Source::Pexels,
        kind: StockKind::Photo,
        width: number(&v["width"]),
        height: number(&v["height"]),
        duration_s: None,
        author: v["photographer"].as_str().unwrap_or("unknown").to_string(),
        about: if alt.is_empty() {
            words_of_page(&page)
        } else {
            alt
        },
        page_url: page,
        preview_url: v["src"]["medium"].as_str().unwrap_or_default().to_string(),
        file_url: v["src"]["large2x"]
            .as_str()
            .or(v["src"]["original"].as_str())?
            .to_string(),
    })
}

fn pexels_search(
    fetch: &dyn Fetch,
    query: &str,
    kind: StockKind,
    orientation: Option<&str>,
    limit: usize,
) -> Result<Vec<StockItem>, String> {
    let mut url = match kind {
        StockKind::Video => format!("{PEXELS_API}/videos/search"),
        StockKind::Photo => format!("{PEXELS_API}/v1/search"),
    };
    url.push_str(&format!("?query={}&per_page={limit}", encode(query)));
    if let Some(o) = orientation {
        url.push_str(&format!("&orientation={o}"));
    }
    if greek(query) {
        url.push_str("&locale=el-GR");
    }
    let answer = fetch.json(&url)?;
    let (list, parse): (&str, fn(&Value) -> Option<StockItem>) = match kind {
        StockKind::Video => ("videos", pexels_video),
        StockKind::Photo => ("photos", pexels_photo),
    };
    Ok(answer[list]
        .as_array()
        .map(|a| a.iter().filter_map(parse).collect())
        .unwrap_or_default())
}

// ---- Pixabay ----

fn pixabay_video(v: &Value) -> Option<StockItem> {
    let sizes = ["large", "medium", "small", "tiny"];
    let files: Vec<&Value> = sizes
        .iter()
        .map(|s| &v["videos"][*s])
        .filter(|f| f["url"].as_str().is_some_and(|u| !u.is_empty()) && number(&f["width"]) > 0)
        .collect();
    let side = |f: &Value| number(&f["width"]).max(number(&f["height"]));
    let file = files
        .iter()
        .filter(|f| side(f) <= VIDEO_MAX_SIDE)
        .max_by_key(|f| side(f))
        .or_else(|| files.iter().min_by_key(|f| side(f)))?;
    let preview = file["thumbnail"]
        .as_str()
        .filter(|u| !u.is_empty())
        .or(v["videos"]["small"]["thumbnail"].as_str())
        .unwrap_or_default();
    Some(StockItem {
        id: format!("pixabay-video-{}", v["id"].as_u64()?),
        source: Source::Pixabay,
        kind: StockKind::Video,
        width: number(&file["width"]),
        height: number(&file["height"]),
        duration_s: v["duration"].as_u64().map(|d| d as u32),
        author: v["user"].as_str().unwrap_or("unknown").to_string(),
        about: v["tags"].as_str().unwrap_or_default().to_string(),
        page_url: v["pageURL"].as_str().unwrap_or_default().to_string(),
        preview_url: preview.to_string(),
        file_url: file["url"].as_str()?.to_string(),
    })
}

fn pixabay_photo(v: &Value) -> Option<StockItem> {
    // `largeImageURL` is the largest the free key gets: at most 1280 on its long side.
    let (w, h) = (number(&v["imageWidth"]), number(&v["imageHeight"]));
    let scale = (1280.0 / w.max(h).max(1) as f64).min(1.0);
    Some(StockItem {
        id: format!("pixabay-photo-{}", v["id"].as_u64()?),
        source: Source::Pixabay,
        kind: StockKind::Photo,
        width: (w as f64 * scale).round() as u32,
        height: (h as f64 * scale).round() as u32,
        duration_s: None,
        author: v["user"].as_str().unwrap_or("unknown").to_string(),
        about: v["tags"].as_str().unwrap_or_default().to_string(),
        page_url: v["pageURL"].as_str().unwrap_or_default().to_string(),
        preview_url: v["webformatURL"].as_str().unwrap_or_default().to_string(),
        file_url: v["largeImageURL"].as_str()?.to_string(),
    })
}

fn pixabay_url(kind: StockKind) -> String {
    match kind {
        StockKind::Video => format!("{PIXABAY_API}/videos/?safesearch=true"),
        StockKind::Photo => format!("{PIXABAY_API}/?image_type=photo&safesearch=true"),
    }
}

fn pixabay_search(
    fetch: &dyn Fetch,
    query: &str,
    kind: StockKind,
    orientation: Option<&str>,
    limit: usize,
) -> Result<Vec<StockItem>, String> {
    // Videos can't be asked for by shape: more are asked for and the rest left out.
    let ask = if orientation.is_some() && kind == StockKind::Video {
        limit * 3
    } else {
        limit
    };
    let mut url = format!(
        "{}&q={}&per_page={}",
        pixabay_url(kind),
        encode(query),
        ask.clamp(3, 60)
    );
    if kind == StockKind::Photo {
        match orientation {
            Some("landscape") => url.push_str("&orientation=horizontal"),
            Some("portrait") => url.push_str("&orientation=vertical"),
            _ => {}
        }
    }
    if greek(query) {
        url.push_str("&lang=el");
    }
    let answer = fetch.json(&url)?;
    let parse = match kind {
        StockKind::Video => pixabay_video,
        StockKind::Photo => pixabay_photo,
    };
    Ok(answer["hits"]
        .as_array()
        .map(|a| a.iter().filter_map(parse).collect())
        .unwrap_or_default())
}

// ---- NASA ----

/// NASA ids are letters, digits, `_`, `-` and `.`; anything else is refused before it goes in
/// an address.
fn nasa_id_ok(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 200
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn nasa_folder(kind: StockKind, id: &str) -> String {
    let folder = match kind {
        StockKind::Video => "video",
        StockKind::Photo => "image",
    };
    format!("https://images-assets.nasa.gov/{folder}/{id}")
}

/// A length such as `0:00:52`, `52.3 s` or `12`.
fn nasa_seconds(v: &Value) -> Option<u32> {
    if let Some(n) = v.as_f64() {
        return Some(n.round() as u32);
    }
    let text = v.as_str()?.trim();
    if let Some(s) = text.strip_suffix('s') {
        return s.trim().parse::<f64>().ok().map(|n| n.round() as u32);
    }
    let mut total = 0.0;
    for part in text.split(':') {
        total = total * 60.0 + part.trim().parse::<f64>().ok()?;
    }
    Some(total.round() as u32)
}

/// Who owns it, when its file says someone other than NASA does (`© 2024 Rocket Lab`).
fn nasa_owner(metadata: &Value) -> Option<String> {
    let map = metadata.as_object()?;
    for (key, value) in map {
        let key = key.to_ascii_lowercase();
        // A colour profile's own copyright (`ICC_Profile:ProfileCopyright`) is not the file's.
        if key.starts_with("icc") || key.contains("profile") {
            continue;
        }
        if !(key.ends_with(":copyright")
            || key.ends_with(":rights")
            || key.ends_with(":copyrightnotice"))
        {
            continue;
        }
        let text = match value {
            Value::String(s) => s.clone(),
            Value::Array(a) => a
                .iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            Value::Object(o) => o
                .values()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join(", "),
            _ => continue,
        };
        let lower = text.to_lowercase();
        if text.trim().is_empty()
            || lower.contains("nasa")
            || lower.contains("public domain")
            || lower.contains("jpl")
        {
            continue;
        }
        return Some(
            text.trim()
                .trim_start_matches('©')
                .trim_start_matches("(c)")
                .trim()
                .to_string(),
        );
    }
    None
}

/// What NASA's metadata says of a file: its size and length, or who else owns it.
enum NasaFile {
    Free {
        width: u32,
        height: u32,
        duration_s: Option<u32>,
    },
    Owned(String),
}

fn nasa_file(fetch: &dyn Fetch, kind: StockKind, id: &str) -> Result<NasaFile, String> {
    let metadata = fetch.json(&format!("{}/metadata.json", nasa_folder(kind, id)))?;
    if let Some(owner) = nasa_owner(&metadata) {
        return Ok(NasaFile::Owned(owner));
    }
    let pick = |names: &[&str]| names.iter().map(|n| number(&metadata[*n])).find(|n| *n > 0);
    Ok(NasaFile::Free {
        width: pick(&[
            "QuickTime:ImageWidth",
            "QuickTime:SourceImageWidth",
            "File:ImageWidth",
            "EXIF:ImageWidth",
            "EXIF:ExifImageWidth",
        ])
        .unwrap_or(0),
        height: pick(&[
            "QuickTime:ImageHeight",
            "QuickTime:SourceImageHeight",
            "File:ImageHeight",
            "EXIF:ImageHeight",
            "EXIF:ExifImageHeight",
        ])
        .unwrap_or(0),
        duration_s: ["QuickTime:Duration", "QuickTime:MediaDuration"]
            .iter()
            .find_map(|n| nasa_seconds(&metadata[*n])),
    })
}

/// The longest description shown for a result.
const ABOUT_MAX: usize = 140;

/// One search result's fields, before its metadata is read; `Err` names the company that
/// made it.
fn nasa_hit(v: &Value, kind: StockKind) -> Option<Result<StockItem, String>> {
    let data = &v["data"][0];
    let id = data["nasa_id"].as_str()?;
    if !nasa_id_ok(id) {
        return None;
    }
    let links = v["links"].as_array().cloned().unwrap_or_default();
    let link = |rel: &str| {
        links
            .iter()
            .find(|l| l["rel"].as_str() == Some(rel))
            .cloned()
    };
    let preview = link("preview")
        .and_then(|l| l["href"].as_str().map(str::to_string))
        .unwrap_or_default()
        .replace("http://", "https://");
    // The original when its size is given, else the largest copy that says its size.
    let canonical = link("canonical")
        .filter(|l| number(&l["width"]) > 0)
        .or_else(|| {
            // A video's copies are pictures of it: their size isn't the video's.
            links
                .iter()
                .filter(|_| kind == StockKind::Photo)
                .filter(|l| l["rel"].as_str() == Some("alternate") && l["href"].is_string())
                .max_by_key(|l| number(&l["width"]))
                .filter(|l| number(&l["width"]) > 0 && number(&l["height"]) > 0)
                .cloned()
        });
    let mut keywords: Vec<String> = data["keywords"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|k| k.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    keywords.retain(|k| !k.eq_ignore_ascii_case("nasa"));
    let title = data["title"].as_str().unwrap_or_default().trim();
    let mut about = if keywords.is_empty() {
        title.to_string()
    } else {
        format!("{title} ({})", keywords.join(", "))
    };
    if about.chars().count() > ABOUT_MAX {
        about = about.chars().take(ABOUT_MAX - 1).collect::<String>() + "…";
    }
    let maker = data["photographer"]
        .as_str()
        .or(data["secondary_creator"].as_str())
        .map(str::trim)
        .filter(|a| !a.is_empty());
    // A maker that is also what the file is about is a company filming its own work (a
    // Rocket Lab launch): theirs, not NASA's.
    if let Some(maker) = maker.filter(|m| !m.to_lowercase().contains("nasa")) {
        if keywords.iter().any(|k| same_name(k, maker)) {
            return Some(Err(maker.to_string()));
        }
    }
    let author = maker
        .map(|a| format!("NASA, {a}"))
        .unwrap_or_else(|| "NASA".into());
    Some(Ok(StockItem {
        id: format!("nasa-{}-{id}", kind.word()),
        source: Source::Nasa,
        kind,
        width: canonical.as_ref().map(|l| number(&l["width"])).unwrap_or(0),
        height: canonical
            .as_ref()
            .map(|l| number(&l["height"]))
            .unwrap_or(0),
        duration_s: None,
        author,
        about,
        page_url: format!("https://images.nasa.gov/details/{id}"),
        preview_url: preview,
        file_url: match kind {
            StockKind::Photo => canonical
                .and_then(|l| l["href"].as_str().map(str::to_string))
                .unwrap_or_default()
                .replace("http://", "https://"),
            StockKind::Video => String::new(),
        },
    }))
}

fn nasa_number(item: &StockItem) -> &str {
    item.id
        .split_once(&format!("nasa-{}-", item.kind.word()))
        .map(|(_, id)| id)
        .unwrap_or_default()
}

/// Reads a hit's metadata into it; `Err` names who else owns it.
fn nasa_complete(fetch: &dyn Fetch, item: &mut StockItem) -> Result<Result<(), String>, String> {
    match nasa_file(fetch, item.kind, nasa_number(item))? {
        NasaFile::Owned(owner) => Ok(Err(owner)),
        NasaFile::Free {
            width,
            height,
            duration_s,
        } => {
            if width > 0 && height > 0 {
                (item.width, item.height) = (width, height);
            }
            item.duration_s = duration_s.or(item.duration_s);
            Ok(Ok(()))
        }
    }
}

/// A NASA video's file: the original up to 1920 on its long side, else the large copy.
fn nasa_video_file(fetch: &dyn Fetch, item: &StockItem) -> Result<String, String> {
    let id = nasa_number(item);
    let files = fetch.json(&format!(
        "{}/collection.json",
        nasa_folder(StockKind::Video, id)
    ))?;
    let files: Vec<String> = files
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| f.as_str().map(|s| s.replace("http://", "https://")))
                .collect()
        })
        .unwrap_or_default();
    let named = |suffix: &str| files.iter().find(|f| f.ends_with(suffix)).cloned();
    let small_enough = item.width.max(item.height) <= VIDEO_MAX_SIDE && item.width > 0;
    let order: &[&str] = if small_enough {
        &["~orig.mp4", "~large.mp4", "~medium.mp4"]
    } else {
        &["~large.mp4", "~orig.mp4", "~medium.mp4"]
    };
    order
        .iter()
        .find_map(|s| named(s))
        .ok_or_else(|| format!("NASA has no MP4 file for {}", item.id))
}

/// NASA's hits: only files NASA's metadata doesn't name another owner for. `left_out` gets
/// the owners of the ones left out.
fn nasa_search(
    fetch: &dyn Fetch,
    query: &str,
    kind: StockKind,
    orientation: Option<&str>,
    limit: usize,
    left_out: &mut Vec<String>,
) -> Result<Vec<StockItem>, String> {
    let url = format!(
        "{NASA_API}/search?q={}&media_type={}&page_size={}",
        encode(query),
        match kind {
            StockKind::Video => "video",
            StockKind::Photo => "image",
        },
        (limit * 2).clamp(4, 40)
    );
    let answer = fetch.json(&url)?;
    let mut hits = Vec::new();
    for hit in answer["collection"]["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| nasa_hit(v, kind))
    {
        match hit {
            Ok(item) => hits.push(item),
            Err(owner) => left_out.push(owner),
        }
    }
    let mut out = Vec::new();
    // Each needs its metadata read: only the first ones that can be shown.
    for mut item in hits.into_iter().take(limit + 4) {
        if out.len() >= limit {
            break;
        }
        match nasa_complete(fetch, &mut item) {
            Ok(Ok(())) => {}
            Ok(Err(owner)) => {
                left_out.push(owner);
                continue;
            }
            Err(_) => continue,
        }
        if item.width == 0 || orientation.is_some_and(|o| o != item.shape()) {
            continue;
        }
        out.push(item);
    }
    Ok(out)
}

// ---- One search over every site ----

/// One result and its preview picture, when it could be read.
pub struct Hit {
    pub item: StockItem,
    pub preview: Option<image::DynamicImage>,
    /// How well its words fit the search, 0 to 1.
    pub fit: f64,
}

/// What a search across the sites found: best fit first, each clip once, and a line for
/// each site that was left out or failed.
pub struct Found {
    pub hits: Vec<Hit>,
    pub notes: Vec<String>,
}

/// Words that say nothing about a picture.
const STOP_WORDS: [&str; 24] = [
    "a", "an", "the", "of", "at", "in", "on", "and", "or", "with", "to", "for", "from", "by", "is",
    "are", "its", "it", "into", "over", "under", "up", "down", "out",
];

/// A text's words, lower case, without stop words, plural `s` dropped.
fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 2 && !STOP_WORDS.contains(&w.as_str()))
        .map(|w| {
            if w.len() > 3 && w.ends_with('s') && !w.ends_with("ss") {
                w[..w.len() - 1].to_string()
            } else {
                w
            }
        })
        .collect()
}

/// The share of the search's words its description has (a word or its start, from 4 letters).
fn fit(query: &[String], about: &str) -> f64 {
    if query.is_empty() {
        return 0.0;
    }
    let have = words(about);
    let found = query
        .iter()
        .filter(|q| {
            have.iter().any(|w| {
                w == *q
                    || (q.chars().count() >= 4 && w.starts_with(q.as_str()))
                    || (w.chars().count() >= 4 && q.starts_with(w.as_str()))
            })
        })
        .count();
    found as f64 / query.len() as f64
}

/// A 64-bit difference hash of a picture: near pictures differ in few bits.
fn picture_hash(picture: &image::DynamicImage) -> u64 {
    let small = picture
        .resize_exact(9, 8, image::imageops::Triangle)
        .to_luma8();
    let mut hash = 0u64;
    for y in 0..8 {
        for x in 0..8 {
            hash <<= 1;
            if small.get_pixel(x, y)[0] > small.get_pixel(x + 1, y)[0] {
                hash |= 1;
            }
        }
    }
    hash
}

fn same_name(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    let (a, b) = (norm(a), norm(b));
    !a.is_empty() && a != "unknown" && a == b
}

/// The same clip, as two sites (or one twice) have it: same shape and length, and the same
/// maker or nearly the same picture.
fn same_clip(a: &Hit, b: &Hit, hashes: (Option<u64>, Option<u64>)) -> bool {
    if a.item.id == b.item.id {
        return true;
    }
    if a.item.kind != b.item.kind || a.item.shape() != b.item.shape() {
        return false;
    }
    let length_alike = match (a.item.duration_s, b.item.duration_s) {
        (Some(x), Some(y)) => x.abs_diff(y) <= 1,
        (None, None) => true,
        _ => false,
    };
    if !length_alike {
        return false;
    }
    let near = match hashes {
        (Some(x), Some(y)) => (x ^ y).count_ones() <= 10,
        _ => false,
    };
    near || (a.item.source != b.item.source && same_name(&a.item.author, &b.item.author))
}

/// Asks every site in `sources` for `query` at once and gives one list: best fit first, each
/// clip once, at most `limit`. A site that fails is left out and said in `notes`.
pub fn search(
    fetch: &dyn Fetch,
    sources: &[Source],
    query: &str,
    kind: StockKind,
    orientation: Option<&str>,
    limit: usize,
) -> Result<Found, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("Give `stock`: words for what it shows".into());
    }
    if let Some(o) = orientation {
        if !["landscape", "portrait", "square"].contains(&o) {
            return Err("`orientation` is landscape, portrait or square".into());
        }
    }
    let limit = limit.clamp(1, LIMIT_MAX);
    let wanted = words(query);
    let wanted = &wanted;
    type Answer = (Source, Result<Vec<Hit>, String>, Vec<String>);
    let answers: Vec<Answer> = std::thread::scope(|scope| {
        let jobs: Vec<_> = sources
            .iter()
            .map(|&source| {
                scope.spawn(move || {
                    let mut left_out = Vec::new();
                    let found = match source {
                        Source::Pexels => pexels_search(fetch, query, kind, orientation, limit),
                        Source::Pixabay => pixabay_search(fetch, query, kind, orientation, limit),
                        Source::Nasa => {
                            nasa_search(fetch, query, kind, orientation, limit, &mut left_out)
                        }
                    };
                    let hits = found.map(|items| {
                        items
                            .into_iter()
                            .filter(|i| orientation.is_none_or(|o| o == i.shape()))
                            .take(limit)
                            .map(|item| Hit {
                                preview: fetch
                                    .preview(&item.preview_url)
                                    .ok()
                                    .and_then(|b| image::load_from_memory(&b).ok()),
                                fit: fit(wanted, &item.about),
                                item,
                            })
                            .collect()
                    });
                    (source, hits, left_out)
                })
            })
            .collect();
        jobs.into_iter()
            .zip(sources)
            .map(|(job, &source)| {
                job.join()
                    .unwrap_or_else(|_| (source, Err("stopped".into()), Vec::new()))
            })
            .collect()
    });
    let mut notes = Vec::new();
    let mut scored: Vec<(f64, Source, usize, Hit)> = Vec::new();
    for (source, hits, left_out) in answers {
        match hits {
            Ok(hits) => {
                let mut shown = 0;
                for (rank, hit) in hits.into_iter().enumerate() {
                    // NASA is for space: only where its title and keywords fit the search.
                    if source == Source::Nasa && hit.fit < 0.5 {
                        continue;
                    }
                    let mut score = hit.fit - 0.04 * rank as f64;
                    if hit.item.width.max(hit.item.height) < 1280 {
                        score -= 0.15;
                    }
                    let about = hit.item.about.to_lowercase();
                    if about.contains("b-roll") || about.contains("broll") {
                        score += 0.1;
                    }
                    if hit.item.duration_s.is_some_and(|d| d < 2) {
                        score -= 0.1;
                    }
                    scored.push((score, source, rank, hit));
                    shown += 1;
                }
                if shown == 0 {
                    notes.push(format!("{}: nothing that fits.", source.name()));
                }
            }
            Err(error) => notes.push(format!("{error}; the other sites were searched.")),
        }
        if !left_out.is_empty() {
            let mut owners = left_out;
            owners.sort();
            owners.dedup();
            notes.push(format!(
                "{}: left out what others own ({}).",
                source.name(),
                owners.join(", ")
            ));
        }
    }
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut hits: Vec<Hit> = Vec::new();
    let mut hashes: Vec<Option<u64>> = Vec::new();
    let mut twice = 0;
    for (_, _, _, hit) in scored {
        let hash = hit.preview.as_ref().map(picture_hash);
        if hits
            .iter()
            .zip(&hashes)
            .any(|(kept, h)| same_clip(kept, &hit, (*h, hash)))
        {
            twice += 1;
            continue;
        }
        if hits.len() < limit {
            hits.push(hit);
            hashes.push(hash);
        }
    }
    if twice > 0 {
        notes.push(format!(
            "{twice} left out: the same clip as one listed (on another site or twice)."
        ));
    }
    Ok(Found { hits, notes })
}

/// One item by its id (`pexels-video-<n>`, `pixabay-photo-<n>`, `nasa-video-<id>`, ...),
/// looked up again so its file's address is fresh.
pub fn item(fetch: &dyn Fetch, id: &str) -> Result<StockItem, String> {
    let bad = || {
        format!(
            "{id} is not a stock id such as pexels-video-123, pixabay-photo-45 or \
             nasa-video-<id>"
        )
    };
    let (source, rest) = Source::ALL
        .iter()
        .find_map(|s| {
            id.strip_prefix(s.prefix())
                .and_then(|r| r.strip_prefix('-'))
                .map(|r| (*s, r))
        })
        .ok_or_else(bad)?;
    let (kind, n) = if let Some(n) = rest.strip_prefix("video-") {
        (StockKind::Video, n)
    } else if let Some(n) = rest.strip_prefix("photo-") {
        (StockKind::Photo, n)
    } else {
        return Err(bad());
    };
    let missing = || format!("{} has no file for {id}", source.name());
    match source {
        Source::Pexels => {
            let n: u64 = n.parse().map_err(|_| bad())?;
            match kind {
                StockKind::Video => {
                    pexels_video(&fetch.json(&format!("{PEXELS_API}/videos/videos/{n}"))?)
                }
                StockKind::Photo => {
                    pexels_photo(&fetch.json(&format!("{PEXELS_API}/v1/photos/{n}"))?)
                }
            }
            .ok_or_else(missing)
        }
        Source::Pixabay => {
            let n: u64 = n.parse().map_err(|_| bad())?;
            let answer = fetch.json(&format!("{}&id={n}", pixabay_url(kind)))?;
            let hit = &answer["hits"][0];
            match kind {
                StockKind::Video => pixabay_video(hit),
                StockKind::Photo => pixabay_photo(hit),
            }
            .ok_or_else(missing)
        }
        Source::Nasa => {
            if !nasa_id_ok(n) {
                return Err(bad());
            }
            let answer = fetch.json(&format!("{NASA_API}/search?nasa_id={}", encode(n)))?;
            let mut found = answer["collection"]["items"]
                .as_array()
                .and_then(|a| a.iter().find_map(|v| nasa_hit(v, kind)))
                .ok_or_else(missing)?
                .map_err(|owner| {
                    format!("{id} is {owner}'s, not NASA's: it can't be used freely")
                })?;
            if found.id != id {
                return Err(missing());
            }
            if let Err(owner) = nasa_complete(fetch, &mut found)? {
                return Err(format!(
                    "{id} is owned by {owner}, not NASA: it can't be used freely"
                ));
            }
            if kind == StockKind::Video {
                found.file_url = nasa_video_file(fetch, &found)?;
            }
            if found.file_url.is_empty() {
                return Err(missing());
            }
            Ok(found)
        }
    }
}

/// Saves `item` in `root`'s [`DIR`] (once: a file already there is kept) and says where.
pub fn download(fetch: &dyn Fetch, root: &Path, item: &StockItem) -> Result<PathBuf, String> {
    let dir = crate::project::reader::safe_path(root, DIR)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let to = dir.join(item.file_name());
    if std::fs::metadata(&to).is_ok_and(|m| m.len() > 0) {
        return Ok(to);
    }
    let part = dir.join(format!("{}.part", item.file_name()));
    let saved = fetch.save(&item.file_url, &part).and_then(|bytes| {
        if bytes == 0 {
            return Err(format!(
                "{} sent an empty file for {}",
                item.source.name(),
                item.id
            ));
        }
        std::fs::rename(&part, &to).map_err(|e| e.to_string())
    });
    if let Err(error) = saved {
        let _ = std::fs::remove_file(&part);
        return Err(error);
    }
    Ok(to)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use parking_lot::Mutex;
    use serde_json::json;

    /// Answers like Pexels, Pixabay and NASA from fixtures, and remembers what was asked.
    #[derive(Default)]
    pub struct Fake {
        pub asked: Mutex<Vec<String>>,
        /// Bytes each saved file gets.
        pub file: Vec<u8>,
        /// Sites that answer with an error.
        pub down: Vec<Source>,
    }

    pub fn video_json(id: u64) -> Value {
        json!({
            "id": id, "width": 3840, "height": 2160, "duration": 12,
            "url": format!("https://www.pexels.com/video/aerial-view-of-a-harbour-{id}/"),
            "image": format!("https://images.pexels.com/videos/{id}/pictures/preview-0.jpg"),
            "user": { "name": "Ana Lee", "url": "https://www.pexels.com/@ana" },
            "video_files": [
                { "id": 1, "quality": "uhd", "file_type": "video/mp4", "width": 3840,
                  "height": 2160, "link": format!("https://videos.pexels.com/{id}-uhd.mp4") },
                { "id": 2, "quality": "hd", "file_type": "video/mp4", "width": 1920,
                  "height": 1080, "link": format!("https://videos.pexels.com/{id}-hd.mp4") },
                { "id": 3, "quality": "sd", "file_type": "video/mp4", "width": 640,
                  "height": 360, "link": format!("https://videos.pexels.com/{id}-sd.mp4") }
            ]
        })
    }

    fn pixabay_json(id: u64, tags: &str, user: &str, duration: u64) -> Value {
        let file = |size: &str, w: u32, h: u32| {
            json!({
                "url": format!("https://cdn.pixabay.com/video/{id}_{size}.mp4"),
                "width": w, "height": h, "size": 1000,
                "thumbnail": format!("https://cdn.pixabay.com/video/{id}_{size}.jpg")
            })
        };
        json!({
            "id": id, "pageURL": format!("https://pixabay.com/videos/id-{id}/"),
            "tags": tags, "duration": duration, "user": user,
            "videos": {
                "large": file("large", 3840, 2160), "medium": file("medium", 1920, 1080),
                "small": file("small", 1280, 720), "tiny": file("tiny", 960, 540)
            }
        })
    }

    fn nasa_json(id: &str, title: &str) -> Value {
        json!({
            "href": format!("https://images-assets.nasa.gov/video/{id}/collection.json"),
            "data": [{ "nasa_id": id, "title": title, "media_type": "video",
                       "keywords": ["Rocket", "NASA"], "center": "KSC" }],
            "links": [{ "href": format!("https://images-assets.nasa.gov/video/{id}/{id}~thumb.jpg"),
                        "rel": "preview", "render": "image" }]
        })
    }

    /// A launch SpaceX filmed of its own rocket.
    fn company_json() -> Value {
        let mut own = nasa_json("SX-4", "Dusk launch at the harbour");
        own["data"][0]["photographer"] = json!("SpaceX");
        own["data"][0]["keywords"] = json!(["SpaceX", "launch"]);
        own
    }

    /// A preview: one colour for each picture, so different clips differ.
    fn jpeg(seed: u8) -> Vec<u8> {
        let picture = image::RgbImage::from_fn(64, 36, |x, y| {
            let v = ((x as u32 * seed as u32 + y as u32 * 7) % 255) as u8;
            image::Rgb([v, 255 - v, seed])
        });
        let mut out = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut out)
            .encode_image(&picture)
            .unwrap();
        out
    }

    impl Fetch for Fake {
        fn json(&self, url: &str) -> Result<Value, String> {
            self.asked.lock().push(url.to_string());
            let source = Source::of_api(url).ok_or("not a stock site")?;
            if self.down.contains(&source) {
                return Err(format!("{} answered 503", source.name()));
            }
            if url.contains("/videos/search") {
                return Ok(json!({ "videos": [video_json(11), video_json(12)] }));
            }
            if let Some(id) = url.split("/videos/videos/").nth(1) {
                return Ok(video_json(id.parse().unwrap()));
            }
            if url.contains("/v1/search") {
                return Ok(json!({ "photos": [{
                    "id": 7, "width": 4000, "height": 3000, "alt": "A red kettle on a stove",
                    "url": "https://www.pexels.com/photo/red-kettle-7/",
                    "photographer": "Sam K",
                    "src": { "medium": "https://images.pexels.com/photos/7/m.jpeg",
                             "large2x": "https://images.pexels.com/photos/7/l.jpeg" }
                }] }));
            }
            if url.starts_with(PIXABAY_API) && url.contains("/videos/") {
                if let Some(id) = url.split("&id=").nth(1) {
                    let id: u64 = id.parse().unwrap();
                    return Ok(json!({ "hits": [pixabay_json(id, "harbour, boats", "Bo", 9)] }));
                }
                return Ok(json!({ "hits": [
                    // The same clip as pexels-video-11, uploaded by the same maker.
                    pixabay_json(21, "harbour, aerial, boats", "Ana Lee", 12),
                    pixabay_json(22, "harbour, dusk, boats, sea", "Bo", 9),
                    pixabay_json(23, "cat, sofa", "Cy", 7),
                ] }));
            }
            if url.contains("images-api.nasa.gov/search") {
                if url.contains("nasa_id=KSC-1") {
                    return Ok(
                        json!({ "collection": { "items": [nasa_json("KSC-1", "Rocket launch at dusk")] } }),
                    );
                }
                return Ok(json!({ "collection": { "items": [
                    nasa_json("KSC-1", "Rocket launch at dusk"),
                    nasa_json("RL-2", "Rocket launch over a harbour"),
                    nasa_json("ISS-3", "Space station tour"),
                    company_json(),
                ] } }));
            }
            if url.ends_with("/metadata.json") {
                let owned = url.contains("/RL-2/");
                let mut m = json!({
                    "QuickTime:ImageWidth": 1920, "QuickTime:ImageHeight": 1080,
                    "QuickTime:Duration": "0:00:52",
                    "ICC_Profile:ProfileCopyright": "Copyright (c) 1998 Hewlett-Packard Company"
                });
                if owned {
                    m["QuickTime:Copyright"] = json!("© 2024 Rocket Lab");
                }
                return Ok(m);
            }
            if url.ends_with("/collection.json") {
                let base = url
                    .trim_end_matches("/collection.json")
                    .replace("https", "http");
                let id = base.rsplit('/').next().unwrap();
                return Ok(json!([
                    format!("{base}/{id}~orig.mp4"),
                    format!("{base}/{id}~large.mp4"),
                    format!("{base}/metadata.json")
                ]));
            }
            Err(format!("unexpected {url}"))
        }

        fn preview(&self, url: &str) -> Result<Vec<u8>, String> {
            self.asked.lock().push(url.to_string());
            // pexels-video-11 and pixabay-video-21 are the same clip: the same picture.
            let seed = if url.contains("/11/") || url.contains("/21_") {
                3
            } else {
                (url.len() % 200) as u8 + 20
            };
            Ok(jpeg(seed))
        }

        fn save(&self, url: &str, to: &Path) -> Result<u64, String> {
            self.asked.lock().push(url.to_string());
            std::fs::write(to, &self.file).map_err(|e| e.to_string())?;
            Ok(self.file.len() as u64)
        }
    }

    #[test]
    fn pexels_results_are_read_with_the_hd_file_and_their_licence() {
        let fake = Fake::default();
        let found = pexels_search(
            &fake,
            "harbour at dusk",
            StockKind::Video,
            Some("landscape"),
            3,
        )
        .unwrap();
        assert_eq!(found.len(), 2);
        let first = &found[0];
        assert_eq!(first.id, "pexels-video-11");
        assert_eq!((first.width, first.height), (1920, 1080));
        assert_eq!(first.file_url, "https://videos.pexels.com/11-hd.mp4");
        assert_eq!(first.about, "aerial view of a harbour");
        assert_eq!(
            first.line(),
            "pexels-video-11: Pexels, 12 s, landscape 1920×1080, by Ana Lee: aerial view of a \
             harbour"
        );
        assert!(first.licence().kind.needs_no_credit());
        assert!(first
            .licence()
            .source
            .unwrap()
            .contains("by Ana Lee: https://www.pexels.com/video/"));
        assert_eq!(
            fake.asked.lock()[0],
            "https://api.pexels.com/videos/search?query=harbour+at+dusk&per_page=3&orientation=landscape"
        );
        let photos = pexels_search(&fake, "kettle", StockKind::Photo, None, 8).unwrap();
        assert_eq!(photos[0].about, "A red kettle on a stove");
        assert_eq!(photos[0].file_name(), "pexels-photo-7.jpg");
        assert!(search(&fake, &Source::ALL, "x", StockKind::Video, Some("wide"), 3).is_err());
        assert!(item(&fake, "shutterstock-1").is_err());
        assert!(item(&fake, "pexels-video-x").is_err());
        assert_eq!(
            Source::of_file("https://videos.pexels.com/1.mp4"),
            Some(Source::Pexels)
        );
        assert_eq!(Source::of_file("https://evilpexels.com/1.mp4"), None);
        assert_eq!(Source::of_file("http://videos.pexels.com/1.mp4"), None);
        assert_eq!(
            Source::of_file("https://cdn.pixabay.com/video/1.mp4"),
            Some(Source::Pixabay)
        );
        assert_eq!(
            Source::of_file("https://images-assets.nasa.gov/video/a/a~orig.mp4"),
            Some(Source::Nasa)
        );
        assert_eq!(Source::of_file("https://nasa.gov.evil.com/a.mp4"), None);
        assert_eq!(
            item(&fake, "pexels-video-12").unwrap().id,
            "pexels-video-12"
        );
        let greek = pexels_search(&fake, "λιμάνι", StockKind::Video, None, 3).unwrap();
        assert_eq!(greek.len(), 2);
        assert!(fake.asked.lock().last().unwrap().ends_with("&locale=el-GR"));
    }

    #[test]
    fn one_search_asks_every_site_and_lists_each_clip_once_best_fit_first() {
        let fake = Fake::default();
        let found = search(
            &fake,
            &Source::ALL,
            "harbour at dusk",
            StockKind::Video,
            None,
            8,
        )
        .unwrap();
        let ids: Vec<&str> = found.hits.iter().map(|h| h.item.id.as_str()).collect();
        // pixabay-video-22 says both words; the Pexels pair says "harbour" only. Pixabay's 21
        // is the same clip as pexels-video-11 (same maker, length, shape and picture) and the
        // cat doesn't fit. NASA's launch at dusk fits half; its Rocket Lab one is owned by
        // Rocket Lab, and the space station doesn't fit.
        assert_eq!(
            ids,
            [
                "pixabay-video-22",
                "pexels-video-11",
                "nasa-video-KSC-1",
                "pexels-video-12",
                "pixabay-video-23"
            ],
            "{:?}",
            found.notes
        );
        assert!(found
            .notes
            .iter()
            .any(|n| n.contains("NASA: left out what others own (2024 Rocket Lab, SpaceX)")));
        assert!(found
            .notes
            .iter()
            .any(|n| n.starts_with("1 left out: the same clip")));
        let nasa = &found.hits[2].item;
        assert_eq!(nasa.duration_s, Some(52));
        assert!(nasa
            .line()
            .contains("NASA (credit NASA), 52 s, landscape 1920×1080"));
        assert_eq!(nasa.licence().kind, LicenceKind::CreditRequired);
        let pixabay = &found.hits[0].item;
        assert_eq!(
            pixabay.file_url,
            "https://cdn.pixabay.com/video/22_medium.mp4"
        );
        assert_eq!(
            pixabay.preview_url,
            "https://cdn.pixabay.com/video/22_medium.jpg"
        );
        assert!(pixabay
            .licence()
            .source
            .unwrap()
            .starts_with("Pixabay Content License"));
        assert!(found.hits.iter().all(|h| h.preview.is_some()));

        // One site down and one without a key: the others still answer, and both are said.
        let down = Fake {
            down: vec![Source::Pixabay],
            ..Fake::default()
        };
        let found = search(
            &down,
            &[Source::Pexels, Source::Pixabay],
            "harbour",
            StockKind::Video,
            Some("landscape"),
            8,
        )
        .unwrap();
        assert_eq!(found.hits.len(), 2);
        assert!(found
            .notes
            .iter()
            .any(|n| n == "Pixabay answered 503; the other sites were searched."));
        let web = Web::new(None, Some("k".into()), None).unwrap();
        let (on, off) = web.sources();
        assert_eq!(on, [Source::Pixabay, Source::Nasa]);
        assert!(off[0].starts_with("Pexels: not searched, no key"));
    }

    #[test]
    fn pixabay_and_nasa_items_are_looked_up_again_with_their_files() {
        let fake = Fake::default();
        let pixabay = item(&fake, "pixabay-video-31").unwrap();
        assert_eq!(pixabay.source, Source::Pixabay);
        assert_eq!(pixabay.file_name(), "pixabay-video-31.mp4");
        assert!(fake.asked.lock().iter().any(|u| u.ends_with("&id=31")));
        let nasa = item(&fake, "nasa-video-KSC-1").unwrap();
        assert_eq!(
            nasa.file_url,
            "https://images-assets.nasa.gov/video/KSC-1/KSC-1~orig.mp4"
        );
        assert_eq!(nasa.page_url, "https://images.nasa.gov/details/KSC-1");
        assert!(item(&fake, "nasa-video-a/../b").is_err());
        let mut owned = nasa.clone();
        owned.id = "nasa-video-RL-2".into();
        assert!(nasa_complete(&fake, &mut owned).unwrap().is_err());
        assert_eq!(
            nasa_folder(StockKind::Photo, "PIA1"),
            "https://images-assets.nasa.gov/image/PIA1"
        );
        assert_eq!(nasa_seconds(&json!("0:01:05")), Some(65));
        assert_eq!(nasa_seconds(&json!("12.6 s")), Some(13));
    }

    #[test]
    fn answers_are_kept_for_a_day_by_their_address() {
        let dir = tempfile::tempdir().unwrap();
        let url = "https://pixabay.com/api/videos/?safesearch=true&q=cat&per_page=8";
        assert!(cache::read(dir.path(), url).is_none());
        cache::write(dir.path(), url, &json!({ "hits": [] }));
        assert_eq!(cache::read(dir.path(), url), Some(json!({ "hits": [] })));
        assert!(cache::read(dir.path(), &format!("{url}&lang=el")).is_none());
        let old = std::fs::read_dir(dir.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let file = std::fs::File::options().write(true).open(&old).unwrap();
        file.set_modified(
            std::time::SystemTime::now() - Duration::from_secs(CACHE_HOURS * 3600 + 60),
        )
        .unwrap();
        assert!(cache::read(dir.path(), url).is_none(), "a day old");
    }

    #[test]
    fn fit_counts_the_searchs_words_in_the_description() {
        let q = words("police cars at night");
        assert_eq!(q, ["police", "car", "night"]);
        assert_eq!(fit(&q, "police, car, city, night"), 1.0);
        assert!((fit(&q, "Night police patrol") - 2.0 / 3.0).abs() < 1e-9);
        assert_eq!(fit(&q, "cat on a sofa"), 0.0);
    }

    #[test]
    fn a_download_is_saved_once_in_the_projects_stock_folder() {
        let dir = tempfile::tempdir().unwrap();
        let fake = Fake {
            file: b"mp4 bytes".to_vec(),
            ..Fake::default()
        };
        let it = item(&fake, "pexels-video-11").unwrap();
        let path = download(&fake, dir.path(), &it).unwrap();
        assert!(path.ends_with("media/stock/pexels-video-11.mp4"));
        assert_eq!(std::fs::read(&path).unwrap(), b"mp4 bytes");
        download(&fake, dir.path(), &it).unwrap();
        let saves = fake
            .asked
            .lock()
            .iter()
            .filter(|u| u.ends_with(".mp4"))
            .count();
        assert_eq!(saves, 1, "kept, not fetched again");
        let empty = Fake::default();
        let other = item(&empty, "pexels-video-12").unwrap();
        assert!(download(&empty, dir.path(), &other).is_err());
        assert!(!dir
            .path()
            .join("media/stock/pexels-video-12.mp4.part")
            .exists());
    }
}
