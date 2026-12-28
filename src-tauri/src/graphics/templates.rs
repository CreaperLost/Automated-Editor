//! The graphics the app ships, made for tutorials. Each is a full-screen HyperFrames
//! composition with a transparent page and a card that fills the frame, so it cuts in and out
//! (it fades only when the app asks, see [`super::Entrance`]), laid out in
//! the viewport so it fits a 16:9 video and a 9:16 short alike, with its text and colours as
//! variables. The cards animate with the Web Animations API; `blank`, the start of a graphic of
//! the agent's own, with GSAP (`super::gsap`), as HyperFrames' compositions do.
use serde::Serialize;

pub struct Template {
    pub name: &'static str,
    pub label: &'static str,
    pub description: &'static str,
    /// How long it plays when placed.
    pub length_us: u64,
    /// Files copied into the graphic's folder.
    pub files: &'static [(&'static str, &'static str)],
}

impl Template {
    /// The sound it brings, where it lands and how loud ([`SOUNDS`]); a graphic of the agent's
    /// own (`blank`) takes [`own_sound`].
    pub fn sound(&self) -> Option<Sound> {
        match SOUNDS.iter().find(|(name, _)| *name == self.name) {
            Some((_, sound)) => *sound,
            None => Some(own_sound(self.html())),
        }
    }

