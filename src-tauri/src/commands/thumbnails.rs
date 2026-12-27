//! The Thumbnails page (PUB-3): a video's drawings side by side, drawing new ones from words and
//! the library's pictures, changing one with words, and choosing the one the video uses.
use super::publish::{edit_frame, project_root, with_root};
use super::AppState;
use crate::photo_library::{self, Photo, PhotoKind};
use crate::publish::drawings::{self, About, Drawing, Kind};
use crate::publish::generate::{self, Ask, Draw, Drawn};
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Drawings made by one press of the button, at most.
const MAX_COUNT: usize = 3;
const NO_KEY: &str = "Drawing needs an OpenRouter key: add it in Settings, Accounts";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DrawingView {
    #[serde(flatten)]
    pub drawing: Drawing,
    /// It is the video's thumbnail.
    pub in_use: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StudioView {
    pub target: String,
    /// Newest first.
    pub drawings: Vec<DrawingView>,
    /// The video's title on YouTube, when it has one.
    pub title: String,
    /// The style new drawings follow when no picture's look is copied.
    pub style: String,
    /// Whether there is a key to draw with.
    pub can_draw: bool,
    /// About what one drawing costs.
    pub price_usd: f64,
}

pub fn thumbnail_studio_impl(
    state: &AppState,
    project_handle: &str,
    target: &str,
) -> Result<StudioView, String> {
    let root = project_root(state, project_handle)?;
    let style = {
        let guard = state.opened_project.lock();
        guard
            .as_ref()
            .map(|reader| crate::style::of(reader.document()).name)
            .unwrap_or_default()
    };
    drawings::adopt(&root, target)?;
    let in_use = drawings::in_use(&root, target);
    Ok(StudioView {
        target: target.into(),
        drawings: drawings::list(&root, target)?
            .into_iter()
            .map(|drawing| DrawingView {
                in_use: in_use.as_deref() == Some(drawing.id.as_str()),
                drawing,
            })
            .collect(),
        title: crate::publish::package(&root, target).title,
        style,
        can_draw: generate::OpenRouter::from_keychain().is_some(),
        price_usd: generate::PRICE_USD,
    })
}

/// `bytes` as a data URL, at most `longest` on its long side when given.
fn data_url(bytes: &[u8], longest: Option<u32>) -> Result<String, String> {
    let encode = |mime: &str, bytes: &[u8]| {
        format!(
            "data:{mime};base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        )
    };
    let Some(longest) = longest else {
        let mime = match crate::publish::image_kind(bytes) {
            Some("jpg") => "image/jpeg",
            Some(_) => "image/png",
            None => "image/webp",
        };
        return Ok(encode(mime, bytes));
    };
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let img = if img.width().max(img.height()) > longest {
        img.resize(longest, longest, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let mut out = Vec::new();
    img.to_rgb8()
        .write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(
            &mut out, 85,
        ))
        .map_err(|e| e.to_string())?;
    Ok(encode("image/jpeg", &out))
}

/// One drawing to show, whole or at most `longest` on its long side.
pub fn thumbnail_picture_impl(
    state: &AppState,
    project_handle: &str,
    id: &str,
    longest: Option<u32>,
) -> Result<String, String> {
    let root = project_root(state, project_handle)?;
    data_url(&drawings::load(&root, id)?.1, longest)
}

/// What to draw, as the page asks for it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DrawAsk {
    /// What it shows; with `from`, what should be different.
    pub brief: String,
    /// The words on it.
    pub words: String,
    /// The video's title, for a drawing with nothing else said.
    pub title: String,
    /// Ids of the library's pictures: people and things go in it, a style is copied.
    pub pictures: Vec<String>,
    /// The drawing to change.
    pub from: Option<String>,
    /// The library's picture to change, when it is not a drawing of this video.
    pub from_photo: Option<String>,
    /// The layout as the user sketched it, as a data URL.
    pub sketch: Option<String>,
    pub count: usize,
    /// The user had the request improved and saw it: it is not rewritten again.
    pub as_written: bool,
}

/// The picture `ask` changes, when it changes one.
fn changed(root: &Path, library: &Path, ask: &DrawAsk) -> Result<Option<Vec<u8>>, String> {
    if let Some(id) = &ask.from {
        return Ok(Some(drawings::load(root, id)?.1));
    }
    let Some(id) = &ask.from_photo else {
        return Ok(None);
    };
    let photo = photo_library::find(library, id)?;
    Ok(Some(photo_library::sent(library, &photo)?.1))
}

/// The largest sketch taken, in bytes: the page sends a few hundred KB.
const MAX_SKETCH: usize = 8 * 1024 * 1024;

/// The bytes of the sketch in `ask`.
fn sketched(ask: &DrawAsk) -> Result<Option<Vec<u8>>, String> {
    let Some(url) = &ask.sketch else {
        return Ok(None);
    };
    let unread = || "The sketch could not be read".to_string();
    let data = url.split_once(";base64,").ok_or_else(unread)?.1;
    if data.len() > MAX_SKETCH * 4 / 3 {
        return Err("The sketch is too large".into());
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|_| unread())?;
    crate::publish::image_kind(&bytes).ok_or_else(unread)?;
    image::load_from_memory(&bytes).map_err(|_| unread())?;
    Ok(Some(bytes))
}

/// A request made better, for the user to read before drawing.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovedBrief {
    pub brief: String,
    /// `provider/model` that wrote it.
    pub by: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cost_usd: Option<f64>,
}

/// The request in `ask` rewritten by the text model in the AI review settings. Draws nothing.
pub fn thumbnail_improve_impl(
    state: &AppState,
    project_handle: &str,
    ask: DrawAsk,
) -> Result<ImprovedBrief, String> {
    use crate::ai::client::JsonModel;
    let root = project_root(state, project_handle)?;
    let picked = photo_library::picked(&photo_library::dir(), &ask.pictures)?;
    let from = changed(&root, &photo_library::dir(), &ask)?;
    let sketch = sketched(&ask)?;
    let request = Ask {
        brief: &ask.brief,
        words: &ask.words,
        title: &ask.title,
        photos: &picked.things,
        looks: &picked.looks,
        from: from.as_deref(),
        sketch: sketch.as_deref(),
        version: 0,
    };
    request.check()?;
    let mut model = crate::ai::client_from_settings(&crate::transcript::settings::config_dir())?;
    let brief = generate::improve_brief(&mut model, &request);
    let (by, cost_usd) = (model.describe(), model.spent_usd());
    // Paid for, whether or not the answer was any use.
    if cost_usd.is_some() || brief.is_ok() {
        let provider = by.split('/').next().unwrap_or("AI").to_string();
        crate::spend::record(&root, "Thumbnail prompt", &provider, cost_usd, &ask.brief);
    }
    Ok(ImprovedBrief {
        brief: brief?,
        by,
        cost_usd,
    })
}

/// What came of a press of the button: some may fail while others are kept.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drew {
    /// Ids of the new drawings.
    pub made: Vec<String>,
    pub failed: Vec<String>,
}

