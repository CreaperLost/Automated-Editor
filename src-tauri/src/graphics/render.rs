//! Rendering graphics in the background, one at a time (each render already runs several
//! Chrome workers), into `<project>/assets/graphics/<asset id>/`.
//!
//! A render is named by what it was made from:
//! `<w>x<h>-<length ms>-<fps>-<entrance>-<hash>.webm`, where the hash covers every file in the
//! graphic's folder, the canvas, the length, the frame rate, how it comes on and goes off (see
//! [`super::Entrance`]) and the HyperFrames version. So a change to the source, the clip's
//! length, the canvas or where it plays needs a new render, and an unchanged graphic never renders twice. Until the new one is
//! there, the last render for that canvas plays (or a placeholder). WebM VP9 keeps the page's
//! transparency, so a template can fade its card in and out over the full-screen camera.
use super::runtime;
use crate::tied::Tied;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// A graphic outside an edit renders at this rate; in one, at its export settings' rate.
pub const RENDER_FPS: u32 = 30;
/// The long side of the canvas a graphic renders at; export scales it to the output.
pub const RENDER_LONG_SIDE: u32 = 1920;

/// The fastest a graphic renders.
const MAX_FINAL_FPS: u32 = 60;

/// Which render a view plays: the draft the preview and storyboard use (at the export
/// settings' frame rate), or the final one an export of `fps` frames a second needs (at its
/// frame rate, and twice as sharp when the export is larger than the draft). An export never plays a draft.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Quality {
    #[default]
    Draft,
    Final {
        fps: u32,
    },
}

/// One graphic, as it plays on one canvas for one length.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Spec {
    pub asset_id: String,
    pub name: String,
    /// The graphic's folder (its source).
    pub dir: PathBuf,
    /// Where its renders go.
    pub cache: PathBuf,
    /// The composition's size: what the graphic lays itself out in.
    pub width: u32,
    pub height: u32,
    /// Pixels per composition pixel: 2 renders the same layout at twice the size, as Chrome
    /// draws a page on a high-density screen.
    pub density: u32,
    pub fps: u32,
    pub length_us: u64,
    /// How it comes on and goes off where it plays: a cut, or an ease over the camera.
    pub entrance: super::Entrance,
    /// The style it takes (its own, else the project's), by name and as JSON.
    pub style_name: String,
    pub style_json: String,
    /// The colour set of the palette it takes (the project's).
    pub color_set: crate::style::parts::ColorSet,
    /// The style's graphics look as CSS, with the graphic's own tokens over it.
    pub look: String,
    /// The motion pack's numbers (and verbs of its own) as the script a render adds.
    pub motion: String,
    /// How it shows (`data-mode` on its root): `full`, `split` beside the face in a short, or
    /// `over` a picture that shows through.
    pub mode: &'static str,
    /// Where it is in the video, for a look or a graphic that shows that ([`super::place`]).
    pub place: Option<super::place::Place>,
}

/// The size a graphic renders at for a canvas of `width` x `height` (preview canvases are
/// smaller than the video's): the same shape with its long side [`RENDER_LONG_SIDE`].
pub fn render_size(width: u32, height: u32) -> (u32, u32) {
    let (w, h) = (width.max(1) as f64, height.max(1) as f64);
    let scale = RENDER_LONG_SIDE as f64 / w.max(h);
    let even = |v: f64| ((v * scale).round() as u32).max(2) & !1;
    (even(w), even(h))
}

/// The canvas a graphic renders for: the edit's own when the view has its shape. Views of the
/// edit (the preview at the window's size, storyboard tiles, the export) round its shape a
/// pixel or two differently, and each rounding would be a render of its own.
pub fn shared_canvas(edit: Option<(u32, u32)>, view: (u32, u32)) -> (u32, u32) {
    let same_shape = |(a, b): (u32, u32)| {
        let (a, b, w, h) = (
            a as f64,
            b as f64,
            view.0.max(1) as f64,
            view.1.max(1) as f64,
        );
        ((a / b) / (w / h) - 1.0).abs() < 0.02
    };
    edit.filter(|edit| same_shape(*edit)).unwrap_or(view)
}

impl Spec {
    pub fn new(
        root: &Path,
        asset: &crate::sequence::Asset,
        canvas: (u32, u32),
        length_us: u64,
    ) -> Self {
        let (width, height) = render_size(canvas.0, canvas.1);
        Self {
            asset_id: asset.id.clone(),
            name: asset.name.clone(),
            dir: super::folder(root, &asset.id),
            cache: super::cache_folder(root, &asset.id),
            width,
            height,
            density: 1,
            fps: RENDER_FPS,
            length_us: length_us.max(100_000),
            entrance: super::Entrance::Cut,
            style_name: crate::style::DEFAULT.into(),
            style_json: serde_json::to_string(&crate::style::Style::default()).unwrap_or_default(),
            color_set: Default::default(),
            look: {
                let kit = crate::style::Style::default().kit();
                super::look::Look::default().css(&kit, Default::default(), &Default::default())
            },
            motion: crate::style::Style::default()
                .kit()
                .motion
                .script_block(1.0, 1.0),
            mode: "full",
            place: None,
        }
    }

    /// The same graphic and length rendered for a canvas of its own: `document`'s render size
    /// for `canvas` with the slot `clip_id` plays in (a part of a short's split), its style
    /// (its own or the document's), and how it comes on and goes off there. `full_camera` is where the
    /// camera fills the frame ([`super::full_camera_ranges`] of `document`). `quality` picks
    /// the draft or an export's final render.
    pub fn for_clip(
        root: &Path,
        document: &crate::project::revision::EditDocument,
        asset: &crate::sequence::Asset,
        clip: &crate::sequence::Clip,
        canvas: (u32, u32),
        full_camera: &[(u64, u64)],
        quality: Quality,
    ) -> Self {
        let shared = shared_canvas(document.layout.preview_dimensions().ok(), canvas);
        let mut spec = Self::new(root, asset, shared, clip.duration_us);
        let mut whole_frame = true;
        if let Some(short) = &document.short_layout {
            let slot = crate::shorts::graphic_slot(short, &clip.id);
            whole_frame = slot == crate::shorts::GraphicSlot::Full;
            spec.mode = slot.data_mode();
            let (_, _, w, h) =
                crate::shorts::graphic_rect(document, &clip.id, spec.width, spec.height);
            spec.width = (w & !1).max(2);
            spec.height = (h & !1).max(2);
        }
        // A graphic in a slot of a short covers part of the frame; on the whole frame it fills
        // it unless its composition says it is an overlay.
        spec.entrance =
            super::entrance_for(full_camera, clip, || whole_frame && !overlay_of(&spec.dir));
        let style = crate::style::of(document);
        let portrait = crate::style::is_portrait(document);
        let palette = document.palette.as_deref();
        spec.dress_in(&style, portrait, document.color_set, palette);
        // Read again only when a source changed: this is asked for every frame.
        if super::place::asks(&spec.look, &page_of(&spec.dir)) {
            spec.place = Some(super::place::of(document, clip.start_us, clip.end_us()));
            spec.dress_in(&style, portrait, document.color_set, palette);
        }
        // At the frame rate the export settings ask for, the draft too: a 1080p export then
        // plays the preview's render instead of making its own.
        let fps = match quality {
            Quality::Final { fps } => fps,
            Quality::Draft => document.export.fps,
        };
        spec.fps = fps.clamp(1, MAX_FINAL_FPS);
        if let Quality::Final { .. } = quality {
            // Larger than the draft: twice as sharp, where HyperFrames can (a whole 16:9 or
            // 9:16 frame; it renders only at its own sizes).
            if canvas.0.max(canvas.1) > RENDER_LONG_SIDE && density_preset(&spec).is_some() {
                spec.density = 2;
            }
        }
        spec
    }

    /// Takes `project`'s style, or the graphic's own when it picked one, on a canvas of that
    /// shape in colour set `set`, with the graphic's own look tokens over it.
    pub fn dress(
        &mut self,
        project: &crate::style::Style,
        portrait: bool,
        set: crate::style::parts::ColorSet,
    ) {
        self.dress_in(project, portrait, set, None);
    }

    /// [`Self::dress`] in `palette` over every other (a short's version, VAR-1): its own too.
    pub fn dress_in(
        &mut self,
        project: &crate::style::Style,
        portrait: bool,
        set: crate::style::parts::ColorSet,
        palette: Option<&str>,
    ) {
        let source = super::read_source(&self.dir).ok();
        let style = source
            .as_ref()
            .and_then(|s| s.style.as_deref())
            .and_then(crate::style::store::cached)
            .unwrap_or_else(|| project.clone());
        let mut kit = style.kit();
        // Its own palette or motion pack (an option, KIT-3) over the style's.
        if let Some(own) = source.as_ref() {
            if let Some(palette) = own
                .colours
                .as_deref()
                .and_then(|n| crate::style::parts::palette(n).ok())
            {
                kit.colours = palette;
            }
            if let Some(pack) = own
                .motion
                .as_deref()
                .and_then(|n| crate::style::parts::motion(n).ok())
            {
                kit.motion = pack;
            }
        }
        if let Some(palette) = palette.and_then(|n| crate::style::parts::palette(n).ok()) {
            kit.colours = palette;
        }
        let (own, values) = source.map(|s| (s.look, s.variables)).unwrap_or_default();
        let tune = style.graphics_for(portrait);
        let set = style.set(set);
        self.color_set = set;
        self.look = tune.css(&kit, set, &own);
        self.motion = kit.motion.script_block(tune.speed, tune.energy);
        if let Some(place) = &self.place {
            self.look.push_str(&place.css());
            self.motion
                .push_str(&place.script(&page_of(&self.dir), &values));
        }
        self.style_name = style.name.clone();
        self.style_json = serde_json::to_string(&style).unwrap_or_default();
    }

    /// The style this render takes.
    fn style(&self) -> crate::style::Style {
        let mut style: crate::style::Style =
            serde_json::from_str(&self.style_json).unwrap_or_default();
        style.name = self.style_name.clone();
        style
    }

    /// Renders are named by their size in pixels.
    fn prefix(&self) -> String {
        format!(
            "{}x{}-",
            self.width * self.density,
            self.height * self.density
        )
    }

    /// The file name up to the source hash: everything about the output (canvas, length, fps,
    /// entrance). Two renders of one graphic with the same stem differ only in their source.
    fn stem(&self) -> String {
        format!(
            "{}{}-{}-{}-",
            self.prefix(),
            self.length_us / 1000,
            self.fps,
            self.entrance.as_str()
        )
    }

    pub(crate) fn file_name(&self, hash: &str) -> String {
        format!("{}{hash}.webm", self.stem())
    }

    /// Whether a newer request for `self` makes a waiting render of `other` pointless: the same
    /// graphic rendered for the same output, from older source. The same graphic at another
    /// length (the video and a short) or canvas is a different render and must stay queued.
    /// A split graphic at another size is the split moved (dragging it asks for every size on the
    /// way): only the newest size is worth making.
    fn supersedes(&self, other: &Spec) -> bool {
        let resized = self.mode == "split"
            && other.mode == "split"
            && self.length_us == other.length_us
            && self.fps == other.fps
            && self.entrance == other.entrance;
        self.asset_id == other.asset_id && (resized || self.stem() == other.stem())
    }

    /// What names this render: the source files and everything about the output.
    pub(crate) fn hash(&self) -> Result<String, String> {
        let mut hasher = Sha256::new();
        hasher.update(runtime::HYPERFRAMES_VERSION.as_bytes());
        hasher.update(format!(
            "{}x{}x{}@{}:{}:{}",
            self.width,
            self.height,
            self.density,
            self.fps,
            self.length_us,
            self.entrance.as_str()
        ));
        // A part of a short's split lays out as a phone frame; over a picture, without its
        // background. (Left out for the whole frame, so those renders keep their names.)
        if self.mode != "full" {
            hasher.update(format!("mode {}", self.mode));
        }
        let mut files = Vec::new();
        list_files(&self.dir, &self.dir, &mut files)?;
        files.sort();
        let mut greek = false;
        for (relative, path) in files {
            hasher.update(relative.as_bytes());
            hasher.update([0]);
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            hasher.update((bytes.len() as u64).to_le_bytes());
            hasher.update(&bytes);
            greek |= is_text_file(&relative) && greek_bytes(&bytes);
        }
        // Rendered as Greek text (see `stage_render`); left out otherwise, so other renders
        // keep their names.
        if greek {
            hasher.update(b"lang el 2\0");
        }
        // What the style gives a render (fonts, logo, motion), so changing that renders it again
        // and changing its captions or sounds doesn't.
        hasher.update(b"style\0");
        hasher.update(crate::style::brand::fingerprint(&self.style()));
        // The look, so changing it renders every graphic again; and how it shows.
        hasher.update(b"look\0");
        hasher.update(self.look.as_bytes());
        hasher.update(self.motion.as_bytes());
        hasher.update(self.color_set.as_str().as_bytes());
        hasher.update(self.mode.as_bytes());
        let digest = hasher.finalize();
        Ok(digest.iter().take(8).map(|b| format!("{b:02x}")).collect())
    }
}

