//! The two kinds of vertical video, as the app's two tabs have them. **Clips** are cut from the
//! edited video (the Clips tab); **shorts** are made from a take the user recorded for them,
//! with the video's footage and graphics under it (the Shorts tab). Both are a
//! [`crate::shorts::Short`] (a short has a `take`); each tool here works on its own kind only
//! and names the other's tool when given the wrong one. Making a short is `short_from_take` and
//! what plays under it `short_footage` (in `actions`).
use super::actions::{applied, opened, plural};
use super::tools::{clock, params, schema, text, with_reader, Ctx, Output, ToolDef};
use crate::commands::{self, transcript as tc};
use crate::shorts::Short;
use crate::transcript::speech::{span, Speech, Voice};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

pub static TOOLS: [ToolDef; 2] = [
    ToolDef {
        name: "clips",
        description: "Clips: vertical clips (9:16) cut from the edited video, the Clips tab \
            (shorts made from a take are `shorts`). `op`: `list` (the default, changes \
            nothing) lists them: id, title, where they play in the video, length. `create` \
            with `title`, `fromWord`, `toWord` (word ids from `transcript_get`) and `reason`: \
            a clip of those words, in the look of the clips made so far; its layout sections \
            are picked unless `scenes: false`; 3 s to 3 min, 20-60 s works best. `find`: the \
            app's AI pass picks ideas (a stretch or gathered pieces) and adds them (it \
            needs the user's AI key; when you can read the transcript, pick them yourself \
            with `create`). `range` with `clip`, \
            `fromWord` and `toWord`: it plays those words instead. `rename` with `clip` and \
            `title`; `remove` with `clip`. Each change is one undo step. Idea first: `create` \
            with `idea` and `pieces` (`[{fromWord, toWord}]`, from anywhere, in play order) \
            gathers a clip that serves one idea; `add` with `clip` and `pieces` plays more \
            after it (`piece`: as that piece, the rest after it); `trim` with `clip`, `piece` and \
            new words or times changes that piece only; `arrange` with `clip` and `order` \
            (piece numbers) reorders or drops pieces. A clip keeps its own timeline: after the video's edit changes, `resync` \
            with `clip` takes the video's cuts again (each piece's; its own cuts go). \
            Gameplay: pieces by time (`fromUs`/`toUs`) where nothing is said; `frame` with \
            `clip` (and `piece`) and `focusX`/`focusY`/`zoom` keeps a HUD out; `stack` with \
            `title`, two `pieces` and `alignUs` makes a clip of them stacked, in step. \
            Only when the user asks for versions: `versions` with `clip`, hooks as `pieces` \
            and/or `palettes` makes every hook in every palette over the clip's body (two and two \
            make four); `remove` with a version's key.",
        schema: schema::<ClipsArgs>,
        read_only: false,
        run: clips,
    },
    ToolDef {
        name: "shorts",
        description: "Shorts made from a take, the Shorts tab: a new recording of the user \
            retelling part of the video, with the video's footage and graphics under it (clips \
            cut from the video are `clips`). `op`: `list` (the default, changes nothing) lists \
            them: id, title, length, the take's camera and voice, how much plays under it. \
            `rename` with `short` and `title`; `remove` with `short`. One undo step each. A new \
            one is `short_from_take`; what plays under it is `short_footage`.",
        schema: schema::<ShortsArgs>,
        read_only: false,
        run: shorts,
    },
];

/// Which of the two kinds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Cut from the video.
    Clip,
    /// Made from a take.
    Short,
}

impl Kind {
    fn of(short: &Short) -> Self {
        if short.take.is_some() {
            Kind::Short
        } else {
            Kind::Clip
        }
    }

    fn noun(self) -> &'static str {
        match self {
            Kind::Clip => "clip",
            Kind::Short => "short",
        }
    }

    fn how(self) -> &'static str {
        match self {
            Kind::Clip => "cut from the video",
            Kind::Short => "made from a take",
        }
    }

    /// The tool for this kind, as the agent knows it.
    fn tool(self) -> &'static str {
        match self {
            Kind::Clip => "`clips`",
            Kind::Short => "`shorts`",
        }
    }
}

/// A short or clip by its id or title, of either kind.
pub(super) fn named(ctx: &Ctx, wanted: &str) -> Result<Short, String> {
    with_reader(ctx.state, |reader| {
        let shorts = &reader.document().shorts;
        shorts
            .iter()
            .find(|s| s.id == wanted)
            .or_else(|| {
                shorts
                    .iter()
                    .find(|s| s.title.eq_ignore_ascii_case(wanted.trim()))
            })
            .cloned()
            .ok_or_else(|| format!("No short or clip {wanted}: `shorts` and `clips` list them"))
    })
}

/// [`named`], or a version by its key (`clip-12~v2`, VAR-1) built as a short of its own: for
/// tools that only read a short (its words, captions, check). Its id is the key.
pub(super) fn named_or_version(ctx: &Ctx, wanted: &str) -> Result<Short, String> {
    if !wanted.contains(crate::shorts::VERSION_MARK) {
        return named(ctx, wanted);
    }
    let (id, version) = wanted
        .trim()
        .split_once(crate::shorts::VERSION_MARK)
        .unwrap_or_default();
    let clip = named(ctx, id)?;
    let key = format!("{}{}{version}", clip.id, crate::shorts::VERSION_MARK);
    with_reader(ctx.state, |reader| {
        crate::shorts::find(reader.document(), &key)
            .map(std::borrow::Cow::into_owned)
            .map_err(|why| format!("{why}: `clips` with `op: versions` and `clip` lists them"))
    })
}

/// A short or clip of `kind` by its id or title; one of the other kind says which tool has it.
pub(super) fn named_of(ctx: &Ctx, wanted: &str, kind: Kind) -> Result<Short, String> {
    let short = named(ctx, wanted)?;
    let is = Kind::of(&short);
    if is != kind {
        return Err(format!(
            "\"{}\" is a {} ({}), not a {} ({}): {} works on it",
            short.title,
            is.noun(),
            is.how(),
            kind.noun(),
            kind.how(),
            is.tool()
        ));
    }
    Ok(short)
}

/// The project's shorts of `kind`, with where they play and their length filled in.
fn of_kind(ctx: &Ctx, kind: Kind) -> Result<Vec<Short>, String> {
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        let mut shorts: Vec<Short> = document
            .shorts
            .iter()
            .filter(|s| Kind::of(s) == kind)
            .cloned()
            .collect();
        crate::shorts::attach_edited(&mut shorts, document);
        Ok(shorts)
    })
}

fn length(short: &Short) -> String {
    match short.length_us {
        Some(us) => format!("{:.1} s", us as f64 / 1e6),
        None => "its ends were cut from the video".into(),
    }
}

/// Saves `shorts` as the project's, one undo step.
fn save(ctx: &Ctx, before: &super::actions::Open, shorts: Vec<Short>) -> Result<(), String> {
    commands::project_shorts_set_impl(ctx.state, before.handle.clone(), before.revision, shorts)
        .map(|_| ())
}

/// The project's shorts with `id` changed by `change` (which returns its line).
fn change(
    ctx: &Ctx,
    id: &str,
    change: impl FnOnce(&mut Vec<Short>, usize) -> Result<String, String>,
) -> Result<(Vec<Short>, String), String> {
    with_reader(ctx.state, |reader| {
        let mut shorts = reader.document().shorts.clone();
        let index = shorts
            .iter()
            .position(|s| s.id == id)
            .ok_or("That short no longer exists")?;
        let line = change(&mut shorts, index)?;
        Ok((shorts, line))
    })
}

