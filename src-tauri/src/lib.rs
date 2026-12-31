// Allowed crate-wide: long argument lists mirror the Tauri commands, nested types are spelled
// out where they are used, index loops read clearer in the DSP code, and the export's large
// error type is built once per export.
#![allow(
    clippy::too_many_arguments,
    clippy::type_complexity,
    clippy::needless_range_loop,
    clippy::result_large_err
)]

pub mod ai;
pub mod assemble;
pub mod bubble_hide;
pub mod captions;
pub mod channels;
pub mod chapters;
pub mod character_library;
pub mod check;
pub mod commands;
pub mod corrections;
pub mod cuda;
pub mod cursor;
pub mod directions;
pub mod dsp;
pub mod effects;
pub mod export;
pub mod face;
pub mod faceless;
pub mod files;
pub mod find;
pub mod fixtures;
pub mod graphic_sounds;
pub mod graphics;
pub mod hand_edit;
pub mod home;
pub mod hype;
pub mod ids;
pub mod image_library;
pub mod jobs;
pub mod joins;
pub mod layouts;
pub mod limits;
pub mod live;
pub mod lively;
pub mod mcp;
pub mod media;
pub mod media_bin;
pub mod meme_library;
pub mod models;
pub mod moments;
pub mod music_library;
pub mod names;
pub mod notes;
pub mod own_library;
pub mod parts;
mod perf;
pub mod photo_library;
pub mod playback;
pub mod preset;
#[cfg(test)]
mod preview_mock;
pub mod project;
pub mod proposals;
pub mod publish;
pub mod ranges;
pub mod recorder;
pub mod reframe;
pub mod render;
pub mod render_cli;
pub mod said_twice;
pub mod script;
pub mod secrets;
pub mod self_test;
pub mod sequence;
pub mod shorts;
#[cfg(test)]
mod smoke;
pub mod sound_effects;
pub mod sound_library;
pub mod source_notes;
pub mod source_search;
pub mod spend;
pub mod stale;
pub mod stock;
pub mod style;
pub mod suggestions;
pub mod take_short;
pub mod telemetry;
pub mod tied;
pub mod timeline;
pub mod tracking;
pub mod transcript;
pub mod try_take;
pub mod under_take;
pub mod video_research;
pub mod web_video;
pub mod window_crop;
pub mod zoom;

#[cfg(feature = "tauri-app")]
use commands::*;
#[cfg(feature = "tauri-app")]
use tauri::{Manager, State};

/// Set to `webview` to send preview frames to the page as JPEGs on Windows and macOS, as before
/// the preview was drawn into the window.
#[cfg(feature = "tauri-app")]
const PREVIEW_ENV: &str = "AEROEDITS_PREVIEW";

/// What the preview draws into: on Windows the window itself under a webview made transparent,
/// on macOS a view of ours below that webview; `None` where preview frames go to the webview
/// instead.
#[cfg(feature = "tauri-app")]
fn preview_target(
    app: &tauri::AppHandle,
    window_label: &str,
) -> Result<Option<render::present::WindowTarget>, String> {
    let window = app
        .get_webview_window(window_label)
        .ok_or_else(|| format!("Unknown window label: {window_label}"))?;
    #[cfg(windows)]
    {
        if std::env::var(PREVIEW_ENV).is_ok_and(|v| v.trim().eq_ignore_ascii_case("webview")) {
            return Ok(None);
        }
        // Only the page's own backgrounds hide the window now; it clears them over the
        // preview once it sees the `underlay` surface.
        window
            .as_ref()
            .set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)))
            .map_err(|e| format!("Could not make the page transparent: {e}"))?;
        Ok(Some(std::sync::Arc::new(window)))
    }
    #[cfg(target_os = "macos")]
    {
        if std::env::var(PREVIEW_ENV).is_ok_and(|v| v.trim().eq_ignore_ascii_case("webview")) {
            return Ok(None);
        }
        match layer_under_page(&window) {
            Ok(layer) => Ok(Some(layer)),
            Err(e) => {
                eprintln!("[preview] cannot draw under the page, using the webview: {e}");
                Ok(None)
            }
        }
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = window;
        Ok(None)
    }
}

/// Makes the page see-through where it paints no background and puts the preview's layer below
/// it. Tauri runs this at once on the main thread, where `preview_attach` is.
#[cfg(all(feature = "tauri-app", target_os = "macos"))]
fn layer_under_page(
    window: &tauri::WebviewWindow,
) -> Result<render::present::WindowTarget, String> {
    let (sender, layer) = std::sync::mpsc::channel();
    window
        .with_webview(move |webview| {
            // SAFETY: Tauri's live WKWebView, on the main thread.
            let _ = sender.send(unsafe { render::underlay_macos::layer_under(webview.inner()) });
        })
        .map_err(|e| format!("Could not reach the webview: {e}"))?;
    let layer = layer
        .try_recv()
        .map_err(|_| "The webview did not answer".to_string())??;
    window
        .as_ref()
        .set_background_color(Some(tauri::webview::Color(0, 0, 0, 0)))
        .map_err(|e| format!("Could not make the page transparent: {e}"))?;
    Ok(layer)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn open_project(
    app: tauri::AppHandle,
    path: String,
) -> Result<project::OpenedProject, String> {
    let app_handle = app.clone();
    let opened = tauri::async_runtime::spawn_blocking(move || {
        commands::open_project_impl(&app_handle.state::<AppState>(), path)
    })
    .await
    .map_err(|e| e.to_string())??;

    if let Some(window) = app.get_webview_window("main") {
        let title = commands::window_title_for_project(Some(&opened.name));
        let _ = window.set_title(&title);
    }

    Ok(opened)
}

/// Makes a project folder (in `location`, or the default projects folder) and opens it. With
/// `recording`, the project edits that recording folder without writing to it; without, it
/// starts empty.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_create(
    app: tauri::AppHandle,
    name: String,
    location: Option<String>,
    recording: Option<String>,
    channel: Option<String>,
) -> Result<project::OpenedProject, String> {
    let app_handle = app.clone();
    let opened = tauri::async_runtime::spawn_blocking(move || {
        commands::create_project_impl(
            &app_handle.state::<AppState>(),
            &name,
            location.as_deref(),
            recording.as_deref(),
            channel.as_deref(),
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Some(window) = app.get_webview_window("main") {
        let title = commands::window_title_for_project(Some(&opened.name));
        let _ = window.set_title(&title);
    }
    Ok(opened)
}

/// The faceless productions in the Faceless folder, newest first.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn faceless_list() -> Result<Vec<faceless::ProductionSummary>, String> {
    tauri::async_runtime::spawn_blocking(commands::faceless::faceless_list_impl)
        .await
        .map_err(|e| e.to_string())
}

/// The videos already made, so no story is made twice.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_made() -> Vec<faceless::Made> {
    commands::faceless::faceless_made_impl()
}

/// Makes a faceless production for `topic` in genre `preset` (default the explainer); opens it.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn faceless_create(
    app: tauri::AppHandle,
    topic: String,
    format: faceless::Format,
    links: Option<Vec<String>>,
    preset: Option<String>,
) -> Result<commands::faceless::FacelessCreated, String> {
    let app_handle = app.clone();
    let created = tauri::async_runtime::spawn_blocking(move || {
        commands::faceless::faceless_create_impl(
            &app_handle.state::<AppState>(),
            topic,
            format,
            links.unwrap_or_default(),
            preset,
        )
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Some(window) = app.get_webview_window("main") {
        let title = commands::window_title_for_project(Some(&created.opened.name));
        let _ = window.set_title(&title);
    }
    Ok(created)
}

/// Searches the web for stories with the channel profile (about a minute).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn faceless_discover() -> Result<commands::faceless::DiscoverResult, String> {
    tauri::async_runtime::spawn_blocking(|| commands::faceless::faceless_discover_impl(&|_, _| {}))
        .await
        .map_err(|e| e.to_string())?
}

/// The stories found so far, grouped and ranked.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn faceless_ideas(
    days: Option<i64>,
    limit: Option<usize>,
    format: Option<faceless::Format>,
) -> Result<commands::faceless::IdeasView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::faceless::faceless_ideas_impl(days, limit, format.unwrap_or_default())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Sets stories aside so they leave the ideas (or brings them back).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_set_aside(ids: Vec<u64>, aside: bool) -> Result<(), String> {
    commands::faceless::faceless_set_aside_impl(&ids, aside)
}

/// The user's own read of a story (importance, fit), blended into the ranking.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_triage(reads: Vec<commands::faceless::Triage>) -> Result<usize, String> {
    commands::faceless::faceless_triage_impl(reads, "you")
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_pin(id: u64, pinned: bool) -> Result<(), String> {
    commands::faceless::faceless_pin_impl(id, pinned)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_separate(id: u64, separate: bool) -> Result<(), String> {
    commands::faceless::faceless_separate_impl(id, separate)
}

/// Checks demand for the top of a ranking through Treg (a few cents for ten stories).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn faceless_demand(
    format: faceless::Format,
    top: Option<usize>,
) -> Result<commands::faceless::DemandResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::faceless::faceless_demand_impl(format, top.unwrap_or(10))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Keywords around a seed with their Google volume and trend (Treg, about 2 cents).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn keyword_suggestions(seed: String) -> Result<Vec<faceless::treg::Keyword>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::faceless::keyword_suggestions_impl(&seed).map(|(k, _)| k)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The watchlist: tracked X accounts, YouTube channels, TikTok and Instagram creators.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_watchlist() -> Result<Vec<faceless::watch::Watched>, String> {
    commands::faceless::faceless_watchlist_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_watch_add(
    platform: String,
    handle: String,
    group: Option<String>,
    name: Option<String>,
    followers: Option<f64>,
) -> Result<(), String> {
    commands::faceless::faceless_watch_add_impl(
        &platform,
        &handle,
        group.as_deref(),
        name.as_deref().unwrap_or_default(),
        followers.unwrap_or(0.0),
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_watch_remove(platform: String, handle: String) -> Result<(), String> {
    commands::faceless::faceless_watch_remove_impl(&platform, &handle)
}

/// X accounts the tracked ones follow, as suggestions (Treg, about half a cent).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn faceless_suggest_x() -> Result<Vec<faceless::watch::Candidate>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        commands::faceless::faceless_suggest_x_impl().map(|(c, _)| c)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// TikTok or Instagram creators on the channel's topics, as suggestions (Treg, about a cent).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn faceless_find_creators(
    platform: String,
) -> Result<Vec<faceless::watch::Candidate>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::faceless::faceless_find_creators_impl(&platform, None).map(|(c, _)| c)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Joins stories into another story's group (one event worded differently).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_join(ids: Vec<u64>, to: u64) -> Result<(), String> {
    commands::faceless::faceless_join_impl(&ids, to)
}

/// The open production's script with its check, cited facts and review, or nothing yet.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_script_get(
    state: tauri::State<'_, AppState>,
) -> Result<Option<commands::faceless::ScriptView>, String> {
    commands::faceless::faceless_script_get_impl(&state)
}

/// The open production's research, or nothing yet.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_dossier(
    state: tauri::State<'_, AppState>,
) -> Result<Option<faceless::evidence::Dossier>, String> {
    commands::faceless::faceless_dossier_impl(&state)
}

/// Voices the open production's script, puts it on the timeline and transcribes it.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn faceless_voice(
    app: tauri::AppHandle,
    redo: Option<Vec<usize>>,
    draft: Option<bool>,
) -> Result<commands::faceless::VoiceResult, String> {
    use tauri::Emitter;
    blocking(move || {
        let emitter = app.clone();
        commands::faceless::faceless_voice_impl(
            &app.state::<AppState>(),
            &app.state::<commands::transcript::TranscriptState>(),
            &redo.unwrap_or_default(),
            draft.unwrap_or(false),
            &mut |fraction, message| {
                let _ = emitter.emit(
                    "faceless-voice-progress",
                    serde_json::json!({ "fraction": fraction, "message": message }),
                );
            },
        )
    })
    .await
}

/// The open production's narration, if voiced.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_voice_get(
    state: tauri::State<'_, AppState>,
) -> Result<Option<faceless::voice::Voice>, String> {
    commands::faceless::faceless_voice_get_impl(&state)
}

/// Checks the open production's graphics (and with `fill`, stretches each to meet the next).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn faceless_visuals(
    app: tauri::AppHandle,
    fill: Option<bool>,
) -> Result<commands::faceless::VisualsResult, String> {
    blocking(move || {
        commands::faceless::faceless_visuals_impl(&app.state::<AppState>(), fill.unwrap_or(false))
    })
    .await
}

/// The open production's last visuals check.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_visuals_get(
    state: tauri::State<'_, AppState>,
) -> Result<Option<faceless::visuals::Visuals>, String> {
    commands::faceless::faceless_visuals_get_impl(&state)
}

/// The user listened and the narration is right.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_voice_accept(
    state: tauri::State<'_, AppState>,
    narration: String,
) -> Result<commands::faceless::VoiceResult, String> {
    commands::faceless::faceless_voice_accept_impl(&state, Some(&narration))
}

/// The Zernio connection and its YouTube channels (reads them from Zernio).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_accounts() -> Result<commands::publish::Accounts, String> {
    tauri::async_runtime::spawn_blocking(commands::publish::publish_accounts_impl)
        .await
        .map_err(|e| e.to_string())
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_set_key(key: String) -> Result<commands::publish::Accounts, String> {
    tauri::async_runtime::spawn_blocking(move || commands::publish::publish_set_key_impl(key))
        .await
        .map_err(|e| e.to_string())?
}

/// Saves the Treg key (research: X, Reddit, web search, PDFs) in the keychain.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn treg_set_key(key: String) -> Result<Option<String>, String> {
    commands::faceless::treg_set_key_impl(key)?;
    Ok(commands::faceless::treg_key_source_impl())
}

/// Saves the Pexels key (stock footage and photos, FTG-6) in the keychain.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn pexels_set_key(key: String) -> Result<Option<String>, String> {
    stock_set_key(stock::PEXELS_KEY, &key)
}

/// Where the Pexels key comes from, or nothing when none is set.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn pexels_key_source() -> Option<String> {
    secrets::get(&transcript::settings::config_dir(), stock::PEXELS_KEY).map(|(_, s)| s.to_string())
}

/// Saves the Pixabay key (stock footage and photos, MEM-3) in the keychain.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn pixabay_set_key(key: String) -> Result<Option<String>, String> {
    stock_set_key(stock::PIXABAY_KEY, &key)
}

/// Where the Pixabay key comes from, or nothing when none is set.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn pixabay_key_source() -> Option<String> {
    secrets::get(&transcript::settings::config_dir(), stock::PIXABAY_KEY)
        .map(|(_, s)| s.to_string())
}

#[cfg(feature = "tauri-app")]
fn stock_set_key(spec: secrets::KeySpec, key: &str) -> Result<Option<String>, String> {
    let config = transcript::settings::config_dir();
    secrets::set(&config, spec, key)?;
    Ok(secrets::get(&config, spec).map(|(_, s)| s.to_string()))
}

/// Where the Treg key comes from (`keychain`, `environment`), or nothing when none is set.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn treg_key_source() -> Option<String> {
    commands::faceless::treg_key_source_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn publish_set_channel(channel: String) -> Result<(), String> {
    commands::publish::publish_set_channel_impl(channel)
}

