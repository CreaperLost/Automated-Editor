//! Styles from the editor and agents: the list, saving and removing one (app-wide), and the
//! open project's pick (one undo step).
use super::require_handle;
use crate::commands::AppState;
use crate::project::OpenedProject;
use crate::style::{self, store, StyleView};
use serde::Serialize;

/// Every style, the open project's, and what the editor offers for the graphics look.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StylesView {
    pub styles: Vec<StyleView>,
    /// The open project's style (by its name now), if a project is open.
    pub project_style: Option<String>,
    /// The parts styles join: palettes, type and surface, motion packs, grounds.
    pub parts: crate::style::parts::PartsView,
    /// The open project's colour set, if a project is open.
    pub color_set: Option<crate::style::parts::ColorSet>,
    /// Every graphics look token's name.
    pub token_names: Vec<&'static str>,
    /// The background presets a frame can use.
    pub backgrounds: Vec<&'static str>,
    /// Graphics of the open project with a style of their own or tokens of their own:
    /// (name, its style or none, the tokens it sets).
    pub own: Vec<(String, Option<String>, Vec<String>)>,
    pub folder: String,
    /// The open project's imported `.cube` LUTs, for the camera grade (FX-5).
    pub luts: Vec<String>,
    /// Styles removed, the newest first; each can be brought back (ORG-2).
    pub removed: Vec<crate::style::removed::Removed>,
}

pub fn styles_impl(state: &AppState, project_handle: Option<String>) -> Result<StylesView, String> {
    let dir = store::dir();
    // Made before a style of the user's own is saved, so "Open the styles folder" has one.
    let _ = std::fs::create_dir_all(&dir);
    let (project_style, color_set, own, luts) = match project_handle {
        Some(handle) => {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().ok_or("No opened project")?;
            require_handle(reader, &handle)?;
            let document = reader.document();
            let own = document
                .assets
                .iter()
                .filter(|a| a.is_graphic())
                .filter_map(|asset| {
                    let source = crate::graphics::read_source(&crate::graphics::folder(
                        reader.root(),
                        &asset.id,
                    ))
                    .ok()?;
                    (source.style.is_some() || !source.look.is_empty())
                        .then(|| (source.name, source.style, source.look.into_keys().collect()))
                })
                .collect();
            let luts = crate::render::grade::list(reader.root());
            (
                Some(store::current_name(&dir, &document.style)),
                Some(document.color_set),
                own,
                luts,
            )
        }
        None => (None, None, Vec::new(), Vec::new()),
    };
    Ok(StylesView {
        styles: store::list_in(&dir).iter().map(style::view).collect(),
        project_style,
        parts: crate::style::parts::view(),
        color_set,
        token_names: crate::graphics::look::token_names(),
        backgrounds: crate::project::layout::BACKGROUND_PRESETS.to_vec(),
        own,
        folder: dir.display().to_string(),
        luts,
        removed: store::removed_in(&dir),
    })
}

/// Copies a `.cube` LUT into the open project for the camera grade (FX-5); answers its name.
/// A LUT of that name is replaced, and the preview redraws with it.
pub fn lut_import_impl(
    state: &AppState,
    project_handle: String,
    path: String,
) -> Result<String, String> {
    let root = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
        reader.root().to_path_buf()
    };
    let name = crate::render::grade::import(&root, std::path::Path::new(&path))?;
    restyled(state);
    Ok(name)
}

/// What the open project's camera footage needs to look right (GRD-1). Changes nothing. Slow
/// (it reads frames through every camera file), so no lock is held meanwhile, and it shows in
/// the list of background work, where it can be paused and stopped.
pub fn camera_colour_impl(
    state: &AppState,
    project_handle: Option<String>,
) -> Result<crate::render::auto_grade::Measured, String> {
    let (root, document) = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        if let Some(handle) = &project_handle {
            require_handle(reader, handle)?;
        }
        (reader.root().to_path_buf(), reader.document().clone())
    };
    measuring(
        &root,
        "Measuring your camera's colours",
        "Auto sets the camera's brightness and white balance from your own footage.",
        &mut |go_on| crate::render::auto_grade::measure_camera(&root, &document, go_on),
    )
}

/// Where a clip's own colour comes from (GRD-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ColourFrom {
    /// How it looks now: its own colour, or the style's.
    Look,
    /// What its footage needs over the stretch it plays, on top of how it looks now.
    Auto,
    /// What makes it look like the main camera, as that one plays.
    MainCamera,
}

