//! A storyboard: one small contact sheet of an edit, a tile per scene, so an agent can check a
//! whole edit for the price of one image (and the user can see it at a glance). Each tile is a
//! finished frame, drawn as export draws it, over a caption strip: its time, what the frame
//! shows (screen, camera, split), the zoom, a graphic, a chapter, and what is said.
//!
//! Scenes start where the picture changes: the camera filling the frame or a short's scene,
//! a zoom, a graphic, a chapter, a long silence. Stretches too short to read merge into a
//! neighbour, the weakest change first, and the sheet holds at most [`MAX_TILES`].
use super::tools::{clock, params, with_reader, Ctx, Output};
use super::views::{blit_bgra, draw_text, fill, text_width};
use crate::commands::AppState;
use crate::project::revision::EditDocument;
use crate::render::{LayerRole, Scene};
use image::{Rgba, RgbaImage};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const MAX_TILES: usize = 48;
const DEFAULT_TILES: usize = 24;
/// Tiles shorter than this merge into a neighbour.
const MIN_TILE_US: u64 = 2_000_000;
/// With tiles to spare, stretches longer than this are halved, so a long take still shows.
const LONG_TILE_US: u64 = 30_000_000;
/// Silence this long between words is a scene of its own.
const LONG_GAP_US: u64 = 3_000_000;
/// Changes closer together than this are one.
const SAME_MARK_US: u64 = 250_000;
/// Words of speech a tile's JSON carries at most, in characters.
const SAY_CHARS: usize = 90;

/// How firmly a change holds a tile edge when tiles merge; the weakest goes first.
const BY_GAP: u8 = 1;
const BY_ZOOM_END: u8 = 1;
const BY_ZOOM: u8 = 2;
const BY_SCENE: u8 = 3;

const BACKGROUND: Rgba<u8> = Rgba([22, 24, 28, 255]);
const TITLE: Rgba<u8> = Rgba([230, 232, 236, 255]);
const ACCENT: Rgba<u8> = Rgba([120, 200, 255, 255]);
const CHAPTER: Rgba<u8> = Rgba([255, 200, 110, 255]);
const SAID: Rgba<u8> = Rgba([150, 156, 168, 255]);
const GAP: u32 = 4;
const STRIP_H: u32 = 46;
const TEXT_PX: f32 = 11.0;
const LINE_H: i64 = 14;

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct StoryboardArgs {
    /// A short's or clip's id or title: its 9:16 frames, on its own timeline ("vertical": the
    /// video's 9:16 version). Default: the video.
    #[serde(default)]
    pub short: Option<String>,
    /// Start of the stretch (edited microseconds). Default: the start.
    #[serde(default)]
    pub from_us: Option<u64>,
    /// End of the stretch (edited microseconds). Default: the end.
    #[serde(default)]
    pub to_us: Option<u64>,
    /// Tiles at most, 1 to 48. Default 24.
    #[serde(default)]
    pub max_tiles: Option<usize>,
    /// Frames at even steps, not scenes: `fine` every second (an image a minute), `coarse`
    /// every 5 s (an image per 10 minutes).
    #[serde(default)]
    pub board: Option<Density>,
}

/// How dense a review board is.
#[derive(Deserialize, JsonSchema, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    Fine,
    Coarse,
}

impl Density {
    fn every_us(self) -> u64 {
        match self {
            Density::Fine => 1_000_000,
            Density::Coarse => 5_000_000,
        }
    }

    fn per_image(self) -> usize {
        match self {
            Density::Fine => 60,
            Density::Coarse => 120,
        }
    }

    /// Images one call returns at most: 5 minutes fine, 30 coarse.
    fn most_images(self) -> usize {
        match self {
            Density::Fine => 5,
            Density::Coarse => 3,
        }
    }

    /// Tile width and columns for a canvas shape: a row is 10 s fine and a minute coarse on
    /// the video, and each image stays under about 1,500 pixels wide, where clients start to
    /// scale images down.
    fn grid(self, canvas: (u32, u32)) -> (u32, u32) {
        let portrait = canvas.1 > canvas.0;
        let square = canvas.1 == canvas.0;
        match (self, portrait, square) {
            (Density::Fine, true, _) => (72, 15),
            (Density::Fine, _, true) => (112, 12),
            (Density::Fine, _, _) => (148, 10),
            (Density::Coarse, true, _) => (60, 20),
            (Density::Coarse, _, true) => (88, 15),
            (Density::Coarse, _, _) => (112, 12),
        }
    }

    fn quality(self) -> u8 {
        match self {
            Density::Fine => 80,
            Density::Coarse => 65,
        }
    }
}

/// One review board image and the stretch it covers.
pub struct ReviewBoard {
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub from_us: u64,
    pub to_us: u64,
    pub tiles: usize,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Tile {
    pub n: usize,
    pub from: String,
    pub to: String,
    pub from_us: u64,
    pub to_us: u64,
    /// The moment the frame shows.
    pub at_us: u64,
    /// `screen`, `screen+cam` (the webcam bubble), `camera`, `split` (a short's camera and
    /// screen), `graphic` (full screen over the video) or `blank`.
    pub kind: &'static str,
    /// The zoom in the frame.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<f64>,
    /// Zooms starting within the tile.
    #[serde(skip_serializing_if = "is_zero")]
    pub zooms: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graphic: Option<String>,
    /// Effects and pop words starting within the tile, in order.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hits: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chapter: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub say: String,
    /// What the game says in the stretch (its sound's transcript) (GAM-6).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub game_say: String,
    /// Clicks, keys and scrolls in the stretch and the game sound's level (GAM-6).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub activity: String,
}

/// The sheet and where its tiles are, for the app to map clicks back to tiles.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    #[serde(skip)]
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub cols: u32,
    pub gap: u32,
    pub tile_width: u32,
    /// The frame and its caption strip.
    pub tile_height: u32,
    pub revision: u64,
    pub short: Option<String>,
    pub tiles: Vec<Tile>,
}

/// Splits `[from, to)` at `marks` (time, how firmly it holds), merging stretches shorter than
/// [`MIN_TILE_US`] and the weakest edges until at most `max_tiles` are left, then halving long
/// stretches while tiles are to spare.
pub(crate) fn split(from: u64, to: u64, marks: &[(u64, u8)], max_tiles: usize) -> Vec<(u64, u64)> {
    if to <= from {
        return Vec::new();
    }
    let max_tiles = max_tiles.max(1);
    let mut inner: Vec<(u64, u8)> = marks
        .iter()
        .copied()
        .filter(|&(t, _)| t > from && t < to)
        .collect();
    inner.sort_unstable();
    let mut points: Vec<(u64, u8)> = Vec::new();
    for (t, firm) in inner {
        match points.last_mut() {
            Some(last) if t - last.0 < SAME_MARK_US => last.1 = last.1.max(firm),
            _ => points.push((t, firm)),
        }
    }
    let edges = |points: &[(u64, u8)]| -> Vec<u64> {
        std::iter::once(from)
            .chain(points.iter().map(|p| p.0))
            .chain(std::iter::once(to))
            .collect()
    };
    while !points.is_empty() {
        let lens: Vec<u64> = edges(&points).windows(2).map(|w| w[1] - w[0]).collect();
        let too_short = |i: usize| lens[i] < MIN_TILE_US;
        let any_short = (0..lens.len()).any(too_short);
        if !any_short && lens.len() <= max_tiles {
            break;
        }
        // Edge `i` sits between stretches `i` and `i + 1`.
        let Some(weakest) = (0..points.len())
            .filter(|&i| !any_short || too_short(i) || too_short(i + 1))
            .min_by_key(|&i| (points[i].1, lens[i].min(lens[i + 1]), lens[i] + lens[i + 1]))
        else {
            break;
        };
        points.remove(weakest);
    }
    let mut tiles: Vec<(u64, u64)> = edges(&points).windows(2).map(|w| (w[0], w[1])).collect();
    while tiles.len() < max_tiles {
        let Some((i, &(a, b))) = tiles.iter().enumerate().max_by_key(|(_, r)| r.1 - r.0) else {
            break;
        };
        if b - a <= LONG_TILE_US {
            break;
        }
        let middle = a + (b - a) / 2;
        tiles[i] = (a, middle);
        tiles.insert(i + 1, (middle, b));
    }
    tiles
}

