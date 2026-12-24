//! The edit for another editor (DLV-3): its cut as timeline files that Premiere, DaVinci
//! Resolve and Final Cut Pro open, every clip on the track and at the time it has here, read
//! from its own source file, with each graphic as its see-through MOV from
//! [`super::graphics_out`]. FCPXML is for Final Cut and Resolve, FCP7 XML for Premiere and
//! Resolve. What the app draws on top of the cut (layouts, zooms, captions, sound cleanup)
//! is not carried over; the notes say so.
use super::graphics_out::Written;
use crate::project::revision::EditDocument;
use crate::sequence::{source_len, timeline_len, AssetKind, Clip, StreamKind, TrackKind};
use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// One file the timeline reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub path: PathBuf,
    pub duration_us: u64,
    /// Width and height, when it has a picture.
    pub size: Option<(u32, u32)>,
    /// Frames per second as a fraction, when it moves.
    pub rate: Option<(u32, u32)>,
    /// Sample rate and channels of its first sound stream, when it has sound.
    pub sound: Option<(u32, u32)>,
    pub still: bool,
}

/// A stretch of a source on a track.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub source: usize,
    pub name: String,
    /// Where it starts on the timeline and how long it plays there, in frames.
    pub start: u64,
    pub frames: u64,
    /// From where in the file, in microseconds of the file's own time.
    pub from_us: u64,
    /// How fast it plays its file: 2 plays twice as much of it in its length.
    pub speed: f64,
    /// False for a muted sound clip: it comes in turned off, as a muted track does (GAP-045).
    pub enabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub name: String,
    pub enabled: bool,
    pub pieces: Vec<Piece>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Handoff {
    pub name: String,
    pub canvas: (u32, u32),
    pub fps: u32,
    pub frames: u64,
    pub sources: Vec<Source>,
    /// Bottom to top.
    pub video: Vec<Lane>,
    pub audio: Vec<Lane>,
    /// The chapters that survive the edit: where each starts (in frames) and its title.
    pub chapters: Vec<(u64, String)>,
    /// What did not carry over, one line each.
    pub notes: Vec<String>,
}

/// What the app adds on top of the cut that no timeline file carries.
const NOT_CARRIED: &str = "Not carried over: layouts and the camera bubble, zooms and the \
    cursor, crops, captions (export the SRT for those), sound cleanup, levels, fades and music \
    ducking. Each picture sits on its own track, fitted to the frame (filling it on a short).";

/// What a 9:16 timeline (a short or a clip) leaves out on top of [`NOT_CARRIED`].
const NOT_CARRIED_SHORT: &str = "A short's framing is not carried over either: which part of \
    the screen it shows and the camera stacked above it. Each picture is centred; move and \
    scale it to match the app's export.";

/// The read-me's notes on what a timeline on `canvas` leaves out.
fn build_notes(canvas: (u32, u32)) -> Vec<String> {
    let mut notes = vec![NOT_CARRIED.to_string()];
    if canvas.0 < canvas.1 {
        notes.push(NOT_CARRIED_SHORT.to_string());
    }
    notes
}

fn frame(us: u64, fps: u32) -> u64 {
    ((us as u128 * fps as u128 + 500_000) / 1_000_000) as u64
}

/// A clip's speed as a fraction `p / q`; speeds are kept to a thousandth.
fn speed_ratio(speed: f64) -> (u128, u128) {
    let p = ((speed * 1000.0).round() as u128).max(1);
    let d = gcd(p, 1000);
    (p / d, 1000 / d)
}

/// The part of `clip` that plays a segment file running from `start_us` to `end_us` of its
/// recording's time: from where in the file, where on the timeline and for how long there.
/// At another speed the clip plays its length times the speed of the recording.
fn within(clip: &Clip, start_us: u64, end_us: u64) -> Option<(u64, u64, u64)> {
    let (a, b) = (clip.in_us, clip.out_us());
    let (s, e) = (a.max(start_us), b.min(end_us));
    (s < e).then(|| {
        (
            s - start_us,
            clip.start_us + timeline_len(s - a, clip.speed),
            timeline_len(e - s, clip.speed),
        )
    })
}

/// The timeline of `document` on a `canvas` at `fps`, with `graphics` as written for it.
pub fn build(
    root: &Path,
    document: &EditDocument,
    name: &str,
    canvas: (u32, u32),
    fps: u32,
    graphics: &[Written],
) -> Result<Handoff, String> {
    let mut sources: Vec<Source> = Vec::new();
    let mut by_path: HashMap<PathBuf, usize> = HashMap::new();
    let mut source_for = |path: PathBuf, still: bool| -> usize {
        *by_path.entry(path.clone()).or_insert_with(|| {
            sources.push(Source {
                path,
                duration_us: 0,
                size: None,
                rate: None,
                sound: None,
                still,
            });
            sources.len() - 1
        })
    };
    let mut missing = Vec::new();
    let (mut video, mut audio) = (Vec::new(), Vec::new());
    let sequence = &document.sequence;
    for track in &sequence.tracks {
        let label = sequence.number(&track.id).unwrap_or_default();
        let mut lane = Lane {
            name: if track.name.is_empty() {
                label
            } else {
                track.name.clone()
            },
            enabled: match track.kind {
                TrackKind::Video => !track.hidden,
                TrackKind::Audio => !track.muted,
            },
            pieces: Vec::new(),
        };
        for clip in &track.clips {
            let Some(asset) = document.asset(&clip.asset) else {
                continue;
            };
            // Its file's own time for each stretch of it: (file, from, timeline start, length).
            let mut stretches: Vec<(PathBuf, u64, u64, u64)> = Vec::new();
            let mut still = false;
            match asset.kind {
                AssetKind::Recording => {
                    let mount = format!("{}/", crate::project::folder::mount_path(&asset.id));
                    let Ok(files) = crate::sequence::sources::recording(root, asset) else {
                        missing.push(asset.path.clone());
                        continue;
                    };
                    let segments = files
                        .track(&clip.stream)
                        .map(|(_, s)| s.as_slice())
                        .unwrap_or_default();
                    for segment in segments {
                        let Some((from, start, length)) =
                            within(clip, segment.start_us, segment.end_us)
                        else {
                            continue;
                        };
                        let relative = segment
                            .relative_path
                            .strip_prefix(&mount)
                            .unwrap_or(&segment.relative_path);
                        let path = Path::new(&asset.path).join(relative);
                        if !segment.available || !path.is_file() {
                            missing.push(path.display().to_string());
                            continue;
                        }
                        stretches.push((path, from, start, length));
                    }
                }
                AssetKind::Graphic => {
                    // Graphics on hidden tracks are not rendered and stay out.
                    if let Some(made) = graphics.iter().find(|w| w.clip == clip.id) {
                        stretches.push((made.path.clone(), 0, clip.start_us, clip.duration_us));
                    }
                }
                AssetKind::Video | AssetKind::Audio | AssetKind::Image => {
                    still = asset.kind == AssetKind::Image;
                    let path = PathBuf::from(&asset.path);
                    if path.is_file() {
                        let from = if still { 0 } else { clip.in_us };
                        stretches.push((path, from, clip.start_us, clip.duration_us));
                    } else {
                        missing.push(asset.path.clone());
                    }
                }
            }
            // A graphic is written as it plays; a still has no time to speed up.
            let speed = match asset.kind {
                AssetKind::Graphic | AssetKind::Image => 1.0,
                _ => clip.speed,
            };
            let sound = asset
                .stream(&clip.stream)
                .is_some_and(|s| s.kind == StreamKind::Sound);
            for (path, from, start, length) in stretches {
                let start_frame = frame(start, fps);
                let frames = frame(start + length, fps).saturating_sub(start_frame);
                if frames == 0 {
                    continue;
                }
                let source = source_for(path, still);
                lane.pieces.push(Piece {
                    source,
                    name: if sound && asset.kind == AssetKind::Recording {
                        format!("{} {}", asset.name, clip.stream)
                    } else {
                        asset.name.clone()
                    },
                    start: start_frame,
                    frames,
                    from_us: from,
                    speed,
                    enabled: !(sound && clip.mix.muted),
                });
            }
        }
        lane.pieces.sort_by_key(|p| p.start);
        match track.kind {
            TrackKind::Video => video.push(lane),
            TrackKind::Audio => audio.push(lane),
        }
    }
    for source in &mut sources {
        probe(source);
    }
    // A file that would not say how long it is runs at least as far as it is used.
    let pieces = video.iter().chain(&audio).flat_map(|l| &l.pieces);
    for piece in pieces.clone() {
        let needed = piece.from_us + source_len(piece.frames * 1_000_000 / fps as u64, piece.speed);
        let source = &mut sources[piece.source];
        source.duration_us = source.duration_us.max(needed);
    }
    let frames = pieces.map(|p| p.start + p.frames).max().unwrap_or(0).max(1);
    let chapters = crate::chapters::timeline(&document.chapters, document)
        .into_iter()
        .map(|(at, title)| (frame(at, fps), title))
        .filter(|(at, _)| *at < frames)
        .collect();
    let mut notes = build_notes(canvas);
    if !missing.is_empty() {
        let mut seen = std::collections::HashSet::new();
        missing.retain(|path| seen.insert(path.clone()));
        notes.push(format!(
            "Left out because the file is missing: {}.",
            missing.join(", ")
        ));
    }
    Ok(Handoff {
        name: name.to_string(),
        canvas,
        fps,
        frames,
        sources,
        video,
        audio,
        chapters,
        notes,
    })
}