/// Stopped before a picture is sent, it costs nothing; one already sent is paid for, so it is
/// waited for and kept.
struct Stoppable<'a> {
    inner: &'a dyn Draw,
    stop: &'a AtomicBool,
}

impl Draw for Stoppable<'_> {
    fn draw(
        &self,
        model: &str,
        prompt: &str,
        references: &[(String, Vec<u8>)],
        aspect: &str,
    ) -> Result<Drawn, String> {
        if self.stop.load(Ordering::SeqCst) {
            return Err("Stopped before it was drawn".into());
        }
        self.inner.draw(model, prompt, references, aspect)
    }
}

/// Draws thumbnails and keeps them beside the others; the video's own thumbnail stays as it is.
/// Paid, about [`generate::PRICE_USD`] each.
pub fn thumbnail_draw_impl(
    state: &AppState,
    project_handle: &str,
    target: &str,
    ask: DrawAsk,
) -> Result<Drew, String> {
    let draw = generate::OpenRouter::from_keychain().ok_or(NO_KEY)?;
    draw_with(
        state,
        project_handle,
        target,
        &ask,
        &photo_library::dir(),
        true,
        &draw,
    )
}

fn draw_with(
    state: &AppState,
    project_handle: &str,
    target: &str,
    ask: &DrawAsk,
    library: &Path,
    improve: bool,
    draw: &dyn Draw,
) -> Result<Drew, String> {
    let root = project_root(state, project_handle)?;
    let style = {
        let guard = state.opened_project.lock();
        let reader = guard
            .as_ref()
            .ok_or(crate::mcp::tools::NO_PROJECT_MESSAGE)?;
        crate::style::of(reader.document())
    };
    let folder = crate::style::store::folder_of(&style);
    let picked = photo_library::picked(library, &ask.pictures)?;
    let mut labels: Vec<String> = ask
        .pictures
        .iter()
        .filter_map(|id| photo_library::find(library, id).ok())
        .map(|p| p.label)
        .collect();
    if ask.sketch.is_some() {
        labels.push("Layout sketch".into());
    }
    let from = changed(&root, library, ask)?;
    let sketch = sketched(ask)?;
    let count = match from {
        Some(_) => 1,
        None => ask.count.clamp(1, MAX_COUNT),
    };
    let what = |version: usize| Ask {
        brief: &ask.brief,
        words: &ask.words,
        title: &ask.title,
        photos: &picked.things,
        looks: &picked.looks,
        from: from.as_deref(),
        sketch: sketch.as_deref(),
        version,
    };
    // Nothing to draw is said before a job shows.
    what(0).check()?;
    let job = crate::jobs::start(crate::jobs::Task::new(
        format!("thumbnail {}", root.display()),
        match (&from, count) {
            (Some(_), _) => "Changing a thumbnail".to_string(),
            (None, 1) => "Drawing a thumbnail".to_string(),
            (None, n) => format!("Drawing {n} thumbnails"),
        },
        "They show on the Thumbnails page. A picture already being drawn is paid for, so it is kept.",
    ));
    let stop = job.cancel_flag().clone();
    let one = |version: usize| -> Result<Drawing, String> {
        let stoppable = Stoppable {
            inner: draw,
            stop: &stop,
        };
        let run = |draw: &dyn Draw| {
            generate::draw_ask(
                &what(version),
                &style,
                folder.as_deref(),
                generate::DEFAULT_MODEL,
                draw,
            )
        };
        // A change goes as written: the text model can't see the picture, and would make one up.
        let made = if improve && from.is_none() && !ask.as_written {
            generate::improving(&stoppable, run)?.0
        } else {
            run(&stoppable)?
        };
        let about = About {
            asked: ask.brief.trim().into(),
            words: ask.words.trim().into(),
            pictures: labels.clone(),
            from: ask.from.clone(),
            from_photo: match ask.from {
                Some(_) => None,
                None => ask.from_photo.clone(),
            },
            cost_usd: made.cost_usd,
            notes: made.notes,
        };
        let kind = match from {
            Some(_) => Kind::Changed,
            None => Kind::Drawn,
        };
        // Kept in the project it was drawn for, also when another is open by now: it is paid.
        drawings::keep(&root, target, kind, about, &made.bytes)
    };
    let results: Vec<Result<Drawing, String>> = std::thread::scope(|scope| {
        let one = &one;
        let workers: Vec<_> = (0..count)
            .map(|version| scope.spawn(move || one(version)))
            .collect();
        workers
            .into_iter()
            .map(|w| {
                w.join()
                    .unwrap_or_else(|_| Err("The drawing ended unexpectedly".into()))
            })
            .collect()
    });
    let mut drew = Drew {
        made: Vec::new(),
        failed: Vec::new(),
    };
    for result in results {
        match result {
            Ok(drawing) => {
                let note = [&ask.words, &ask.brief, &ask.title]
                    .into_iter()
                    .find(|text| !text.trim().is_empty())
                    .cloned()
                    .unwrap_or_default();
                crate::spend::record(
                    &root,
                    "Thumbnail",
                    "OpenRouter",
                    drawing.about.cost_usd,
                    &note,
                );
                drew.made.push(drawing.id);
            }
            Err(why) => {
                if !drew.failed.contains(&why) {
                    drew.failed.push(why);
                }
            }
        }
    }
    let result = match drew.made.is_empty() {
        true => Err(drew.failed.join(". ")),
        false => Ok(drew),
    };
    job.end(&result);
    result
}