/// What an edit holds that a storyboard shows, on its timeline.
#[derive(Default)]
pub(crate) struct Facts {
    /// Stretches showing only the camera or only the screen, with that kind.
    pub scenes: Vec<(u64, u64, &'static str)>,
    pub zooms: Vec<(u64, u64, f64)>,
    pub graphics: Vec<(u64, u64, String)>,
    pub chapters: Vec<(u64, String)>,
    pub words: Vec<(u64, u64, String)>,
    /// A short's frame: split between camera and screen outside its scenes.
    pub vertical: bool,
    /// What the game says (its sound's transcript), on the edited timeline (GAM-6).
    pub game_words: Vec<(u64, u64, String)>,
    /// Clicks, typed keys and scroll ticks on the edited timeline, in order (GAM-6).
    pub inputs: Vec<(u64, Input)>,
    /// The game sound's level, (start, end, rms, peak) linear, once measured (GAM-6).
    pub game_levels: Vec<(u64, u64, f32, f32)>,
    /// Effects (shake, snap zoom, bleep...) and pop words, by where they start (HYP).
    pub hits: Vec<(u64, String)>,
    /// Graphics with a `cue` (a count rolls, a stamp lands, words are marked): (start, end,
    /// the cue) on the edited timeline.
    pub cues: Vec<(u64, u64, u64)>,
}

/// How long after its `cue` a graphic has landed: a count-up rolls at least 1.4 s, then its
/// detail fades in.
const LANDS_AFTER_CUE_US: u64 = 2_000_000;

/// A graphic's `cue` in its own time, as set or as its template's default.
fn graphic_cue_us(dir: &std::path::Path) -> Option<u64> {
    let html = std::fs::read_to_string(dir.join(crate::graphics::ENTRY)).ok()?;
    let set = crate::graphics::read_source(dir)
        .map(|s| s.variables)
        .unwrap_or_default();
    let declared = crate::graphics::parse_declarations(&html).ok()?;
    let cue = declared
        .iter()
        .find(|d| d.id == "cue" && d.kind == "number")?;
    let seconds = set.get("cue").unwrap_or(&cue.default).as_f64()?;
    Some((seconds.max(0.0) * 1e6) as u64)
}

/// One input from the recorder's telemetry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Input {
    Click,
    Keys(u32),
    Scroll,
}

/// Game speech closer than this reads as one span.
const GAME_SPAN_BRIDGE_US: u64 = 1_500_000;

/// The project's game or desktop sounds (`<asset>.<stream>`), recordings first.
pub(crate) fn game_sounds(document: &EditDocument) -> Vec<String> {
    let mut keys: Vec<(bool, String)> = document
        .assets
        .iter()
        .flat_map(|asset| {
            let recording = asset.kind == crate::sequence::AssetKind::Recording;
            asset
                .streams
                .iter()
                .filter(|s| {
                    s.kind == crate::sequence::StreamKind::Sound
                        && s.role == crate::sequence::Role::Background
                })
                .map(move |s| (!recording, format!("{}.{}", asset.id, s.id)))
        })
        .collect();
    keys.sort_by_key(|k| k.0);
    keys.into_iter().map(|k| k.1).collect()
}

/// The kept words among `words`, as the board shows them: start, end and text.
fn shown(words: Vec<crate::transcript::edit::TranscriptViewWord>) -> Vec<(u64, u64, String)> {
    words
        .into_iter()
        .filter_map(|w| {
            Some((
                w.edited_start_us?,
                w.edited_end_us?,
                w.word.text.trim().into(),
            ))
        })
        .collect()
}

fn db(level: f32) -> f32 {
    20.0 * level.max(1e-6).log10()
}