fn new_title(title: Option<&str>) -> Result<String, String> {
    title
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| t.chars().take(60).collect())
        .ok_or_else(|| "Give `title` (under 60 characters, also the file name)".into())
}

// ---------------------------------------------------------------------------------------
// Clips

/// The most stretches one clip gathers.
const MAX_PIECES: usize = 12;

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ClipsOp {
    /// List the clips (changes nothing).
    #[default]
    List,
    /// A new clip of the words `fromWord` to `toWord`.
    Create,
    /// The app's AI pass finds moments and adds them as clips; past 30 minutes (a stream) it
    /// reads 20-minute parts, up to 3 clips each.
    Find,
    /// `clip` plays the words `fromWord` to `toWord` instead.
    Range,
    /// `clip` plays `pieces` (or `fromWord` to `toWord`) after what it plays now.
    Add,
    /// `clip` plays its pieces in `order`.
    Arrange,
    /// `piece` of `clip` plays `fromWord` to `toWord` (or `fromUs` to `toUs`) instead.
    Trim,
    /// `clip` takes the video's cuts again.
    Resync,
    /// `clip` gets the title `title`.
    Rename,
    /// Remove `clip`.
    Remove,
    /// Where the speaker gets loud or reacts (changes nothing): ideas to start from.
    Lively,
    /// `clip`'s myths numbered 1, 2, 3 in its own order (create, add and arrange do it).
    Number,
    /// `clip`'s screen (or a `piece`'s) framed by hand: `focusX`, `focusY`, `zoom`.
    Frame,
    /// A new clip of two `pieces` stacked, lined up on `alignUs`.
    Stack,
    /// Versions of `clip` (VAR-1): each hook in `pieces` with each of `palettes`, over its
    /// body; neither lists them (changes nothing).
    Versions,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClipsArgs {
    /// list (default), create, find, range, add, trim, arrange, resync, rename, remove, lively,
    /// frame, stack or versions.
    #[serde(default)]
    pub op: ClipsOp,
    /// range, add, trim, arrange, resync, rename, remove: the clip's id or title.
    #[serde(default)]
    pub clip: Option<String>,
    /// create, rename: the title (under 60 characters, also the file name).
    #[serde(default)]
    pub title: Option<String>,
    /// create, range: the first and last word, ids from `transcript_get`.
    #[serde(default)]
    pub from_word: Option<String>,
    #[serde(default)]
    pub to_word: Option<String>,
    /// create: a stretch by time instead of words (edited microseconds), for play with no
    /// speech.
    #[serde(default)]
    pub from_us: Option<u64>,
    #[serde(default)]
    pub to_us: Option<u64>,
    /// A piece's number (from 1). frame: absent is the whole clip. trim: the one to change. add:
    /// where the new one goes; absent is the end.
    #[serde(default)]
    pub piece: Option<usize>,
    /// frame: the point to centre on, 0-1 across and down the picture, and how close (1 to
    /// 3), to keep a game's HUD out. None of the three: framing removed.
    #[serde(default)]
    pub focus_x: Option<f32>,
    #[serde(default)]
    pub focus_y: Option<f32>,
    #[serde(default)]
    pub zoom: Option<f32>,
    /// stack: a moment in each of the two pieces (edited microseconds) that play together.
    /// Default: their starts.
    #[serde(default)]
    pub align_us: Vec<u64>,
    /// create: why it works on its own, in a sentence (shown in the Clips tab).
    #[serde(default)]
    pub reason: Option<String>,
    /// create: what the clip is about, the premise its pieces serve (shown in the Clips tab).
    #[serde(default)]
    pub idea: Option<String>,
    /// create, add: stretches from anywhere in the video, in the order they play, instead of
    /// `fromWord`/`toWord`. Each must still be in the edit.
    #[serde(default)]
    pub pieces: Vec<PieceArg>,
    /// arrange: the pieces' numbers (from 1, as `list` shows them) in the order they play; one
    /// left out is removed.
    #[serde(default)]
    pub order: Vec<usize>,
    /// create: open on its loudest sentence, or the loudest 3 s of a sentence over 6 s (moved to
    /// the front).
    #[serde(default)]
    pub hook: Option<bool>,
    /// create: pick its layout sections right away. Default true.
    #[serde(default)]
    pub scenes: Option<bool>,
    /// Only this sound's words. Default: everything said in the edit.
    #[serde(default)]
    pub stream: Option<String>,
    /// versions: colours parts (names from `library` `kind: style` `op: part`), each worn by every hook's version.
    #[serde(default)]
    pub palettes: Vec<String>,
}

/// One stretch of a clip gathered from anywhere: words, or a time range (edited
/// microseconds) for play with no speech.
#[derive(Deserialize, JsonSchema, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct PieceArg {
    #[serde(default)]
    pub from_word: Option<String>,
    #[serde(default)]
    pub to_word: Option<String>,
    #[serde(default)]
    pub from_us: Option<u64>,
    #[serde(default)]
    pub to_us: Option<u64>,
}

/// A stretch asked for: by its first and last word, or by edited time.
#[derive(Clone, PartialEq, Debug)]
enum Stretch {
    Words(String, String),
    Time(u64, u64),
}

impl Stretch {
    fn of(
        words: (&Option<String>, &Option<String>),
        time: (Option<u64>, Option<u64>),
    ) -> Result<Self, String> {
        match (words, time) {
            ((Some(a), Some(b)), (None, None)) => Ok(Stretch::Words(a.clone(), b.clone())),
            ((None, None), (Some(a), Some(b))) if b > a => Ok(Stretch::Time(a, b)),
            ((None, None), (Some(_), Some(_))) => Err("`toUs` must come after `fromUs`".into()),
            _ => Err(
                "Give `fromWord` and `toWord` (word ids from `transcript_get`), or \
                      `fromUs` and `toUs`"
                    .into(),
            ),
        }
    }

    fn label(&self) -> String {
        match self {
            Stretch::Words(a, b) => span(a, b),
            Stretch::Time(a, b) => format!("{}-{}", clock(*a), clock(*b)),
        }
    }

    /// The recordings it plays and its stretch of each one's own time, in play order: one for
    /// words; for a stretch by time, one for every recording it runs over (`asset` where more
    /// than one plays).
    fn sources(
        &self,
        reader: &crate::project::ProjectReader,
        speech: Option<&Speech>,
        asset: &str,
    ) -> Result<Vec<(String, u64, u64)>, String> {
        let document = reader.document();
        match self {
            Stretch::Words(from, to) => {
                let speech = speech.ok_or("Nothing is transcribed: give pieces by time")?;
                Ok(vec![word_span(document, speech, from, to)?])
            }
            Stretch::Time(from, to) => crate::shorts::recordings_over(document, asset, *from, *to)
                .ok_or_else(|| format!("{}: no recording plays all of it", self.label())),
        }
    }

