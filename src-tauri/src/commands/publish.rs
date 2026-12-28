//! Packaging and uploading exports (PUB-1, PUB-2): the Export dialog's Publish part, the
//! Accounts dialog, and the MCP `publish` tool call these.
use super::AppState;
use crate::publish::{self, places, zernio, Package, Place, Release, Upload};
use base64::Engine;
use serde::Serialize;
use std::path::{Path, PathBuf};

fn config() -> PathBuf {
    crate::transcript::settings::config_dir()
}

/// The handle of the project open now, for a caller acting on whatever is open (the agent's
/// `publish` tool). The dialog passes the handle of the project it was opened for instead.
pub fn open_handle(state: &AppState) -> Result<String, String> {
    let guard = state.opened_project.lock();
    Ok(guard
        .as_ref()
        .ok_or(crate::mcp::tools::NO_PROJECT_MESSAGE)?
        .summary
        .project_handle
        .clone())
}

const OTHER_PROJECT: &str =
    "Another project was opened since: this video's publish settings are no longer open";

/// The folder of project `handle`, while it is the open one. A call made for a project that is
/// no longer open is refused rather than applied to the one open now.
pub(crate) fn project_root(state: &AppState, handle: &str) -> Result<PathBuf, String> {
    with_root(state, handle, |root| Ok(root.to_path_buf()))
}

/// Runs `write` on project `handle`'s folder with the project held open, so it cannot change
/// between the check and the write.
pub(super) fn with_root<T>(
    state: &AppState,
    handle: &str,
    write: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    let guard = state.opened_project.lock();
    let reader = guard
        .as_ref()
        .ok_or(crate::mcp::tools::NO_PROJECT_MESSAGE)?;
    if reader.summary.project_handle != handle {
        return Err(OTHER_PROJECT.into());
    }
    write(reader.root())
}

/// The Zernio connection: whether a key is set, and the accounts it reaches.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Accounts {
    pub connected: bool,
    /// `keychain`, `environment` or `file`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key_source: Option<String>,
    /// The YouTube channels.
    pub channels: Vec<zernio::Channel>,
    /// The channel uploads go to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// The TikTok and Instagram accounts (STU-10).
    pub others: Vec<zernio::Channel>,
    /// The account each of TikTok and Instagram goes to.
    pub picked: std::collections::BTreeMap<Place, String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub dashboard: &'static str,
}

fn key() -> Option<(String, &'static str)> {
    crate::secrets::get(&config(), zernio::KEY)
}

/// Reads the connected accounts from Zernio (a network call), and picks the only one of a
/// place as its default.
pub fn publish_accounts_impl() -> Accounts {
    let Some((key, source)) = key() else {
        return Accounts {
            connected: false,
            key_source: None,
            channels: Vec::new(),
            channel: None,
            others: Vec::new(),
            picked: Default::default(),
            error: None,
            dashboard: zernio::DASHBOARD_URL,
        };
    };
    let result = zernio::Web::new(key).and_then(|web| zernio::Client { http: &web }.accounts());
    accounts_from(result, source)
}

fn accounts_from(result: Result<Vec<zernio::Channel>, String>, source: &str) -> Accounts {
    let mut settings = publish::settings(&config());
    let before = settings.clone();
    let (all, error) = match result {
        Ok(c) => (c, None),
        Err(e) => (Vec::new(), Some(e)),
    };
    if error.is_none() {
        for place in Place::ALL {
            let of: Vec<&zernio::Channel> = all.iter().filter(|c| c.place == place).collect();
            let picked = settings.account(place).map(|(id, _)| id);
            let known = picked
                .as_ref()
                .is_some_and(|id| of.iter().any(|c| &c.id == id));
            let active: Vec<&&zernio::Channel> = of.iter().filter(|c| c.active).collect();
            let id = match (known, active.as_slice()) {
                (true, _) => picked,
                (false, [only]) => Some(only.id.clone()),
                (false, _) => picked,
            };
            let name = of
                .iter()
                .find(|c| Some(&c.id) == id.as_ref())
                .map(|c| c.name.clone());
            match place {
                Place::Youtube => {
                    settings.channel = id;
                    settings.channel_name = name;
                }
                other => match id {
                    Some(id) => {
                        settings.places.insert(other, publish::Picked { id, name });
                    }
                    None => {
                        settings.places.remove(&other);
                    }
                },
            }
        }
        if settings != before {
            let _ = publish::save_settings(&config(), &settings);
        }
    }
    let (channels, others) = all.into_iter().partition(|c| c.place == Place::Youtube);
    Accounts {
        connected: error.is_none(),
        key_source: Some(source.to_string()),
        channels,
        channel: settings.channel.clone(),
        others,
        picked: settings
            .places
            .iter()
            .map(|(place, p)| (*place, p.id.clone()))
            .collect(),
        error,
        dashboard: zernio::DASHBOARD_URL,
    }
}

