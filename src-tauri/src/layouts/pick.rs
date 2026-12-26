//! Picking layout sections from what the recording knows, without a model:
//!
//! - **rest:** camera only while the speaker talks and the mouse rests (what webcam focus was);
//! - **busy:** screen only while clicks, scrolls and typing come thick and fast;
//! - **hook:** camera only for the opening line (a short's).
//!
//! **Paced** (LAY-3) bounds what the rules give: each shot is held a bounded time (screen 2–8 s,
//! camera 2–5 s), a long rest goes on as a punch-in on the camera (1.5–4 s), and only a few
//! shots start in any minute (the opening line first, then busy screen, then rests).
//!
//! With `reactions` or `rotate` the video is picked from what is said instead
//! ([`super::spoken`]), for gameplay.
//!
//! The screen wins where both want the frame. Picked sections are anchored in the recording's
//! time and replace the earlier picks; sections made by hand stay
//! ([`super::LayoutTrack::replace_auto`]).
use super::{merge, subtract, CameraOnly, Layout, LayoutSection, ScreenOnly};
use crate::telemetry::{CanonicalKind, TelemetryStream};
use crate::timeline::TimelineMapper;
use serde::{Deserialize, Serialize};

/// Longest mouse rest the rest rule can wait for.
pub const MAX_IDLE_MS: u32 = 60_000;
/// Cursor travel, as a fraction of the screen diagonal, that counts as activity. Smaller moves
/// are hand tremor or a resting mouse being resampled.
const CURSOR_MOVE_EPSILON: f64 = 0.006;
/// Extra time the screen is back before a click, on top of the move.
const ACTIVITY_LEAD_US: u64 = 150_000;
/// The opening line of a short shows the speaker this long, before the screen takes over.
const HOOK_US: u64 = 2_500_000;
/// Activity closer than this belongs to one busy stretch of the screen.
const BUSY_GAP_US: u64 = 1_500_000;
/// A busy stretch needs this many clicks or scrolls over at least this long.
const BUSY_EVENTS: usize = 4;
const BUSY_MIN_US: u64 = 2_500_000;
/// Typing counts as one action per this much of it.
const TYPING_STEP_US: u64 = 1_000_000;
/// The screen shows a little before the first click and stays a little after the last.
const BUSY_LEAD_US: u64 = 400_000;
const BUSY_TAIL_US: u64 = 1_000_000;
/// Picks of one kind this close together become one.
const MERGE_GAP_US: u64 = 1_500_000;
/// A camera and a screen pick this close together meet, with the base never shown between.
const MEET_GAP_US: u64 = 1_000_000;
/// Picks shorter than this flicker.
const MIN_PICK_US: u64 = 1_500_000;
/// Paced shots: how long each kind is held, at least and at most.
const PACED_SCREEN_US: (u64, u64) = (2_000_000, 8_000_000);
const PACED_CAMERA_US: (u64, u64) = (2_000_000, 5_000_000);
const PACED_PUNCH_IN_US: (u64, u64) = (1_500_000, 4_000_000);
/// How far a paced punch-in leans in (the built-in Punch-in's).
const PACED_PUNCH_IN: f32 = 1.4;
const MINUTE_US: u64 = 60_000_000;

