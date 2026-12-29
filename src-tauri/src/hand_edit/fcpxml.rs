//! Final Cut Pro XML (`fcpxml`), as Final Cut, Resolve and the app's own hand-off write it.
//! Times are rational seconds (`1001/30000s`). Each story element sits at `offset` in its
//! parent's time and starts at `start` of its own, so a clip connected to another (a `lane`) is
//! placed through its parent. Levels are `adjust-volume` (dB), speed a `timeMap`, and audio roles
//! (dialogue, music, effects) say what a sound is.
use super::xml::Node;
use super::{Edit, Format, Kind, Piece, Role};
use std::collections::HashMap;

/// Rational seconds: `1001/30000s`, `5s`, `0s`.
fn secs(text: &str) -> Option<f64> {
    let t = text.trim().trim_end_matches('s');
    match t.split_once('/') {
        Some((n, d)) => {
            let (n, d): (f64, f64) = (n.trim().parse().ok()?, d.trim().parse().ok()?);
            (d != 0.0).then(|| n / d)
        }
        None => t.parse().ok(),
    }
}

fn attr_secs(node: &Node, name: &str) -> Option<f64> {
    node.attr(name).and_then(secs)
}

fn db(text: &str) -> Option<f64> {
    text.trim().trim_end_matches("dB").trim().parse().ok()
}

struct Asset {
    name: String,
    src: Option<String>,
    start: f64,
    video: bool,
    audio: bool,
}

struct Walk<'a> {
    assets: HashMap<&'a str, Asset>,
    media: HashMap<&'a str, String>,
    pieces: Vec<Piece>,
    markers: Vec<(u64, String)>,
}

fn us(seconds: f64) -> u64 {
    (seconds * 1e6).round().max(0.0) as u64
}

/// A level set on an element: `adjust-volume` `amount`, or the median of its keyframes; also
/// inside the role and channel sources newer files put it in.
fn volume(node: &Node) -> Option<f64> {
    let mut own = node
        .all("adjust-volume")
        .chain(
            node.all("audio-role-source")
                .chain(node.all("audio-channel-source"))
                .flat_map(|s| s.all("adjust-volume")),
        )
        .filter_map(|v| {
            let mut keys: Vec<f64> = v
                .all("param")
                .filter(|p| p.attr("name") == Some("amount"))
                .flat_map(|p| {
                    p.all("keyframeAnimation")
                        .flat_map(|k| k.all("keyframe"))
                        .filter_map(|k| k.attr("value").and_then(db))
                        .collect::<Vec<_>>()
                })
                .collect();
            match super::median(&mut keys) {
                Some(m) => Some(m),
                None => v.attr("amount").and_then(db),
            }
        });
    own.next()
}

/// A `timeMap`'s speed and the file's time at the clip's own `at`.
fn time_map(node: &Node, at: f64) -> Option<(f64, f64)> {
    let map = node.child("timeMap")?;
    let points: Vec<(f64, f64)> = map
        .all("timept")
        .filter_map(|p| Some((attr_secs(p, "time")?, attr_secs(p, "value")?)))
        .collect();
    let (first, last) = (points.first()?, points.last()?);
    if last.0 <= first.0 {
        return None;
    }
    let speed = (last.1 - first.1) / (last.0 - first.0);
    let value = points
        .windows(2)
        .find(|w| at >= w[0].0 && at <= w[1].0)
        .map(|w| {
            let span = (w[1].0 - w[0].0).max(1e-9);
            w[0].1 + (at - w[0].0) / span * (w[1].1 - w[0].1)
        })
        .unwrap_or(first.1 + (at - first.0) * speed);
    Some((speed.abs(), value))
}

const STORY: &[&str] = &[
    "asset-clip",
    "clip",
    "video",
    "audio",
    "ref-clip",
    "mc-clip",
    "sync-clip",
    "title",
    "gap",
    "spine",
];

impl<'a> Walk<'a> {
    /// The story elements under `node`, whose local time `t` is `t + add` on the timeline.
    fn children(&mut self, node: &'a Node, add: f64, lane: i64, gain: f64, on: bool) {
        for child in &node.children {
            if STORY.contains(&child.name.as_str()) {
                self.element(child, add, lane, gain, on);
            } else if child.name == "marker" || child.name == "chapter-marker" {
                if let Some(start) = attr_secs(child, "start") {
                    self.markers.push((
                        us(start + add),
                        child.attr("value").unwrap_or("").to_string(),
                    ));
                }
            }
        }
    }

