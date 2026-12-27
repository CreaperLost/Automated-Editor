//! An edit made by hand (RES-9): a timeline file from Premiere or Final Cut 7 (`.xml`), Final
//! Cut Pro (`.fcpxml`, `.fcpxmld`) or OpenTimelineIO (`.otio`), read for its exact cuts, speeds,
//! sound levels and markers. [`measure`] turns it into the numbers a preset is drafted from;
//! [`against`] compares it with the app's own cut of the same files (the DLV-3 hand-off, cut
//! again by hand and read back).
mod fcpxml;
mod otio;
mod xmeml;
mod xml;

use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Fcpxml,
    Fcp7Xml,
    Otio,
}

impl Format {
    pub fn name(self) -> &'static str {
        match self {
            Format::Fcpxml => "Final Cut Pro XML",
            Format::Fcp7Xml => "Premiere / Final Cut 7 XML",
            Format::Otio => "OpenTimelineIO",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Picture,
    Sound,
}

/// What a sound track carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Voice,
    Music,
    Effects,
}

impl Role {
    fn name(self) -> &'static str {
        match self {
            Role::Voice => "voice",
            Role::Music => "music",
            Role::Effects => "sound effects",
        }
    }

    /// The role a track or role name says, e.g. FCPXML's `dialogue.dialogue-1`.
    fn from_name(name: &str) -> Option<Role> {
        let n = name.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        if has(&["music", "song", "bgm", "beat", "μουσικ"]) {
            Some(Role::Music)
        } else if has(&["effect", "sfx", "fx", "whoosh", "hit"]) {
            Some(Role::Effects)
        } else if has(&["dialog", "voice", "mic", "vo ", "narrat", "speech", "φων"]) || n == "vo"
        {
            Some(Role::Voice)
        } else {
            None
        }
    }
}

/// One clip on a track.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub kind: Kind,
    /// The track it sits on, as the editor names it (`V1`, `A2`, a role).
    pub track: String,
    /// The file it plays, as written (a path or a `file://` link); none for titles and nests.
    pub file: Option<String>,
    pub name: String,
    /// Where it starts on the timeline and how long it plays there.
    pub start_us: u64,
    pub duration_us: u64,
    /// From where in its file.
    pub from_us: u64,
    /// How fast it plays its file: 2 plays twice as much in its length.
    pub speed: f64,
    /// Its level, in dB (0 when the file says none).
    pub gain_db: Option<f64>,
    pub enabled: bool,
    /// The role the file names (FCPXML's audio roles).
    pub role: Option<Role>,
}

impl Piece {
    pub fn end_us(&self) -> u64 {
        self.start_us + self.duration_us
    }

    /// How much of its file it plays.
    pub fn source_us(&self) -> u64 {
        (self.duration_us as f64 * self.speed.max(0.0)).round() as u64
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub format: Format,
    pub name: String,
    pub pieces: Vec<Piece>,
    /// Markers on the timeline: where, and their names.
    pub markers: Vec<(u64, String)>,
}

impl Edit {
    pub fn duration_us(&self) -> u64 {
        self.pieces
            .iter()
            .filter(|p| p.enabled)
            .map(Piece::end_us)
            .max()
            .unwrap_or(0)
    }

    /// The app's own cut as a hand-off builds it, to compare with.
    pub fn from_handoff(handoff: &crate::export::handoff::Handoff) -> Edit {
        let us = |frames: u64| frames * 1_000_000 / handoff.fps.max(1) as u64;
        let mut pieces = Vec::new();
        for (kind, lanes, letter) in [
            (Kind::Picture, &handoff.video, "V"),
            (Kind::Sound, &handoff.audio, "A"),
        ] {
            for (i, lane) in lanes.iter().enumerate() {
                for p in &lane.pieces {
                    pieces.push(Piece {
                        kind,
                        track: format!("{letter}{}", i + 1),
                        file: Some(handoff.sources[p.source].path.display().to_string()),
                        name: p.name.clone(),
                        start_us: us(p.start),
                        duration_us: us(p.frames),
                        from_us: p.from_us,
                        speed: p.speed,
                        gain_db: None,
                        enabled: p.enabled && lane.enabled,
                        role: None,
                    });
                }
            }
        }
        Edit {
            format: Format::Fcpxml,
            name: handoff.name.clone(),
            pieces,
            markers: handoff
                .chapters
                .iter()
                .map(|(at, title)| (us(*at), title.clone()))
                .collect(),
        }
    }
}

/// Reads the timeline file at `path`; a `.fcpxmld` bundle is read through its `Info.fcpxml`.
pub fn read(path: &Path) -> Result<Edit, String> {
    let file = if path.is_dir() {
        path.join("Info.fcpxml")
    } else {
        path.to_path_buf()
    };
    let text = std::fs::read_to_string(&file)
        .map_err(|e| format!("Could not read {}: {e}", file.display()))?;
    let fallback = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut edit = parse(&text)?;
    if edit.name.trim().is_empty() {
        edit.name = fallback;
    }
    Ok(edit)
}

/// Reads a timeline file's text, whichever of the three it is.
pub fn parse(text: &str) -> Result<Edit, String> {
    let text = text.trim_start_matches('\u{feff}').trim_start();
    if text.starts_with('{') {
        return otio::parse(text);
    }
    let root = xml::parse(text)?;
    match root.name.as_str() {
        "fcpxml" => fcpxml::parse(&root),
        "xmeml" => xmeml::parse(&root),
        other => Err(format!(
            "Not a timeline file this reads (its top is <{other}>): export the edit as Final Cut \
             Pro XML (.fcpxml), Final Cut 7 XML (.xml, Premiere: File > Export > Final Cut Pro \
             XML) or OpenTimelineIO (.otio)."
        )),
    }
}

/// Seconds as `m:ss.s`.
fn clock(us: u64) -> String {
    let tenths = (us + 50_000) / 100_000;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

fn median(values: &mut [f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let n = values.len();
    Some(if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) / 2.0
    })
}

/// The value at `share` (0 to 1) of `values`, sorted.
fn quantile(values: &mut [f64], share: f64) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f64::total_cmp);
    let at = ((values.len() - 1) as f64 * share).round() as usize;
    Some(values[at])
}