fn default_speech_threshold_db() -> f32 {
    -38.0
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PickSettings {
    /// Camera only while the speaker talks and the mouse rests.
    pub rest: bool,
    /// Screen only while clicks, scrolls and typing come thick and fast.
    pub busy: bool,
    /// Camera only for the opening line.
    pub hook: bool,
    /// Mic level above which audio counts as speech.
    pub speech_threshold_db: f32,
    /// Pauses in speech shorter than this keep the camera.
    pub pause_tolerance_ms: u32,
    /// How long the mouse must rest after activity before the camera takes the frame.
    pub idle_ms: u32,
    /// The camera takes the frame only while the speaker talks.
    pub require_speech: bool,
    /// Shorter talking-while-idle stretches are left alone.
    pub min_rest_ms: u32,
    /// Cursor movement counts as screen activity, not only clicks and scrolls.
    pub cursor_moves_are_activity: bool,
    /// The camera's size while it takes the frame, percent of the canvas (40 to 100).
    pub rest_size_pct: f32,
    /// Bounded shots: screen 2-8 s, camera 2-5 s, a long rest goes on as a punch-in 1.5-4 s,
    /// and at most `shots_per_minute` start in any minute.
    pub paced: bool,
    /// With `paced`: picked shots that may start in any minute (1 to 10).
    pub shots_per_minute: u32,
    /// Screen only while the speaker is quiet: the camera shows only while they talk (GAM-4,
    /// gameplay). Reads speech even when `require_speech` is off.
    pub quiet: bool,
    /// With `quiet`: shorter quiet stretches keep the camera.
    pub quiet_min_ms: u32,
    /// The face full screen on reactions, the opening line, a like asked for and the goodbye,
    /// from what is said (the video only). With this or `rotate`, only `quiet` and
    /// `shots_per_minute` of the other rules count.
    pub reactions: bool,
    /// Side by side and a tall card, in turn, on longer explanations.
    pub rotate: bool,
}

impl Default for PickSettings {
    fn default() -> Self {
        Self {
            rest: true,
            busy: false,
            hook: false,
            speech_threshold_db: default_speech_threshold_db(),
            pause_tolerance_ms: 800,
            idle_ms: 30_000,
            require_speech: true,
            min_rest_ms: 2_500,
            cursor_moves_are_activity: true,
            rest_size_pct: 100.0,
            paced: false,
            shots_per_minute: 3,
            quiet: false,
            quiet_min_ms: 4_000,
            reactions: false,
            rotate: false,
        }
    }
}

impl PickSettings {
    /// A short moves faster: a shorter rest, the busy screen and the opening line.
    pub fn for_short() -> Self {
        Self {
            busy: true,
            hook: true,
            idle_ms: 8_000,
            min_rest_ms: 3_000,
            ..Self::default()
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.speech_threshold_db.is_finite()
            || !(-80.0..=-5.0).contains(&self.speech_threshold_db)
        {
            return Err("Speech threshold is out of range".into());
        }
        if !(100..=5_000).contains(&self.pause_tolerance_ms) {
            return Err("Pause tolerance is out of range".into());
        }
        if self.idle_ms > MAX_IDLE_MS {
            return Err("Idle time is out of range".into());
        }
        if !(500..=30_000).contains(&self.min_rest_ms) {
            return Err("Minimum rest length is out of range".into());
        }
        if !self.rest_size_pct.is_finite()
            || !(super::MIN_CAMERA_ONLY_PCT..=100.0).contains(&self.rest_size_pct)
        {
            return Err("The camera's size is 40 to 100 %".into());
        }
        if !(1..=10).contains(&self.shots_per_minute) {
            return Err("Shots a minute is 1 to 10".into());
        }
        if !(1_000..=60_000).contains(&self.quiet_min_ms) {
            return Err("Shortest quiet stretch is 1 to 60 s".into());
        }
        Ok(())
    }
}

/// What picking reads, all in the recording's time.
pub struct PickInput<'a> {
    /// The stretch to pick in.
    pub start_us: u64,
    pub end_us: u64,
    /// The asset the picks are anchored on.
    pub media: Option<String>,
    pub telemetry: &'a TelemetryStream,
    /// Speech: talk the camera may take the frame for. Pass the whole stretch when speech is
    /// not required.
    pub speech: &'a [(u64, u64)],
    /// How long a move takes, so the screen is back before a click.
    pub move_us: u64,
    /// Where the recording plays in the edit: a pick's length is what the cuts leave of it.
    /// `None`: nothing was cut.
    pub clock: Option<&'a TimelineMapper>,
}

/// How long source ranges show once the edit's cuts are taken out.
#[derive(Clone, Copy)]
struct Shown<'a>(Option<&'a TimelineMapper>);

impl Shown<'_> {
    fn len(&self, a: u64, b: u64) -> u64 {
        match self.0 {
            Some(clock) => clock
                .source_range_to_edited(a, b)
                .iter()
                .map(|(s, e)| e - s)
                .sum(),
            None => b.saturating_sub(a),
        }
    }

    /// The source moment, `b` at most, by which `max` of `a..b` has shown.
    fn end_after(&self, a: u64, b: u64, max: u64) -> u64 {
        if self.0.is_none() || self.len(a, b) <= max {
            return if self.0.is_none() { b.min(a + max) } else { b };
        }
        let (mut low, mut high) = (a, b);
        while high - low > 1_000 {
            let mid = low + (high - low) / 2;
            if self.len(a, mid) <= max {
                low = mid;
            } else {
                high = mid;
            }
        }
        low
    }

    /// When a shot over `a..b` starts, for counting shots a minute.
    fn start(&self, a: u64, b: u64) -> u64 {
        self.0
            .and_then(|clock| clock.source_range_to_edited(a, b).first().map(|r| r.0))
            .unwrap_or(a)
    }
}