/// Makes drawing `id` the video's thumbnail; none takes the thumbnail away.
pub fn thumbnail_use_impl(
    state: &AppState,
    project_handle: &str,
    target: &str,
    id: Option<&str>,
) -> Result<StudioView, String> {
    with_root(state, project_handle, |root| {
        // One set elsewhere stays among the drawings.
        drawings::adopt(root, target)?;
        match id {
            Some(id) => {
                let (drawing, bytes) = drawings::load(root, id)?;
                if drawing.target != target {
                    return Err("That picture belongs to another video".into());
                }
                crate::publish::set_thumbnail(root, target, &bytes)?;
                crate::publish::mark_fields(root, target, &["thumbnail"], false)?;
            }
            None => crate::publish::clear_thumbnail(root, target)?,
        }
        crate::faceless::sync_package(root)?;
        Ok(())
    })?;
    thumbnail_studio_impl(state, project_handle, target)
}

pub fn thumbnail_remove_impl(
    state: &AppState,
    project_handle: &str,
    id: &str,
) -> Result<StudioView, String> {
    let gone = with_root(state, project_handle, |root| drawings::remove(root, id))?;
    thumbnail_studio_impl(state, project_handle, &gone.target)
}

pub fn thumbnail_restore_impl(
    state: &AppState,
    project_handle: &str,
    id: &str,
) -> Result<StudioView, String> {
    let back = with_root(state, project_handle, |root| drawings::restore(root, id))?;
    thumbnail_studio_impl(state, project_handle, &back.target)
}

