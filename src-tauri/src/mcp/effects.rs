//! `effects`: screen effects (FX-2): blur or hide what must not be seen, a spotlight, a
//! magnifier, dimming or blurring behind a graphic, a graphic behind the person, and snap
//! zooms, shakes and flashes of the whole frame (HYP-2), freeze frames, music drops and voice
//! effects on a word (HYP-6). Boxes are given as seen in a rendered frame, and
//! stay on what the recording shows there through zooms, crops, layouts and cuts.
use super::actions::{applied, opened, plural};
use super::tools::{clock, params, schema, text, with_reader, Ctx, Output, ToolDef};
use crate::commands::effects as commands;
use crate::effects::{Area, EffectKind, Hype, ScreenEffect, DROP_HIT};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

/// A box drawn without an end lasts this long.
const DEFAULT_LENGTH_US: u64 = 5_000_000;

pub static TOOLS: [ToolDef; 1] = [ToolDef {
    name: "effects",
    description: "Blur or hide (solid block, safest) what must not be seen: API keys, \
        tokens, emails, balances. Spotlight and magnify only when asked; dim, blur_behind or \
        behind_person (person in front) on a graphic clip (`graphic`). add: `kind`, `box` (0..1 of the frame as frame_render shows it at \
        `atUs`/`atWord`) until `untilUs` (default +5 s); it stays on what the recording shows \
        there. snap_zoom (`box` middle or `face`; amount 1.1-1.6, `frames` 0-3, `easeOut`), \
        shake (amount 0.1-1, `decay` 0-1), flash (`color`), tint (`color` builds to the \
        end, 2 s, red), cam_punch (camera punches in, amount 1.05-1.6), backdrop_flash (the \
        person's background blinks then holds `color`, green): the whole frame under captions, \
        0.8/0.5/0.25 s by default. freeze (1.5 s; `box` spotlights, `arrow` at it in `color`, `amount` 0 no dim), music_drop (1 s, back \
        with a hit), marker (sweeps `color`, yellow, over the words read in `box`, one line each), \
        verdict (picture and caption words turn green at once, `color` for red), fail_face (the \
        face alone, black and white, slow push in), clear_in (a long explainer opens blurred, \
        then clears), on a word (`atWord`): bleep, pitch_up (1.2-2x), echo (0.2-0.7). Also list, \
        move (`id`, new `box` at `atUs`), end (`id` at `atUs`), remove (`id`).",
    schema: schema::<EffectsArgs>,
    read_only: false,
    run: effects,
}];

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Op {
    #[default]
    List,
    Add,
    Move,
    End,
    Remove,
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Blur,
    Hide,
    Spotlight,
    Magnify,
    Dim,
    BlurBehind,
    BehindPerson,
    SnapZoom,
    Shake,
    Flash,
    Freeze,
    MusicDrop,
    Bleep,
    PitchUp,
    Echo,
    Tint,
    CamPunch,
    BackdropFlash,
    Marker,
    Verdict,
    FailFace,
    ClearIn,
}

impl From<Kind> for EffectKind {
    fn from(kind: Kind) -> Self {
        match kind {
            Kind::Blur => Self::Blur,
            Kind::Hide => Self::Hide,
            Kind::Spotlight => Self::Spotlight,
            Kind::Magnify => Self::Magnify,
            Kind::Dim => Self::Dim,
            Kind::BlurBehind => Self::BlurBehind,
            Kind::BehindPerson => Self::BehindPerson,
            Kind::SnapZoom => Self::SnapZoom,
            Kind::Shake => Self::Shake,
            Kind::Flash => Self::Flash,
            Kind::Freeze => Self::Freeze,
            Kind::MusicDrop => Self::MusicDrop,
            Kind::Bleep => Self::Bleep,
            Kind::PitchUp => Self::PitchUp,
            Kind::Echo => Self::Echo,
            Kind::Tint => Self::Tint,
            Kind::CamPunch => Self::CamPunch,
            Kind::BackdropFlash => Self::BackdropFlash,
            Kind::Marker => Self::Marker,
            Kind::Verdict => Self::Verdict,
            Kind::FailFace => Self::FailFace,
            Kind::ClearIn => Self::ClearIn,
        }
    }
}

