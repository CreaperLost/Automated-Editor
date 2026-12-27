//! The check a graphic passes to go to the library as a template, run by the app with no model.
//!
//! A general template takes any text, fits a 16:9 video and a 9:16 short, follows the length of
//! its clip, takes the style's colours and needs no network. The gate looks at the graphic's
//! files, then at staged copies of it rendered through the pinned HyperFrames:
//! - `hyperframes check` (lint, runtime errors, layout overflow, contrast, text under a
//!   phone's reading size) at 16:9 and 9:16,
//!   with the graphic's own values and again with long test values for every string variable,
//!   and in a short's split part (1080x864, its portrait rules on, as the app renders it there);
//! - stills of a 3 s copy and an 8 s copy, eased in and out as over the full-screen camera: the
//!   first and last see-through, the card shown in between, so its timing follows the length;
//! - stills of a 3 s copy the app cuts in and out (`data-entrance="cut"`, as everywhere else):
//!   the card shown whole on the first and last frames, and whether it fills the frame matches
//!   its `data-overlay` mark;
//! - one copy per string variable with another value, whose stills must differ from the plain
//!   ones;
//! - for a graphic written on the parts (KIT-1), the matrix (KIT-2): its 16:9 and 9:16 copies
//!   again under the palette's dark set and a second motion pack (light and dark × calm and
//!   snappy, the last with Workbench's type, and its split part when it declares one), each
//!   checked for contrast, overflow and
//!   timing; its 8 s copies still between 4 s and 6 s (every move done before the hold); and
//!   no colour, font or ease of its own outside the signature marks in `graphic.json`.
//!
//! The answer is a pass, warning or fail per check with the reason, and a contact sheet of both
//! shapes. Results are kept by the source's hash in the graphic's render cache, so an unchanged
//! graphic is not checked twice.
use super::{render, runtime, Signature, VariableDecl};
use crate::style::parts::ColorSet;
use crate::tied::Tied;
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Bumped when the checks change, so older results are not reused.
const GATE_VERSION: u32 = 7;
/// The two lengths the gate plays a graphic at.
pub const SHORT_US: u64 = 3_000_000;
pub const LONG_US: u64 = 8_000_000;
const WIDE: (u32, u32) = (1920, 1080);
const TALL: (u32, u32) = (1080, 1920);
/// The screen's part of a 9:16 short split with the camera at 55 %.
const SPLIT: (u32, u32) = (1080, 864);
/// Chrome instances at once.
const PARALLEL: usize = 3;
const RUN_TIMEOUT: Duration = Duration::from_secs(180);
/// A frame is see-through when at most this share of it is covered (alpha 96 or more).
const SEE_THROUGH_MAX: f64 = 0.005;
/// The card shows when at least this share of the frame is nearly opaque (alpha 200 or more).
const SHOWN_MIN: f64 = 0.02;
/// A graphic fills the frame when its card covers at least this share of it.
const FILLS_MIN: f64 = 0.9;
/// A graphic that covers less than this share is an overlay (a lower third, a callout).
const OVERLAY_MAX: f64 = 0.6;
/// Cut in, the first and last frames show at least this share of what the card covers.
const CUT_SHOWN_SHARE: f64 = 0.5;
/// A variable changes the picture when this many pixels differ.
const CHANGED_PIXELS: usize = 100;
/// The accent shows in a shape when at least this share of the frame wears it...
const ACCENT_MIN: f64 = 0.001;
/// ...and is lost at another shape when less than this share of the 16:9 amount is left.
const ACCENT_KEPT: f64 = 0.2;
/// What a string variable is set to, to see that it changes the picture.
const OTHER_VALUE: &str = "Wxyz 0123";
/// In an 8 s copy, the share of the frame that may change between 4 s and 6 s (the hold).
const HOLD_STILL_MAX: f64 = 0.002;
/// Words a viewer reads in a second.
const READ_WORDS_PER_S: f64 = 3.0;
/// Words long test values are made of when a variable's default is empty.
const FILLER: &str = "Configure the continuous integration pipeline before deploying the workspace";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pass,
    /// Worth fixing, but not a reason to refuse it as a template.
    Warn,
    Fail,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub id: String,
    pub label: String,
    pub status: Status,
    /// Why, for a warning or a failure; what was checked, for a pass.
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// No check failed.
    pub passed: bool,
    pub checks: Vec<Check>,
    /// Of the source checked; a changed graphic is checked again.
    pub source_hash: String,
    pub checked_at: String,
    pub seconds: f64,
    /// The contact sheet (PNG): 16:9 with its values and with long ones, then 9:16 the same,
    /// then a short's split part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
}

impl Report {
    /// One line per check: ✓ passed, ! warning, ✗ failed (with why).
    pub fn lines(&self) -> Vec<String> {
        self.checks
            .iter()
            .map(|c| match c.status {
                Status::Pass => format!("✓ {}", c.label),
                Status::Warn => format!("! {}: {}", c.label, c.reason),
                Status::Fail => format!("✗ {}: {}", c.label, c.reason),
            })
            .collect()
    }

    /// The labels of the checks that failed.
    pub fn failed(&self) -> Vec<String> {
        self.checks
            .iter()
            .filter(|c| c.status == Status::Fail)
            .map(|c| c.label.clone())
            .collect()
    }
}

fn check(id: &str, label: &str, status: Status, reason: impl Into<String>) -> Check {
    Check {
        id: id.into(),
        label: label.into(),
        status,
        reason: reason.into(),
    }
}

/// One cell of the matrix: which of the palette's sets, which motion pack and which type a
/// copy wears.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Cell {
    colours: &'static str,
    set: ColorSet,
    motion: &'static str,
    type_: &'static str,
}

