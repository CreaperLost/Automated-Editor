//! Packaging and uploading a finished export (PUB-1, PUB-2), for every kind of video: a
//! tutorial, a short, a clip or a faceless video. Each video (`target`: `video`, or a short's
//! id) gets its own title, description, tags and thumbnail, saved in the project's `publish/`
//! folder (outside undo). Uploads go through Zernio and are journaled before they are sent, so
//! a retry after a lost reply never posts twice. Nothing is public without the user's click.
pub mod drawings;
pub mod english;
pub mod generate;
pub mod places;
pub mod viewers;
pub mod zernio;

pub use places::Place;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const DIR: &str = "publish";
const PACKAGES: &str = "package.json";
const UPLOADS: &str = "uploads.json";
const SETTINGS: &str = "publish.json";
pub const MAX_TITLE: usize = 100;
pub const MAX_DESCRIPTION: usize = 5000;
pub const MAX_TAG_CHARS: usize = 500;
/// YouTube's own limit for a custom thumbnail.
pub const MAX_THUMBNAIL_BYTES: u64 = 2 * 1024 * 1024;

/// What a video is published with.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    /// At most 100 characters, the subject named early, the way people search it.
    #[serde(default)]
    pub title: String,
    /// What it covers, the chapters and the sources (no < or >).
    #[serde(default)]
    pub description: String,
    /// Names and spelling variants.
    #[serde(default)]
    pub tags: Vec<String>,
    /// The thumbnail's file name in the project's `publish/` folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    /// YouTube's "altered or synthetic content" label. On for faceless videos.
    #[serde(default)]
    pub ai_disclosure: bool,
    /// YouTube category, 28 is Science & Technology, 27 Education.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    /// The fields as an agent set them (`title`, `description`, `tags`, `aiDisclosure`,
    /// `thumbnail`): the user sees which, until they change one (PUB-4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agent_set: Vec<String>,
    /// TikTok's and Instagram's own caption (STU-10); an empty one is made from the title and
    /// tags.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub captions: BTreeMap<Place, String>,
    /// The English title and description, for a video spoken in another language (SUB-1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub english: Option<english::English>,
}

/// The fields of `new` that differ from `old`, named as in [`Package::agent_set`].
pub fn changed_fields(old: &Package, new: &Package) -> Vec<&'static str> {
    [
        ("title", old.title != new.title),
        ("description", old.description != new.description),
        ("tags", old.tags != new.tags),
        ("aiDisclosure", old.ai_disclosure != new.ai_disclosure),
        ("captions", old.captions != new.captions),
        ("english", old.english != new.english),
    ]
    .into_iter()
    .filter_map(|(name, changed)| changed.then_some(name))
    .collect()
}

/// Marks `fields` of `target`'s package as set by an agent, or as the user's own again.
pub fn mark_fields(root: &Path, target: &str, fields: &[&str], agent: bool) -> Result<(), String> {
    let mut all = read_packages(root)?;
    let Some(package) = all.get_mut(target) else {
        return Ok(());
    };
    let before = package.agent_set.clone();
    package.agent_set.retain(|f| !fields.contains(&f.as_str()));
    if agent {
        let named = fields.iter().map(|f| f.to_string());
        package.agent_set.extend(named);
    }
    if package.agent_set == before {
        return Ok(());
    }
    crate::files::save_json(&dir(root).join(PACKAGES), &all)
}

/// Why a package can't be uploaded as it is, or `None`.
pub fn package_problem(p: &Package) -> Option<String> {
    let title = p.title.trim();
    if title.is_empty() {
        return Some("Give it a title".into());
    }
    if title.chars().count() > MAX_TITLE {
        return Some(format!("Keep the title to {MAX_TITLE} characters"));
    }
    if p.description.trim().is_empty() {
        return Some("Give it a description".into());
    }
    if p.description.chars().count() > MAX_DESCRIPTION {
        return Some(format!(
            "Keep the description to {MAX_DESCRIPTION} characters"
        ));
    }
    if p.tags.iter().map(|t| t.chars().count()).sum::<usize>() > MAX_TAG_CHARS {
        return Some(format!("Tags may be {MAX_TAG_CHARS} characters in all"));
    }
    if p.description.contains('<') || p.description.contains('>') {
        return Some("YouTube refuses < and > in a description".into());
    }
    p.english.as_ref().and_then(english::problem)
}

/// Chapters as YouTube reads them in a description ("0:00 Intro" a line), or `None` when YouTube
/// would ignore them: it needs the first at 0:00, at least three, each at least ten seconds.
pub fn youtube_chapters(timeline: &[(u64, String)], duration_us: u64) -> Option<String> {
    if timeline.len() < 3 || timeline.first()?.0 != 0 {
        return None;
    }
    let ends = timeline
        .iter()
        .skip(1)
        .map(|(at, _)| *at)
        .chain(std::iter::once(duration_us));
    if timeline
        .iter()
        .zip(ends)
        .any(|((start, _), end)| end.saturating_sub(*start) < 10_000_000)
    {
        return None;
    }
    let long = duration_us >= 3_600_000_000;
    Some(
        timeline
            .iter()
            .map(|(at, title)| {
                let s = at / 1_000_000;
                let stamp = if long {
                    format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
                } else {
                    format!("{}:{:02}", s / 60, s % 60)
                };
                format!("{stamp} {title}")
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn dir(root: &Path) -> PathBuf {
    root.join(DIR)
}

/// Every package in the project; empty when there are none, an error when the file is damaged
/// (it is then never written over: GAP-035).
pub fn read_packages(root: &Path) -> Result<BTreeMap<String, Package>, String> {
    Ok(crate::files::read_json(&dir(root).join(PACKAGES))?.unwrap_or_default())
}

/// [`read_packages`] for showing: a damaged file reads as empty.
pub fn packages(root: &Path) -> BTreeMap<String, Package> {
    read_packages(root).unwrap_or_default()
}

pub fn package(root: &Path, target: &str) -> Package {
    packages(root).remove(target).unwrap_or_default()
}

fn check_target(target: &str) -> Result<(), String> {
    if target.is_empty()
        || target.len() > 64
        || !target
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!("Not a video of this project: {target}"));
    }
    Ok(())
}

/// Saves `target`'s package (the thumbnail field is kept as it is on disk).
pub fn save_package(root: &Path, target: &str, mut package: Package) -> Result<Package, String> {
    check_target(target)?;
    if package.title.chars().count() > MAX_TITLE {
        return Err(format!("Keep the title to {MAX_TITLE} characters"));
    }
    if package.description.chars().count() > MAX_DESCRIPTION {
        return Err(format!(
            "Keep the description to {MAX_DESCRIPTION} characters"
        ));
    }
    package.tags = package
        .tags
        .iter()
        .map(|t| t.trim().trim_start_matches('#').to_string())
        .filter(|t| !t.is_empty())
        .collect();
    package
        .captions
        .retain(|place, c| *place != Place::Youtube && !c.trim().is_empty());
    let mut all = read_packages(root)?;
    let saved = all.get(target).cloned().unwrap_or_default();
    package.thumbnail = saved.thumbnail.clone();
    // What changes is the caller's own now; an agent's change is marked after it.
    let changed = changed_fields(&saved, &package);
    package.agent_set = saved.agent_set;
    package.agent_set.retain(|f| !changed.contains(&f.as_str()));
    all.insert(target.into(), package.clone());
    crate::files::save_json(&dir(root).join(PACKAGES), &all)?;
    Ok(package)
}

pub(crate) fn image_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else {
        None
    }
}

/// An image's size from its header (PNG or JPEG).
pub fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// What a picture's file is named by: the start of its bytes' digest.
fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .take(6)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// `bytes` as a thumbnail is kept, with its file extension: a PNG or JPEG large enough for
/// YouTube, made smaller when it is over its limit.
fn fitted(bytes: &[u8]) -> Result<(Vec<u8>, &'static str), String> {
    let ext = image_kind(bytes).ok_or("A thumbnail must be a JPG or PNG")?;
    let (w, h) = image_size(bytes).ok_or("That image could not be read")?;
    if w < 640 || h < 360 {
        return Err(format!(
            "The thumbnail is {w}×{h}; YouTube wants at least 1280×720"
        ));
    }
    let bytes = if bytes.len() as u64 > MAX_THUMBNAIL_BYTES {
        shrink(bytes)?
    } else {
        bytes.to_vec()
    };
    let ext = if image_kind(&bytes) == Some("jpg") {
        "jpg"
    } else {
        ext
    };
    Ok((bytes, ext))
}

/// Sets `target`'s thumbnail from image bytes (a PNG or JPEG): checks it and keeps a copy.
pub fn set_thumbnail(root: &Path, target: &str, bytes: &[u8]) -> Result<Package, String> {
    check_target(target)?;
    let (bytes, ext) = fitted(bytes)?;
    let mut all = read_packages(root)?;
    std::fs::create_dir_all(dir(root)).map_err(|e| e.to_string())?;
    // A new file under a name of its own first, then the package pointing at it, and only then
    // the old picture goes: a failure part way leaves the old thumbnail and package as they
    // were (GAP-038).
    let name = format!("thumbnail-{target}-{}.{ext}", digest(&bytes));
    let path = dir(root).join(&name);
    crate::files::write_atomic(&path, &bytes)?;
    let entry = all.entry(target.into()).or_default();
    let old = entry.thumbnail.replace(name.clone());
    if let Err(e) = crate::files::save_json(&dir(root).join(PACKAGES), &all) {
        if old.as_deref() != Some(name.as_str()) {
            let _ = std::fs::remove_file(&path);
        }
        return Err(e);
    }
    retire_thumbnails(root, target, &name);
    Ok(all.remove(target).unwrap_or_default())
}

/// Takes `target`'s thumbnail away: YouTube then picks a frame.
pub fn clear_thumbnail(root: &Path, target: &str) -> Result<(), String> {
    check_target(target)?;
    let mut all = read_packages(root)?;
    let Some(entry) = all.get_mut(target) else {
        return Ok(());
    };
    if entry.thumbnail.take().is_none() {
        return Ok(());
    }
    entry.agent_set.retain(|f| f != "thumbnail");
    crate::files::save_json(&dir(root).join(PACKAGES), &all)?;
    retire_thumbnails(root, target, "");
    Ok(())
}

/// Removes `target`'s thumbnail files other than `keep`, once the package points at `keep`.
fn retire_thumbnails(root: &Path, target: &str, keep: &str) {
    let Ok(entries) = std::fs::read_dir(dir(root)) else {
        return;
    };
    let exact = [
        format!("thumbnail-{target}.jpg"),
        format!("thumbnail-{target}.png"),
    ];
    let prefix = format!("thumbnail-{target}-");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let digest_named = name.strip_prefix(&prefix).is_some_and(|rest| {
            rest.split_once('.').is_some_and(|(hex, ext)| {
                hex.len() == 12
                    && hex.chars().all(|c| c.is_ascii_hexdigit())
                    && (ext == "jpg" || ext == "png")
            })
        });
        if name != keep && (exact.contains(&name) || digest_named) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// An image too large for YouTube, as a JPEG under 2 MB within 1920×1080 (1080×1920 for a
/// standing picture, a short's).
fn shrink(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let (w, h) = if img.height() > img.width() {
        (1080, 1920)
    } else {
        (1920, 1080)
    };
    let img = img.resize(w, h, image::imageops::FilterType::Lanczos3);
    for quality in [90u8, 80, 70, 60] {
        let mut out = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        img.to_rgb8()
            .write_with_encoder(encoder)
            .map_err(|e| e.to_string())?;
        if out.len() as u64 <= MAX_THUMBNAIL_BYTES {
            return Ok(out);
        }
    }
    Err("The thumbnail stays over 2 MB even compressed".into())
}

pub fn thumbnail_path(root: &Path, package: &Package) -> Option<PathBuf> {
    package
        .thumbnail
        .as_ref()
        .map(|name| dir(root).join(name))
        .filter(|p| p.is_file())
}

/// App-wide upload settings: the default channel and category.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// The channel's name when it was last read, to say it without asking Zernio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    /// The TikTok and Instagram account each place goes to (STU-10).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub places: BTreeMap<Place, Picked>,
}

/// An account picked for a place, with its name when it was last read.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Picked {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Settings {
    /// The account `place` goes to: its id and the name read last.
    pub fn account(&self, place: Place) -> Option<(String, Option<String>)> {
        match place {
            Place::Youtube => Some((self.channel.clone()?, self.channel_name.clone())),
            other => self
                .places
                .get(&other)
                .map(|p| (p.id.clone(), p.name.clone())),
        }
    }
}

