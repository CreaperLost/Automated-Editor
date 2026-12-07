//! Graphics: the renderer's install, the templates, and making and changing graphics in the
//! open project.
use super::{require_handle, AppState};
use crate::graphics::{self, gate, library, render, runtime, templates};
use crate::project::OpenedProject;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::atomic::{AtomicBool, Ordering};

/// One install at a time, and its cancel switch.
static INSTALLING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

pub fn graphics_runtime_status_impl() -> runtime::RuntimeStatus {
    runtime::status()
}

pub fn graphics_runtime_install_impl(
    progress: &mut dyn FnMut(runtime::InstallProgress),
) -> Result<runtime::RuntimeStatus, String> {
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err("The graphics renderer is already being installed".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let result = runtime::install(&CANCEL, progress);
    INSTALLING.store(false, Ordering::SeqCst);
    // Renders that failed for want of the renderer can run now.
    render::sources_changed();
    result
}

pub fn graphics_runtime_cancel_impl() {
    CANCEL.store(true, Ordering::SeqCst);
}

pub fn graphics_runtime_remove_impl() -> Result<runtime::RuntimeStatus, String> {
    if INSTALLING.load(Ordering::SeqCst) {
        return Err("Wait for the install to finish, or cancel it".into());
    }
    runtime::remove()
}

pub fn graphics_templates_impl() -> Vec<templates::TemplateView> {
    templates::views()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicCreated {
    pub project: OpenedProject,
    pub asset_id: String,
    pub clip_id: String,
}

/// One graphic for the video's timeline: where it comes from, where and how long it plays.
pub struct VideoGraphic {
    pub from: ShortGraphicFrom,
    pub at_us: u64,
    /// Default: the template's or library item's own.
    pub length_us: Option<u64>,
    pub name: Option<String>,
    pub variables: Map<String, Value>,
}

/// A graphic `project_graphics_add_impl` placed.
pub struct VideoGraphicPlaced {
    pub asset_id: String,
    pub clip_id: String,
    pub name: String,
    pub length_us: u64,
    /// Where it came from, for the agent ("template key-point", "library hub").
    pub said: String,
}

/// Makes `graphics` (templates or library copies) and places each on the video's timeline,
/// all as one undo step; on an error nothing is placed and the folders made go again.
pub fn project_graphics_add_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    graphics: Vec<VideoGraphic>,
) -> Result<(OpenedProject, Vec<VideoGraphicPlaced>), String> {
    if graphics.is_empty() {
        return Err("Name a graphic to add".into());
    }
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let root = reader.root().to_path_buf();
    let mut folders = Vec::new();
    let made = (|| {
        let mut next = reader.document().clone();
        let mut placed = Vec::new();
        for (n, graphic) in graphics.iter().enumerate() {
            let at = |error: String| {
                if graphics.len() > 1 {
                    format!("Graphic {}: {error}", n + 1)
                } else {
                    error
                }
            };
            if matches!(graphic.from, ShortGraphicFrom::Video { .. }) {
                return Err(at(
                    "`graphic` copies one of the video's graphics into a take short \
                     (`short_footage`)"
                        .into(),
                ));
            }
            let (asset, length, said) = crate::under_take::make_graphic(
                &root,
                &root,
                &next,
                &graphic.from,
                graphic.length_us,
                &graphic.name,
                &graphic.variables,
            )
            .map_err(at)?;
            folders.push(graphics::folder(&root, &asset.id));
            let (document, clip_id) =
                graphics::place(&next, asset.clone(), graphic.at_us, length).map_err(at)?;
            next = document;
            let length_us = next
                .sequence
                .clip(&clip_id)
                .map_or(length, |(_, c)| c.duration_us);
            placed.push(VideoGraphicPlaced {
                asset_id: asset.id,
                clip_id,
                name: asset.name,
                length_us,
                said,
            });
        }
        let project = reader.commit_document(expected_revision, next)?;
        Ok::<_, String>((project, placed))
    })();
    let (project, placed) = match made {
        Ok(done) => done,
        Err(error) => {
            for dir in &folders {
                let _ = std::fs::remove_dir_all(dir);
            }
            return Err(error);
        }
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok((project, placed))
}

/// Makes a graphic from `template` and places it at `at_us`, one undo step. `length_us`
/// defaults to the template's.
#[allow(clippy::too_many_arguments)]
pub fn project_graphic_create_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    template: String,
    name: Option<String>,
    variables: Map<String, Value>,
    at_us: u64,
    length_us: Option<u64>,
) -> Result<GraphicCreated, String> {
    let found = templates::find(&template)?;
    add_graphic(
        state,
        &project_handle,
        expected_revision,
        |root| graphics::create(root, &template, name.as_deref(), &variables),
        at_us,
        length_us.unwrap_or(found.length_us),
    )
}

/// Makes a graphic in the project as a copy of library item `library_id` and places it at
/// `at_us` for `length_us` (default the length it was saved with), one undo step.
pub fn project_graphic_from_library_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    library_id: String,
    at_us: u64,
    length_us: Option<u64>,
) -> Result<GraphicCreated, String> {
    let lib = library::dir();
    let item = library::view(&lib, &library_id)?;
    let from = library::find(&lib, &library_id)?;
    add_graphic(
        state,
        &project_handle,
        expected_revision,
        |root| graphics::create_from_folder(root, &from, None),
        at_us,
        length_us.unwrap_or(item.item.length_us),
    )
}

pub use crate::under_take::GraphicFrom as ShortGraphicFrom;

