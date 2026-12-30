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
    let job = crate::jobs::start(
        crate::jobs::Task::new(
            "download graphics",
            "Installing the graphics renderer",
            "It draws titles, cards and other graphics. Only once.",
        )
        .again(|| {
            let _ = std::thread::Builder::new()
                .name("graphics-install".into())
                .spawn(|| graphics_runtime_install_impl(&mut |_| {}));
        }),
    );
    CANCEL.store(false, Ordering::SeqCst);
    // Cancelled from the list or from the place that asked for it.
    let done = AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        scope.spawn(|| {
            while !done.load(Ordering::SeqCst) {
                if job.cancel_flag().load(Ordering::SeqCst) {
                    CANCEL.store(true, Ordering::SeqCst);
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
        });
        let result = runtime::install(&CANCEL, &mut |step| {
            if let Some(total) = step.bytes_total.filter(|t| *t > 0) {
                job.progress(step.bytes_done as f32 / total as f32, Some(&step.step));
            }
            progress(step);
        });
        done.store(true, Ordering::SeqCst);
        result
    });
    if CANCEL.load(Ordering::SeqCst) {
        job.cancel_flag().store(true, Ordering::SeqCst);
    }
    job.end(&result);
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
#[derive(Debug)]
pub struct VideoGraphic {
    pub from: ShortGraphicFrom,
    pub at_us: u64,
    /// Default: the template's or library item's own.
    pub length_us: Option<u64>,
    pub name: Option<String>,
    pub variables: Map<String, Value>,
    /// The agent's own composition: written as the graphic's index.html.
    pub html: Option<String>,
}

/// A graphic `project_graphics_add_impl` placed.
pub struct VideoGraphicPlaced {
    pub asset_id: String,
    pub clip_id: String,
    pub name: String,
    pub length_us: u64,
    /// Where it came from, for the agent ("template key-point", "library hub").
    pub said: String,
    /// The sound that came with it (SND-14).
    pub sound: Option<String>,
}

/// What graphic `asset_id`'s sound depends on, from its folder.
pub(crate) fn graphic_sound_source(
    root: &std::path::Path,
    asset_id: &str,
) -> crate::graphic_sounds::Source {
    let dir = graphics::folder(root, asset_id);
    let source = graphics::read_source(&dir).ok();
    crate::graphic_sounds::Source {
        template: source.as_ref().and_then(|s| s.template.clone()),
        html: graphics::read_file(&dir, graphics::ENTRY).unwrap_or_default(),
        result: source
            .as_ref()
            .and_then(|s| s.variables.get("result"))
            .and_then(Value::as_str)
            .unwrap_or("busted")
            .to_string(),
    }
}