fn probe(source: &mut Source) {
    use crate::media::ffmpeg;
    if let Ok(info) = ffmpeg::probe_video(&source.path) {
        source.size = Some((info.width, info.height));
        if !source.still {
            source.rate = Some(info.rate);
        }
    }
    if !source.still {
        source.duration_us = ffmpeg::duration_us(&source.path).unwrap_or(0);
        source.sound = ffmpeg::audio_format(&source.path).ok().flatten();
    }
}

fn esc(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\t' | '\n'))
        .fold(String::new(), |mut out, c| {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                c => out.push(c),
            }
            out
        })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `file:///…`, the form both formats take for an absolute path.
fn file_url(path: &Path) -> String {
    url::Url::from_file_path(path)
        .map(String::from)
        .unwrap_or_else(|_| format!("file://{}", path.display()))
}

/// A frame rate as FCP7 XML writes it: a whole `timebase`, and `ntsc` for the 1000/1001
/// rates (29.97 is 30 with NTSC on).
fn xmeml_rate((num, den): (u32, u32)) -> (u32, bool) {
    let rate = num as f64 / den.max(1) as f64;
    let whole = rate.round().max(1.0);
    if (rate - whole).abs() / rate <= 1e-4 {
        return (whole as u32, false);
    }
    let ntsc = (rate * 1.001).round().max(1.0);
    if (rate - ntsc / 1.001).abs() / rate <= 1e-4 {
        return (ntsc as u32, true);
    }
    (whole as u32, false)
}

fn rate_tag((timebase, ntsc): (u32, bool)) -> String {
    format!(
        "<rate><timebase>{timebase}</timebase><ntsc>{}</ntsc></rate>",
        if ntsc { "TRUE" } else { "FALSE" }
    )
}

fn gcd(a: u128, b: u128) -> u128 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// `num / den` seconds as FCPXML writes a time: `0s`, `2s` or `13/60s`.
fn seconds(num: u128, den: u128) -> String {
    if num == 0 {
        return "0s".into();
    }
    let d = gcd(num, den);
    let (n, den) = (num / d, den / d);
    if den == 1 {
        format!("{n}s")
    } else {
        format!("{n}/{den}s")
    }
}

impl Handoff {
    /// `frames` at the timeline's rate as FCPXML writes a time.
    fn time(&self, frames: u64) -> String {
        seconds(frames as u128, self.fps as u128)
    }

    /// The frame rate of an asset's format in FCPXML: its own when it moves, the timeline's
    /// when that is not known, none for a still or a sound.
    fn asset_rate(&self, index: usize) -> Option<(u32, u32)> {
        let source = &self.sources[index];
        if source.still || source.size.is_none() {
            return None;
        }
        Some(source.rate.unwrap_or((self.fps, 1)))
    }

    /// How much a picture of another size than the frame is scaled, as a percentage, and
    /// whether it fills the frame: on a short (9:16) the app fills it, centred, cropping what
    /// sticks out; on the video it fits inside, as the screen sits in a layout. `None` when
    /// it is the frame's size already.
    fn scale(&self, index: usize) -> Option<(f64, bool)> {
        let (w, h) = self.sources[index].size?;
        let (cw, ch) = self.canvas;
        if (w, h) == (cw, ch) || w == 0 || h == 0 {
            return None;
        }
        let fill = cw < ch;
        let (x, y) = (cw as f64 / w as f64, ch as f64 / h as f64);
        let scale = if fill { x.max(y) } else { x.min(y) } * 100.0;
        Some(((scale * 1000.0).round() / 1000.0, fill))
    }

    fn source_frames(&self, index: usize) -> u64 {
        let source = &self.sources[index];
        if source.still {
            return 0;
        }
        frame(source.duration_us, self.fps).max(1)
    }