/// A graphic's text files: its page, scripts and variable values.
fn is_text_file(relative: &str) -> bool {
    let lower = relative.to_ascii_lowercase();
    [".html", ".htm", ".js", ".json"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn greek_bytes(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_ok_and(crate::transcript::language::has_greek)
}

/// Whether the graphic in `dir` shows Greek words: some in its text files, or its ready words in
/// Greek (`language: el`). The ready Greek words in a template's page are written as `\u`
/// escapes, so an English one isn't counted.
fn written_in_greek(dir: &Path) -> bool {
    if super::read_source(dir).is_ok_and(|s| s.variables.get("language") == Some(&"el".into())) {
        return true;
    }
    let mut files = Vec::new();
    if list_files(dir, dir, &mut files).is_err() {
        return false;
    }
    files.iter().any(|(relative, path)| {
        is_text_file(relative) && std::fs::read(path).is_ok_and(|b| greek_bytes(&b))
    })
}

/// `html` with its text a hair off the weights 400, 700 and 900. HyperFrames ships those three
/// of a system font's stand-in (Roboto) with no Greek letters and the other weights with them,
/// and the browser then takes Greek at exactly these weights from another font: thin words
/// and stamps looked unlike the words beside them (24 Dec).
fn greek_weights(html: &str) -> String {
    static WEIGHT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?s)@font-face\s*\{.*?\}|((?:font|text|title)-weight:\s*)(400|700|900|normal|bold)\b",
        )
        .expect("the weight pattern")
    });
    let own = WEIGHT.replace_all(html, |m: &regex::Captures| {
        let Some(name) = m.get(1) else {
            return m[0].to_string();
        };
        let weight = match &m[2] {
            "400" | "normal" => 401,
            "700" | "bold" => 701,
            // Its other weights end at 900, so just under it.
            _ => 899,
        };
        format!("{}{weight}", name.as_str())
    });
    // What a page never says: text is 400, headings and `<b>` 700.
    let base = "<style>html{font-weight:401}h1,h2,h3,h4,h5,h6,b,strong,th{font-weight:701}</style>";
    match own.find("<style").or_else(|| own.find("</head>")) {
        Some(at) => format!("{}{base}{}", &own[..at], &own[at..]),
        None => own.into_owned(),
    }
}

/// A digest of the source files of every graphic `document` places on a visible track, as
/// they are now: what an export of it draws besides the edit itself.
pub fn sources_digest(root: &Path, document: &crate::project::revision::EditDocument) -> String {
    let mut ids: Vec<&str> = document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .flat_map(|t| t.clips.iter())
        .filter(|c| document.asset(&c.asset).is_some_and(|a| a.is_graphic()))
        .map(|c| c.asset.as_str())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let mut hasher = Sha256::new();
    for id in ids {
        hasher.update(id.as_bytes());
        hasher.update([0]);
        let dir = super::folder(root, id);
        let mut files = Vec::new();
        if list_files(&dir, &dir, &mut files).is_err() {
            hasher.update(b"unreadable");
            continue;
        }
        files.sort();
        for (relative, path) in files {
            hasher.update(relative.as_bytes());
            hasher.update([0]);
            match std::fs::read(&path) {
                Ok(bytes) => hasher.update(Sha256::digest(&bytes)),
                Err(_) => hasher.update(b"unreadable"),
            }
        }
    }
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Every file under `dir` (not dot files) as (path relative to `base` with `/`, path).
pub(crate) fn list_files(
    base: &Path,
    dir: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            list_files(base, &path, out)?;
        } else if path.is_file() {
            let relative = path
                .strip_prefix(base)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or(name);
            out.push((relative, path));
        }
        if out.len() > 2000 {
            return Err("A graphic's folder holds too many files".into());
        }
    }
    Ok(())
}

/// What plays for a graphic right now.
#[derive(Clone, Debug, PartialEq)]
pub enum Lookup {
    /// Its render for this canvas and length.
    Ready(PathBuf),
    /// An older render for this canvas (a different length or source) while the new one is
    /// made, with that render's length.
    Stale(PathBuf, u64),
    /// Nothing yet: draw a placeholder.
    Pending,
}

/// What the editor shows about a graphic's renders.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderState {
    /// idle, queued, rendering, ready or failed.
    pub state: String,
    /// 0 to 1 while rendering.
    #[serde(default)]
    pub progress: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

struct Job {
    spec: Spec,
    hash: String,
    /// Made ahead for an export ([`request_export`]): waits behind every preview render, and
    /// renders with fewer Chrome workers.
    export: bool,
    /// On screen now, or just added: before the others of its kind.
    urgent: bool,
}

/// How soon a render is wanted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Want {
    /// The preview is showing it.
    Now,
    /// The preview will play it.
    Soon,
    /// An export will need it.
    Export,
}

/// One kind of background render as the list of tasks shows it (UI-26): `[0]` the preview's,
/// `[1]` those made ahead for an export.
#[derive(Default)]
struct Line {
    paused: bool,
    /// Finished since the kind last had nothing to do: "graphic 3 of 7".
    done: usize,
    /// When this run of work began, for the time left; none after a pause.
    since: Option<std::time::Instant>,
    /// Renders the user stopped, by target: not asked for again until they say so.
    stopped: HashSet<PathBuf>,
    /// What failed or was stopped was put away.
    dismissed: bool,
}

/// Chrome workers a render uses (GFX-13). Left to pick, HyperFrames first draws test frames for
/// 7 to 9 s and takes 5; with 3 the frames are identical and 4 s of graphic at 1080p60 took 28,
/// 35 and 42 s (overlay, card, 3D) instead of 41, 45 and 49 (24 Dec).
const WORKERS: u32 = 3;
/// Chrome workers a render made ahead for an export uses: slower, but it leaves the rest of the
/// computer to the user.
const EXPORT_AHEAD_WORKERS: u32 = 2;

#[derive(Default)]
struct Queue {
    waiting: VecDeque<Job>,
    /// The asset, the render's file name, how far along, and whether it is made ahead for an
    /// export.
    running: Option<(String, String, f64, bool)>,
    /// Renders that failed, by file name, with why; not tried again until a source changes.
    failed: HashMap<String, String>,
    /// The latest error by asset, for the editor.
    errors: HashMap<String, String>,
    /// Renders [`ensure`] is making on its own thread, by target; the worker leaves them alone.
    elsewhere: HashSet<PathBuf>,
    worker: bool,
    lines: [Line; 2],
    /// Stops the render running now; `requeue`: it was paused, and goes back in line.
    stop: std::sync::Arc<AtomicBool>,
    requeue: bool,
    /// The name of the graphic being rendered.
    running_name: String,
    /// Where its render goes.
    running_target: Option<PathBuf>,
}

impl Queue {
    /// The next render to make, and whether any before it were dropped: made (or being made) by
    /// an export or graphic_render since they were asked for.
    fn take_next(&mut self) -> (Option<Job>, bool) {
        let mut dropped = false;
        loop {
            let next = self
                .waiting
                .iter()
                .position(|j| !self.lines[j.export as usize].paused);
            let Some(job) = next.and_then(|at| self.waiting.remove(at)) else {
                return (None, dropped);
            };
            let target = job.spec.cache.join(job.spec.file_name(&job.hash));
            if !self.elsewhere.contains(&target) && !target.is_file() {
                return (Some(job), dropped);
            }
            dropped = true;
            if !self.waiting.iter().any(|j| j.export == job.export) {
                let line = &mut self.lines[job.export as usize];
                line.done = 0;
                line.since = None;
            }
        }
    }
}

type Hashes = HashMap<Spec, Result<String, String>>;

struct Renderer {
    queue: Mutex<Queue>,
    wake: Condvar,
    /// Bumped whenever a render finishes or a source changes; lookups made before are stale.
    generation: AtomicU64,
    listener: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Hashes worked out at a generation, by spec.
    hashes: Mutex<(u64, Hashes)>,
}

fn renderer() -> &'static Renderer {
    static RENDERER: OnceLock<Renderer> = OnceLock::new();
    RENDERER.get_or_init(|| Renderer {
        queue: Mutex::new(Queue::default()),
        wake: Condvar::new(),
        generation: AtomicU64::new(1),
        listener: Mutex::new(None),
        hashes: Mutex::new((0, HashMap::new())),
    })
}

/// Called (from the render thread) when a render finishes or fails, or a source changes, so the
/// app can redraw the preview and tell the page.
pub fn set_listener(listener: Arc<dyn Fn() + Send + Sync>) {
    *renderer()
        .listener
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(listener);
}

fn notify() {
    let listener = renderer()
        .listener
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if let Some(listener) = listener {
        listener();
    }
}

/// Bumped by every change; a caller holding lookups from an older one looks again.
pub fn generation() -> u64 {
    renderer().generation.load(Ordering::SeqCst)
}

/// A graphic's files changed (variables, an agent's write, "render again"): look again, and
/// let renders that failed be tried again.
pub fn sources_changed() {
    let r = renderer();
    {
        let mut queue = r.queue.lock().unwrap_or_else(|e| e.into_inner());
        queue.failed.clear();
        queue.errors.clear();
        // Changed since the user stopped it: drawn again. An export's own renders stay stopped.
        queue.lines[0].stopped.clear();
    }
    r.generation.fetch_add(1, Ordering::SeqCst);
    notify();
}

fn hash_of(spec: &Spec) -> Result<String, String> {
    let r = renderer();
    let now = generation();
    let mut hashes = r.hashes.lock().unwrap_or_else(|e| e.into_inner());
    if hashes.0 != now {
        *hashes = (now, HashMap::new());
    }
    if let Some(found) = hashes.1.get(spec) {
        return found.clone();
    }
    let hash = spec.hash();
    hashes.1.insert(spec.clone(), hash.clone());
    hash
}