impl Facts {
    pub(crate) fn gather(
        document: &EditDocument,
        root: &std::path::Path,
        stream: Option<&str>,
    ) -> Self {
        let mut facts = Facts {
            vertical: document.short_layout.is_some(),
            ..Default::default()
        };
        // Layout sections, by what they show; the base is read off the frame.
        facts.scenes = crate::layouts::resolve::of_document(document)
            .pieces
            .iter()
            .map(|p| {
                let kind = match &p.layout {
                    crate::layouts::Layout::CameraOnly(_) => "camera",
                    crate::layouts::Layout::ScreenOnly(_) => "screen",
                    crate::layouts::Layout::SideBySide(_) => "split",
                    crate::layouts::Layout::Bubble(_) => "screen+cam",
                    crate::layouts::Layout::Presenter(_) => "screen+presenter",
                };
                (p.start_us, p.end_us, kind)
            })
            .collect();
        for zoom in document.zooms_with_ranges() {
            // Cuts inside a zoom leave its pieces back to back: one zoom.
            let mut pieces: Vec<(u64, u64, f64)> = Vec::new();
            for range in &zoom.edited_ranges {
                match pieces.last_mut() {
                    Some(last) if range.start_us <= last.1 + 1_000 => {
                        last.1 = last.1.max(range.end_us)
                    }
                    _ => pieces.push((range.start_us, range.end_us, zoom.scale)),
                }
            }
            facts.zooms.extend(pieces);
        }
        facts.zooms.sort_by_key(|z| z.0);
        // What a high-energy edit hits its moments with, so a tile says where they are.
        facts.hits = document
            .effects
            .iter()
            .filter(|e| {
                e.kind.whole_frame()
                    || e.kind.sound()
                    || e.kind == crate::effects::EffectKind::Freeze
            })
            .filter_map(|e| {
                Some((
                    crate::effects::edited_span(document, e)?.0,
                    e.kind.label().to_string(),
                ))
            })
            .chain(document.pop_words.iter().filter_map(|w| {
                Some((
                    crate::captions::pop::edited_at(w, document)?,
                    format!("pop \"{}\"", w.text),
                ))
            }))
            .collect();
        facts.hits.sort();
        for track in document.sequence.video_tracks().filter(|t| !t.hidden) {
            for clip in &track.clips {
                if let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) {
                    facts
                        .graphics
                        .push((clip.start_us, clip.end_us(), asset.name.clone()));
                    let speed = if clip.speed > 0.0 { clip.speed } else { 1.0 };
                    if let Some(cue) = graphic_cue_us(&crate::graphics::folder(root, &asset.id)) {
                        let at =
                            clip.start_us + (cue.saturating_sub(clip.in_us) as f64 / speed) as u64;
                        facts.cues.push((clip.start_us, clip.end_us(), at));
                    }
                    // A short's graphic shows by its slot: its own layout section is the
                    // base split, which the frame alone reads as the camera.
                    if let Some(layout) = &document.short_layout {
                        use crate::shorts::GraphicSlot;
                        let kind = match crate::shorts::graphic_slot(layout, &clip.id) {
                            GraphicSlot::Full => "graphic",
                            GraphicSlot::Camera | GraphicSlot::Screen => "split",
                            GraphicSlot::OverFace => "camera",
                            GraphicSlot::OverScreen => continue,
                        };
                        facts.scenes.insert(0, (clip.start_us, clip.end_us(), kind));
                    }
                }
            }
        }
        facts.graphics.sort_by_key(|g| g.0);
        facts.chapters = crate::chapters::timeline(&document.chapters, document);
        // Everything said on this timeline, by every voice, or only by sound `stream`.
        let speech = crate::transcript::speech::Speech::read(root, document, stream).ok();
        if let Some(speech) = &speech {
            facts.words = crate::transcript::speech::in_order(
                speech.kept().into_iter().map(|(_, words)| shown(words)),
                |w| w.0,
            );
            // GAM-6: what the game says, in every recording whose game sound is transcribed.
            let games = game_sounds(document);
            facts.game_words = crate::transcript::speech::in_order(
                speech
                    .voices
                    .iter()
                    .filter(|v| !v.read && games.contains(&v.key))
                    .map(|v| shown(speech.view(v))),
                |w| w.0,
            );
        }
        // And the player's inputs, from each recording's telemetry.
        for asset in document
            .assets
            .iter()
            .filter(|a| a.kind == crate::sequence::AssetKind::Recording)
        {
            let activity =
                crate::telemetry::activity::recording_activity(std::path::Path::new(&asset.path));
            let clock = document.picture_clock(&asset.id);
            let mut push = |t: u64, input: Input| {
                if let Some(at) = clock.source_to_edited_us(t) {
                    facts.inputs.push((at, input));
                }
            };
            activity
                .presses
                .iter()
                .for_each(|p| push(p.t_us, Input::Click));
            activity
                .typing
                .iter()
                .for_each(|r| push(r.start_us, Input::Keys(r.keys)));
            activity
                .shortcuts
                .iter()
                .for_each(|&t| push(t, Input::Keys(1)));
            activity
                .scrolls
                .iter()
                .for_each(|s| push(s.0, Input::Scroll));
        }
        facts.inputs.sort_by_key(|i| i.0);
        facts
    }

    /// Measures every recording's game sound over `from..to` on the video's timeline (GAM-6).
    pub fn measure_game(
        &mut self,
        contexts: &[crate::project::waveform::WaveformTrackContext],
        from: u64,
        to: u64,
    ) {
        let buckets = ((to.saturating_sub(from)) / 250_000)
            .clamp(1, crate::project::waveform::MAX_QUERY_BUCKETS as u64)
            as usize;
        self.game_levels = crate::transcript::speech::in_order(
            contexts.iter().map(|context| {
                crate::project::waveform::query_waveform(context, from, to, buckets, &|| false)
                    .map(|page| {
                        page.buckets
                            .iter()
                            .filter(|b| !b.gap)
                            .map(|b| (b.start_us, b.end_us, b.rms, b.peak))
                            .collect()
                    })
                    .unwrap_or_default()
            }),
            |level| level.0,
        );
    }

    /// Inputs and the game sound's level over `a..b`: "3 clicks, 40 keys; game -30 dB, peak
    /// -8 dB"; empty when there is neither.
    pub fn activity(&self, a: u64, b: u64) -> String {
        let (mut clicks, mut keys, mut scrolls) = (0usize, 0u32, 0usize);
        let first = self.inputs.partition_point(|i| i.0 < a);
        for (_, input) in self.inputs[first..].iter().take_while(|i| i.0 < b) {
            match input {
                Input::Click => clicks += 1,
                Input::Keys(n) => keys += n,
                Input::Scroll => scrolls += 1,
            }
        }
        let mut parts = Vec::new();
        if clicks > 0 {
            parts.push(super::actions::plural(clicks, "click"));
        }
        if keys > 0 {
            parts.push(super::actions::plural(keys as usize, "key"));
        }
        if scrolls > 0 {
            parts.push(super::actions::plural(scrolls, "scroll"));
        }
        let mut out = if parts.is_empty() && !self.inputs.is_empty() {
            "no input".to_string()
        } else {
            parts.join(", ")
        };
        let levels: Vec<_> = self
            .game_levels
            .iter()
            .filter(|l| l.1 > a && l.0 < b)
            .collect();
        if !levels.is_empty() {
            let power = levels.iter().map(|l| l.2 * l.2).sum::<f32>() / levels.len() as f32;
            let peak = levels.iter().map(|l| l.3).fold(0.0, f32::max);
            if !out.is_empty() {
                out.push_str("; ");
            }
            out.push_str(&format!(
                "game {:.0} dB, peak {:.0} dB",
                db(power.sqrt()),
                db(peak)
            ));
        }
        out
    }

    /// The game's speech over `from..to` as spans, words closer than 1.5 s joined (GAM-6).
    pub fn game_spans(&self, from: u64, to: u64) -> Vec<(u64, u64, String)> {
        let mut spans: Vec<(u64, u64, String)> = Vec::new();
        for (a, b, text) in self.game_words.iter().filter(|w| w.1 > from && w.0 < to) {
            match spans.last_mut() {
                Some(last) if a.saturating_sub(last.1) < GAME_SPAN_BRIDGE_US => {
                    last.1 = last.1.max(*b);
                    last.2.push(' ');
                    last.2.push_str(text);
                }
                _ => spans.push((*a, *b, text.clone())),
            }
        }
        spans
    }

    /// Where the picture changes, and how firmly each change holds a tile edge.
    pub fn marks(&self) -> Vec<(u64, u8)> {
        let mut marks = Vec::new();
        for &(a, b, _) in &self.scenes {
            marks.extend([(a, BY_SCENE), (b, BY_SCENE)]);
        }
        for &(a, b, _) in &self.zooms {
            marks.extend([(a, BY_ZOOM), (b, BY_ZOOM_END)]);
        }
        for (a, b, _) in &self.graphics {
            marks.extend([(*a, BY_SCENE), (*b, BY_SCENE)]);
        }
        marks.extend(self.chapters.iter().map(|(at, _)| (*at, BY_SCENE)));
        for pair in self.words.windows(2) {
            let (end, next) = (pair[0].1, pair[1].0);
            if next.saturating_sub(end) >= LONG_GAP_US {
                marks.extend([(end, BY_GAP), (next, BY_GAP)]);
            }
        }
        if let Some(first) = self.words.first().filter(|w| w.0 >= LONG_GAP_US) {
            marks.push((first.0, BY_GAP));
        }
        if let Some(last) = self.words.last() {
            marks.push((last.1, BY_GAP));
        }
        marks
    }

    /// The moment a tile's frame shows: the middle of its graphic if it has one, else its
    /// middle. A graphic with a `cue` shows once it has landed, or as late as the tile allows
    /// (dogfood, 2 Jan: count-ups showed "00%" before their number rolled).
    fn moment(&self, a: u64, b: u64) -> u64 {
        let graphic = self
            .graphics
            .iter()
            .map(|(c, d, _)| (*c, *d, a.max(*c), b.min(*d)))
            .filter(|(_, _, c, d)| c < d)
            .max_by_key(|(_, _, c, d)| d - c);
        let Some((start, end, c, d)) = graphic else {
            return a + (b - a) / 2;
        };
        let middle = c + (d - c) / 2;
        let landed = self
            .cues
            .iter()
            .find(|(s, e, _)| *s == start && *e == end)
            .map(|(_, _, cue)| cue + LANDS_AFTER_CUE_US);
        match landed {
            // Just before the tile's end, so the frame is still this graphic's.
            Some(landed) if landed > middle => {
                landed.min(d - ((d - c) / 10).min(100_000)).max(middle)
            }
            _ => middle,
        }
    }

    fn tile(&self, n: usize, (a, b): (u64, u64), at: u64, scene: Option<&Scene>) -> Tile {
        let inside = |c: u64, d: u64| c <= at && at < d;
        let shown = |role: LayerRole| {
            scene.map_or(0.0, |s| {
                s.layers
                    .iter()
                    .filter(|l| l.role == role)
                    .map(|l| l.width as f64 * l.height as f64)
                    .fold(0.0, f64::max)
                    / (s.width.max(1) as f64 * s.height.max(1) as f64)
            })
        };
        let graphic = self.graphics.iter().find(|g| inside(g.0, g.1));
        let kind = match self.scenes.iter().find(|s| inside(s.0, s.1)) {
            // On the video a graphic covers everything; in a short it may keep to a slot.
            _ if graphic.is_some() && !self.vertical => "graphic",
            Some(&(_, _, kind)) => kind,
            None => match (shown(LayerRole::Screen) > 0.0, shown(LayerRole::Webcam)) {
                (_, cam) if cam > 0.6 => "camera",
                // Bigger than any bubble: camera and screen side by side.
                (true, cam) if cam > 0.25 => "split",
                (true, cam) if cam > 0.0 => "screen+cam",
                (true, _) => "screen",
                (false, cam) if cam > 0.0 => "camera",
                (false, _) => "blank",
            },
        };
        let said: Vec<&str> = self
            .words
            .iter()
            .filter(|w| w.0 >= a && w.0 < b)
            .map(|w| w.2.as_str())
            .collect();
        Tile {
            n,
            from: clock(a),
            to: clock(b),
            from_us: a,
            to_us: b,
            at_us: at,
            kind,
            zoom: self
                .zooms
                .iter()
                .find(|z| inside(z.0, z.1))
                .map(|z| (z.2 * 100.0).round() / 100.0),
            zooms: self.zooms.iter().filter(|z| z.0 >= a && z.0 < b).count(),
            graphic: graphic.map(|g| g.2.clone()),
            hits: self
                .hits
                .iter()
                .filter(|h| h.0 >= a && h.0 < b)
                .map(|h| h.1.clone())
                .collect(),
            chapter: self
                .chapters
                .iter()
                .find(|c| c.0 >= a && c.0 < b)
                .map(|c| c.1.clone()),
            say: shorten(&said.join(" "), SAY_CHARS),
            game_say: shorten(
                &self
                    .game_words
                    .iter()
                    .filter(|w| w.0 >= a && w.0 < b)
                    .map(|w| w.2.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                SAY_CHARS,
            ),
            activity: self.activity(a, b),
        }
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn shorten(text: &str, chars: usize) -> String {
    if text.chars().count() <= chars {
        return text.to_string();
    }
    let cut: String = text.chars().take(chars.saturating_sub(3)).collect();
    format!("{}...", cut.trim_end())
}

/// `text` cut to fit `width` pixels at the strip's size.
fn fit(text: &str, width: f32) -> String {
    if text_width(text, TEXT_PX) <= width {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let candidate = format!("{}...", chars.iter().collect::<String>().trim_end());
        if text_width(&candidate, TEXT_PX) <= width {
            return candidate;
        }
    }
    String::new()
}

/// Tile width and the most columns for a canvas shape, keeping the sheet under 2048 pixels.
fn grid(canvas: (u32, u32)) -> (u32, u32) {
    if canvas.1 > canvas.0 {
        (176, 10)
    } else if canvas.1 == canvas.0 {
        (240, 8)
    } else {
        (320, 6)
    }
}

/// Builds the storyboard of the open project, or of one of its shorts.
/// The one sound a board reads the words of: a take short's voice (the video's speech is not on
/// its timeline). `None` for anything else, which reads everything said.
pub(super) fn spoken_stream(
    reader: &crate::project::ProjectReader,
    short: Option<&str>,
) -> Option<String> {
    short.and_then(|wanted| {
        let shorts = &reader.document().shorts;
        shorts
            .iter()
            .find(|s| s.id == wanted)
            .or_else(|| {
                shorts
                    .iter()
                    .find(|s| s.title.eq_ignore_ascii_case(wanted.trim()))
            })
            .and_then(|s| s.take.as_ref())
            .map(|t| t.voice.clone())
    })
}

/// Where each recording's game sound level is read, on the timeline of the video or of `short` (GAM-6).
pub(super) fn game_context(
    reader: &crate::project::ProjectReader,
    short: Option<&str>,
) -> Vec<crate::project::waveform::WaveformTrackContext> {
    let base = reader.document();
    let own;
    let timeline = match short {
        Some(wanted) if !crate::shorts::is_vertical(wanted) => {
            let short = crate::shorts::find(base, wanted).ok().or_else(|| {
                base.shorts
                    .iter()
                    .find(|s| s.title.eq_ignore_ascii_case(wanted.trim()))
                    .map(std::borrow::Cow::Borrowed)
            });
            match short.and_then(|s| crate::shorts::short_timeline(base, &s).ok()) {
                Some(timeline) => own = timeline,
                None => return Vec::new(),
            }
            &own
        }
        _ => base,
    };
    game_sounds(base)
        .iter()
        .filter(|key| {
            crate::sequence::StreamRef::parse(key).is_some_and(|r| {
                timeline
                    .sequence
                    .clips_of(&r.asset, &r.stream)
                    .next()
                    .is_some()
            })
        })
        .filter_map(|key| crate::commands::sound_context_in(reader, timeline, key, true).ok())
        .collect()
}

pub fn build(
    state: &AppState,
    args: &StoryboardArgs,
    progress: &dyn Fn(f64, &str),
) -> Result<Board, String> {
    let (root, stream, game) = with_reader(state, |reader| {
        Ok((
            reader.root().to_path_buf(),
            spoken_stream(reader, args.short.as_deref()),
            game_context(reader, args.short.as_deref()),
        ))
    })?;
    let max_tiles = args.max_tiles.unwrap_or(DEFAULT_TILES).clamp(1, MAX_TILES);
    super::frames::wait_for_graphics(
        state,
        args.short.as_deref(),
        args.from_us.unwrap_or(0),
        args.to_us.unwrap_or(u64::MAX),
    )?;
    let canvas = {
        let (document, _, _) = super::frames::document(state, args.short.as_deref())?;
        document.layout.preview_dimensions()?
    };
    let (tile_w, max_cols) = grid(canvas);
    super::frames::with_document_evaluator(
        state,
        args.short.as_deref(),
        tile_w,
        |evaluator, document| {
            let duration = document.duration_us();
            let from = args.from_us.unwrap_or(0).min(duration.saturating_sub(1));
            let to = args.to_us.unwrap_or(duration).min(duration);
            if to <= from {
                return Err("toUs must come after fromUs, inside the timeline".into());
            }
            let mut facts = Facts::gather(document, &root, stream.as_deref());
            facts.measure_game(&game, from, to);
            let ranges = split(from, to, &facts.marks(), max_tiles);
            let mut frames = Vec::with_capacity(ranges.len());
            let mut tiles = Vec::with_capacity(ranges.len());
            for (i, &range) in ranges.iter().enumerate() {
                progress(
                    i as f64 / ranges.len() as f64,
                    &format!("Tile {} of {}", i + 1, ranges.len()),
                );
                let at = facts.moment(range.0, range.1).min(duration - 1);
                let frame = evaluator.preview_at(at)?;
                let scene = evaluator.scene_at(at).ok();
                tiles.push(facts.tile(i + 1, range, at, scene.as_ref()));
                frames.push(frame);
            }
            let tile_h = frames.first().map_or(2, |f| f.height);
            let cols = (tiles.len() as u32).clamp(1, max_cols);
            let rows = (tiles.len() as u32).div_ceil(cols).max(1);
            let cell_h = tile_h + STRIP_H;
            let width = GAP + cols * (tile_w + GAP);
            let height = GAP + rows * (cell_h + GAP);
            let mut image = RgbaImage::from_pixel(width, height, BACKGROUND);
            for (i, (tile, frame)) in tiles.iter().zip(&frames).enumerate() {
                let (col, row) = (i as u32 % cols, i as u32 / cols);
                let x = (GAP + col * (tile_w + GAP)) as i64;
                let y = (GAP + row * (cell_h + GAP)) as i64;
                blit_bgra(&mut image, frame, x, y);
                draw_strip(&mut image, tile, x, y + tile_h as i64, tile_w);
            }
            let mut png = std::io::Cursor::new(Vec::new());
            image
                .write_to(&mut png, image::ImageFormat::Png)
                .map_err(|e| format!("Could not encode the storyboard: {e}"))?;
            progress(1.0, "Storyboard ready");
            Ok(Board {
                png: png.into_inner(),
                width,
                height,
                cols,
                gap: GAP,
                tile_width: tile_w,
                tile_height: cell_h,
                revision: document.revision,
                short: args.short.clone(),
                tiles,
            })
        },
    )
}

/// Most frames one `frame_render` sheet holds.
pub const MAX_SHEET_FRAMES: usize = 24;
/// The label strip under a sheet's frame: one line.
const LABEL_H: u32 = 18;

/// One contact sheet of finished frames at `moments` (on the video's timeline, or a short's
/// own), each labelled with its number and time: a graphic's or a zoom's motion in one image
/// instead of a call per frame. Returns the PNG, its size, the columns and the moments drawn.
pub fn sheet(
    state: &AppState,
    short: Option<&str>,
    moments: &[u64],
) -> Result<(Vec<u8>, u32, u32, u32, Vec<u64>), String> {
    if moments.is_empty() || moments.len() > MAX_SHEET_FRAMES {
        return Err(format!("Give 1 to {MAX_SHEET_FRAMES} moments"));
    }
    let (first, last) = (
        moments.iter().copied().min().unwrap_or(0),
        moments.iter().copied().max().unwrap_or(0),
    );
    super::frames::wait_for_graphics(state, short, first, last)?;
    let canvas = {
        let (document, _, _) = super::frames::document(state, short)?;
        document.layout.preview_dimensions()?
    };
    let (tile_w, max_cols) = grid(canvas);
    super::frames::with_document_evaluator(state, short, tile_w, |evaluator, document| {
        let last = document.duration_us().saturating_sub(1);
        let mut frames = Vec::with_capacity(moments.len());
        let mut drawn = Vec::with_capacity(moments.len());
        for &at in moments {
            let at = at.min(last);
            frames.push(evaluator.preview_at(at)?);
            drawn.push(at);
        }
        let tile_h = frames.first().map_or(2, |f| f.height);
        let cols = (frames.len() as u32).clamp(1, max_cols);
        let rows = (frames.len() as u32).div_ceil(cols).max(1);
        let cell_h = tile_h + LABEL_H;
        let width = GAP + cols * (tile_w + GAP);
        let height = GAP + rows * (cell_h + GAP);
        let mut image = RgbaImage::from_pixel(width, height, BACKGROUND);
        for (i, (frame, &at)) in frames.iter().zip(&drawn).enumerate() {
            let (col, row) = (i as u32 % cols, i as u32 / cols);
            let x = (GAP + col * (tile_w + GAP)) as i64;
            let y = (GAP + row * (cell_h + GAP)) as i64;
            blit_bgra(&mut image, frame, x, y);
            let label = format!("#{} {}", i + 1, clock(at));
            draw_text(
                &mut image,
                x + 4,
                y + tile_h as i64 + 3,
                &fit(&label, tile_w as f32 - 8.0),
                TEXT_PX,
                TITLE,
            );
        }
        let mut png = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|e| format!("Could not encode the frames: {e}"))?;
        Ok((png.into_inner(), width, height, cols, drawn))
    })
}

/// A board of options (KIT-3): `frames` side by side in rows of `cols`, each with its number
/// large under it and a few words, readable at phone width.
pub fn options_board(
    frames: &[(crate::media::VideoFrame, String)],
    cols: u32,
) -> Result<Vec<u8>, String> {
    let tiles: Vec<(RgbaImage, String, String)> = frames
        .iter()
        .enumerate()
        .map(|(i, (frame, note))| {
            let mut tile = RgbaImage::new(frame.width, frame.height);
            blit_bgra(&mut tile, frame, 0, 0);
            (tile, format!("{}", i + 1), note.clone())
        })
        .collect();
    labelled_board(&tiles, cols)
}

/// `tiles` (a picture, a large tag and a few words under it) in rows of `cols`, every cell the
/// first tile's size: an options board, or a reference beside its copy (KIT-10).
pub fn labelled_board(tiles: &[(RgbaImage, String, String)], cols: u32) -> Result<Vec<u8>, String> {
    const TAG_PX: f32 = 30.0;
    const NOTE_PX: f32 = 18.0;
    const BAND_H: u32 = 44;
    let Some((first, _, _)) = tiles.first() else {
        return Err("Nothing to show".into());
    };
    let (tile_w, tile_h) = (first.width(), first.height());
    let cols = cols.clamp(1, tiles.len() as u32);
    let rows = (tiles.len() as u32).div_ceil(cols);
    let pad = GAP * 3;
    let cell_h = tile_h + BAND_H;
    let width = pad + cols * (tile_w + pad);
    let height = pad + rows * (cell_h + pad);
    let mut image = RgbaImage::from_pixel(width, height, BACKGROUND);
    for (i, (tile, tag, note)) in tiles.iter().enumerate() {
        let (col, row) = (i as u32 % cols, i as u32 / cols);
        let x = (pad + col * (tile_w + pad)) as i64;
        let y = (pad + row * (cell_h + pad)) as i64;
        let tile = if tile.dimensions() == (tile_w, tile_h) {
            std::borrow::Cow::Borrowed(tile)
        } else {
            std::borrow::Cow::Owned(image::imageops::resize(
                tile,
                tile_w,
                tile_h,
                image::imageops::FilterType::Triangle,
            ))
        };
        image::imageops::overlay(&mut image, tile.as_ref(), x, y);
        let band = y + tile_h as i64 + 6;
        draw_text(&mut image, x + 4, band, tag, TAG_PX, ACCENT);
        let left = 4.0 + text_width(tag, TAG_PX) + 12.0;
        let mut note = note.clone();
        while !note.is_empty() && text_width(&note, NOTE_PX) > tile_w as f32 - left - 4.0 {
            note.pop();
        }
        draw_text(&mut image, x + left as i64, band + 8, &note, NOTE_PX, TITLE);
    }
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| format!("Could not encode the board: {e}"))?;
    Ok(png.into_inner())
}