/// What a clip's own colour should be. Changes nothing.
pub fn clip_colour_impl(
    state: &AppState,
    project_handle: Option<String>,
    clip_id: &str,
    from: ColourFrom,
) -> Result<ClipColour, String> {
    use crate::render::auto_grade::{main_camera, matched, measure_clip};
    use crate::sequence::Role;
    let (root, document) = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        if let Some(handle) = &project_handle {
            require_handle(reader, handle)?;
        }
        (reader.root().to_path_buf(), reader.document().clone())
    };
    let (_, clip) = document
        .sequence
        .clip(clip_id)
        .ok_or("That clip is no longer on the timeline")?;
    let is_camera = |c: &crate::sequence::Clip| {
        crate::face::camera_streams(&document).contains(&(c.asset.clone(), c.stream.clone()))
    };
    // How a clip looks now: its own colour, or the style's for a camera and a screen.
    let look = |c: &crate::sequence::Clip| {
        c.grade.clone().unwrap_or_else(|| {
            let role = document
                .assets
                .iter()
                .find(|a| a.id == c.asset)
                .and_then(|a| a.streams.iter().find(|s| s.id == c.stream))
                .map(|s| s.role);
            match role {
                Some(Role::Webcam) => document.layout.webcam_grade.clone(),
                Some(Role::Screen) => document.layout.screen_grade.clone(),
                _ => Default::default(),
            }
        })
    };
    if from == ColourFrom::Look {
        return Ok(ClipColour {
            grade: look(clip),
            balanced: true,
        });
    }
    let main = if from == ColourFrom::MainCamera {
        if !is_camera(clip) {
            return Err("Only a camera's clip can be matched to the main camera".into());
        }
        let main = main_camera(&document, clip);
        Some(main.ok_or("There is no other camera on the timeline to match")?)
    } else {
        None
    };
    measuring(
        &root,
        "Measuring a clip's colours",
        "Finds the brightness and white balance this clip needs from its own picture.",
        &mut |go_on| {
            let half = if main.is_some() { 0.5 } else { 1.0 };
            let this = measure_clip(&root, &document, clip, false, &mut |f| go_on(f * half))?;
            let Some(main) = main else {
                return Ok(ClipColour {
                    grade: this.over(&look(clip)),
                    balanced: this.balanced,
                });
            };
            let there = measure_clip(&root, &document, main, true, &mut |f| go_on(0.5 + f * 0.5))?;
            Ok(ClipColour {
                grade: matched(&this, &there, &look(main)),
                balanced: this.balanced && there.balanced,
            })
        },
    )
}

/// A colour for one clip.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipColour {
    pub grade: crate::style::Grade,
    /// Whether enough grey was found to judge the white balance.
    pub balanced: bool,
}

/// Runs `work` in the list of background work, where it can be paused and stopped.
fn measuring<T>(
    root: &std::path::Path,
    title: &str,
    why: &str,
    work: &mut dyn FnMut(&mut dyn FnMut(f32) -> bool) -> Result<T, String>,
) -> Result<T, String> {
    let job = crate::jobs::start(
        crate::jobs::Task::new(format!("colour {}", root.display()), title, why).pausable(),
    );
    let result = work(&mut |fraction| {
        job.progress(fraction, None);
        !job.stop_point()
    });
    // Stopped, its line goes: Auto is there to start it again. The panel says what failed.
    drop(job);
    result
}

/// Redraws the open project after a style it may use changed: the preview and every graphic.
fn restyled(state: &AppState) {
    let opened = state.opened_project.lock();
    if let Some(reader) = opened.as_ref() {
        let _ = state
            .playback
            .lock()
            .apply_document(&reader.history().current);
        crate::graphics::render::request_all(reader.root(), &reader.history().current);
    }
}

/// Saves a style (new, changed, renamed, or a copy of a built-in), app-wide. Every project
/// using it follows; the open one redraws.
pub fn style_save_impl(state: &AppState, input: store::StyleInput) -> Result<StyleView, String> {
    let saved = store::save(&input)?;
    // A renamed style the open project uses: the project follows it by its old name.
    restyled(state);
    Ok(style::view(&saved))
}