/// Auto sections for `input` under `settings`.
pub fn pick(input: &PickInput, settings: &PickSettings) -> Vec<LayoutSection> {
    let (start, end) = (input.start_us, input.end_us);
    if end <= start {
        return Vec::new();
    }
    let clip = |(a, b): (u64, u64)| (a.max(start), b.min(end));
    // A stretch the cuts leave almost nothing of would flash by (LAY-7).
    let shown = Shown(input.clock);
    let long_enough = |&&(a, b): &&(u64, u64)| shown.len(a, b) >= MIN_PICK_US;
    let screen: Vec<(u64, u64)> = if settings.busy {
        busy_ranges(input.telemetry, start, end)
            .into_iter()
            .map(clip)
            .collect()
    } else {
        Vec::new()
    };
    let quiet: Vec<(u64, u64)> = if settings.quiet {
        quiet_ranges(input.speech, start, end, settings.quiet_min_ms)
    } else {
        Vec::new()
    };
    let mut camera: Vec<(u64, u64)> = Vec::new();
    if settings.rest {
        // Speech is read for the quiet rule too; the rest rule needs it only when required.
        let speech: Vec<(u64, u64)> = if settings.require_speech {
            input
                .speech
                .iter()
                .map(|&r| clip(r))
                .filter(|(a, b)| b > a)
                .collect()
        } else {
            vec![(start, end)]
        };
        camera.extend(rest_ranges(
            &speech,
            input.telemetry,
            settings,
            input.move_us,
        ));
    }
    if settings.hook {
        // The opening line, unless the screen is busy from the start.
        let hook_end = (start + HOOK_US).min(end);
        let busy_soon = screen.first().is_some_and(|s| s.0 < start + MIN_PICK_US);
        if !busy_soon {
            camera.push((
                start,
                screen.first().map_or(hook_end, |s| hook_end.min(s.0)),
            ));
        }
    }
    let screen = merge(screen, MERGE_GAP_US);
    let quiet = subtract(&quiet, &screen);
    let camera = subtract(
        &merge(camera, MERGE_GAP_US),
        &merge([screen.clone(), quiet.clone()].concat(), 0),
    );
    let camera_layout = Layout::CameraOnly(CameraOnly {
        size_pct: settings.rest_size_pct,
        ..CameraOnly::default()
    });
    let mut picked: Vec<(u64, u64, Layout, &str)> = Vec::new();
    for &(a, b) in screen.iter().filter(long_enough) {
        picked.push((a, b, Layout::ScreenOnly(ScreenOnly::default()), "busy"));
    }
    for &(a, b) in quiet.iter().filter(long_enough) {
        picked.push((a, b, Layout::ScreenOnly(ScreenOnly::default()), "quiet"));
    }
    for &(a, b) in camera.iter().filter(long_enough) {
        let rule = if settings.hook && a == start {
            "hook"
        } else {
            "rest"
        };
        picked.push((a, b, camera_layout.clone(), rule));
    }
    if settings.paced {
        picked = paced(picked, settings, start, shown);
    }
    picked.sort_by_key(|p| p.0);
    // A moment of the base between a camera and a screen pick would only flicker: they meet.
    for i in 1..picked.len() {
        let next_start = picked[i].0;
        let previous = &mut picked[i - 1];
        if next_start > previous.1 && next_start - previous.1 < MEET_GAP_US {
            previous.1 = next_start;
        }
    }
    picked
        .into_iter()
        .map(|(a, b, layout, rule)| LayoutSection {
            auto: true,
            rule: Some(rule.into()),
            ..LayoutSection::new(
                format!("auto-{}", a / 1000),
                input.media.clone(),
                a,
                b,
                Some(layout),
            )
        })
        .collect()
}

/// The stretches of `[start, end)` with no speech for at least `min_ms`: where the quiet rule
/// hides the camera.
pub fn quiet_ranges(speech: &[(u64, u64)], start: u64, end: u64, min_ms: u32) -> Vec<(u64, u64)> {
    let min_us = u64::from(min_ms) * 1_000;
    let talk: Vec<(u64, u64)> = speech
        .iter()
        .map(|&(a, b)| (a.max(start), b.min(end)))
        .filter(|(a, b)| b > a)
        .collect();
    subtract(&[(start, end)], &merge(talk, 0))
        .into_iter()
        .filter(|(a, b)| b - a >= min_us)
        .collect()
}

/// Auto sections for each of `pieces` (a gathered clip's, in play order; in the recording's
/// time), with `input` giving what [`pick`] reads for a piece. Only the first piece opens the
/// clip, so only it gets the hook.
pub fn pick_pieces<'a>(
    pieces: &[(u64, u64)],
    settings: &PickSettings,
    input: impl Fn(u64, u64) -> PickInput<'a>,
) -> Vec<LayoutSection> {
    let later = PickSettings {
        hook: false,
        ..settings.clone()
    };
    pieces
        .iter()
        .enumerate()
        .flat_map(|(i, &(start, end))| {
            pick(&input(start, end), if i == 0 { settings } else { &later })
        })
        .collect()
}

/// The least a paced shot shows once the sections made by hand took their time (LAY-7): less is
/// a flash between two of them.
const PACED_LEFT_US: u64 = 1_500_000;

/// Paced picks beside sections made by `hand`: what is left of each once theirs are taken out,
/// with short leftovers dropped, and few enough that any minute holds the wanted shots counting
/// those made by hand. A punch-in goes with the camera shot it follows.
pub fn beside_manual(
    picked: Vec<LayoutSection>,
    hand: &[LayoutSection],
    settings: &PickSettings,
    clock: Option<&TimelineMapper>,
) -> Vec<LayoutSection> {
    let shown = Shown(clock);
    let limit = settings.shots_per_minute.max(1) as usize;
    let mut kept: Vec<LayoutSection> = Vec::new();
    for shot in picked {
        let theirs: Vec<(u64, u64)> = hand
            .iter()
            .filter(|m| m.media == shot.media)
            .map(|m| (m.source_start_us, m.source_end_us))
            .collect();
        let mut starts: Vec<u64> = theirs.iter().map(|m| shown.start(m.0, m.1)).collect();
        starts.extend(
            kept.iter()
                .filter(|k| k.media == shot.media)
                .map(|k| shown.start(k.source_start_us, k.source_end_us)),
        );
        // The longest part left: two parts of one shot around a section are two flashes more.
        let Some((a, b)) = subtract(&[(shot.source_start_us, shot.source_end_us)], &theirs)
            .into_iter()
            .max_by_key(|&(a, b)| (shown.len(a, b), std::cmp::Reverse(a)))
        else {
            continue;
        };
        if shown.len(a, b) < PACED_LEFT_US {
            continue;
        }
        let follows = kept
            .last()
            .is_some_and(|k| k.media == shot.media && k.source_end_us == shot.source_start_us);
        if shot.rule.as_deref() == Some("punch-in") && !follows {
            continue;
        }
        // The busiest minute with this shot in it starts at one of the shots.
        let at = shown.start(a, b);
        starts.push(at);
        let crowded = starts.iter().any(|&w| {
            (w..w + MINUTE_US).contains(&at)
                && starts
                    .iter()
                    .filter(|&&x| (w..w + MINUTE_US).contains(&x))
                    .count()
                    > limit
        });
        if crowded {
            continue;
        }
        kept.push(LayoutSection {
            source_start_us: a,
            source_end_us: b,
            ..shot
        });
    }
    kept
}

