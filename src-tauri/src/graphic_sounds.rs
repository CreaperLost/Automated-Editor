//! A sound for each graphic that appears (SND-14). Each template names its own sound, where it
//! lands and how loud ([`templates::Template::sound`], AUTO-4); a style may swap the sound of a
//! role. For the presets that want one (gaming videos, [`crate::preset::Preset::graphic_sounds`])
//! placing a graphic places its sound in the same step, unless an effect already plays there, on
//! the video and in its shorts and clips; the sound then moves and goes with its graphic. `check`
//! names a graphic that still comes in silent. Elsewhere [`fill`] gives every graphic its own
//! sound when the user asks.

use std::path::Path;

use crate::graphics::templates::{self, SoundPick};
use crate::project::revision::EditDocument;
use crate::sequence::Role;
use crate::sound_library as library;

/// An effect that starts this close before or after the moment is the graphic's sound already.
const BEFORE_US: u64 = 700_000;
const AFTER_US: u64 = 1_200_000;
/// A graphic held longer than this (a progress bar) is part of the picture, not a moment.
const LONGEST_US: u64 = 30_000_000;
/// Under the voice: a verdict and the biggest hits less so.
pub const GAIN_DB: f32 = templates::SOUND_DB;
pub const HIT_GAIN_DB: f32 = templates::HIT_DB;

/// The sound `template` names (AUTO-4), or for a graphic of the agent's own (none, `blank` or
/// one no longer shipped) a pop over the picture and a soft whoosh on a card.
fn sound_of(template: Option<&str>, html: &str) -> Option<templates::Sound> {
    match template.and_then(|name| templates::find(name).ok()) {
        Some(t) if t.name != "blank" => t.sound(),
        _ => Some(templates::own_sound(html)),
    }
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
    place(
        document, root, sounds, template, html, result, clip_id, at_us,
    )
}

/// [`with_sound`] in any preset: the user asked for sounds on graphics.
#[allow(clippy::too_many_arguments)]
pub fn place(
    document: &EditDocument,
    root: &Path,
    sounds: &Path,
    template: Option<&str>,
    html: &str,
    result: &str,
    clip_id: &str,
    at_us: u64,
) -> Result<Option<(EditDocument, String)>, String> {
    let Some(wanted) = sound_of(template, html) else {
        return Ok(None);
    };
    let lands = at_us + wanted.lands_us;
    if heard_near(document, lands) || lands >= document.duration_us() {
        return Ok(None);
    }
    let role = match wanted.pick {
        SoundPick::Verdict if result.eq_ignore_ascii_case("confirmed") => "confirmed",
        SoundPick::Verdict => "busted",
        SoundPick::One(_) => wanted.role,
    };
    // The style's own sound for the role, when it has one the library holds.
    let styled = crate::style::of(document)
        .sound
        .cues
        .iter()
        .find(|c| c.role.eq_ignore_ascii_case(role) && !c.sound.trim().is_empty())
        .and_then(|c| library::find(sounds, &c.sound).ok());
    let sound = match (styled, wanted.pick) {
        (Some(sound), _) => sound,
        (None, SoundPick::One(id)) => library::find(sounds, id)?,
        (None, SoundPick::Verdict) => for_job(document, sounds, role)?,
    };
    let (asset, _) = library::asset_for(document, root, &sound)?;
    let taken: Vec<String> = document.track_ids_in_use().map(String::from).collect();
    let start = lands.saturating_sub(sound.peak_us);
    let (mut next, sound_clip) = library::place(document, asset, start, &taken)?;
    if let Some(clip) = next
        .sequence
        .tracks
        .iter_mut()
        .flat_map(|t| t.clips.iter_mut())
        .find(|c| c.id == sound_clip)
    {
        clip.mix.gain_db = wanted.gain_db;
        clip.follows = Some(clip_id.to_string());
    }
    Ok(Some((next, sound.name)))
}

/// A graphic on the video's timeline that comes in with no sound near.
struct Unheard {
    start_us: u64,
    end_us: u64,
    name: String,
    asset: String,
    clip: String,
}

fn unheard(document: &EditDocument) -> Vec<Unheard> {
    let mut out = Vec::new();
    for track in document.sequence.video_tracks().filter(|t| !t.hidden) {
        for clip in &track.clips {
            let Some(asset) = document.asset(&clip.asset).filter(|a| a.is_graphic()) else {
                continue;
            };
            if clip.duration_us <= LONGEST_US && !heard_near(document, clip.start_us) {
                out.push(Unheard {
                    start_us: clip.start_us,
                    end_us: clip.end_us(),
                    name: asset.name.clone(),
                    asset: asset.id.clone(),
                    clip: clip.id.clone(),
                });
            }
        }
    }
    out.sort_by(|a, b| (a.start_us, a.end_us, &a.name).cmp(&(b.start_us, b.end_us, &b.name)));
    out
}

/// The graphics that come in with no sound near, when the preset wants one: start, end and name.
pub fn silent(document: &EditDocument) -> Vec<(u64, u64, String)> {
    if !crate::preset::of(document).graphic_sounds() {
        return Vec::new();
    }
    unheard(document)
        .into_iter()
        .map(|u| (u.start_us, u.end_us, u.name))
        .collect()
}

/// What a graphic's sound depends on: its template, its page and a verdict's `result`.
pub struct Source {
    pub template: Option<String>,
    pub html: String,
    pub result: String,
}

/// `document` with each graphic's own sound where none plays yet, in any preset (the user
/// asked), and what was placed: (where, the sound's name, the graphic's). `source(asset id)`
/// reads a graphic.
pub fn fill(
    document: &EditDocument,
    root: &Path,
    sounds: &Path,
    source: impl Fn(&str) -> Source,
) -> Result<(EditDocument, Vec<(u64, String, String)>), String> {
    let mut next = document.clone();
    let mut placed = Vec::new();
    // One at a time from the start, so a graphic that comes in with another shares its sound.
    for graphic in unheard(document) {
        if heard_near(&next, graphic.start_us) {
            continue;
        }
        let read = source(&graphic.asset);
        if let Some((done, sound)) = place(
            &next,
            root,
            sounds,
            read.template.as_deref(),
            &read.html,
            &read.result,
            &graphic.clip,
            graphic.start_us,
        )? {
            next = done;
            placed.push((graphic.start_us, sound, graphic.name));
        }
    }
    Ok((next, placed))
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
        for template in templates::all() {
            match sound_of(Some(template.name), template.html()) {
                Some(sound) => {
                    if let SoundPick::One(id) = sound.pick {
                        assert!(ids.iter().any(|i| i == id), "{}: {id}", template.name)
                    }
                    assert!(
                        sound.gain_db < 0.0 && sound.lands_us < template.length_us,
                        "{}",
                        template.name
                    );
                }
                // A bar that measures time, and a scene whose sounds come from what happens in it.
                None => assert!(matches!(template.name, "progress-bar" | "stickman")),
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
