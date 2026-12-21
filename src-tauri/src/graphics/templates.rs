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
         fills `spoken`). Covers part of the frame and comes in by itself. At each myth's \
         start."
    ),
    template!(
        "myth-verdict",
        "Myth verdict stamp",
        3000,
        "Gaming: a stamp slams onto the middle of the frame with a sunset badge, stars and the \
         verdict (`verdict`); `result` busted (accent gradient) or confirmed (good colour). \
         Comes in and leaves by itself. On the verdict's word."
    ),
    template!(
        "swoosh-title",
        "Swoosh title wipe",
        1400,
        "Gaming: three curved bands sweep over the whole frame, a title (`title`, \"Μύθος #1\" \
         or \"Myth #1\") spins in, and the bands curve away to show the next shot. Put it on \
         a cut: the cut hides behind it. Comes in and leaves by itself."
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
        "Gaming: a reaction picture (`picture`, its file in the graphic) on a white sticker \
         pops on with a word under it (`text`; alone, the word is the sticker), `at` right, \
         left or middle. Comes in and leaves by itself. On a joke, a fail or a shock."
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
    pub description: String,
    pub length_us: u64,
    pub variables: Vec<super::VariableDecl>,
}

pub fn views() -> Vec<TemplateView> {
    TEMPLATES
        .iter()
        .map(|t| TemplateView {
            name: t.name.into(),
            label: t.label.into(),
            description: t.description.into(),
            length_us: t.length_us,
            variables: super::parse_declarations(t.html()).unwrap_or_default(),
        })
        .collect()
}
