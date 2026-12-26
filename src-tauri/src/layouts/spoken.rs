//! Picking layout sections from what is said (LAY-8), for gameplay, where no mouse or keys are
//! recorded. George's 24 shots of 26 Dec 2026 are the measure:
//!
//! - **the face full screen** on a reaction, the opening line, the line asking for a like and
//!   the goodbye. After a shout the game shows what happened first: the face comes with the next
//!   line. Whole lines, 2.5 to 6 s.
//! - **side by side and the tall card in turn** on a longer calm explanation, 5 to 10 s.
//! - **the game alone** while nobody talks.
//!
//! The corner camera shows the rest. All of it is in edited time, and every change lands on a
//! cut near it: a frame of the shot before would flash otherwise.
use super::{Bubble, BubbleSpot, CameraOnly, CameraShape, FaceMotion, Layout, ScreenFit};
use super::{ScreenOnly, SideBySide};
use crate::moments::Moment;

/// A pause this long ends a sentence that has no full stop.
const PAUSE_US: u64 = 700_000;
/// Reactions closer than this are one.
const RUN_US: u64 = 2_000_000;
/// After a shout the game stays this long, for what was shouted at.
const PROOF_US: u64 = 1_000_000;
/// How long a face shot is held.
const FACE_US: (u64, u64) = (2_500_000, 6_000_000);
/// How long an explanation keeps its layout.
const TALK_US: (u64, u64) = (5_000_000, 10_000_000);
/// Two sentences of one explanation are no further apart.
const TALK_PAUSE_US: u64 = 800_000;
/// The corner camera shows at least this long between two shots.
const BETWEEN_US: u64 = 12_000_000;
/// Reactions this far apart, and as many as one for this much video.
const REACTIONS_US: u64 = 25_000_000;
const REACTION_EVERY_US: u64 = 120_000_000;
/// Explanations: one for this much video.
const TALK_EVERY_US: u64 = 120_000_000;
/// An explanation starts no sooner after a line that pointed at the game.
const AFTER_TEST_US: u64 = 3_000_000;
/// The least a reaction must score: more than its words alone once the moments are found.
const REACTION_SCORE: f32 = 1.4;
const WORDS_SCORE: f32 = 1.0;
/// A change this near a cut goes on it.
const CUT_US: u64 = 250_000;
const MINUTE_US: u64 = 60_000_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub start_us: u64,
    pub end_us: u64,
    pub layout: Layout,
    pub rule: &'static str,
}

/// What the rules read, in edited time.
pub struct Said<'a> {
    /// The kept words: start, end and text, in play order.
    pub words: &'a [(u64, u64, String)],
    /// The moments found (HYP-1). Empty when none were.
    pub moments: &'a [Moment],
    /// Where sections made by hand play.
    pub hand: &'a [(u64, u64)],
    /// The picture's cuts, sorted.
    pub cuts: &'a [u64],
    pub duration_us: u64,
}

#[derive(Clone, Copy)]
pub struct Rules {
    /// The face full screen on reactions, the opening, a like asked for and the goodbye.
    pub reactions: bool,
    /// Side by side and the tall card in turn on explanations.
    pub rotate: bool,
    /// The game alone in a pause this long.
    pub quiet_us: Option<u64>,
    /// Shots that may start in any minute.
    pub per_minute: usize,
}

struct Line {
    start: u64,
    end: u64,
    text: String,
    /// Where its commas are: a line too long for a shot ends on one.
    commas: Vec<u64>,
}

fn lines(words: &[(u64, u64, String)]) -> Vec<Line> {
    let mut out: Vec<Line> = Vec::new();
    let mut open = false;
    for (start, end, text) in words {
        let near = |l: &Line| start.saturating_sub(l.end) < PAUSE_US;
        match out.last_mut().filter(|l| open && near(l)) {
            Some(line) => {
                line.text.push(' ');
                line.text.push_str(text);
                line.end = *end;
            }
            None => out.push(Line {
                start: *start,
                end: *end,
                text: text.clone(),
                commas: Vec::new(),
            }),
        }
        if text.ends_with(',') {
            out.last_mut().unwrap().commas.push(*end);
        }
        open = !text.trim_end().ends_with(['.', '!', '?', ';', '…']);
    }
    out
}

