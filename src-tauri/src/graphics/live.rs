//! A graphic plays the moment it is added (GFX-13): its own page over the preview, until its
//! video is drawn. Only the preview shows it; stills, storyboards and exports never do.
//!
//! An agent can write any code in a graphic, so the page gets nothing but itself: a sandboxed
//! frame of no origin, files from its own folder only ([`answer`]), no network ([`POLICY`]).

use super::render::{self, Lookup, Quality, Spec};
use super::runtime;
use crate::project::revision::EditDocument;
use crate::sequence::Clip;
use crate::tied::Tied;
use serde::Serialize;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;

/// The address scheme the pages are served under.
pub const SCHEME: &str = "aerolive";
const SCRIPT: &str = include_str!("live.js");
const SCRIPT_FILE: &str = "aeroedits-live.js";
const FONTS_FILE: &str = "aeroedits-live-fonts.css";

/// A graphic clip whose video is not drawn yet and whose page can stand in for it.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Waiting {
    pub clip_id: String,
    pub start_us: u64,
    pub end_us: u64,
    /// Changes with anything that changes how it looks, so an open page is opened again.
    pub version: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub token: String,
    pub url: String,
    /// The page's own size, scaled to the canvas on screen.
    pub width: u32,
    pub height: u32,
}

/// The folder of every open page, by its token.
static OPEN: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);
/// The clip whose page is on screen now: the preview leaves its place empty.
static SHOWN: Mutex<Option<String>> = Mutex::new(None);

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Every graphic of `document` waiting for its video that its page can stand in for: on the
/// whole canvas, with no picture above it. (A camera over the graphic would be covered.)
pub fn waiting(root: &Path, document: &EditDocument) -> Vec<Waiting> {
    if document.short_layout.is_some() {
        return Vec::new();
    }
    warm(document);
    let full_camera = super::full_camera_ranges(document);
    let mut out: Vec<Waiting> = plain_graphics(document)
        .into_iter()
        .filter_map(|clip| {
            let spec = spec_of(root, document, clip, &full_camera)?;
            let version = render::missing_name(&spec)?;
            // One that did not draw says so in its place.
            if render::state_of(&spec.asset_id).state == "failed" {
                return None;
            }
            Some(Waiting {
                clip_id: clip.id.clone(),
                start_us: clip.start_us,
                end_us: clip.end_us(),
                version,
            })
        })
        .collect();
    out.sort_by_key(|w| w.start_us);
    out
}

/// The graphic clips that play plainly on top: nothing above them, their own speed and fit,
/// no dim or blur of their own.
fn plain_graphics(document: &EditDocument) -> Vec<&Clip> {
    let tracks: Vec<_> = document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .collect();
    let mut out = Vec::new();
    for (i, track) in tracks.iter().enumerate() {
        for clip in &track.clips {
            let graphic = document.asset(&clip.asset).is_some_and(|a| a.is_graphic());
            let covered = tracks[i + 1..].iter().any(|above| {
                above
                    .clips
                    .iter()
                    .any(|c| c.start_us < clip.end_us() && clip.start_us < c.end_us())
            });
            let effect = document
                .effects
                .iter()
                .any(|e| e.graphic.as_deref() == Some(clip.id.as_str()));
            if graphic && !covered && !effect && clip.speed == 1.0 && clip.fit == Default::default()
            {
                out.push(clip);
            }
        }
    }
    out
}

fn spec_of(
    root: &Path,
    document: &EditDocument,
    clip: &Clip,
    full_camera: &[(u64, u64)],
) -> Option<Spec> {
    let asset = document.asset(&clip.asset)?;
    let canvas = document.layout.preview_dimensions().ok()?;
    Some(Spec::for_clip(
        root,
        document,
        asset,
        clip,
        canvas,
        full_camera,
        Quality::Draft,
    ))
}