/// `document` with the sound of graphic `asset_id`, placed at `at_us` ([`crate::graphic_sounds`]).
/// A graphic never fails for its sound: without one it comes in silent and `check` says so.
pub(crate) fn with_sound(
    document: crate::project::revision::EditDocument,
    root: &std::path::Path,
    asset_id: &str,
    clip_id: &str,
    template: Option<&str>,
    variables: &Map<String, Value>,
    at_us: u64,
) -> (crate::project::revision::EditDocument, Option<String>) {
    let source = graphic_sound_source(root, asset_id);
    // Its template named here or kept in its folder (a library copy, one written over).
    let template = template.map(String::from).or(source.template);
    let result = variables
        .get("result")
        .and_then(Value::as_str)
        .unwrap_or(&source.result);
    let sounds = crate::sound_library::dir();
    match crate::graphic_sounds::with_sound(
        &document,
        root,
        &sounds,
        template.as_deref(),
        &source.html,
        result,
        clip_id,
        at_us,
    ) {
        Ok(Some((next, sound))) => (next, Some(sound)),
        Ok(None) => (document, None),
        Err(error) => {
            eprintln!("no sound for graphic {asset_id}: {error}");
            (document, None)
        }
    }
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
                graphics::video_canvas(&next),
            )
            .map_err(at)?;
            folders.push(graphics::folder(&root, &asset.id));
            if let Some(html) = &graphic.html {
                graphics::write_file(
                    &graphics::folder(&root, &asset.id),
                    graphics::ENTRY,
                    html.as_bytes(),
                )
                .map_err(at)?;
            }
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
                sound: None,
            });
        }
        // Once every graphic is on, so one that starts with another shares its sound.
        for (graphic, placed) in graphics.iter().zip(&mut placed) {
            let template = match &graphic.from {
                ShortGraphicFrom::Template { template } if graphic.html.is_none() => {
                    Some(template.as_str())
                }
                _ => None,
            };
            let (document, sound) = with_sound(
                next,
                &root,
                &placed.asset_id,
                &placed.clip_id,
                template,
                &graphic.variables,
                graphic.at_us,
            );
            next = document;
            placed.sound = sound;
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
        Some((&template, &variables)),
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
        None,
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

/// Places graphics on clip `clip_id`'s own timeline (one is given when it has none), one undo
/// step (GAM-1). Returns the project and a line per graphic.
pub fn project_clip_graphics_add_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    clip_id: String,
    items: Vec<crate::under_take::Under>,
) -> Result<(OpenedProject, Vec<String>), String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let root = reader.root().to_path_buf();
    let mut document = reader.document().clone();
    let i = document
        .shorts
        .iter()
        .position(|s| s.id == clip_id)
        .ok_or_else(|| format!("No clip {clip_id}"))?;
    if document.shorts[i].take.is_some() {
        return Err("That is a short made from a take: use `short_footage`".into());
    }
    if document.shorts[i].edit.is_none() {
        let sequence = crate::shorts::video_sequence(&document.shorts[i], &document)?;
        document.shorts[i].edit = Some(crate::shorts::ShortEdit {
            sequence,
            noise_mutes: document.noise_mutes.clone(),
        });
    }
    let done = crate::under_take::put(&root, &root, &document, &clip_id, &items)?;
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
    let mut lines = done.lines.clone();
    lines.extend(done.overlaps.iter().cloned());
    Ok((project, lines))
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
    template: Option<(&str, &Map<String, Value>)>,
    at_us: u64,
    length_us: u64,
) -> Result<GraphicCreated, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let mut asset = make(reader.root())?;
    let dir = graphics::folder(reader.root(), &asset.id);
    // Made at the size it plays at, so it is designed for the video's shape.
    if let Err(error) =
        graphics::design_for(&dir, &mut asset, graphics::video_canvas(reader.document()))
    {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(error);
    }
    let placed = graphics::place(reader.document(), asset.clone(), at_us, length_us).and_then(
        |(next, clip_id)| {
            let none = Map::new();
            let (name, variables) = template.map_or((None, &none), |(t, v)| (Some(t), v));
            let (next, _) = with_sound(
                next,
                reader.root(),
                &asset.id,
                &clip_id,
                name,
                variables,
                at_us,
            );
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

/// Options for graphic `asset_id` (KIT-3): `count - 1` versions beside it, each with another
/// palette or motion pack of its own (nothing rebuilt; they render like any version), none
/// playing yet. One undo step. Returns the versions and what each changes.
pub fn project_graphic_options_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    count: usize,
) -> Result<(OpenedProject, Vec<(String, String)>), String> {
    use crate::style::parts;
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    graphic_asset(reader, &asset_id)?;
    let source = graphics::read_source(&graphics::folder(reader.root(), &asset_id))?;
    let style = source
        .style
        .as_deref()
        .and_then(crate::style::store::cached)
        .unwrap_or_else(|| crate::style::of(reader.document()));
    let colours = source
        .colours
        .clone()
        .unwrap_or(style.parts.colours.clone());
    let motion = source.motion.clone().unwrap_or(style.parts.motion.clone());
    let current = parts::motion(&motion).ok();
    // How far a pack is from the style's: its speed, its travel and how things come in.
    let unlike = |name: &str| -> f32 {
        let (Some(a), Ok(b)) = (&current, parts::motion(name)) else {
            return 0.0;
        };
        (a.duration.max(1.0) / b.duration.max(1.0)).ln().abs()
            + (a.distance - b.distance).abs() / 2.0
            + if a.entry == b.entry { 0.0 } else { 1.0 }
    };
    // How far a palette is from the style's, in the video's colour set: its ground, ink and
    // accents, which is most of what a frame shows.
    let set = reader.document().color_set;
    let roles = parts::palette(&colours).ok().map(|p| p.set(set).clone());
    let palette_unlike = |name: &str| -> f32 {
        let (Some(a), Ok(b)) = (&roles, parts::palette(name)) else {
            return 0.0;
        };
        let b = b.set(set);
        let rgb = |hex: &str| crate::project::layout::parse_hex_rgb(hex).unwrap_or_default();
        [
            (&a.ground, &b.ground),
            (&a.ink, &b.ink),
            (&a.accent, &b.accent),
            (&a.accent_2, &b.accent_2),
        ]
        .iter()
        .map(|(x, y)| {
            let (x, y) = (rgb(x), rgb(y));
            [(x[0], y[0]), (x[1], y[1]), (x[2], y[2])]
                .iter()
                .map(|&(p, q)| (p as f32 - q as f32).abs())
                .sum::<f32>()
        })
        .sum()
    };
    let options = graphics::versions::option_parts(
        &colours,
        &motion,
        &parts::names(parts::Kind::Colours),
        &parts::names(parts::Kind::Motion),
        palette_unlike,
        unlike,
        count,
    );
    if options.is_empty() {
        return Err("There is no other palette or motion pack to make options from".into());
    }
    let mut next = reader.document().clone();
    let mut made = Vec::new();
    let result = (|| -> Result<(), String> {
        for option in &options {
            let note = option.note();
            let asset = graphics::versions::copy(reader.root(), &asset_id, Some(&note))?;
            made.push((asset.id.clone(), note));
            let dir = graphics::folder(reader.root(), &asset.id);
            let mut own = graphics::read_source(&dir)?;
            if option.colours.is_some() {
                own.colours = option.colours.clone();
            }
            if option.motion.is_some() {
                own.motion = option.motion.clone();
            }
            graphics::write_source(&dir, &own)?;
            next.assets.push(asset);
        }
        Ok(())
    })();
    let forget = |made: &[(String, String)], root: &std::path::Path| {
        for (id, _) in made {
            let _ = std::fs::remove_dir_all(graphics::folder(root, id));
        }
    };
    if let Err(error) = result {
        forget(&made, reader.root());
        return Err(error);
    }
    reader.name_next_step(format!("Options for \"{}\"", source.name));
    let project = match reader.commit_document(expected_revision, next) {
        Ok(project) => project,
        Err(error) => {
            forget(&made, reader.root());
            return Err(error);
        }
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok((project, made))
}

/// Sets graphic `asset_id`'s own palette and motion pack over its style's: a part's name, or
/// empty to take its style's again; `None` leaves one as it is. One undo step.
pub fn project_graphic_parts_set_impl(
    state: &AppState,
    project_handle: String,
    asset_id: String,
    colours: Option<String>,
    motion: Option<String>,
) -> Result<GraphicUpdated, String> {
    use crate::style::parts;
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let asset = graphic_asset(reader, &asset_id)?;
    let dir = graphics::folder(reader.root(), &asset.id);
    let before = reader.keep_graphic_files(&asset.id)?;
    let mut source = graphics::read_source(&dir)?;
    let pick = |given: Option<String>, kind: parts::Kind, now: Option<String>| match given
        .as_deref()
        .map(str::trim)
    {
        None => Ok(now),
        Some("") => Ok(None),
        Some(name) => parts::names(kind)
            .into_iter()
            .find(|n| n.eq_ignore_ascii_case(name))
            .map(Some)
            .ok_or_else(|| {
                format!(
                    "No part \"{name}\" (there are: {})",
                    parts::names(kind).join(", ")
                )
            }),
    };
    source.colours = pick(colours, parts::Kind::Colours, source.colours.take())?;
    source.motion = pick(motion, parts::Kind::Motion, source.motion.take())?;
    graphics::write_source(&dir, &source)?;
    render::sources_changed();
    let revision = reader.history().current.revision;
    let label = format!("Change the parts of graphic \"{}\"", source.name);
    let project =
        reader.commit_graphic_files(revision, vec![(asset.id.clone(), before)], None, label)?;
    Ok(GraphicUpdated {
        graphic: graphics::view(reader.root(), &asset)?,
        project,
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

/// The graphics whose page can play over the preview while their video is drawn (GFX-13).
pub fn graphic_live_waiting_impl(
    state: &AppState,
    project_handle: String,
) -> Result<Vec<graphics::live::Waiting>, String> {
    let (root, document) = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
        (reader.root().to_path_buf(), reader.document().clone())
    };
    Ok(graphics::live::waiting(&root, &document))
}

/// Opens the page of the graphic clip `clip_id`, closing the one before it.
pub fn graphic_live_open_impl(
    state: &AppState,
    project_handle: String,
    clip_id: String,
) -> Result<graphics::live::Page, String> {
    let (root, document) = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
        (reader.root().to_path_buf(), reader.document().clone())
    };
    graphics::live::open(&root, &document, &clip_id)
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
    // Its depth map (FCL-11) is made before the locks: the model may download first.
    let depth = picture_depth(state, &project_handle, &asset_id, file, bytes);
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
    let mark = record.as_ref().and_then(|p| p.mark.clone());
    if let Some(picture) = record {
        let record = graphics::pictures::record_with(&dir, picture)?;
        graphics::write_file(&dir, graphics::pictures::RECORD, &record)?;
    }
    let declared = graphics::declarations(&dir).unwrap_or_default();
    let declares = declared
        .iter()
        .any(|d| d.id == graphics::pictures::VARIABLE);
    if declares {
        let mut source = graphics::read_source(&dir)?;
        source.variables.insert(
            graphics::pictures::VARIABLE.into(),
            Value::String(file.into()),
        );
        // A made picture standing in for a real one shows its label (FCL-16); any other
        // picture clears an old one.
        if declared
            .iter()
            .any(|d| d.id == graphics::pictures::MARK_VARIABLE)
        {
            source.variables.insert(
                graphics::pictures::MARK_VARIABLE.into(),
                Value::String(mark.unwrap_or_default()),
            );
        }
        // The new picture's depth, or none: an old picture's map must not move this one.
        if declared.iter().any(|d| d.id == graphics::depth::VARIABLE) {
            let name = match &depth {
                Some((name, png)) => {
                    graphics::write_file(&dir, name, png)?;
                    name.clone()
                }
                None => String::new(),
            };
            source
                .variables
                .insert(graphics::depth::VARIABLE.into(), Value::String(name));
        }
        graphics::write_source(&dir, &source)?;
    }
    let label = format!("Bring {file} into graphic \"{}\"", asset.name);
    let project =
        reader.commit_graphic_files(expected_revision, vec![(asset.id, before)], None, label)?;
    Ok((project, declares))
}

/// The depth map of a picture going in as `file` (its name and PNG), when the graphic takes
/// one (declares `depth`) and this build has the model; None otherwise, or when it fails, and
/// the picture then holds flat.
fn picture_depth(
    state: &AppState,
    project_handle: &str,
    asset_id: &str,
    file: &str,
    bytes: &[u8],
) -> Option<(String, Vec<u8>)> {
    if !graphics::depth::compiled_in() {
        return None;
    }
    let name = graphics::depth::file_for(file)?;
    let takes = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref()?;
        require_handle(reader, project_handle).ok()?;
        let asset = graphic_asset(reader, asset_id).ok()?;
        graphics::declarations(&graphics::folder(reader.root(), &asset.id))
            .unwrap_or_default()
            .iter()
            .any(|d| d.id == graphics::depth::VARIABLE)
    };
    if !takes {
        return None;
    }
    match graphics::depth::map(bytes) {
        Ok(png) => Some((name, png)),
        Err(error) => {
            eprintln!("No depth map for {file}: {error}");
            None
        }
    }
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
    let own = graphics::read_source(&dir).ok().and_then(|s| s.style);
    let look = crate::image_library::look_of(reader.document(), own.as_deref());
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
        licence: None,
        page: None,
        mark: None,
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

/// Fetches a web address: the page's HTML or the picture's bytes (FCL-16).
pub trait WebGet: Sync {
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// The web, at most 25 MB a request.
pub struct Web;

impl WebGet for Web {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(format!("{url} is not a web address"));
        }
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .user_agent(concat!("AeroEdits/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| e.to_string())?;
        let reply = client.get(url).send().map_err(|e| format!("{url}: {e}"))?;
        if !reply.status().is_success() {
            return Err(format!("{url} answered {}", reply.status()));
        }
        let mut bytes = Vec::new();
        use std::io::Read;
        reply
            .take(25 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("{url}: {e}"))?;
        if bytes.len() > 25 * 1024 * 1024 {
            return Err(format!("{url} is over 25 MB"));
        }
        Ok(bytes)
    }
}

/// A picture found on the web, at `url`, brought into graphic `asset_id` (FCL-16): only when
/// its own `page` gives it as public domain, CC0 or CC BY (with an author, credited in the
/// description at release); anything else is refused.
pub fn project_graphic_picture_web_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    url: &str,
    page: &str,
    web: &dyn WebGet,
) -> Result<(PictureBrought, graphics::pictures::WebLicence), String> {
    let (dir, _, _, _) = picture_target(state, &project_handle, &asset_id)?;
    let html = String::from_utf8_lossy(&web.get(page)?).into_owned();
    let licence = graphics::pictures::licence_from_page(page, &html, url)?;
    let raw = web.get(url)?;
    let (bytes, ext, (width, height)) = graphics::pictures::take(&raw)?;
    let name = url
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .rsplit_once('.')
        .map_or("picture", |(stem, _)| stem)
        .to_string();
    let src = graphics::pictures::free_path(&dir, "web", &name, ext);
    let picture = graphics::pictures::Picture {
        file: src.clone(),
        origin: graphics::pictures::Origin::Web,
        source: licence.credit.clone(),
        from: Some(url.to_string()),
        brief: None,
        model: None,
        cost_usd: None,
        licence: Some(licence.name.clone()),
        page: Some(page.to_string()),
        mark: None,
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
    Ok((
        PictureBrought {
            project,
            src,
            width,
            height,
            cost_usd: None,
            shown,
        },
        licence,
    ))
}

/// A public web page at `url` taken into graphic `asset_id` as a website graphic (WEB-1): its
/// picture, its lines, the address and the day, with the part `focus` (words on the page)
/// boxed and the lines read aloud in `words` (times from the graphic's start) lit as they are
/// said. Takes up to a minute (the page loads in the renderer's browser, with no sign-in).
pub fn project_graphic_site_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    url: &str,
    focus: Option<&str>,
    words: &[(u64, String)],
) -> Result<(PictureBrought, Vec<String>), String> {
    let (dir, _, _, _) = picture_target(state, &project_handle, &asset_id)?;
    let declared = graphics::declarations(&dir).unwrap_or_default();
    if !declared.iter().any(|d| d.id == "lines") || !declared.iter().any(|d| d.id == "focus") {
        return Err(format!(
            "Graphic {asset_id} is not a website graphic: add one with template `website`"
        ));
    }
    let address = graphics::site::public_address(url)?;
    let host = address.host_str().unwrap_or("page").replace('.', "-");
    let src = graphics::pictures::free_path(&dir, "site", &host, "jpg");
    // Taken into a folder of its own first: the graphic changes only once it all worked.
    let work = tempfile::tempdir().map_err(|e| e.to_string())?;
    let site = graphics::site::capture(address.as_str(), work.path(), &src)?;
    let bytes = std::fs::read(work.path().join(&src)).map_err(|e| e.to_string())?;
    let mut notes = Vec::new();
    let values = graphics::site::values(&site, focus, words, &mut notes)?;
    let record = serde_json::to_vec_pretty(&site).map_err(|e| e.to_string())?;
    let picture = graphics::pictures::Picture {
        file: src.clone(),
        origin: graphics::pictures::Origin::Web,
        source: format!(
            "Screenshot: {}, {}",
            graphics::site::shown_address(&site.url),
            graphics::site::shown_date(&site.taken)
        ),
        from: Some(site.url.clone()),
        brief: None,
        model: None,
        cost_usd: None,
        licence: Some("Screenshot of a public page".into()),
        page: Some(site.url.clone()),
        mark: None,
    };
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let asset = graphic_asset(reader, &asset_id)?;
    if reader.history().current.revision != expected_revision {
        return Err("Stale edit revision".into());
    }
    let before = reader.keep_graphic_files(&asset.id)?;
    graphics::write_file(&dir, &src, &bytes)?;
    graphics::write_file(&dir, graphics::site::FILE, &record)?;
    let pictures = graphics::pictures::record_with(&dir, picture)?;
    graphics::write_file(&dir, graphics::pictures::RECORD, &pictures)?;
    let mut source = graphics::read_source(&dir)?;
    source.variables.extend(values);
    graphics::write_source(&dir, &source)?;
    let label = format!(
        "Bring the page {} into graphic \"{}\"",
        graphics::site::shown_address(&site.url),
        asset.name
    );
    let project =
        reader.commit_graphic_files(expected_revision, vec![(asset.id, before)], None, label)?;
    if !site.title.is_empty() {
        notes.insert(0, format!("Taken: \"{}\".", site.title));
    }
    Ok((
        PictureBrought {
            project,
            src,
            width: site.width,
            height: site.height,
            cost_usd: None,
            shown: true,
        },
        notes,
    ))
}

/// An illustration of `brief` drawn in the graphic's look, at the video's shape, by an image
/// model on the user's OpenRouter key, brought into graphic `asset_id` (FCL-6). Paid: about
/// 4 cents with the default model. With `mark` (FCL-16) it stands in for the real person, place
/// or document described and the picture part labels it so on screen.
pub fn project_graphic_picture_draw_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    brief: String,
    mark: Option<String>,
    model: Option<String>,
) -> Result<PictureBrought, String> {
    let mark = mark
        .filter(|m| !m.trim().is_empty())
        .map(|m| graphics::pictures::mark(&m))
        .transpose()?;
    let draw = crate::publish::generate::OpenRouter::from_keychain()
        .ok_or("Drawing a picture needs an OpenRouter key: set it in transcription settings")?;
    crate::publish::generate::improving(&draw, |draw| {
        picture_draw_with(
            state,
            project_handle,
            expected_revision,
            asset_id,
            &brief,
            mark,
            model,
            draw,
        )
    })
    .map(|(brought, _)| brought)
}

fn picture_draw_with(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    asset_id: String,
    brief: &str,
    mark: Option<String>,
    model: Option<String>,
    draw: &dyn crate::publish::generate::Draw,
) -> Result<PictureBrought, String> {
    let (dir, look, aspect, root) = picture_target(state, &project_handle, &asset_id)?;
    let model = model
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| crate::publish::generate::DEFAULT_MODEL.into());
    // The drawing (seconds) runs without locks; the revision check catches an edit meanwhile.
    let made = graphics::pictures::draw(brief, look, &aspect, mark.as_deref(), &model, draw)?;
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
        licence: None,
        page: None,
        mark,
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

/// A template's or library graphic's card on the Graphics page (UI-12): stills of it in the
/// project's style, colour set and shape. `frames[0]` is its fullest moment, the rest play on
/// hover. `key` changes when anything it is drawn from changes.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicCard {
    pub key: String,
    pub frames: Vec<String>,
    /// Drawn in an earlier look: shown while the current one is drawn.
    pub stale: bool,
}

/// Where a card's stills are drawn: the fullest moment first (60% in, past the entrance), then
/// the entrance as it plays (seconds in), the loop shown on hover.
const CARD_FULLEST: f64 = 0.6;
const CARD_ENTRANCE_S: [f64; 3] = [0.1, 0.25, 0.45];
const CARD_MOMENTS: usize = 1 + CARD_ENTRANCE_S.len();
/// A card still's width (its height follows the shape).
const CARD_WIDTH: u32 = 360;

/// The project's look its cards are drawn in: its style, whether it is portrait, its colour set.
type CardLook = (crate::style::Style, bool, crate::style::parts::ColorSet);

fn card_look(state: &AppState, project_handle: &str) -> Result<CardLook, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    require_handle(reader, project_handle)?;
    let document = reader.document();
    Ok((
        crate::style::of(document),
        crate::style::is_portrait(document),
        document.color_set,
    ))
}