    /// Its stretch of the edited video.
    fn edited(
        &self,
        reader: &crate::project::ProjectReader,
        speech: Option<&Speech>,
    ) -> Result<(u64, u64), String> {
        match self {
            Stretch::Time(a, b) => Ok((*a, *b)),
            Stretch::Words(from, to) => {
                let document = reader.document();
                let speech = speech.ok_or("Nothing is transcribed: give pieces by time")?;
                let (asset, a, b) = word_span(document, speech, from, to)?;
                crate::shorts::edited_span(&document.asset_clock(&asset), a, b)
                    .ok_or_else(|| format!("{}: a word at one end was cut", self.label()))
            }
        }
    }
}

/// The stretches `args` asks for: its pieces, else its one stretch.
fn stretches(args: &ClipsArgs) -> Result<Vec<Stretch>, String> {
    if args.pieces.is_empty() {
        return Ok(vec![Stretch::of(
            (&args.from_word, &args.to_word),
            (args.from_us, args.to_us),
        )?]);
    }
    args.pieces
        .iter()
        .map(|p| Stretch::of((&p.from_word, &p.to_word), (p.from_us, p.to_us)))
        .collect()
}

/// The speech words are found in (needed only when a stretch is words) and the recording a
/// stretch by time takes where several play.
fn speech_and_asset(
    ctx: &Ctx,
    stream: Option<&str>,
    wanted: &[Stretch],
) -> Result<(Option<Speech>, String), String> {
    let words = wanted.iter().any(|s| matches!(s, Stretch::Words(..)));
    let speech = match super::actions::speech(ctx, stream) {
        Err(why) if words || stream.is_some() => return Err(why),
        read => read.ok(),
    };
    let asset = with_reader(ctx.state, |reader| {
        let document = reader.document();
        document
            .clock_asset(None)
            .map(str::to_string)
            .or_else(|| {
                let speech = speech.as_ref()?;
                let voice = speech.read_voices().next()?;
                Some(voice.asset.clone())
            })
            .ok_or_else(|| "The project has no recording".to_string())
    })?;
    Ok((speech, asset))
}

fn clips(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ClipsArgs = params(args)?;
    match args.op {
        ClipsOp::List => list_clips(ctx),
        ClipsOp::Create => numbered(ctx, None, |ctx| create_clip(ctx, args)),
        ClipsOp::Find => find_clips(ctx, args),
        ClipsOp::Lively => lively(ctx, args),
        ClipsOp::Add => numbered(ctx, args.clip.clone(), |ctx| add_to_clip(ctx, args)),
        ClipsOp::Trim => numbered(ctx, args.clip.clone(), |ctx| trim_clip(ctx, args)),
        ClipsOp::Arrange => numbered(ctx, args.clip.clone(), |ctx| arrange_clip(ctx, args)),
        ClipsOp::Number => {
            let before = opened(ctx)?;
            let wanted = args
                .clip
                .as_deref()
                .ok_or("Give `clip`: its id or title (`clips` lists them)")?;
            let clip = named_of(ctx, wanted, Kind::Clip)?;
            let line = number(ctx, &clip)?
                .unwrap_or_else(|| "Its myths already count 1, 2, 3.".to_string());
            text(applied(ctx, "clips", &before, vec![line])?)
        }
        ClipsOp::Frame => frame_clip(ctx, args),
        ClipsOp::Stack => stack_clip(ctx, args),
        ClipsOp::Versions => versions(ctx, args),
        ClipsOp::Remove
            if args
                .clip
                .as_deref()
                .is_some_and(|c| c.contains(crate::shorts::VERSION_MARK)) =>
        {
            remove_versions(ctx, args.clip.as_deref().unwrap_or_default())
        }
        ClipsOp::Range | ClipsOp::Resync | ClipsOp::Rename | ClipsOp::Remove => {
            change_clip(ctx, args)
        }
    }
}

// ---------------------------------------------------------------------------------------
// Versions (VAR-1)

/// `clip`'s versions: made from its `pieces` (the hooks) and `palettes`, every hook in every
/// palette, in place of the ones it had; with neither, listed.
fn versions(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let wanted = args
        .clip
        .as_deref()
        .ok_or("Give `clip`: its id or title (`clips` lists them)")?;
    let clip = named(ctx, wanted)?;
    if args.pieces.is_empty() && args.palettes.is_empty() {
        return text(version_lines(ctx, &clip)?.join("\n"));
    }
    if clip.take.is_some() && !args.pieces.is_empty() {
        return Err(format!(
            "\"{}\" is a short made from a take: its versions take other `palettes`, not \
             hooks from the video",
            clip.title
        ));
    }
    let before = opened(ctx)?;
    let asked: Vec<Stretch> = args
        .pieces
        .iter()
        .map(|p| Stretch::of((&p.from_word, &p.to_word), (p.from_us, p.to_us)))
        .collect::<Result<_, _>>()?;
    let (speech, asset) = if asked.is_empty() {
        (None, String::new())
    } else {
        speech_and_asset(ctx, args.stream.as_deref(), &asked)?
    };
    let palettes: Vec<(String, String)> = args
        .palettes
        .iter()
        .map(|name| {
            let name = name.trim();
            crate::style::parts::palette(name)
                .map(|p| (p.name.clone(), p.label.to_lowercase()))
                .map_err(|_| format!("No palette \"{name}\": `library` `kind: style` `op: part` lists the colours"))
        })
        .collect::<Result<_, _>>()?;
    let made = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let mut hooks: Vec<Option<(usize, crate::shorts::ShortPiece)>> = Vec::new();
        for (n, stretch) in asked.iter().enumerate() {
            let found = stretch.sources(reader, speech.as_ref(), &asset)?;
            let [(media, a, b)] = found.as_slice() else {
                return Err(format!("Hook {}: one recording must play all of it", n + 1));
            };
            hooks.push(Some((
                n + 1,
                crate::shorts::ShortPiece {
                    media: Some(media.clone()),
                    source_start_us: *a,
                    source_end_us: *b,
                    edited_start_us: None,
                },
            )));
        }
        if hooks.is_empty() {
            hooks.push(None);
        }
        let colours: Vec<Option<&(String, String)>> = if palettes.is_empty() {
            vec![None]
        } else {
            palettes.iter().map(Some).collect()
        };
        let count = hooks.len() * colours.len();
        if count > crate::shorts::MAX_VERSIONS {
            return Err(format!(
                "That is {count} versions; make at most {}",
                crate::shorts::MAX_VERSIONS
            ));
        }
        let mut versions = Vec::with_capacity(count);
        for hook in &hooks {
            for palette in &colours {
                let mut name = Vec::new();
                if let Some((n, _)) = hook {
                    name.push(format!("hook {n}"));
                }
                if let Some((_, label)) = palette {
                    name.push(label.clone());
                }
                let version = crate::shorts::ShortVersion {
                    id: format!("v{}", versions.len() + 1),
                    name: name.join(", "),
                    hook: hook.as_ref().map(|(_, piece)| piece.clone()),
                    palette: palette.map(|(name, _)| name.clone()),
                    length_us: None,
                };
                let short = crate::shorts::version_short(document, &clip, &version)?;
                let length = crate::shorts::short_timeline(document, &short)?.duration_us();
                if !(crate::shorts::MIN_SHORT_US..=crate::shorts::MAX_SHORT_US).contains(&length) {
                    return Err(format!(
                        "Version \"{}\" would be {:.1} s; a clip is 3 s to 3 min",
                        version.name,
                        length as f64 / 1e6
                    ));
                }
                versions.push(version);
            }
        }
        let mut shorts = document.shorts.clone();
        let short = shorts
            .iter_mut()
            .find(|s| s.id == clip.id)
            .ok_or("That clip no longer exists")?;
        let replaced = std::mem::replace(&mut short.versions, versions).len();
        Ok((shorts, replaced))
    })?;
    let (shorts, replaced) = made;
    save(ctx, &before, shorts)?;
    let now = named(ctx, &clip.id)?;
    let mut lines = vec![format!(
        "Made {} of \"{}\"{}. Each is built from it as it plays: a change to it reaches \
         every one.",
        plural(now.versions.len(), "version"),
        now.title,
        if replaced > 0 {
            format!(" in place of its {replaced}")
        } else {
            String::new()
        }
    )];
    lines.extend(version_lines(ctx, &now)?.into_iter().skip(1));
    lines.push(
        "Look at each with `storyboard` or `frame_render` (`short`: its key); `export` with \
         `short` set to a key, or `<clip>~all` for all of them."
            .into(),
    );
    text(applied(ctx, "clips", &before, lines)?)
}

