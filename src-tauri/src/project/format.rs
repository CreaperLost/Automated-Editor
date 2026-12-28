//! What the recordings are (resolution, frames a second), so the video is made the same (FPS-1):
//! a new recording sets the export settings, and the user confirms them before the first
//! graphic, which is drawn at that size and rate.

use super::revision::EditDocument;
use crate::preset::settings::RESOLUTIONS;
use crate::sequence::{Asset, AssetKind, Role, StreamKind};
use serde::{Deserialize, Serialize};

/// The frame rates a video can have, lowest first.
pub const FRAME_RATES: [u32; 4] = [24, 25, 30, 60];

/// A resolution and frame rate, as the export settings name them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Format {
    pub resolution: String,
    pub fps: u32,
}

impl Format {
    fn short_side(&self) -> u32 {
        RESOLUTIONS
            .iter()
            .find(|(name, _, _)| *name == self.resolution)
            .map_or(0, |(_, _, h)| *h)
    }

    /// Whether this has more to it than `other`: a larger picture or more frames.
    fn exceeds(&self, other: &Format) -> bool {
        self.fps > other.fps || self.short_side() > other.short_side()
    }
}

impl std::fmt::Display for Format {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}, {} fps", self.resolution, self.fps)
    }
}

/// The project's recordings, as the UI shows them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FormatView {
    #[serde(flatten)]
    pub recorded: Format,
    /// The user has not said yet whether the video is made the same.
    pub ask: bool,
    /// The graphics a change draws again.
    pub graphics: usize,
}

fn nearest_rate(fps: u32) -> u32 {
    // Between two, the higher: no frame is lost.
    FRAME_RATES
        .into_iter()
        .rev()
        .min_by_key(|rate| rate.abs_diff(fps))
        .unwrap_or(30)
}

fn nearest_resolution(short_side: u32) -> &'static str {
    RESOLUTIONS
        .iter()
        .rev()
        .min_by_key(|(_, _, h)| h.abs_diff(short_side))
        .map_or("1080p", |(name, _, _)| name)
}

/// The largest picture and highest frame rate among `document`'s recordings, or among its
/// video files when it has none; `None` when nothing says.
pub fn recorded(document: &EditDocument) -> Option<Format> {
    let of = |kind: AssetKind| -> Option<Format> {
        let assets: Vec<&Asset> = document.assets.iter().filter(|a| a.kind == kind).collect();
        let fps = assets
            .iter()
            .flat_map(|a| &a.streams)
            .filter(|s| {
                s.kind == StreamKind::Picture && matches!(s.role, Role::Screen | Role::Webcam)
            })
            .filter_map(|s| s.fps)
            .filter(|fps| *fps > 0)
            .max()?;
        let side = assets.iter().map(|a| a.width.min(a.height)).max()?;
        Some(Format {
            // A camera with no screen may not say its size.
            resolution: match side {
                0 => document.export.resolution.clone(),
                side => nearest_resolution(side).into(),
            },
            fps: nearest_rate(fps),
        })
    };
    of(AssetKind::Recording).or_else(|| of(AssetKind::Video))
}

fn graphics(document: &EditDocument) -> usize {
    document
        .assets
        .iter()
        .filter(|a| a.kind == AssetKind::Graphic)
        .count()
}

/// What to confirm with the user, if anything: the recordings' format before the first graphic,
/// and again when a recording with a larger picture or more frames comes in later. A video file
/// added later is footage: it changes nothing.
pub fn to_confirm(document: &EditDocument) -> Option<Format> {
    let found = recorded(document)?;
    let ask = match &document.confirmed_format {
        None => graphics(document) == 0,
        Some(was) => document.assets.iter().any(Asset::is_recording) && found.exceeds(was),
    };
    ask.then_some(found)
}

pub fn view(document: &EditDocument) -> Option<FormatView> {
    Some(FormatView {
        recorded: recorded(document)?,
        ask: to_confirm(document).is_some(),
        graphics: graphics(document),
    })
}

/// Sets the export settings as the recordings are, until the user has said what they want.
pub fn follow(document: &mut EditDocument) {
    if document.confirmed_format.is_some() {
        return;
    }
    if let Some(found) = to_confirm(document) {
        document.export.resolution = found.resolution;
        document.export.fps = found.fps;
    }
}

/// `changes` (a document's from its preset) without the export size and rate where they are the
/// recordings' own: every new project takes those from its footage, so they say nothing of
/// the user's taste (LOOP-1 never learns them).
pub fn strip_recorded(
    document: &EditDocument,
    changes: &mut serde_json::Map<String, serde_json::Value>,
) {
    let Some(found) = recorded(document) else {
        return;
    };
    let Some(serde_json::Value::Object(export)) = changes.get_mut("export") else {
        return;
    };
    if export.get("resolution").and_then(|v| v.as_str()) == Some(found.resolution.as_str()) {
        export.remove("resolution");
    }
    if export.get("fps").and_then(|v| v.as_u64()) == Some(u64::from(found.fps)) {
        export.remove("fps");
    }
    if export.is_empty() {
        changes.remove("export");
    }
}