/// One picked shot: where, what, and the rule that gave it.
type Shot<'a> = (u64, u64, Layout, &'a str);

/// The picks held to bounded shots and few a minute (see the module's note). A shot too short
/// for its kind is dropped; a punch-in goes only with the camera shot it follows.
fn paced<'a>(
    picked: Vec<Shot<'a>>,
    settings: &PickSettings,
    start: u64,
    shown: Shown<'_>,
) -> Vec<Shot<'a>> {
    let held = |(a, b): (u64, u64), (min, max): (u64, u64)| {
        let b = shown.end_after(a, b, max);
        // Found to the millisecond.
        (shown.len(a, b) + 1_000 >= min).then_some((a, b))
    };
    // Candidates by priority (0 first); a punch-in names the camera shot it follows.
    let mut candidates: Vec<(u8, Shot<'a>, Option<usize>)> = Vec::new();
    for (a, b, layout, rule) in picked {
        match (&layout, rule) {
            (Layout::ScreenOnly(_), _) => {
                if let Some((a, b)) = held((a, b), PACED_SCREEN_US) {
                    candidates.push((1, (a, b, layout, rule), None));
                }
            }
            (Layout::CameraOnly(camera), _) => {
                let Some((a, cut)) = held((a, b), PACED_CAMERA_US) else {
                    continue;
                };
                let hook = rule == "hook" && a == start;
                candidates.push((
                    if hook { 0 } else { 2 },
                    (a, cut, layout.clone(), rule),
                    None,
                ));
                if hook {
                    continue;
                }
                if let Some((p, q)) = held((cut, b), PACED_PUNCH_IN_US) {
                    let punch = Layout::CameraOnly(CameraOnly {
                        punch_in: PACED_PUNCH_IN,
                        ..camera.clone()
                    });
                    let parent = candidates.len() - 1;
                    candidates.push((3, (p, q, punch, "punch-in"), Some(parent)));
                }
            }
            _ => {}
        }
    }
    let limit = settings.shots_per_minute.max(1) as usize;
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by_key(|&i| (candidates[i].0, candidates[i].1 .0));
    let mut kept = vec![false; candidates.len()];
    let mut starts: Vec<u64> = Vec::new();
    for i in order {
        if candidates[i].2.is_some_and(|parent| !kept[parent]) {
            continue;
        }
        let t = shown.start(candidates[i].1 .0, candidates[i].1 .1);
        let mut with: Vec<u64> = starts.iter().copied().chain([t]).collect();
        with.sort_unstable();
        // The busiest minute starts at one of the shots.
        let fits = with.iter().all(|&w| {
            with.iter()
                .filter(|&&x| x >= w && x < w + MINUTE_US)
                .count()
                <= limit
        });
        if fits {
            kept[i] = true;
            starts = with;
        }
    }
    candidates
        .into_iter()
        .zip(kept)
        .filter_map(|((_, shot, _), keep)| keep.then_some(shot))
        .collect()
}

/// Speech is the audio that was read minus the silence found in it.
pub fn speech_ranges(covered: &[(u64, u64)], silent: &[(u64, u64)]) -> Vec<(u64, u64)> {
    subtract(&merge(covered.to_vec(), 0), silent)
}

/// Spoken words (start, end) as stretches of speech: words this close together are one.
pub fn speech_from_words(words: &[(u64, u64)]) -> Vec<(u64, u64)> {
    merge(words.to_vec(), 800_000)
}