/// The tile starts of a review board over `from..to`, one every `every`, and where each
/// image's tiles begin: `per_image` a board, `most` boards at most.
fn board_plan(from: u64, to: u64, every: u64, per_image: usize, most: usize) -> Vec<Vec<u64>> {
    let starts: Vec<u64> = (0..)
        .map(|i| from + i * every)
        .take_while(|&t| t < to)
        .take(per_image * most)
        .collect();
    starts.chunks(per_image).map(<[u64]>::to_vec).collect()
}

/// Review boards (COST-1): a small finished frame every second or five, in order and
/// uncaptioned but for the time, so an agent sees a minute (or ten) for the price of one
/// image. A graphic's tile has an amber edge, a zoom's a blue one.
pub(crate) fn boards(
    ctx: &Ctx,
    short: Option<&str>,
    density: Density,
    range: (Option<u64>, Option<u64>),
) -> Result<(Vec<ReviewBoard>, u64, Facts, u64), String> {
    let state = ctx.state;
    let (root, stream, game) = with_reader(state, |reader| {
        Ok((
            reader.root().to_path_buf(),
            spoken_stream(reader, short),
            game_context(reader, short),
        ))
    })?;
    let canvas = {
        let (document, _, _) = super::frames::document(state, short)?;
        document.layout.preview_dimensions()?
    };
    let (tile_w, cols) = density.grid(canvas);
    super::frames::with_document_evaluator(state, short, tile_w, |evaluator, document| {
        let duration = document.duration_us();
        let from = range.0.unwrap_or(0).min(duration.saturating_sub(1));
        let to = range.1.unwrap_or(duration).min(duration);
        if to <= from {
            return Err("toUs must come after fromUs, inside the timeline".into());
        }
        let mut facts = Facts::gather(document, &root, stream.as_deref());
        facts.measure_game(&game, from, to);
        let every = density.every_us();
        let plan = board_plan(from, to, every, density.per_image(), density.most_images());
        let total: usize = plan.iter().map(Vec::len).sum();
        let mut done = 0;
        let mut out = Vec::with_capacity(plan.len());
        for starts in &plan {
            let mut frames = Vec::with_capacity(starts.len());
            for &start in starts {
                ctx.stop_point()?;
                ctx.progress(
                    done as f64 / total as f64,
                    &format!("Frame {} of {total}", done + 1),
                );
                done += 1;
                let at = (start + every / 2)
                    .min(to.saturating_sub(1))
                    .min(duration - 1);
                frames.push((start, at, evaluator.preview_at(at)?));
            }
            let tile_h = frames.first().map_or(2, |f| f.2.height);
            let used_cols = (frames.len() as u32).clamp(1, cols);
            let rows = (frames.len() as u32).div_ceil(used_cols).max(1);
            let gap = 2;
            let width = gap + used_cols * (tile_w + gap);
            let height = gap + rows * (tile_h + gap);
            let mut image = RgbaImage::from_pixel(width, height, BACKGROUND);
            for (i, (start, at, frame)) in frames.iter().enumerate() {
                let (col, row) = (i as u32 % used_cols, i as u32 / used_cols);
                let x = (gap + col * (tile_w + gap)) as i64;
                let y = (gap + row * (tile_h + gap)) as i64;
                blit_bgra(&mut image, frame, x, y);
                let inside = |a: u64, b: u64| a <= *at && *at < b;
                let edge = if facts.graphics.iter().any(|g| inside(g.0, g.1)) {
                    Some(CHAPTER)
                } else if facts.zooms.iter().any(|z| inside(z.0, z.1)) {
                    Some(ACCENT)
                } else {
                    None
                };
                if let Some(colour) = edge {
                    let bottom = y + tile_h as i64;
                    fill(&mut image, x, bottom - 3, x + tile_w as i64, bottom, colour);
                }
                let label = clock(*start);
                let label = label.split('.').next().unwrap_or(&label);
                let label_w = text_width(label, BOARD_TEXT_PX) as i64 + 4;
                fill(
                    &mut image,
                    x,
                    y,
                    x + label_w,
                    y + BOARD_TEXT_PX as i64 + 3,
                    Rgba([0, 0, 0, 200]),
                );
                draw_text(&mut image, x + 2, y + 1, label, BOARD_TEXT_PX, TITLE);
            }
            let rgb = image::DynamicImage::ImageRgba8(image).to_rgb8();
            let mut jpeg = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, density.quality())
                .encode_image(&rgb)
                .map_err(|e| format!("Could not encode the board: {e}"))?;
            let last = *starts.last().unwrap_or(&from);
            out.push(ReviewBoard {
                jpeg,
                width,
                height,
                from_us: starts[0],
                to_us: (last + every).min(to),
                tiles: starts.len(),
            });
        }
        ctx.progress(1.0, "Board ready");
        Ok((out, document.revision, facts, to))
    })
}