/// A file's name, the same way however it is written: `file:///C:/Videos/A%20b.mp4`,
/// `C:\Videos\A b.mp4` and `/home/x/a b.mp4` all give `a b.mp4`.
pub fn file_key(file: &str) -> String {
    let decoded = percent_decode(file);
    decoded
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&decoded)
        .to_lowercase()
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The file a piece names, on this computer: as written, else beside the timeline file.
pub fn local_file(file: &str, beside: Option<&Path>) -> Option<PathBuf> {
    let decoded = percent_decode(file);
    let plain = decoded
        .strip_prefix("file://localhost")
        .or_else(|| decoded.strip_prefix("file://"))
        .unwrap_or(&decoded);
    // `file:///C:/x` leaves `/C:/x`.
    let plain = match plain.as_bytes() {
        [b'/', _, b':', ..] => &plain[1..],
        _ => plain,
    };
    let as_written = PathBuf::from(plain);
    if as_written.is_file() {
        return Some(as_written);
    }
    let name = plain.rsplit(['/', '\\']).next()?;
    let near = beside?.join(name);
    near.is_file().then_some(near)
}

/// A sound track of the edit and what it carries.
#[derive(Clone, Debug, PartialEq)]
pub struct SoundTrack {
    pub name: String,
    pub role: Option<Role>,
    /// How it was told: the file's role, the track's name, or its clips.
    pub told_by: &'static str,
    pub pieces: usize,
    pub covers_us: u64,
    pub median_piece_us: u64,
    /// The median level over its clips' time, in dB.
    pub gain_db: f64,
    /// Its files' loudness at that level, when they could be measured here (LUFS).
    pub loudness: Option<f64>,
    /// Files and the stretches played, for measuring.
    pub stretches: Vec<(String, u64, u64)>,
}

/// What a hand-made edit measures.
#[derive(Clone, Debug, PartialEq)]
pub struct Measures {
    pub name: String,
    pub format: Format,
    pub duration_us: u64,
    /// The picture track the cut is read from.
    pub picture_track: Option<String>,
    pub shots: usize,
    pub median_shot_us: Option<u64>,
    /// Cuts inside one file that skip ahead: how many, and the stretches left out.
    pub jump_cuts: usize,
    pub removed_us: Vec<u64>,
    /// Cuts that go back in a file (another take of a line).
    pub back_jumps: usize,
    /// The file most of the picture comes from: its name, what was kept and over what span.
    pub main_file: Option<(String, u64, u64)>,
    /// Share of the timeline played at another speed, and those speeds.
    pub sped_share: f64,
    pub speeds: Vec<f64>,
    pub sound: Vec<SoundTrack>,
    pub markers: usize,
    /// Pictures over the main one (titles, B-roll, graphics), a minute.
    pub overlays: usize,
}

/// The track of `kind` with the most time on it.
fn busiest(pieces: &[&Piece]) -> Option<String> {
    let mut time: Vec<(String, u64)> = Vec::new();
    for p in pieces {
        match time.iter_mut().find(|(t, _)| *t == p.track) {
            Some(t) => t.1 += p.duration_us,
            None => time.push((p.track.clone(), p.duration_us)),
        }
    }
    time.into_iter()
        .max_by_key(|(_, us)| *us)
        .map(|(track, _)| track)
}

/// Half a frame at 24 fps and some: two pieces closer than this in a file are one take.
const SAME_US: u64 = 50_000;

