//! The video's parts on the timeline (AUTO-4): the list (from the agent or the Chapters panel)
//! becomes graphics, effects, sounds and chapters in one undo step. What each part gets is the
//! preset's; when each piece plays is [`crate::parts::plan`]'s.
use super::{require_handle, AppState};
use crate::effects::{self, ScreenEffect};
use crate::layouts::Layout;
use crate::parts::{
    self, look_of, Anchor, Answer, Mark, Now, PartGets, PartInput, Piece, Placed, VideoPart, Want,
    What,
};
use crate::project::revision::EditDocument;
use crate::project::OpenedProject;
use crate::sequence::edit::{apply, SequenceEdit};
use crate::under_take::GraphicFrom;
use serde::Serialize;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// A graphic of the same template this close, that the parts did not place, does the job already.
const ALREADY_US: u64 = 2_000_000;
/// A chapter this close was put there for this moment.
const CHAPTER_ALREADY_US: u64 = 1_000_000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartsPlaced {
    pub project: OpenedProject,
    pub parts: Vec<PartPlaced>,
    /// What concerns the whole list, a line each.
    pub notes: Vec<String>,
}

/// What one part got.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PartPlaced {
    /// "Μύθος #3", or the kind.
    pub label: String,
    pub title: String,
    pub at_us: u64,
    pub pieces: Vec<PiecePlaced>,
    /// What it did not get or was left alone, and why.
    pub notes: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PiecePlaced {
    /// "card", "verdict busted".
    pub name: String,
    pub at_us: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
    /// It was there already, just so.
    pub kept: bool,
}

/// The graphic for one of the preset's scene types: its style's own for it, else the preset's,
/// the first whose placement the preset allows; with its page.
fn graphic_for(
    preset: &crate::preset::Preset,
    style: &crate::style::Style,
    scene: &str,
) -> Result<(GraphicFrom, String), String> {
    let kind = crate::preset::scenes::find(&preset.kinds, scene)
        .ok_or_else(|| format!("the preset has no kind \"{scene}\""))?;
    let allowed = preset.placements();
    for name in style.own_for(&kind.name).chain(&kind.graphics) {
        let (from, html) = match crate::graphics::templates::find(name) {
            Ok(template) => (
                GraphicFrom::Template {
                    template: template.name.into(),
                },
                template.html().to_string(),
            ),
            Err(_) => {
                let folder =
                    crate::graphics::library::find(&crate::graphics::library::dir(), name)?;
                let html = crate::graphics::read_file(&folder, crate::graphics::ENTRY)?;
                (GraphicFrom::Library { id: name.clone() }, html)
            }
        };
        let placement = crate::graphics::placement(&html);
        if allowed
            .as_ref()
            .is_none_or(|a| a.iter().any(|a| a == placement))
        {
            return Ok((from, html));
        }
    }
    Err(format!(
        "the preset's placements allow no graphic for \"{scene}\""
    ))
}

/// Where the shots of the edit start: its recordings and videos, on the timeline.
fn cuts(document: &EditDocument) -> Vec<u64> {
    let mut cuts: Vec<u64> = document
        .sequence
        .video_tracks()
        .filter(|t| !t.hidden)
        .flat_map(|t| &t.clips)
        .filter(|c| document.asset(&c.asset).is_some_and(|a| !a.is_graphic()))
        .map(|c| c.start_us)
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts
}

/// Where a layout puts the camera large on one side of the screen, and whether that is the left.
fn beside_camera(document: &EditDocument) -> Vec<(u64, u64, bool)> {
    let shown = crate::layouts::resolve::of_document(document);
    let mut sides = Vec::new();
    for left in [true, false] {
        let there = shown.ranges_where(|l| match l {
            Layout::SideBySide(s) => s.camera_first == left,
            Layout::Presenter(p) => p.right != left,
            _ => false,
        });
        sides.extend(there.into_iter().map(|(a, b)| (a, b, left)));
    }
    sides.sort_unstable();
    sides
}

/// Everything one call reads and makes.
struct Work<'a> {
    document: EditDocument,
    root: &'a Path,
    preset: crate::preset::Preset,
    style: crate::style::Style,
    /// The words the edit keeps, for a card typed as it is said.
    words: Vec<(u64, String)>,
    /// The graphics made, taken away again if anything fails.
    folders: Vec<PathBuf>,
}

/// A graphic just made, for its sound.
struct Made {
    asset: String,
    clip: String,
    template: Option<String>,
    values: Map<String, Value>,
    at_us: u64,
}