pub fn publish_set_key_impl(key: String) -> Result<Accounts, String> {
    crate::secrets::set(&config(), zernio::KEY, &key)?;
    Ok(publish_accounts_impl())
}

pub fn publish_set_channel_impl(channel: String) -> Result<(), String> {
    publish_set_account_impl(Place::Youtube, channel)
}

/// Picks the account `place` goes to; an empty id leaves the place without one.
pub fn publish_set_account_impl(place: Place, id: String) -> Result<(), String> {
    let mut settings = publish::settings(&config());
    let id = Some(id.trim().to_string()).filter(|id| !id.is_empty());
    match place {
        Place::Youtube => {
            settings.channel = id;
            settings.channel_name = None;
        }
        other => match id {
            Some(id) => {
                settings
                    .places
                    .insert(other, publish::Picked { id, name: None });
            }
            None => {
                settings.places.remove(&other);
            }
        },
    }
    publish::save_settings(&config(), &settings)
}

/// A video's package as the dialog shows it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageView {
    pub target: String,
    pub package: Package,
    /// The thumbnail as a data URL, for the preview.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail_data: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail_size: Option<(u32, u32)>,
    /// Why it can't be uploaded yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Earlier uploads of this video, newest first.
    pub uploads: Vec<Upload>,
    /// The video's chapters as YouTube reads them in a description, when it has enough.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapters: Option<String>,
}

fn chapters_text(state: &AppState, handle: &str, target: &str) -> Option<String> {
    if target != "video" {
        return None;
    }
    let guard = state.opened_project.lock();
    let reader = guard.as_ref()?;
    if reader.summary.project_handle != handle {
        return None;
    }
    let document = reader.document();
    let timeline = crate::chapters::timeline(&document.chapters, document);
    publish::youtube_chapters(&timeline, document.sequence.duration_us())
}

fn view_with_chapters(state: &AppState, handle: &str, root: &Path, target: &str) -> PackageView {
    let mut v = view(root, target);
    v.chapters = chapters_text(state, handle, target);
    v
}