/// The edit's numbers. Sound loudness is measured later ([`measure_loudness`]).
pub fn measure(edit: &Edit) -> Measures {
    let on: Vec<&Piece> = edit.pieces.iter().filter(|p| p.enabled).collect();
    let pictures: Vec<&Piece> = on
        .iter()
        .copied()
        .filter(|p| p.kind == Kind::Picture)
        .collect();
    let main = busiest(&pictures);
    let mut shots: Vec<&Piece> = pictures
        .iter()
        .copied()
        .filter(|p| Some(&p.track) == main.as_ref())
        .collect();
    shots.sort_by_key(|p| p.start_us);
    // A through edit (the same file going on where it stopped) is no cut.
    let mut joined: Vec<Piece> = Vec::new();
    let (mut jump_cuts, mut back_jumps, mut removed) = (0, 0, Vec::new());
    for p in shots {
        if let Some(last) = joined.last_mut() {
            let touching = p.start_us <= last.end_us() + SAME_US;
            if touching && p.file.is_some() && p.file == last.file {
                let ends = last.from_us + last.source_us();
                if p.from_us.abs_diff(ends) <= SAME_US && (p.speed - last.speed).abs() < 1e-3 {
                    last.duration_us = p.end_us().saturating_sub(last.start_us);
                    continue;
                }
                if p.from_us > ends {
                    jump_cuts += 1;
                    removed.push(p.from_us - ends);
                } else {
                    back_jumps += 1;
                }
            }
        }
        joined.push(p.clone());
    }
    let mut lengths: Vec<f64> = joined.iter().map(|p| p.duration_us as f64).collect();
    let median_shot_us = median(&mut lengths).map(|m| m as u64);

    // The file most of the picture comes from.
    let mut by_file: Vec<(String, u64, u64, u64)> = Vec::new(); // file, kept, first, last
    for p in &pictures {
        let Some(file) = &p.file else { continue };
        let (from, to) = (p.from_us, p.from_us + p.source_us());
        match by_file.iter_mut().find(|f| f.0 == *file) {
            Some(f) => {
                f.1 += p.source_us();
                f.2 = f.2.min(from);
                f.3 = f.3.max(to);
            }
            None => by_file.push((file.clone(), p.source_us(), from, to)),
        }
    }
    let main_file = by_file
        .into_iter()
        .max_by_key(|f| f.1)
        .map(|(file, kept, first, last)| (file, kept, last.saturating_sub(first)));

    let duration_us = edit.duration_us();
    let main_pictures: Vec<&&Piece> = pictures
        .iter()
        .filter(|p| Some(&p.track) == main.as_ref())
        .collect();
    let timed: u64 = main_pictures
        .iter()
        .map(|p| p.duration_us)
        .sum::<u64>()
        .max(1);
    let sped: Vec<&&&Piece> = main_pictures
        .iter()
        .filter(|p| (p.speed - 1.0).abs() > 0.01)
        .collect();
    let sped_share = sped.iter().map(|p| p.duration_us).sum::<u64>() as f64 / timed as f64;
    let mut speeds: Vec<f64> = sped
        .iter()
        .map(|p| (p.speed * 100.0).round() / 100.0)
        .collect();
    speeds.sort_by(f64::total_cmp);
    speeds.dedup();

    let overlays = pictures
        .iter()
        .filter(|p| Some(&p.track) != main.as_ref())
        .count();
    let main_files: Vec<&String> = pictures.iter().filter_map(|p| p.file.as_ref()).collect();
    let cuts: Vec<u64> = joined.iter().map(|p| p.start_us).collect();
    Measures {
        name: edit.name.clone(),
        format: edit.format,
        duration_us,
        picture_track: main,
        shots: joined.len(),
        median_shot_us,
        jump_cuts,
        removed_us: removed,
        back_jumps,
        main_file,
        sped_share,
        speeds,
        sound: sound_tracks(&on, &main_files, &cuts, duration_us),
        markers: edit.markers.len(),
        overlays,
    }
}

/// The sound tracks and what each carries. A track nothing names is told by its clips: the
/// picture's own sound, or a microphone cut where the picture is, is the voice; long clips of
/// another file under most of it are music; many short ones are sound effects.
fn sound_tracks(
    on: &[&Piece],
    picture_files: &[&String],
    cuts: &[u64],
    duration_us: u64,
) -> Vec<SoundTrack> {
    let mut names: Vec<String> = Vec::new();
    for p in on.iter().filter(|p| p.kind == Kind::Sound) {
        if !names.contains(&p.track) {
            names.push(p.track.clone());
        }
    }
    let mut tracks: Vec<SoundTrack> = names
        .into_iter()
        .map(|name| {
            let pieces: Vec<&&Piece> = on
                .iter()
                .filter(|p| p.kind == Kind::Sound && p.track == name)
                .collect();
            let covers_us = covered(pieces.iter().map(|p| (p.start_us, p.end_us())));
            let mut lengths: Vec<f64> = pieces.iter().map(|p| p.duration_us as f64).collect();
            let median_piece_us = median(&mut lengths).unwrap_or(0.0) as u64;
            // The level most of its time plays at.
            let mut weighted: Vec<(f64, u64)> = pieces
                .iter()
                .map(|p| (p.gain_db.unwrap_or(0.0), p.duration_us))
                .collect();
            weighted.sort_by(|a, b| a.0.total_cmp(&b.0));
            let total: u64 = weighted.iter().map(|w| w.1).sum();
            let mut run = 0;
            let gain_db = weighted
                .iter()
                .find(|w| {
                    run += w.1;
                    run * 2 >= total
                })
                .map_or(0.0, |w| w.0);
            let (role, told_by) = match pieces.iter().find_map(|p| p.role) {
                Some(role) => (Some(role), "its role"),
                None => match Role::from_name(&name) {
                    Some(role) => (Some(role), "its name"),
                    None => (None, ""),
                },
            };
            SoundTrack {
                name,
                role,
                told_by,
                pieces: pieces.len(),
                covers_us,
                median_piece_us,
                gain_db,
                loudness: None,
                stretches: pieces
                    .iter()
                    .filter_map(|p| Some((p.file.clone()?, p.from_us, p.source_us())))
                    .collect(),
            }
        })
        .collect();
    // Tracks nothing named: by their clips.
    let has_voice = tracks.iter().any(|t| t.role == Some(Role::Voice));
    for i in 0..tracks.len() {
        if tracks[i].role.is_some() {
            continue;
        }
        let t = &tracks[i];
        let starts: Vec<u64> = on
            .iter()
            .filter(|p| p.kind == Kind::Sound && p.track == t.name)
            .map(|p| p.start_us)
            .collect();
        let on_cuts = starts
            .iter()
            .filter(|s| cuts.iter().any(|c| c.abs_diff(**s) <= SAME_US))
            .count();
        let with_picture = t
            .stretches
            .iter()
            .any(|(f, _, _)| picture_files.contains(&f))
            || (cuts.len() >= 2 && starts.len() >= 2 && on_cuts * 2 >= starts.len());
        let role = if t.median_piece_us <= 3_000_000 && t.pieces >= 3 && !with_picture {
            Some(Role::Effects)
        } else if with_picture && !has_voice {
            Some(Role::Voice)
        } else if !with_picture
            && (t.median_piece_us >= 20_000_000 || t.covers_us * 2 >= duration_us)
        {
            Some(Role::Music)
        } else {
            None
        };
        tracks[i].role = role;
        tracks[i].told_by = "its clips";
    }
    // One voice: with several, the one beside the picture, else the busiest.
    let voices: Vec<usize> = (0..tracks.len())
        .filter(|&i| tracks[i].role == Some(Role::Voice))
        .collect();
    if voices.len() > 1 && tracks.iter().all(|t| t.told_by == "its clips") {
        let keep = *voices
            .iter()
            .max_by_key(|&&i| tracks[i].covers_us)
            .expect("several");
        for i in voices {
            if i != keep {
                tracks[i].role = None;
            }
        }
    }
    tracks
}