/// A shout: said with a "!", or a sound drawn out ("ωωω", "nooo").
fn shouted(text: &str) -> bool {
    let letters: Vec<char> = text.to_lowercase().chars().collect();
    text.trim_end().ends_with('!')
        || letters
            .windows(3)
            .any(|w| w[0].is_alphabetic() && w[0] == w[1] && w[1] == w[2])
}

/// One word three times over: "μη, μη, μη", "no no no".
fn insisted(text: &str) -> bool {
    let words: Vec<String> = text
        .to_lowercase()
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_string())
        .collect();
    words.windows(3).any(|w| w[0] == w[1] && w[1] == w[2])
}

fn reaction(line: &Line, moments: &[Moment]) -> f32 {
    let near = || {
        moments
            .iter()
            .filter(|m| !m.unsure && m.from_us < line.end && line.start < m.to_us)
    };
    let mut score = 0.0;
    if shouted(&line.text) {
        score += 1.0;
    }
    if crate::lively::phrase_in(&line.text).is_some() {
        score += 1.0;
    }
    if insisted(&line.text) || near().any(|m| m.why.iter().any(|w| w == "laughter")) {
        score += 1.0;
    }
    if score > 0.0 {
        score += near().map(|m| m.strength).fold(0.0, f32::max);
    }
    score
}

/// The line points at the game: it has to be seen.
fn points(text: &str) -> bool {
    let text = text.to_lowercase();
    [
        "δείτε",
        "δες",
        "βλέπ",
        "δούμε",
        "κοίτα",
        "ακούσ",
        "ακούστε",
        "look",
        "see ",
        "watch",
        "listen",
    ]
    .iter()
    .any(|w| text.contains(w))
}

/// The line opens or settles a myth: its card and its verdict go on the game there.
fn on_a_myth(text: &str) -> bool {
    let text = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| text.contains(w));
    has(&["μύθ", "myth"])
        && has(&[
            "επόμεν",
            "ισχύ",
            "next",
            "busted",
            "confirmed",
            "true",
            "false",
        ])
}

fn asks(text: &str) -> bool {
    let text = text.to_lowercase();
    ["like", "κουμπάκι", "subscribe", "εγγραφ"]
        .iter()
        .any(|w| text.contains(w))
}

/// The last of the whole lines from `first` that a shot of `held` can keep, `follows` saying
/// which may go on it.
fn hold(lines: &[Line], first: usize, held: (u64, u64), follows: impl Fn(&Line) -> bool) -> usize {
    let mut last = first;
    while lines[last].end - lines[first].start < held.0 {
        let Some(next) = lines.get(last + 1) else {
            break;
        };
        if next.start - lines[last].end > TALK_PAUSE_US
            || next.end - lines[first].start > held.1
            || !follows(next)
        {
            break;
        }
        last += 1;
    }
    last
}

struct Picked<'a> {
    said: &'a Said<'a>,
    per_minute: usize,
    shots: Vec<Shot>,
}