/// `clip`'s versions, a line each: key, name, length.
fn version_lines(ctx: &Ctx, clip: &Short) -> Result<Vec<String>, String> {
    if clip.versions.is_empty() {
        return Ok(vec![format!(
            "\"{}\" has no versions: `versions` with `pieces` (hooks) and/or `palettes` makes \
             them.",
            clip.title
        )]);
    }
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        let mut lines = vec![format!(
            "{} of \"{}\":",
            plural(clip.versions.len(), "version"),
            clip.title
        )];
        for version in &clip.versions {
            let key = crate::shorts::version_key(clip, version);
            let plays = crate::shorts::version_short(document, clip, version)
                .and_then(|s| crate::shorts::short_timeline(document, &s));
            lines.push(match plays {
                Ok(timeline) => format!(
                    "  {key} \"{}\", {:.1} s",
                    version.name,
                    timeline.duration_us() as f64 / 1e6
                ),
                Err(why) => format!("  {key} \"{}\": {why}", version.name),
            });
        }
        Ok(lines)
    })
}

/// Removes a version (`clip-12~v2`) or all of a clip's (`clip-12~all`).
fn remove_versions(ctx: &Ctx, key: &str) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let (id, version) = key
        .split_once(crate::shorts::VERSION_MARK)
        .ok_or("Give the version's key, as `versions` lists it")?;
    let clip = named(ctx, id)?;
    let (shorts, line) = change(ctx, &clip.id, |shorts, i| {
        let versions = &mut shorts[i].versions;
        let had = versions.len();
        versions.retain(|v| version != "all" && v.id != version);
        match had - versions.len() {
            0 => Err(format!(
                "\"{}\" has no version {version}: `versions` lists them",
                clip.title
            )),
            n => Ok(format!(
                "Removed {} of \"{}\".",
                plural(n, "version"),
                clip.title
            )),
        }
    })?;
    save(ctx, &before, shorts)?;
    text(applied(ctx, "clips", &before, vec![line])?)
}

/// Numbers the myths of `clip` in the order it plays them; `None` when they already are.
fn number(ctx: &Ctx, clip: &Short) -> Result<Option<String>, String> {
    let now = opened(ctx)?;
    let done = commands::clip_graphics::project_clip_number_impl(
        ctx.state,
        now.handle,
        now.revision,
        clip.id.clone(),
    )?;
    let Some((_, n)) = done else {
        return Ok(None);
    };
    Ok(Some(format!(
        "Numbered 1, 2, 3 in the clip's order: {} (the video keeps its own numbers).",
        super::actions::plural(n, "graphic")
    )))
}

/// Runs `change` on a gathered clip (`wanted`, or the one it makes) and numbers its myths, as
/// one undo step.
fn numbered(
    ctx: &Ctx,
    wanted: Option<String>,
    change: impl FnOnce(&Ctx) -> Result<Vec<Output>, String>,
) -> Result<Vec<Output>, String> {
    crate::project::history::as_one_step(|| {
        let had: Vec<String> = of_kind(ctx, Kind::Clip)?
            .into_iter()
            .map(|c| c.id)
            .collect();
        // By id: the change may rename nothing, but a title can name two.
        let wanted = match &wanted {
            Some(wanted) => Some(named_of(ctx, wanted, Kind::Clip)?.id),
            None => None,
        };
        let mut out = change(ctx)?;
        for clip in of_kind(ctx, Kind::Clip)? {
            let changed = match &wanted {
                Some(id) => clip.id == *id,
                None => !had.contains(&clip.id),
            };
            if !changed || clip.pieces.len() < 2 {
                continue;
            }
            if let Some(line) = number(ctx, &clip)? {
                let now = opened(ctx)?.revision;
                out.push(Output::Text(format!(
                    "{line}\nRevision {now}; `undo` takes all of it back."
                )));
            }
        }
        Ok(out)
    })
}

fn list_clips(ctx: &Ctx) -> Result<Vec<Output>, String> {
    let clips = of_kind(ctx, Kind::Clip)?;
    // Where each gathered clip's pieces are in the video now, by number.
    // And what its own timeline does beyond playing the video.
    let pieces: Vec<(Vec<String>, String)> = with_reader(ctx.state, |reader| {
        let document = reader.document();
        Ok(clips
            .iter()
            .map(|c| {
                if c.pieces.len() < 2 {
                    return (Vec::new(), own_notes(document, c));
                }
                let pieces = c
                    .pieces
                    .iter()
                    .enumerate()
                    .map(|(n, p)| {
                        let plays = crate::shorts::piece_asset(document, c, p)
                            .map(|asset| document.asset_clock(asset));
                        match plays.and_then(|plays| {
                            crate::shorts::edited_span(&plays, p.source_start_us, p.source_end_us)
                        }) {
                            Some((a, b)) => {
                                format!("  {}. {}-{} of the video", n + 1, clock(a), clock(b))
                            }
                            None => format!("  {}. an end was cut from the video since", n + 1),
                        }
                    })
                    .collect();
                (pieces, own_notes(document, c))
            })
            .collect())
    })?;
    if clips.is_empty() {
        return text(
            "No clips yet: `clips` with `op: create` (you pick the words) or `op: find`."
                .to_string(),
        );
    }
    let mut lines = vec![format!("{}:", plural(clips.len(), "clip"))];
    lines.extend(clips.iter().zip(&pieces).flat_map(|(c, (pieces, notes))| {
        let place = match (c.edited_start_us, c.edited_end_us, &c.edit) {
            (_, _, Some(_)) => "on its own timeline".to_string(),
            (Some(a), Some(b), None) => format!("{}-{} of the video", clock(a), clock(b)),
            _ => "an end was cut from the video".to_string(),
        };
        let place = match c.pieces.len() {
            0 | 1 => place,
            n => format!("{n} pieces {place}"),
        };
        let idea = if c.idea.is_empty() {
            String::new()
        } else {
            format!(" (idea: {})", c.idea)
        };
        let reason = if c.reason.is_empty() {
            String::new()
        } else {
            format!(": {}", c.reason)
        };
        let versions = match c.versions.len() {
            0 => String::new(),
            n => format!(", {}", plural(n, "version")),
        };
        std::iter::once(format!(
            "{} \"{}\"{idea}, {}, {}{versions}{notes}{reason}",
            c.id,
            c.title,
            place,
            length(c)
        ))
        .chain(pieces.iter().cloned())
    }));
    text(lines.join("\n"))
}

