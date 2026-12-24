//! Where a graphic is in the video (STY-2): which part plays, which are finished, and how far
//! along that is. The app works it out from the chapters each time it draws, so a cut or a move
//! never leaves a map or Afterglow's glow wrong.
//!
//! A look or a graphic that reads `var(--progress)` (0 to 1) gets it. A graphic whose root says
//! [`CHAPTERS_ATTR`] also gets `window.__aeroChapters`: the parts' names, the one that plays
//! now, and whether the video is at its end. What was set on the graphic by hand (`parts`,
//! `current`) stays as it was set.
use crate::project::revision::EditDocument;
use serde_json::{json, Map, Value};

/// On a graphic's root: its parts are the video's chapters.
pub const CHAPTERS_ATTR: &str = "data-chapters";
/// The custom property with how far along the video is.
const PROGRESS: &str = "--progress";
/// The most parts a map shows; a longer video shows the ones round the part that plays.
pub const MAX_PARTS: usize = 6;
/// How far along the video's first part counts, percent: a glow is low then, never out.
const LOW: u8 = 30;
/// Without chapters it moves in steps this big, so a small cut redraws nothing.
const STEP: usize = 10;

/// Where one graphic is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Place {
    /// The names of the parts shown, in order.
    pub parts: Vec<String>,
    /// How many parts come before the first one shown.
    pub first: usize,
    /// The part that plays, counted from 1 over all of them (0: the video has no chapters).
    pub current: usize,
    pub count: usize,
    /// Every part is finished: the second half of the last one.
    pub done: bool,
    /// How far along, percent.
    pub progress: u8,
}

/// Whether `look` or `html` asks where the graphic is.
pub fn asks(look: &str, html: &str) -> bool {
    look.contains(PROGRESS) || html.contains(PROGRESS) || super::root_has(html, CHAPTERS_ATTR)
}

/// The place of a graphic that plays from `start_us` to `end_us` in `document`.
pub fn of(document: &EditDocument, start_us: u64, end_us: u64) -> Place {
    let length = document.sequence.duration_us().max(1);
    let chapters = crate::chapters::timeline(&document.chapters, document);
    at(&chapters, start_us.midpoint(end_us), length)
}

/// The middle of the graphic decides: one laid across the start of a part belongs to it.
pub(super) fn at(chapters: &[(u64, String)], middle: u64, length: u64) -> Place {
    let count = chapters.len();
    let share = |done: usize, of: usize| LOW + ((100 - LOW as usize) * done / of.max(1)) as u8;
    if count < 2 {
        let done = (middle.min(length) as u128 * STEP as u128 / length as u128) as usize;
        return Place {
            parts: Vec::new(),
            first: 0,
            current: 0,
            count: 0,
            done: false,
            progress: share(done, STEP),
        };
    }
    let current = chapters.partition_point(|(at, _)| *at <= middle).max(1);
    let done = current == count && middle >= chapters[count - 1].0.midpoint(length);
    let first = current
        .saturating_sub(MAX_PARTS / 2)
        .min(count.saturating_sub(MAX_PARTS));
    Place {
        parts: chapters
            .iter()
            .skip(first)
            .take(MAX_PARTS)
            .map(|(_, title)| title.clone())
            .collect(),
        first,
        current,
        count,
        done,
        progress: share(if done { count } else { current - 1 }, count),
    }
}

/// Whether the app fills the parts of the graphic `html` (its values `set` by hand) from
/// `document`'s chapters.
pub fn fills_parts(html: &str, set: &Map<String, Value>, document: &EditDocument) -> bool {
    super::root_has(html, CHAPTERS_ATTR)
        && html.contains("\"id\": \"parts\"")
        && !set.contains_key("parts")
        && crate::chapters::timeline(&document.chapters, document).len() >= 2
}

impl Place {
    /// The style a render adds after its look.
    pub fn css(&self) -> String {
        format!(
            "[data-composition-id] {{\n  {PROGRESS}: {};\n}}\n",
            f32::from(self.progress) / 100.0
        )
    }