/// Whether the graphic in `dir` says it covers only part of the frame, read once per
/// generation (a source change bumps it): placing graphics asks for every frame.
/// Where graphics fill the whole frame on `document`'s timeline, in edited time, merged: a
/// short's graphics shown full (not split or over the face), a video's unless the composition is
/// an overlay. Captions give way there, whether or not they are on.
pub fn whole_frame_ranges(
    root: &Path,
    document: &crate::project::revision::EditDocument,
) -> Vec<(u64, u64)> {
    let mut ranges: Vec<(u64, u64)> = Vec::new();
    for track in document.sequence.video_tracks().filter(|t| !t.hidden) {
        for clip in &track.clips {
            if !document.asset(&clip.asset).is_some_and(|a| a.is_graphic()) {
                continue;
            }
            let fills = match &document.short_layout {
                Some(short) => {
                    crate::shorts::graphic_slot(short, &clip.id) == crate::shorts::GraphicSlot::Full
                }
                None => !overlay_of(&super::folder(root, &clip.asset)),
            };
            if fills && clip.end_us() > clip.start_us {
                ranges.push((clip.start_us, clip.end_us()));
            }
        }
    }
    ranges.sort();
    let mut merged: Vec<(u64, u64)> = Vec::with_capacity(ranges.len());
    for (a, b) in ranges {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
}

/// Where the captions give way to graphics, in order: in a short or clip under every graphic a
/// viewer reads (George, 24 Dec: both at once is too much on a phone), in the video only where
/// one fills the frame.
pub fn caption_free_ranges(
    root: &Path,
    document: &crate::project::revision::EditDocument,
) -> Vec<(u64, u64)> {
    /// A shorter graphic is a flash: captions blinking off for it would be worse.
    const READ_US: u64 = 800_000;
    /// Captions don't come back for less than this between two graphics.
    const GAP_US: u64 = 400_000;
    let mut ranges = whole_frame_ranges(root, document);
    if document.short_layout.is_none() {
        return ranges;
    }
    for track in document.sequence.video_tracks().filter(|t| !t.hidden) {
        ranges.extend(
            track
                .clips
                .iter()
                .filter(|c| c.end_us() >= c.start_us + READ_US)
                .filter(|c| document.asset(&c.asset).is_some_and(|a| a.is_graphic()))
                .map(|c| (c.start_us, c.end_us())),
        );
    }
    crate::ranges::merge_near(ranges, GAP_US)
}

/// Whether `at` falls in one of `ranges` (sorted, from [`whole_frame_ranges`]).
pub fn in_ranges(ranges: &[(u64, u64)], at: u64) -> bool {
    let i = ranges.partition_point(|r| r.0 <= at);
    i > 0 && at < ranges[i - 1].1
}

/// Whether `[start, end)` meets one of `ranges`.
pub fn meets_ranges(ranges: &[(u64, u64)], start: u64, end: u64) -> bool {
    ranges.iter().any(|&(a, b)| a < end && start < b)
}

fn overlay_of(dir: &Path) -> bool {
    super::is_overlay(&page_of(dir))
}

/// The page of the graphic in `dir`, read once per generation; empty when it can't be read.
fn page_of(dir: &Path) -> Arc<str> {
    type Pages = (u64, HashMap<PathBuf, Arc<str>>);
    static PAGES: OnceLock<Mutex<Pages>> = OnceLock::new();
    let now = generation();
    let mut pages = PAGES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if pages.0 != now {
        *pages = (now, HashMap::new());
    }
    pages
        .1
        .entry(dir.to_path_buf())
        .or_insert_with(|| {
            std::fs::read_to_string(dir.join(super::ENTRY))
                .unwrap_or_default()
                .into()
        })
        .clone()
}

/// The name `spec`'s render will have, while it is not made yet.
pub(super) fn missing_name(spec: &Spec) -> Option<String> {
    let name = spec.file_name(&hash_of(spec).ok()?);
    (!spec.cache.join(&name).is_file()).then_some(name)
}

/// Has the preview look again at what it draws for each graphic.
pub(super) fn look_again() {
    renderer().generation.fetch_add(1, Ordering::SeqCst);
}

/// What plays for `spec`, asking for its render when there is none (without waiting).
pub fn lookup(spec: &Spec) -> Lookup {
    lookup_as(spec, Want::Now)
}

fn lookup_as(spec: &Spec, want: Want) -> Lookup {
    let Ok(hash) = hash_of(spec) else {
        return Lookup::Pending;
    };
    let path = spec.cache.join(spec.file_name(&hash));
    if path.is_file() {
        return Lookup::Ready(path);
    }
    enqueue(spec, &hash, want);
    match latest_cached(spec) {
        Some((path, length)) => Lookup::Stale(path, length),
        None => Lookup::Pending,
    }
}

/// Asks for the render of every graphic in `document` that is missing one for the preview
/// (after a change that restyles them all: the look, the style), so they render now rather
/// than when the playhead reaches each.
pub fn request_all(root: &Path, document: &crate::project::revision::EditDocument) {
    let Ok(canvas) = document.layout.preview_dimensions() else {
        return;
    };
    for spec in specs_for(root, document, canvas, Quality::Draft) {
        lookup_as(&spec, Want::Soon);
    }
}

/// Asks, behind every preview render, for the renders `document`'s export needs (its export
/// settings' size and frame rate), so an export finds them made instead of rendering them
/// first. Called whenever the edit changes; what is made or asked for already is skipped.
pub fn request_export(root: &Path, document: &crate::project::revision::EditDocument) {
    let Ok(settings) = document.export.settings(&document.layout) else {
        return;
    };
    let quality = Quality::Final { fps: settings.fps };
    for spec in specs_for(root, document, (settings.width, settings.height), quality) {
        let Ok(hash) = hash_of(&spec) else {
            continue;
        };
        if !spec.cache.join(spec.file_name(&hash)).is_file() {
            enqueue(&spec, &hash, Want::Export);
        }
    }
}

/// [`request_export`] for every short and clip of `document` at its upright size, so making one
/// has its graphics drawn before it is exported (UI-26). Asked once for each state of them.
pub fn request_shorts(root: &Path, document: &crate::project::revision::EditDocument) {
    static ASKED: Mutex<Option<(PathBuf, u64)>> = Mutex::new(None);
    if document.shorts.is_empty() {
        return;
    }
    let state = {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let words =
            serde_json::to_string(&(&document.shorts, &document.sequence, &document.assets));
        words.unwrap_or_default().hash(&mut hasher);
        (root.to_path_buf(), hasher.finish())
    };
    {
        let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
        if asked.as_ref() == Some(&state) {
            return;
        }
        *asked = Some(state);
    }
    let (root, document) = (root.to_path_buf(), document.clone());
    let _ = std::thread::Builder::new()
        .name("shorts-graphics".into())
        .spawn(move || {
            for short in &document.shorts {
                if let Ok(own) = crate::shorts::short_document(&document, short, true) {
                    request_export(&root, &own);
                }
            }
        });
}

/// [`latest`], found once per generation (a render finishing or a source changing bumps it):
/// a graphic waiting for its render asks on every frame it plays.
fn latest_cached(spec: &Spec) -> Option<(PathBuf, u64)> {
    type Found = HashMap<(PathBuf, String), Option<(PathBuf, u64)>>;
    static LATEST: OnceLock<Mutex<(u64, Found)>> = OnceLock::new();
    let now = generation();
    let key = (spec.cache.clone(), spec.prefix());
    let mut found = LATEST
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if found.0 != now {
        *found = (now, HashMap::new());
    }
    match found.1.get(&key) {
        // Cleaning the cache may have taken it since.
        Some(Some((path, length))) if path.is_file() => Some((path.clone(), *length)),
        Some(None) => None,
        _ => {
            let latest = latest(spec);
            found.1.insert(key, latest.clone());
            latest
        }
    }
}

/// The newest render for `spec`'s canvas, with its length. A split graphic whose split moved has
/// none at its new size yet: the newest at its width (the split's part spans the short's width)
/// stands in, stretched a little, rather than the placeholder.
fn latest(spec: &Spec) -> Option<(PathBuf, u64)> {
    let newest = |prefix: &str, same_height: bool| {
        std::fs::read_dir(&spec.cache)
            .ok()?
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let rest = name.strip_prefix(prefix)?.strip_suffix(".webm")?;
                // `{height}-{length}-...` when only the width was matched.
                let rest = match same_height {
                    true => rest,
                    false => rest.split_once('-')?.1,
                };
                let length_ms: u64 = rest.split('-').next()?.parse().ok()?;
                let modified = entry.metadata().ok()?.modified().ok()?;
                Some((modified, entry.path(), length_ms * 1000))
            })
            .max_by_key(|(modified, _, _)| *modified)
            .map(|(_, path, length)| (path, length))
    };
    newest(&spec.prefix(), true).or_else(|| {
        (spec.mode == "split")
            .then(|| newest(&format!("{}x", spec.width * spec.density), false))
            .flatten()
    })
}

/// Puts `job` in line: what the preview shows now, then what it will play, then what is made
/// ahead for an export; in the order asked for within each.
fn place(waiting: &mut VecDeque<Job>, job: Job) {
    let rank = |j: &Job| (j.export, !j.urgent);
    let at = waiting
        .iter()
        .position(|j| rank(j) > rank(&job))
        .unwrap_or(waiting.len());
    waiting.insert(at, job);
}

/// Queues `spec`'s render behind what is wanted as soon ([`place`]).
fn enqueue(spec: &Spec, hash: &str, want: Want) {
    let (export, urgent) = (want == Want::Export, want == Want::Now);
    let r = renderer();
    let name = spec.file_name(hash);
    let mut queue = r.queue.lock().unwrap_or_else(|e| e.into_inner());
    let same = |j: &Job| j.spec.asset_id == spec.asset_id && j.spec.file_name(&j.hash) == name;
    // Two graphics from the same template and values share a name, but each has its own cache.
    if queue.failed.contains_key(&name)
        || queue.lines[export as usize]
            .stopped
            .contains(&spec.cache.join(&name))
        || queue.elsewhere.contains(&spec.cache.join(&name))
        // Landed between the caller's look and this one.
        || spec.cache.join(&name).is_file()
        || queue
            .running
            .as_ref()
            .is_some_and(|(id, n, _, _)| *id == spec.asset_id && *n == name)
        // Waiting already, and no sooner wanted: a preview asking for one made ahead for an
        // export (the same render, at a 1080p export) moves it up.
        || queue
            .waiting
            .iter()
            .any(|j| same(j) && (export || (!j.export && (j.urgent || !urgent))))
    {
        return;
    }
    queue.waiting.retain(|j| !same(j));
    // A newer request for the same graphic and output replaces one still waiting.
    queue.waiting.retain(|j| !spec.supersedes(&j.spec));
    place(
        &mut queue.waiting,
        Job {
            spec: spec.clone(),
            hash: hash.to_string(),
            export,
            urgent,
        },
    );
    // One made ahead for an export gives way to what the preview waits for, and starts over
    // after it.
    if !export
        && queue.running.as_ref().is_some_and(|(_, _, _, e)| *e)
        && !queue.stop.load(Ordering::SeqCst)
    {
        queue.requeue = true;
        queue.stop.store(true, Ordering::SeqCst);
    }
    if !queue.worker {
        queue.worker = true;
        std::thread::Builder::new()
            .name("graphics-render".into())
            .spawn(work)
            .ok();
    }
    r.wake.notify_all();
}

fn work() {
    let r = renderer();
    loop {
        let (job, stop) = {
            let mut queue = r.queue.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let (next, dropped) = queue.take_next();
                if dropped {
                    // The list still shows it: tell it, without the lock it reads under.
                    drop(queue);
                    crate::jobs::tell();
                    queue = r.queue.lock().unwrap_or_else(|e| e.into_inner());
                }
                if let Some(job) = next {
                    let target = job.spec.cache.join(job.spec.file_name(&job.hash));
                    queue.running = Some((
                        job.spec.asset_id.clone(),
                        job.spec.file_name(&job.hash),
                        0.0,
                        job.export,
                    ));
                    queue.running_name = job.spec.name.clone();
                    queue.running_target = Some(target);
                    queue.stop = Default::default();
                    queue.requeue = false;
                    let line = &mut queue.lines[job.export as usize];
                    if line.done == 0 {
                        line.since = Some(std::time::Instant::now());
                    }
                    break (job, queue.stop.clone());
                }
                queue = r.wake.wait(queue).unwrap_or_else(|e| e.into_inner());
            }
        };
        let name = job.spec.file_name(&job.hash);
        // Every render here is in the background: below normal priority, and one made ahead
        // for an export with fewer workers too.
        let limits = Limits {
            workers: if job.export {
                EXPORT_AHEAD_WORKERS
            } else {
                WORKERS
            },
            low_priority: true,
        };
        let result = render_now(&job.spec, &name, &stop, limits, &mut |event| {
            let Event::Progress(fraction) = event else {
                return;
            };
            let mut queue = r.queue.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(running) = queue.running.as_mut() {
                running.2 = fraction;
            }
            drop(queue);
            notify();
            crate::jobs::tell_progress();
        });
        {
            let mut queue = r.queue.lock().unwrap_or_else(|e| e.into_inner());
            queue.running = None;
            let kind = job.export as usize;
            match result {
                // Paused or stopped by the user, not failed.
                Err(_) if stop.load(Ordering::SeqCst) => {
                    if std::mem::take(&mut queue.requeue) {
                        let at = queue
                            .waiting
                            .iter()
                            .position(|j| j.export == job.export)
                            .unwrap_or(match job.export {
                                true => queue.waiting.len(),
                                false => 0,
                            });
                        queue.waiting.insert(at, job);
                    }
                    drop(queue);
                    crate::jobs::tell();
                    notify();
                    continue;
                }
                Ok(()) => {
                    queue.errors.remove(&job.spec.asset_id);
                }
                Err(error) => {
                    queue.failed.insert(name, error.clone());
                    // The export says itself when its render fails; the editor shows the preview's.
                    if !job.export {
                        queue.errors.insert(job.spec.asset_id.clone(), error);
                        queue.lines[kind].dismissed = false;
                    }
                }
            }
            queue.lines[kind].done += 1;
            if !queue.waiting.iter().any(|j| j.export == job.export) {
                queue.lines[kind].done = 0;
                queue.lines[kind].since = None;
            }
        }
        r.generation.fetch_add(1, Ordering::SeqCst);
        r.wake.notify_all();
        notify();
        crate::jobs::tell();
    }
}

/// The background renders as the list of tasks shows them: one line for the preview's, one for
/// those made ahead for an export.
pub fn jobs() -> Vec<crate::jobs::JobView> {
    use crate::jobs::{JobView, State, EXPORT_GRAPHICS_ID, GRAPHICS_ID};
    let queue = renderer().queue.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    for (kind, export) in [(0, false), (1, true)] {
        let line = &queue.lines[kind];
        let waiting = queue.waiting.iter().filter(|j| j.export == export).count();
        let running = queue
            .running
            .as_ref()
            .filter(|(_, _, _, e)| *e == export)
            .map(|(_, _, progress, _)| *progress);
        let view = |title: String, state: State| JobView {
            id: if export {
                EXPORT_GRAPHICS_ID
            } else {
                GRAPHICS_ID
            },
            title,
            kind: "graphics".into(),
            why: match export {
                true => "Drawn ahead at the export's size, so an export starts sooner.",
                false => "So the preview plays them. Until then a placeholder shows.",
            }
            .into(),
            state,
            fraction: None,
            detail: None,
            left_s: None,
            can_pause: false,
            can_retry: false,
        };
        let what = if export { " for the export" } else { "" };
        if waiting > 0 || running.is_some() {
            let total = line.done + waiting + running.is_some() as usize;
            let fraction = (line.done as f64 + running.unwrap_or(0.0)) / total as f64;
            let state = match line.paused {
                true => State::Paused,
                false => State::Running,
            };
            out.push(JobView {
                fraction: Some(fraction as f32),
                detail: running.map(|_| queue.running_name.clone()),
                left_s: line
                    .since
                    .filter(|_| state == State::Running)
                    .and_then(|at| crate::jobs::left_s(fraction as f32, at.elapsed())),
                can_pause: true,
                ..view(
                    match state {
                        State::Paused => format!("Graphics to draw{what}: {}", total - line.done),
                        // One is drawn at a time, and the other line has it.
                        _ if running.is_none() && queue.running.is_some() => {
                            format!("Next, graphics to draw{what}: {}", total - line.done)
                        }
                        _ => format!("Drawing graphic {} of {total}{what}", line.done + 1),
                    },
                    state,
                )
            });
            continue;
        }
        if line.dismissed {
            continue;
        }
        let failed = if export { 0 } else { queue.errors.len() };
        let (n, state) = match (failed, line.stopped.len()) {
            (0, 0) => continue,
            (0, n) => (n, State::Stopped),
            (n, _) => (n, State::Failed),
        };
        out.push(JobView {
            detail: queue
                .errors
                .values()
                .next()
                .filter(|_| state == State::Failed)
                .cloned(),
            can_retry: true,
            ..view(
                format!(
                    "{n} graphic{}{what} not drawn",
                    if n == 1 { "" } else { "s" }
                ),
                state,
            )
        });
    }
    out
}