/// Makes a graphic and places it on take short `short_id`'s own timeline at `at_us` (on the
/// short), one undo step. A graphic of the video is copied, so changing it in the short leaves
/// the video's alone; it renders at the short's 9:16 like any graphic there.
#[allow(clippy::too_many_arguments)]
pub fn project_short_graphic_add_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    short_id: String,
    from: ShortGraphicFrom,
    at_us: u64,
    length_us: Option<u64>,
    mode: Option<crate::shorts::GraphicSlot>,
) -> Result<GraphicCreated, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let root = reader.root().to_path_buf();
    let item = crate::under_take::Under::Graphic {
        from,
        at_us,
        length_us,
        name: None,
        variables: Map::new(),
        mode,
    };
    let done = crate::under_take::put(&root, &root, reader.document(), &short_id, &[item])?;
    let project = match reader.commit_document(expected_revision, done.document.clone()) {
        Ok(project) => project,
        Err(error) => {
            done.discard();
            return Err(error);
        }
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    let (asset_id, clip_id) = done.graphics[0].clone();
    Ok(GraphicCreated {
        project,
        asset_id,
        clip_id,
    })
}

/// Puts footage, files and graphics under take short `short_id`, all of them as one undo step
/// (or none: graphics that would play over each other are refused). Returns a line per item.
pub fn project_short_under_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    short_id: &str,
    items: &[crate::under_take::Under],
) -> Result<(OpenedProject, Vec<String>), String> {
    if items.is_empty() {
        return Err("Name something to put under the take".into());
    }
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let root = reader.root().to_path_buf();
    let done = crate::under_take::put(&root, &root, reader.document(), short_id, items)?;
    if !done.overlaps.is_empty() {
        done.discard();
        return Err(format!(
            "Graphics would overlap: {}. End one earlier or start the next later (`toS` / \
             `toWord`), or remove the one already there.",
            done.overlaps.join("; ")
        ));
    }
    let project = match reader.commit_document(expected_revision, done.document.clone()) {
        Ok(project) => project,
        Err(error) => {
            done.discard();
            return Err(error);
        }
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok((project, done.lines))
}

/// Makes a graphic in the project's folder with `make` and places it, one undo step; the
/// folder goes again if placing fails.
fn add_graphic(
    state: &AppState,
    project_handle: &str,
    expected_revision: u64,
    make: impl FnOnce(&std::path::Path) -> Result<crate::sequence::Asset, String>,
    at_us: u64,
    length_us: u64,
) -> Result<GraphicCreated, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let asset = make(reader.root())?;
    let dir = graphics::folder(reader.root(), &asset.id);
    let placed = graphics::place(reader.document(), asset.clone(), at_us, length_us).and_then(
        |(next, clip_id)| {
            reader
                .commit_document(expected_revision, next)
                .map(|project| (project, clip_id))
        },
    );
    let (project, clip_id) = match placed {
        Ok(done) => done,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(error);
        }
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok(GraphicCreated {
        project,
        asset_id: asset.id,
        clip_id,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicVersioned {
    pub project: OpenedProject,
    /// The new version.
    pub asset_id: String,
}

/// Makes a version of graphic `asset_id` beside it (GFX-4): a copy to change while the graphic
/// plays on, or, with `use_it`, that plays in its place at once (what the editor does: its
/// changes then go into the copy). One undo step.
pub fn project_graphic_version_new_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    note: Option<String>,
    use_it: bool,
) -> Result<GraphicVersioned, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    graphic_asset(reader, &asset_id)?;
    let asset = graphics::versions::copy(reader.root(), &asset_id, note.as_deref())?;
    let mut next = reader.document().clone();
    next.assets.push(asset.clone());
    if use_it {
        next = graphics::versions::swap(&next, reader.root(), &asset.id);
    }
    reader.name_next_step(format!("New version of \"{}\"", asset.name));
    let project = match reader.commit_document(expected_revision, next) {
        Ok(project) => project,
        Err(error) => {
            let _ = std::fs::remove_dir_all(graphics::folder(reader.root(), &asset.id));
            return Err(error);
        }
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok(GraphicVersioned {
        project,
        asset_id: asset.id,
    })
}

/// Plays version `asset_id` wherever its family plays now, one undo step.
pub fn project_graphic_version_use_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
) -> Result<OpenedProject, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    graphic_asset(reader, &asset_id)?;
    let document = reader.document();
    if graphics::versions::plays(document, &asset_id) {
        return Err("That version plays already".into());
    }
    if graphics::versions::playing_instead(document, reader.root(), &asset_id).is_none() {
        return Err("No graphic of its family plays on a timeline to put it in place of".into());
    }
    let next = graphics::versions::swap(document, reader.root(), &asset_id);
    let name = next
        .asset(&asset_id)
        .map(|a| a.name.clone())
        .unwrap_or_default();
    reader.name_next_step(format!("Use another version of \"{name}\""));
    let project = reader.commit_document(expected_revision, next)?;
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok(project)
}

fn graphic_asset(
    reader: &crate::project::ProjectReader,
    asset_id: &str,
) -> Result<crate::sequence::Asset, String> {
    reader
        .document()
        .asset(asset_id)
        .filter(|a| a.is_graphic())
        .cloned()
        .ok_or_else(|| "That graphic is not in the project".to_string())
}

pub fn project_graphic_get_impl(
    state: &AppState,
    project_handle: String,
    asset_id: String,
) -> Result<graphics::GraphicView, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let asset = graphic_asset(reader, &asset_id)?;
    graphics::view(reader.root(), &asset)
}

/// Every graphic in the project, with where its clips play.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicListed {
    #[serde(flatten)]
    pub graphic: graphics::GraphicView,
    /// (clip id, start, length) on the timeline.
    pub clips: Vec<(String, u64, u64)>,
}

pub fn project_graphics_list_impl(
    state: &AppState,
    project_handle: String,
) -> Result<Vec<GraphicListed>, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let document = reader.document();
    Ok(document
        .assets
        .iter()
        .filter(|a| a.is_graphic())
        .filter_map(|asset| {
            let graphic = graphics::view(reader.root(), asset).ok()?;
            let clips = document
                .sequence
                .clips()
                .filter(|(_, c)| c.asset == asset.id)
                .map(|(_, c)| (c.id.clone(), c.start_us, c.duration_us))
                .collect();
            Some(GraphicListed { graphic, clips })
        })
        .collect())
}