impl Picked<'_> {
    fn on_cut(&self, at: u64) -> u64 {
        let cuts = self.said.cuts;
        let i = cuts.partition_point(|&c| c < at);
        [i.checked_sub(1), Some(i)]
            .into_iter()
            .flatten()
            .filter_map(|i| cuts.get(i).copied())
            .min_by_key(|c| c.abs_diff(at))
            .filter(|c| c.abs_diff(at) <= CUT_US)
            .unwrap_or(at)
    }

    /// Whether a shot over `start..end` keeps its distance and leaves no minute crowded.
    fn fits(&self, start: u64, end: u64, between: u64) -> bool {
        let taken = |a: u64, b: u64| start < b + between && a < end + between;
        if self.shots.iter().any(|s| taken(s.start_us, s.end_us))
            || self.said.hand.iter().any(|&(a, b)| taken(a, b))
        {
            return false;
        }
        let hand = self.said.hand.iter().map(|h| h.0);
        let mut starts: Vec<u64> = self.shots.iter().map(|s| s.start_us).collect();
        starts.extend(hand.chain([start]));
        starts.iter().all(|&w| {
            let in_minute = starts.iter().filter(|&&s| s >= w && s < w + MINUTE_US);
            in_minute.count() <= self.per_minute.max(1)
        })
    }

    fn add(
        &mut self,
        start: u64,
        end: u64,
        between: u64,
        layout: Layout,
        rule: &'static str,
    ) -> bool {
        let (start_us, end_us) = (self.on_cut(start), self.on_cut(end));
        if end_us < start_us + super::MIN_SHOWN_US || !self.fits(start_us, end_us, between) {
            return false;
        }
        self.shots.push(Shot {
            start_us,
            end_us,
            layout,
            rule,
        });
        true
    }
}

fn face(motion: FaceMotion) -> Layout {
    Layout::CameraOnly(CameraOnly {
        motion,
        ..CameraOnly::default()
    })
}

/// The tall card on the left, over a game that fills the frame.
fn tall_card() -> Layout {
    Layout::Bubble(Bubble {
        spot: BubbleSpot::Left,
        size_pct: 80.0,
        shape: CameraShape::Tall,
        roundness_pct: super::TALL_ROUNDNESS_PCT,
        screen: ScreenFit::Fill,
        ..Bubble::default()
    })
}

fn beside() -> Layout {
    Layout::SideBySide(SideBySide {
        camera_first: true,
        camera_pct: 40.0,
        ..SideBySide::default()
    })
}

/// The shots of an edit, in play order.
pub fn pick(said: &Said, rules: Rules) -> Vec<Shot> {
    let lines = lines(said.words);
    let mut picked = Picked {
        said,
        per_minute: rules.per_minute,
        shots: Vec::new(),
    };
    if lines.is_empty() {
        return Vec::new();
    }
    if rules.reactions {
        faces(&lines, &mut picked);
    }
    if let Some(quiet) = rules.quiet_us {
        let ends = lines.iter().map(|l| l.end);
        for (end, next) in ends.zip(lines.iter().skip(1)) {
            if next.start.saturating_sub(end) >= quiet {
                let game = Layout::ScreenOnly(ScreenOnly::default());
                picked.add(end, next.start, 0, game, "quiet");
            }
        }
    }
    if rules.rotate {
        explanations(&lines, &mut picked);
    }
    picked.shots.sort_by_key(|s| s.start_us);
    picked.shots
}