    /// Final Cut Pro XML 1.9, which Final Cut Pro 10.5 and later and DaVinci Resolve open.
    /// The storyline is one gap as long as the edit; every track is a lane on it, pictures
    /// above (bottom track first) and sound below.
    pub fn fcpxml(&self) -> String {
        let mut resources = String::new();
        let mut formats: HashMap<(Option<(u32, u32)>, Option<(u32, u32)>), String> = HashMap::new();
        let mut next = 1;
        let mut format = |resources: &mut String, rate: Option<(u32, u32)>, size| {
            formats
                .entry((rate, size))
                .or_insert_with(|| {
                    let id = format!("r{next}");
                    next += 1;
                    let _ = write!(resources, "        <format id=\"{id}\"");
                    match rate {
                        Some((num, den)) => {
                            let _ = write!(resources, " frameDuration=\"{den}/{num}s\"");
                        }
                        None => resources.push_str(" name=\"FFVideoFormatRateUndefined\""),
                    }
                    if let Some((w, h)) = size {
                        let _ = write!(resources, " width=\"{w}\" height=\"{h}\"");
                    }
                    resources.push_str("/>\n");
                    id
                })
                .clone()
        };
        let sequence_format = format(
            &mut resources,
            Some((self.fps, 1)),
            Some((self.canvas.0, self.canvas.1)),
        );
        let mut assets = String::new();
        for (index, source) in self.sources.iter().enumerate() {
            let id = format!("a{}", index + 1);
            let mut attrs = format!(
                "id=\"{id}\" name=\"{}\" start=\"0s\" duration=\"{}\"",
                esc(&file_name(&source.path)),
                self.time(self.source_frames(index))
            );
            if source.size.is_some() {
                let f = format(&mut resources, self.asset_rate(index), source.size);
                let _ = write!(attrs, " hasVideo=\"1\" format=\"{f}\"");
            }
            if let Some((rate, channels)) = source.sound {
                let _ = write!(
                    attrs,
                    " hasAudio=\"1\" audioSources=\"1\" audioChannels=\"{channels}\" audioRate=\"{rate}\""
                );
            }
            let _ = writeln!(
                assets,
                "        <asset {attrs}>\n            <media-rep kind=\"original-media\" src=\"{}\"/>\n        </asset>",
                esc(&file_url(&source.path))
            );
        }
        let mut clips: Vec<(u64, String)> = Vec::new();
        let lanes = self
            .video
            .iter()
            .enumerate()
            .map(|(i, l)| (i as i64 + 1, l, false))
            .chain(
                self.audio
                    .iter()
                    .enumerate()
                    .map(|(i, l)| (-(i as i64) - 1, l, true)),
            );
        for (lane, track, sound) in lanes {
            for piece in &track.pieces {
                let source = &self.sources[piece.source];
                let mut attrs = format!(
                    "ref=\"a{}\" lane=\"{lane}\" offset=\"{}\" name=\"{}\" duration=\"{}\"",
                    piece.source + 1,
                    self.time(piece.start),
                    esc(&piece.name),
                    self.time(piece.frames)
                );
                // The in point on the file's own frames (13/60 s would be off a 30 fps
                // file's), so Final Cut has nothing to snap; places stay on the timeline's.
                // At another speed the clip's own time is the retimed one (FCPXML timeMap):
                // its start is the file's in point over the speed, and the map runs the
                // whole file, from its start to its end at that speed.
                let (p, q) = speed_ratio(piece.speed);
                let mut time_map = None;
                if !source.still {
                    let (num, den) = self.asset_rate(piece.source).unwrap_or((self.fps, 1));
                    let (num, den) = (num as u128, den as u128);
                    let us = piece.from_us as u128;
                    let frames = (2 * us * num + den * 1_000_000) / (2 * den * 1_000_000);
                    let _ = write!(attrs, " start=\"{}\"", seconds(frames * den * q, num * p));
                    if p != q {
                        let length = self.source_frames(piece.source) as u128;
                        let fps = self.fps as u128;
                        time_map = Some(format!(
                            "<timeMap>\n                                <timept time=\"0s\" value=\"0s\" interp=\"linear\"/>\n                                <timept time=\"{}\" value=\"{}\" interp=\"linear\"/>\n                            </timeMap>",
                            seconds(length * q, fps * p),
                            seconds(length, fps)
                        ));
                    }
                }
                // Each track keeps to its own kind: sound comes from the sound tracks.
                if source.size.is_some() && source.sound.is_some() {
                    let _ = write!(
                        attrs,
                        " srcEnable=\"{}\"",
                        if sound { "audio" } else { "video" }
                    );
                }
                if !track.enabled || !piece.enabled {
                    attrs.push_str(" enabled=\"0\"");
                }
                let tag = if source.still { "video" } else { "asset-clip" };
                // On a short a picture of another shape fills the frame as it does here (Final
                // Cut and Resolve fit it by default, which leaves bars); fitting is the default.
                let conform = (!sound && self.scale(piece.source).is_some_and(|(_, fill)| fill))
                    .then_some("<adjust-conform type=\"fill\"/>");
                let inner: Vec<&str> = time_map.as_deref().into_iter().chain(conform).collect();
                let element = if inner.is_empty() {
                    format!("                        <{tag} {attrs}/>")
                } else {
                    let mut element = format!("                        <{tag} {attrs}>\n");
                    for part in inner {
                        let _ = writeln!(element, "                            {part}");
                    }
                    let _ = write!(element, "                        </{tag}>");
                    element
                };
                clips.push((piece.start, element));
            }
        }
        clips.sort_by_key(|(start, _)| *start);
        let total = self.time(self.frames);
        let mut out = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE fcpxml>\n<fcpxml version=\"1.9\">\n    <resources>\n",
        );
        out.push_str(&resources);
        out.push_str(&assets);
        let name = esc(&self.name);
        let _ = write!(
            out,
            "    </resources>\n    <library>\n        <event name=\"{name}\">\n            <project name=\"{name}\">\n                <sequence format=\"{sequence_format}\" duration=\"{total}\" tcStart=\"0s\" tcFormat=\"NDF\" audioLayout=\"stereo\" audioRate=\"48k\">\n                    <spine>\n                        <gap name=\"Gap\" offset=\"0s\" start=\"0s\" duration=\"{total}\">\n"
        );
        for (_, clip) in clips {
            for line in clip.lines() {
                out.push_str("    ");
                out.push_str(line);
                out.push('\n');
            }
        }
        // Chapters as chapter markers on the gap, whose time is the timeline's.
        for (at, title) in &self.chapters {
            let _ = writeln!(
                out,
                "                            <chapter-marker start=\"{}\" duration=\"{}\" value=\"{}\" posterOffset=\"0s\"/>",
                self.time(*at),
                self.time(1),
                esc(title)
            );
        }
        out.push_str("                        </gap>\n                    </spine>\n                </sequence>\n            </project>\n        </event>\n    </library>\n</fcpxml>\n");
        out
    }

    /// Final Cut Pro 7 XML (xmeml 4), which Premiere Pro and DaVinci Resolve open.
    pub fn xmeml(&self) -> String {
        let rate = rate_tag((self.fps, false));
        let sound_format =
            "<samplecharacteristics><depth>16</depth><samplerate>48000</samplerate></samplecharacteristics>";
        let mut defined = vec![false; self.sources.len()];
        let mut item = 0;
        let file = |out: &mut String, index: usize, defined: &mut Vec<bool>| {
            if defined[index] {
                let _ = write!(out, "<file id=\"file-{}\"/>", index + 1);
                return;
            }
            defined[index] = true;
            let source = &self.sources[index];
            // The file at its own rate (a 30 fps file on a 60 fps timeline says 30); a file
            // with no rate of its own (a still, a sound) takes the timeline's.
            let (file_rate, file_frames) = match source.rate {
                Some(own) if !source.still => {
                    let (timebase, ntsc) = xmeml_rate(own);
                    let per_second = if ntsc {
                        timebase as f64 / 1.001
                    } else {
                        timebase as f64
                    };
                    let frames = (source.duration_us as f64 * per_second / 1e6).round() as u64;
                    (rate_tag((timebase, ntsc)), frames.max(1))
                }
                _ => (rate.clone(), self.file_frames(index)),
            };
            let _ = write!(
                out,
                "<file id=\"file-{}\"><name>{}</name><pathurl>{}</pathurl>{file_rate}<duration>{file_frames}</duration><media>",
                index + 1,
                esc(&file_name(&source.path)),
                esc(&file_url(&source.path).replacen("file:///", "file://localhost/", 1)),
            );
            if let Some((w, h)) = source.size {
                let _ = write!(
                    out,
                    "<video><samplecharacteristics>{file_rate}<width>{w}</width><height>{h}</height><pixelaspectratio>square</pixelaspectratio></samplecharacteristics></video>"
                );
            }
            if let Some((rate, channels)) = source.sound {
                let _ = write!(
                    out,
                    "<audio><samplecharacteristics><depth>16</depth><samplerate>{rate}</samplerate></samplecharacteristics><channelcount>{channels}</channelcount></audio>"
                );
            }
            out.push_str("</media></file>");
        };
        let mut tracks = |out: &mut String, lanes: &[Lane], sound: bool| {
            for lane in lanes {
                out.push_str("<track>");
                for piece in &lane.pieces {
                    item += 1;
                    let source = &self.sources[piece.source];
                    // Where in the file, in the timeline's frames.
                    let media_in = if source.still {
                        0
                    } else {
                        frame(piece.from_us, self.fps)
                    };
                    let file_frames = self.file_frames(piece.source);
                    // At another speed, the clip's in, out and length are in its retimed
                    // frames (the file's over the speed), as Final Cut 7, Premiere and
                    // Resolve write them, and the Time Remap effect maps them to the file's.
                    let (p, q) = speed_ratio(piece.speed);
                    let retime = |frames: u64| ((2 * frames as u128 * q + p) / (2 * p)) as u64;
                    let from = retime(media_in);
                    let to = from + piece.frames;
                    let duration = retime(file_frames).max(to);
                    let _ = write!(
                        out,
                        "<clipitem id=\"clipitem-{item}\"><name>{}</name><enabled>{}</enabled><duration>{duration}</duration>{rate}<start>{}</start><end>{}</end><in>{from}</in><out>{to}</out>",
                        esc(&piece.name),
                        if lane.enabled && piece.enabled { "TRUE" } else { "FALSE" },
                        piece.start,
                        piece.start + piece.frames,
                    );
                    file(out, piece.source, &mut defined);
                    if sound {
                        out.push_str("<sourcetrack><mediatype>audio</mediatype><trackindex>1</trackindex></sourcetrack>");
                    }
                    if p != q && !source.still {
                        let media_out = media_in + source_len(piece.frames, piece.speed);
                        time_remap(
                            out,
                            if sound { "audio" } else { "video" },
                            piece.speed,
                            [(from, media_in), (to, media_out)],
                            (duration, file_frames),
                        );
                    }
                    // A picture of another size is scaled to the frame as here (Premiere places
                    // it at 100%).
                    if let Some((scale, _)) = self.scale(piece.source).filter(|_| !sound) {
                        let _ = write!(
                            out,
                            "<filter><effect><name>Basic Motion</name><effectid>basic</effectid><effectcategory>motion</effectcategory><effecttype>motion</effecttype><mediatype>video</mediatype><parameter><parameterid>scale</parameterid><name>Scale</name><valuemin>0</valuemin><valuemax>1000</valuemax><value>{scale}</value></parameter></effect></filter>"
                        );
                    }
                    out.push_str("</clipitem>");
                }
                let _ = write!(
                    out,
                    "<enabled>{}</enabled><locked>FALSE</locked></track>",
                    if lane.enabled { "TRUE" } else { "FALSE" }
                );
            }
        };
        let (w, h) = self.canvas;
        let mut out = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE xmeml>\n<xmeml version=\"4\"><sequence id=\"sequence-1\"><name>{}</name><duration>{}</duration>{rate}<media><video><format><samplecharacteristics>{rate}<width>{w}</width><height>{h}</height><pixelaspectratio>square</pixelaspectratio></samplecharacteristics></format>",
            esc(&self.name),
            self.frames
        );
        tracks(&mut out, &self.video, false);
        let _ = write!(
            out,
            "</video><audio><numOutputChannels>2</numOutputChannels><format>{sound_format}</format>"
        );
        tracks(&mut out, &self.audio, true);
        let _ = write!(
            out,
            "</audio></media><timecode>{rate}<string>00:00:00:00</string><frame>0</frame><displayformat>NDF</displayformat></timecode>"
        );
        // Chapters as sequence markers.
        for (at, title) in &self.chapters {
            let _ = write!(
                out,
                "<marker><name>{}</name><comment></comment><in>{at}</in><out>-1</out></marker>",
                esc(title)
            );
        }
        out.push_str("</sequence></xmeml>\n");
        out
    }

    /// A file's length in frames for FCP7 XML; a still runs as long as its longest use.
    fn file_frames(&self, index: usize) -> u64 {
        if self.sources[index].still {
            return self
                .video
                .iter()
                .flat_map(|l| &l.pieces)
                .filter(|p| p.source == index)
                .map(|p| p.frames)
                .max()
                .unwrap_or(1);
        }
        self.source_frames(index)
    }

    /// What the folder's read-me says.
    pub fn read_me(&self) -> String {
        let name = super::graphics_out::file_safe(&self.name);
        let mut text = format!(
            "{name}.fcpxml opens in Final Cut Pro (File > Import > XML) and DaVinci Resolve \
             (File > Import > Timeline).\n{name}.xml opens in Premiere Pro (File > Import) and \
             DaVinci Resolve.\n\nCarried over: every cut and where each clip sits, on the same \
             tracks, with its speed, at {w}x{h} and {fps} fps. Hidden and muted tracks and muted clips come in \
             turned off. Chapters are markers. The graphics are the see-through MOVs in the \
             Graphics folder.\n",
            w = self.canvas.0,
            h = self.canvas.1,
            fps = self.fps
        );
        for note in &self.notes {
            text.push('\n');
            text.push_str(note);
            text.push('\n');
        }
        text
    }
}

