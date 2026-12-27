//! Final Cut 7 XML (`xmeml`), as Premiere, Resolve and the app's own hand-off write it: clip
//! times in the sequence's frames, each file once with its `pathurl`, levels as an Audio Levels
//! filter (a gain, 1 = 0 dB) and speed as a Time Remap filter (percent).
use super::xml::Node;
use super::{Edit, Format, Kind, Piece};
use std::collections::HashMap;

/// A rate as (timebase, ntsc).
fn rate(node: Option<&Node>) -> Option<(u64, bool)> {
    let r = node?.child("rate")?;
    let timebase: u64 = r.text_at("timebase")?.parse::<f64>().ok()?.round() as u64;
    let ntsc = r
        .text_at("ntsc")
        .is_some_and(|t| t.eq_ignore_ascii_case("true"));
    (timebase > 0).then_some((timebase, ntsc))
}

fn us(frames: f64, (timebase, ntsc): (u64, bool)) -> u64 {
    let per = if ntsc { 1001.0 } else { 1000.0 };
    (frames * 1_000.0 * per / timebase as f64).round().max(0.0) as u64
}

fn number(node: &Node, name: &str) -> Option<f64> {
    node.text_at(name)?.parse().ok()
}

fn clip_count(seq: &Node) -> usize {
    let mut found = Vec::new();
    seq.descendants("clipitem", &mut found);
    found.len()
}

/// The values of a filter's parameter (its keyframes, or its one value).
fn parameter(item: &Node, effect_ids: &[&str], parameter_id: &str) -> Vec<f64> {
    let mut out = Vec::new();
    for filter in item.all("filter") {
        let Some(effect) = filter.child("effect") else {
            continue;
        };
        if filter
            .text_at("enabled")
            .is_some_and(|t| t.eq_ignore_ascii_case("false"))
        {
            continue;
        }
        let id = effect
            .text_at("effectid")
            .or_else(|| effect.text_at("name"))
            .unwrap_or("")
            .to_lowercase()
            .replace(' ', "");
        if !effect_ids.contains(&id.as_str()) {
            continue;
        }
        for p in effect.all("parameter") {
            if p.text_at("parameterid") != Some(parameter_id) {
                continue;
            }
            let keys: Vec<f64> = p
                .all("keyframe")
                .filter_map(|k| number(k, "value"))
                .collect();
            if keys.is_empty() {
                out.extend(number(p, "value"));
            } else {
                out.extend(keys);
            }
        }
    }
    out
}

pub fn parse(root: &Node) -> Result<Edit, String> {
    let mut sequences = Vec::new();
    if root.name == "sequence" {
        sequences.push(root);
    }
    root.descendants("sequence", &mut sequences);
    let seq = sequences
        .into_iter()
        .max_by_key(|s| clip_count(s))
        .ok_or("The XML has no sequence in it.")?;
    let seq_rate = rate(Some(seq)).unwrap_or((30, false));
    // Each file is written in full once and named by its id after.
    let mut files: HashMap<String, (String, Option<String>)> = HashMap::new();
    let mut all_files = Vec::new();
    root.descendants("file", &mut all_files);
    for f in all_files {
        let (Some(id), Some(_)) = (f.attr("id"), f.child("pathurl").or(f.child("name"))) else {
            continue;
        };
        files.entry(id.to_string()).or_insert((
            f.text_at("name").unwrap_or("").to_string(),
            f.text_at("pathurl").map(str::to_string),
        ));
    }
    let media = seq
        .child("media")
        .ok_or("The sequence has no media in it.")?;
    let mut pieces = Vec::new();
    for (kind, part, letter) in [(Kind::Picture, "video", "V"), (Kind::Sound, "audio", "A")] {
        let Some(part) = media.child(part) else {
            continue;
        };
        for (i, track) in part.all("track").enumerate() {
            let track_on = !track
                .text_at("enabled")
                .is_some_and(|t| t.eq_ignore_ascii_case("false"));
            let items: Vec<&Node> = track.children.iter().collect();
            for (at, item) in items.iter().enumerate() {
                if item.name != "clipitem" && item.name != "generatoritem" {
                    continue;
                }
                // Beside a transition a clip says -1: its edge is the transition's middle.
                // Its `in` is then the file at the transition's start.
                let transition = |t: Option<&&Node>| -> Option<(f64, f64)> {
                    let t = t.filter(|t| t.name == "transitionitem")?;
                    let (a, b) = (number(t, "start")?, number(t, "end")?);
                    Some((a, (a + b) / 2.0))
                };
                let mut start = number(item, "start").unwrap_or(-1.0);
                let mut handle = 0.0;
                if start < 0.0 {
                    let (from, middle) = at
                        .checked_sub(1)
                        .and_then(|p| transition(items.get(p)))
                        .unwrap_or((0.0, 0.0));
                    (start, handle) = (middle, middle - from);
                }
                let mut end = number(item, "end").unwrap_or(-1.0);
                if end < 0.0 {
                    end = transition(items.get(at + 1)).map_or(start, |t| t.1);
                }
                if end <= start {
                    continue;
                }
                let file = item.child("file").and_then(|f| {
                    let id = f.attr("id")?;
                    files.get(id).cloned().or_else(|| {
                        Some((
                            f.text_at("name").unwrap_or("").to_string(),
                            f.text_at("pathurl").map(str::to_string),
                        ))
                    })
                });
                let speed = parameter(item, &["timeremap"], "speed")
                    .first()
                    .map_or(1.0, |pct| (pct / 100.0).abs())
                    .max(0.0);
                let levels = parameter(item, &["audiolevels", "volume"], "level");
                let gain_db = (!levels.is_empty()).then(|| {
                    let mut db: Vec<f64> =
                        levels.iter().map(|g| 20.0 * g.max(1e-5).log10()).collect();
                    super::median(&mut db).unwrap_or(0.0)
                });
                // In points are in retimed frames when the clip is sped (as the hand-off writes them).
                let from = number(item, "in").unwrap_or(0.0).max(0.0) + handle;
                let name = item
                    .text_at("name")
                    .filter(|n| !n.is_empty())
                    .map(str::to_string)
                    .or_else(|| file.as_ref().map(|f| f.0.clone()))
                    .unwrap_or_default();
                pieces.push(Piece {
                    kind,
                    track: format!("{letter}{}", i + 1),
                    file: file.and_then(|f| f.1.or(Some(f.0)).filter(|p| !p.is_empty())),
                    name,
                    start_us: us(start, seq_rate),
                    duration_us: us(end - start, seq_rate),
                    from_us: (us(from, seq_rate) as f64 * speed) as u64,
                    speed: if speed > 0.0 { speed } else { 1.0 },
                    gain_db: if kind == Kind::Sound { gain_db } else { None },
                    enabled: track_on
                        && !item
                            .text_at("enabled")
                            .is_some_and(|t| t.eq_ignore_ascii_case("false")),
                    role: None,
                });
            }
        }
    }
    let markers = seq
        .all("marker")
        .filter_map(|m| {
            Some((
                us(number(m, "in")?.max(0.0), seq_rate),
                m.text_at("name").unwrap_or("").to_string(),
            ))
        })
        .collect();
    Ok(Edit {
        format: Format::Fcp7Xml,
        name: seq.text_at("name").unwrap_or("").to_string(),
        pieces,
        markers,
    })
}