/// How much of the timeline the stretches cover, overlaps once.
fn covered(stretches: impl Iterator<Item = (u64, u64)>) -> u64 {
    let mut all: Vec<(u64, u64)> = stretches.collect();
    all.sort();
    let (mut total, mut reach) = (0, 0);
    for (a, b) in all {
        let a = a.max(reach);
        if b > a {
            total += b - a;
            reach = b;
        }
    }
    total
}

/// The most of a track's sound measured for its loudness.
const LOUDNESS_US: u64 = 90_000_000;

/// Each sound track's loudness at its level, from its files when they are on this computer
/// (as written, or beside `beside`). `stop` ends it early.
pub fn measure_loudness(
    m: &mut Measures,
    beside: Option<&Path>,
    say: &dyn Fn(f64, &str),
    stop: &dyn Fn() -> bool,
) {
    let n = m.sound.len().max(1) as f64;
    for (i, track) in m.sound.iter_mut().enumerate() {
        if stop() || track.role.is_none() {
            continue;
        }
        say(
            i as f64 / n,
            &format!("Measuring the loudness of {}", track.name),
        );
        let mut energy = 0.0;
        let mut seconds = 0.0;
        let mut left = LOUDNESS_US;
        for (file, from, len) in &track.stretches {
            if left == 0 || stop() {
                break;
            }
            let Some(path) = local_file(file, beside) else {
                continue;
            };
            let take = (*len).min(left).min(30_000_000);
            if take < 400_000 {
                continue;
            }
            if let Some(lufs) = lufs(&path, *from, take) {
                let s = take as f64 / 1e6;
                energy += 10f64.powf(lufs / 10.0) * s;
                seconds += s;
                left -= take;
            }
        }
        if seconds > 0.0 {
            track.loudness = Some(10.0 * (energy / seconds).log10() + track.gain_db);
        }
    }
}

/// The integrated loudness of `len_us` of `path` from `from_us`, by FFmpeg's `ebur128`.
fn lufs(path: &Path, from_us: u64, len_us: u64) -> Option<f64> {
    use crate::tied::Tied;
    let output = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().ok()?)
        .args(["-nostdin", "-hide_banner", "-nostats", "-ss"])
        .arg(format!("{:.3}", from_us as f64 / 1e6))
        .arg("-t")
        .arg(format!("{:.3}", len_us as f64 / 1e6))
        .arg("-i")
        .arg(path)
        .args([
            "-map",
            "0:a:0",
            "-af",
            "ebur128=framelog=quiet",
            "-f",
            "null",
            "-",
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped())
        .output_tied()
        .ok()?;
    let log = String::from_utf8_lossy(&output.stderr);
    let summary = log.rsplit("Summary:").next()?;
    let line = summary.lines().find(|l| l.trim_start().starts_with("I:"))?;
    let value: f64 = line.trim_start()[2..]
        .split_whitespace()
        .next()?
        .parse()
        .ok()?;
    // Silence reads as -70: no loudness to compare.
    (value > -69.0).then_some(value)
}

fn track_of(m: &Measures, role: Role) -> Option<&SoundTrack> {
    m.sound
        .iter()
        .filter(|t| t.role == Some(role))
        .max_by_key(|t| t.covers_us)
}

fn minutes(us: u64) -> f64 {
    (us as f64 / 60e6).max(1.0 / 60.0)
}

/// The gap pass's strength that cuts like the stretches left out: the shortest quarter of
/// them, i.e. the pauses, not the retakes. A guess, and the line says so.
fn gaps_preset(removed: &[u64]) -> Option<(&'static str, f64)> {
    if removed.len() < 5 {
        return None;
    }
    let mut seconds: Vec<f64> = removed.iter().map(|&us| us as f64 / 1e6).collect();
    let short = quantile(&mut seconds, 0.25)?;
    Some((
        if short <= 0.2 {
            "tight"
        } else if short <= 0.45 {
            "balanced"
        } else {
            "gentle"
        },
        short,
    ))
}