/// The timeline at `at_us` as it plays (graphics, webcam and captions included), as a small PNG
/// data URL: what the Graphics panel shows for each graphic.
pub fn project_frame_thumbnail_impl(
    state: &AppState,
    project_handle: String,
    at_us: u64,
    width: u32,
) -> Result<String, String> {
    {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
    }
    let (frame, _) = crate::mcp::frames::render(state, None, at_us, width.clamp(120, 640))?;
    use base64::Engine;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(crate::mcp::frames::png(&frame)?)
    ))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicUpdated {
    pub graphic: graphics::GraphicView,
    /// The project, when the name changed (that is an edit, with its own undo step).
    pub project: Option<OpenedProject>,
}

/// Changes a graphic's variables, style and name, one undo step with its files (SAFE-3); it
/// renders again. `style` is `project` (the project's) or a style's name.
#[allow(clippy::too_many_arguments)]
pub fn project_graphic_set_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    variables: Map<String, Value>,
    name: Option<String>,
    style: Option<String>,
) -> Result<GraphicUpdated, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let asset = graphic_asset(reader, &asset_id)?;
    let dir = graphics::folder(reader.root(), &asset.id);
    let before = reader.keep_graphic_files(&asset.id)?;
    let mut source = graphics::read_source(&dir)?;
    if !variables.is_empty() {
        let declared = graphics::declarations(&dir)?;
        source.variables = graphics::merge_variables(&declared, &source.variables, &variables)?;
    }
    let style = style
        .map(|s| graphics::style_choice(&s))
        .transpose()?
        .filter(|s| *s != source.style);
    if let Some(style) = &style {
        source.style = style.clone();
    }
    let name = name
        .map(|n| n.trim().chars().take(80).collect::<String>())
        .filter(|n| !n.is_empty() && *n != asset.name);
    let mut next = None;
    if let Some(name) = &name {
        let mut renamed = reader.document().clone();
        if let Some(found) = renamed.assets.iter_mut().find(|a| a.id == asset.id) {
            found.name = name.clone();
        }
        next = Some(renamed);
        source.name = name.clone();
    }
    let mut project = None;
    if !variables.is_empty() || name.is_some() || style.is_some() {
        if reader.history().current.revision != expected_revision {
            return Err("Stale edit revision".into());
        }
        graphics::write_source(&dir, &source)?;
        let label = format!("Change graphic \"{}\"", source.name);
        project = reader.commit_graphic_files(
            expected_revision,
            vec![(asset.id.clone(), before)],
            next,
            label,
        )?;
    }
    if project.is_some() {
        state
            .playback
            .lock()
            .apply_document(&reader.history().current)?;
    }
    let asset = graphic_asset(reader, &asset_id)?;
    Ok(GraphicUpdated {
        graphic: graphics::view(reader.root(), &asset)?,
        project,
    })
}

/// Sets look tokens of a graphic's own over its style's (`None` takes one back to the style's),
/// one undo step like its variables (SAFE-3); it renders again.
pub fn project_graphic_look_set_impl(
    state: &AppState,
    project_handle: String,
    asset_id: String,
    tokens: std::collections::BTreeMap<String, Option<String>>,
) -> Result<GraphicUpdated, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let asset = graphic_asset(reader, &asset_id)?;
    let dir = graphics::folder(reader.root(), &asset.id);
    let before = reader.keep_graphic_files(&asset.id)?;
    let mut source = graphics::read_source(&dir)?;
    for (name, value) in tokens {
        match value {
            Some(value) => source.look.insert(name, value.trim().to_string()),
            None => source.look.remove(&name),
        };
    }
    graphics::look::check_tokens(&source.look)?;
    graphics::write_source(&dir, &source)?;
    render::sources_changed();
    let revision = reader.history().current.revision;
    let label = format!("Change the look of graphic \"{}\"", source.name);
    let project =
        reader.commit_graphic_files(revision, vec![(asset.id.clone(), before)], None, label)?;
    Ok(GraphicUpdated {
        graphic: graphics::view(reader.root(), &asset)?,
        project,
    })
}

/// Writes file `path` of graphic `asset_id` (its composition, or an image or font it uses),
/// one undo step (SAFE-3).
pub fn project_graphic_write_file_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    path: &str,
    bytes: &[u8],
) -> Result<Option<OpenedProject>, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let asset = graphic_asset(reader, &asset_id)?;
    if reader.history().current.revision != expected_revision {
        return Err("Stale edit revision".into());
    }
    let before = reader.keep_graphic_files(&asset.id)?;
    graphics::write_file(&graphics::folder(reader.root(), &asset.id), path, bytes)?;
    let label = format!("Write {path} of graphic \"{}\"", asset.name);
    reader.commit_graphic_files(expected_revision, vec![(asset.id, before)], None, label)
}