pub fn settings(config: &Path) -> Settings {
    crate::files::load_json(&config.join(SETTINGS)).unwrap_or_default()
}

pub fn save_settings(config: &Path, settings: &Settings) -> Result<(), String> {
    crate::files::save_json(&config.join(SETTINGS), settings)
}

/// How a video goes up.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Release {
    /// Private on YouTube now, for checking it there.
    Private,
    /// Public at `at` (a future time). Zernio puts it on YouTube as private up to 15 minutes
    /// before, with YouTube's own release time.
    Scheduled { at: DateTime<Utc> },
    /// Kept in Zernio only; nothing reaches YouTube.
    Draft,
}

/// One upload, journaled before it is sent.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Upload {
    pub id: String,
    pub target: String,
    /// Where it went (STU-10).
    #[serde(default)]
    pub place: Place,
    pub file: String,
    pub title: String,
    /// The description, tags, labels and thumbnail it was sent with (a digest).
    #[serde(default)]
    pub package_digest: String,
    pub channel: String,
    pub release: Release,
    /// Zernio's idempotency key: the same file, channel and title always give the same key.
    pub key: String,
    pub attempted_at: DateTime<Utc>,
    /// `submitting`, `submitted`, `scheduled`, `published`, `draft` or `failed`.
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub post_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub youtube_id: Option<String>,
    /// What YouTube says now (Zernio's post-level visibility is always "public").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visibility: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The post's address on TikTok or Instagram, once the app gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The spoken language's code, when the upload carried English beside it (SUB-1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoken: Option<String>,
    /// Where the English title and description stand: `sent` (on YouTube), or why they wait or
    /// failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub english: Option<String>,
    /// Zernio's job for the English title while it runs; Refresh reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub english_job: Option<String>,
    /// How many of those jobs failed: each new try needs its own idempotency key, or Zernio
    /// answers with the failed job again.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub english_failures: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Upload {
    pub fn studio_link(&self) -> Option<String> {
        self.youtube_id
            .as_ref()
            .map(|id| format!("https://studio.youtube.com/video/{id}/edit"))
    }
}

/// The upload journal; an error when it is damaged, so nothing is posted twice or written over.
pub fn read_uploads(root: &Path) -> Result<Vec<Upload>, String> {
    Ok(crate::files::read_json(&dir(root).join(UPLOADS))?.unwrap_or_default())
}

/// [`read_uploads`] for showing: a damaged journal reads as empty.
pub fn uploads(root: &Path) -> Vec<Upload> {
    read_uploads(root).unwrap_or_default()
}

fn save_uploads(root: &Path, all: &[Upload]) -> Result<(), String> {
    crate::files::save_json(&dir(root).join(UPLOADS), &all)
}

fn record(root: &Path, upload: &Upload) -> Result<(), String> {
    let mut all = read_uploads(root)?;
    match all.iter_mut().find(|u| u.id == upload.id) {
        Some(existing) => *existing = upload.clone(),
        None => all.push(upload.clone()),
    }
    save_uploads(root, &all)
}

