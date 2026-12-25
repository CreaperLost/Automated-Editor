//! A sound for each graphic that appears (SND-14), for the presets that want one: gaming videos
//! ([`crate::preset::Preset::graphic_sounds`]). Placing a graphic places its sound in the same
//! step, unless an effect already plays there, so nobody has to remember it, on the video and in
//! its shorts and clips; the sound then moves and goes with its graphic. `check` names a
//! graphic that still comes in silent. Tutorials keep sounds for when they are asked for.

use std::path::Path;

use crate::project::revision::EditDocument;
use crate::sequence::Role;
use crate::sound_library as library;

/// An effect that starts this close before or after the moment is the graphic's sound already.
const BEFORE_US: u64 = 700_000;
const AFTER_US: u64 = 1_200_000;
/// A graphic held longer than this (a progress bar) is part of the picture, not a moment.
const LONGEST_US: u64 = 30_000_000;
/// Under the voice: a verdict and the biggest hits less so.
pub const GAIN_DB: f32 = -8.0;
pub const HIT_GAIN_DB: f32 = -4.0;

/// The sound of a graphic: one of the library's, or one for a job ([`library::JOBS`]).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Pick {
    One(&'static str),
    /// Another one of the job's each time.
    Job(&'static str),
}

/// What `template` (none for a graphic of its own) sounds like and how long after it starts its
/// loudest moment lands. `result` is a verdict's (`busted` or `confirmed`).
fn pick(template: Option<&str>, html: &str, result: &str) -> Option<(Pick, u64)> {
    use Pick::{Job, One};
    Some(match template.unwrap_or_default() {
        "progress-bar" => return None,
        "myth-verdict" | "check-verdict" => {
            let confirmed = result.eq_ignore_ascii_case("confirmed");
            (Job(if confirmed { "confirmed" } else { "busted" }), 200_000)
        }
        // Their bands, rays or charge cover the frame then: the cut is under them.
        "swoosh-title" => (One("whoosh-heavy"), 600_000),
        "energy-burst" => (One("whoosh-punchy"), 280_000),
        "flash-cut" => (One("whoosh-fast"), 230_000),
        "lightning" => (One("thunder-crack"), 330_000),
        "scratch-hit" => (One("glitch"), 60_000),
        "myth-card" => (One("hit-soft"), 100_000),
        "sticker" => (One("pop"), 100_000),
        "arrow" => (One("whoosh-short"), 200_000),
        "like" | "subscribe" | "follow" | "comment" | "share" => (One("click-soft"), 1_100_000),
        _ if crate::graphics::is_overlay(html) => (One("pop-up"), 100_000),
        _ => (One("whoosh-soft"), 150_000),
    })
}

/// Whether a heard sound effect starts near `at_us` on the timeline.
fn heard_near(document: &EditDocument, at_us: u64) -> bool {
    document
        .sequence
        .audio_tracks()
        .filter(|t| !t.muted)
        .any(|t| {
            t.clips.iter().any(|c| {
                !c.mix.muted
                    && c.start_us + BEFORE_US >= at_us
                    && c.start_us <= at_us + AFTER_US
                    && crate::sequence::clip_role(&document.assets, t, c) == Some(Role::Effects)
            })
        })
}

/// The sound for `job` this video used least so far, in the library's order.
pub fn for_job(
    document: &EditDocument,
    sounds: &Path,
    job: &str,
) -> Result<library::Sound, String> {
    let all = library::list(sounds)?;
    let ids = library::by_job(&all)
        .into_iter()
        .find(|(j, _)| *j == job)
        .map(|(_, ids)| ids)
        .unwrap_or_default();
    let used = |id: &str| {
        let name = all.iter().find(|s| s.id == id).map(|s| s.name.as_str());
        document
            .sequence
            .clips()
            .filter(|(_, c)| document.asset(&c.asset).map(|a| a.name.as_str()) == name)
            .count()
    };
    let id = ids
        .iter()
        .min_by_key(|id| used(id))
        .ok_or_else(|| format!("No sound for {job}"))?;
    library::find(sounds, id)
}

/// `document` with the sound of the graphic just placed as clip `clip_id` at `at_us`, and that
/// sound's name; none when its preset wants none, the graphic has none, or an effect plays there
/// already. The sound follows the graphic from then on.
#[allow(clippy::too_many_arguments)]
pub fn with_sound(
    document: &EditDocument,
    root: &Path,
    sounds: &Path,
    template: Option<&str>,
    html: &str,
    result: &str,
    clip_id: &str,
    at_us: u64,
) -> Result<Option<(EditDocument, String)>, String> {
    if !crate::preset::of(document).graphic_sounds() {
        return Ok(None);
    }
    let Some((pick, lands_us)) = pick(template, html, result) else {
        return Ok(None);
    };
    let lands = at_us + lands_us;
    if heard_near(document, lands) || lands >= document.duration_us() {
        return Ok(None);
    }
    let sound = match pick {
        Pick::One(id) => library::find(sounds, id)?,
        Pick::Job(job) => for_job(document, sounds, job)?,
    };
    let (asset, _) = library::asset_for(document, root, &sound)?;
    let taken: Vec<String> = document.track_ids_in_use().map(String::from).collect();
    let start = lands.saturating_sub(sound.peak_us);
    let (mut next, sound_clip) = library::place(document, asset, start, &taken)?;
    let gain = match pick {
        Pick::Job(_) | Pick::One("thunder-crack") => HIT_GAIN_DB,
        Pick::One(_) => GAIN_DB,
    };
    if let Some(clip) = next
        .sequence
        .tracks
        .iter_mut()
        .flat_map(|t| t.clips.iter_mut())
        .find(|c| c.id == sound_clip)
    {
        clip.mix.gain_db = gain;
        clip.follows = Some(clip_id.to_string());
    }
    Ok(Some((next, sound.name)))
}

/// The graphics that come in with no sound near, when the preset wants one: start, end and name.
pub fn silent(document: &EditDocument) -> Vec<(u64, u64, String)> {
    if !crate::preset::of(document).graphic_sounds() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for track in document.sequence.video_tracks().filter(|t| !t.hidden) {
        for clip in &track.clips {
            let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) else {
                continue;
            };
            if clip.duration_us <= LONGEST_US && !heard_near(document, clip.start_us) {
                out.push((clip.start_us, clip.end_us(), asset.name.clone()));
            }
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_template_has_a_sound_the_library_holds() {
        let dir = tempfile::tempdir().unwrap();
        let ids: Vec<String> = library::list(dir.path())
            .unwrap()
            .into_iter()
            .map(|s| s.id)
            .collect();
        for template in crate::graphics::templates::all() {
            for result in ["busted", "confirmed"] {
                match pick(Some(template.name), template.html(), result) {
                    Some((Pick::One(id), _)) => {
                        assert!(ids.iter().any(|i| i == id), "{}: {id}", template.name)
                    }
                    Some((Pick::Job(job), _)) => assert_eq!(job, result),
                    None => assert_eq!(template.name, "progress-bar"),
                }
            }
        }
    }

    /// George, 23 Dec: the same right and wrong sound at every myth. Each verdict takes the
    /// sound of its job used least so far, so none comes twice in a row.
    #[test]
    fn verdicts_take_another_sound_each_time() {
        let dir = tempfile::tempdir().unwrap();
        for result in ["busted", "confirmed"] {
            let root = dir.path().join(result);
            std::fs::create_dir_all(&root).unwrap();
            let library = dir.path().join("sounds");
            let mut document = EditDocument::from_recording(crate::sequence::tests::recording(
                "rec",
                60_000_000,
                &[],
            ))
            .unwrap();
            document.preset = crate::preset::GTA6.into();
            let mut heard = Vec::new();
            for n in 1..=6 {
                // The graphic's own clip isn't on this timeline: only the sounds matter here.
                let (next, name) = with_sound(
                    &document,
                    &root,
                    &library,
                    Some("myth-verdict"),
                    "",
                    result,
                    "none",
                    n * 8_000_000,
                )
                .unwrap()
                .unwrap();
                document = next;
                heard.push(name);
            }
            assert!(heard.windows(2).all(|w| w[0] != w[1]), "{heard:?}");
        }
    }

    #[test]
    fn gaming_presets_want_sounds_and_tutorials_do_not() {
        let wants = |name: &str| {
            crate::preset::of(&EditDocument {
                preset: name.into(),
                ..EditDocument::default()
            })
            .graphic_sounds()
        };
        assert!(wants(crate::preset::GTA6));
        assert!(wants("Gaming"));
        assert!(!wants(crate::preset::DEFAULT) && !wants(crate::preset::FACELESS_LONG));
    }
}