/// What a clip's own timeline does beyond playing the video (GAM-1), on its own clock: the
/// stretches framed by hand, and the stretch of the video stacked below.
fn own_notes(document: &crate::project::revision::EditDocument, clip: &Short) -> String {
    use crate::sequence::Clip;
    let Some(own) = clip.edit.as_ref() else {
        return String::new();
    };
    let pictures = || own.sequence.video_tracks().flat_map(|t| &t.clips);
    let spans = |keep: &dyn Fn(&Clip) -> bool| {
        let mut spans: Vec<(u64, u64)> = pictures()
            .filter(|c| keep(c))
            .map(|c| (c.start_us, c.end_us()))
            .collect();
        spans.sort_unstable();
        joined(spans)
    };
    let mut notes = Vec::new();
    let framed = spans(&|c| clip.layout.screen_clips.contains_key(&c.id));
    if !framed.is_empty() {
        notes.push(format!("framed by hand {framed}"));
    }
    // The bottom half, where it is in the video now (a still has no place of its own).
    let bottom: Vec<&Clip> = own
        .sequence
        .video_tracks()
        .filter(|t| t.id.starts_with("stack-bottom"))
        .flat_map(|t| &t.clips)
        .collect();
    let footage: Vec<&Clip> = bottom
        .iter()
        .copied()
        .filter(|c| document.asset(&c.asset).is_some_and(|a| !a.is_still()))
        .collect();
    let below = joined(
        footage
            .iter()
            .flat_map(|c| {
                document
                    .asset_clock(&c.asset)
                    .source_range_to_edited(c.in_us, c.out_us())
            })
            .collect(),
    );
    if !below.is_empty() {
        notes.push(format!(
            "stacked: the bottom half plays {below} of the video"
        ));
    } else if !footage.is_empty() {
        notes.push("stacked: the bottom half was cut from the video since".into());
    } else if !bottom.is_empty() {
        notes.push("stacked".into());
    }
    notes.iter().map(|n| format!(", {n}")).collect()
}