impl Work<'_> {
    fn look(&self, asset: &str) -> String {
        look_of(self.root, asset)
    }

    /// Takes away the pieces `ids` (clips, effects, chapters), and the media only they used.
    fn remove(&mut self, gone: &[Placed]) -> Result<(), String> {
        let mut clips = Vec::new();
        let mut media = Vec::new();
        for placed in gone {
            match &placed.mark {
                Mark::Effect { .. } => self.document.effects.retain(|e| e.id != placed.id),
                Mark::Chapter { .. } => self.document.chapters.retain(|c| c.id != placed.id),
                Mark::Clip { asset, sounds, .. } => {
                    clips.push(placed.id.clone());
                    media.push(asset.clone());
                    media.extend(sounds.iter().map(|s| s.0.clone()));
                }
            }
        }
        // One lifted for a cut is off the timeline already; its media may still go.
        clips.retain(|id| self.document.sequence.clip(id).is_some());
        if !clips.is_empty() {
            let edit = SequenceEdit::Delete {
                clip_ids: clips,
                ripple: Some(false),
            };
            self.document.sequence =
                apply(&self.document.sequence, &self.document.assets, &edit)?.0;
        }
        if media.is_empty() {
            return Ok(());
        }
        let used = |id: &str| {
            let shorts = self.document.shorts.iter().filter_map(|s| s.edit.as_ref());
            self.document
                .sequence
                .clips()
                .chain(shorts.flat_map(|e| e.sequence.clips()))
                .any(|(_, c)| c.asset == id)
        };
        // A graphic's versions stay with it: only one that is alone goes.
        let versions: Vec<String> = self
            .document
            .assets
            .iter()
            .filter(|a| a.is_graphic())
            .filter_map(|a| {
                crate::graphics::read_source(&crate::graphics::folder(self.root, &a.id))
                    .ok()?
                    .version_of
            })
            .collect();
        let unused: Vec<String> = media
            .into_iter()
            .filter(|m| !used(m) && !versions.contains(m))
            .collect();
        self.document.assets.retain(|a| !unused.contains(&a.id));
        Ok(())
    }

    /// Puts `want` on the timeline: its id, or why not.
    fn place(&mut self, want: &Want, part_id: &str) -> Result<(String, Option<Made>), String> {
        match &want.what {
            What::Graphic {
                scene,
                values,
                spoken,
            } => {
                let (from, html) = graphic_for(&self.preset, &self.style, scene)?;
                let template = match &from {
                    GraphicFrom::Template { template } => Some(template.clone()),
                    _ => None,
                };
                if let Some(at) = template
                    .as_deref()
                    .and_then(|t| self.already(t, want.at_us))
                {
                    return Err(format!(
                        "one was already at {}",
                        crate::mcp::tools::clock(at)
                    ));
                }
                let declared = crate::graphics::parse_declarations(&html)?;
                let mut values: Map<String, Value> = values
                    .iter()
                    .filter(|(id, _)| declared.iter().any(|d| &d.id == *id))
                    .map(|(id, value)| (id.clone(), value.clone()))
                    .collect();
                let length = want.length_us.or(template
                    .as_deref()
                    .and_then(|t| crate::graphics::templates::find(t).ok())
                    .map(|t| t.length_us));
                let says = declared
                    .iter()
                    .any(|d| d.id == crate::graphics::SPOKEN_VARIABLE);
                if *spoken && says {
                    let said = crate::graphics::spoken_text(
                        &self.words,
                        want.at_us,
                        length.unwrap_or(6_000_000),
                    );
                    values.insert(crate::graphics::SPOKEN_VARIABLE.into(), said.into());
                }
                let (asset, length, _) = crate::under_take::make_graphic(
                    self.root,
                    self.root,
                    &self.document,
                    &from,
                    length,
                    &None,
                    &values,
                    crate::graphics::video_canvas(&self.document),
                )?;
                self.folders
                    .push(crate::graphics::folder(self.root, &asset.id));
                let id = asset.id.clone();
                let (next, clip) =
                    crate::graphics::place(&self.document, asset, want.at_us, length)?;
                self.document = next;
                let made = Made {
                    asset: id,
                    clip: clip.clone(),
                    template,
                    values,
                    at_us: want.at_us,
                };
                Ok((clip, Some(made)))
            }
            What::Effect { kind, color } => {
                if self.document.effects.len() >= effects::MAX_EFFECTS {
                    return Err(format!(
                        "a video has {} effects at most",
                        effects::MAX_EFFECTS
                    ));
                }
                let end = (want.at_us + want.length_us.unwrap_or(1_000_000))
                    .min(self.document.duration_us());
                let (asset, start_us, end_us) = effects::anchor(&self.document, want.at_us, end)
                    .map_err(|_| "no screen recording plays there".to_string())?;
                let effect = effects::checked(
                    &self.document,
                    ScreenEffect {
                        id: effects::new_id(&self.document),
                        kind: *kind,
                        asset: Some(asset),
                        start_us,
                        end_us,
                        area: effects::Area {
                            x: 0.0,
                            y: 0.0,
                            w: 1.0,
                            h: 1.0,
                        },
                        amount: None,
                        graphic: None,
                        hype: color.as_ref().map(|color| effects::Hype {
                            color: Some(color.clone()),
                            ..Default::default()
                        }),
                    },
                )?;
                let id = effect.id.clone();
                self.document.effects.push(effect);
                Ok((id, None))
            }
            What::Sound(id) => {
                let sounds = crate::sound_library::dir();
                let sound = crate::sound_library::find(&sounds, id)?;
                self.place_sound(&sound, want.at_us, crate::graphic_sounds::GAIN_DB)
                    .map(|id| (id, None))
            }
            What::SoundFor(job) => {
                let sounds = crate::sound_library::dir();
                let sound = crate::graphic_sounds::for_job(&self.document, &sounds, job)?;
                self.place_sound(&sound, want.at_us, crate::graphic_sounds::HIT_GAIN_DB)
                    .map(|id| (id, None))
            }
            What::Chapter(title) => {
                if self.document.chapters.iter().any(|c| {
                    crate::chapters::edited_at(c, &self.document)
                        .is_some_and(|at| at.abs_diff(want.at_us) <= CHAPTER_ALREADY_US)
                }) {
                    return Err("another chapter starts there".into());
                }
                let anchor = Anchor::at(&self.document, want.at_us)
                    .ok_or("nothing plays there".to_string())?;
                let id = format!("part-{part_id}");
                self.document.chapters.push(crate::chapters::Chapter {
                    id: id.clone(),
                    source_us: anchor.source_us,
                    title: title.clone(),
                    media: Some(anchor.media),
                    edited_us: None,
                });
                Ok((id, None))
            }
        }
    }

    fn place_sound(
        &mut self,
        sound: &crate::sound_library::Sound,
        at_us: u64,
        gain_db: f32,
    ) -> Result<String, String> {
        let (asset, _) = crate::sound_library::asset_for(&self.document, self.root, sound)?;
        let taken: Vec<String> = self.document.track_ids_in_use().map(String::from).collect();
        let start = at_us.saturating_sub(sound.peak_us);
        let (mut next, clip) = crate::sound_library::place(&self.document, asset, start, &taken)?;
        for track in &mut next.sequence.tracks {
            for c in track.clips.iter_mut().filter(|c| c.id == clip) {
                c.mix.gain_db = gain_db;
            }
        }
        self.document = next;
        Ok(clip)
    }

    /// Where a graphic of `template` already starts near `at_us`.
    fn already(&self, template: &str, at_us: u64) -> Option<u64> {
        self.document
            .sequence
            .video_tracks()
            .flat_map(|t| &t.clips)
            .filter(|c| c.start_us.abs_diff(at_us) <= ALREADY_US)
            .find(|c| {
                let folder = crate::graphics::folder(self.root, &c.asset);
                self.document
                    .asset(&c.asset)
                    .is_some_and(|a| a.is_graphic())
                    && crate::graphics::read_source(&folder)
                        .is_ok_and(|s| s.template.as_deref() == Some(template))
            })
            .map(|c| c.start_us)
    }

    fn mark(&self, want: &Want, id: &str) -> Option<Mark> {
        match want.what {
            What::Effect { .. } => Mark::effect(&self.document, id),
            What::Chapter(_) => Mark::chapter(&self.document, id),
            _ => Mark::clip(&self.document, id, |a| self.look(a)),
        }
    }

    /// Whether `placed`, nobody having touched it, already plays when and as `want` asks.
    fn just_so(&self, placed: &Placed, want: &Want) -> bool {
        if placed.asked != want.asked() {
            return false;
        }
        let near = |a: u64, b: u64| a.abs_diff(b) <= parts::SAME_US;
        match &placed.mark {
            Mark::Effect { effect } => {
                effects::edited_span(&self.document, effect).is_some_and(|(a, b)| {
                    near(a, want.at_us) && near(b, want.at_us + want.length_us.unwrap_or(b - a))
                })
            }
            Mark::Chapter { chapter } => crate::chapters::edited_at(chapter, &self.document)
                .is_some_and(|at| near(at, want.at_us)),
            Mark::Clip { .. } => {
                let Some((_, clip)) = self.document.sequence.clip(&placed.id) else {
                    return false;
                };
                match &want.what {
                    // A sound lands on its moment, some way into it.
                    What::Sound(_) | What::SoundFor(_) => {
                        clip.start_us <= want.at_us && want.at_us <= clip.end_us()
                    }
                    _ => {
                        near(clip.start_us, want.at_us)
                            && want
                                .length_us
                                .is_none_or(|length| near(clip.duration_us, length))
                    }
                }
            }
        }
    }
}