/// The FCP7 XML Time Remap effect for a clip at a constant `speed`: its in and out (clip
/// frames, file frames), and its whole length (clip frames, file frames). The speed graph's
/// keyframes are the ones Final Cut 7 and Premiere write: from the clip's start (when its in
/// point is not on it), at its in and out points, to its end.
fn time_remap(
    out: &mut String,
    kind: &str,
    speed: f64,
    [(at_in, media_in), (at_out, media_out)]: [(u64, u64); 2],
    (length, media_length): (u64, u64),
) {
    let percent = (speed * 1000.0).round() / 10.0;
    let parameter = |id: &str, range: Option<(i64, u64)>, value: &str| {
        let range = range
            .map(|(min, max)| format!("<valuemin>{min}</valuemin><valuemax>{max}</valuemax>"))
            .unwrap_or_default();
        format!("<parameter><parameterid>{id}</parameterid><name>{id}</name>{range}<value>{value}</value></parameter>")
    };
    let _ = write!(
        out,
        "<filter><effect><name>Time Remap</name><effectid>timeremap</effectid><effectcategory>motion</effectcategory><effecttype>motion</effecttype><mediatype>{kind}</mediatype>{}{}{}{}",
        parameter("variablespeed", Some((0, 1)), "0"),
        parameter("speed", Some((-100_000, 100_000)), &percent.to_string()),
        parameter("reverse", None, "FALSE"),
        parameter("frameblending", None, "FALSE"),
    );
    let _ = write!(
        out,
        "<parameter><parameterid>graphdict</parameterid><name>graphdict</name><valuemin>0</valuemin><valuemax>{media_length}</valuemax><value>0</value>"
    );
    let mut key = |when: u64, value: u64, flag: &str| {
        let _ = write!(
            out,
            "<keyframe><when>{when}</when><value>{value}</value><speedvirtualkf>TRUE</speedvirtualkf><{flag}>TRUE</{flag}></keyframe>"
        );
    };
    if at_in > 0 {
        key(0, 0, "speedkfstart");
    }
    key(at_in, media_in, "speedkfin");
    key(at_out, media_out, "speedkfout");
    if at_out < length {
        key(length, media_length, "speedkfend");
    }
    out.push_str(
        "<interpolation><name>FCPCurve</name></interpolation></parameter></effect></filter>",
    );
}