/// What a card draws: the graphic as made in a folder of its own, its look and its key.
struct CardJob {
    _temp: tempfile::TempDir,
    spec: render::Spec,
    key: String,
    /// The file naming the key last drawn for this graphic and shape, whatever the look.
    last: std::path::PathBuf,
}

fn cards_dir() -> std::path::PathBuf {
    runtime::runtime_dir().join("cards")
}

impl CardJob {
    fn new(
        (style, portrait, set): &CardLook,
        id: &str,
        library_item: bool,
    ) -> Result<Self, String> {
        let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let (asset, length_us) = if library_item {
            let lib = library::dir();
            let item = library::view(&lib, id)?;
            let from = library::find(&lib, id)?;
            (
                graphics::create_from_folder(temp.path(), &from, None)?,
                item.item.length_us,
            )
        } else {
            let found = templates::find(id)?;
            (
                graphics::create(temp.path(), id, None, &Map::new())?,
                found.length_us,
            )
        };
        let canvas = if *portrait {
            (1080, 1920)
        } else {
            (1920, 1080)
        };
        let mut spec = render::Spec::new(temp.path(), &asset, canvas, length_us);
        spec.dress(style, *portrait, *set);
        let key = spec.hash()?;
        let last = cards_dir().join(format!(
            "last-{id}-{}.txt",
            if *portrait { "tall" } else { "wide" }
        ));
        Ok(CardJob {
            _temp: temp,
            spec,
            key,
            last,
        })
    }