/// `spans`, in order, with touching ones joined: "0:01.00-0:03.00, 0:05.00-0:06.00".
fn joined(spans: Vec<(u64, u64)>) -> String {
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (a, b) in spans {
        match merged.last_mut() {
            Some(last) if a <= last.1 => last.1 = last.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    merged
        .iter()
        .map(|(a, b)| format!("{}-{}", clock(*a), clock(*b)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// How loud `voice` is, measured from its files.
pub(super) fn loudness(ctx: &Ctx, voice: &Voice) -> Result<Loudness, String> {
    let (root, segments) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let source = document.stream_ref(&voice.key)?;
        let asset = document.asset(&source.asset).ok_or("Unknown sound")?;
        let segments =
            crate::sequence::sources::sound_segments(reader.root(), asset, &source.stream)?;
        Ok((reader.root().to_path_buf(), segments))
    })?;
    ctx.progress(0.2, "Measuring the speech");
    let analyses = segments
        .iter()
        .map(|s| {
            crate::project::reader::safe_path(&root, &s.relative_path)
                .and_then(|p| crate::media::polish::analyze_cached(&p))
                .ok()
        })
        .collect();
    Ok(Loudness { segments, analyses })
}

/// A sound's measured loudness, file by file.
pub(super) struct Loudness {
    segments: Vec<crate::project::reader::SegmentSummary>,
    analyses: Vec<Option<std::sync::Arc<crate::media::polish::SegmentAnalysis>>>,
}

impl Loudness {
    /// The mean square over source time `from`..`to`, if measured.
    pub(super) fn level(&self, from: u64, to: u64) -> Option<f64> {
        let segments = &self.segments;
        let i = segments
            .iter()
            .position(|s| s.start_us <= from && from < s.end_us)?;
        let analysis = self.analyses[i].as_ref()?;
        let block = |us: u64| ((us - segments[i].start_us) / 100_000) as usize;
        let blocks = analysis
            .loudness
            .get(block(from)..=block(to.max(from)).min(analysis.loudness.len().max(1) - 1))?;
        (!blocks.is_empty()).then(|| blocks.iter().sum::<f64>() / blocks.len() as f64)
    }
}

/// The lines where the speaker gets loud for them or reacts, loudest first (CLIP-2).
fn lively(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let speech = super::actions::speech(ctx, args.stream.as_deref())?;
    // Each voice against its own talk: two microphones are not equally loud.
    let mut found = Vec::new();
    for (voice, words) in speech.kept() {
        let loudness = loudness(ctx, voice)?;
        let level = |from, to| loudness.level(from, to);
        found.extend(crate::lively::moments(&words, level, usize::MAX));
    }
    crate::lively::loudest_first(&mut found);
    found.truncate(12);
    if found.is_empty() {
        return text("No line stands out: no louder stretch and no reaction phrase.");
    }
    let mut lines = vec![format!(
        "{} (loudest first; a line {} dB or more over the talk around it, or a reaction):",
        plural(found.len(), "moment"),
        crate::lively::LOUD_DB
    )];
    for m in found {
        let why = match (m.over_db.filter(|o| *o >= crate::lively::LOUD_DB), m.phrase) {
            (Some(db), Some(p)) => format!("+{db:.0} dB, \"{p}\""),
            (Some(db), None) => format!("+{db:.0} dB"),
            (None, Some(p)) => format!("\"{p}\""),
            (None, None) => String::new(),
        };
        lines.push(format!(
            "{} {} ({why}): {}",
            clock(m.edited_us),
            span(&m.from_word, &m.to_word),
            m.text
        ));
    }
    text(lines.join("\n"))
}

/// The recording of the words `from`..`to` and their span of its own time.
fn word_span(
    document: &crate::project::revision::EditDocument,
    speech: &Speech,
    from: &str,
    to: &str,
) -> Result<(String, u64, u64), String> {
    let (first, last) = speech.find_span(from, to)?;
    let voice = first.voice;
    let (first, last) = (first.word(), last.word());
    if last.source_end_us <= first.source_start_us {
        return Err("`toWord` must come after `fromWord`".into());
    }
    let (start, end) = crate::shorts::kept_ends(
        &document.asset_clock(&voice.asset),
        (first.source_start_us, first.source_end_us),
        (last.source_start_us, last.source_end_us),
    )
    .map_err(|end| {
        let word = match end {
            crate::shorts::End::First => first,
            crate::shorts::End::Last => last,
        };
        format!(
            "{} \"{}\" was cut from the video; start and end on words that are kept",
            speech.name(voice, &word.id),
            word.text.trim()
        )
    })?;
    Ok((voice.asset.clone(), start, end))
}

fn words(args: &ClipsArgs) -> Result<(String, String), String> {
    match (&args.from_word, &args.to_word) {
        (Some(a), Some(b)) => Ok((a.clone(), b.clone())),
        _ => Err("Give `fromWord` and `toWord`: word ids from `transcript_get`".into()),
    }
}

fn create_clip(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let title = new_title(args.title.as_deref())?;
    let mut asked = stretches(&args)?;
    if asked.len() > MAX_PIECES {
        return Err(format!("Gather at most {MAX_PIECES} pieces"));
    }
    let (speech, asset) = speech_and_asset(ctx, args.stream.as_deref(), &asked)?;
    let mut hooked = None;
    if args.hook == Some(true) {
        let speech = speech
            .as_ref()
            .ok_or("A hook needs the speech transcribed")?;
        let mut wanted: Vec<(String, String)> = asked
            .iter()
            .map(|s| match s {
                Stretch::Words(a, b) => Ok((a.clone(), b.clone())),
                Stretch::Time(..) => Err("A hook needs pieces given by words".to_string()),
            })
            .collect::<Result<_, _>>()?;
        // The kept words each piece plays, by piece, and how loud its recording is.
        let mut played: Vec<Vec<_>> = Vec::with_capacity(wanted.len());
        let mut measured: Vec<(String, Loudness)> = Vec::new();
        let mut levels = Vec::with_capacity(wanted.len());
        for (from, to) in &wanted {
            let voice = speech.find_span(from, to)?.0.voice;
            let (_, a, b) = with_reader(ctx.state, |reader| {
                word_span(reader.document(), speech, from, to)
            })?;
            played.push(
                speech
                    .view(voice)
                    .into_iter()
                    .filter(|w| {
                        w.edited_start_us.is_some()
                            && w.word.source_start_us >= a
                            && w.word.source_end_us <= b
                    })
                    .collect(),
            );
            let at = match measured.iter().position(|(key, _)| *key == voice.key) {
                Some(at) => at,
                None => {
                    measured.push((voice.key.clone(), loudness(ctx, voice)?));
                    measured.len() - 1
                }
            };
            levels.push(at);
        }
        let found = crate::lively::hook(&played, |piece, from, to| {
            measured[levels[piece]].1.level(from, to)
        });
        if let Some((k, from, to)) = &found {
            // A moment plays once in a clip: the hook moves to the front, and its piece plays
            // what comes before and after it.
            let k = *k;
            let ids: Vec<&str> = played[k].iter().map(|w| w.word.id.as_str()).collect();
            let (i, j) = (
                ids.iter().position(|id| id == from).unwrap_or(0),
                ids.iter().position(|id| id == to).unwrap_or(ids.len() - 1),
            );
            let mut split = vec![(from.clone(), to.clone())];
            split.extend(wanted[..k].iter().cloned());
            if i > 0 {
                split.push((ids[0].to_string(), ids[i - 1].to_string()));
            }
            if j + 1 < ids.len() {
                split.push((ids[j + 1].to_string(), ids[ids.len() - 1].to_string()));
            }
            split.extend(wanted[k + 1..].iter().cloned());
            if split.len() > MAX_PIECES {
                return Err(format!(
                    "With its hook that is {} pieces; gather at most {MAX_PIECES}",
                    split.len()
                ));
            }
            wanted = split;
        }
        hooked = found.map(|(_, from, to)| (from, to));
        asked = wanted
            .into_iter()
            .map(|(a, b)| Stretch::Words(a, b))
            .collect();
    }
    let (shorts, clip) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let mut spans = Vec::new();
        for stretch in &asked {
            for source in stretch.sources(reader, speech.as_ref(), &asset)? {
                spans.push((source, stretch.label()));
            }
        }
        if spans.len() > MAX_PIECES {
            return Err(format!("Gather at most {MAX_PIECES} pieces"));
        }
        let ((first, _), rest) = spans.split_first().ok_or("Give the words")?;
        let mut clip = crate::shorts::new_clip(document, first.0.clone(), first.1, first.2, title);
        clip.reason = args.reason.clone().unwrap_or_default().trim().to_string();
        clip.idea = args.idea.clone().unwrap_or_default().trim().to_string();
        let (start, end) = crate::shorts::edited_range_in(&clip, document)
            .ok_or("A word at one end was cut from the video; pick words that are kept")?;
        let mut length =
            crate::shorts::slice_sequence(&document.sequence, &document.assets, start, end)
                .duration_us();
        // Gathered: each further piece plays after the ones before, as the video has it now.
        for ((media, a, b), label) in rest {
            crate::shorts::add_piece(document, &mut clip, media, *a, *b)
                .map_err(|why| format!("{label}: {why}"))?;
        }
        if let Some(own) = &clip.edit {
            length = own.sequence.duration_us();
        }
        if !(crate::shorts::MIN_SHORT_US..=crate::shorts::MAX_SHORT_US).contains(&length) {
            return Err(format!(
                "That is {:.1} s; a clip is 3 s to 3 min",
                length as f64 / 1e6
            ));
        }
        let mut shorts = document.shorts.clone();
        shorts.push(clip.clone());
        Ok((shorts, clip))
    })?;
    save(ctx, &before, shorts)?;
    let mut lines = vec![if clip.pieces.is_empty() {
        format!("Made clip {} \"{}\".", clip.id, clip.title)
    } else {
        format!(
            "Made clip {} \"{}\" from {} pieces, {:.1} s, on its own timeline.",
            clip.id,
            clip.title,
            clip.pieces.len(),
            clip.edit.as_ref().map_or(0, |e| e.sequence.duration_us()) as f64 / 1e6
        )
    }];
    match (&hooked, args.hook) {
        (Some((from, to)), _) => lines.push(format!(
            "It opens on its loudest words, {}.",
            span(from, to)
        )),
        (None, Some(true)) => lines.push(
            "No hook: it already opens on its loudest words, or the speech is not measured.".into(),
        ),
        _ => {}
    }
    if args.scenes != Some(false) {
        match super::layouts::run_pick(ctx, Some(clip.id.clone()), None, true) {
            // Its first line; the revision comes once, at the end.
            Ok(picked) => lines.extend(picked.lines().take(1).map(String::from)),
            Err(why) => lines.push(format!("Layouts not picked: {why}.")),
        }
    }
    text(applied(ctx, "clips", &before, lines)?)
}

fn add_to_clip(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let wanted = args
        .clip
        .as_deref()
        .ok_or("Give `clip`: its id or title (`clips` lists them)")?;
    let clip = named_of(ctx, wanted, Kind::Clip)?;
    let pieces = stretches(&args)?;
    if clip.pieces.len().max(1) + pieces.len() > MAX_PIECES {
        return Err(format!("A clip gathers at most {MAX_PIECES} pieces"));
    }
    let (speech, _) = speech_and_asset(ctx, args.stream.as_deref(), &pieces)?;
    let (shorts, line) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let mut shorts = document.shorts.clone();
        let i = shorts
            .iter()
            .position(|s| s.id == clip.id)
            .ok_or("That clip no longer exists")?;
        let asset = document
            .clock_asset(shorts[i].media.as_deref())
            .ok_or("This clip plays no recording")?
            .to_string();
        let mut at = match args.piece {
            Some(0) => return Err("Pieces are numbered from 1, as `clips` lists them".into()),
            Some(n) => n - 1,
            None => shorts[i].pieces.len().max(1),
        };
        for stretch in &pieces {
            for (media, a, b) in stretch.sources(reader, speech.as_ref(), &asset)? {
                crate::shorts::insert_piece(document, &mut shorts[i], &media, (a, b), at)
                    .map_err(|why| format!("{}: {why}", stretch.label()))?;
                at += 1;
            }
        }
        let short = &shorts[i];
        let line = format!(
            "Clip \"{}\" now plays {} pieces, {:.1} s, on its own timeline.",
            short.title,
            short.pieces.len(),
            short.edit.as_ref().map_or(0, |e| e.sequence.duration_us()) as f64 / 1e6
        );
        Ok((shorts, line))
    })?;
    save(ctx, &before, shorts)?;
    text(applied(ctx, "clips", &before, vec![line])?)
}