/// Brings a picture into graphic `asset_id` at `file` in its folder, as one undo step: with
/// where it came from in the graphic's record when it isn't a library one (FCL-6), and as the
/// graphic's `picture` when it declares one (the picture part). Says whether it set that.
pub fn project_graphic_picture_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    file: &str,
    bytes: &[u8],
    record: Option<graphics::pictures::Picture>,
) -> Result<(Option<OpenedProject>, bool), String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let asset = graphic_asset(reader, &asset_id)?;
    if reader.history().current.revision != expected_revision {
        return Err("Stale edit revision".into());
    }
    let dir = graphics::folder(reader.root(), &asset.id);
    let before = reader.keep_graphic_files(&asset.id)?;
    graphics::write_file(&dir, file, bytes)?;
    if let Some(picture) = record {
        let record = graphics::pictures::record_with(&dir, picture)?;
        graphics::write_file(&dir, graphics::pictures::RECORD, &record)?;
    }
    let declares = graphics::declarations(&dir)
        .unwrap_or_default()
        .iter()
        .any(|d| d.id == graphics::pictures::VARIABLE);
    if declares {
        let mut source = graphics::read_source(&dir)?;
        source.variables.insert(
            graphics::pictures::VARIABLE.into(),
            Value::String(file.into()),
        );
        graphics::write_source(&dir, &source)?;
    }
    let label = format!("Bring {file} into graphic \"{}\"", asset.name);
    let project =
        reader.commit_graphic_files(expected_revision, vec![(asset.id, before)], None, label)?;
    Ok((project, declares))
}

/// A picture brought into a graphic: where it went and what to tell about it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PictureBrought {
    pub project: Option<OpenedProject>,
    /// Its path in the graphic's folder, for `src`.
    pub src: String,
    pub width: u32,
    pub height: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
    /// It became the graphic's `picture` (a picture part).
    pub shown: bool,
}

/// The folder of graphic `asset_id`, the project's look and shape, and its root, read while it
/// is open.
fn picture_target(
    state: &AppState,
    project_handle: &str,
    asset_id: &str,
) -> Result<
    (
        std::path::PathBuf,
        &'static crate::image_library::Look,
        String,
        std::path::PathBuf,
    ),
    String,
> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let asset = graphic_asset(reader, asset_id)?;
    let dir = graphics::folder(reader.root(), &asset.id);
    let style_name = graphics::read_source(&dir)
        .ok()
        .and_then(|s| s.style)
        .unwrap_or_else(|| reader.document().style.clone());
    let look = crate::image_library::look_for(&crate::style::store::resolve(&style_name));
    let aspect = reader.document().layout.aspect_ratio.clone();
    Ok((dir, look, aspect, reader.root().to_path_buf()))
}

/// A screenshot or a picture of the user's at `file` brought into graphic `asset_id`
/// (FCL-6). `source`: who to credit, as the description will; empty for the user's own.
pub fn project_graphic_picture_file_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    file: &std::path::Path,
    source: String,
) -> Result<PictureBrought, String> {
    let (dir, _, _, _) = picture_target(state, &project_handle, &asset_id)?;
    let raw = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let (bytes, ext, (width, height)) = graphics::pictures::take(&raw)?;
    let name = file
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let src = graphics::pictures::free_path(&dir, "own", &name, ext);
    let picture = graphics::pictures::Picture {
        file: src.clone(),
        origin: graphics::pictures::Origin::File,
        source: source.trim().to_string(),
        from: file.file_name().map(|n| n.to_string_lossy().into_owned()),
        brief: None,
        model: None,
        cost_usd: None,
    };
    let (project, shown) = project_graphic_picture_impl(
        state,
        project_handle,
        expected_revision,
        asset_id,
        &src,
        &bytes,
        Some(picture),
    )?;
    Ok(PictureBrought {
        project,
        src,
        width,
        height,
        cost_usd: None,
        shown,
    })
}

/// An illustration of `brief` drawn in the graphic's look, at the video's shape, by an image
/// model on the user's OpenRouter key, brought into graphic `asset_id` (FCL-6). Paid: about
/// 7 cents with the default model.
pub fn project_graphic_picture_draw_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    brief: String,
    model: Option<String>,
) -> Result<PictureBrought, String> {
    let draw = crate::publish::generate::OpenRouter::from_keychain()
        .ok_or("Drawing a picture needs an OpenRouter key: set it in transcription settings")?;
    picture_draw_with(
        state,
        project_handle,
        expected_revision,
        asset_id,
        &brief,
        model,
        &draw,
    )
}

fn picture_draw_with(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    brief: &str,
    model: Option<String>,
    draw: &dyn crate::publish::generate::Draw,
) -> Result<PictureBrought, String> {
    let (dir, look, aspect, root) = picture_target(state, &project_handle, &asset_id)?;
    let model = model
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| crate::publish::generate::DEFAULT_MODEL.into());
    // The drawing (seconds) runs without locks; the revision check catches an edit meanwhile.
    let made = graphics::pictures::draw(brief, look, &aspect, &model, draw)?;
    // Paid once drawn, whether or not it can still be kept.
    crate::spend::record(&root, "Drawn picture", "OpenRouter", made.cost_usd, brief);
    let src = graphics::pictures::free_path(&dir, "drawn", brief, "jpg");
    let picture = graphics::pictures::Picture {
        file: src.clone(),
        origin: graphics::pictures::Origin::Drawn,
        source: String::new(),
        from: None,
        brief: Some(brief.trim().to_string()),
        model: Some(model),
        cost_usd: made.cost_usd,
    };
    let (project, shown) = project_graphic_picture_impl(
        state,
        project_handle,
        expected_revision,
        asset_id,
        &src,
        &made.bytes,
        Some(picture),
    )?;
    Ok(PictureBrought {
        project,
        src,
        width: made.size.0,
        height: made.size.1,
        cost_usd: made.cost_usd,
        shown,
    })
}

/// Forgets failed renders and looks at the graphics' files again (after a hand edit).
pub fn graphics_render_again_impl() {
    render::sources_changed();
}

/// What bringing the video's graphics in line with its look would change (graphics already in
/// line are left out). Changes nothing.
pub fn graphics_in_line_plan_impl(
    state: &AppState,
    project_handle: String,
) -> Result<Vec<graphics::restyle::Plan>, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    Ok(graphics::restyle::plan(reader.root(), reader.document()))
}