/// Keeps an image file beside the drawings. Answers its id.
pub fn thumbnail_add_file_impl(
    state: &AppState,
    project_handle: &str,
    target: &str,
    path: &str,
) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let kept = with_root(state, project_handle, |root| {
        drawings::keep(root, target, Kind::Picture, About::default(), &bytes)
    })?;
    Ok(kept.id)
}

/// Keeps drawing `id` in the library as `label`, for every video.
pub fn thumbnail_save_impl(
    state: &AppState,
    project_handle: &str,
    id: &str,
    label: &str,
) -> Result<Photo, String> {
    let root = project_root(state, project_handle)?;
    let bytes = drawings::load(&root, id)?.1;
    photo_library::add_look(&photo_library::dir(), &bytes, label, "")
}

/// Keeps the edit's frame at `at_us` beside the drawings. Answers its id.
pub fn thumbnail_add_frame_impl(
    state: &AppState,
    project_handle: &str,
    target: &str,
    at_us: u64,
) -> Result<String, String> {
    let bytes = edit_frame(state, project_handle, target, at_us)?;
    let kept = with_root(state, project_handle, |root| {
        drawings::keep(root, target, Kind::Frame, About::default(), &bytes)
    })?;
    Ok(kept.id)
}

/// One of the library's pictures to show, at most `longest` on its long side.
pub fn photo_picture_impl(id: &str, longest: Option<u32>) -> Result<String, String> {
    let dir = photo_library::dir();
    let photo = photo_library::find(&dir, id)?;
    let bytes = std::fs::read(dir.join(&photo.file))
        .map_err(|e| format!("The picture could not be read: {e}"))?;
    data_url(&bytes, Some(longest.unwrap_or(400)))
}

/// One of the user's pictures changed with words, saved as a new one. Paid, as one drawing.
pub fn photo_change_impl(
    state: &AppState,
    project_handle: Option<&str>,
    id: &str,
    words: &str,
) -> Result<Photo, String> {
    let draw = generate::OpenRouter::from_keychain().ok_or(NO_KEY)?;
    let (photo, cost) = change_with(&photo_library::dir(), id, words, &draw)?;
    if let Some(root) = project_handle.and_then(|h| project_root(state, h).ok()) {
        crate::spend::record(&root, "Photo", "OpenRouter", cost, words);
    }
    Ok(photo)
}

fn change_with(
    library: &Path,
    id: &str,
    words: &str,
    draw: &dyn Draw,
) -> Result<(Photo, Option<f64>), String> {
    let words = words.trim();
    if words.chars().count() < 3 {
        return Err("Say what should be different".into());
    }
    let photo = photo_library::find(library, id)?;
    let sent = photo_library::sent(library, &photo)?;
    let (w, h) = crate::publish::image_size(&sent.1).ok_or("The picture could not be read")?;
    let prompt = format!(
        "Change the attached picture ({}): {words}\n\nKeep everything else exactly as it is, a \
         person's face above all. Add no text, logo or watermark.",
        photo.label
    );
    let job = crate::jobs::start(crate::jobs::Task::new(
        format!("photo {id}"),
        "Changing one of your pictures",
        "The new one is saved beside it on the Thumbnails page.",
    ));
    let stop = job.cancel_flag().clone();
    let result = Stoppable {
        inner: draw,
        stop: &stop,
    }
    .draw(generate::DEFAULT_MODEL, &prompt, &[sent], aspect(w, h))
    .and_then(|drawn| {
        let label: String = format!("{}, {words}", photo.label)
            .chars()
            .take(photo_library::MAX_LABEL)
            .collect();
        photo_library::add_kept(
            library,
            &drawn.bytes,
            &label,
            photo.kind,
            &photo.topic,
            photo.sheet.clone(),
        )
        .map(|added| (added, drawn.cost_usd))
    });
    job.end(&result);
    result
}