/// What the user does with the background renders: the preview's, or the `export`'s.
pub fn ask(export: bool, what: crate::jobs::Ask) {
    use crate::jobs::Ask;
    let r = renderer();
    {
        let mut queue = r.queue.lock().unwrap_or_else(|e| e.into_inner());
        let kind = export as usize;
        let running = queue
            .running
            .as_ref()
            .is_some_and(|(_, _, _, e)| *e == export);
        match what {
            Ask::Pause => {
                queue.lines[kind].paused = true;
                queue.lines[kind].since = None;
                // Chrome can't be held half way: this one starts over when it goes on.
                if running {
                    queue.requeue = true;
                    queue.stop.store(true, Ordering::SeqCst);
                }
            }
            Ask::Resume => queue.lines[kind].paused = false,
            Ask::Cancel => {
                let (gone, kept): (VecDeque<Job>, VecDeque<Job>) =
                    std::mem::take(&mut queue.waiting)
                        .into_iter()
                        .partition(|j| j.export == export);
                queue.waiting = kept;
                let mut targets: Vec<PathBuf> = gone
                    .iter()
                    .map(|j| j.spec.cache.join(j.spec.file_name(&j.hash)))
                    .collect();
                if running {
                    queue.requeue = false;
                    queue.stop.store(true, Ordering::SeqCst);
                    targets.extend(queue.running_target.clone());
                }
                let line = &mut queue.lines[kind];
                line.stopped.extend(targets);
                (line.paused, line.dismissed, line.done, line.since) = (false, false, 0, None);
            }
            Ask::Again => {
                queue.lines[kind].stopped.clear();
                if !export {
                    queue.failed.clear();
                    queue.errors.clear();
                }
            }
            Ask::Dismiss => queue.lines[kind].dismissed = true,
        }
    }
    // Looked up again, so what was let go is asked for.
    r.generation.fetch_add(1, Ordering::SeqCst);
    r.wake.notify_all();
    notify();
}

pub fn state_of(asset_id: &str) -> RenderState {
    // What the editor shows is the preview's render; one made ahead for an export is quiet.
    let queue = renderer().queue.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((id, _, progress, false)) = &queue.running {
        if id == asset_id {
            return RenderState {
                state: "rendering".into(),
                progress: *progress,
                error: None,
            };
        }
    }
    if queue
        .waiting
        .iter()
        .any(|j| j.spec.asset_id == asset_id && !j.export)
    {
        return RenderState {
            state: "queued".into(),
            ..Default::default()
        };
    }
    if queue.lines[0]
        .stopped
        .iter()
        .any(|t| t.parent().and_then(Path::file_name) == Some(std::ffi::OsStr::new(asset_id)))
    {
        return RenderState {
            state: "failed".into(),
            progress: 0.0,
            error: Some(
                "You stopped it. Start it again in the background list, bottom left.".into(),
            ),
        };
    }
    if let Some(error) = queue.errors.get(asset_id) {
        return RenderState {
            state: "failed".into(),
            progress: 0.0,
            error: Some(error.clone()),
        };
    }
    RenderState {
        state: "idle".into(),
        ..Default::default()
    }
}

/// HyperFrames' name for rendering `spec`'s composition at twice its size, if it has one.
fn density_preset(spec: &Spec) -> Option<&'static str> {
    match (spec.width, spec.height) {
        (1920, 1080) => Some("landscape-4k"),
        (1080, 1920) => Some("portrait-4k"),
        _ => None,
    }
}

/// The renders `document` needs on a canvas of `canvas` (width, height): one per graphic clip
/// on a shown video track, in the slot it plays in, at `quality`.
pub fn specs_for(
    root: &Path,
    document: &crate::project::revision::EditDocument,
    canvas: (u32, u32),
    quality: Quality,
) -> Vec<Spec> {
    let mut specs: Vec<Spec> = Vec::new();
    let full_camera = super::full_camera_ranges(document);
    for track in document.sequence.video_tracks().filter(|t| !t.hidden) {
        for clip in &track.clips {
            let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) else {
                continue;
            };
            let spec = Spec::for_clip(root, document, asset, clip, canvas, &full_camera, quality);
            if !specs.contains(&spec) {
                specs.push(spec);
            }
        }
    }
    specs
}

/// Renders whatever of `specs` is missing, waiting for each (for export). Reports the overall
/// fraction done with what it is rendering, and each line HyperFrames prints as it comes.
/// Returns each spec's render, of its source as it was when asked.
pub fn ensure(
    specs: &[Spec],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64, &str, Option<&str>),
) -> Result<Vec<(Spec, PathBuf)>, String> {
    let named = named(specs)?;
    let todo = missing(&named);
    let count = todo.len();
    // Renders made here, so a second graphic with the same source copies the first's.
    let mut made: Vec<PathBuf> = Vec::new();
    for (index, (spec, name)) in todo.into_iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Export cancelled".into());
        }
        let label = format!(
            "Drawing graphic {} of {count}: \"{}\"",
            index + 1,
            spec.name
        );
        progress(index as f64 / count as f64, &label, None);
        // Wait for the queue's render of it if it is running now, else make it here, with the
        // worker kept off it until this one is done.
        let target = spec.cache.join(&name);
        let _claim = claim(&name, &target, cancel);
        if target.is_file() {
            continue;
        }
        if let Some(twin) = made.iter().find(|p| p.ends_with(&name) && p.is_file()) {
            if copy_render(twin, &spec, &name).is_ok() {
                made.push(target);
                continue;
            }
        }
        let mut done = index as f64 / count as f64;
        render_now(
            &spec,
            &name,
            cancel,
            Limits::default(),
            &mut |event| match event {
                Event::Progress(fraction) => {
                    done = (index as f64 + fraction) / count as f64;
                    progress(done, &label, None)
                }
                Event::Line(line) => progress(done, &label, Some(line)),
            },
        )
        .map_err(|e| format!("Graphic \"{}\" did not render: {e}", spec.name))?;
        made.push(target);
        renderer().generation.fetch_add(1, Ordering::SeqCst);
    }
    Ok(named
        .into_iter()
        .map(|(spec, name)| {
            let path = spec.cache.join(name);
            (spec, path)
        })
        .collect())
}

/// Each of `specs` with its render's file name, from its source as it is now.
fn named(specs: &[Spec]) -> Result<Vec<(Spec, String)>, String> {
    specs
        .iter()
        .map(|spec| Ok((spec.clone(), spec.file_name(&spec.hash()?))))
        .collect()
}

/// The renders of `named` not in their caches yet, each once. Two graphics from the same
/// template and values share a name but not a cache: both are needed.
fn missing(named: &[(Spec, String)]) -> Vec<(Spec, String)> {
    let mut todo: Vec<(Spec, String)> = Vec::new();
    for (spec, name) in named {
        let path = spec.cache.join(name);
        if !path.is_file() && !todo.iter().any(|(s, n)| s.cache.join(n) == path) {
            todo.push((spec.clone(), name.clone()));
        }
    }
    todo
}

/// An export's own hold on the renders it plays: each linked (or copied) into a folder of its
/// own in its cache, so a source changed or a newer render landing meanwhile (which removes the
/// one it replaces) cannot change the video partway. The folders go when this is dropped.
pub struct Pinned {
    pub renders: HashMap<Spec, PathBuf>,
    _dirs: Vec<tempfile::TempDir>,
}

/// Pins `renders` (from [`ensure`]) for one export.
pub fn pin(renders: Vec<(Spec, PathBuf)>) -> Result<Pinned, String> {
    let mut dirs: Vec<tempfile::TempDir> = Vec::new();
    let mut pinned = HashMap::new();
    for (spec, path) in renders {
        let dir = match dirs
            .iter()
            .find(|d| d.path().parent() == Some(spec.cache.as_path()))
        {
            Some(dir) => dir.path().to_path_buf(),
            None => {
                let dir = tempfile::Builder::new()
                    .prefix(".export-")
                    .tempdir_in(&spec.cache)
                    .map_err(|e| format!("{}: {e}", spec.cache.display()))?;
                let path = dir.path().to_path_buf();
                dirs.push(dir);
                path
            }
        };
        let held = dir.join(path.file_name().unwrap_or_default());
        if !held.is_file() && std::fs::hard_link(&path, &held).is_err() {
            std::fs::copy(&path, &held).map_err(|e| {
                format!(
                    "Graphic \"{}\" lost its render before the export: {e}",
                    spec.name
                )
            })?;
        }
        pinned.insert(spec, held);
    }
    Ok(Pinned {
        renders: pinned,
        _dirs: dirs,
    })
}

/// Copies another graphic's identical render into `spec`'s cache as `name`.
fn copy_render(from: &Path, spec: &Spec, name: &str) -> Result<(), String> {
    std::fs::create_dir_all(&spec.cache).map_err(|e| format!("{}: {e}", spec.cache.display()))?;
    let landing = spec.cache.join(format!(".landing-copy-{name}"));
    std::fs::copy(from, &landing).map_err(|e| format!("{}: {e}", landing.display()))?;
    std::fs::rename(&landing, spec.cache.join(name)).map_err(|e| e.to_string())?;
    remove_superseded(spec, name);
    Ok(())
}

/// `ensure`'s hold on `target` while it makes it: the worker neither starts it nor is asked for
/// it, so two renders never share it.
struct Claim(PathBuf);

impl Drop for Claim {
    fn drop(&mut self) {
        let r = renderer();
        r.queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .elsewhere
            .remove(&self.0);
        r.wake.notify_all();
    }
}

/// Waits for the worker's render of `name` if it is running, then claims `target`, in one hold
/// of the lock so the worker can't start it in between.
fn claim(name: &str, target: &Path, cancel: &AtomicBool) -> Claim {
    let r = renderer();
    let mut queue = r.queue.lock().unwrap_or_else(|e| e.into_inner());
    while (queue.running.as_ref().is_some_and(|(_, n, _, _)| n == name)
        || queue.elsewhere.contains(target))
        && !cancel.load(Ordering::Relaxed)
    {
        queue = r
            .wake
            .wait_timeout(queue, std::time::Duration::from_millis(250))
            .unwrap_or_else(|e| e.into_inner())
            .0;
    }
    queue.elsewhere.insert(target.to_path_buf());
    Claim(target.to_path_buf())
}

/// What a render says as it goes: how far along it is, or a line HyperFrames printed.
enum Event<'a> {
    Progress(f64),
    Line(&'a str),
}

/// How much of the computer a render may take.
#[derive(Clone, Copy)]
struct Limits {
    /// Chrome workers.
    workers: u32,
    /// Below normal priority (Windows; Chrome inherits it), so the editor stays responsive.
    low_priority: bool,
}

/// One an export waits on.
impl Default for Limits {
    fn default() -> Self {
        Self {
            workers: WORKERS,
            low_priority: false,
        }
    }
}