/// Brings the graphics of `plans` (as `graphics_in_line_plan_impl` gave them) in line, one
/// undo step; each changed graphic renders again.
pub fn project_graphics_in_line_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    plans: Vec<graphics::restyle::Plan>,
) -> Result<OpenedProject, String> {
    if plans.is_empty() {
        return Err("Nothing to bring in line".into());
    }
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let root = reader.root().to_path_buf();
    let done = graphics::restyle::apply(&root, reader.document(), &plans)?;
    let project = match reader.commit_document(expected_revision, done.document.clone()) {
        Ok(project) => project,
        Err(error) => {
            done.discard();
            return Err(error);
        }
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    render::request_all(&root, &reader.history().current);
    Ok(project)
}

/// How a graphic of the video would look in another style.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookStill {
    pub asset_id: String,
    pub name: String,
    /// A PNG data URL, 640 px wide.
    pub image: String,
}

/// The most graphics a style's preview draws.
const LOOK_PREVIEW_GRAPHICS: usize = 3;

/// Stills of up to three of the video's graphics (the first of each, by where they play) in
/// `style` instead of the project's, without changing anything. Takes a few seconds.
pub fn style_preview_impl(
    state: &AppState,
    project_handle: String,
    style: crate::style::Style,
) -> Result<Vec<LookStill>, String> {
    style.validate()?;
    let specs: Vec<(String, render::Spec)> = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
        let document = reader.document().clone();
        let portrait = crate::style::is_portrait(&document);
        let canvas = document.layout.preview_dimensions()?;
        let mut clips: Vec<&crate::sequence::Clip> = document
            .sequence
            .video_tracks()
            .filter(|t| !t.hidden)
            .flat_map(|t| t.clips.iter())
            .filter(|c| document.asset(&c.asset).is_some_and(|a| a.is_graphic()))
            .collect();
        clips.sort_by_key(|c| c.start_us);
        let mut seen = Vec::new();
        clips.retain(|c| {
            let new = !seen.contains(&c.asset);
            seen.push(c.asset.clone());
            new
        });
        clips
            .into_iter()
            .take(LOOK_PREVIEW_GRAPHICS)
            .filter_map(|clip| {
                let asset = document.asset(&clip.asset)?;
                let mut spec = render::Spec::for_clip(
                    reader.root(),
                    &document,
                    asset,
                    clip,
                    canvas,
                    &[],
                    Default::default(),
                );
                spec.dress(&style, portrait);
                Some((asset.name.clone(), spec))
            })
            .collect()
    };
    if specs.is_empty() {
        return Err(
            "This video has no graphics to show the style on: add one at a typical moment \
             (`graphic_add`), then preview"
                .into(),
        );
    }
    let cancel = AtomicBool::new(false);
    let stills: Vec<Result<LookStill, String>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = specs
            .iter()
            .map(|(name, spec)| {
                let cancel = &cancel;
                scope.spawn(move || {
                    // Past the entrance, before any exit.
                    let at = (spec.length_us as f64 / 1e6 * 0.6).min(2.5);
                    let png = render::still(spec, at, cancel)?;
                    let small = image::load_from_memory(&png)
                        .map_err(|e| e.to_string())?
                        .thumbnail(640, 640);
                    let mut out = std::io::Cursor::new(Vec::new());
                    small
                        .write_to(&mut out, image::ImageFormat::Png)
                        .map_err(|e| e.to_string())?;
                    use base64::Engine;
                    Ok(LookStill {
                        asset_id: spec.asset_id.clone(),
                        name: name.clone(),
                        image: format!(
                            "data:image/png;base64,{}",
                            base64::engine::general_purpose::STANDARD.encode(out.into_inner())
                        ),
                    })
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| {
                job.join()
                    .unwrap_or_else(|_| Err("The preview stopped".into()))
            })
            .collect()
    });
    let mut out = Vec::new();
    for still in stills {
        out.push(still?);
    }
    Ok(out)
}

/// The widest template still kept: the Graphics tab draws them at about 100 px.
const TEMPLATE_STILL_WIDTH: u32 = 320;

/// A still of template `template` with its own example text, in the project's style and the
/// video's shape: what the Graphics tab shows for each template. Kept in the project's
/// `cache/template-stills`, so only the first look (a few seconds, needs the renderer) draws.
pub fn graphics_template_still_impl(
    state: &AppState,
    project_handle: String,
    template: String,
) -> Result<String, String> {
    let found = templates::find(&template)?;
    let (root, style, portrait, canvas) = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
        let document = reader.document();
        (
            reader.root().to_path_buf(),
            crate::style::of(document),
            crate::style::is_portrait(document),
            document.layout.preview_dimensions()?,
        )
    };
    let (width, height) = render::render_size(canvas.0, canvas.1);
    let mut spec = render::Spec {
        asset_id: format!("template-{}", found.name),
        name: found.label.into(),
        dir: std::path::PathBuf::new(),
        cache: std::path::PathBuf::new(),
        width,
        height,
        density: 1,
        fps: render::RENDER_FPS,
        length_us: found.length_us,
        entrance: graphics::Entrance::Cut,
        style_name: String::new(),
        style_json: String::new(),
        look: String::new(),
        mode: "full",
    };
    spec.dress(&style, portrait);
    let key = template_still_key(found, &spec);
    let cached = root
        .join("cache")
        .join("template-stills")
        .join(format!("{}-{key}.png", found.name));
    let png = match std::fs::read(&cached) {
        Ok(bytes) if !bytes.is_empty() => bytes,
        _ => {
            // The template's files with a source naming it, outside the project.
            let dir = runtime::runtime_dir()
                .join("work")
                .join(format!("template-{}-{key}", found.name));
            let _ = std::fs::remove_dir_all(&dir);
            spec.dir = dir.clone();
            spec.cache = dir.join("cache");
            let drawn = draw_template_still(found, &spec);
            let _ = std::fs::remove_dir_all(&dir);
            let png = drawn?;
            // Not kept is only slower next time.
            if let Some(parent) = cached.parent() {
                let _ = std::fs::create_dir_all(parent).and_then(|_| std::fs::write(&cached, &png));
            }
            png
        }
    };
    use base64::Engine;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    ))
}