/// The user said what the video is made at (the export settings, as they are or changed).
pub fn confirm(document: &mut EditDocument) {
    document.confirmed_format = recorded(document);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sequence::Stream;

    fn asset(kind: AssetKind, size: (u32, u32), pictures: &[(Role, u32)]) -> Asset {
        Asset {
            id: format!("a-{size:?}-{pictures:?}"),
            name: "take".into(),
            kind,
            path: "/take".into(),
            streams: pictures
                .iter()
                .map(|(role, fps)| Stream {
                    id: format!("{role:?}"),
                    kind: StreamKind::Picture,
                    role: *role,
                    name: "Picture".into(),
                    audio_path: None,
                    fps: (*fps > 0).then_some(*fps),
                })
                .collect(),
            duration_us: 1_000_000,
            width: size.0,
            height: size.1,
            pauses: Vec::new(),
            missing: false,
            licence: None,
        }
    }

    fn with(assets: Vec<Asset>) -> EditDocument {
        EditDocument {
            assets,
            ..Default::default()
        }
    }

    fn format(resolution: &str, fps: u32) -> Option<Format> {
        Some(Format {
            resolution: resolution.into(),
            fps,
        })
    }

    #[test]
    fn the_footages_own_size_and_rate_are_not_a_change_to_learn() {
        let rec = AssetKind::Recording;
        let document = with(vec![asset(rec, (1280, 720), &[(Role::Screen, 30)])]);
        let mut changes = serde_json::json!({
            "export": {"resolution": "720p", "fps": 30},
            "captions": {"maxWords": 3}
        })
        .as_object()
        .unwrap()
        .clone();
        strip_recorded(&document, &mut changes);
        assert_eq!(
            serde_json::Value::Object(changes),
            serde_json::json!({"captions": {"maxWords": 3}})
        );
        // A size the user picked over the footage's stays.
        let mut changes = serde_json::json!({"export": {"resolution": "1080p", "fps": 30}})
            .as_object()
            .unwrap()
            .clone();
        strip_recorded(&document, &mut changes);
        assert_eq!(
            serde_json::Value::Object(changes),
            serde_json::json!({"export": {"resolution": "1080p"}})
        );
    }

    #[test]
    fn the_highest_of_the_recordings_is_found_on_the_nearest_setting() {
        let rec = AssetKind::Recording;
        let screen = |size, fps| asset(rec, size, &[(Role::Screen, fps), (Role::Webcam, 30)]);
        assert_eq!(
            recorded(&with(vec![screen((1920, 1080), 30)])),
            format("1080p", 30)
        );
        // A 30 and a 60 one: 60. The camera counts too.
        let two = vec![screen((1920, 1080), 30), screen((2560, 1440), 60)];
        assert_eq!(recorded(&with(two)), format("1440p", 60));
        let camera = asset(rec, (1920, 1080), &[(Role::Screen, 30), (Role::Webcam, 60)]);
        assert_eq!(recorded(&with(vec![camera])), format("1080p", 60));
        // Sizes and rates between the settings; an upright one by its short side.
        for (size, fps, resolution, rate) in [
            ((1920, 1200), 29, "1080p", 30),
            ((2560, 1600), 144, "1440p", 60),
            ((1366, 768), 24, "720p", 24),
            ((1080, 1920), 50, "1080p", 60),
            ((3840, 2160), 25, "4K", 25),
        ] {
            assert_eq!(
                recorded(&with(vec![asset(rec, size, &[(Role::Screen, fps)])])),
                format(resolution, rate)
            );
        }
        // Footage beside a recording says nothing; alone it does. Nothing known: nothing.
        let clip = asset(AssetKind::Video, (3840, 2160), &[(Role::Screen, 60)]);
        let both = vec![screen((1920, 1080), 30), clip.clone()];
        assert_eq!(recorded(&with(both)), format("1080p", 30));
        assert_eq!(recorded(&with(vec![clip])), format("4K", 60));
        assert_eq!(
            recorded(&with(vec![asset(rec, (0, 0), &[(Role::Screen, 0)])])),
            None
        );
    }

    #[test]
    fn the_video_follows_until_the_user_confirms_and_asks_again_only_for_more() {
        let rec = |fps| asset(AssetKind::Recording, (1920, 1080), &[(Role::Screen, fps)]);
        let mut document = with(vec![rec(30)]);
        assert_eq!(document.export.fps, 60);
        follow(&mut document);
        assert_eq!(document.export.fps, 30);
        assert!(view(&document).unwrap().ask);
        // Confirmed at 60: it stays, whatever comes in, and is asked again only for more.
        document.export.fps = 60;
        confirm(&mut document);
        assert_eq!(to_confirm(&document), None);
        document.assets.push(rec(24));
        follow(&mut document);
        assert_eq!((document.export.fps, to_confirm(&document)), (60, None));
        document.assets.push(rec(60));
        follow(&mut document);
        assert_eq!(to_confirm(&document), format("1080p", 60));
        // An edit that has graphics already is left alone.
        let mut old = with(vec![rec(30), asset(AssetKind::Graphic, (1920, 1080), &[])]);
        follow(&mut old);
        assert_eq!((old.export.fps, to_confirm(&old)), (60, None));
        assert_eq!(view(&old).unwrap().graphics, 1);
    }
}