fn piece_name(want: &Want) -> String {
    match (&want.piece, &want.what) {
        (Piece::Verdict, What::Graphic { values, .. }) => format!(
            "verdict {}",
            values
                .get("result")
                .and_then(Value::as_str)
                .unwrap_or_default()
        ),
        (Piece::Verdict, What::Effect { color, .. }) => format!(
            "verdict {}",
            if color.is_some() {
                "busted"
            } else {
                "confirmed"
            }
        ),
        (piece, _) => piece.name().into(),
    }
}

/// What the preset gives each kind, less what its choices turned off.
fn gets_of(preset: &crate::preset::Preset) -> Vec<PartGets> {
    let off = |choice: &str| {
        preset
            .choices
            .get(choice)
            .and_then(|c| c.get("apply"))
            .and_then(Value::as_bool)
            == Some(false)
    };
    let mut gets = preset.parts.clone();
    for part in &mut gets {
        if off("chapters") {
            part.chapter = false;
        }
        if off("graphics") {
            *part = PartGets {
                kind: part.kind,
                chapter: part.chapter,
                ..PartGets::default()
            };
        }
    }
    gets
}

/// Places everything the preset gives each of `given`, as one undo step, in place of what an
/// earlier list placed: what nobody touched goes or stays as the list says; what was changed
/// since stays as it is, what was taken out stays out, and nothing else is touched.
pub fn project_parts_place_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    given: Vec<PartInput>,
) -> Result<PartsPlaced, String> {
    place_named(
        state,
        project_handle,
        expected_revision,
        given,
        "Place the video's parts".into(),
    )
}

/// When the edit got shorter since `before`, or a piece was lifted for the cut, and the video
/// has parts, places them again from the list the edit keeps, named after the cut's own undo
/// step (run it inside that step), and says what moved ([`crate::stale`]). After an agent's
/// call and after the user accepts a cut.
pub(crate) fn again_after_cut(state: &AppState, before: &EditDocument) -> Option<String> {
    let (after, handle, label) = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref()?;
        let cut = reader.history().undo_label().unwrap_or("Cut").to_string();
        (
            reader.document().clone(),
            reader.summary.project_handle.clone(),
            format!("{cut}, and the parts placed again"),
        )
    };
    // A piece lifted for the cut comes back however little the cut took.
    let lifted = after.parts.iter().flat_map(|p| &p.placed).any(|p| p.lifted);
    if after.parts.is_empty() || !(lifted || crate::stale::cut(before, &after)) {
        return None;
    }
    let list = crate::stale::parts_now(&after);
    match place_named(state, handle, after.revision, list, label) {
        Ok(placed) => crate::stale::parts_line(&placed),
        Err(error) => Some(format!(
            "After the cut the video's parts could not be placed again ({error}): send `parts` \
             with the list."
        )),
    }
}