    /// Its one job, in any style (KIT-15): no two graphics do the same.
    pub fn job(&self) -> &'static str {
        match self.name {
            "title" => "Open a section",
            "scene-title" => "Open the video or a big part, with depth",
            "step" => "Say which step this is",
            "shortcut" => "Show keys to press",
            "app-click" => "Show where to click",
            "timeline-cut" => "Show an edit closing gaps",
            "prompt-reply" => "Show asking an AI and its answer",
            "device" => "Show a screen as a real product",
            "steps-link" => "Show a process, step by step",
            "items-stack" => "Show things that add up",
            "key-point" => "Fix one idea to remember",
            "recap" => "Recap what was covered",
            "end-card" => "Close the video",
            "count-up" => "Pin one number",
            "before-after" => "Show a change",
            "headline" => "Say what happened",
            "quote" => "Show a source's own words",
            "verdict" => "Test a claim against evidence",
            "rank" => "Give a place in a countdown",
            "bars" => "Compare numbers",
            "chart" => "Show a number over time",
            "dates" => "Say when things happened",
            "picture" => "Show what something looks like",
            "stickman" => "Act a scene with stick figures",
            "myth-card" => "Say the myth being tested",
            "myth-verdict" => "Settle a myth, big",
            "check-verdict" => "Settle a myth, quickly",
            "swoosh-title" => "Open a myth over a cut",
            "sticker" => "React to a joke or a fail",
            "lightning" => "Hit a crash or a fall",
            "flash-cut" => "Hide a cut, fast",
            "energy-burst" => "Carry a cut to a new place",
            "scratch-hit" => "Mark a fail",
            "arrow" => "Point at a thing in the picture",
            "like" => "Ask for a like",
            "subscribe" => "Ask to subscribe",
            "comment" => "Ask for a comment",
            "follow" => "Ask for a follow",
            "share" => "Ask to share",
            "next-video" => "Send to the next video",
            "channel-name" => "Say who is speaking",
            "socials" => "Say where else to find the channel",
            "progress-bar" => "Show how far along a part is",
            "levels" => "Show levels or places",
            "labelled-picture" => "Name the parts of a picture",
            "video-map" => "Show the video's parts and where we are",
            "glow-path" => "Show the video's parts as a lit path",
            "bench-board" => "Show the video's parts on one board",
            "bench-compare" => "Compare two things point by point",
            "bench-note" => "Pin one sentence to remember",
            "glow-line" => "Land the result",
            "glow-proof" => "Prove it with a real screen",
            "this-or-that" => "Set two things side by side",
            "pad-buttons" => "Show which controller buttons to press",
            "proof-around" => "Back a claim with many examples",
            "profile-card" => "Say who a named person is",
            "table" => "Compare things by the same questions",
            "crossed-out" => "Say what is no longer needed",
            "share-grid" => "Show how rare or common something is",
            "in-and-out" => "Show what a tool makes from what",
            "video-page" => "Ask for a like or subscribe inside a video page",
            "website" => "Show a web page and the part being talked about",
            "blank" => "Start a graphic of your own",
            _ => "",
        }
    }

    /// Where the Graphics page shows it (KIT-14): `teaching`, `gaming` or `overlay` (asks and
    /// names over the picture, on a page of their own). What it is found by is its tags.
    pub fn group(&self) -> &'static str {
        match self.name {
            "like" | "subscribe" | "comment" | "follow" | "share" | "next-video"
            | "channel-name" | "socials" | "progress-bar" => "overlay",
            "myth-card" | "myth-verdict" | "check-verdict" | "swoosh-title" | "sticker"
            | "lightning" | "flash-cut" | "energy-burst" | "scratch-hit" | "pad-buttons" => {
                "gaming"
            }
            _ => "teaching",
        }
    }

    /// Its texts say what they should as they are ("Like", "Send it to a friend"): left alone, they are not
    /// an example someone forgot to change.
    pub fn says_what_it_should(&self) -> bool {
        matches!(self.name, "like" | "comment" | "share")
    }

    /// What it is found by: the kinds of video it was made for, then what it does.
    pub fn tags(&self) -> &'static [&'static str] {
        match self.name {
            "title" => &["any", "opener", "title"],
            "scene-title" => &["any", "opener", "title", "3d"],
            "step" => &["tutorial", "step", "card"],
            "shortcut" => &["tutorial", "keyboard"],
            "app-click" => &["tutorial", "app", "cursor"],
            "timeline-cut" => &["tutorial", "editing", "before after"],
            "prompt-reply" => &["tutorial", "ai", "chat"],
            "device" => &["tutorial", "app", "picture", "3d"],
            "steps-link" => &["tutorial", "explainer", "step", "flow"],
            "items-stack" => &["tutorial", "explainer", "list"],
            "key-point" => &["any", "card", "text"],
            "recap" => &["tutorial", "list", "ending"],
            "end-card" => &["any", "ending"],
            "count-up" => &["any", "number"],
            "before-after" => &["any", "before after"],
            "headline" => &["story", "news", "opener", "text"],
            "quote" => &["story", "news", "text"],
            "verdict" => &["story", "verdict", "stamp"],
            "rank" => &["story", "gaming", "ranking", "number"],
            "bars" | "chart" => &["explainer", "story", "chart", "number"],
            "dates" => &["story", "explainer", "chart"],
            "picture" => &["story", "explainer", "picture"],
            "stickman" => &["story", "faceless", "stickman", "character"],
            "myth-card" => &["gaming", "gta", "myth", "card"],
            "myth-verdict" => &["gaming", "gta", "myth", "verdict", "stamp"],
            "check-verdict" => &["gaming", "gta", "myth", "verdict"],
            "swoosh-title" => &["gaming", "gta", "myth", "opener", "transition"],
            "sticker" => &["gaming", "gta", "reaction", "picture"],
            "lightning" => &["gaming", "gta", "lightning", "thunder", "hit"],
            "flash-cut" => &["gaming", "gta", "transition", "flash", "cut"],
            "energy-burst" => &["gaming", "gta", "transition", "energy", "opener"],
            "scratch-hit" => &["gaming", "gta", "hit", "fail", "scratch"],
            "arrow" => &["any", "overlay", "arrow", "point"],
            "like" => &["any", "overlay", "like"],
            "subscribe" => &["any", "overlay", "subscribe", "bell"],
            "comment" => &["any", "overlay", "comment"],
            "follow" => &["any", "overlay", "follow"],
            "share" => &["any", "overlay", "share"],
            "next-video" => &["any", "overlay", "next", "ending"],
            "channel-name" => &["any", "overlay", "name", "lower third"],
            "socials" => &["any", "overlay", "social", "handles"],
            "progress-bar" => &["any", "overlay", "progress"],
            "levels" => &["tutorial", "explainer", "levels", "ranking", "3d"],
            "labelled-picture" => &["tutorial", "explainer", "picture", "labels"],
            "video-map" => &["tutorial", "explainer", "map", "list", "step"],
            "glow-path" => &["tutorial", "explainer", "map", "step", "glow"],
            "bench-board" => &["tutorial", "explainer", "map", "step", "ending", "board"],
            "bench-compare" => &["tutorial", "explainer", "story", "comparison", "board"],
            "bench-note" => &["tutorial", "explainer", "card", "text", "board"],
            "glow-line" => &["tutorial", "explainer", "text", "number", "glow"],
            "glow-proof" => &["tutorial", "explainer", "picture", "proof", "glow"],
            "this-or-that" => &["tutorial", "explainer", "story", "comparison", "picture"],
            "pad-buttons" => &["gaming", "controller", "buttons", "tutorial"],
            "proof-around" => &["tutorial", "explainer", "story", "picture", "proof"],
            "profile-card" => &["story", "explainer", "person", "name", "number"],
            "table" => &["tutorial", "explainer", "table", "comparison"],
            "crossed-out" => &["tutorial", "explainer", "story", "list"],
            "share-grid" => &["tutorial", "explainer", "story", "number", "share"],
            "in-and-out" => &["tutorial", "explainer", "ai", "picture", "flow"],
            "video-page" => &["any", "overlay", "like", "subscribe"],
            "website" => &[
                "tutorial",
                "explainer",
                "story",
                "website",
                "page",
                "picture",
            ],
            _ => &[],
        }
    }

    pub fn html(&self) -> &'static str {
        self.files
            .iter()
            .find(|(path, _)| *path == super::ENTRY)
            .map_or("", |(_, html)| html)
    }

    /// What it declares: every template lays itself out at 16:9, 9:16 and in a split part;
    /// its verbs are the ones its script calls.
    pub fn manifest(&self) -> super::Manifest {
        super::Manifest {
            layouts: crate::style::parts::LAYOUTS
                .iter()
                .map(|l| l.to_string())
                .collect(),
            ..Default::default()
        }
        .with_verbs_of(self.html())
    }
}