/// The measures as lines, then a preset draft for `library` `kind: preset` `op: set`.
pub fn draft(m: &Measures) -> (Vec<String>, serde_json::Value) {
    use serde_json::json;
    let mut said = vec![format!(
        "Hand edit \"{}\" ({}): {} long, {} clips.",
        m.name,
        m.format.name(),
        clock(m.duration_us),
        m.shots
    )];
    let mut values = serde_json::Map::new();
    let mut choices = serde_json::Map::new();
    let mut rules = vec![format!(
        "Cut like the hand edit \"{}\": its pace, jump cuts and levels.",
        m.name
    )];
    let mins = minutes(m.duration_us);

    // The cut.
    match (&m.picture_track, m.median_shot_us) {
        (Some(track), Some(median)) => {
            let per_minute = m.shots.saturating_sub(1) as f64 / mins;
            said.push(format!(
                "- Cut ({track}): {} shots, {per_minute:.1} cuts a minute, the median shot {:.1} s.",
                m.shots,
                median as f64 / 1e6
            ));
            let every = ((median as f64 / 1e6) * 2.0).round() / 2.0;
            choices.insert(
                "pace".into(),
                json!({ "changeEveryS": every.clamp(2.0, 20.0) }),
            );
            rules.push(format!(
                "A new shot about every {:.1} s, as the hand edit cuts.",
                every.clamp(2.0, 20.0)
            ));
        }
        _ => said.push("- Cut: no picture track, so no shots to count.".into()),
    }
    if let Some((file, kept, span)) = &m.main_file {
        if *span > 0 {
            said.push(format!(
                "- Kept {} of the {} it uses of {} ({:.0}%).",
                clock(*kept),
                clock(*span),
                short_name(&parts(file)),
                *kept as f64 / *span as f64 * 100.0
            ));
        }
    }
    if m.jump_cuts > 0 {
        let mut s: Vec<f64> = m.removed_us.iter().map(|&u| u as f64 / 1e6).collect();
        let total: f64 = s.iter().sum();
        let med = median(&mut s).unwrap_or(0.0);
        let shortest = s.first().copied().unwrap_or(0.0);
        said.push(format!(
            "- Jump cuts: {} ({:.1} a minute) leave out {total:.1} s; the median left out {med:.2} s, \
             the shortest {shortest:.2} s.{}",
            m.jump_cuts,
            m.jump_cuts as f64 / mins,
            if m.back_jumps > 0 {
                format!(" {} cuts go back in the file (another take).", m.back_jumps)
            } else {
                String::new()
            }
        ));
        match gaps_preset(&m.removed_us) {
            Some((preset, short)) => {
                said.push(format!(
                    "  The shortest quarter of what was left out is {short:.2} s or less, so gaps \
                     `{preset}` (a guess: the file says what was cut, not why)."
                ));
                choices.insert("gaps".into(), json!({ "apply": true, "preset": preset }));
            }
            None => said.push(
                "  Too few to pick the gap pass's strength from: the draft leaves it.".into(),
            ),
        }
    } else {
        said.push("- Jump cuts: none inside one file.".into());
    }
    if m.sped_share > 0.005 {
        let speeds = m
            .speeds
            .iter()
            .map(|s| format!("{}x", s))
            .collect::<Vec<_>>()
            .join(", ");
        said.push(format!(
            "- Speed: {:.0}% of the picture plays at another speed ({speeds}).",
            m.sped_share * 100.0
        ));
        if m.sped_share >= 0.1 {
            rules.push(format!(
                "Speed up slow stretches as the hand edit does ({speeds}, {:.0}% of the time).",
                m.sped_share * 100.0
            ));
        }
    }
    if m.overlays > 0 {
        said.push(format!(
            "- Over the picture: {} clips ({:.1} a minute) on other picture tracks (titles, \
             B-roll, graphics).",
            m.overlays,
            m.overlays as f64 / mins
        ));
    }

    // Sound.
    for t in &m.sound {
        said.push(format!(
            "- Sound {}: {}{}, {} clip{} over {}, level {:+.1} dB{}.",
            t.name,
            t.role.map_or("not told", Role::name),
            if t.told_by.is_empty() {
                String::new()
            } else {
                format!(" (by {})", t.told_by)
            },
            t.pieces,
            if t.pieces == 1 { "" } else { "s" },
            clock(t.covers_us),
            t.gain_db,
            t.loudness
                .map(|l| format!(", {l:.1} LUFS"))
                .unwrap_or_default()
        ));
    }
    let voice = track_of(m, Role::Voice);
    if let Some(music) = track_of(m, Role::Music) {
        let share = music.covers_us as f64 / m.duration_us.max(1) as f64;
        let apply = share >= 0.5;
        choices.insert("music".into(), json!({ "apply": apply }));
        let under = voice.and_then(|v| Some((v.loudness? - music.loudness?, true)));
        let under = under.or_else(|| voice.map(|v| (v.gain_db - music.gain_db, false)));
        match under {
            Some((db, true)) => {
                said.push(format!(
                    "- Music under the voice: {db:.1} dB (measured from the files at their levels); \
                     under {:.0}% of the edit.",
                    share * 100.0
                ));
                values.insert(
                    "audio".into(),
                    json!({ "musicUnderSpeechDb": db.round().clamp(6.0, 30.0) }),
                );
            }
            Some((db, false)) => said.push(format!(
                "- Music under the voice: {db:.1} dB by the levels alone; the files were not \
                 here to measure, and a song is often mastered louder than a voice, so the draft \
                 leaves the music level. Under {:.0}% of the edit.",
                share * 100.0
            )),
            None => said.push(format!(
                "- Music under {:.0}% of the edit; no voice track to compare its level with.",
                share * 100.0
            )),
        }
    }
    if let Some(fx) = track_of(m, Role::Effects) {
        let per_minute = fx.pieces as f64 / mins;
        said.push(format!(
            "- Sound effects: {per_minute:.1} a minute{}.",
            voice
                .map(|v| format!(
                    ", {:+.1} dB against the voice's level",
                    fx.gain_db - v.gain_db
                ))
                .unwrap_or_default()
        ));
        choices.insert(
            "sounds".into(),
            json!({ "apply": per_minute >= 0.5, "perMinute": (per_minute * 10.0).round() / 10.0 }),
        );
    }
    if m.markers > 0 {
        said.push(format!("- Markers: {}.", m.markers));
        if m.markers >= 2 {
            choices.insert("chapters".into(), json!({ "apply": true }));
        }
    }
    let preset = json!({
        "description": format!("Cut like the hand edit \"{}\".", m.name),
        "values": values,
        "choices": choices,
        "rules": rules.iter().map(|r| format!("- {r}")).collect::<Vec<_>>().join("\n"),
    });
    (said, preset)
}

