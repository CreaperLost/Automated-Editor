//! OpenTimelineIO (`.otio`, JSON): a stack of tracks, each a run of clips and gaps one after
//! another. Speed is a `LinearTimeWarp`; OTIO has no level of its own, so a level is read where
//! its adapters keep the editor's (Premiere's and Final Cut 7's Audio Levels in `fcp_xml`
//! metadata).
use super::{Edit, Format, Kind, Piece};
use serde_json::Value;

fn schema(v: &Value) -> &str {
    v.get("OTIO_SCHEMA")
        .and_then(Value::as_str)
        .and_then(|s| s.split('.').next())
        .unwrap_or("")
}

/// A RationalTime in microseconds.
fn time(v: Option<&Value>) -> Option<f64> {
    let v = v?;
    let value = v.get("value")?.as_f64()?;
    let rate = v.get("rate")?.as_f64()?;
    (rate > 0.0).then(|| value / rate * 1e6)
}

fn range(v: Option<&Value>) -> Option<(f64, f64)> {
    let v = v?;
    Some((time(v.get("start_time"))?, time(v.get("duration"))?))
}

/// How long an item lasts on its track.
fn length(item: &Value) -> f64 {
    if let Some((_, d)) = range(item.get("source_range")) {
        return d;
    }
    match schema(item) {
        "Clip" => media(item)
            .and_then(|m| range(m.get("available_range")))
            .map_or(0.0, |r| r.1),
        "Stack" => children(item)
            .iter()
            .map(length_of_track)
            .fold(0.0, f64::max),
        "Track" => length_of_track(item),
        _ => 0.0,
    }
}

fn length_of_track(track: &Value) -> f64 {
    children(track)
        .iter()
        .filter(|c| schema(c) != "Transition")
        .map(length)
        .sum()
}

fn children(v: &Value) -> Vec<Value> {
    v.get("children")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

/// A clip's media reference: `Clip.2`'s active one, or `Clip.1`'s only one.
fn media(clip: &Value) -> Option<&Value> {
    if let Some(refs) = clip.get("media_references").and_then(Value::as_object) {
        let key = clip
            .get("active_media_reference_key")
            .and_then(Value::as_str)
            .unwrap_or("DEFAULT_MEDIA");
        return refs.get(key).or_else(|| refs.values().next());
    }
    clip.get("media_reference")
}

/// Every Audio Levels value an adapter kept in `v`'s metadata (gains, 1 = 0 dB).
fn levels(v: &Value, out: &mut Vec<f64>) {
    match v {
        Value::Object(map) => {
            let is_level = map.get("parameterid").and_then(Value::as_str) == Some("level");
            if is_level {
                let mut keys = Vec::new();
                if let Some(k) = map.get("keyframe") {
                    let list = k.as_array().cloned().unwrap_or_else(|| vec![k.clone()]);
                    for key in list {
                        keys.extend(key.get("value").and_then(number));
                    }
                }
                if keys.is_empty() {
                    keys.extend(map.get("value").and_then(number));
                }
                out.extend(keys);
                return;
            }
            for value in map.values() {
                levels(value, out);
            }
        }
        Value::Array(list) => {
            for value in list {
                levels(value, out);
            }
        }
        _ => {}
    }
}

fn number(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
}

fn markers(item: &Value, at: f64, from: f64, out: &mut Vec<(u64, String)>) {
    for m in item
        .get("markers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some((start, _)) = range(m.get("marked_range")) {
            let name = m.get("name").and_then(Value::as_str).unwrap_or("");
            out.push(((at + start - from).max(0.0) as u64, name.to_string()));
        }
    }
}

pub fn parse(text: &str) -> Result<Edit, String> {
    let root: Value =
        serde_json::from_str(text).map_err(|e| format!("The file is not readable JSON: {e}"))?;
    let timeline = match schema(&root) {
        "Timeline" => root,
        "SerializableCollection" => children(&root)
            .into_iter()
            .find(|c| schema(c) == "Timeline")
            .ok_or("The OTIO collection has no timeline in it.")?,
        other => return Err(format!("Not an OTIO timeline (it is a {other:?}).")),
    };
    let stack = timeline
        .get("tracks")
        .ok_or("The timeline has no tracks.")?;
    let mut pieces = Vec::new();
    let mut marks = Vec::new();
    markers(stack, 0.0, 0.0, &mut marks);
    let (mut videos, mut audios) = (0, 0);
    for track in children(stack) {
        if schema(&track) != "Track" {
            continue;
        }
        let kind = match track.get("kind").and_then(Value::as_str) {
            Some("Audio") => Kind::Sound,
            _ => Kind::Picture,
        };
        let number = match kind {
            Kind::Picture => {
                videos += 1;
                format!("V{videos}")
            }
            Kind::Sound => {
                audios += 1;
                format!("A{audios}")
            }
        };
        let named = track
            .get("name")
            .and_then(Value::as_str)
            .filter(|n| !n.trim().is_empty())
            // Adapters often name tracks only by their number.
            .filter(|n| n.parse::<u32>().is_err());
        let track_name = named.map_or(number, str::to_string);
        let track_on = track.get("enabled").and_then(Value::as_bool) != Some(false);
        let mut at = 0.0;
        for item in children(&track) {
            match schema(&item) {
                // A transition overlaps its neighbours and takes no time of its own.
                "Transition" => continue,
                "Clip" | "Stack" => {
                    let len = length(&item);
                    let (from, _) = range(item.get("source_range")).unwrap_or((0.0, len));
                    let mut speed: f64 = 1.0;
                    for effect in item
                        .get("effects")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                    {
                        match schema(effect) {
                            "LinearTimeWarp" => {
                                speed *= effect
                                    .get("time_scalar")
                                    .and_then(Value::as_f64)
                                    .unwrap_or(1.0)
                                    .abs();
                            }
                            "FreezeFrame" => speed = 0.0,
                            _ => {}
                        }
                    }
                    let file = media(&item)
                        .filter(|m| schema(m) == "ExternalReference")
                        .and_then(|m| m.get("target_url"))
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    let mut gains = Vec::new();
                    levels(item.get("metadata").unwrap_or(&Value::Null), &mut gains);
                    if gains.is_empty() {
                        for effect in item
                            .get("effects")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                        {
                            levels(effect, &mut gains);
                        }
                    }
                    let gain_db = (kind == Kind::Sound).then(|| {
                        let mut db: Vec<f64> =
                            gains.iter().map(|g| 20.0 * g.max(1e-5).log10()).collect();
                        super::median(&mut db).unwrap_or(0.0)
                    });
                    markers(&item, at, from, &mut marks);
                    if len > 0.0 {
                        pieces.push(Piece {
                            kind,
                            track: track_name.clone(),
                            file,
                            name: item
                                .get("name")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            start_us: at.round() as u64,
                            duration_us: len.round() as u64,
                            // A time warp plays the source range's start onwards at its speed.
                            from_us: from.max(0.0).round() as u64,
                            speed: if speed > 0.0 { speed } else { 1.0 },
                            gain_db,
                            enabled: track_on
                                && item.get("enabled").and_then(Value::as_bool) != Some(false),
                            role: None,
                        });
                    }
                    at += len;
                }
                _ => at += length(&item),
            }
        }
    }
    marks.sort_by_key(|m| m.0);
    Ok(Edit {
        format: Format::Otio,
        name: timeline
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        pieces,
        markers: marks,
    })
}