/// What a graphic's sound is (AUTO-4): one sound of the library, or for a verdict the busted or
/// confirmed one used least so far (by its `result`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundPick {
    One(&'static str),
    Verdict,
}

/// The sound a template brings and how it plays (AUTO-4): the app places it, the agent picks none.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    /// What it is for. A style may give the role a sound of its own (`Style.sound.cues`).
    pub role: &'static str,
    pub pick: SoundPick,
    /// How long after the graphic starts the sound's loudest moment lands.
    pub lands_us: u64,
    /// Its level, under the voice.
    pub gain_db: f32,
}

/// Under the voice: a verdict and the biggest hits less so.
pub const SOUND_DB: f32 = -8.0;
pub const HIT_DB: f32 = -4.0;

const fn one(role: &'static str, id: &'static str, lands_ms: u64, gain_db: f32) -> Option<Sound> {
    Some(Sound {
        role,
        pick: SoundPick::One(id),
        lands_us: lands_ms * 1000,
        gain_db,
    })
}
const CARD: Option<Sound> = one("in", "whoosh-soft", 150, SOUND_DB);
const OVER: Option<Sound> = one("pop", "pop-up", 100, SOUND_DB);
const ASK: Option<Sound> = one("click", "click-soft", 1100, SOUND_DB);

/// Every template's sound, by name; `None` for one that is part of the picture (a progress
/// bar). `blank` is not here: a graphic of the agent's own takes [`own_sound`].
const SOUNDS: &[(&str, Option<Sound>)] = &[
    ("title", CARD),
    ("website", CARD),
    ("step", CARD),
    ("shortcut", CARD),
    ("key-point", CARD),
    ("recap", CARD),
    ("end-card", CARD),
    ("timeline-cut", CARD),
    ("prompt-reply", CARD),
    ("count-up", CARD),
    ("before-after", CARD),
    ("app-click", CARD),
    ("steps-link", CARD),
    ("items-stack", CARD),
    ("headline", CARD),
    ("quote", CARD),
    ("rank", CARD),
    ("verdict", CARD),
    ("bars", CARD),
    ("dates", CARD),
    ("chart", CARD),
    ("picture", CARD),
    // A scene, not a card: its sounds come from what happens in it.
    ("stickman", None),
    ("scene-title", CARD),
    ("device", CARD),
    ("levels", CARD),
    ("labelled-picture", CARD),
    ("video-map", CARD),
    ("glow-path", CARD),
    ("glow-line", CARD),
    ("glow-proof", CARD),
    ("bench-board", CARD),
    ("bench-compare", CARD),
    ("bench-note", CARD),
    ("this-or-that", CARD),
    ("proof-around", CARD),
    ("profile-card", CARD),
    ("table", CARD),
    ("crossed-out", CARD),
    ("share-grid", CARD),
    ("in-and-out", CARD),
    ("myth-card", one("hit", "hit-soft", 100, SOUND_DB)),
    (
        "myth-verdict",
        Some(Sound {
            role: "verdict",
            pick: SoundPick::Verdict,
            lands_us: 200_000,
            gain_db: HIT_DB,
        }),
    ),
    (
        "check-verdict",
        Some(Sound {
            role: "verdict",
            pick: SoundPick::Verdict,
            lands_us: 200_000,
            gain_db: HIT_DB,
        }),
    ),
    // Their bands, rays or charge cover the frame then: the cut is under them.
    (
        "swoosh-title",
        one("transition", "whoosh-heavy", 600, SOUND_DB),
    ),
    (
        "energy-burst",
        one("transition", "whoosh-punchy", 280, SOUND_DB),
    ),
    ("flash-cut", one("transition", "whoosh-fast", 230, SOUND_DB)),
    ("lightning", one("hit", "thunder-crack", 330, HIT_DB)),
    ("scratch-hit", one("fail", "glitch", 60, SOUND_DB)),
    ("sticker", one("pop", "pop", 100, SOUND_DB)),
    ("arrow", one("whoosh", "whoosh-short", 200, SOUND_DB)),
    ("like", ASK),
    ("subscribe", ASK),
    ("comment", ASK),
    ("follow", ASK),
    ("share", ASK),
    ("next-video", OVER),
    ("channel-name", OVER),
    ("socials", OVER),
    ("pad-buttons", OVER),
    ("video-page", OVER),
    ("progress-bar", None),
];