fn faces(lines: &[Line], picked: &mut Picked) {
    let any = |_: &Line| true;
    let auto = || face(FaceMotion::Auto);
    let first = hold(lines, 0, FACE_US, any);
    if lines[first].end <= FACE_US.1 {
        picked.add(0, lines[first].end, 0, auto(), "opening");
    }
    // The goodbye: as many of the last lines as a shot holds.
    let end = picked.said.duration_us;
    let bye = lines
        .iter()
        .rev()
        .take_while(|l| end.saturating_sub(l.start) <= FACE_US.1)
        .last();
    if let Some(bye) = bye {
        picked.add(bye.start, end, 0, auto(), "goodbye");
    }
    let last = |i: usize| lines[i].end;
    if let Some(i) = (1..lines.len()).find(|&i| asks(&lines[i].text)) {
        // A long line is held as far as a shot goes, to the end of the line when it is close.
        let to = last(hold(lines, i, (FACE_US.1 - 1_000_000, FACE_US.1), any));
        picked.add(
            lines[i].start,
            to.min(lines[i].start + FACE_US.1),
            0,
            auto(),
            "ask",
        );
    }
    // Reactions that run into each other are one, scored by the strongest.
    let mut runs: Vec<(f32, usize, usize)> = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let score = reaction(line, picked.said.moments);
        if score <= 0.0 {
            continue;
        }
        match runs.last_mut() {
            Some(run) if line.start - lines[run.2].end < RUN_US => {
                run.0 = run.0.max(score) + 0.2;
                run.2 = i;
            }
            _ => runs.push((score, i, i)),
        }
    }
    let least = match picked.said.moments {
        [] => WORDS_SCORE,
        _ => REACTION_SCORE,
    };
    runs.retain(|r| r.0 >= least);
    runs.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let most = (picked.said.duration_us / REACTION_EVERY_US).max(1);
    let mut placed: Vec<u64> = Vec::new();
    for (_, from, to) in runs {
        if placed.len() as u64 >= most {
            break;
        }
        // Something was shouted at: the game first, the face with a later line that still reacts.
        let mut at = from;
        if shouted(&lines[from].text) {
            let proof = lines[from].start + PROOF_US;
            let still = |i: &usize| {
                lines[*i].start >= proof && reaction(&lines[*i], picked.said.moments) > 0.0
            };
            match (from + 1..=to).find(still) {
                Some(i) => at = i,
                None => continue,
            }
        }
        let start = lines[at].start;
        if placed.iter().any(|p| p.abs_diff(start) < REACTIONS_US) {
            continue;
        }
        // A new shout is something new to see: the shot is over, or never was.
        let last = hold(lines, at, FACE_US, |l| {
            !points(&l.text) && !shouted(&l.text)
        });
        let mut end = lines[last].end;
        if end - start > FACE_US.1 {
            let commas = lines[at].commas.iter().rev();
            end = commas
                .copied()
                .find(|&c| c <= start + FACE_US.1)
                .unwrap_or(end);
        }
        if points(&lines[at].text) || end - start > FACE_US.1 || end - start < 2_000_000 {
            continue;
        }
        if picked.add(
            start,
            end,
            BETWEEN_US / 2,
            face(FaceMotion::Push),
            "reaction",
        ) {
            placed.push(start);
        }
    }
}