/// [`project_parts_place_impl`] with its undo step named `label`.
pub(crate) fn place_named(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    given: Vec<PartInput>,
    label: String,
) -> Result<PartsPlaced, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    require_handle(reader, &project_handle)?;
    let root = reader.root().to_path_buf();
    let document = reader.document().clone();
    let preset = crate::preset::of(&document);
    let mut work = Work {
        style: crate::style::of(&document),
        words: crate::check::heard_words(&root, &document)
            .into_iter()
            .map(|w| (w.start_us, w.text))
            .collect(),
        preset,
        document,
        root: &root,
        folders: Vec::new(),
    };
    let made = place_all(&mut work, given).and_then(|(parts, notes)| {
        reader.name_next_step(label);
        // An unchanged list makes no step.
        if work.document == *reader.document() {
            reader.clear_next_step();
            return Ok((None, parts, notes));
        }
        let project = reader.commit_document(expected_revision, work.document.clone())?;
        Ok((Some(project), parts, notes))
    });
    let (project, parts, notes) = match made {
        Ok(done) => done,
        Err(error) => {
            reader.clear_next_step();
            for dir in &work.folders {
                let _ = std::fs::remove_dir_all(dir);
            }
            return Err(error);
        }
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok(PartsPlaced {
        project: project.unwrap_or_else(|| reader.summary.clone()),
        parts,
        notes,
    })
}