fn trim_clip(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let wanted = args
        .clip
        .as_deref()
        .ok_or("Give `clip`: its id or title (`clips` lists them)")?;
    let clip = named_of(ctx, wanted, Kind::Clip)?;
    let piece = args
        .piece
        .filter(|n| *n > 0)
        .ok_or("Give `piece`: its number from 1, as `clips` lists them")?;
    let mut asked = stretches(&args)?;
    if asked.len() != 1 {
        return Err("Give one stretch: a piece plays one".into());
    }
    let stretch = asked.remove(0);
    let (speech, _) =
        speech_and_asset(ctx, args.stream.as_deref(), std::slice::from_ref(&stretch))?;
    let (shorts, line) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let mut shorts = document.shorts.clone();
        let i = shorts
            .iter()
            .position(|s| s.id == clip.id)
            .ok_or("That clip no longer exists")?;
        if shorts[i].pieces.is_empty() {
            return Err("This clip is one stretch: `range` changes what it plays".into());
        }
        // By time, the piece's own recording goes on where several play.
        let asset = shorts[i]
            .pieces
            .get(piece - 1)
            .and_then(|p| crate::shorts::piece_asset(document, &shorts[i], p))
            .ok_or_else(|| format!("This clip has no piece {piece}"))?
            .to_string();
        let sources = stretch.sources(reader, speech.as_ref(), &asset)?;
        let [(media, a, b)] = sources.as_slice() else {
            return Err(format!(
                "{} runs over several recordings; a piece plays one",
                stretch.label()
            ));
        };
        crate::shorts::trim_piece(document, &mut shorts[i], piece - 1, media, (*a, *b))
            .map_err(|why| format!("{}: {why}", stretch.label()))?;
        let short = &shorts[i];
        let line = format!(
            "Clip \"{}\": piece {piece} now plays {}; {:.1} s in all.",
            short.title,
            stretch.label(),
            short.edit.as_ref().map_or(0, |e| e.sequence.duration_us()) as f64 / 1e6
        );
        Ok((shorts, line))
    })?;
    save(ctx, &before, shorts)?;
    text(applied(ctx, "clips", &before, vec![line])?)
}

fn arrange_clip(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let wanted = args
        .clip
        .as_deref()
        .ok_or("Give `clip`: its id or title (`clips` lists them)")?;
    let clip = named_of(ctx, wanted, Kind::Clip)?;
    if args.order.contains(&0) {
        return Err("Pieces are numbered from 1, as `clips` lists them".into());
    }
    let order: Vec<usize> = args.order.iter().map(|n| n - 1).collect();
    let (shorts, line) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let mut shorts = document.shorts.clone();
        let i = shorts
            .iter()
            .position(|s| s.id == clip.id)
            .ok_or("That clip no longer exists")?;
        crate::shorts::arrange_pieces(document, &mut shorts[i], &order)?;
        let short = &shorts[i];
        let line = format!(
            "Clip \"{}\" now plays {} pieces, {:.1} s.",
            short.title,
            short.pieces.len(),
            short.edit.as_ref().map_or(0, |e| e.sequence.duration_us()) as f64 / 1e6
        );
        Ok((shorts, line))
    })?;
    save(ctx, &before, shorts)?;
    text(applied(ctx, "clips", &before, vec![line])?)
}

fn frame_clip(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let wanted = args
        .clip
        .as_deref()
        .ok_or("Give `clip`: its id or title (`clips` lists them)")?;
    let clip = named_of(ctx, wanted, Kind::Clip)?;
    let framing = match (args.focus_x, args.focus_y, args.zoom) {
        (None, None, None) => None,
        (x, y, zoom) => Some(crate::shorts::ScreenFraming {
            focus_x: x.unwrap_or(0.5),
            focus_y: y.unwrap_or(0.5),
            zoom: zoom.unwrap_or(1.0),
        }),
    };
    let (shorts, line) = with_reader(ctx.state, |reader| {
        let mut shorts = reader.document().shorts.clone();
        let (i, count) = crate::shorts::frame_clip(
            reader.document(),
            &mut shorts,
            &clip.id,
            args.piece,
            framing,
        )?;
        let short = &shorts[i];
        let what = args
            .piece
            .map_or_else(|| "it".to_string(), |n| format!("piece {n}"));
        let line = match framing {
            Some(f) => format!(
                "Clip \"{}\": {what} centres on {:.2}, {:.2} at {:.2}x ({}).",
                short.title,
                f.focus_x,
                f.focus_y,
                f.zoom,
                plural(count, "screen picture")
            ),
            None => format!(
                "Clip \"{}\": {what} follows the clip's own framing again.",
                short.title
            ),
        };
        Ok((shorts, line))
    })?;
    save(ctx, &before, shorts)?;
    text(applied(ctx, "clips", &before, vec![line])?)
}

fn stack_clip(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let title = new_title(args.title.as_deref())?;
    let asked = stretches(&args)?;
    if asked.len() != 2 {
        return Err("Give two `pieces`: the top one and the bottom one".into());
    }
    if !args.align_us.is_empty() && args.align_us.len() != 2 {
        return Err("Give `alignUs` as one moment per piece".into());
    }
    let (speech, asset) = speech_and_asset(ctx, args.stream.as_deref(), &asked)?;
    let (shorts, clip, lined) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let a = asked[0].edited(reader, speech.as_ref())?;
        let b = asked[1].edited(reader, speech.as_ref())?;
        let at = match args.align_us.as_slice() {
            [x, y] => (*x, *y),
            _ => (a.0, b.0),
        };
        let (mut clip, top, bottom) =
            crate::shorts::stacked_clip(document, &asset, a, b, at, title)?;
        clip.reason = args.reason.clone().unwrap_or_default().trim().to_string();
        clip.idea = args.idea.clone().unwrap_or_default().trim().to_string();
        let mut shorts = document.shorts.clone();
        shorts.push(clip.clone());
        Ok((shorts, clip, (top, bottom)))
    })?;
    save(ctx, &before, shorts)?;
    let ((t0, t1), (b0, b1)) = lined;
    let line = format!(
        "Made clip {} \"{}\", {:.1} s: {}-{} on top, {}-{} below, lined up; the sound is the top one's.",
        clip.id,
        clip.title,
        (t1 - t0) as f64 / 1e6,
        clock(t0),
        clock(t1),
        clock(b0),
        clock(b1)
    );
    text(applied(ctx, "clips", &before, vec![line])?)
}

fn find_clips(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let had: Vec<String> = with_reader(ctx.state, |reader| {
        Ok(reader
            .document()
            .shorts
            .iter()
            .map(|s| s.id.clone())
            .collect())
    })?;
    ctx.progress(0.1, "Asking the AI pass for clips");
    let (project, unread) = ctx.transcript_job(|| {
        tc::project_shorts_find_impl(
            ctx.state,
            ctx.host.transcripts(),
            before.handle.clone(),
            args.stream,
        )
    })?;
    let mut added: Vec<Short> = project
        .shorts
        .into_iter()
        .filter(|s| !had.contains(&s.id))
        .collect();
    let mut lines = vec![format!(
        "Added {} (the clips made before and the shorts stay):",
        plural(added.len(), "clip")
    )];
    for clip in &mut added {
        let pieces = match clip.pieces.len() {
            0 | 1 => String::new(),
            n => format!(", {n} pieces"),
        };
        lines.push(format!(
            "{} \"{}\", {}{pieces}: {}",
            clip.id,
            clip.title,
            length(clip),
            if clip.idea.is_empty() {
                &clip.reason
            } else {
                &clip.idea
            }
        ));
    }
    if let Some(why) = unread {
        lines.push(format!(
            "{why}. `op: find` again reads every part again; a clip over one made is left out."
        ));
    }
    text(applied(ctx, "clips", &before, lines)?)
}