/// Opens the page of `clip_id`'s graphic, closing any other.
pub fn open(root: &Path, document: &EditDocument, clip_id: &str) -> Result<Page, String> {
    let clip = plain_graphics(document)
        .into_iter()
        .find(|c| c.id == clip_id)
        .ok_or("That graphic has no live page")?;
    let spec = spec_of(root, document, clip, &super::full_camera_ranges(document))
        .ok_or("That graphic has no live page")?;
    close();
    let token = uuid::Uuid::new_v4().simple().to_string();
    let dir = runtime::runtime_dir()
        .join("work")
        .join(format!("live-{}-{token}", std::process::id()));
    let staged = stage(&spec, &dir);
    if let Err(e) = staged {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    // Windows serves a scheme as a host of its own; elsewhere it is an address like any other.
    let base = if cfg!(windows) {
        format!("http://{SCHEME}.localhost")
    } else {
        format!("{SCHEME}://localhost")
    };
    let page = Page {
        url: format!("{base}/{token}/{}", super::ENTRY),
        token: token.clone(),
        width: spec.width,
        height: spec.height,
    };
    locked(&OPEN)
        .get_or_insert_with(Default::default)
        .insert(token, dir);
    Ok(page)
}

fn stage(spec: &Spec, dir: &Path) -> Result<(), String> {
    let values = render::stage_render(spec, dir, &AtomicBool::new(false))?.0;
    let entry = dir.join(super::ENTRY);
    let html = std::fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    let html = super::with_defaults(&html, &values)?;
    let html = as_drawn(&html);
    std::fs::write(dir.join(FONTS_FILE), fonts_for(&html)?).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(SCRIPT_FILE), SCRIPT).map_err(|e| e.to_string())?;
    let head = html
        .find("<head")
        .and_then(|i| Some(i + html[i..].find('>')? + 1));
    let at = head.ok_or("Its page has no head")?;
    let mut page = html;
    page.insert_str(
        at,
        &format!(
            "<link rel=\"stylesheet\" href=\"{FONTS_FILE}\"><script src=\"{SCRIPT_FILE}\"></script>"
        ),
    );
    std::fs::write(&entry, page).map_err(|e| e.to_string())
}