fn view(root: &Path, target: &str) -> PackageView {
    let mut package = publish::package(root, target);
    // Faceless videos always carry the AI label; a new package starts with it on.
    if !publish::packages(root).contains_key(target) && crate::faceless::load(root).is_some() {
        package.ai_disclosure = true;
    }
    let thumbnail = publish::thumbnail_path(root, &package).and_then(|p| std::fs::read(p).ok());
    let thumbnail_data = thumbnail.as_ref().map(|bytes| {
        let kind = if bytes.starts_with(&[0xFF, 0xD8]) {
            "image/jpeg"
        } else {
            "image/png"
        };
        format!(
            "data:{kind};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    });
    let mut uploads: Vec<Upload> = publish::uploads(root)
        .into_iter()
        .filter(|u| u.target == target)
        .collect();
    uploads.reverse();
    // A damaged package or journal is said, not shown as empty.
    let damaged = publish::read_packages(root)
        .and(publish::read_uploads(root))
        .err();
    PackageView {
        target: target.into(),
        problem: damaged.or_else(|| publish::package_problem(&package)),
        thumbnail_size: thumbnail.as_deref().and_then(publish::image_size),
        thumbnail_data,
        package,
        uploads,
        chapters: None,
    }
}

pub fn publish_package_impl(
    state: &AppState,
    project_handle: &str,
    target: String,
) -> Result<PackageView, String> {
    let root = project_root(state, project_handle)?;
    Ok(view_with_chapters(state, project_handle, &root, &target))
}

pub fn publish_package_save_impl(
    state: &AppState,
    project_handle: &str,
    target: String,
    package: Package,
) -> Result<PackageView, String> {
    let root = with_root(state, project_handle, |root| {
        publish::save_package(root, &target, package)?;
        crate::faceless::sync_package(root)?;
        Ok(root.to_path_buf())
    })?;
    Ok(view_with_chapters(state, project_handle, &root, &target))
}

/// Marks what an agent just set (PUB-4): `fields` of `target`'s package.
pub fn publish_mark_agent_impl(
    state: &AppState,
    project_handle: &str,
    target: &str,
    fields: &[&str],
) -> Result<(), String> {
    with_root(state, project_handle, |root| {
        publish::mark_fields(root, target, fields, true)
    })
}

/// The channel uploads go to, by the name read last; `ask` Zernio when it is not known. A
/// video of a channel with its own YouTube account goes there, named with the channel.
pub fn upload_channel(ask: bool, root: Option<&Path>) -> Option<String> {
    if let Some(channel) = root
        .and_then(crate::channels::of_project)
        .and_then(|id| crate::channels::get(&config(), &id))
    {
        if channel.accounts.youtube.is_some() {
            let name = channel
                .accounts
                .youtube_name
                .as_deref()
                .unwrap_or("its YouTube account");
            return Some(format!("{name} (the channel {})", channel.name));
        }
    }
    let settings = publish::settings(&config());
    settings.channel?;
    Some(settings.channel_name.unwrap_or_else(|| {
        if !ask {
            return "the channel picked in Accounts".into();
        }
        let accounts = publish_accounts_impl();
        let id = accounts.channel.as_ref();
        accounts
            .channels
            .iter()
            .find(|c| Some(&c.id) == id)
            .map_or("the channel picked in Accounts".into(), |c| c.name.clone())
    }))
}

/// What is known of an export before it goes: its length and size, read from the file.
pub fn file_facts(file: &Path) -> places::Facts {
    let info = crate::media::ffmpeg::probe_video(file).ok();
    places::Facts {
        duration_us: crate::media::ffmpeg::duration_us(file).ok(),
        width: info.as_ref().map(|i| i.width),
        height: info.as_ref().map(|i| i.height),
    }
}

/// Each place's check of `target` going out with `release` (STU-10), with the file's facts
/// when there is one. Nothing is sent.
pub fn publish_checks_impl(
    state: &AppState,
    project_handle: &str,
    target: String,
    file: Option<String>,
    release: Release,
) -> Result<Vec<places::Check>, String> {
    let root = project_root(state, project_handle)?;
    let package = publish::package(&root, &target);
    let facts = file
        .as_deref()
        .map(|f| file_facts(Path::new(f)))
        .unwrap_or_default();
    Ok(Place::ALL
        .into_iter()
        .map(|place| places::check(place, &package, facts, &release))
        .collect())
}

/// The account `place` goes to, by the name read last.
pub fn place_account(place: Place) -> Option<String> {
    let (id, name) = publish::settings(&config()).account(place)?;
    Some(name.unwrap_or(id))
}

/// An agent's upload, for the user to look over and start (PUB-4).
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadAsk {
    pub project_handle: String,
    pub target: String,
    pub file: String,
    pub release: Release,
    /// Where it goes; YouTube when the agent named none.
    pub places: Vec<Place>,
}

/// Checks an agent's upload as far as it can be without sending anything.
pub fn upload_ask(
    state: &AppState,
    project_handle: &str,
    target: String,
    file: String,
    release: Release,
    places: Vec<Place>,
) -> Result<UploadAsk, String> {
    if !Path::new(&file).is_file() {
        return Err(format!("{file} is not there: export the video first"));
    }
    let mut places = places;
    places.sort();
    places.dedup();
    if places.is_empty() {
        places.push(Place::Youtube);
    }
    let root = project_root(state, project_handle)?;
    let package = publish::package(&root, &target);
    let facts = file_facts(Path::new(&file));
    for place in &places {
        let check = places::check(*place, &package, facts, &release);
        if let Some(problem) = check.problems.first() {
            return Err(format!("{}: {problem}", place.name()));
        }
    }
    if let Release::Scheduled { at } = &release {
        if *at <= chrono::Utc::now() {
            return Err("That time has passed: schedule a later one".into());
        }
    }
    Ok(UploadAsk {
        project_handle: project_handle.into(),
        target,
        file,
        release,
        places,
    })
}

/// `file`, when it is a finished export of the open project: what the upload page may play.
pub fn exported_file(
    state: &AppState,
    project_handle: &str,
    file: &str,
) -> Result<PathBuf, String> {
    let ours = super::export_deliveries_impl(state, project_handle.into())?
        .iter()
        .any(|d| d.delivery.output_path.as_deref() == Some(file));
    ours.then(|| PathBuf::from(file))
        .ok_or_else(|| "That file is not an export of this project".into())
}

/// Saves `bytes` as project `handle`'s thumbnail for `target`, if it is still the open project.
fn save_thumbnail(
    state: &AppState,
    handle: &str,
    target: &str,
    bytes: &[u8],
) -> Result<PackageView, String> {
    let root = with_root(state, handle, |root| {
        // The one it replaces stays on the Thumbnails page (PUB-3).
        let _ = publish::drawings::adopt(root, target);
        publish::set_thumbnail(root, target, bytes)?;
        publish::mark_fields(root, target, &["thumbnail"], false)?;
        crate::faceless::sync_package(root)?;
        Ok(root.to_path_buf())
    })?;
    Ok(view_with_chapters(state, handle, &root, target))
}

/// The thumbnail from an image file.
pub fn publish_thumbnail_file_impl(
    state: &AppState,
    project_handle: &str,
    target: String,
    path: String,
) -> Result<PackageView, String> {
    project_root(state, project_handle)?;
    let bytes = std::fs::read(&path).map_err(|e| format!("{path}: {e}"))?;
    save_thumbnail(state, project_handle, &target, &bytes)
}

/// A thumbnail drawn by an image model, kept as the package's.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailGenerated {
    pub view: PackageView,
    pub model: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// What to look at before using it.
    pub notes: Vec<String>,
}

/// The thumbnail drawn from `brief` in the project's style (its colours, thumbnail rules and
/// thumbnail references) by an image model on the user's OpenRouter key (PUB-1). Paid: about
/// 4 cents with the default model.
pub fn publish_thumbnail_generate_impl(
    state: &AppState,
    project_handle: &str,
    target: String,
    brief: String,
    photos: Vec<String>,
    model: Option<String>,
) -> Result<ThumbnailGenerated, String> {
    let draw = publish::generate::OpenRouter::from_keychain().ok_or(
        "Generating a thumbnail needs an OpenRouter key: set it in transcription settings",
    )?;
    let photos = crate::photo_library::picked(&crate::photo_library::dir(), &photos)?;
    let (mut made, note) = publish::generate::improving(&draw, |draw| {
        thumbnail_generate_with(state, project_handle, target, &brief, &photos, model, draw)
    })?;
    made.notes.insert(0, note);
    Ok(made)
}

fn thumbnail_generate_with(
    state: &AppState,
    project_handle: &str,
    target: String,
    brief: &str,
    photos: &crate::photo_library::Picked,
    model: Option<String>,
    draw: &dyn publish::generate::Draw,
) -> Result<ThumbnailGenerated, String> {
    // The style is read while the project is open; the drawing (seconds) runs without locks.
    let (style, root) = {
        let guard = state.opened_project.lock();
        let reader = guard
            .as_ref()
            .ok_or(crate::mcp::tools::NO_PROJECT_MESSAGE)?;
        if reader.summary.project_handle != project_handle {
            return Err(OTHER_PROJECT.into());
        }
        (
            crate::style::of(reader.document()),
            reader.root().to_path_buf(),
        )
    };
    let model = model
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| publish::generate::DEFAULT_MODEL.into());
    let folder = crate::style::store::folder_of(&style);
    let made = if photos.looks.is_empty() {
        let things = &photos.things;
        publish::generate::generate(brief, &style, folder.as_deref(), things, &model, draw)?
    } else {
        let ask = publish::generate::Ask {
            brief,
            photos: &photos.things,
            looks: &photos.looks,
            ..Default::default()
        };
        publish::generate::draw_ask(&ask, &style, folder.as_deref(), &model, draw)?
    };
    crate::spend::record(&root, "Thumbnail", "OpenRouter", made.cost_usd, brief);
    // It stays on the Thumbnails page when another is chosen later (PUB-3).
    let about = publish::drawings::About {
        asked: brief.trim().into(),
        pictures: photos.things.iter().map(|p| p.0.clone()).collect(),
        cost_usd: made.cost_usd,
        notes: made.notes.clone(),
        ..Default::default()
    };
    let drawn = publish::drawings::Kind::Drawn;
    publish::drawings::keep(&root, &target, drawn, about, &made.bytes)?;
    // Made the thumbnail only if the project is still the one it was drawn for (GAP-011).
    let view = save_thumbnail(state, project_handle, &target, &made.bytes)?;
    Ok(ThumbnailGenerated {
        view,
        model,
        cost_usd: made.cost_usd,
        notes: made.notes,
    })
}

/// How wide a thumbnail drawn from a `w`×`h` picture is: at most 1920 on its long side and
/// never wider than the picture.
fn thumbnail_width(w: u32, h: u32) -> u32 {
    let long = w.max(h).max(1);
    let scale = (1920.0 / long as f64).min(1.0);
    ((w as f64 * scale).round() as u32).max(2)
}

/// The thumbnail from a frame of the exported video.
pub fn publish_thumbnail_frame_impl(
    state: &AppState,
    project_handle: &str,
    target: String,
    file: String,
    at_us: u64,
) -> Result<PackageView, String> {
    project_root(state, project_handle)?;
    // At the file's own size or less: a short's 1080×1920 is not blown up to 1920 wide.
    let width = crate::media::ffmpeg::probe_video(Path::new(&file))
        .map(|info| thumbnail_width(info.width, info.height))
        .unwrap_or(1920);
    let bytes = crate::media::ffmpeg::frame_jpeg(Path::new(&file), at_us, width)?;
    save_thumbnail(state, project_handle, &target, &bytes)
}

/// The thumbnail from a frame of the edit as it is now (graphics drawn), no export needed:
/// the video's timeline, or short `target`'s own.
pub fn publish_thumbnail_edit_impl(
    state: &AppState,
    project_handle: &str,
    target: String,
    at_us: u64,
) -> Result<PackageView, String> {
    let bytes = edit_frame(state, project_handle, &target, at_us)?;
    // The frame was drawn from whatever was open: only keep it if that is still this project.
    save_thumbnail(state, project_handle, &target, &bytes)
}

/// The edit's frame at `at_us` as it is now, graphics drawn, as a PNG large enough for a
/// thumbnail.
pub(super) fn edit_frame(
    state: &AppState,
    project_handle: &str,
    target: &str,
    at_us: u64,
) -> Result<Vec<u8>, String> {
    project_root(state, project_handle)?;
    let short = (target != "video").then_some(target);
    crate::mcp::frames::wait_for_graphics(state, short, at_us, at_us)?;
    // A short is drawn at its own 1080×1920, the video at its canvas's size.
    let (w, h) = match short {
        Some(_) => (1080, 1920),
        None => {
            let opened = state.opened_project.lock();
            let reader = opened
                .as_ref()
                .ok_or(crate::mcp::tools::NO_PROJECT_MESSAGE)?;
            reader.document().layout.preview_dimensions()?
        }
    };
    let (frame, _) = crate::mcp::frames::render(state, short, at_us, thumbnail_width(w, h))?;
    crate::mcp::frames::png(&frame)
}

/// Uploads a finished export with its package to the chosen channel.
/// The project is fixed when the upload starts: it finishes for that project even if another
/// is opened meanwhile.
pub fn publish_upload_impl(
    state: &AppState,
    project_handle: &str,
    target: String,
    file: String,
    release: Release,
    place: Place,
    progress: &dyn Fn(&str),
) -> Result<Upload, String> {
    let root = project_root(state, project_handle)?;
    let (key, _) = key().ok_or("Connect Zernio first: Settings → Accounts")?;
    let web = zernio::Web::new(key)?;
    upload_with(
        &root,
        &zernio::Client { http: &web },
        &target,
        &file,
        release,
        place,
        progress,
    )
}

/// [`publish_upload_impl`] with its Zernio client given (tests answer from fixtures).
pub fn upload_with(
    root: &Path,
    client: &zernio::Client,
    target: &str,
    file: &str,
    release: Release,
    place: Place,
    progress: &dyn Fn(&str),
) -> Result<Upload, String> {
    let root = root.to_path_buf();
    let settings = publish::settings(&config());
    // A video of a channel goes to that channel's own account for the place, when it names
    // one (STU-9); else to the one picked in Accounts.
    let own = crate::channels::of_project(&root)
        .and_then(|id| crate::channels::get(&config(), &id))
        .and_then(|c| match place {
            Place::Youtube => c.accounts.youtube,
            Place::Tiktok => c.accounts.tiktok,
            Place::Instagram => c.accounts.instagram,
        });
    let (account, _) = own
        .map(|id| (id, None))
        .or_else(|| settings.account(place))
        .ok_or(match place {
            Place::Youtube => "Pick the YouTube channel first: Settings → Accounts".to_string(),
            other => format!(
                "Pick the {} account first: Settings → Accounts",
                other.name()
            ),
        })?;
    let to = publish::Destination {
        place,
        account: &account,
        facts: file_facts(Path::new(file)),
    };
    let upload = publish::upload_to(
        &root,
        client,
        target,
        Path::new(file),
        release,
        &to,
        settings.category_id.as_deref().unwrap_or("28"),
        chrono::Utc::now(),
        &|package, release| release_check(&root, package, release),
        progress,
    )?;
    crate::faceless::record_upload(&root, &upload)?;
    // A faceless video goes on the made list, so its story is never made twice.
    if let Some(production) = crate::faceless::load(&root).filter(|_| place == Place::Youtube) {
        let kind = match (&upload.release, upload.visibility.as_deref()) {
            (_, Some("public")) | (Release::Scheduled { .. }, _) => "public",
            (Release::Draft, _) => "test",
            _ => "private",
        };
        let _ = crate::faceless::add_made(
            &config(),
            crate::faceless::Made {
                topic: production.topic,
                link: production.links.first().cloned(),
                format: production.format,
                project: root.to_string_lossy().into_owned(),
                kind: kind.into(),
                youtube: upload.youtube_id.clone(),
                at: chrono::Utc::now().to_rfc3339(),
            },
        );
    }
    Ok(upload)
}

/// A faceless video is checked again as it goes out (FCL-9): stale time words and changed
/// sources stop it. A draft reaches nobody, so it isn't checked; a scheduled one is checked
/// against its release time, its sources as they are now.
fn release_check(root: &Path, package: &Package, release: &Release) -> Result<(), String> {
    let release_at = match release {
        Release::Draft => return Ok(()),
        Release::Private => chrono::Utc::now(),
        Release::Scheduled { at } => *at,
    };
    if crate::faceless::load(root).is_none() {
        return Ok(());
    }
    let own = crate::faceless::evidence::WebPages::new()?;
    let problems = match crate::faceless::treg::Web::from_keychain() {
        Some(treg) => {
            let pages = crate::faceless::evidence::WithTreg::new(own, treg);
            let problems = crate::faceless::release::check(
                root,
                &package.title,
                &package.description,
                release_at,
                &pages,
            );
            pages.record_spend(root, "Release check");
            problems
        }
        None => crate::faceless::release::check(
            root,
            &package.title,
            &package.description,
            release_at,
            &own,
        ),
    };
    if problems.is_empty() {
        return Ok(());
    }
    Err(format!(
        "Not uploaded: this faceless video no longer holds at its release.\n- {}\nChange \
         the wording, or fetch a changed source again and take out what it no longer backs \
         (then voice and export again if the script changed).",
        problems.join("\n- ")
    ))
}

pub fn publish_refresh_impl(
    state: &AppState,
    project_handle: &str,
    id: String,
) -> Result<Upload, String> {
    let root = project_root(state, project_handle)?;
    let (key, _) = key().ok_or("Connect Zernio first: Settings → Accounts")?;
    let web = zernio::Web::new(key)?;
    let upload = publish::refresh(&root, &zernio::Client { http: &web }, &id)?;
    // YouTube's id can arrive after the upload.
    crate::faceless::record_upload(&root, &upload)?;
    Ok(upload)
}

/// The posted video whose viewers are read (VIEW-1): the one at `link`, else the newest
/// YouTube upload of the video from here. Its YouTube id, the account it is on when known,
/// the file that went up and its title.
fn posted(
    root: &Path,
    link: Option<&str>,
) -> Result<(String, Option<String>, Option<String>, String), String> {
    let uploads = publish::uploads(root);
    let newest = uploads
        .iter()
        .filter(|u| u.place == Place::Youtube && u.target == "video" && u.youtube_id.is_some())
        .max_by_key(|u| u.attempted_at);
    if let Some(link) = link.map(str::trim).filter(|l| !l.is_empty()) {
        let id = zernio::video_id(
            &serde_json::json!({ "platformPostId": link, "platformPostUrl": link }),
        )
        .ok_or("That is not a YouTube video link")?;
        let up = uploads
            .iter()
            .find(|u| u.youtube_id.as_deref() == Some(id.as_str()));
        return Ok((
            id,
            up.map(|u| u.channel.clone()),
            up.map(|u| u.file.clone()),
            up.map(|u| u.title.clone()).unwrap_or_default(),
        ));
    }
    let up = newest.ok_or(
        "This video was not posted from here: paste its YouTube link to read where viewers left",
    )?;
    Ok((
        up.youtube_id.clone().unwrap_or_default(),
        Some(up.channel.clone()),
        Some(up.file.clone()),
        up.title.clone(),
    ))
}

/// The YouTube account of project `root` when its upload doesn't say: its channel's own,
/// else the one picked in Accounts.
fn youtube_account(root: &Path) -> Option<String> {
    crate::channels::of_project(root)
        .and_then(|id| crate::channels::get(&config(), &id))
        .and_then(|c| c.accounts.youtube)
        .or_else(|| {
            publish::settings(&config())
                .account(Place::Youtube)
                .map(|a| a.0)
        })
}

/// The newest posted video's drops and the retention review's guesses, on the edit now.
/// Reads only what is kept; [`viewers_fetch_impl`] asks YouTube.
pub fn viewers_impl(
    state: &AppState,
    project_handle: &str,
) -> Result<publish::viewers::ViewersView, String> {
    let opened = state.opened_project.lock();
    let reader = opened
        .as_ref()
        .ok_or(crate::mcp::tools::NO_PROJECT_MESSAGE)?;
    super::require_handle(reader, project_handle)?;
    Ok(viewers_view(reader.root(), reader.document(), None))
}

/// The view of curve `id`, else of the newest read.
fn viewers_view(
    root: &Path,
    now: &crate::project::revision::EditDocument,
    id: Option<&str>,
) -> publish::viewers::ViewersView {
    use crate::publish::viewers;
    let lines = crate::transcript::speech::Speech::read(root, now, None)
        .map(|speech| crate::ai::chapters::lines_of(&speech))
        .unwrap_or_default();
    let guesses = viewers::guesses(root)
        .iter()
        .filter_map(|g| {
            let (start_us, end_us) = viewers::guess_now(g, now)?;
            Some(viewers::GuessMark {
                start_us,
                end_us,
                kind: g.kind.clone(),
                why: g.why.clone(),
                words: viewers::words_in(&lines, start_us, end_us),
                right: None,
            })
        })
        .collect();
    let curve = match id {
        Some(id) => viewers::curves(root).remove(id),
        None => viewers::latest(root),
    };
    let exported = crate::export::changes::load(root);
    let mut notes = Vec::new();
    // The posted video's times move to the edit now through the export it was made from.
    let through = match (&curve, exported) {
        (None, _) => None,
        (Some(c), Some(e)) if c.file.is_none() || c.file == e.output_path => {
            if c.file.is_none() && e.document.revision != now.revision {
                notes.push(
                    "Its times are moved through the last video export: if another export                      was posted, they may be off"
                        .to_string(),
                );
            }
            let length = e.document.duration_us();
            if c.duration_us > 0 && c.duration_us.abs_diff(length) > 2_000_000 {
                notes.push(format!(
                    "The posted video is {}, the last export {}: check it is this video",
                    crate::export::changes::clock(c.duration_us),
                    crate::export::changes::clock(length)
                ));
            }
            Some(e.document)
        }
        (Some(_), _) => {
            notes.push(
                "The edit this video was made from is no longer kept: the marks are at the                  posted video's own times, and may be off where the edit changed since"
                    .to_string(),
            );
            None
        }
    };
    let to_now = |t: u64| match &through {
        Some(was) if was.revision != now.revision => {
            crate::export::changes::old_to_now(was, now, t)
        }
        _ => t.min(now.duration_us()),
    };
    let words = |a: u64, b: u64| viewers::words_in(&lines, a, b);
    let mut view = viewers::view(curve.as_ref(), &to_now, &words, guesses);
    view.notes.extend(notes);
    view
}

/// Asks YouTube, through Zernio, where viewers left the posted video (`link`, else the newest
/// upload of the video from here), keeps it, and returns the view. A curve read in the last
/// hour is used again.
pub fn viewers_fetch_impl(
    state: &AppState,
    project_handle: &str,
    link: Option<String>,
) -> Result<publish::viewers::ViewersView, String> {
    use crate::publish::viewers;
    let root = project_root(state, project_handle)?;
    let (id, account, file, title) = posted(&root, link.as_deref())?;
    let now = chrono::Utc::now();
    let kept = viewers::curves(&root).remove(&id);
    if !kept.as_ref().is_some_and(|c| viewers::fresh(c, now)) {
        let account = account
            .or_else(|| youtube_account(&root))
            .ok_or("Pick the YouTube channel first: Settings → Accounts")?;
        let (key, _) = key().ok_or("Connect Zernio first: Settings → Accounts")?;
        let web = zernio::Web::new(key)?;
        let mut curve = viewers::fetch(&zernio::Client { http: &web }, &account, &id, now)?;
        curve.file = file;
        if curve.title.is_empty() {
            curve.title = title;
        }
        viewers::save_curve(&root, &curve)?;
    }
    let opened = state.opened_project.lock();
    let reader = opened
        .as_ref()
        .ok_or(crate::mcp::tools::NO_PROJECT_MESSAGE)?;
    super::require_handle(reader, project_handle)?;
    Ok(viewers_view(reader.root(), reader.document(), Some(&id)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceless::{self, Format};

    /// VIEW-1: the video read is a pasted link, else the newest YouTube upload of the video
    /// (not a short's, not one without its YouTube id yet).
    #[test]
    fn the_posted_video_is_the_link_else_the_newest_upload_of_the_video() {
        let dir = tempfile::tempdir().unwrap();
        let err = posted(dir.path(), None).unwrap_err();
        assert!(err.contains("paste its YouTube link"), "{err}");
        let (id, account, file, _) =
            posted(dir.path(), Some("https://youtu.be/abcdefghijk")).unwrap();
        assert_eq!((id.as_str(), account, file), ("abcdefghijk", None, None));
        assert!(posted(dir.path(), Some("https://example.com/x")).is_err());
        let upload = |id: &str, target: &str, yt: Option<&str>, minutes: i64| Upload {
            id: id.into(),
            target: target.into(),
            place: Place::Youtube,
            file: format!("/out/{id}.mp4"),
            title: id.into(),
            package_digest: String::new(),
            channel: "acc".into(),
            release: Release::Private,
            key: id.into(),
            attempted_at: chrono::Utc::now() + chrono::Duration::minutes(minutes),
            status: "published".into(),
            post_id: None,
            youtube_id: yt.map(str::to_string),
            visibility: None,
            error: None,
            link: None,
        };
        let journal = vec![
            upload("old", "video", Some("aaaaaaaaaaa"), 0),
            upload("short", "s1", Some("bbbbbbbbbbb"), 5),
            upload("pending", "video", None, 9),
            upload("new", "video", Some("ccccccccccc"), 3),
        ];
        crate::files::save_json(&dir.path().join("publish/uploads.json"), &journal).unwrap();
        let (id, account, file, title) = posted(dir.path(), None).unwrap();
        assert_eq!(id, "ccccccccccc");
        assert_eq!(account.as_deref(), Some("acc"));
        assert_eq!(file.as_deref(), Some("/out/new.mp4"));
        assert_eq!(title, "new");
        // A link to an upload from here knows its account and file.
        let (_, account, file, _) = posted(dir.path(), Some("aaaaaaaaaaa")).unwrap();
        assert_eq!(
            (account.as_deref(), file.as_deref()),
            (Some("acc"), Some("/out/old.mp4"))
        );
    }

    #[test]
    fn a_thumbnail_is_never_drawn_wider_than_its_picture() {
        assert_eq!(thumbnail_width(1920, 1080), 1920);
        assert_eq!(thumbnail_width(3840, 2160), 1920);
        assert_eq!(thumbnail_width(1080, 1920), 1080);
        assert_eq!(thumbnail_width(2160, 3840), 1080);
        assert_eq!(thumbnail_width(1280, 720), 1280);
        assert_eq!(thumbnail_width(720, 1280), 720);
    }

    /// GAP-011: a publish call made for project A while B is open is refused and writes
    /// nothing to either; the same call for B goes through.
    #[test]
    fn publish_calls_for_another_project_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let a = faceless::create(dir.path(), "Project A", Format::Short, &[]).unwrap();
        let b = faceless::create(dir.path(), "Project B", Format::Short, &[]).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, a.to_string_lossy().into()).unwrap();
        let handle_a = open_handle(state).unwrap();
        super::super::open_project_impl(state, b.to_string_lossy().into()).unwrap();
        let handle_b = open_handle(state).unwrap();
        assert_ne!(handle_a, handle_b);
        let package = Package {
            title: "Meant for A".into(),
            ..Default::default()
        };
        let image = concat!(env!("CARGO_MANIFEST_DIR"), "/icons/128x128.png").to_string();
        let stale = [
            publish_package_impl(state, &handle_a, "video".into()).err(),
            publish_package_save_impl(state, &handle_a, "video".into(), package.clone()).err(),
            publish_thumbnail_file_impl(state, &handle_a, "video".into(), image.clone()).err(),
            publish_refresh_impl(state, &handle_a, "u1".into()).err(),
        ];
        for error in stale {
            assert_eq!(error.as_deref(), Some(OTHER_PROJECT));
        }
        for root in [&a, &b] {
            assert!(publish::packages(root).is_empty(), "{}", root.display());
        }
        let saved = publish_package_save_impl(state, &handle_b, "video".into(), package).unwrap();
        assert_eq!(saved.package.title, "Meant for A");
        assert!(publish::packages(&a).is_empty());
        assert_eq!(publish::package(&b, "video").title, "Meant for A");
    }

    /// A drawn picture answering for the image model.
    struct Drawer;

    impl publish::generate::Draw for Drawer {
        fn draw(
            &self,
            _model: &str,
            prompt: &str,
            _references: &[(String, Vec<u8>)],
            _aspect: &str,
        ) -> Result<publish::generate::Drawn, String> {
            assert!(
                prompt.contains("slanted in a serif"),
                "a faceless project's style is Afterglow"
            );
            let img = image::RgbImage::from_fn(1376, 768, |x, _| {
                image::Rgb(if x < 600 {
                    [28, 26, 22]
                } else {
                    [240, 233, 218]
                })
            });
            let mut bytes = Vec::new();
            image::DynamicImage::ImageRgb8(img)
                .write_to(
                    &mut std::io::Cursor::new(&mut bytes),
                    image::ImageFormat::Png,
                )
                .unwrap();
            Ok(publish::generate::Drawn {
                bytes,
                cost_usd: Some(0.07),
            })
        }
    }

    /// PUB-1: a generated thumbnail is drawn in the project's style and kept as the package's,
    /// 1280×720; a call for another project is refused before anything is drawn.
    #[test]
    fn a_generated_thumbnail_becomes_the_package_s() {
        let dir = tempfile::tempdir().unwrap();
        let root = faceless::create(dir.path(), "Robot", Format::Long, &[]).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        let opened = super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        super::super::preset::project_preset_set_impl(
            state,
            opened.project_handle.clone(),
            opened.revision,
            crate::preset::FACELESS_LONG.into(),
            super::super::preset::PresetTarget::Video,
        )
        .unwrap();
        let handle = open_handle(state).unwrap();
        let made = thumbnail_generate_with(
            state,
            &handle,
            "video".into(),
            "A robot mid-stride; WALKS FROM VIDEO",
            &Default::default(),
            None,
            &Drawer,
        )
        .unwrap();
        assert_eq!(made.view.thumbnail_size, Some((1280, 720)));
        assert_eq!(made.model, publish::generate::DEFAULT_MODEL);
        assert_eq!(made.cost_usd, Some(0.07));
        let spent = crate::spend::report(&crate::spend::load(&root));
        assert_eq!(spent.by_step["Thumbnail"].calls, 1);
        assert!(publish::thumbnail_path(&root, &publish::package(&root, "video")).is_some());
        let stale = thumbnail_generate_with(
            state,
            "other",
            "video".into(),
            "A robot and two words",
            &Default::default(),
            None,
            &Drawer,
        );
        assert_eq!(stale.err().as_deref(), Some(OTHER_PROJECT));
    }
}