    /// Draws the stills into `dir` as `<name>-<n>.jpg`.
    fn draw(&self, dir: &std::path::Path, name: &str) -> Result<(), String> {
        let seconds = self.spec.length_us as f64 / 1e6;
        let at: Vec<f64> = std::iter::once(CARD_FULLEST * seconds)
            .chain(CARD_ENTRANCE_S)
            .collect();
        let pngs = render::stills(&self.spec, &at, &AtomicBool::new(false))?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for (n, png) in pngs.iter().enumerate() {
            image::load_from_memory(png)
                .map_err(|e| e.to_string())?
                .thumbnail(CARD_WIDTH, CARD_WIDTH * 2)
                .to_rgb8()
                .save_with_format(
                    dir.join(format!("{name}-{n}.jpg")),
                    image::ImageFormat::Jpeg,
                )
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn drawn(key: &str) -> bool {
        (0..CARD_MOMENTS).all(|n| cards_dir().join(format!("{key}-{n}.jpg")).is_file())
    }
}

/// The card kept under `key`.
fn read_card(key: String, stale: bool) -> Result<GraphicCard, String> {
    use base64::Engine;
    let frames = (0..CARD_MOMENTS)
        .map(|n| {
            let bytes = std::fs::read(cards_dir().join(format!("{key}-{n}.jpg")))
                .map_err(|e| e.to_string())?;
            Ok(format!(
                "data:image/jpeg;base64,{}",
                base64::engine::general_purpose::STANDARD.encode(bytes)
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(GraphicCard { key, frames, stale })
}

/// The cards of every template and library graphic that were drawn before, by id, drawing
/// nothing: the page shows these at once and asks [`graphic_card_impl`] for the rest. One not
/// drawn in the current look yet comes in the last look it was drawn in, `stale`.
pub fn graphic_cards_drawn_impl(
    state: &AppState,
    project_handle: String,
) -> Result<std::collections::BTreeMap<String, GraphicCard>, String> {
    let look = card_look(state, &project_handle)?;
    let ids: Vec<(String, bool)> = templates::all()
        .iter()
        .map(|t| (t.name.to_string(), false))
        .chain(
            library::list(&library::dir())
                .into_iter()
                .map(|i| (i.id, true)),
        )
        .collect();
    let workers = 4;
    Ok(std::thread::scope(|scope| {
        let jobs: Vec<_> = ids
            .chunks(ids.len().div_ceil(workers).max(1))
            .map(|chunk| {
                let look = &look;
                scope.spawn(move || {
                    chunk
                        .iter()
                        .filter_map(|(id, library_item)| {
                            let job = CardJob::new(look, id, *library_item).ok()?;
                            if CardJob::drawn(&job.key) {
                                return Some((id.clone(), read_card(job.key, false).ok()?));
                            }
                            let last = std::fs::read_to_string(&job.last).ok()?;
                            let last = last.trim();
                            // Only a name this app wrote.
                            (!last.is_empty()
                                && last.chars().all(|c| c.is_ascii_alphanumeric())
                                && CardJob::drawn(last))
                            .then(|| read_card(last.to_string(), true).ok())
                            .flatten()
                            .map(|card| (id.clone(), card))
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        jobs.into_iter()
            .flat_map(|job| job.join().unwrap_or_default())
            .collect()
    }))
}

/// The card of `id` (a template's name, or a library graphic's id when `library`): from the
/// cache (`<renderer>/cards/<hash>`) when drawn before in this look, else drawn now (a few
/// seconds; the page asks for a few at a time). Errs when the renderer is not installed.
pub fn graphic_card_impl(
    state: &AppState,
    project_handle: String,
    id: String,
    library_item: bool,
) -> Result<GraphicCard, String> {
    let look = card_look(state, &project_handle)?;
    if !runtime::status().installed {
        return Err("Install the graphics renderer to see the graphics".into());
    }
    let job = CardJob::new(&look, &id, library_item)?;
    if !CardJob::drawn(&job.key) {
        job.draw(&cards_dir(), &job.key)?;
    }
    let _ = std::fs::write(&job.last, &job.key);
    read_card(job.key, false)
}

/// What the Styles page shows of a style's look (UI-17): a caption the app draws, and a
/// chapter title and a card rendered by HyperFrames in the style, at 16:9.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleStills {
    /// Changes when anything the graphics are drawn from changes.
    pub key: String,
    /// The caption, a PNG data URL 640 px wide: half a 16:9 frame around it, at full size, over a
    /// grey that stands in for footage.
    pub caption: String,
    /// The graphics, JPEG data URLs 640 px wide; none without the renderer.
    pub graphics: Vec<StyleStill>,
    /// Why there are no graphics, when there are none.
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleStill {
    pub label: String,
    pub image: String,
}

/// The graphics a style's stills show: no template is a lower third, so the key-point card
/// stands for the graphics that sit over the video.
const STYLE_STILL_GRAPHICS: [(&str, &str); 2] = [("title", "Chapter title"), ("key-point", "Card")];
const STYLE_STILL_WIDTH: u32 = 640;
/// The words of the sample caption; the second is its emphasis word.
const STYLE_STILL_CAPTION: [&str; 5] = ["Captions", "look", "like", "this", "here"];
/// What the caption sits on: a dark grey for footage, so light and dark captions both read.
const STYLE_STILL_FOOTAGE: [u8; 3] = [58, 58, 60];

/// A style's look as stills, in colour set `set`. The graphics are rendered once and kept in
/// the renderer's `cards/` by their render hash, so a changed style draws again.
pub fn style_stills_impl(
    name: String,
    set: crate::style::parts::ColorSet,
) -> Result<StyleStills, String> {
    let style = crate::style::store::load(&name)?;
    let caption = style_caption_still(&style, set)?;
    if !runtime::status().installed {
        return Ok(StyleStills {
            key: String::new(),
            caption,
            graphics: Vec::new(),
            note: Some("Install the graphics renderer to see its graphics".into()),
        });
    }
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let mut specs = Vec::new();
    for (template, label) in STYLE_STILL_GRAPHICS {
        let found = templates::find(template)?;
        let asset = graphics::create(temp.path(), template, None, &Map::new())?;
        let mut spec = render::Spec::new(temp.path(), &asset, (1920, 1080), found.length_us);
        spec.dress(&style, false, set);
        specs.push((spec.hash()?, label, spec));
    }
    let cards = runtime::runtime_dir().join("cards");
    std::fs::create_dir_all(&cards).map_err(|e| format!("{}: {e}", cards.display()))?;
    let cancel = AtomicBool::new(false);
    let drawn: Vec<Result<StyleStill, String>> = std::thread::scope(|scope| {
        let jobs: Vec<_> = specs
            .iter()
            .map(|(key, label, spec)| {
                let (cards, cancel) = (&cards, &cancel);
                scope.spawn(move || {
                    let file = cards.join(format!("{key}-style.jpg"));
                    if !file.is_file() {
                        let at = spec.length_us as f64 / 1e6 * CARD_FULLEST;
                        let png = render::still(spec, at, cancel)?;
                        image::load_from_memory(&png)
                            .map_err(|e| e.to_string())?
                            .thumbnail(STYLE_STILL_WIDTH, STYLE_STILL_WIDTH)
                            .to_rgb8()
                            .save_with_format(&file, image::ImageFormat::Jpeg)
                            .map_err(|e| e.to_string())?;
                    }
                    let bytes = std::fs::read(&file).map_err(|e| e.to_string())?;
                    use base64::Engine;
                    Ok(StyleStill {
                        label: label.to_string(),
                        image: format!(
                            "data:image/jpeg;base64,{}",
                            base64::engine::general_purpose::STANDARD.encode(bytes)
                        ),
                    })
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| {
                job.join()
                    .unwrap_or_else(|_| Err("The stills stopped".into()))
            })
            .collect()
    });
    let graphics = drawn.into_iter().collect::<Result<Vec<_>, _>>()?;
    Ok(StyleStills {
        key: specs
            .iter()
            .map(|(key, ..)| key.as_str())
            .collect::<Vec<_>>()
            .join("-"),
        caption,
        graphics,
        note: None,
    })
}

/// A caption in `style`, as the export draws it (all its words said) on a 1280×720 frame of
/// grey, cut to the half of the frame around it.
fn style_caption_still(
    style: &crate::style::Style,
    set: crate::style::parts::ColorSet,
) -> Result<String, String> {
    let still = style_caption_pictures(style, set, &[None])?.remove(0);
    data_url(
        image::DynamicImage::ImageRgb8(still),
        image::ImageFormat::Png,
    )
}

/// The sample caption in `style` at each moment of `at_us` (None: all its words said, as a
/// still), its words said one after another `STYLE_PLAY_WORD_US` apart.
fn style_caption_pictures(
    style: &crate::style::Style,
    set: crate::style::parts::ColorSet,
    at_us: &[Option<u64>],
) -> Result<Vec<image::RgbImage>, String> {
    use crate::captions::{self, CaptionCue, CaptionLook, CaptionSettings, CueWord};
    let mut settings = CaptionSettings {
        enabled: true,
        ..CaptionSettings::default()
    };
    crate::style::dress_captions(&mut settings, style, false);
    let look = CaptionLook::new(&settings, style, &style.graphics_for(false), set);
    let words = STYLE_STILL_CAPTION.len() as u64;
    let cue = CaptionCue {
        start_us: 0,
        end_us: words * STYLE_PLAY_WORD_US,
        words: STYLE_STILL_CAPTION
            .iter()
            .enumerate()
            .map(|(i, text)| CueWord {
                id: i.to_string(),
                text: text.to_string(),
                start_us: i as u64 * STYLE_PLAY_WORD_US,
                end_us: (i as u64 + 1) * STYLE_PLAY_WORD_US,
                emphasis: i == 1,
            })
            .collect(),
        counts: Default::default(),
    };
    let (w, h) = (1280, 720);
    let raster = captions::rasterize_cue(&cue, &settings, &look, w, h)
        .ok_or("The caption has no font to draw with")?;
    let (x, y) = captions::placement(&settings, w, h, raster.width, raster.height);
    // Half the frame around the caption at full size: shrunk whole, its words are too small
    // to read on the page.
    let (cw, ch) = (STYLE_STILL_WIDTH, STYLE_STILL_WIDTH * 9 / 16);
    let mid = |at: u32, size: u32, crop: u32, max: u32| {
        (at + size / 2).saturating_sub(crop / 2).min(max - crop)
    };
    let (left, top) = (mid(x, raster.width, cw, w), mid(y, raster.height, ch, h));
    at_us
        .iter()
        .map(|at| {
            let states = match at {
                Some(at) => captions::word_states(&cue, settings.style, &look, *at),
                None => Vec::new(),
            };
            let frame = captions::colorize(&raster, &settings, &look, &states);
            let mut picture = image::RgbaImage::from_pixel(
                w,
                h,
                image::Rgba([
                    STYLE_STILL_FOOTAGE[0],
                    STYLE_STILL_FOOTAGE[1],
                    STYLE_STILL_FOOTAGE[2],
                    255,
                ]),
            );
            let mut drawn = image::RgbaImage::new(frame.width, frame.height);
            for (row_y, row) in frame
                .data
                .chunks_exact(frame.stride as usize)
                .take(frame.height as usize)
                .enumerate()
            {
                for (px, p) in row.chunks_exact(4).take(frame.width as usize).enumerate() {
                    drawn.put_pixel(
                        px as u32,
                        row_y as u32,
                        image::Rgba([p[2], p[1], p[0], p[3]]),
                    );
                }
            }
            image::imageops::overlay(&mut picture, &drawn, x as i64, y as i64);
            Ok(image::DynamicImage::ImageRgba8(picture)
                .crop_imm(left, top, cw, ch)
                .to_rgb8())
        })
        .collect()
}

/// An image as a data URL.
fn data_url(picture: image::DynamicImage, format: image::ImageFormat) -> Result<String, String> {
    let mut out = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut out, format)
        .map_err(|e| e.to_string())?;
    use base64::Engine;
    Ok(format!(
        "data:{};base64,{}",
        format.to_mime_type(),
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    ))
}

/// The part of a style that plays on its page (UI-17).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StylePlayPart {
    /// The sample caption, said word by word as the export draws it.
    Caption,
    /// The chapter title and card coming in: the style's graphics and motion.
    Graphics,
}

/// One sample as it moves: frames to show in turn, `STYLE_PLAY_STEP_US` apart.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StyleMoving {
    pub label: String,
    /// JPEG data URLs, 640 px wide.
    pub frames: Vec<String>,
}

/// How long each sample word is said for, and the time between two frames of a part playing.
const STYLE_PLAY_WORD_US: u64 = 400_000;
const STYLE_PLAY_STEP_US: u64 = 100_000;
/// A graphic's frames while it plays: its first second, 0.1 s apart (its entrance).
const STYLE_PLAY_GRAPHIC_FRAMES: usize = 11;

/// Style `name`'s `part` as it moves, in colour set `set`: the caption said word by word (drawn
/// now, in well under a second), or the chapter title's and card's first second (rendered once
/// and kept in the renderer's `cards/` by render hash, like the stills). Errs for the graphics
/// without the renderer.
pub fn style_play_impl(
    name: String,
    set: crate::style::parts::ColorSet,
    part: StylePlayPart,
) -> Result<Vec<StyleMoving>, String> {
    let style = crate::style::store::load(&name)?;
    if part == StylePlayPart::Caption {
        // Each word said, then a moment held with all of them.
        let end = (STYLE_STILL_CAPTION.len() as u64 + 2) * STYLE_PLAY_WORD_US;
        let at: Vec<Option<u64>> = (0..=end / STYLE_PLAY_STEP_US)
            .map(|n| Some(n * STYLE_PLAY_STEP_US))
            .collect();
        let frames = style_caption_pictures(&style, set, &at)?
            .into_iter()
            .map(|p| data_url(image::DynamicImage::ImageRgb8(p), image::ImageFormat::Jpeg))
            .collect::<Result<_, _>>()?;
        return Ok(vec![StyleMoving {
            label: "Caption".into(),
            frames,
        }]);
    }
    if !runtime::status().installed {
        return Err("Install the graphics renderer to play its graphics".into());
    }
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let cards = runtime::runtime_dir().join("cards");
    std::fs::create_dir_all(&cards).map_err(|e| format!("{}: {e}", cards.display()))?;
    let mut specs = Vec::new();
    for (template, label) in STYLE_STILL_GRAPHICS {
        let found = templates::find(template)?;
        let asset = graphics::create(temp.path(), template, None, &Map::new())?;
        let mut spec = render::Spec::new(temp.path(), &asset, (1920, 1080), found.length_us);
        spec.dress(&style, false, set);
        specs.push((spec.hash()?, label, spec));
    }
    let cancel = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let jobs: Vec<_> = specs
            .iter()
            .map(|(key, label, spec)| {
                let (cards, cancel) = (&cards, &cancel);
                scope.spawn(move || {
                    let file = |n: usize| cards.join(format!("{key}-play-{n}.jpg"));
                    if !(0..STYLE_PLAY_GRAPHIC_FRAMES).all(|n| file(n).is_file()) {
                        let length_s = spec.length_us as f64 / 1e6;
                        let at: Vec<f64> = (0..STYLE_PLAY_GRAPHIC_FRAMES)
                            .map(|n| (n as u64 * STYLE_PLAY_STEP_US) as f64 / 1e6)
                            .map(|s| s.min(length_s))
                            .collect();
                        for (n, png) in render::stills(spec, &at, cancel)?.iter().enumerate() {
                            image::load_from_memory(png)
                                .map_err(|e| e.to_string())?
                                .thumbnail(STYLE_STILL_WIDTH, STYLE_STILL_WIDTH)
                                .to_rgb8()
                                .save_with_format(file(n), image::ImageFormat::Jpeg)
                                .map_err(|e| e.to_string())?;
                        }
                    }
                    use base64::Engine;
                    let frames = (0..STYLE_PLAY_GRAPHIC_FRAMES)
                        .map(|n| {
                            let bytes = std::fs::read(file(n)).map_err(|e| e.to_string())?;
                            Ok(format!(
                                "data:image/jpeg;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(bytes)
                            ))
                        })
                        .collect::<Result<Vec<_>, String>>()?;
                    Ok(StyleMoving {
                        label: label.to_string(),
                        frames,
                    })
                })
            })
            .collect();
        jobs.into_iter()
            .map(|job| {
                job.join()
                    .unwrap_or_else(|_| Err("The graphics stopped".into()))
            })
            .collect()
    })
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
                spec.dress(&style, portrait, document.color_set);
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
    /// What it is found by; an update given none keeps the item's.
    #[serde(default)]
    pub tags: Vec<String>,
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
        if let Some(close) = library::closest(
            &lib,
            &label,
            request.use_when.as_deref().unwrap_or_default(),
            &variables,
            None,
        ) {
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
            tags: request.tags.clone(),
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

/// Replaces the tags a library item is found by.
pub fn graphics_library_tag_impl(
    id: String,
    tags: Vec<String>,
) -> Result<library::LibraryView, String> {
    library::set_tags(&library::dir(), &id, &tags)
}

pub fn graphics_library_remove_impl(id: String) -> Result<(), String> {
    library::remove(&library::dir(), &id)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::sequence::edit::SequenceEdit;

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

    /// The pictures shipped with the app, shown until a card is drawn in the project's look.
    fn shipped_cards() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../front-end/public/graphic-cards")
    }

    fn shipped_names() -> Vec<(&'static templates::Template, bool, String)> {
        templates::all()
            .iter()
            .flat_map(|t| {
                [(false, "wide"), (true, "tall")]
                    .map(|(tall, shape)| (t, tall, format!("{}-{shape}", t.name)))
            })
            .collect()
    }

    #[test]
    fn every_template_ships_its_card_pictures() {
        for (_, _, name) in shipped_names() {
            for n in 0..CARD_MOMENTS {
                let file = shipped_cards().join(format!("{name}-{n}.jpg"));
                assert!(
                    file.is_file(),
                    "{} is missing: run `cargo test --lib draw_shipped_card_pictures -- --ignored`",
                    file.display()
                );
            }
        }
    }

    /// Draws the shipped card pictures that are missing (delete a template's to draw it again
    /// after changing it): the gaming ones in the GTA 6 style, a style's own graphics in that
    /// style, the rest in the App style.
    #[test]
    #[ignore = "needs the graphics renderer; writes front-end/public/graphic-cards"]
    fn draw_shipped_card_pictures() {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let names = shipped_names();
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some((template, tall, name)) = names.get(i) else {
                        return;
                    };
                    let done = |n| shipped_cards().join(format!("{name}-{n}.jpg")).is_file();
                    if (0..CARD_MOMENTS).all(done) {
                        continue;
                    }
                    let gta = template.tags().contains(&"gta");
                    let style = crate::style::builtin()
                        .into_iter()
                        .find(|s| s.own_graphics.iter().any(|o| o.graphic == template.name))
                        .unwrap_or_else(|| {
                            let style = if gta { "GTA 6" } else { "App" };
                            crate::style::store::load(style).unwrap()
                        });
                    let set = style.set(crate::style::parts::ColorSet::Light);
                    let look = (style, *tall, set);
                    CardJob::new(&look, template.name, false)
                        .and_then(|job| job.draw(&shipped_cards(), name))
                        .unwrap_or_else(|e| panic!("{name}: {e}"));
                });
            }
        });
    }

    /// UI-12: a template's card is four stills in the project's look, drawn once and then read
    /// from the cache under the same key.
    #[test]
    fn a_template_card_is_drawn_once_then_cached() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new();
        let Some((handle, _)) = project_with_sound(&state, dir.path()) else {
            return;
        };
        if !runtime::status().installed {
            let error = graphic_card_impl(&state, handle, "key-point".into(), false).unwrap_err();
            assert!(error.contains("Install"), "{error}");
            return;
        }
        let first = graphic_card_impl(&state, handle.clone(), "key-point".into(), false).unwrap();
        assert_eq!(first.frames.len(), CARD_MOMENTS);
        assert!(first.frames[0].starts_with("data:image/jpeg;base64,"));
        let started = std::time::Instant::now();
        let again = graphic_card_impl(&state, handle.clone(), "key-point".into(), false).unwrap();
        assert_eq!(again.key, first.key, "the same template in the same look");
        assert!(started.elapsed().as_secs() < 2, "{:?}", started.elapsed());
        let other = graphic_card_impl(&state, handle.clone(), "quote".into(), false).unwrap();
        assert_ne!(other.key, first.key);
        // Both come at once from what was drawn, in this look.
        let started = std::time::Instant::now();
        let drawn = graphic_cards_drawn_impl(&state, handle).unwrap();
        println!("{} kept cards in {:?}", drawn.len(), started.elapsed());
        for card in [&first, &other] {
            assert!(drawn.values().any(|d| d.key == card.key && !d.stale));
        }
    }

    #[test]
    fn a_style_plays_its_caption_word_by_word() {
        use crate::style::parts::ColorSet;
        let played =
            style_play_impl("App".into(), ColorSet::Light, StylePlayPart::Caption).unwrap();
        assert_eq!(played.len(), 1);
        let frames = &played[0].frames;
        assert!(frames.len() > 20, "{} frames", frames.len());
        assert!(frames
            .iter()
            .all(|f| f.starts_with("data:image/jpeg;base64,")));
        // It moves: the first word's frame is not the frame with all of them said.
        assert_ne!(frames[0], frames[frames.len() - 1]);
        if !runtime::status().installed {
            let err = style_play_impl("App".into(), ColorSet::Light, StylePlayPart::Graphics)
                .unwrap_err();
            assert!(err.contains("Install"), "{err}");
        }
    }

    #[test]
    fn a_style_is_shown_by_its_caption_and_graphics_drawn_once() {
        use crate::style::parts::ColorSet;
        let decode = |url: &str, kind: &str| {
            use base64::Engine;
            let data = url
                .strip_prefix(&format!("data:image/{kind};base64,"))
                .unwrap_or_else(|| panic!("{}", &url[..30.min(url.len())]));
            image::load_from_memory(
                &base64::engine::general_purpose::STANDARD
                    .decode(data)
                    .unwrap(),
            )
            .unwrap()
            .to_rgb8()
        };
        let light = style_stills_impl("App".into(), ColorSet::Light).unwrap();
        let caption = decode(&light.caption, "png");
        assert_eq!(caption.dimensions(), (640, 360));
        // Words were drawn over the grey footage.
        let grey = image::Rgb(STYLE_STILL_FOOTAGE);
        let drawn = caption.pixels().filter(|p| **p != grey).count();
        assert!(drawn > 500, "{drawn} pixels of caption");
        let other = style_stills_impl("Workbench".into(), ColorSet::Light).unwrap();
        assert_ne!(
            other.caption, light.caption,
            "each style's own caption look"
        );
        assert!(style_stills_impl("No such style".into(), ColorSet::Light).is_err());
        if !runtime::status().installed {
            assert!(light.graphics.is_empty());
            assert!(light.note.unwrap().contains("Install"));
            return;
        }
        assert_eq!(light.graphics.len(), STYLE_STILL_GRAPHICS.len());
        assert_eq!(light.graphics[0].label, "Chapter title");
        assert_eq!(decode(&light.graphics[0].image, "jpeg").width(), 640);
        let started = std::time::Instant::now();
        let again = style_stills_impl("App".into(), ColorSet::Light).unwrap();
        assert_eq!(again.key, light.key);
        assert!(started.elapsed().as_secs() < 2, "{:?}", started.elapsed());
        assert_ne!(other.key, light.key, "another style draws again");
        let dark = style_stills_impl("App".into(), ColorSet::Dark).unwrap();
        assert_ne!(dark.key, light.key, "another colour set draws again");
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

    /// A graphic starts at the size it plays at (George, 9 Dec): 1920x1080 in a 16:9 video,
    /// 1080x1920 in a 9:16 one, in its page and its asset, so it is written for that shape.
    #[test]
    fn a_new_graphic_is_made_at_the_size_it_plays_at() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new();
        let Some((handle, revision)) = project_with_sound(&state, dir.path()) else {
            return;
        };
        let made = |revision: u64| {
            let created = project_graphic_create_impl(
                &state,
                handle.clone(),
                revision,
                "key-point".into(),
                None,
                Map::new(),
                0,
                Some(1_000_000),
            )
            .unwrap();
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            let asset = reader.document().asset(&created.asset_id).unwrap().clone();
            let html = std::fs::read_to_string(
                graphics::folder(reader.root(), &asset.id).join(graphics::ENTRY),
            )
            .unwrap();
            let size = |name: &str| graphics::root_attribute(&html, name).unwrap();
            assert_eq!(
                (size("data-width"), size("data-height")),
                (asset.width.to_string(), asset.height.to_string())
            );
            assert!(html.contains(&format!("width={}, height={}", asset.width, asset.height)));
            (created.project.revision, (asset.width, asset.height))
        };
        let (revision, wide) = made(revision);
        assert_eq!(wide, (1920, 1080));
        let mut layout = state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .layout
            .clone();
        layout.aspect_ratio = "9:16".into();
        let turned = super::super::project_layout_update_impl(
            &state,
            handle.clone(),
            revision,
            layout,
            None,
        )
        .unwrap();
        let (_, tall) = made(turned.revision);
        assert_eq!(tall, (1080, 1920));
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

    /// The web, answered from a list of pages.
    struct Pages(Vec<(&'static str, Vec<u8>)>);

    impl WebGet for Pages {
        fn get(&self, url: &str) -> Result<Vec<u8>, String> {
            self.0
                .iter()
                .find(|(u, _)| *u == url)
                .map(|(_, b)| b.clone())
                .ok_or_else(|| format!("{url} answered 404"))
        }
    }

    /// FCL-16: a web picture comes in only with a licence its own page gives, credited when
    /// CC BY; a drawn recreation shows its label on the picture part, and a real picture
    /// after it clears that label.
    #[test]
    fn web_pictures_need_their_page_s_licence_and_recreations_are_labelled() {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new();
        let Some((handle, revision)) = project_with_sound(&state, dir.path()) else {
            return;
        };
        let created = project_graphic_create_impl(
            &state,
            handle.clone(),
            revision,
            "picture".into(),
            Some("Portrait".into()),
            Map::new(),
            0,
            Some(3_000_000),
        )
        .unwrap();
        const IMAGE: &str = "https://upload.wikimedia.org/x/Ada.png";
        const PAGE: &str = "https://commons.wikimedia.org/wiki/File:Ada.png";
        let mut png = Vec::new();
        image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
            800,
            600,
            image::Rgb([90, 90, 90]),
        ))
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .unwrap();
        let unlicensed = Pages(vec![
            (PAGE, format!("<img src=\"{IMAGE}\">").into_bytes()),
            (IMAGE, png.clone()),
        ]);
        let refused = project_graphic_picture_web_impl(
            &state,
            handle.clone(),
            created.project.revision,
            created.asset_id.clone(),
            IMAGE,
            PAGE,
            &unlicensed,
        )
        .unwrap_err();
        assert!(refused.contains("gives no licence"), "{refused}");
        let licensed = Pages(vec![
            (
                PAGE,
                format!(
                    "<img src=\"{IMAGE}\"><span class=\"licensetpl_short\">CC BY 4.0</span>\
                     <span class=\"licensetpl_attr\">Ann Smith</span>"
                )
                .into_bytes(),
            ),
            (IMAGE, png),
        ]);
        // A drawn recreation first: its label goes on the picture part.
        let drawn = picture_draw_with(
            &state,
            handle.clone(),
            created.project.revision,
            created.asset_id.clone(),
            "a portrait of the clerk reading the contract",
            Some("Recreation".into()),
            None,
            &Drawer,
        )
        .unwrap();
        let root = state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .root()
            .to_path_buf();
        let folder = graphics::folder(&root, &created.asset_id);
        let shown = |name: &str| graphics::read_source(&folder).unwrap().variables[name].clone();
        assert_eq!(shown("mark"), "Recreation");
        assert_eq!(shown("picture"), drawn.src.as_str());
        let (web, licence) = project_graphic_picture_web_impl(
            &state,
            handle,
            drawn.project.as_ref().unwrap().revision,
            created.asset_id.clone(),
            IMAGE,
            PAGE,
            &licensed,
        )
        .unwrap();
        assert_eq!(web.src, "images/web-ada.png");
        assert_eq!(
            licence.credit,
            format!("Picture: Ann Smith, CC BY 4.0, {PAGE}")
        );
        assert_eq!(shown("mark"), "", "a real picture carries no label");
        let record = graphics::pictures::recorded(&folder);
        let kept = record.iter().find(|p| p.file == web.src).unwrap();
        assert_eq!(kept.origin, graphics::pictures::Origin::Web);
        assert_eq!(kept.page.as_deref(), Some(PAGE));
        assert_eq!(
            graphics::pictures::credits(&root),
            vec![licence.credit.clone()]
        );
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
        // Brought in but not yet in the graphic: nothing to credit or disclose.
        assert_eq!(kinds(), vec![]);
        // The agent puts both in, as `use` and `draw` tell it.
        let page = std::fs::read_to_string(folder.join(graphics::ENTRY)).unwrap();
        let page = page.replacen(
            "</body>",
            &format!(
                r#"<img src="{}"><img src="{}"></body>"#,
                file.src, drawn.src
            ),
            1,
        );
        assert!(page.contains(&drawn.src));
        graphics::write_file(&folder, graphics::ENTRY, page.as_bytes()).unwrap();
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
        // With no depth model in this build the picture holds flat: no depth map named.
        if !graphics::depth::compiled_in() {
            let source = graphics::read_source(&graphics::folder(&root, &part.asset_id)).unwrap();
            assert_eq!(
                source.variables.get("depth"),
                Some(&Value::String("".into()))
            );
        }
        let shown = beat(&part.asset_id);
        assert!(!shown.no_picture);
        assert_eq!(
            shown.pictures,
            ["images/own-screen-shot-1.png: no web origin, no credit"]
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

    #[test]
    fn a_graphic_in_a_gaming_video_brings_its_sound() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let state = &host.state;
        let set = |preset: &str| {
            let mut opened = state.opened_project.lock();
            let reader = opened.as_mut().unwrap();
            let mut next = reader.document().clone();
            next.preset = preset.into();
            let revision = next.revision;
            reader.commit_document(revision, next).unwrap();
        };
        let add = |template: &str, at_us: u64| {
            let (handle, revision) = {
                let opened = state.opened_project.lock();
                let reader = opened.as_ref().unwrap();
                (
                    reader.summary.project_handle.clone(),
                    reader.document().revision,
                )
            };
            let graphic = VideoGraphic {
                from: ShortGraphicFrom::Template {
                    template: template.into(),
                },
                at_us,
                length_us: Some(1_000_000),
                name: None,
                variables: Map::new(),
                html: None,
            };
            let (_, placed) =
                project_graphics_add_impl(state, handle, revision, vec![graphic]).unwrap();
            placed[0].sound.clone()
        };
        let effects = || {
            let opened = state.opened_project.lock();
            let document = opened.as_ref().unwrap().document();
            document
                .sequence
                .tracks
                .iter()
                .filter(|t| crate::sound_library::is_app_track(t))
                .flat_map(|t| t.clips.iter().map(|c| (c.start_us, c.mix.gain_db)))
                .collect::<Vec<_>>()
        };
        // A tutorial: sounds only when asked.
        assert_eq!(add("sticker", 200_000), None);
        assert!(effects().is_empty());
        set(crate::preset::GTA6);
        {
            let opened = state.opened_project.lock();
            let silent = crate::graphic_sounds::silent(opened.as_ref().unwrap().document());
            assert_eq!(silent.len(), 1, "{silent:?}");
        }
        assert_eq!(add("arrow", 200_000).as_deref(), Some("Short whoosh"));
        // An effect plays there already.
        assert_eq!(add("sticker", 300_000), None);
        let now = effects();
        assert_eq!(now.len(), 1);
        assert!(now[0].1 < 0.0);
        let (handle, revision) = {
            let mut opened = state.opened_project.lock();
            let reader = opened.as_mut().unwrap();
            assert!(crate::graphic_sounds::silent(reader.document()).is_empty());
            // A clip of the video, for the same on its own timeline.
            let mut next = reader.document().clone();
            let media = next.assets[0].id.clone();
            let clip = crate::shorts::new_clip(&next, media, 0, 4_000_000, "Clip".into());
            next.shorts.push(clip);
            let revision = next.revision;
            reader.commit_document(revision, next).unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.document().revision,
            )
        };
        let clip_id = {
            let opened = state.opened_project.lock();
            opened.as_ref().unwrap().document().shorts[0].id.clone()
        };
        let item = crate::under_take::Under::Graphic {
            from: ShortGraphicFrom::Template {
                template: "arrow".into(),
            },
            at_us: 2_500_000,
            length_us: Some(1_000_000),
            name: None,
            variables: Map::new(),
            mode: None,
        };
        let (_, lines) =
            project_clip_graphics_add_impl(state, handle, revision, clip_id, vec![item]).unwrap();
        assert!(
            lines.iter().any(|l| l.contains("sound \"Short whoosh\"")),
            "{lines:?}"
        );
        let opened = state.opened_project.lock();
        let document = opened.as_ref().unwrap().document();
        let own = &document.shorts[0].edit.as_ref().unwrap().sequence;
        let follows: Vec<_> = own
            .clips()
            .filter(|(_, c)| c.start_us > 2_000_000)
            .filter_map(|(_, c)| c.follows.as_deref())
            .collect();
        assert_eq!(follows.len(), 1);
        assert!(own.clip(follows[0]).is_some());
        // The video itself got nothing new.
        assert_eq!(
            document
                .sequence
                .clips()
                .filter(|(_, c)| c.follows.is_some())
                .count(),
            1
        );
    }
}