/// Picks the TikTok or Instagram account a place goes to (STU-10); empty takes it away.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn publish_set_account(place: publish::Place, id: String) -> Result<(), String> {
    commands::publish::publish_set_account_impl(place, id)
}

/// What each place would refuse or do differently with this video (STU-10; reads the file).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_checks(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    file: Option<String>,
    release: publish::Release,
) -> Result<Vec<publish::places::Check>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::publish::publish_checks_impl(
            &app.state::<AppState>(),
            &project_handle,
            target,
            file,
            release,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// A video's title, description, tags and thumbnail, and its uploads.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn publish_package(
    state: tauri::State<'_, AppState>,
    project_handle: String,
    target: String,
) -> Result<commands::publish::PackageView, String> {
    commands::publish::publish_package_impl(&state, &project_handle, target)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn publish_package_save(
    state: tauri::State<'_, AppState>,
    project_handle: String,
    target: String,
    package: publish::Package,
) -> Result<commands::publish::PackageView, String> {
    commands::publish::publish_package_save_impl(&state, &project_handle, target, package)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_thumbnail_file(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    path: String,
) -> Result<commands::publish::PackageView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::publish::publish_thumbnail_file_impl(
            &app.state::<AppState>(),
            &project_handle,
            target,
            path,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_thumbnail_frame(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    file: String,
    at_us: u64,
) -> Result<commands::publish::PackageView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::publish::publish_thumbnail_frame_impl(
            &app.state::<AppState>(),
            &project_handle,
            target,
            file,
            at_us,
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The thumbnail from a frame of the edit as it is now.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_thumbnail_edit(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    at_us: u64,
) -> Result<commands::publish::PackageView, String> {
    blocking(move || {
        commands::publish::publish_thumbnail_edit_impl(
            &app.state::<AppState>(),
            &project_handle,
            target,
            at_us,
        )
    })
    .await
}

/// The photo library: the user's pictures for thumbnails (PUB-1).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn photos_list() -> Vec<photo_library::Photo> {
    photo_library::list(&photo_library::dir())
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn photo_add(
    path: String,
    label: String,
    kind: Option<photo_library::PhotoKind>,
    topic: Option<String>,
) -> Result<photo_library::Photo, String> {
    blocking(move || {
        commands::thumbnails::photo_add_impl(
            &path,
            &label,
            kind.unwrap_or_default(),
            &topic.unwrap_or_default(),
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn photo_remove(id: String) -> Result<photo_library::Photo, String> {
    photo_library::remove(&photo_library::dir(), &id)
}

/// The Thumbnails page (PUB-3): a video's drawings and which one it uses.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_studio(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
) -> Result<commands::thumbnails::StudioView, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_studio_impl(&state, &project_handle, &target)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_picture(
    app: tauri::AppHandle,
    project_handle: String,
    id: String,
    longest: Option<u32>,
) -> Result<String, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_picture_impl(&state, &project_handle, &id, longest)
    })
    .await
}

/// Draws thumbnails, or changes one; the video's own stays as it is (paid, OpenRouter).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_draw(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    ask: commands::thumbnails::DrawAsk,
) -> Result<commands::thumbnails::Drew, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_draw_impl(&state, &project_handle, &target, ask)
    })
    .await
}

/// A request for a drawing made better by the text model, for the user to read first.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_improve(
    app: tauri::AppHandle,
    project_handle: String,
    ask: commands::thumbnails::DrawAsk,
) -> Result<commands::thumbnails::ImprovedBrief, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_improve_impl(&state, &project_handle, ask)
    })
    .await
}

/// Makes a drawing the video's thumbnail; none takes it away.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_use(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    id: Option<String>,
) -> Result<commands::thumbnails::StudioView, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_use_impl(&state, &project_handle, &target, id.as_deref())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_remove(
    app: tauri::AppHandle,
    project_handle: String,
    id: String,
) -> Result<commands::thumbnails::StudioView, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_remove_impl(&state, &project_handle, &id)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_restore(
    app: tauri::AppHandle,
    project_handle: String,
    id: String,
) -> Result<commands::thumbnails::StudioView, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_restore_impl(&state, &project_handle, &id)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_add_file(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    path: String,
) -> Result<String, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_add_file_impl(&state, &project_handle, &target, &path)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_add_frame(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    at_us: u64,
) -> Result<String, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_add_frame_impl(&state, &project_handle, &target, at_us)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn photo_picture(id: String, longest: Option<u32>) -> Result<String, String> {
    blocking(move || commands::thumbnails::photo_picture_impl(&id, longest)).await
}

/// Keeps one of the video's thumbnails in the library, for every video.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn thumbnail_save(
    app: tauri::AppHandle,
    project_handle: String,
    id: String,
    label: String,
) -> Result<photo_library::Photo, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::thumbnail_save_impl(&state, &project_handle, &id, &label)
    })
    .await
}

/// Copies one of the library's pictures to a file the user chooses. False when they chose none.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn photo_save_as(app: tauri::AppHandle, id: String) -> Result<bool, String> {
    let name = photo_library::find(&photo_library::dir(), &id)?.file;
    let to = on_main_thread(app, move || {
        rfd::FileDialog::new()
            .set_title("Save the picture")
            .set_file_name(&name)
            .save_file()
    })
    .await?;
    let Some(to) = to else {
        return Ok(false);
    };
    blocking(move || photo_library::save_as(&photo_library::dir(), &id, &to)).await?;
    Ok(true)
}

/// One of the user's pictures changed with words, saved as a new one (paid, OpenRouter).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn photo_change(
    app: tauri::AppHandle,
    project_handle: Option<String>,
    id: String,
    words: String,
) -> Result<photo_library::Photo, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::photo_change_impl(&state, project_handle.as_deref(), &id, &words)
    })
    .await
}

/// A character drawn from several sides on gray, from the library's pictures of it (paid,
/// OpenRouter).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn photo_sheet(
    app: tauri::AppHandle,
    project_handle: Option<String>,
    ask: commands::thumbnails::SheetAsk,
) -> Result<photo_library::Photo, String> {
    blocking(move || {
        let state = app.state::<AppState>();
        commands::thumbnails::photo_sheet_impl(&state, project_handle.as_deref(), &ask)
    })
    .await
}

/// Gives a character of the cast its sheet as a look reference.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn character_from_sheet(id: String) -> Result<commands::characters::CharacterView, String> {
    blocking(move || {
        commands::characters::character_from_sheet_impl(
            &character_library::dir(),
            &photo_library::dir(),
            &id,
        )
    })
    .await
}

/// A YouTube video's thumbnail, kept as a look to copy.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn photo_add_link(url: String, topic: String) -> Result<photo_library::Photo, String> {
    blocking(move || commands::thumbnails::photo_add_link_impl(&url, &topic)).await
}

/// A YouTube channel's latest videos, to pick thumbnails from.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn photo_channel(url: String) -> Result<photo_library::Channel, String> {
    blocking(move || commands::thumbnails::photo_channel_impl(&url)).await
}

/// Settings › Characters (GEN-2): the series' cast.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn characters_list() -> Result<Vec<commands::characters::CharacterView>, String> {
    blocking(|| {
        Ok(commands::characters::characters_list_impl(
            &character_library::dir(),
        ))
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn character_pictures(id: String) -> Result<Vec<commands::characters::LookPicture>, String> {
    blocking(move || commands::characters::character_pictures_impl(&character_library::dir(), &id))
        .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn character_save(
    id: Option<String>,
    name: String,
    voice: String,
    note: String,
) -> Result<commands::characters::CharacterView, String> {
    blocking(move || {
        commands::characters::character_save_impl(
            &character_library::dir(),
            id.as_deref(),
            &name,
            &voice,
            &note,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn character_looks_add(
    id: String,
    paths: Vec<String>,
) -> Result<commands::characters::CharacterView, String> {
    blocking(move || {
        commands::characters::character_looks_add_impl(&character_library::dir(), &id, &paths)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn character_look_remove(
    id: String,
    look: String,
) -> Result<commands::characters::CharacterView, String> {
    blocking(move || {
        commands::characters::character_look_remove_impl(&character_library::dir(), &id, &look)
    })
    .await
}

/// The voices a character can pick (GEN-2).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn character_voices() -> Vec<faceless::voices::VoiceChoice> {
    commands::characters::character_voices_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn character_remove(id: String) -> Result<(), String> {
    commands::characters::character_remove_impl(&character_library::dir(), &id)
}

/// Look references for a character: PNG, JPEG, WebP or SVG pictures.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_look_pictures(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    on_main_thread(app, move || {
        rfd::FileDialog::new()
            .set_title("Choose look pictures")
            .add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "svg"])
            .pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    })
    .await
}

/// A thumbnail drawn from a brief in the project's style by an image model (paid, OpenRouter).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_thumbnail_generate(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    brief: String,
    photos: Option<Vec<String>>,
    model: Option<String>,
) -> Result<commands::publish::ThumbnailGenerated, String> {
    blocking(move || {
        commands::publish::publish_thumbnail_generate_impl(
            &app.state::<AppState>(),
            &project_handle,
            target,
            brief,
            photos.unwrap_or_default(),
            model,
        )
    })
    .await
}

/// English subtitles, title and description for a video spoken in another language (SUB-1).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_english(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    retitle: Option<bool>,
) -> Result<commands::publish::EnglishMade, String> {
    blocking(move || {
        commands::publish::publish_english_impl(
            &app.state::<AppState>(),
            &project_handle,
            target,
            retitle.unwrap_or(false),
        )
    })
    .await
}

/// Lets the upload page play `file`, a finished export of this project (PUB-4).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn export_playable(
    app: tauri::AppHandle,
    project_handle: String,
    file: String,
) -> Result<(), String> {
    blocking(move || {
        let state = app.state::<AppState>();
        let path = commands::publish::exported_file(&state, &project_handle, &file)?;
        app.asset_protocol_scope()
            .allow_file(path)
            .map_err(|e| e.to_string())
    })
    .await
}

/// Uploads a finished export to one place through Zernio (takes as long as the upload).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_upload(
    app: tauri::AppHandle,
    project_handle: String,
    target: String,
    file: String,
    release: publish::Release,
    place: Option<publish::Place>,
) -> Result<publish::Upload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::publish::publish_upload_impl(
            &app.state::<AppState>(),
            &project_handle,
            target,
            file,
            release,
            place.unwrap_or_default(),
            &|_| {},
        )
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_refresh(
    app: tauri::AppHandle,
    project_handle: String,
    id: String,
) -> Result<publish::Upload, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::publish::publish_refresh_impl(&app.state::<AppState>(), &project_handle, id)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The open project's production, or nothing for an ordinary project.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn faceless_status(state: tauri::State<'_, AppState>) -> Option<faceless::ProductionSummary> {
    commands::faceless::faceless_status_impl(&state)
}

/// Every project and recording searched for `query` (FIND-1, Home's search box). A newer search
/// from the same window stops one still running.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn find_everywhere(
    window: tauri::Window,
    query: String,
    recent: Vec<String>,
) -> Result<find::Results, String> {
    let latest = source_search::Latest::new(&format!("{}-find", window.label()));
    blocking(move || {
        let (projects, recordings) = find::everywhere(&recent);
        find::search(&projects, &recordings, &query, find::LIMIT_MAX, &|| {
            latest.replaced()
        })
    })
    .await
}

/// Home's videos, each with its stage (STU-2).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn home_videos(recent: Vec<String>) -> Result<Vec<home::HomeVideo>, String> {
    blocking(move || Ok(commands::home::home_videos_impl(recent))).await
}

/// The channels (STU-9); the first read writes The Aero and Aero.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn channels_list() -> Result<Vec<channels::Channel>, String> {
    blocking(|| Ok(commands::channels::channels_list_impl())).await
}

/// Adds a channel (no id) or changes one; returns them all.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn channel_save(channel: channels::Channel) -> Result<Vec<channels::Channel>, String> {
    blocking(move || commands::channels::channel_save_impl(channel)).await
}

/// Yes or no to a name waiting on a channel's names list (NAM-1).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn channel_name_answer(
    id: String,
    name: String,
    yes: bool,
) -> Result<Vec<channels::Channel>, String> {
    blocking(move || commands::channels::channel_name_answer_impl(&id, &name, yes)).await
}

/// Removes a channel; its videos stay, with no channel.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn channel_remove(id: String) -> Result<Vec<channels::Channel>, String> {
    blocking(move || commands::channels::channel_remove_impl(&id)).await
}

/// Puts a video in a channel, or in none.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_channel_set(
    app: tauri::AppHandle,
    path: String,
    channel: Option<String>,
) -> Result<(), String> {
    blocking(move || {
        commands::channels::project_channel_set_impl(&app.state::<AppState>(), &path, channel)
    })
    .await
}

/// The Ideas page of a research profile (TRK-5).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn ideas_page(profile: Option<String>) -> Result<tracking::page::IdeasPage, String> {
    blocking(move || commands::ideas::ideas_page_impl(profile.as_deref())).await
}

/// Reads a profile's channels again, as a background task with Stop (TRK-5).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn ideas_refresh(profile: String) -> Result<String, String> {
    blocking(move || commands::ideas::ideas_refresh_impl(&profile)).await
}

/// Adds a starter niche; answers with its page (TRK-7).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn ideas_add_niche(slug: String) -> Result<tracking::page::IdeasPage, String> {
    blocking(move || commands::ideas::ideas_add_niche_impl(&slug)).await
}

/// Changes an idea's status; answers with the page.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn idea_status(
    profile: String,
    title: String,
    status: String,
) -> Result<tracking::page::IdeasPage, String> {
    blocking(move || commands::ideas::idea_status_impl(&profile, &title, &status)).await
}

/// "Make it": the idea's project with its record list, opened.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn idea_make(
    app: tauri::AppHandle,
    profile: String,
    title: String,
) -> Result<project::OpenedProject, String> {
    let app_handle = app.clone();
    let opened = blocking(move || {
        commands::ideas::idea_make_impl(&app_handle.state::<AppState>(), &profile, &title)
    })
    .await?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title(&commands::window_title_for_project(Some(&opened.name)));
    }
    Ok(opened)
}

/// The idea a project was made from, with its record list.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_idea(path: String) -> Result<Option<tracking::page::ProjectIdea>, String> {
    blocking(move || Ok(commands::ideas::project_idea_impl(&path))).await
}

/// Ticks a thing to record off, or back on, in the project's record list (STU-6).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_idea_tick(
    path: String,
    index: usize,
    done: bool,
) -> Result<tracking::page::ProjectIdea, String> {
    blocking(move || commands::ideas::project_idea_tick_impl(&path, index, done)).await
}

/// A small picture of a project or a recording; nothing when it has none.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn home_picture(path: String) -> Result<Option<String>, String> {
    blocking(move || commands::home::home_picture_impl(&path)).await
}

/// The recordings AeroShoot saved, newest first (STU-4).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn recordings_list() -> Result<Vec<home::Recording>, String> {
    blocking(move || Ok(commands::home::recordings_list_impl())).await
}

/// Where the 10-second check records, and for how long (TRY-1).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn recording_try_plan() -> Result<try_take::TryPlan, String> {
    blocking(commands::home::recording_try_plan_impl).await
}

/// What is wrong with the 10-second check's recording, which is then deleted (TRY-1).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn recording_try_check(path: String) -> Result<try_take::TryReport, String> {
    blocking(move || commands::home::recording_try_check_impl(&path)).await
}

/// How the recorder stands, without starting it (STU-4).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn recorder_view() -> Result<recorder::RecorderView, String> {
    Ok(recorder::view().await)
}