fn file_digest(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// A stable key per file, channel and title, shaped like a UUID.
pub fn upload_key(digest: &str, channel: &str, title: &str) -> String {
    upload_key_for(Place::Youtube, digest, channel, title)
}

/// [`upload_key`] for `place`; YouTube's is the one it always was.
pub fn upload_key_for(place: Place, digest: &str, channel: &str, title: &str) -> String {
    let seed = match place {
        Place::Youtube => format!("aeroedits:{channel}:{title}:{digest}"),
        other => format!("aeroedits:{}:{channel}:{title}:{digest}", other.platform()),
    };
    let hash = Sha256::digest(seed.as_bytes());
    let h: String = hash.iter().take(16).map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// The request Zernio gets, built in full before anything is sent (YouTube's).
pub fn post_body(
    package: &Package,
    channel: &str,
    category: &str,
    release: &Release,
    video_url: &str,
    thumbnail_url: Option<&str>,
) -> Value {
    post_body_for(
        Place::Youtube,
        package,
        channel,
        category,
        release,
        video_url,
        thumbnail_url,
    )
}

/// The request Zernio gets for `place`. TikTok and Instagram take their caption as the post's
/// text and pick their own cover from the video.
pub fn post_body_for(
    place: Place,
    package: &Package,
    account: &str,
    category: &str,
    release: &Release,
    video_url: &str,
    thumbnail_url: Option<&str>,
) -> Value {
    let mut media = json!({ "type": "video", "url": video_url });
    if let (Some(thumb), Place::Youtube) = (thumbnail_url, place) {
        media["thumbnail"] = json!(thumb);
    }
    let content = match place {
        // YouTube takes the description from the post's content.
        Place::Youtube => package.description.clone(),
        _ => places::caption(package, place).0,
    };
    let mut body = json!({
        "title": package.title.trim(),
        "content": content,
        "tags": package.tags,
        "mediaItems": [media],
        "platforms": [places::target(place, package, account, category, release)],
    });
    match release {
        Release::Draft => body["isDraft"] = json!(true),
        Release::Scheduled { at } => {
            body["scheduledFor"] = json!(at.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        }
        Release::Private => body["publishNow"] = json!(true),
    }
    body
}

/// A digest of what an upload sends besides the file and title: description, tags, labels,
/// category and the thumbnail's bytes.
fn package_digest(
    root: &Path,
    package: &Package,
    place: Place,
    subtitles: &[english::Track],
) -> String {
    if place != Place::Youtube {
        let sent = (places::caption(package, place).0, package.ai_disclosure);
        let hash = Sha256::digest(serde_json::to_vec(&sent).unwrap_or_default());
        return hash.iter().take(12).map(|b| format!("{b:02x}")).collect();
    }
    let thumbnail = thumbnail_path(root, package)
        .and_then(|p| std::fs::read(p).ok())
        .map(|b| Sha256::digest(&b).to_vec())
        .unwrap_or_default();
    let mut hasher = Sha256::new();
    hasher.update(
        serde_json::to_vec(&(
            &package.description,
            &package.tags,
            package.ai_disclosure,
            &package.category_id,
        ))
        .unwrap_or_default(),
    );
    hasher.update(&thumbnail);
    // Only when there are tracks, so uploads from before them keep their digest.
    if !subtitles.is_empty() {
        for track in subtitles {
            hasher.update(track.language.as_bytes());
            hasher.update(track.srt.as_bytes());
        }
        hasher.update(serde_json::to_vec(&package.english).unwrap_or_default());
    }
    hasher
        .finalize()
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn release_label(release: &Release) -> String {
    match release {
        Release::Private => "private".into(),
        Release::Draft => "a draft".into(),
        Release::Scheduled { at } => format!("scheduled for {}", at.format("%Y-%m-%d %H:%M UTC")),
    }
}

/// What differs between an earlier upload and this request, if anything.
fn changed_since(earlier: &Upload, release: &Release, digest: &str) -> Option<String> {
    if &earlier.release != release {
        return Some(format!("you asked for {} now", release_label(release)));
    }
    (earlier.package_digest != digest).then(|| match earlier.place {
        Place::Youtube => "its description, tags, labels or thumbnail changed since".to_string(),
        _ => "its caption or AI label changed since".to_string(),
    })
}

/// Fills an upload from Zernio's post: its status, the YouTube id and real visibility.
fn apply_post(upload: &mut Upload, post: &Value) {
    if let Some(id) = zernio::post_id(post) {
        upload.post_id = Some(id.into());
    }
    let target = zernio::target_of(post, upload.place.platform());
    if upload.place == Place::Youtube {
        if let Some(id) = zernio::video_id(&target) {
            upload.youtube_id = Some(id);
        }
    } else if let Some(link) = target["platformPostUrl"]
        .as_str()
        .filter(|l| l.starts_with("https://"))
    {
        upload.link = Some(link.into());
    }
    if let Some(v) = zernio::visibility(&target) {
        upload.visibility = Some(v.into());
    }
    let failed = ["failed", "partial"];
    let status = target["status"]
        .as_str()
        .filter(|s| failed.contains(s))
        .or(post["status"].as_str())
        .unwrap_or("submitted");
    upload.status = status.into();
    if failed.contains(&status) {
        upload.error = zernio::failure(&target).map(str::to_string);
    }
}

/// A check run just before a new post is sent (never for a retry of one already sent): an
/// error stops the upload with nothing sent.
pub type BeforeSend<'a> = &'a dyn Fn(&Package, &Release) -> Result<(), String>;

/// Uploads `file` (a finished export) as `target` with its package. Refuses a title or
/// description YouTube would reject before anything is sent. An earlier upload of the same file
/// with the same title and channel is not posted again: its status is read instead.
#[allow(clippy::too_many_arguments)]
pub fn upload(
    root: &Path,
    client: &zernio::Client,
    target: &str,
    file: &Path,
    release: Release,
    channel: &str,
    category: &str,
    now: DateTime<Utc>,
    before_send: BeforeSend,
    progress: &dyn Fn(&str),
) -> Result<Upload, String> {
    let to = Destination {
        place: Place::Youtube,
        account: channel,
        facts: places::Facts::default(),
        subtitles: Vec::new(),
    };
    upload_to(
        root,
        client,
        target,
        file,
        release,
        &to,
        category,
        now,
        before_send,
        progress,
    )
}

/// Where one upload goes: the place, its account in Zernio, and what is known of the file.
pub struct Destination<'a> {
    pub place: Place,
    pub account: &'a str,
    pub facts: places::Facts,
    /// YouTube: the subtitle tracks (the spoken language's and English), when made (SUB-1).
    pub subtitles: Vec<english::Track>,
}

/// [`upload`] to any place (STU-10): each place is a post of its own, journaled on its own.
#[allow(clippy::too_many_arguments)]
pub fn upload_to(
    root: &Path,
    client: &zernio::Client,
    target: &str,
    file: &Path,
    release: Release,
    to: &Destination,
    category: &str,
    now: DateTime<Utc>,
    before_send: BeforeSend,
    progress: &dyn Fn(&str),
) -> Result<Upload, String> {
    let place = to.place;
    let channel = to.account;
    check_target(target)?;
    let mut package = read_packages(root)?.remove(target).unwrap_or_default();
    // The pictures' credits the description doesn't give yet go at its end (FCL-16).
    package.description = crate::graphics::pictures::with_credits(
        &package.description,
        &crate::graphics::pictures::credits(root),
    );
    let checked = places::check(place, &package, to.facts, &release);
    if let Some(problem) = checked.problems.first() {
        return Err(if place == Place::Youtube {
            problem.clone()
        } else {
            format!("{}: {problem}", place.name())
        });
    }
    if let Release::Scheduled { at } = &release {
        if *at <= now + chrono::Duration::minutes(5) {
            return Err("Schedule it at least a few minutes ahead: a time in the past would publish it at once".into());
        }
    }
    if !file.is_file() {
        return Err(format!(
            "The export is not there any more: {}",
            file.display()
        ));
    }
    progress("Checking the file");
    let key = upload_key_for(place, &file_digest(file)?, channel, package.title.trim());
    let subtitles: &[english::Track] = match place {
        Place::Youtube => &to.subtitles,
        _ => &[],
    };
    // English goes up only with its subtitles: the spoken language is known from them.
    let spoken = subtitles
        .iter()
        .find(|t| t.language != english::TO)
        .map(|t| t.language.clone());
    if spoken.is_none() {
        package.english = None;
    }
    if let Some(english) = package.english.as_mut() {
        english.description = crate::graphics::pictures::with_credits(
            &english.description,
            &crate::graphics::pictures::credits(root),
        );
    }
    let sent = package_digest(root, &package, place, subtitles);
    if let Some(mut earlier) = read_uploads(root)?
        .into_iter()
        .find(|u| u.key == key && u.status != "failed")
    {
        // The same export, channel and title went up before. Only an exact retry is answered
        // from it; a new release or changed details would otherwise be dropped without a word
        // (GAP-002).
        if let Some(change) = changed_since(&earlier, &release, &sent) {
            return Err(format!(
                "This export already went to Zernio on {} as {}, and {change}. Uploading again \
                 would not change that post: change it in YouTube Studio{} or the Zernio \
                 dashboard ({}), or change the title to send a new video.",
                earlier.attempted_at.format("%Y-%m-%d %H:%M UTC"),
                release_label(&earlier.release),
                earlier
                    .studio_link()
                    .map_or(String::new(), |l| format!(" ({l})")),
                zernio::DASHBOARD_URL
            ));
        }
        // Already sent: read where it stands instead of posting twice.
        if let Some(post_id) = earlier.post_id.clone() {
            if let Ok(post) = client.post(&post_id) {
                apply_post(&mut earlier, &post);
                record(root, &earlier)?;
            }
            return Ok(earlier);
        }
        // Sent, but the reply was lost: look for the post Zernio may have made.
        let found: Vec<Value> = client
            .recent_posts(place.platform(), channel)?
            .into_iter()
            .filter(|p| p["title"].as_str() == Some(package.title.trim()))
            .collect();
        if found.len() == 1 {
            apply_post(&mut earlier, &found[0]);
            record(root, &earlier)?;
            return Ok(earlier);
        }
        if found.len() > 1 {
            return Err("Zernio has several posts with this title: remove the extra ones in the Zernio dashboard first".into());
        }
    }
    before_send(&package, &release)?;
    progress(&format!("Checking the {} account", place.name()));
    account_ready(client, place, channel)?;
    progress("Uploading the video to Zernio");
    let video_url = client.upload_media(file)?;
    let thumb_url = match thumbnail_path(root, &package).filter(|_| place == Place::Youtube) {
        Some(path) => {
            progress("Uploading the thumbnail");
            Some(client.upload_media(&path)?)
        }
        None => None,
    };
    let mut tracks = Vec::new();
    for track in subtitles {
        progress(&format!(
            "Uploading the {} subtitles",
            language_name(&track.language)
        ));
        let file = dir(root).join(format!("{target}.{}.srt", track.language));
        std::fs::create_dir_all(dir(root)).map_err(|e| e.to_string())?;
        std::fs::write(&file, &track.srt).map_err(|e| format!("{}: {e}", file.display()))?;
        let url = client.upload_media(&file)?;
        tracks.push(json!({ "url": url, "language": track.language }));
    }
    let mut body = post_body_for(
        place,
        &package,
        channel,
        category,
        &release,
        &video_url,
        thumb_url.as_deref(),
    );
    if !tracks.is_empty() {
        body["mediaItems"][0]["subtitles"] = json!(tracks);
    }
    if let Some(code) = &spoken {
        let data = &mut body["platforms"][0]["platformSpecificData"];
        data["defaultLanguage"] = json!(code);
        data["defaultAudioLanguage"] = json!(code);
    }
    let mut upload = Upload {
        // Places sent in the same millisecond still get ids of their own.
        id: match place {
            Place::Youtube => format!("u-{}", now.format("%Y%m%d%H%M%S%3f")),
            other => format!("u-{}-{}", now.format("%Y%m%d%H%M%S%3f"), other.platform()),
        },
        target: target.into(),
        place,
        file: file.to_string_lossy().into_owned(),
        title: package.title.trim().into(),
        package_digest: sent,
        channel: channel.into(),
        release: release.clone(),
        key: key.clone(),
        attempted_at: now,
        status: "submitting".into(),
        post_id: None,
        youtube_id: None,
        visibility: None,
        error: None,
        link: None,
        spoken: spoken.clone(),
        english: None,
        english_job: None,
        english_failures: 0,
    };
    // Journaled before sending: a lost reply is found again, never posted twice.
    record(root, &upload)?;
    progress(&format!("Posting to {}", place.name()));
    match client.create_post(&body, &key) {
        Ok(post) => {
            apply_post(&mut upload, &post);
            if matches!(release, Release::Draft) {
                upload.status = "draft".into();
            }
        }
        Err(e) => {
            // A reply that never came may still be a post: keep it as sent, so the next try
            // looks for it instead of posting again. A refusal is a failure.
            let lost = e.contains("in time") || e.contains("Could not reach");
            upload.status = if lost { "submitting" } else { "failed" }.into();
            upload.error = Some(e.clone());
            record(root, &upload)?;
            return Err(if lost {
                format!("{e}. It may still have gone through: upload again to check, it won't be posted twice")
            } else {
                e
            });
        }
    }
    send_english(client, &mut upload, package.english.as_ref(), now);
    record(root, &upload)?;
    Ok(upload)
}

/// Refuses before anything is uploaded when Zernio lists `account` as one a post can't go to
/// (disconnected, parked, or flagged for a reconnect), or no longer lists it. The Upload step
/// holds such a post too; this covers the agent's uploads. When the list can't be read, the
/// post itself says what is wrong.
fn account_ready(client: &zernio::Client, place: Place, account: &str) -> Result<(), String> {
    let Ok(accounts) = client.accounts() else {
        return Ok(());
    };
    match accounts
        .iter()
        .find(|c| c.id == account && c.place == place)
    {
        Some(c) => match &c.trouble {
            Some(trouble) => {
                let is = if trouble.starts_with("needs") { "" } else { "is " };
                Err(format!(
                    "The {} account {} {is}{trouble}: reconnect it in the Zernio dashboard ({}), then upload again. Nothing was sent.",
                    place.name(),
                    c.name,
                    zernio::DASHBOARD_URL
                ))
            }
            None => Ok(()),
        },
        None => Err(format!(
            "The {} account this video goes to is no longer in Zernio: pick another in Settings → Accounts, or in Settings → Channels for its channel. Nothing was sent.",
            place.name()
        )),
    }
}

fn language_name(code: &str) -> &'static str {
    match crate::transcript::Language::from_code(code) {
        Some(language) => language.label(),
        None => "translated",
    }
}

/// The video's visibility, once its English title can go on without changing who sees it:
/// YouTube has the video, says who can see it, and a scheduled one has been released (an edit
/// before then could release it early).
fn english_ready(upload: &Upload, now: DateTime<Utc>) -> Result<String, String> {
    if upload.youtube_id.is_none() {
        return Err("waits until YouTube has the video: press Refresh later".into());
    }
    if let Release::Scheduled { at } = &upload.release {
        if now < *at {
            return Err(format!(
                "goes on after the release at {}: press Refresh then",
                at.format("%Y-%m-%d %H:%M UTC")
            ));
        }
    }
    upload
        .visibility
        .clone()
        .ok_or_else(|| "waits until YouTube says who can see the video: press Refresh later".into())
}

/// Puts the English title and description on the video (SUB-1). Zernio's v1 post can't carry
/// them, so they go as an edit once the video is on YouTube; until then the upload says why it
/// waits, and Refresh tries again. The edit is a job that YouTube can still refuse: the upload
/// keeps the job, and only a finished job is `sent`.
fn send_english(
    client: &zernio::Client,
    upload: &mut Upload,
    english: Option<&english::English>,
    now: DateTime<Utc>,
) {
    let (Some(english), Some(spoken), Some(post_id)) =
        (english, upload.spoken.clone(), upload.post_id.clone())
    else {
        return;
    };
    if upload.place != Place::Youtube || upload.english.as_deref() == Some("sent") {
        return;
    }
    if let Some(job) = upload.english_job.clone() {
        match client.job(&job) {
            // A failed job is said first; the next Refresh sends a new try.
            Ok(reply) => {
                english_job_settled(upload, &reply);
                return;
            }
            // Gone (Zernio keeps a job 72 hours): send the edit again, it changes nothing twice.
            Err(e) if e.contains("HTTP 404") => upload.english_job = None,
            Err(e) => {
                upload.english = Some(format!("{e}. Press Refresh to try again"));
                return;
            }
        }
    }
    if let Some(problem) = english::problem(english) {
        upload.english = Some(format!("not sent: {problem}, then press Refresh"));
        return;
    }
    let visibility = match english_ready(upload, now) {
        Ok(v) => v,
        Err(why) => {
            upload.english = Some(why);
            return;
        }
    };
    let edit = zernio::LanguageEdit {
        account: &upload.channel,
        spoken: &spoken,
        title: english.title.trim(),
        description: &english.description,
        visibility: &visibility,
    };
    let key = english_key(upload, &edit);
    match client.edit_languages(&post_id, &edit, &key) {
        Ok(reply) => {
            upload.english_job = reply["id"].as_str().map(str::to_string);
            if upload.english_job.is_none() && reply["status"].is_null() {
                upload.english = Some("sent".into());
            } else {
                english_job_settled(upload, &reply);
            }
        }
        Err(e) => {
            // A refusal may be kept under its key: the next try gets a new one. A lost reply
            // keeps it, so Zernio answers with the job it may have started.
            if e.contains("HTTP 4") {
                upload.english_failures += 1;
            }
            upload.english = Some(format!("failed: {e}. Press Refresh to try again"));
        }
    }
}

/// Reads the English title's job into the upload.
fn english_job_settled(upload: &mut Upload, job: &Value) {
    match job["status"].as_str().unwrap_or_default() {
        "succeeded" => {
            upload.english = Some("sent".into());
            upload.english_job = None;
        }
        "failed" => {
            let reason = job["errors"]
                .as_array()
                .and_then(|e| e.first())
                .and_then(|e| e["message"].as_str())
                .unwrap_or("YouTube refused it");
            upload.english = Some(format!("failed: {reason}. Press Refresh to try again"));
            upload.english_job = None;
            upload.english_failures += 1;
        }
        _ => upload.english = Some("Zernio is adding it: press Refresh in a minute".into()),
    }
}

/// The edit's idempotency key: the same edit retried gets Zernio's first answer, a changed one
/// (the video went public, the title was fixed) or a try after a failed job is new.
fn english_key(upload: &Upload, edit: &zernio::LanguageEdit) -> String {
    let mut hasher = Sha256::new();
    for part in [
        edit.account,
        edit.spoken,
        edit.title,
        edit.description,
        edit.visibility,
    ] {
        hasher.update(part.as_bytes());
        hasher.update([0]);
    }
    hasher.update(upload.english_failures.to_le_bytes());
    let digest: String = hasher
        .finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    format!("{}-{}-{digest}", upload.key, english::TO)
}

/// Reads an upload's status again from Zernio.
pub fn refresh(root: &Path, client: &zernio::Client, id: &str) -> Result<Upload, String> {
    let mut upload = read_uploads(root)?
        .into_iter()
        .find(|u| u.id == id)
        .ok_or("No such upload")?;
    let post_id = upload
        .post_id
        .clone()
        .ok_or("Zernio never answered this upload: upload it again, it won't be posted twice")?;
    let post = client.post(&post_id)?;
    apply_post(&mut upload, &post);
    if upload.english.as_deref().is_some_and(|e| e != "sent") {
        let english = package(root, &upload.target).english;
        send_english(client, &mut upload, english.as_ref(), Utc::now());
    }
    record(root, &upload)?;
    Ok(upload)
}

#[cfg(test)]
mod tests {
    use super::zernio::{Client, Http};
    use super::*;
    use parking_lot::Mutex;

    #[derive(Default)]
    struct Fake {
        calls: Mutex<Vec<String>>,
        posts: Mutex<usize>,
        lose_reply: Mutex<bool>,
        /// The description each post carried.
        contents: Mutex<Vec<String>>,
        /// Every request with a body: its URL and body.
        bodies: Mutex<Vec<(String, Value)>>,
        /// What `GET /v2/jobs/…` answers next (the job's status); `succeeded` when empty.
        jobs: Mutex<Vec<Value>>,
        /// Every idempotency key an English edit came with.
        edit_keys: Mutex<Vec<String>>,
    }

    impl Http for Fake {
        fn json(
            &self,
            method: &str,
            url: &str,
            body: Option<&Value>,
            key: Option<&str>,
        ) -> Result<(u16, Value), String> {
            self.calls.lock().push(format!("{method} {url}"));
            if let Some(body) = body {
                self.bodies.lock().push((url.to_string(), body.clone()));
            }
            if url.ends_with("/edits") {
                self.edit_keys.lock().push(key.unwrap().to_string());
                return Ok((202, json!({ "id": "job_1", "status": "queued" })));
            }
            if url.contains("/v2/jobs/") {
                let mut jobs = self.jobs.lock();
                let job = if jobs.is_empty() {
                    json!({ "id": "job_1", "status": "succeeded", "errors": [] })
                } else {
                    jobs.remove(0)
                };
                return Ok((200, job));
            }
            if url.ends_with("/media/presign") {
                let name = body.unwrap()["filename"].as_str().unwrap().to_string();
                return Ok((
                    200,
                    json!({ "uploadUrl": format!("https://s3/{name}?sig"), "publicUrl": format!("https://cdn/{name}") }),
                ));
            }
            if url.ends_with("/posts") && method == "POST" {
                assert!(key.is_some());
                self.contents.lock().push(
                    body.and_then(|b| b["content"].as_str())
                        .unwrap_or_default()
                        .to_string(),
                );
                *self.posts.lock() += 1;
                if *self.lose_reply.lock() {
                    return Err("Zernio did not answer in time".into());
                }
                return Ok((
                    200,
                    json!({ "post": { "_id": "p1", "status": "published", "platforms": [
                        { "platform": "youtube", "status": "published", "platformPostId": "abcdefghijk",
                          "platformSpecificData": { "visibility": "private" } }] } }),
                ));
            }
            if url.starts_with("https://api.zernio.com/v2/posts?") {
                assert!(url.contains("include=platformOptions"), "{url}");
                return Ok((
                    200,
                    json!({ "data": [{ "id": "p1", "title": "My video", "status": "published", "platforms": [
                        { "platform": "youtube", "platformPostUrl": "https://youtu.be/abcdefghijk",
                          "platformOptions": { "visibility": "private" } }] }],
                        "pagination": { "nextCursor": null, "hasMore": false } }),
                ));
            }
            if url == "https://api.zernio.com/v2/posts/p1?include=platformOptions" {
                return Ok((
                    200,
                    json!({ "id": "p1", "status": "published", "platforms": [
                        { "platform": "youtube", "platformPostId": "abcdefghijk",
                          "platformOptions": { "visibility": "public" } }] }),
                ));
            }
            Ok((404, json!({ "error": "no" })))
        }

        fn put_file(&self, url: &str, _path: &Path, _kind: &str) -> Result<u16, String> {
            self.calls.lock().push(format!("PUT {url}"));
            Ok(200)
        }
    }

    fn project() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("p");
        std::fs::create_dir_all(&root).unwrap();
        let file = dir.path().join("video.mp4");
        std::fs::write(&file, b"not really a video").unwrap();
        (dir, root, file)
    }

    #[test]
    fn a_package_must_be_one_youtube_takes() {
        let mut p = Package::default();
        assert!(package_problem(&p).unwrap().contains("title"));
        p.title = "x".repeat(101);
        assert!(package_problem(&p).is_some());
        p.title = "My video".into();
        assert!(package_problem(&p).unwrap().contains("description"));
        p.description = "About <this>".into();
        assert!(package_problem(&p).is_some());
        p.description = "About this".into();
        assert_eq!(package_problem(&p), None);
        p.tags = vec!["t".repeat(501)];
        assert!(package_problem(&p).is_some());
    }

    #[test]
    fn upload_posts_once_and_a_retry_after_a_lost_reply_finds_the_post() {
        let (_dir, root, file) = project();
        save_package(
            &root,
            "video",
            Package {
                title: "My video".into(),
                description: "What it shows".into(),
                tags: vec!["#AI".into(), " ".into()],
                ai_disclosure: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(package(&root, "video").tags, ["AI"]);
        let fake = Fake::default();
        *fake.lose_reply.lock() = true;
        let client = Client { http: &fake };
        let now = Utc::now();
        // The reply is lost: the upload stays journaled as sent, with its key.
        let err = upload(
            &root,
            &client,
            "video",
            &file,
            Release::Private,
            "ch1",
            "28",
            now,
            &|_, _| Ok(()),
            &|_| {},
        )
        .unwrap_err();
        assert!(err.contains("won't be posted twice"));
        assert_eq!(uploads(&root)[0].status, "submitting");
        // Trying again finds the post Zernio made instead of posting again.
        *fake.lose_reply.lock() = false;
        let found = upload(
            &root,
            &client,
            "video",
            &file,
            Release::Private,
            "ch1",
            "28",
            now,
            &|_, _| Ok(()),
            &|_| {},
        )
        .unwrap();
        assert_eq!(*fake.posts.lock(), 1, "posted twice");
        assert_eq!(found.youtube_id.as_deref(), Some("abcdefghijk"));
        assert_eq!(found.visibility.as_deref(), Some("private"));
        // Reading its status later shows what YouTube says now.
        let later = refresh(&root, &client, &found.id).unwrap();
        assert_eq!(later.visibility.as_deref(), Some("public"));
        assert_eq!(
            later.studio_link().as_deref(),
            Some("https://studio.youtube.com/video/abcdefghijk/edit")
        );
    }

    /// FCL-16: a CC BY picture's credit goes into the description sent at release.
    #[test]
    fn a_release_carries_its_pictures_credits() {
        let (_dir, root, file) = project();
        save_package(
            &root,
            "video",
            Package {
                title: "My video".into(),
                description: "What it shows".into(),
                ai_disclosure: true,
                ..Default::default()
            },
        )
        .unwrap();
        let graphic = root.join("graphics").join("g1");
        std::fs::create_dir_all(graphic.join("images")).unwrap();
        std::fs::write(graphic.join("images/web-a.jpg"), b"x").unwrap();
        std::fs::write(
            graphic.join(crate::graphics::SOURCE_FILE),
            r#"{"variables": {"picture": "images/web-a.jpg"}}"#,
        )
        .unwrap();
        let credit = "Picture: Ann Smith, CC BY 4.0, https://commons.wikimedia.org/wiki/File:A.jpg";
        std::fs::write(
            graphic.join(crate::graphics::pictures::RECORD),
            serde_json::to_vec(&json!([{
                "file": "images/web-a.jpg", "origin": "web", "source": credit,
                "licence": "CC BY 4.0", "page": "https://commons.wikimedia.org/wiki/File:A.jpg"
            }]))
            .unwrap(),
        )
        .unwrap();
        let fake = Fake::default();
        let client = Client { http: &fake };
        upload(
            &root,
            &client,
            "video",
            &file,
            Release::Private,
            "ch1",
            "28",
            Utc::now(),
            &|_, _| Ok(()),
            &|_| {},
        )
        .unwrap();
        let sent = fake.contents.lock()[0].clone();
        assert_eq!(sent, format!("What it shows\n\n{credit}"));
    }

    /// The check before sending stops a new post with nothing sent, and is never asked again
    /// for a retry of a post already sent (FCL-9).
    #[test]
    fn the_check_before_sending_stops_a_new_post_but_not_a_retry() {
        let (_dir, root, file) = project();
        save_package(
            &root,
            "video",
            Package {
                title: "My video".into(),
                description: "What it shows".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let fake = Fake::default();
        let client = Client { http: &fake };
        let asked = Mutex::new(0);
        let send = |refuse: bool| {
            upload(
                &root,
                &client,
                "video",
                &file,
                Release::Private,
                "ch1",
                "28",
                Utc::now(),
                &|_, _| {
                    *asked.lock() += 1;
                    if refuse {
                        Err("stale".into())
                    } else {
                        Ok(())
                    }
                },
                &|_| {},
            )
        };
        assert_eq!(send(true).unwrap_err(), "stale");
        assert!(fake.calls.lock().is_empty(), "nothing was sent");
        assert!(uploads(&root).is_empty());
        send(false).unwrap();
        assert_eq!(*fake.posts.lock(), 1);
        // The same export again is a retry: its status is read, the check isn't asked.
        send(true).unwrap();
        assert_eq!(*asked.lock(), 2);
        assert_eq!(*fake.posts.lock(), 1);
    }

    #[test]
    fn the_request_says_private_scheduled_or_draft_and_never_kids() {
        let p = Package {
            title: " T ".into(),
            description: "D".into(),
            ai_disclosure: true,
            ..Default::default()
        };
        let at = "2026-12-01T15:00:00Z".parse::<DateTime<Utc>>().unwrap();
        let body = post_body(
            &p,
            "ch",
            "28",
            &Release::Scheduled { at },
            "https://v",
            Some("https://t"),
        );
        let yt = &body["platforms"][0]["platformSpecificData"];
        assert_eq!(yt["visibility"], "public");
        assert_eq!(yt["madeForKids"], false);
        assert_eq!(yt["containsSyntheticMedia"], true);
        assert_eq!(body["scheduledFor"], "2026-12-01T15:00:00Z");
        assert_eq!(body["title"], "T");
        assert_eq!(body["mediaItems"][0]["thumbnail"], "https://t");
        let private = post_body(&p, "ch", "28", &Release::Private, "https://v", None);
        assert_eq!(private["publishNow"], true);
        assert_eq!(
            private["platforms"][0]["platformSpecificData"]["visibility"],
            "private"
        );
        assert_eq!(
            post_body(&p, "ch", "28", &Release::Draft, "v", None)["isDraft"],
            true
        );
        // A time in the past would publish at once.
        let (_dir, root, file) = project();
        save_package(&root, "video", p).unwrap();
        let fake = Fake::default();
        let soon = Release::Scheduled { at: Utc::now() };
        assert!(upload(
            &root,
            &Client { http: &fake },
            "video",
            &file,
            soon,
            "ch",
            "28",
            Utc::now(),
            &|_, _| Ok(()),
            &|_| {}
        )
        .unwrap_err()
        .contains("ahead"));
        assert_eq!(*fake.posts.lock(), 0);
    }

    #[test]
    fn thumbnails_are_checked_and_kept() {
        let (_dir, root, _) = project();
        let mut png = Vec::new();
        image::RgbImage::new(1280, 720)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let p = set_thumbnail(&root, "video", &png).unwrap();
        let name = p.thumbnail.clone().unwrap();
        assert!(
            name.starts_with("thumbnail-video-") && name.ends_with(".png"),
            "{name}"
        );
        assert!(thumbnail_path(&root, &p).is_some());
        let mut small = Vec::new();
        image::RgbImage::new(100, 100)
            .write_to(
                &mut std::io::Cursor::new(&mut small),
                image::ImageFormat::Png,
            )
            .unwrap();
        assert!(set_thumbnail(&root, "video", &small).is_err());
        assert!(set_thumbnail(&root, "video", b"GIF89a").is_err());
        assert!(set_thumbnail(&root, "../x", &png).is_err());
        // Saving the words keeps the thumbnail.
        let saved = save_package(
            &root,
            "video",
            Package {
                title: "x".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(saved.thumbnail.as_deref(), Some(name.as_str()));
    }

    #[test]
    fn a_large_standing_thumbnail_shrinks_to_a_shorts_size() {
        // Noise, so the PNG is over 2 MB.
        let mut seed = 1u32;
        let picture = image::RgbImage::from_fn(1440, 2560, |_, _| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            image::Rgb([(seed >> 24) as u8, (seed >> 16) as u8, (seed >> 8) as u8])
        });
        let mut big = Vec::new();
        picture
            .write_to(&mut std::io::Cursor::new(&mut big), image::ImageFormat::Png)
            .unwrap();
        assert!(big.len() as u64 > MAX_THUMBNAIL_BYTES);
        let small = shrink(&big).unwrap();
        assert_eq!(image_size(&small), Some((1080, 1920)));
    }

    fn png(width: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbImage::new(width, 720)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    /// GAP-038: a replacement that fails part way leaves the old thumbnail and package usable;
    /// one that works removes the old picture.
    #[test]
    fn a_failed_thumbnail_replacement_keeps_the_old_one() {
        let (_dir, root, _) = project();
        let first = set_thumbnail(&root, "video", &png(1280)).unwrap();
        let old = thumbnail_path(&root, &first).unwrap();
        let old_bytes = std::fs::read(&old).unwrap();
        // The package can't be written: a folder stands where it goes.
        let packages_file = dir(&root).join(PACKAGES);
        let saved = std::fs::read(&packages_file).unwrap();
        std::fs::remove_file(&packages_file).unwrap();
        std::fs::create_dir(&packages_file).unwrap();
        assert!(set_thumbnail(&root, "video", &png(1300)).is_err());
        std::fs::remove_dir(&packages_file).unwrap();
        std::fs::write(&packages_file, saved).unwrap();
        assert_eq!(
            std::fs::read(&old).unwrap(),
            old_bytes,
            "the old picture stays"
        );
        assert_eq!(package(&root, "video").thumbnail, first.thumbnail);
        let thumbnails = || {
            std::fs::read_dir(dir(&root))
                .unwrap()
                .filter(|e| {
                    let e = e.as_ref().unwrap();
                    e.file_name().to_string_lossy().starts_with("thumbnail-")
                })
                .count()
        };
        assert_eq!(thumbnails(), 1, "the half-made new one is cleaned up");
        let second = set_thumbnail(&root, "video", &png(1300)).unwrap();
        assert_ne!(second.thumbnail, first.thumbnail);
        assert!(
            !old.exists(),
            "replaced once the package points at the new one"
        );
        assert_eq!(thumbnails(), 1);
    }

    /// GAP-035: a damaged package file is reported and never written over.
    #[test]
    fn a_damaged_package_file_is_never_overwritten() {
        let (_dir, root, _) = project();
        let path = dir(&root).join(PACKAGES);
        std::fs::create_dir_all(dir(&root)).unwrap();
        let damaged = br#"{"video":{"title":"Main"},"s1":{"title":"Short dra"#;
        std::fs::write(&path, damaged).unwrap();
        assert!(read_packages(&root).unwrap_err().contains("damaged"));
        let words = Package {
            title: "New".into(),
            ..Default::default()
        };
        assert!(save_package(&root, "video", words).is_err());
        assert!(set_thumbnail(&root, "video", &png(1280)).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), damaged, "left as it was");
        // A damaged journal blocks uploads and records too.
        std::fs::remove_file(&path).unwrap();
        std::fs::write(dir(&root).join(UPLOADS), b"[{").unwrap();
        assert!(read_uploads(&root).is_err());
        // A missing file is simply empty.
        std::fs::remove_file(dir(&root).join(UPLOADS)).unwrap();
        assert!(read_packages(&root).unwrap().is_empty());
        assert!(read_uploads(&root).unwrap().is_empty());
    }

    /// GAP-002: once an export is sent, only an exact retry is answered from that upload; a new
    /// release or changed details are refused with what to do, and nothing is posted.
    #[test]
    fn a_changed_release_or_package_is_not_taken_for_a_retry() {
        let (_dir, root, file) = project();
        let words = |description: &str| Package {
            title: "My video".into(),
            description: description.into(),
            ..Default::default()
        };
        save_package(&root, "video", words("What it shows")).unwrap();
        let fake = Fake::default();
        let client = Client { http: &fake };
        let now = Utc::now();
        let send = |release: Release| {
            upload(
                &root,
                &client,
                "video",
                &file,
                release,
                "ch1",
                "28",
                now,
                &|_, _| Ok(()),
                &|_| {},
            )
        };
        send(Release::Draft).unwrap();
        assert_eq!(*fake.posts.lock(), 1);
        // Exactly the same again: answered from the first, not posted twice.
        assert_eq!(send(Release::Draft).unwrap().release, Release::Draft);
        let at = now + chrono::Duration::days(1);
        let scheduled = send(Release::Scheduled { at }).unwrap_err();
        assert!(scheduled.contains("as a draft"), "{scheduled}");
        assert!(scheduled.contains("scheduled for"), "{scheduled}");
        assert!(send(Release::Private).unwrap_err().contains("private now"));
        save_package(&root, "video", words("Better words")).unwrap();
        assert!(send(Release::Draft).unwrap_err().contains("description"));
        assert_eq!(*fake.posts.lock(), 1, "nothing more was posted");
        assert_eq!(read_uploads(&root).unwrap().len(), 1);
    }

    #[test]
    fn chapters_are_written_the_way_youtube_reads_them() {
        let t = |s: u64, name: &str| (s * 1_000_000, name.to_string());
        let chapters = [t(0, "Intro"), t(65, "Setup"), t(600, "Result")];
        assert_eq!(
            youtube_chapters(&chapters, 900_000_000).as_deref(),
            Some("0:00 Intro\n1:05 Setup\n10:00 Result")
        );
        // Two chapters, a late first one, or a short one: YouTube would ignore them.
        assert_eq!(youtube_chapters(&chapters[..2], 900_000_000), None);
        assert_eq!(
            youtube_chapters(&[t(5, "a"), t(65, "b"), t(600, "c")], 900_000_000),
            None
        );
        assert_eq!(
            youtube_chapters(&[t(0, "a"), t(5, "b"), t(600, "c")], 900_000_000),
            None
        );
    }

    #[test]
    fn youtube_ids_come_from_the_id_or_the_link() {
        use super::zernio::video_id;
        assert_eq!(
            video_id(&json!({ "platformPostId": "abcdefghijk" })).as_deref(),
            Some("abcdefghijk")
        );
        assert_eq!(
            video_id(&json!({ "platformPostUrl": "https://www.youtube.com/shorts/abcdefghijk" }))
                .as_deref(),
            Some("abcdefghijk")
        );
        assert_eq!(
            video_id(&json!({ "platformPostUrl": "https://youtube.com/watch?v=abcdefghijk" }))
                .as_deref(),
            Some("abcdefghijk")
        );
        assert_eq!(video_id(&json!({ "platformPostId": "short" })), None);
    }

    /// Zernio as it answers a post to TikTok or Instagram: the post's part for that platform,
    /// with its link.
    #[derive(Default)]
    struct Places {
        bodies: Mutex<Vec<Value>>,
        keys: Mutex<Vec<String>>,
    }

    impl Http for Places {
        fn json(
            &self,
            method: &str,
            url: &str,
            body: Option<&Value>,
            key: Option<&str>,
        ) -> Result<(u16, Value), String> {
            if url.ends_with("/media/presign") {
                return Ok((
                    200,
                    json!({ "uploadUrl": "https://s3/v?sig", "publicUrl": "https://cdn/v.mp4" }),
                ));
            }
            if url.ends_with("/posts") && method == "POST" {
                let body = body.unwrap().clone();
                let n = self.bodies.lock().len();
                let platform = body["platforms"][0]["platform"]
                    .as_str()
                    .unwrap()
                    .to_string();
                self.bodies.lock().push(body);
                self.keys.lock().push(key.unwrap().into());
                let part = match platform.as_str() {
                    "youtube" => json!({ "platform": "youtube", "status": "published",
                        "platformPostId": "abcdefghijk", "platformSpecificData": { "visibility": "public" } }),
                    other => json!({ "platform": other, "status": "published",
                        "platformPostUrl": format!("https://www.{other}.com/p/{n}") }),
                };
                return Ok((
                    200,
                    json!({ "post": { "_id": format!("p{n}"), "status": "published", "platforms": [part] } }),
                ));
            }
            Ok((404, json!({ "error": "no" })))
        }

        fn put_file(&self, _url: &str, _path: &Path, _kind: &str) -> Result<u16, String> {
            Ok(200)
        }
    }

    /// STU-10: one short goes to three places, each its own post with its own caption and key;
    /// a second press posts none of them again.
    fn greek_tracks() -> Vec<english::Track> {
        vec![
            english::Track {
                language: "el".into(),
                srt: "1\r\n00:00:00,000 --> 00:00:01,000\r\nΓεια\r\n\r\n".into(),
            },
            english::Track {
                language: "en".into(),
                srt: "1\r\n00:00:00,000 --> 00:00:01,000\r\nHi\r\n\r\n".into(),
            },
        ]
    }

    #[test]
    fn a_greek_video_goes_up_with_both_tracks_and_its_english_title() {
        let (_dir, root, file) = project();
        let english = english::English {
            title: "Vice City map".into(),
            description: "All of it.".into(),
        };
        save_package(
            &root,
            "video",
            Package {
                title: "Ο χάρτης".into(),
                description: "Όλος.".into(),
                english: Some(english),
                ..Default::default()
            },
        )
        .unwrap();
        let fake = Fake::default();
        let client = Client { http: &fake };
        let to = Destination {
            place: Place::Youtube,
            account: "ch1",
            facts: places::Facts::default(),
            subtitles: greek_tracks(),
        };
        let now = Utc::now();
        let up = upload_to(
            &root,
            &client,
            "video",
            &file,
            Release::Private,
            &to,
            "28",
            now,
            &|_, _| Ok(()),
            &|_| {},
        )
        .unwrap();
        assert_eq!(up.spoken.as_deref(), Some("el"));
        // Zernio took the edit; it is on YouTube once its job has finished.
        assert!(up
            .english
            .as_deref()
            .unwrap()
            .contains("Zernio is adding it"));
        assert_eq!(up.english_job.as_deref(), Some("job_1"));
        let done = refresh(&root, &client, &up.id).unwrap();
        assert_eq!(done.english.as_deref(), Some("sent"));
        assert_eq!(done.english_job, None);
        assert!(fake
            .calls
            .lock()
            .contains(&"GET https://api.zernio.com/v2/jobs/job_1".to_string()));
        let bodies = fake.bodies.lock();
        let names: Vec<&str> = bodies
            .iter()
            .filter(|(u, _)| u.ends_with("/media/presign"))
            .map(|(_, b)| b["filename"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["video.mp4", "video.el.srt", "video.en.srt"]);
        let types: Vec<&str> = bodies
            .iter()
            .filter(|(u, _)| u.ends_with("/media/presign"))
            .map(|(_, b)| b["contentType"].as_str().unwrap())
            .collect();
        assert_eq!(types[1], "application/x-subrip");
        let post = &bodies
            .iter()
            .find(|(u, _)| u.ends_with("/v1/posts"))
            .unwrap()
            .1;
        assert_eq!(
            post["mediaItems"][0]["subtitles"],
            json!([
                { "url": "https://cdn/video.el.srt", "language": "el" },
                { "url": "https://cdn/video.en.srt", "language": "en" }
            ])
        );
        let data = &post["platforms"][0]["platformSpecificData"];
        assert_eq!(data["defaultLanguage"], "el");
        assert_eq!(data["defaultAudioLanguage"], "el");
        // v1 has no field for the English title: it goes as a v2 edit, keeping who can see it.
        let (url, edit) = bodies.iter().find(|(u, _)| u.ends_with("/edits")).unwrap();
        assert_eq!(url, "https://api.zernio.com/v2/posts/p1/edits");
        assert_eq!(edit["accountId"], "ch1");
        assert_eq!(edit["platformOptions"]["visibility"], "private");
        assert_eq!(edit["platformOptions"]["defaultLanguage"], "el");
        assert_eq!(
            edit["platformOptions"]["localizations"],
            json!({ "en": { "title": "Vice City map", "description": "All of it." } })
        );
    }

    #[test]
    fn a_scheduled_video_gets_its_english_title_only_after_its_release() {
        let (_dir, root, file) = project();
        save_package(
            &root,
            "video",
            Package {
                title: "Ο χάρτης".into(),
                description: "Όλος.".into(),
                english: Some(english::English {
                    title: "Vice City map".into(),
                    description: "All of it.".into(),
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let fake = Fake::default();
        let client = Client { http: &fake };
        let to = Destination {
            place: Place::Youtube,
            account: "ch1",
            facts: places::Facts::default(),
            subtitles: greek_tracks(),
        };
        let now = Utc::now();
        let at = now + chrono::Duration::hours(2);
        let up = upload_to(
            &root,
            &client,
            "video",
            &file,
            Release::Scheduled { at },
            &to,
            "28",
            now,
            &|_, _| Ok(()),
            &|_| {},
        )
        .unwrap();
        assert!(up.english.as_deref().unwrap().contains("after the release"));
        assert!(!fake.calls.lock().iter().any(|c| c.ends_with("/edits")));
        // After the release, Refresh sends it with the visibility YouTube says.
        let mut later = up.clone();
        later.visibility = Some("public".into());
        send_english(
            &client,
            &mut later,
            package(&root, "video").english.as_ref(),
            at + chrono::Duration::minutes(1),
        );
        assert_eq!(later.english_job.as_deref(), Some("job_1"));
        let bodies = fake.bodies.lock();
        let edit = &bodies
            .iter()
            .find(|(u, _)| u.ends_with("/edits"))
            .unwrap()
            .1;
        assert_eq!(edit["platformOptions"]["visibility"], "public");
    }

    /// A job YouTube refused says why and is never called sent; the next Refresh tries again
    /// under a new key (the old one would give the failed job back), and a changed edit gets a
    /// new key too (Zernio refuses a key reused with another body).
    #[test]
    fn an_english_title_youtube_refused_is_said_and_sent_again() {
        let (_dir, root, file) = project();
        save_package(
            &root,
            "video",
            Package {
                title: "Ο χάρτης".into(),
                description: "Όλος.".into(),
                english: Some(english::English {
                    title: "Vice City map".into(),
                    description: "All of it.".into(),
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let fake = Fake::default();
        let client = Client { http: &fake };
        let to = Destination {
            place: Place::Youtube,
            account: "ch1",
            facts: places::Facts::default(),
            subtitles: greek_tracks(),
        };
        let up = upload_to(
            &root,
            &client,
            "video",
            &file,
            Release::Private,
            &to,
            "28",
            Utc::now(),
            &|_, _| Ok(()),
            &|_| {},
        )
        .unwrap();
        fake.jobs
            .lock()
            .push(json!({ "id": "job_1", "status": "failed",
            "errors": [{ "code": "platform_api_error", "message": "YouTube: quota exceeded" }] }));
        let failed = refresh(&root, &client, &up.id).unwrap();
        assert_eq!(
            failed.english.as_deref(),
            Some("failed: YouTube: quota exceeded. Press Refresh to try again")
        );
        assert_eq!(
            fake.edit_keys.lock().len(),
            1,
            "said first, not sent again yet"
        );
        // The next Refresh sends it again, under a new key; the video is public by then.
        let again = refresh(&root, &client, &up.id).unwrap();
        assert!(again.english.as_deref().unwrap().contains("adding it"));
        let keys = fake.edit_keys.lock().clone();
        assert_eq!(keys.len(), 2);
        assert_ne!(keys[0], keys[1]);
        assert!(keys
            .iter()
            .all(|k| k.starts_with(&up.key) && k.len() <= 255));
        assert_eq!(
            refresh(&root, &client, &up.id).unwrap().english.as_deref(),
            Some("sent")
        );
        // Sent is the end: no more edits or job reads.
        let calls = fake.calls.lock().len();
        refresh(&root, &client, &up.id).unwrap();
        assert_eq!(fake.calls.lock().len(), calls + 1, "only the post is read");
        // The same edit keeps its key; another visibility or title gets another.
        let mut a = up.clone();
        a.english_failures = 0;
        let edit = |visibility| zernio::LanguageEdit {
            account: "ch1",
            spoken: "el",
            title: "Vice City map",
            description: "All of it.",
            visibility,
        };
        assert_eq!(
            english_key(&a, &edit("private")),
            english_key(&a, &edit("private"))
        );
        assert_ne!(
            english_key(&a, &edit("private")),
            english_key(&a, &edit("public"))
        );
    }

    #[test]
    fn without_subtitles_nothing_about_languages_is_sent() {
        let (_dir, root, file) = project();
        save_package(
            &root,
            "video",
            Package {
                title: "My video".into(),
                description: "What it shows".into(),
                // An English title alone, with no tracks made, stays home.
                english: Some(english::English {
                    title: "x".into(),
                    description: String::new(),
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let fake = Fake::default();
        let client = Client { http: &fake };
        let up = upload(
            &root,
            &client,
            "video",
            &file,
            Release::Private,
            "ch1",
            "28",
            Utc::now(),
            &|_, _| Ok(()),
            &|_| {},
        )
        .unwrap();
        assert_eq!(up.english, None);
        let bodies = fake.bodies.lock();
        let post = &bodies
            .iter()
            .find(|(u, _)| u.ends_with("/v1/posts"))
            .unwrap()
            .1;
        assert!(post["mediaItems"][0].get("subtitles").is_none());
        assert!(post["platforms"][0]["platformSpecificData"]
            .get("defaultLanguage")
            .is_none());
        assert!(!fake.calls.lock().iter().any(|c| c.ends_with("/edits")));
    }

    #[test]
    fn one_short_goes_to_three_places() {
        let (_dir, root, file) = project();
        let mut captions = BTreeMap::new();
        captions.insert(Place::Tiktok, "Third try lands it #gta6".to_string());
        save_package(
            &root,
            "clip-0",
            Package {
                title: "Three stunt tries".into(),
                description: "The stunt, three tries.".into(),
                tags: vec!["gta 6".into(), "stunts".into()],
                captions,
                ..Default::default()
            },
        )
        .unwrap();
        let fake = Places::default();
        let client = Client { http: &fake };
        let at = Utc::now() + chrono::Duration::hours(2);
        let facts = places::Facts {
            duration_us: Some(40_000_000),
            width: Some(1080),
            height: Some(1920),
        };
        let send = |place: Place, account: &str| {
            let to = Destination {
                place,
                account,
                facts,
                subtitles: Vec::new(),
            };
            upload_to(
                &root,
                &client,
                "clip-0",
                &file,
                Release::Scheduled { at },
                &to,
                "28",
                Utc::now(),
                &|_, _| Ok(()),
                &|_| {},
            )
        };
        let sent: Vec<Upload> = [
            (Place::Youtube, "yt1"),
            (Place::Tiktok, "tt1"),
            (Place::Instagram, "ig1"),
        ]
        .into_iter()
        .map(|(place, account)| send(place, account).unwrap())
        .collect();
        let bodies = fake.bodies.lock().clone();
        assert_eq!(bodies.len(), 3);
        assert_eq!(bodies[0]["content"], "The stunt, three tries.");
        assert_eq!(bodies[1]["content"], "Third try lands it #gta6");
        assert_eq!(bodies[1]["platforms"][0]["accountId"], "tt1");
        assert_eq!(
            bodies[2]["platforms"][0]["customContent"],
            "Three stunt tries\n\n#gta6 #stunts"
        );
        for body in &bodies {
            assert!(body["scheduledFor"].is_string());
        }
        let keys = fake.keys.lock().clone();
        assert!(keys[0] != keys[1] && keys[1] != keys[2] && keys[0] != keys[2]);
        assert_eq!(sent[0].youtube_id.as_deref(), Some("abcdefghijk"));
        assert_eq!(sent[1].link.as_deref(), Some("https://www.tiktok.com/p/1"));
        assert_eq!(sent[2].place, Place::Instagram);
        let journal = uploads(&root);
        assert_eq!(
            journal.iter().map(|u| u.place).collect::<Vec<_>>(),
            Place::ALL
        );
        // Again: each is read from the journal, nothing is posted twice.
        for (place, account) in [(Place::Tiktok, "tt1"), (Place::Instagram, "ig1")] {
            send(place, account).unwrap();
        }
        assert_eq!(fake.bodies.lock().len(), 3);
        // A refusal of one place stops only that one, before anything is sent.
        let long = Destination {
            place: Place::Tiktok,
            account: "tt1",
            facts: places::Facts {
                duration_us: Some(700_000_000),
                ..facts
            },
            subtitles: Vec::new(),
        };
        let err = upload_to(
            &root,
            &client,
            "clip-0",
            &file,
            Release::Draft,
            &long,
            "28",
            Utc::now(),
            &|_, _| Ok(()),
            &|_| {},
        )
        .unwrap_err();
        assert!(
            err.starts_with("TikTok: TikTok takes videos up to 10 minutes"),
            "{err}"
        );
        assert_eq!(fake.bodies.lock().len(), 3);
    }

    /// Zernio's account list, then nothing else: anything past it would be an upload.
    struct Listed(Value, Mutex<Vec<String>>);

    impl Http for Listed {
        fn json(
            &self,
            method: &str,
            url: &str,
            _body: Option<&Value>,
            _key: Option<&str>,
        ) -> Result<(u16, Value), String> {
            self.1.lock().push(format!("{method} {url}"));
            if url.starts_with("https://api.zernio.com/v2/accounts?") {
                return Ok((200, self.0.clone()));
            }
            Ok((404, json!({ "error": "no" })))
        }

        fn put_file(&self, url: &str, _path: &Path, _kind: &str) -> Result<u16, String> {
            self.1.lock().push(format!("PUT {url}"));
            Ok(200)
        }
    }

    /// An agent's upload to an account Zernio can't post to stops before the file is sent;
    /// the Upload step holds the same post.
    #[test]
    fn an_upload_stops_before_sending_when_the_account_is_in_trouble() {
        let (_dir, root, file) = project();
        save_package(
            &root,
            "video",
            Package {
                title: "My video".into(),
                description: "What it shows".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let send = |account: Value| {
            let fake = Listed(
                json!({ "data": [account], "pagination": { "nextCursor": null, "hasMore": false } }),
                Mutex::new(Vec::new()),
            );
            let err = upload(
                &root,
                &Client { http: &fake },
                "video",
                &file,
                Release::Private,
                "ch1",
                "28",
                Utc::now(),
                &|_, _| Ok(()),
                &|_| {},
            )
            .err();
            let calls = fake.1.lock().clone();
            assert_eq!(calls.len(), 1, "only the accounts were read: {calls:?}");
            err
        };
        let yt = |extra: Value| {
            let mut a = json!({ "id": "ch1", "platform": "youtube", "displayName": "Aero",
                "isActive": true, "status": "connected" });
            a.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            a
        };
        let err = send(yt(json!({ "needsReconnection": true }))).unwrap();
        assert!(
            err.starts_with("The YouTube account Aero needs reconnecting in Zernio: reconnect it in the Zernio dashboard"),
            "{err}"
        );
        let err = send(yt(json!({ "status": "parked" }))).unwrap();
        assert!(err.contains("Aero is parked in Zernio"), "{err}");
        let err = send(yt(json!({ "status": "disconnected" }))).unwrap();
        assert!(err.contains("Aero is disconnected in Zernio"), "{err}");
        // Removed from Zernio (or another place's account of the same id).
        let err = send(yt(json!({ "id": "ch2" }))).unwrap();
        assert!(err.contains("no longer in Zernio"), "{err}");
        let err = send(yt(json!({ "platform": "tiktok" }))).unwrap();
        assert!(err.contains("no longer in Zernio"), "{err}");
        assert!(uploads(&root).is_empty(), "nothing was journaled");
        // A healthy account goes on to the upload (the fake then refuses the presign).
        let fake = Listed(
            json!({ "data": [yt(json!({}))], "pagination": { "nextCursor": null, "hasMore": false } }),
            Mutex::new(Vec::new()),
        );
        let _ = upload(
            &root,
            &Client { http: &fake },
            "video",
            &file,
            Release::Private,
            "ch1",
            "28",
            Utc::now(),
            &|_, _| Ok(()),
            &|_| {},
        );
        assert!(fake.1.lock().iter().any(|c| c.ends_with("/media/presign")));
    }
}