fn change_clip(ctx: &Ctx, args: ClipsArgs) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let wanted = args
        .clip
        .as_deref()
        .ok_or("Give `clip`: its id or title (`clips` lists them)")?;
    let clip = named_of(ctx, wanted, Kind::Clip)?;
    let (shorts, line) = match args.op {
        ClipsOp::Remove => change(ctx, &clip.id, |shorts, i| {
            let gone = shorts.remove(i);
            Ok(format!("Removed clip \"{}\".", gone.title))
        })?,
        ClipsOp::Rename => {
            let title = new_title(args.title.as_deref())?;
            change(ctx, &clip.id, |shorts, i| {
                let was = std::mem::replace(&mut shorts[i].title, title);
                Ok(format!(
                    "Renamed clip \"{was}\" to \"{}\".",
                    shorts[i].title
                ))
            })?
        }
        ClipsOp::Resync => with_reader(ctx.state, |reader| {
            let document = reader.document();
            let mut shorts = document.shorts.clone();
            let short = shorts
                .iter_mut()
                .find(|s| s.id == clip.id)
                .ok_or("That clip no longer exists")?;
            // Its stretch, or each piece, as the video has it now; its muted noises stay.
            let sequence = crate::shorts::video_sequence(short, document)?;
            let line = format!(
                "Clip \"{}\" takes the video's cuts again: {:.1} s (its own cuts are gone; \
                 undo brings them back).",
                short.title,
                sequence.duration_us() as f64 / 1e6
            );
            let noise_mutes = short.edit.take().map(|e| e.noise_mutes).unwrap_or_default();
            short.edit = Some(crate::shorts::ShortEdit {
                sequence,
                noise_mutes,
            });
            Ok((shorts, line))
        })?,
        _ => {
            let (from, to) = words(&args)?;
            let speech = super::actions::speech(ctx, args.stream.as_deref())?;
            with_reader(ctx.state, |reader| {
                let document = reader.document();
                let (asset, start, end) = word_span(document, &speech, &from, &to)?;
                let mut shorts = document.shorts.clone();
                let i = shorts
                    .iter()
                    .position(|s| s.id == clip.id)
                    .ok_or("That clip no longer exists")?;
                let short = &mut shorts[i];
                // A new stretch follows the video again, as "Take the video's cuts again"
                // does: its own cuts go.
                let dropped = short.edit.take().is_some();
                short.pieces.clear();
                short.source_start_us = start;
                short.source_end_us = end;
                short.media = Some(asset);
                crate::shorts::edited_range_in(short, document)
                    .ok_or("A word at one end was cut from the video; pick words that are kept")?;
                let line = format!(
                    "Clip \"{}\" now plays {}{}.",
                    short.title,
                    span(&from, &to),
                    if dropped {
                        ", following the video again (its own cuts are gone; undo brings them back)"
                    } else {
                        ""
                    }
                );
                Ok((shorts, line))
            })?
        }
    };
    save(ctx, &before, shorts)?;
    text(applied(ctx, "clips", &before, vec![line])?)
}

// ---------------------------------------------------------------------------------------
// Shorts made from a take

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ShortsOp {
    /// List the shorts made from a take (changes nothing).
    #[default]
    List,
    /// `short` gets the title `title`.
    Rename,
    /// Remove `short`.
    Remove,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ShortsArgs {
    /// list (default), rename or remove.
    #[serde(default)]
    pub op: ShortsOp,
    /// rename, remove: the short's id or title.
    #[serde(default)]
    pub short: Option<String>,
    /// rename: the new title (under 60 characters, also the file name).
    #[serde(default)]
    pub title: Option<String>,
}

fn shorts(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ShortsArgs = params(args)?;
    if args.op == ShortsOp::List {
        let shorts = of_kind(ctx, Kind::Short)?;
        if shorts.is_empty() {
            return text(
                "No shorts made from a take yet: `short_from_take` makes one (clips cut from \
                 the video are `clips`)."
                    .to_string(),
            );
        }
        let under = with_reader(ctx.state, |reader| {
            let document = reader.document();
            Ok(shorts
                .iter()
                .map(|s| crate::take_short::placed(document, s).map_or(0, |p| p.len()))
                .collect::<Vec<_>>())
        })?;
        let mut lines = vec![format!(
            "{} made from a take:",
            plural(shorts.len(), "short")
        )];
        lines.extend(shorts.iter().zip(under).map(|(s, under)| {
            let take = s.take.as_ref();
            format!(
                "{} \"{}\", {}; camera {}, voice {}; {} under it",
                s.id,
                s.title,
                length(s),
                take.and_then(|t| t.camera.as_deref()).unwrap_or("none"),
                take.map_or("?", |t| t.voice.as_str()),
                plural(under, "piece")
            )
        }));
        return text(lines.join("\n"));
    }
    let before = opened(ctx)?;
    let wanted = args
        .short
        .as_deref()
        .ok_or("Give `short`: its id or title (`shorts` lists them)")?;
    let short = named_of(ctx, wanted, Kind::Short)?;
    let (shorts, line) = match args.op {
        ShortsOp::Remove => change(ctx, &short.id, |shorts, i| {
            let gone = shorts.remove(i);
            Ok(format!("Removed short \"{}\".", gone.title))
        })?,
        _ => {
            let title = new_title(args.title.as_deref())?;
            change(ctx, &short.id, |shorts, i| {
                let was = std::mem::replace(&mut shorts[i].title, title);
                Ok(format!(
                    "Renamed short \"{was}\" to \"{}\".",
                    shorts[i].title
                ))
            })?
        }
    };
    save(ctx, &before, shorts)?;
    text(applied(ctx, "shorts", &before, vec![line])?)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000;

    #[test]
    fn a_stacked_clip_says_where_its_bottom_half_plays() {
        let document = crate::project::revision::EditDocument::from_recording(
            crate::sequence::tests::recording("rec", 20 * S, &[]),
        )
        .unwrap();
        let (clip, _, bottom) = crate::shorts::stacked_clip(
            &document,
            "rec",
            (0, 6 * S),
            (10 * S, 16 * S),
            (0, 10 * S),
            "Both".into(),
        )
        .unwrap();
        assert_eq!(bottom, (10 * S, 16 * S));
        assert_eq!(
            own_notes(&document, &clip),
            ", stacked: the bottom half plays 0:10.00-0:16.00 of the video"
        );
        // Cut from the video since: it says so.
        let mut cut = document.clone();
        cut.sequence =
            crate::shorts::slice_sequence(&document.sequence, &document.assets, 0, 8 * S);
        assert_eq!(
            own_notes(&cut, &clip),
            ", stacked: the bottom half was cut from the video since"
        );
    }
}