/// What a template still depends on: the template's files, the render size and the look.
fn template_still_key(template: &templates::Template, spec: &render::Spec) -> String {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for (path, contents) in template.files {
        hash.update(path.as_bytes());
        hash.update(contents.as_bytes());
    }
    hash.update(
        format!(
            "v1\n{}x{}\n{}\n{}",
            spec.width, spec.height, spec.look, spec.style_json
        )
        .as_bytes(),
    );
    hash.finalize()[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Writes `template` into `spec.dir` and draws it there, as a small PNG.
fn draw_template_still(
    template: &templates::Template,
    spec: &render::Spec,
) -> Result<Vec<u8>, String> {
    for (path, contents) in template.files {
        let target = spec.dir.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&target, contents).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    let source = graphics::GraphicSource {
        name: template.label.into(),
        template: Some(template.name.into()),
        variables: Map::new(),
        style: None,
        look: Default::default(),
        version_of: None,
        note: None,
    };
    let path = spec.dir.join(graphics::SOURCE_FILE);
    std::fs::write(
        &path,
        serde_json::to_string(&source).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("{}: {e}", path.display()))?;
    // Past the entrance and the cue, before any exit.
    let at = (template.length_us as f64 / 1e6 * 0.6).min(2.5);
    let full = render::still(spec, at, &AtomicBool::new(false))?;
    let small = image::load_from_memory(&full)
        .map_err(|e| e.to_string())?
        .thumbnail(TEMPLATE_STILL_WIDTH, TEMPLATE_STILL_WIDTH);
    let mut out = std::io::Cursor::new(Vec::new());
    small
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(out.into_inner())
}

pub fn graphics_library_impl() -> Vec<library::LibraryView> {
    library::list(&library::dir())
}

/// A project graphic as the gate and the library see it, read under the lock and used after.
struct GraphicAt {
    name: String,
    dir: std::path::PathBuf,
    cache: std::path::PathBuf,
    /// How long its first clip plays.
    length_us: u64,
    project: String,
    project_folder: Option<String>,
}

fn graphic_at(state: &AppState, project_handle: &str, asset_id: &str) -> Result<GraphicAt, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let asset = graphic_asset(reader, asset_id)?;
    let length_us = reader
        .document()
        .sequence
        .clips()
        .find(|(_, c)| c.asset == asset.id)
        .map_or(4_000_000, |(_, c)| c.duration_us);
    Ok(GraphicAt {
        name: graphics::read_source(&graphics::folder(reader.root(), &asset.id))
            .map(|s| s.name)
            .unwrap_or(asset.name.clone()),
        dir: graphics::folder(reader.root(), &asset.id),
        cache: graphics::cache_folder(reader.root(), &asset.id),
        length_us,
        project: reader.summary.name.clone(),
        project_folder: Some(reader.root().display().to_string()),
    })
}

/// The gate's answer, with its contact sheet as a data URL for the page.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GateView {
    #[serde(flatten)]
    pub report: gate::Report,
    pub sheet_url: Option<String>,
}

impl From<gate::Report> for GateView {
    fn from(report: gate::Report) -> Self {
        let sheet_url = report.sheet.as_deref().and_then(png_data_url);
        Self { report, sheet_url }
    }
}

fn png_data_url(path: &str) -> Option<String> {
    use base64::Engine;
    let bytes = std::fs::read(path).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Runs the gate on a project graphic (or answers from its last run on the same files). Takes a
/// while: it renders staged copies of the graphic.
pub fn project_graphic_check_impl(
    state: &AppState,
    project_handle: String,
    asset_id: String,
    progress: &mut dyn FnMut(f64, &str),
) -> Result<gate::Report, String> {
    let at = graphic_at(state, &project_handle, &asset_id)?;
    gate::run(&at.dir, &at.cache, &AtomicBool::new(false), progress)
}

/// What saving a graphic to the library asks for.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySave {
    pub asset_id: String,
    /// Default the graphic's name.
    #[serde(default)]
    pub label: Option<String>,
    /// Its short name; default made from the label.
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub use_when: Option<String>,
    /// Default how long its first clip plays.
    #[serde(default)]
    pub length_us: Option<u64>,
    /// Save it although the gate fails, marked as not general.
    #[serde(default)]
    pub as_is: bool,
    /// A library item (id or name) this becomes the next version of.
    #[serde(default)]
    pub update: Option<String>,
    /// Save it as a new item although one is close to it.
    #[serde(default)]
    pub as_new: bool,
}

/// How a save went: saved, or why not (the gate failed, or a close item was found to update).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySaved {
    pub saved: Option<library::LibraryView>,
    pub check: GateView,
    /// A library item or bundled template much like it, when it was not saved for that.
    pub close: Option<library::CloseMatch>,
}