/// The roles templates' sounds play, a verdict's as `busted` and `confirmed`.
pub fn sound_roles() -> Vec<&'static str> {
    let mut roles: Vec<&str> = SOUNDS
        .iter()
        .filter_map(|(_, s)| s.map(|s| s.role))
        .filter(|r| *r != "verdict")
        .chain(["busted", "confirmed"])
        .collect();
    roles.sort_unstable();
    roles.dedup();
    roles
}

/// The sound of a graphic of the agent's own: a pop for one over the picture, else a soft whoosh.
pub fn own_sound(html: &str) -> Sound {
    if super::is_overlay(html) { OVER } else { CARD }.expect("both are sounds")
}

macro_rules! template {
    ($name:literal, $label:literal, $length_ms:literal, $description:literal) => {
        Template {
            name: $name,
            label: $label,
            description: $description,
            length_us: $length_ms * 1000,
            files: &[(
                "index.html",
                include_str!(concat!("../../graphics/templates/", $name, "/index.html")),
            )],
        }
    };
}

static TEMPLATES: &[Template] = &[
    template!(
        "title",
        "Section title",
        4000,
        "A chapter or section opener: a small line above, the title, a subtitle."
    ),
    template!(
        "step",
        "Step card",
        4000,
        "\"Step 3 of 5\" with a big number, the step's title and a detail line."
    ),
    template!(
        "shortcut",
        "Keyboard shortcut",
        4000,
        "Keycaps for a shortcut (Ctrl+Shift+P) that press down, with what it does."
    ),
    template!(
        "key-point",
        "Key point",
        5000,
        "One statement to remember on a card, with a label and an optional detail."
    ),
    template!(
        "recap",
        "Recap checklist",
        6000,
        "A title and up to six items ticked off one by one."
    ),
    template!(
        "end-card",
        "End card",
        6000,
        "Thanks, a call to action, the channel and what's next. Holds to the end."
    ),
    template!(
        "timeline-cut",
        "Timeline, gaps closed",
        6000,
        "Shows a cut: a timeline's silent gaps close up on `cue` and its length goes from \
         `before` to `after`. For cutting silence, pauses or retakes."
    ),
    template!(
        "prompt-reply",
        "Prompt and reply",
        8000,
        "Shows a prompt typed into a chat, sent on `cue`, and the reply streaming in. For what \
         the speaker asks an agent or app, in their words."
    ),
    template!(
        "count-up",
        "Number count-up",
        5000,
        "A spoken number as the hero: its digits roll up from `cue` and land on it, with a \
         label, a prefix or suffix (a currency, a unit) and a line under it."
    ),
    template!(
        "before-after",
        "Before and after",
        6000,
        "Shows a change: one card holds the before; on `cue` a line sweeps across and leaves the \
         after in the same frame. For a result, a fix, two states compared."
    ),
    template!(
        "app-click",
        "App click",
        6000,
        "Shows an action in an app sketch: the cursor moves to a named button, clicks it on \
         `cue`, and the result appears. For \"click Join\", \"press Run\"."
    ),
    template!(
        "steps-link",
        "Steps, linked",
        6000,
        "Shows a flow: up to five steps appear from `cue`, each joined to the last by a line \
         as it is reached. For \"first this, then that\": how a process goes."
    ),
    template!(
        "items-stack",
        "Items, stacked",
        6000,
        "Shows what adds up: up to five items land one on another from `cue` and build a \
         stack, with a line under it. For \"on top of that, you also get\"."
    ),
    template!(
        "headline",
        "News headline",
        6000,
        "What happened, set as a front page: a kicker, a heavy rule, the headline with one \
         word (`emphasis`) in the accent's italic, a deck and a source tag; on `cue` a rule \
         strikes under that word. For the opening and each new turn of a story."
    ),
    template!(
        "quote",
        "Quote from a source",
        6000,
        "A report's or statement's own words with who wrote them; on `cue` a marker sweeps \
         behind the words that matter (`highlight`) and a note lands beside them. For \"the \
         report says\"."
    ),
    template!(
        "rank",
        "Ranking place",
        3000,
        "One place of a countdown (#5 to #1): the place big, \"3 of 5\" with a bar that fills \
         as the count nears #1, the moment's title and a detail. Before each moment of a \
         ranking."
    ),
    template!(
        "verdict",
        "Claim and verdict",
        6000,
        "A claim with up to three lines of evidence (split by |); on `cue` a stamp lands \
         across it with the verdict (Confirmed, False, Unproven). For a claim the story tests."
    ),
    template!(
        "myth-card",
        "Myth card",
        5000,
        "Gaming: a crumpled paper ball unfolds into a tilted card beside the action, a tab on \
         top (`label`, \"Myth #1\") and the myth (`title`) typed on as it is said (graphic_add \
         fills `spoken`). `look` strip: number and claim on two lines on top of the game, until \
         the verdict (shorts). Covers part of the frame and comes in by itself. At each myth's \
         start."
    ),
    template!(
        "myth-verdict",
        "Myth verdict stamp",
        3000,
        "Gaming: the verdict (`verdict`) slams onto the middle of the frame in huge game-logo \
         letters over a sunset, `label` (\"Myth #1\") on a slab above it, the frame's edges lit; \
         `result` busted (accents) or confirmed (good colour). Comes in and leaves by itself. \
         On the verdict's word."
    ),
    template!(
        "swoosh-title",
        "Swoosh title wipe",
        1750,
        "Gaming: three curved bands sweep over the whole frame onto a sunset with palms, the \
         number of `title` (\"Μύθος #1\" or \"Myth #1\") slams in huge with its word on a slab, \
         and the bands curve away to show the next shot. Put it on a cut, 0.6 s before it: the \
         cut hides behind it. Comes in and leaves by itself."
    ),
    template!(
        "check-verdict",
        "Blinking check or cross",
        1600,
        "Gaming: a big hand-drawn check (`result` confirmed) or cross (busted) blinks then \
         holds, `at` right, left or middle. Pair it with a backdrop_flash effect. Comes in and \
         leaves by itself. On the word that settles it."
    ),
    template!(
        "sticker",
        "Reaction sticker",
        1600,
        "Gaming: a big drawn `reaction` (laugh, cry, shock, sweat, skull, fire) or a `picture` \
         (its file in the graphic) pops on with a word under it (`text`; alone, the word is \
         the sticker), `at` right, left or middle. Comes in and leaves by itself. On a joke, a \
         fail or a shock."
    ),
    template!(
        "lightning",
        "Lightning strike",
        900,
        "Gaming: branching bolts strike a point (`x`, `y`, percent of the frame) within three \
         frames, flicker, light the frame's edges and die. `strikes` 1 to 3 (the last on the \
         point), `strength`, `glow` its colour, `seed` its shape. The last lands 0.33 s \
         in (0.07 s with one strike): put that on a big hit. Comes in and leaves by itself."
    ),
    template!(
        "flash-cut",
        "Flash cut",
        500,
        "Gaming: a very fast transition over a cut: speed lines rush in and out round a flash, \
         or a jagged slash (`look` rays or slash; `glow` its colour). The frame is covered at \
         0.23 s: start it that long before the cut. Comes in and leaves by itself. At most one \
         a second."
    ),
    template!(
        "energy-burst",
        "Energy burst wipe",
        600,
        "Gaming: a drawn transition over a cut: a spark at a point (`x`, `y`, percent) whirls \
         out, its charge covers the frame, then tears open onto the next shot (`glow` its \
         colour). Covered at 0.28 s: start it that long before the cut; `play` open is \
         only the tearing open, for a video's first half second. Comes in and leaves by itself."
    ),
    template!(
        "scratch-hit",
        "Scratch hit",
        800,
        "Gaming: drawn claw marks slash over the whole frame at once, thin to lines and wipe \
         away, to show what is under them (`glow` their colour, red by default). On a fail or a \
         crash, or on the frame a check-verdict cross lands. Comes in and leaves by itself."
    ),
    template!(
        "arrow",
        "Arrow",
        2500,
        "Points at a thing in the picture: its tip at `x`, `y` (percent of the frame), along \
         `angle` (degrees: 0 right, 90 down), in `glow` (red by default), `size` 1 is about a \
         third of the frame's height. Use it while that thing holds still. Comes in and leaves \
         by itself."
    ),
    template!(
        "bars",
        "Comparison bars",
        6000,
        "Up to five rows (\"Label: value\" split by |) whose bars grow to scale on `cue`, one \
         row (`highlight`) in the accent, a unit beside each value. For numbers compared."
    ),
    template!(
        "dates",
        "Dated events",
        6000,
        "Up to five events (\"Date: what happened\" split by |) on an ink rule, across at \
         16:9 and down at 9:16; on `cue` the rule draws through them and each marker lands in \
         turn, one event (`highlight`, its date or words) in the accent. For when things \
         happened."
    ),
    template!(
        "chart",
        "Line chart",
        6000,
        "A number over time: up to twelve points (\"Label: value\" split by |) as one line over \
         a baseline; on `cue` it draws left to right and one point (`highlight`, else the last) \
         lands in the accent with its value and `unit`. For a trend."
    ),
    template!(
        "picture",
        "Picture",
        5000,
        "One picture as a paper prints it: a kicker, the picture as large as the frame allows, \
         a caption under it and a source tag; on `cue` the caption lands. `library` \
         `kind: image` `use` or `draw` into it sets `picture` and `depth` (a slow 3D push). For \n         what something looks like."
    ),
    template!(
        "stickman",
        "Stick figures",
        6000,
        "One to four stick figures on a ground line, drawn from a rig every frame: key poses \
         in time (`moves`), each mouth's shapes (`talk`) and the camera (`camera`), with the \
         line, head, face and way of moving as settings. The `stickman` shot maker of a \
         faceless video writes them from the shot and the voice."
    ),
    template!(
        "scene-title",
        "3D title",
        5000,
        "A section opener with depth: the label, title and subtitle set flat over rounded \
         blocks in the look's colours that turn slowly while the camera drifts in (three.js)."
    ),
    template!(
        "device",
        "Device",
        6000,
        "A picture (a frame of the recording, a screenshot) on a 3D laptop's screen, or a \
         phone's when it is portrait, turning to face the viewer by `cue`; kicker, title and \
         caption beside it. `library` `kind: image` `use` sets `picture`. For \"this is the \
         app\", a result on screen (three.js)."
    ),
    template!(
        "like",
        "Like",
        3000,
        "A thumb that is pressed and fills, with a word beside it."
    ),
    template!(
        "subscribe",
        "Subscribe and bell",
        5000,
        "The channel's name with a subscribe button that is pressed and a bell that rings."
    ),
    template!(
        "comment",
        "Comment",
        3500,
        "A speech bubble with a question for the viewers and where to answer it."
    ),
    template!(
        "follow",
        "Follow",
        3000,
        "The profile's handle, its plus pressed into a tick."
    ),
    template!(
        "share",
        "Share",
        3000,
        "An arrow that flies off to a friend, with a word beside it."
    ),
    template!(
        "next-video",
        "Next video",
        5000,
        "What to watch next: its picture, or a play sign, over its title."
    ),
    template!(
        "channel-name",
        "Channel name",
        4000,
        "A lower third with a name and a line under it."
    ),
    template!(
        "socials",
        "Social handles",
        6000,
        "Up to four places to find the channel, each with its handle."
    ),
    template!(
        "progress-bar",
        "Progress bar",
        10000,
        "A thin line that fills over its own length, with what plays now. Make it as long as the part it measures."
    ),
    template!(
        "levels",
        "Levels",
        6000,
        "Up to four levels as solid 3D blocks, or a podium (`shape`): grey first, each lights \
         up in turn from `cue`, or only one (`only`). For \"there are three levels\", tiers, \
         places."
    ),
    template!(
        "labelled-picture",
        "Labelled picture",
        6000,
        "One picture with short labels round it (\"Words: x, y\", percent of the picture), \
         each joined to its part by a thin line, one by one from `cue`. For \"this part does \
         that\". `library` `kind: image` `use` sets `picture`."
    ),
    template!(
        "video-map",
        "Video map",
        5000,
        "The parts of the video as cards on a road. `current` 0 lays out the whole list, \
         early on; back at each part with its number, the one before is ticked and it lights \
         up on `cue`. The same `parts` each time."
    ),
    template!(
        "glow-path",
        "Glow path",
        5000,
        "Afterglow's map: the video's parts on one lit line, and the glow rises a step on \
         `cue`. With chapters, leave `parts` and `current` out: the app fills them and keeps \
         them right after a cut. `current` 0 shows the whole list."
    ),
    template!(
        "glow-line",
        "Glow line",
        4000,
        "Afterglow's result or key point: one short line (`words`) with one word marked \
         (`emphasis`), a lit line under it on `cue`, `label` above, `detail` below."
    ),
    template!(
        "glow-proof",
        "Glow proof",
        5000,
        "Afterglow's picture: a real screen in a dark window with a line under it. `library` \
         `kind: image` `use` sets `picture`. With chapters, the app shows the step on a bar."
    ),
    template!(
        "bench-board",
        "Bench board",
        5000,
        "Workbench's map and recap: one board with a place for each part of the video, filled \
         as it is explained; the camera goes to the part that starts, whose card lands on `cue`, \
         and stands back at the end. With chapters, leave `parts` and `current` out: the app \
         fills them and keeps them right after a cut. `current` 0 shows the whole board."
    ),
    template!(
        "bench-compare",
        "Bench compare",
        6000,
        "Workbench's comparison: two paper cards (`a`, `b`) whose points (`pointsA`, `pointsB`, \
         one per line, in the same order) land in pairs; `winner` is ringed at `decide`."
    ),
    template!(
        "bench-note",
        "Bench note",
        4500,
        "Workbench's key point: one sentence on a taped card, a marker stripe behind its key \
         word (`emphasis`) on `cue`."
    ),
    template!(
        "this-or-that",
        "This or that",
        6000,
        "Two pictures side by side with a label under each, the second landing on `cue`; \
         `winner` marks the chosen one at `decide`. For two things that exist together (paid \
         or free). `library` `use` copies each file in: set `pictureA` and `pictureB` to its \
         `src`."
    ),
    template!(
        "pad-buttons",
        "Controller buttons",
        4000,
        "Gaming: controller buttons as solid caps over the game, each pressed as it is said \
         (`times`, seconds split by |). `buttons` like \"hold L2 | R2 | L1 + X | up\", `pad` \
         playstation or xbox. Covers part of the frame; comes in and leaves by itself."
    ),
    template!(
        "proof-around",
        "Words with proof around",
        6000,
        "A claim in the middle, one word marked (`emphasis`), and three to six real pictures \
         (`pictures`, their files, one per line) that come out from `cue` and keep moving \
         slowly round it. For \"it works for all of these\"."
    ),
    template!(
        "profile-card",
        "Profile card",
        6000,
        "The person just named: picture, name, handle, up to three numbers and one line with \
         words marked (`highlight`, at `mark`). Real values only, from the user or a source; \
         leave the rest empty."
    ),
    template!(
        "table",
        "Table that fills in",
        7000,
        "A light table whose rows fill in one by one from `cue` as they are explained: \
         `columns` split by |, `rows` one per line with cells split by |, `highlight` the row \
         that stays marked."
    ),
    template!(
        "crossed-out",
        "Crossed out",
        5000,
        "Up to five things crossed out one by one from `cue`, then what is left (`keep`) \
         comes forward. An item is its words, or \"Words: file\" with a picture. For \"you \
         don't need any of these\"."
    ),
    template!(
        "share-grid",
        "One in a hundred",
        5000,
        "A grid of `total` tiles; on `cue` the `lit` ones light up and the rest go dark, with \
         \"1 in 100\" beside it. For \"one in a hundred\", \"nine out of ten\"."
    ),
    template!(
        "in-and-out",
        "In, tool, out",
        6000,
        "What goes in slides into the tool on `cue` and the result comes out at `done`: \
         `pictureIn`, `tool`, `pictureOut` with their words. For \"I give it this and it \
         makes that\"."
    ),
    template!(
        "video-page",
        "Video page",
        5000,
        "The video itself shrinks into the player of a drawn page, a cursor presses like and \
         subscribe (`ask`) on `cue`, and it grows back. Put in the channel's own name and the \
         video's title. Comes in and leaves by itself."
    ),
    template!(
        "website",
        "Website",
        8000,
        "A public web page in a browser window, its address and the day it was taken in the \
         bar: it scrolls, zooms to the part being talked about and boxes it, and each line \
         read aloud lights up as it is said. `library` `kind: image` `use` with `site` (the \
         address) and `focus` (words on the page) takes the page and sets everything; place \
         it over the words that talk about or read the page first."
    ),
    template!(
        "blank",
        "Blank",
        4000,
        "An empty composition to write from scratch (for agents and hand editing)."
    ),
];