/// Writes `handoff` into `folder` as `<name>.fcpxml`, `<name>.xml` and `Read me.txt`.
pub fn write(handoff: &Handoff, folder: &Path) -> Result<(), String> {
    let stem = super::graphics_out::file_safe(&handoff.name);
    for (file, text) in [
        (format!("{stem}.fcpxml"), handoff.fcpxml()),
        (format!("{stem}.xml"), handoff.xmeml()),
        ("Read me.txt".to_string(), handoff.read_me()),
    ] {
        crate::files::write_atomic(&folder.join(&file), text.as_bytes())
            .map_err(|e| format!("Could not write {file}: {e}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::{Asset, Clip, Role, Stream, Track};

    fn well_formed(xml: &str) {
        let mut reader = quick_xml::Reader::from_str(xml);
        let mut depth = 0i32;
        loop {
            match reader.read_event().expect("well-formed XML") {
                quick_xml::events::Event::Start(_) => depth += 1,
                quick_xml::events::Event::End(_) => depth -= 1,
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
        }
        assert_eq!(depth, 0);
    }

    /// The text of every element at `path` (names from the root, `/` between).
    fn texts(xml: &str, path: &str) -> Vec<String> {
        use quick_xml::events::Event;
        let mut reader = quick_xml::Reader::from_str(xml);
        let mut stack: Vec<String> = Vec::new();
        let mut found = Vec::new();
        loop {
            match reader.read_event().expect("well-formed XML") {
                Event::Start(e) => stack.push(e.name().as_ref().to_string()),
                Event::End(_) => {
                    stack.pop();
                }
                Event::Text(t) if stack.join("/") == path => {
                    found.push(t.as_ref().to_string());
                }
                Event::Eof => break,
                _ => {}
            }
        }
        found
    }

    /// Every element named `tag`, as its attributes by name (as written), in document order.
    fn elements(xml: &str, tag: &str) -> Vec<HashMap<String, String>> {
        use quick_xml::events::Event;
        let mut reader = quick_xml::Reader::from_str(xml);
        let mut found = Vec::new();
        loop {
            match reader.read_event().expect("well-formed XML") {
                Event::Start(e) | Event::Empty(e) if e.name().as_ref() == tag => {
                    found.push(
                        e.attributes()
                            .map(|a| {
                                let a = a.unwrap();
                                (a.key.as_ref().to_string(), a.value.to_string())
                            })
                            .collect(),
                    );
                }
                Event::Eof => break,
                _ => {}
            }
        }
        found
    }

    fn movie(name: &str, seconds: u64, rate: (u32, u32)) -> Source {
        Source {
            path: PathBuf::from(format!("/media/{name}")),
            duration_us: seconds * 1_000_000,
            size: Some((1920, 1080)),
            rate: Some(rate),
            sound: Some((48_000, 2)),
            still: false,
        }
    }

    /// A piece at `start` for `frames` (both at 60 fps) from `from_s` seconds into its file.
    fn piece(source: usize, start: u64, from_s: f64, frames: u64) -> Piece {
        Piece {
            source,
            name: format!("clip {source}"),
            start,
            frames,
            from_us: (from_s * 1e6).round() as u64,
            speed: 1.0,
            enabled: true,
        }
    }

    /// A 60 fps timeline over `sources`, one video lane of `pieces`.
    fn timeline(sources: Vec<Source>, pieces: Vec<Piece>) -> Handoff {
        let frames = pieces.iter().map(|p| p.start + p.frames).max().unwrap_or(1);
        Handoff {
            name: "Rates".into(),
            canvas: (1920, 1080),
            fps: 60,
            frames,
            sources,
            video: vec![Lane {
                name: "V1".into(),
                enabled: true,
                pieces,
            }],
            audio: Vec::new(),
            chapters: Vec::new(),
            notes: Vec::new(),
        }
    }

    #[test]
    fn pictures_fill_a_short_and_fit_the_video() {
        let mut screen = movie("screen.mp4", 10, (30, 1));
        screen.size = Some((1280, 720));
        let mut big = movie("big.mp4", 10, (30, 1));
        big.size = Some((3840, 2160));
        let same = movie("same.mp4", 10, (30, 1));
        let mut handoff = timeline(
            vec![screen, big, same],
            vec![
                piece(0, 0, 0.0, 60),
                piece(1, 60, 0.0, 60),
                piece(2, 120, 0.0, 60),
            ],
        );
        // The video: a picture of another size fits inside, as Final Cut and Resolve do by
        // default; Premiere is told the scale (it places it at 100%).
        let fcpxml = handoff.fcpxml();
        well_formed(&fcpxml);
        assert!(!fcpxml.contains("adjust-conform"), "{fcpxml}");
        let scales = |xml: &str| {
            texts(
                xml,
                "xmeml/sequence/media/video/track/clipitem/filter/effect/parameter/value",
            )
        };
        let xml = handoff.xmeml();
        well_formed(&xml);
        assert_eq!(scales(&xml), ["150", "50"]);
        assert!(!handoff.read_me().contains("framing"));

        // A short: each picture fills the 9:16 frame, centred, as the app's export does.
        handoff.canvas = (1080, 1920);
        handoff.notes = build_notes((1080, 1920));
        let fcpxml = handoff.fcpxml();
        well_formed(&fcpxml);
        assert_eq!(elements(&fcpxml, "adjust-conform").len(), 3, "{fcpxml}");
        assert!(fcpxml.contains("<adjust-conform type=\"fill\"/>"));
        let xml = handoff.xmeml();
        well_formed(&xml);
        assert_eq!(scales(&xml), ["266.667", "88.889", "177.778"]);
        assert!(handoff
            .read_me()
            .contains("A short's framing is not carried over"));
    }

    #[test]
    fn rates_are_written_as_timebase_and_ntsc() {
        assert_eq!(xmeml_rate((30, 1)), (30, false));
        assert_eq!(xmeml_rate((60, 1)), (60, false));
        assert_eq!(xmeml_rate((25, 1)), (25, false));
        assert_eq!(xmeml_rate((30000, 1001)), (30, true));
        assert_eq!(xmeml_rate((60000, 1001)), (60, true));
        assert_eq!(xmeml_rate((24000, 1001)), (24, true));
        // A recording's measured average lands on the rate it is near.
        assert_eq!(xmeml_rate((2997, 100)), (30, true));
    }

    /// Each file says its own rate (30 for a 30 fps file, 29.97 as 30 with NTSC), and its
    /// length in its own frames; the clip's times stay in the timeline's 60 fps.
    #[test]
    fn each_file_says_its_own_rate_in_fcp7_xml() {
        let handoff = timeline(
            vec![
                movie("thirty.mp4", 10, (30, 1)),
                movie("ntsc.mov", 10, (30000, 1001)),
            ],
            vec![piece(0, 0, 2.0, 60), piece(1, 60, 0.5, 60)],
        );
        let xml = handoff.xmeml();
        well_formed(&xml);
        let clip = "xmeml/sequence/media/video/track/clipitem";
        assert_eq!(texts(&xml, &format!("{clip}/rate/timebase")), ["60", "60"]);
        assert_eq!(
            texts(&xml, &format!("{clip}/file/rate/timebase")),
            ["30", "30"]
        );
        assert_eq!(
            texts(&xml, &format!("{clip}/file/rate/ntsc")),
            ["FALSE", "TRUE"]
        );
        let sample = format!("{clip}/file/media/video/samplecharacteristics/rate");
        assert_eq!(texts(&xml, &format!("{sample}/timebase")), ["30", "30"]);
        assert_eq!(texts(&xml, &format!("{sample}/ntsc")), ["FALSE", "TRUE"]);
        // Ten seconds: 300 frames at 30, 299.7 (300) at 29.97; 600 at the timeline's 60.
        assert_eq!(
            texts(&xml, &format!("{clip}/file/duration")),
            ["300", "300"]
        );
        assert_eq!(texts(&xml, &format!("{clip}/duration")), ["600", "600"]);
        assert_eq!(texts(&xml, &format!("{clip}/in")), ["120", "30"]);
        assert_eq!(texts(&xml, &format!("{clip}/out")), ["180", "90"]);
        assert_eq!(texts(&xml, &format!("{clip}/start")), ["0", "60"]);
        // The sequence keeps the timeline's rate.
        assert_eq!(texts(&xml, "xmeml/sequence/rate/timebase"), ["60"]);
    }

    /// An FCPXML time (`2s`, `13/60s`) in seconds.
    fn secs(time: &str) -> f64 {
        let time = time.trim_end_matches('s');
        match time.split_once('/') {
            Some((n, d)) => n.parse::<f64>().unwrap() / d.parse::<f64>().unwrap(),
            None => time.parse().unwrap(),
        }
    }

    /// The asset-clips on each lane, as (offset, duration, start) in seconds.
    fn lanes(fcpxml: &str) -> HashMap<String, Vec<(f64, f64, f64)>> {
        let mut lanes: HashMap<String, Vec<(f64, f64, f64)>> = HashMap::new();
        for clip in elements(fcpxml, "asset-clip") {
            lanes.entry(clip["lane"].clone()).or_default().push((
                secs(&clip["offset"]),
                secs(&clip["duration"]),
                secs(&clip["start"]),
            ));
        }
        lanes
    }

    /// In points land on each file's own frames (a 30 fps file and a 29.97 one on a 60 fps
    /// timeline), while places and lengths stay on the timeline's, end to end.
    #[test]
    fn in_points_sit_on_each_files_own_frames_in_fcpxml() {
        let thirteen = 13.0 / 60.0;
        let handoff = timeline(
            vec![
                movie("thirty.mp4", 10, (30, 1)),
                movie("ntsc.mov", 10, (30000, 1001)),
            ],
            vec![
                // 13/60 s is between the 30 fps file's frames 6 and 7.
                piece(0, 0, thirteen, 13),
                // Cut on from the same place: 26/60 s is its frame 13.
                piece(0, 13, 2.0 * thirteen, 7),
                // 2 s is frame 59.94 of a 29.97 file: frame 60 is 1001/500 s.
                piece(1, 20, 2.0, 40),
            ],
        );
        let fcpxml = handoff.fcpxml();
        well_formed(&fcpxml);
        let clips = elements(&fcpxml, "asset-clip");
        let starts: Vec<&str> = clips.iter().map(|c| c["start"].as_str()).collect();
        assert_eq!(starts, ["7/30s", "13/30s", "1001/500s"], "{fcpxml}");
        let offsets: Vec<&str> = clips.iter().map(|c| c["offset"].as_str()).collect();
        assert_eq!(offsets, ["0s", "13/60s", "1/3s"]);
        let durations: Vec<&str> = clips.iter().map(|c| c["duration"].as_str()).collect();
        assert_eq!(durations, ["13/60s", "7/60s", "2/3s"]);
        // Each start is a whole number of its file's frames.
        let formats = elements(&fcpxml, "format");
        let assets = elements(&fcpxml, "asset");
        for clip in &clips {
            let asset = assets.iter().find(|a| a["id"] == clip["ref"]).unwrap();
            let format = formats.iter().find(|f| f["id"] == asset["format"]).unwrap();
            let frame = &format["frameDuration"];
            let frames = secs(&clip["start"]) / secs(frame);
            assert!(
                (frames - frames.round()).abs() < 1e-9,
                "{clip:?} is off its frames"
            );
        }
        // No gap or overlap: each clip ends where the next begins.
        let lane = &lanes(&fcpxml)["1"];
        for pair in lane.windows(2) {
            assert!((pair[0].0 + pair[0].1 - pair[1].0).abs() < 1e-9, "{lane:?}");
        }
        // FCP7 XML keeps the timeline's frames.
        let xml = handoff.xmeml();
        assert_eq!(
            texts(&xml, "xmeml/sequence/media/video/track/clipitem/in"),
            ["13", "26", "120"]
        );
    }

    /// A 2x clip then a 0.5x one from a 10 s file, each with its linked sound below: FCPXML
    /// maps each clip's retimed time onto the file's, and FCP7 XML carries a Time Remap whose
    /// speed graph covers the same stretch of the file.
    #[test]
    fn speed_changes_are_carried_in_both_files() {
        let fast = Piece {
            speed: 2.0,
            ..piece(0, 0, 1.0, 60)
        };
        let slow = Piece {
            speed: 0.5,
            ..piece(0, 60, 3.0, 120)
        };
        let mut handoff = timeline(
            vec![movie("talk.mp4", 10, (30, 1))],
            vec![fast.clone(), slow.clone()],
        );
        handoff.audio = vec![Lane {
            name: "A1".into(),
            enabled: true,
            pieces: vec![fast, slow],
        }];

        let fcpxml = handoff.fcpxml();
        well_formed(&fcpxml);
        let clips = elements(&fcpxml, "asset-clip");
        let points = elements(&fcpxml, "timept");
        assert_eq!(clips.len(), 4);
        assert_eq!(points.len(), 8, "a map of two points on each clip");
        assert!(points.iter().all(|p| p["interp"] == "linear"));
        // Each clip, sound and picture alike: (offset, duration, file in, file out) in seconds.
        let mut played = Vec::new();
        for (clip, map) in clips.iter().zip(points.chunks(2)) {
            assert_eq!(
                (map[0]["time"].as_str(), map[0]["value"].as_str()),
                ("0s", "0s")
            );
            // The map runs the whole file (10 s) at the clip's speed.
            assert_eq!(map[1]["value"], "10s");
            let rate = secs(&map[1]["value"]) / secs(&map[1]["time"]);
            let (start, duration) = (secs(&clip["start"]), secs(&clip["duration"]));
            played.push((
                secs(&clip["offset"]),
                duration,
                start * rate,
                (start + duration) * rate,
            ));
        }
        played.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(
            played,
            [
                (0.0, 1.0, 1.0, 3.0),
                (0.0, 1.0, 1.0, 3.0),
                (1.0, 2.0, 3.0, 4.0),
                (1.0, 2.0, 3.0, 4.0)
            ]
        );
        assert!(fcpxml.contains("<timept time=\"5s\" value=\"10s\" interp=\"linear\"/>"));
        assert!(fcpxml.contains("<timept time=\"20s\" value=\"10s\" interp=\"linear\"/>"));
        // The map comes first inside the clip, as the DTD orders it.
        assert!(fcpxml.contains("srcEnable=\"video\">\n                                <timeMap>"));

        let xml = handoff.xmeml();
        well_formed(&xml);
        for (kind, path) in [
            ("video", "xmeml/sequence/media/video/track/clipitem"),
            ("audio", "xmeml/sequence/media/audio/track/clipitem"),
        ] {
            let at = |tag: &str| texts(&xml, &format!("{path}/{tag}"));
            assert_eq!(at("start"), ["0", "60"]);
            assert_eq!(at("end"), ["60", "180"]);
            // In and out are the clip's retimed frames: the file's 60 at 2x is 30, its 180
            // at 0.5x is 360; each spans the clip's length on the timeline.
            assert_eq!(at("in"), ["30", "360"]);
            assert_eq!(at("out"), ["90", "480"]);
            // The file's 600 frames, retimed.
            assert_eq!(at("duration"), ["300", "1200"]);
            let effect = format!("{path}/filter/effect");
            assert_eq!(texts(&xml, &format!("{effect}/effectid")), ["timeremap"; 2]);
            assert_eq!(texts(&xml, &format!("{effect}/mediatype")), [kind; 2]);
            let parameter = format!("{effect}/parameter");
            assert_eq!(
                texts(&xml, &format!("{parameter}/parameterid")),
                [
                    "variablespeed",
                    "speed",
                    "reverse",
                    "frameblending",
                    "graphdict"
                ]
                .repeat(2)
            );
            assert_eq!(
                texts(&xml, &format!("{parameter}/value")),
                ["0", "200", "FALSE", "FALSE", "0", "0", "50", "FALSE", "FALSE", "0"]
            );
            // The speed graph: (clip frame, file frame) at the start, in, out and end.
            let keys = format!("{parameter}/keyframe");
            let when = texts(&xml, &format!("{keys}/when"));
            let value = texts(&xml, &format!("{keys}/value"));
            let graph: Vec<(&str, &str)> = when
                .iter()
                .map(String::as_str)
                .zip(value.iter().map(String::as_str))
                .collect();
            assert_eq!(
                graph,
                [
                    ("0", "0"),
                    ("30", "60"),
                    ("90", "180"),
                    ("300", "600"),
                    ("0", "0"),
                    ("360", "180"),
                    ("480", "240"),
                    ("1200", "600")
                ]
            );
        }
        // A clip at normal speed has no Time Remap.
        handoff.video[0].pieces[0].speed = 1.0;
        assert_eq!(handoff.xmeml().matches("timeremap").count(), 3);
        assert_eq!(handoff.fcpxml().matches("<timeMap>").count(), 3);
        assert!(handoff.read_me().contains("with its speed"));
    }

    /// A recording's clip at 2x over two segment files (0-3 s and 3-10 s of the recording):
    /// it plays 1-5 s of the recording, a second of timeline from each file in turn.
    #[test]
    fn a_fast_recording_clip_reads_its_whole_stretch_of_each_segment() {
        let mut fast = clip("c", "r", "screen", 4.0, 1.0, 2.0);
        fast.speed = 2.0;
        assert_eq!(
            within(&fast, 0, 3_000_000),
            Some((1_000_000, 4_000_000, 1_000_000))
        );
        assert_eq!(
            within(&fast, 3_000_000, 10_000_000),
            Some((0, 5_000_000, 1_000_000))
        );
        assert_eq!(within(&fast, 5_000_000, 10_000_000), None);
        let mut slow = clip("c", "r", "screen", 0.0, 2.0, 4.0);
        slow.speed = 0.5;
        assert_eq!(within(&slow, 0, 3_000_000), Some((2_000_000, 0, 2_000_000)));
        assert_eq!(
            within(&slow, 3_000_000, 10_000_000),
            Some((0, 2_000_000, 2_000_000))
        );
    }

    fn clip(id: &str, asset: &str, stream: &str, start_s: f64, in_s: f64, length_s: f64) -> Clip {
        Clip {
            mix: Default::default(),
            grade: None,
            id: id.into(),
            asset: asset.into(),
            stream: stream.into(),
            start_us: (start_s * 1e6) as u64,
            in_us: (in_s * 1e6) as u64,
            duration_us: (length_s * 1e6) as u64,
            link: None,
            follows: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        }
    }

    /// A video file cut in on V1 with its sound on A1 (played faster there), and a graphic on
    /// V2: both files carry every place and in point, each track keeps to its own kind, and the
    /// speed change is named.
    #[test]
    fn the_cut_is_written_for_final_cut_premiere_and_resolve() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let footage = Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/fixtures/clip.mp4");
        let stream = |id: &str, kind, role| Stream {
            id: id.into(),
            kind,
            role,
            name: id.into(),
            audio_path: None,
            fps: None,
        };
        let mut document = EditDocument::default();
        document.assets.push(Asset {
            id: "v".into(),
            name: "Talk & demo".into(),
            kind: AssetKind::Video,
            path: footage.to_string_lossy().into_owned(),
            streams: vec![
                stream("picture", StreamKind::Picture, Role::Overlay),
                stream("sound0", StreamKind::Sound, Role::Background),
            ],
            duration_us: 6_000_000,
            width: 0,
            height: 0,
            pauses: Vec::new(),
            missing: false,
            licence: None,
        });
        let graphic =
            crate::graphics::create(dir.path(), "title", None, &serde_json::Map::new()).unwrap();
        document.assets.push(graphic.clone());
        let mut v1 = Track::new("t1".into(), TrackKind::Video);
        // Its picture is played faster too, linked to the sound.
        let mut picture = clip("c1", "v", "picture", 0.0, 1.0, 2.0);
        picture.speed = 2.0;
        v1.clips.push(picture);
        let mut v2 = Track::new("t2".into(), TrackKind::Video);
        v2.clips
            .push(clip("g1", &graphic.id, "picture", 0.5, 0.0, 1.0));
        let mut a1 = Track::new("t3".into(), TrackKind::Audio);
        let mut sound = clip("c2", "v", "sound0", 0.0, 1.0, 2.0);
        sound.speed = 2.0;
        a1.clips.push(sound);
        // A muted clip comes in turned off.
        let mut a2 = Track::new("t4".into(), TrackKind::Audio);
        let mut quiet = clip("c3", "v", "sound0", 0.0, 0.0, 1.0);
        quiet.mix.muted = true;
        a2.clips.push(quiet);
        document.sequence.tracks = vec![v1, v2, a1, a2];
        let chapter = |id: &str, source_s: f64, title: &str| crate::chapters::Chapter {
            id: id.into(),
            source_us: (source_s * 1e6) as u64,
            title: title.into(),
            media: Some("v".into()),
            edited_us: None,
        };
        document.chapters = vec![
            chapter("ch1", 1.0, "Intro & setup"),
            chapter("ch2", 2.0, "The demo"),
        ];
        let made = Written {
            clip: "g1".into(),
            path: footage.clone(),
            start_us: 500_000,
            duration_us: 1_000_000,
        };
        let handoff = build(dir.path(), &document, "Lesson", (1920, 1080), 30, &[made]).unwrap();
        assert_eq!(handoff.frames, 60);
        assert_eq!(handoff.sources.len(), 1, "one file read three times");
        // The fixture's sound is mono at 48 kHz: the files say so, not stereo.
        assert_eq!(handoff.sources[0].sound, Some((48_000, 1)));
        assert!(handoff.sources[0].size.is_some());
        // Speed changes are carried, so the read-me has nothing to say of them.
        assert_eq!(handoff.notes.len(), 1, "{:?}", handoff.notes);
        assert!(handoff.video[0].pieces[0].speed == 2.0);
        assert!(handoff.audio[0].pieces[0].speed == 2.0);

        // Chapters land where their moment plays (2x: source 2 s is 0.5 s in).
        assert_eq!(
            handoff.chapters,
            vec![
                (0, "Intro & setup".to_string()),
                (15, "The demo".to_string())
            ]
        );

        let fcpxml = handoff.fcpxml();
        well_formed(&fcpxml);
        assert!(fcpxml.contains("<fcpxml version=\"1.9\">"));
        assert!(fcpxml.contains("frameDuration=\"1/30s\" width=\"1920\" height=\"1080\""));
        assert!(fcpxml.contains("name=\"Talk &amp; demo\""));
        assert!(
            fcpxml.contains(
                "hasAudio=\"1\" audioSources=\"1\" audioChannels=\"1\" audioRate=\"48000\""
            ),
            "{fcpxml}"
        );
        assert!(
            fcpxml.contains("lane=\"1\" offset=\"0s\" name=\"Talk &amp; demo\" duration=\"2s\" start=\"1/2s\" srcEnable=\"video\">"),
            "{fcpxml}"
        );
        assert!(fcpxml.contains("lane=\"2\" offset=\"1/2s\""), "{fcpxml}");
        assert!(fcpxml.contains("lane=\"-1\" offset=\"0s\""), "{fcpxml}");
        assert!(fcpxml.contains("srcEnable=\"audio\""));
        assert!(
            fcpxml.contains("lane=\"-2\" offset=\"0s\" name=\"Talk &amp; demo\" duration=\"1s\" start=\"0s\" srcEnable=\"audio\" enabled=\"0\"/>"),
            "{fcpxml}"
        );
        assert_eq!(fcpxml.matches("enabled=\"0\"").count(), 1);
        assert!(fcpxml.contains("<chapter-marker start=\"0s\" duration=\"1/30s\" value=\"Intro &amp; setup\" posterOffset=\"0s\"/>"));
        assert!(
            fcpxml.contains("<chapter-marker start=\"1/2s\" duration=\"1/30s\" value=\"The demo\"")
        );
        // Markers follow the clips inside the gap, as the DTD orders them.
        assert!(fcpxml.rfind("<asset-clip").unwrap() < fcpxml.find("<chapter-marker").unwrap());
        assert!(fcpxml.contains("src=\"file:///"));

        let xml = handoff.xmeml();
        well_formed(&xml);
        assert!(
            xml.contains("<start>0</start><end>60</end><in>15</in><out>75</out>"),
            "{xml}"
        );
        assert!(
            xml.contains("<start>15</start><end>45</end><in>0</in><out>30</out>"),
            "{xml}"
        );
        assert!(xml.contains("<pathurl>file://localhost/"));
        assert!(xml.contains(
            "<samplerate>48000</samplerate></samplecharacteristics><channelcount>1</channelcount>"
        ));
        // The file is described once, then pointed at.
        assert_eq!(xml.matches("<pathurl>").count(), 1);
        assert_eq!(xml.matches("<file id=\"file-1\"/>").count(), 3);
        assert!(xml.contains("<mediatype>audio</mediatype>"));
        assert!(xml.contains("</timecode><marker><name>Intro &amp; setup</name><comment></comment><in>0</in><out>-1</out></marker><marker><name>The demo</name><comment></comment><in>15</in><out>-1</out></marker></sequence>"), "{xml}");
        assert_eq!(
            xml.matches("<enabled>FALSE</enabled><duration>").count(),
            1,
            "only the muted clip is off"
        );

        write(&handoff, dir.path()).unwrap();
        // HANDOFF_OUT=<dir> keeps a copy to open in an editor.
        if let Ok(out) = std::env::var("HANDOFF_OUT") {
            write(&handoff, Path::new(&out)).unwrap();
        }
        assert!(dir.path().join("Lesson.fcpxml").is_file());
        assert!(dir.path().join("Lesson.xml").is_file());
        let read_me = std::fs::read_to_string(dir.path().join("Read me.txt")).unwrap();
        assert!(
            read_me.contains("Lesson.fcpxml opens in Final Cut Pro"),
            "{read_me}"
        );
    }
}