/// Runs the gate on a project graphic and, if it passes (or `as_is`), saves it to the library:
/// as a new item, or as the next version of `update`. A close library item or template stops a
/// new save until `update` or `as_new` says which.
pub fn project_graphic_library_save_impl(
    state: &AppState,
    project_handle: String,
    request: LibrarySave,
    progress: &mut dyn FnMut(f64, &str),
) -> Result<LibrarySaved, String> {
    let at = graphic_at(state, &project_handle, &request.asset_id)?;
    let lib = library::dir();
    if let Some(update) = &request.update {
        // Checked before the gate runs, which takes a while.
        library::view(&lib, update)?;
    }
    let report = match gate::run(&at.dir, &at.cache, &AtomicBool::new(false), progress) {
        Ok(report) => report,
        // Saved as is without the gate when the renderer can't run.
        Err(error) if request.as_is => gate::Report {
            passed: false,
            checks: vec![gate::Check {
                id: "gate".into(),
                label: "Gate".into(),
                status: gate::Status::Fail,
                reason: error,
            }],
            source_hash: gate::source_hash(&at.dir)?,
            checked_at: chrono::Utc::now().to_rfc3339(),
            seconds: 0.0,
            sheet: None,
        },
        Err(error) => return Err(error),
    };
    let label = request
        .label
        .clone()
        .filter(|l| !l.trim().is_empty())
        .unwrap_or(at.name.clone());
    if !report.passed && !request.as_is {
        return Ok(LibrarySaved {
            saved: None,
            check: report.into(),
            close: None,
        });
    }
    if request.update.is_none() && !request.as_new {
        let variables: Vec<String> = graphics::declarations(&at.dir)?
            .into_iter()
            .map(|d| d.id)
            .collect();
        if let Some(close) = library::closest(&lib, &label, &variables, None) {
            return Ok(LibrarySaved {
                saved: None,
                check: report.into(),
                close: Some(close),
            });
        }
    }
    let saved = library::save(
        &lib,
        &at.dir,
        &library::SaveRequest {
            name: request.name.clone(),
            label,
            use_when: request.use_when.clone().unwrap_or_default(),
            length_us: request.length_us.unwrap_or(at.length_us),
            project: Some(at.project),
            project_folder: at.project_folder,
            general: report.passed,
            failed: report.failed(),
            update: request.update.clone(),
            report: Some(report.clone()),
        },
    )?;
    Ok(LibrarySaved {
        saved: Some(saved),
        check: report.into(),
        close: None,
    })
}

/// A library item's contact sheet as a data URL, if it was checked.
pub fn graphics_library_sheet_impl(id: String) -> Result<Option<String>, String> {
    let item = library::view(&library::dir(), &id)?;
    Ok(item.sheet.as_deref().and_then(png_data_url))
}