pub fn all() -> &'static [Template] {
    TEMPLATES
}

pub fn find(name: &str) -> Result<&'static Template, String> {
    TEMPLATES.iter().find(|t| t.name == name).ok_or_else(|| {
        format!(
            "There is no graphic template \"{name}\" (there are: {})",
            TEMPLATES
                .iter()
                .map(|t| t.name)
                .collect::<Vec<_>>()
                .join(", ")
        )
    })
}

/// What the Graphics tab and agents see of a template.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplateView {
    pub name: String,
    pub label: String,
    /// Its one job ([`Template::job`]).
    pub job: String,
    /// [`Template::group`].
    pub group: String,
    pub description: String,
    pub tags: Vec<String>,
    pub length_us: u64,
    pub variables: Vec<super::VariableDecl>,
}

impl TemplateView {
    /// Whether every word of `query` is in its name, label, tags or description.
    pub fn matches(&self, query: &str) -> bool {
        super::library::has_words(
            &[
                &self.name,
                &self.label,
                &self.job,
                &self.description,
                &self.tags.join(" "),
            ],
            query,
        )
    }
}

pub fn views() -> Vec<TemplateView> {
    TEMPLATES
        .iter()
        .map(|t| TemplateView {
            name: t.name.into(),
            label: t.label.into(),
            job: t.job().into(),
            group: t.group().into(),
            description: t.description.into(),
            tags: t.tags().iter().map(|t| t.to_string()).collect(),
            length_us: t.length_us,
            variables: super::parse_declarations(t.html()).unwrap_or_default(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// AUTO-4: every template names its own sound, so a new one can't come in on a default.
    #[test]
    fn every_template_names_its_sound() {
        for template in all().iter().filter(|t| t.name != "blank") {
            let named = SOUNDS.iter().filter(|(n, _)| *n == template.name).count();
            assert_eq!(named, 1, "{} names its sound once", template.name);
        }
        for (name, _) in SOUNDS {
            assert!(find(name).is_ok(), "{name} is a template");
        }
    }

    /// A full card draws the style's own ground behind it (Afterglow's glow, a texture), never
    /// a flat colour of its own: `aero-light` on its back, or `var(--ground)` there.
    #[test]
    fn every_card_draws_the_styles_ground() {
        for template in all() {
            let html = template.files[0].1;
            let Some(at) = html.find("<div id=\"card-back\"") else {
                continue;
            };
            let tag = &html[at..at + html[at..].find('>').unwrap()];
            let css = html
                .find("#card-back {")
                .map(|at| &html[at..at + html[at..].find('}').unwrap()])
                .unwrap_or("");
            assert!(
                tag.contains("aero-light") || css.contains("var(--ground)"),
                "{} draws a flat back instead of the style's ground",
                template.name
            );
        }
    }

    /// KIT-14: three groups, and what a preset's kinds name is on the Graphics page.
    #[test]
    fn every_graphic_a_preset_names_is_in_its_group() {
        let group = |name: &str| find(name).unwrap().group();
        for (preset, wanted) in [
            (crate::preset::DEFAULT, "teaching"),
            (crate::preset::FACELESS_LONG, "teaching"),
            (crate::preset::FACELESS_SHORT, "teaching"),
            (crate::preset::GTA6, "gaming"),
        ] {
            let preset = crate::preset::builtin()
                .into_iter()
                .find(|p| p.name == preset)
                .unwrap();
            assert!(!preset.kinds.is_empty());
            for name in preset.kinds.iter().flat_map(|k| &k.graphics) {
                assert_eq!(group(name), wanted, "{name}");
            }
        }
        let overlays = all().iter().filter(|t| t.group() == "overlay").count();
        assert_eq!(overlays, 9);
        assert_eq!(
            ["headline", "quote", "rank", "arrow"].map(group),
            ["teaching"; 4]
        );
    }

    /// KIT-15: a new template names a job of its own.
    #[test]
    fn every_template_does_a_job_no_other_does() {
        let mut jobs = std::collections::HashMap::new();
        for template in all() {
            let job = template.job();
            assert!(!job.is_empty(), "give {} a job", template.name);
            if let Some(other) = jobs.insert(job, template.name) {
                panic!("{} and {other} both \"{job}\"", template.name);
            }
        }
    }
}