#[derive(Clone, Copy, Deserialize, JsonSchema)]
pub struct Frame {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct EffectsArgs {
    #[serde(default)]
    pub op: Op,
    #[serde(default)]
    pub kind: Option<Kind>,
    #[serde(default, rename = "box")]
    pub area: Option<Frame>,
    #[serde(default)]
    pub at_us: Option<u64>,
    #[serde(default)]
    pub at_word: Option<String>,
    #[serde(default)]
    pub until_us: Option<u64>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub graphic: Option<String>,
    /// Spotlight, dim, freeze: 0.1-0.95 dark; magnify: 1.5-4x; blur, blur_behind: 0-1 coarse.
    #[serde(default)]
    pub amount: Option<f32>,
    #[serde(default)]
    pub face: bool,
    #[serde(default)]
    pub frames: Option<u8>,
    #[serde(default)]
    pub ease_out: bool,
    #[serde(default)]
    pub decay: Option<f32>,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub arrow: bool,
}

impl EffectsArgs {
    /// A snap zoom's, shake's, flash's or freeze's own settings, if any were given.
    fn hype(&self) -> Option<Hype> {
        let hype = Hype {
            face: self.face,
            frames: self.frames,
            ease_out: self.ease_out,
            decay: self.decay,
            color: self.color.clone(),
            arrow: self.arrow,
        };
        (hype != Hype::default()).then_some(hype)
    }