/// A file's path as lowercase parts, however it is written (`file://` link, Windows or Unix).
fn parts(file: &str) -> Vec<String> {
    let decoded = percent_decode(file).to_lowercase();
    let plain = decoded
        .strip_prefix("file://localhost")
        .or_else(|| decoded.strip_prefix("file://"))
        .unwrap_or(&decoded)
        .to_string();
    plain
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && !p.ends_with(':'))
        .map(str::to_string)
        .collect()
}

/// Folder and file names every recording has (`media/screen/000001.mp4`): no sign that two
/// paths are the same file.
fn generic(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part);
    stem.chars().all(|c| c.is_ascii_digit())
        || [
            "media", "screen", "mic", "camera", "webcam", "system", "audio", "video",
        ]
        .contains(&stem)
}

/// How sure it is that `a` and `b` are one file: the parts their paths end with alike, once
/// those include a name that is not [`generic`]; 0 when they are not.
fn same_file(a: &[String], b: &[String]) -> usize {
    let common = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let telling = a.iter().rev().take(common).any(|p| !generic(p));
    if telling {
        common
    } else {
        0
    }
}

/// A short name for a file: its name, with its folder when the name says nothing.
fn short_name(parts: &[String]) -> String {
    let n = parts.len();
    match parts.last() {
        Some(last) if generic(last) && n >= 2 => format!("{}/{last}", parts[n - 2]),
        Some(last) => last.clone(),
        None => String::new(),
    }
}

/// The stretches of each file an edit plays, in the file's time, joined; by its path's parts.
fn kept(edit: &Edit) -> Vec<(Vec<String>, Vec<(u64, u64)>)> {
    let mut by_file: Vec<(Vec<String>, Vec<(u64, u64)>)> = Vec::new();
    for p in edit.pieces.iter().filter(|p| p.enabled) {
        let Some(file) = &p.file else { continue };
        let key = parts(file);
        let stretch = (p.from_us, p.from_us + p.source_us());
        match by_file.iter_mut().find(|(k, _)| *k == key) {
            Some((_, s)) => s.push(stretch),
            None => by_file.push((key, vec![stretch])),
        }
    }
    for (_, stretches) in &mut by_file {
        stretches.sort();
        let mut joined: Vec<(u64, u64)> = Vec::new();
        for (a, b) in stretches.drain(..) {
            match joined.last_mut() {
                Some(last) if a <= last.1 + SAME_US => last.1 = last.1.max(b),
                _ => joined.push((a, b)),
            }
        }
        *stretches = joined;
    }
    by_file
}

/// What of `a` is not in `b`, stretches under `SAME_US` dropped.
fn minus(a: &[(u64, u64)], b: &[(u64, u64)]) -> Vec<(u64, u64)> {
    let mut out = Vec::new();
    for &(s, e) in a {
        let mut at = s;
        for &(bs, be) in b {
            if be <= at || bs >= e {
                continue;
            }
            if bs > at {
                out.push((at, bs));
            }
            at = at.max(be);
        }
        if at < e {
            out.push((at, e));
        }
    }
    out.retain(|(s, e)| e - s > SAME_US * 2);
    out
}

/// Where a moment of the file at `key` plays in `edit`.
fn timeline_at(edit: &Edit, key: &[String], at_us: u64) -> Option<u64> {
    edit.pieces
        .iter()
        .filter(|p| p.enabled && p.file.as_deref().map(parts).as_deref() == Some(key))
        .find(|p| at_us + 1 >= p.from_us && at_us < p.from_us + p.source_us() + 1)
        .map(|p| p.start_us + ((at_us - p.from_us.min(at_us)) as f64 / p.speed.max(0.01)) as u64)
}