/// Pictures one character sheet is made from, at most.
pub const MAX_SHEET_PICTURES: usize = 6;

/// A character to draw from several sides.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SheetAsk {
    pub name: String,
    /// What the pictures don't show or what to keep to, such as the clothes.
    pub notes: String,
    /// Ids of the library's pictures of the character, the one to follow first.
    pub pictures: Vec<String>,
}

/// The views on a sheet, left to right.
const VIEWS: [&str; 5] = [
    "a large close-up of the face, head and shoulders, three-quarter view, calm expression",
    "the full body from the front",
    "the full body in three-quarter view",
    "the full body from the side, in profile",
    "the full body from the back",
];

fn sheet_prompt(name: &str, notes: &str, pictures: usize) -> String {
    let mut out = match pictures {
        1 => format!("Make a character sheet of {name}, who is on the attached picture."),
        n => format!(
            "Make a character sheet of {name}. The {n} attached pictures all show the same one; \
             where they differ, in clothes or hair, follow picture 1."
        ),
    };
    if !notes.is_empty() {
        out.push_str(&format!("\nAlso: {notes}"));
    }
    out.push_str("\n\nOne wide picture with five views side by side, left to right:");
    for (n, view) in VIEWS.iter().enumerate() {
        out.push_str(&format!("\n{}. {view}", n + 1));
    }
    out.push_str(
        "\n\nThe four full-body figures are equally tall, stand on one line, relaxed, arms a \
         little away from the body, whole from head to feet. No view touches another or the edge.\n\
         The background is one plain, even, medium gray (#808080), with soft, even light: no \
         scenery, floor, frames or objects that are not the character's own.\n\
         It is exactly the same one in every view: the face, hair, build, clothes, colours and \
         marks as in the pictures, and the same kind of picture (a photo stays a photo, a drawing \
         keeps its style). A side no picture shows goes on plainly from the ones that do.\n\
         No text, numbers, labels, logo you can't see on the character, or watermark.",
    );
    out
}

/// A character drawn from several sides on gray, kept in the library. Paid, as one drawing.
pub fn photo_sheet_impl(
    state: &AppState,
    project_handle: Option<&str>,
    ask: &SheetAsk,
) -> Result<Photo, String> {
    let draw = generate::OpenRouter::from_keychain().ok_or(NO_KEY)?;
    let (photo, cost) = sheet_with(&photo_library::dir(), ask, &draw)?;
    if let Some(root) = project_handle.and_then(|h| project_root(state, h).ok()) {
        crate::spend::record(&root, "Character sheet", "OpenRouter", cost, &photo.label);
    }
    Ok(photo)
}

fn sheet_with(
    library: &Path,
    ask: &SheetAsk,
    draw: &dyn Draw,
) -> Result<(Photo, Option<f64>), String> {
    let name: String = ask.name.trim().chars().take(60).collect();
    let notes: String = ask.notes.trim().chars().take(500).collect();
    if name.is_empty() {
        return Err("Give the character a name".into());
    }
    if ask.pictures.is_empty() {
        return Err("Add a picture of the character first".into());
    }
    if ask.pictures.len() > MAX_SHEET_PICTURES {
        return Err(format!(
            "A sheet is made from at most {MAX_SHEET_PICTURES} pictures"
        ));
    }
    let sent = ask
        .pictures
        .iter()
        .map(|id| photo_library::sent(library, &photo_library::find(library, id)?))
        .collect::<Result<Vec<_>, String>>()?;
    let job = crate::jobs::start(crate::jobs::Task::new(
        "character sheet",
        format!("Drawing {name} from every side"),
        "It is saved in the gallery of the Thumbnails page. Once it is being drawn it is paid for, so it is kept.",
    ));
    let stop = job.cancel_flag().clone();
    let result = Stoppable {
        inner: draw,
        stop: &stop,
    }
    .draw(
        generate::DEFAULT_MODEL,
        &sheet_prompt(&name, &notes, sent.len()),
        &sent,
        "16:9",
    )
    .and_then(|drawn| {
        photo_library::add_kept(
            library,
            &drawn.bytes,
            &format!("{name}, character sheet"),
            PhotoKind::Thing,
            &name,
            Some(name.clone()),
        )
        .map(|added| (added, drawn.cost_usd))
    });
    job.end(&result);
    result
}