const BOARD_TEXT_PX: f32 = 10.0;
/// Game speech spans a review board lists.
const MAX_GAME_SPANS: usize = 16;

/// The `storyboard` answer for a review board: the images, then what they cover and the
/// graphics, zooms and chapters in them, a line each.
fn board_answer(ctx: &Ctx, args: &StoryboardArgs, density: Density) -> Result<Vec<Output>, String> {
    let (boards, revision, facts, end) = boards(
        ctx,
        args.short.as_deref(),
        density,
        (args.from_us, args.to_us),
    )?;
    let every_s = density.every_us() / 1_000_000;
    let what = match &args.short {
        Some(short) if crate::shorts::is_vertical(short) => "the video's 9:16 version".into(),
        Some(short) => format!("short {short}"),
        None => "the video".into(),
    };
    let mut lines = vec![format!(
        "Review board of {what}, revision {revision}: a frame every {every_s} s (each from the \
         middle of its stretch), left to right, labelled with its start. An amber bottom edge \
         is a graphic, a blue one a zoom."
    )];
    let mut out = Vec::with_capacity(boards.len() + 1);
    for (i, board) in boards.iter().enumerate() {
        let activity = facts.activity(board.from_us, board.to_us);
        lines.push(format!(
            "Image {}: {}-{} ({}..{}), {} frames, {}x{}{}.",
            i + 1,
            clock(board.from_us),
            clock(board.to_us),
            board.from_us,
            board.to_us,
            board.tiles,
            board.width,
            board.height,
            if activity.is_empty() {
                String::new()
            } else {
                format!("; {activity}")
            }
        ));
    }
    let (from, to) = (
        boards.first().map_or(0, |b| b.from_us),
        boards.last().map_or(0, |b| b.to_us),
    );
    let overlaps = |a: u64, b: u64| a < to && b > from;
    let graphics: Vec<String> = facts
        .graphics
        .iter()
        .filter(|g| overlaps(g.0, g.1))
        .map(|g| format!("{}-{} {}", clock(g.0), clock(g.1), g.2))
        .collect();
    if !graphics.is_empty() {
        lines.push(format!("Graphics: {}.", graphics.join("; ")));
    }
    let zooms = facts.zooms.iter().filter(|z| overlaps(z.0, z.1)).count();
    if zooms > 0 {
        lines.push(format!(
            "{} in range.",
            super::actions::plural(zooms, "zoom")
        ));
    }
    let chapters: Vec<String> = facts
        .chapters
        .iter()
        .filter(|c| c.0 >= from && c.0 < to)
        .map(|c| format!("{} \"{}\"", clock(c.0), c.1))
        .collect();
    if !chapters.is_empty() {
        lines.push(format!("Chapters: {}.", chapters.join("; ")));
    }
    let spans = facts.game_spans(from, to);
    if !spans.is_empty() {
        let shown: Vec<String> = spans
            .iter()
            .take(MAX_GAME_SPANS)
            .map(|s| {
                format!(
                    "{}-{} \"{}\"",
                    clock(s.0),
                    clock(s.1),
                    shorten(&s.2, SAY_CHARS)
                )
            })
            .collect();
        let more = spans.len().saturating_sub(MAX_GAME_SPANS);
        lines.push(format!(
            "Game speech: {}{}.",
            shown.join("; "),
            if more > 0 {
                format!("; {more} more")
            } else {
                String::new()
            }
        ));
    }
    if to < end {
        lines.push(format!(
            "More after {}: call again with fromUs {to}.",
            clock(to)
        ));
    }
    out.extend(boards.into_iter().map(|b| Output::Jpeg(b.jpeg)));
    out.push(Output::Text(lines.join("\n")));
    Ok(out)
}