/// Connects to the recorder, starting it without a window if needed (STU-5, REC-1).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn recorder_connect() -> Result<recorder::RecorderView, String> {
    recorder::connect().await
}

/// A request to the recorder, as `docs/architecture.md#recorder-control` writes them.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn recorder_ask(request: serde_json::Value) -> Result<serde_json::Value, String> {
    recorder::ask(request).await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn recorder_let_go() -> Result<(), String> {
    recorder::let_go().await;
    Ok(())
}

/// Opens AeroShoot's own window (a Mac).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn recorder_open() -> Result<(), String> {
    blocking(recorder::open_window).await
}

/// Puts a recording at the end of the open video.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_recording_add(
    app: tauri::AppHandle,
    project_handle: String,
    path: String,
) -> Result<project::OpenedProject, String> {
    blocking(move || {
        commands::home::project_recording_add_impl(&app.state::<AppState>(), project_handle, path)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_recording_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    // AeroShoot saves its recordings in Documents\AeroShootRec.
    let recordings = dirs::document_dir()
        .map(|docs| docs.join("AeroShootRec"))
        .filter(|dir| dir.is_dir())
        .unwrap_or_else(commands::default_projects_dir);
    pick_directory_dialog(app, "Choose a Recording", recordings).await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_project_location(app: tauri::AppHandle) -> Result<Option<String>, String> {
    pick_directory_dialog(
        app,
        "Choose Where to Save the Project",
        commands::default_projects_dir(),
    )
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn close_project(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<(), String> {
    commands::close_project_impl(&state, project_handle)?;
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title(&commands::window_title_for_project(None));
    }
    Ok(())
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_waveform_overview(
    app: tauri::AppHandle,
    project_handle: String,
    track_id: String,
) -> Result<project::waveform::WaveformOverview, String> {
    blocking(move || {
        commands::project_waveform_overview_impl(&app.state::<AppState>(), project_handle, track_id)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_face_tracks(
    app: tauri::AppHandle,
    project_handle: String,
    start: bool,
) -> Result<Vec<face::FaceTrackStatus>, String> {
    blocking(move || {
        commands::project_face_tracks_impl(&app.state::<AppState>(), project_handle, start)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_zoom_suggestions(
    app: tauri::AppHandle,
    project_handle: String,
    config: Option<zoom::ZoomConfig>,
) -> Result<zoom::ZoomGeneration, String> {
    blocking(move || {
        commands::project_zoom_suggestions_impl(&app.state::<AppState>(), project_handle, config)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_zoom_accept(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    ids: Vec<String>,
    config: Option<zoom::ZoomConfig>,
) -> Result<project::OpenedProject, String> {
    commands::project_zoom_accept_impl(&state, project_handle, expected_revision, ids, config)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_zoom_settings_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    settings: zoom::ZoomSettings,
) -> Result<project::OpenedProject, String> {
    commands::project_zoom_settings_set_impl(&state, project_handle, expected_revision, settings)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_zoom_reload(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    config: Option<zoom::ZoomConfig>,
) -> Result<project::OpenedProject, String> {
    commands::project_zoom_reload_impl(&state, project_handle, expected_revision, config)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_zoom_dismiss(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    ids: Vec<String>,
) -> Result<project::OpenedProject, String> {
    commands::project_zoom_dismiss_impl(&state, project_handle, expected_revision, ids)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_zoom_update(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    zoom: zoom::ZoomKeyframe,
) -> Result<project::OpenedProject, String> {
    commands::project_zoom_update_impl(&state, project_handle, expected_revision, zoom)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_zoom_add(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    input: commands::ManualZoomInput,
) -> Result<project::OpenedProject, String> {
    commands::project_zoom_add_impl(&state, project_handle, expected_revision, input)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_zoom_delete(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    id: String,
) -> Result<project::OpenedProject, String> {
    commands::project_zoom_delete_impl(&state, project_handle, expected_revision, id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_layouts_pick(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    short_id: Option<String>,
    settings: Option<layouts::pick::PickSettings>,
) -> Result<commands::LayoutPick, String> {
    blocking(move || {
        commands::project_layouts_pick_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            short_id,
            settings,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_layouts_change(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    short_id: Option<String>,
    change: commands::LayoutChange,
    group: Option<String>,
) -> Result<project::OpenedProject, String> {
    commands::project_layouts_change_impl(
        &state,
        project_handle,
        expected_revision,
        short_id,
        change,
        group,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn layout_favourites_list() -> Vec<layouts::favourites::Favourite> {
    layouts::favourites::list(&layouts::favourites::dir())
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn layout_favourite_save(
    name: String,
    layout: layouts::Layout,
) -> Result<Vec<layouts::favourites::Favourite>, String> {
    layouts::favourites::save(&layouts::favourites::dir(), &name, layout)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn layout_favourite_remove(id: String) -> Result<Vec<layouts::favourites::Favourite>, String> {
    layouts::favourites::remove(&layouts::favourites::dir(), &id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_layout_update(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    layout: project::EditLayout,
    wallpaper_source: Option<String>,
) -> Result<project::OpenedProject, String> {
    commands::project_layout_update_impl(
        &state,
        project_handle,
        expected_revision,
        layout,
        wallpaper_source,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_audio_update(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    audio: project::AudioSettings,
) -> Result<project::OpenedProject, String> {
    blocking(move || {
        commands::project_audio_update_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            audio,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_captions_update(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    captions: captions::CaptionSettings,
) -> Result<project::OpenedProject, String> {
    commands::project_captions_update_impl(&state, project_handle, expected_revision, captions)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_media_import(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    paths: Vec<String>,
) -> Result<project::OpenedProject, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        commands::project_media_import_impl(&state, project_handle, expected_revision, paths)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_media_from_link(
    app: tauri::AppHandle,
    project_handle: String,
    url: String,
    from_s: Option<f64>,
    to_s: Option<f64>,
) -> Result<project::OpenedProject, String> {
    use std::sync::atomic::Ordering;
    use tauri::Emitter;
    LINK_STOP.store(false, Ordering::SeqCst);
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let request = web_video::Request { url, from_s, to_s };
        commands::project_media_from_link_impl(
            &state,
            project_handle,
            &request,
            &|fraction, message| {
                let _ = app.emit(
                    "media-link-progress",
                    serde_json::json!({ "fraction": fraction, "message": message }),
                );
            },
            &|| LINK_STOP.load(Ordering::SeqCst),
        )
        .map(|(project, _, _)| project)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// The Live page's finished stream from its link (STU-11): downloaded like the Media panel's
/// link, with its progress and Stop, then put on the timeline.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_stream_from_link(
    app: tauri::AppHandle,
    project_handle: String,
    url: String,
) -> Result<project::OpenedProject, String> {
    use std::sync::atomic::Ordering;
    use tauri::Emitter;
    LINK_STOP.store(false, Ordering::SeqCst);
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let request = web_video::Request {
            url,
            from_s: None,
            to_s: None,
        };
        commands::home::project_stream_from_link_impl(
            &state,
            project_handle,
            &request,
            &|fraction, message| {
                let _ = app.emit(
                    "media-link-progress",
                    serde_json::json!({ "fraction": fraction, "message": message }),
                );
            },
            &|| LINK_STOP.load(Ordering::SeqCst),
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

/// A new stream's project with its plan (STU-11).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn live_plan_create(
    title: String,
    plan: live::Plan,
    channel: Option<String>,
) -> Result<home::HomeVideo, String> {
    blocking(move || commands::home::live_plan_create_impl(&title, plan, channel.as_deref())).await
}

/// Keeps a stream's plan.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn live_plan_save(path: String, plan: live::Plan) -> Result<home::HomeVideo, String> {
    blocking(move || commands::home::live_plan_save_impl(&path, plan)).await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_spend(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<spend::View, String> {
    commands::project_spend_impl(&state, project_handle)
}

/// Set to stop the link download that is running.
#[cfg(feature = "tauri-app")]
static LINK_STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Stops the link download that is running; nothing is imported.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_media_link_stop() {
    LINK_STOP.store(true, std::sync::atomic::Ordering::SeqCst);
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_media_remove(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
) -> Result<project::OpenedProject, String> {
    commands::project_media_remove_impl(&state, project_handle, expected_revision, asset_id)
}

/// Sets what an asset's streams stand for (screen or camera; speech or background).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_media_roles(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    roles: Vec<commands::StreamRoleInput>,
) -> Result<project::OpenedProject, String> {
    commands::project_media_roles_impl(&state, project_handle, expected_revision, asset_id, roles)
}

/// Sets (or clears) an imported file's licence.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_media_licence(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    licence: Option<sequence::Licence>,
) -> Result<project::OpenedProject, String> {
    commands::project_media_licence_impl(
        &state,
        project_handle,
        expected_revision,
        asset_id,
        licence,
    )
}

/// The built-in image library's catalogue and the open project's look (FCL-5).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn image_library_list(state: tauri::State<'_, AppState>) -> commands::images::ImageLibraryView {
    commands::images::image_library_list_impl(&state)
}

/// The ids of the library pictures matching `query`, in `look` and the sourced set.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn image_library_search(query: String, look: Option<String>) -> Vec<String> {
    commands::images::image_library_search_impl(query, look)
}

/// Library pictures as data URLs, to show.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn image_library_pictures(ids: Vec<String>) -> Result<Vec<commands::images::ImagePicture>, String> {
    commands::images::image_library_pictures_impl(ids)
}

/// The sound effects library, or the sounds matching `query` (SND-3).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn sound_library_list(query: Option<String>) -> Result<Vec<sound_library::Sound>, String> {
    commands::sounds::sound_library_list_impl(query)
}

/// A library sound as a data URL, to hear it.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn sound_library_preview(id: String) -> Result<String, String> {
    blocking(move || commands::sounds::sound_library_preview_impl(id)).await
}

/// Copies a sound file of the user's into the library.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn sound_library_add(
    path: String,
    name: Option<String>,
    tags: Vec<String>,
    licence: sequence::Licence,
) -> Result<sound_library::Sound, String> {
    blocking(move || commands::sounds::sound_library_add_impl(path, name, tags, licence)).await
}

/// Takes a sound of the user's out of the library.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn sound_library_remove(id: String) -> Result<(), String> {
    commands::sounds::sound_library_remove_impl(id)
}

/// Places a library sound at a moment, on an effects track: one undo step.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_sound_place(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    sound_id: String,
    at_us: u64,
    short_id: Option<String>,
) -> Result<commands::sounds::SoundPlaced, String> {
    commands::sounds::project_sound_place_impl(
        &state,
        project_handle,
        expected_revision,
        sound_id,
        at_us,
        short_id,
    )
}

/// The meme clips library, or the clips matching `query`.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn meme_library_list(query: Option<String>) -> Result<Vec<meme_library::Meme>, String> {
    commands::memes::meme_library_list_impl(query)
}

/// A meme clip as a data URL, to see it.
#[cfg(feature = "tauri-app")]
#[tauri::command(async)]
fn meme_library_preview(id: String) -> Result<String, String> {
    commands::memes::meme_library_preview_impl(id)
}

/// Copies a short video file of the user's into the meme clips.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn meme_library_add(
    path: String,
    name: Option<String>,
    tags: Vec<String>,
    licence: sequence::Licence,
) -> Result<meme_library::Meme, String> {
    blocking(move || commands::memes::meme_library_add_impl(path, name, tags, licence)).await
}

/// Takes a clip of the user's out of the meme clips.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn meme_library_remove(id: String) -> Result<(), String> {
    commands::memes::meme_library_remove_impl(id)
}

/// Lays a meme clip over the frame at a moment, on a track of its own: one undo step.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_meme_place(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    meme_id: String,
    at_us: u64,
    length_us: Option<u64>,
    short_id: Option<String>,
) -> Result<commands::sounds::SoundPlaced, String> {
    commands::memes::project_meme_place_impl(
        &state,
        project_handle,
        expected_revision,
        meme_id,
        at_us,
        length_us,
        short_id,
    )
}

/// The screen effects showing at a moment, with where each is on the canvas (FX-2).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_effects_at(
    app: tauri::AppHandle,
    project_handle: String,
    edited_us: u64,
) -> Result<Vec<commands::effects::EffectAt>, String> {
    blocking(move || {
        commands::effects::project_effects_at_impl(
            &app.state::<AppState>(),
            project_handle,
            edited_us,
        )
    })
    .await
}

/// Adds a screen effect over a box drawn on the preview: one undo step.
#[cfg(feature = "tauri-app")]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn project_effect_add(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    kind: effects::EffectKind,
    at_us: u64,
    duration_us: u64,
    canvas: effects::Area,
    amount: Option<f32>,
) -> Result<commands::effects::EffectAdded, String> {
    blocking(move || {
        commands::effects::project_effect_add_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            kind,
            at_us,
            duration_us,
            canvas,
            amount,
        )
    })
    .await
}

/// Ends a screen effect at a moment: one undo step.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_effect_end(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    effect_id: String,
    at_us: u64,
) -> Result<project::OpenedProject, String> {
    commands::effects::project_effect_end_impl(
        &state,
        project_handle,
        expected_revision,
        effect_id,
        at_us,
    )
}

/// Moves or resizes a screen effect to a box drawn on the preview: one undo step.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_effect_move(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    effect_id: String,
    at_us: u64,
    canvas: effects::Area,
) -> Result<project::OpenedProject, String> {
    blocking(move || {
        commands::effects::project_effect_move_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            effect_id,
            at_us,
            canvas,
        )
    })
    .await
}

/// Sets the video's screen effects: one undo step.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_effects_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    effects: Vec<effects::ScreenEffect>,
) -> Result<project::OpenedProject, String> {
    commands::effects::project_effects_set_impl(&state, project_handle, expected_revision, effects)
}

/// The music library, or the tracks matching `query` (SND-3).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn music_library_list(query: Option<String>) -> Result<Vec<music_library::Track>, String> {
    commands::music::music_library_list_impl(query)
}

/// A library track as a data URL, to hear it (downloading a built-in one the first time).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn music_library_preview(id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || commands::music::music_library_preview_impl(id))
        .await
        .map_err(|e| e.to_string())?
}

/// Copies a music file of the user's into the library; refused unless it needs no credit.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn music_library_add(
    path: String,
    name: Option<String>,
    tags: Vec<String>,
    licence: sequence::Licence,
) -> Result<music_library::Track, String> {
    blocking(move || commands::music::music_library_add_impl(path, name, tags, licence)).await
}

/// Changes a track of the user's own.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn music_library_update(
    id: String,
    name: Option<String>,
    tags: Option<Vec<String>>,
    licence: Option<sequence::Licence>,
) -> Result<music_library::Track, String> {
    commands::music::music_library_update_impl(id, name, tags, licence)
}

/// Takes a track of the user's out of the library.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn music_library_remove(id: String) -> Result<(), String> {
    commands::music::music_library_remove_impl(id)
}

/// Plays a library track under a stretch of the video, on a music track: one undo step.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_music_place(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    track_id: String,
    at_us: u64,
    until_us: Option<u64>,
    short_id: Option<String>,
) -> Result<commands::music::MusicPlaced, String> {
    blocking(move || {
        commands::music::project_music_place_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            track_id,
            at_us,
            until_us,
            false,
            false,
            short_id,
        )
    })
    .await
}

/// One timeline edit: tracks, clips, cuts, links. In a short's own timeline with `short_id`.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_sequence_edit(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    edit: sequence::edit::SequenceEdit,
    short_id: Option<String>,
) -> Result<project::OpenedProject, String> {
    commands::project_sequence_edit_impl(&state, project_handle, expected_revision, edit, short_id)
}

/// Short `short_id`'s own timeline, as a project the timeline can show.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_short_view(
    state: State<'_, AppState>,
    project_handle: String,
    short_id: String,
) -> Result<project::OpenedProject, String> {
    commands::project_short_view_impl(&state, project_handle, short_id)
}

/// Drops a short's own edit, so it follows the video again.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_short_resync(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    short_id: String,
) -> Result<project::OpenedProject, String> {
    commands::project_short_resync_impl(&state, project_handle, expected_revision, short_id)
}

/// Plays a short instead of the video (or the video again).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn playback_focus_short(
    state: State<'_, AppState>,
    project_handle: String,
    short_id: Option<String>,
    start_us: Option<u64>,
    play: Option<bool>,
) -> Result<playback::PlaybackStatus, String> {
    commands::playback_focus_short_impl(
        &state,
        project_handle,
        short_id,
        start_us.unwrap_or(0),
        play.unwrap_or(false),
    )
}

/// Runs a command's slow work off the window's thread.
#[cfg(feature = "tauri-app")]
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

/// Shows a dialog on the main thread, as the system wants, while the window's thread stays free.
#[cfg(feature = "tauri-app")]
async fn on_main_thread<T: Send + 'static>(
    app: tauri::AppHandle,
    show: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    blocking(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let _ = tx.send(show());
        })
        .map_err(|error| error.to_string())?;
        rx.recv().map_err(|error| error.to_string())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_media_files(app: tauri::AppHandle) -> Result<Vec<String>, String> {
    on_main_thread(app, move || {
        rfd::FileDialog::new()
            .set_title("Import media")
            .add_filter("Video, images and audio", &media_bin::import_extensions())
            .pick_files()
            .unwrap_or_default()
            .into_iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    })
    .await
}

/// A folder whose videos, images and audio are imported together.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_media_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    on_main_thread(app, move || {
        rfd::FileDialog::new()
            .set_title("Import a folder of media")
            .pick_folder()
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_undo(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    short_id: Option<String>,
) -> Result<project::OpenedProject, String> {
    commands::project_undo_impl(&state, project_handle, expected_revision, short_id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_redo(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    short_id: Option<String>,
) -> Result<project::OpenedProject, String> {
    commands::project_redo_impl(&state, project_handle, expected_revision, short_id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_rename(
    state: State<'_, AppState>,
    project_handle: String,
    new_name: String,
) -> Result<project::OpenedProject, String> {
    commands::project_rename_impl(&state, project_handle, new_name)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn playback_status(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<playback::PlaybackStatus, String> {
    commands::playback_status_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn playback_compare(
    state: State<'_, AppState>,
    project_handle: String,
    as_recorded: bool,
    range: Option<(u64, u64)>,
) -> Result<playback::PlaybackStatus, String> {
    commands::playback_compare_impl(&state, project_handle, as_recorded, range)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn playback_set_speed(
    state: State<'_, AppState>,
    project_handle: String,
    speed: f64,
) -> Result<playback::PlaybackStatus, String> {
    commands::playback_set_speed_impl(&state, project_handle, speed)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn playback_play(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<playback::PlaybackStatus, String> {
    commands::playback_play_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn playback_play_range(
    state: State<'_, AppState>,
    project_handle: String,
    start_us: u64,
    end_us: u64,
) -> Result<playback::PlaybackStatus, String> {
    commands::playback_play_range_impl(&state, project_handle, start_us, end_us)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn playback_pause(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<playback::PlaybackStatus, String> {
    commands::playback_pause_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn playback_seek(
    state: State<'_, AppState>,
    project_handle: String,
    edited_us: u64,
) -> Result<playback::PlaybackStatus, String> {
    commands::playback_seek_impl(&state, project_handle, edited_us)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preview_attach(
    app: tauri::AppHandle,
    window_label: String,
    hit_mode: playback::PreviewHitMode,
) -> Result<playback::PreviewStatus, String> {
    let target = preview_target(&app, &window_label)?;
    commands::preview_attach_impl(&app.state::<AppState>(), window_label, hit_mode, target)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preview_layout(
    state: State<'_, AppState>,
    viewport: playback::PreviewViewport,
) -> Result<playback::PreviewStatus, String> {
    commands::preview_layout_impl(&state, viewport)
}

/// The latest webview preview frame newer than `after`: an 8-byte little-endian sequence
/// number followed by JPEG bytes, or an empty body when nothing newer arrives within
/// `wait_ms` (at most a second). Waiting here hands each frame over the moment it is stored,
/// instead of on the webview's next poll.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn preview_frame(
    state: State<'_, AppState>,
    after: u64,
    wait_ms: Option<u64>,
) -> Result<tauri::ipc::Response, String> {
    let deadline = tokio::time::Instant::now()
        + std::time::Duration::from_millis(wait_ms.unwrap_or(0).min(1_000));
    loop {
        let ready = state.preview_frame_ready.notified();
        tokio::pin!(ready);
        // Registered before the check, so a frame stored in between still wakes this wait.
        ready.as_mut().enable();
        if let Some(frame) = state.preview.lock().web_frame_after(after) {
            return Ok(tauri::ipc::Response::new(frame.as_ref().clone()));
        }
        if tokio::time::timeout_at(deadline, ready).await.is_err() {
            return Ok(tauri::ipc::Response::new(Vec::new()));
        }
    }
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preview_quality(state: State<'_, AppState>) -> playback::PreviewQuality {
    commands::preview_quality_impl(&state)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preview_quality_set(
    state: State<'_, AppState>,
    quality: playback::PreviewQuality,
) -> Result<playback::PreviewQuality, String> {
    commands::preview_quality_set_impl(&state, quality)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preview_status(state: State<'_, AppState>) -> playback::PreviewStatus {
    commands::preview_status_impl(&state)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preview_detach(
    state: State<'_, AppState>,
    window_label: String,
    generation: Option<u64>,
) -> Result<playback::PreviewStatus, String> {
    if generation.is_some_and(|g| g != state.preview.lock().status().generation) {
        return Err("Stale preview generation".into());
    }
    commands::preview_detach_impl(&state, window_label)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn detect_silence(
    app: tauri::AppHandle,
    project_handle: String,
    track_id: String,
    config: dsp::SilenceConfig,
    track_ids: Option<Vec<String>>,
    transcript_assisted: Option<bool>,
    short_id: Option<String>,
) -> Result<dsp::SilenceDetectionResult, String> {
    blocking(move || {
        let short = short_id.as_deref();
        if transcript_assisted.unwrap_or(false) {
            return commands::transcript_pauses::detect_transcript_pauses_for(
                &app.state::<AppState>(),
                project_handle,
                track_id,
                track_ids,
                config,
                short,
            );
        }
        match track_ids {
            Some(ids) => commands::detect_silence_sources_for(
                &app.state::<AppState>(),
                project_handle,
                ids,
                config,
                short,
            ),
            None => commands::detect_silence_for(
                &app.state::<AppState>(),
                project_handle,
                track_id,
                config,
                short,
            ),
        }
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn transcript_settings_get() -> transcript::TranscriptSettingsView {
    commands::transcript::transcript_settings_get_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn detect_non_speech_gaps(
    app: tauri::AppHandle,
    project_handle: String,
    track_id: String,
    track_ids: Option<Vec<String>>,
    config: transcript::pauses::TranscriptGapConfig,
    short_id: Option<String>,
) -> Result<dsp::SilenceDetectionResult, String> {
    blocking(move || {
        commands::transcript_pauses::detect_non_speech_gaps_for(
            &app.state::<AppState>(),
            project_handle,
            track_id,
            track_ids,
            config,
            short_id.as_deref(),
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn detect_mouth_noises(
    app: tauri::AppHandle,
    project_handle: String,
    key: String,
    config: dsp::noises::NoiseConfig,
    short_id: Option<String>,
) -> Result<commands::noises::NoiseScan, String> {
    blocking(move || {
        commands::noises::detect_mouth_noises_impl(
            &app.state::<AppState>(),
            project_handle,
            key,
            config,
            short_id,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn noise_review(
    app: tauri::AppHandle,
    project_handle: String,
    key: String,
    short_id: Option<String>,
) -> Result<commands::noises::NoiseScan, String> {
    blocking(move || {
        commands::noises::noise_review_impl(&app.state::<AppState>(), project_handle, key, short_id)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_noise_mutes(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    key: String,
    ranges: Vec<sequence::SourceRange>,
    unmute: bool,
    short_id: Option<String>,
) -> Result<project::OpenedProject, String> {
    blocking(move || {
        commands::noises::project_noise_mutes_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            key,
            ranges,
            unmute,
            short_id,
        )
    })
    .await
}

/// The joins to listen to (`joins.rs`), for the Joins panel: what changes them, then the list.
#[cfg(feature = "tauri-app")]
fn with_joins(
    state: &AppState,
    project_handle: &str,
    edit: Option<
        &dyn Fn(
            &project::revision::EditDocument,
            &std::path::Path,
            &mut joins::Joins,
        ) -> Result<(), String>,
    >,
) -> Result<joins::JoinsView, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    commands::require_handle(reader, project_handle)?;
    match edit {
        None => joins::view_for(reader),
        Some(edit) => joins::change(reader, |document, list| edit(document, reader.root(), list)),
    }
}

/// What was said, in every transcript (the Search panel). Searched on a worker off the project
/// lock; a newer search from the same window stops one still running.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn source_search(
    app: tauri::AppHandle,
    window: tauri::Window,
    project_handle: String,
    query: String,
    limit: Option<usize>,
) -> Result<source_search::Results, String> {
    let latest = source_search::Latest::new(window.label());
    let (root, document) = {
        let state = app.state::<AppState>();
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        commands::require_handle(reader, &project_handle)?;
        (
            reader.root().to_path_buf(),
            reader.history().current.clone(),
        )
    };
    blocking(move || {
        source_search::search_until(
            &root,
            &document,
            &query,
            None,
            limit.unwrap_or(source_search::LIMIT_MAX),
            &|| latest.replaced(),
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_script(state: State<'_, AppState>, project_handle: String) -> Result<String, String> {
    commands::notes::project_script_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_script_save(
    state: State<'_, AppState>,
    project_handle: String,
    text: String,
) -> Result<(), String> {
    commands::notes::project_script_save_impl(&state, project_handle, text)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_notes(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<Vec<notes::NoteView>, String> {
    commands::notes::project_notes_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_note_anchor(
    state: State<'_, AppState>,
    project_handle: String,
    edited_us: u64,
) -> Result<notes::Anchor, String> {
    commands::notes::project_note_anchor_impl(&state, project_handle, edited_us)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_note_add(
    state: State<'_, AppState>,
    project_handle: String,
    at: notes::Anchor,
    text: String,
    mark: Option<notes::Mark>,
) -> Result<Vec<notes::NoteView>, String> {
    commands::notes::project_note_add_impl(&state, project_handle, at, text, mark)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_note_edit(
    state: State<'_, AppState>,
    project_handle: String,
    id: String,
    text: String,
) -> Result<Vec<notes::NoteView>, String> {
    commands::notes::project_note_edit_impl(&state, project_handle, id, text)
}

/// The user ticks a note off, or opens it again.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_note_close(
    state: State<'_, AppState>,
    project_handle: String,
    id: String,
    done: bool,
) -> Result<Vec<notes::NoteView>, String> {
    commands::notes::project_note_close_impl(&state, project_handle, id, done, None, None)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_note_delete(
    state: State<'_, AppState>,
    project_handle: String,
    id: String,
) -> Result<Vec<notes::NoteView>, String> {
    commands::notes::project_note_delete_impl(&state, project_handle, id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn joins_list(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<joins::JoinsView, String> {
    with_joins(&state, &project_handle, None)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn joins_mark(
    state: State<'_, AppState>,
    project_handle: String,
    id: String,
    mark: Option<joins::Mark>,
    note: Option<String>,
) -> Result<joins::JoinsView, String> {
    with_joins(
        &state,
        &project_handle,
        Some(&|_, _, list| joins::mark(list, &id, mark, note.as_deref())),
    )
}

/// The app adds the cuts most likely to sound wrong.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn joins_find(
    app: tauri::AppHandle,
    project_handle: String,
) -> Result<joins::JoinsView, String> {
    blocking(move || {
        with_joins(
            &app.state::<AppState>(),
            &project_handle,
            Some(&|document, root, list| {
                let risky = joins::risky(root, document, joins::FIND_DEFAULT);
                joins::add(document, list, "app", &risky).map(|_| ())
            }),
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn joins_clear(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<joins::JoinsView, String> {
    with_joins(
        &state,
        &project_handle,
        Some(&|_, _, list| {
            list.items.clear();
            Ok(())
        }),
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn apply_jump_cuts(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    ranges: Vec<zoom::EditedRange>,
    transcript_dependencies: Vec<transcript::TranscriptDependency>,
    short_id: Option<String>,
) -> Result<project::OpenedProject, String> {
    commands::transcript_pauses::apply_jump_cuts_for(
        &state,
        project_handle,
        expected_revision,
        ranges,
        transcript_dependencies,
        short_id.as_deref(),
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn transcript_settings_set(
    settings: transcript::TranscriptSettings,
) -> Result<transcript::TranscriptSettingsView, String> {
    commands::transcript::transcript_settings_set_impl(settings)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn transcript_set_api_key(key: String) -> Result<transcript::TranscriptSettingsView, String> {
    commands::transcript::transcript_set_api_key_impl(key)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_chapters_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    chapters: Vec<chapters::Chapter>,
) -> Result<project::OpenedProject, String> {
    commands::project_chapters_set_impl(&state, project_handle, expected_revision, chapters)
}

/// Places what the preset gives each part of the video (AUTO-4), as one undo step.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_parts_place(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    parts: Vec<parts::PartInput>,
) -> Result<commands::parts::PartsPlaced, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        commands::parts::project_parts_place_impl(&state, project_handle, expected_revision, parts)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_markers_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    markers: Vec<chapters::Marker>,
) -> Result<project::OpenedProject, String> {
    commands::project_markers_set_impl(&state, project_handle, expected_revision, markers)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_check(
    app: tauri::AppHandle,
    project_handle: String,
    short_id: Option<String>,
) -> Result<check::CheckReport, String> {
    blocking(move || {
        commands::project_check_of(
            &app.state::<AppState>(),
            project_handle,
            short_id.as_deref(),
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_check_frames(
    app: tauri::AppHandle,
    project_handle: String,
    short_id: Option<String>,
) -> Result<Vec<check::Finding>, String> {
    blocking(move || {
        commands::project_check_frames_impl(
            &app.state::<AppState>(),
            project_handle,
            short_id.as_deref(),
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_check_fix(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    ids: Vec<String>,
    short_id: Option<String>,
) -> Result<project::OpenedProject, String> {
    blocking(move || {
        commands::project_check_fix_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            ids,
            short_id.as_deref(),
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_chapters_generate(
    app: tauri::AppHandle,
    project_handle: String,
) -> Result<project::OpenedProject, String> {
    blocking(move || {
        commands::transcript::project_chapters_generate_impl(
            &app.state::<AppState>(),
            &app.state::<commands::transcript::TranscriptState>(),
            project_handle,
            None,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_shorts_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    shorts: Vec<shorts::Short>,
) -> Result<project::OpenedProject, String> {
    commands::project_shorts_set_impl(&state, project_handle, expected_revision, shorts)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_clip_add_words(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    clip: Option<String>,
    track_id: String,
    word_ids: Vec<String>,
) -> Result<project::OpenedProject, String> {
    commands::project_clip_add_words_impl(
        &state,
        project_handle,
        expected_revision,
        clip,
        track_id,
        word_ids,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_clip_arrange(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    clip: String,
    order: Vec<usize>,
) -> Result<project::OpenedProject, String> {
    commands::project_clip_arrange_impl(&state, project_handle, expected_revision, clip, order)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_clip_frame(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    clip: String,
    piece: Option<usize>,
    framing: Option<shorts::ScreenFraming>,
) -> Result<project::OpenedProject, String> {
    commands::project_clip_frame_impl(
        &state,
        project_handle,
        expected_revision,
        clip,
        piece,
        framing,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_clip_stack(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    title: String,
    top: commands::StackPart,
    bottom: commands::StackPart,
) -> Result<project::OpenedProject, String> {
    commands::project_clip_stack_impl(
        &state,
        project_handle,
        expected_revision,
        title,
        top,
        bottom,
    )
}

/// Async: lining up the take's sounds reads them, which must not hold the main thread.
#[cfg(feature = "tauri-app")]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn project_short_from_take(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    title: String,
    camera: Option<String>,
    voice: Option<String>,
    media: Option<Vec<String>>,
    reason: Option<String>,
) -> Result<commands::TakeShortMade, String> {
    commands::project_short_from_take_impl(
        &state,
        project_handle,
        expected_revision,
        title,
        camera,
        voice,
        media.unwrap_or_default(),
        reason,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_short_footage(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    short_id: String,
    change: commands::FootageChange,
) -> Result<project::OpenedProject, String> {
    commands::project_short_footage_impl(
        &state,
        project_handle,
        expected_revision,
        short_id,
        change,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_shorts_generate(
    app: tauri::AppHandle,
    project_handle: String,
) -> Result<project::OpenedProject, String> {
    blocking(move || {
        commands::transcript::project_shorts_generate_impl(
            &app.state::<AppState>(),
            &app.state::<commands::transcript::TranscriptState>(),
            project_handle,
            None,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_short_export(
    state: State<'_, AppState>,
    project_handle: String,
    short_id: String,
    settings: export::ExportSettings,
    queue: Option<bool>,
) -> Result<export::ExportStatus, String> {
    commands::project_short_export_impl(
        &state,
        project_handle,
        short_id,
        settings,
        queue.unwrap_or(false),
    )
}

/// Exports the whole video as a 9:16 version (DLV-5).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_vertical_export(
    state: State<'_, AppState>,
    project_handle: String,
    settings: export::ExportSettings,
    queue: Option<bool>,
) -> Result<export::ExportStatus, String> {
    commands::project_vertical_export_impl(&state, project_handle, settings, queue.unwrap_or(false))
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn short_preview_frame(
    app: tauri::AppHandle,
    project_handle: String,
    short_id: String,
    layout: shorts::ShortLayout,
    offset_us: u64,
) -> Result<tauri::ipc::Response, String> {
    blocking(move || {
        commands::short_preview_frame_impl(
            &app.state::<AppState>(),
            project_handle,
            short_id,
            layout,
            offset_us,
        )
        .map(tauri::ipc::Response::new)
    })
    .await
}

/// The project open in the editor, for windows that open after it (the Shorts Studio).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_current(state: State<'_, AppState>) -> Option<project::OpenedProject> {
    state
        .opened_project
        .lock()
        .as_ref()
        .map(|reader| reader.summary.clone())
}

/// The app as the MCP server sees it: its state, and the windows to tell about agent edits.
#[cfg(feature = "tauri-app")]
struct McpHost(tauri::AppHandle);

#[cfg(feature = "tauri-app")]
impl mcp::Host for McpHost {
    fn state(&self) -> &AppState {
        self.0.state::<AppState>().inner()
    }

    fn project_changed(&self) {
        use tauri::Emitter;
        let project = self
            .state()
            .opened_project
            .lock()
            .as_ref()
            .map(|reader| reader.summary.clone());
        if let Some(project) = project {
            // The same event the windows send each other (front-end/src/lib/windowSync.ts).
            let payload = serde_json::json!({ "source": "agent", "project": project });
            let _ = self.0.emit("aeroedits-project-updated", payload);
        }
    }

    fn proposals_changed(&self) {
        use tauri::Emitter;
        let _ = self.0.emit("aeroedits-proposals-updated", ());
    }

    fn export_started(&self, status: &crate::export::ExportStatus, short: bool) {
        use tauri::Emitter;
        // The editor follows the job, and opens its Export dialog for the video
        // (front-end/src/App.tsx).
        let payload = serde_json::json!({ "status": status, "short": short });
        let _ = self.0.emit("aeroedits-agent-export", payload);
    }

    fn joins_changed(&self) {
        use tauri::Emitter;
        let _ = self.0.emit("aeroedits-joins-updated", ());
    }

    fn notes_changed(&self) {
        use tauri::Emitter;
        let _ = self.0.emit("aeroedits-notes-updated", ());
    }

    fn package_changed(&self, target: &str) {
        use tauri::Emitter;
        let _ = self.0.emit("aeroedits-package", target);
    }

    fn viewers_changed(&self) {
        use tauri::Emitter;
        let _ = self.0.emit("aeroedits-viewers", ());
    }

    fn upload_asked(&self, ask: &commands::publish::UploadAsk) {
        use tauri::Emitter;
        let _ = self.0.emit("aeroedits-upload-ask", ask);
    }

    fn show_moment(&self, at_us: u64) {
        use tauri::Emitter;
        // front-end/src/App.tsx: back to the video, the playhead in view.
        let _ = self
            .0
            .emit("aeroedits-agent-show", serde_json::json!({ "atUs": at_us }));
    }

    fn transcripts(&self) -> &commands::transcript::TranscriptState {
        self.0
            .state::<commands::transcript::TranscriptState>()
            .inner()
    }

    fn project_opened(&self, path: &str) {
        use tauri::Emitter;
        let project = self
            .state()
            .opened_project
            .lock()
            .as_ref()
            .map(|reader| reader.summary.clone());
        let Some(project) = project else {
            return;
        };
        if let Some(window) = self.0.get_webview_window("main") {
            let _ = window.set_title(&commands::window_title_for_project(Some(&project.name)));
        }
        // The editor loads it as if opened from its own menu (front-end/src/App.tsx).
        let payload = serde_json::json!({ "path": path, "project": project });
        let _ = self.0.emit("aeroedits-agent-opened", payload);
    }

    fn transcript_changed(&self) {
        use tauri::Emitter;
        // The same event the windows send each other (front-end/src/lib/windowSync.ts).
        let _ = self.0.emit(
            "aeroedits-captions-changed",
            serde_json::json!({ "source": "agent" }),
        );
    }

    fn activity_changed(&self) {
        use tauri::Emitter;
        let _ = self.0.emit("aeroedits-agent-activity", ());
    }

    fn graphic_updated(&self, id: &str, name: &str) {
        use tauri::Emitter;
        // front-end/src/components/canvas/GraphicUpdated.tsx says so over the preview.
        let payload = serde_json::json!({ "graphic": id, "name": name });
        let _ = self.0.emit("aeroedits-agent-graphic", payload);
    }

    fn autopilot(&self) -> bool {
        mcp::load_settings(&transcript::settings::config_dir()).autopilot
    }
}

#[cfg(feature = "tauri-app")]
fn mcp_host(app: &tauri::AppHandle) -> std::sync::Arc<dyn mcp::Host> {
    std::sync::Arc::new(McpHost(app.clone()))
}

/// The stop of the preset run going now (AUTO-1), if one is.
#[cfg(feature = "tauri-app")]
static PRESET_RUN: parking_lot::Mutex<Option<std::sync::Arc<mcp::tools::Stop>>> =
    parking_lot::Mutex::new(None);

/// What running the open project's preset would do: its steps (online ones only when
/// `online`) and what is left for the agent.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_run_plan(app: tauri::AppHandle, online: bool) -> Result<mcp::first_steps::Plan, String> {
    mcp::first_steps::plan_open(mcp_host(&app).as_ref(), online)
}

/// Runs the open project's preset up to where the agent takes over, telling the windows how
/// each step goes (`aeroedits-preset-run`).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn preset_run(app: tauri::AppHandle, online: bool) -> Result<(), String> {
    use tauri::Emitter;
    let stop = std::sync::Arc::new(mcp::tools::Stop::default());
    {
        let mut running = PRESET_RUN.lock();
        if running.is_some() {
            return Err("The preset is running already".into());
        }
        *running = Some(stop.clone());
    }
    let result = tauri::async_runtime::spawn_blocking(move || {
        let host = mcp_host(&app);
        let plan = mcp::first_steps::plan_open(host.as_ref(), online)?;
        let emit = |event: mcp::first_steps::Event| {
            let _ = app.emit("aeroedits-preset-run", event);
        };
        mcp::first_steps::run(host.as_ref(), &plan, stop, &emit);
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|r| r);
    *PRESET_RUN.lock() = None;
    result
}

/// Stops the preset run at its next step (and the transcription or review running in it).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_run_stop(app: tauri::AppHandle) {
    if let Some(stop) = PRESET_RUN.lock().as_ref() {
        stop.stop(mcp_host(&app).transcripts());
    }
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn mcp_status() -> mcp::McpStatus {
    mcp::status(&transcript::settings::config_dir())
}

/// The agent's tools in plain-word groups (UI-15's Presets page).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn agent_tools() -> Vec<mcp::tool_groups::ToolGroup> {
    mcp::tool_groups::tool_groups()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn mcp_set_enabled(app: tauri::AppHandle, enabled: bool) -> Result<mcp::McpStatus, String> {
    mcp::set_enabled(&transcript::settings::config_dir(), mcp_host(&app), enabled)
}

/// Adds AeroEdits to the Claude app's or Codex's MCP settings, or takes it out.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn mcp_app_connect(app: mcp::clients::App, connected: bool) -> Result<mcp::McpStatus, String> {
    mcp::set_app_connected(&transcript::settings::config_dir(), app, connected)
}

/// Installs the `aeroedits` skill for Claude Code or Codex, or takes it out.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn mcp_skill_install(
    home: mcp::skill::SkillHome,
    installed: bool,
) -> Result<mcp::McpStatus, String> {
    mcp::set_skill_installed(&transcript::settings::config_dir(), home, installed)
}

/// The Agent panel's Stop on a running agent call.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn mcp_stop_call(app: tauri::AppHandle, id: u64) -> mcp::McpStatus {
    mcp::stop_call(
        &transcript::settings::config_dir(),
        mcp_host(&app).as_ref(),
        id,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn mcp_set_autopilot(app: tauri::AppHandle, autopilot: bool) -> Result<mcp::McpStatus, String> {
    use tauri::Emitter;
    let status = mcp::set_autopilot(&transcript::settings::config_dir(), autopilot)?;
    // Every window's Agent panel shows the switch.
    let _ = app.emit("aeroedits-proposals-updated", ());
    Ok(status)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn proposals_list(
    state: tauri::State<'_, AppState>,
    project_handle: String,
) -> Result<proposals::ProposalsView, String> {
    commands::proposals::proposals_list_impl(&state, project_handle)
}

/// The open project's plan as a checklist, for the Agent panel.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_plan_steps(
    state: tauri::State<'_, AppState>,
    project_handle: String,
) -> Result<commands::proposals::PlanSteps, String> {
    commands::proposals::project_plan_steps_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn proposal_accept(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    batch_id: String,
    item_ids: Option<Vec<String>>,
    reject_rest: bool,
) -> Result<commands::proposals::ProposalOutcome, String> {
    use tauri::Emitter;
    let outcome = commands::proposals::proposal_accept_impl(
        &state,
        project_handle,
        expected_revision,
        batch_id,
        item_ids,
        reject_rest,
    )?;
    let _ = app.emit("aeroedits-proposals-updated", ());
    Ok(outcome)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn proposal_reject(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    project_handle: String,
    batch_id: String,
    item_ids: Option<Vec<String>>,
    rejected: bool,
) -> Result<proposals::ProposalsView, String> {
    use tauri::Emitter;
    let view = commands::proposals::proposal_reject_impl(
        &state,
        project_handle,
        batch_id,
        item_ids,
        rejected,
    )?;
    let _ = app.emit("aeroedits-proposals-updated", ());
    Ok(view)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn proposal_undo(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    batch_id: String,
) -> Result<commands::proposals::ProposalOutcome, String> {
    use tauri::Emitter;
    let outcome = commands::proposals::proposal_undo_impl(
        &state,
        project_handle,
        expected_revision,
        batch_id,
    )?;
    let _ = app.emit("aeroedits-proposals-updated", ());
    Ok(outcome)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn proposal_undo_run(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
) -> Result<commands::proposals::ProposalOutcome, String> {
    use tauri::Emitter;
    let outcome =
        commands::proposals::proposal_undo_run_impl(&state, project_handle, expected_revision)?;
    let _ = app.emit("aeroedits-proposals-updated", ());
    Ok(outcome)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_history(
    state: tauri::State<'_, AppState>,
    project_handle: String,
) -> Result<commands::history::HistoryView, String> {
    commands::history::project_history_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn checkpoint_save(
    state: tauri::State<'_, AppState>,
    project_handle: String,
    name: String,
) -> Result<commands::history::HistoryView, String> {
    commands::history::checkpoint_save_impl(&state, project_handle, name)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn checkpoint_rename(
    state: tauri::State<'_, AppState>,
    project_handle: String,
    id: String,
    name: String,
) -> Result<commands::history::HistoryView, String> {
    commands::history::checkpoint_rename_impl(&state, project_handle, id, name)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn checkpoint_delete(
    state: tauri::State<'_, AppState>,
    project_handle: String,
    id: String,
) -> Result<commands::history::HistoryView, String> {
    commands::history::checkpoint_delete_impl(&state, project_handle, id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn checkpoint_restore(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    id: String,
) -> Result<commands::history::RestoreOutcome, String> {
    use tauri::Emitter;
    let worker = app.clone();
    let outcome = blocking(move || {
        commands::history::checkpoint_restore_impl(
            &worker.state::<AppState>(),
            project_handle,
            expected_revision,
            id,
        )
    })
    .await?;
    // Graphic files and caption marks may have come back too.
    let _ = app.emit("aeroedits-proposals-updated", ());
    let _ = app.emit("aeroedits-graphics-updated", ());
    let _ = app.emit(
        "aeroedits-captions-changed",
        serde_json::json!({ "source": "checkpoint" }),
    );
    Ok(outcome)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn version_restore(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    number: u32,
) -> Result<commands::history::RestoreOutcome, String> {
    use tauri::Emitter;
    let worker = app.clone();
    let outcome = blocking(move || {
        commands::history::version_restore_impl(
            &worker.state::<AppState>(),
            project_handle,
            expected_revision,
            number,
        )
    })
    .await?;
    // Graphic files and caption marks may have come back too.
    let _ = app.emit("aeroedits-proposals-updated", ());
    let _ = app.emit("aeroedits-graphics-updated", ());
    let _ = app.emit(
        "aeroedits-captions-changed",
        serde_json::json!({ "source": "version" }),
    );
    Ok(outcome)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn ai_settings_get() -> ai::AiSettingsView {
    commands::transcript::ai_settings_get_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn ai_settings_set(settings: ai::AiSettings) -> Result<ai::AiSettingsView, String> {
    commands::transcript::ai_settings_set_impl(settings)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn ai_set_api_key(provider: ai::AiProvider, key: String) -> Result<ai::AiSettingsView, String> {
    commands::transcript::ai_set_api_key_impl(provider, key)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn transcript_ai_suggest(
    app: tauri::AppHandle,
    project_handle: String,
    track_id: String,
    engine: Option<ai::FillerEngine>,
    short_id: Option<String>,
) -> Result<Vec<transcript::TranscriptCutSuggestion>, String> {
    use tauri::Emitter;
    blocking(move || {
        let emitter = app.clone();
        commands::transcript::transcript_ai_suggest_impl(
            &app.state::<AppState>(),
            &app.state::<commands::transcript::TranscriptState>(),
            project_handle,
            track_id,
            engine,
            short_id,
            &mut |progress| {
                let _ = emitter.emit("transcript-progress", progress);
            },
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn transcript_get(
    app: tauri::AppHandle,
    project_handle: String,
    track_id: String,
    short_id: Option<String>,
) -> Result<Option<transcript::TranscriptView>, String> {
    // A long transcript takes a while to read and place: not on the window's thread.
    blocking(move || {
        commands::transcript::transcript_get_impl(
            &app.state::<AppState>(),
            project_handle,
            track_id,
            short_id,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn transcript_run(
    app: tauri::AppHandle,
    project_handle: String,
    track_id: String,
) -> Result<commands::transcript::TranscriptRunResult, String> {
    use tauri::Emitter;
    blocking(move || {
        let emitter = app.clone();
        commands::transcript::transcript_run_impl(
            &app.state::<AppState>(),
            &app.state::<commands::transcript::TranscriptState>(),
            project_handle,
            track_id,
            Default::default(),
            &mut |progress| {
                let _ = emitter.emit("transcript-progress", progress);
            },
        )
    })
    .await
}

/// Asks for a word transcript made in another tool, then reads it as sound `track_id`'s
/// transcript (FTG-5); None when cancelled.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn transcript_import(
    app: tauri::AppHandle,
    project_handle: String,
    track_id: String,
) -> Result<Option<commands::transcript::TranscriptRunResult>, String> {
    let picked = on_main_thread(app.clone(), move || {
        rfd::FileDialog::new()
            .set_title("Import a transcript")
            .add_filter("Timed words (JSON, SRT, VTT)", &["json", "srt", "vtt"])
            .pick_file()
    })
    .await?;
    let Some(path) = picked else {
        return Ok(None);
    };
    blocking(move || {
        commands::transcript::transcript_import_impl(
            &app.state::<AppState>(),
            project_handle,
            track_id,
            &path,
        )
    })
    .await
    .map(Some)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn transcript_cancel(state: State<'_, commands::transcript::TranscriptState>) {
    commands::transcript::transcript_cancel_impl(&state)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn transcript_suggestions(
    app: tauri::AppHandle,
    project_handle: String,
    track_id: String,
    short_id: Option<String>,
) -> Result<Vec<transcript::TranscriptCutSuggestion>, String> {
    blocking(move || {
        commands::transcript::transcript_suggestions_impl(
            &app.state::<AppState>(),
            project_handle,
            track_id,
            short_id,
        )
    })
    .await
}

/// The caption track: the captioned transcript's cues in edited time.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_caption_cues(
    app: tauri::AppHandle,
    project_handle: String,
    short_id: Option<String>,
) -> Result<commands::transcript::CaptionTrackView, String> {
    blocking(move || {
        commands::transcript::project_caption_cues_impl(
            &app.state::<AppState>(),
            project_handle,
            short_id,
        )
    })
    .await
}

/// The sound effects lane: its clicks and whooshes in edited time.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_sound_effects(
    app: tauri::AppHandle,
    project_handle: String,
    short_id: Option<String>,
) -> Result<Vec<sound_effects::Effect>, String> {
    blocking(move || {
        commands::project_sound_effects_impl(&app.state::<AppState>(), project_handle, short_id)
    })
    .await
}

/// Edits a caption from the timeline (text, timing, split, merge, hide), saved in the transcript.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn transcript_caption_edit(
    state: State<'_, AppState>,
    project_handle: String,
    track_id: String,
    edit: commands::transcript::CaptionEdit,
    short_id: Option<String>,
) -> Result<commands::transcript::CaptionTrackView, String> {
    commands::transcript::transcript_caption_edit_impl(
        &state,
        project_handle,
        track_id,
        edit,
        short_id,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn transcript_strip_punctuation(
    state: State<'_, AppState>,
    project_handle: String,
    track_id: String,
    short_id: Option<String>,
) -> Result<transcript::TranscriptView, String> {
    commands::transcript::transcript_strip_punctuation_impl(
        &state,
        project_handle,
        track_id,
        short_id,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn transcript_set_word_text(
    state: State<'_, AppState>,
    project_handle: String,
    track_id: String,
    word_id: String,
    text: String,
    short_id: Option<String>,
) -> Result<transcript::TranscriptView, String> {
    commands::transcript::transcript_set_word_text_impl(
        &state,
        project_handle,
        track_id,
        word_id,
        text,
        short_id,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn transcript_dismiss_suggestions(
    state: State<'_, AppState>,
    project_handle: String,
    track_id: String,
    ids: Vec<String>,
    dismissed: bool,
    short_id: Option<String>,
) -> Result<Vec<transcript::TranscriptCutSuggestion>, String> {
    commands::transcript::transcript_dismiss_suggestions_impl(
        &state,
        project_handle,
        track_id,
        ids,
        dismissed,
        short_id,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn transcript_cut_words(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    track_id: String,
    word_ids: Vec<String>,
    expected_word_stamp: Option<String>,
    short_id: Option<String>,
) -> Result<project::OpenedProject, String> {
    commands::transcript::transcript_cut_words_checked_impl(
        &state,
        project_handle,
        expected_revision,
        track_id,
        word_ids,
        expected_word_stamp,
        short_id,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn transcript_download_model(
    app: tauri::AppHandle,
    model: Option<String>,
) -> Result<transcript::TranscriptSettingsView, String> {
    use tauri::Emitter;
    blocking(move || {
        let emitter = app.clone();
        commands::transcript::transcript_download_model_impl(
            &app.state::<commands::transcript::TranscriptState>(),
            model.as_deref(),
            &mut |progress| {
                let _ = emitter.emit("transcript-model-progress", progress);
            },
        )
    })
    .await
}

/// What runs in the background (UI-26).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn jobs_list() -> Vec<jobs::JobView> {
    jobs::list()
}

/// Pauses, stops or restarts a background task.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn jobs_ask(id: u64, ask: jobs::Ask) -> Result<Vec<jobs::JobView>, String> {
    blocking(move || {
        jobs::ask(id, ask)?;
        Ok(jobs::list())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn graphics_runtime_status() -> graphics::runtime::RuntimeStatus {
    commands::graphics::graphics_runtime_status_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn graphics_runtime_install(
    app: tauri::AppHandle,
) -> Result<graphics::runtime::RuntimeStatus, String> {
    use tauri::Emitter;
    blocking(move || {
        commands::graphics::graphics_runtime_install_impl(&mut |progress| {
            let _ = app.emit("graphics-runtime-progress", progress);
        })
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn graphics_runtime_cancel() {
    commands::graphics::graphics_runtime_cancel_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn graphics_runtime_remove() -> Result<graphics::runtime::RuntimeStatus, String> {
    tauri::async_runtime::spawn_blocking(commands::graphics::graphics_runtime_remove_impl)
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn graphics_templates() -> Vec<graphics::templates::TemplateView> {
    commands::graphics::graphics_templates_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn graphics_render_again() {
    commands::graphics::graphics_render_again_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn project_graphic_create(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    template: String,
    name: Option<String>,
    variables: serde_json::Map<String, serde_json::Value>,
    at_us: u64,
    length_us: Option<u64>,
) -> Result<commands::graphics::GraphicCreated, String> {
    blocking(move || {
        commands::graphics::project_graphic_create_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            template,
            name,
            variables,
            at_us,
            length_us,
        )
    })
    .await
}

/// Makes a graphic (a template, a library item, or a copy of one of the video's) and places it
/// on take short `short_id`'s own timeline at `at_us`, one undo step.
#[cfg(feature = "tauri-app")]
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn project_short_graphic_add(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    short_id: String,
    from: commands::graphics::ShortGraphicFrom,
    at_us: u64,
    length_us: Option<u64>,
    mode: Option<shorts::GraphicSlot>,
) -> Result<commands::graphics::GraphicCreated, String> {
    blocking(move || {
        commands::graphics::project_short_graphic_add_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            short_id,
            from,
            at_us,
            length_us,
            mode,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn graphic_live_waiting(
    app: tauri::AppHandle,
    project_handle: String,
) -> Result<Vec<graphics::live::Waiting>, String> {
    blocking(move || {
        commands::graphics::graphic_live_waiting_impl(&app.state::<AppState>(), project_handle)
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn graphic_live_open(
    app: tauri::AppHandle,
    project_handle: String,
    clip_id: String,
) -> Result<graphics::live::Page, String> {
    blocking(move || {
        commands::graphics::graphic_live_open_impl(
            &app.state::<AppState>(),
            project_handle,
            clip_id,
        )
    })
    .await
}

/// Says which graphic's page is on screen (none: the preview draws them all).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn graphic_live_show(clip_id: Option<String>) {
    graphics::live::show(clip_id);
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn graphic_live_close() -> Result<(), String> {
    blocking(move || {
        graphics::live::close();
        Ok(())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_graphic_get(
    state: State<'_, AppState>,
    project_handle: String,
    asset_id: String,
) -> Result<graphics::GraphicView, String> {
    commands::graphics::project_graphic_get_impl(&state, project_handle, asset_id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_graphics_list(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<Vec<commands::graphics::GraphicListed>, String> {
    commands::graphics::project_graphics_list_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_frame_thumbnail(
    app: tauri::AppHandle,
    project_handle: String,
    at_us: u64,
    width: u32,
) -> Result<String, String> {
    blocking(move || {
        commands::graphics::project_frame_thumbnail_impl(
            &app.state::<AppState>(),
            project_handle,
            at_us,
            width,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_clip_thumbnails(
    app: tauri::AppHandle,
    project_handle: String,
    asset_id: String,
    stream: String,
    times_us: Vec<u64>,
    height: u32,
) -> Result<Vec<commands::thumbs::Thumbnail>, String> {
    blocking(move || {
        commands::thumbs::project_clip_thumbnails_impl(
            &app.state::<AppState>(),
            project_handle,
            asset_id,
            stream,
            times_us,
            height,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_graphic_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    variables: serde_json::Map<String, serde_json::Value>,
    name: Option<String>,
    style: Option<String>,
) -> Result<commands::graphics::GraphicUpdated, String> {
    commands::graphics::project_graphic_set_impl(
        &state,
        project_handle,
        expected_revision,
        asset_id,
        variables,
        name,
        style,
    )
}

/// A version of a graphic beside it (GFX-4), playing in its place at once with `use_it`.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_graphic_version_new(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    note: Option<String>,
    use_it: bool,
) -> Result<commands::graphics::GraphicVersioned, String> {
    commands::graphics::project_graphic_version_new_impl(
        &state,
        project_handle,
        expected_revision,
        asset_id,
        note,
        use_it,
    )
}

/// Plays version `asset_id` where its family plays now.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_graphic_version_use(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
) -> Result<project::OpenedProject, String> {
    commands::graphics::project_graphic_version_use_impl(
        &state,
        project_handle,
        expected_revision,
        asset_id,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_graphic_look_set(
    state: State<'_, AppState>,
    project_handle: String,
    asset_id: String,
    tokens: std::collections::BTreeMap<String, Option<String>>,
) -> Result<commands::graphics::GraphicUpdated, String> {
    commands::graphics::project_graphic_look_set_impl(&state, project_handle, asset_id, tokens)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn presets(
    state: State<'_, AppState>,
    project_handle: Option<String>,
) -> Result<commands::preset::PresetsView, String> {
    commands::preset::presets_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_preset_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    name: String,
    target: Option<commands::preset::PresetTarget>,
) -> Result<project::OpenedProject, String> {
    commands::preset::project_preset_set_impl(
        &state,
        project_handle,
        expected_revision,
        name,
        target.unwrap_or_default(),
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_preset_reset(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    part: Option<String>,
    field: Option<String>,
) -> Result<project::OpenedProject, String> {
    commands::preset::project_preset_reset_impl(
        &state,
        project_handle,
        expected_revision,
        part,
        field,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_save_from_project(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    name: Option<String>,
    workflow: Option<preset::workflow::Workflow>,
) -> Result<project::OpenedProject, String> {
    commands::preset::preset_save_from_project_impl(
        &state,
        project_handle,
        expected_revision,
        name,
        workflow,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_versions(name: String) -> Result<Vec<preset::store::VersionView>, String> {
    preset::store::versions(&name)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_restore(
    state: State<'_, AppState>,
    name: String,
    version: u32,
) -> Result<preset::PresetView, String> {
    commands::preset::preset_restore_impl(&state, name, version)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_save(
    state: State<'_, AppState>,
    input: preset::store::PresetInput,
    from: Option<String>,
) -> Result<preset::PresetView, String> {
    commands::preset::preset_save_impl(&state, input, from)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_take_builtin(
    state: State<'_, AppState>,
    name: String,
    parts: Option<Vec<String>>,
) -> Result<commands::preset::TakenView, String> {
    commands::preset::preset_take_builtin_impl(&state, name, parts)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_bring_back(state: State<'_, AppState>, id: String) -> Result<preset::PresetView, String> {
    commands::preset::preset_bring_back_impl(&state, id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_cleanup_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    cleanup: preset::settings::CleanupSettings,
) -> Result<project::OpenedProject, String> {
    commands::preset::project_cleanup_set_impl(&state, project_handle, expected_revision, cleanup)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_export_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    export: preset::settings::ExportPreferences,
) -> Result<project::OpenedProject, String> {
    commands::preset::project_export_set_impl(
        &state,
        project_handle,
        expected_revision,
        export,
        true,
    )
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_rename(
    state: State<'_, AppState>,
    name: String,
    to: String,
) -> Result<preset::PresetView, String> {
    commands::preset::preset_rename_impl(&state, name, to)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn preset_remove(state: State<'_, AppState>, name: String) -> Result<(), String> {
    commands::preset::preset_remove_impl(&state, name)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn clip_colour(
    app: tauri::AppHandle,
    project_handle: String,
    clip_id: String,
    from: commands::style::ColourFrom,
) -> Result<commands::style::ClipColour, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        commands::style::clip_colour_impl(&state, Some(project_handle), &clip_id, from)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn camera_colour(
    app: tauri::AppHandle,
    project_handle: String,
) -> Result<render::auto_grade::Measured, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::style::camera_colour_impl(&app.state::<AppState>(), Some(project_handle))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn lut_import(
    app: tauri::AppHandle,
    project_handle: String,
    path: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::style::lut_import_impl(&app.state::<AppState>(), project_handle, path)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_lut_source(app: tauri::AppHandle) -> Result<Option<String>, String> {
    on_main_thread(app, move || {
        rfd::FileDialog::new()
            .set_title("Choose a LUT")
            .add_filter("3D LUT", &["cube"])
            .pick_file()
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn styles(
    state: State<'_, AppState>,
    project_handle: Option<String>,
) -> Result<commands::style::StylesView, String> {
    commands::style::styles_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn style_save(
    state: State<'_, AppState>,
    input: style::store::StyleInput,
) -> Result<style::StyleView, String> {
    commands::style::style_save_impl(&state, input)
}

/// Asks where to write style `name` as a style file, then writes it (UI-17); None when cancelled.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn style_export(
    app: tauri::AppHandle,
    name: String,
) -> Result<Option<style::transfer::Exported>, String> {
    let file_name = format!("{name}.{}", style::transfer::EXTENSION);
    let picked = on_main_thread(app, move || {
        rfd::FileDialog::new()
            .set_title("Export a style")
            .set_file_name(&file_name)
            .add_filter("Aero Studio style", &[style::transfer::EXTENSION])
            .save_file()
    })
    .await?;
    let Some(path) = picked else {
        return Ok(None);
    };
    blocking(move || commands::style::style_export_impl(name, path.to_string_lossy().into_owned()))
        .await
        .map(Some)
}

/// Asks for a style file, then adds its style (UI-17); None when cancelled.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn style_import(app: tauri::AppHandle) -> Result<Option<style::transfer::Imported>, String> {
    let picked = on_main_thread(app, move || {
        rfd::FileDialog::new()
            .set_title("Import a style")
            .add_filter("Aero Studio style", &[style::transfer::EXTENSION])
            .pick_file()
    })
    .await?;
    let Some(path) = picked else {
        return Ok(None);
    };
    blocking(move || commands::style::style_import_impl(path.to_string_lossy().into_owned()))
        .await
        .map(Some)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn style_remove(state: State<'_, AppState>, name: String) -> Result<(), String> {
    commands::style::style_remove_impl(&state, name)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn suggestions(
    app: tauri::AppHandle,
    recent: Vec<String>,
) -> Result<commands::suggestions::SuggestionsView, String> {
    blocking(move || commands::suggestions::suggestions_impl(&app.state::<AppState>(), recent))
        .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn suggestion_accept(
    app: tauri::AppHandle,
    id: String,
) -> Result<commands::suggestions::SuggestionsView, String> {
    blocking(move || commands::suggestions::suggestion_accept_impl(&app.state::<AppState>(), id))
        .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn suggestion_skip(id: String) -> Result<commands::suggestions::SuggestionsView, String> {
    commands::suggestions::suggestion_skip_impl(id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn style_bring_back(state: State<'_, AppState>, id: String) -> Result<style::StyleView, String> {
    commands::style::style_bring_back_impl(&state, id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_style_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    name: String,
) -> Result<project::OpenedProject, String> {
    commands::style::project_style_set_impl(&state, project_handle, expected_revision, name)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_color_set(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    set: style::parts::ColorSet,
) -> Result<project::OpenedProject, String> {
    commands::style::project_color_set_impl(&state, project_handle, expected_revision, set)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn style_part_save(input: style::parts::PartInput) -> Result<String, String> {
    style::parts::save(&input)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn graphics_in_line_plan(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<Vec<graphics::restyle::Plan>, String> {
    commands::graphics::graphics_in_line_plan_impl(&state, project_handle)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn project_graphics_in_line(
    state: State<'_, AppState>,
    project_handle: String,
    expected_revision: u64,
    plans: Vec<graphics::restyle::Plan>,
) -> Result<project::OpenedProject, String> {
    commands::graphics::project_graphics_in_line_impl(
        &state,
        project_handle,
        expected_revision,
        plans,
    )
}

/// Stills of a few of the video's graphics in another style (a few seconds).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn style_preview(
    app: tauri::AppHandle,
    project_handle: String,
    style: style::Style,
) -> Result<Vec<commands::graphics::LookStill>, String> {
    blocking(move || {
        commands::graphics::style_preview_impl(&app.state::<AppState>(), project_handle, style)
    })
    .await
}

/// A style's look as stills for the Styles page (UI-17): its caption, a chapter title and a card.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn style_stills(
    name: String,
    color_set: style::parts::ColorSet,
) -> Result<commands::graphics::StyleStills, String> {
    blocking(move || commands::graphics::style_stills_impl(name, color_set)).await
}

/// A part of a style as it moves, for its play button on the Styles page (UI-17).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn style_play(
    name: String,
    color_set: style::parts::ColorSet,
    part: commands::graphics::StylePlayPart,
) -> Result<Vec<commands::graphics::StyleMoving>, String> {
    blocking(move || commands::graphics::style_play_impl(name, color_set, part)).await
}

/// A template's or library graphic's card on the Graphics page (UI-12), in the project's look.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn graphic_card(
    app: tauri::AppHandle,
    project_handle: String,
    id: String,
    library_item: bool,
) -> Result<commands::graphics::GraphicCard, String> {
    blocking(move || {
        commands::graphics::graphic_card_impl(
            &app.state::<AppState>(),
            project_handle,
            id,
            library_item,
        )
    })
    .await
}

/// The cards drawn before, all at once: shown while the rest are drawn.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn graphic_cards_drawn(
    app: tauri::AppHandle,
    project_handle: String,
) -> Result<std::collections::BTreeMap<String, commands::graphics::GraphicCard>, String> {
    blocking(move || {
        commands::graphics::graphic_cards_drawn_impl(&app.state::<AppState>(), project_handle)
    })
    .await
}

/// The look check (KIT-9): this video in its style and up to two more, light and dark.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn style_look_check(
    app: tauri::AppHandle,
    project_handle: String,
) -> Result<commands::style::LookBoard, String> {
    blocking(move || {
        commands::style::style_look_check_impl(&app.state::<AppState>(), project_handle)
    })
    .await
}

/// Keeps a style asked for from references in the Style panel for the user's agent (STY-3) and
/// answers it as a prompt to paste.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn style_request_set(
    references: Vec<String>,
    brief: String,
    name: Option<String>,
) -> Result<String, String> {
    let request = style::request::save(
        &transcript::settings::config_dir(),
        style::request::StyleRequest {
            references,
            brief,
            name,
        },
    )?;
    Ok(style::request::prompt(&request))
}

/// The style request waiting for the agent, if one is.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn style_request_get() -> Option<style::request::StyleRequest> {
    style::request::load(&transcript::settings::config_dir())
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn style_request_clear() {
    style::request::clear(&transcript::settings::config_dir())
}

/// A logo or font file for a style.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_brand_file(app: tauri::AppHandle, kind: String) -> Result<Option<String>, String> {
    on_main_thread(app, move || {
        let (title, label, extensions): (&str, &str, &[&str]) = if kind == "font" {
            (
                "Choose a font file",
                "Fonts",
                &["woff2", "woff", "ttf", "otf"],
            )
        } else {
            (
                "Choose a logo",
                "Images",
                &["png", "svg", "jpg", "jpeg", "webp"],
            )
        };
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(label, extensions)
            .pick_file()
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn graphics_library() -> Vec<graphics::library::LibraryView> {
    commands::graphics::graphics_library_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn graphics_library_remove(id: String) -> Result<(), String> {
    commands::graphics::graphics_library_remove_impl(id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn graphics_library_tag(
    id: String,
    tags: Vec<String>,
) -> Result<graphics::library::LibraryView, String> {
    commands::graphics::graphics_library_tag_impl(id, tags)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn graphics_library_sheet(id: String) -> Result<Option<String>, String> {
    blocking(move || commands::graphics::graphics_library_sheet_impl(id)).await
}

/// How a gate run is going, for the page: `{fraction, message}`.
#[cfg(feature = "tauri-app")]
fn emit_check_progress(app: &tauri::AppHandle, fraction: f64, message: &str) {
    use tauri::Emitter;
    let _ = app.emit(
        "graphics-check-progress",
        serde_json::json!({ "fraction": fraction, "message": message }),
    );
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_graphic_library_save(
    app: tauri::AppHandle,
    project_handle: String,
    request: commands::graphics::LibrarySave,
) -> Result<commands::graphics::LibrarySaved, String> {
    blocking(move || {
        commands::graphics::project_graphic_library_save_impl(
            &app.state::<AppState>(),
            project_handle,
            request,
            &mut |fraction, message| emit_check_progress(&app, fraction, message),
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn project_graphic_from_library(
    app: tauri::AppHandle,
    project_handle: String,
    expected_revision: u64,
    library_id: String,
    at_us: u64,
    length_us: Option<u64>,
) -> Result<commands::graphics::GraphicCreated, String> {
    blocking(move || {
        commands::graphics::project_graphic_from_library_impl(
            &app.state::<AppState>(),
            project_handle,
            expected_revision,
            library_id,
            at_us,
            length_us,
        )
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn export_start(
    state: State<'_, AppState>,
    project_handle: String,
    settings: export::ExportSettings,
    queue: Option<bool>,
) -> Result<export::ExportStatus, String> {
    commands::export_start_impl(&state, project_handle, settings, queue.unwrap_or(false))
}

/// The open project's exports: waiting, running, and what went out (DLV-2).
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn export_deliveries(
    state: State<'_, AppState>,
    project_handle: String,
) -> Result<Vec<export::deliveries::DeliveryView>, String> {
    commands::export_deliveries_impl(&state, project_handle)
}

/// What changed in the edit since the last video export, at times in the edit now (DLV-6).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn export_changes(
    app: tauri::AppHandle,
    project_handle: String,
) -> Result<export::changes::ChangesView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::export_changes_impl(&app.state::<AppState>(), project_handle)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Where real viewers left the posted video and the retention review's guesses, on the edit
/// now, from what is kept (VIEW-1).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_viewers(
    app: tauri::AppHandle,
    project_handle: String,
) -> Result<publish::viewers::ViewersView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::publish::viewers_impl(&app.state::<AppState>(), &project_handle)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Asks YouTube, through Zernio, where viewers left the posted video (VIEW-1).
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn publish_viewers_fetch(
    app: tauri::AppHandle,
    project_handle: String,
    link: Option<String>,
) -> Result<publish::viewers::ViewersView, String> {
    tauri::async_runtime::spawn_blocking(move || {
        commands::publish::viewers_fetch_impl(&app.state::<AppState>(), &project_handle, link)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Makes an export in the list again from the edit as it is now.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn export_again(
    state: State<'_, AppState>,
    project_handle: String,
    job_id: String,
) -> Result<(), String> {
    commands::export_again_impl(&state, project_handle, job_id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn export_forget(
    state: State<'_, AppState>,
    project_handle: String,
    job_id: String,
) -> Result<(), String> {
    commands::export_forget_impl(&state, project_handle, job_id)
}

/// Saves subtitles, the transcript or the sound alone; answers with the file's path.
#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn export_file(
    app: tauri::AppHandle,
    project_handle: String,
    short_id: Option<String>,
    kind: export::files::FileKind,
    destination: Option<String>,
) -> Result<String, String> {
    blocking(move || {
        commands::export_file_impl(
            &app.state::<AppState>(),
            project_handle,
            short_id,
            kind,
            destination,
            &mut |_| {},
        )
        .map(|path| path.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn export_status(
    state: State<'_, AppState>,
    job_id: Option<String>,
) -> Result<export::ExportStatus, String> {
    commands::export_status_impl(&state, job_id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn export_cancel(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<export::ExportStatus, String> {
    commands::export_cancel_impl(&state, job_id)
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn get_default_projects_dir() -> String {
    commands::get_default_projects_dir_impl()
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_project_folder(app: tauri::AppHandle) -> Result<Option<String>, String> {
    pick_directory_dialog(
        app,
        "Open an Aero Studio project",
        commands::default_projects_dir(),
    )
    .await
}

#[cfg(feature = "tauri-app")]
async fn pick_directory_dialog(
    app: tauri::AppHandle,
    title: &'static str,
    directory: std::path::PathBuf,
) -> Result<Option<String>, String> {
    on_main_thread(app, move || {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if directory.is_dir() {
            dialog = dialog.set_directory(&directory);
        }
        dialog
            .pick_folder()
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_wallpaper_source(app: tauri::AppHandle) -> Result<Option<String>, String> {
    on_main_thread(app, move || {
        rfd::FileDialog::new()
            .set_title("Choose wallpaper")
            .add_filter("Images", &["png", "jpg", "jpeg"])
            .pick_file()
            .map(|path| path.to_string_lossy().into_owned())
    })
    .await
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
async fn pick_export_destination(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    project_handle: Option<String>,
) -> Result<Option<String>, String> {
    let (default_dir, default_filename, bundle_root) = {
        let opened = state.opened_project.lock();
        if let Some(reader) = opened.as_ref() {
            if let Some(ref handle) = project_handle {
                if reader.summary.project_handle != *handle {
                    return Err("Stale project handle".into());
                }
            }
            let root = reader.root().to_path_buf();
            let parent = root.parent().unwrap_or(&root).to_path_buf();
            let project_name = reader.summary.name.clone();
            let filename = crate::export::default_export_filename(&project_name);
            (parent, filename, Some(root))
        } else {
            (
                commands::default_projects_dir(),
                "Untitled.mp4".to_string(),
                None,
            )
        }
    };
    pick_save_file_dialog(
        app,
        "Export Video",
        default_dir,
        default_filename,
        bundle_root,
    )
    .await
}

#[cfg(feature = "tauri-app")]
async fn pick_save_file_dialog(
    app: tauri::AppHandle,
    title: &'static str,
    directory: std::path::PathBuf,
    default_filename: String,
    bundle_root: Option<std::path::PathBuf>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        app.run_on_main_thread(move || {
            let mut dialog = rfd::FileDialog::new()
                .set_title(title)
                .set_file_name(&default_filename)
                .add_filter("MP4 Video", &["mp4"]);
            if directory.is_dir() {
                dialog = dialog.set_directory(&directory);
            }
            let picked = dialog
                .save_file()
                .map(|path| path.to_string_lossy().into_owned());
            let _ = tx.send(picked);
        })
        .map_err(|error| error.to_string())?;
        let picked = rx.recv().map_err(|error| error.to_string())?;
        if let Some(ref path_str) = picked {
            let path = std::path::PathBuf::from(path_str);
            if crate::export::is_inside_bundle(&path, bundle_root.as_deref()) {
                return Err("Export destination cannot be inside the project bundle".into());
            }
        }
        Ok(picked)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn set_window_title(window: tauri::Window, title: String) -> Result<(), String> {
    window.set_title(&title).map_err(|e| e.to_string())
}

/// The longest closing the window waits for the page to save what is being changed.
#[cfg(feature = "tauri-app")]
const CLOSE_WITHIN: std::time::Duration = std::time::Duration::from_secs(3);

/// Closes the window: the page saved what was being changed.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn window_close(window: tauri::Window) -> Result<(), String> {
    window.destroy().map_err(|e| e.to_string())
}

#[cfg(feature = "tauri-app")]
#[tauri::command]
fn show_in_finder(path: String) -> Result<(), String> {
    commands::show_in_finder_impl(path)
}

/// Opens a Zernio or YouTube page in the user's browser (PUB-2: making a key, connecting a
/// channel, checking a video in Studio). Other addresses are refused.
#[cfg(feature = "tauri-app")]
#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    let parsed = url::Url::parse(&url).map_err(|_| "Not a web address".to_string())?;
    let host = parsed.host_str().unwrap_or_default();
    let allowed = [
        "zernio.com",
        "youtube.com",
        "studio.youtube.com",
        "youtu.be",
        "treg.to",
    ];
    if parsed.scheme() != "https"
        || !allowed
            .iter()
            .any(|a| host == *a || host.ends_with(&format!(".{a}")))
    {
        return Err("Only Zernio and YouTube pages open from here".into());
    }
    #[cfg(windows)]
    let result = std::process::Command::new("explorer")
        .arg(parsed.as_str())
        .spawn();
    #[cfg(target_os = "macos")]
    let result = std::process::Command::new("open")
        .arg(parsed.as_str())
        .spawn();
    #[cfg(not(any(windows, target_os = "macos")))]
    let result = std::process::Command::new("xdg-open")
        .arg(parsed.as_str())
        .spawn();
    result.map(|_| ()).map_err(|e| e.to_string())
}

/// Items of the Mac's Edit menu that the page does itself ([`mac_menu`]); the names are
/// `EditMenuAction` in `front-end/src/lib/macMenu.ts`.
#[cfg(all(feature = "tauri-app", target_os = "macos"))]
const MAC_EDIT_ITEMS: [&str; 3] = ["undo", "redo", "selectAll"];

/// The Mac's menu bar. WebKit gives the page every key first and the menu only those the page
/// did not take, so the timeline keeps ⌘Z, ⌘C and the rest. Cut, Copy and Paste are the system's
/// own, which is how a text field gets them. Undo, Redo and Select All go to the page, since the
/// system's own undo knows only text and its Select All paints the whole window.
#[cfg(all(feature = "tauri-app", target_os = "macos"))]
fn mac_menu(app: &tauri::AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    use tauri::menu::{
        AboutMetadata, Menu, MenuItem, PredefinedMenuItem as Item, Submenu, WINDOW_SUBMENU_ID,
    };
    let info = app.package_info();
    let about = AboutMetadata {
        name: Some(info.name.clone()),
        version: Some(info.version.to_string()),
        ..Default::default()
    };
    let line = || Item::separator(app);
    let [undo, redo, select_all] = MAC_EDIT_ITEMS;
    Menu::with_items(
        app,
        &[
            &Submenu::with_items(
                app,
                &info.name,
                true,
                &[
                    &Item::about(app, None, Some(about))?,
                    &line()?,
                    &Item::services(app, None)?,
                    &line()?,
                    &Item::hide(app, None)?,
                    &Item::hide_others(app, None)?,
                    &Item::show_all(app, None)?,
                    &line()?,
                    &Item::quit(app, None)?,
                ],
            )?,
            &Submenu::with_items(
                app,
                "Edit",
                true,
                &[
                    &MenuItem::with_id(app, undo, "Undo", true, Some("Cmd+Z"))?,
                    &MenuItem::with_id(app, redo, "Redo", true, Some("Cmd+Shift+Z"))?,
                    &line()?,
                    &Item::cut(app, None)?,
                    &Item::copy(app, None)?,
                    &Item::paste(app, None)?,
                    &MenuItem::with_id(app, select_all, "Select All", true, Some("Cmd+A"))?,
                ],
            )?,
            &Submenu::with_items(app, "View", true, &[&Item::fullscreen(app, None)?])?,
            &Submenu::with_id_and_items(
                app,
                WINDOW_SUBMENU_ID,
                "Window",
                true,
                &[
                    &Item::minimize(app, None)?,
                    &Item::maximize(app, None)?,
                    &line()?,
                    &Item::close_window(app, None)?,
                ],
            )?,
        ],
    )
}

#[cfg(feature = "tauri-app")]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "macos")]
    let builder = builder.menu(mac_menu).on_menu_event(|app, event| {
        use tauri::Emitter;
        if MAC_EDIT_ITEMS.contains(&event.id().as_ref()) {
            let _ = app.emit("aeroedits-edit-menu", event.id().as_ref());
        }
    });
    builder
        // A graphic's own page, for the preview (GFX-13): files of open pages only.
        .register_asynchronous_uri_scheme_protocol(
            graphics::live::SCHEME,
            |_, request, responder| {
                let path = request.uri().path().to_string();
                std::thread::spawn(move || {
                    let mut response = tauri::http::Response::builder();
                    let body = match graphics::live::answer(&path) {
                        Some((headers, body)) => {
                            for (name, value) in headers {
                                response = response.header(name, value);
                            }
                            body
                        }
                        None => {
                            response = response.status(404);
                            Vec::new()
                        }
                    };
                    if let Ok(response) = response.body(body) {
                        responder.respond(response);
                    }
                });
            },
        )
        .manage(commands::AppState::default())
        .manage(commands::transcript::TranscriptState::default())
        .setup(|app| {
            playback::engine::start(app.handle().clone());
            // Renders finishing (or failing, or moving along) change what the page shows.
            let handle = app.handle().clone();
            graphics::render::set_listener(std::sync::Arc::new(move || {
                use tauri::Emitter;
                let _ = handle.emit("aeroedits-graphics-updated", ());
            }));
            let handle = app.handle().clone();
            jobs::set_listener(std::sync::Arc::new(move || {
                use tauri::Emitter;
                let _ = handle.emit("aeroedits-jobs", jobs::list());
            }));
            let handle = app.handle().clone();
            media::declick::set_listener(std::sync::Arc::new(move || {
                handle
                    .state::<commands::AppState>()
                    .playback
                    .lock()
                    .sound_changed();
            }));
            mcp::start_if_enabled(&transcript::settings::config_dir(), mcp_host(app.handle()));
            Ok(())
        })
        .on_window_event(|window, event| {
            // The page saves what is still being changed, then closes the window itself
            // (`window_close`). One that no longer answers is closed all the same.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                use tauri::Emitter;
                static ASKED: std::sync::Once = std::sync::Once::new();
                api.prevent_close();
                ASKED.call_once(|| {
                    let _ = window.emit("aeroedits-closing", ());
                    let window = window.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(CLOSE_WITHIN);
                        let _ = window.destroy();
                    });
                });
            }
            if let tauri::WindowEvent::Destroyed = event {
                let _ = commands::preview_detach_impl(
                    &window.state::<AppState>(),
                    window.label().to_string(),
                );
            }
        })
        .invoke_handler(tauri::generate_handler![
            open_project,
            home_videos,
            find_everywhere,
            channels_list,
            channel_save,
            channel_remove,
            channel_name_answer,
            project_channel_set,
            ideas_page,
            ideas_refresh,
            idea_status,
            ideas_add_niche,
            idea_make,
            project_idea,
            project_idea_tick,
            home_picture,
            recordings_list,
            project_recording_add,
            project_stream_from_link,
            live_plan_create,
            live_plan_save,
            recording_try_plan,
            recording_try_check,
            recorder_view,
            recorder_connect,
            recorder_ask,
            recorder_let_go,
            recorder_open,
            jobs_list,
            jobs_ask,
            graphics_runtime_status,
            graphics_runtime_install,
            graphics_runtime_cancel,
            graphics_runtime_remove,
            graphics_templates,
            graphics_render_again,
            project_graphic_create,
            project_short_graphic_add,
            project_graphic_get,
            graphic_live_waiting,
            graphic_live_open,
            graphic_live_show,
            graphic_live_close,
            project_graphics_list,
            project_frame_thumbnail,
            project_clip_thumbnails,
            project_graphic_set,
            project_graphic_version_new,
            project_graphic_version_use,
            project_graphic_look_set,
            presets,
            project_preset_set,
            project_preset_reset,
            preset_save_from_project,
            preset_save,
            preset_remove,
            preset_take_builtin,
            preset_bring_back,
            preset_rename,
            preset_versions,
            preset_restore,
            project_cleanup_set,
            project_export_set,
            styles,
            camera_colour,
            clip_colour,
            lut_import,
            pick_lut_source,
            style_save,
            style_remove,
            style_bring_back,
            suggestions,
            suggestion_accept,
            suggestion_skip,
            style_export,
            style_import,
            project_style_set,
            project_color_set,
            style_part_save,
            style_preview,
            style_stills,
            style_play,
            graphic_card,
            graphic_cards_drawn,
            style_look_check,
            graphics_in_line_plan,
            project_graphics_in_line,
            pick_brand_file,
            style_request_set,
            style_request_get,
            style_request_clear,
            graphics_library,
            graphics_library_remove,
            graphics_library_tag,
            graphics_library_sheet,
            project_graphic_library_save,
            project_graphic_from_library,
            close_project,
            project_rename,
            project_waveform_overview,
            project_face_tracks,
            project_zoom_suggestions,
            project_zoom_accept,
            project_zoom_reload,
            project_zoom_settings_set,
            project_zoom_dismiss,
            project_zoom_update,
            project_zoom_add,
            project_zoom_delete,
            project_layout_update,
            project_layouts_pick,
            project_layouts_change,
            layout_favourites_list,
            layout_favourite_save,
            layout_favourite_remove,
            project_audio_update,
            project_captions_update,
            project_sequence_edit,
            project_media_import,
            project_media_from_link,
            project_media_link_stop,
            project_spend,
            project_media_roles,
            project_media_licence,
            image_library_list,
            image_library_search,
            image_library_pictures,
            sound_library_list,
            sound_library_preview,
            sound_library_add,
            sound_library_remove,
            project_sound_place,
            meme_library_list,
            meme_library_preview,
            meme_library_add,
            meme_library_remove,
            project_meme_place,
            music_library_list,
            music_library_preview,
            music_library_add,
            music_library_update,
            music_library_remove,
            project_music_place,
            project_effects_at,
            project_effect_add,
            project_effect_end,
            project_effect_move,
            project_effects_set,
            project_caption_cues,
            project_sound_effects,
            transcript_caption_edit,
            project_short_view,
            project_short_resync,
            playback_focus_short,
            project_media_remove,
            pick_media_files,
            pick_media_folder,
            project_undo,
            project_redo,
            playback_status,
            playback_play,
            playback_play_range,
            playback_set_speed,
            playback_compare,
            playback_pause,
            playback_seek,
            preview_attach,
            preview_layout,
            preview_status,
            preview_frame,
            preview_quality,
            preview_quality_set,
            preview_detach,
            export_start,
            export_file,
            export_status,
            export_deliveries,
            export_changes,
            publish_viewers,
            publish_viewers_fetch,
            export_again,
            export_forget,
            export_cancel,
            detect_silence,
            detect_non_speech_gaps,
            detect_mouth_noises,
            noise_review,
            project_noise_mutes,
            apply_jump_cuts,
            project_script,
            project_script_save,
            project_notes,
            project_note_anchor,
            project_note_add,
            project_note_edit,
            project_note_close,
            project_note_delete,
            joins_list,
            source_search,
            joins_mark,
            joins_find,
            joins_clear,
            transcript_settings_get,
            transcript_settings_set,
            transcript_set_api_key,
            preset_run_plan,
            preset_run,
            preset_run_stop,
            mcp_status,
            agent_tools,
            mcp_set_enabled,
            mcp_set_autopilot,
            mcp_stop_call,
            proposals_list,
            project_plan_steps,
            proposal_accept,
            proposal_reject,
            proposal_undo,
            proposal_undo_run,
            project_history,
            checkpoint_save,
            checkpoint_rename,
            checkpoint_delete,
            checkpoint_restore,
            version_restore,
            mcp_app_connect,
            mcp_skill_install,
            ai_settings_get,
            ai_settings_set,
            ai_set_api_key,
            transcript_ai_suggest,
            project_chapters_set,
            project_parts_place,
            project_markers_set,
            project_check,
            project_check_frames,
            project_check_fix,
            project_chapters_generate,
            project_shorts_set,
            project_clip_add_words,
            project_clip_arrange,
            project_clip_frame,
            project_clip_stack,
            project_short_from_take,
            project_short_footage,
            project_shorts_generate,
            project_short_export,
            project_vertical_export,
            short_preview_frame,
            project_current,
            transcript_get,
            transcript_run,
            transcript_import,
            transcript_cancel,
            transcript_suggestions,
            transcript_cut_words,
            transcript_set_word_text,
            transcript_strip_punctuation,
            transcript_dismiss_suggestions,
            transcript_download_model,
            get_default_projects_dir,
            pick_project_folder,
            pick_recording_folder,
            pick_project_location,
            project_create,
            faceless_list,
            faceless_made,
            faceless_create,
            faceless_status,
            faceless_discover,
            faceless_ideas,
            faceless_set_aside,
            faceless_triage,
            faceless_pin,
            faceless_separate,
            faceless_join,
            faceless_demand,
            keyword_suggestions,
            faceless_watchlist,
            faceless_watch_add,
            faceless_watch_remove,
            faceless_suggest_x,
            faceless_find_creators,
            faceless_dossier,
            faceless_voice,
            faceless_voice_get,
            faceless_voice_accept,
            faceless_visuals,
            faceless_visuals_get,
            faceless_script_get,
            publish_accounts,
            publish_set_key,
            publish_set_channel,
            publish_set_account,
            publish_checks,
            treg_set_key,
            treg_key_source,
            pexels_set_key,
            pexels_key_source,
            pixabay_set_key,
            pixabay_key_source,
            publish_package,
            publish_package_save,
            export_playable,
            publish_thumbnail_file,
            publish_thumbnail_frame,
            publish_thumbnail_edit,
            publish_thumbnail_generate,
            publish_english,
            characters_list,
            character_pictures,
            character_save,
            character_looks_add,
            character_look_remove,
            character_remove,
            character_voices,
            pick_look_pictures,
            photos_list,
            photo_add,
            photo_remove,
            thumbnail_studio,
            thumbnail_picture,
            thumbnail_draw,
            thumbnail_improve,
            thumbnail_use,
            thumbnail_remove,
            thumbnail_restore,
            thumbnail_add_file,
            thumbnail_add_frame,
            photo_picture,
            photo_save_as,
            photo_sheet,
            character_from_sheet,
            thumbnail_save,
            photo_change,
            photo_add_link,
            photo_channel,
            publish_upload,
            publish_refresh,
            open_url,
            pick_export_destination,
            pick_wallpaper_source,
            set_window_title,
            window_close,
            show_in_finder
        ])
        .build(tauri::generate_context!())
        .expect("error while building the AeroEdits application")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                app.state::<AppState>()
                    .playback_shutdown
                    .store(true, std::sync::atomic::Ordering::Release);
                media::declick::shutdown();
            }
        });
}

/// Commands that read every transcript, run the whole check, copy or probe a file, or put a file
/// into a data URL take long on a long video. Tauri runs a command that is not `async` on the
/// window's own thread, so these would hold the window still (and wait there on the project's
/// lock while a pass has it).
#[cfg(test)]
mod window_thread {
    const HEAVY: &[&str] = &[
        "project_check",
        "project_check_frames",
        "project_check_fix",
        "joins_find",
        "sound_library_add",
        "sound_library_preview",
        "music_library_add",
        "meme_library_add",
        "graphics_library_sheet",
        "checkpoint_restore",
        "version_restore",
        "source_search",
    ];

    #[test]
    fn heavy_commands_leave_the_window_thread() {
        let source = include_str!("lib.rs");
        for name in HEAVY {
            let sync = format!("\nfn {name}(");
            let off = format!("\nasync fn {name}(");
            assert!(source.contains(&off), "{name} is not an async command");
            assert!(
                !source.contains(&sync),
                "{name} runs on the window's thread"
            );
        }
    }
}