    /// The script a render adds for a graphic `html` that shows the chapters, but for what was
    /// `set` on it by hand; empty for any other.
    pub fn script(&self, html: &str, set: &Map<String, Value>) -> String {
        if self.count == 0 || !super::root_has(html, CHAPTERS_ATTR) || set.contains_key("parts") {
            return String::new();
        }
        let mut given = json!({ "parts": self.parts, "first": self.first, "count": self.count });
        if !set.contains_key("current") {
            given["current"] = json!(self.current);
            given["done"] = json!(self.done);
        }
        // A title may hold "</script>": no tag may end the block.
        let text = given.to_string().replace('<', "\\u003c");
        format!("window.__aeroChapters = {text};\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    fn chapters(n: usize) -> Vec<(u64, String)> {
        (0..n)
            .map(|i| (i as u64 * 60 * S, format!("Part {}", i + 1)))
            .collect()
    }

    #[test]
    fn the_glow_is_low_at_first_rises_with_each_part_and_is_full_at_the_end() {
        let four = chapters(4);
        let progress = |at: u64| self::at(&four, at * S, 240 * S).progress;
        assert_eq!(
            [10, 70, 130, 190].map(progress),
            [30, 47, 65, 82],
            "one step a part"
        );
        assert_eq!(progress(230), 100, "the second half of the last part");
        assert!(self::at(&four, 230 * S, 240 * S).done);
        // The middle of the graphic decides, right on a part's start too.
        assert_eq!(self::at(&four, 60 * S, 240 * S).current, 2);
    }

    #[test]
    fn without_chapters_it_follows_the_video_in_steps() {
        let at = |s: u64| self::at(&[], s * S, 100 * S);
        assert_eq!(at(0).progress, 30);
        assert_eq!(
            at(31).progress,
            at(39).progress,
            "a small move changes nothing"
        );
        assert_eq!(at(100).progress, 100);
        assert!(at(50).parts.is_empty());
        // One chapter is no map.
        assert_eq!(self::at(&chapters(1), 0, 100 * S).count, 0);
    }

    #[test]
    fn a_long_video_shows_the_parts_round_the_one_that_plays() {
        let nine = chapters(9);
        let place = at(&nine, 5 * 60 * S + S, 9 * 60 * S);
        assert_eq!((place.current, place.first), (6, 3));
        assert_eq!(place.parts.len(), MAX_PARTS);
        assert_eq!(place.parts[place.current - place.first - 1], "Part 6");
        let last = at(&nine, 9 * 60 * S - S, 9 * 60 * S);
        assert_eq!(last.first, 3);
        assert_eq!(last.parts.last().unwrap(), "Part 9");
        assert_eq!(at(&nine, 0, 9 * 60 * S).first, 0);
    }

    #[test]
    fn what_was_set_by_hand_stays_and_a_title_cannot_end_the_script() {
        let html = "<div data-composition-id=\"g\" data-chapters>";
        let mut two = chapters(2);
        two[0].1 = "</script>".into();
        let place = at(&two, 0, 120 * S);
        let script = place.script(html, &Map::new());
        assert!(script.contains("\"current\":1") && !script.contains("</script"));
        let set = |id: &str| Map::from_iter([(id.to_string(), json!("x"))]);
        assert!(!place.script(html, &set("current")).contains("current"));
        assert!(place.script(html, &set("parts")).is_empty());
        assert!(place
            .script("<div data-composition-id=\"g\">", &Map::new())
            .is_empty());
    }

    /// A cut or a move changes where the chapters play, and the graphics follow by themselves.
    #[test]
    fn a_cut_moves_the_graphic_into_the_part_it_now_plays_in() {
        let mut document =
            EditDocument::from_recording(crate::sequence::tests::recording("rec", 90 * S, &[]))
                .unwrap();
        document.chapters = [(0, "Plan"), (30, "Build"), (60, "Show")]
            .iter()
            .enumerate()
            .map(|(i, (at, title))| crate::chapters::Chapter {
                id: format!("c{i}"),
                source_us: at * S,
                title: title.to_string(),
                media: None,
                edited_us: None,
            })
            .collect();
        assert_eq!(of(&document, 20 * S, 24 * S).current, 1);
        document.sequence = crate::sequence::edit::apply(
            &document.sequence,
            &document.assets,
            &crate::sequence::edit::SequenceEdit::DeleteRange {
                ranges: vec![crate::zoom::EditedRange {
                    start_us: 5 * S,
                    end_us: 20 * S,
                }],
                ripple: Some(true),
            },
        )
        .unwrap()
        .0;
        let place = of(&document, 20 * S, 24 * S);
        assert_eq!((place.current, place.count), (2, 3));
        assert_eq!(place.parts, ["Plan", "Build", "Show"]);
    }
}