/// `count` moments spread over `from..to`, from its first frame to about its last.
pub fn spread(from: u64, to: u64, count: usize) -> Vec<u64> {
    // A frame at 25 fps before the end, so the last tile still shows it.
    let last = to.saturating_sub(40_000).max(from);
    if count <= 1 {
        return vec![from];
    }
    (0..count)
        .map(|i| from + (last - from) * i as u64 / (count as u64 - 1))
        .collect()
}

/// The caption strip under a tile's frame: number, times and chapter; what the frame shows;
/// what is said.
fn draw_strip(image: &mut RgbaImage, tile: &Tile, x: i64, y: i64, width: u32) {
    let room = width as f32 - 8.0;
    let (x, top) = (x + 4, y + 3);
    let head = format!("#{} {}-{}", tile.n, tile.from, tile.to);
    draw_text(image, x, top, &fit(&head, room), TEXT_PX, TITLE);
    if let Some(chapter) = &tile.chapter {
        let used = text_width(&head, TEXT_PX) + 6.0;
        if room - used > 30.0 {
            let title = fit(chapter, room - used);
            draw_text(image, x + used as i64, top, &title, TEXT_PX, CHAPTER);
        }
    }
    let mut shows = tile.kind.to_string();
    if let Some(zoom) = tile.zoom {
        shows.push_str(&format!(" | zoom {zoom:.1}x"));
    }
    match tile.zooms {
        0 => {}
        1 if tile.zoom.is_some() => {}
        1 => shows.push_str(" | 1 zoom"),
        n => shows.push_str(&format!(" | {n} zooms")),
    }
    if let Some(graphic) = &tile.graphic {
        shows.push_str(&format!(" | gfx {graphic}"));
    }
    draw_text(image, x, top + LINE_H, &fit(&shows, room), TEXT_PX, ACCENT);
    let said = if tile.say.is_empty() {
        "(no speech)".to_string()
    } else {
        format!("\"{}\"", tile.say)
    };
    draw_text(image, x, top + 2 * LINE_H, &fit(&said, room), TEXT_PX, SAID);
    // A hairline between the frame and its strip.
    fill(
        image,
        x - 4,
        y,
        x - 4 + width as i64,
        y + 1,
        Rgba([60, 64, 72, 255]),
    );
}

/// A whole storyboard an agent was given: of which timeline, and of the edit as it was then.
struct Seen {
    agent: String,
    short: Option<String>,
    at: (String, u64),
}

/// What each agent last saw, so the last pass (`check`) adds a storyboard only when the edit
/// changed since (AUTO-4: looking at the edit is never skipped, and never paid for twice).
static SEEN: std::sync::Mutex<Vec<Seen>> = std::sync::Mutex::new(Vec::new());

/// The edit as it is now: the project and its revision. (The transcripts' change counter is
/// left out: it counts every project's, so another project's transcript would show this one's
/// storyboard again; a word fixed in a caption alone doesn't call for a new look.)
fn edit_now(state: &AppState) -> Result<(String, u64), String> {
    with_reader(state, |reader| {
        Ok((
            reader.summary.project_handle.clone(),
            reader.history().current.revision,
        ))
    })
}

fn timeline_key(short: Option<&str>) -> Option<String> {
    short
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
}

fn mark_seen(ctx: &Ctx, short: Option<&str>) {
    let (Ok(at), Ok(mut seen)) = (edit_now(ctx.state), SEEN.lock()) else {
        return;
    };
    let short = timeline_key(short);
    seen.retain(|s| !(s.agent == ctx.agent && s.short == short));
    seen.push(Seen {
        agent: ctx.agent.clone(),
        short,
        at,
    });
}

fn was_seen(ctx: &Ctx, short: Option<&str>) -> bool {
    let (Ok(now), Ok(seen)) = (edit_now(ctx.state), SEEN.lock()) else {
        return false;
    };
    let short = timeline_key(short);
    seen.iter()
        .any(|s| s.agent == ctx.agent && s.short == short && s.at == now)
}

/// A new edit starts (`preset`): `agent` may be another conversation, which has seen nothing.
pub(super) fn forget_seen(agent: &str) {
    if let Ok(mut seen) = SEEN.lock() {
        seen.retain(|s| s.agent != agent);
    }
}

/// The answer of the last pass, `check`, with the storyboard of the timeline it checked after
/// it, unless this agent already saw one of the edit as it is now. A storyboard that can't be
/// drawn is said, and the check's answer still comes.
pub(super) fn after_check(ctx: &Ctx, short: Option<&str>, mut answer: Vec<Output>) -> Vec<Output> {
    if was_seen(ctx, short) {
        return answer;
    }
    let args = serde_json::json!({ "short": short });
    match storyboard(ctx, args) {
        Ok(board) => {
            answer.push(Output::Text(
                "You have not seen the edit as it stands, so here is its storyboard. Look at \
                 every tile before you sum up (the rules' Looking at the edit)."
                    .into(),
            ));
            answer.extend(board);
        }
        Err(e) => answer.push(Output::Text(format!(
            "The storyboard could not be drawn ({e}): call `storyboard` before you sum up."
        ))),
    }
    answer
}

pub fn storyboard(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: StoryboardArgs = params(args)?;
    if let Some(density) = args.board {
        return board_answer(ctx, &args, density);
    }
    let board = build(ctx.state, &args, &|fraction, message| {
        ctx.progress(fraction, message)
    })?;
    if args.from_us.is_none() && args.to_us.is_none() {
        mark_seen(ctx, args.short.as_deref());
    }
    let what = match &board.short {
        Some(short) if crate::shorts::is_vertical(short) => {
            "the video's 9:16 version (the video's timeline)".into()
        }
        Some(short) => format!("short {short} (9:16, its own timeline)"),
        None => "the video".into(),
    };
    let header = format!(
        "Storyboard of {what}, revision {}: {}, {}x{}, read left to right in rows of {}. \
         A line a tile: its stretch (and in microseconds), the moment its frame shows, what the \
         frame shows (screen, screen+cam, camera, split, graphic, blank), then inputs and the game \
         sound's level, what is said, and what the game says.",
        board.revision,
        super::actions::plural(board.tiles.len(), "tile"),
        board.width,
        board.height,
        board.cols
    );
    // AI-1: lines instead of JSON, about half the characters for the same facts.
    let mut lines = vec![header];
    lines.extend(board.tiles.iter().map(tile_line));
    Ok(vec![Output::Png(board.png), Output::Text(lines.join("\n"))])
}