pub fn graphics_library_remove_impl(id: String) -> Result<(), String> {
    library::remove(&library::dir(), &id)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sequence::edit::SequenceEdit;

    #[test]
    fn a_template_still_is_drawn_again_for_another_style_or_shape() {
        let template = templates::find("title").unwrap();
        let key = |style: &crate::style::Style, width: u32| {
            let mut spec = render::Spec {
                asset_id: "t".into(),
                name: "t".into(),
                dir: Default::default(),
                cache: Default::default(),
                width,
                height: 1080,
                density: 1,
                fps: render::RENDER_FPS,
                length_us: template.length_us,
                entrance: graphics::Entrance::Cut,
                style_name: String::new(),
                style_json: String::new(),
                look: String::new(),
                mode: "full",
            };
            spec.dress(style, false);
            template_still_key(template, &spec)
        };
        let light = crate::style::Style::default();
        let mut other = light.clone();
        other.brand.colors.accent = "#FF0055".into();
        assert_eq!(key(&light, 1920), key(&light, 1920));
        assert_ne!(key(&light, 1920), key(&other, 1920));
        assert_ne!(key(&light, 1920), key(&light, 608));
    }

    #[test]
    fn the_shorts_tab_names_where_a_graphic_comes_from() {
        let from = |json: &str| serde_json::from_str::<ShortGraphicFrom>(json).unwrap();
        assert!(matches!(
            from(r#"{"kind":"video","graphic":"g-1"}"#),
            ShortGraphicFrom::Video { graphic } if graphic == "g-1"
        ));
        assert!(matches!(
            from(r#"{"kind":"library","id":"lib-2"}"#),
            ShortGraphicFrom::Library { id } if id == "lib-2"
        ));
        assert!(matches!(
            from(r#"{"kind":"template","template":"key-point"}"#),
            ShortGraphicFrom::Template { template } if template == "key-point"
        ));
    }

    /// A project with a 4 s sound on the timeline (needs FFmpeg for the import); returns its
    /// handle and revision, or `None` without FFmpeg.
    pub(crate) fn project_with_sound(
        state: &AppState,
        dir: &std::path::Path,
    ) -> Option<(String, u64)> {
        if !crate::media::ffmpeg::available() {
            return None;
        }
        let wav = dir.join("voice.wav");
        let samples = vec![0i16; 48_000 * 4];
        std::fs::write(
            &wav,
            crate::fixtures::generate_pcm16_wav(48_000, 1, &samples),
        )
        .unwrap();
        let folder = crate::project::folder::create_project_folder(dir, "Lesson", None).unwrap();
        let opened =
            super::super::open_project_impl(state, folder.to_string_lossy().into()).unwrap();
        let opened = super::super::project_media_import_impl(
            state,
            opened.project_handle.clone(),
            opened.revision,
            vec![wav.to_string_lossy().into()],
        )
        .unwrap();
        let asset = opened.assets[0].clone();
        let opened = super::super::project_sequence_edit_impl(
            state,
            opened.project_handle.clone(),
            opened.revision,
            SequenceEdit::PlaceAsset {
                asset_id: asset.id,
                at_us: 0,
                track_id: None,
                streams: Vec::new(),
                range: None,
            },
            None,
        )
        .unwrap();
        Some((opened.project_handle, opened.revision))
    }

    #[test]
    fn a_graphic_is_made_and_placed_on_its_own_track_in_one_step() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new();
        let Some((handle, revision)) = project_with_sound(&state, dir.path()) else {
            return;
        };
        let created = project_graphic_create_impl(
            &state,
            handle.clone(),
            revision,
            "step".into(),
            Some("Step 2".into()),
            serde_json::json!({"step": 2, "title": "Install"})
                .as_object()
                .unwrap()
                .clone(),
            500_000,
            Some(3_000_000),
        )
        .unwrap();
        assert_eq!(created.project.revision, revision + 1);
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().unwrap();
        let document = reader.document();
        let (track, clip) = document.sequence.clip(&created.clip_id).unwrap();
        assert_eq!(track.name, graphics::TRACK_NAME);
        assert_eq!((clip.start_us, clip.duration_us), (500_000, 3_000_000));
        // On top of the other video tracks.
        assert_eq!(
            document.sequence.video_tracks().last().unwrap().id,
            track.id
        );
        let view =
            graphics::view(reader.root(), document.asset(&created.asset_id).unwrap()).unwrap();
        assert_eq!(view.name, "Step 2");
        assert_eq!(view.variables["step"], 2);
        assert_eq!(view.template.as_deref(), Some("step"));
    }

    /// Answers for the image model with a tall picture, as a 9:16 short would get.
    struct Drawer;

    impl crate::publish::generate::Draw for Drawer {
        fn draw(
            &self,
            _model: &str,
            prompt: &str,
            references: &[(String, Vec<u8>)],
            _aspect: &str,
        ) -> Result<crate::publish::generate::Drawn, String> {
            assert!(prompt.contains("contract") && !references.is_empty());
            let img = image::RgbImage::from_pixel(1200, 800, image::Rgb([240, 233, 218]));
            let mut bytes = Vec::new();
            image::DynamicImage::ImageRgb8(img)
                .write_to(
                    &mut std::io::Cursor::new(&mut bytes),
                    image::ImageFormat::Png,
                )
                .unwrap();
            Ok(crate::publish::generate::Drawn {
                bytes,
                cost_usd: Some(0.07),
            })
        }
    }

    #[test]
    fn a_screenshot_and_a_drawn_picture_come_in_with_where_they_came_from() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new();
        let Some((handle, revision)) = project_with_sound(&state, dir.path()) else {
            return;
        };
        let created = project_graphic_create_impl(
            &state,
            handle.clone(),
            revision,
            "blank".into(),
            Some("Pictures".into()),
            Map::new(),
            0,
            Some(3_000_000),
        )
        .unwrap();
        let shot = dir.path().join("Screen Shot 1.png");
        let img = image::RgbImage::from_pixel(640, 400, image::Rgb([20, 20, 20]));
        image::DynamicImage::ImageRgb8(img).save(&shot).unwrap();
        let file = project_graphic_picture_file_impl(
            &state,
            handle.clone(),
            created.project.revision,
            created.asset_id.clone(),
            &shot,
            "Screenshot: example.com".into(),
        )
        .unwrap();
        assert_eq!(file.src, "images/own-screen-shot-1.png");
        assert_eq!((file.width, file.height), (640, 400));
        let revision = file.project.as_ref().unwrap().revision;
        assert_eq!(revision, created.project.revision + 1, "one undo step");
        let drawn = picture_draw_with(
            &state,
            handle.clone(),
            revision,
            created.asset_id.clone(),
            "a robot reading a long contract",
            None,
            &Drawer,
        )
        .unwrap();
        assert_eq!(
            drawn.src,
            "images/drawn-a-robot-reading-a-long-contract.jpg"
        );
        assert_eq!(drawn.cost_usd, Some(0.07));

        let root = state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .root()
            .to_path_buf();
        let folder = graphics::folder(&root, &created.asset_id);
        let record = graphics::pictures::recorded(&folder);
        assert_eq!(record.len(), 2);
        assert_eq!(record[0].from.as_deref(), Some("Screen Shot 1.png"));
        assert_eq!(
            record[1].model.as_deref(),
            Some(crate::publish::generate::DEFAULT_MODEL)
        );
        let kinds = || {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            crate::check::run(&root, reader.document(), &[])
                .findings
                .into_iter()
                .map(|f| f.kind)
                .filter(|k| {
                    matches!(
                        k,
                        crate::check::Kind::ImageCredit | crate::check::Kind::ImageDisclosure
                    )
                })
                .collect::<Vec<_>>()
        };
        // No package yet: the credit is asked for; the disclosure waits for the package.
        assert_eq!(kinds(), vec![crate::check::Kind::ImageCredit]);
        crate::publish::save_package(
            &root,
            "video",
            crate::publish::Package {
                description: "Sources: screenshot: Example.com".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(kinds(), vec![crate::check::Kind::ImageDisclosure]);

        // A picture part shows what comes into it, and the visuals check sees it.
        let part = project_graphic_create_impl(
            &state,
            handle.clone(),
            revision + 1,
            "picture".into(),
            None,
            Map::new(),
            3_000_000,
            Some(1_000_000),
        )
        .unwrap();
        let beat = |id: &str| {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            crate::faceless::visuals::gather(reader.document(), &root)
                .into_iter()
                .find(|b| b.asset_id == id)
                .unwrap()
        };
        assert!(beat(&part.asset_id).no_picture);
        let into = project_graphic_picture_file_impl(
            &state,
            handle.clone(),
            part.project.revision,
            part.asset_id.clone(),
            &shot,
            String::new(),
        )
        .unwrap();
        assert!(into.shown);
        let shown = beat(&part.asset_id);
        assert!(!shown.no_picture);
        assert_eq!(
            shown.pictures,
            ["images/own-screen-shot-1.png: the user's own"]
        );
        assert_eq!(
            beat(&created.asset_id).pictures.len(),
            2,
            "the blank one's record"
        );
        assert!(!file.shown, "a graphic of the agent's own uses `src`");
        // Undo takes the drawn picture and its record entry back together.
        let mut at = into.project.unwrap().revision;
        for _ in 0..3 {
            at = super::super::project_undo_impl(&state, handle.clone(), at, None)
                .unwrap()
                .revision;
        }
        assert_eq!(graphics::pictures::recorded(&folder).len(), 1);
        assert!(!folder
            .join("images/drawn-a-robot-reading-a-long-contract.jpg")
            .exists());
    }
}