/// The most stretches listed each way.
const LISTED: usize = 10;

/// A stretch one edit keeps and the other doesn't: the files (a recording's picture and its
/// sound cut alike are one line), from where in them, how long, and where it plays.
struct Differs {
    files: Vec<String>,
    from_us: u64,
    len_us: u64,
    at_us: Option<u64>,
}

fn differences(
    pairs: &[(&Vec<String>, &Vec<(u64, u64)>, &Vec<(u64, u64)>)],
    edit: &Edit,
) -> Vec<Differs> {
    let mut out: Vec<Differs> = Vec::new();
    for (key, mine, theirs) in pairs {
        for (s, e) in minus(mine, theirs) {
            let name = short_name(key);
            let alike = out
                .iter_mut()
                .find(|d| d.from_us.abs_diff(s) <= SAME_US && d.len_us.abs_diff(e - s) <= SAME_US);
            match alike {
                Some(d) => d.files.push(name),
                None => out.push(Differs {
                    files: vec![name],
                    from_us: s,
                    len_us: e - s,
                    at_us: None,
                }),
            }
        }
    }
    out.sort_by_key(|d| std::cmp::Reverse(d.len_us));
    for d in &mut out {
        d.at_us = pairs.iter().find_map(|(key, _, _)| {
            (d.files.first() == Some(&short_name(key)))
                .then(|| timeline_at(edit, key, d.from_us))
                .flatten()
        });
    }
    out
}

/// The hand edit against the app's own cut of the same files: what both keep, what only the
/// hand edit keeps (where it plays there) and what only the app keeps (where it plays in the
/// project). Empty when they share no file.
pub fn against(hand: &Edit, app: &Edit) -> Vec<String> {
    let (h, a) = (kept(hand), kept(app));
    // Each of the hand edit's files with the app's that is surely the same.
    let mut pairs: Vec<(&Vec<String>, &Vec<(u64, u64)>, &Vec<(u64, u64)>)> = Vec::new();
    for (hk, hs) in &h {
        let best = a
            .iter()
            .map(|(ak, as_)| (same_file(hk, ak), ak, as_))
            .filter(|m| m.0 > 0)
            .max_by_key(|m| m.0);
        if let Some((_, _, as_)) = best {
            pairs.push((hk, hs, as_));
        }
    }
    if pairs.is_empty() {
        return Vec::new();
    }
    let total = |s: &[(u64, u64)]| s.iter().map(|(a, b)| b - a).sum::<u64>();
    // The totals over the file both keep the most of; the others are mostly its sound.
    let main = pairs
        .iter()
        .max_by_key(|(_, hs, as_)| total(hs).min(total(as_)))
        .expect("not empty");
    let (only_hand, only_app) = (minus(main.1, main.2), minus(main.2, main.1));
    let mut lines = vec![format!(
        "Against this project's cut, over the files both use ({}):",
        pairs
            .iter()
            .map(|(k, _, _)| short_name(k))
            .collect::<Vec<_>>()
            .join(", ")
    )];
    lines.push(format!(
        "- {}: both keep {}. The hand edit keeps {} more in {} stretches; the app keeps {} \
         more in {}.",
        short_name(main.0),
        clock(total(main.1) - total(&only_hand)),
        clock(total(&only_hand)),
        only_hand.len(),
        clock(total(&only_app)),
        only_app.len()
    ));
    let list = |found: Vec<Differs>, header: &str, lines: &mut Vec<String>| {
        if found.is_empty() {
            return;
        }
        lines.push(header.to_string());
        for d in found.iter().take(LISTED) {
            let at = d
                .at_us
                .map(|t| format!(" (at {} there)", clock(t)))
                .unwrap_or_default();
            lines.push(format!(
                "  - {:.2} s of {} from {}{at}",
                d.len_us as f64 / 1e6,
                d.files.join(" and "),
                clock(d.from_us)
            ));
        }
        if found.len() > LISTED {
            lines.push(format!("  - and {} shorter", found.len() - LISTED));
        }
    };
    list(
        differences(&pairs, hand),
        "Kept by hand, cut by the app (longest first):",
        &mut lines,
    );
    // Where the app keeps it: the app's own path for each file.
    let app_pairs: Vec<_> = pairs
        .iter()
        .map(|(hk, hs, as_)| {
            let ak = a
                .iter()
                .filter(|(ak, _)| same_file(hk, ak) > 0)
                .max_by_key(|(ak, _)| same_file(hk, ak))
                .map(|(ak, _)| ak)
                .expect("paired");
            (ak, *as_, *hs)
        })
        .collect();
    list(
        differences(&app_pairs, app),
        "Kept by the app, cut by hand (longest first; the time is the project's edit):",
        &mut lines,
    );
    lines
}