/// `3. 0:12.40-0:20.00 (12400000..20000000) at 15000000: screen, zoom 1.6, gfx Title | "said"`.
fn tile_line(tile: &Tile) -> String {
    let mut line = format!(
        "{}. {}-{} ({}..{}) at {}: {}",
        tile.n, tile.from, tile.to, tile.from_us, tile.to_us, tile.at_us, tile.kind
    );
    if let Some(zoom) = tile.zoom {
        line.push_str(&format!(", zoom {zoom:.1}"));
    }
    if tile.zooms > 0 {
        line.push_str(&format!(
            ", {} starting",
            super::actions::plural(tile.zooms, "zoom")
        ));
    }
    if let Some(graphic) = &tile.graphic {
        line.push_str(&format!(", gfx {graphic}"));
    }
    if let Some(chapter) = &tile.chapter {
        line.push_str(&format!(", chapter \"{chapter}\""));
    }
    if !tile.hits.is_empty() {
        line.push_str(&format!(", hits: {}", tile.hits.join(", ")));
    }
    if !tile.activity.is_empty() {
        line.push_str(&format!("; {}", tile.activity));
    }
    if !tile.say.is_empty() {
        line.push_str(&format!(" | \"{}\"", tile.say));
    }
    if !tile.game_say.is_empty() {
        line.push_str(&format!(" | game: \"{}\"", tile.game_say));
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const S: u64 = 1_000_000;

    #[test]
    fn a_clips_board_reads_the_game_sound_on_its_own_timeline() {
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = super::super::tests_support::lesson(dir.path());
        let state = &host.state;
        let (handle, revision) = with_reader(state, |r| {
            Ok((r.summary.project_handle.clone(), r.document().revision))
        })
        .unwrap();
        let (asset, stream) = key.split_once('.').unwrap();
        let open = crate::commands::project_media_roles_impl(
            state,
            handle,
            revision,
            asset.to_string(),
            vec![crate::commands::StreamRoleInput {
                stream: stream.to_string(),
                role: crate::sequence::Role::Background,
            }],
        )
        .unwrap();
        // A clip of 1-2.5 s: a pause, then the tone from 1.6 s (0.6 s on its own clock).
        let clip = with_reader(state, |r| {
            Ok(crate::shorts::new_clip(
                r.document(),
                asset.to_string(),
                S,
                2_500_000,
                "Tone".into(),
            ))
        })
        .unwrap();
        crate::commands::project_shorts_set_impl(
            state,
            open.project_handle,
            open.revision,
            vec![clip.clone()],
        )
        .unwrap();
        let facts = with_reader(state, |reader| {
            let game = game_context(reader, Some(&clip.id));
            let mut facts = Facts::default();
            facts.measure_game(&game, 0, 1_500_000);
            Ok(facts)
        })
        .unwrap();
        let loudest = |a: u64, b: u64| {
            facts
                .game_levels
                .iter()
                .filter(|l| l.0 >= a && l.1 <= b)
                .map(|l| l.2)
                .fold(0.0, f32::max)
        };
        // The pause (with the mouth click at 0.2 s), then the tone.
        assert!(loudest(250_000, 500_000) < 0.01, "{:?}", facts.game_levels);
        assert!(loudest(750_000, 1_250_000) > 0.1, "{:?}", facts.game_levels);
        assert!(facts.activity(0, S).starts_with("game "));
        assert!(with_reader(state, |r| Ok(game_context(r, Some("nope"))))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn scenes_split_at_changes() {
        let marks = [(10 * S, BY_SCENE), (20 * S, BY_ZOOM), (25 * S, BY_ZOOM_END)];
        assert_eq!(
            split(0, 40 * S, &marks, 24),
            vec![
                (0, 10 * S),
                (10 * S, 20 * S),
                (20 * S, 25 * S),
                (25 * S, 40 * S)
            ]
        );
    }

    #[test]
    fn short_stretches_merge_into_a_neighbour() {
        // A zoom of one second: its edges are weaker than the camera's, so they go.
        let marks = [
            (10 * S, BY_SCENE),
            (15 * S, BY_ZOOM),
            (16 * S, BY_ZOOM_END),
            (30 * S, BY_SCENE),
        ];
        let tiles = split(0, 40 * S, &marks, 24);
        assert!(tiles.iter().all(|(a, b)| b - a >= MIN_TILE_US), "{tiles:?}");
        assert!(tiles.iter().any(|&(a, _)| a == 10 * S));
        assert!(tiles.iter().any(|&(a, _)| a == 30 * S));
        // Changes a moment apart count once.
        assert_eq!(
            split(
                0,
                10 * S,
                &[(5 * S, BY_ZOOM), (5 * S + 100_000, BY_SCENE)],
                24
            ),
            vec![(0, 5 * S), (5 * S, 10 * S)]
        );
    }

    #[test]
    fn the_cap_drops_the_weakest_edges_first() {
        let mut marks: Vec<(u64, u8)> = (1..60).map(|i| (i * 5 * S, BY_ZOOM)).collect();
        marks.push((100 * S + 2 * S, BY_SCENE));
        marks.push((200 * S + 2 * S, BY_SCENE));
        let tiles = split(0, 300 * S, &marks, 8);
        assert_eq!(tiles.len(), 8);
        assert_eq!(tiles.first().unwrap().0, 0);
        assert_eq!(tiles.last().unwrap().1, 300 * S);
        assert!(tiles.windows(2).all(|w| w[0].1 == w[1].0));
        for scene in [102 * S, 202 * S] {
            assert!(tiles.iter().any(|&(a, _)| a == scene), "{tiles:?}");
        }
    }

    #[test]
    fn long_takes_are_halved_while_tiles_are_to_spare() {
        assert_eq!(split(0, 100 * S, &[], 1), vec![(0, 100 * S)]);
        let tiles = split(0, 100 * S, &[], 24);
        assert_eq!(tiles.len(), 4);
        assert!(tiles.iter().all(|(a, b)| b - a <= LONG_TILE_US));
        // A range shorter than a tile is still one tile.
        assert_eq!(split(0, S, &[(S / 2, BY_SCENE)], 24), vec![(0, S)]);
        assert!(split(5, 5, &[], 24).is_empty());
    }

    #[test]
    fn marks_come_from_scenes_zooms_graphics_chapters_and_long_silences() {
        let facts = Facts {
            scenes: vec![(10 * S, 20 * S, "camera")],
            zooms: vec![(30 * S, 34 * S, 2.0)],
            graphics: vec![(40 * S, 45 * S, "Title".into())],
            chapters: vec![(0, "Intro".into()), (50 * S, "Setup".into())],
            words: vec![
                (S, 2 * S, "Hello".into()),
                (2 * S, 3 * S, "there.".into()),
                (8 * S, 9 * S, "Now".into()),
            ],
            vertical: false,
            ..Default::default()
        };
        let marks = facts.marks();
        for t in [10, 20, 30, 34, 40, 45, 50, 3, 8, 9] {
            assert!(marks.iter().any(|m| m.0 == t * S), "no mark at {t}s");
        }
        let tile = facts.tile(1, (40 * S, 50 * S), facts.moment(40 * S, 50 * S), None);
        assert_eq!(tile.at_us, 42 * S + S / 2);
        assert_eq!(tile.graphic.as_deref(), Some("Title"));
        assert_eq!(tile.chapter, None);
        assert_eq!(tile.kind, "graphic");
        assert_eq!(facts.tile(1, (45 * S, 50 * S), 47 * S, None).kind, "blank");
        assert_eq!(facts.tile(1, (20 * S, 40 * S), 25 * S, None).zooms, 1);
        let opening = facts.tile(1, (0, 10 * S), 5 * S, None);
        assert_eq!(opening.say, "Hello there. Now");
        assert_eq!(opening.chapter.as_deref(), Some("Intro"));
        let camera = facts.tile(2, (10 * S, 20 * S), 15 * S, None);
        assert_eq!(camera.kind, "camera");
        assert_eq!(
            facts.tile(3, (30 * S, 34 * S), 32 * S, None).zoom,
            Some(2.0)
        );
    }

    /// Dogfood, 2 Jan: a count-up's tile showed "00%", its middle coming before the cue.
    #[test]
    fn a_graphic_with_a_cue_shows_once_it_has_landed() {
        let facts = Facts {
            graphics: vec![
                (0, 6 * S, "Count".into()),
                (10 * S, 20 * S, "Stamp".into()),
                (30 * S, 34 * S, "Plain".into()),
            ],
            cues: vec![(0, 6 * S, 5 * S), (10 * S, 20 * S, 11 * S)],
            ..Default::default()
        };
        // Lands at 7 s, past its end: as late as the tile allows, still on the graphic.
        let count = facts.moment(0, 6 * S);
        assert!(count > 5 * S + S / 2 && count < 6 * S, "{count}");
        // Landed at 13 s, before its middle: the middle.
        assert_eq!(facts.moment(10 * S, 20 * S), 15 * S);
        assert_eq!(facts.moment(30 * S, 34 * S), 32 * S);
    }

    #[test]
    fn a_short_graphic_reads_as_its_slot_shows_it() {
        use crate::sequence::edit::{apply, SequenceEdit};
        use crate::sequence::{AssetKind, SourceRange, TrackKind};
        use crate::shorts::{GraphicSlot, ShortLayout};
        let mut document =
            EditDocument::from_recording(crate::sequence::tests::recording("rec", 10 * S, &[]))
                .unwrap();
        let mut graphic = crate::sequence::tests::image("g");
        graphic.kind = AssetKind::Graphic;
        document.assets.push(graphic);
        let edit = |seq: &crate::sequence::Sequence, edit: SequenceEdit| {
            apply(seq, &document.assets, &edit).unwrap().0
        };
        let mut seq = edit(
            &document.sequence,
            SequenceEdit::AddTrack {
                track_kind: TrackKind::Video,
            },
        );
        let top = seq.video_tracks().last().unwrap().id.clone();
        for at in [2, 6] {
            seq = edit(
                &seq,
                SequenceEdit::PlaceAsset {
                    asset_id: "g".into(),
                    at_us: at * S,
                    track_id: Some(top.clone()),
                    streams: Vec::new(),
                    range: Some(SourceRange {
                        start_us: 0,
                        end_us: 2 * S,
                    }),
                },
            );
        }
        let clips: Vec<String> = seq
            .video_tracks()
            .last()
            .unwrap()
            .clips
            .iter()
            .map(|c| c.id.clone())
            .collect();
        document.sequence = seq;
        let mut layout = ShortLayout::default();
        layout
            .graphic_slots
            .insert(clips[0].clone(), GraphicSlot::Screen);
        layout
            .graphic_slots
            .insert(clips[1].clone(), GraphicSlot::OverFace);
        document.short_layout = Some(layout);
        let facts = Facts::gather(&document, std::path::Path::new("/nonexistent"), None);
        assert_eq!(facts.tile(1, (2 * S, 4 * S), 3 * S, None).kind, "split");
        assert_eq!(facts.tile(2, (6 * S, 8 * S), 7 * S, None).kind, "camera");
        // Full frame by default.
        document.short_layout = Some(ShortLayout::default());
        let facts = Facts::gather(&document, std::path::Path::new("/nonexistent"), None);
        assert_eq!(facts.tile(1, (2 * S, 4 * S), 3 * S, None).kind, "graphic");
    }

    #[test]
    fn a_sheet_spreads_its_moments_from_the_first_frame_to_the_last() {
        assert_eq!(spread(10 * S, 12 * S, 1), vec![10 * S]);
        assert_eq!(
            spread(10 * S, 12 * S, 3),
            vec![10 * S, 10_980_000, 11_960_000]
        );
        // Shorter than a frame: every tile shows its start.
        assert_eq!(spread(10 * S, 10 * S + 20_000, 2), vec![10 * S, 10 * S]);
    }

    #[test]
    fn a_board_holds_a_frame_a_second_a_minute_an_image() {
        let plan = board_plan(0, 150 * S, S, 60, 5);
        assert_eq!(plan.iter().map(Vec::len).collect::<Vec<_>>(), [60, 60, 30]);
        assert_eq!(plan[1][0], 60 * S);
        // Capped at the most images a call returns.
        let plan = board_plan(10 * S, 3_600 * S, 5 * S, 120, 3);
        assert_eq!(plan.len(), 3);
        assert_eq!(plan[2].last(), Some(&(10 * S + 359 * 5 * S)));
        assert!(board_plan(5, 5, S, 60, 5).is_empty());
    }

    #[test]
    fn a_lesson_makes_review_boards() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        let output = storyboard(&ctx, json!({ "board": "fine" })).unwrap();
        let Output::Jpeg(jpeg) = &output[0] else {
            panic!("expected a JPEG")
        };
        let image = image::load_from_memory(jpeg).unwrap();
        assert!(image.width() <= 1568, "{}", image.width());
        let Output::Text(text) = output.last().unwrap() else {
            panic!("expected text")
        };
        assert!(text.contains("a frame every 1 s"), "{text}");
        assert!(text.contains("Image 1: 0:00.00-"), "{text}");
    }

    /// GAM-6: a stretch reads with its inputs, the game sound's level and the game's speech.
    #[test]
    fn a_stretch_tells_inputs_game_sound_and_game_speech() {
        const S: u64 = 1_000_000;
        let facts = Facts {
            game_words: vec![
                (2 * S, 3 * S, "Get".into()),
                (3 * S, 4 * S, "in!".into()),
                (9 * S, 10 * S, "Radio".into()),
            ],
            inputs: vec![
                (S, Input::Click),
                (2 * S, Input::Keys(30)),
                (3 * S, Input::Keys(1)),
                (4 * S, Input::Scroll),
                (12 * S, Input::Click),
            ],
            // A quarter of full scale (-12 dB) throughout, one peak at half (-6 dB).
            game_levels: vec![(0, 5 * S, 0.25, 0.5), (5 * S, 10 * S, 0.25, 0.25)],
            ..Default::default()
        };
        assert_eq!(
            facts.activity(0, 10 * S),
            "1 click, 31 keys, 1 scroll; game -12 dB, peak -6 dB"
        );
        assert_eq!(
            facts.activity(5 * S, 10 * S),
            "no input; game -12 dB, peak -12 dB"
        );
        assert_eq!(
            facts.game_spans(0, 20 * S),
            [
                (2 * S, 4 * S, "Get in!".to_string()),
                (9 * S, 10 * S, "Radio".to_string())
            ]
        );
        let tile = facts.tile(1, (0, 5 * S), 2 * S, None);
        assert_eq!(tile.game_say, "Get in!");
        let line = tile_line(&tile);
        assert!(
            line.ends_with(
                "; 1 click, 31 keys, 1 scroll; game -12 dB, peak -6 dB | game: \"Get in!\""
            ),
            "{line}"
        );
        // A project with neither says nothing.
        assert_eq!(Facts::default().activity(0, S), "");
    }

    /// A high-energy edit's hits show on the tile they start in (G5 dogfood: the storyboard
    /// said nothing of 10 shakes, zooms and pop words).
    #[test]
    fn a_tile_names_the_hits_starting_in_it() {
        const S: u64 = 1_000_000;
        let facts = Facts {
            hits: vec![
                (S, "shake".into()),
                (S, "pop \"WHAT?!\"".into()),
                (7 * S, "snap zoom".into()),
            ],
            ..Default::default()
        };
        let tile = facts.tile(1, (0, 5 * S), 2 * S, None);
        assert_eq!(tile.hits, ["shake", "pop \"WHAT?!\""]);
        assert!(tile_line(&tile).contains(", hits: shake, pop \"WHAT?!\""));
        assert!(facts.tile(2, (5 * S, 6 * S), 5 * S, None).hits.is_empty());
    }

    #[test]
    fn long_text_is_shortened() {
        assert_eq!(shorten("short", 10), "short");
        assert_eq!(shorten("a long line of speech", 10), "a long...");
        assert!(text_width(&fit(&"word ".repeat(40), 150.0), TEXT_PX) <= 150.0);
    }

    #[test]
    fn a_lesson_makes_a_sheet_with_a_tile_per_scene() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = crate::mcp::tests_support::lesson(dir.path());
        let board = build(&host.state, &StoryboardArgs::default(), &|_, _| {}).unwrap();
        assert!(!board.tiles.is_empty());
        let image = image::load_from_memory(&board.png).unwrap();
        assert_eq!((image.width(), image.height()), (board.width, board.height));
        assert!(board.width <= 2048);
        assert_eq!(board.tiles[0].from_us, 0);
        let ctx = Ctx::new(&host, "agent", false);
        let output = storyboard(&ctx, json!({ "maxTiles": 2 })).unwrap();
        let Output::Text(text) = &output[1] else {
            panic!("expected text")
        };
        assert!(text.contains("\n1. 0:00.00-"), "{text}");
    }
}