/// Changes style `name` by a JSON merge patch (see [`style::Style::patched`]), app-wide;
/// `save_as` saves the result under another name instead. A built-in never changes: the change
/// goes into a copy ("My <name>"), which the open project wears if it wore the built-in.
/// Returns the style saved and whether it is a copy.
pub fn style_patch_impl(
    state: &AppState,
    name: &str,
    patch: &serde_json::Value,
    save_as: Option<&str>,
) -> Result<(StyleView, bool), String> {
    let current = store::load(name)?;
    let mut next = current.patched(patch)?;
    let copy_name = match save_as
        .map(str::trim)
        .filter(|t| !t.is_empty() && *t != current.name)
    {
        Some(target) => Some(target.to_string()),
        None if style::is_builtin(&current.name) => {
            let taken: Vec<String> = store::list()
                .into_iter()
                .map(|s| s.name.to_lowercase())
                .collect();
            let base = format!("My {}", current.name.to_lowercase());
            Some(crate::ids::free_name(&base, |name| {
                taken.contains(&name.to_lowercase())
            }))
        }
        None => None,
    };
    let copied = copy_name.is_some();
    // A built-in's copy that would match one of the user's styles already is that one, not
    // another numbered copy (ORG-2: "My gta 6 3" had the settings of "My gta 6 2").
    let same = (save_as.is_none() && style::is_builtin(&current.name))
        .then(|| same_as_own(&next))
        .flatten();
    let input = match copy_name.as_deref() {
        // A copy: its files are taken from the style it copies.
        Some(target) => {
            if let Some(folder) = store::folder_of(&current) {
                for file in next.files_mut() {
                    if store::plain_file(file) {
                        *file = folder.join(&*file).display().to_string();
                    }
                }
            }
            store::StyleInput {
                name: target.to_string(),
                previous: None,
                design: Some(next.design.clone()),
                style: next,
            }
        }
        None => store::StyleInput {
            name: current.name.clone(),
            previous: Some(current.name.clone()),
            design: Some(next.design.clone()),
            style: next,
        },
    };
    let saved = match same {
        Some(own) => own,
        None => style_save_impl(state, input)?,
    };
    // The open project wears a copy made for it: one saved under a new name (a style copied
    // or suggested for this video), or a built-in's copy when it wore the built-in. Its
    // graphics are then made in it from the start, not in the old style and changed after.
    if copied {
        let wore = {
            let opened = state.opened_project.lock();
            opened.as_ref().map(|r| {
                (
                    r.summary.project_handle.clone(),
                    r.document().revision,
                    save_as.is_some() || r.document().style.eq_ignore_ascii_case(&current.name),
                )
            })
        };
        if let Some((handle, revision, true)) = wore {
            project_style_set_impl(state, handle, revision, saved.name.clone())?;
        }
    }
    Ok((saved, copied))
}

/// The user's style with the same settings as `style`, whatever their names.
fn same_as_own(style: &style::Style) -> Option<StyleView> {
    let settings = |s: &style::Style| {
        let mut s = s.clone().normalized();
        s.name.clear();
        serde_json::to_value(&s).ok()
    };
    let wanted = settings(style)?;
    store::list()
        .into_iter()
        .filter(|s| !style::is_builtin(&s.name))
        .find(|s| settings(s).as_ref() == Some(&wanted))
        .map(|s| style::view(&s))
}

/// Writes style `name` (one of the user's) as a style file at `path` (UI-17).
pub fn style_export_impl(name: String, path: String) -> Result<style::transfer::Exported, String> {
    style::transfer::export(&name, std::path::Path::new(&path))
}

/// Adds the style in the style file at `path`, with the parts it carries (UI-17).
pub fn style_import_impl(path: String) -> Result<style::transfer::Imported, String> {
    style::transfer::import(std::path::Path::new(&path))
}

pub fn style_remove_impl(state: &AppState, name: String) -> Result<(), String> {
    store::remove(&name)?;
    restyled(state);
    Ok(())
}

/// Brings a removed style back under its name (ORG-2); projects that wore it wear it again.
pub fn style_bring_back_impl(state: &AppState, id: String) -> Result<StyleView, String> {
    let back = store::bring_back(&id)?;
    restyled(state);
    Ok(style::view(&back))
}

/// Dresses the open project in style `name`, one undo step; every graphic renders again.
/// Puts the open project in its palette's light or dark set; every graphic renders again.
pub fn project_color_set_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    set: crate::style::parts::ColorSet,
) -> Result<OpenedProject, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    if reader.document().color_set == set {
        return Ok(reader.view_or_summary(None));
    }
    let mut next = reader.document().clone();
    next.color_set = set;
    let project = reader.commit_document(expected_revision, next)?;
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    crate::graphics::render::request_all(reader.root(), &reader.history().current);
    Ok(project)
}

/// The look check (KIT-9) for the Style panel: the board of this video in its style and up to
/// two more, and what it asks.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LookBoard {
    /// A PNG data URL.
    pub image: String,
    pub text: String,
}

pub fn style_look_check_impl(
    state: &AppState,
    project_handle: String,
) -> Result<LookBoard, String> {
    {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        require_handle(reader, &project_handle)?;
    }
    let (png, text) = crate::mcp::look_check::board(state, &[])?;
    use base64::Engine;
    Ok(LookBoard {
        image: format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        ),
        text,
    })
}

pub fn project_style_set_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    name: String,
) -> Result<OpenedProject, String> {
    let name = store::load(&name)?.name;
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    if reader.document().style == name {
        return Ok(reader.view_or_summary(None));
    }
    let mut next = reader.document().clone();
    next.style = name;
    let project = reader.commit_document(expected_revision, next)?;
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    crate::graphics::render::request_all(reader.root(), &reader.history().current);
    Ok(project)
}