#[cfg(test)]
mod read_tests;

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn piece(track: &str, file: &str, start_s: f64, len_s: f64, from_s: f64) -> Piece {
        Piece {
            kind: if track.starts_with('V') {
                Kind::Picture
            } else {
                Kind::Sound
            },
            track: track.into(),
            file: Some(file.into()),
            name: file.into(),
            start_us: (start_s * 1e6) as u64,
            duration_us: (len_s * 1e6) as u64,
            from_us: (from_s * 1e6) as u64,
            speed: 1.0,
            gain_db: None,
            enabled: true,
            role: None,
        }
    }

    fn talk() -> Edit {
        // A take cut into 8 pieces, 0.1 to 1.0 s left out between them, with its sound on A1,
        // a song under it all at -18 dB and three hits.
        let mut pieces = Vec::new();
        let (mut at, mut from) = (0.0, 0.0);
        for (i, gap) in [0.1, 0.12, 0.15, 0.3, 0.5, 0.8, 1.0, 0.0]
            .iter()
            .enumerate()
        {
            let len = 3.0 + i as f64 * 0.5;
            pieces.push(piece("V1", "file:///C:/Videos/take%201.mp4", at, len, from));
            let mut voice = piece("A1", "file:///C:/Videos/take%201.mp4", at, len, from);
            voice.gain_db = Some(3.0);
            pieces.push(voice);
            at += len;
            from += len + gap;
        }
        let mut song = piece("A2", "C:\\Music\\song.mp3", 0.0, at, 0.0);
        song.gain_db = Some(-18.0);
        pieces.push(song);
        for s in [2.0, 9.0, 20.0] {
            pieces.push(piece("A3", "whoosh.wav", s, 0.8, 0.0));
        }
        Edit {
            format: Format::Fcp7Xml,
            name: "Talk".into(),
            pieces,
            markers: vec![(0, "Start".into()), (10_000_000, "Middle".into())],
        }
    }

    #[test]
    fn a_hand_edit_gives_its_cut_jump_cuts_and_tracks() {
        let m = measure(&talk());
        assert_eq!(m.picture_track.as_deref(), Some("V1"));
        assert_eq!(m.shots, 8);
        assert_eq!(m.jump_cuts, 7);
        assert_eq!(m.removed_us.len(), 7);
        assert_eq!(m.removed_us[0], 100_000);
        assert_eq!(m.back_jumps, 0);
        let roles: Vec<_> = m.sound.iter().map(|t| (t.name.as_str(), t.role)).collect();
        assert_eq!(
            roles,
            vec![
                ("A1", Some(Role::Voice)),
                ("A2", Some(Role::Music)),
                ("A3", Some(Role::Effects))
            ]
        );
        assert_eq!(m.sound[1].gain_db, -18.0);
        let (said, preset) = draft(&m);
        let text = said.join("\n");
        assert!(text.contains("Jump cuts: 7"), "{text}");
        assert!(text.contains("by the levels alone"), "{text}");
        assert_eq!(preset["choices"]["gaps"]["preset"], "tight");
        assert_eq!(preset["choices"]["music"]["apply"], true);
        assert!(preset["values"].get("audio").is_none());
        assert_eq!(preset["choices"]["chapters"]["apply"], true);
        assert_eq!(preset["choices"]["pace"]["changeEveryS"], 5.0);
    }

    #[test]
    fn music_under_the_voice_is_measured_from_the_files_when_they_are_here() {
        let mut m = measure(&talk());
        m.sound[0].loudness = Some(-16.0);
        m.sound[1].loudness = Some(-35.2);
        let (said, preset) = draft(&m);
        assert!(said.join("\n").contains("19.2 dB (measured"));
        assert_eq!(preset["values"]["audio"]["musicUnderSpeechDb"], 19.0);
    }

    #[test]
    fn file_names_match_however_they_are_written() {
        assert_eq!(file_key("file:///C:/Videos/Take%201.mp4"), "take 1.mp4");
        assert_eq!(file_key("C:\\Videos\\Take 1.mp4"), "take 1.mp4");
        assert_eq!(file_key("/home/g/take 1.mp4"), "take 1.mp4");
    }

    #[test]
    fn the_hand_edit_is_compared_with_the_apps_cut() {
        let hand = talk();
        // The app kept the take whole but for 2 s from 10 s, and nothing after 30 s.
        let app = Edit {
            format: Format::Fcpxml,
            name: "app".into(),
            pieces: vec![
                piece("V1", "/p/take 1.mp4", 0.0, 10.0, 0.0),
                piece("V1", "/p/take 1.mp4", 10.0, 18.0, 12.0),
            ],
            markers: vec![],
        };
        let lines = against(&hand, &app).join("\n");
        assert!(lines.contains("take 1.mp4"), "{lines}");
        assert!(lines.contains("Kept by hand, cut by the app"), "{lines}");
        assert!(lines.contains("Kept by the app, cut by hand"), "{lines}");
        // The pauses the hand edit cut and the app kept are listed with where they are in the
        // project; one of 0.1 s or less is too short to list.
        assert!(
            lines.contains("0.12 s of take 1.mp4 from 0:06.6 (at 0:06.6 there)"),
            "{lines}"
        );
        assert!(!lines.contains("from 0:03.0"), "{lines}");
        assert!(
            lines.contains("6.50 s of take 1.mp4 from 0:34.5 (at 0:31.5 there)"),
            "{lines}"
        );
        let none = Edit {
            pieces: vec![piece("V1", "other.mp4", 0.0, 5.0, 0.0)],
            ..app
        };
        assert!(against(&hand, &none).is_empty());
    }

    #[test]
    fn loudness_is_read_from_a_file_here() {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/fixtures/voice.wav");
        if crate::media::ffmpeg::ffmpeg_path().is_err() {
            return;
        }
        let l = lufs(&fixture, 0, 4_000_000).expect("the voice has a loudness");
        assert!((-50.0..-5.0).contains(&l), "{l}");
    }
}