/// The font names `text` (a page or its CSS) asks for, each declaration once: `font-family` and
/// the look's own font tokens.
fn font_names(text: &str) -> Vec<String> {
    let mut out: Vec<String> = text
        .split([';', '{', '}', '<', '>'])
        .filter_map(|part| part.split_once(':'))
        .filter_map(|(name, value)| {
            let name = name.split_whitespace().last()?;
            let named = name == "font-family" || (name.starts_with("--") && name.contains("font"));
            // A token's own value names the fonts; a page that only points at it adds nothing.
            (named && !value.trim_start().starts_with("var("))
                .then(|| value.split_whitespace().collect::<Vec<_>>().join(" "))
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Every letter a page may show: Latin with its accents, Greek, and the marks around them,
/// with whatever else `text` holds. The renderer keeps only the letters it finds in a page.
fn letters(text: &str) -> String {
    const SIGNS: &str = "€£™←↑→↓✓✗";
    let common = |c: char| {
        matches!(c, ' '..='~' | '\u{a1}'..='\u{17f}' | '\u{384}'..='\u{3ce}' | '\u{2010}'..='\u{2026}')
            || SIGNS.contains(c)
    };
    let rest: std::collections::BTreeSet<char> = text
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_control() && !common(*c))
        .collect();
    ('!'..='✗')
        .filter(|c| common(*c) && !matches!(c, '<' | '>' | '&'))
        .chain(rest)
        .collect()
}

/// Has the fonts of `document`'s own look ready before the first graphic is added.
fn warm(document: &EditDocument) {
    static WARMED: Mutex<Option<Vec<String>>> = Mutex::new(None);
    let kit = crate::style::of(document).kit();
    let look = super::look::Look::default().css(&kit, document.color_set, &Default::default());
    let names = font_names(&look);
    {
        let mut warmed = locked(&WARMED);
        if warmed.as_ref() == Some(&names) || runtime::paths().is_err() {
            return;
        }
        *warmed = Some(names);
    }
    let _ = std::thread::Builder::new()
        .name("graphic-fonts".into())
        .spawn(move || {
            let _ = fonts_for(&as_drawn(&look));
        });
}

/// The renderer finds Inter for the system's own font.
fn as_drawn(css: &str) -> String {
    css.replace(": -apple-system,", ": Inter, -apple-system,")
}

/// The fonts the renderer would give `html`, as CSS. Its own code finds them in a few seconds,
/// so they are found once for the names a look uses, for every letter, and kept.
fn fonts_for(html: &str) -> Result<String, String> {
    use std::hash::{Hash, Hasher};
    static FINDING: Mutex<()> = Mutex::new(());
    let paths = runtime::paths()?;
    let names = font_names(html);
    let letters = letters(html);
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (&names, &letters, paths.cli.to_string_lossy()).hash(&mut hasher);
    let kept = paths.cache.join("live-fonts");
    let file = kept.join(format!("{:016x}.css", hasher.finish()));
    // One at a time: a page asking while the same fonts are being found waits for them.
    let _finding = locked(&FINDING);
    if let Ok(css) = std::fs::read_to_string(&file) {
        return Ok(css);
    }
    let rules: String = names
        .iter()
        .enumerate()
        .map(|(i, value)| format!(".f{i}{{font-family:{value};}}"))
        .collect();
    let html = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><style>{rules}</style></head><body><p class=\"f0\">{letters}</p></body></html>"
    );
    let module = paths
        .cli
        .parent()
        .and_then(Path::parent)
        .ok_or("No renderer")?
        .join("dist")
        .join("fontLocalizeCli.js");
    let mut command = Command::new(&paths.node);
    command
        .args(["--input-type=module", "-e"])
        .arg("import { pathToFileURL } from 'node:url'; await (await import(pathToFileURL(process.argv[1]))).main();")
        .arg(&module)
        .env("HYPERFRAMES_NO_TELEMETRY", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    runtime::hide_window(&mut command);
    let mut child = command.spawn_tied().map_err(|e| e.to_string())?;
    let mut input = child.stdin.take().ok_or("No way in to the renderer")?;
    let sent = html;
    let writer = std::thread::spawn(move || input.write_all(sent.as_bytes()));
    let output = child.wait_with_output().map_err(|e| e.to_string())?;
    let _ = writer.join();
    let whole = String::from_utf8_lossy(&output.stdout);
    let css = whole
        .split_once("<style data-hyperframes-deterministic-fonts")
        .and_then(|(_, rest)| rest.split_once('>'))
        .and_then(|(_, rest)| rest.split_once("</style>"))
        .map(|(css, _)| css)
        .unwrap_or_default();
    if !output.status.success() {
        return Err("The renderer's fonts could not be read".into());
    }
    let css = format!("html,body,*{{text-rendering:geometricPrecision}}\n{css}");
    let _ = std::fs::create_dir_all(&kept);
    let _ = std::fs::write(&file, &css);
    Ok(css)
}

/// Says whether `clip_id`'s page is on screen, so the preview draws nothing in its place.
pub fn show(clip_id: Option<String>) {
    let mut shown = locked(&SHOWN);
    if *shown != clip_id {
        *shown = clip_id;
        drop(shown);
        render::look_again();
    }
}

pub fn is_shown(clip_id: &str) -> bool {
    locked(&SHOWN).as_deref() == Some(clip_id)
}

/// Closes every page and removes its files.
pub fn close() {
    show(None);
    let dirs = locked(&OPEN).take().unwrap_or_default();
    for dir in dirs.into_values() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// What a page may load and reach: files of its own folder, nothing else.
fn policy() -> String {
    let own = if cfg!(windows) {
        format!("http://{SCHEME}.localhost")
    } else {
        format!("{SCHEME}:")
    };
    format!(
        "default-src 'none'; script-src 'unsafe-inline' 'unsafe-eval' {own}; \
         style-src 'unsafe-inline' {own}; img-src {own} data: blob:; font-src {own} data:; \
         media-src {own} data: blob:; connect-src 'none'; form-action 'none'; \
         base-uri 'none'; frame-src 'none'; worker-src 'none'; object-src 'none'; \
         webrtc 'block'; sandbox allow-scripts"
    )
}

/// The answer to a page asking for `path` (`/<token>/<file>`): its headers and bytes, or
/// `None` for anything outside an open page's folder.
pub fn answer(path: &str) -> Option<(Vec<(&'static str, String)>, Vec<u8>)> {
    let path = percent_decode(path)?;
    let (token, file) = path.trim_start_matches('/').split_once('/')?;
    let dir = locked(&OPEN).as_ref()?.get(token)?.canonicalize().ok()?;
    let file = dir.join(file).canonicalize().ok()?;
    if !file.starts_with(&dir) || !file.is_file() {
        return None;
    }
    let kind = match file
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    };
    let bytes = std::fs::read(&file).ok()?;
    let headers = vec![
        ("Content-Type", kind.to_string()),
        ("Content-Security-Policy", policy()),
        // The page has no origin, so its own fonts and modules count as another's.
        ("Access-Control-Allow-Origin", "*".to_string()),
        ("X-Content-Type-Options", "nosniff".to_string()),
        ("Referrer-Policy", "no-referrer".to_string()),
        ("Cache-Control", "no-store".to_string()),
    ];
    Some((headers, bytes))
}

fn percent_decode(path: &str) -> Option<String> {
    let mut out = Vec::with_capacity(path.len());
    let mut bytes = path.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let hex = [bytes.next()?, bytes.next()?];
            out.push(u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?);
        } else {
            out.push(b);
        }
    }
    String::from_utf8(out).ok()
}

/// Whether the preview leaves `clip_id`'s place empty for its page: only while its video is
/// not ready.
pub fn stands_in(clip_id: &str, found: &Lookup) -> bool {
    !matches!(found, Lookup::Ready(_)) && is_shown(clip_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_of_one_look_share_their_fonts() {
        let look = ":root{--type-font-title: Inter,\n  \"Segoe UI\", sans-serif;--ink:#fff}";
        let page = |more: &str| {
            format!("<style>{look} h1{{font-family: var(--type-font-title);font-size:4px}}</style>{more}")
        };
        let names = font_names(&page("<h1>One</h1>"));
        assert_eq!(names, ["Inter, \"Segoe UI\", sans-serif"]);
        assert_eq!(names, font_names(look));
        // Any Latin or Greek words need the same letters; a sign of its own is added.
        assert_eq!(letters("One"), letters("Μύθος: “ναι” — 50%"));
        assert!(letters("One").contains('ώ') && letters("One").contains('é'));
        assert_eq!(letters("One"), letters("5 € → ✓"));
        assert!(letters("a ★ b").ends_with('★'));
    }

    #[test]
    fn a_page_gets_its_own_files_and_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let page = dir.path().join("page");
        std::fs::create_dir_all(page.join("assets")).unwrap();
        std::fs::write(page.join("index.html"), "<p>hi</p>").unwrap();
        std::fs::write(page.join("assets/a b.svg"), "<svg/>").unwrap();
        std::fs::write(dir.path().join("secret.txt"), "no").unwrap();
        locked(&OPEN)
            .get_or_insert_with(Default::default)
            .insert("t0k".into(), page);
        let (headers, body) = answer("/t0k/index.html").unwrap();
        assert_eq!(body, b"<p>hi</p>");
        let header = |name: &str| headers.iter().find(|h| h.0 == name).unwrap().1.clone();
        let policy = header("Content-Security-Policy");
        assert!(policy.contains("connect-src 'none'") && policy.contains("sandbox allow-scripts"));
        assert!(!policy.contains("allow-same-origin"));
        assert_eq!(answer("/t0k/assets/a%20b.svg").unwrap().1, b"<svg/>");
        for outside in [
            "/t0k/../secret.txt",
            "/t0k/%2e%2e/secret.txt",
            "/t0k/..%5csecret.txt",
            "/t0k/assets",
            "/t0k/",
            "/other/index.html",
            "/index.html",
        ] {
            assert!(answer(outside).is_none(), "{outside}");
        }
        locked(&OPEN).as_mut().unwrap().remove("t0k");
        assert!(answer("/t0k/index.html").is_none(), "closed");
    }
}