/// The shape an image model can draw that is nearest to `w`×`h`.
fn aspect(w: u32, h: u32) -> &'static str {
    const SHAPES: [(&str, f64); 7] = [
        ("9:16", 9.0 / 16.0),
        ("2:3", 2.0 / 3.0),
        ("3:4", 3.0 / 4.0),
        ("1:1", 1.0),
        ("4:3", 4.0 / 3.0),
        ("3:2", 3.0 / 2.0),
        ("16:9", 16.0 / 9.0),
    ];
    let shape = (w.max(1) as f64 / h.max(1) as f64).ln();
    let off = |ratio: f64| (ratio.ln() - shape).abs();
    SHAPES
        .iter()
        .min_by(|a, b| off(a.1).total_cmp(&off(b.1)))
        .map_or("1:1", |s| s.0)
}

/// Adds an image file to the library.
pub fn photo_add_impl(
    path: &str,
    label: &str,
    kind: PhotoKind,
    topic: &str,
) -> Result<Photo, String> {
    photo_library::add_file(&photo_library::dir(), Path::new(path), label, kind, topic)
}

/// Adds a YouTube video's thumbnail to the library, as a style to copy.
pub fn photo_add_link_impl(url: &str, topic: &str) -> Result<Photo, String> {
    photo_library::add_link(&photo_library::dir(), url, topic)
}