    /// Refuses what a `kind` would leave out without a word (FX-7).
    fn fits(&self, kind: EffectKind) -> Result<(), String> {
        use EffectKind as K;
        let boxed = !(kind.behind_graphic()
            || kind.sound()
            || matches!(
                kind,
                K::Shake
                    | K::Flash
                    | K::Tint
                    | K::CamPunch
                    | K::BackdropFlash
                    | K::Verdict
                    | K::FailFace
                    | K::ClearIn
            ));
        let snap = kind == K::SnapZoom;
        let coloured = matches!(
            kind,
            K::Flash | K::Tint | K::BackdropFlash | K::Marker | K::Verdict
        ) || (kind == K::Freeze && self.arrow);
        let given = [
            ("box", self.area.is_some(), boxed),
            ("graphic", self.graphic.is_some(), kind.behind_graphic()),
            (
                "amount",
                self.amount.is_some(),
                !matches!(kind, K::Hide | K::BehindPerson | K::MusicDrop | K::Bleep),
            ),
            ("face", self.face, snap),
            ("frames", self.frames.is_some(), snap),
            ("easeOut", self.ease_out, snap),
            ("decay", self.decay.is_some(), kind == K::Shake),
            ("color", self.color.is_some(), coloured),
            ("arrow", self.arrow, kind == K::Freeze),
        ];
        let unused: Vec<&str> = given
            .iter()
            .filter(|(_, given, used)| *given && !used)
            .map(|(name, _, _)| *name)
            .collect();
        if !unused.is_empty() {
            return Err(format!(
                "A {} does not use `{}`: leave it out",
                kind.label(),
                unused.join("`, `")
            ));
        }
        if self.arrow && self.area.is_none() {
            return Err("`arrow` points at a `box`: give one".into());
        }
        Ok(())
    }
}

fn effects(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: EffectsArgs = params(args)?;
    // Where it starts and, from a word, where that word ends.
    let span = |args: &EffectsArgs| -> Result<Option<(u64, Option<u64>)>, String> {
        Ok(match (args.at_us, &args.at_word) {
            (Some(at), _) => Some((at, None)),
            (None, Some(word)) => {
                let (a, b) = super::actions::word_edited_span(ctx, None, word)?;
                Some((a, Some(b)))
            }
            (None, None) => None,
        })
    };
    let at = |args: &EffectsArgs| Ok::<_, String>(span(args)?.map(|(a, _)| a));
    match args.op {
        Op::List => {
            let lines = with_reader(ctx.state, |reader| {
                let document = reader.document();
                let mut lines = vec![format!("{}:", plural(document.effects.len(), "effect"))];
                lines.extend(document.effects.iter().map(|e| {
                    let when = match crate::effects::edited_span(document, e) {
                        Some((a, b)) => format!("{}-{}", clock(a), clock(b)),
                        None => "not in the edit".into(),
                    };
                    let a = e.area;
                    match &e.graphic {
                        Some(g) => format!("{} {} {g} {:.2}", e.id, e.kind.label(), e.amount()),
                        None => format!(
                            "{} {} {when} area {:.3},{:.3} {:.3}x{:.3} of {} {:.2}",
                            e.id,
                            e.kind.label(),
                            a.x,
                            a.y,
                            a.w,
                            a.h,
                            e.asset.as_deref().unwrap_or("?"),
                            e.amount()
                        ),
                    }
                }));
                Ok(lines)
            })?;
            text(lines.join("\n"))
        }
        Op::Add => {
            let kind: EffectKind = args.kind.ok_or("Give `kind`")?.into();
            args.fits(kind)?;
            let before = opened(ctx)?;
            // The preset's freeze frames are kept here (AUTO-4).
            if kind == EffectKind::Freeze
                && with_reader(
                    ctx.state,
                    |r| Ok(crate::limits::of(r.document()).no_freezes),
                )?
            {
                return Err(
                    "Not placed: the preset has no freeze frames. To point at a thing, an \
                     `arrow` graphic over the moving picture; or the user turns freeze frames on \
                     in Settings, Presets."
                        .into(),
                );
            }
            if kind.behind_graphic() {
                let graphic = args
                    .graphic
                    .clone()
                    .ok_or_else(|| format!("A {} needs `graphic` (clip id)", kind.label()))?;
                let mut all = with_reader(ctx.state, |r| Ok(r.document().effects.clone()))?;
                all.retain(|e| !(e.kind == kind && e.graphic.as_deref() == Some(graphic.as_str())));
                all.push(ScreenEffect {
                    id: String::new(),
                    kind,
                    asset: None,
                    start_us: 0,
                    end_us: 0,
                    area: Area {
                        x: 0.0,
                        y: 0.0,
                        w: 1.0,
                        h: 1.0,
                    },
                    amount: args.amount,
                    graphic: Some(graphic.clone()),
                    hype: None,
                });
                commands::project_effects_set_impl(
                    ctx.state,
                    before.handle.clone(),
                    before.revision,
                    all,
                )?;
                let line = match kind {
                    EffectKind::Dim => format!("The canvas dims behind {graphic} while it plays."),
                    _ => format!("The video blurs behind {graphic} while it plays."),
                };
                return text(applied(ctx, "effects", &before, vec![line])?);
            }
            let (at, word_end) = span(&args)?.ok_or("Give `atUs` or `atWord`")?;
            let boxless = match kind {
                EffectKind::Shake
                | EffectKind::Flash
                | EffectKind::Freeze
                | EffectKind::Tint
                | EffectKind::CamPunch
                | EffectKind::BackdropFlash
                | EffectKind::Verdict
                | EffectKind::FailFace
                | EffectKind::ClearIn => true,
                _ if kind.sound() => true,
                EffectKind::SnapZoom => args.face,
                _ => false,
            };
            let area = args
                .area
                .map(|b| Area {
                    x: b.x,
                    y: b.y,
                    w: b.w,
                    h: b.h,
                })
                .or(boxless.then_some(Area {
                    x: 0.0,
                    y: 0.0,
                    w: 1.0,
                    h: 1.0,
                }))
                .ok_or(match kind {
                    EffectKind::SnapZoom => "Give `box` (the zoom's point is its middle) or `face`",
                    _ => "Give `box` (x, y, w, h from 0 to 1)",
                })?;
            let length = match kind {
                EffectKind::SnapZoom => 800_000,
                EffectKind::Shake => 500_000,
                EffectKind::Flash => 250_000,
                EffectKind::Tint => 2_000_000,
                EffectKind::CamPunch => 600_000,
                EffectKind::BackdropFlash => 1_500_000,
                EffectKind::Verdict => 1_200_000,
                EffectKind::FailFace => 2_000_000,
                EffectKind::ClearIn => 2_000_000,
                EffectKind::Freeze => 1_500_000,
                EffectKind::MusicDrop => 1_000_000,
                _ if kind.sound() => 400_000,
                _ => DEFAULT_LENGTH_US,
            };
            let until = args
                .until_us
                .or(word_end.filter(|_| kind.sound()))
                .unwrap_or(at + length);
            if until <= at {
                return Err("`untilUs` must be after the start".into());
            }
            // The preset's zooms a minute are kept here (AUTO-4).
            if matches!(kind, EffectKind::SnapZoom | EffectKind::CamPunch) {
                let (limit, taken) = with_reader(ctx.state, |r| {
                    Ok((
                        crate::limits::of(r.document()).zooms_per_minute,
                        crate::limits::zooms(r.document()),
                    ))
                })?;
                if let Some(limit) = limit {
                    if !crate::limits::room_in_a_minute(&taken, at, limit) {
                        return Err(crate::limits::refusal(
                            kind.label(),
                            at,
                            &format!("{limit} snap zooms and camera punches a minute"),
                        ));
                    }
                }
            }
            // A music drop and its hit are one undo step.
            let lines = crate::project::history::as_one_step(|| {
                let added = commands::project_effect_add_with_impl(
                    ctx.state,
                    before.handle.clone(),
                    before.revision,
                    kind,
                    at,
                    until - at,
                    area,
                    args.amount,
                    args.hype(),
                )?;
                let effect = &added.effect;
                let mut lines = vec![format!(
                    "Added {} {}, {}-{} on what the recording shows there.",
                    effect.kind.label(),
                    effect.id,
                    clock(at),
                    clock(until)
                )];
                // The music comes back in with a hit: a sound clip of its own.
                if kind == EffectKind::MusicDrop {
                    let document = with_reader(ctx.state, |r| Ok(r.document().clone()))?;
                    let back =
                        crate::effects::edited_span(&document, effect).map_or(until, |(_, b)| b);
                    let placed = crate::commands::sounds::project_sound_place_impl(
                        ctx.state,
                        before.handle.clone(),
                        added.project.revision,
                        DROP_HIT.into(),
                        back,
                        None,
                    )?;
                    lines.push(format!(
                        "The music comes back with {DROP_HIT} at {} (clip {}).",
                        clock(back),
                        placed.clip_id
                    ));
                }
                Ok::<_, String>(lines)
            })?;
            text(applied(ctx, "effects", &before, lines)?)
        }
        Op::Move => {
            let id = args.id.clone().ok_or("Give the effect's `id`")?;
            let at = at(&args)?.ok_or("Give `atUs` or `atWord`")?;
            let area = args
                .area
                .map(|b| Area {
                    x: b.x,
                    y: b.y,
                    w: b.w,
                    h: b.h,
                })
                .ok_or("Give the new `box` (x, y, w, h from 0 to 1)")?;
            let before = opened(ctx)?;
            commands::project_effect_move_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                id.clone(),
                at,
                area,
            )?;
            text(applied(
                ctx,
                "effects",
                &before,
                vec![format!("Moved {id}.")],
            )?)
        }
        Op::End => {
            let id = args.id.clone().ok_or("Give the effect's `id`")?;
            let at = at(&args)?.ok_or("Give `atUs` or `atWord`")?;
            let before = opened(ctx)?;
            commands::project_effect_end_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                id.clone(),
                at,
            )?;
            text(applied(
                ctx,
                "effects",
                &before,
                vec![format!("{id} ends at {}.", clock(at))],
            )?)
        }
        Op::Remove => {
            let id = args.id.ok_or("Give the effect's `id`")?;
            let before = opened(ctx)?;
            let mut all = with_reader(ctx.state, |r| Ok(r.document().effects.clone()))?;
            let count = all.len();
            all.retain(|e| e.id != id);
            if all.len() == count {
                return Err(format!("No effect {id}"));
            }
            commands::project_effects_set_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                all,
            )?;
            text(applied(
                ctx,
                "effects",
                &before,
                vec![format!("Removed {id}.")],
            )?)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_argument_a_kind_does_not_use_is_refused() {
        let args = |v: Value| -> EffectsArgs { serde_json::from_value(v).unwrap() };
        let area = serde_json::json!({ "x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2 });
        let red = args(
            serde_json::json!({ "box": area, "arrow": true, "color": "#FF0000", "amount": 0 }),
        );
        assert!(red.fits(EffectKind::Freeze).is_ok());
        let plain = args(serde_json::json!({ "box": area, "color": "#FF0000" }));
        assert!(plain
            .fits(EffectKind::Freeze)
            .unwrap_err()
            .contains("`color`"));
        assert!(plain.fits(EffectKind::Tint).unwrap_err().contains("`box`"));
        let aimless = args(serde_json::json!({ "arrow": true }));
        assert!(aimless
            .fits(EffectKind::Freeze)
            .unwrap_err()
            .contains("`box`"));
        assert!(args(serde_json::json!({})).fits(EffectKind::Shake).is_ok());
    }

    /// George, 23 Dec: no frozen pictures in a GTA 6 video, from the agent either.
    #[test]
    fn a_gta6_project_refuses_a_freeze_frame() {
        use super::super::tools::{call, find as tool, Ctx};
        let dir = tempfile::tempdir().unwrap();
        let (host, _key) = super::super::tests_support::lesson(dir.path());
        let mut ctx = Ctx::new(&host, "test", true);
        let freeze = serde_json::json!({ "op": "add", "kind": "freeze", "atUs": 500_000 });
        let tutorial = call(tool("effects").unwrap(), &mut ctx, freeze.clone()).unwrap_err();
        assert!(!tutorial.contains("no freeze frames"), "{tutorial}");
        let (handle, revision) = {
            let opened = host.state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.document().revision,
            )
        };
        crate::commands::preset::project_preset_set_impl(
            &host.state,
            handle,
            revision,
            crate::preset::GTA6.into(),
            crate::commands::preset::PresetTarget::Video,
        )
        .unwrap();
        let refused = call(tool("effects").unwrap(), &mut ctx, freeze).unwrap_err();
        assert!(refused.contains("no freeze frames"), "{refused}");
    }
}