/// Renders `spec` into its cache as `name`, now, on this thread.
fn render_now(
    spec: &Spec,
    name: &str,
    cancel: &AtomicBool,
    limits: Limits,
    on: &mut dyn FnMut(Event),
) -> Result<(), String> {
    let paths = runtime::paths()?;
    let ffmpeg = crate::media::ffmpeg::ffmpeg_path()?;
    let ffprobe = crate::media::ffmpeg::ffprobe_path()?;
    std::fs::create_dir_all(&spec.cache).map_err(|e| format!("{}: {e}", spec.cache.display()))?;
    // Staged and rendered in a short folder of the runtime's: HyperFrames and Chrome add their
    // own temp names to these paths, and inside a project they passed Windows' 260 characters.
    let id: String = name
        .trim_end_matches(".webm")
        .rsplit('-')
        .next()
        .unwrap_or(name)
        .chars()
        .take(12)
        .collect();
    // Its own folder per render, never one named by the graphic alone: a second render of the
    // same graphic (this app's or another instance's) clearing that folder took the first's
    // output from under HyperFrames as it assembled.
    static RENDERS: AtomicU64 = AtomicU64::new(0);
    let works = runtime::runtime_dir().join("work");
    sweep_stale_work(&works);
    let work = works.join(format!(
        "{id}-{}-{}",
        std::process::id(),
        RENDERS.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&work);
    let stage = work.join("s");
    let result = (|| {
        let (_, variables) = stage_render(spec, &stage, cancel)?;
        let part = work.join("out.webm");
        let resolution = (spec.density > 1).then(|| density_preset(spec)).flatten();
        let started = std::time::Instant::now();
        run_hyperframes(
            &paths, ffmpeg, ffprobe, &stage, &part, &variables, spec.fps, resolution, limits,
            cancel, on,
        )?;
        speed::record(spec, started.elapsed().as_secs_f64());
        // Into the project under a temporary name first, so a render is whole or absent.
        let target = spec.cache.join(name);
        let landing = spec.cache.join(format!(
            ".landing-{}.webm",
            work.file_name().unwrap_or_default().to_string_lossy()
        ));
        if std::fs::rename(&part, &landing).is_err() {
            // Another drive: copy instead.
            std::fs::copy(&part, &landing).map_err(|e| format!("{}: {e}", landing.display()))?;
        }
        std::fs::rename(&landing, &target).map_err(|e| format!("{}: {e}", target.display()))?;
        remove_superseded(spec, name);
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// Copies `spec`'s graphic into `stage` as it renders: sized to its canvas and length, with
/// the video's look, GSAP beside it when it loads it, and its style. Returns the values of
/// its variables (the kit's colours where the graphic left them) and the file they are in.
pub(super) fn stage_render(
    spec: &Spec,
    stage: &Path,
    cancel: &AtomicBool,
) -> Result<(serde_json::Map<String, serde_json::Value>, PathBuf), String> {
    copy_dir(&spec.dir, stage)?;
    // The render's own copy takes the canvas and length; the source keeps its own.
    let entry = stage.join(super::ENTRY);
    let html = std::fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    let sized = super::size_composition(
        &html,
        spec.width,
        spec.height,
        spec.length_us as f64 / 1e6,
        spec.entrance,
    );
    // The video's look, after the composition's own defaults for the same tokens.
    let sized = super::look::inject_css(&sized, &spec.look);
    let sized = super::with_root_attribute(&sized, "data-mode", spec.mode);
    // Greek words in capitals (a label's `text-transform: uppercase`) drop their accents only
    // in a page whose language is Greek: under the templates' `lang="en"` Chrome draws ΤΈΛΟΣ.
    let sized = match written_in_greek(stage) {
        true => greek_weights(&super::with_html_attribute(
            &super::with_root_attribute(&sized, "lang", "el"),
            "lang",
            "el",
        )),
        false => sized,
    };
    let split = |css: &str| match spec.mode {
        "split" => super::as_split_part(css, spec.width, spec.height),
        _ => css.to_string(),
    };
    std::fs::write(&entry, split(&sized)).map_err(|e| e.to_string())?;
    // Its own style sheets beside it lay out for the split part the same way.
    if spec.mode == "split" {
        for sheet in std::fs::read_dir(stage)
            .map_err(|e| e.to_string())?
            .flatten()
        {
            let path = sheet.path();
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("css"))
            {
                if let Ok(css) = std::fs::read_to_string(&path) {
                    std::fs::write(&path, split(&css)).map_err(|e| e.to_string())?;
                }
            }
        }
    }
    // GSAP and three.js, when the composition loads them, beside it (fetched once).
    super::gsap::stage(stage, cancel)?;
    super::three::stage(stage, cancel)?;
    let source = super::read_source(&spec.dir)?;
    // The style's fonts, logo and motion pack.
    crate::style::brand::stage(&spec.style(), &spec.motion, stage)?;
    let values = source.variables.clone();
    let variables = stage.join(".aeroedits-variables.json");
    std::fs::write(
        &variables,
        serde_json::to_string(&values).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    Ok((values, variables))
}

/// One still of `spec`'s graphic `at_s` seconds in, as a PNG: what it would look like with its
/// look and kit, without rendering it (a look's preview). Takes a few seconds.
pub fn still(spec: &Spec, at_s: f64, cancel: &AtomicBool) -> Result<Vec<u8>, String> {
    stills(spec, &[at_s], cancel)?
        .into_iter()
        .next()
        .ok_or_else(|| "The graphic did not draw".into())
}

/// Stills of `spec`'s graphic at each of `at_s` (seconds in), as PNGs in that order, from one
/// run of the renderer.
pub fn stills(spec: &Spec, at_s: &[f64], cancel: &AtomicBool) -> Result<Vec<Vec<u8>>, String> {
    stills_over(spec, at_s, None, cancel)
}

/// The file a backdrop is staged as, beside the graphic's page.
const BACKDROP: &str = "aeroedits-backdrop.png";

/// [`stills`] drawn over `backdrop` (a PNG of the canvas's shape, stretched to fill it) where
/// the graphic is see-through: the graphic as it would show over that frame (KIT-12). The
/// renderer's stills have no transparency, so the page draws the frame under itself.
pub fn stills_over(
    spec: &Spec,
    at_s: &[f64],
    backdrop: Option<&Path>,
    cancel: &AtomicBool,
) -> Result<Vec<Vec<u8>>, String> {
    let paths = runtime::paths()?;
    static STILLS: AtomicU64 = AtomicU64::new(0);
    let work = runtime::runtime_dir().join("work").join(format!(
        "still-{}-{}",
        std::process::id(),
        STILLS.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&work);
    let stage = work.join("s");
    let result = (|| {
        let (values, _) = stage_render(spec, &stage, cancel)?;
        // A snapshot takes no variables file: they go in as the declarations' defaults.
        let entry = stage.join(super::ENTRY);
        let html =
            std::fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
        let mut html = super::with_defaults(&html, &values)?;
        if let Some(backdrop) = backdrop {
            std::fs::copy(backdrop, stage.join(BACKDROP))
                .map_err(|e| format!("{}: {e}", backdrop.display()))?;
            html = with_backdrop(&html);
        }
        std::fs::write(&entry, html).map_err(|e| e.to_string())?;
        let shots = work.join("shots");
        let end = spec.length_us as f64 / 1e6;
        let at = at_s
            .iter()
            .map(|t| format!("{:.2}", t.clamp(0.0, end)))
            .collect::<Vec<_>>()
            .join(",");
        super::gate::snapshot(&paths, &stage, &at, &shots, cancel)?;
        let mut pngs: Vec<PathBuf> = std::fs::read_dir(&shots)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "png"))
            .collect();
        pngs.sort();
        if pngs.len() < at_s.len() {
            return Err("The graphic did not draw".into());
        }
        pngs.iter()
            .map(|png| std::fs::read(png).map_err(|e| e.to_string()))
            .collect()
    })();
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// How long renders take on this computer (KIT-12): the plan board says what each graphic will
/// cost before it is added. Kept as render seconds per second of graphic at 1920x1080 and 30
/// fps, for the last renders made here. What counts is the middle one: an average told 50 min
/// for a 7 min job after a few renders on a busy computer (24 Dec).
pub mod speed {
    use super::Spec;
    use serde::{Deserialize, Serialize};

    /// Before any render was timed here: two templates on George's PC took 5.6 and 7.5 (9 Dec).
    const GUESS: f64 = 6.0;
    /// How many renders are kept: enough for a few slow ones not to matter, few enough to
    /// follow a faster renderer.
    const KEPT: usize = 15;

    #[derive(Default, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Speed {
        /// Seconds of rendering per second of graphic, the newest last.
        #[serde(default)]
        last: Vec<f64>,
    }

    impl Speed {
        fn add(&mut self, rate: f64) {
            self.last.push(rate);
            let old = self.last.len().saturating_sub(KEPT);
            self.last.drain(..old);
        }

        fn rate(&self) -> Option<f64> {
            let mut sorted = self.last.clone();
            sorted.sort_by(f64::total_cmp);
            sorted.get(sorted.len() / 2).copied()
        }
    }

    #[test]
    fn a_few_slow_renders_do_not_change_what_is_told() {
        let mut speed = Speed::default();
        assert_eq!(speed.rate(), None);
        (0..10).for_each(|_| speed.add(4.0));
        // The computer was busy.
        (0..4).for_each(|_| speed.add(40.0));
        assert_eq!(speed.rate(), Some(4.0));
        // A faster renderer is followed.
        (0..8).for_each(|_| speed.add(2.0));
        assert_eq!((speed.rate(), speed.last.len()), (Some(2.0), KEPT));
    }

    fn file() -> std::path::PathBuf {
        super::runtime::runtime_dir().join("render-speed.json")
    }

    /// Seconds of graphic at 1080p, 30 fps, that `spec` amounts to.
    fn work(spec: &Spec) -> f64 {
        let pixels = (spec.width * spec.density) as f64 * (spec.height * spec.density) as f64;
        spec.length_us as f64 / 1e6 * (spec.fps as f64 / 30.0) * (pixels / (1920.0 * 1080.0))
    }

    /// Notes that `spec` rendered in `seconds`.
    pub(super) fn record(spec: &Spec, seconds: f64) {
        let work = work(spec);
        if work <= 0.0 || !seconds.is_finite() {
            return;
        }
        let rate = seconds / work;
        let mut speed: Speed = std::fs::read(file())
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        speed.add(rate);
        if let Ok(json) = serde_json::to_vec(&speed) {
            let _ = std::fs::write(file(), json);
        }
    }

    /// About how many seconds `spec` takes to render here, and whether that was measured here
    /// (else it is [`GUESS`]).
    pub fn estimate(spec: &Spec) -> (f64, bool) {
        let measured = std::fs::read(file())
            .ok()
            .and_then(|b| serde_json::from_slice::<Speed>(&b).ok())
            .and_then(|s| s.rate());
        let rate = measured.unwrap_or(GUESS);
        (work(spec) * rate, measured.is_some())
    }
}

/// `html` with [`BACKDROP`] as the page's own background, under everything the graphic draws.
fn with_backdrop(html: &str) -> String {
    let style = format!(
        "<style>html{{background:#000 url(\"{BACKDROP}\") center / 100% 100% no-repeat \
         !important}}</style>"
    );
    match html.find("</head>") {
        Some(at) => format!("{}{style}{}", &html[..at], &html[at..]),
        None => format!("{style}{html}"),
    }
}

/// Removes render folders left by a crash or a killed app: none takes a day. The gate's own
/// folders are its to clear.
fn sweep_stale_work(works: &Path) {
    let Ok(entries) = std::fs::read_dir(works) else {
        return;
    };
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with("gate-") {
            continue;
        }
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|modified| modified.elapsed().ok())
            .is_some_and(|age| age > day);
        if old {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Renders of other lengths kept per canvas: a graphic used at several lengths (in the video and
/// a short, or twice) needs each, and trimming it leaves old ones behind.
const KEPT_LENGTHS: usize = 8;

/// After `name` landed: older renders of the same canvas, length and frame rate are no longer
/// needed. Other lengths stay (another clip may play them), the newest [`KEPT_LENGTHS`] of them.
fn remove_superseded(spec: &Spec, name: &str) {
    let Ok(entries) = std::fs::read_dir(&spec.cache) else {
        return;
    };
    let same = format!(
        "{}{}-{}-{}-",
        spec.prefix(),
        spec.length_us / 1000,
        spec.fps,
        spec.entrance.as_str()
    );
    let mut others = Vec::new();
    for entry in entries.flatten() {
        let other = entry.file_name().to_string_lossy().into_owned();
        if other == name || !other.starts_with(&spec.prefix()) || !other.ends_with(".webm") {
            continue;
        }
        if other.starts_with(&same) {
            let _ = std::fs::remove_file(entry.path());
        } else if let Ok(modified) = entry.metadata().and_then(|m| m.modified()) {
            others.push((modified, entry.path()));
        }
    }
    others.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in others.into_iter().skip(KEPT_LENGTHS) {
        let _ = std::fs::remove_file(path);
    }
}

#[allow(clippy::too_many_arguments)]
fn run_hyperframes(
    paths: &runtime::RuntimePaths,
    ffmpeg: &Path,
    ffprobe: &Path,
    project: &Path,
    output: &Path,
    variables: &Path,
    fps: u32,
    resolution: Option<&str>,
    limits: Limits,
    cancel: &AtomicBool,
    on: &mut dyn FnMut(Event),
) -> Result<(), String> {
    let mut command = Command::new(&paths.node);
    command
        .arg(&paths.cli)
        .arg("render")
        .arg(project)
        .arg("--output")
        .arg(output)
        .args(["--format", "webm", "--fps", &fps.to_string()]);
    // The same layout at a larger size: Chrome draws at a higher device pixel ratio.
    if let Some(resolution) = resolution {
        command.args(["--resolution", resolution]);
    }
    command.args(["--workers", &limits.workers.to_string()]);
    // Chrome's drawElementImage instead of a screenshot per frame: 32 s instead of 40 s for an
    // 8 s graphic at 60 fps on Windows (24 Oct 2026), where HyperFrames leaves it off; frames
    // differ only in rounding (PSNR 43-45 dB). It falls back to screenshots by itself where it
    // cannot run.
    command.arg("--experimental-fast-capture=true");
    command
        .arg("--variables-file")
        .arg(variables)
        .arg("--frames-cache-dir")
        .arg(paths.cache.join("frames"))
        .env("HYPERFRAMES_BROWSER_PATH", &paths.chrome)
        .env("HYPERFRAMES_FFMPEG_PATH", ffmpeg)
        .env("HYPERFRAMES_FFPROBE_PATH", ffprobe)
        .env("HYPERFRAMES_FONT_CACHE_DIR", paths.cache.join("fonts"))
        .env("HYPERFRAMES_NO_TELEMETRY", "1")
        .env("HYPERFRAMES_SKIP_SKILLS", "1")
        .env("PATH", runtime::render_path()?)
        .current_dir(project)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    runtime::hide_window_at(&mut command, limits.low_priority);
    let mut child = command
        .spawn_tied()
        .map_err(|e| format!("Could not start the graphics renderer: {e}"))?;
    let stderr = child.stderr.take();
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_string(&mut text);
        }
        text
    });
    // Progress lines come on stdout: `@hf-progress {"pct":42,...}`.
    let stdout = child.stdout.take();
    let (lines_tx, lines_rx) = std::sync::mpsc::channel::<String>();
    let reader = std::thread::spawn(move || {
        if let Some(stdout) = stdout {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if lines_tx.send(line).is_err() {
                    break;
                }
            }
        }
    });
    let mut tail: VecDeque<String> = VecDeque::new();
    let status = loop {
        while let Ok(line) = lines_rx.try_recv() {
            if let Some(json) = line.strip_prefix("@hf-progress ") {
                if let Some(pct) = serde_json::from_str::<serde_json::Value>(json)
                    .ok()
                    .and_then(|v| v["pct"].as_f64())
                {
                    on(Event::Progress((pct / 100.0).clamp(0.0, 1.0)));
                }
            } else if !line.trim().is_empty() {
                on(Event::Line(strip_ansi(&line).trim_end()));
                if line.contains("[INFO]") {
                    continue;
                }
                tail.push_back(line);
                if tail.len() > 12 {
                    tail.pop_front();
                }
            }
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cancelled".into());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let _ = reader.join();
    while let Ok(line) = lines_rx.try_recv() {
        if !line.starts_with("@hf-progress") && !line.trim().is_empty() {
            on(Event::Line(strip_ansi(&line).trim_end()));
            if !line.contains("[INFO]") {
                tail.push_back(line);
            }
        }
    }
    let errors = errors.join().unwrap_or_default();
    if !status.success() || !output.is_file() {
        let mut why: Vec<String> = errors
            .lines()
            .filter(|l| !l.trim().is_empty() && !l.contains("[INFO]"))
            .map(String::from)
            .collect();
        why.extend(tail);
        let why: Vec<String> = why
            .into_iter()
            .rev()
            .take(8)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        return Err(strip_ansi(&why.join("\n")));
    }
    Ok(())
}

/// HyperFrames' lint of a graphic's source (for compositions an agent wrote): its findings, or
/// "0 errors, 0 warnings".
pub fn lint(dir: &Path) -> Result<String, String> {
    let paths = runtime::paths()?;
    static LINTS: AtomicU64 = AtomicU64::new(0);
    let work = runtime::runtime_dir().join("work").join(format!(
        "lint-{}-{}",
        std::process::id(),
        LINTS.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&work);
    let result = lint_staged(&paths, dir, &work);
    let _ = std::fs::remove_dir_all(&work);
    result
}

/// The folder to lint for `dir`: `dir` itself, or a copy under `work` with `motion.js` beside
/// it when it loads one it lacks. The app puts `motion.js` (whose `done()` registers the
/// timeline on `window.__timelines`) beside a graphic only when it renders it, so the bare
/// source fails HyperFrames' `missing_timeline_registry`, which reads the scripts beside the
/// page. The copy is linted as it renders; the source stays as it is.
fn lint_folder(dir: &Path, work: &Path) -> Result<PathBuf, String> {
    use crate::style::parts::{loads_motion, stage_motion, MOTION_FILE};
    let html = std::fs::read_to_string(dir.join(super::ENTRY)).unwrap_or_default();
    if !loads_motion(&html) || dir.join(MOTION_FILE).is_file() {
        return Ok(dir.to_path_buf());
    }
    // Same folder name, so the findings read as they would for the source.
    let copy = work.join(dir.file_name().unwrap_or_else(|| "graphic".as_ref()));
    copy_dir(dir, &copy)?;
    stage_motion(&copy)?;
    Ok(copy)
}

fn lint_staged(paths: &runtime::RuntimePaths, dir: &Path, work: &Path) -> Result<String, String> {
    let dir = lint_folder(dir, work)?;
    let mut command = Command::new(&paths.node);
    command
        .arg(&paths.cli)
        .arg("lint")
        .arg(&dir)
        .env("HYPERFRAMES_BROWSER_PATH", &paths.chrome)
        .env("HYPERFRAMES_NO_TELEMETRY", "1")
        .env("HYPERFRAMES_SKIP_SKILLS", "1")
        .env("NO_COLOR", "1")
        .env("PATH", runtime::render_path()?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    runtime::hide_window(&mut command);
    let output = command
        .output_tied()
        .map_err(|e| format!("Could not run the graphics linter: {e}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    let lines: Vec<String> = strip_ansi(&text)
        .lines()
        .map(|l| l.trim_start_matches(['◆', '◇', ' ']).trim_end().to_string())
        .filter(|l| !l.is_empty() && !l.starts_with("Linting "))
        .collect();
    Ok(lines.join("\n"))
}

pub(crate) fn strip_ansi(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_string()
}

/// Copies every file under `from` (not dot files) to `to`.
pub(crate) fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    let mut files = Vec::new();
    list_files(from, from, &mut files)?;
    for (relative, path) in files {
        let target = to.join(&relative);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&path, &target).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(dir: &Path, cache: &Path, length_us: u64) -> Spec {
        Spec {
            asset_id: "g1".into(),
            name: "Title".into(),
            dir: dir.to_path_buf(),
            cache: cache.to_path_buf(),
            width: 1920,
            height: 1080,
            density: 1,
            fps: 30,
            length_us,
            entrance: super::super::Entrance::Cut,
            style_name: "Light".into(),
            style_json: serde_json::to_string(&crate::style::Style::default()).unwrap(),
            color_set: Default::default(),
            look: String::new(),
            motion: String::new(),
            mode: "full",
            place: None,
        }
    }

    /// GFX-13: the folders the renderer is given for `GFX13_ONLY=a,b`, kept in `GFX13_STAGE=<dir>`
    /// (1080p60, 4 s, the App style), to time the renderer's parts and to play the page live.
    #[test]
    #[ignore]
    fn staged_graphics_real() {
        let out = PathBuf::from(std::env::var("GFX13_STAGE").expect("set GFX13_STAGE"));
        let root = tempfile::tempdir().unwrap();
        for name in std::env::var("GFX13_ONLY").unwrap().split(',') {
            let asset =
                super::super::create(root.path(), name, None, &serde_json::Map::new()).unwrap();
            let dir = super::super::folder(root.path(), &asset.id);
            let cache = super::super::cache_folder(root.path(), &asset.id);
            let mut spec = spec(&dir, &cache, 4_000_000);
            spec.fps = 60;
            spec.dress(&crate::style::Style::default(), false, Default::default());
            stage_render(&spec, &out.join(name), &AtomicBool::new(false)).unwrap();
        }
    }

    /// KIT-4: a still of every template in the App style (light, calm), 2.5 s into 4 s, at
    /// 16:9 and 9:16. `KIT4_STILLS=<dir>` keeps them; with `KIT4_BEFORE=<dir>` each is compared
    /// with the one of the same name there and must be within the compositor's mean tolerance.
    /// `KIT4_ONLY=a,b` checks only those templates. `KIT4_VARS=<json file>` gives them other words
    /// (`{"title": {"title": "..."}}`; the Greek ones are `test/fixtures/greek-graphics.json`)
    /// and `KIT4_TYPE=bold` another type part. `KIT4_STYLE=Afterglow` draws them in that style,
    /// `KIT4_SET=dark` in that colour set, and `KIT4_CHAPTERS="Plan|Build|Show"` in a video with
    /// those chapters, a minute each, at second `KIT4_AT`.
    #[test]
    #[ignore]
    fn template_stills_real() {
        let out = PathBuf::from(std::env::var("KIT4_STILLS").expect("set KIT4_STILLS"));
        std::fs::create_dir_all(&out).unwrap();
        let before = std::env::var_os("KIT4_BEFORE").map(PathBuf::from);
        let only = std::env::var("KIT4_ONLY").ok();
        let cancel = AtomicBool::new(false);
        let root = tempfile::tempdir().unwrap();
        let mut style = crate::style::Style::default();
        if let Ok(name) = std::env::var("KIT4_TYPE") {
            crate::style::parts::type_part(&name).unwrap();
            style.parts.type_ = name;
        }
        if let Ok(name) = std::env::var("KIT4_STYLE") {
            style = crate::style::store::load(&name).unwrap();
        }
        let set = match std::env::var("KIT4_SET").as_deref() {
            Ok("dark") => crate::style::parts::ColorSet::Dark,
            _ => Default::default(),
        };
        let place = std::env::var("KIT4_CHAPTERS").ok().map(|names| {
            let chapters: Vec<_> = names
                .split('|')
                .enumerate()
                .map(|(i, name)| (i as u64 * 60_000_000, name.to_string()))
                .collect();
            let at = std::env::var("KIT4_AT").map_or(0, |s| s.parse::<u64>().unwrap());
            let length = chapters.len() as u64 * 60_000_000;
            super::super::place::at(&chapters, at * 1_000_000, length)
        });
        let words: serde_json::Map<String, serde_json::Value> = std::env::var_os("KIT4_VARS")
            .map(|file| serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap())
            .unwrap_or_default();
        let mut lines = Vec::new();
        let mut over = Vec::new();
        for template in super::super::templates::all() {
            if template.name == "blank"
                || only
                    .as_deref()
                    .is_some_and(|o| !o.split(',').any(|n| n == template.name))
            {
                continue;
            }
            let own = words
                .get(template.name)
                .and_then(|v| v.as_object().cloned())
                .unwrap_or_default();
            let asset = super::super::create(root.path(), template.name, None, &own).unwrap();
            let dir = super::super::folder(root.path(), &asset.id);
            // `GATE_LIVE=1` draws the file as it is on disk now, so a fix needs no new build.
            if std::env::var_os("GATE_LIVE").is_some() {
                let file = Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("graphics/templates")
                    .join(template.name)
                    .join("index.html");
                let html = std::fs::read(file).unwrap();
                super::super::write_file(&dir, "index.html", &html).unwrap();
            }
            let cache = super::super::cache_folder(root.path(), &asset.id);
            for (shape, (width, height)) in [("wide", (1920, 1080)), ("tall", (1080, 1920))] {
                let mut spec = spec(&dir, &cache, 4_000_000);
                spec.width = width;
                spec.height = height;
                spec.place = place.clone();
                spec.dress(&style, height > width, set);
                let name = format!("{}-{shape}.png", template.name);
                let png = match still(&spec, 2.5, &cancel) {
                    Ok(png) => png,
                    Err(e) => {
                        over.push(format!("{name}: {e}"));
                        continue;
                    }
                };
                std::fs::write(out.join(&name), &png).unwrap();
                let Some(before) = &before else { continue };
                let (Ok(a), Ok(b)) = (
                    image::open(before.join(&name)),
                    image::load_from_memory(&png),
                ) else {
                    over.push(format!("{name}: no still to compare"));
                    continue;
                };
                let (a, b) = (a.to_rgb8(), b.to_rgb8());
                if a.dimensions() != b.dimensions() {
                    over.push(format!("{name}: size changed"));
                    continue;
                }
                let total: u64 = a
                    .as_raw()
                    .iter()
                    .zip(b.as_raw())
                    .map(|(x, y)| x.abs_diff(*y) as u64)
                    .sum();
                let mean = total as f32 / a.as_raw().len() as f32;
                lines.push(format!("{name}: mean {mean:.2}"));
                if mean > crate::media::COMPOSITOR_MEAN_TOLERANCE {
                    over.push(format!("{name}: mean {mean:.2}"));
                }
            }
        }
        eprintln!("{}", lines.join("\n"));
        assert!(over.is_empty(), "{}", over.join("\n"));
    }

    /// FCL-11: the picture part with a depth map pushes its camera in 3D. Stills of a 4 s clip
    /// at 0.2, 2 and 3.8 s, flat and with depth, go to `DEPTH_STILLS=<dir>`; `DEPTH_PICTURE`
    /// is a picture and `DEPTH_MAP` its map (the `depth_probe` test makes one). The 3D stills
    /// must move from 2 s to the end, and the flat ones must not.
    #[test]
    #[ignore]
    fn depth_camera_real() {
        let out = PathBuf::from(std::env::var("DEPTH_STILLS").expect("set DEPTH_STILLS"));
        let picture =
            std::fs::read(std::env::var("DEPTH_PICTURE").expect("DEPTH_PICTURE")).unwrap();
        let map = std::fs::read(std::env::var("DEPTH_MAP").expect("DEPTH_MAP")).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        let cancel = AtomicBool::new(false);
        let root = tempfile::tempdir().unwrap();
        let style = crate::style::Style::default();
        let asset =
            super::super::create(root.path(), "picture", None, &Default::default()).unwrap();
        let dir = super::super::folder(root.path(), &asset.id);
        std::fs::write(dir.join("own-probe.jpg"), &picture).unwrap();
        std::fs::write(dir.join("own-probe.depth.png"), &map).unwrap();
        let times = [0.2, 2.0, 3.8];
        let mut moved = Vec::new();
        for depth in ["", "own-probe.depth.png"] {
            let mut source = super::super::read_source(&dir).unwrap();
            source
                .variables
                .insert("picture".into(), serde_json::json!("own-probe.jpg"));
            source
                .variables
                .insert("depth".into(), serde_json::json!(depth));
            source
                .variables
                .insert("caption".into(), serde_json::json!(""));
            super::super::write_source(&dir, &source).unwrap();
            let cache = root.path().join(format!("cache-{}", depth.len()));
            let mut spec = spec(&dir, &cache, 4_000_000);
            spec.dress(&style, false, Default::default());
            let stills = stills(&spec, &times, &cancel).unwrap();
            let kind = if depth.is_empty() { "flat" } else { "deep" };
            for (at, png) in times.iter().zip(&stills) {
                std::fs::write(out.join(format!("{kind}-{at}.png")), png).unwrap();
            }
            let (a, b) = (
                image::load_from_memory(&stills[1]).unwrap().to_rgb8(),
                image::load_from_memory(&stills[2]).unwrap().to_rgb8(),
            );
            let total: u64 = a
                .as_raw()
                .iter()
                .zip(b.as_raw())
                .map(|(x, y)| x.abs_diff(*y) as u64)
                .sum();
            moved.push(total as f32 / a.as_raw().len() as f32);
        }
        eprintln!(
            "mean change 2 s to the end: flat {:.2}, deep {:.2}",
            moved[0], moved[1]
        );
        assert!(moved[0] < 0.5, "the flat picture moved");
        assert!(moved[1] > 2.0, "the picture in 3D did not move");
    }

    /// Dogfood 19 Dec: Greek capitals under the templates' `lang="en"` kept their accents.
    #[test]
    fn a_graphic_in_greek_renders_as_a_greek_page() {
        let root = tempfile::tempdir().unwrap();
        let asset = super::super::create(root.path(), "blank", None, &Default::default()).unwrap();
        let dir = super::super::folder(root.path(), &asset.id);
        std::fs::write(dir.join("gsap.min.js"), "window.gsap = {};").unwrap();
        let spec = Spec::new(root.path(), &asset, (1920, 1080), 4_000_000);
        let staged = || {
            let stage = tempfile::tempdir().unwrap();
            stage_render(&spec, stage.path(), &AtomicBool::new(false)).unwrap();
            std::fs::read_to_string(stage.path().join(super::super::ENTRY)).unwrap()
        };
        let english = staged();
        assert!(!english.contains("lang=\"el\""));
        let before = spec.hash().unwrap();
        let entry = dir.join(super::super::ENTRY);
        let html = std::fs::read_to_string(&entry).unwrap();
        std::fs::write(&entry, html.replace("</body>", "<p>Τέλος</p></body>")).unwrap();
        let greek = staged();
        assert!(greek.contains("lang=\"el\"") && !greek.contains("lang=\"en\""));
        assert!(greek.contains("--type-text-weight: 401") || greek.contains("font-weight:401"));
        let kept = "<head><style>@font-face { font-weight: 400; }\n.a { font-weight: 700; } .b { font-weight: 650; }</style>";
        let out = greek_weights(kept);
        assert!(out.ends_with(
            "@font-face { font-weight: 400; }\n.a { font-weight: 701; } .b { font-weight: 650; }</style>"
        ));
        assert_ne!(spec.hash().unwrap(), before);
    }

    /// A template's ready Greek words don't make its English graphics Greek pages; asking for
    /// them does.
    #[test]
    fn only_a_template_asked_for_in_greek_is_a_greek_page() {
        let root = tempfile::tempdir().unwrap();
        let greek = |name: &str, variables: serde_json::Value| {
            let own = variables.as_object().unwrap();
            let asset = super::super::create(root.path(), name, None, own).unwrap();
            written_in_greek(&super::super::folder(root.path(), &asset.id))
        };
        for template in super::super::templates::all() {
            assert!(
                !greek(template.name, serde_json::json!({})),
                "{}",
                template.name
            );
        }
        assert!(greek("like", serde_json::json!({ "language": "el" })));
        assert!(greek("like", serde_json::json!({ "text": "Κάνε like" })));
    }

    /// KIT-1's acceptance: one hand-written graphic on roles and verbs takes another palette,
    /// colour set and motion pack with no edit to its files.
    #[test]
    fn a_graphic_on_the_contract_swaps_palette_and_motion_with_no_edit() {
        use crate::style::parts::ColorSet;
        let root = tempfile::tempdir().unwrap();
        let asset = super::super::create(root.path(), "blank", None, &Default::default()).unwrap();
        let dir = super::super::folder(root.path(), &asset.id);
        // GSAP is fetched once for real renders; a stand-in keeps this test offline.
        std::fs::write(dir.join("gsap.min.js"), "window.gsap = {};").unwrap();
        let source = super::super::read_source(&dir).unwrap();
        assert_eq!(source.manifest.verbs, ["enter", "exit", "reveal"]);
        assert_eq!(source.manifest.layouts, ["wide", "tall", "split"]);
        let html = std::fs::read_to_string(dir.join(super::super::ENTRY)).unwrap();
        let (colours, _) = super::super::gate::hard_coded(&html);
        assert!(colours.is_empty(), "no colour of its own: {colours:?}");
        let staged = |style: &crate::style::Style, set: ColorSet| {
            let mut s = Spec::new(root.path(), &asset, (1920, 1080), 4_000_000);
            s.dress(style, false, set);
            let stage = tempfile::tempdir().unwrap();
            stage_render(&s, stage.path(), &AtomicBool::new(false)).unwrap();
            assert!(stage.path().join("motion.js").is_file());
            std::fs::read_to_string(stage.path().join(super::super::ENTRY)).unwrap()
        };
        let app = crate::style::Style::default();
        let paper = crate::style::store::load(crate::style::WORKBENCH).unwrap();
        let snappy = app
            .patched(&serde_json::json!({ "parts": { "motion": "snappy" } }))
            .unwrap();
        let a = staged(&app, ColorSet::Light);
        assert!(a.contains("--color-ground: #FFFFFF;") && a.contains("\"ease\":\"expo.out\""));
        let b = staged(&paper, ColorSet::Light);
        assert!(
            b.contains(&format!(
                "--color-ground: {};",
                paper.roles(ColorSet::Light).ground
            )) && b.contains("--type-font-title: \"Inter Display\"")
        );
        let c = staged(&app, ColorSet::Dark);
        assert!(c.contains("--color-ground: #111114;"));
        let d = staged(&snappy, ColorSet::Light);
        assert!(d.contains("--color-ground: #FFFFFF;") && d.contains("\"ease\":\"back.out(1.6)\""));
        // The motion numbers come before the graphic's scripts run.
        assert!(d.find("__aeroMotion =").unwrap() < d.find("src=\"motion.js\"").unwrap());
        // The graphic itself never changed.
        assert_eq!(
            std::fs::read_to_string(dir.join(super::super::ENTRY)).unwrap(),
            html
        );
    }

    /// A newer render landing mid-export removes the one it replaces from the cache; the
    /// export's pinned copy plays on, and goes when the export is done.
    #[test]
    fn a_pinned_render_outlives_the_one_that_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        let spec = spec(dir.path(), &cache, 4_000_000);
        let old = spec.file_name("old");
        std::fs::write(cache.join(&old), b"old render").unwrap();
        let pinned = pin(vec![(spec.clone(), cache.join(&old))]).unwrap();
        let held = pinned.renders[&spec].clone();

        let new = spec.file_name("new");
        std::fs::write(cache.join(&new), b"new render").unwrap();
        remove_superseded(&spec, &new);
        assert!(!cache.join(&old).exists());
        assert_eq!(std::fs::read(&held).unwrap(), b"old render");
        // The pin folder is not taken for a render.
        assert_eq!(latest(&spec).unwrap().0, cache.join(&new));

        drop(pinned);
        assert!(!held.exists());
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 1);
    }

    #[test]
    fn renders_made_ahead_for_an_export_wait_behind_the_previews() {
        let dir = tempfile::tempdir().unwrap();
        let job = |hash: &str, export, urgent| Job {
            spec: spec(dir.path(), dir.path(), 4_000_000),
            hash: hash.into(),
            export,
            urgent,
        };
        let mut waiting = VecDeque::new();
        place(&mut waiting, job("export-a", true, false));
        place(&mut waiting, job("preview-a", false, false));
        place(&mut waiting, job("export-b", true, false));
        place(&mut waiting, job("preview-b", false, false));
        let order: Vec<&str> = waiting.iter().map(|j| j.hash.as_str()).collect();
        assert_eq!(order, ["preview-a", "preview-b", "export-a", "export-b"]);
        // What the preview shows now, or was just added, goes before the rest (UI-26).
        place(&mut waiting, job("now-a", false, true));
        place(&mut waiting, job("now-b", false, true));
        let order: Vec<&str> = waiting.iter().map(|j| j.hash.as_str()).collect();
        assert_eq!(order[..3], ["now-a", "now-b", "preview-a"]);
    }

    #[test]
    fn a_render_made_since_it_was_asked_for_leaves_the_list() {
        let dir = tempfile::tempdir().unwrap();
        let job = |hash: &str| Job {
            spec: spec(dir.path(), dir.path(), 4_000_000),
            hash: hash.into(),
            export: true,
            urgent: false,
        };
        let made = job("aa");
        std::fs::write(dir.path().join(made.spec.file_name("aa")), b"made").unwrap();
        let mut queue = Queue::default();
        queue.lines[1].done = 3;
        place(&mut queue.waiting, made);
        // The list is told of the drop, or it shows "graphic 1 of 1, 0%" until something else
        // changes (26 Dec).
        let (next, dropped) = queue.take_next();
        assert!(next.is_none() && dropped);
        assert_eq!(queue.lines[1].done, 0);
        // One not made yet is taken, and nothing needs telling.
        place(&mut queue.waiting, job("bb"));
        let (next, dropped) = queue.take_next();
        assert_eq!(next.unwrap().hash, "bb");
        assert!(!dropped);
    }

    #[test]
    fn background_renders_pause_stop_and_start_again_from_the_list() {
        use crate::jobs::{Ask, JobView, State, EXPORT_GRAPHICS_ID};
        let dir = tempfile::tempdir().unwrap();
        let line =
            || -> Option<JobView> { jobs().into_iter().find(|j| j.id == EXPORT_GRAPHICS_ID) };
        let waiting = || {
            let queue = renderer().queue.lock().unwrap();
            queue
                .waiting
                .iter()
                .filter(|j| j.spec.cache == dir.path())
                .count()
        };
        // Paused first, so nothing here is ever rendered.
        ask(true, Ask::Pause);
        let one = spec(dir.path(), dir.path(), 4_000_000);
        let two = spec(dir.path(), dir.path(), 5_000_000);
        enqueue(&one, "aa", Want::Export);
        enqueue(&two, "bb", Want::Export);
        let seen = line().unwrap();
        assert_eq!(seen.state, State::Paused);
        assert_eq!(seen.title, "Graphics to draw for the export: 2");
        assert!(seen.can_pause);
        // Stopped: gone from the line, and an edit's own asking doesn't bring them back.
        ask(true, Ask::Cancel);
        ask(true, Ask::Pause);
        assert_eq!(waiting(), 0);
        enqueue(&one, "aa", Want::Export);
        assert_eq!(waiting(), 0);
        let seen = line().unwrap();
        assert_eq!((seen.state, seen.can_retry), (State::Stopped, true));
        assert_eq!(seen.title, "2 graphics for the export not drawn");
        // Until the user says so.
        ask(true, Ask::Again);
        enqueue(&one, "aa", Want::Export);
        assert_eq!(waiting(), 1);
        ask(true, Ask::Cancel);
        ask(true, Ask::Dismiss);
        assert!(line().is_none());
        ask(true, Ask::Again);
    }

    #[test]
    fn a_newer_request_replaces_only_the_same_output() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        let video = spec(dir.path(), &cache, 4_000_000);
        // The same graphic and output, newer source: the waiting one is pointless.
        assert!(video.supersedes(&spec(dir.path(), &cache, 4_000_000)));
        // The same graphic and canvas at another length (the video and a short) both render.
        assert!(!video.supersedes(&spec(dir.path(), &cache, 6_000_000)));
        let mut other_canvas = spec(dir.path(), &cache, 4_000_000);
        other_canvas.width = 1080;
        other_canvas.height = 1920;
        assert!(!video.supersedes(&other_canvas));
        // A split graphic at a new size is the split moved: the older size is dropped.
        let split = |height| Spec {
            width: 1080,
            height,
            mode: "split",
            ..spec(dir.path(), &cache, 4_000_000)
        };
        assert!(split(1248).supersedes(&split(1152)));
        assert!(!split(1248).supersedes(&other_canvas));
        let mut eased = spec(dir.path(), &cache, 4_000_000);
        eased.entrance = super::super::Entrance::Ease;
        assert!(!video.supersedes(&eased));
        let mut other_graphic = spec(dir.path(), &cache, 4_000_000);
        other_graphic.asset_id = "g2".into();
        assert!(!video.supersedes(&other_graphic));
    }

    #[test]
    fn the_name_changes_with_the_style() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("index.html"),
            "<div data-composition-id=\"g\">",
        )
        .unwrap();
        std::fs::write(dir.path().join("graphic.json"), "{\"name\":\"T\"}").unwrap();
        let mut a = spec(dir.path(), &dir.path().join("cache"), 4_000_000);
        use crate::style::parts::ColorSet;
        let light = a.hash().unwrap();
        let paper = crate::style::store::load(crate::style::WORKBENCH).unwrap();
        a.dress(&paper, false, ColorSet::Light);
        let papered = a.hash().unwrap();
        assert_ne!(papered, light);
        let mut changed = paper.clone();
        changed.parts.motion = "snappy".into();
        a.dress(&changed, false, ColorSet::Light);
        assert_ne!(
            a.hash().unwrap(),
            papered,
            "another motion pack renders again"
        );
        a.dress(&paper, false, ColorSet::Dark);
        assert_ne!(a.hash().unwrap(), papered, "the dark set renders again");
        // On a tall canvas the look is scaled.
        a.dress(&paper, true, ColorSet::Light);
        assert_ne!(a.hash().unwrap(), papered);
        // The graphic's own style wins over the project's.
        std::fs::write(
            dir.path().join("graphic.json"),
            "{\"name\":\"T\",\"style\":\"App\"}",
        )
        .unwrap();
        a.dress(&paper, false, ColorSet::Light);
        assert_eq!(a.style_name, "App");
    }

    #[test]
    fn every_view_of_the_edit_asks_for_one_render() {
        // A short's storyboard tile (176 x 312) used to render at 1082 x 1920 and its export
        // at 1080 x 1920: the same graphic twice.
        let short = Some((1080, 1920));
        for view in [
            (176, 312),
            (176, 313),
            (607, 1080),
            (1080, 1920),
            (2160, 3840),
        ] {
            assert_eq!(
                render_size_of(shared_canvas(short, view)),
                (1080, 1920),
                "{view:?}"
            );
        }
        // A view of another shape keeps its own.
        assert_eq!(shared_canvas(short, (1920, 1080)), (1920, 1080));
        assert_eq!(shared_canvas(None, (176, 312)), (176, 312));
    }

    fn render_size_of(canvas: (u32, u32)) -> (u32, u32) {
        render_size(canvas.0, canvas.1)
    }

    #[test]
    fn render_sizes_keep_the_canvas_shape() {
        assert_eq!(render_size(1280, 720), (1920, 1080));
        assert_eq!(render_size(3840, 2160), (1920, 1080));
        assert_eq!(render_size(540, 960), (1080, 1920));
        assert_eq!(render_size(1080, 1080), (1920, 1920));
    }

    #[test]
    fn the_name_changes_with_the_source_length_and_canvas() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("index.html"),
            "<div data-composition-id=\"g\">",
        )
        .unwrap();
        std::fs::write(dir.path().join("graphic.json"), "{\"name\":\"T\"}").unwrap();
        let cache = dir.path().join("cache");
        let a = spec(dir.path(), &cache, 4_000_000);
        let first = a.hash().unwrap();
        assert_eq!(
            a.hash().unwrap(),
            first,
            "the same source names the same render"
        );
        let longer = spec(dir.path(), &cache, 5_000_000);
        assert_ne!(longer.hash().unwrap(), first);
        let mut portrait = a.clone();
        (portrait.width, portrait.height) = (1080, 1920);
        assert_ne!(portrait.hash().unwrap(), first);
        std::fs::write(
            dir.path().join("graphic.json"),
            "{\"name\":\"T\",\"variables\":{\"title\":\"B\"}}",
        )
        .unwrap();
        assert_ne!(a.hash().unwrap(), first);
        assert!(a.file_name(&first).starts_with("1920x1080-4000-30-cut-"));
        // An ease over the camera is a render of its own, beside the cut one.
        let mut eased = a.clone();
        eased.entrance = super::super::Entrance::Ease;
        assert_ne!(eased.hash().unwrap(), a.hash().unwrap());
        assert!(eased.file_name("h").starts_with("1920x1080-4000-30-ease-"));
    }

    #[test]
    fn an_older_render_for_the_canvas_stands_in() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join("1920x1080-3500-30-aaaa.webm"), b"x").unwrap();
        std::fs::write(cache.join("1080x1920-3500-30-bbbb.webm"), b"x").unwrap();
        let found = latest(&spec(dir.path(), &cache, 4_000_000)).unwrap();
        assert!(found.0.ends_with("1920x1080-3500-30-aaaa.webm"));
        assert_eq!(found.1, 3_500_000);
    }

    fn graphic_folder(root: &Path, id: &str) -> PathBuf {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<div data-composition-id=\"g\">").unwrap();
        std::fs::write(dir.join("graphic.json"), "{\"name\":\"T\"}").unwrap();
        dir
    }

    #[test]
    fn the_same_template_twice_renders_into_both_caches() {
        let root = tempfile::tempdir().unwrap();
        let a = spec(
            &graphic_folder(root.path(), "g1"),
            &root.path().join("cache1"),
            4_000_000,
        );
        let mut b = spec(
            &graphic_folder(root.path(), "g2"),
            &root.path().join("cache2"),
            4_000_000,
        );
        b.asset_id = "g2".into();
        let todo = missing(&named(&[a.clone(), b.clone(), a.clone()]).unwrap());
        assert_eq!(todo.len(), 2, "each graphic needs its own render");
        assert_eq!(
            todo[0].1, todo[1].1,
            "the same source names the same render"
        );
        // The second copies the first's render.
        let made = a.cache.join(&todo[0].1);
        std::fs::create_dir_all(&a.cache).unwrap();
        std::fs::write(&made, b"webm").unwrap();
        copy_render(&made, &b, &todo[1].1).unwrap();
        assert!(missing(&named(&[a, b]).unwrap()).is_empty());
    }

    #[test]
    fn the_worker_is_not_asked_for_a_render_graphic_render_is_making() {
        let root = tempfile::tempdir().unwrap();
        let mut a = spec(
            &graphic_folder(root.path(), "claimed"),
            &root.path().join("cache"),
            4_000_000,
        );
        a.asset_id = "claimed".into();
        let hash = a.hash().unwrap();
        let target = a.cache.join(a.file_name(&hash));
        let queued = || {
            renderer()
                .queue
                .lock()
                .unwrap()
                .waiting
                .iter()
                .any(|j| j.spec.asset_id == "claimed")
        };
        let held = claim(&a.file_name(&hash), &target, &AtomicBool::new(false));
        enqueue(&a, &hash, Want::Soon);
        assert!(
            !queued(),
            "the preview's ask waits for graphic_render's render"
        );
        drop(held);
        assert!(!renderer().queue.lock().unwrap().elsewhere.contains(&target));
    }

    #[test]
    fn a_render_keeps_the_other_lengths_on_its_canvas() {
        let dir = tempfile::tempdir().unwrap();
        let cache = dir.path().join("cache");
        std::fs::create_dir_all(&cache).unwrap();
        for name in [
            "1920x1080-4000-30-cut-aaaa.webm",
            "1920x1080-8000-30-cut-old0.webm",
            "1920x1080-8000-30-cut-new0.webm",
            "1920x1080-8000-30-ease-eeee.webm",
            "1080x1920-8000-30-cut-cccc.webm",
        ] {
            std::fs::write(cache.join(name), b"x").unwrap();
        }
        remove_superseded(
            &spec(dir.path(), &cache, 8_000_000),
            "1920x1080-8000-30-cut-new0.webm",
        );
        let mut left: Vec<String> = std::fs::read_dir(&cache)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "1080x1920-8000-30-cut-cccc.webm",
                "1920x1080-4000-30-cut-aaaa.webm",
                "1920x1080-8000-30-cut-new0.webm",
                "1920x1080-8000-30-ease-eeee.webm",
            ],
            "only the older render of the same length and entrance goes"
        );
    }

    /// FCL-16: a drawn recreation in a picture part carries its label in the frame. Real
    /// render: `AEROEDITS_GRAPHICS_RUNTIME=<installed runtime> cargo test --lib
    /// a_recreation_is_labelled_in_its_frame_real -- --ignored --nocapture` (`GATE_SHEETS=<dir>`
    /// keeps the two stills).
    #[test]
    #[ignore]
    fn a_recreation_is_labelled_in_its_frame_real() {
        let root = tempfile::tempdir().unwrap();
        let file = "images/drawn-a-portrait.png";
        let still = |mark: &str| {
            let variables = serde_json::json!({
                "label": "Ada Lovelace", "caption": "A portrait, drawn for this video",
                "picture": file, "mark": mark
            });
            let asset =
                super::super::create(root.path(), "picture", None, variables.as_object().unwrap())
                    .unwrap();
            let dir = super::super::folder(root.path(), &asset.id);
            let portrait = image::RgbImage::from_fn(900, 1100, |x, y| {
                let d = ((x as f64 - 450.0).powi(2) + (y as f64 - 420.0).powi(2)).sqrt();
                image::Rgb(if d < 240.0 {
                    [196, 160, 132]
                } else {
                    [70, 84, 104]
                })
            });
            let mut png = Vec::new();
            image::DynamicImage::ImageRgb8(portrait)
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .unwrap();
            super::super::write_file(&dir, file, &png).unwrap();
            let spec = Spec::new(root.path(), &asset, (1920, 1080), 4_000_000);
            stills(&spec, &[3.0], &AtomicBool::new(false))
                .unwrap()
                .remove(0)
        };
        let labelled = still("Recreation");
        let plain = still("");
        if let Some(keep) = std::env::var_os("GATE_SHEETS") {
            std::fs::create_dir_all(&keep).unwrap();
            std::fs::write(Path::new(&keep).join("recreation.png"), &labelled).unwrap();
            std::fs::write(Path::new(&keep).join("recreation-none.png"), &plain).unwrap();
        }
        let a = image::load_from_memory(&labelled).unwrap().to_rgb8();
        let b = image::load_from_memory(&plain).unwrap().to_rgb8();
        // The label is the only difference, and it sits in the picture's top left corner:
        // the left half, the top half.
        let (w, h) = a.dimensions();
        let mut inside = 0;
        let mut outside = 0;
        for (x, y, p) in a.enumerate_pixels() {
            let q = b.get_pixel(x, y);
            if p.0.iter().zip(q.0).any(|(u, v)| u.abs_diff(v) > 24) {
                if x < w / 2 && y < h / 2 {
                    inside += 1;
                } else {
                    outside += 1;
                }
            }
        }
        assert!(inside > 400, "the label drew {inside} pixels");
        assert_eq!(outside, 0, "only the label changes");
    }

    /// A real render through the installed runtime: `AEROEDITS_GRAPHICS_RUNTIME=<installed
    /// runtime> cargo test --lib graphics_render_real -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn graphics_render_real() {
        let root = tempfile::tempdir().unwrap();
        let variables = serde_json::json!({"title": "Rendered by AeroEdits"});
        let asset =
            super::super::create(root.path(), "title", None, variables.as_object().unwrap())
                .unwrap();
        let cancel = AtomicBool::new(false);
        // The draft for two canvases, then a 4K export's final render: the 1080p layout at
        // twice the density, 60 frames a second.
        // Easing in, so the first frame is see-through (a cut shows the card at once).
        let draft = |canvas| Spec {
            entrance: super::super::Entrance::Ease,
            ..Spec::new(root.path(), &asset, canvas, 3_000_000)
        };
        let final_4k = Spec {
            density: 2,
            fps: 60,
            ..draft((1920, 1080))
        };
        for spec in [draft((1280, 720)), draft((540, 960)), final_4k] {
            let canvas = (spec.width * spec.density, spec.height * spec.density);
            let started = std::time::Instant::now();
            ensure(std::slice::from_ref(&spec), &cancel, &mut |f, label, _| {
                eprintln!("{label}: {:.0}%", f * 100.0)
            })
            .unwrap();
            eprintln!(
                "{canvas:?} rendered in {:.1} s",
                started.elapsed().as_secs_f64()
            );
            let Lookup::Ready(path) = lookup(&spec) else {
                panic!("no render for {canvas:?}");
            };
            let probe = crate::media::ffmpeg::probe_video(&path).unwrap();
            assert_eq!((probe.width, probe.height), canvas);
            eprintln!("{canvas:?} at {} fps: {}", spec.fps, path.display());
            if let Some(out) = std::env::var_os("AEROEDITS_GRAPHICS_OUT") {
                let out = Path::new(&out).join(path.file_name().unwrap());
                std::fs::copy(&path, out).unwrap();
            }
            let frame = crate::media::ffmpeg::decode_bgra_limited(
                &path,
                1_500_000,
                crate::media::ffmpeg::DecodeLimit::NONE,
            )
            .unwrap();
            // The card covers the frame mid-way: opaque in the middle.
            let mid = ((frame.height / 2 * frame.stride) + frame.width / 2 * 4) as usize;
            assert!(frame.data[mid + 3] > 240, "alpha {}", frame.data[mid + 3]);
            let first = crate::media::ffmpeg::decode_bgra_limited(
                &path,
                0,
                crate::media::ffmpeg::DecodeLimit::NONE,
            )
            .unwrap();
            assert!(
                first.data[mid + 3] < 40,
                "the first frame should be see-through"
            );
        }
    }

    #[test]
    fn progress_noise_is_stripped_from_errors() {
        assert_eq!(strip_ansi("\u{1b}[31mBad\u{1b}[0m thing"), "Bad thing");
    }

    /// A graphic that loads `motion.js` is linted as it renders: a copy with `motion.js`
    /// beside it, so HyperFrames sees the `window.__timelines` registration. The source is
    /// left alone, and one without `motion.js` (or with its own) is linted in place.
    #[test]
    fn lint_sees_motion_js_as_the_render_does() {
        use crate::style::parts::MOTION_FILE;
        let root = tempfile::tempdir().unwrap();
        let work = tempfile::tempdir().unwrap();
        let asset =
            super::super::create(root.path(), "key-point", None, &Default::default()).unwrap();
        let dir = super::super::folder(root.path(), &asset.id);
        assert!(!dir.join(MOTION_FILE).exists());
        let linted = lint_folder(&dir, work.path()).unwrap();
        assert_ne!(linted, dir);
        assert_eq!(linted.file_name(), dir.file_name());
        let motion = std::fs::read_to_string(linted.join(MOTION_FILE)).unwrap();
        assert!(motion.contains("window.__timelines = window.__timelines || {}"));
        assert!(linted.join(super::super::ENTRY).is_file());
        assert!(!dir.join(MOTION_FILE).exists(), "the source is not changed");

        // Its own motion.js is linted as it is.
        std::fs::write(dir.join(MOTION_FILE), "// own").unwrap();
        assert_eq!(lint_folder(&dir, work.path()).unwrap(), dir);
        // A page that does not load motion.js needs nothing beside it.
        let plain = tempfile::tempdir().unwrap();
        std::fs::write(plain.path().join(super::super::ENTRY), "<html></html>").unwrap();
        assert_eq!(
            lint_folder(plain.path(), work.path()).unwrap(),
            plain.path()
        );
    }

    /// Every built-in template passes HyperFrames' lint as `graphic_write_file` and
    /// `graphic_render` run it. Needs `AEROEDITS_GRAPHICS_RUNTIME`.
    #[test]
    #[ignore]
    fn templates_lint_clean_real() {
        let root = tempfile::tempdir().unwrap();
        let mut failed = Vec::new();
        for template in super::super::templates::all() {
            let asset = super::super::create(root.path(), template.name, None, &Default::default())
                .unwrap();
            let out = lint(&super::super::folder(root.path(), &asset.id)).unwrap();
            eprintln!("{}: {}", template.name, out.lines().last().unwrap_or(""));
            if !out.contains("0 error") {
                failed.push(format!("{}: {out}", template.name));
            }
        }
        assert!(failed.is_empty(), "{}", failed.join("\n\n"));
    }
}