/// The latest videos of a YouTube channel, to pick thumbnails from. Nothing is kept.
pub fn photo_channel_impl(url: &str) -> Result<photo_library::Channel, String> {
    photo_library::channel(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceless::{self, Format};
    use parking_lot::Mutex;

    fn png(w: u32, h: u32, shade: u8) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, _| {
            image::Rgb(if x < w / 2 {
                [shade, 26, 22]
            } else {
                [240, 233, 218]
            })
        });
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    /// Draws a different picture each time and keeps what it was asked; fails from call `fails` on.
    struct Drawer {
        asked: Mutex<Vec<(String, usize)>>,
        fails: usize,
    }

    impl Drawer {
        fn new(fails: usize) -> Self {
            Self {
                asked: Mutex::new(Vec::new()),
                fails,
            }
        }
    }

    impl Draw for Drawer {
        fn draw(
            &self,
            _model: &str,
            prompt: &str,
            references: &[(String, Vec<u8>)],
            _aspect: &str,
        ) -> Result<Drawn, String> {
            let mut asked = self.asked.lock();
            asked.push((prompt.into(), references.len()));
            if asked.len() > self.fails {
                return Err("OpenRouter is busy".into());
            }
            Ok(Drawn {
                bytes: png(1376, 768, 10 * asked.len() as u8),
                cost_usd: Some(0.04),
            })
        }
    }

    #[test]
    fn drawings_are_kept_apart_from_the_thumbnail_until_one_is_used() {
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("photos");
        let root = faceless::create(dir.path(), "Robot", Format::Long, &[]).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        let handle = super::super::publish::open_handle(state).unwrap();
        let face = photo_library::add_bytes(
            &library,
            &png(800, 800, 1),
            "My face, smiling",
            PhotoKind::Thing,
            "",
        )
        .unwrap();
        let look = photo_library::add_bytes(
            &library,
            &png(1280, 720, 2),
            "Big yellow words",
            PhotoKind::Look,
            "gta",
        )
        .unwrap();
        // A sketch is read before anything is paid for.
        let png_url = data_url(&png(128, 72, 7), None).unwrap();
        for (url, good) in [
            (png_url.as_str(), true),
            ("data:image/png;base64,AAAA", false),
            ("x", false),
        ] {
            let ask = DrawAsk {
                sketch: Some(url.into()),
                ..Default::default()
            };
            assert_eq!(sketched(&ask).is_ok(), good, "{url}");
        }
        // Two of the three come back: they are kept, and the third says why not.
        let drawer = Drawer::new(2);
        let ask = DrawAsk {
            words: "IT WALKS".into(),
            title: "A robot learns to walk".into(),
            pictures: vec![look.id.clone(), face.id.clone()],
            sketch: Some(png_url),
            count: 3,
            ..Default::default()
        };
        let drew = draw_with(state, &handle, "video", &ask, &library, false, &drawer).unwrap();
        assert_eq!((drew.made.len(), drew.failed.len()), (2, 1));
        let (prompt, sent) = drawer.asked.lock()[0].clone();
        assert_eq!(sent, 3);
        assert!(prompt.contains("3. The layout sketch"), "{prompt}");
        assert!(prompt.contains("\"IT WALKS\""), "{prompt}");
        assert!(prompt.contains("1. Subject: My face, smiling"), "{prompt}");
        assert!(prompt.contains("2. Style only"), "{prompt}");
        let view = thumbnail_studio_impl(state, &handle, "video").unwrap();
        assert_eq!(view.drawings.len(), 2);
        assert!(view.drawings.iter().all(|d| !d.in_use));
        assert!(crate::publish::package(&root, "video").thumbnail.is_none());
        // Used, then changed: the change is a new drawing and the thumbnail stays.
        let first = drew.made[0].clone();
        thumbnail_use_impl(state, &handle, "video", Some(&first)).unwrap();
        let drawer = Drawer::new(9);
        let change = DrawAsk {
            brief: "Bigger robot".into(),
            from: Some(first.clone()),
            count: 3,
            ..Default::default()
        };
        // Its picture differs from the two before.
        drawer
            .asked
            .lock()
            .extend([(String::new(), 0), (String::new(), 0), (String::new(), 0)]);
        let drew = draw_with(state, &handle, "video", &change, &library, true, &drawer).unwrap();
        assert_eq!(drew.made.len(), 1);
        assert!(drawer.asked.lock()[3].0.contains("Bigger robot"));
        let view = thumbnail_studio_impl(state, &handle, "video").unwrap();
        assert_eq!(view.drawings.len(), 3);
        let used: Vec<&str> = view
            .drawings
            .iter()
            .filter(|d| d.in_use)
            .map(|d| d.drawing.id.as_str())
            .collect();
        assert_eq!(used, [first.as_str()]);
        // One of the library's thumbnails changed is a drawing of this video; the library keeps its own.
        let refine = DrawAsk {
            brief: "Brighter".into(),
            from_photo: Some(look.id.clone()),
            ..Default::default()
        };
        let drew = draw_with(state, &handle, "video", &refine, &library, true, &drawer).unwrap();
        let (refined, _) = drawings::load(&root, &drew.made[0]).unwrap();
        assert_eq!(refined.kind, Kind::Changed);
        assert_eq!(refined.about.from_photo.as_ref(), Some(&look.id));
        assert_eq!(photo_library::list(&library).len(), 2);
        // What was changed goes with it.
        assert_eq!(drawer.asked.lock()[4].1, 1);
        let view = thumbnail_use_impl(state, &handle, "video", None).unwrap();
        assert!(view.drawings.iter().all(|d| !d.in_use));
        assert_eq!(
            crate::spend::report(&crate::spend::load(&root)).by_step["Thumbnail"].calls,
            4
        );
    }

    /// Improves one request and draws it once, on a project of its own, with the subjects
    /// `a.jpg` and `b.jpg` and the style `c.jpg` of the folder `AEROEDITS_THUMBNAIL` as @1, @2
    /// and @3, into `out.jpg` there. Paid, on the real key, about 5 cents.
    #[test]
    #[ignore = "paid: set AEROEDITS_THUMBNAIL"]
    fn live_thumbnail() {
        let folder = std::path::PathBuf::from(std::env::var("AEROEDITS_THUMBNAIL").unwrap());
        let words = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let library = dir.path().join("photos");
        let root = faceless::create(dir.path(), "Thumbnail", Format::Long, &[]).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        super::super::open_project_impl(&host.state, root.to_string_lossy().into()).unwrap();
        let handle = super::super::publish::open_handle(&host.state).unwrap();
        let add = |file: &str, label: &str, kind| {
            photo_library::add_file(&library, &folder.join(file), label, kind, "").unwrap()
        };
        let pictures = vec![
            add("a.jpg", words("a.txt").trim(), PhotoKind::Thing).id,
            add("b.jpg", words("b.txt").trim(), PhotoKind::Thing).id,
            add("c.jpg", "The style to copy", PhotoKind::Look).id,
        ];
        let mut ask = DrawAsk {
            brief: words("idea.txt").trim().into(),
            words: words("words.txt").trim().into(),
            pictures,
            count: 1,
            as_written: true,
            ..Default::default()
        };
        let picked = photo_library::picked(&library, &ask.pictures).unwrap();
        let request = Ask {
            brief: &ask.brief,
            words: &ask.words,
            photos: &picked.things,
            looks: &picked.looks,
            ..Default::default()
        };
        let settings = crate::transcript::settings::config_dir();
        let mut model = crate::ai::client_from_settings(&settings).unwrap();
        use crate::ai::client::JsonModel;
        let better = generate::improve_brief(&mut model, &request);
        println!("{} ${:?}: {better:?}", model.describe(), model.spent_usd());
        ask.brief = better.unwrap();
        let draw = generate::OpenRouter::from_keychain().expect("an OpenRouter key");
        let drew = draw_with(&host.state, &handle, "video", &ask, &library, false, &draw).unwrap();
        let (drawing, bytes) = drawings::load(&root, &drew.made[0]).unwrap();
        println!("${:?} {:?}", drawing.about.cost_usd, drawing.about.notes);
        std::fs::write(folder.join("out.jpg"), bytes).unwrap();
        let view = thumbnail_studio_impl(&host.state, &handle, "video").unwrap();
        assert!(view.drawings.len() == 1 && !view.drawings[0].in_use);
    }

    #[test]
    fn a_character_sheet_is_one_picture_of_one_character() {
        let dir = tempfile::tempdir().unwrap();
        let ids: Vec<String> = [1, 2]
            .map(|shade| {
                let kind = PhotoKind::Thing;
                photo_library::add_bytes(dir.path(), &png(600, 800, shade), "Mara", kind, "")
                    .unwrap()
                    .id
            })
            .to_vec();
        let drawer = Drawer::new(9);
        let ask = |name: &str, pictures: Vec<String>| SheetAsk {
            name: name.into(),
            notes: "red coat".into(),
            pictures,
        };
        for wrong in [
            ask(" ", ids.clone()),
            ask("Mara", Vec::new()),
            ask("Mara", vec![ids[0].clone(); 7]),
        ] {
            assert!(sheet_with(dir.path(), &wrong, &drawer).is_err());
        }
        assert!(drawer.asked.lock().is_empty(), "nothing wrong is paid for");
        let (sheet, cost) = sheet_with(dir.path(), &ask("Mara", ids), &drawer).unwrap();
        assert_eq!((sheet.sheet.as_deref(), cost), (Some("Mara"), Some(0.04)));
        let (prompt, sent) = drawer.asked.lock()[0].clone();
        assert_eq!(sent, 2);
        for said in ["red coat", "follow picture 1", "from the back", "#808080"] {
            assert!(prompt.contains(said), "{said}: {prompt}");
        }
        // Put in a thumbnail, it is one person; changed, it is still a sheet.
        let picked = photo_library::picked(dir.path(), &[sheet.id.clone()]).unwrap();
        assert!(picked.things[0].0.contains("Show them once"));
        let (changed, _) = change_with(dir.path(), &sheet.id, "blue coat", &drawer).unwrap();
        assert_eq!(changed.sheet.as_deref(), Some("Mara"));
    }

    #[test]
    fn a_changed_photo_is_a_new_one() {
        let dir = tempfile::tempdir().unwrap();
        let face = photo_library::add_bytes(
            dir.path(),
            &png(600, 800, 1),
            "My face",
            PhotoKind::Thing,
            "me",
        )
        .unwrap();
        let drawer = Drawer::new(1);
        assert!(change_with(dir.path(), &face.id, " ", &drawer).is_err());
        let (new, cost) = change_with(dir.path(), &face.id, "shocked", &drawer).unwrap();
        assert_eq!(new.label, "My face, shocked");
        assert_eq!((new.topic.as_str(), cost), ("me", Some(0.04)));
        assert_eq!(photo_library::list(dir.path()).len(), 2);
        assert_eq!(aspect(600, 800), "3:4");
        assert_eq!(aspect(1920, 1080), "16:9");
    }
}