impl Cell {
    const BASE: Cell = Cell {
        colours: "app",
        set: ColorSet::Light,
        motion: "calm",
        type_: "app",
    };
    /// The other three cells, with the key suffix their runs take.
    const OTHERS: [(&'static str, Cell); 3] = [
        (
            "dc",
            Cell {
                colours: "app",
                set: ColorSet::Dark,
                motion: "calm",
                type_: "app",
            },
        ),
        (
            "ls",
            Cell {
                colours: "app",
                set: ColorSet::Light,
                motion: "snappy",
                type_: "app",
            },
        ),
        (
            "ds",
            // Another type too: typewriter labels and tight corners.
            Cell {
                colours: "app",
                set: ColorSet::Dark,
                motion: "snappy",
                type_: "workbench",
            },
        ),
    ];

    /// Light and dark cells for each built-in style whose parts are its own (KIT-15): a new
    /// graphic is drawn in every style, and a new style on every graphic, with no list to keep.
    fn styles() -> Vec<[Cell; 2]> {
        static BUILTIN: std::sync::LazyLock<Vec<crate::style::Style>> =
            std::sync::LazyLock::new(crate::style::builtin);
        let mut out: Vec<[Cell; 2]> = Vec::new();
        for style in BUILTIN.iter() {
            // A style made for one colour set is drawn in that one only.
            let light = Cell {
                colours: &style.parts.colours,
                set: style.set(ColorSet::Light),
                motion: &style.parts.motion,
                type_: &style.parts.type_,
            };
            if light.colours != Cell::BASE.colours && !out.iter().any(|[l, _]| *l == light) {
                out.push([
                    light,
                    Cell {
                        set: style.set(ColorSet::Dark),
                        ..light
                    },
                ]);
            }
        }
        out
    }

    fn label(&self) -> String {
        if self.colours != Cell::BASE.colours {
            return format!("{} style colours, {}", self.colours, self.set.as_str());
        }
        match self.type_ {
            "app" => format!("{}, {}", self.set.as_str(), self.motion),
            type_ => format!("{}, {}, {type_} type", self.set.as_str(), self.motion),
        }
    }

    /// The style a copy in this cell wears: its palette, motion pack and type.
    fn style(&self) -> crate::style::Style {
        let mut style = crate::style::Style::default();
        style.parts.colours = self.colours.into();
        style.parts.motion = self.motion.into();
        style.parts.type_ = self.type_.into();
        style
    }
}

/// Whether a graphic is written on the parts (KIT-1): it loads `motion.js` or takes its colours
/// as the palette's roles.
pub fn on_contract(html: &str) -> bool {
    crate::style::parts::loads_motion(html) || html.contains("var(--color-")
}

/// What names a gate result: every source file, the gate and HyperFrames versions.
pub fn source_hash(dir: &Path) -> Result<String, String> {
    let mut files = Vec::new();
    render::list_files(dir, dir, &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    hasher.update(format!(
        "gate {GATE_VERSION} {}",
        runtime::HYPERFRAMES_VERSION
    ));
    for (relative, path) in files {
        hasher.update(relative.as_bytes());
        hasher.update([0]);
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().take(8).map(|b| format!("{b:02x}")).collect())
}

fn results_dir(cache: &Path) -> PathBuf {
    cache.join("gate")
}

/// The gate's last result for the graphic in `dir` as its files are now, if there is one.
pub fn cached(dir: &Path, cache: &Path) -> Option<Report> {
    let hash = source_hash(dir).ok()?;
    load(cache, &hash)
}

fn load(cache: &Path, hash: &str) -> Option<Report> {
    let results = results_dir(cache);
    let text = std::fs::read_to_string(results.join(format!("{hash}.json"))).ok()?;
    let mut report: Report = serde_json::from_str(&text).ok()?;
    let sheet = results.join(format!("{hash}.png"));
    report.sheet = sheet
        .is_file()
        .then(|| sheet.to_string_lossy().into_owned());
    Some(report)
}

// ---------------------------------------------------------------------------------------
// What the files say.

/// The checks made on the files alone: no network, colours as the palette's roles, a
/// portrait block, the parts' contract (no raw colour, font or ease outside `signature`), no
/// fixed text.
pub fn static_checks(
    html: &str,
    files: &[(String, String)],
    signature: &[Signature],
) -> Vec<Check> {
    let mut out = Vec::new();
    let network = network_refs(files);
    out.push(if network.is_empty() {
        check(
            "network",
            "No network",
            Status::Pass,
            "no http(s) references",
        )
    } else {
        check(
            "network",
            "No network",
            Status::Fail,
            format!(
                "it reaches the network ({}); put files beside index.html instead",
                network
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
    });
    // Written on the parts' contract, its colours are the palette's roles (KIT-1).
    out.push(if html.contains("var(--color-") {
        check(
            "brandColours",
            "Brand kit colours",
            Status::Pass,
            "its colours are the palette's roles",
        )
    } else {
        check(
            "brandColours",
            "Brand kit colours",
            Status::Fail,
            "use the palette's roles (var(--color-ink)...) for every colour, so a style applies",
        )
    });
    let lower = html.to_ascii_lowercase();
    out.push(
        if lower.contains("orientation: portrait") || lower.contains("orientation:portrait") {
            check(
                "portrait",
                "Portrait layout",
                Status::Pass,
                "has an @media (orientation: portrait) block",
            )
        } else {
            check(
                "portrait",
                "Portrait layout",
                Status::Warn,
                "no @media (orientation: portrait) block; the 9:16 renders decide whether it fits",
            )
        },
    );
    out.push(contract_check(html, files, signature));
    if let Some(three) = three_check(files) {
        out.push(three);
    }
    let fixed = fixed_text(html);
    out.push(if fixed.is_empty() {
        check(
            "fixedText",
            "No fixed text",
            Status::Pass,
            "every text comes from a variable or the script",
        )
    } else {
        check(
            "fixedText",
            "No fixed text",
            Status::Warn,
            format!(
                "text not from a variable: {}",
                fixed
                    .iter()
                    .take(4)
                    .map(|t| format!("\"{t}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        )
    });
    out
}

/// For a graphic drawn with three.js: its frames must come from HyperFrames' seek time (a
/// clock of its own renders frozen or different every time), and its type stays flat HTML over
/// the canvas (type set in the 3D world blurs, clips and breaks). `None` without three.js.
fn three_check(files: &[(String, String)]) -> Option<Check> {
    let code: String = files
        .iter()
        .filter(|(path, _)| {
            !path.ends_with(super::three::MODULE) && !path.starts_with(super::three::ADDONS)
        })
        .map(|(_, text)| text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let uses = code.contains(super::three::MODULE)
        || code.contains(super::three::ADDONS)
        || code.contains("from \"three\"")
        || code.contains("from 'three'");
    if !uses {
        return None;
    }
    let clocks: Vec<&str> = [
        "requestAnimationFrame",
        "setAnimationLoop",
        "THREE.Clock",
        "new Clock(",
        "performance.now",
        "Date.now",
    ]
    .into_iter()
    .filter(|clock| code.contains(clock))
    .collect();
    let text_3d: Vec<&str> = ["TextGeometry", "FontLoader", "Text3D", "troika"]
        .into_iter()
        .filter(|t| code.contains(t))
        .collect();
    Some(if !code.contains("hf-seek") || !clocks.is_empty() {
        let mut why = Vec::new();
        if !code.contains("hf-seek") {
            why.push(
                "draw the scene in a window \"hf-seek\" listener from its detail.time".to_string(),
            );
        }
        if !clocks.is_empty() {
            why.push(format!(
                "drop {}: every frame comes from the seek time",
                clocks.join(", ")
            ));
        }
        check(
            "three",
            "3D drawn from the seek",
            Status::Fail,
            why.join("; "),
        )
    } else if !text_3d.is_empty() {
        check(
            "three",
            "3D drawn from the seek",
            Status::Warn,
            format!(
                "type set in 3D ({}): put words in HTML over the canvas, where they stay sharp and inside the frame",
                text_3d.join(", ")
            ),
        )
    } else {
        check(
            "three",
            "3D drawn from the seek",
            Status::Pass,
            "the scene is drawn from the seek time, type is flat",
        )
    })
}

/// `http://` and `https://` references in the graphic's text files (XML namespaces aside), and
/// protocol-relative ones.
fn network_refs(files: &[(String, String)]) -> Vec<String> {
    let mut found = Vec::new();
    for (path, text) in files {
        let lower = text.to_ascii_lowercase();
        for pattern in [
            "http://",
            "https://",
            "src=\"//",
            "src='//",
            "href=\"//",
            "href='//",
            "url(//",
            "url(\"//",
            "url('//",
        ] {
            let mut from = 0;
            while let Some(at) = lower[from..].find(pattern) {
                let at = from + at;
                from = at + pattern.len();
                let reference: String = text[at..]
                    .chars()
                    .take_while(|c| !c.is_whitespace() && !matches!(c, ')' | '<' | '>'))
                    .take(80)
                    .collect();
                // XML namespaces, and GSAP or three.js from a CDN (the render uses the local copy).
                if reference.contains("www.w3.org/")
                    || super::gsap::is_cdn_link(&reference)
                    || super::three::is_cdn_link(&reference)
                {
                    continue;
                }
                found.push(format!("{path}: {reference}"));
            }
        }
    }
    found
}

/// Whether the graphic is written on the parts, so any palette and motion pack fits it: a
/// raw colour, font or ease outside its signature marks fails with its file and line, as does
/// a graphic not on the parts.
fn contract_check(html: &str, files: &[(String, String)], signature: &[Signature]) -> Check {
    const LABEL: &str = "Written on the parts";
    if !on_contract(html) {
        return check(
            "contract",
            LABEL,
            Status::Fail,
            "not on the parts: take colours as roles (var(--color-ink)...) and motion from \
             motion.js, as blank does, so palettes and motion packs swap it",
        );
    }
    let raw = raw_values(files, signature);
    if raw.is_empty() {
        check(
            "contract",
            LABEL,
            Status::Pass,
            "colours, fonts and eases come from the parts",
        )
    } else {
        check(
            "contract",
            LABEL,
            Status::Fail,
            format!(
                "{}: use the roles, --type-* and motion.js (or the motion pack's --motion-ease); \
                 a mark that must stay goes in graphic.json signature with why",
                raw.iter().take(5).cloned().collect::<Vec<_>>().join("; ")
            ),
        )
    }
}

/// Colours, fonts and eases written into a graphic's own files rather than taken from the parts,
/// as `file:line: what value`, leaving out what a signature mark names and the shipped
/// libraries. Anything inside `var(...)` counts as taken.
pub fn raw_values(files: &[(String, String)], signature: &[Signature]) -> Vec<String> {
    let marks: Vec<String> = signature.iter().map(|s| s.mark.to_lowercase()).collect();
    let kept = |value: &str| {
        let value = value.trim().trim_matches(['"', '\'']).to_lowercase();
        !value.is_empty() && marks.iter().any(|m| m.contains(&value))
    };
    let mut found = Vec::new();
    for (path, text) in files {
        let lower_path = path.to_ascii_lowercase();
        let library = lower_path.ends_with(".min.js")
            || lower_path.ends_with(crate::style::parts::MOTION_FILE)
            || lower_path.ends_with(super::three::MODULE)
            || lower_path.starts_with(super::three::ADDONS);
        let html = lower_path.ends_with(".html") || lower_path.ends_with(".htm");
        if library || !(html || lower_path.ends_with(".css") || lower_path.ends_with(".js")) {
            continue;
        }
        let code = code_of(text, html);
        let lower = code.to_ascii_lowercase();
        let line = |at: usize| text[..at].matches('\n').count() + 1;
        let mut push = |at: usize, what: &str, value: &str| {
            let value = value.trim();
            if !kept(value) {
                let entry = format!("{path}:{}: {what} {value}", line(at));
                if !found.contains(&entry) {
                    found.push(entry);
                }
            }
        };
        // Colours: hex in a value, rgb()/hsl().
        for (at, _) in code.match_indices('#') {
            let hex: String = code[at + 1..]
                .chars()
                .take_while(|c| c.is_ascii_hexdigit())
                .collect();
            let next = code[at + 1 + hex.len()..].chars().next();
            if matches!(hex.len(), 3 | 4 | 6 | 8)
                && !next.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_')
                && (after_colon(&code, at) || after_attribute(&lower, at))
            {
                push(at, "colour", &format!("#{hex}"));
            }
        }
        for function in ["rgb(", "rgba(", "hsl(", "hsla("] {
            for (at, _) in lower.match_indices(function) {
                // Not part of a longer name (`--my-rgb(`).
                if at > 0 && lower.as_bytes()[at - 1].is_ascii_alphanumeric() {
                    continue;
                }
                let end = lower[at..].find(')').map_or(lower.len(), |e| at + e + 1);
                push(at, "colour", &code[at..end]);
            }
        }
        // Named colours in a colour property's value or a script's colour assignment.
        for (at, value) in colour_words(&lower) {
            push(at, "colour", value);
        }
        // Colours a script assigns (`el.style.color = "#fff"`): the hex and rgb() above only
        // count after a `:`.
        for property in COLOUR_ASSIGNED {
            for (at, _) in lower.match_indices(property) {
                let rest = lower[at + property.len()..].trim_start();
                let Some(rest) = rest.strip_prefix('=').filter(|r| !r.starts_with('=')) else {
                    continue;
                };
                let rest = rest.trim_start();
                let Some(quote) = rest
                    .chars()
                    .next()
                    .filter(|c| matches!(c, '"' | '\'' | '`'))
                else {
                    continue;
                };
                let value: String = rest[1..].chars().take_while(|c| *c != quote).collect();
                if value.starts_with('#') || value.starts_with("rgb") || value.starts_with("hsl") {
                    push(at, "colour", &value);
                }
            }
        }
        // The `font:` shorthand: its family is what follows the size.
        for (at, _) in lower.match_indices("font:") {
            // Not the end of `-font:` or `myfont:`.
            let before = at.checked_sub(1).map(|b| lower.as_bytes()[b]);
            if before.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'-') {
                continue;
            }
            let start = at + 5;
            // A family may be quoted; `>` ends a style attribute's value.
            let end = lower[start..]
                .find([';', '}', '>', '\n'])
                .map_or(lower.len(), |e| start + e);
            let value = code[start..end].trim();
            if let Some(family) = shorthand_family(value) {
                push(at, "font", &family);
            }
        }
        // Fonts.
        for property in ["font-family:", "fontfamily:"] {
            for (at, _) in lower.match_indices(property) {
                let start = at + property.len();
                let end = lower[start..]
                    .find([';', '}', ',', '\n'])
                    .map_or(lower.len(), |e| start + e);
                let value = code[start..end].trim().trim_matches(['"', '\'', ' ']);
                if !value.is_empty() && value != "inherit" && !value.starts_with("var(") {
                    push(at, "font", value);
                }
            }
        }
        // Eases: GSAP's `ease:` strings, CSS curves and timing functions.
        for (at, _) in lower.match_indices("ease:") {
            if at > 0 && lower.as_bytes()[at - 1].is_ascii_alphanumeric() {
                continue;
            }
            let rest = code[at + 5..].trim_start();
            let Some(quote) = rest
                .chars()
                .next()
                .filter(|c| matches!(c, '"' | '\'' | '`'))
            else {
                continue;
            };
            let value: String = rest[1..].chars().take_while(|c| *c != quote).collect();
            if !matches!(value.as_str(), "none" | "linear") {
                push(at, "ease", &value);
            }
        }
        for (at, _) in lower.match_indices("cubic-bezier(") {
            let end = lower[at..].find(')').map_or(lower.len(), |e| at + e + 1);
            push(at, "ease", &code[at..end]);
        }
        for property in ["transition-timing-function:", "animation-timing-function:"] {
            for (at, _) in lower.match_indices(property) {
                let start = at + property.len();
                let end = lower[start..]
                    .find([';', '}', '"', '\n'])
                    .map_or(lower.len(), |e| start + e);
                let value = code[start..end].trim();
                if !value.is_empty() && value != "linear" && !value.starts_with("var(") {
                    push(at, "ease", value);
                }
            }
        }
    }
    found
}

/// The code of a file at the same byte offsets (lines kept): comments and `var(...)` blanked
/// and, in HTML, only its `<style>` and inline `<script>` blocks, `style="..."` values and
/// colour attributes kept.
fn code_of(text: &str, html: bool) -> String {
    let mut code: Vec<u8> = text.as_bytes().to_vec();
    let blank = |code: &mut Vec<u8>, from: usize, to: usize| {
        for b in &mut code[from..to.min(text.len())] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    };
    if html {
        let lower = text.to_ascii_lowercase();
        let mut keep = vec![false; text.len()];
        for tag in ["style", "script"] {
            let open = format!("<{tag}");
            let close = format!("</{tag}>");
            let mut from = 0;
            while let Some(at) = lower[from..].find(&open) {
                let at = from + at;
                let Some(head) = lower[at..].find('>').map(|e| at + e + 1) else {
                    break;
                };
                let end = lower[head..].find(&close).map_or(text.len(), |e| head + e);
                // A script with a src is a library: its own tag holds no code.
                if !(tag == "script" && lower[at..head].contains("src=")) {
                    keep[head..end].iter_mut().for_each(|k| *k = true);
                }
                from = end;
            }
        }
        for attribute in [
            "style=\"",
            "fill=\"",
            "stroke=\"",
            "stop-color=\"",
            "color=\"",
        ] {
            for (at, _) in lower.match_indices(attribute) {
                let start = at + attribute.len();
                let end = lower[start..].find('"').map_or(text.len(), |e| start + e);
                // The attribute's name too, so a colour knows it is in one.
                keep[at..end].iter_mut().for_each(|k| *k = true);
            }
        }
        for (n, k) in keep.iter().enumerate() {
            if !k && code[n] != b'\n' {
                code[n] = b' ';
            }
        }
    }
    // Comments.
    let snapshot = String::from_utf8_lossy(&code).into_owned();
    for (open, close) in [("/*", "*/"), ("<!--", "-->")] {
        let mut from = 0;
        while let Some(at) = snapshot[from..].find(open) {
            let at = from + at;
            let end = snapshot[at..]
                .find(close)
                .map_or(snapshot.len(), |e| at + e + close.len());
            blank(&mut code, at, end);
            from = end;
        }
    }
    for (at, _) in snapshot.match_indices("//") {
        let before = snapshot[..at].chars().last();
        if before.is_none_or(|c| c.is_whitespace() || c == ';' || c == '{' || c == '}') {
            let end = snapshot[at..].find('\n').map_or(snapshot.len(), |e| at + e);
            blank(&mut code, at, end);
        }
    }
    // `var(...)`, nested ones too, as `var()` and spaces.
    let snapshot = String::from_utf8_lossy(&code).into_owned();
    let mut from = 0;
    while let Some(at) = snapshot[from..].find("var(") {
        let at = from + at;
        let mut depth = 0;
        let mut end = snapshot.len();
        for (i, c) in snapshot[at..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = at + i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        blank(&mut code, at + 4, end - 1);
        from = end;
    }
    String::from_utf8_lossy(&code).into_owned()
}

/// Properties a script assigns a colour to.
const COLOUR_ASSIGNED: [&str; 8] = [
    ".color",
    ".background",
    ".backgroundcolor",
    ".bordercolor",
    ".fill",
    ".stroke",
    ".fillstyle",
    ".strokestyle",
];

/// CSS colour names a graphic writes instead of a role, the common ones.
const COLOUR_NAMES: [&str; 22] = [
    "white", "black", "red", "green", "blue", "yellow", "orange", "purple", "pink", "gray", "grey",
    "silver", "gold", "navy", "teal", "crimson", "tomato", "coral", "salmon", "orchid", "indigo",
    "violet",
];

/// Colour names used as a value: after a colour property (`color: white`, `fill: red`) or as a
/// quoted colour in a script object (`color: "white"`).
fn colour_words(lower: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    for property in [
        "color:",
        "background:",
        "background-color:",
        "border-color:",
        "fill:",
        "stroke:",
        "backgroundcolor:",
        "bordercolor:",
    ] {
        for (at, _) in lower.match_indices(property) {
            // `background-color:` holds `color:`; count each value once.
            if property == "color:" && at > 0 && lower.as_bytes()[at - 1] == b'-' {
                continue;
            }
            let start = at + property.len();
            let end = lower[start..]
                .find([';', '}', ',', '\n'])
                .map_or(lower.len(), |e| start + e);
            for word in lower[start..end].split(|c: char| !c.is_ascii_alphanumeric()) {
                if let Some(name) = COLOUR_NAMES.iter().find(|n| **n == word) {
                    found.push((at, *name));
                }
            }
        }
    }
    found
}

/// The family in a `font:` shorthand's value (`700 2rem/1.2 "Inter", sans-serif` → Inter);
/// none when it is a variable or names no family past its size.
fn shorthand_family(value: &str) -> Option<String> {
    if value.is_empty() || value.starts_with("var(") || value == "inherit" {
        return None;
    }
    // A blanked `var(   )` reads as one part.
    let mut joined = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find("var(") {
        joined.push_str(&rest[..at]);
        joined.push_str("var()");
        let after = rest[at + 4..].trim_start();
        rest = after.strip_prefix(')').unwrap_or(after);
    }
    joined.push_str(rest);
    let value = joined.as_str();
    // The size is the first part that starts with a digit and ends in a unit or %; the family
    // follows it (after an optional /line-height).
    let mut parts = value.split_whitespace();
    for part in parts.by_ref() {
        let sized = part
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_digit() || c == '.')
            && part.chars().any(|c| c.is_ascii_alphabetic() || c == '%')
            && !part.chars().all(|c| c.is_ascii_digit());
        if sized || part.starts_with("var(") {
            break;
        }
    }
    let rest: Vec<&str> = parts.collect();
    let family = rest
        .join(" ")
        .split(',')
        .next()?
        .trim()
        .trim_matches(['"', '\''])
        .to_string();
    (!family.is_empty() && !family.starts_with("var(")).then_some(family)
}

/// Whether `at` is in a colour attribute's value (`fill="#..."`).
fn after_attribute(lower: &str, at: usize) -> bool {
    let before = &lower[..at];
    ["fill=\"", "stroke=\"", "stop-color=\"", "color=\""]
        .iter()
        .any(|a| before.ends_with(a))
}

/// The words of its text values, and the seconds a viewer needs for them at the calm pack's
/// pace: each word comes in on the stagger, then they read, then it goes.
fn reading_seconds(values: &Map<String, Value>, declared: &[VariableDecl]) -> (usize, f64) {
    let words: usize = declared
        .iter()
        .filter(|d| d.kind == "string" && !super::is_data(d))
        .filter_map(|d| values.get(&d.id).and_then(Value::as_str))
        .map(|text| text.split_whitespace().count())
        .sum();
    let pack = crate::style::parts::motion(Cell::BASE.motion).unwrap_or_default();
    let motion =
        (pack.duration + pack.out + pack.stagger * words.saturating_sub(1) as f32) / 1000.0;
    (words, words as f64 / READ_WORDS_PER_S + motion as f64)
}

/// Colours, and fonts, corner radii and CSS timings, written into `html`'s styles and scripts
/// rather than taken from variables (anything inside `var(...)` counts as taken, so a
/// fallback is fine).
pub fn hard_coded(html: &str) -> (Vec<String>, Vec<String>) {
    // Comments first: a guide in one may show a `<script>` tag.
    let mut html = html.to_string();
    while let Some(at) = html.find("<!--") {
        let end = html[at..].find("-->").map_or(html.len(), |e| at + e + 3);
        html.replace_range(at..end, "");
    }
    let html = html.as_str();
    let code = strip_vars(&format!(
        "{}\n{}\n{}",
        blocks(html, "style"),
        blocks(html, "script"),
        inline_styles(html)
    ));
    let mut colours: Vec<String> = Vec::new();
    let mut others: Vec<String> = Vec::new();
    let push = |list: &mut Vec<String>, found: String| {
        if !list.contains(&found) {
            list.push(found);
        }
    };
    for (at, _) in code.match_indices('#') {
        let hex: String = code[at + 1..]
            .chars()
            .take_while(|c| c.is_ascii_hexdigit())
            .collect();
        // A colour in a value, not an id selector (`#card-back`, `#fade {`).
        let next = code[at + 1 + hex.len()..].chars().next();
        if matches!(hex.len(), 3 | 4 | 6 | 8)
            && !next.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_')
            && after_colon(&code, at)
        {
            push(&mut colours, format!("#{hex}"));
        }
    }
    let lower = code.to_ascii_lowercase();
    for function in ["rgb(", "rgba(", "hsl(", "hsla("] {
        for (at, _) in lower.match_indices(function) {
            let end = lower[at..].find(')').map_or(lower.len(), |e| at + e + 1);
            push(&mut colours, code[at..end].to_string());
        }
    }
    for property in [
        "font-family:",
        "border-radius:",
        "transition:",
        "animation:",
    ] {
        for (at, _) in lower.match_indices(property) {
            let end = lower[at..]
                .find([';', '}', '"', '\n'])
                .map_or(lower.len(), |e| at + e);
            let value = lower[at + property.len()..end].trim();
            // Taken from the look, or a shape no look sets: a circle or a pill, square corners.
            let fine = value.is_empty()
                || value.contains("var(")
                || value == "inherit"
                || value == "none"
                || (property == "border-radius:"
                    && (value == "0" || value == "50%" || value.starts_with("99")));
            if !fine {
                push(&mut others, code[at..end].trim().to_string());
            }
        }
    }
    (colours, others)
}

/// Whether `at` is in a declaration's value (after a `:` since the last `;`, `{` or `}`), as
/// opposed to a selector.
fn after_colon(code: &str, at: usize) -> bool {
    let before = &code[..at];
    let boundary = before.rfind([';', '{', '}']).map_or(0, |b| b + 1);
    before[boundary..].contains(':')
}

/// `code` without its `var(...)` expressions.
fn strip_vars(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut rest = code;
    while let Some(at) = rest.find("var(") {
        out.push_str(&rest[..at]);
        let mut depth = 0;
        let mut end = rest.len();
        for (i, c) in rest[at..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = at + i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.push_str("var()");
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

/// Every `style="..."` attribute's value in `html`, joined.
fn inline_styles(html: &str) -> String {
    html.match_indices("style=\"")
        .filter_map(|(at, m)| {
            let start = at + m.len();
            html[start..].find('"').map(|e| &html[start..start + e])
        })
        .collect::<Vec<_>>()
        .join(";\n")
}

const VOID: [&str; 10] = [
    "br", "img", "hr", "input", "meta", "link", "source", "wbr", "area", "col",
];

/// Visible text in the body that no variable fills: neither inside an element with a
/// `data-var-*` attribute nor inside one the script looks up by id (and so fills itself).
pub(crate) fn fixed_text(html: &str) -> Vec<String> {
    let lower = html.to_ascii_lowercase();
    let scripts = blocks(html, "script");
    let filled_by_script = |tag: &str| {
        id_of(tag).is_some_and(|id| {
            scripts.contains(&format!("\"{id}\""))
                || scripts.contains(&format!("'{id}'"))
                || scripts.contains(&format!("#{id}"))
        })
    };
    let mut out = Vec::new();
    // Open elements: name, and whether their text comes from elsewhere.
    let mut open: Vec<(String, bool)> = Vec::new();
    let mut i = lower.find("<body").unwrap_or(0);
    while i < html.len() {
        if html[i..].starts_with("<!--") {
            i = html[i..].find("-->").map_or(html.len(), |e| i + e + 3);
            continue;
        }
        if html[i..].starts_with('<') {
            let Some(end) = html[i..].find('>').map(|e| i + e) else {
                break;
            };
            let tag = &html[i + 1..end];
            i = end + 1;
            if let Some(name) = tag.strip_prefix('/') {
                let name = name.trim().to_ascii_lowercase();
                if let Some(at) = open.iter().rposition(|(n, _)| *n == name) {
                    open.truncate(at);
                }
                continue;
            }
            let name: String = tag
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect::<String>()
                .to_ascii_lowercase();
            if name.is_empty() {
                continue;
            }
            if name == "script" || name == "style" {
                let close = format!("</{name}");
                i = lower[i..].find(&close).map_or(html.len(), |e| i + e);
                continue;
            }
            if !VOID.contains(&name.as_str()) && !tag.trim_end().ends_with('/') {
                let filled = tag.contains("data-var-") || filled_by_script(tag);
                open.push((name, filled));
            }
            continue;
        }
        let next = html[i..].find('<').map_or(html.len(), |e| i + e);
        let text = html[i..next]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        i = next;
        if text.chars().any(char::is_alphanumeric) && !open.iter().any(|(_, filled)| *filled) {
            out.push(text.chars().take(40).collect());
        }
    }
    out
}

/// Everything inside `<name ...>...</name>` blocks, joined.
fn blocks(html: &str, name: &str) -> String {
    let lower = html.to_ascii_lowercase();
    let (open, close) = (format!("<{name}"), format!("</{name}"));
    let mut out = String::new();
    let mut from = 0;
    while let Some(at) = lower[from..].find(&open) {
        let start = match html[from + at..].find('>') {
            Some(e) => from + at + e + 1,
            None => break,
        };
        let end = lower[start..]
            .find(&close)
            .map_or(html.len(), |e| start + e);
        out.push_str(&html[start..end]);
        out.push('\n');
        from = end;
    }
    out
}

fn id_of(tag: &str) -> Option<String> {
    let at = tag.find(" id=").or_else(|| tag.find("\tid="))? + 4;
    let quote = tag[at..]
        .chars()
        .next()
        .filter(|c| *c == '"' || *c == '\'')?;
    let end = tag[at + 1..].find(quote)?;
    Some(tag[at + 1..at + 1 + end].to_string())
}

/// A long but plausible value in place of `default`: each of its lines (the same number of
/// them) about twice as long, made of its own words.
pub fn long_value(default: &str) -> String {
    default
        .split('\n')
        .map(|line| {
            let length = line.chars().count();
            let want = (length * 2).max(length + 16).clamp(24, 140);
            let words: Vec<&str> = line.split_whitespace().collect();
            let words = if words.is_empty() {
                FILLER.split(' ').collect()
            } else {
                words
            };
            let mut out = String::new();
            for word in words.iter().cycle() {
                if out.chars().count() >= want {
                    break;
                }
                if !out.is_empty() {
                    out.push(' ');
                }
                out.push_str(word);
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Another value for a string variable, with as many lines as `default`. One that lists times
/// (its label says seconds) gets a time after the stills, so its part isn't there yet.
fn other_value(default: &str, label: &str) -> String {
    if label.starts_with("Seconds") {
        return "2.9".into();
    }
    let lines = default.split('\n').count().max(1);
    (0..lines)
        .map(|n| format!("{OTHER_VALUE}{n}"))
        .collect::<Vec<_>>()
        .join("\n")
}

// ---------------------------------------------------------------------------------------
// What the renders show.

/// The share of `frame`'s pixels with alpha at least `alpha`.
pub fn coverage(frame: &RgbaImage, alpha: u8) -> f64 {
    let total = (frame.width() as u64 * frame.height() as u64).max(1);
    let covered = frame.pixels().filter(|p| p.0[3] >= alpha).count() as u64;
    covered as f64 / total as f64
}

/// How many pixels differ by more than a little between `a` and `b` (all of them when the sizes
/// differ).
pub fn differing_pixels(a: &RgbaImage, b: &RgbaImage) -> usize {
    if a.dimensions() != b.dimensions() {
        return (a.width() * a.height()) as usize;
    }
    a.pixels()
        .zip(b.pixels())
        .filter(|(p, q)| p.0.iter().zip(q.0.iter()).any(|(x, y)| x.abs_diff(*y) > 32))
        .count()
}

/// The findings of one section of `hyperframes check --json` with `severity`, as lines.
fn findings(report: &Value, section: &str, severity: &str) -> Vec<String> {
    report[section]["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["severity"].as_str() == Some(severity))
        // The GL driver's own notes on a WebGL canvas (a stall while frames are read back) say
        // nothing about the graphic.
        .filter(|f| {
            !f["message"]
                .as_str()
                .is_some_and(|m| m.contains("GL Driver Message"))
        })
        .map(|f| {
            let mut line = f["message"]
                .as_str()
                .or(f["code"].as_str())
                .unwrap_or("problem")
                .to_string();
            if let Some(selector) = f["selector"].as_str() {
                line = format!("{selector}: {line}");
            }
            line
        })
        .collect()
}

/// Layout findings that something leaves its box or the frame. HyperFrames skips the browser
/// when its lint finds errors, and then nothing was measured: that is a finding too.
fn overflows(report: &Value) -> Vec<String> {
    let samples = report["layout"]["samples"].as_array().map_or(0, Vec::len);
    if report["browserSkipped"].as_bool() == Some(true) || samples == 0 {
        return vec![
            "not measured: HyperFrames stopped before rendering (fix the HyperFrames check first)"
                .into(),
        ];
    }
    report["layout"]["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| {
            f["severity"].as_str() == Some("error")
                || f["code"].as_str().is_some_and(|c| c.contains("overflow"))
        })
        .map(|f| {
            let mut line = format!(
                "{} {}",
                f["selector"].as_str().unwrap_or("something"),
                f["message"].as_str().unwrap_or("overflows")
            );
            if let Some(text) = f["text"].as_str() {
                let text: String = text.chars().take(40).collect();
                line.push_str(&format!(" (\"{text}\")"));
            }
            if let Some(hint) = f["fixHint"].as_str() {
                let hint: String = hint.chars().take(160).collect();
                line.push_str(&format!(" {hint}"));
            }
            line
        })
        .collect()
}

/// HyperFrames' craft finding that text stays under what a phone can read (2.6% of the frame's
/// short side, held 0.5 s or more). Its other craft findings judge a whole film, not a graphic
/// the app places: the app brings it on (`first_frame_empty`), sets its length
/// (`line_unread`) and holds it over the video (`dead_stretch`).
fn small_text(report: &Value) -> Vec<String> {
    report["craft"]["findings"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|f| f["code"].as_str() == Some("text_below_floor"))
        .map(|f| {
            let message = f["message"].as_str().unwrap_or("text under the type floor");
            // The advice after the colon names HyperFrames' files; the measure is enough.
            message
                .split_once(": set ")
                .map_or(message, |(measure, _)| measure)
                .to_string()
        })
        .collect()
}

/// Text a phone can read in every checked run: a fail when the graphic's own text is too
/// small, a warning when only very long text shrinks under the floor.
fn text_size(runs: &[(&str, &RunResult, bool)]) -> Check {
    let mut own = Vec::new();
    let mut long = Vec::new();
    for (which, run, long_text) in runs {
        if let Some(report) = &run.check {
            for line in small_text(report) {
                let line = format!("{which}: {line}");
                if *long_text {
                    long.push(line);
                } else {
                    own.push(line);
                }
            }
        }
    }
    let label = "Text a phone can read";
    if !own.is_empty() {
        check("textSize", label, Status::Fail, own.join("; "))
    } else if !long.is_empty() {
        check("textSize", label, Status::Warn, long.join("; "))
    } else {
        check(
            "textSize",
            label,
            Status::Pass,
            "no reading text under 2.6% of the frame's short side",
        )
    }
}

/// One staged copy of the graphic, rendered for the gate.
struct Run {
    /// Short: it names the folder.
    key: String,
    size: (u32, u32),
    length_us: u64,
    values: Map<String, Value>,
    check: bool,
    contrast: bool,
    /// How the app brings it on and off in this run.
    entrance: super::Entrance,
    /// As a part of a short's split (`data-mode="split"`, laid out as a phone frame).
    split: bool,
    /// The palette set and motion pack it wears, for a graphic on the parts.
    cell: Option<Cell>,
    /// Stills to take, in seconds.
    at: Vec<f64>,
}

#[derive(Default)]
struct RunResult {
    check: Option<Value>,
    frames: Vec<RgbaImage>,
    error: Option<String>,
}

fn times(length_us: u64, fractions: &[f64], last: bool) -> Vec<f64> {
    let length = length_us as f64 / 1e6;
    let mut at: Vec<f64> = fractions.iter().map(|f| length * f).collect();
    if last {
        at.push(length - 1.0 / render::RENDER_FPS as f64);
    }
    at
}

/// Only one gate runs at a time; it already runs several Chromes.
static RUNNING: Mutex<()> = Mutex::new(());

/// Runs the gate on the graphic in folder `dir`, keeping the result in `cache` (its render
/// cache). An unchanged graphic answers from there at once.
pub fn run(
    dir: &Path,
    cache: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64, &str),
) -> Result<Report, String> {
    let _one = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
    let hash = source_hash(dir)?;
    if let Some(report) = load(cache, &hash) {
        return Ok(report);
    }
    let paths = runtime::paths()?;
    let started = Instant::now();
    let entry = dir.join(super::ENTRY);
    let html = std::fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    let declared = super::parse_declarations(&html)?;
    let source = super::read_source(dir)?;
    let mut files = Vec::new();
    render::list_files(dir, dir, &mut files)?;
    let texts: Vec<(String, String)> = files
        .iter()
        .filter(|(relative, _)| {
            let lower = relative.to_ascii_lowercase();
            [
                ".html", ".htm", ".css", ".js", ".mjs", ".svg", ".json", ".txt",
            ]
            .iter()
            .any(|ext| lower.ends_with(ext))
        })
        .filter_map(|(relative, path)| {
            Some((relative.clone(), std::fs::read_to_string(path).ok()?))
        })
        .collect();
    let mut checks = static_checks(&html, &texts, &source.manifest.signature);
    // On the parts, every copy wears a palette set and a motion pack (KIT-2's matrix).
    let contract = on_contract(&html);
    let base = contract.then_some(Cell::BASE);

    // The values it shows: its own over the declared defaults.
    let mut values = Map::new();
    for decl in &declared {
        let value = source
            .variables
            .get(&decl.id)
            .cloned()
            .unwrap_or_else(|| decl.default.clone());
        values.insert(decl.id.clone(), value);
    }
    // The text an agent sets; not the depth map AeroEdits makes beside a picture (FCL-11).
    let strings: Vec<&VariableDecl> = declared
        .iter()
        .filter(|d| {
            d.kind == "string"
                && d.id != super::depth::VARIABLE
                && d.id != super::SPOKEN_VARIABLE
                && !super::is_data(d)
        })
        .collect();
    let mut long = values.clone();
    for decl in &strings {
        let now = values[&decl.id].as_str().unwrap_or_default().to_string();
        long.insert(decl.id.clone(), Value::String(long_value(&now)));
    }
    let mut runs = vec![
        Run {
            key: "w".into(),
            size: WIDE,
            length_us: SHORT_US,
            values: values.clone(),
            check: true,
            contrast: true,
            entrance: super::Entrance::Ease,
            split: false,
            cell: base,
            at: times(SHORT_US, &[0.0, 0.5, 0.75], true),
        },
        Run {
            key: "t".into(),
            size: TALL,
            length_us: LONG_US,
            values: values.clone(),
            check: true,
            contrast: true,
            entrance: super::Entrance::Ease,
            split: false,
            cell: base,
            at: times(LONG_US, &[0.0, 0.5, 0.75], true),
        },
        Run {
            key: "wl".into(),
            size: WIDE,
            length_us: SHORT_US,
            values: long.clone(),
            check: true,
            contrast: false,
            entrance: super::Entrance::Ease,
            split: false,
            cell: base,
            at: times(SHORT_US, &[0.5], false),
        },
        Run {
            key: "tl".into(),
            size: TALL,
            // As long as the 16:9 one, so their stills show the same moment.
            length_us: SHORT_US,
            values: long,
            check: true,
            contrast: false,
            entrance: super::Entrance::Ease,
            split: false,
            cell: base,
            at: times(SHORT_US, &[0.5], false),
        },
    ];
    for (n, decl) in strings.iter().enumerate() {
        let mut changed = values.clone();
        let now = values[&decl.id].as_str().unwrap_or_default();
        changed.insert(
            decl.id.clone(),
            Value::String(other_value(now, &decl.label)),
        );
        runs.push(Run {
            key: format!("v{n}"),
            size: WIDE,
            length_us: SHORT_US,
            values: changed,
            check: false,
            contrast: false,
            entrance: super::Entrance::Ease,
            split: false,
            cell: base,
            at: times(SHORT_US, &[0.5, 0.75], false),
        });
    }
    // As the app places it everywhere but over the full-screen camera: cut in and out.
    runs.push(Run {
        key: "c".into(),
        size: WIDE,
        length_us: SHORT_US,
        values: values.clone(),
        check: false,
        contrast: false,
        entrance: super::Entrance::Cut,
        split: false,
        cell: base,
        at: times(SHORT_US, &[0.0, 0.5], true),
    });
    // In the screen's part of a short's split, as the app lays it out there (the camera at
    // 55 %: the widest part that still takes the portrait rules is close to this).
    runs.push(Run {
        key: "s".into(),
        size: SPLIT,
        length_us: SHORT_US,
        values: values.clone(),
        check: true,
        contrast: false,
        entrance: super::Entrance::Cut,
        split: true,
        cell: base,
        at: times(SHORT_US, &[0.5], false),
    });

    // The matrix: 16:9 and 9:16 again in each other cell, and the split part in the last.
    if contract {
        for (suffix, cell) in Cell::OTHERS {
            runs.push(Run {
                key: format!("w{suffix}"),
                size: WIDE,
                length_us: SHORT_US,
                values: values.clone(),
                check: true,
                contrast: true,
                entrance: super::Entrance::Ease,
                split: false,
                cell: Some(cell),
                at: times(SHORT_US, &[0.5], false),
            });
            runs.push(Run {
                key: format!("t{suffix}"),
                size: TALL,
                length_us: LONG_US,
                values: values.clone(),
                check: true,
                contrast: true,
                entrance: super::Entrance::Ease,
                split: false,
                cell: Some(cell),
                at: times(LONG_US, &[0.0, 0.5, 0.75], true),
            });
        }
        // Each built-in style once in each shape and colour set.
        for (n, [light, dark]) in Cell::styles().into_iter().enumerate() {
            for (shape, size, cell) in [("w", WIDE, light), ("t", TALL, dark)] {
                runs.push(Run {
                    key: format!("{shape}st{n}"),
                    size,
                    length_us: SHORT_US,
                    values: values.clone(),
                    check: true,
                    contrast: true,
                    entrance: super::Entrance::Ease,
                    split: false,
                    cell: Some(cell),
                    at: times(SHORT_US, &[0.5], false),
                });
            }
        }
        if source.manifest.layouts.iter().any(|l| l == "split") {
            runs.push(Run {
                key: "sds".into(),
                size: SPLIT,
                length_us: SHORT_US,
                values: values.clone(),
                check: true,
                contrast: false,
                entrance: super::Entrance::Cut,
                split: true,
                cell: Some(Cell::OTHERS[2].1),
                at: times(SHORT_US, &[0.5], false),
            });
        }
    }

    let work = runtime::runtime_dir()
        .join("work")
        .join(format!("gate-{}", &hash[..8]));
    let _ = std::fs::remove_dir_all(&work);
    let results = execute(&paths, dir, &html, &work, &runs, cancel, progress);
    let _ = std::fs::remove_dir_all(&work);
    if cancel.load(Ordering::Relaxed) {
        return Err("Cancelled".into());
    }
    let result = |key: &str| {
        runs.iter()
            .position(|r| r.key == key)
            .map(|at| &results[at])
            .expect("every run has a result")
    };
    let (wide, tall, wide_long, tall_long) = (result("w"), result("t"), result("wl"), result("tl"));
    let split = result("s");

    // HyperFrames' own check.
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for run in [wide, tall] {
        match (&run.check, &run.error) {
            (Some(report), _) => {
                for section in ["lint", "runtime", "contrast"] {
                    if section == "lint" && !std::ptr::eq(run, wide) {
                        continue;
                    }
                    errors.extend(findings(report, section, "error"));
                    warnings.extend(findings(report, section, "warning"));
                }
            }
            (None, Some(error)) => errors.push(error.clone()),
            (None, None) => errors.push("no answer from hyperframes check".into()),
        }
    }
    errors.dedup();
    warnings.dedup();
    checks.insert(
        0,
        if !errors.is_empty() {
            check(
                "hyperframes",
                "HyperFrames check",
                Status::Fail,
                errors
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; "),
            )
        } else if !warnings.is_empty() {
            check(
                "hyperframes",
                "HyperFrames check",
                Status::Warn,
                warnings
                    .iter()
                    .take(4)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; "),
            )
        } else {
            check(
                "hyperframes",
                "HyperFrames check",
                Status::Pass,
                "lint, runtime and contrast clean",
            )
        },
    );

    // Fits each shape, with long text too.
    for (id, label, plain, long) in [
        ("fitsWide", "Fits 16:9, long text too", wide, wide_long),
        ("fitsTall", "Fits 9:16, long text too", tall, tall_long),
    ] {
        let mut problems = Vec::new();
        for (run, which) in [(plain, "its text"), (long, "long text")] {
            match (&run.check, &run.error) {
                (Some(report), _) => problems.extend(
                    overflows(report)
                        .into_iter()
                        .map(|line| format!("with {which}: {line}")),
                ),
                (None, error) => problems.push(format!(
                    "with {which}: {}",
                    error.clone().unwrap_or_else(|| "not checked".into())
                )),
            }
        }
        checks.push(if problems.is_empty() {
            check(
                id,
                label,
                Status::Pass,
                "nothing leaves its box or the frame",
            )
        } else {
            check(
                id,
                label,
                Status::Fail,
                problems
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; "),
            )
        });
    }
    let problems = match (&split.check, &split.error) {
        (Some(report), _) => overflows(report),
        (None, error) => vec![error.clone().unwrap_or_else(|| "not checked".into())],
    };
    checks.push(if problems.is_empty() {
        check(
            "fitsSplit",
            "Fits a short's split part (1080x864)",
            Status::Pass,
            "its portrait layout fits beside the camera",
        )
    } else {
        check(
            "fitsSplit",
            "Fits a short's split part (1080x864)",
            Status::Fail,
            format!(
                "in a part of a 9:16 short its portrait rules apply: {}",
                problems
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        )
    });

    checks.push(text_size(&[
        ("16:9", wide, false),
        ("9:16", tall, false),
        ("a short's split part", split, false),
        ("16:9 with long text", wide_long, true),
        ("9:16 with long text", tall_long, true),
    ]));
    checks.push(platform_bars(tall));
    let roles = Cell::BASE.style().roles(Cell::BASE.set);
    let colour = |id: &str| {
        let hex = match (contract, id) {
            // On the parts its colours are the roles it wore.
            (true, "accent") => Some(roles.accent.as_str()),
            (true, "background") => Some(roles.ground.as_str()),
            (true, "text") => Some(roles.ink.as_str()),
            _ => values.get(id).and_then(Value::as_str),
        };
        hex.and_then(|hex| crate::project::layout::parse_hex_rgb(hex).ok())
    };
    if let Some(kept) = accent_kept(
        colour("accent"),
        [colour("background"), colour("text")],
        (wide, wide_long),
        tall_long,
        split,
    ) {
        checks.push(kept);
    }

    // Follows the clip's length. A graphic that holds to the end (an end card) may stay shown.
    let holds = holds_end(&html);
    for (id, label, run, length_us) in [
        ("lengthShort", "Follows a 3 s length", wide, SHORT_US),
        ("lengthLong", "Follows an 8 s length", tall, LONG_US),
    ] {
        checks.push(timing(id, label, run, length_us, holds));
    }

    // Cut in and out where the app wants a cut, and marked an overlay only when it is one.
    checks.push(if super::has_own_entrance(&html) {
        own_entrance(result("c"))
    } else {
        cut(result("c"), wide)
    });
    checks.push(shape(wide, super::is_overlay(&html)));

    // Each string variable changes the picture.
    checks.push(if strings.is_empty() {
        check(
            "variables",
            "Text variables change the picture",
            Status::Warn,
            "it declares no string variables, so it can't take new text",
        )
    } else {
        let mut unchanged = Vec::new();
        for (n, decl) in strings.iter().enumerate() {
            let changed = result(&format!("v{n}"));
            let differs = wide.frames.len() >= 3
                && changed.frames.len() == 2
                && (differing_pixels(&wide.frames[1], &changed.frames[0]) >= CHANGED_PIXELS
                    || differing_pixels(&wide.frames[2], &changed.frames[1]) >= CHANGED_PIXELS);
            if !differs {
                unchanged.push(match &changed.error {
                    Some(error) => format!("{} (not rendered: {error})", decl.id),
                    None => decl.id.clone(),
                });
            }
        }
        if unchanged.is_empty() {
            check(
                "variables",
                "Text variables change the picture",
                Status::Pass,
                format!(
                    "{} each change it",
                    strings
                        .iter()
                        .map(|d| d.id.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )
        } else {
            check(
                "variables",
                "Text variables change the picture",
                Status::Fail,
                format!(
                    "another value of {} changes nothing on screen: show it (data-var-text or the script) or remove it",
                    unchanged.join(", ")
                ),
            )
        }
    });

    if contract {
        checks.push(matrix(&runs, &results, holds));
        checks.push(hold(
            &runs,
            &results,
            &source.manifest.verbs,
            super::root_has(&html, super::MEASURES_TIME_ATTR),
            super::root_has(&html, super::ACTS_ATTR),
        ));
    }
    let (words, needs) = reading_seconds(&values, &declared);
    checks.push(if needs > SHORT_US as f64 / 1e6 {
        check(
            "readingTime",
            "Time to read",
            Status::Warn,
            format!(
                "its {words} words need about {needs:.1} s on screen: give its clip at least that"
            ),
        )
    } else {
        check(
            "readingTime",
            "Time to read",
            Status::Pass,
            format!("its {words} words read in about {needs:.1} s"),
        )
    });

    let order = [
        "hyperframes",
        "matrix",
        "hold",
        "fitsWide",
        "fitsTall",
        "fitsSplit",
        "textSize",
        "platformBars",
        "accentKept",
        "lengthShort",
        "lengthLong",
        "cut",
        "overlay",
        "variables",
        "readingTime",
        "contract",
        "network",
        "brandColours",
        "portrait",
        "fixedText",
    ];
    checks.sort_by_key(|c| order.iter().position(|o| *o == c.id).unwrap_or(order.len()));
    let mut report = Report {
        passed: checks.iter().all(|c| c.status != Status::Fail),
        checks,
        source_hash: hash.clone(),
        checked_at: chrono::Utc::now().to_rfc3339(),
        seconds: (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        sheet: None,
    };

    let results_dir = results_dir(cache);
    std::fs::create_dir_all(&results_dir).map_err(|e| format!("{}: {e}", results_dir.display()))?;
    let mut tiles: Vec<(&str, Option<&RgbaImage>)> = vec![
        ("16:9", wide.frames.get(1)),
        ("16:9 long text", wide_long.frames.first()),
        ("9:16", tall.frames.get(1)),
        ("9:16 long", tall_long.frames.first()),
        ("Split part", split.frames.first()),
    ];
    if contract {
        tiles.push(("16:9 dark", result("wdc").frames.first()));
        tiles.push(("16:9 snappy", result("wls").frames.first()));
        tiles.push(("9:16 dark snappy", result("tds").frames.get(1)));
        for (n, [light, _]) in Cell::styles().into_iter().enumerate() {
            for key in [format!("wst{n}"), format!("tst{n}")] {
                tiles.push((light.colours, result(&key).frames.first()));
            }
        }
    }
    let sheet_path = results_dir.join(format!("{hash}.png"));
    contact_sheet(&tiles)
        .save(&sheet_path)
        .map_err(|e| format!("{}: {e}", sheet_path.display()))?;
    let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    let json = results_dir.join(format!("{hash}.json"));
    std::fs::write(&json, text).map_err(|e| format!("{}: {e}", json.display()))?;
    report.sheet = Some(sheet_path.to_string_lossy().into_owned());
    Ok(report)
}

/// The matrix's other cells (KIT-2): each copy's contrast, overflow and runtime errors, and its
/// 8 s copy's timing, named by cell and shape.
/// `holds` is whether the graphic holds to the end of its clip (`data-holds-end`).
fn matrix(runs: &[Run], results: &[RunResult], holds: bool) -> Check {
    const LABEL: &str = "Every palette set and motion pack";
    let mut problems = Vec::new();
    let mut warnings = Vec::new();
    let mut cells = 0;
    for (run, result) in runs.iter().zip(results) {
        let Some(cell) = run.cell.filter(|c| *c != Cell::BASE) else {
            continue;
        };
        cells += 1;
        let at = format!(
            "{} at {}",
            cell.label(),
            if run.split {
                "a split part"
            } else if run.size == TALL {
                "9:16"
            } else {
                "16:9"
            }
        );
        match (&result.check, &result.error) {
            (Some(report), _) => {
                // Lint too: in a cell, its errors are what stop the render.
                for section in ["lint", "runtime", "contrast"] {
                    problems.extend(
                        findings(report, section, "error")
                            .into_iter()
                            .map(|f| format!("{at}: {f}")),
                    );
                    warnings.extend(
                        findings(report, section, "warning")
                            .into_iter()
                            .map(|f| format!("{at}: {f}")),
                    );
                }
                problems.extend(overflows(report).into_iter().map(|f| format!("{at}: {f}")));
            }
            (None, error) => problems.push(format!(
                "{at}: {}",
                error.clone().unwrap_or_else(|| "not checked".into())
            )),
        }
        if run.length_us == LONG_US {
            let timed = timing("", "", result, LONG_US, holds);
            if timed.status == Status::Fail {
                problems.push(format!("{at}: {}", timed.reason));
            }
        }
    }
    problems.dedup();
    warnings.dedup();
    let list = |lines: &[String]| lines.iter().take(4).cloned().collect::<Vec<_>>().join("; ");
    if !problems.is_empty() {
        check("matrix", LABEL, Status::Fail, list(&problems))
    } else if !warnings.is_empty() {
        check("matrix", LABEL, Status::Warn, list(&warnings))
    } else {
        check(
            "matrix",
            LABEL,
            Status::Pass,
            format!(
                "light and dark, calm and snappy, every built-in style, 16:9 and 9:16: {} more copies fit, read and time right",
                cells
            ),
        )
    }
}

/// Every move done before the hold: each 8 s copy changes at most `HOLD_STILL_MAX` of the
/// frame between 4 s and 6 s, unless it idles on purpose (the `idle` verb) or measures
/// time ([`super::MEASURES_TIME_ATTR`]).
fn hold(
    runs: &[Run],
    results: &[RunResult],
    verbs: &[String],
    measures_time: bool,
    acts: bool,
) -> Check {
    const LABEL: &str = "Motion done before the hold";
    if acts {
        return check(
            "hold",
            LABEL,
            Status::Pass,
            "it is a scene that acts to its end",
        );
    }
    if verbs.iter().any(|v| v == "idle") {
        return check(
            "hold",
            LABEL,
            Status::Pass,
            "it idles on purpose (the idle verb)",
        );
    }
    if measures_time {
        return check(
            "hold",
            LABEL,
            Status::Pass,
            "it measures time, so it moves to its end",
        );
    }
    let mut problems = Vec::new();
    for (run, result) in runs.iter().zip(results) {
        let Some(cell) = run.cell.filter(|_| run.length_us == LONG_US && !run.split) else {
            continue;
        };
        let (Some(a), Some(b)) = (result.frames.get(1), result.frames.get(2)) else {
            continue;
        };
        let moved = differing_pixels(a, b) as f64 / (a.width() * a.height()).max(1) as f64;
        if moved > HOLD_STILL_MAX {
            problems.push(format!(
                "{}: {:.1}% of the frame still changes between 4 s and 6 s of 8 s",
                cell.label(),
                moved * 100.0
            ));
        }
    }
    if problems.is_empty() {
        check(
            "hold",
            LABEL,
            Status::Pass,
            "every move ends before the hold, in each motion pack",
        )
    } else {
        check(
            "hold",
            LABEL,
            Status::Fail,
            format!(
                "{}: let each move finish, then hold until the exit; use m.idle for motion that should go on",
                problems.join("; ")
            ),
        )
    }
}

/// At 9:16, the shown frames keep words off where Shorts and TikTok draw their own bars and
/// buttons (the check before export measures the same on the short).
fn platform_bars(tall: &RunResult) -> Check {
    const LABEL: &str = "Words clear of a short's platform bars";
    if tall.frames.len() < 3 {
        return check(
            "platformBars",
            LABEL,
            Status::Warn,
            "not checked: the 9:16 frames were not rendered",
        );
    }
    let mut bands: Vec<&str> = Vec::new();
    for frame in &tall.frames[1..3] {
        for band in crate::mcp::graphic_checks::platform_bands_in(frame) {
            if !bands.contains(&band) {
                bands.push(band);
            }
        }
    }
    if bands.is_empty() {
        check(
            "platformBars",
            LABEL,
            Status::Pass,
            "at 9:16 its words sit between 8% and 80% of the height, off the edges and buttons",
        )
    } else {
        check(
            "platformBars",
            LABEL,
            Status::Warn,
            format!(
                "at 9:16 words sit under {}: keep them between 8% and 80% of the height, 5% in \
                 from the sides and, below the middle, off the right 12%",
                bands.join(", ")
            ),
        )
    }
}

/// The share of `frame` that wears `colour`: opaque pixels within a little of it.
fn wearing(frame: &RgbaImage, colour: [u8; 3]) -> f64 {
    let total = (frame.width() as u64 * frame.height() as u64).max(1);
    let near = frame
        .pixels()
        .filter(|p| p.0[3] >= 200 && (0..3).all(|i| p.0[i].abs_diff(colour[i]) <= 24))
        .count() as u64;
    near as f64 / total as f64
}

/// Whether what the graphic draws in its accent at 16:9 (a bar, a line, a mark) is still there
/// at 9:16 and in a short's split part: a portrait rule that collapses a part to nothing passes
/// every fit check, as nothing overflows. `None` when the accent can't be told apart (no
/// accent, or one close to the background or text) or the graphic hardly uses it.
fn accent_kept(
    accent: Option<[u8; 3]>,
    others: [Option<[u8; 3]>; 2],
    (wide, wide_long): (&RunResult, &RunResult),
    tall_long: &RunResult,
    split: &RunResult,
) -> Option<Check> {
    const LABEL: &str = "Its accent parts show at 9:16";
    let accent = accent?;
    let close = |other: [u8; 3]| (0..3).all(|i| accent[i].abs_diff(other[i]) <= 48);
    if others.into_iter().flatten().any(close) {
        return None;
    }
    // Each shape against 16:9 at the same moment of a clip as long, with the same text: the
    // middle of a 3 s one (the split part with its own text, 9:16 with long text).
    let pairs = [
        (
            wide.frames.get(1),
            split.frames.first(),
            "in a short's split part",
        ),
        (
            wide_long.frames.first(),
            tall_long.frames.first(),
            "at 9:16",
        ),
    ];
    let mut judged = false;
    let mut lost = Vec::new();
    for (at_wide, other, which) in pairs {
        let (Some(at_wide), Some(other)) = (at_wide, other) else {
            continue;
        };
        let wide_share = wearing(at_wide, accent);
        if wide_share < ACCENT_MIN {
            continue;
        }
        judged = true;
        let share = wearing(other, accent);
        if share < wide_share * ACCENT_KEPT {
            lost.push(format!(
                "{which} ({:.1}% of the frame against {:.1}% at 16:9)",
                share * 100.0,
                wide_share * 100.0
            ));
        }
    }
    if !judged {
        return None;
    }
    Some(if lost.is_empty() {
        check(
            "accentKept",
            LABEL,
            Status::Pass,
            "what it draws in the accent at 16:9 shows at 9:16 and in a split part too",
        )
    } else {
        check(
            "accentKept",
            LABEL,
            Status::Warn,
            format!(
                "what it draws in the accent at 16:9 is gone {}: a portrait rule may squeeze a \
                 part to nothing (a flex: 1 item in a column has no height); give it a size",
                lost.join(" and ")
            ),
        )
    })
}

/// Whether the root composition element says the graphic holds to the end of its clip
/// (`data-holds-end`, as an end card does): its last frame may stay covered.
pub fn holds_end(html: &str) -> bool {
    let Some(at) = super::root_at(html) else {
        return false;
    };
    let start = html[..at].rfind('<').unwrap_or(0);
    let end = html[at..].find('>').map_or(html.len(), |e| at + e);
    html[start..end].contains("data-holds-end")
}

/// Whether `run`'s stills (at the start, half, three quarters and the last frame of
/// `length_us`) start and end see-through with the card shown in between; with `holds_end`
/// the last frame may stay covered.
fn timing(id: &str, label: &str, run: &RunResult, length_us: u64, holds_end: bool) -> Check {
    if run.frames.len() < 4 {
        return check(
            id,
            label,
            Status::Fail,
            run.error
                .clone()
                .unwrap_or_else(|| "its stills were not made".into()),
        );
    }
    let at = times(length_us, &[0.0, 0.5, 0.75], true);
    let mut problems = Vec::new();
    let covered = coverage(&run.frames[0], 96);
    if covered > SEE_THROUGH_MAX {
        problems.push(format!(
            "the first frame is {:.0}% covered: fade the card in from nothing",
            covered * 100.0
        ));
    }
    for n in [1, 2] {
        // A 3 s graphic may have faded out a little before three quarters.
        if n == 2 && length_us < LONG_US {
            continue;
        }
        let shown = coverage(&run.frames[n], 200);
        if shown < SHOWN_MIN {
            problems.push(format!(
                "nothing shows at {:.1} s: time it from the root's data-duration, not fixed times",
                at[n]
            ));
        }
    }
    let last = coverage(&run.frames[3], 96);
    if last > SEE_THROUGH_MAX && !holds_end {
        problems.push(format!(
            "the last frame ({:.2} s) is {:.0}% covered: fade out by the end of data-duration",
            at[3],
            last * 100.0
        ));
    }
    if problems.is_empty() {
        check(
            id,
            label,
            Status::Pass,
            if holds_end {
                "see-through at the start, shown from then on (it holds to the end)"
            } else {
                "see-through at both ends, shown in between"
            },
        )
    } else {
        check(id, label, Status::Fail, problems.join("; "))
    }
}

/// Whether `cut`'s stills (the first frame, the middle and the last, rendered with
/// `data-entrance="cut"`) show the card whole at both ends: a graphic that fills the frame never
/// eases, so it must not fade or slide in when the app cuts it in. `eased` is the 16:9 run whose
/// middle still says how much the card covers.
/// A graphic that brings itself in and out ([`super::OWN_ENTRANCE_ATTR`]), cut in: shown in
/// the middle, gone by its last frame.
fn own_entrance(cut: &RunResult) -> Check {
    let (id, label) = ("cut", "Brings itself in and out");
    if cut.frames.len() < 3 {
        return check(
            id,
            label,
            Status::Fail,
            cut.error
                .clone()
                .unwrap_or_else(|| "its stills were not made".into()),
        );
    }
    let shown = coverage(&cut.frames[1], 200);
    let last = coverage(&cut.frames[2], 96);
    if shown < SHOWN_MIN {
        check(
            id,
            label,
            Status::Fail,
            format!(
                "it says data-own-entrance but shows only {:.1}% of the frame halfway through",
                shown * 100.0
            ),
        )
    } else if last > SEE_THROUGH_MAX {
        check(
            id,
            label,
            Status::Fail,
            format!(
                "it says data-own-entrance but {:.1}% of its last frame is still covered: leave by the clip's end",
                last * 100.0
            ),
        )
    } else {
        check(
            id,
            label,
            Status::Pass,
            "shown halfway through and gone by its last frame, by its own move",
        )
    }
}

fn cut(cut: &RunResult, eased: &RunResult) -> Check {
    let (id, label) = ("cut", "Cuts in and out");
    if cut.frames.len() < 3 {
        return check(
            id,
            label,
            Status::Fail,
            cut.error
                .clone()
                .unwrap_or_else(|| "its stills were not made".into()),
        );
    }
    let shown = eased
        .frames
        .get(1)
        .map_or_else(|| coverage(&cut.frames[1], 200), |f| coverage(f, 200));
    let need = (shown * CUT_SHOWN_SHARE).max(SHOWN_MIN);
    let mut problems = Vec::new();
    for (frame, which) in [(&cut.frames[0], "first"), (&cut.frames[2], "last")] {
        let covered = coverage(frame, 96);
        if covered < need {
            problems.push(format!(
                "with data-entrance=\"cut\" the {which} frame is {:.0}% covered (the card covers {:.0}%)",
                covered * 100.0,
                shown * 100.0
            ));
        }
    }
    if problems.is_empty() {
        check(
            id,
            label,
            Status::Pass,
            "shown whole on its first and last frames when the app cuts it in",
        )
    } else {
        check(
            id,
            label,
            Status::Fail,
            format!(
                "{}: fade or slide the card in and out only when root.dataset.entrance is \"ease\"; otherwise show it whole from the first frame to the last",
                problems.join("; ")
            ),
        )
    }
}

/// Whether the graphic's `data-overlay` mark matches how much of the frame its card covers in
/// `eased`'s middle still: a graphic that fills the frame never eases, so it must not say it is
/// an overlay; one that covers only part of it should, so it eases over the full-screen camera.
fn shape(eased: &RunResult, overlay: bool) -> Check {
    let (id, label) = ("overlay", "Full screen or overlay");
    let Some(middle) = eased.frames.get(1) else {
        return check(id, label, Status::Fail, "its stills were not made");
    };
    let shown = coverage(middle, 200);
    let percent = shown * 100.0;
    if overlay && shown >= FILLS_MIN {
        check(
            id,
            label,
            Status::Fail,
            format!(
                "it covers {percent:.0}% of the frame but says data-overlay: a graphic that fills the frame never eases, so remove data-overlay"
            ),
        )
    } else if !overlay && shown < OVERLAY_MAX {
        check(
            id,
            label,
            Status::Warn,
            format!(
                "it covers {percent:.0}% of the frame: if it is an overlay (a lower third, a callout), put data-overlay on the root so it eases over the full-screen camera"
            ),
        )
    } else if overlay {
        check(
            id,
            label,
            Status::Pass,
            format!(
                "an overlay ({percent:.0}% of the frame): it eases over the full-screen camera and cuts elsewhere"
            ),
        )
    } else {
        check(
            id,
            label,
            Status::Pass,
            format!("fills the frame ({percent:.0}%): it always cuts in and out"),
        )
    }
}

/// Stages and renders every run, `PARALLEL` at a time.
fn execute(
    paths: &runtime::RuntimePaths,
    dir: &Path,
    html: &str,
    work: &Path,
    runs: &[Run],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64, &str),
) -> Vec<RunResult> {
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let results: Mutex<Vec<Option<RunResult>>> =
        Mutex::new((0..runs.len()).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..PARALLEL.min(runs.len()) {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::SeqCst);
                let Some(run) = runs.get(index) else {
                    break;
                };
                let result = if cancel.load(Ordering::Relaxed) {
                    RunResult {
                        error: Some("Cancelled".into()),
                        ..Default::default()
                    }
                } else {
                    one_run(paths, dir, html, work, run, cancel)
                };
                results.lock().unwrap_or_else(|e| e.into_inner())[index] = Some(result);
                done.fetch_add(1, Ordering::SeqCst);
            });
        }
        let mut shown = usize::MAX;
        loop {
            let finished = done.load(Ordering::SeqCst);
            if finished != shown {
                shown = finished;
                progress(
                    finished as f64 / runs.len() as f64,
                    &format!("Checking the graphic: {finished} of {} renders", runs.len()),
                );
            }
            if finished >= runs.len() {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
    results
        .into_inner()
        .unwrap_or_else(|e| e.into_inner())
        .into_iter()
        .map(Option::unwrap_or_default)
        .collect()
}

fn one_run(
    paths: &runtime::RuntimePaths,
    dir: &Path,
    html: &str,
    work: &Path,
    run: &Run,
    cancel: &AtomicBool,
) -> RunResult {
    let stage = work.join(&run.key);
    let stills = work.join(format!("{}-s", run.key));
    let staged = (|| {
        render::copy_dir(dir, &stage)?;
        let sized = super::size_composition(
            html,
            run.size.0,
            run.size.1,
            run.length_us as f64 / 1e6,
            run.entrance,
        );
        let mut html = super::with_defaults(&sized, &run.values)?;
        // Its cell's look: the contract's variables and tokens, after its own defaults.
        let portrait = run.split || run.size.1 > run.size.0;
        if let Some(cell) = run.cell {
            let style = cell.style();
            let tune = style.graphics_for(portrait);
            html = super::look::inject_css(
                &html,
                &tune.css(&style.kit(), cell.set, &Default::default()),
            );
        }
        if run.split {
            let marked = super::with_root_attribute(&html, "data-mode", "split");
            html = super::as_split_part(&marked, run.size.0, run.size.1);
        }
        std::fs::write(stage.join(super::ENTRY), html).map_err(|e| e.to_string())?;
        // GSAP and three.js, when the composition loads them, beside it (fetched once).
        super::gsap::stage(&stage, cancel)?;
        super::three::stage(&stage, cancel)?;
        // Its cell's palette set, type and motion pack (the numbers motion.js reads).
        if let Some(cell) = run.cell {
            let style = cell.style();
            let tune = style.graphics_for(portrait);
            let motion = style.kit().motion.script_block(tune.speed, tune.energy);
            crate::style::brand::stage(&style, &motion, &stage)?;
        }
        Ok(())
    })();
    if let Err(error) = staged {
        return RunResult {
            error: Some(error),
            ..Default::default()
        };
    }
    let mut result = RunResult::default();
    if run.check {
        let mut args: Vec<OsString> = vec![
            "check".into(),
            stage.clone().into(),
            "--json".into(),
            "--frame-check".into(),
        ];
        if !run.contrast {
            args.push("--no-contrast".into());
        }
        match run_cli(paths, args, cancel) {
            Ok((_, stdout, stderr)) => {
                match stdout
                    .find('{')
                    .and_then(|at| serde_json::from_str::<Value>(&stdout[at..]).ok())
                {
                    Some(report) => result.check = Some(report),
                    None => result.error = Some(tail(&stderr, &stdout)),
                }
            }
            Err(error) => result.error = Some(error),
        }
    }
    let at = run
        .at
        .iter()
        .map(|t| format!("{t:.3}"))
        .collect::<Vec<_>>()
        .join(",");
    let args: Vec<OsString> = vec![
        "snapshot".into(),
        stage.into(),
        "--output".into(),
        stills.clone().into(),
        "--at".into(),
        at.into(),
        "--no-end".into(),
        // Never send frames to a vision model, whatever is in the environment.
        "--describe".into(),
        "false".into(),
    ];
    match run_cli(paths, args, cancel) {
        Ok((ok, stdout, stderr)) => {
            let mut pngs: Vec<PathBuf> = std::fs::read_dir(&stills)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("frame-") && n.ends_with(".png"))
                })
                .collect();
            pngs.sort();
            for png in pngs {
                match image::open(&png) {
                    Ok(frame) => result.frames.push(frame.to_rgba8()),
                    Err(e) => {
                        result
                            .error
                            .get_or_insert(format!("{}: {e}", png.display()));
                    }
                }
            }
            if result.frames.len() != run.at.len() {
                result.error.get_or_insert(if ok {
                    format!(
                        "{} of {} stills were made",
                        result.frames.len(),
                        run.at.len()
                    )
                } else {
                    tail(&stderr, &stdout)
                });
            }
        }
        Err(error) => {
            result.error.get_or_insert(error);
        }
    }
    result
}

/// The last lines of a failed command's output, for a reason.
fn tail(stderr: &str, stdout: &str) -> String {
    let text = render::strip_ansi(&format!("{stderr}\n{stdout}"));
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.contains("[INFO]") && !l.starts_with("[hyperframes]"))
        .collect();
    let start = lines.len().saturating_sub(4);
    let joined = lines[start..].join(" / ");
    if joined.is_empty() {
        "HyperFrames stopped without saying why".into()
    } else {
        joined
    }
}

/// Runs the pinned HyperFrames with `args`: (succeeded, stdout, stderr).
/// Stills of the composition staged in `stage` at `at` (seconds, comma-separated) as PNGs in
/// `output`.
pub fn snapshot(
    paths: &runtime::RuntimePaths,
    stage: &Path,
    at: &str,
    output: &Path,
    cancel: &AtomicBool,
) -> Result<(), String> {
    let args: Vec<OsString> = vec![
        "snapshot".into(),
        stage.into(),
        "--output".into(),
        output.into(),
        "--at".into(),
        at.into(),
        "--no-end".into(),
        // Never send frames to a vision model, whatever is in the environment.
        "--describe".into(),
        "false".into(),
    ];
    let (ok, stdout, stderr) = run_cli_with(paths, args, still_env(stage), cancel)?;
    if ok {
        Ok(())
    } else {
        Err(tail(&stderr, &stdout))
    }
}

/// Stills of a flat graphic are drawn without the graphics card (UI-22): the renderer otherwise
/// starts a browser first just to see whether it can use one, about 2 s of every run. A 3D
/// graphic keeps the choice, since it draws far faster on the card.
fn still_env(stage: &Path) -> &'static [(&'static str, &'static str)] {
    let html = std::fs::read_to_string(stage.join(super::ENTRY)).unwrap_or_default();
    if html.contains(super::three::MODULE) || html.contains("webgl") {
        &[]
    } else {
        &[("PRODUCER_BROWSER_GPU_MODE", "software")]
    }
}

fn run_cli(
    paths: &runtime::RuntimePaths,
    args: Vec<OsString>,
    cancel: &AtomicBool,
) -> Result<(bool, String, String), String> {
    run_cli_with(paths, args, &[], cancel)
}

fn run_cli_with(
    paths: &runtime::RuntimePaths,
    args: Vec<OsString>,
    env: &[(&str, &str)],
    cancel: &AtomicBool,
) -> Result<(bool, String, String), String> {
    let mut command = Command::new(&paths.node);
    command.envs(env.iter().copied());
    command
        .arg(&paths.cli)
        .args(args)
        .env("HYPERFRAMES_BROWSER_PATH", &paths.chrome)
        .env("HYPERFRAMES_FONT_CACHE_DIR", paths.cache.join("fonts"))
        .env("HYPERFRAMES_NO_TELEMETRY", "1")
        .env("HYPERFRAMES_SKIP_SKILLS", "1")
        .env("NO_COLOR", "1")
        .env_remove("GEMINI_API_KEY")
        .env("PATH", runtime::render_path()?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Ok(ffmpeg) = crate::media::ffmpeg::ffmpeg_path() {
        command.env("HYPERFRAMES_FFMPEG_PATH", ffmpeg);
    }
    if let Ok(ffprobe) = crate::media::ffmpeg::ffprobe_path() {
        command.env("HYPERFRAMES_FFPROBE_PATH", ffprobe);
    }
    runtime::hide_window(&mut command);
    let mut child = command
        .spawn_tied()
        .map_err(|e| format!("Could not start the graphics renderer: {e}"))?;
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_string(&mut text);
            }
            text
        })
    };
    let stdout = read(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let stderr = read(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if cancel.load(Ordering::Relaxed) || started.elapsed() > RUN_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(if cancel.load(Ordering::Relaxed) {
                "Cancelled".into()
            } else {
                "HyperFrames took too long".into()
            });
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let stdout = stdout.join().unwrap_or_default();
    let stderr = stderr.join().unwrap_or_default();
    Ok((status.success(), stdout, stderr))
}

/// The tiles side by side over a checkerboard (so see-through parts show), each 270 px high
/// with its label above.
pub(crate) fn contact_sheet(tiles: &[(&str, Option<&RgbaImage>)]) -> RgbaImage {
    const HEIGHT: u32 = 270;
    const GAP: u32 = 12;
    const LABEL: u32 = 26;
    let sized: Vec<(&str, RgbaImage)> = tiles
        .iter()
        .map(|(label, frame)| {
            let tile = match frame {
                Some(frame) => {
                    let width = ((frame.width() as f64 * HEIGHT as f64
                        / frame.height().max(1) as f64)
                        .round() as u32)
                        .max(1);
                    image::imageops::resize(
                        *frame,
                        width,
                        HEIGHT,
                        image::imageops::FilterType::Triangle,
                    )
                }
                // Not rendered: a dark red square.
                None => RgbaImage::from_pixel(HEIGHT, HEIGHT, Rgba([90, 20, 20, 255])),
            };
            (*label, tile)
        })
        .collect();
    let width = GAP + sized.iter().map(|(_, t)| t.width() + GAP).sum::<u32>();
    let height = GAP + LABEL + HEIGHT + GAP;
    let mut sheet = RgbaImage::from_pixel(width, height, Rgba([24, 24, 27, 255]));
    let mut x = GAP;
    for (label, tile) in &sized {
        let y = GAP + LABEL;
        for ty in 0..tile.height() {
            for tx in 0..tile.width() {
                let checker = if ((tx / 10) + (ty / 10)) % 2 == 0 {
                    63
                } else {
                    82
                };
                let p = tile.get_pixel(tx, ty).0;
                let a = p[3] as u32;
                let mix = |c: u8| ((c as u32 * a + checker * (255 - a)) / 255) as u8;
                sheet.put_pixel(x + tx, y + ty, Rgba([mix(p[0]), mix(p[1]), mix(p[2]), 255]));
            }
        }
        draw_text(&mut sheet, x, GAP + LABEL - 8, label, 16.0);
        x += tile.width() + GAP;
    }
    sheet
}

/// Light text with its baseline at `baseline`.
fn draw_text(image: &mut RgbaImage, x: u32, baseline: u32, text: &str, size: f32) {
    let font = crate::captions::font();
    let mut pen = x as f32;
    for c in text.chars() {
        let (metrics, coverage) = font.rasterize(c, size);
        let gx = (pen + metrics.xmin as f32).round() as i64;
        let gy = baseline as i64 - metrics.height as i64 - metrics.ymin as i64;
        for row in 0..metrics.height {
            for col in 0..metrics.width {
                let (px, py) = (gx + col as i64, gy + row as i64);
                if px < 0 || py < 0 || px >= image.width() as i64 || py >= image.height() as i64 {
                    continue;
                }
                let a = coverage[row * metrics.width + col] as u32;
                let under = image.get_pixel(px as u32, py as u32).0;
                let mix = |c: u8| ((c as u32 * (255 - a) + 228 * a) / 255) as u8;
                image.put_pixel(
                    px as u32,
                    py as u32,
                    Rgba([mix(under[0]), mix(under[1]), mix(under[2]), 255]),
                );
            }
        }
        pen += metrics.advance_width;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decls(json: Value) -> Vec<VariableDecl> {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn only_flat_stills_skip_the_graphics_card() {
        let stage = tempfile::tempdir().unwrap();
        for template in super::super::templates::all() {
            std::fs::write(stage.path().join(super::super::ENTRY), template.html()).unwrap();
            let threed = ["scene-title", "device", "picture"].contains(&template.name);
            assert_eq!(
                still_env(stage.path()).is_empty(),
                threed,
                "{}",
                template.name
            );
        }
    }

    #[test]
    fn the_bundled_templates_pass_the_file_checks() {
        for template in super::super::templates::all() {
            let files = vec![("index.html".to_string(), template.html().to_string())];
            for c in static_checks(template.html(), &files, &[]) {
                // Drawn from the frame's own size, whatever its shape: no block to write.
                let drawn = [
                    "lightning",
                    "flash-cut",
                    "energy-burst",
                    "scratch-hit",
                    "arrow",
                ];
                if c.id == "portrait" && drawn.contains(&template.name) {
                    continue;
                }
                assert_eq!(
                    c.status,
                    Status::Pass,
                    "{} {}: {}",
                    template.name,
                    c.id,
                    c.reason
                );
            }
        }
    }

    /// A graphic on the parts with `extra` in its style and `script` in its script.
    fn on_parts(extra: &str, script: &str) -> String {
        format!(
            r#"<html><head><style>
  .card {{ background: var(--color-surface, #fff); color: var(--color-ink); }}
  {extra}
</style>
<script src="gsap.min.js"></script><script src="motion.js"></script></head>
<body><div data-composition-id="graphic"><div class="card">Hi</div></div>
<script>
  const m = AeroMotion.timeline();
  m.enter(".card");
  {script}
  m.done();
</script></body></html>"#
        )
    }

    #[test]
    fn a_raw_colour_font_or_ease_on_the_parts_fails_with_its_line() {
        let check = |html: &str, signature: &[Signature]| {
            let files = vec![
                ("index.html".to_string(), html.to_string()),
                // Shipped libraries are not the graphic's own.
                (
                    "gsap.min.js".to_string(),
                    "x={ease:\"power1.out\",c:\"#123456\"}".into(),
                ),
                ("motion.js".to_string(), "e={ease:\"expo.out\"}".into()),
            ];
            contract_check(html, &files, signature)
        };
        // The fallback inside var() is fine, and so is a clean graphic.
        let clean = on_parts("", "");
        assert_eq!(
            check(&clean, &[]).status,
            Status::Pass,
            "{}",
            check(&clean, &[]).reason
        );

        let hex = on_parts(".rule { border-top: 2px solid #E11D48; }", "");
        let failed = check(&hex, &[]);
        assert_eq!(failed.status, Status::Fail);
        assert!(
            failed.reason.contains("index.html:3: colour #E11D48"),
            "{}",
            failed.reason
        );

        let ease = on_parts(
            "",
            "gsap.to(\".card\", { y: 10, ease: \"elastic.out(1, 0.3)\" });",
        );
        let failed = check(&ease, &[]);
        assert_eq!(failed.status, Status::Fail);
        assert!(
            failed
                .reason
                .contains("index.html:10: ease elastic.out(1, 0.3)"),
            "{}",
            failed.reason
        );

        let font = on_parts("h1 { font-family: \"Bebas Neue\", sans-serif; }", "");
        assert!(
            check(&font, &[]).reason.contains("font Bebas Neue"),
            "{}",
            check(&font, &[]).reason
        );
        let curve = on_parts(
            ".a { transition: opacity 1s cubic-bezier(0.1, 0.2, 0.3, 1); }",
            "",
        );
        assert!(check(&curve, &[])
            .reason
            .contains("ease cubic-bezier(0.1, 0.2, 0.3, 1)"));
        let svg = on_parts("", "").replace(
            "<div class=\"card\">",
            "<svg><rect fill=\"#00ff00\"/></svg><div class=\"card\">",
        );
        assert!(
            check(&svg, &[]).reason.contains("colour #00ff00"),
            "{}",
            check(&svg, &[]).reason
        );
        // A comment and a linear ease are not raw values.
        let fine = on_parts(
            "/* was #ff0000 */",
            "// ease: \"bounce.out\"\n  gsap.to(\".card\", { x: 1, ease: \"none\" });",
        );
        assert_eq!(
            check(&fine, &[]).status,
            Status::Pass,
            "{}",
            check(&fine, &[]).reason
        );

        // A signature mark keeps it, with why.
        let mark = |m: &str| Signature {
            mark: m.into(),
            why: "the brand's red".into(),
        };
        assert_eq!(check(&hex, &[mark("#e11d48")]).status, Status::Pass);
        assert_eq!(
            check(&ease, &[mark("ease: elastic.out(1, 0.3)")]).status,
            Status::Pass
        );
        assert_eq!(check(&hex, &[mark("#000000")]).status, Status::Fail);

        // Off the parts it fails too.
        let old =
            "<html><body><div data-composition-id=\"g\" style=\"color:#fff\"></div></body></html>";
        assert_eq!(contract_check(old, &[], &[]).status, Status::Fail);
    }

    #[test]
    fn assigned_colours_font_shorthands_and_colour_names_are_raw() {
        let raw = |extra: &str, script: &str| {
            let html = on_parts(extra, script);
            raw_values(&[("index.html".to_string(), html)], &[])
        };
        let found = raw(
            "",
            "document.querySelector(\".card\").style.color = \"#ff0000\";",
        );
        assert!(
            found.iter().any(|f| f.ends_with("colour #ff0000")),
            "{found:?}"
        );
        let found = raw("", "ctx.fillStyle = 'rgb(1, 2, 3)';");
        assert!(
            found.iter().any(|f| f.ends_with("colour rgb(1, 2, 3)")),
            "{found:?}"
        );
        // A comparison is not an assignment.
        assert!(raw("", "if (el.style.color == \"#ff0000\") {}").is_empty());

        let found = raw("h1 { font: 700 4vmin/1.1 \"Bebas Neue\", sans-serif; }", "");
        assert!(
            found.iter().any(|f| f.ends_with("font Bebas Neue")),
            "{found:?}"
        );
        assert!(raw(
            "h1 { font: 700 var(--type-title) var(--type-font-title); }",
            ""
        )
        .is_empty());
        assert!(raw("h1 { font: inherit; }", "").is_empty());

        let found = raw(".a { color: white; background-color: navy; }", "");
        assert!(
            found.iter().any(|f| f.ends_with("colour white"))
                && found.iter().any(|f| f.ends_with("colour navy")),
            "{found:?}"
        );
        let found = raw("", "gsap.set(\".card\", { backgroundColor: \"crimson\" });");
        assert!(
            found.iter().any(|f| f.ends_with("colour crimson")),
            "{found:?}"
        );
        // Names that are not colours, and colours a mark keeps.
        assert!(raw(".a { color: currentColor; background: transparent; }", "").is_empty());
        let html = on_parts(".a { color: white; }", "");
        let kept = raw_values(
            &[("index.html".to_string(), html)],
            &[Signature {
                mark: "white text on the photo".into(),
                why: "it sits on a picture".into(),
            }],
        );
        assert!(kept.is_empty(), "{kept:?}");
    }

    #[test]
    fn blank_is_written_on_the_parts() {
        let blank = super::super::templates::find("blank").unwrap();
        assert!(on_contract(blank.html()));
        // Its usage note names every verb; it calls only these.
        assert_eq!(
            crate::style::parts::verbs_in(blank.html()),
            ["enter", "exit", "reveal"]
        );
        let files = vec![("index.html".to_string(), blank.html().to_string())];
        let c = contract_check(blank.html(), &files, &[]);
        assert_eq!(c.status, Status::Pass, "{}", c.reason);
    }

    fn frame(fill: u8, dots: u32) -> RgbaImage {
        let mut image = RgbaImage::from_pixel(100, 100, Rgba([fill, fill, fill, 255]));
        for n in 0..dots {
            image.put_pixel(n % 100, n / 100, Rgba([255, 0, 0, 255]));
        }
        image
    }

    fn tall_run(cell: Cell) -> Run {
        Run {
            key: "t".into(),
            size: TALL,
            length_us: LONG_US,
            values: Map::new(),
            check: true,
            contrast: true,
            entrance: super::super::Entrance::Ease,
            split: false,
            cell: Some(cell),
            at: times(LONG_US, &[0.0, 0.5, 0.75], true),
        }
    }

    #[test]
    fn motion_still_going_in_the_hold_fails_by_cell() {
        let snappy = Cell::OTHERS[1].1;
        let runs = vec![tall_run(Cell::BASE), tall_run(snappy)];
        let see_through = RgbaImage::new(100, 100);
        let results = vec![
            RunResult {
                frames: vec![
                    see_through.clone(),
                    frame(40, 0),
                    frame(40, 0),
                    see_through.clone(),
                ],
                ..Default::default()
            },
            RunResult {
                frames: vec![
                    see_through.clone(),
                    frame(40, 0),
                    frame(40, 300),
                    see_through,
                ],
                ..Default::default()
            },
        ];
        let c = hold(&runs, &results, &[], false, false);
        assert_eq!(c.status, Status::Fail);
        assert!(
            c.reason.contains("light, snappy: 3.0%") && !c.reason.contains("calm"),
            "{}",
            c.reason
        );
        assert_eq!(
            hold(&runs, &results, &["idle".into()], false, false).status,
            Status::Pass
        );
        assert_eq!(hold(&runs, &results, &[], true, false).status, Status::Pass);
        assert_eq!(hold(&runs, &results, &[], false, true).status, Status::Pass);
        assert_eq!(
            hold(&runs[..1], &results[..1], &[], false, false).status,
            Status::Pass
        );
    }

    #[test]
    fn the_matrix_names_the_cell_and_shape_that_failed() {
        let dark = Cell::OTHERS[0].1;
        let mut wide = tall_run(dark);
        wide.size = WIDE;
        wide.length_us = SHORT_US;
        let runs = vec![tall_run(Cell::BASE), wide];
        let report = serde_json::json!({
            "contrast": { "findings": [ { "severity": "error", "message": "ink on ground 1.4:1" } ] }
        });
        let results = vec![
            RunResult::default(),
            RunResult {
                check: Some(report),
                ..Default::default()
            },
        ];
        let c = matrix(&runs, &results, false);
        assert_eq!(c.status, Status::Fail, "{}", c.reason);
        assert!(c.reason.starts_with("dark, calm at 16:9: "), "{}", c.reason);
        let clean = vec![
            RunResult::default(),
            RunResult {
                check: Some(serde_json::json!({ "layout": { "samples": [{}] } })),
                ..Default::default()
            },
        ];
        let c = matrix(&runs, &clean, false);
        assert_eq!(c.status, Status::Pass, "{}", c.reason);
    }

    #[test]
    fn reading_time_counts_words_and_the_motion() {
        let declared = decls(serde_json::json!([
            {"id":"title","type":"string","default":""},
            {"id":"accent","type":"color","default":"#fff"}
        ]));
        let mut values = Map::new();
        values.insert("title".into(), Value::String("one two three".into()));
        let (words, seconds) = reading_seconds(&values, &declared);
        assert_eq!(words, 3);
        // 1 s to read, 0.7 + 0.35 + 2 × 0.09 s of motion.
        assert!((seconds - 2.23).abs() < 0.01, "{seconds}");
    }

    #[test]
    fn a_3d_graphic_draws_from_the_seek_with_flat_type() {
        let status = |code: &str| {
            three_check(&[("index.html".to_string(), code.to_string())]).map(|c| c.status)
        };
        let seeks = r#"<script type="module">import * as THREE from "three";
window.addEventListener("hf-seek", (e) => draw(e.detail.time));</script>"#;
        assert_eq!(status(seeks), Some(Status::Pass));
        // No seek listener, or a clock of its own: the render would freeze or differ each time.
        assert_eq!(
            status(r#"<script type="module">import * as THREE from "three";</script>"#),
            Some(Status::Fail)
        );
        assert_eq!(
            status(&format!(
                "{seeks}<script>requestAnimationFrame(loop)</script>"
            )),
            Some(Status::Fail)
        );
        assert_eq!(
            status(&format!("{seeks}<script>new TextGeometry('Hi')</script>")),
            Some(Status::Warn)
        );
        // A graphic without three.js gets no such check.
        assert_eq!(status("<script>requestAnimationFrame(loop)</script>"), None);
        for name in ["scene-title", "device"] {
            let html = super::super::templates::find(name).unwrap().html();
            assert_eq!(status(html), Some(Status::Pass), "{name}");
        }
    }

    #[test]
    fn the_network_and_missing_colours_fail() {
        let html = r#"<html><body><script src="https://cdn.example.com/gsap.js"></script>
            <svg xmlns="http://www.w3.org/2000/svg"></svg>
            <div style="background:url(//fonts.example.com/a.png)"></div></body></html>"#;
        let checks = static_checks(html, &[("index.html".into(), html.into())], &[]);
        let by = |id: &str| checks.iter().find(|c| c.id == id).unwrap();
        assert_eq!(by("network").status, Status::Fail);
        assert!(
            by("network").reason.contains("cdn.example.com"),
            "{}",
            by("network").reason
        );
        assert!(by("network").reason.contains("//fonts.example.com"));
        assert!(!by("network").reason.contains("w3.org"));
        assert_eq!(by("brandColours").status, Status::Fail);
        assert!(by("brandColours").reason.contains("roles"));
        assert_eq!(by("portrait").status, Status::Warn);
    }

    #[test]
    fn fixed_text_is_text_no_variable_or_script_fills() {
        let html = r#"<html data-composition-variables='[]'><head><style>h1{}</style></head>
            <body><div id="root" data-composition-id="g">
              <h1 data-var-text="title">Filled</h1>
              <div class="tag">NEW</div>
              <span id="count">Step 3</span>
              <!-- a note -->
              <img src="logo.png"><p>Made by <b>us</b></p>
            </div><script>document.getElementById("count").textContent = "x";</script></body></html>"#;
        assert_eq!(fixed_text(html), vec!["NEW", "Made by", "us"]);
    }

    #[test]
    fn long_values_keep_their_lines_and_grow() {
        assert_eq!(long_value("Part 2"), "Part 2 Part 2 Part 2 Part");
        let items = long_value("Install the tools\nRun it");
        assert_eq!(items.lines().count(), 2);
        assert!(items.lines().all(|l| l.chars().count() >= 24), "{items}");
        assert!(long_value("").starts_with("Configure the continuous"));
        assert!(long_value(&"word ".repeat(100)).chars().count() <= 145);
        assert_eq!(other_value("a\nb\nc", "Title").lines().count(), 3);
    }

    #[test]
    fn defaults_are_set_in_the_declarations() {
        let html = r#"<html data-composition-variables='[{"id":"title","type":"string","default":"Hi"},{"id":"n","type":"number","default":1}]'>"#;
        let values = serde_json::json!({"title": "It's <b> & \"quoted\"", "n": 4});
        let staged = super::super::with_defaults(html, values.as_object().unwrap()).unwrap();
        let declared = super::super::parse_declarations(&staged).unwrap();
        assert_eq!(declared[0].default, values["title"]);
        assert_eq!(declared[1].default, 4);
        assert!(staged.ends_with("'>"), "{staged}");
        // A double-quoted attribute stays one.
        let double = "<html data-composition-variables=\"[{&quot;id&quot;:&quot;t&quot;,&quot;type&quot;:&quot;string&quot;,&quot;default&quot;:&quot;a&quot;}]\">";
        let staged = super::super::with_defaults(double, values.as_object().unwrap()).unwrap();
        assert!(staged.contains("&quot;id&quot;"));
    }

    #[test]
    fn coverage_and_differences_are_counted() {
        let mut frame = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0]));
        assert_eq!(coverage(&frame, 96), 0.0);
        for x in 0..10 {
            frame.put_pixel(x, 0, Rgba([255, 255, 255, 255]));
        }
        assert!((coverage(&frame, 200) - 0.1).abs() < 1e-9);
        let blank = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0]));
        assert_eq!(differing_pixels(&frame, &blank), 10);
        assert_eq!(differing_pixels(&frame, &frame), 0);
        assert_eq!(differing_pixels(&frame, &RgbaImage::new(5, 5)), 100);
    }

    #[test]
    fn layout_overflows_and_errors_are_read_from_the_check() {
        let report = serde_json::json!({
            "lint": {"findings": [{"severity": "error", "code": "x", "message": "Bad root"}]},
            "layout": {"findings": [
                {"severity": "warning", "code": "canvas_overflow", "selector": "#title",
                 "message": "Text extends outside the composition canvas.", "text": "Long",
                 "fixHint": "Shrink it."},
                {"severity": "warning", "code": "low_coverage", "message": "fine"}
            ], "samples": [0.5, 1.0]}
        });
        let found = overflows(&report);
        assert_eq!(found.len(), 1);
        assert!(found[0].starts_with("#title Text extends") && found[0].contains("Shrink it."));
        assert_eq!(findings(&report, "lint", "error"), vec!["Bad root"]);
        // Lint errors stop HyperFrames before the browser: nothing measured is no pass.
        let skipped =
            serde_json::json!({"browserSkipped": true, "layout": {"findings": [], "samples": []}});
        assert!(overflows(&skipped)[0].starts_with("not measured"));
    }

    #[test]
    fn small_text_fails_and_only_long_text_warns() {
        let run = |code: &str| RunResult {
            check: Some(serde_json::json!({"craft": {"findings": [
                {"code": code, "severity": "warning", "message": "Type floor is 22 px (2.6% of the 864 px short side, what a phone can read) and \"Record\" renders at 3 px for 1.00 s: set reading text to at least 22 px, or put data-layout-ignore on it; see references/look.md."},
                {"code": "first_frame_empty", "severity": "warning", "message": "Frame 0 shows only the background"}
            ]}})),
            ..Default::default()
        };
        let (small, unread, clean) = (
            run("text_below_floor"),
            run("line_unread"),
            RunResult::default(),
        );
        // The app owns the entrance, length and hold: only the type floor counts.
        let pass = text_size(&[("16:9", &unread, false), ("9:16", &clean, false)]);
        assert_eq!(pass.status, Status::Pass);
        let warn = text_size(&[
            ("16:9", &clean, false),
            ("16:9 with long text", &small, true),
        ]);
        assert_eq!(warn.status, Status::Warn);
        let fail = text_size(&[("a short's split part", &small, false)]);
        assert_eq!(fail.status, Status::Fail);
        assert!(fail
            .reason
            .starts_with("a short's split part: Type floor is 22 px"));
        assert!(fail.reason.ends_with("for 1.00 s"), "{}", fail.reason);
    }

    #[test]
    fn the_sheet_holds_every_tile() {
        let wide = RgbaImage::from_pixel(192, 108, Rgba([255, 0, 0, 255]));
        let tall = RgbaImage::from_pixel(108, 192, Rgba([0, 0, 255, 128]));
        let sheet = contact_sheet(&[("16:9", Some(&wide)), ("9:16", Some(&tall)), ("x", None)]);
        assert_eq!(sheet.height(), 12 + 26 + 270 + 12);
        assert_eq!(sheet.width(), 12 + (480 + 12) + (152 + 12) + (270 + 12));
        assert_eq!(sheet.get_pixel(12 + 10, 12 + 26 + 10).0, [255, 0, 0, 255]);
    }

    /// A graphic written for one spot: fixed 4 s timing, a px title that never wraps, colours
    /// written in, a font from the web, and a subtitle variable nothing shows.
    const ONE_OFF: &str = r##"<!doctype html>
<html data-composition-variables='[
  {"id":"title","type":"string","label":"Title","default":"Launch day"},
  {"id":"subtitle","type":"string","label":"Subtitle","default":"Coming soon"}
]'>
<head>
<meta charset="UTF-8" />
<meta name="viewport" content="width=1920, height=1080" />
<link rel="stylesheet" href="https://fonts.example.com/css?family=Display" />
<style>
  html, body { margin: 0; background: transparent; }
  #root { position: relative; width: 100%; height: 100%; overflow: hidden; }
  #card { position: absolute; inset: 0; background: #1E3A8A; }
  h1 { position: absolute; left: 120px; top: 400px; margin: 0; font-size: 180px;
       white-space: nowrap; color: #FFFFFF; font-family: sans-serif; }
</style>
</head>
<body>
<div id="root" data-composition-id="graphic" data-no-timeline data-start="0" data-width="1920" data-height="1080" data-duration="4">
  <div id="card"></div>
  <h1 id="title" data-var-text="title">Launch day</h1>
</div>
<script>
  for (const id of ["card", "title"]) {
    document.getElementById(id).animate(
      [{ opacity: 0 }, { opacity: 1, offset: 0.1 }, { opacity: 1, offset: 0.85 }, { opacity: 0 }],
      { duration: 4000, fill: "both", iterations: 1 },
    ).pause();
  }
</script>
</body>
</html>
"##;

    /// The gate through the installed runtime: every bundled template passes, a one-off graphic
    /// fails for its reasons, and an unchanged graphic answers from the cache.
    /// `AEROEDITS_GRAPHICS_RUNTIME=<installed runtime> cargo test --lib graphics_gate_real --
    /// --ignored --nocapture` (`%APPDATA%/AeroEdits/graphics-runtime` on this PC; tests never
    /// use it without the variable).
    #[test]
    #[ignore]
    fn the_matrix_passes_blank_and_names_a_raw_colour_real() {
        // KIT-2's acceptance: blank, on the parts, passes every cell; the same with one
        // hard-coded colour fails with the line named.
        let root = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let asset = super::super::create(root.path(), "blank", None, &Map::new()).unwrap();
        let dir = super::super::folder(root.path(), &asset.id);
        let cache = super::super::cache_folder(root.path(), &asset.id);
        let report = run(&dir, &cache, &cancel, &mut |_: f64, _: &str| {}).unwrap();
        eprintln!(
            "blank ({} s, sheet {:?}):
  {}",
            report.seconds,
            report.sheet,
            report.lines().join(
                "
  "
            )
        );
        let by = |r: &Report, id: &str| r.checks.iter().find(|c| c.id == id).cloned().unwrap();
        for id in ["matrix", "hold", "contract"] {
            assert_eq!(
                by(&report, id).status,
                Status::Pass,
                "{id}: {}",
                by(&report, id).reason
            );
        }
        assert!(report.passed, "blank fails the gate");

        let html = std::fs::read_to_string(dir.join(super::super::ENTRY)).unwrap();
        let line = html
            .lines()
            .position(|l| l.contains("var(--color-ink)"))
            .unwrap()
            + 1;
        let raw = html.replacen("var(--color-ink)", "#E11D48", 1);
        super::super::write_file(&dir, super::super::ENTRY, raw.as_bytes()).unwrap();
        let report = run(&dir, &cache, &cancel, &mut |_: f64, _: &str| {}).unwrap();
        eprintln!(
            "raw ({} s):
  {}",
            report.seconds,
            report.lines().join(
                "
  "
            )
        );
        let contract = by(&report, "contract");
        assert_eq!(contract.status, Status::Fail);
        assert!(
            contract
                .reason
                .contains(&format!("index.html:{line}: colour #E11D48")),
            "{}",
            contract.reason
        );
        assert!(!report.passed);
    }

    #[test]
    #[ignore]
    fn a_gsap_graphic_passes_the_gate_real() {
        // Written the HyperFrames way, GSAP from its CDN: the file gets the local name, the
        // render fetches GSAP once and stages it, and the graphic passes as it is.
        let root = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let asset = super::super::create(root.path(), "blank", None, &Map::new()).unwrap();
        let dir = super::super::folder(root.path(), &asset.id);
        let html = std::fs::read_to_string(dir.join(super::super::ENTRY))
            .unwrap()
            .replace(
                r#"<script src="gsap.min.js"></script>"#,
                r#"<script src="https://cdn.jsdelivr.net/npm/gsap@3.15.0/dist/gsap.min.js"></script>"#,
            );
        assert!(html.contains("cdn.jsdelivr.net"));
        super::super::write_file(&dir, super::super::ENTRY, html.as_bytes()).unwrap();
        let written = std::fs::read_to_string(dir.join(super::super::ENTRY)).unwrap();
        assert!(written.contains(r#"<script src="gsap.min.js">"#) && !written.contains("cdn."));
        let cache = super::super::cache_folder(root.path(), &asset.id);
        let report = run(&dir, &cache, &cancel, &mut |_: f64, _: &str| {}).unwrap();
        eprintln!(
            "gsap blank ({} s):\n  {}",
            report.seconds,
            report.lines().join("\n  ")
        );
        assert!(report.passed, "the GSAP blank fails the gate");
        // GSAP lives beside the renderer, not in the project.
        assert!(!dir.join("gsap.min.js").exists());
    }

    /// `GATE_DIR=<graphic folder> [GATE_SHEETS=<dir>]`: the gate on a copy of one graphic (a
    /// library entry, a project's graphic), its report printed and its sheet kept.
    #[test]
    #[ignore]
    fn a_folder_passes_the_gate_real() {
        let from = PathBuf::from(std::env::var("GATE_DIR").expect("GATE_DIR"));
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("graphic");
        std::fs::create_dir_all(&dir).unwrap();
        for entry in std::fs::read_dir(&from).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                std::fs::copy(&path, dir.join(path.file_name().unwrap())).unwrap();
            }
        }
        let cache = root.path().join("cache");
        let cancel = AtomicBool::new(false);
        let report = run(&dir, &cache, &cancel, &mut |_: f64, _: &str| {}).unwrap();
        let name = from.file_name().unwrap().to_string_lossy().to_string();
        eprintln!(
            "{name} ({} s):\n  {}",
            report.seconds,
            report.lines().join("\n  ")
        );
        if let (Some(keep), Some(sheet)) = (std::env::var_os("GATE_SHEETS"), &report.sheet) {
            std::fs::create_dir_all(&keep).unwrap();
            std::fs::copy(sheet, Path::new(&keep).join(format!("{name}.png"))).unwrap();
        }
        assert!(report.passed, "{name} fails the gate");
    }

    #[test]
    #[ignore]
    fn graphics_gate_real() {
        let root = tempfile::tempdir().unwrap();
        let cancel = AtomicBool::new(false);
        let mut quiet = |_: f64, _: &str| {};
        // `GATE_ONLY=headline,quote` checks only those.
        let only = std::env::var("GATE_ONLY").unwrap_or_default();
        // Built-in templates keep their words off a short's platform bars at 9:16.
        let mut under_bars = Vec::new();
        let mut failed = Vec::new();
        // `GATE_SHARD=2/4` checks its share of them: CI draws them on several computers.
        let shard = std::env::var("GATE_SHARD").unwrap_or_else(|_| "1/1".into());
        let (shard, shards) = shard.split_once('/').unwrap();
        let (shard, shards): (usize, usize) = (shard.parse().unwrap(), shards.parse().unwrap());
        assert!((1..=shards).contains(&shard), "GATE_SHARD is <n>/<of>");
        // Spread by how long each takes (23 Dec), longest first, to whichever has least.
        let mut left = vec![0; shards];
        let mut mine = std::collections::HashSet::new();
        let cost = |name: &str| match name {
            "device" => 18,
            "scene-title" => 4,
            "picture" => 3,
            "count-up" => 2,
            _ => 1,
        };
        let mut names: Vec<&str> = super::super::templates::all()
            .iter()
            .map(|t| t.name)
            .filter(|n| *n != "blank")
            .collect();
        names.sort_by_key(|n| std::cmp::Reverse(cost(n)));
        for name in names {
            let least = (0..shards).min_by_key(|&i| left[i]).unwrap();
            left[least] += cost(name);
            if least + 1 == shard {
                mine.insert(name);
            }
        }
        for template in super::super::templates::all() {
            if template.name == "blank"
                || !mine.contains(template.name)
                || (!only.is_empty() && !only.split(',').any(|n| n.trim() == template.name))
            {
                continue;
            }
            let asset =
                super::super::create(root.path(), template.name, None, &Map::new()).unwrap();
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
            let report = run(&dir, &cache, &cancel, &mut quiet).unwrap();
            eprintln!(
                "{} ({} s):\n  {}",
                template.name,
                report.seconds,
                report.lines().join("\n  ")
            );
            // `GATE_SHEETS=<dir>` keeps each contact sheet as `<template>.png` (CI uploads them).
            if let Some(keep) = std::env::var_os("GATE_SHEETS") {
                std::fs::create_dir_all(&keep).unwrap();
                let to = Path::new(&keep).join(format!("{}.png", template.name));
                std::fs::copy(report.sheet.as_deref().unwrap(), to).unwrap();
            }
            if !report.passed {
                failed.push(template.name);
                continue;
            }
            let bars = report
                .checks
                .iter()
                .find(|c| c.id == "platformBars")
                .unwrap();
            // These draw no words: their lines read as some.
            let wordless = matches!(template.name, "lightning" | "scratch-hit" | "arrow");
            if bars.status != Status::Pass && !wordless {
                under_bars.push(format!("{}: {}", template.name, bars.reason));
            }
            // And keep what they draw in the accent at 9:16.
            if let Some(kept) = report.checks.iter().find(|c| c.id == "accentKept") {
                if kept.status != Status::Pass {
                    under_bars.push(format!("{}: {}", template.name, kept.reason));
                }
            }
            assert!(Path::new(report.sheet.as_deref().unwrap()).is_file());
            // A picture part, and the device, with pictures in it: a library illustration and
            // a wide screenshot.
            if matches!(template.name, "picture" | "device") {
                let image = crate::image_library::catalog()
                    .images
                    .iter()
                    .find(|i| i.look == crate::image_library::INK)
                    .unwrap();
                let shot = image::RgbImage::from_fn(1600, 1000, |x, y| {
                    image::Rgb(if y < 80 {
                        [40, 44, 52]
                    } else if x < 320 {
                        [236, 238, 242]
                    } else if (y / 60) % 3 == 0 && x < 1200 {
                        [200, 205, 214]
                    } else {
                        [255, 255, 255]
                    })
                });
                // The device turns into a phone for a tall one.
                let mut tall = Vec::new();
                image::DynamicImage::ImageRgb8(image::imageops::rotate90(&shot))
                    .write_to(
                        &mut std::io::Cursor::new(&mut tall),
                        image::ImageFormat::Png,
                    )
                    .unwrap();
                let mut png = Vec::new();
                image::DynamicImage::ImageRgb8(shot)
                    .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                    .unwrap();
                let mut pictures = vec![
                    ("library", image.src(), image.bytes().to_vec()),
                    ("screenshot", "images/own-settings.png".to_string(), png),
                ];
                if template.name == "device" {
                    pictures.push(("tall", "images/own-phone.png".to_string(), tall));
                }
                for (name, file, bytes) in pictures {
                    super::super::write_file(&dir, &file, &bytes).unwrap();
                    let mut source = super::super::read_source(&dir).unwrap();
                    source
                        .variables
                        .insert("picture".into(), Value::String(file.clone()));
                    super::super::write_source(&dir, &source).unwrap();
                    let report = run(&dir, &cache, &cancel, &mut quiet).unwrap();
                    let part = template.name;
                    eprintln!("{part} with {name}:\n  {}", report.lines().join("\n  "));
                    if let Some(keep) = std::env::var_os("GATE_SHEETS") {
                        let to = Path::new(&keep).join(format!("{part}-{name}.png"));
                        std::fs::copy(report.sheet.as_deref().unwrap(), to).unwrap();
                    }
                    assert!(report.passed, "{part} with {name} fails the gate");
                }
            }
            if template.name == "title" {
                let started = Instant::now();
                let again = run(&dir, &cache, &cancel, &mut quiet).unwrap();
                assert_eq!(again.checks, report.checks);
                assert!(
                    started.elapsed() < Duration::from_secs(2),
                    "answered from the cache"
                );
                assert_eq!(
                    cached(&dir, &cache).unwrap().source_hash,
                    report.source_hash
                );
            }
        }
        assert!(under_bars.is_empty(), "{}", under_bars.join("\n"));
        assert!(failed.is_empty(), "{failed:?} fail the gate");

        let asset =
            super::super::create(root.path(), "blank", Some("Launch"), &Map::new()).unwrap();
        let dir = super::super::folder(root.path(), &asset.id);
        super::super::write_file(&dir, "index.html", ONE_OFF.as_bytes()).unwrap();
        let cache = super::super::cache_folder(root.path(), &asset.id);
        let report = run(&dir, &cache, &cancel, &mut |f, m| {
            eprintln!("{:.0}% {m}", f * 100.0)
        })
        .unwrap();
        eprintln!(
            "one-off ({} s):\n  {}",
            report.seconds,
            report.lines().join("\n  ")
        );
        assert!(!report.passed);
        let status = |id: &str| report.checks.iter().find(|c| c.id == id).unwrap().status;
        for failing in [
            "network",
            "brandColours",
            "fitsTall",
            "lengthShort",
            "lengthLong",
            "variables",
        ] {
            assert_eq!(status(failing), Status::Fail, "{failing}");
        }
        let variables = report.checks.iter().find(|c| c.id == "variables").unwrap();
        assert!(
            variables.reason.contains("subtitle") && !variables.reason.contains("title,"),
            "{}",
            variables.reason
        );
        // The sheet shows both shapes.
        let sheet = image::open(report.sheet.as_deref().unwrap()).unwrap();
        assert!(sheet.width() > sheet.height() * 3);
    }

    #[test]
    fn timing_needs_see_through_ends_and_a_shown_middle() {
        let clear = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0]));
        let card = RgbaImage::from_pixel(10, 10, Rgba([9, 9, 9, 255]));
        let run = |frames: Vec<&RgbaImage>| RunResult {
            frames: frames.into_iter().cloned().collect(),
            ..Default::default()
        };
        let good = run(vec![&clear, &card, &card, &clear]);
        assert_eq!(timing("l", "L", &good, LONG_US, false).status, Status::Pass);
        // A graphic timed for 4 s: gone by the middle of an 8 s clip.
        let fixed = run(vec![&clear, &clear, &clear, &clear]);
        let failed = timing("l", "L", &fixed, LONG_US, false);
        assert_eq!(failed.status, Status::Fail);
        assert!(failed.reason.contains("data-duration"), "{}", failed.reason);
        // And still showing at the end of a 3 s one.
        let late = run(vec![&clear, &card, &card, &card]);
        assert!(timing("s", "S", &late, SHORT_US, false)
            .reason
            .contains("last frame"));
        // Unless it holds to the end; its first frame must still be see-through.
        assert_eq!(timing("s", "S", &late, SHORT_US, true).status, Status::Pass);
        let covered = run(vec![&card, &card, &card, &card]);
        assert!(timing("s", "S", &covered, SHORT_US, true)
            .reason
            .contains("first frame"));
        assert!(holds_end(
            "<div id=\"root\" data-composition-id=\"g\"
  data-holds-end
>"
        ));
        assert!(!holds_end(
            "<div data-composition-id=\"g\"><p data-holds-end></p>"
        ));
    }

    #[test]
    fn accent_parts_lost_at_9_16_warn() {
        let card = [250, 250, 250];
        let accent = [0, 113, 227];
        // A 10x10 card with `bar` pixels of its first row in the accent.
        let frame = |bar: u32| {
            let mut f = RgbaImage::from_pixel(10, 10, Rgba([250, 250, 250, 255]));
            for x in 0..bar {
                f.put_pixel(x, 0, Rgba([0, 113, 227, 255]));
            }
            f
        };
        let run = |frames: Vec<RgbaImage>| RunResult {
            frames,
            ..Default::default()
        };
        let wide = run(vec![frame(0), frame(8), frame(4), frame(0)]);
        let wide_long = run(vec![frame(6)]);
        let kept = run(vec![frame(3)]);
        let gone = run(vec![frame(0)]);
        let others = [Some(card), Some([29, 29, 31])];
        let pass = accent_kept(Some(accent), others, (&wide, &wide_long), &kept, &kept).unwrap();
        assert_eq!(pass.status, Status::Pass);
        let warn = accent_kept(
            Some(accent),
            others,
            (&wide, &wide_long),
            &gone,
            &run(vec![frame(1)]),
        )
        .unwrap();
        assert_eq!(warn.status, Status::Warn);
        assert!(
            warn.reason.contains("at 9:16") && warn.reason.contains("split part"),
            "{}",
            warn.reason
        );
        // Not judged: a graphic with no accent drawn, or an accent like its background.
        let plain = run(vec![frame(0), frame(0), frame(0), frame(0)]);
        assert!(accent_kept(Some(accent), others, (&plain, &gone), &gone, &gone).is_none());
        assert!(accent_kept(
            Some([240, 245, 250]),
            others,
            (&wide, &wide_long),
            &gone,
            &gone
        )
        .is_none());
    }

    /// A 10x10 frame with its bottom two rows covered: a lower third.
    fn lower_third() -> RgbaImage {
        let mut third = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0]));
        for x in 0..10 {
            for y in 8..10 {
                third.put_pixel(x, y, Rgba([9, 9, 9, 255]));
            }
        }
        third
    }

    #[test]
    fn a_cut_shows_the_card_whole_at_both_ends() {
        let clear = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0]));
        let card = RgbaImage::from_pixel(10, 10, Rgba([9, 9, 9, 255]));
        let run = |frames: Vec<&RgbaImage>| RunResult {
            frames: frames.into_iter().cloned().collect(),
            ..Default::default()
        };
        let eased = run(vec![&clear, &card, &card, &clear]);
        // A full-screen card cut in: whole on the first and last frames.
        let whole = run(vec![&card, &card, &card]);
        assert_eq!(cut(&whole, &eased).status, Status::Pass);
        // Still fading in and out although the app asked for a cut.
        let fades = run(vec![&clear, &card, &clear]);
        let failed = cut(&fades, &eased);
        assert_eq!(failed.status, Status::Fail);
        assert!(
            failed.reason.contains("first frame") && failed.reason.contains("last frame"),
            "{}",
            failed.reason
        );
        assert!(failed.reason.contains("entrance"), "{}", failed.reason);
        // A lower third cut in is measured against its own size.
        let third = lower_third();
        let eased_third = run(vec![&clear, &third, &third, &clear]);
        assert_eq!(
            cut(&run(vec![&third, &third, &third]), &eased_third).status,
            Status::Pass
        );
        assert_eq!(
            cut(&run(vec![&clear, &third, &third]), &eased_third).status,
            Status::Fail
        );
    }

    #[test]
    fn the_overlay_mark_matches_what_the_card_covers() {
        let clear = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0]));
        let card = RgbaImage::from_pixel(10, 10, Rgba([9, 9, 9, 255]));
        let run = |middle: &RgbaImage| RunResult {
            frames: vec![clear.clone(), middle.clone(), clear.clone(), clear.clone()],
            ..Default::default()
        };
        // A full-screen card is not an overlay: it never eases.
        assert_eq!(shape(&run(&card), false).status, Status::Pass);
        let claimed = shape(&run(&card), true);
        assert_eq!(claimed.status, Status::Fail);
        assert!(claimed.reason.contains("never eases"), "{}", claimed.reason);
        // A lower third should say it is one, so it eases over the camera.
        assert_eq!(shape(&run(&lower_third()), true).status, Status::Pass);
        let unmarked = shape(&run(&lower_third()), false);
        assert_eq!(unmarked.status, Status::Warn);
        assert!(
            unmarked.reason.contains("data-overlay"),
            "{}",
            unmarked.reason
        );
    }
}