fn place_all(
    work: &mut Work,
    given: Vec<PartInput>,
) -> Result<(Vec<PartPlaced>, Vec<String>), String> {
    let gets = gets_of(&work.preset);
    let mut notes = Vec::new();
    // What the preset has nothing for is said, never guessed.
    let mut nothing = 0;
    for kind in parts::PartKind::ALL {
        let count = given.iter().filter(|p| p.kind == kind).count();
        if count > 0 && !gets.iter().any(|g| g.kind == kind) {
            nothing += count;
            notes.push(format!(
                "The preset {} gives nothing for {}, so nothing was placed for the {count} in \
                 the list.",
                work.preset.name,
                kind.plural()
            ));
        }
    }
    if nothing > 0 && nothing == given.len() {
        return Err(notes.join(" "));
    }
    let given = parts::in_order(given, work.document.duration_us())?;
    let greek = match work.words.is_empty() {
        // A gamer mixes English in: a third of the words is enough.
        false => {
            let greek = |w: &&(u64, String)| crate::transcript::language::has_greek(&w.1);
            work.words.iter().filter(greek).count() * 3 > work.words.len()
        }
        true => given
            .iter()
            .any(|p| crate::transcript::language::has_greek(&p.title)),
    };
    let anchor = |at: u64| {
        Anchor::at(&work.document, at)
            .ok_or_else(|| format!("Nothing plays at {}", crate::mcp::tools::clock(at)))
    };
    let mut new = Vec::with_capacity(given.len());
    for part in &given {
        new.push(VideoPart {
            id: String::new(),
            kind: part.kind,
            number: part.number.unwrap_or(1),
            title: part.title.clone(),
            at: anchor(part.at_us)?,
            said: part.said_us.map(anchor).transpose()?,
            answers: part
                .answers
                .iter()
                .map(|a| {
                    Ok(Answer {
                        at: anchor(a.at_us)?,
                        is_true: a.is_true,
                        quick: a.quick,
                    })
                })
                .collect::<Result<_, String>>()?,
            placed: Vec::new(),
        });
    }
    let good = work.style.roles(work.document.color_set).good;
    let length_of = |scene: Option<&String>, fallback: u64| {
        scene
            .and_then(|s| graphic_for(&work.preset, &work.style, s).ok())
            .and_then(|(from, _)| match from {
                GraphicFrom::Template { template } => {
                    crate::graphics::templates::find(&template).ok()
                }
                _ => None,
            })
            .map_or(fallback, |t| t.length_us)
    };
    let myth = gets.first();
    let plan = parts::plan(
        &given,
        &gets,
        &parts::Scene {
            duration_us: work.document.duration_us(),
            cuts: &cuts(&work.document),
            full_camera: &crate::graphics::full_camera_ranges(&work.document),
            beside_camera: &beside_camera(&work.document),
            portrait: crate::style::is_portrait(&work.document),
            greek,
            sounds: work.preset.graphic_sounds(),
            good: &good,
            opener_us: length_of(myth.and_then(|g| g.opener.as_ref()), 1_750_000),
            verdict_us: length_of(myth.and_then(|g| g.verdict.as_ref()), 3_000_000),
            card_us: length_of(myth.and_then(|g| g.card.as_ref()), 5_000_000),
        },
    );

    let old = std::mem::take(&mut work.document.parts);
    let before = parts::matched(&new, &old);
    let mut next_id = 1 + old
        .iter()
        .filter_map(|p| p.id.strip_prefix('p')?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    let mut out = Vec::with_capacity(new.len());
    let mut gone: Vec<Placed> = Vec::new();
    let mut to_place: Vec<(usize, Want)> = Vec::new();
    let mut used: Vec<(usize, Piece, usize)> = Vec::new();
    for (n, ((part, given), (wants, no_room))) in new.iter_mut().zip(&given).zip(plan).enumerate() {
        let was = before[n].map(|o| (o, &old[o]));
        part.id = match was {
            Some((_, was)) => was.id.clone(),
            None => {
                next_id += 1;
                format!("p{}", next_id - 1)
            }
        };
        let label = parts::label(given, greek);
        let mut said = PartPlaced {
            label: match label.is_empty() {
                true => part.kind.name().to_string(),
                false => label,
            },
            title: part.title.clone(),
            at_us: given.at_us,
            pieces: Vec::new(),
            notes: no_room,
        };
        let answers = was.map(|(_, was)| parts::matched_answers(&part.answers, &was.answers));
        for want in wants {
            // The same piece of the same answer, from the list before.
            let earlier = was.and_then(|(o, was)| {
                let answer = match want.piece {
                    Piece::Opener | Piece::Card | Piece::Chapter => 0,
                    _ => (*answers.as_ref()?.get(want.answer)?)?,
                };
                let found = was
                    .placed
                    .iter()
                    .find(|p| p.piece == want.piece && p.answer == answer)?;
                used.push((o, want.piece, answer));
                Some(found)
            });
            let Some(earlier) = earlier else {
                to_place.push((n, want));
                continue;
            };
            let kept = Placed {
                answer: want.answer,
                ..earlier.clone()
            };
            let name = piece_name(&want);
            match earlier.now(&work.document, |a| look_of(work.root, a)) {
                Now::AsPlaced if work.just_so(earlier, &want) => {
                    said.pieces.push(PiecePlaced {
                        name,
                        at_us: want.at_us,
                        sound: None,
                        kept: true,
                    });
                    part.placed.push(kept);
                }
                Now::AsPlaced => {
                    gone.push(earlier.clone());
                    to_place.push((n, want));
                }
                Now::Changed => {
                    said.notes.push(match earlier.asked == want.asked() {
                        true => format!("{name}: left as it was changed by hand"),
                        false => format!(
                            "{name}: changed by hand since, so it was left as it is; the list now \
                             asks for another one"
                        ),
                    });
                    part.placed.push(kept);
                }
                // Lifted by the app for a cut: placed again, where its words are now.
                Now::Gone if earlier.lifted => {
                    gone.push(earlier.clone());
                    to_place.push((n, want));
                }
                // Taken out on purpose, unless the list now asks for something else.
                Now::Gone if earlier.asked == want.asked() => {
                    said.notes
                        .push(format!("{name}: taken out by hand before, so it stays out"));
                    part.placed.push(kept);
                }
                Now::Gone => to_place.push((n, want)),
            }
        }
        out.push(said);
    }
    // What the earlier list placed and this one has no place for.
    for (o, was) in old.iter().enumerate() {
        for placed in &was.placed {
            if used.contains(&(o, placed.piece, placed.answer)) {
                continue;
            }
            match placed.now(&work.document, |a| look_of(work.root, a)) {
                Now::AsPlaced => gone.push(placed.clone()),
                Now::Changed => notes.push(format!(
                    "The {} of \"{}\" is no longer in the list, but it was changed by hand, so it \
                     stays: take it out by hand.",
                    placed.piece.name(),
                    was.title
                )),
                Now::Gone if placed.lifted => gone.push(placed.clone()),
                Now::Gone => {}
            }
        }
    }
    work.remove(&gone)?;

    // Every graphic first, in the order they play, then their sounds, so one that starts with
    // another shares its sound.
    to_place.sort_by_key(|(_, w)| w.at_us);
    let mut made: Vec<(usize, usize, Made)> = Vec::new();
    let mut placed: Vec<(usize, Want, String)> = Vec::new();
    for (n, want) in to_place {
        let name = piece_name(&want);
        let id = new[n].id.clone();
        match work.place(&want, &id) {
            Ok((id, graphic)) => {
                out[n].pieces.push(PiecePlaced {
                    name,
                    at_us: want.at_us,
                    sound: None,
                    kept: false,
                });
                if let Some(graphic) = graphic {
                    made.push((n, out[n].pieces.len() - 1, graphic));
                }
                placed.push((n, want, id));
            }
            // One piece with no place never stops the others: it is said.
            Err(why) => out[n].notes.push(format!("no {name}: {why}")),
        }
    }
    for (n, piece, graphic) in made {
        let (next, sound) = super::graphics::with_sound(
            std::mem::take(&mut work.document),
            work.root,
            &graphic.asset,
            &graphic.clip,
            graphic.template.as_deref(),
            &graphic.values,
            graphic.at_us,
        );
        work.document = next;
        out[n].pieces[piece].sound = sound;
    }
    for (n, want, id) in placed {
        if let Some(mark) = work.mark(&want, &id) {
            new[n].placed.push(Placed {
                piece: want.piece,
                answer: want.answer,
                id,
                asked: want.asked(),
                mark,
                lifted: false,
            });
        }
    }
    for part in &mut out {
        part.pieces.sort_by_key(|p| p.at_us);
    }
    // In one order, so the same list again is the same edit.
    for part in &mut new {
        part.placed.sort_by_key(|p| (p.answer, p.piece as u8));
    }
    work.document.chapters =
        crate::chapters::normalized(std::mem::take(&mut work.document.chapters));
    notes.extend(over_the_choice(work));
    work.document.parts = new;
    Ok((out, notes))
}

/// The preset's graphics a minute is a choice, not a limit here: a myth keeps all its pieces,
/// and the answer says so.
fn over_the_choice(work: &Work) -> Option<String> {
    let wanted = work
        .preset
        .choices
        .get("graphics")?
        .get("perMinute")?
        .as_f64()?;
    let graphics = work
        .document
        .sequence
        .video_tracks()
        .flat_map(|t| &t.clips)
        .filter(|c| {
            work.document
                .asset(&c.asset)
                .is_some_and(|a| a.is_graphic())
        })
        .count();
    pace_note(graphics, work.document.duration_us(), wanted)
}

fn pace_note(graphics: usize, duration_us: u64, wanted: f64) -> Option<String> {
    let minutes = (duration_us as f64 / 60e6).max(1.0);
    let rate = graphics as f64 / minutes;
    (rate > wanted).then(|| {
        format!(
            "The video now has {rate:.1} graphics a minute; the preset's choice is {wanted}. \
             Nothing was left out for it."
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands;
    use crate::parts::{AnswerInput, PartKind};

    const S: u64 = 1_000_000;

    /// A 24 s made-up recording with a cut at 6 s, on the GTA 6 preset.
    struct Video {
        state: AppState,
        folder: PathBuf,
        dir: tempfile::TempDir,
    }

    impl Video {
        fn new(camera: bool) -> Option<Self> {
            if !crate::media::ffmpeg::available() {
                return None;
            }
            let dir = tempfile::tempdir().unwrap();
            let recording = crate::smoke::long_recording(dir.path(), camera);
            let (state, opened, folder, _) = crate::smoke::open(dir.path(), &recording);
            commands::preset::project_preset_set_impl(
                &state,
                opened.project_handle.clone(),
                opened.revision,
                crate::preset::GTA6.into(),
                commands::preset::PresetTarget::Video,
            )
            .unwrap();
            let video = Self { state, folder, dir };
            video.cut(5 * S, 6 * S);
            Some(video)
        }

        fn now(&self) -> (String, u64) {
            let opened = self.state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.document().revision,
            )
        }

        fn document(&self) -> EditDocument {
            let opened = self.state.opened_project.lock();
            opened.as_ref().unwrap().document().clone()
        }

        fn cut(&self, start_us: u64, end_us: u64) {
            let (handle, revision) = self.now();
            commands::project_ripple_cuts_impl(
                &self.state,
                handle,
                revision,
                vec![commands::EditCut { start_us, end_us }],
            )
            .unwrap();
        }

        fn place(&self, parts: Vec<PartInput>) -> Result<PartsPlaced, String> {
            let (handle, revision) = self.now();
            project_parts_place_impl(&self.state, handle, revision, parts)
        }

        fn edit(&self, edit: SequenceEdit) {
            let (handle, revision) = self.now();
            commands::project_sequence_edit_impl(&self.state, handle, revision, edit, None)
                .unwrap();
        }

        /// The clip or other id placed as `piece` of part `n`.
        fn id(&self, n: usize, piece: Piece) -> String {
            let document = self.document();
            let placed = document.parts[n].placed.iter().find(|p| p.piece == piece);
            placed.unwrap_or_else(|| panic!("no {piece:?}")).id.clone()
        }

        fn graphics(&self) -> usize {
            let document = self.document();
            document.assets.iter().filter(|a| a.is_graphic()).count()
        }
    }

    fn myth(title: &str, at_us: u64, answer: Option<(u64, bool)>) -> PartInput {
        PartInput {
            title: title.into(),
            at_us,
            answers: answer
                .into_iter()
                .map(|(at_us, is_true)| AnswerInput {
                    at_us,
                    is_true,
                    quick: false,
                })
                .collect(),
            ..PartInput::default()
        }
    }

    fn one() -> Vec<PartInput> {
        vec![myth(
            "Υπάρχει τέρας στη λίμνη",
            5_200_000,
            Some((15 * S, false)),
        )]
    }

    fn names(placed: &PartsPlaced, n: usize) -> Vec<(&str, bool)> {
        let pieces = &placed.parts[n].pieces;
        pieces.iter().map(|p| (p.name.as_str(), p.kept)).collect()
    }

    #[test]
    fn a_myth_is_placed_whole_in_one_undo_step() {
        let Some(video) = Video::new(false) else {
            return;
        };
        let before = video.document();
        let placed = video.place(one()).unwrap();
        assert_eq!(
            names(&placed, 0),
            [
                ("opener", false),
                ("chapter", false),
                ("card", false),
                ("build-up", false),
                ("riser", false),
                ("verdict busted", false),
            ]
        );
        assert_eq!(placed.parts[0].label, "Μύθος #1");
        assert_eq!(
            placed.parts[0].pieces[0].at_us, 4_400_000,
            "0.6 s before the cut"
        );
        for name in ["opener", "card", "verdict busted"] {
            let piece = placed.parts[0].pieces.iter().find(|p| p.name == name);
            assert!(piece.unwrap().sound.is_some(), "{name} is silent");
        }
        let after = video.document();
        assert_eq!(after.chapters[0].title, "Μύθος #1: Υπάρχει τέρας στη λίμνη");
        assert_eq!(after.effects.len(), 1);
        // The riser is loudest on the settling word, under the voice.
        let (_, riser) = after.sequence.clip(&video.id(0, Piece::Riser)).unwrap();
        assert!(riser.start_us < 15 * S && 15 * S < riser.end_us());
        assert_eq!(riser.mix.gain_db, crate::graphic_sounds::GAIN_DB);
        // Its busted sound still lands: the riser is no reason to leave it out.
        let verdict = video.id(0, Piece::Verdict);
        assert!(after
            .sequence
            .clips()
            .any(|(_, c)| c.follows.as_deref() == Some(verdict.as_str())));

        let (handle, revision) = video.now();
        let undone = commands::project_undo_impl(&video.state, handle, revision, None).unwrap();
        assert!(undone.parts.is_empty() && undone.chapters.is_empty());
        let undone = video.document();
        assert_eq!(undone.sequence, before.sequence);
        assert_eq!(undone.assets, before.assets);
    }

    #[test]
    fn the_same_list_again_changes_nothing_even_after_a_cut() {
        let Some(video) = Video::new(false) else {
            return;
        };
        video.place(one()).unwrap();
        let revision = video.now().1;
        let again = video.place(one()).unwrap();
        assert!(names(&again, 0).iter().all(|(_, kept)| *kept), "{again:#?}");
        assert_eq!(video.now().1, revision, "no undo step for nothing");
        // A cut before the myth moves all of it: still as placed.
        video.cut(S, 2 * S);
        let mut moved = one();
        moved[0].at_us -= S;
        moved[0].answers[0].at_us -= S;
        let again = video.place(moved).unwrap();
        assert!(names(&again, 0).iter().all(|(_, kept)| *kept), "{again:#?}");
    }

    /// A cut the user makes in the editor places the parts again, in the cut's own undo step,
    /// as an agent's cut does (dogfood, 2 Jan: only tool calls did). Here the build-up loses
    /// part of its time and gets it back before the verdict.
    #[test]
    fn a_cut_in_the_editor_places_the_parts_again() {
        let Some(video) = Video::new(false) else {
            return;
        };
        video.place(one()).unwrap();
        let placed = video.document();
        video.cut(12 * S + S / 2, 13 * S + S / 2);
        let label = {
            let opened = video.state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            reader.history().undo_label().map(str::to_string)
        };
        assert!(
            label
                .as_deref()
                .is_some_and(|l| l.ends_with("and the parts placed again")),
            "{label:?}"
        );
        let list = crate::stale::parts_now(&video.document());
        let again = video.place(list).unwrap();
        assert!(names(&again, 0).iter().all(|(_, kept)| *kept), "{again:#?}");
        // One undo takes the cut and the parts placed again back together.
        let (handle, revision) = video.now();
        commands::project_undo_impl(&video.state, handle, revision, None).unwrap();
        let back = video.document();
        assert_eq!(back.sequence, placed.sequence);
        assert_eq!(back.parts, placed.parts);
    }

    /// A filler said under the myth's card is cut: the card the app placed steps aside for the
    /// cut and comes back where its words are (dogfood, 2 Jan: "a cut never goes through a
    /// graphic" left it playing). A card changed by hand still stops the cut.
    #[test]
    fn a_cut_under_a_placed_card_goes_through_and_the_card_comes_back() {
        let Some(video) = Video::new(false) else {
            return;
        };
        video.place(one()).unwrap();
        let before = video.document();
        let graphics = video.graphics();
        let (_, card) = before.sequence.clip(&video.id(0, Piece::Card)).unwrap();
        let (from, to) = (card.start_us + S, card.start_us + S + S / 2);
        video.cut(from, to);
        let after = video.document();
        assert_eq!(
            after.duration_us(),
            before.duration_us() - S / 2,
            "the whole cut went"
        );
        let card = after.parts[0]
            .placed
            .iter()
            .find(|p| p.piece == Piece::Card)
            .expect("the card is placed again");
        assert!(after.sequence.clip(&card.id).is_some());
        assert!(after.parts[0].placed.iter().all(|p| !p.lifted));
        assert_eq!(video.graphics(), graphics, "the card it replaced is gone");
        // Nothing is left to place again: the list is as placed.
        let again = video.place(crate::stale::parts_now(&after)).unwrap();
        assert!(names(&again, 0).iter().all(|(_, kept)| *kept), "{again:#?}");
        // One undo brings the card and the words back.
        let (handle, revision) = video.now();
        commands::project_undo_impl(&video.state, handle, revision, None).unwrap();
        let back = video.document();
        assert_eq!(back.sequence, before.sequence);
        assert_eq!(back.parts, before.parts);

        // Shortened by hand, the card is the user's: the cut stops at it.
        let id = video.id(0, Piece::Card);
        let (_, card) = back.sequence.clip(&id).unwrap();
        let end = card.end_us() - S / 2;
        video.edit(SequenceEdit::TrimClip {
            clip_id: id.clone(),
            edge: crate::sequence::edit::Edge::End,
            to_us: end,
            ripple: Some(false),
        });
        let trimmed = video.document();
        let (handle, revision) = video.now();
        let refused = commands::project_ripple_cuts_impl(
            &video.state,
            handle,
            revision,
            vec![commands::EditCut {
                start_us: from,
                end_us: to,
            }],
        );
        assert!(refused.is_err(), "{refused:?}");
        let now = video.document();
        assert_eq!(now.sequence.clip(&id).unwrap().1.end_us(), end);
        assert_eq!(now.duration_us(), trimmed.duration_us());
    }

    /// A cut shorter than a frame under the card still brings the card back: the card steps
    /// aside for any cut, so it is placed again even when the video hardly got shorter.
    #[test]
    fn a_tiny_cut_under_a_placed_card_still_brings_the_card_back() {
        let Some(video) = Video::new(false) else {
            return;
        };
        video.place(one()).unwrap();
        let before = video.document();
        let (_, card) = before.sequence.clip(&video.id(0, Piece::Card)).unwrap();
        let from = card.start_us + S;
        video.cut(from, from + 20_000);
        let after = video.document();
        let card = after.parts[0]
            .placed
            .iter()
            .find(|p| p.piece == Piece::Card)
            .expect("the card is still listed");
        assert!(!card.lifted, "{card:?}");
        assert!(after.sequence.clip(&card.id).is_some(), "the card is back");
    }

    #[test]
    fn a_corrected_list_replaces_what_it_placed_and_nothing_else() {
        let Some(video) = Video::new(false) else {
            return;
        };
        let (handle, revision) = video.now();
        let (_, mine) = commands::graphics::project_graphics_add_impl(
            &video.state,
            handle,
            revision,
            vec![commands::graphics::VideoGraphic {
                from: GraphicFrom::Template {
                    template: "sticker".into(),
                },
                at_us: 12 * S,
                length_us: None,
                name: None,
                variables: Map::new(),
                html: None,
            }],
        )
        .unwrap();
        let mine = mine[0].clip_id.clone();
        video.place(one()).unwrap();
        let opener = video.id(0, Piece::Opener);
        let graphics = video.graphics();
        // Another title and the other answer: the opener is right as it is.
        let mut fixed = one();
        fixed[0].title = "Υπάρχει δράκος στη λίμνη".into();
        fixed[0].answers[0].is_true = true;
        let placed = video.place(fixed).unwrap();
        let pieces = names(&placed, 0);
        assert!(pieces.contains(&("opener", true)), "{pieces:?}");
        assert!(pieces.contains(&("card", false)), "{pieces:?}");
        assert!(pieces.contains(&("verdict confirmed", false)), "{pieces:?}");
        assert_eq!(video.id(0, Piece::Opener), opener);
        assert_eq!(video.graphics(), graphics, "the old ones are gone");
        let document = video.document();
        assert_eq!(document.chapters.len(), 1);
        assert!(document.chapters[0].title.contains("δράκος"));
        assert_eq!(document.effects.len(), 1);
        assert!(
            document.sequence.clip(&mine).is_some(),
            "the user's sticker"
        );
        // The list emptied takes away only its own.
        let sounds = |d: &EditDocument| d.sequence.audio_tracks().flat_map(|t| &t.clips).count();
        let placed = video.place(Vec::new()).unwrap();
        assert!(placed.parts.is_empty());
        let document = video.document();
        assert!(document.sequence.clip(&mine).is_some());
        assert!(document.chapters.is_empty() && document.effects.is_empty());
        assert_eq!(video.graphics(), 1);
        assert_eq!(
            sounds(&document),
            1 + 2,
            "the sticker's and the recording's two cuts"
        );
    }

    #[test]
    fn what_was_changed_by_hand_stays_and_what_was_taken_out_stays_out() {
        let Some(video) = Video::new(false) else {
            return;
        };
        video.place(one()).unwrap();
        let (opener, verdict) = (video.id(0, Piece::Opener), video.id(0, Piece::Verdict));
        video.edit(SequenceEdit::Delete {
            clip_ids: vec![opener.clone()],
            ripple: Some(false),
        });
        video.edit(SequenceEdit::MoveClips {
            clip_ids: vec![verdict.clone()],
            delta_us: 700_000,
            track_id: None,
            anchor_id: None,
        });
        let mut fixed = one();
        fixed[0].title = "Άλλος τίτλος".into();
        let placed = video.place(fixed.clone()).unwrap();
        let notes = placed.parts[0].notes.join("\n");
        assert!(
            notes.contains("opener: taken out by hand before"),
            "{notes}"
        );
        assert!(
            notes.contains("verdict busted: left as it was changed"),
            "{notes}"
        );
        let document = video.document();
        assert!(document.sequence.clip(&opener).is_none());
        assert_eq!(
            document.sequence.clip(&verdict).unwrap().1.start_us,
            15_700_000
        );
        // The other answer: theirs still stays, and it is said that it no longer fits.
        fixed[0].answers[0].is_true = true;
        let placed = video.place(fixed).unwrap();
        let notes = placed.parts[0].notes.join("\n");
        assert!(
            notes.contains("the list now asks for another one"),
            "{notes}"
        );
        assert!(video.document().sequence.clip(&verdict).is_some());
        // Out of the list: what they changed stays on the timeline, and is named.
        let placed = video.place(Vec::new()).unwrap();
        assert!(
            placed.notes.iter().any(|n| n.contains("The verdict of")),
            "{:?}",
            placed.notes
        );
        assert!(video.document().sequence.clip(&verdict).is_some());
    }

    #[test]
    fn missions_get_nothing_and_it_is_said() {
        let Some(video) = Video::new(false) else {
            return;
        };
        let mission = PartInput {
            kind: PartKind::Mission,
            ..myth("The heist", 2 * S, None)
        };
        let before = video.document();
        let error = video.place(vec![mission.clone()]).unwrap_err();
        assert!(error.contains("gives nothing for missions"), "{error}");
        assert_eq!(video.document(), before);
        let mut both = one();
        both.push(mission);
        let placed = video.place(both).unwrap();
        assert!(placed.notes[0].contains("missions"), "{:?}", placed.notes);
        assert!(placed.parts[0].pieces.is_empty() && !placed.parts[1].pieces.is_empty());
    }

    #[test]
    fn a_failed_list_leaves_no_files_and_a_busy_one_says_so() {
        let Some(video) = Video::new(false) else {
            return;
        };
        let folders = || {
            std::fs::read_dir(video.folder.join("graphics"))
                .map(|d| d.count())
                .unwrap_or(0)
        };
        let (handle, revision) = video.now();
        let stale = project_parts_place_impl(&video.state, handle, revision - 1, one());
        assert!(stale.is_err());
        assert_eq!(folders(), 0);
        // At the preset's pace nothing is said; over it, the answer says nothing was left out.
        assert_eq!(pace_note(10, 60 * S, 10.0), None);
        assert_eq!(
            pace_note(10, 20 * S, 10.0),
            None,
            "under a minute counts as one"
        );
        let over = pace_note(22, 120 * S, 10.0).unwrap();
        assert!(
            over.contains("11.0 graphics a minute") && over.contains("Nothing was left out for it"),
            "{over}"
        );
    }

    #[test]
    fn a_chapter_or_graphic_already_there_is_not_doubled() {
        let Some(video) = Video::new(false) else {
            return;
        };
        let (handle, revision) = video.now();
        let media = Anchor::at(&video.document(), 5_200_000).unwrap();
        commands::project_chapters_set_impl(
            &video.state,
            handle,
            revision,
            vec![crate::chapters::Chapter {
                id: "mine".into(),
                source_us: media.source_us,
                title: "Mine".into(),
                media: Some(media.media),
                edited_us: None,
            }],
        )
        .unwrap();
        let placed = video.place(one()).unwrap();
        assert!(
            placed.parts[0]
                .notes
                .iter()
                .any(|n| n.starts_with("no chapter:")),
            "{:?}",
            placed.parts[0].notes
        );
        assert_eq!(video.document().chapters.len(), 1);
    }

    /// The look of a myth placed by the list, in 16:9 and 9:16, with the camera on. Needs a
    /// renderer: `AEROEDITS_GRAPHICS_RUNTIME=<dir> AEROEDITS_SMOKE_DIR=<out> cargo test --lib
    /// parts_frames_real -- --ignored --nocapture`, then look at the MP4s.
    #[test]
    #[ignore]
    fn parts_frames_real() {
        for tall in [false, true] {
            let video = Video::new(true).expect("FFmpeg");
            let _ = &video.dir;
            if tall {
                let (handle, revision) = video.now();
                let mut layout = video.document().layout;
                layout.aspect_ratio = "9:16".into();
                commands::project_layout_update_impl(&video.state, handle, revision, layout, None)
                    .unwrap();
            }
            let began = std::time::Instant::now();
            let placed = video.place(one()).unwrap();
            eprintln!("placed in {:.1?}", began.elapsed());
            for piece in &placed.parts[0].pieces {
                eprintln!(
                    "{} {:.2} {:?}",
                    piece.name,
                    piece.at_us as f64 / 1e6,
                    piece.sound
                );
            }
            eprintln!("{:?} {:?}", placed.parts[0].notes, placed.notes);
            let folder = video.folder.clone();
            drop(video.state);
            let name = if tall { "parts-9x16" } else { "parts-16x9" };
            crate::smoke::export(&folder, video.dir.path(), name);
        }
    }
}