    fn element(&mut self, e: &'a Node, add: f64, parent_lane: i64, gain: f64, on: bool) {
        let offset = attr_secs(e, "offset").unwrap_or(0.0);
        let lane = parent_lane
            + e.attr("lane")
                .and_then(|l| l.trim().parse::<i64>().ok())
                .unwrap_or(0);
        let on = on && e.attr("enabled") != Some("0");
        if e.name == "spine" {
            // A storyline's clips are timed from its offset or from 0: whichever they fit.
            let first = e
                .children
                .iter()
                .find(|c| STORY.contains(&c.name.as_str()))
                .and_then(|c| attr_secs(c, "offset"))
                .unwrap_or(offset);
            let base = if first + 1e-6 >= offset { offset } else { 0.0 };
            self.children(e, add + offset - base, lane, gain, on);
            return;
        }
        let start = attr_secs(e, "start").unwrap_or(0.0);
        let duration = attr_secs(e, "duration").unwrap_or(0.0);
        let at = add + offset;
        let (inherited, gain) = (gain, gain + volume(e).unwrap_or(0.0));
        let role_text = e
            .attr("audioRole")
            .or_else(|| e.attr("role"))
            .map(|r| r.split('.').next().unwrap_or(r).to_string());
        let role = role_text.as_deref().and_then(Role::from_name);
        let piece = |kind: Kind, track: String, file: Option<String>, name: String| Piece {
            kind,
            track,
            file,
            name,
            start_us: us(at),
            duration_us: us(duration),
            from_us: 0,
            speed: 1.0,
            gain_db: None,
            enabled: on,
            role: None,
        };
        let picture_track = format!("V{}", lane.max(0) + 1);
        let sound_track = role_text
            .clone()
            .unwrap_or_else(|| format!("A{}", lane.unsigned_abs() + 1));
        match e.name.as_str() {
            "asset-clip" | "video" | "audio" => {
                if let Some(asset) = e.attr("ref").and_then(|r| self.assets.get(r)) {
                    let (speed, from) = time_map(e, start).unwrap_or((1.0, start));
                    let from = us(from - asset.start);
                    let src = e.attr("srcEnable").unwrap_or("all");
                    let name = e.attr("name").unwrap_or(&asset.name).to_string();
                    let picture = asset.video && e.name != "audio" && src != "audio";
                    let sound = asset.audio && e.name != "video" && src != "video";
                    if picture && duration > 0.0 {
                        let mut p = piece(
                            Kind::Picture,
                            picture_track.clone(),
                            asset.src.clone(),
                            name.clone(),
                        );
                        (p.from_us, p.speed) = (from, speed);
                        self.pieces.push(p);
                    }
                    if sound && duration > 0.0 {
                        let mut p = piece(Kind::Sound, sound_track, asset.src.clone(), name);
                        (p.from_us, p.speed, p.gain_db, p.role) = (from, speed, Some(gain), role);
                        self.pieces.push(p);
                    }
                } else if e.name == "video" && duration > 0.0 {
                    // A generator or effect.
                    let name = e.attr("name").unwrap_or("generator").to_string();
                    self.pieces
                        .push(piece(Kind::Picture, picture_track, None, name));
                }
            }
            "title" | "ref-clip" | "mc-clip" if duration > 0.0 => {
                let name = e
                    .attr("name")
                    .map(str::to_string)
                    .or_else(|| e.attr("ref").and_then(|r| self.media.get(r)).cloned())
                    .unwrap_or_else(|| e.name.clone());
                self.pieces
                    .push(piece(Kind::Picture, picture_track, None, name));
            }
            _ => {}
        }
        // What sits inside or is connected to it, in its own time. A container's level reaches
        // what is inside it; a clip's own level never reaches the clips connected to it.
        let container = matches!(
            e.name.as_str(),
            "clip" | "sync-clip" | "mc-clip" | "ref-clip"
        );
        let gain = if container { gain } else { inherited };
        self.children(e, at - start, lane, gain, on);
    }
}

pub fn parse(root: &Node) -> Result<Edit, String> {
    let mut walk = Walk {
        assets: HashMap::new(),
        media: HashMap::new(),
        pieces: Vec::new(),
        markers: Vec::new(),
    };
    if let Some(resources) = root.child("resources") {
        for a in resources.all("asset") {
            let Some(id) = a.attr("id") else { continue };
            let reps: Vec<&Node> = a.all("media-rep").collect();
            let src = a
                .attr("src")
                .or_else(|| {
                    reps.iter()
                        .find(|r| r.attr("kind") == Some("original-media"))
                        .or(reps.first())
                        .and_then(|r| r.attr("src"))
                })
                .map(str::to_string);
            walk.assets.insert(
                id,
                Asset {
                    name: a.attr("name").unwrap_or("").to_string(),
                    src,
                    start: attr_secs(a, "start").unwrap_or(0.0),
                    video: a.attr("hasVideo") == Some("1"),
                    audio: a.attr("hasAudio") == Some("1"),
                },
            );
        }
        for m in resources.all("media") {
            if let Some(id) = m.attr("id") {
                walk.media
                    .insert(id, m.attr("name").unwrap_or("").to_string());
            }
        }
    }
    let mut sequences = Vec::new();
    root.descendants("sequence", &mut sequences);
    // The project's own sequence, not one inside a compound clip's media.
    let mut projects = Vec::new();
    root.descendants("project", &mut projects);
    let (name, seq) = projects
        .iter()
        .find_map(|p| Some((p.attr("name").unwrap_or(""), p.child("sequence")?)))
        .or_else(|| sequences.first().map(|s| ("", *s)))
        .ok_or("The Final Cut file has no project or sequence in it.")?;
    let tc_start = attr_secs(seq, "tcStart").unwrap_or(0.0);
    let spine = seq.child("spine").ok_or("The sequence has no storyline.")?;
    walk.children(spine, -tc_start, 0, 0.0, true);
    walk.markers.sort_by_key(|m| m.0);
    Ok(Edit {
        format: Format::Fcpxml,
        name: name.to_string(),
        pieces: walk.pieces,
        markers: walk.markers,
    })
}