/// Stretches inside `speech` where the screen is idle: no click, scroll, typing or (when it
/// counts) cursor move for `idle_ms`, ending `move_us` and a little more before the next.
pub fn rest_ranges(
    speech: &[(u64, u64)],
    telemetry: &TelemetryStream,
    settings: &PickSettings,
    move_us: u64,
) -> Vec<(u64, u64)> {
    let lead = move_us + ACTIVITY_LEAD_US;
    let idle = settings.idle_ms as u64 * 1_000;
    let mut busy = Vec::new();
    let mut last_move: Option<(f64, f64)> = None;
    for event in &telemetry.events {
        let t = event.t_us;
        let active = match &event.kind {
            CanonicalKind::Move {
                norm_x,
                norm_y,
                inside_source,
            } => {
                let moved = match last_move {
                    Some((x, y)) => (norm_x - x).hypot(norm_y - y) > CURSOR_MOVE_EPSILON,
                    None => false,
                };
                if moved || last_move.is_none() {
                    last_move = Some((*norm_x, *norm_y));
                }
                settings.cursor_moves_are_activity && moved && *inside_source
            }
            CanonicalKind::ButtonDown { .. }
            | CanonicalKind::ButtonUp { .. }
            | CanonicalKind::Click { .. }
            | CanonicalKind::Scroll { .. } => true,
            CanonicalKind::Cursor { .. } | CanonicalKind::Note => false,
            CanonicalKind::Gap {
                start_us, end_us, ..
            } => {
                // Nothing is known about the screen during a gap, so never leave it there.
                busy.push((start_us.saturating_sub(lead), end_us.saturating_add(idle)));
                false
            }
        };
        if active {
            busy.push((t.saturating_sub(lead), t.saturating_add(idle)));
        }
    }
    // Typing with the mouse at rest is still working on the screen.
    if let Some(keys) = &telemetry.keys {
        for (start, end) in keys.activity() {
            busy.push((start.saturating_sub(lead), end.saturating_add(idle)));
        }
    }
    let min = settings.min_rest_ms as u64 * 1_000;
    subtract(&merge(speech.to_vec(), 0), &busy)
        .into_iter()
        .filter(|(start, end)| end - start >= min)
        .take(super::MAX_SECTIONS)
        .collect()
}