fn explanations(lines: &[Line], picked: &mut Picked) {
    let calm = |l: &Line| reaction(l, &[]) <= 0.0 && !points(&l.text) && !on_a_myth(&l.text);
    let after_test = |i: usize| {
        lines[..i]
            .iter()
            .rev()
            .take_while(|l| lines[i].start - l.end < AFTER_TEST_US)
            .any(|l| points(&l.text) || shouted(&l.text))
    };
    // The calmest first: the fewest, longest sentences.
    let mut found: Vec<(u64, u64, u64)> = Vec::new();
    for i in 0..lines.len() {
        if !calm(&lines[i]) || after_test(i) || lines[i].end - lines[i].start < TALK_US.0 / 2 {
            continue;
        }
        let last = hold(lines, i, TALK_US, calm);
        let (start, end) = (lines[i].start, lines[last].end);
        if (TALK_US.0..=TALK_US.1).contains(&(end - start)) {
            found.push(((end - start) / (last - i + 1) as u64, start, end));
        }
    }
    found.sort_by_key(|f| (std::cmp::Reverse(f.0), f.1));
    // Spread over the video: the calmest of each stretch of it.
    let mut stretches = std::collections::BTreeSet::new();
    for (_, start, end) in found {
        if stretches.contains(&(start / TALK_EVERY_US)) {
            continue;
        }
        if picked.add(start, end, BETWEEN_US, beside(), "explains") {
            stretches.insert(start / TALK_EVERY_US);
        }
    }
    let mut own: Vec<&mut Shot> = picked
        .shots
        .iter_mut()
        .filter(|s| s.rule == "explains")
        .collect();
    own.sort_by_key(|s| s.start_us);
    for (i, shot) in own.into_iter().enumerate() {
        if i % 2 == 0 {
            shot.layout = tall_card();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    /// Lines at their seconds, each word as long as its share of the line.
    fn words(lines: &[(f64, f64, &str)]) -> Vec<(u64, u64, String)> {
        let mut out = Vec::new();
        for &(from, to, text) in lines {
            let said: Vec<&str> = text.split(' ').collect();
            let each = (to - from) / said.len() as f64;
            for (i, word) in said.iter().enumerate() {
                let at = |n: usize| ((from + each * n as f64) * 1e6).round() as u64;
                out.push((at(i), at(i + 1), word.to_string()));
            }
        }
        out
    }

    const RULES: Rules = Rules {
        reactions: true,
        rotate: true,
        quiet_us: None,
        per_minute: 3,
    };

    fn picked(lines: &[(f64, f64, &str)], cuts: &[u64], hand: &[(u64, u64)]) -> Vec<Shot> {
        let words = words(lines);
        pick(
            &Said {
                words: &words,
                moments: &[],
                hand,
                cuts,
                duration_us: 400 * S,
            },
            RULES,
        )
    }

    fn at(shots: &[Shot], rule: &str) -> Vec<(u64, u64)> {
        let of = shots.iter().filter(|s| s.rule == rule);
        of.map(|s| (s.start_us / 1000, s.end_us / 1000)).collect()
    }

    #[test]
    fn a_shout_shows_the_game_first_and_a_new_shout_takes_the_shot_away() {
        let fell = [
            (0.0, 3.0, "today we test some myths."),
            (100.0, 101.0, "oh no I fell!"),
            (101.5, 104.0, "I can't believe it, no way."),
            (104.1, 105.5, "all that climbing."),
        ];
        let shots = picked(&fell, &[], &[]);
        assert_eq!(at(&shots, "opening"), [(0, 3_000)]);
        assert_eq!(at(&shots, "reaction"), [(101_500, 104_000)]);
        assert_eq!(
            shots.iter().find(|s| s.rule == "reaction").unwrap().layout,
            face(FaceMotion::Push)
        );
        // Only a shout, with nothing said on it after: the game keeps the picture.
        let alone = [fell[0], fell[1], (102.0, 105.0, "so we go on to the shop.")];
        assert!(at(&picked(&alone, &[], &[]), "reaction").is_empty());
        // She shouts again a second in: something new is on the screen.
        let again = [
            fell[0],
            (100.0, 101.4, "wow this is insane."),
            (101.5, 102.0, "look out!"),
        ];
        assert!(at(&picked(&again, &[], &[]), "reaction").is_empty());
    }

    #[test]
    fn a_change_lands_on_the_cut_beside_it() {
        let lines = [
            (0.0, 3.0, "today we test some myths."),
            (100.0, 103.0, "no way this is so insane."),
        ];
        let shots = picked(&lines, &[99_900_000, 103_200_000], &[]);
        assert_eq!(at(&shots, "reaction"), [(99_900, 103_200)]);
    }

    #[test]
    fn explanations_take_turns_and_leave_the_game_what_must_be_seen() {
        let calm =
            "the boat turns on its own for some reason and I have no idea why it does that here.";
        let lines = [
            (0.0, 3.0, "today we test some myths."),
            (60.0, 67.0, calm),
            // The tests: the game has to be seen.
            (
                130.0,
                137.0,
                "look at the wheel and how it digs itself into the sand while I press the gas.",
            ),
            (
                190.0,
                197.0,
                "the next myth says that a dog on a jet ski comes to save you far out at sea.",
            ),
            (250.0, 257.0, calm),
            (380.0, 384.0, "see you in the next one."),
        ];
        let shots = picked(&lines, &[], &[]);
        assert_eq!(
            at(&shots, "explains"),
            [(60_000, 67_000), (250_000, 257_000)]
        );
        let kinds: Vec<_> = shots
            .iter()
            .filter(|s| s.rule == "explains")
            .map(|s| s.layout.clone())
            .collect();
        assert_eq!(kinds, [tall_card(), beside()]);
        assert!(shots.windows(2).all(|w| w[0].end_us <= w[1].start_us));
    }

    #[test]
    fn a_long_silence_shows_the_game_alone() {
        let words = words(&[
            (0.0, 3.0, "today we test some myths."),
            (10.0, 12.0, "and it holds."),
            (14.0, 16.0, "so on we go."),
        ]);
        let said = Said {
            words: &words,
            moments: &[],
            hand: &[],
            cuts: &[],
            duration_us: 400 * S,
        };
        let quiet_us = Some(4 * S);
        let shots = pick(&said, Rules { quiet_us, ..RULES });
        assert_eq!(at(&shots, "quiet"), [(3_000, 10_000)]);
    }

    #[test]
    fn shots_made_by_hand_keep_their_place() {
        let lines = [
            (0.0, 3.0, "today we test some myths."),
            (100.0, 103.0, "no way this is so insane."),
        ];
        let shots = picked(&lines, &[], &[(0, 2 * S), (104 * S, 108 * S)]);
        assert!(at(&shots, "opening").is_empty() && at(&shots, "reaction").is_empty());
    }

    /// The approved shots of 26 Dec beside what the rules pick on the same edit:
    /// `AEROEDITS_SPOKEN_PROJECT` is a copy of that project, its layout sections in place.
    #[test]
    #[ignore]
    fn spoken_shots_probe() {
        let root = std::path::PathBuf::from(std::env::var("AEROEDITS_SPOKEN_PROJECT").unwrap());
        let reader = crate::project::ProjectReader::open(&root).unwrap();
        let document = reader.document();
        let words: Vec<(u64, u64, String)> =
            crate::transcript::speech::Speech::read(&root, document, None)
                .unwrap()
                .words()
                .into_iter()
                .map(|(a, b, _, t)| (a, b, t))
                .collect();
        let moments = crate::moments::load(&root, document)
            .map(|m| m.moments)
            .unwrap_or_default();
        println!("{} words, {} moments", words.len(), moments.len());
        let shots = pick(
            &Said {
                words: &words,
                moments: &moments,
                hand: &[],
                cuts: &crate::layouts::resolve::cut_points(&document.sequence),
                duration_us: document.duration_us(),
            },
            Rules {
                reactions: true,
                rotate: true,
                quiet_us: Some(3_500_000),
                per_minute: 3,
            },
        );
        let at = |us: u64| {
            format!(
                "{}:{:05.2}",
                us / 60_000_000,
                (us % 60_000_000) as f64 / 1e6
            )
        };
        let hand: Vec<_> = document
            .layouts_with_ranges()
            .sections
            .iter()
            .filter_map(|s| {
                let r = s.edited_ranges.first()?;
                Some((r.start_us, r.end_us, s.layout.clone()?))
            })
            .collect();
        for s in &shots {
            let met = hand
                .iter()
                .find(|h| h.0 < s.end_us && s.start_us < h.1)
                .map_or("-".into(), |h| format!("{} {}", h.2.kind_name(), at(h.0)));
            let said: Vec<&str> = words
                .iter()
                .filter(|w| w.0 + 1000 >= s.start_us && w.0 < s.end_us)
                .map(|w| w.2.as_str())
                .collect();
            println!(
                "{} {:.1}s {} {} | approved: {met} | {}",
                at(s.start_us),
                (s.end_us - s.start_us) as f64 / 1e6,
                s.rule,
                s.layout.kind_name(),
                said.join(" ")
            );
        }
        println!("approved, not picked:");
        for h in hand
            .iter()
            .filter(|h| !shots.iter().any(|s| h.0 < s.end_us && s.start_us < h.1))
        {
            println!("{} {}", at(h.0), h.2.kind_name());
        }
    }
}