/// Busy stretches of the screen within `[start, end)`: clicks, scrolls and typing close
/// together, a little before the first and after the last.
fn busy_ranges(telemetry: &TelemetryStream, start: u64, end: u64) -> Vec<(u64, u64)> {
    let mut activity: Vec<u64> = telemetry
        .events
        .iter()
        .filter(|e| {
            matches!(
                e.kind,
                CanonicalKind::ButtonDown { .. }
                    | CanonicalKind::Click { .. }
                    | CanonicalKind::Scroll { .. }
            )
        })
        .map(|e| e.t_us)
        // Typing counts like a stream of clicks: a moment each second it lasts, and each
        // shortcut.
        .chain(telemetry.keys.iter().flat_map(|keys| {
            keys.typing
                .iter()
                .flat_map(|run| {
                    (run.start_us..run.end_us)
                        .step_by(TYPING_STEP_US as usize)
                        .chain(std::iter::once(run.end_us))
                })
                .chain(keys.shortcuts.iter().map(|s| s.t_us))
                .collect::<Vec<_>>()
        }))
        .filter(|&t| t + BUSY_TAIL_US >= start && t <= end + BUSY_LEAD_US)
        .collect();
    activity.sort_unstable();
    let mut out = Vec::new();
    let mut first = 0;
    for i in 0..activity.len() {
        let last_of_run = i + 1 == activity.len() || activity[i + 1] - activity[i] > BUSY_GAP_US;
        if last_of_run {
            let (a, b) = (activity[first], activity[i]);
            if i + 1 - first >= BUSY_EVENTS && b - a >= BUSY_MIN_US {
                out.push((a.saturating_sub(BUSY_LEAD_US), b + BUSY_TAIL_US));
            }
            first = i + 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::CanonicalEvent;
    use std::collections::BTreeMap;

    const S: u64 = 1_000_000;
    const MS: u64 = 1_000;

    fn stream(events: Vec<(u64, CanonicalKind)>) -> TelemetryStream {
        TelemetryStream {
            events: events
                .into_iter()
                .enumerate()
                .map(|(seq, (t_us, kind))| CanonicalEvent {
                    version: 2,
                    seq: seq as u64,
                    t_us,
                    geometry_id: None,
                    kind,
                })
                .collect(),
            geometries: BTreeMap::new(),
            diagnostics: Vec::new(),
            keys: None,
        }
    }

    fn click(t_us: u64) -> (u64, CanonicalKind) {
        (
            t_us,
            CanonicalKind::ButtonDown {
                button: Some(0),
                norm_x: 0.5,
                norm_y: 0.5,
                inside_source: true,
            },
        )
    }

    fn mv(t_us: u64, x: f64) -> (u64, CanonicalKind) {
        (
            t_us,
            CanonicalKind::Move {
                norm_x: x,
                norm_y: 0.5,
                inside_source: true,
            },
        )
    }

    /// The rest rule with a five-second idle wait, so a few seconds of rest are enough.
    fn quick() -> PickSettings {
        PickSettings {
            idle_ms: 5_000,
            ..PickSettings::default()
        }
    }

    const MOVE: u64 = 350 * MS;

    #[test]
    fn speech_is_covered_audio_minus_silence() {
        let speech = speech_ranges(
            &[(0, 10 * S), (20 * S, 30 * S)],
            &[(2 * S, 4 * S), (8 * S, 22 * S)],
        );
        assert_eq!(speech, vec![(0, 2 * S), (4 * S, 8 * S), (22 * S, 30 * S)]);
    }

    #[test]
    fn clicks_carve_activity_out_of_speech_with_lead_and_idle() {
        let settings = quick();
        let ranges = rest_ranges(
            &[(0, 30 * S)],
            &stream(vec![click(10 * S)]),
            &settings,
            MOVE,
        );
        let lead = MOVE + ACTIVITY_LEAD_US;
        let idle = settings.idle_ms as u64 * 1_000;
        assert_eq!(ranges, vec![(0, 10 * S - lead), (10 * S + idle, 30 * S)]);
    }

    #[test]
    fn typing_with_a_resting_mouse_keeps_the_screen() {
        use crate::telemetry::keys::{KeyStream, TypingRun};
        let settings = quick();
        let mut typing = stream(vec![]);
        typing.keys = Some(KeyStream {
            typing: vec![TypingRun {
                start_us: 10 * S,
                end_us: 14 * S,
                keys: 30,
                caret_start: None,
                caret_end: None,
            }],
            ..Default::default()
        });
        let lead = MOVE + ACTIVITY_LEAD_US;
        let idle = settings.idle_ms as u64 * 1_000;
        assert_eq!(
            rest_ranges(&[(0, 30 * S)], &typing, &settings, MOVE),
            vec![(0, 10 * S - lead), (14 * S + idle, 30 * S)]
        );
    }

    #[test]
    fn short_stretches_silence_and_gaps_never_rest() {
        let settings = quick();
        let busy: Vec<_> = (0..10).map(|i| click(i * S)).collect();
        assert!(rest_ranges(&[(0, 10 * S)], &stream(busy), &settings, MOVE).is_empty());
        assert!(rest_ranges(&[], &stream(vec![]), &settings, MOVE).is_empty());
        let gap = stream(vec![(
            10 * S,
            CanonicalKind::Gap {
                reason: "lost".into(),
                start_us: 10 * S,
                end_us: 12 * S,
                dropped_events: 0,
            },
        )]);
        let ranges = rest_ranges(&[(0, 30 * S)], &gap, &settings, MOVE);
        assert_eq!(ranges.len(), 2);
        assert!(ranges.iter().all(|&(a, b)| b <= 10 * S || a >= 12 * S));
    }

    #[test]
    fn cursor_jitter_is_not_activity_but_real_moves_are() {
        let mut settings = quick();
        let jitter = stream(vec![mv(S, 0.5), mv(5 * S, 0.501), mv(9 * S, 0.5)]);
        assert_eq!(
            rest_ranges(&[(0, 20 * S)], &jitter, &settings, MOVE),
            vec![(0, 20 * S)]
        );
        let moving = stream(vec![mv(S, 0.2), mv(10 * S, 0.8)]);
        assert_eq!(
            rest_ranges(&[(0, 20 * S)], &moving, &settings, MOVE).len(),
            2
        );
        settings.cursor_moves_are_activity = false;
        assert_eq!(
            rest_ranges(&[(0, 20 * S)], &moving, &settings, MOVE),
            vec![(0, 20 * S)]
        );
    }

    #[test]
    fn a_short_shows_the_screen_while_busy_and_the_camera_while_talking() {
        // A 40 s short from 100 s: clicks every 0.5 s from 110 to 115 s, then nothing.
        let clicks: Vec<_> = (0..11).map(|i| click(110 * S + i * 500 * MS)).collect();
        let telemetry = stream(clicks);
        let words: Vec<(u64, u64)> = (0..80)
            .map(|i| (100 * S + i * 500 * MS, 100 * S + i * 500 * MS + 400 * MS))
            .collect();
        let speech = speech_from_words(&words);
        let picked = pick(
            &PickInput {
                start_us: 100 * S,
                end_us: 140 * S,
                media: None,
                telemetry: &telemetry,
                speech: &speech,
                move_us: 0,
                clock: None,
            },
            &PickSettings::for_short(),
        );
        let screen: Vec<&LayoutSection> = picked
            .iter()
            .filter(|s| matches!(s.layout, Some(Layout::ScreenOnly(_))))
            .collect();
        assert_eq!(screen.len(), 1, "{picked:?}");
        assert_eq!(screen[0].source_start_us, 110 * S - BUSY_LEAD_US);
        assert_eq!(screen[0].source_end_us, 115 * S + BUSY_TAIL_US);
        assert_eq!(screen[0].rule.as_deref(), Some("busy"));
        let camera: Vec<&LayoutSection> = picked
            .iter()
            .filter(|s| matches!(s.layout, Some(Layout::CameraOnly(_))))
            .collect();
        assert!(camera
            .iter()
            .any(|s| s.source_start_us == 100 * S && s.rule.as_deref() == Some("hook")));
        assert!(camera.iter().any(|s| s.source_start_us >= 116 * S));
        assert!(picked.iter().all(|s| s.auto));
        // Nothing overlaps.
        let mut track = super::super::LayoutTrack::default();
        track.replace_auto(picked);
        track.validate().unwrap();
    }

    #[test]
    fn a_gathered_clip_gets_the_hook_on_its_first_piece_only() {
        // Talk with no mouse in two pieces, the later one played first.
        let telemetry = stream(Vec::new());
        let speech = [(10 * S, 30 * S), (60 * S, 80 * S)];
        let picked = pick_pieces(
            &[(60 * S, 80 * S), (10 * S, 30 * S)],
            &PickSettings::for_short(),
            |start_us, end_us| PickInput {
                start_us,
                end_us,
                media: None,
                telemetry: &telemetry,
                speech: &speech,
                move_us: MOVE,
                clock: None,
            },
        );
        let hooks: Vec<u64> = picked
            .iter()
            .filter(|s| s.rule.as_deref() == Some("hook"))
            .map(|s| s.source_start_us)
            .collect();
        assert_eq!(hooks, vec![60 * S], "{picked:?}");
        assert!(
            picked.iter().any(|s| s.source_start_us == 10 * S),
            "{picked:?}"
        );
    }

    #[test]
    fn the_video_picks_only_the_rest_by_default() {
        let telemetry = stream(vec![click(S), click(30 * S)]);
        let settings = PickSettings {
            idle_ms: 10_000,
            ..PickSettings::default()
        };
        let picked = pick(
            &PickInput {
                start_us: 0,
                end_us: 60 * S,
                media: Some("rec".into()),
                telemetry: &telemetry,
                speech: &[(0, 60 * S)],
                move_us: MOVE,
                clock: None,
            },
            &settings,
        );
        let spans: Vec<(u64, u64)> = picked
            .iter()
            .map(|s| (s.source_start_us, s.source_end_us))
            .collect();
        let lead = MOVE + ACTIVITY_LEAD_US;
        assert_eq!(spans, vec![(11 * S, 30 * S - lead), (40 * S, 60 * S)]);
        assert!(picked.iter().all(|s| s.media.as_deref() == Some("rec")));
    }

    #[test]
    fn quiet_hides_the_camera_while_the_player_is_silent() {
        // Gameplay: input all the time, talk at 0-10 s, 12-20 s and 40-45 s.
        let telemetry = stream((0..60).map(|i| click(i * S)).collect());
        let settings = PickSettings {
            rest: false,
            quiet: true,
            require_speech: false,
            ..PickSettings::default()
        };
        let picked = pick(
            &PickInput {
                start_us: 0,
                end_us: 60 * S,
                media: Some("rec".into()),
                telemetry: &telemetry,
                speech: &[(0, 10 * S), (12 * S, 20 * S), (40 * S, 45 * S)],
                move_us: MOVE,
                clock: None,
            },
            &settings,
        );
        let spans: Vec<(u64, u64, &str)> = picked
            .iter()
            .map(|s| {
                (
                    s.source_start_us,
                    s.source_end_us,
                    s.rule.as_deref().unwrap_or(""),
                )
            })
            .collect();
        // The 2 s pause keeps the camera; long silences show the game alone.
        assert_eq!(
            spans,
            vec![(20 * S, 40 * S, "quiet"), (45 * S, 60 * S, "quiet")]
        );
        assert!(picked
            .iter()
            .all(|s| matches!(s.layout, Some(Layout::ScreenOnly(_)))));
        assert!(PickSettings {
            quiet_min_ms: 500,
            ..settings
        }
        .validate()
        .is_err());
    }

    #[test]
    fn paced_picks_hold_each_shot_a_bounded_time_and_start_few_a_minute() {
        // Talk throughout; one click at 30 s; clicks every 0.5 s from 45 to 57 s.
        let mut events = vec![click(30 * S)];
        events.extend((0..25).map(|i| click(45 * S + i * 500 * MS)));
        let telemetry = stream(events);
        let settings = PickSettings {
            idle_ms: 5_000,
            busy: true,
            paced: true,
            shots_per_minute: 3,
            ..PickSettings::default()
        };
        let input = PickInput {
            start_us: 0,
            end_us: 60 * S,
            media: None,
            telemetry: &telemetry,
            speech: &[(0, 60 * S)],
            move_us: 0,
            clock: None,
        };
        let picked = pick(&input, &settings);
        let shots: Vec<(u64, u64, &str)> = picked
            .iter()
            .map(|s| {
                (
                    s.source_start_us,
                    s.source_end_us,
                    s.rule.as_deref().unwrap_or(""),
                )
            })
            .collect();
        // The busy screen (13 s of clicks) is held 8 s and each rest 5 s of camera; three shots
        // fill the minute, so the punch-ins that would follow the rests wait.
        let busy_start = 45 * S - BUSY_LEAD_US;
        assert_eq!(
            shots,
            vec![
                (0, 5 * S, "rest"),
                (35 * S, 40 * S, "rest"),
                (busy_start, busy_start + 8 * S, "busy"),
            ]
        );
        // With room for five, each rest goes on as a punch-in (the second meets the screen).
        let roomy = pick(
            &input,
            &PickSettings {
                shots_per_minute: 5,
                ..settings.clone()
            },
        );
        let punches: Vec<(u64, u64)> = roomy
            .iter()
            .filter(|s| s.rule.as_deref() == Some("punch-in"))
            .map(|s| (s.source_start_us, s.source_end_us))
            .collect();
        assert_eq!(punches, vec![(5 * S, 9 * S), (40 * S, busy_start)]);
        match &roomy[1].layout {
            Some(Layout::CameraOnly(c)) => assert_eq!(c.punch_in, PACED_PUNCH_IN),
            other => panic!("{other:?}"),
        }
        let mut track = super::super::LayoutTrack::default();
        track.replace_auto(picked);
        track.validate().unwrap();

        // Unpaced, the same recording gives long shots.
        let loose = pick(
            &input,
            &PickSettings {
                paced: false,
                ..settings
            },
        );
        assert!(loose
            .iter()
            .any(|s| s.source_end_us - s.source_start_us > 8 * S));
        assert!(PickSettings {
            shots_per_minute: 0,
            ..PickSettings::default()
        }
        .validate()
        .is_err());
    }

    #[test]
    fn paced_picks_leave_no_slivers_beside_sections_made_by_hand() {
        let section = |a: u64, b: u64, rule: Option<&str>| LayoutSection {
            auto: rule.is_some(),
            rule: rule.map(Into::into),
            ..LayoutSection::new(
                format!("s-{a}"),
                None,
                a * MS,
                b * MS,
                Some(Layout::CameraOnly(CameraOnly::default())),
            )
        };
        let settings = PickSettings {
            paced: true,
            shots_per_minute: 4,
            ..PickSettings::default()
        };
        let hand = vec![section(5_000, 9_000, None), section(20_000, 24_000, None)];
        let picked = vec![
            // 0.6 s left before the section at 5 s: a flash.
            section(4_400, 8_000, Some("rest")),
            // 3 s left after it.
            section(8_000, 12_000, Some("rest")),
            section(12_000, 15_000, Some("punch-in")),
            // A fifth shot in the same minute.
            section(30_000, 34_000, Some("rest")),
            section(70_000, 74_000, Some("rest")),
            // Its camera shot was dropped.
            section(75_000, 78_000, Some("punch-in")),
        ];
        let kept: Vec<(u64, u64)> = beside_manual(picked.clone(), &hand, &settings, None)
            .iter()
            .map(|s| (s.source_start_us / MS, s.source_end_us / MS))
            .collect();
        assert_eq!(
            kept,
            vec![(9_000, 12_000), (12_000, 15_000), (70_000, 74_000)]
        );
        // Stored the same way; with nothing made by hand every shot of a pick stays.
        let mut track = super::super::LayoutTrack {
            sections: hand,
            pick: settings.clone(),
            ..Default::default()
        };
        track.replace_auto(picked);
        assert_eq!(track.sections.iter().filter(|s| s.auto).count(), 3);
        let shots = vec![
            section(0, 4_000, Some("rest")),
            section(4_000, 7_000, Some("punch-in")),
        ];
        assert_eq!(beside_manual(shots, &[], &settings, None).len(), 2);
    }

    #[test]
    fn picks_are_as_long_as_the_cuts_leave_them() {
        use crate::timeline::SourceInterval;
        // Six quiet stretches of 5 s between talk; the cuts leave 0.1 s of each but the last.
        let speech: Vec<(u64, u64)> = (0..7).map(|i| (i * 15 * S, i * 15 * S + 10 * S)).collect();
        let mut kept = Vec::new();
        for i in 0..6u64 {
            let (talk, quiet) = (i * 15 * S, i * 15 * S + 10 * S);
            if i == 5 {
                kept.push((talk, quiet + 5 * S));
            } else {
                kept.push((talk, quiet + 100 * MS));
            }
        }
        kept.push((90 * S, 100 * S));
        let clock = TimelineMapper::new(
            kept.iter()
                .enumerate()
                .map(|(i, &(a, b))| SourceInterval::new(format!("k{i}"), a, b))
                .collect(),
        );
        let telemetry = stream(Vec::new());
        let settings = PickSettings {
            rest: false,
            quiet: true,
            paced: true,
            shots_per_minute: 10,
            ..PickSettings::default()
        };
        let picks = |clock: Option<&TimelineMapper>| {
            pick(
                &PickInput {
                    start_us: 0,
                    end_us: 100 * S,
                    media: None,
                    telemetry: &telemetry,
                    speech: &speech,
                    move_us: 0,
                    clock,
                },
                &settings,
            )
        };
        assert_eq!(picks(None).len(), 6, "uncut, each quiet stretch is a shot");
        let picked = picks(Some(&clock));
        let shots: Vec<(u64, u64)> = picked
            .iter()
            .map(|s| (s.source_start_us, s.source_end_us))
            .collect();
        assert_eq!(shots, vec![(85 * S, 90 * S)], "the others would flash by");
        // Beside a section made by hand, what is left counts as it shows too.
        let whole = vec![LayoutSection {
            source_start_us: 10 * S,
            source_end_us: 15 * S,
            ..picked[0].clone()
        }];
        assert!(beside_manual(whole.clone(), &[], &settings, Some(&clock)).is_empty());
        assert_eq!(beside_manual(whole, &[], &settings, None).len(), 1);
        // A shot is held as long as it shows, not as long as it was recorded.
        let shown = Shown(Some(&clock));
        let end = shown.end_after(0, 90 * S, 12 * S);
        assert!((shown.len(0, end) as i64 - 12 * S as i64).abs() <= 1_000);
        assert!(end > 15 * S, "past the cut");
    }
}
