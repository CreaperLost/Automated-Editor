//! The app's own buttons, for an agent: transcription, jump cuts, mouth noises, fillers and
//! retakes, layouts, zooms, settings, chapters, shorts and export. Each runs the same
//! built-in pass the UI runs (no model reads the video), applies at once as one undo step like a
//! click, and answers with a line or two the agent can pass on to the user. What changed the
//! edit is listed in the Agent panel's history, with Undo.
//!
//! Every action is an MCP tool and a CLI command (`aeroedits do <action> --key value`, see
//! [`super::cli`]).
use super::tools::{clock, params, schema, text, with_reader, Ctx, Output, ToolDef};
use crate::commands::{self, proposals::with_proposals, transcript as tc};
use crate::project::ProjectReader;
use crate::sequence::{Role, StreamKind};
use crate::transcript::kept::{next_kept, Kept};
use crate::transcript::speech::{Speech, Voice};
use crate::transcript::{store, SuggestionSource, TranscriptSuggestionKind};
use schemars::JsonSchema;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};

pub static ACTIONS: [ToolDef; 37] = [
    ToolDef {
        name: "status",
        description: "Where the open project stands, in a few lines: length, sounds and whether \
            they are transcribed, mouth noises muted, zooms, layouts, captions, chapters, \
            shorts, whether each camera has a face track for framing shorts, and anything \
            running. Call it first and after a cleanup. With no project open, or `readiness`, \
            it also says what this computer is ready for (keys, models, renderer); `selfTest` \
            proves it.",
        schema: schema::<StatusArgs>,
        read_only: true,
        run: status,
    },
    ToolDef {
        name: "scan",
        description: "An overview before an edit, changing nothing: microphones, cameras, mouse \
            data, the transcribers and AI key ready, and a first estimate of each pass for a \
            preset (mouth noises, gaps, silence, fillers and retakes, layouts, zooms). \
            Each pass changes what the next finds, so before running one, ask with its own dry \
            run (`apply: false`), not these numbers.",
        schema: schema::<ScanArgs>,
        read_only: true,
        run: scan,
    },
    ToolDef {
        name: "open",
        description: "Opens an AeroEdits project folder in the editor window, replacing the one \
            open. A .aero recording folder is not a project: a take recorded for a short goes \
            into the open project with `media_import` (then `short_from_take`); a recording to \
            edit as the video gets a new project with `create` and `recording`.",
        schema: schema::<OpenArgs>,
        read_only: false,
        run: open,
    },
    ToolDef {
        name: "create",
        description: "Makes a new project (in the default projects folder unless `location`) and \
            opens it. With `recording`, it edits that .aero recording without writing to it.",
        schema: schema::<CreateArgs>,
        read_only: false,
        run: create,
    },
    ToolDef {
        name: "undo",
        description: "Undoes the last change to the edit, whoever made it. `run: true` undoes \
            everything you changed since your last `preset` call (your run) as one step, \
            while the user has changed nothing since.",
        schema: schema::<UndoArgs>,
        read_only: false,
        run: undo,
    },
    ToolDef {
        name: "redo",
        description: "Redoes the last undone change.",
        schema: schema::<NoArgs>,
        read_only: false,
        run: redo,
    },
    ToolDef {
        name: "checkpoint",
        description: "Named moments to go back to: the edit, the graphics' files and the \
            caption marks. `op`: list; save (with `name`); restore (with `id`; one undo step, \
            and what is there now is saved first). The app saves one before each of your runs. \
            Each run is a version (V1, V2): describe names yours with the user's `words`, your \
            `model` and a one-line `summary`; versions lists them; back goes to `version`.",
        schema: schema::<CheckpointArgs>,
        read_only: false,
        run: checkpoint,
    },
    ToolDef {
        name: "speed",
        description: "Plays clips faster or slower, 0.25x to 8x, keeping their media and the sound's pitch: a clip gets shorter or longer (with what it is linked to). Give `clips` (ids from timeline_get) or a timeline range `fromUs`-`toUs` (every unlocked track is split at its ends), and `speed` (1 is normal). Magnetic closes up or pushes along; `ripple` overrides it (false leaves a gap or stops at the next clip). `short` works on a short's own timeline. Without `speed` it lists what plays at other speeds. Only when the user asks: never speed up waiting by yourself.",
        schema: schema::<SpeedArgs>,
        read_only: false,
        run: speed,
    },
    ToolDef {
        name: "transcribe",
        description: "Transcribes a sound. By default (`provider: auto`) online with Scribe, \
            which detects the language (English, Greek, ...): ElevenLabs first, OpenRouter when \
            ElevenLabs has no key or credits. `parakeet` is local and free, English only. The \
            answer says the language heard; the later passes follow it. Default: all \
            speech on the timeline, one recording after another. Skips a sound already transcribed unless `force`. Takes a \
            while; reports progress.",
        schema: schema::<TranscribeArgs>,
        read_only: false,
        run: transcribe,
    },
    ToolDef {
        name: "mouth_noises",
        description: "Finds clicks, pops, lip smacks and breaths in the speech and mutes those \
            clear of words (one undo step). Transcribe first: the transcript's words are never \
            muted. Noises close together count as one place; the user sees each place and can \
            unmute it in the app's Mouth noises panel. Run it before silence: muted noises \
            count as silence. `apply: false` only reports what it found.",
        schema: schema::<NoiseArgs>,
        read_only: false,
        run: mouth_noises,
    },
    ToolDef {
        name: "silence",
        description: "Jump cuts: finds pauses and cuts them out of every track (one undo step). \
            `mode: silence` listens to the audio; `mode: gaps` uses the transcript to cut gaps \
            without words, breaths and noises included. Presets gentle, balanced (default), \
            tight, aggressive; any setting can be given on its own. `stream: speech` listens to \
            every microphone and cuts only where all are quiet. `short` cleans a take short's \
            own timeline instead of the video's. Also cuts wordless blips its cuts leave \
            (setting `blipMaxMs`). `apply: false` only reports.",
        schema: schema::<SilenceArgs>,
        read_only: false,
        run: silence,
    },
    ToolDef {
        name: "fillers",
        description: "Cuts filler words (um, uh, ...), retakes (a sentence restarted) and \
            drinking sounds in the transcript, one undo step: the app's rules plus an AI \
            review. By default (`review: auto`) the app runs its OpenRouter/OpenAI review now when the user has a key set, \
            else its built-in local model when downloaded, and otherwise uses the review you \
            saved with `fillers_review` (in-house: you read the transcript). `review: \
            in-house`, `openrouter` or `local` forces one. Blips go as in `silence`. `apply: \
            false` only lists. `auto` reuses a saved review.",
        schema: schema::<FillerArgs>,
        read_only: false,
        run: fillers,
    },
    ToolDef {
        name: "fillers_review",
        description: "In-house filler and retake review: you read the transcript yourself, so \
            nothing goes to OpenRouter. Without `cuts`: page `page` (from 0) as `[index]word` \
            with pauses, and what counts as a filler or a retake. `review: candidates` \
            (default) shows only windows of about 15 words either side of what the app's local \
            pass flagged (\"like\", \"so\", a phrase said twice); `thorough` shows every kept \
            word. Read every page, then call once with all your `cuts` and the pages' `stamp`: \
            that replaces the last review. Then `fillers` cuts them with the rules' finds.",
        schema: schema::<ReviewArgs>,
        read_only: false,
        run: fillers_review,
    },
    ToolDef {
        name: "layouts",
        description: super::layouts::DESCRIPTION,
        schema: schema::<super::layouts::LayoutsArgs>,
        read_only: false,
        run: super::layouts::layouts,
    },
    ToolDef {
        name: "faces",
        description: "Webcam face detection: finds the face in every camera stream (on this computer, YuNet) so shorts frame each camera clip on it. Starts the cameras that have no face track yet (and retries failed ones), waits until they are done unless `wait: false`, and reports each camera: ready (and how much of it shows a face), detecting, failed or missing. `redo: true` finds faces again even where a track exists.",
        schema: schema::<FacesArgs>,
        read_only: false,
        run: faces,
    },
    ToolDef {
        name: "zooms",
        description: "Zooms. Automatic ones from the recording's clicks: `op` `add` (default) \
            adds the suggested zooms, `reload` finds them again with the zoom settings \
            (dismissed ones too; manual ones stay), `dismiss` drops the suggestions; `settings` \
            changes the zoom settings first; `apply: false` only reports what would be added, \
            with `settings` tried but not saved. Single \
            zooms: `list` (ids, times, scale, centre), `create` (`startUs`, `endUs` on the edited \
            timeline, `scale`, `centerX`/`centerY` 0-1), `update` (`id` with `scale`, centre or \
            `fixed`), `remove` (`ids`). Each change is one undo step.",
        schema: schema::<ZoomArgs>,
        read_only: false,
        run: zooms,
    },
    ToolDef {
        name: "settings",
        description: "Reads or changes this project's settings (changes from its preset; \
            `library` `kind: preset`). `area`: captions (enabled, position, size, words), layout \
            (canvas, screen size and crop, cursor, `faceFraming`; where things go is `layouts`; \
            how it looks is the style's), audio, zoom, cleanup (silence, gap and mouth-noise \
            levels the passes start from), export (resolution, fps, quality), transcription, \
            ai. Without `set` it shows the current values; `set` is a JSON object of \
            just the fields to change (nested objects merge). \
            Telemetry polish: layout `webcamAutoHide` (on by default; the bubble fades while work \
            is under it), `windowCrop` (on by default) with `windowCropPaddingPct` and \
            `windowCropOff` (recording stretches `{media, sourceStartUs, sourceEndUs}` shown \
            uncropped). Audio `voiceOnTopDb` (~15: game and music sit that \
            far under the voice, nothing passes it; measured by the app), \
            `musicUnderSpeechDb` (~18 dB), \
            `soundEffects` (off by default; `clicks`, `whooshes`, `muted`, \
            `volumeDb`). API keys are not reachable here.",
        schema: schema::<SettingsArgs>,
        read_only: false,
        run: settings,
    },
    ToolDef {
        name: "chapters",
        description: "YouTube chapters. With `set` (a list of `title` + `atWord` or `atUs`) \
            the chapters you wrote replace the project's (one on a cut word moves to the next \
            kept one); without it the app's AI pass makes \
            them (the user's OpenAI/OpenRouter key). Run it last, after every cut and right \
            before export: cuts made after it can leave chapters titled for talk that is gone. \
            YouTube needs at least 3, each 10 s or longer, the first at 0:00. `status` says \
            when they are out of date.",
        schema: schema::<ChaptersArgs>,
        read_only: false,
        run: chapters,
    },
    ToolDef {
        name: "media_import",
        description: "Imports files (videos, sounds, pictures, or .aero recording folders) into \
            the open project's Media, as the Media panel's Import does; a `.cube` LUT goes to \
            the project's LUTs, for the style's `frame.camera.grade.lut`. Use it for a take the \
            user recorded for a short, whatever its form: a camera video (often with its own \
            microphone) and, if they used one, a separate microphone file, or a .aero \
            recording (its camera and microphone together). Never `open` a take. A short from a \
            take is an edit of its own: read `preset` with `name: shorts` first, even when \
            another preset was read already. Answers each new media id and its streams. `roles` \
            (`media`, `stream`, `role`) sets what streams stand for, after importing or on media \
            already in the project; music and sound effects get `music` / `effects` and their \
            `licences` (music must need no credit). `stock`: proposes stock to import. \
            `url`: downloads a linked video.",
        schema: schema::<MediaImportArgs>,
        read_only: false,
        run: media_import,
    },
    ToolDef {
        name: "short_from_take",
        description: "Makes a vertical short from a take: a new recording made for the short \
            (the user retelling one part of the video to camera). `media` lists the take's \
            files and the app tells them apart (the picture is the camera; a sound-only file \
            is the voice, else a recording's microphone, else the camera's own sound); or name \
            them with `camera` and `voice`. A separate voice is lined up with \
            the camera's sound automatically. The short plays the take's camera and voice \
            with captions from the take's words; footage from the video goes under it with \
            `short_footage`. Its steps are `preset` with `name: shorts`. Transcribe the voice \
            next (`transcribe` with its stream).",
        schema: schema::<ShortFromTakeArgs>,
        read_only: false,
        run: short_from_take,
    },
    ToolDef {
        name: "short_footage",
        description: "What plays under a short made from a take, while the take talks. \
            `op: add` puts `items` there as one undo step (put all your picks in one call, \
            with a `reason`): each under the take's words \
            `fromWord`..`toWord` (ids from `transcript_get` with the take's voice as `stream`) \
            or seconds `atS`..`toS` on the short, showing the video as edited (only what it \
            keeps, its cuts included) from its word `sourceWord` (an id from the video's \
            transcript) or from `videoS` seconds on its timeline; the footage's game or \
            desktop sound plays ducked under the voice (`sound: false` mutes it); or B-roll \
            from an imported file (`media`, from `mediaS` seconds in); or a graphic over it \
            all (`template`, `library`, or `graphic`: a copy of one of the video's, made for \
            9:16), its own length without an end. Where nothing plays, the camera fills the \
            frame. `op: remove` takes footage off `fromS`..`toS` (all without them); \
            `op: sound` sets the footage and B-roll sound's `volumeDb` and `duckDb` (one \
            track); `op: list` (default) lists it.",
        schema: schema::<ShortFootageArgs>,
        read_only: false,
        run: short_footage,
    },
    ToolDef {
        name: "check",
        description: "The check before export, the one the export dialog shows: black frames, \
            blips and words cut partway, zooms that flash by, captions \
            over the webcam, chapters YouTube would drop, loudness, missing files, proposals \
            waiting, graphics over a face or the captions, words under a platform's bars (it \
            renders each graphic and looks at its frames). Each finding has an id, a time and \
            maybe a safe fix; `fix` applies those ids' fixes (or [\"all\"]), each one undo \
            step. Run it after the last edit, fix, then ask about export. It ends with the \
            storyboard when the edit changed since you last saw one. `retention: true` \
            instead: an AI pass lists where viewers may leave and proposes fixes as one batch.",
        schema: schema::<CheckArgs>,
        read_only: false,
        run: check,
    },
    ToolDef {
        name: "export",
        description: "Exports the video (the canvas size and frame rate unless given; next to the \
            project unless `destination`). Waits until done and reports progress unless `wait: \
            false`, which returns a job id for export_status; `cancel` with that id stops it. \
            `file` saves another file instead.",
        schema: schema::<ExportArgs>,
        // Writes the video file (over `destination` if it exists).
        read_only: false,
        run: export,
    },
    ToolDef {
        name: "export_status",
        description: "How the export started with `export` is going. `waitS` waits for it to \
            finish (up to 300 s) instead of checking again and again. `changes`: what \
            changed since the last video export, timed.",
        schema: schema::<ExportStatusArgs>,
        read_only: true,
        run: export_status,
    },
    ToolDef {
        name: "graphics",
        description: "Motion graphics and their rules: whether the renderer is installed, the templates, the user's library (saved templates: look there before writing a new graphic) and the project's graphics (id, where they play, variables, style, render). They play over everything and cuts never go through one: add them after the cuts are checked, before chapters.",
        schema: schema::<GraphicsArgs>,
        read_only: true,
        run: graphics_list,
    },
    ToolDef {
        name: "graphic_add",
        description: "Adds graphics, all `items` in one call and one undo step: each from a \
            template or a copy of a library item (`library`), at `atUs` on the edited timeline \
            or at `atWord` (an id from transcript_get), on a Graphics track over the video, for \
            `lengthUs` (default its own); `actionWord` sets its `cue` to when that word is said. \
            They render in the background: go on with other work. `blank` starts an empty composition for graphic_write_file. Graphics under a \
            take go in `short_footage` items.",
        schema: schema::<GraphicAddArgs>,
        read_only: false,
        run: graphic_add,
    },
    ToolDef {
        name: "graphic_set",
        description: "Changes a graphic: its variables (checked against what it declares; \
            null resets one), its name, its length on the timeline, its \
            style (`project` or a style from `library`), `look` tokens of its own, and with \
            `short` how it shows there (`slot`: `full` frame, `screen` split beside the face, \
            `overFace` over the face filling the frame, `camera`, or `overScreen` under the \
            captions). It renders again. `moveToUs` or \
            `moveToWord` moves it. Each call is one undo step.",
        schema: schema::<GraphicSetArgs>,
        read_only: false,
        run: graphic_set,
    },
    ToolDef {
        name: "graphic_write_file",
        description: "Writes a file into a graphic's folder (index.html, or an image or font it \
            uses), for a composition of your own; answers with HyperFrames' lint of it. \
            `contents` is the whole file; `edits` change part of the one in the folder. The \
            folder (in `graphics`) holds the only copy: keep none in your working folder or \
            anywhere else. Rules: a \
            HyperFrames composition, full-screen over the video, laid out with vw/vh/vmin so it \
            fits 16:9 and 9:16; a transparent page with a background of your own; a graphic \
            that fills the frame never eases in or out: show it whole from the first frame to \
            the last, and fade or slide it in and out only when the root's data-entrance is \
            \"ease\" (the app sets that only for an overlay over the full-screen camera; mark a \
            lower third or callout with data-overlay on the root); motion with GSAP 3.15 \
            (`<script src=\"gsap.min.js\">`, plugins by file name; a CDN link to GSAP is made \
            local) as one paused timeline in window.__timelines[\"graphic\"], or Web Animations \
            with data-no-timeline on the root; no other network (no CDN scripts or web fonts); \
            editable text as data-composition-variables.",
        schema: schema::<GraphicWriteArgs>,
        read_only: false,
        run: graphic_write_file,
    },
    ToolDef {
        name: "graphic_render",
        description: "Renders the graphics (or one) for the video's canvas now, or with `short` \
            a short's for its 9:16 frame, waiting, and reports each one's lint, render and \
            whether it cuts in and out or eases (only an overlay over the full-screen camera \
            eases). Look at the result with frame_render (or storyboard) inside the graphic.",
        schema: schema::<GraphicRenderArgs>,
        // Writes renders into the project's graphics cache.
        read_only: false,
        run: graphic_render,
    },
    ToolDef {
        name: "graphic_templatize",
        description: "Turns a graphic you wrote (one the user likes) toward a general template \
            for the user's library: returns its source, what the app already sees in it (network \
            references, missing brand colours, fixed text) and the rules to rewrite it by (text \
            as variables, style colours, timing from data-duration, viewport layout with a \
            portrait block, a cut unless data-entrance is \"ease\", no network). Rewrite its \
            files, then graphic_check.",
        schema: schema::<GraphicOnlyArgs>,
        read_only: true,
        run: graphic_templatize,
    },
    ToolDef {
        name: "graphic_check",
        description: "The library's gate for a graphic, run by the app (no model): HyperFrames' \
            check (lint, runtime, overflow, contrast) at 16:9 and 9:16 with its text and with \
            long text, stills at 3 s and 8 s (see-through at both ends, so its timing follows \
            the clip), each text variable changing the picture, no network, style colours. \
            Answers pass or fail per check with why, and a contact sheet (both shapes, its text \
            and long text). Takes 30-90 s; an unchanged graphic answers at once.",
        schema: schema::<GraphicOnlyArgs>,
        // Writes its report and contact sheet into the gate cache.
        read_only: false,
        run: graphic_check,
    },
    ToolDef {
        name: "library_save",
        description: "Saves a graphic to the user's graphics library as a template every \
            project can reuse with new text, once it passes the gate (graphic_check, run again \
            here). Give a `label`, a one-line `useWhen` (when an agent should pick it) and \
            optionally `lengthUs`. If a library item or bundled template is close to it (label \
            or variables), nothing is saved and the answer names it: ask the user, then \
            `update` that item (its next version) or `asNew`. Ask the user before saving; \
            `asIs` (saving a graphic that fails, marked not general) only at their word.",
        schema: schema::<LibrarySaveArgs>,
        read_only: false,
        run: library_save,
    },
    ToolDef {
        name: "graphics_install",
        description: "Installs the graphics renderer (HyperFrames with its own Node and Chrome: \
            a 200 MB download, about 500 MB on disk, in the app's data folder). Ask the user \
            before calling it.",
        schema: schema::<NoArgs>,
        read_only: false,
        run: graphics_install,
    },
    ToolDef {
        name: "library_tag",
        description: "Sets the `tags` a graphics library `item` (id or name, from `graphics`) is \
            found by, like [\"gta\", \"myth\"]; `graphics` `query` searches them. The list \
            replaces the old one.",
        schema: schema::<LibraryTagArgs>,
        read_only: false,
        run: library_tag,
    },
    ToolDef {
        name: "library_remove",
        description: "Removes an item (id or name, from `graphics`) from the user's graphics \
            library, for every project. Graphics already placed from it stay. Only at the \
            user's word.",
        schema: schema::<LibraryRemoveArgs>,
        read_only: false,
        run: library_remove,
    },
    ToolDef {
        name: "transcript_fix",
        description: "Corrects words the transcriber got wrong: `fixes` is a list of `word` (id \
            from transcript_get) and its right `text`. The fix shows in captions, in the video \
            and every short; times and cuts don't change. It is not an undo step: the answer \
            lists the old text so you can put it back.",
        schema: schema::<TranscriptFixArgs>,
        read_only: false,
        run: transcript_fix,
    },
    ToolDef {
        name: "captions",
        description: "The caption lines as they show, numbered, with each line's emphasis word \
            in *stars*; `short` for a short's or clip's. `emphasis`: per `line`, the `word` (as it reads \
            there) drawn in the accent colour, the one word that makes a viewer keep watching (a \
            number, a name, the twist, the verdict), never a small word; most lines get one, a \
            flat line none. A line has one: a new pick replaces the old, `word` left out clears \
            it. `split` starts a new line at a word, `join` puts a line on the one before, \
            `hide` hides a word (or a whole line) from the captions. On the video these are \
            kept on the transcript (not undo steps); in a `short` they are its own (undo \
            steps), and caption text stays shared. Where they sit and their size is `settings` `area: captions`; how they look \
            (pop/karaoke/static/highlight, colours, box) is the project's style (`library`). `pop` adds \
            pop words (`text` like \"NO WAY\", `atUs` or `atWord`): they bounce in big in the \
            accent for 1.2 s, off the camera; a few a minute at most, on a joke, fail or win. \
            `unpop` removes by id.",
        schema: schema::<CaptionsArgs>,
        read_only: false,
        run: captions,
    },
];

// ---------------------------------------------------------------------------------------
// Shared pieces.

#[derive(Deserialize, JsonSchema)]
pub struct NoArgs {}

/// The open project as an action starts.
pub(super) struct Open {
    pub(super) handle: String,
    pub(super) revision: u64,
    duration: u64,
    /// A short the action works on, and its length then: its own timeline changes, not the
    /// video's.
    short: Option<(String, u64)>,
}

const PROJECT_SWITCHED: &str =
    "Another project was opened in Aero Studio while this ran, so it stopped there.";

/// The project open now, whichever it is.
fn current(ctx: &Ctx) -> Result<Open, String> {
    with_reader(ctx.state, |reader| {
        Ok(Open {
            handle: reader.summary.project_handle.clone(),
            revision: reader.document().revision,
            duration: reader.document().duration_us(),
            short: None,
        })
    })
}

/// The length of short `id`'s own timeline now.
fn short_length(ctx: &Ctx, id: &str) -> Result<u64, String> {
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        let short = document
            .shorts
            .iter()
            .find(|s| s.id == id)
            .ok_or_else(|| format!("No short {id}"))?;
        Ok(crate::shorts::short_timeline(document, short)?.duration_us())
    })
}

impl Open {
    /// Also reports short `id`'s length before → after when the action changes it.
    fn on_short(mut self, ctx: &Ctx, id: Option<&str>) -> Result<Self, String> {
        if let Some(id) = id {
            self.short = Some((id.to_string(), short_length(ctx, id)?));
        }
        Ok(self)
    }
}

/// The project open now. A call bound to a project (`project`) runs only on that one; the
/// commands it then runs check the same handle again under the command lock.
pub(super) fn opened(ctx: &Ctx) -> Result<Open, String> {
    let open = current(ctx)?;
    if ctx.project.as_ref().is_some_and(|p| *p != open.handle) {
        return Err(super::tools::OTHER_PROJECT_MESSAGE.into());
    }
    Ok(open)
}

/// The answer for an action that may have changed the edit: `lines`, then the length and the
/// revision when it did, and the action listed in the Agent panel's history.
pub(super) fn applied(
    ctx: &Ctx,
    action: &str,
    before: &Open,
    mut lines: Vec<String>,
) -> Result<String, String> {
    let after = current(ctx)?;
    if after.handle != before.handle {
        // The commands ran on `before`'s project; the one open now has nothing of them.
        lines.push(PROJECT_SWITCHED.into());
        ctx.changed_project();
        return Ok(lines.join("\n"));
    }
    if after.revision != before.revision {
        if after.duration != before.duration {
            lines.push(format!(
                "Length {} → {}.",
                clock(before.duration),
                clock(after.duration)
            ));
        }
        if let Some((id, was)) = &before.short {
            // Gone (an undo took the short back): nothing to compare.
            if let Ok(now) = short_length(ctx, id) {
                if now != *was {
                    lines.push(format!(
                        "Short {id}: length {} → {}.",
                        clock(*was),
                        clock(now)
                    ));
                }
            }
        }
        lines.push(format!(
            "Revision {}; `undo` takes it back.",
            after.revision
        ));
        let summary = lines.clone();
        let agent = ctx.agent.clone();
        // The edit is done; failing to list it must not hide that from the agent.
        let _ = with_proposals(ctx.state, Some(&before.handle), |_, proposals| {
            proposals.record_action(&agent, action, summary, before.revision, after.revision);
            Ok(())
        });
        ctx.changed_project();
        ctx.changed_proposals();
    }
    Ok(lines.join("\n"))
}

/// A sound of the project, for saying what there is.
struct Sound {
    key: String,
    speech: bool,
    /// Music or a sound effect placed in the edit, not a recording's sound.
    added: bool,
    placed: bool,
    transcribed: bool,
}

fn sounds(reader: &ProjectReader) -> Vec<Sound> {
    let document = reader.document();
    let mut out = Vec::new();
    for asset in &document.assets {
        for stream in asset.streams.iter().filter(|s| s.kind == StreamKind::Sound) {
            let key = format!("{}.{}", asset.id, stream.id);
            let transcribed = store::load_transcript(reader.root(), &key)
                .ok()
                .flatten()
                .is_some();
            out.push(Sound {
                key,
                speech: stream.role == Role::Mic,
                added: matches!(stream.role, Role::Music | Role::Effects),
                placed: document
                    .sequence
                    .clips_of(&asset.id, &stream.id)
                    .next()
                    .is_some(),
                transcribed,
            });
        }
    }
    out
}

/// The speech of the edit on the video's timeline, every recording's, or only `stream`'s.
pub(super) fn speech(ctx: &Ctx, stream: Option<&str>) -> Result<Speech, String> {
    with_reader(ctx.state, |reader| {
        Speech::read(reader.root(), reader.document(), stream)
    })
}

/// The sounds a pass on the transcripts runs on: every voice of the edit, or only `stream`.
fn spoken_keys(ctx: &Ctx, stream: Option<&str>) -> Result<Vec<String>, String> {
    Ok(speech(ctx, stream)?
        .read_voices()
        .map(|v| v.key.clone())
        .collect())
}

/// The sounds a pass that listens runs on, transcribed or not: `stream`, else every sound the
/// timeline plays as speech, else the first sound there is.
fn heard_keys(ctx: &Ctx, stream: Option<String>) -> Result<Vec<String>, String> {
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        let keys = || {
            document.assets.iter().flat_map(|asset| {
                asset
                    .streams
                    .iter()
                    .filter(|s| s.kind == StreamKind::Sound)
                    .map(move |s| (asset, s, format!("{}.{}", asset.id, s.id)))
            })
        };
        if let Some(wanted) = stream {
            return if keys().any(|(_, _, key)| key == wanted) {
                Ok(vec![wanted])
            } else {
                Err(format!(
                    "No sound {wanted}. Sounds: {}",
                    keys().map(|(_, _, key)| key).collect::<Vec<_>>().join(", ")
                ))
            };
        }
        let spoken = crate::transcript::speech::speech_keys(document);
        if !spoken.is_empty() {
            return Ok(spoken);
        }
        keys()
            .min_by_key(|(asset, s, _)| {
                let placed = document
                    .sequence
                    .clips_of(&asset.id, &s.id)
                    .next()
                    .is_some();
                (!placed, s.role != Role::Mic)
            })
            .map(|(_, _, key)| vec![key])
            .ok_or_else(|| "The project has no sound.".into())
    })
}

/// Runs `pass` on each of `keys`, as one undo step, and joins what each says. One that fails
/// doesn't stop the others: it says so in its place.
fn on_each(
    keys: &[String],
    mut pass: impl FnMut(&str) -> Result<Vec<String>, String>,
) -> Result<Vec<String>, String> {
    if let [key] = keys {
        return pass(key);
    }
    crate::project::history::as_one_step(|| {
        let (mut lines, mut failed) = (Vec::new(), Vec::new());
        for key in keys {
            match pass(key) {
                Ok(said) => lines.extend(said),
                Err(why) => failed.push(format!("{key}: {why}")),
            }
        }
        if failed.len() == keys.len() {
            return Err(failed.join("\n"));
        }
        lines.extend(failed);
        Ok(lines)
    })
}

/// Merges JSON `patch` into `base`: objects field by field, anything else replaced.
fn merge(base: &mut Value, patch: &Value) {
    match (base, patch) {
        (Value::Object(base), Value::Object(patch)) => {
            for (key, value) in patch {
                merge(base.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
        (base, patch) => *base = patch.clone(),
    }
}

/// `current` with `patch` merged in, checked by the settings' own types. A field the types do
/// not have is refused, since serde would otherwise ignore it (a typo would do nothing); map
/// keys, unset options and empty lists count as the fields they are.
pub(super) fn patched<T: Serialize + DeserializeOwned>(
    what: &str,
    current: &T,
    patch: &Value,
) -> Result<T, String> {
    let known = serde_json::to_value(current).map_err(|e| e.to_string())?;
    let mut value = known.clone();
    merge(&mut value, patch);
    let mut unknown = Vec::new();
    let next: T = serde_ignored::deserialize(value, |path| unknown.push(path.to_string()))
        .map_err(|e| format!("Invalid {what} settings: {e}"))?;
    if !unknown.is_empty() {
        let fields = match &known {
            Value::Object(map) => map.keys().cloned().collect::<Vec<_>>().join(", "),
            _ => String::new(),
        };
        return Err(format!(
            "Unknown {what} setting {}. The {what} settings are: {fields}",
            unknown.join(", ")
        ));
    }
    Ok(next)
}

fn one_line(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

pub(super) fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else if one.ends_with("ch") || one.ends_with('s') {
        format!("{n} {one}es")
    } else {
        format!("{n} {one}s")
    }
}

// ---------------------------------------------------------------------------------------
// Project.

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct StatusArgs {
    /// Also say what this computer is ready for: app version, keys set, models and runtimes
    /// installed, and what is unavailable and why. Always given when no project is open.
    #[serde(default)]
    pub readiness: bool,
    /// Also list what this video's paid calls cost, by provider and step.
    #[serde(default)]
    pub spend: bool,
    /// Instead, export 4 s of test video with a caption and a graphic and show its frames
    /// (about a minute): once on a new computer.
    #[serde(default)]
    pub self_test: bool,
}

fn status(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: StatusArgs = params(args)?;
    if args.self_test {
        let report = crate::self_test::run(&|f, m| ctx.progress(f, m), &|| ctx.stopped());
        let mut out: Vec<Output> = report.sheet.map(Output::Png).into_iter().collect();
        out.push(Output::Text(report.lines.join("\n")));
        return Ok(out);
    }
    let project = match status_text(ctx) {
        Ok(lines) => lines,
        Err(error) if error == super::tools::NO_PROJECT_MESSAGE => {
            // A style asked for in the Style panel needs no project.
            let request = crate::style::request::status_line(&ctx.host.config_dir())
                .map(|line| format!("{line}\n"))
                .unwrap_or_default();
            return text(format!(
                "No project is open: `open` or `create` one.\n{request}{}",
                readiness_text()
            ));
        }
        Err(error) => return Err(error),
    };
    let mut out = project;
    let background = crate::jobs::lines();
    if !background.is_empty() {
        out = format!("{out}\nIn the background: {}.", background.join("; "));
    }
    if args.spend {
        let root = with_reader(ctx.state, |reader| Ok(reader.root().to_path_buf()))?;
        out = format!(
            "{out}\n{}",
            crate::spend::report(&crate::spend::load(&root)).text()
        );
    }
    if args.readiness {
        out = format!("{out}\n{}", readiness_text());
    }
    text(out)
}

/// What this computer is ready for, a line a part: what's missing says why and where to fix it.
fn readiness_text() -> String {
    let mut lines = vec![format!(
        "Readiness: Aero Studio {}{}; agents reach it through this same program ({}).",
        env!("CARGO_PKG_VERSION"),
        if cfg!(debug_assertions) {
            " (development build)"
        } else {
            ""
        },
        std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| "path unknown".into()),
    )];
    let view = tc::transcript_settings_get_impl();
    let key = |source: &Option<String>| {
        if source.is_some() {
            "key set"
        } else {
            "no key"
        }
    };
    lines.push(format!(
        "Transcription online: ElevenLabs {}, OpenRouter {}{}.",
        key(&view.elevenlabs_key_source),
        key(&view.openrouter_key_source),
        match not_ready(&view, crate::transcript::ProviderKind::ElevenLabs) {
            Some(why) => format!(" ({why}; Greek needs one)"),
            None => String::new(),
        }
    ));
    lines.push(format!(
        "Transcription local (Parakeet, English): {}.",
        match not_ready(&view, crate::transcript::ProviderKind::Parakeet) {
            None => "ready".to_string(),
            Some(why) => format!("not ready: {why}"),
        }
    ));
    if crate::cuda::wanted() {
        lines.push(format!(
            "GPU pack (CUDA, speeds up Parakeet): {}.",
            if crate::cuda::present(&crate::cuda::default_dir()) {
                "installed".to_string()
            } else if !crate::cuda::nvidia_driver() {
                "not needed: no NVIDIA graphics card driver".to_string()
            } else {
                format!(
                    "not installed ({} MB download, Transcription settings in the app); \
                     Parakeet runs on the CPU meanwhile",
                    crate::cuda::download_bytes() / 1_000_000
                )
            }
        ));
    }
    let ai = tc::ai_settings_get_impl();
    let (provider, ai_key) = match ai.in_use {
        crate::ai::AiProvider::OpenAi => ("OpenAI", &ai.openai_key_source),
        crate::ai::AiProvider::OpenRouter => ("OpenRouter", &ai.openrouter_key_source),
    };
    lines.push(format!(
        "AI key ({provider}): {}.",
        if ai_key.is_some() {
            "set, so chapters, finding clips and the filler review can run"
        } else {
            "none, so no chapters or found clips from the app; you review fillers yourself"
        }
    ));
    lines.push(format!(
        "Local filler review model: {}.",
        if !crate::ai::local::compiled_in() {
            "not part of this build".to_string()
        } else if !crate::ai::local::present(&crate::ai::local::default_dir()) {
            "not downloaded (AI settings in the app)".to_string()
        } else if let Some(why) = crate::ai::local::memory_problem() {
            format!("downloaded, but not now: {why}")
        } else {
            "ready".to_string()
        }
    ));
    lines.push(format!(
        "Face model (framing shorts): {}.",
        if !crate::face::yunet::compiled_in() {
            "not part of this build"
        } else if crate::face::yunet::model_present(&crate::face::yunet::default_model_dir()) {
            "ready"
        } else {
            "downloads by itself the first time faces are tracked"
        }
    ));
    let graphics = crate::graphics::runtime::status();
    lines.push(format!(
        "Graphics renderer (HyperFrames {}): {}.",
        graphics.hyperframes,
        if graphics.installed {
            "installed".to_string()
        } else if graphics.outdated {
            "needs an update: `graphics_install`".to_string()
        } else {
            format!(
                "not installed: `graphics_install` (about {} MB)",
                graphics.download_mb
            )
        }
    ));
    lines.push(format!(
        "FFmpeg: {}.",
        if crate::media::ffmpeg::available() {
            "found"
        } else {
            "missing, so nothing can be imported or exported (reinstall the app)"
        }
    ));
    let skills: Vec<String> = super::skill::states()
        .into_iter()
        .filter(|s| s.available)
        .map(|s| {
            format!(
                "{} {}",
                match s.home {
                    super::skill::SkillHome::ClaudeCode => "Claude Code",
                    super::skill::SkillHome::Codex => "Codex",
                    super::skill::SkillHome::Antigravity => "Antigravity",
                },
                match (s.installed, s.current) {
                    (true, true) => "installed",
                    (true, false) => "installed but from another version: reinstall it",
                    _ => "not installed",
                }
            )
        })
        .collect();
    if !skills.is_empty() {
        lines.push(format!(
            "Agent skill (Agent settings in the app): {}.",
            skills.join(", ")
        ));
    }
    lines.join("\n")
}

fn status_text(ctx: &Ctx) -> Result<String, String> {
    let open = opened(ctx)?;
    let mut lines = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let summary = &reader.summary;
        let recorded: u64 = reader.recordings().map(|a| a.duration_us).sum();
        let (width, height) = document.layout.preview_dimensions()?;
        let mut lines = vec![format!(
            "Project \"{}\", revision {}, {} long{}, canvas {width}x{height}. Its `project` id \
             (pass it on changes): {}.",
            summary.name,
            document.revision,
            clock(document.duration_us()),
            if recorded > 0 {
                format!(" ({} recorded)", clock(recorded))
            } else {
                String::new()
            },
            summary.project_handle,
        )];
        if let Some(idea) = crate::tracking::page::project_idea(reader.root()) {
            let left: Vec<&str> = (0..idea.record.len())
                .filter(|i| !idea.done.contains(i))
                .map(|i| idea.record[i].as_str())
                .collect();
            lines.push(format!(
                "Made from the idea \"{}\": {} of {} recorded on the Record page{}",
                idea.title,
                idea.record.len() - left.len(),
                idea.record.len(),
                if left.is_empty() {
                    ".".to_string()
                } else {
                    format!("; still to record: {}.", left.join("; "))
                }
            ));
        }
        let mut sound_lines = Vec::new();
        let all = sounds(reader);
        // Music and sound effects are counted, not listed: a myths video places dozens.
        let added = all.iter().filter(|s| s.added).count();
        for sound in all.into_iter().filter(|s| !s.added) {
            // A take's voice plays on its short's own timeline, not the video's (unless the
            // video plays it too: then the video's count).
            let take = document
                .shorts
                .iter()
                .filter(|_| !sound.placed)
                .find(|s| s.take.as_ref().is_some_and(|t| t.voice == sound.key));
            let mut line = format!(
                "{} ({}{})",
                sound.key,
                if sound.speech { "speech" } else { "background" },
                match take {
                    Some(short) => format!(", the take of short {}", short.id),
                    None if sound.placed => String::new(),
                    None => ", not on the timeline".into(),
                }
            );
            let own = take
                .map(|short| crate::shorts::short_timeline(document, short))
                .transpose()?;
            let on = own.as_ref().unwrap_or(document);
            if let Some(transcript) = store::load_transcript(reader.root(), &sound.key)? {
                let clock_of = on.transcript_clock(&sound.key)?;
                let kept = transcript
                    .words
                    .iter()
                    .filter(|w| crate::transcript::edit::kept(w, &clock_of))
                    .count();
                line.push_str(&format!(
                    ": transcribed, {kept} of {} words kept",
                    transcript.words.len()
                ));
            }
            let muted = on.noise_mutes.get(&sound.key).map_or(0, |r| r.len());
            if muted > 0 {
                line.push_str(&format!(", {} muted", plural(muted, "noise")));
            }
            sound_lines.push(line);
        }
        if added > 0 {
            sound_lines.push(format!(
                "{} of music and sound effects (`timeline_get` lists them)",
                plural(added, "file")
            ));
        }
        lines.push(match sound_lines.is_empty() {
            // A project made with no recording, before anything is imported.
            true => "Sounds: none yet (`media_import` brings in takes).".to_string(),
            false => format!("Sounds: {}.", sound_lines.join("; ")),
        });
        lines.push(format!(
            "Zooms: {} in the edit. Layout: {}, {}. Captions: {}. Chapters: {}. Shorts (from a take): {}. Clips (cut from the video): {}.",
            document.zooms.len(),
            // With no camera the layout shows nothing of its own (a faceless video, a
            // screen-only tutorial): naming the camera bubble would send the agent after one.
            if crate::face::camera_streams(document).is_empty() {
                "none (no camera)".to_string()
            } else {
                super::layouts::describe(&document.layouts.base)
            },
            plural(document.layouts.sections.len(), "section"),
            if document.captions.enabled {
                "on"
            } else {
                "off"
            },
            document.chapters.len(),
            document.shorts.iter().filter(|s| s.take.is_some()).count(),
            document.shorts.iter().filter(|s| s.take.is_none()).count(),
        ));
        let changed = crate::preset::changed_count(document);
        lines.push(format!(
            "Preset: {}{} (its shorts: {}, its clips: {}). Style: {}.",
            crate::preset::of(document).name,
            if changed == 0 {
                String::new()
            } else {
                format!(", {} changed here", plural(changed, "value"))
            },
            crate::preset::store::resolve(&document.shorts_preset).name,
            crate::preset::store::resolve(&document.clips_preset).name,
            crate::style::of(document).name,
        ));
        if let Some(production) = crate::faceless::summary(reader.root()) {
            let done: Vec<&str> = production
                .stages
                .iter()
                .filter(|s| s.state == crate::faceless::StageState::Done)
                .map(|s| s.id)
                .collect();
            lines.push(format!(
                "Faceless {}: {}; {} (`more` `tool: faceless`, `op: status`).",
                production.format.label(),
                if done.is_empty() {
                    "no stage done".to_string()
                } else {
                    format!("{} done", done.join(", "))
                },
                production
                    .next
                    .map_or("every stage done".to_string(), |n| format!("next: {n}"))
            ));
        }
        let checkpoints = reader.history().steps().checkpoints();
        if let Some(newest) = checkpoints.iter().rev().find(|c| !c.auto) {
            lines.push(format!(
                "Checkpoints: {}; newest named \"{}\" ({}, {}).",
                checkpoints.len(),
                newest.name,
                newest.id,
                newest.at
            ));
        }
        // The passes the app ran itself for the preset (AUTO-1), still in the edit.
        let mut ran: Vec<&str> = Vec::new();
        for (step, undone) in reader.history().steps().recent_steps(500) {
            let tool = step.tool.as_deref().filter(|_| !undone);
            if let Some(tool) =
                tool.filter(|_| step.agent.as_deref() == Some(super::first_steps::AUTHOR))
            {
                if !ran.contains(&tool) {
                    ran.insert(0, tool);
                }
            }
        }
        if !ran.is_empty() {
            lines.push(format!(
                "The app already ran the preset's {} here: don't run them again unless the user \
                 asks.",
                ran.join(", ")
            ));
        }
        if let Some(line) = crate::style::request::status_line(&ctx.host.config_dir()) {
            lines.push(line);
        }
        if let Some(line) = crate::channels::status_line(&ctx.host.config_dir(), reader.root()) {
            lines.push(line);
        }
        let spent = crate::spend::report(&crate::spend::load(reader.root()));
        if spent.total.calls > 0 {
            lines.push(format!(
                "Paid calls for this video: {} (`spend: true` lists them).",
                spent.short()
            ));
        }
        if let Some(found) = crate::moments::load(reader.root(), document) {
            lines.push(crate::moments::status_line(&found));
        }
        if let Ok(Some(plan)) = super::plan::load(reader.root()) {
            lines.push(format!(
                "Plan: {} lines kept for this edit; read it first (`more` `tool: plan`) and \
                 follow what it locks.",
                plan.lines().count()
            ));
        }
        if let Some(line) = super::script::status_line(reader.root()) {
            lines.push(line);
        }
        if let Some(line) = super::notes::status_line(reader.root(), document) {
            lines.push(line);
        }
        let faces = crate::face::status(reader.root(), document);
        if !faces.is_empty() {
            let each: Vec<String> = faces
                .iter()
                .map(|f| {
                    let key = format!("{}.{}", f.asset, f.stream);
                    match (f.state.as_str(), f.face_share) {
                        ("ready", Some(share)) => format!(
                            "{key} has a face track (a face in {:.0}% of it)",
                            share * 100.0
                        ),
                        ("detecting", _) => {
                            format!("{key} is being looked at ({:.0}%)", f.progress * 100.0)
                        }
                        ("failed", _) => format!(
                            "{key} has no face track: {}",
                            f.error.as_deref().unwrap_or("detection failed")
                        ),
                        ("unavailable", _) => {
                            format!("{key} has no face track (not in this build)")
                        }
                        _ => format!("{key} has no face track yet"),
                    }
                })
                .collect();
            lines.push(format!(
                "Camera framing in shorts (each camera clip centred on the face unless the \
                     short's layout lists it in cameraClips): {}.",
                each.join("; ")
            ));
        }
        Ok(lines)
    })?;
    lines.extend(format_question(ctx)?);
    if let Ok(generation) = commands::project_zoom_suggestions_impl(ctx.state, open.handle, None) {
        if !generation.suggestions.is_empty() {
            lines.push(format!(
                "{} suggested and not added (`zooms`).",
                plural(generation.suggestions.len(), "zoom")
            ));
        }
    }
    if let Some(running) = ctx.host.transcripts().running.lock().clone() {
        lines.push(format!("Busy: {running}."));
    }
    lines.extend(chapters_stale(ctx));
    Ok(lines.join("\n"))
}

/// A warning when an agent made chapters and the edit changed after: chapters read the final
/// edit's words, so they come last, right before export.
/// The edited length each project's chapters were last set or confirmed at, by project handle.
/// Setting the same chapters again changes no revision, so the history can't tell it happened.
static CHAPTERS_AT_LENGTH: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(Vec::new());

fn chapters_made(open: &Open) {
    if let Ok(mut made) = CHAPTERS_AT_LENGTH.lock() {
        made.retain(|(handle, _)| handle != &open.handle);
        made.push((open.handle.clone(), open.duration));
    }
}

fn chapters_stale(ctx: &Ctx) -> Option<String> {
    let open = current(ctx).ok()?;
    let made_at = CHAPTERS_AT_LENGTH.lock().ok().and_then(|made| {
        made.iter()
            .find(|(h, _)| h == &open.handle)
            .map(|(_, d)| *d)
    });
    if let Some(length) = made_at {
        // Only cuts move what chapters point at; zooms, layouts or graphics don't.
        return (length != open.duration).then(|| {
            format!(
                "Chapters were set when the edit was {} long and it is {} now: run `chapters` \
                 again, as the last step before export.",
                clock(length),
                clock(open.duration)
            )
        });
    }
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        if document.chapters.is_empty() {
            return Ok(None);
        }
        let proposals = crate::proposals::load(reader.root())?;
        let made = proposals
            .batches
            .iter()
            .rev()
            .find(|b| {
                b.status == crate::proposals::Status::Accepted
                    && matches!(&b.change, crate::proposals::Change::Action { action } if action == "chapters")
            })
            .and_then(|b| b.applied_revision);
        Ok(made.filter(|&r| r != document.revision).map(|r| {
            format!(
                "Chapters were made at revision {r} and the edit changed since (now {}): run \
                 `chapters` again, as the last step before export.",
                document.revision
            )
        }))
    })
    .ok()
    .flatten()
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ScanArgs {
    /// The preset to measure the passes with: gentle, balanced (default), tight or aggressive.
    #[serde(default)]
    pub preset: Option<Preset>,
}

/// What the recording has and what each pass would do, for the questions a method asks.
fn scan(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ScanArgs = params(args)?;
    // A level asked for, else the project's own levels.
    let preset = args.preset;
    let (mut lines, transcribed, cameras, mouse) =
        with_reader(ctx.state, |reader| {
            let document = reader.document();
            let all = sounds(reader);
            let mut lines = vec![format!(
                "Scan of \"{}\", {} long, measured with {}; nothing was changed.",
                reader.summary.name,
                clock(document.duration_us()),
                match preset {
                    Some(level) => format!("the {} level", one_line(&level).trim_matches('"')),
                    None => "the project's cleanup settings".into(),
                },
            )];
            let describe = |s: &Sound| {
                let mut notes = vec![if s.transcribed {
                    "transcribed"
                } else {
                    "not transcribed"
                }];
                if !s.placed {
                    notes.push("not on the timeline");
                }
                format!("{} ({})", s.key, notes.join(", "))
            };
            let mics: Vec<&Sound> = all.iter().filter(|s| s.speech).collect();
            lines.push(match mics.len() {
                0 => "Microphones: none, so nothing to transcribe or cut by speech.".to_string(),
                1 => format!("Microphones: 1, {}.", describe(mics[0])),
                n => format!(
                "Microphones: {n}, {}. Silence can listen to all of them (`stream: speech`, cuts \
                 only where every one is quiet) or one.",
                mics.iter().map(|s| describe(s)).collect::<Vec<_>>().join(", ")
            ),
            });
            let others: Vec<&str> = all
                .iter()
                .filter(|s| !s.speech && !s.added)
                .map(|s| s.key.as_str())
                .collect();
            if !others.is_empty() {
                lines.push(format!(
                    "Other sound: {} (game or desktop; `protect` keeps it from being cut; \
                     `moments` finds the jokes, fails and wins in it).",
                    others.join(", ")
                ));
            }
            let cameras: Vec<String> = document
                .assets
                .iter()
                .flat_map(|a| {
                    a.streams
                        .iter()
                        .filter(|s| s.role == Role::Webcam)
                        .map(move |s| format!("{}.{}", a.id, s.id))
                })
                .collect();
            lines.push(if cameras.is_empty() {
                "Cameras: none, so no webcam questions.".to_string()
            } else {
                format!(
                    "Cameras: {} ({}), base layout {}.",
                    cameras.len(),
                    cameras.join(", "),
                    super::layouts::describe(&document.layouts.base)
                )
            });
            let mouse: usize = reader
                .recordings()
                .filter_map(|a| {
                    crate::telemetry::reader::read_telemetry(std::path::Path::new(&a.path)).ok()
                })
                .map(|t| t.events.len())
                .sum();
            lines.push(if mouse == 0 {
                "Mouse data: none, so no zooms or picked layouts from it.".to_string()
            } else {
                format!("Mouse data: {mouse} events.")
            });
            Ok((
                lines,
                all.iter().any(|s| s.transcribed),
                !cameras.is_empty(),
                mouse > 0,
            ))
        })?;

    let view = tc::transcript_settings_get_impl();
    let key = |source: &Option<String>| {
        if source.is_some() {
            "key set"
        } else {
            "no key"
        }
    };
    lines.push(format!(
        "Transcribers: online by default (`provider: auto`, Scribe detects the language): \
         ElevenLabs {}, then OpenRouter {}. Local: parakeet {} (free, English only, when the \
         user asks).",
        key(&view.elevenlabs_key_source),
        key(&view.openrouter_key_source),
        match not_ready(&view, crate::transcript::ProviderKind::Parakeet) {
            None => "ready".to_string(),
            Some(reason) => format!("not ready: {reason}"),
        },
    ));
    let ai = tc::ai_settings_get_impl();
    let (provider, key) = match ai.in_use {
        crate::ai::AiProvider::OpenAi => ("OpenAI", &ai.openai_key_source),
        crate::ai::AiProvider::OpenRouter => ("OpenRouter", &ai.openrouter_key_source),
    };
    lines.push(if key.is_some() {
        format!("AI key: {provider} key set (chapters and finding clips can run). `fillers` runs the rules and the {provider} review together.")
    } else {
        format!("AI key: none for {provider}, so no chapters or found clips. Fillers and retakes are reviewed in-house by you (`fillers_review`), then `fillers` cuts them with the rules' finds.")
    });

    // Each pass as a dry run; one that can't run says why and the rest go on.
    fn pass(lines: &mut Vec<String>, label: &str, outcome: Result<String, String>) {
        lines.push(match outcome {
            Ok(found) => format!("{label}: {}", found.replace('\n', " ")),
            Err(error) => format!("{label}: could not check: {error}"),
        })
    }
    let dry = Some(false);
    pass(
        &mut lines,
        "Mouth noises",
        run_noises(
            ctx,
            NoiseArgs {
                sensitivity: preset.map(Preset::noise_sensitivity),
                apply: dry,
                ..Default::default()
            },
        ),
    );
    // The gap pass is a tutorial's jump cut; the audio silence pass is the option.
    let silence = |lines: &mut Vec<String>| {
        pass(
            lines,
            "Silence from the audio (optional)",
            run_silence(
                ctx,
                SilenceArgs {
                    preset,
                    apply: dry,
                    ..Default::default()
                },
            ),
        )
    };
    if transcribed {
        pass(
            &mut lines,
            "Gaps between words (the jump cut)",
            run_silence(
                ctx,
                SilenceArgs {
                    mode: SilenceMode::Gaps,
                    preset,
                    apply: dry,
                    ..Default::default()
                },
            ),
        );
        silence(&mut lines);
        pass(
            &mut lines,
            "Fillers and retakes (the rules, plus any saved review)",
            run_fillers(
                ctx,
                FillerArgs {
                    apply: dry,
                    // A dry run never spends the user's AI key.
                    review: Some(FillerReview::InHouse),
                    ..Default::default()
                },
            ),
        );
    } else {
        lines.push(
            "Gaps between words (the jump cut), fillers and retakes: transcribe first.".into(),
        );
        silence(&mut lines);
    }
    if cameras {
        pass(
            &mut lines,
            "Layouts",
            super::layouts::run_pick(ctx, None, None, dry != Some(false)),
        );
    }
    if mouse {
        let added = with_reader(ctx.state, |reader| Ok(reader.document().zooms.len()))?;
        pass(
            &mut lines,
            "Zooms",
            run_zooms(
                ctx,
                ZoomArgs {
                    apply: dry,
                    ..Default::default()
                },
            )
            .map(|found| format!("{found} {} already in the edit.", plural(added, "zoom"))),
        );
    }
    if let Some(running) = ctx.host.transcripts().running.lock().clone() {
        lines.push(format!("Busy: {running}."));
    }
    text(lines.join("\n"))
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpenArgs {
    /// A project folder (a .aero recording is made into one with `create`).
    pub path: String,
}

fn open(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: OpenArgs = params(args)?;
    commands::open_project_impl(ctx.state, args.path.clone()).map_err(|e| {
        if e.starts_with("That folder is a recording") {
            "That folder is a recording, not a project, so it can't be opened. If it is a take \
             for a short, import it into the open project with `media_import` and make the \
             short with `short_from_take`. To edit it as the video, make a new project from it \
             with `create` and `recording`."
                .to_string()
        } else {
            e
        }
    })?;
    ctx.host.project_opened(&args.path);
    ctx.changed_proposals();
    text(format!("Opened.\n{}", status_text(ctx)?))
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CreateArgs {
    pub name: String,
    /// A .aero recording folder to edit.
    #[serde(default)]
    pub recording: Option<String>,
    /// The folder to make the project in. Default: the app's projects folder.
    #[serde(default)]
    pub location: Option<String>,
    /// A channel's name: the video starts with its preset and style.
    #[serde(default)]
    pub channel: Option<String>,
}

fn create(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: CreateArgs = params(args)?;
    let channel = match args.channel.as_deref() {
        Some(name) => Some(crate::channels::find(&ctx.host.config_dir(), name)?.id),
        None => None,
    };
    let opened = commands::create_project_impl(
        ctx.state,
        &args.name,
        args.location.as_deref(),
        args.recording.as_deref(),
        channel.as_deref(),
    )?;
    let path = opened.project_path.unwrap_or_default();
    ctx.host.project_opened(&path);
    ctx.changed_proposals();
    text(format!(
        "Created {path} and opened it.\n{}",
        status_text(ctx)?
    ))
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CheckpointArgs {
    /// list, save, restore, describe, versions or back.
    pub op: String,
    /// For save: what to call it, such as "clean cut".
    #[serde(default)]
    pub name: Option<String>,
    /// For restore: the checkpoint's id from list (`c-2`).
    #[serde(default)]
    pub id: Option<String>,
    /// For describe: what the user asked for, word for word.
    #[serde(default)]
    pub words: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    /// For back: the version's number.
    #[serde(default)]
    pub version: Option<u32>,
}

fn checkpoint(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: CheckpointArgs = params(args)?;
    match args.op.trim() {
        "list" => with_reader(ctx.state, |reader| {
            let checkpoints = reader.history().steps().checkpoints();
            if checkpoints.is_empty() {
                return text("No checkpoints yet.".to_string());
            }
            let lines: Vec<String> = checkpoints
                .iter()
                .rev()
                .map(|c| {
                    format!(
                        "{}: \"{}\", {}{}",
                        c.id,
                        c.name,
                        c.at,
                        if c.auto { " (saved by the app)" } else { "" }
                    )
                })
                .collect();
            text(lines.join("\n"))
        }),
        "save" => {
            let name = args
                .name
                .filter(|n| !n.trim().is_empty())
                .ok_or("save needs `name`: what to call this moment, such as \"clean cut\"")?;
            let saved = {
                let _guard = ctx.state.command_lock.lock();
                let mut opened = ctx.state.opened_project.lock();
                let reader = opened.as_mut().ok_or(super::tools::NO_PROJECT_MESSAGE)?;
                // Checked again under the lock: a call for project A never saves B (GAP-029).
                if ctx
                    .project
                    .as_ref()
                    .is_some_and(|p| *p != reader.summary.project_handle)
                {
                    return Err(super::tools::OTHER_PROJECT_MESSAGE.into());
                }
                reader.save_checkpoint(&name)?
            };
            text(format!(
                "Saved checkpoint {} \"{}\": the edit, {} and the caption marks. \
                 `checkpoint` op restore with this id goes back to it.",
                saved.id,
                saved.name,
                plural(saved.graphics.len(), "graphic")
            ))
        }
        "restore" => {
            let id = args.id.ok_or("restore needs `id` (from op list)")?;
            let before = opened(ctx)?;
            let (what, view) = crate::commands::proposals::with_proposals(
                ctx.state,
                ctx.project.as_deref(),
                |reader, proposals| {
                    crate::proposals::restore_checkpoint(reader, proposals, before.revision, &id)
                        .map(|(_, what)| what)
                },
            )?;
            ctx.host.transcript_changed();
            let mut answer = undone(ctx, &before, &what)?;
            if let Some(warning) = view.warning {
                answer.push(Output::Text(warning));
            }
            Ok(answer)
        }
        "describe" => {
            let note = crate::project::history::VersionNote {
                words: args.words,
                model: args.model,
                summary: args.summary,
            };
            if note == Default::default() {
                return Err("describe needs `words`, `model` or `summary`".into());
            }
            let _guard = ctx.state.command_lock.lock();
            let mut opened = ctx.state.opened_project.lock();
            let reader = opened.as_mut().ok_or(super::tools::NO_PROJECT_MESSAGE)?;
            if ctx
                .project
                .as_ref()
                .is_some_and(|p| *p != reader.summary.project_handle)
            {
                return Err(super::tools::OTHER_PROJECT_MESSAGE.into());
            }
            let number = reader.note_version(&ctx.agent, note)?;
            text(format!("This run is V{number} in the user's History."))
        }
        "versions" => with_reader(ctx.state, |reader| {
            let versions = reader.history().steps().versions();
            if versions.is_empty() {
                return text("No versions yet: each agent run that changes the edit is one.");
            }
            let lines: Vec<String> = versions
                .iter()
                .map(|v| {
                    let mut line = format!("V{}", v.number);
                    if v.current {
                        line.push_str(" (now)");
                    }
                    if v.undone {
                        line.push_str(" (undone)");
                    }
                    if let Some(words) = &v.note.words {
                        line.push_str(&format!(" \"{words}\""));
                    }
                    let what = v.note.summary.clone();
                    let what = what.unwrap_or_else(|| v.changes.join(", "));
                    let what: String = what.chars().take(200).collect();
                    format!("{line}: {what}, {}", v.ended_at)
                })
                .collect();
            text(lines.join("\n"))
        }),
        "back" => {
            let number = args
                .version
                .ok_or("back needs `version`: a number from op versions")?;
            let before = opened(ctx)?;
            let (what, view) = crate::commands::proposals::with_proposals(
                ctx.state,
                ctx.project.as_deref(),
                |reader, proposals| {
                    crate::proposals::go_to_version(reader, proposals, before.revision, number)
                        .map(|(_, what)| what)
                },
            )?;
            let mut answer = undone(ctx, &before, &what)?;
            if let Some(warning) = view.warning {
                answer.push(Output::Text(warning));
            }
            Ok(answer)
        }
        other => Err(format!(
            "No op {other}: `op` is list, save, restore, describe, versions or back"
        )),
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct UndoArgs {
    /// Undo your whole run as one step instead of the last change.
    #[serde(default)]
    pub run: bool,
}

fn undo(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: UndoArgs = params(args)?;
    let before = opened(ctx)?;
    if args.run {
        let (what, view) = crate::commands::proposals::with_proposals(
            ctx.state,
            ctx.project.as_deref(),
            |reader, proposals| {
                crate::proposals::undo_run(reader, proposals, before.revision, Some(&ctx.agent))
                    .map(|(_, what)| what)
            },
        )?;
        let mut answer = undone(ctx, &before, &format!("{what}."))?;
        if let Some(warning) = view.warning {
            answer.push(Output::Text(warning));
        }
        return Ok(answer);
    }
    let label = with_reader(ctx.state, |r| {
        Ok(r.history().undo_label().map(str::to_string))
    })?;
    commands::project_undo_impl(ctx.state, before.handle.clone(), before.revision, None)?;
    let what = match label {
        Some(label) => format!("Undid \"{label}\"."),
        None => "Undid the last change.".into(),
    };
    undone(ctx, &before, &what)
}

fn redo(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    params::<NoArgs>(args)?;
    let before = opened(ctx)?;
    let label = with_reader(ctx.state, |r| {
        Ok(r.history().redo_label().map(str::to_string))
    })?;
    commands::project_redo_impl(ctx.state, before.handle.clone(), before.revision, None)?;
    let what = match label {
        Some(label) => format!("Redid \"{label}\"."),
        None => "Redid the last undone change.".into(),
    };
    undone(ctx, &before, &what)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SpeedArgs {
    /// How fast to play, from 0.25 to 8 (2 is twice as fast, 1 normal). Leave it out to list
    /// what plays at other speeds.
    #[serde(default)]
    pub speed: Option<f64>,
    /// Clip ids; the clips linked to them change too.
    #[serde(default)]
    pub clips: Vec<String>,
    /// A range of the timeline instead of clips (edited microseconds).
    #[serde(default)]
    pub from_us: Option<u64>,
    #[serde(default)]
    pub to_us: Option<u64>,
    /// Overrides magnetic for this change.
    #[serde(default)]
    pub ripple: Option<bool>,
    /// A short or clip (id or title), for its own timeline instead of the video's.
    #[serde(default)]
    pub short: Option<String>,
}

fn speed(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let mut args: SpeedArgs = params(args)?;
    // A short or clip by its title too.
    if let Some(wanted) = &args.short {
        args.short = Some(short_named(ctx, wanted)?.id);
    }
    let before = opened(ctx)?;
    let report = |ctx: &Ctx| -> Result<Vec<String>, String> {
        with_reader(ctx.state, |reader| {
            let document = reader.document();
            let sequence = match &args.short {
                None => &document.sequence,
                Some(id) => {
                    let short = document
                        .shorts
                        .iter()
                        .find(|s| &s.id == id)
                        .ok_or_else(|| format!("No short {id}"))?;
                    &short
                        .edit
                        .as_ref()
                        .ok_or_else(|| format!("{id} has no timeline of its own yet"))?
                        .sequence
                }
            };
            let lines: Vec<String> = sequence
                .tracks
                .iter()
                .flat_map(|t| t.clips.iter().map(move |c| (t, c)))
                .filter(|(_, c)| c.speed != 1.0)
                .map(|(t, c)| {
                    format!(
                        "{} on {}: {} at {}-{}, playing {}-{} of {}.",
                        c.id,
                        sequence.number(&t.id).unwrap_or_default(),
                        super::views::speed_label(c.speed),
                        clock(c.start_us),
                        clock(c.end_us()),
                        clock(c.in_us),
                        clock(c.out_us()),
                        document
                            .asset(&c.asset)
                            .map_or(c.asset.as_str(), |a| a.name.as_str())
                    )
                })
                .collect();
            Ok(lines)
        })
    };
    let Some(speed) = args.speed else {
        let lines = report(ctx)?;
        return text(if lines.is_empty() {
            "Every clip plays at normal speed.".to_string()
        } else {
            lines.join(
                "
",
            )
        });
    };
    let range = match (args.from_us, args.to_us) {
        (Some(start_us), Some(end_us)) => Some(crate::zoom::EditedRange { start_us, end_us }),
        (None, None) => None,
        _ => return Err("Give `fromUs` and `toUs` together".into()),
    };
    if range.is_none() && args.clips.is_empty() {
        return Err("Give `clips` or `fromUs` and `toUs`".into());
    }
    commands::project_sequence_edit_impl(
        ctx.state,
        before.handle.clone(),
        before.revision,
        crate::sequence::edit::SequenceEdit::SetSpeed {
            clip_ids: args.clips.clone(),
            speed,
            range,
            ripple: args.ripple,
        },
        args.short.clone(),
    )?;
    let mut lines = report(ctx)?;
    if lines.is_empty() {
        lines.push("Every clip plays at normal speed now.".into());
    }
    text(applied(ctx, "speed", &before, lines)?)
}

fn undone(ctx: &Ctx, before: &Open, what: &str) -> Result<Vec<Output>, String> {
    let after = opened(ctx)?;
    ctx.changed_project();
    ctx.changed_proposals();
    // The length only when it changed, as `applied` says it.
    let length = if after.duration == before.duration {
        String::new()
    } else {
        format!(
            " Length {} → {}.",
            clock(before.duration),
            clock(after.duration)
        )
    };
    text(format!("{what}{length} Revision {}.", after.revision))
}

// ---------------------------------------------------------------------------------------
// Cleanup passes.

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeArgs {
    /// Sound key such as `rec-1.mic` (see status). Default: all speech on the timeline.
    #[serde(default)]
    pub stream: Option<String>,
    /// Transcribe again even if it already is.
    #[serde(default)]
    pub force: bool,
    /// auto (default): online, ElevenLabs then OpenRouter. parakeet: on this computer, free,
    /// English only. elevenlabs or openrouter: that online route first. The app's saved
    /// settings stay as they are.
    #[serde(default)]
    pub provider: Transcriber,
    /// auto (default online: Scribe detects it), en or el. Parakeet is always English.
    #[serde(default)]
    pub language: Option<crate::transcript::SpokenLanguage>,
    /// A file of timed words made elsewhere (JSON, SRT, VTT), read instead.
    #[serde(default)]
    pub from: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Transcriber {
    #[default]
    Auto,
    Parakeet,
    Elevenlabs,
    Openrouter,
}

impl Transcriber {
    /// Parakeet, or the online route tried first.
    fn kind(self) -> crate::transcript::ProviderKind {
        match self {
            Transcriber::Parakeet => crate::transcript::ProviderKind::Parakeet,
            Transcriber::Auto | Transcriber::Elevenlabs => {
                crate::transcript::ProviderKind::ElevenLabs
            }
            Transcriber::Openrouter => crate::transcript::ProviderKind::OpenRouter,
        }
    }
}

/// Why a transcriber can't run now, if it can't.
pub(super) fn not_ready(
    view: &crate::transcript::settings::TranscriptSettingsView,
    kind: crate::transcript::ProviderKind,
) -> Option<String> {
    use crate::transcript::ProviderKind::*;
    match kind {
        Parakeet if !view.parakeet_available => Some("Parakeet is not part of this build".into()),
        Parakeet if !view.parakeet_model_present => Some(
            "the Parakeet model is not downloaded yet (Transcription settings in the app)".into(),
        ),
        // Online, either route will do: the other is tried when the first has no key.
        ElevenLabs | OpenRouter
            if view.elevenlabs_key_source.is_none() && view.openrouter_key_source.is_none() =>
        {
            Some(
                "no ElevenLabs or OpenRouter key is set (Transcription settings in the app)".into(),
            )
        }
        _ => None,
    }
}

fn transcribe(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    text(run_transcribe(ctx, params(args)?)?)
}

fn run_transcribe(ctx: &Ctx, args: TranscribeArgs) -> Result<String, String> {
    let keys = heard_keys(ctx, args.stream.clone())?;
    if let Some(from) = &args.from {
        let [key] = keys.as_slice() else {
            return Err("`from` reads one sound's words: give `stream` too.".into());
        };
        return import_one(ctx, key.to_string(), from);
    }
    let lines = on_each(&keys, |key| {
        // Stopped: the recordings done so far keep their words.
        ctx.stop_point()?;
        transcribe_one(ctx, key.to_string(), &args).map(|line| vec![line])
    })?;
    Ok(lines.join("\n"))
}

fn import_one(ctx: &Ctx, key: String, from: &str) -> Result<String, String> {
    let open = opened(ctx)?;
    let result = tc::transcript_import_impl(
        ctx.state,
        open.handle,
        key.clone(),
        std::path::Path::new(from),
    )?;
    ctx.host.transcript_changed();
    let kept = result
        .view
        .words
        .iter()
        .filter(|w| w.edited_start_us.is_some())
        .count();
    let mut line = format!(
        "Imported {key} from {from}: {}, {kept} on the timeline.",
        plural(result.view.words.len(), "word")
    );
    for diagnostic in result.diagnostics {
        line.push_str(&format!(" {diagnostic}"));
    }
    Ok(line)
}

fn transcribe_one(ctx: &Ctx, key: String, args: &TranscribeArgs) -> Result<String, String> {
    let open = opened(ctx)?;
    let existing = with_reader(ctx.state, |reader| {
        store::load_transcript(reader.root(), &key)
    })?;
    if let (Some(transcript), false) = (&existing, args.force) {
        return Ok(format!(
            "{key} is already transcribed ({}); `force: true` transcribes it again.",
            plural(transcript.words.len(), "word")
        ));
    }
    let view = tc::transcript_settings_get_impl();
    let provider = args.provider.kind();
    if let Some(reason) = not_ready(&view, provider) {
        return Err(format!("Can't transcribe with {provider:?}: {reason}."));
    }
    use crate::transcript::SpokenLanguage;
    let language = match provider {
        crate::transcript::ProviderKind::Parakeet => SpokenLanguage::English,
        _ => args.language.unwrap_or(SpokenLanguage::Auto),
    };
    let result = ctx.transcript_job(|| {
        tc::transcript_run_impl(
            ctx.state,
            ctx.host.transcripts(),
            open.handle,
            key.clone(),
            tc::TranscribeWith {
                provider: Some(provider),
                language: Some(language),
            },
            &mut |p| ctx.progress(p.fraction, &p.message),
        )
    })?;
    let provider = result.view.provider;
    ctx.host.transcript_changed();
    let kept = result
        .view
        .words
        .iter()
        .filter(|w| w.edited_start_us.is_some())
        .count();
    let mut line = format!(
        "Transcribed {key} with {provider:?}: {}, {kept} on the timeline.",
        plural(result.view.words.len(), "word")
    );
    for diagnostic in result.diagnostics {
        line.push_str(&format!(" {diagnostic}"));
    }
    // GAM-3: words mixing alphabets are mishearings to fix, never cuts.
    let mixed = crate::transcript::language::mixed_alphabet_words(
        result.view.words.iter().map(|w| w.word.text.as_str()),
    );
    let speech = speech(ctx, Some(&key))?;
    let named = |id: &str| match speech.read_voices().next() {
        Some(voice) => speech.name(voice, id),
        None => id.to_string(),
    };
    if !mixed.is_empty() {
        const SHOWN: usize = 10;
        let mut listed: Vec<String> = mixed
            .iter()
            .take(SHOWN)
            .map(|&i| {
                let w = &result.view.words[i].word;
                format!(
                    "\"{}\" {} ({})",
                    w.text,
                    super::tools::clock(w.source_start_us),
                    named(&w.id)
                )
            })
            .collect();
        if mixed.len() > SHOWN {
            listed.push(format!("{} more", mixed.len() - SHOWN));
        }
        line.push_str(&format!(
            " Mixed alphabets, likely misheard (fix with transcript_fix, never cut): {}.",
            listed.join(", ")
        ));
    }
    Ok(line)
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct NoiseArgs {
    /// Sound key. Default: all speech on the timeline.
    #[serde(default)]
    pub stream: Option<String>,
    /// 0 finds only obvious noises, 1 faint ones too. Default 0.5.
    #[serde(default)]
    pub sensitivity: Option<f32>,
    /// Room muted either side of a noise (never into speech), ms. Default 20.
    #[serde(default)]
    pub padding_ms: Option<u32>,
    /// Also mute noises right next to words (off by default: they can clip speech).
    #[serde(default)]
    pub near_speech: bool,
    /// false: only report what was found. Default true.
    #[serde(default)]
    pub apply: Option<bool>,
    /// Automatic mode: apply only if it looks right, else say why (no dry run first).
    #[serde(default)]
    pub guard: bool,
    /// A short or clip (id or title): its own timeline and muted noises. Default: the take short the
    /// sound is the voice of, else the video.
    #[serde(default)]
    pub short: Option<String>,
}

fn mouth_noises(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    text(run_noises(ctx, params(args)?)?)
}

/// Automatic mode's check before a pass cuts `cut_us` from the video (`guard: true`): why it
/// waits for the user instead, if it should. A pass cutting more than a quarter of the video
/// looks wrong, or more than half when it only cuts gaps between words (`no_words`): slow
/// speech is a third pauses (George's 8 Dec tutorial: 34%). So does the whole cleanup coming to
/// more than half of what was recorded for it (its pauses aside). A take (`key` the voice of a
/// take short) is cut much tighter: it is not guarded.
fn cut_looks_wrong(
    ctx: &Ctx,
    before: &Open,
    cut_us: u64,
    no_words: bool,
    key: Option<&str>,
) -> Result<Option<String>, String> {
    let (take, recorded) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let take = key.is_some_and(|key| {
            document
                .shorts
                .iter()
                .any(|s| s.take.as_ref().is_some_and(|t| t.voice == key))
        });
        let on_video: std::collections::HashSet<&str> = document
            .sequence
            .clips()
            .map(|(_, c)| c.asset.as_str())
            .collect();
        let recorded: u64 = reader
            .recordings()
            .filter(|a| on_video.contains(a.id.as_str()))
            .map(|a| {
                let paused: u64 = a
                    .pauses
                    .iter()
                    .map(|p| p.end_us.saturating_sub(p.start_us))
                    .sum();
                a.duration_us.saturating_sub(paused)
            })
            .sum();
        Ok((take, recorded))
    })?;
    if take {
        return Ok(None);
    }
    let after = before.duration.saturating_sub(cut_us);
    let (share, called) = if no_words {
        (2, "half")
    } else {
        (4, "a quarter")
    };
    Ok(if cut_us.saturating_mul(share) > before.duration {
        Some(format!(
            "it would cut {} of {} (more than {called})",
            clock(cut_us),
            clock(before.duration)
        ))
    } else if recorded > 0 && recorded.saturating_sub(after).saturating_mul(2) > recorded {
        Some(format!(
            "the cleanup would come to {} of the {} recorded (more than half)",
            clock(recorded.saturating_sub(after)),
            clock(recorded)
        ))
    } else {
        None
    })
}

/// The line that says a guarded pass waits for the user.
fn held(reason: &str) -> String {
    format!(
        "Not applied: {reason}. Ask the user with these numbers; on their go, run it again \
         without `guard`."
    )
}

/// The voice of take short `short` (id or title), for a pass given a short but no stream.
fn take_voice(ctx: &Ctx, short: Option<&str>) -> Result<Option<String>, String> {
    match short {
        Some(short) => Ok(short_named(ctx, short)?.take.map(|t| t.voice)),
        None => Ok(None),
    }
}

fn run_noises(ctx: &Ctx, args: NoiseArgs) -> Result<String, String> {
    let before = opened(ctx)?;
    let stream = match &args.stream {
        Some(stream) => Some(stream.clone()),
        None => take_voice(ctx, args.short.as_deref())?,
    };
    let keys = heard_keys(ctx, stream)?;
    let lines = on_each(&keys, |key| noises_in(ctx, key.to_string(), &args))?;
    applied(ctx, "mouth_noises", &before, lines)
}

fn noises_in(ctx: &Ctx, key: String, args: &NoiseArgs) -> Result<Vec<String>, String> {
    let before = opened(ctx)?;
    ctx.progress(0.1, &format!("Listening for mouth noises in {key}"));
    let scan = commands::noises::detect_mouth_noises_impl(
        ctx.state,
        before.handle.clone(),
        key.clone(),
        crate::dsp::noises::NoiseConfig {
            sensitivity: match args.sensitivity {
                Some(sensitivity) => sensitivity,
                None => with_reader(ctx.state, |reader| {
                    Ok(reader.document().cleanup.mouth_noise_sensitivity)
                })?,
            },
            padding_ms: args.padding_ms.unwrap_or(20),
        },
        args.short.clone(),
    )?;
    // Places the scan found; muted moments it does not list (kind None) are not new finds.
    let places: Vec<_> = scan.noises.iter().filter(|n| n.kind.is_some()).collect();
    let mut kinds = std::collections::BTreeMap::<String, usize>::new();
    for noise in &places {
        if let Some(kind) = noise.kind {
            *kinds.entry(format!("{kind:?}").to_lowercase()).or_default() += 1;
        }
    }
    let found: Vec<String> = kinds.iter().map(|(k, n)| format!("{n} {k}")).collect();
    let already = places.iter().filter(|n| n.muted).count();
    let chosen: Vec<_> = places
        .iter()
        .filter(|n| !n.muted && (args.near_speech || !n.near_speech))
        .collect();
    let near = places.iter().filter(|n| !n.muted && n.near_speech).count();
    let noises: u32 = places.iter().map(|n| n.count).sum();
    let mut lines = vec![format!(
        "Found {} in {key}, in {}{}{}.",
        plural(noises as usize, "mouth noise"),
        plural(places.len(), "place"),
        if found.is_empty() {
            String::new()
        } else {
            format!(" ({})", found.join(", "))
        },
        if already > 0 {
            format!(", {already} already muted")
        } else {
            String::new()
        },
    )];
    if !scan.guarded {
        lines.push(
            "There is no transcript for this sound, so nothing guards the words: transcribe first."
                .into(),
        );
    }
    let hold = (args.guard && !scan.guarded && !chosen.is_empty())
        .then(|| held("no transcript guards the words"));
    if let Some(line) = &hold {
        lines.push(line.clone());
    }
    if args.apply.unwrap_or(true) && hold.is_none() && !chosen.is_empty() {
        let ranges = chosen.iter().flat_map(|n| n.parts.clone()).collect();
        commands::noises::project_noise_mutes_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            key,
            ranges,
            false,
            args.short.clone(),
        )?;
        lines.push(format!(
            "Muted {}{}.",
            chosen.len(),
            if near > 0 && !args.near_speech {
                format!("; left {near} next to words alone (`nearSpeech: true` mutes them too)")
            } else {
                String::new()
            }
        ));
    } else if !chosen.is_empty() {
        lines.push(format!("{} would be muted.", chosen.len()));
    } else if near > 0 {
        lines.push(format!(
            "None to mute: all {near} are next to words (`nearSpeech: true` mutes them too)."
        ));
    }
    lines.extend(scan.diagnostics);
    Ok(lines)
}

/// How hard jump cuts cut. The same values as the Jump cuts dialog
/// (front-end/src/lib/jumpCutConfig.ts); keep them in step.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Preset {
    Gentle,
    #[default]
    Balanced,
    Tight,
    Aggressive,
}

impl Preset {
    /// Silence: quieter than (dB), longer than (ms), room kept around words (ms).
    fn silence(self) -> (f32, u32, u32) {
        match self {
            Preset::Gentle => (-48.0, 600, 80),
            Preset::Balanced => (-42.0, 250, 40),
            Preset::Tight => (-36.0, 100, 10),
            Preset::Aggressive => (-30.0, 60, 0),
        }
    }

    /// Gaps without words: longer than (ms), room (ms), refine quiet word edges.
    fn gaps(self) -> (u32, u32, bool) {
        match self {
            Preset::Gentle => (300, 80, false),
            Preset::Balanced => (150, 40, true),
            Preset::Tight => (60, 10, true),
            Preset::Aggressive => (20, 0, true),
        }
    }

    /// Mouth-noise sensitivity.
    fn noise_sensitivity(self) -> f32 {
        match self {
            Preset::Gentle => 0.35,
            Preset::Balanced => 0.5,
            Preset::Tight => 0.6,
            Preset::Aggressive => 0.7,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SilenceMode {
    /// Quiet in the audio.
    #[default]
    Silence,
    /// Gaps between transcribed words (breaths and noises included).
    Gaps,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct SilenceArgs {
    /// `silence` (default, from the audio) or `gaps` (from the transcript).
    #[serde(default)]
    pub mode: SilenceMode,
    /// gentle, balanced (default), tight or aggressive.
    #[serde(default)]
    pub preset: Option<Preset>,
    /// Silence: quieter than this counts as a pause, dB (-60 to -20).
    #[serde(default)]
    pub threshold_db: Option<f32>,
    /// Silence: set the level from each sound instead of thresholdDb, 0 to 1 (higher cuts more).
    #[serde(default)]
    pub auto_level: Option<f32>,
    /// Silence: keep quiet speech a model hears.
    #[serde(default)]
    pub speech_guard: Option<bool>,
    /// Pauses (or gaps) shorter than this stay, ms.
    #[serde(default)]
    pub min_duration_ms: Option<u32>,
    /// Room kept around words, ms (0 to 300).
    #[serde(default)]
    pub padding_ms: Option<u32>,
    /// Gaps: trim quiet word tails measured in the audio.
    #[serde(default)]
    pub refine_word_edges: Option<bool>,
    /// Gaps: the level of those tails, dB.
    #[serde(default)]
    pub edge_threshold_db: Option<f32>,
    /// Gaps: keep every sound the transcriber tagged between words ("[keyboard clacking]").
    /// Default: the cleanup setting, off; laughs, screams and cheers always stay.
    #[serde(default)]
    pub keep_sound_events: Option<bool>,
    /// Sound key to listen to, or `speech` for every microphone (cut only where all are quiet;
    /// gaps then need each transcribed). Default: all speech on the timeline.
    #[serde(default)]
    pub stream: Option<String>,
    /// A second sound to keep: cut only where it is quiet too (music, game or video sound).
    #[serde(default)]
    pub protect: Option<String>,
    /// false: only report what was found. Default true.
    #[serde(default)]
    pub apply: Option<bool>,
    /// Automatic mode: apply only if it looks right, else say why (no dry run first).
    #[serde(default)]
    pub guard: bool,
    /// A short made from a take (its id): clean its own timeline, the take, instead of the
    /// video's. Its speech is listened to unless `stream` says otherwise.
    #[serde(default)]
    pub short: Option<String>,
}

/// What a cutting pass says when the cleanup setting `muteOnly` is on (GAM-3).
const MUTED_ONLY: &str =
    "Muted the microphone there instead of cutting (setting muteOnly): picture and other sound play on.";

/// Whether the video's cutting passes mute the microphones instead of cutting.
fn mutes_only(ctx: &Ctx) -> Result<bool, String> {
    with_reader(ctx.state, |reader| Ok(reader.document().cleanup.mute_only))
}

fn silence(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    text(run_silence(ctx, params(args)?)?)
}

/// Every sound the timeline plays as speech, scanned together (the backend's `ALL_SPEECH`).
const ALL_SPEECH: &str = "speech";

/// `keys` as the silence passes name them: one sound, or all the speech together.
fn one_or_all(mut keys: Vec<String>) -> String {
    match keys.len() {
        1 => keys.remove(0),
        _ => ALL_SPEECH.to_string(),
    }
}

fn run_silence(ctx: &Ctx, args: SilenceArgs) -> Result<String, String> {
    let before = opened(ctx)?;
    // A level asked for, else the project's own (from its preset unless changed there).
    let ours = with_reader(ctx.state, |reader| Ok(reader.document().cleanup.clone()))?;
    let levels = match args.preset {
        Some(preset) => {
            let (threshold_db, min_duration_ms, padding_ms) = preset.silence();
            let (gap_min, gap_padding, refine) = preset.gaps();
            crate::preset::settings::CleanupSettings {
                silence: crate::preset::settings::SilenceLevel {
                    threshold_db,
                    min_duration_ms,
                    padding_ms,
                },
                gaps: crate::preset::settings::GapLevel {
                    min_duration_ms: gap_min,
                    padding_ms: gap_padding,
                    refine_word_edges: refine,
                    edge_threshold_db: ours.gaps.edge_threshold_db,
                    keep_sound_events: ours.gaps.keep_sound_events,
                },
                ..ours
            }
        }
        None => ours,
    };
    let short = args
        .short
        .as_deref()
        .map(|s| take_short_id(ctx, s))
        .transpose()?;
    let short = short.as_deref();
    let before = before.on_short(ctx, short)?;
    // Tagged sounds between words: the gap pass's own call, else the setting.
    let keep_sound_events = match args.mode {
        SilenceMode::Gaps => Some(
            args.keep_sound_events
                .unwrap_or(levels.gaps.keep_sound_events),
        ),
        SilenceMode::Silence => None,
    };
    let (result, described) = match args.mode {
        SilenceMode::Silence => {
            let level = &levels.silence;
            let config = crate::dsp::SilenceConfig {
                threshold_db: args.threshold_db.unwrap_or(level.threshold_db),
                min_duration_ms: args.min_duration_ms.unwrap_or(level.min_duration_ms),
                padding_ms: args.padding_ms.unwrap_or(level.padding_ms),
                auto_level: args.auto_level,
                window_ms: None,
                step_ms: None,
                channel_policy: None,
                below_speech_db: None,
                speech_guard: args.speech_guard,
            };
            let key = match args.stream {
                Some(key) if key == ALL_SPEECH => key,
                None if short.is_some() => ALL_SPEECH.to_string(),
                stream => one_or_all(heard_keys(ctx, stream)?),
            };
            let described = format!(
                "{} below {} dB, at least {:.2} s, {} ms room",
                key,
                config
                    .auto_level
                    .map_or(format!("{}", config.threshold_db), |l| format!(
                        "auto {l:.2}"
                    )),
                config.min_duration_ms as f64 / 1000.0,
                config.padding_ms
            );
            ctx.progress(0.1, &format!("Finding silence in {key}"));
            let result = match args.protect {
                Some(second) => commands::detect_silence_sources_for(
                    ctx.state,
                    before.handle.clone(),
                    vec![key, second],
                    config,
                    short,
                )?,
                None => commands::detect_silence_for(
                    ctx.state,
                    before.handle.clone(),
                    key,
                    config,
                    short,
                )?,
            };
            (result, described)
        }
        SilenceMode::Gaps => {
            let level = &levels.gaps;
            let config = crate::transcript::pauses::TranscriptGapConfig {
                min_duration_ms: args.min_duration_ms.unwrap_or(level.min_duration_ms),
                padding_ms: args.padding_ms.unwrap_or(level.padding_ms),
                refine_word_edges: args.refine_word_edges.unwrap_or(level.refine_word_edges),
                edge_threshold_db: args.edge_threshold_db.unwrap_or(level.edge_threshold_db),
                keep_sound_events: args.keep_sound_events.unwrap_or(level.keep_sound_events),
            };
            // Every microphone: each needs its transcript, which the pass checks.
            let key = match args.stream {
                Some(key) if key == ALL_SPEECH => key,
                None if short.is_some() => ALL_SPEECH.to_string(),
                Some(key) => one_or_all(spoken_keys(ctx, Some(&key))?),
                // Every voice, transcribed or not: the pass says which still needs it.
                None => one_or_all(heard_keys(ctx, None)?),
            };
            let described = format!(
                "{key} gaps without words of at least {:.2} s, {} ms room",
                config.min_duration_ms as f64 / 1000.0,
                config.padding_ms
            );
            ctx.progress(0.1, &format!("Finding gaps without words in {key}"));
            let ids = args.protect.map(|second| vec![key.clone(), second]);
            let result = commands::transcript_pauses::detect_non_speech_gaps_for(
                ctx.state,
                before.handle.clone(),
                key,
                ids,
                config,
                short,
            )?;
            (result, described)
        }
    };
    // Transcript gaps come back unticked (the UI asks the user to listen first); asking for
    // the pass means all of them, so only the audio pass's own selection counts.
    let chosen: Vec<_> = result
        .suggestions
        .iter()
        .filter(|s| s.selected || matches!(args.mode, SilenceMode::Gaps))
        .collect();
    let ranges: Vec<_> = chosen
        .iter()
        .map(|s| crate::zoom::EditedRange {
            start_us: s.start_us,
            end_us: s.end_us,
        })
        .collect();
    // What the cuts would leave between them too short to hear as more than a click.
    let blips = with_reader(ctx.state, |reader| {
        commands::pass_blips(reader, short, &ranges, keep_sound_events)
    })?;
    let total: u64 = ranges
        .iter()
        .chain(&blips)
        .map(|s| s.end_us.saturating_sub(s.start_us))
        .sum();
    let noun = match args.mode {
        SilenceMode::Silence => "pause",
        SilenceMode::Gaps => "gap",
    };
    let and_blips = match blips.is_empty() {
        true => String::new(),
        false => format!(
            " and {} they leave between cuts",
            commands::blips_text(&blips)
        ),
    };
    let mut lines = vec![format!(
        "Found {} ({described}){and_blips}, {:.1} s in all.",
        plural(chosen.len(), noun),
        total as f64 / 1e6
    )];
    // A short's take is cut much tighter than a video: the guard is for the video.
    let hold = match args.guard && short.is_none() && !chosen.is_empty() {
        true => cut_looks_wrong(ctx, &before, total, args.mode == SilenceMode::Gaps, None)?
            .map(|reason| held(&reason)),
        false => None,
    };
    if let Some(line) = &hold {
        lines.push(line.clone());
    }
    if args.apply.unwrap_or(true) && hold.is_none() && !chosen.is_empty() {
        let (_, removed) = commands::transcript_pauses::apply_pass_cuts(
            ctx.state,
            before.handle.clone(),
            before.revision,
            ranges,
            result.transcript_dependencies.clone(),
            short,
            keep_sound_events,
        )?;
        lines.push(match short {
            Some(id) => format!("Cut them from every track of short {id}."),
            None if mutes_only(ctx)? => MUTED_ONLY.into(),
            None => "Cut them from every track.".into(),
        });
        if !removed.is_empty() {
            lines.push(format!("Removed {}.", commands::blips_text(&removed)));
        }
    }
    lines.extend(result.diagnostics);
    applied(
        ctx,
        match args.mode {
            SilenceMode::Silence => "silence",
            SilenceMode::Gaps => "gaps",
        },
        &before,
        lines,
    )
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct FillerArgs {
    /// Only this sound. Default: all the speech in the edit.
    #[serde(default)]
    pub stream: Option<String>,
    /// Which to cut: `filler`, `retake`, `drink` (a drinking sound the transcriber tagged; online
    /// transcripts only). Default all three.
    #[serde(default)]
    pub kinds: Option<Vec<TranscriptSuggestionKind>>,
    /// Whose review adds to the rules (see the tool's description). `local` and `in-house` send
    /// nothing off the computer; `openrouter` uses the user's paid key.
    #[serde(default)]
    pub review: Option<FillerReview>,
    /// false: only list them. Default true.
    #[serde(default)]
    pub apply: Option<bool>,
    /// Automatic mode: apply only if it looks right, else say why (no dry run first).
    #[serde(default)]
    pub guard: bool,
    /// A take short (id or title): its voice's transcript, cut on the short's own timeline.
    #[serde(default)]
    pub short: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
pub enum FillerReview {
    /// The app's review when a key is set, else the local model when downloaded, else the
    /// agent's own.
    #[default]
    #[serde(rename = "auto")]
    Auto,
    /// The app's built-in local model (Qwen3.5 4B), run now.
    #[serde(rename = "local")]
    Local,
    /// The connected agent's own review, saved with `fillers_review`.
    #[serde(rename = "in-house")]
    InHouse,
    /// The app's OpenRouter (or OpenAI) review, run now with the user's key.
    #[serde(rename = "openrouter")]
    OpenRouter,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ReviewArgs {
    /// Only this sound. Default: all the speech in the edit.
    #[serde(default)]
    pub stream: Option<String>,
    /// What the pages show. `candidates` (default): windows around what the app's local pass
    /// flagged as a possible filler or retake. `thorough`: every kept word.
    #[serde(default)]
    pub review: Option<ReviewRead>,
    /// The page to read, from 0. Default 0.
    #[serde(default)]
    pub page: Option<usize>,
    /// Your cuts over all the pages, to save as the review. Leave out to read a page.
    #[serde(default)]
    pub cuts: Option<Vec<ReviewCut>>,
    /// The `stamp` the pages gave; required with `cuts`.
    #[serde(default)]
    pub stamp: Option<String>,
    /// A take short, as in `fillers`: on every page and with `cuts`.
    #[serde(default)]
    pub short: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
pub enum ReviewRead {
    /// Only the words around the local pass's flags.
    #[default]
    #[serde(rename = "candidates")]
    Candidates,
    /// Every kept word.
    #[serde(rename = "thorough")]
    Thorough,
}

#[derive(Deserialize, Serialize, JsonSchema)]
pub struct ReviewCut {
    /// `filler` or `retake`.
    #[serde(rename = "type")]
    pub kind: String,
    /// The first word's index, as the pages number them.
    pub from: usize,
    /// The last word's index (inclusive).
    pub to: usize,
    /// A few words on why, shown to the user.
    #[serde(default)]
    pub why: String,
}

fn fillers_review(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ReviewArgs = params(args)?;
    let handle = opened(ctx)?.handle;
    let stream = match args.stream {
        Some(stream) => Some(stream),
        None => take_voice(ctx, args.short.as_deref())?,
    };
    // Read one recording after another: each has its own pages, indexes and stamp.
    let keys = spoken_keys(ctx, stream.as_deref())?;
    let key = match (&args.cuts, &args.stamp) {
        // The cuts say by their stamp which recording's pages they are from.
        (Some(_), Some(stamp)) if keys.len() > 1 => {
            let of = |key: &String| {
                tc::transcript_review_stamp(ctx.state, &handle, key, args.short.as_deref())
            };
            let mut found = None;
            for key in &keys {
                if of(key).as_ref() == Ok(stamp) {
                    found = Some(key.clone());
                }
            }
            found.ok_or(
                "That `stamp` is none of the recordings' now: read the pages again, or give \
                 `stream`",
            )?
        }
        _ => keys.first().ok_or(NOTHING_SAID)?.clone(),
    };
    // What comes after this recording, when the edit has more.
    let after = spoken_keys(ctx, None)?;
    let following = after
        .iter()
        .position(|k| *k == key)
        .filter(|_| after.len() > 1 && args.short.is_none())
        .and_then(|at| after.get(at + 1).cloned());
    let which = after
        .iter()
        .position(|k| *k == key)
        .filter(|_| after.len() > 1 && args.short.is_none())
        .map(|at| format!(" (recording {} of {})", at + 1, after.len()))
        .unwrap_or_default();
    let of_stream = match which.is_empty() {
        true => String::new(),
        false => format!("`stream: \"{key}\"`, "),
    };
    let short = args
        .short
        .as_deref()
        .map(|s| take_short_id(ctx, s))
        .transpose()?;
    let in_short = short
        .as_deref()
        .map(|id| format!("`short: \"{id}\"`, "))
        .unwrap_or(of_stream);
    // The next recording's pages, or the cutting once every one was read.
    let then = match &following {
        Some(next) => format!(
            "`fillers_review` with `stream: \"{next}\"` reads the next recording; after the last"
        ),
        None => "Then".to_string(),
    };
    let in_all = short
        .as_deref()
        .map(|id| format!("`short: \"{id}\"`, "))
        .unwrap_or_default();
    let Some(cuts) = args.cuts else {
        let read = args.review.unwrap_or_default();
        let page = args.page.unwrap_or(0);
        // What to call after page `at` of `pages`.
        let next = |at: usize, pages: usize, stamp: &str| {
            if at + 1 < pages {
                let review = match read {
                    ReviewRead::Candidates => "",
                    ReviewRead::Thorough => "`review: \"thorough\"`, ",
                };
                format!(
                    "Next: `fillers_review` with {in_short}{review}`page: {}`.",
                    at + 1
                )
            } else {
                format!(
                    "That was the last page. Now call `fillers_review` once with {in_short}all \
                     your cuts (`[{{\"type\": \"filler\"|\"retake\", \"from\": i, \"to\": j, \
                     \"why\": \"...\"}}]`) and `stamp: \"{stamp}\"`. {then}, `fillers` \
                     ({in_all}`apply: false` first) lists and cuts them."
                )
            }
        };
        if read == ReviewRead::Thorough {
            let page = tc::transcript_review_page_impl(
                ctx.state,
                handle,
                key.clone(),
                short.as_deref(),
                page,
            )?;
            return text(format!(
                "In-house review of {key}{which}: page {} of {} ({} kept words, stamp {}). Pages \
                 overlap a little; indexes count over all of them.\n\n{}\n{}\n\n{}",
                page.page,
                page.pages,
                page.words,
                page.stamp,
                crate::ai::fillers::criteria(page.language),
                page.text,
                next(page.page, page.pages, &page.stamp),
            ));
        }
        let page = tc::transcript_review_candidates_impl(
            ctx.state,
            handle,
            key.clone(),
            short.as_deref(),
            page,
        )?;
        let settled = format!(
            "The rules already cut {} (um, uh, ...) and {}: leave those.",
            plural(page.rule_fillers, "filler sound"),
            plural(page.rule_retakes, "retake")
        );
        if page.pages == 0 {
            return text(format!(
                "In-house review of {key}{which}, candidates only (stamp {}): the app's local pass \
                 flagged nothing in the {} kept words. {settled} Nothing to read here. {then}, \
                 `fillers` (`apply: false` first), or read every word with `review: \
                 \"thorough\"`.",
                page.stamp, page.words
            ));
        }
        let head = if page.page == 0 {
            format!(
                "The app's local pass flagged {} and {} in {}: {} words to read instead of {} \
                 for a full read ({} with `review: \"thorough\"`), {}% of it. {settled} \
                 Each window lists its flags: cut a flag only when the criteria say so (\"like\" \
                 or \"so\" that carry meaning stay, so does a phrase said twice for emphasis), \
                 and mark anything else in a window that should go.\n\n{}\n",
                plural(page.fillers, "possible filler"),
                plural(page.retakes, "possible retake"),
                plural(page.windows, "window"),
                page.shown_words,
                page.full_words,
                plural(page.full_pages, "page"),
                (page.shown_words * 100).div_ceil(page.full_words.max(1)),
                crate::ai::fillers::criteria(page.language),
            )
        } else {
            String::new()
        };
        return text(format!(
            "In-house review of {key}{which}, candidates only: page {} of {} (stamp {}). Indexes count \
             over the whole transcript.\n{head}\n{}\n\n{}",
            page.page,
            page.pages,
            page.stamp,
            page.text,
            next(page.page, page.pages, &page.stamp),
        ));
    };
    let stamp = args
        .stamp
        .ok_or("Give the `stamp` the pages showed with your cuts")?;
    let given = cuts.len();
    let cuts = serde_json::to_value(cuts).map_err(|e| e.to_string())?;
    let (kept, suggestions) = tc::transcript_review_save_impl(
        ctx.state,
        handle,
        key.clone(),
        short.as_deref(),
        &stamp,
        cuts,
        &ctx.agent,
    )?;
    let listed = suggestions
        .iter()
        .filter(|s| s.source == SuggestionSource::Ai && !s.dismissed)
        .count();
    let mut lines = vec![format!(
        "Saved {kept} of {given} cuts as the in-house review of {key}; {listed} show in the \
         Transcript panel's review list (marked In-house) besides the rules' own."
    )];
    if kept < given {
        lines.push(
            "The rest were skipped: out of range, reversed, too long (a filler at most 4 words, \
             a retake at most 60) or of an unknown type."
                .into(),
        );
    }
    lines.push(match &following {
        Some(_) => format!(
            "Next: {then}, `fillers` with `apply: false` lists everything to cut in all of them."
        ),
        None => format!(
            "Next: `fillers` with {in_all}`apply: false` lists everything to cut; then `fillers`."
        ),
    });
    text(lines.join("\n"))
}

const NOTHING_SAID: &str = crate::transcript::speech::NOTHING;

/// An AI key is set for the AI provider chosen in the settings.
pub(super) fn ai_key_ready() -> bool {
    let ai = tc::ai_settings_get_impl();
    match ai.in_use {
        crate::ai::AiProvider::OpenAi => ai.openai_key_source.is_some(),
        crate::ai::AiProvider::OpenRouter => ai.openrouter_key_source.is_some(),
    }
}

fn fillers(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    text(run_fillers(ctx, params(args)?)?)
}

/// The most pairs of [`said_twice`] listed at once.
const MAX_SAID_TWICE: usize = 25;

/// What `fillers` last listed of one sound to one agent, so the run that cuts says only what is
/// new: the whole list twice was most of its answer.
struct Listed {
    handle: String,
    agent: String,
    key: String,
    short: Option<String>,
    /// The word ids of each suggestion.
    cuts: Vec<Vec<String>>,
    /// The pairs of [`said_twice`], by their number: the words of each sentence.
    pairs: Vec<[Vec<String>; 2]>,
}

static LISTED: std::sync::Mutex<Vec<Listed>> = std::sync::Mutex::new(Vec::new());

/// A new edit starts (`preset`): `agent` may be another conversation, which has read no list.
pub(super) fn forget_listed(agent: &str) {
    if let Ok(mut listed) = LISTED.lock() {
        listed.retain(|l| l.agent != agent);
    }
}

/// Neighbouring sentences that may say the same thing, both texts and times, for a decision.
/// Of the pairs in `known` (listed before, by number) only where they are now, as a cut moved
/// them; the ones not there join it.
fn said_twice(heard: &[crate::script::Heard], known: &mut Vec<[Vec<String>; 2]>) -> Option<String> {
    use crate::said_twice::{find, text, Sentence};
    // Word ids repeat between recordings, so a word is its id and its text.
    let words = |s: Sentence| -> Vec<String> {
        heard[s.from..=s.to]
            .iter()
            .map(|w| format!("{} {}", w.id, w.text))
            .collect()
    };
    // A cut may take a filler out of a sentence: half its words are enough to know it.
    let same = |a: &[String], b: &[String]| {
        2 * a.iter().filter(|w| b.contains(w)).count() >= a.len().min(b.len())
    };
    let times = |s: Sentence| format!("[{}-{}]", heard[s.from].start_us, heard[s.to].end_us);
    let (mut fresh, mut before) = (Vec::new(), Vec::new());
    let mut left = 0;
    for (a, b) in find(heard) {
        let said = [words(a), words(b)];
        if let Some(n) = known
            .iter()
            .position(|k| same(&said[0], &k[0]) && same(&said[1], &k[1]))
        {
            before.push(format!("{} {} / {}", n + 1, times(a), times(b)));
        } else if fresh.len() == MAX_SAID_TWICE {
            left += 1;
        } else {
            known.push(said);
            let side = |s| format!("{} \"{}\"", times(s), text(heard, s));
            fresh.push(format!(
                "\n{}. {} {} / {} {}",
                known.len(),
                clock(heard[a.from].start_us),
                side(a),
                clock(heard[b.from].start_us),
                side(b)
            ));
        }
    }
    let mut out = Vec::new();
    if !fresh.is_empty() {
        out.push(format!(
            "{} of sentences may say the same thing twice; none is cut. Read each: when the two \
             mean the same, show the user both texts and ask which goes, then cut it with \
             `propose_cuts`. A new step, a verdict or a recap stays.{}{}",
            plural(fresh.len() + left, "neighbouring pair"),
            fresh.concat(),
            match left {
                0 => String::new(),
                n => format!("\n- and {n} more: decide these first, then run it again."),
            }
        ));
    }
    if !before.is_empty() {
        out.push(format!(
            "Still in the edit of the pairs listed before, at their times now: {}.",
            before.join("; ")
        ));
    }
    (!out.is_empty()).then(|| out.join("\n"))
}

/// What `fillers` would cut in one recording.
struct FoundFillers {
    key: String,
    chosen: Vec<crate::transcript::TranscriptCutSuggestion>,
    /// Only the rules looked.
    unreviewed: bool,
    lines: Vec<String>,
}

impl FoundFillers {
    fn ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .chosen
            .iter()
            .flat_map(|s| s.word_ids.clone())
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// The words of each find, told apart from another recording's of the same ids.
    fn words(&self) -> Vec<Vec<String>> {
        let named = |id: &String| format!("{}:{id}", self.key);
        self.chosen
            .iter()
            .map(|s| s.word_ids.iter().map(named).collect())
            .collect()
    }
}

/// The fillers, retakes and drinks of recording `key`.
fn find_fillers(
    ctx: &Ctx,
    before: &Open,
    args: &FillerArgs,
    key: String,
    short: Option<&String>,
    kinds: &[TranscriptSuggestionKind],
) -> Result<FoundFillers, String> {
    let short = short.cloned();
    // Rules and AI together by default: the rules alone miss most fillers and retakes.
    let review = args.review.unwrap_or_default();
    use crate::ai::FillerEngine;
    let engine = match review {
        FillerReview::OpenRouter => Some(FillerEngine::Cloud),
        FillerReview::Local => Some(FillerEngine::Local),
        // The OpenRouter review first: measured against the local one on 21 Oct 2026 it missed
        // fewer cuts and made no wrong ones (docs/architecture.md#speech-review-evaluation).
        FillerReview::Auto if ctx.host.ai_review_ready() => Some(FillerEngine::Cloud),
        FillerReview::Auto if ctx.host.local_review_ready() => Some(FillerEngine::Local),
        FillerReview::Auto | FillerReview::InHouse => None,
    };
    let name = match engine {
        Some(FillerEngine::Local) => "the local review",
        _ => "the OpenRouter review",
    };
    // A review of this sound still running (a caller that gave up waiting for it, or the
    // app's own): wait for it and use what it saves, rather than starting another.
    let running = format!("AI review of {key}");
    let mut waited = false;
    while ctx.host.transcripts().running.lock().as_deref() == Some(running.as_str()) {
        if !waited {
            ctx.progress(0.1, "Waiting for the review already running");
            waited = true;
        }
        // Stopping this call leaves the review it waits on running.
        ctx.stop_point()?;
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    // By default a saved review is used as it is (a call that timed out still saved its
    // review); naming a review runs it again.
    let saved = with_reader(ctx.state, |reader| {
        Ok(store::load_transcript(reader.root(), &key)?.and_then(|t| t.ai_model))
    })?;
    let engine = engine.filter(|_| review != FillerReview::Auto || saved.is_none());
    let mut use_ai = engine.is_some();
    let mut fallback = None;
    let found = if let Some(engine) = engine {
        ctx.progress(0.1, &format!("Asking {name} for fillers and retakes"));
        match ctx.transcript_job(|| {
            tc::transcript_ai_suggest_impl(
                ctx.state,
                ctx.host.transcripts(),
                before.handle.clone(),
                key.clone(),
                Some(engine),
                short.clone(),
                &mut |p| ctx.progress(p.fraction, &p.message),
            )
        }) {
            Ok(found) => found,
            Err(error) if ctx.stopped() => return Err(error),
            // Only by default: carry on with the in-house review and say why.
            Err(error) if review == FillerReview::Auto => {
                use_ai = false;
                fallback = Some(error);
                tc::transcript_suggestions_impl(
                    ctx.state,
                    before.handle.clone(),
                    key.clone(),
                    short.clone(),
                )?
            }
            Err(error) => return Err(error),
        }
    } else {
        tc::transcript_suggestions_impl(
            ctx.state,
            before.handle.clone(),
            key.clone(),
            short.clone(),
        )?
    };
    // Rejected ones stay rejected, and agents' own proposals are decided in the Agent panel.
    let chosen: Vec<_> = found
        .into_iter()
        .filter(|s| !s.dismissed && s.source != SuggestionSource::Agent && kinds.contains(&s.kind))
        .collect();
    let count = |kind| chosen.iter().filter(|s| s.kind == kind).count();
    let (filler_count, retake_count) = (
        count(TranscriptSuggestionKind::Filler),
        count(TranscriptSuggestionKind::Retake),
    );
    let from_ai = chosen
        .iter()
        .filter(|s| s.source == SuggestionSource::Ai)
        .count();
    // Who made the saved review: the connected agent (in-house) or the OpenRouter model.
    let describe = |r: &str| {
        if r.starts_with(tc::IN_HOUSE) {
            "the in-house review".to_string()
        } else if r.starts_with("local/") {
            format!("the local review ({r})")
        } else {
            format!("the OpenRouter review ({r})")
        }
    };
    let reviewer = chosen
        .iter()
        .find(|s| s.source == SuggestionSource::Ai)
        .and_then(|s| s.reviewer.as_deref())
        .or(saved.as_deref())
        .map(describe)
        .unwrap_or_else(|| "the review".into());
    let drinks = match count(TranscriptSuggestionKind::Drink) {
        0 => String::new(),
        n => format!(", {}", plural(n, "drinking sound")),
    };
    let mut lines = vec![format!(
        "Found {} and {}{drinks} in {key}{}.",
        plural(filler_count, "filler"),
        plural(retake_count, "retake"),
        if use_ai {
            format!(" (rules and {name} run now; {from_ai} from it)")
        } else if from_ai > 0 {
            // The review's finds are kept with the transcript.
            format!(" (rules, and {from_ai} from {reviewer})")
        } else if saved.is_some() {
            // A saved review that found nothing more is still a review: don't ask for another.
            format!(" (rules; {reviewer}, saved, found nothing more)")
        } else {
            " (the rules only)".to_string()
        },
    )];
    if let Some(error) = fallback {
        lines.push(format!(
            "The {} could not run ({error}), so the in-house review was used.",
            name.trim_start_matches("the ")
        ));
    }
    Ok(FoundFillers {
        unreviewed: !use_ai && from_ai == 0 && saved.is_none(),
        key,
        chosen,
        lines,
    })
}

fn run_fillers(ctx: &Ctx, args: FillerArgs) -> Result<String, String> {
    let before = opened(ctx)?;
    let stream = match &args.stream {
        Some(stream) => Some(stream.clone()),
        None => take_voice(ctx, args.short.as_deref())?,
    };
    let keys = spoken_keys(ctx, stream.as_deref())?;
    // Found, timed and cut on the short's own timeline: a take the video also plays would
    // otherwise be cut from the video.
    let short = args
        .short
        .as_deref()
        .map(|s| take_short_id(ctx, s))
        .transpose()?;
    // A take's own words are cut on its short even when only its voice was named.
    let cut_on = match (&short, keys.as_slice()) {
        (Some(id), _) => Some(id.clone()),
        (None, [key]) => with_reader(ctx.state, |reader| {
            Ok(reader
                .document()
                .shorts
                .iter()
                .find(|s| s.take.as_ref().is_some_and(|t| t.voice == *key))
                .map(|s| s.id.clone()))
        })?,
        (None, _) => None,
    };
    let before = before.on_short(ctx, cut_on.as_deref())?;
    let kinds = args.kinds.clone().unwrap_or_else(|| {
        vec![
            TranscriptSuggestionKind::Filler,
            TranscriptSuggestionKind::Retake,
            TranscriptSuggestionKind::Drink,
        ]
    });
    let keys_in = |ctx: &Ctx| {
        keys.iter()
            .map(|key| find_fillers(ctx, &before, &args, key.clone(), short.as_ref(), &kinds))
            .collect::<Result<Vec<_>, _>>()
    };
    let found = keys_in(ctx)?;
    let mut lines: Vec<String> = found.iter().flat_map(|f| f.lines.clone()).collect();
    let unreviewed: Vec<&str> = found
        .iter()
        .filter(|f| f.unreviewed)
        .map(|f| f.key.as_str())
        .collect();
    if !unreviewed.is_empty() {
        lines.push(format!(
            "The rules alone miss most fillers and retakes. Review the transcript{} in-house \
             first, unless it flagged nothing: `fillers_review` pages you through the words \
             around what the app flagged (every word with `review: \"thorough\"`) and saves \
             your cuts (nothing is sent to OpenRouter).",
            match found.len() {
                1 => String::new(),
                _ => format!(" of {}", unreviewed.join(", ")),
            }
        ));
    }
    let nothing = found.iter().all(|f| f.chosen.is_empty());
    let mut chosen: Vec<_> = found
        .iter()
        .flat_map(|f| f.chosen.iter().zip(f.words()))
        .collect();
    chosen.sort_by_key(|(s, _)| s.edited_start_us);
    // What this agent was last told of this sound.
    let mut listed = Listed {
        handle: before.handle.clone(),
        agent: ctx.agent.clone(),
        key: keys.join(" "),
        short: cut_on.clone(),
        cuts: Vec::new(),
        pairs: Vec::new(),
    };
    let last = LISTED.lock().ok().and_then(|mut all| {
        let at = all.iter().position(|l| {
            (&l.handle, &l.agent, &l.key, &l.short)
                == (&listed.handle, &listed.agent, &listed.key, &listed.short)
        })?;
        Some(all.swap_remove(at))
    });
    // What the cuts take, with the blips they would leave between them.
    let (mut cut, mut blips) = (0, Vec::new());
    for one in found.iter().filter(|f| !f.chosen.is_empty()) {
        let (took, left) = tc::transcript_cut_words_pass_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            one.key.clone(),
            one.ids(),
            short.clone(),
            false,
        )
        // Estimated from the suggestions when the words can't be timed; cutting says why.
        .unwrap_or_else(|_| {
            let cut = one
                .chosen
                .iter()
                .map(|s| s.edited_end_us.saturating_sub(s.edited_start_us))
                .sum();
            (cut, Vec::new())
        });
        cut += took;
        blips.extend(left);
    }
    let blip_us: u64 = blips.iter().map(|r| r.end_us - r.start_us).sum();
    if !nothing {
        lines.push(format!(
            "They cut {:.1} s{}.",
            (cut + blip_us) as f64 / 1e6,
            match blips.is_empty() {
                true => String::new(),
                false => format!(
                    " with {} they leave between cuts",
                    commands::blips_text(&blips)
                ),
            }
        ));
    }
    // A short's take is cut much tighter than a video: the guard is for the video.
    let hold = match args.guard && short.is_none() && !nothing {
        true => cut_looks_wrong(
            ctx,
            &before,
            cut + blip_us,
            false,
            // One voice alone may be a take's.
            keys.first().filter(|_| keys.len() == 1).map(String::as_str),
        )?
        .map(|reason| held(&reason)),
        false => None,
    };
    if let Some(line) = &hold {
        lines.push(line.clone());
    }
    let cuts = args.apply.unwrap_or(true) && hold.is_none();
    // A run that cuts names only what no list has shown; one that only lists names them all.
    let last = last.filter(|_| cuts);
    let example = |s: &crate::transcript::TranscriptCutSuggestion| {
        format!("{} \"{}\"", clock(s.edited_start_us), s.text)
    };
    match &last {
        Some(last) if !last.cuts.is_empty() => {
            let new: Vec<_> = chosen
                .iter()
                .filter(|(_, words)| !last.cuts.contains(words))
                .collect();
            if !new.is_empty() {
                lines.push(format!(
                    "{} not in the list before: {}{}.",
                    new.len(),
                    new.iter()
                        .take(12)
                        .map(|(s, _)| example(s))
                        .collect::<Vec<_>>()
                        .join("; "),
                    if new.len() > 12 { "; ..." } else { "" }
                ));
            }
        }
        _ if !chosen.is_empty() => lines.push(format!(
            "For example: {}.",
            chosen
                .iter()
                .take(6)
                .map(|(s, _)| example(s))
                .collect::<Vec<_>>()
                .join("; ")
        )),
        _ => {}
    }
    if let Some(last) = last {
        listed.cuts = last.cuts;
        listed.pairs = last.pairs;
    }
    listed
        .cuts
        .extend(chosen.iter().map(|(_, words)| words.clone()));
    if cuts && !nothing {
        let with: Vec<&FoundFillers> = found.iter().filter(|f| !f.chosen.is_empty()).collect();
        let keys: Vec<String> = with.iter().map(|f| f.key.clone()).collect();
        let mut removed = Vec::new();
        let failed = on_each(&keys, |key| {
            let one = with.iter().find(|f| f.key == key).ok_or(NOTHING_SAID)?;
            let (_, blips) = tc::transcript_cut_words_pass_impl(
                ctx.state,
                before.handle.clone(),
                // The recording before this one was cut since.
                current(ctx)?.revision,
                one.key.clone(),
                one.ids(),
                short.clone(),
                true,
            )?;
            removed.extend(blips);
            Ok(Vec::new())
        })?;
        lines.extend(failed.iter().map(|why| format!("Not cut: {why}")));
        let done = if failed.is_empty() {
            "Cut them all"
        } else {
            "Cut the others"
        };
        lines.push(match &short {
            Some(id) => format!("{done} from short {id}."),
            None if mutes_only(ctx)? => MUTED_ONLY.into(),
            None => format!("{done}."),
        });
        if !removed.is_empty() {
            lines.push(format!("Removed {}.", commands::blips_text(&removed)));
        }
    }
    // Takes said again in other words (TAKE-1), as the edit plays now. For the video: a short's
    // take has its own review.
    if cut_on.is_none() && kinds.contains(&TranscriptSuggestionKind::Retake) {
        lines.extend(with_reader(ctx.state, |reader| {
            Ok(said_twice(
                &crate::check::heard_words(reader.root(), reader.document()),
                &mut listed.pairs,
            ))
        })?);
    }
    if let Ok(mut all) = LISTED.lock() {
        all.push(listed);
    }
    applied(ctx, "fillers", &before, lines)
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct FacesArgs {
    /// false: start detection and report at once. Default true: wait until every camera is
    /// done (a long recording takes a few minutes).
    #[serde(default)]
    pub wait: Option<bool>,
    /// true: drop the existing face tracks and find them again.
    #[serde(default)]
    pub redo: Option<bool>,
}

fn faces(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: FacesArgs = params(args)?;
    let before = opened(ctx)?;
    let (root, document) = with_reader(ctx.state, |reader| {
        Ok((reader.root().to_path_buf(), reader.document().clone()))
    })?;
    if crate::face::camera_streams(&document).is_empty() {
        return text("This project has no camera, so there is no face to find.");
    }
    if args.redo == Some(true) {
        for (asset, stream) in crate::face::camera_streams(&document) {
            let path = crate::face::track_path(&root, &asset, &stream)?;
            if path.exists() {
                std::fs::remove_file(&path).map_err(|e| e.to_string())?;
            }
        }
    }
    let mut status = commands::project_face_tracks_impl(ctx.state, before.handle.clone(), true)?;
    while args.wait != Some(false) && status.iter().any(|s| s.state == "detecting") {
        let progress = status.iter().map(|s| {
            s.progress
                .max(if s.state == "detecting" { 0.0 } else { 1.0 })
        });
        let fraction = progress.map(f64::from).sum::<f64>() / status.len() as f64;
        ctx.progress(
            fraction,
            &format!("Finding faces, {:.0}%", fraction * 100.0),
        );
        // Detection runs in the app, not in this call: stopping the call only stops waiting.
        if ctx.stopped() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
        status = commands::project_face_tracks_impl(ctx.state, before.handle.clone(), false)?;
    }
    let lines: Vec<String> = status
        .iter()
        .map(|s| {
            let name = &s.asset_name;
            match (s.state.as_str(), s.face_share) {
                ("ready", Some(share)) => {
                    format!("{name}: face found in {:.0}% of the camera.", share * 100.0)
                }
                ("detecting", _) => format!(
                    "{name}: still finding the face ({:.0}%).",
                    s.progress * 100.0
                ),
                ("failed", _) => format!(
                    "{name}: face detection failed: {}",
                    s.error.as_deref().unwrap_or("unknown error")
                ),
                ("unavailable", _) => format!("{name}: face detection is not in this build."),
                (state, _) => format!("{name}: {state}."),
            }
        })
        .collect();
    text(lines.join(
        "
",
    ))
}

#[derive(Clone, Copy, Debug, Default, Deserialize, JsonSchema, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum ZoomOp {
    /// Add every suggested zoom.
    #[default]
    Add,
    /// Find the recording's zooms again with the zoom settings.
    Reload,
    /// Drop the suggestions.
    Dismiss,
    /// List the zooms in the edit with their ids.
    List,
    /// A zoom of your own over `startUs`..`endUs` (edited time) at `scale`, centred on
    /// `centerX`, `centerY`.
    Create,
    /// Change zoom `id`: `scale`, `centerX`, `centerY`, `fixed`.
    Update,
    /// Remove the zooms in `ids`.
    Remove,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ZoomArgs {
    /// add (default), reload, dismiss; list, create, update, remove for single zooms.
    #[serde(default)]
    pub op: ZoomOp,
    /// create: where it starts and ends, microseconds on the edited timeline.
    #[serde(default)]
    pub start_us: Option<u64>,
    #[serde(default)]
    pub end_us: Option<u64>,
    /// create, update: how far in (1.6 is a usual zoom).
    #[serde(default)]
    pub scale: Option<f64>,
    /// create, update: the point to zoom on, 0 to 1 across and down the screen recording.
    #[serde(default)]
    pub center_x: Option<f64>,
    #[serde(default)]
    pub center_y: Option<f64>,
    /// update: stay on the centre instead of following the mouse.
    #[serde(default)]
    pub fixed: Option<bool>,
    /// update: the zoom's id (from `list`).
    #[serde(default)]
    pub id: Option<String>,
    /// remove: the zooms' ids (from `list`).
    #[serde(default)]
    pub ids: Vec<String>,
    /// Zoom settings to change first, as in `settings zoom`, such as {"clickScale": 1.8}.
    #[serde(default)]
    pub settings: Option<Value>,
    /// false: only report what would be added (with `settings` tried, not saved). Default true.
    #[serde(default)]
    pub apply: Option<bool>,
}

fn zooms(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    text(run_zooms(ctx, params(args)?)?)
}

/// Every zoom in the edit, with its id and where it plays.
fn list_zooms(ctx: &Ctx) -> Result<String, String> {
    with_reader(ctx.state, |reader| {
        let zooms = reader.document().zooms_with_ranges();
        if zooms.is_empty() {
            return Ok("No zooms in the edit.".to_string());
        }
        let mut lines = vec![format!(
            "{} (times on the edited timeline):",
            plural(zooms.len(), "zoom")
        )];
        for zoom in zooms {
            let kind = match zoom.source {
                crate::zoom::ZoomSource::Manual => "manual",
                crate::zoom::ZoomSource::Generated => "from the recording",
            };
            let fixed = if zoom.fixed { ", fixed" } else { "" };
            let at = match zoom_span(&zoom.edited_ranges) {
                Some((start, end)) => {
                    format!("{}-{} ({start}-{end} us)", clock(start), clock(end))
                }
                None => "cut out".to_string(),
            };
            lines.push(format!(
                "{}: {at}, {:.1}x at ({:.2}, {:.2}), {kind}{fixed}",
                zoom.id, zoom.scale, zoom.center_x, zoom.center_y
            ));
        }
        Ok(lines.join("\n"))
    })
}

/// Creates, changes or removes zooms one by one, as the zoom lane does.
fn single_zoom(ctx: &Ctx, before: &Open, args: ZoomArgs) -> Result<String, String> {
    let in_unit = |v: Option<f64>, name: &str| match v {
        Some(v) if !(0.0..=1.0).contains(&v) => Err(format!("`{name}` goes from 0 to 1")),
        _ => Ok(v),
    };
    let (center_x, center_y) = (
        in_unit(args.center_x, "centerX")?,
        in_unit(args.center_y, "centerY")?,
    );
    let line = match args.op {
        ZoomOp::Create => {
            let (Some(start), Some(end)) = (args.start_us, args.end_us) else {
                return Err("`create` needs `startUs` and `endUs` (edited time)".into());
            };
            let scale = args.scale.unwrap_or(1.6);
            commands::project_zoom_add_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                commands::ManualZoomInput {
                    edited_start_us: start,
                    edited_end_us: end,
                    center_x: center_x.unwrap_or(0.5),
                    center_y: center_y.unwrap_or(0.5),
                    scale,
                },
            )?;
            format!(
                "Added a {scale:.1}x zoom from {} to {}.",
                clock(start),
                clock(end)
            )
        }
        ZoomOp::Update => {
            let id = args
                .id
                .ok_or("`update` needs the zoom's `id` (zooms `op: list`)")?;
            if args.start_us.is_some() || args.end_us.is_some() {
                return Err(
                    "To move a zoom, `remove` it and `create` it where it should be".into(),
                );
            }
            let mut zoom = with_reader(ctx.state, |reader| {
                reader
                    .document()
                    .zooms
                    .iter()
                    .find(|z| z.id == id)
                    .cloned()
                    .ok_or_else(|| format!("No zoom {id} (zooms `op: list`)"))
            })?;
            if let Some(scale) = args.scale {
                zoom.scale = scale;
            }
            if let Some(x) = center_x {
                zoom.center_x = x;
            }
            if let Some(y) = center_y {
                zoom.center_y = y;
            }
            if let Some(fixed) = args.fixed {
                zoom.fixed = fixed;
            }
            commands::project_zoom_update_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                zoom,
            )?;
            format!("Changed zoom {id}.")
        }
        ZoomOp::Remove => {
            if args.ids.is_empty() {
                return Err("`remove` needs `ids` (zooms `op: list`)".into());
            }
            for id in &args.ids {
                let now = opened(ctx)?;
                commands::project_zoom_delete_impl(
                    ctx.state,
                    now.handle,
                    now.revision,
                    id.clone(),
                )?;
            }
            format!("Removed {}.", plural(args.ids.len(), "zoom"))
        }
        ZoomOp::Add | ZoomOp::Reload | ZoomOp::Dismiss | ZoomOp::List => unreachable!(),
    };
    applied(ctx, "zooms", before, vec![line])
}

/// Where a zoom plays on the edited timeline: from its first kept stretch to its last. Its
/// glide plays whole across the cuts between them, as `check` and the storyboard see it.
fn zoom_span(ranges: &[crate::zoom::EditedRange]) -> Option<(u64, u64)> {
    Some((ranges.first()?.start_us, ranges.last()?.end_us))
}

/// "18 zooms, 3.2 s on average (1.5 to 8.0 s), 1.6x in" for suggestions, each as long as it
/// stays on screen in the edit (the recording's time cut out of it is not shown).
/// Why no zoom was suggested, said plainly: a recording without mouse data has nothing to
/// zoom from, which the reader's file-by-file notes don't say.
fn no_zoom_reasons(diagnostics: Vec<String>) -> Vec<String> {
    if diagnostics.iter().any(|d| d.starts_with("No telemetry")) {
        return vec![
            "This recording has no mouse or key data, so there are no clicks to zoom on. \
             Place zooms yourself with `op: create` where the words point at something."
                .into(),
        ];
    }
    diagnostics
}

fn describe_zooms(suggestions: &[crate::zoom::ZoomSuggestion]) -> String {
    let seconds: Vec<f64> = suggestions
        .iter()
        .map(|s| {
            let shown = if s.edited_ranges.is_empty() {
                s.source_end_us.saturating_sub(s.source_start_us)
            } else {
                s.edited_ranges.iter().map(|r| r.end_us - r.start_us).sum()
            };
            shown as f64 / 1e6
        })
        .collect();
    if seconds.is_empty() {
        return "no zooms".into();
    }
    let (shortest, longest) = seconds
        .iter()
        .fold((f64::MAX, 0f64), |(lo, hi), s| (lo.min(*s), hi.max(*s)));
    let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
    let scales: Vec<f64> = suggestions.iter().map(|s| s.scale).collect();
    format!(
        "{}, {:.1} s on average ({:.1} to {:.1} s), {:.1}x in",
        plural(suggestions.len(), "zoom"),
        mean(&seconds),
        shortest,
        longest,
        mean(&scales)
    )
}

fn run_zooms(ctx: &Ctx, args: ZoomArgs) -> Result<String, String> {
    let before = opened(ctx)?;
    match args.op {
        ZoomOp::List => return list_zooms(ctx),
        ZoomOp::Create | ZoomOp::Update | ZoomOp::Remove => return single_zoom(ctx, &before, args),
        ZoomOp::Add | ZoomOp::Reload | ZoomOp::Dismiss => {}
    }
    let mut lines = Vec::new();
    if args.apply == Some(false) {
        if args.op == ZoomOp::Dismiss {
            return Err(
                "`apply: false` previews `add` or `reload`; `dismiss` has nothing to preview"
                    .into(),
            );
        }
        // Other settings are tried without saving them: a dry run changes nothing.
        let generation = match &args.settings {
            Some(patch) => {
                let current = with_reader(ctx.state, |reader| {
                    Ok(reader.document().zoom_settings.clone())
                })?;
                let trial = patched("zoom", &current, patch)?;
                commands::project_zoom_preview_impl(ctx.state, before.handle.clone(), &trial)?
            }
            None => {
                commands::project_zoom_suggestions_impl(ctx.state, before.handle.clone(), None)?
            }
        };
        if generation.suggestions.is_empty() {
            lines.push("No zoom suggestions to add.".to_string());
            lines.extend(no_zoom_reasons(generation.diagnostics));
        } else {
            lines.push(format!(
                "Would add {}.",
                describe_zooms(&generation.suggestions)
            ));
            lines.extend(generation.diagnostics);
        }
        if args.settings.is_some() {
            lines.push(
                "Nothing was saved: run it again without `apply: false` to use these settings."
                    .into(),
            );
        }
        return Ok(lines.join("\n"));
    }
    if let Some(patch) = &args.settings {
        let current = with_reader(ctx.state, |reader| {
            Ok(reader.document().zoom_settings.clone())
        })?;
        let next = patched("zoom", &current, patch)?;
        commands::project_zoom_settings_set_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            next,
        )?;
        lines.push("Changed the zoom settings.".into());
    }
    let revision = opened(ctx)?.revision;
    match args.op {
        ZoomOp::Reload => {
            commands::project_zoom_reload_impl(ctx.state, before.handle.clone(), revision, None)?;
            lines.push("Found the recording's zooms again.".into());
        }
        ZoomOp::Add | ZoomOp::Dismiss => {
            let generation =
                commands::project_zoom_suggestions_impl(ctx.state, before.handle.clone(), None)?;
            let ids: Vec<String> = generation
                .suggestions
                .iter()
                .map(|s| s.id.clone())
                .collect();
            if ids.is_empty() {
                lines.push("No zoom suggestions left to add.".into());
                lines.extend(no_zoom_reasons(generation.diagnostics));
            } else if args.op == ZoomOp::Add {
                commands::project_zoom_accept_impl(
                    ctx.state,
                    before.handle.clone(),
                    revision,
                    ids.clone(),
                    None,
                )?;
                lines.push(format!(
                    "Added {}.",
                    describe_zooms(&generation.suggestions)
                ));
            } else {
                commands::project_zoom_dismiss_impl(
                    ctx.state,
                    before.handle.clone(),
                    revision,
                    ids.clone(),
                )?;
                lines.push(format!(
                    "Dismissed {}.",
                    plural(ids.len(), "zoom suggestion")
                ));
            }
        }
        // Answered at the start.
        ZoomOp::List | ZoomOp::Create | ZoomOp::Update | ZoomOp::Remove => unreachable!(),
    }
    let count = with_reader(ctx.state, |reader| Ok(reader.document().zooms.len()))?;
    lines.push(format!("{} in the edit.", plural(count, "zoom")));
    applied(ctx, "zooms", &before, lines)
}

// ---------------------------------------------------------------------------------------
// Settings.

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    Captions,
    Layout,
    Audio,
    Zoom,
    Transcription,
    Ai,
    Export,
    Cleanup,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct SettingsArgs {
    /// captions, layout, audio, zoom, transcription, ai, export or cleanup.
    pub area: Area,
    /// Only the fields to change, such as {"enabled": true, "fontSizePct": 6}.
    #[serde(default)]
    pub set: Option<Value>,
}

fn settings(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: SettingsArgs = params(args)?;
    let name = serde_json::to_value(args.area)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default();
    let Some(patch) = args.set else {
        return text(format!(
            "{name}: {}",
            one_line(&current_settings(ctx, args.area)?)
        ));
    };
    let before = opened(ctx);
    match args.area {
        Area::Transcription => {
            // The user's own consent: an agent can neither give it nor take it back.
            if patch.get("agentsOnline").is_some() {
                return Err(
                    "Only the user lets agents transcribe online, in Aero Studio's \
                     Transcription settings (AI agents: Allow); ask them."
                        .into(),
                );
            }
            let next = patched(&name, &tc::transcript_settings_get_impl().settings, &patch)?;
            tc::transcript_settings_set_impl(next)?;
        }
        Area::Ai => {
            let next = patched(&name, &tc::ai_settings_get_impl().settings, &patch)?;
            tc::ai_settings_set_impl(next)?;
        }
        area => {
            let before = before.as_ref().map_err(Clone::clone)?;
            let (handle, revision) = (before.handle.clone(), before.revision);
            let document = with_reader(ctx.state, |reader| Ok(reader.document().clone()))?;
            style_owned(area, &patch)?;
            match area {
                Area::Captions => {
                    let next = patched(&name, &document.captions, &patch)?;
                    commands::project_captions_update_impl(ctx.state, handle, revision, next)?;
                }
                Area::Layout => {
                    let next = patched(&name, &document.layout, &patch)?;
                    commands::project_layout_update_impl(ctx.state, handle, revision, next, None)?;
                }
                Area::Audio => {
                    let next = patched(&name, &document.audio, &patch)?;
                    commands::project_audio_update_impl(ctx.state, handle, revision, next)?;
                }
                Area::Zoom => {
                    let next = patched(&name, &document.zoom_settings, &patch)?;
                    commands::project_zoom_settings_set_impl(ctx.state, handle, revision, next)?;
                }
                Area::Cleanup => {
                    let next = patched(&name, &document.cleanup, &patch)?;
                    commands::preset::project_cleanup_set_impl(ctx.state, handle, revision, next)?;
                }
                Area::Export => {
                    let next = patched(&name, &document.export, &patch)?;
                    // The picture's size and rate are the user's answer; quality alone is not.
                    let confirmed = patch.get("fps").is_some() || patch.get("resolution").is_some();
                    commands::preset::project_export_set_impl(
                        ctx.state, handle, revision, next, confirmed,
                    )?;
                }
                _ => unreachable!("handled above"),
            }
        }
    }
    let now = one_line(&current_settings(ctx, args.area)?);
    match before {
        Ok(before) => text(applied(
            ctx,
            "settings",
            &before,
            vec![format!("{name} now: {now}")],
        )?),
        Err(_) => text(format!("{name} now: {now}")),
    }
}

/// Refuses fields that are how things look: they are the project's style's, never set here.
fn style_owned(area: Area, patch: &Value) -> Result<(), String> {
    let owned: &[&str] = match area {
        Area::Captions => &[
            "style",
            "textColor",
            "emphasis",
            "emphasisColor",
            "weight",
            "outline",
            "background",
            "backgroundColor",
            "backgroundOpacity",
        ],
        Area::Layout => &[
            "backgroundType",
            "backgroundPreset",
            "colorStart",
            "colorEnd",
            "cornerRadiusPx",
            "shadowBlurPx",
            "shadowOpacity",
            "webcamBorderColor",
            "webcamBorderWidth",
            "webcamShadow",
        ],
        _ => &[],
    };
    let named: Vec<&str> = owned
        .iter()
        .copied()
        .filter(|key| patch.get(*key).is_some())
        .collect();
    if named.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "{} is how it looks: that is the project's style (`library` `kind: style`), not a \
             setting of the project",
            named.join(", ")
        ))
    }
}

fn value<T: Serialize>(settings: &T) -> Value {
    serde_json::to_value(settings).unwrap_or_default()
}

fn current_settings(ctx: &Ctx, area: Area) -> Result<Value, String> {
    Ok(match area {
        Area::Transcription => value(&tc::transcript_settings_get_impl().settings),
        Area::Ai => value(&tc::ai_settings_get_impl().settings),
        Area::Cleanup => {
            let ours = with_reader(ctx.state, |reader| Ok(value(&reader.document().cleanup)))?;
            let presets: Vec<Value> = [Preset::Gentle, Preset::Balanced, Preset::Tight, Preset::Aggressive]
                .iter()
                .map(|preset| {
                    let (db, min, room) = preset.silence();
                    let (gap, gap_room, refine) = preset.gaps();
                    json!({
                        "preset": preset,
                        "silence": { "thresholdDb": db, "minDurationMs": min, "paddingMs": room },
                        "gaps": { "minDurationMs": gap, "paddingMs": gap_room, "refineWordEdges": refine },
                        "mouthNoiseSensitivity": preset.noise_sensitivity(),
                    })
                })
                .collect();
            json!({ "project": ours, "levels": presets })
        }
        Area::Export => with_reader(ctx.state, |reader| Ok(value(&reader.document().export)))?,
        area => with_reader(ctx.state, |reader| {
            let document = reader.document();
            Ok(match area {
                Area::Captions => value(&document.captions),
                Area::Layout => value(&document.layout),
                Area::Audio => value(&document.audio),
                Area::Zoom => value(&document.zoom_settings),
                _ => Value::Null,
            })
        })?,
    })
}

// ---------------------------------------------------------------------------------------
// Chapters, shorts, export.

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChapterInput {
    pub title: String,
    /// Where it starts: a word (id from `transcript_get`)...
    #[serde(default)]
    pub at_word: Option<String>,
    /// ...or microseconds on the edited timeline.
    #[serde(default)]
    pub at_us: Option<u64>,
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ChaptersArgs {
    /// Only this sound. Default: all the speech in the edit.
    #[serde(default)]
    pub stream: Option<String>,
    /// The chapters you wrote, in order: they replace the project's chapters and no AI pass
    /// runs. Leave out to have the app's AI pass make them.
    #[serde(default)]
    pub set: Option<Vec<ChapterInput>>,
}

/// Chapters written by the agent, anchored where they start in the recording.
fn set_chapters(ctx: &Ctx, before: &Open, args: ChaptersArgs) -> Result<Vec<Output>, String> {
    let wanted = args.set.unwrap_or_default();
    let speech = match wanted.iter().any(|c| c.at_word.is_some()) {
        true => Some(speech(ctx, args.stream.as_deref())?),
        false => None,
    };
    let (chapters, notes) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        let mut chapters = Vec::new();
        // Of each chapter whose word was cut: where that word was said and what to tell.
        let mut moved: Vec<Option<(u64, String)>> = Vec::new();
        let mut notes = Vec::new();
        for (n, input) in wanted.iter().enumerate() {
            let title = input.title.trim();
            if title.is_empty() {
                return Err(format!("Chapter {} has no title", n + 1));
            }
            let (media, source_us) = match (&input.at_word, input.at_us) {
                (Some(word), None) => {
                    let asked = speech.as_ref().ok_or(NOTHING_SAID)?;
                    let asked = asked.find(word).map_err(|e| format!("\"{title}\": {e}"))?;
                    let voice = asked.voice;
                    let id = &asked.word().id;
                    let Some(kept) = next_kept(&voice.transcript, &voice.clock, id)? else {
                        notes.push(format!(
                            "Left out \"{title}\": {word} was cut and nothing said after it is kept."
                        ));
                        continue;
                    };
                    let found = &voice.transcript.words[kept.index];
                    moved.push(kept.moved.then(|| {
                        (
                            asked.word().source_start_us,
                            format!(
                                "\"{title}\" moved: {word} was cut, so it starts at the next word \
                                 kept, {} \"{}\".",
                                found.id, found.text
                            ),
                        )
                    }));
                    (voice.asset.clone(), found.source_start_us)
                }
                (None, Some(at)) => {
                    // Anchored to what plays there: the top picture, else any clip.
                    let tracks = document.sequence.tracks.iter();
                    let pictures = tracks
                        .clone()
                        .filter(|t| t.kind == crate::sequence::TrackKind::Video)
                        .rev();
                    let sounds = tracks.filter(|t| t.kind == crate::sequence::TrackKind::Audio);
                    let clip = pictures
                        .chain(sounds)
                        .find_map(|t| t.clip_at(at))
                        .ok_or_else(|| {
                            format!("Nothing plays at {} for chapter {}", clock(at), n + 1)
                        })?;
                    moved.push(None);
                    (clip.asset.clone(), clip.local_us(at).unwrap_or(clip.in_us))
                }
                _ => return Err(format!("Chapter {}: give one of `atWord` or `atUs`", n + 1)),
            };
            chapters.push(crate::chapters::Chapter {
                id: format!("ch-{source_us}-{n}"),
                source_us,
                title: title.to_string(),
                media: Some(media),
                edited_us: None,
            });
        }
        // Where a moved one lands on another, what it was about is gone: the other stays; of two
        // that moved, the one said last is the nearest to what is kept.
        let starts: Vec<_> = chapters
            .iter()
            .map(|c| (c.media.clone(), c.source_us))
            .collect();
        let mut stays = vec![true; chapters.len()];
        for (n, was) in moved.iter().enumerate() {
            let Some((said, line)) = was else { continue };
            let other = (0..starts.len()).find(|&o| {
                o != n
                    && starts[o] == starts[n]
                    && moved[o].as_ref().is_none_or(|(other, _)| other > said)
            });
            stays[n] = other.is_none();
            notes.push(match other {
                Some(o) => format!(
                    "Left out \"{}\": what it starts was cut, up to where \"{}\" starts.",
                    chapters[n].title, chapters[o].title
                ),
                None => line.clone(),
            });
        }
        let mut stays = stays.into_iter();
        chapters.retain(|_| stays.next() == Some(true));
        if chapters.is_empty() && !wanted.is_empty() {
            return Err(format!("No chapter was set. {}", notes.join(" ")));
        }
        Ok((chapters, notes))
    })?;
    let project = commands::project_chapters_set_impl(
        ctx.state,
        before.handle.clone(),
        before.revision,
        chapters,
    )?;
    let mut lines = vec![format!(
        "Set {}:",
        plural(project.chapters.len(), "chapter")
    )];
    lines.extend(chapter_lines(&project.chapters));
    lines.extend(notes);
    let answer = applied(ctx, "chapters", before, lines)?;
    if let Ok(now) = current(ctx) {
        chapters_made(&now);
    }
    text(answer)
}

/// One line per chapter, as the export writes them: the first plays from 0:00 (YouTube's rule),
/// wherever its word starts.
fn chapter_lines(chapters: &[crate::chapters::Chapter]) -> Vec<String> {
    let first = chapters.iter().filter_map(|c| c.edited_us).min();
    chapters
        .iter()
        .map(|c| {
            let at = match c.edited_us {
                Some(at) if Some(at) == first => clock(0),
                Some(at) => clock(at),
                None => "(cut)".to_string(),
            };
            format!("{at} {}", c.title)
        })
        .collect()
}

fn chapters(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ChaptersArgs = params(args)?;
    let before = opened(ctx)?;
    if args.set.is_some() {
        return set_chapters(ctx, &before, args);
    }
    ctx.progress(0.1, "Asking the AI pass for chapters");
    let project = ctx.transcript_job(|| {
        tc::project_chapters_generate_impl(
            ctx.state,
            ctx.host.transcripts(),
            before.handle.clone(),
            args.stream,
        )
    })?;
    let mut lines = vec![format!(
        "Made {}:",
        plural(project.chapters.len(), "chapter")
    )];
    lines.extend(chapter_lines(&project.chapters));
    let answer = applied(ctx, "chapters", &before, lines)?;
    if let Ok(now) = current(ctx) {
        chapters_made(&now);
    }
    text(answer)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MediaImportArgs {
    /// Full paths of the files (or recording folders) to import.
    #[serde(default)]
    pub paths: Vec<String>,
    /// What streams stand for, set after importing (or alone, for media already imported).
    #[serde(default)]
    pub roles: Vec<MediaRoleArgs>,
    /// Licences of music and sound files (after importing, or alone).
    #[serde(default)]
    pub licences: Vec<MediaLicenceArgs>,
    /// What footage shows, from its `source_search` board: kept for every project by the
    /// media's bytes, outside the undo history; replaces its notes.
    #[serde(default)]
    pub notes: Vec<MediaNotesArgs>,
    /// Instead: stock ids from `source_search` `stock`, proposed for the user to accept; they
    /// are downloaded and imported only then, with their licence.
    #[serde(default)]
    pub stock: Vec<String>,
    /// Stock: what it is for, in a sentence the user reads.
    #[serde(default)]
    pub reason: Option<String>,
    /// Instead: a video link (YouTube, X, most sites), downloaded and imported with the site's
    /// licence.
    #[serde(default)]
    pub url: Option<String>,
    /// `url`: from this second.
    #[serde(default)]
    pub from_s: Option<f64>,
    /// `url`: to this second.
    #[serde(default)]
    pub to_s: Option<f64>,
}

/// Proposes stock `ids` (looked up with `fetch`) for the user to accept.
pub(crate) fn propose_stock(
    ctx: &Ctx,
    fetch: &dyn crate::stock::Fetch,
    ids: &[String],
    reason: Option<&str>,
) -> Result<Vec<Output>, String> {
    if ids.len() > crate::stock::LIMIT_MAX {
        return Err(format!(
            "At most {} stock files at once",
            crate::stock::LIMIT_MAX
        ));
    }
    let items = ids
        .iter()
        .map(|id| crate::stock::item(fetch, id.trim()))
        .collect::<Result<Vec<_>, _>>()?;
    let reason = reason
        .map(str::to_string)
        .unwrap_or_else(|| format!("Import {}", plural(items.len(), "stock file")));
    let agent = ctx.agent.clone();
    super::propose::propose(ctx, |reader, proposals| {
        crate::proposals::propose_stock(reader, proposals, &agent, items, &reason)
    })
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MediaNotesArgs {
    /// The media id.
    pub media: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Moments worth finding, at the board's times.
    #[serde(default)]
    pub moments: Vec<MediaMomentArgs>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MediaMomentArgs {
    /// Seconds on the media's own clock.
    pub at_s: f64,
    pub text: String,
}

/// Saves footage notes for `source_search`.
fn save_notes(ctx: &Ctx, notes: Vec<MediaNotesArgs>) -> Result<Vec<String>, String> {
    let dir = crate::source_notes::dir(&ctx.host.config_dir());
    let mut lines = Vec::new();
    for given in notes {
        let (asset, root) = with_reader(ctx.state, |reader| {
            let asset = reader
                .document()
                .asset(&given.media)
                .cloned()
                .ok_or_else(|| format!("No media {}", given.media))?;
            Ok((asset, reader.root().to_path_buf()))
        })?;
        let moments = given
            .moments
            .into_iter()
            .map(|m| {
                Ok(crate::source_notes::NoteMoment {
                    at_us: to_us(m.at_s)?,
                    text: m.text,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let notes = crate::source_notes::Notes {
            description: given.description,
            tags: given.tags,
            moments,
            name: asset.name.clone(),
            saved_at: chrono::Utc::now().to_rfc3339(),
        };
        let print = crate::source_notes::fingerprint(&root, &asset)?;
        crate::source_notes::save(&dir, &print, &notes)?;
        lines.push(format!(
            "Kept notes on {} ({}): {} and {}; `source_search` finds them in any project.",
            asset.id,
            asset.name,
            plural(notes.tags.len(), "tag"),
            plural(notes.moments.len(), "moment")
        ));
    }
    Ok(lines)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MediaLicenceArgs {
    /// The media id.
    pub media: String,
    /// cc0, publicDomain, noCredit (free without credit), creditRequired or unknown.
    pub kind: crate::sequence::LicenceKind,
    /// Where it came from (a site, a pack, the user's own).
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MediaRoleArgs {
    /// The media id (from this answer or project_info).
    pub media: String,
    /// Its stream, such as `picture`, `camera` or `audio:0`.
    pub stream: String,
    /// screen, webcam, overlay (pictures); mic (speech), background (game, desktop), music
    /// or effects (sounds).
    pub role: crate::sequence::Role,
}

fn media_import(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: MediaImportArgs = params(args)?;
    if let Some(url) = args.url.as_deref() {
        if !args.paths.is_empty() || !args.stock.is_empty() {
            return Err("Give `url` on its own, without `paths` or `stock`".into());
        }
        let request = crate::web_video::Request {
            url: url.trim().to_string(),
            from_s: args.from_s,
            to_s: args.to_s,
        };
        let before = opened(ctx)?;
        let (project, got, id) = commands::project_media_from_link_impl(
            ctx.state,
            before.handle.clone(),
            &request,
            &|fraction, message| ctx.progress(fraction, message),
            &|| ctx.stopped(),
        )?;
        let asset = id.and_then(|id| project.assets.iter().find(|a| a.id == id));
        let by = got
            .uploader
            .as_deref()
            .map(|u| format!(" by {u}"))
            .unwrap_or_default();
        let mut lines = vec![match asset {
            Some(asset) => format!(
                "Downloaded \"{}\"{by} and imported it as {} ({}); licence {:?}, {}.",
                got.title,
                asset.id,
                clock(asset.duration_us),
                got.licence.kind,
                got.licence.source.as_deref().unwrap_or(&got.page_url)
            ),
            None => format!(
                "Downloaded \"{}\"{by}; it was already in the project ({}).",
                got.title,
                got.path.display()
            ),
        }];
        lines.extend(set_roles(ctx, args.roles)?);
        lines.extend(set_licences(ctx, args.licences)?);
        return text(applied(ctx, "media_import", &before, lines)?);
    }
    if !args.stock.is_empty() {
        let web = crate::stock::Web::from_keychain()?;
        return propose_stock(ctx, &web, &args.stock, args.reason.as_deref());
    }
    if args.paths.is_empty()
        && args.roles.is_empty()
        && args.licences.is_empty()
        && args.notes.is_empty()
    {
        return Err("Give `paths` to import, or `roles`, `licences` or `notes` to set".into());
    }
    let before = opened(ctx)?;
    if args.paths.is_empty() && args.roles.is_empty() && args.licences.is_empty() {
        return text(save_notes(ctx, args.notes)?.join("\n"));
    }
    if args.paths.is_empty() {
        let mut lines = set_roles(ctx, args.roles)?;
        lines.extend(set_licences(ctx, args.licences)?);
        lines.extend(save_notes(ctx, args.notes)?);
        return text(applied(ctx, "media_import", &before, lines)?);
    }
    let (luts, paths): (Vec<String>, Vec<String>) = args
        .paths
        .into_iter()
        .partition(|p| p.to_ascii_lowercase().ends_with(".cube"));
    let mut lut_lines = Vec::new();
    for path in luts {
        let name = commands::style::lut_import_impl(ctx.state, before.handle.clone(), path)?;
        lut_lines.push(format!(
            "LUT \"{name}\" imported: set the style's `frame.camera.grade.lut` to it."
        ));
    }
    if paths.is_empty() && args.roles.is_empty() && args.licences.is_empty() {
        lut_lines.extend(save_notes(ctx, args.notes)?);
        return text(lut_lines.join("\n"));
    }
    let known: std::collections::HashSet<String> = with_reader(ctx.state, |reader| {
        Ok(reader
            .document()
            .assets
            .iter()
            .map(|a| a.id.clone())
            .collect())
    })?;
    let mut lines = lut_lines;
    let assets = if paths.is_empty() {
        Vec::new()
    } else {
        ctx.progress(0.1, "Importing");
        commands::project_media_import_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            paths,
        )?
        .assets
    };
    for asset in assets.iter().filter(|a| !known.contains(&a.id)) {
        let streams: Vec<String> = asset
            .streams
            .iter()
            .map(|s| format!("{}.{} ({:?}, {:?})", asset.id, s.id, s.kind, s.role))
            .collect();
        lines.push(format!(
            "Imported {} as {} ({}): {}.",
            asset.name,
            asset.id,
            clock(asset.duration_us),
            streams.join(", ")
        ));
    }
    lines.extend(set_roles(ctx, args.roles)?);
    lines.extend(set_licences(ctx, args.licences)?);
    lines.extend(save_notes(ctx, args.notes)?);
    lines.extend(format_question(ctx)?);
    text(applied(ctx, "media_import", &before, lines)?)
}

/// Sets licences, one undo step per media.
fn set_licences(ctx: &Ctx, licences: Vec<MediaLicenceArgs>) -> Result<Vec<String>, String> {
    let mut lines = Vec::new();
    for licence in licences {
        let now = opened(ctx)?;
        let kind = licence.kind;
        commands::project_media_licence_impl(
            ctx.state,
            now.handle,
            now.revision,
            licence.media.clone(),
            Some(crate::sequence::Licence {
                kind,
                source: licence.source,
            }),
        )?;
        let warn = if kind.needs_no_credit() {
            ""
        } else {
            " It needs credit or is unknown: don't use it as music unless the user says so."
        };
        lines.push(format!("Set the licence of {}.{warn}", licence.media));
    }
    Ok(lines)
}

/// Sets stream roles, one undo step per media.
fn set_roles(ctx: &Ctx, roles: Vec<MediaRoleArgs>) -> Result<Vec<String>, String> {
    let mut by_media: Vec<(String, Vec<commands::StreamRoleInput>)> = Vec::new();
    for role in roles {
        let input = commands::StreamRoleInput {
            stream: role.stream,
            role: role.role,
        };
        match by_media.iter_mut().find(|(m, _)| *m == role.media) {
            Some((_, list)) => list.push(input),
            None => by_media.push((role.media, vec![input])),
        }
    }
    let mut lines = Vec::new();
    for (media, roles) in by_media {
        let now = opened(ctx)?;
        let count = roles.len();
        commands::project_media_roles_impl(
            ctx.state,
            now.handle,
            now.revision,
            media.clone(),
            roles,
        )?;
        lines.push(format!(
            "Set the role of {} of {media}.",
            plural(count, "stream")
        ));
    }
    Ok(lines)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShortFromTakeArgs {
    pub title: String,
    /// The take's files (media ids); the app tells the camera from the microphone. Or name
    /// them with `camera` and `voice`.
    #[serde(default)]
    pub media: Vec<String>,
    /// The take's camera: a media id (its camera, else its picture) or `<id>.<stream>`.
    #[serde(default)]
    pub camera: Option<String>,
    /// A separate microphone: a media id or `<id>.<stream>`. Default: the camera's own sound.
    #[serde(default)]
    pub voice: Option<String>,
    /// What the short is about, in a sentence (shown in the Shorts list).
    #[serde(default)]
    pub idea: Option<String>,
}

fn short_from_take(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ShortFromTakeArgs = params(args)?;
    let before = opened(ctx)?;
    ctx.progress(0.1, "Lining up the take");
    let made = commands::project_short_from_take_impl(
        ctx.state,
        before.handle.clone(),
        before.revision,
        args.title,
        args.camera,
        args.voice,
        args.media,
        args.idea,
    )?;
    let short = made
        .project
        .shorts
        .iter()
        .find(|s| s.id == made.short_id)
        .ok_or("The short was not saved")?;
    let take = short.take.as_ref().ok_or("The short has no take")?;
    let mut lines = vec![format!(
        "Made short {} \"{}\" from the take: {} long, voice {}{}.",
        short.id,
        short.title,
        clock(short.length_us.unwrap_or(0)),
        take.voice,
        take.camera
            .as_ref()
            .map(|c| format!(", camera {c}"))
            .unwrap_or_default()
    )];
    match made.sync.score {
        Some(score) if made.sync.offset_us != 0 => lines.push(format!(
            "Lined the camera up with the voice: the camera started {:.2} s {} (match {:.2}).",
            (made.sync.offset_us.unsigned_abs()) as f64 / 1e6,
            if made.sync.offset_us > 0 { "earlier" } else { "later" },
            score
        )),
        Some(score) => lines.push(format!(
            "The camera's sound did not clearly match the voice (match {score:.2}), so both start together; check the lip sync in the preview."
        )),
        None => {}
    }
    let transcribed = with_reader(ctx.state, |reader| {
        Ok(store::load_transcript(reader.root(), &take.voice)?.is_some())
    })?;
    lines.push(if transcribed {
        format!(
            "Its voice is transcribed: `transcript_get` with stream {}.",
            take.voice
        )
    } else {
        format!("Next: `transcribe` with stream {}.", take.voice)
    });
    lines.push(
        "Unless the user named it, rename it after the take's words once they are read \
         (`shorts` `op: rename`), never after the video."
            .into(),
    );
    text(applied(ctx, "short_from_take", &before, lines)?)
}

#[derive(Deserialize, JsonSchema, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FootageOp {
    #[default]
    List,
    Add,
    Remove,
    Sound,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FootageItemArgs {
    /// Under the take's words `fromWord`..`toWord` (ids from the take's transcript)...
    #[serde(default)]
    pub from_word: Option<String>,
    #[serde(default)]
    pub to_word: Option<String>,
    /// ...or seconds `atS`..`toS` on the short.
    #[serde(default)]
    pub at_s: Option<f64>,
    #[serde(default)]
    pub to_s: Option<f64>,
    /// What shows: the edited video from this word on (an id from the video's transcript; it
    /// must be one the video keeps)...
    #[serde(default)]
    pub source_word: Option<String>,
    /// The sound whose transcript `sourceWord` is from; default the video's speech.
    #[serde(default)]
    pub source_stream: Option<String>,
    /// ...or from `videoS` seconds on the video's timeline (the times `transcript_get` shows)...
    #[serde(default)]
    pub video_s: Option<f64>,
    /// ...or B-roll from outside the video: an imported file's id (`media_import`, `status`),
    /// from `mediaS` seconds into it (default 0).
    #[serde(default)]
    pub media: Option<String>,
    #[serde(default)]
    pub media_s: Option<f64>,
    /// Play the footage's game or desktop sound, ducked under the voice (never its microphone).
    /// Default true.
    #[serde(default)]
    pub sound: Option<bool>,
    /// How fast the footage plays, 0.25-4 (default 1): 1.5 fits 1.5x the footage into the
    /// gap, 0.75 stretches less to fill it. Trim by choosing a shorter stretch; jump-cut with
    /// several items in a row.
    #[serde(default)]
    pub speed: Option<f64>,
    /// For a graphic: how it shows. `full` (the whole frame: the graphic is the point),
    /// `screen` (split: the face above, the graphic in the screen's part, footage or not) or
    /// `overFace` (the face fills the frame and the graphic is drawn over it, see-through:
    /// callouts, labels, arrows; over 6 words it goes to `screen`). Picked before it renders, so it renders once. Default full.
    #[serde(default)]
    pub mode: Option<crate::shorts::GraphicSlot>,
    /// Or a graphic: a template name, a library item, or one of the video's graphics (its id
    /// from `graphics`), with its `name` and `variables`.
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub library: Option<String>,
    #[serde(default)]
    pub graphic: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub variables: serde_json::Map<String, Value>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ShortFootageArgs {
    /// The short's id (or title).
    pub short: String,
    /// For `add`: what the batch is for, in a sentence the user reads.
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub op: Option<FootageOp>,
    #[serde(default)]
    pub items: Vec<FootageItemArgs>,
    /// For `remove`: seconds on the short; without them, all footage.
    #[serde(default)]
    pub from_s: Option<f64>,
    #[serde(default)]
    pub to_s: Option<f64>,
    /// For `sound`: the footage and B-roll sound's volume, -30 to 12 dB (0 as recorded)...
    #[serde(default)]
    pub volume_db: Option<f32>,
    /// ...and how far it is lowered while the voice talks, 3 to 30 dB.
    #[serde(default)]
    pub duck_db: Option<f32>,
}

fn to_us(seconds: f64) -> Result<u64, String> {
    if !seconds.is_finite() || seconds < 0.0 {
        return Err(format!("{seconds} is not a time in seconds"));
    }
    Ok((seconds * 1e6).round() as u64)
}

/// A short by its id or title.
pub(super) fn short_named(ctx: &Ctx, wanted: &str) -> Result<crate::shorts::Short, String> {
    super::clips::named(ctx, wanted)
}

/// A short made from a take by its id or title: footage and graphics go on its own timeline.
fn take_short_named(ctx: &Ctx, wanted: &str) -> Result<crate::shorts::Short, String> {
    let short = short_named(ctx, wanted)?;
    if short.take.is_none() {
        return Err(format!(
            "\"{}\" is a clip (cut from the video): it shows the video itself, so footage, B-roll and graphics under a take go only on shorts made from a take (`short_from_take`). A graphic in a clip is `graphic_add` on the video, then `graphic_set` with `short` for how it shows there.",
            short.title
        ));
    }
    Ok(short)
}

fn short_footage(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ShortFootageArgs = params(args)?;
    let before = opened(ctx)?;
    let short = take_short_named(ctx, &args.short)?;
    let list = |short: &crate::shorts::Short| -> Result<Vec<String>, String> {
        let placed = with_reader(ctx.state, |reader| {
            crate::take_short::placed(reader.document(), short)
        })?;
        if placed.is_empty() {
            return Ok(vec![format!(
                "No footage under {} yet: the camera fills the frame.",
                short.id
            )]);
        }
        Ok(placed
            .iter()
            .map(|f| {
                let from = if f.outside {
                    format!("{} at {}", f.media, clock(f.in_us))
                } else {
                    f.video_us
                        .map(|v| format!("the video at {}", clock(v)))
                        .unwrap_or_else(|| "a part of the video cut since".into())
                };
                format!(
                    "{}-{}: {from}{}",
                    clock(f.at_us),
                    clock(f.to_us),
                    if f.sound { ", with its sound" } else { "" }
                )
            })
            .collect())
    };
    let sound_line = |short: &crate::shorts::Short| -> Result<String, String> {
        with_reader(ctx.state, |reader| {
            Ok(
                crate::take_short::footage_sound_mix(reader.document(), short)
                    .map(|(_, volume, duck)| {
                        format!("Footage sound: {volume:+} dB, lowered {duck} dB under the voice.")
                    })
                    .unwrap_or_default(),
            )
        })
    };
    let change = match args.op.unwrap_or_default() {
        FootageOp::List => {
            let mut lines = list(&short)?;
            lines.push(sound_line(&short)?);
            return text(lines.join("\n"));
        }
        FootageOp::Sound => {
            let (track, volume, duck) = with_reader(ctx.state, |reader| {
                crate::take_short::footage_sound_mix(reader.document(), &short)
                    .ok_or_else(|| format!("{} has no footage sound track", short.id))
            })?;
            let mut audio = with_reader(ctx.state, |reader| Ok(reader.document().audio.clone()))?;
            let (lo, hi) = crate::project::audio::TRACK_VOLUME_DB_RANGE;
            let volume_db = args.volume_db.unwrap_or(volume);
            if !(lo..=hi).contains(&volume_db) {
                return Err(format!("volumeDb is {lo} to {hi}"));
            }
            let (lo, hi) = crate::project::audio::DUCK_DB_RANGE;
            let duck_db = args.duck_db.unwrap_or(duck);
            if !(lo..=hi).contains(&duck_db) {
                return Err(format!("duckDb is {lo} to {hi}"));
            }
            let mix = audio.tracks.entry(track).or_default();
            mix.volume_db = volume_db;
            mix.duck_db = Some(duck_db);
            commands::project_audio_update_impl(
                ctx.state,
                before.handle.clone(),
                before.revision,
                audio,
            )?;
            let line = sound_line(&short)?;
            return text(applied(ctx, "short_footage", &before, vec![line])?);
        }
        FootageOp::Remove => commands::FootageChange::Remove {
            from_us: args.from_s.map(to_us).transpose()?,
            to_us: args.to_s.map(to_us).transpose()?,
        },
        FootageOp::Add => return put_under(ctx, &before, &short, &args),
    };
    let project = commands::project_short_footage_impl(
        ctx.state,
        before.handle.clone(),
        before.revision,
        short.id.clone(),
        change,
    )?;
    let after = project
        .shorts
        .iter()
        .find(|s| s.id == short.id)
        .ok_or("The short was removed")?;
    let mut lines = vec![format!("Footage under {} now:", short.id)];
    lines.extend(list(after)?);
    text(applied(ctx, "short_footage", &before, lines)?)
}

/// `short_footage` `op: add`: the items at once, one undo step the Agent panel lists with Undo
/// (no Accept card: like every other pass, it is taken back, not approved first).
fn put_under(
    ctx: &Ctx,
    before: &Open,
    short: &crate::shorts::Short,
    args: &ShortFootageArgs,
) -> Result<Vec<Output>, String> {
    use crate::under_take::{GraphicFrom, Under};
    // Graphics with more to read than fits beside the face: split instead of over it.
    let mut split = Vec::new();
    let items = with_reader(ctx.state, |reader| {
        let take = short.take.as_ref().ok_or("No take")?;
        let take_words = store::load_transcript(reader.root(), &take.voice)?;
        let mut out = Vec::new();
        for (n, item) in args.items.iter().enumerate() {
            let at = |error: String| format!("Item {}: {error}", n + 1);
            let (at_us, to) = match (&item.from_word, &item.to_word, item.at_s, item.to_s) {
                (Some(from), to_word, _, _) => {
                    let transcript = take_words.as_ref().ok_or_else(|| {
                        format!(
                            "The take is not transcribed: `transcribe` with stream {}",
                            take.voice
                        )
                    })?;
                    let last = to_word.as_deref().unwrap_or(from);
                    let (a, b) =
                        crate::take_short::words_at(short, transcript, from, last).map_err(at)?;
                    (a, to_word.is_some().then_some(b))
                }
                (None, _, Some(a), b) => (to_us(a)?, b.map(to_us).transpose()?),
                _ => {
                    return Err(at(
                        "give `fromWord` (and `toWord`) or `atS` (and `toS`)".into()
                    ))
                }
            };
            let graphic = match (&item.template, &item.library, &item.graphic) {
                (None, None, None) => None,
                (Some(template), None, None) => Some(GraphicFrom::Template {
                    template: template.clone(),
                }),
                (None, Some(id), None) => Some(GraphicFrom::Library { id: id.clone() }),
                (None, None, Some(graphic)) => Some(GraphicFrom::Video {
                    graphic: graphic.clone(),
                }),
                _ => return Err(at("give one of `template`, `library` or `graphic`".into())),
            };
            if let Some(from) = graphic {
                let mode = room_beside_face(item.mode, &item.variables);
                if mode != item.mode {
                    split.push(n + 1);
                }
                out.push(Under::Graphic {
                    from,
                    at_us,
                    length_us: to.map(|t| t.saturating_sub(at_us)).filter(|l| *l > 0),
                    name: item.name.clone(),
                    variables: item.variables.clone(),
                    mode,
                });
                continue;
            }
            let to = to.ok_or_else(|| at("footage needs an end: `toWord` or `toS`".into()))?;
            let video_us = match (&item.source_word, item.video_s) {
                _ if item.media.is_some() => to_us(item.media_s.unwrap_or(0.0))?,
                (Some(word), _) => {
                    let speech = Speech::read(
                        reader.root(),
                        reader.document(),
                        item.source_stream.as_deref(),
                    )?;
                    // Only the take is transcribed: its words are not the video's.
                    if item.source_stream.is_none()
                        && speech.read_voices().all(|v| v.key == take.voice)
                    {
                        return Err(at(
                            "the video is not transcribed: `transcribe` it first".into()
                        ));
                    }
                    let source = speech.find(word).map_err(at)?;
                    // Only what the video keeps: the word must be on its timeline.
                    source
                        .voice
                        .clock
                        .source_to_edited_us(source.word().source_start_us)
                        .ok_or_else(|| {
                            at(format!(
                                "word {word} was cut from the video; pick one it keeps"
                            ))
                        })?
                }
                (None, Some(seconds)) => to_us(seconds)?,
                _ => {
                    return Err(at(
                        "give `sourceWord`, `videoS`, `media` or a graphic".into()
                    ))
                }
            };
            out.push(Under::Footage(crate::take_short::Footage {
                at_us,
                to_us: to,
                video_us,
                media: item.media.clone(),
                sound: item.sound.unwrap_or(true),
                speed: item.speed.unwrap_or(1.0),
            }));
        }
        Ok(out)
    })?;
    let reason = args
        .reason
        .clone()
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| format!("What plays under \"{}\"", short.title));
    let graphics = items
        .iter()
        .filter(|i| matches!(i, Under::Graphic { .. }))
        .count();
    let (_, done) = commands::graphics::project_short_under_impl(
        ctx.state,
        before.handle.clone(),
        before.revision,
        &short.id,
        &items,
    )?;
    let added: Vec<String> = [
        (graphics, "graphic"),
        (items.len() - graphics, "footage item"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| plural(n, what))
    .collect();
    let mut lines = vec![format!(
        "{reason}: added {} to {}.",
        added.join(" and "),
        short.id
    )];
    lines.extend(done);
    if !split.is_empty() {
        let items: Vec<String> = split.iter().map(usize::to_string).collect();
        lines.push(format!(
            "Item {} went to `screen` (the face above, the graphic below): over the face there is \
             room for {OVER_FACE_WORDS} words.",
            items.join(", ")
        ));
    }
    text(applied(ctx, "short_footage", before, lines)?)
}

/// The most words a graphic over the face shows: more must shrink too small to read on a phone
/// to leave the face free (George's test short, 24 Dec).
const OVER_FACE_WORDS: usize = 6;

/// `mode`, or the split when the graphic has more to read than fits over the face.
fn room_beside_face(
    mode: Option<crate::shorts::GraphicSlot>,
    variables: &serde_json::Map<String, Value>,
) -> Option<crate::shorts::GraphicSlot> {
    use crate::shorts::GraphicSlot;
    match mode {
        Some(GraphicSlot::OverFace) if words_to_read(variables) > OVER_FACE_WORDS => {
            Some(GraphicSlot::Screen)
        }
        mode => mode,
    }
}

/// The words a graphic's `variables` put on screen: numbers, colours and links are not read.
fn words_to_read(variables: &serde_json::Map<String, Value>) -> usize {
    variables
        .values()
        .filter_map(Value::as_str)
        .flat_map(str::split_whitespace)
        .filter(|w| w.chars().any(char::is_alphabetic) && !w.starts_with('#') && !w.contains("://"))
        .count()
}

/// The id of the take short `wanted` names (its id or title), for cleaning its take.
fn take_short_id(ctx: &Ctx, wanted: &str) -> Result<String, String> {
    let short = short_named(ctx, wanted)?;
    if short.take.is_none() {
        return Err(format!(
            "\"{}\" is a clip cut from the video: clean the video itself, then `clips` with `op: resync` (or the Clips tab's \"Take the video's cuts again\") brings the cleaned words into it",
            short.title
        ));
    }
    Ok(short.id)
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct CheckArgs {
    /// Ids of findings to fix (from a check of the edit as it is now), or ["all"]. Without it
    /// nothing changes.
    #[serde(default)]
    pub fix: Option<Vec<String>>,
    /// A short or clip (id or title) to check instead ("vertical": the video's 9:16 version).
    #[serde(default)]
    pub short: Option<String>,
    /// Instead: the retention review.
    #[serde(default)]
    pub retention: bool,
}

/// The last pass: the check's answer, then the storyboard of what it checked when the edit
/// changed since this agent last saw one (AUTO-4), so an edit is never finished unseen.
fn check(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: CheckArgs = params(args)?;
    if args.retention {
        opened(ctx)?;
        return super::review::retention(ctx);
    }
    let short = args.short.clone();
    let answer = check_of(ctx, args)?;
    Ok(super::storyboard::after_check(
        ctx,
        short.as_deref(),
        answer,
    ))
}

fn check_of(ctx: &Ctx, args: CheckArgs) -> Result<Vec<Output>, String> {
    let before = opened(ctx)?;
    let mut on = None;
    if let Some(wanted) = &args.short {
        let fixing = args.fix.as_ref().is_some_and(|ids| !ids.is_empty());
        if fixing && crate::shorts::is_vertical(wanted) {
            return Err("The 9:16 version is the video's edit: fix it on the video \
                 (`check` with `fix`, no `short`), then check the 9:16 version again"
                .into());
        }
        if crate::shorts::is_vertical(wanted) {
            let report = commands::project_check_whole(
                ctx.state,
                before.handle,
                Some(crate::shorts::VERTICAL),
            )?;
            return text(format!(
                "The 9:16 version: {}",
                crate::check::report_text(&report)
            ));
        }
        if fixing && wanted.contains(crate::shorts::VERSION_MARK) {
            return Err(
                "A version is built from its clip as it plays: fix the clip (`check` \
                 with `short` set to the clip and `fix`), then check the version again"
                    .into(),
            );
        }
        let short = super::clips::named_or_version(ctx, wanted)?;
        if !fixing {
            let report = commands::project_check_whole(ctx.state, before.handle, Some(&short.id))?;
            return text(format!(
                "\"{}\": {}",
                short.title,
                crate::check::report_text(&report)
            ));
        }
        on = Some(short.id);
    }
    let on = on.as_deref();
    let Some(ids) = args.fix.filter(|ids| !ids.is_empty()) else {
        let report = commands::project_check_whole(ctx.state, before.handle, None)?;
        // The whole video's check is the last pass: the app writes what it knows of the summary.
        let mut said = vec![crate::check::report_text(&report)];
        said.extend(super::closing::summary(ctx, &report));
        return text(said.join("\n\n"));
    };
    let report = commands::project_check_of(ctx.state, before.handle.clone(), on)?;
    let all = ids.iter().any(|id| id == "all");
    let fixed: Vec<String> = report
        .findings
        .iter()
        .filter(|f| f.fix.is_some() && (all || ids.contains(&f.id)))
        .filter_map(|f| {
            f.fix_label
                .as_ref()
                .map(|label| format!("{} ({label})", f.id))
        })
        .collect();
    commands::project_check_fix_impl(ctx.state, before.handle.clone(), before.revision, ids, on)?;
    let after = commands::project_check_whole(ctx.state, before.handle.clone(), on)?;
    let mut lines = vec![format!(
        "Fixed {}, one undo step: {}.",
        plural(fixed.len(), "finding"),
        fixed.join("; ")
    )];
    // What is left, briefly: this is the check after the fixes, so no need to run it again.
    lines.push(crate::check::left_text(&after));
    let mut said = applied(ctx, "check", &before, lines)?;
    if on.is_none() {
        if let Some(summary) = super::closing::summary(ctx, &after) {
            said.push_str("\n\n");
            said.push_str(&summary);
        }
    }
    text(said)
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExportArgs {
    /// The file to write, or a folder for it. Default: next to the project, named after it.
    #[serde(default)]
    pub destination: Option<String>,
    /// Export settings to change, as in `settings export`, such as {"quality": "max"}.
    #[serde(default)]
    pub settings: Option<Value>,
    /// false: start it and return; check with export_status. Default true.
    #[serde(default)]
    pub wait: Option<bool>,
    /// Export vertical shorts or clips instead of the video: one's id or title, "shorts" (every
    /// short made from a take), "clips" (every clip) or "all"; a version's key (`clip-12~v2`)
    /// or `clip-12~all` (its versions). They go next to the project, named after it and the
    /// short (1080x1920), one after another.
    #[serde(default)]
    pub short: Option<String>,
    /// Stop the export with this job id (from `wait: false` or export_status) instead.
    #[serde(default)]
    pub cancel: Option<String>,
    /// Save another file instead of the video, of the video or of `short`: subtitles (`srt`,
    /// `vtt`, from the captions as cut, hidden words left out), the transcript (`txt`, `md`
    /// with the chapters as headings), the sound alone (`wav`) or a folder for Premiere, Resolve
    /// or Final Cut (`editor`), or a step-by-step guide from the clicks (`guide`). `settings`
    /// don't apply.
    #[serde(default)]
    pub file: Option<crate::export::files::FileKind>,
    /// The whole video at 9:16, stacked as a short.
    #[serde(default)]
    pub vertical: bool,
}

/// The project's export settings (from its preset unless changed here).
fn export_defaults(ctx: &Ctx) -> Result<crate::export::ExportSettings, String> {
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        document.export.settings(&document.layout)
    })
}

fn export(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ExportArgs = params(args)?;
    if let Some(job) = args.cancel {
        let status = commands::export_cancel_impl(ctx.state, job.clone())?;
        return text(format!("Asked export {job} to stop: {:?}.", status.state));
    }
    let open = opened(ctx)?;
    if let Some(kind) = args.file {
        return export_files(
            ctx,
            &open.handle,
            kind,
            args.short.as_deref(),
            args.destination,
        );
    }
    let defaults = export_defaults(ctx)?;
    let mut settings = match &args.settings {
        Some(patch) => patched("export", &defaults, patch)?,
        None => defaults,
    };
    if let Some(wanted) = args.short {
        return export_shorts(ctx, &open.handle, &wanted, settings);
    }
    if let Some(destination) = args.destination {
        let name = with_reader(ctx.state, |reader| Ok(reader.summary.name.clone()))?;
        let stem = if args.vertical {
            format!("{name} (vertical)")
        } else {
            name
        };
        settings.destination = Some(
            crate::export::destination_in(&destination, &stem, "mp4")
                .display()
                .to_string(),
        );
    }
    if args.vertical {
        let started =
            commands::project_vertical_export_impl(ctx.state, open.handle, settings, false)?;
        if started.state == crate::export::ExportState::Failed {
            return Err(export_failure(&started).replace("stopped", "did not start"));
        }
        ctx.host.export_started(&started, false);
        let status = wait_for_export(ctx, &started.job_id, "Exporting the 9:16 version")?;
        return text(format!(
            "Exported the 9:16 version, {}x{}, to {}.{}",
            status.width,
            status.height,
            status.output_path.clone().unwrap_or_default(),
            file_check(&status)
        ));
    }
    let stale = chapters_stale(ctx)
        .map(|w| format!("\n{w}"))
        .unwrap_or_default();
    let started = commands::export_start_impl(ctx.state, open.handle, settings, false)?;
    // Refused before it began (a folder that doesn't exist, say): say so, not "started".
    if started.state == crate::export::ExportState::Failed {
        return Err(export_failure(&started).replace("stopped", "did not start"));
    }
    ctx.host.export_started(&started, false);
    if args.wait == Some(false) {
        return text(format!(
            "Export {} started at revision {}; check it with export_status.{stale}",
            started.job_id, started.captured_revision
        ));
    }
    let begun = std::time::Instant::now();
    let status = wait_for_export(ctx, &started.job_id, "Exporting")?;
    text(format!(
        "Exported {}x{} {} to {} in {:.0} s.{}{stale}",
        status.width,
        status.height,
        status.video_codec,
        status.output_path.clone().unwrap_or_default(),
        begun.elapsed().as_secs_f64(),
        file_check(&status)
    ))
}

/// Waits for export `job_id` to finish, reporting progress as `doing`.
fn wait_for_export(
    ctx: &Ctx,
    job_id: &str,
    doing: &str,
) -> Result<crate::export::ExportStatus, String> {
    loop {
        let status = commands::export_status_impl(ctx.state, Some(job_id.to_string()))?;
        use crate::export::ExportState::*;
        match status.state {
            Completed => return Ok(status),
            Failed | Cancelled => return Err(export_failure(&status)),
            _ => {
                let fraction = if status.progress_denominator > 0 {
                    status.progress_numerator as f64 / status.progress_denominator as f64
                } else {
                    0.0
                };
                ctx.progress(fraction, &format!("{doing}, {:.0}%", fraction * 100.0));
                if ctx.stopped() {
                    commands::export_cancel_impl(ctx.state, job_id.to_string())?;
                    return Err(format!(
                        "Stopped: export {job_id} was cancelled (the user, or your client, \
                         cancelled the call) and no file was saved."
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
        }
    }
}

/// Saves the file `kind` of the video, or of the short `short` (id, title or "all").
fn export_files(
    ctx: &Ctx,
    handle: &str,
    kind: crate::export::files::FileKind,
    short: Option<&str>,
    destination: Option<String>,
) -> Result<Vec<Output>, String> {
    let targets: Vec<(Option<String>, String)> = match short {
        Some(wanted) => chosen_shorts(ctx, wanted)?
            .into_iter()
            .map(|(id, title)| (Some(id), format!("\"{title}\"")))
            .collect(),
        None => vec![(None, "The video".into())],
    };
    // One file name can't hold several shorts: each goes next to the project.
    let destination = if targets.len() == 1 {
        destination
    } else {
        None
    };
    let mut lines = Vec::new();
    for (i, (id, label)) in targets.iter().enumerate() {
        let path = commands::export_file_impl(
            ctx.state,
            handle.to_string(),
            id.clone(),
            kind,
            destination.clone(),
            &mut |done| {
                ctx.progress(
                    (i as f64 + done) / targets.len() as f64,
                    &format!("Writing {label}, {:.0}%", done * 100.0),
                )
            },
        )?;
        if kind == crate::export::files::FileKind::Guide {
            lines.push(format!(
                "{label}'s written guide: {}\n{}",
                path.display(),
                guide_files(&path)
            ));
        } else {
            lines.push(format!("{label}: {}", path.display()));
        }
    }
    text(lines.join("\n"))
}

/// What a written guide's folder holds, so the agent can point the user at each part.
fn guide_files(folder: &std::path::Path) -> String {
    let shots = (1..)
        .take_while(|&n| folder.join(crate::export::guide::image_name(n)).exists())
        .count();
    format!(
        "It holds index.html (the page), guide.md, `pinned comment.txt` (the steps' times for a \
         comment under the video) and {shots} screenshot{} (step-01.jpg on), one a step.",
        if shots == 1 { "" } else { "s" }
    )
}

/// The shorts `wanted` names (id or title), or all of them for "all", as (id, title).
/// A version of a short by its key (`clip-12~v2`), or every version of one (`clip-12~all`), as
/// (key, title) pairs: none when `wanted` names no version.
fn versions_asked(ctx: &Ctx, wanted: &str) -> Result<Vec<(String, String)>, String> {
    let Some((id, version)) = wanted.split_once(crate::shorts::VERSION_MARK) else {
        return Ok(Vec::new());
    };
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        let Some(short) = document.shorts.iter().find(|s| s.id == id) else {
            return Ok(Vec::new());
        };
        Ok(short
            .versions
            .iter()
            .filter(|v| version == "all" || v.id == version)
            .map(|v| {
                (
                    crate::shorts::version_key(short, v),
                    format!("{} ({})", short.title, v.name),
                )
            })
            .collect())
    })
}

fn chosen_shorts(ctx: &Ctx, wanted: &str) -> Result<Vec<(String, String)>, String> {
    let shorts: Vec<(String, String, bool)> = with_reader(ctx.state, |reader| {
        Ok(reader
            .document()
            .shorts
            .iter()
            .map(|s| (s.id.clone(), s.title.clone(), s.take.is_some()))
            .collect())
    })?;
    let every = |take: Option<bool>| -> Vec<(String, String)> {
        shorts
            .iter()
            .filter(|(_, _, t)| take.is_none_or(|take| *t == take))
            .map(|(id, title, _)| (id.clone(), title.clone()))
            .collect()
    };
    let wanted_kind = wanted.trim().to_ascii_lowercase();
    let chosen: Vec<(String, String)> = if wanted_kind == "all" {
        every(None)
    } else if wanted_kind == "shorts" {
        every(Some(true))
    } else if wanted_kind == "clips" {
        every(Some(false))
    } else {
        let shorts = every(None);
        let found: Vec<(String, String)> = shorts
            .iter()
            .filter(|(id, title)| id == wanted || title.eq_ignore_ascii_case(wanted.trim()))
            .take(1)
            .cloned()
            .collect();
        if found.is_empty() {
            versions_asked(ctx, wanted.trim())?
        } else {
            found
        }
    };
    if chosen.is_empty() {
        return Err(if shorts.is_empty() {
            "No shorts or clips yet: `short_from_take` makes a short, `clips` a clip.".into()
        } else {
            format!(
                "No short or clip {wanted}. There are: {}",
                shorts
                    .iter()
                    .map(|(id, title, take)| {
                        format!(
                            "{id} \"{title}\" ({})",
                            if *take { "short" } else { "clip" }
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        });
    }
    Ok(chosen)
}

/// Exports the short `wanted` (id or title) or "all", one after another.
fn export_shorts(
    ctx: &Ctx,
    handle: &str,
    wanted: &str,
    mut settings: crate::export::ExportSettings,
) -> Result<Vec<Output>, String> {
    let chosen = chosen_shorts(ctx, wanted)?;
    // Each short is named after itself next to the project; one file name can't hold them.
    settings.destination = None;
    let mut lines = Vec::new();
    for (i, (id, title)) in chosen.iter().enumerate() {
        let started = commands::project_short_export_impl(
            ctx.state,
            handle.to_string(),
            id.clone(),
            settings.clone(),
            false,
        )?;
        ctx.host.export_started(&started, true);
        let doing = format!("Exporting short {} of {} ({title})", i + 1, chosen.len());
        let status = wait_for_export(ctx, &started.job_id, &doing)?;
        lines.push(format!(
            "\"{title}\": {}x{} to {}.{}",
            status.width,
            status.height,
            status.output_path.clone().unwrap_or_default(),
            file_check(&status)
        ));
    }
    text(lines.join("\n"))
}

/// What the check of the finished file found, to end an export's reply.
fn file_check(status: &crate::export::ExportStatus) -> String {
    if status.findings.is_empty() {
        return " The file check found nothing wrong.".into();
    }
    let mut out = String::from(" The file check found:");
    for line in crate::export::output_check::lines(&status.findings) {
        out.push_str("\n- ");
        out.push_str(&line);
    }
    out
}

fn export_failure(status: &crate::export::ExportStatus) -> String {
    let message = status
        .failure
        .as_ref()
        .and_then(|f| serde_json::to_value(f).ok())
        .and_then(|v| {
            v.get("message")
                .and_then(|m| m.as_str())
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("{:?}", status.state));
    format!("The export stopped: {message}")
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct ExportStatusArgs {
    /// Seconds to wait for the export to finish before answering, at most 300. Default 0.
    #[serde(default)]
    pub wait_s: Option<u64>,
    /// Instead: the edit's changes since the last video export.
    #[serde(default)]
    pub changes: bool,
}

fn export_status(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: ExportStatusArgs = params(args)?;
    if args.changes {
        let handle = with_reader(ctx.state, |r| Ok(r.summary.project_handle.clone()))?;
        return text(commands::export_changes_impl(ctx.state, handle)?.as_text());
    }
    use crate::export::ExportState::*;
    let until = std::time::Instant::now()
        + std::time::Duration::from_secs(args.wait_s.unwrap_or(0).min(300));
    let status = loop {
        let status = commands::export_status_impl(ctx.state, None)?;
        // Stopping a wait answers at once; the export carries on (`export cancel` stops it).
        if !matches!(status.state, Queued | Running)
            || std::time::Instant::now() >= until
            || ctx.stopped()
        {
            break status;
        }
        if let (Some(stage), 0) = (&status.stage, status.progress_numerator) {
            ctx.progress(status.stage_fraction.unwrap_or(0.0), stage);
        } else if status.progress_denominator > 0 {
            let fraction = status.progress_numerator as f64 / status.progress_denominator as f64;
            ctx.progress(fraction, &format!("Exporting, {:.0}%", fraction * 100.0));
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    };
    text(match status.state {
        Idle => "No export has run since the app started.".to_string(),
        // Graphics render before the first frame, at 0 frames: say so, or it reads as stuck.
        Queued | Running => match (&status.stage, status.progress_numerator) {
            (Some(stage), 0) => format!(
                "Export {} running: {stage} ({:.0}%), before its frames. It is working: wait.",
                status.job_id,
                status.stage_fraction.unwrap_or(0.0) * 100.0
            ),
            (Some(stage), done) if done > 0 && done == status.progress_denominator => {
                format!(
                    "Export {} running: {stage}, after its frames.",
                    status.job_id
                )
            }
            _ => format!(
                "Export {} running: {}/{} frames.",
                status.job_id, status.progress_numerator, status.progress_denominator
            ),
        },
        Completed => format!(
            "Export {} done: {}.{}",
            status.job_id,
            status.output_path.clone().unwrap_or_default(),
            file_check(&status)
        ),
        Failed | Cancelled => export_failure(&status),
    })
}

// ---------------------------------------------------------------------------------------
// Graphics.

fn render_line(render: &crate::graphics::render::RenderState) -> String {
    match render.state.as_str() {
        "rendering" => format!("rendering {:.0}%", render.progress * 100.0),
        "queued" => "waiting to render".into(),
        "failed" => format!(
            "render failed: {}",
            render
                .error
                .clone()
                .unwrap_or_default()
                .replace('\n', " / ")
        ),
        _ => "rendered or idle".into(),
    }
}

#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct GraphicsArgs {
    /// false: without the rules (read before in this conversation).
    #[serde(default)]
    pub rules: Option<bool>,
    /// Only those with these words or tags (`gta myth`), of every one.
    #[serde(default)]
    pub query: Option<String>,
    /// Every template, not only the preset's.
    #[serde(default)]
    pub all: bool,
    /// Only the rules for writing one of your own.
    #[serde(default)]
    pub own: bool,
}

/// One template or library item in the list, whole.
fn graphic_line(name: &str, about: &str, variables: &[crate::graphics::VariableDecl]) -> String {
    format!("- {name}: {about} {}", variable_list(variables))
}

/// The graphics the open project's preset uses (its kinds', its style's own for them and the
/// templates its method names), and the preset's name; none without a project or when the
/// preset names none.
fn preset_graphics(ctx: &Ctx) -> Option<(String, Vec<String>)> {
    let (preset, style) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        Ok((crate::preset::of(document), crate::style::of(document)))
    })
    .ok()?;
    let named: Vec<String> = preset
        .kinds
        .iter()
        .flat_map(|k| style.own_for(&k.name).chain(&k.graphics))
        .cloned()
        .chain(
            crate::graphics::templates::all()
                .iter()
                .filter(|t| preset.method.contains(&format!("`{}`", t.name)))
                .map(|t| t.name.to_string()),
        )
        .collect();
    (!named.is_empty()).then_some((preset.name, named))
}

fn graphics_list(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: GraphicsArgs = params(args)?;
    let runtime = crate::graphics::runtime::status();
    if args.own {
        return text(super::skill::own_graphic_guide());
    }
    let query = args.query.as_deref().unwrap_or_default().trim();
    let mut templates = crate::graphics::templates::views();
    templates.retain(|t| t.matches(query));
    // Asked for by word, or all: whole. Else only what the preset uses, the rest by name: the
    // whole list is the longest answer there is, and an edit uses a few of them.
    let whole = args.all || !query.is_empty();
    let ours = preset_graphics(ctx);
    let is_ours = |names: &[&str]| {
        ours.as_ref()
            .is_some_and(|(_, ours)| ours.iter().any(|o| names.iter().any(|n| o == n)))
    };
    let in_project = match current(ctx) {
        Ok(open) => commands::graphics::project_graphics_list_impl(ctx.state, open.handle)?,
        Err(_) => Vec::new(),
    };
    // Where each graphic plays in shorts and clips with a timeline of their own:
    // (asset, short's title, clip, start, length) on the short's timeline.
    let in_shorts: Vec<(String, String, String, u64, u64)> = with_reader(ctx.state, |reader| {
        Ok(reader
            .document()
            .shorts
            .iter()
            .filter_map(|s| Some((s, s.edit.as_ref()?)))
            .flat_map(|(s, own)| {
                own.sequence.clips().map(move |(_, c)| {
                    (
                        c.asset.clone(),
                        s.title.clone(),
                        c.id.clone(),
                        c.start_us,
                        c.duration_us,
                    )
                })
            })
            .collect())
    })
    .unwrap_or_default();
    // Templates and the library as a line each (AI-1: about 40 % fewer characters than JSON):
    // the colours every one takes are said once, since the style sets them.
    let mut lines = vec![format!(
        "Renderer: {}.",
        if runtime.installed {
            format!("installed (HyperFrames {})", runtime.hyperframes)
        } else {
            "not installed: ask the user, then call graphics_install".to_string()
        }
    )];
    let (shown, others): (Vec<_>, Vec<_>) = templates
        .iter()
        .partition(|t| whole || is_ours(&[t.name.as_str()]));
    if !shown.is_empty() {
        lines.push(format!(
            "{} (name [tags], length: what it is; its variables and their defaults; besides \
             these, each takes the colours `background`, `text`, `accent`, which the style sets):",
            match &ours {
                Some((preset, _)) if !whole => format!("Templates the preset {preset} uses"),
                _ => "Templates".into(),
            }
        ));
    }
    lines.extend(shown.iter().map(|t| {
        graphic_line(
            &format!(
                "{} [{}], {}",
                t.name,
                t.tags.join(" "),
                seconds(t.length_us)
            ),
            &format!("{}. {}", t.job, t.description),
            &t.variables,
        )
    }));
    if !others.is_empty() {
        const HOW: &str =
            "`query` with a name or a word gives its variables, `all: true` every one";
        // A preset with no kinds says nothing about which fit: what each is for, in a few words.
        lines.push(match shown.is_empty() {
            true => format!(
                "The preset names no graphics of its own. Every template and its job ({HOW}): {}.",
                others
                    .iter()
                    .map(|t| format!("{} ({})", t.name, t.job.to_lowercase()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            false => format!(
                "Also in the app ({HOW}): {}.",
                others
                    .iter()
                    .map(|t| t.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        });
    }
    let mut library = crate::graphics::library::list(&crate::graphics::library::dir());
    library.retain(|item| item.matches(query));
    if library.is_empty() {
        lines.push(if query.is_empty() {
            "Library: empty.".into()
        } else {
            format!("Library: nothing for \"{query}\".")
        });
    } else {
        lines.push(
            "Library (name and id [tags], length: when to use it; its variables and their \
             defaults, or how to get them):"
                .into(),
        );
        lines.extend(library.iter().map(|item| {
            let about = sentence(&item.item.use_when);
            if !(whole || is_ours(&[item.id.as_str(), item.item.name.as_str()])) {
                return format!("- {} ({}): {about} (`query`)", item.item.name, item.id);
            }
            graphic_line(
                &format!(
                    "{} ({}){}, {}{}",
                    item.item.name,
                    item.id,
                    if item.item.tags.is_empty() {
                        String::new()
                    } else {
                        format!(" [{}]", item.item.tags.join(" "))
                    },
                    seconds(item.item.length_us),
                    if item.item.general {
                        ""
                    } else {
                        ", as is (not general)"
                    }
                ),
                &about,
                &item.variables,
            )
        }));
    }
    let mut out = json!({});
    out["graphics"] = json!(in_project
        .iter()
        .map(|g| {
            let mut listed = json!({
            "id": g.graphic.asset_id,
            "name": g.graphic.name,
            "template": g.graphic.template,
            "folder": g.graphic.folder,
            "variables": g.graphic.variables,
            "style": g.graphic.style.clone().unwrap_or_else(|| "project".into()),
            "plays": g.clips.iter().map(|(id, start, length)| json!({
                "clip": id,
                "at": clock(*start),
                "atUs": start,
                "lengthUs": length,
            })).collect::<Vec<_>>(),
            "render": render_line(&g.graphic.render),
            });
            let shorts: Vec<Value> = in_shorts
                .iter()
                .filter(|p| p.0 == g.graphic.asset_id)
                .map(|(_, short, clip, start, length)| {
                    json!({ "short": short, "clip": clip, "at": clock(*start), "lengthUs": length })
                })
                .collect();
            if !shorts.is_empty() {
                listed["playsInShorts"] = json!(shorts);
            }
            // Look tokens of its own, only when it has some.
            if !g.graphic.look.is_empty() {
                listed["look"] = json!(g.graphic.look);
            }
            if let Some(of) = &g.graphic.version_of {
                listed["versionOf"] = json!(of);
                listed["note"] = json!(g.graphic.note);
            }
            listed
        })
        .collect::<Vec<_>>());
    let graphics = serde_json::to_string(&out["graphics"]).map_err(|e| e.to_string())?;
    lines.push(format!("Graphics in the project: {graphics}"));
    // The rules for graphics come with the list: only edits with graphics need them.
    if args.rules == Some(false) {
        return text(lines.join("\n"));
    }
    let shorts =
        with_reader(ctx.state, |reader| Ok(!reader.document().shorts.is_empty())).unwrap_or(false);
    text(format!(
        "{}\n\n{}",
        super::skill::graphics_guide(shorts),
        lines.join("\n")
    ))
}

/// `4 s`, `10.6 s`.
fn seconds(us: u64) -> String {
    let s = us as f64 / 1e6;
    match s.fract() {
        f if f < 0.05 => format!("{s:.0} s"),
        _ => format!("{s:.1} s"),
    }
}

/// A graphic's variables in a line: `title "Setting up"`, `count 3`, `side (left|right) "left"`,
/// without the colours the style sets.
/// `text` ending as a sentence does, so what follows it on the line reads apart.
fn sentence(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() || text.ends_with(['.', '!', '?']) {
        text.to_string()
    } else {
        format!("{text}.")
    }
}

fn variable_list(variables: &[crate::graphics::VariableDecl]) -> String {
    let listed: Vec<String> = variables
        .iter()
        .filter(|v| {
            !(v.kind == "color" && matches!(v.id.as_str(), "background" | "text" | "accent"))
        })
        .map(|v| {
            let options = match v.options.is_empty() {
                true => String::new(),
                false => format!(
                    " ({})",
                    v.options
                        .iter()
                        .map(|o| o.value.to_string().trim_matches('"').to_string())
                        .collect::<Vec<_>>()
                        .join("|")
                ),
            };
            // A default of 3 or true says its type; a colour's reads as text.
            let kind = match v.kind.as_str() {
                "color" => " (color)",
                _ => "",
            };
            match &v.default {
                Value::Null => format!("{}{kind}{options}", v.id),
                default => format!("{}{kind}{options} {default}", v.id),
            }
        })
        .collect();
    match listed.is_empty() {
        true => "No variables.".into(),
        false => format!("Variables: {}.", listed.join(", ")),
    }
}

/// One graphic to add: from a template or the library, where and how long it plays.
#[derive(Deserialize, JsonSchema, Default)]
#[serde(rename_all = "camelCase")]
pub struct GraphicItem {
    /// A template name from `graphics` (title, step, shortcut, key-point, recap, end-card, blank).
    #[serde(default)]
    pub template: Option<String>,
    /// Or: a library item's id or name from `graphics` (copied into the project).
    #[serde(default)]
    pub library: Option<String>,
    /// Or: a kind of the project's preset: its graphic; beside `template`/`library`, its kind.
    #[serde(default)]
    pub kind: Option<String>,
    /// Where it starts on the edited timeline, in microseconds.
    #[serde(default)]
    pub at_us: Option<u64>,
    /// Or: the transcript word it starts at (an id from transcript_get).
    #[serde(default)]
    pub at_word: Option<String>,
    /// The word its action lands on (an id from transcript_get): sets its `cue` to that word's
    /// time into the graphic.
    #[serde(default)]
    pub action_word: Option<String>,
    /// How long it plays; default the template's.
    #[serde(default)]
    pub length_us: Option<u64>,
    #[serde(default)]
    pub name: Option<String>,
    /// Values for its variables, by id.
    #[serde(default)]
    pub variables: serde_json::Map<String, Value>,
    /// With `blank`: your own index.html (`plan` draws it).
    #[serde(default)]
    pub html: Option<String>,
}

use crate::graphics::SPOKEN_VARIABLE as SPOKEN;

/// How long after its start to read the words said for `item`, if its composition (a template
/// or its own `html`) declares [`SPOKEN`].
fn spoken_span(item: &GraphicItem, html: Option<&str>) -> Option<u64> {
    let (declares, length_us) = match (html, item.template.as_deref()) {
        (Some(html), _) => (html.to_string(), 6_000_000),
        (None, Some(name)) => {
            let template = crate::graphics::templates::find(name).ok()?;
            (template.html().to_string(), template.length_us)
        }
        _ => return None,
    };
    crate::graphics::parse_declarations(&declares)
        .ok()?
        .iter()
        .any(|d| d.id == SPOKEN)
        .then(|| item.length_us.unwrap_or(length_us))
}

/// The words said from `at_us` for `span_us` of the edit, as [`SPOKEN`] wants them; empty
/// without a transcript.
fn spoken_from(ctx: &Ctx, stream: Option<&str>, at_us: u64, span_us: u64) -> String {
    let Ok(speech) = speech(ctx, stream) else {
        return String::new();
    };
    let words: Vec<(u64, String)> = speech
        .words()
        .into_iter()
        .map(|(start, _, _, text)| (start, text))
        .collect();
    crate::graphics::spoken_text(&words, at_us, span_us)
}

/// `item`'s own composition, if it has one: only on `blank`.
fn own_html(item: &GraphicItem) -> Result<Option<String>, String> {
    match (&item.html, item.template.as_deref()) {
        (None, _) => Ok(None),
        (Some(html), Some("blank")) if !html.trim().is_empty() => Ok(Some(html.clone())),
        (Some(_), Some("blank")) => Err("its `html` is empty".into()),
        (Some(_), _) => Err("`html` goes with `template: blank`".into()),
    }
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GraphicAddArgs {
    /// The old one-graphic shape (its fields at the top level), still read; not published.
    #[serde(flatten)]
    #[schemars(skip)]
    pub one: GraphicItem,
    /// The graphics to add, in one undo step: send them all in one call.
    #[serde(default)]
    pub items: Vec<GraphicItem>,
    /// The sound bare words are from. Default: any in the edit.
    #[serde(default)]
    pub stream: Option<String>,
    /// A clip's id or title: on its own timeline, `atUs` on it. (Take shorts: `short_footage`.)
    #[serde(default)]
    pub short: Option<String>,
    /// Add nothing: answer with a picture board and a table of them for the user.
    #[serde(default)]
    pub plan: bool,
    /// 2 to 4, one graphic: it plus numbered versions in other palettes and motion.
    #[serde(default)]
    pub options: Option<usize>,
}

/// What to ask the user about the video's resolution and frame rate, while it is open (FPS-1).
fn format_question(ctx: &Ctx) -> Result<Option<String>, String> {
    with_reader(ctx.state, |reader| {
        let document = reader.document();
        Ok(crate::project::format::to_confirm(document).map(|found| {
            let export = &document.export;
            let set = if (&export.resolution, export.fps) == (&found.resolution, found.fps) {
                "the video is set to the same".to_string()
            } else {
                format!(
                    "the video is set to {}, {} fps",
                    export.resolution, export.fps
                )
            };
            format!(
                "The footage is {found}; {set}. Before the first graphic, confirm it with the \
                 user (working automatically: take the footage's), then `settings` `area: \
                 export` `set: {{\"resolution\": \"{}\", \"fps\": {}}}`, or what they \
                 chose: changing it later draws every graphic again.",
                found.resolution, found.fps
            )
        }))
    })
}

pub(super) fn graphic_add(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    // The graphics and their options go in together: one undo step.
    crate::project::history::as_one_step(|| graphic_add_parts(ctx, args))
}

/// `graphics` without the stickers that would come closer to another than the preset's
/// `stickerGapS`, and a line for each one left out.
fn keep_sticker_gap(
    ctx: &Ctx,
    graphics: Vec<commands::graphics::VideoGraphic>,
) -> Result<(Vec<commands::graphics::VideoGraphic>, Vec<String>), String> {
    let (gap, mut taken) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        Ok((
            crate::limits::of(document).sticker_gap_us,
            crate::limits::stickers(document, reader.root()),
        ))
    })?;
    let Some(gap) = gap else {
        return Ok((graphics, Vec::new()));
    };
    let mut kept = Vec::with_capacity(graphics.len());
    let mut left_out = Vec::new();
    for graphic in graphics {
        let sticker = matches!(
            &graphic.from,
            commands::graphics::ShortGraphicFrom::Template { template } if template == "sticker"
        );
        if sticker {
            if !crate::limits::room_after_gap(&taken, graphic.at_us, gap) {
                left_out.push(crate::limits::refusal(
                    "sticker",
                    graphic.at_us,
                    &format!("one every {} s", gap / 1_000_000),
                ));
                continue;
            }
            taken.push(graphic.at_us);
        }
        kept.push(graphic);
    }
    Ok((kept, left_out))
}

fn graphic_add_parts(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: GraphicAddArgs = params(args)?;
    let clip = match &args.short {
        Some(wanted) => {
            let short = super::clips::named(ctx, wanted)?;
            if short.take.is_some() {
                return Err(
                    "Graphics under a take short go in `short_footage` items (`op: add` with \
                    `template`, `library` or `graphic`), proposed as one batch"
                        .into(),
                );
            }
            Some(short)
        }
        None => None,
    };
    let before = opened(ctx)?;
    let single =
        args.one.template.is_some() || args.one.library.is_some() || args.one.kind.is_some();
    let items: Vec<GraphicItem> = single
        .then_some(args.one)
        .into_iter()
        .chain(args.items)
        .collect();
    if items.is_empty() {
        return Err("Give `template`, `library` or `kind` (or `items`)".into());
    }
    // A clip follows its own preset: the video's placements are for the video's graphics.
    let allowed = match clip {
        Some(_) => None,
        None => with_reader(ctx.state, |reader| {
            Ok(crate::preset::of(reader.document()).placements())
        })?,
    };
    let items = with_kinds(ctx, items, allowed.as_deref())?;
    if let Some(clip) = clip {
        return clip_graphics(ctx, &before, &clip, items);
    }
    if let Some(allowed) = &allowed {
        for (n, item) in items.iter().enumerate() {
            check_placement(item, allowed).map_err(|e| match items.len() {
                1 => e,
                _ => format!("Graphic {}: {e}", n + 1),
            })?;
        }
    }
    if args.plan {
        return graphic_plan(ctx, &items, args.stream.clone(), allowed.as_deref());
    }
    if let Some(count) = args.options {
        if items.len() != 1 {
            return Err("`options` goes with one graphic".into());
        }
        if !(2..=4).contains(&count) {
            return Err("`options` is 2 to 4".into());
        }
    }
    if let Some(ask) = format_question(ctx)? {
        return Err(ask);
    }
    let several = items.len() > 1;
    let mut moved = Vec::new();
    let mut graphics = Vec::with_capacity(items.len());
    for (n, item) in items.into_iter().enumerate() {
        let at = |error: String| {
            if several {
                format!("Graphic {}: {error}", n + 1)
            } else {
                error
            }
        };
        let at_us = match (item.at_us, &item.at_word) {
            (Some(at), None) => at,
            (None, Some(word)) => {
                graphic_word_us(ctx, args.stream.as_deref(), word, &mut moved).map_err(at)?
            }
            _ => return Err(at("give one of `atUs` or `atWord`".into())),
        };
        let html = own_html(&item).map_err(at)?;
        let span = spoken_span(&item, html.as_deref());
        let mut variables = item.variables;
        if let Some(word) = &item.action_word {
            let action = word_edited_us(ctx, args.stream.as_deref(), word).map_err(at)?;
            variables.insert("cue".into(), cue_value(at_us, action).map_err(at)?);
        }
        if !variables.contains_key(SPOKEN) {
            if let Some(span) = span {
                let said = spoken_from(ctx, args.stream.as_deref(), at_us, span);
                if !said.is_empty() {
                    variables.insert(SPOKEN.into(), Value::String(said));
                }
            }
        }
        let from = match (item.template, item.library) {
            (Some(template), None) => commands::graphics::ShortGraphicFrom::Template { template },
            (None, Some(id)) => commands::graphics::ShortGraphicFrom::Library { id },
            _ => return Err(at("give one of `template` or `library`".into())),
        };
        graphics.push(commands::graphics::VideoGraphic {
            from,
            at_us,
            length_us: item.length_us,
            name: item.name,
            variables,
            html,
        });
    }
    // The preset's sticker gap is kept here (AUTO-4): what would break it is left out.
    let (graphics, left_out) = keep_sticker_gap(ctx, graphics)?;
    if graphics.is_empty() {
        return Err(left_out.join(" "));
    }
    let starts: Vec<u64> = graphics.iter().map(|g| g.at_us).collect();
    let (_, placed) = commands::graphics::project_graphics_add_impl(
        ctx.state,
        before.handle.clone(),
        before.revision,
        graphics,
    )?;
    let mut lines: Vec<String> = placed
        .iter()
        .zip(&starts)
        .map(|(g, at)| {
            format!(
                "Added graphic {} \"{}\" ({}) at {} for {:.1} s, clip {}{}.",
                g.asset_id,
                g.name,
                g.said,
                clock(*at),
                g.length_us as f64 / 1e6,
                g.clip_id,
                g.sound
                    .as_ref()
                    .map_or(String::new(), |s| format!(", with the sound \"{s}\""))
            )
        })
        .collect();
    lines.extend(moved);
    lines.extend(left_out);
    let (width, height) = with_reader(ctx.state, |reader| {
        Ok(crate::graphics::video_canvas(reader.document()))
    })?;
    lines.push(format!(
        "Made for {width}x{height}, the size it plays at: write for that, in vw/vh/vmin."
    ));
    if let (Some(count), Some(first)) = (args.options, placed.first()) {
        let now = current(ctx)?;
        let (_, made) = commands::graphics::project_graphic_options_impl(
            ctx.state,
            now.handle,
            now.revision,
            first.asset_id.clone(),
            count,
        )?;
        lines.push(format!("Option 1 is {} (it plays).", first.asset_id));
        for (n, (id, note)) in made.iter().enumerate() {
            lines.push(format!(
                "Option {} is {id}: {}.",
                n + 2,
                note.trim_start_matches("option: ")
            ));
        }
        lines.push(format!(
            "Show them: frame_render `graphic: {}, options: true`; the user picks by number \
             (graphic_set `use: true` on it).",
            first.asset_id
        ));
    }
    lines.push(if crate::graphics::runtime::status().installed {
        "They render in the background: go on with other work, and look at them when `graphics` says they are done.".into()
    } else {
        "The renderer is not installed, so they show as placeholders: ask the user, then graphics_install.".into()
    });
    text(applied(ctx, "graphic_add", &before, lines)?)
}

/// Graphics on a clip's own timeline (GAM-1): `atUs` on the clip, in its 9:16 frame.
fn clip_graphics(
    ctx: &Ctx,
    before: &Open,
    clip: &crate::shorts::Short,
    items: Vec<GraphicItem>,
) -> Result<Vec<Output>, String> {
    let mut unders = Vec::with_capacity(items.len());
    for (n, item) in items.into_iter().enumerate() {
        let at = |error: &str| format!("Graphic {}: {error}", n + 1);
        let at_us = item
            .at_us
            .ok_or_else(|| at("on a clip give `atUs`, on the clip's own timeline"))?;
        if item.html.is_some() {
            return Err(at(
                "`html` is for the video's graphics: on a clip add `blank`, then graphic_write_file",
            ));
        }
        let from = match (item.template, item.library) {
            (Some(template), None) => commands::graphics::ShortGraphicFrom::Template { template },
            (None, Some(id)) => commands::graphics::ShortGraphicFrom::Library { id },
            _ => return Err(at("give one of `template` or `library`")),
        };
        unders.push(crate::under_take::Under::Graphic {
            from,
            at_us,
            length_us: item.length_us,
            name: item.name,
            variables: item.variables,
            mode: None,
        });
    }
    let (_, mut lines) = commands::graphics::project_clip_graphics_add_impl(
        ctx.state,
        before.handle.clone(),
        before.revision,
        clip.id.clone(),
        unders,
    )?;
    lines.insert(0, format!("Clip \"{}\":", clip.title));
    text(applied(ctx, "graphic_add", before, lines)?)
}

/// Where `item` sits on the video ([`crate::graphics::PLACEMENTS`]): `None` for a `blank` with
/// no `html` yet (what is written into it decides).
fn placement_of(item: &GraphicItem) -> Result<Option<&'static str>, String> {
    if let Some(html) = own_html(item)? {
        return Ok(Some(crate::graphics::placement(&html)));
    }
    match (item.template.as_deref(), item.library.as_deref()) {
        (Some("blank"), _) => Ok(None),
        (Some(template), _) => Ok(Some(crate::graphics::placement(
            crate::graphics::templates::find(template)?.html(),
        ))),
        (None, Some(id)) => {
            let entry = crate::graphics::library::find(&crate::graphics::library::dir(), id)?
                .join(crate::graphics::ENTRY);
            let html =
                std::fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
            Ok(Some(crate::graphics::placement(&html)))
        }
        (None, None) => Ok(None),
    }
}

/// Refuses `item` when the preset's `graphics.placements` leave out its placement (KIT-6).
fn check_placement(item: &GraphicItem, allowed: &[String]) -> Result<(), String> {
    match placement_of(item)? {
        Some(placement) if !allowed.iter().any(|a| a == placement) => Err(format!(
            "it is a {placement} graphic and the preset's `graphics.placements` allow only {}",
            allowed.join(", ")
        )),
        _ => Ok(()),
    }
}

/// `items` with each `kind` (the preset's, KIT-15) turned into its graphic: the project style's
/// own for it, else the kind's first, whose placement the preset allows (KIT-6).
fn with_kinds(
    ctx: &Ctx,
    items: Vec<GraphicItem>,
    allowed: Option<&[String]>,
) -> Result<Vec<GraphicItem>, String> {
    if items.iter().all(|i| i.kind.is_none()) {
        return Ok(items);
    }
    let (preset, style) = with_reader(ctx.state, |reader| {
        let document = reader.document();
        Ok((crate::preset::of(document), crate::style::of(document)))
    })?;
    let several = items.len() > 1;
    items
        .into_iter()
        .enumerate()
        .map(|(n, mut item)| {
            let Some(kind) = item.kind.clone() else {
                return Ok(item);
            };
            let at = |error: String| {
                if several {
                    format!("Graphic {}: {error}", n + 1)
                } else {
                    error
                }
            };
            let found = crate::preset::scenes::find(&preset.kinds, &kind).ok_or_else(|| {
                let known: Vec<&str> = preset.kinds.iter().map(|k| k.name.as_str()).collect();
                at(if known.is_empty() {
                    format!(
                        "Preset \"{}\" has no kinds: give `template` or `library`",
                        preset.name
                    )
                } else {
                    format!(
                        "Preset \"{}\" has no kind \"{kind}\" (it has: {})",
                        preset.name,
                        known.join(", ")
                    )
                })
            })?;
            item.kind = Some(found.name.clone());
            if item.template.is_some() || item.library.is_some() {
                return Ok(item);
            }
            let graphics: Vec<&String> =
                style.own_for(&found.name).chain(&found.graphics).collect();
            if graphics.is_empty() {
                return Err(at(format!(
                    "The kind \"{}\" has no graphic yet: give `template` or `library`",
                    found.name
                )));
            }
            for &graphic in &graphics {
                let mut picked = GraphicItem {
                    template: None,
                    library: None,
                    ..item
                };
                if crate::graphics::templates::find(graphic).is_ok() {
                    picked.template = Some(graphic.clone());
                } else {
                    picked.library = Some(graphic.clone());
                }
                match allowed {
                    Some(allowed)
                        if matches!(placement_of(&picked),
                            Ok(Some(p)) if !allowed.iter().any(|a| a == p)) =>
                    {
                        item = GraphicItem {
                            template: None,
                            library: None,
                            ..picked
                        };
                    }
                    _ => return Ok(picked),
                }
            }
            Err(at(format!(
                "The kind \"{}\" has no graphic the preset's `graphics.placements` allow ({})",
                found.name,
                allowed.unwrap_or_default().join(", ")
            )))
        })
        .collect()
}

/// A graphic's `cue`: when its action lands (`action_us`), in seconds after it starts.
fn cue_value(start_us: u64, action_us: u64) -> Result<Value, String> {
    if action_us < start_us {
        return Err("its `actionWord` is said before it starts".into());
    }
    let seconds = ((action_us - start_us) as f64 / 10_000.0).round() / 100.0;
    Ok(serde_json::json!(seconds))
}

/// The plan for `items`, checked as `graphic_add` checks them but adding nothing: a picture
/// board of them over the video (KIT-12) and a table, a row each with where it plays, the words
/// said there, where it comes from and what it shows.
fn graphic_plan(
    ctx: &Ctx,
    items: &[GraphicItem],
    stream: Option<String>,
    allowed: Option<&[String]>,
) -> Result<Vec<Output>, String> {
    let words: Vec<(u64, String)> = speech(ctx, stream.as_deref())
        .map(|speech| speech.words())
        .unwrap_or_default()
        .into_iter()
        .map(|(start, _, _, text)| (start, text))
        .collect();
    let library = crate::graphics::library::dir();
    let (preset, length) = with_reader(ctx.state, |reader| {
        Ok((
            crate::preset::of(reader.document()),
            reader.document().duration_us(),
        ))
    })?;
    let mut rows = vec![
        "| # | Start | End | Said there | From | Shows |".to_string(),
        "|---|---|---|---|---|---|".to_string(),
    ];
    let mut spans: Vec<(u64, u64)> = Vec::new();
    let mut planned = Vec::with_capacity(items.len());
    let mut moved = Vec::new();
    for (n, item) in items.iter().enumerate() {
        let at = |error: String| format!("Graphic {}: {error}", n + 1);
        let start = match (item.at_us, &item.at_word) {
            (Some(us), None) => us,
            (None, Some(word)) => {
                graphic_word_us(ctx, stream.as_deref(), word, &mut moved).map_err(at)?
            }
            _ => return Err(at("give one of `atUs` or `atWord`".into())),
        };
        let (from, length, source) = match (&item.template, &item.library) {
            (Some(template), None) => {
                let found = crate::graphics::templates::find(template).map_err(at)?;
                (
                    template.clone(),
                    item.length_us.unwrap_or(found.length_us),
                    commands::graphics::ShortGraphicFrom::Template {
                        template: template.clone(),
                    },
                )
            }
            (None, Some(id)) => {
                let found = crate::graphics::library::view(&library, id).map_err(at)?;
                (
                    format!("library {}", found.item.name),
                    item.length_us.unwrap_or(found.item.length_us),
                    commands::graphics::ShortGraphicFrom::Library { id: id.clone() },
                )
            }
            _ => return Err(at("give one of `template` or `library`".into())),
        };
        let html = own_html(item).map_err(at)?;
        let from = if html.is_some() {
            "own".to_string()
        } else {
            from
        };
        let mut variables = item.variables.clone();
        if let Some(word) = &item.action_word {
            let action = word_edited_us(ctx, stream.as_deref(), word).map_err(at)?;
            variables.insert("cue".into(), cue_value(start, action).map_err(at)?);
        }
        let end = start + length;
        let said: Vec<&str> = words
            .iter()
            .filter(|(t, _)| (start..end).contains(t))
            .map(|(_, w)| w.as_str())
            .collect();
        planned.push(super::graphic_board::Planned {
            start_us: start,
            length_us: length,
            from: source,
            name: item.name.clone(),
            variables,
            html,
            label: item.kind.clone().unwrap_or_else(|| from.clone()),
            reason: item
                .kind
                .as_deref()
                .and_then(|kind| crate::preset::scenes::find(&preset.kinds, kind))
                .map(|k| k.job.trim().to_string())
                .filter(|job| !job.is_empty()),
            said: if said.is_empty() {
                "(no words)".into()
            } else {
                said.join(" ")
            },
        });
        let said = match said.len() {
            0 => "(no words)".to_string(),
            n if n > 12 => format!("{} ...", said[..12].join(" ")),
            _ => said.join(" "),
        };
        let shows: Vec<String> = item
            .variables
            .iter()
            .filter(|(id, _)| !matches!(id.as_str(), "background" | "text" | "accent"))
            .map(|(id, value)| {
                let value = match value {
                    Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                format!("{id}: {}", value.chars().take(60).collect::<String>())
            })
            .collect();
        let overlaps = spans.iter().any(|&(a, b)| start < b && a < end);
        spans.push((start, end));
        let cell = |text: String| text.replace('|', "/").replace('\n', " ");
        rows.push(format!(
            "| {} | {} | {} | {} | {}{} | {} |",
            n + 1,
            clock(start),
            clock(end),
            cell(said),
            cell(from),
            if overlaps {
                " (overlaps one above)"
            } else {
                ""
            },
            cell(if shows.is_empty() {
                item.name.clone().unwrap_or_else(|| "its defaults".into())
            } else {
                shows.join("; ")
            }),
        ));
    }
    rows.extend(moved);
    if let Some(allowed) = allowed {
        rows.push(format!(
            "The preset allows these placements: {}.",
            allowed.join(", ")
        ));
    }
    rows.extend(super::graphic_board::against_playbook(
        &preset,
        &planned
            .iter()
            .zip(items)
            .map(|(p, item)| (p.start_us, p.length_us, item.kind.clone()))
            .collect::<Vec<_>>(),
        length,
    ));
    let mut outputs = Vec::new();
    if !crate::graphics::runtime::status().installed {
        rows.push(
            "No picture board: the graphics renderer is not installed (ask the user, then \
             graphics_install)."
                .into(),
        );
    } else {
        match super::graphic_board::board(ctx.state, &planned) {
            Ok(board) => {
                outputs.push(Output::Png(board.png));
                rows.push(format!(
                    "The board shows tile n for row n, over the video at that moment. \
                     Rendering them all takes about {}{}.",
                    super::graphic_board::seconds(board.render_s),
                    if board.measured {
                        ""
                    } else {
                        " (a guess until a graphic renders on this computer)"
                    }
                ));
                if let Some(reason) = board.missing {
                    rows.push(format!("Not drawn: {reason}"));
                }
            }
            Err(e) => rows.push(format!("No picture board: {e}")),
        }
    }
    rows.push(
        "Nothing was added. Show the user the board with this table (what the viewer sees for \
         each); they answer by number (\"yes\", \"drop 3\", \"5 as a chart\"). Then the same \
         call without `plan` adds the kept ones; `plan` again redraws only what changed."
            .into(),
    );
    outputs.push(Output::Text(rows.join("\n")));
    Ok(outputs)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GraphicSetArgs {
    /// The graphic's id (from `graphics`).
    pub graphic: String,
    /// Variable values to change, by id; null puts one back to its default.
    #[serde(default)]
    pub variables: serde_json::Map<String, Value>,
    #[serde(default)]
    pub name: Option<String>,
    /// How long its (first) clip plays.
    #[serde(default)]
    pub length_us: Option<u64>,
    /// Its style: `project` (the project's) or a style's name from `library`.
    #[serde(default)]
    pub style: Option<String>,
    /// Graphics look tokens of its own over its style's, by name (`radius`, `ease`...; a
    /// role as `color-accent`: #RRGGBB); null takes one back.
    #[serde(default)]
    pub look: std::collections::BTreeMap<String, Option<String>>,
    /// A short or clip (id or title) for `slot`; in a clip, `variables` and `remove` are for that
    /// clip only; in a take short, moves and lengths are on its
    /// own timeline (`moveToWord` a word of the take).
    #[serde(default)]
    pub short: Option<String>,
    /// Where it plays in that short.
    #[serde(default)]
    pub slot: Option<crate::shorts::GraphicSlot>,
    /// Take it out of the project, with its clips.
    #[serde(default)]
    pub remove: bool,
    /// A copy to redo it beside (say what changes); it plays after `use`.
    #[serde(default)]
    pub new_version: Option<String>,
    /// Play this version in its family's place.
    #[serde(default, rename = "use")]
    pub use_it: bool,
    /// Its own palette (a colours part; "" takes it back).
    #[serde(default)]
    pub colours: Option<String>,
    /// Its own motion pack (likewise).
    #[serde(default)]
    pub motion: Option<String>,
    /// Move it so it starts here, microseconds on the edited timeline...
    #[serde(default)]
    pub move_to_us: Option<u64>,
    /// ...or at this word (id from `transcript_get`).
    #[serde(default)]
    pub move_to_word: Option<String>,
    /// The sound `moveToWord` is from. Default: any in the edit.
    #[serde(default)]
    pub stream: Option<String>,
}

/// Where word `word` (of `stream`, else of any recording) starts on the edited timeline.
pub(super) fn word_edited_us(ctx: &Ctx, stream: Option<&str>, word: &str) -> Result<u64, String> {
    word_edited_span(ctx, stream, word).map(|(start, _)| start)
}

/// Where word `word` starts and ends in the edit.
pub(super) fn word_edited_span(
    ctx: &Ctx,
    stream: Option<&str>,
    word: &str,
) -> Result<(u64, u64), String> {
    let speech = speech(ctx, stream)?;
    let asked = speech.find(word)?;
    let voice = asked.voice;
    match next_kept(&voice.transcript, &voice.clock, &asked.word().id)? {
        Some(kept) if !kept.moved => Ok((kept.start_us, kept.end_us)),
        next => Err(cut_word(&speech, voice, word, next)),
    }
}

/// What to say of a mark on a cut word that can't move by itself: the word to use instead.
fn cut_word(speech: &Speech, voice: &Voice, word: &str, next: Option<Kept>) -> String {
    let next = next.map_or(" and nothing said after it is kept".to_string(), |k| {
        let found = &voice.transcript.words[k.index];
        format!(
            "; the next one kept is {} \"{}\" at {}",
            speech.name(voice, &found.id),
            found.text,
            clock(k.start_us)
        )
    });
    format!("Word {word} was cut from the video{next}")
}

/// Where a graphic set on `word` starts: on a cut word, the next kept one of its sentence (it
/// still shows what is being said), told in `notes`. In another sentence it would show the
/// wrong thing: an error.
fn graphic_word_us(
    ctx: &Ctx,
    stream: Option<&str>,
    word: &str,
    notes: &mut Vec<String>,
) -> Result<u64, String> {
    let speech = speech(ctx, stream)?;
    let asked = speech.find(word)?;
    let voice = asked.voice;
    match next_kept(&voice.transcript, &voice.clock, &asked.word().id)? {
        Some(kept) if kept.same_sentence => {
            if kept.moved {
                let found = &voice.transcript.words[kept.index];
                notes.push(format!(
                    "{word} was cut: moved to the next word kept, {} \"{}\".",
                    speech.name(voice, &found.id),
                    found.text
                ));
            }
            Ok(kept.start_us)
        }
        next => Err(cut_word(&speech, voice, word, next)),
    }
}

fn graphic_set(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    // Its text, look, length and place change together: one undo step.
    crate::project::history::as_one_step(|| graphic_set_parts(ctx, args))
}

fn graphic_set_parts(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: GraphicSetArgs = params(args)?;
    let before = opened(ctx)?;
    let dir = graphic_folder(ctx, &args.graphic)?;
    // A clip plays the video's graphics: a change there is for that clip only.
    let clip = match &args.short {
        Some(wanted) => Some(short_named(ctx, wanted)?).filter(|s| s.take.is_none()),
        None => None,
    };
    if let (Some(clip), true) = (&clip, args.remove) {
        commands::clip_graphics::project_clip_graphic_remove_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            clip.id.clone(),
            args.graphic.clone(),
        )?;
        let line = format!(
            "Took graphic {} out of clip \"{}\"; the video keeps it.",
            args.graphic, clip.title
        );
        return text(applied(ctx, "graphic_set", &before, vec![line])?);
    }
    if let (Some(clip), false) = (&clip, args.variables.is_empty()) {
        if args.slot.is_some()
            || args.name.is_some()
            || args.style.is_some()
            || !args.look.is_empty()
        {
            return Err(
                "In a clip, change `variables` on their own, then the rest on the copy it answers \
                 with"
                    .into(),
            );
        }
        let (_, copy) = commands::clip_graphics::project_clip_graphic_set_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            clip.id.clone(),
            args.graphic.clone(),
            args.variables.clone(),
        )?;
        let line = format!(
            "Clip \"{}\" plays {copy}, a copy of {} with that change; the video keeps its own.",
            clip.title, args.graphic
        );
        return text(applied(ctx, "graphic_set", &before, vec![line])?);
    }
    if args.remove {
        commands::project_media_remove_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            args.graphic.clone(),
        )?;
        let line = format!("Removed graphic {} and its clips.", args.graphic);
        return text(applied(ctx, "graphic_set", &before, vec![line])?);
    }
    if let Some(note) = &args.new_version {
        let made = commands::graphics::project_graphic_version_new_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            args.graphic.clone(),
            Some(note.clone()),
            false,
        )?;
        let line = format!(
            "Made {}, a version of {} that doesn't play yet. Change it (graphic_set, \
             graphic_write_file on {}), look with frame_render `graphic: {}` (shown in place), \
             then graphic_set `use: true` on the one the user picks.",
            made.asset_id, args.graphic, made.asset_id, made.asset_id
        );
        return text(applied(ctx, "graphic_set", &before, vec![line])?);
    }
    if args.use_it {
        commands::graphics::project_graphic_version_use_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            args.graphic.clone(),
        )?;
        let line = format!(
            "{} plays where its family played (undo puts the other back).",
            args.graphic
        );
        return text(applied(ctx, "graphic_set", &before, vec![line])?);
    }
    // What can be wrong with the call is found before anything changes.
    if args.slot.is_some() && args.short.is_none() {
        return Err("`slot` needs `short`".into());
    }
    if let Some(style) = &args.style {
        crate::graphics::style_choice(style)?;
    }
    if !args.look.is_empty() {
        let tokens = args
            .look
            .iter()
            .filter_map(|(name, value)| Some((name.clone(), value.clone()?)))
            .collect();
        crate::graphics::look::check_tokens(&tokens)?;
    }
    if !args.variables.is_empty() {
        let source = crate::graphics::read_source(&dir)?;
        let declared = crate::graphics::declarations(&dir)?;
        crate::graphics::merge_variables(&declared, &source.variables, &args.variables)?;
    }
    let mut lines = Vec::new();
    // A take short's graphics are on its own timeline: moves and lengths happen there, at its
    // words. A clip's graphics are the video's.
    let take = match &args.short {
        Some(wanted) => Some(short_named(ctx, wanted)?).filter(|s| s.take.is_some()),
        None => None,
    };
    let on_take = take.as_ref().map(|s| s.id.clone());
    let clip_of = |ctx: &Ctx| {
        with_reader(ctx.state, |reader| {
            let document = reader.document();
            let found = match &on_take {
                Some(id) => document
                    .shorts
                    .iter()
                    .find(|s| &s.id == id)
                    .and_then(|s| s.edit.as_ref())
                    .and_then(|e| {
                        e.sequence
                            .clips()
                            .find(|(_, c)| c.asset == args.graphic)
                            .map(|(_, c)| (c.id.clone(), c.start_us))
                    }),
                None => document
                    .sequence
                    .clips()
                    .find(|(_, c)| c.asset == args.graphic)
                    .map(|(_, c)| (c.id.clone(), c.start_us)),
            };
            found.ok_or_else(|| match &on_take {
                Some(id) => format!("Graphic {} does not play in short {id}", args.graphic),
                None => format!("Graphic {} is not on the timeline", args.graphic),
            })
        })
    };
    let mut moved = Vec::new();
    let target = match (args.move_to_us, &args.move_to_word, &take) {
        (Some(at), None, _) => Some(at),
        (None, Some(word), Some(short)) => Some(with_reader(ctx.state, |reader| {
            let voice = &short.take.as_ref().ok_or("No take")?.voice;
            let transcript = store::load_transcript(reader.root(), voice)?.ok_or_else(|| {
                format!("The take is not transcribed: `transcribe` with stream {voice}")
            })?;
            Ok(crate::take_short::words_at(short, &transcript, word, word)?.0)
        })?),
        (None, Some(word), None) => Some(graphic_word_us(
            ctx,
            args.stream.as_deref(),
            word,
            &mut moved,
        )?),
        (None, None, _) => None,
        _ => return Err("Give one of `moveToUs` or `moveToWord`".into()),
    };
    // Each change is its own step on the revision the one before left. One that still fails
    // after others went in says what did go in.
    let steps = (|| -> Result<(), String> {
        if let Some(target) = target {
            let now = current(ctx)?;
            let (clip, start) = clip_of(ctx)?;
            commands::project_sequence_edit_impl(
                ctx.state,
                now.handle,
                now.revision,
                crate::sequence::edit::SequenceEdit::MoveClips {
                    clip_ids: vec![clip],
                    delta_us: target as i64 - start as i64,
                    track_id: None,
                    anchor_id: None,
                },
                on_take.clone(),
            )?;
            lines.push(format!(
                "Moved graphic {} to {}.",
                args.graphic,
                clock(target)
            ));
            lines.append(&mut moved);
        }
        if !args.variables.is_empty() || args.name.is_some() || args.style.is_some() {
            let now = current(ctx)?;
            let updated = commands::graphics::project_graphic_set_impl(
                ctx.state,
                now.handle,
                now.revision,
                args.graphic.clone(),
                args.variables.clone(),
                args.name.clone(),
                args.style.clone(),
            )?;
            lines.push(format!(
                "Graphic {} \"{}\": {}{}.",
                args.graphic,
                updated.graphic.name,
                serde_json::to_string(&updated.graphic.variables).unwrap_or_default(),
                match &updated.graphic.style {
                    Some(style) => format!(", style {style}"),
                    None => ", the project's style".into(),
                }
            ));
        }
        if !args.look.is_empty() {
            let now = current(ctx)?;
            let view = commands::graphics::project_graphic_look_set_impl(
                ctx.state,
                now.handle,
                args.graphic.clone(),
                args.look.clone(),
            )?;
            lines.push(if view.graphic.look.is_empty() {
                format!("Graphic {} takes its style's look.", args.graphic)
            } else {
                format!(
                    "Graphic {} has look tokens of its own: {}.",
                    args.graphic,
                    serde_json::to_string(&view.graphic.look).unwrap_or_default()
                )
            });
        }
        if args.colours.is_some() || args.motion.is_some() {
            let now = current(ctx)?;
            let view = commands::graphics::project_graphic_parts_set_impl(
                ctx.state,
                now.handle,
                args.graphic.clone(),
                args.colours.clone(),
                args.motion.clone(),
            )?;
            lines.push(format!(
                "Graphic {} takes palette {} and motion {}.",
                args.graphic,
                view.graphic.colours.as_deref().unwrap_or("of its style"),
                view.graphic.motion.as_deref().unwrap_or("of its style"),
            ));
        }
        if let (Some(wanted), Some(slot)) = (&args.short, args.slot) {
            let now = current(ctx)?;
            let (title, shorts, size) = with_reader(ctx.state, |reader| {
                let document = reader.document();
                let mut shorts = document.shorts.clone();
                let short = shorts
                    .iter_mut()
                    .find(|s| s.id == *wanted || s.title.eq_ignore_ascii_case(wanted.trim()))
                    .ok_or_else(|| format!("No short {wanted} (see shorts)"))?;
                let timeline = crate::shorts::short_timeline(document, short)?;
                let clips: Vec<String> = timeline
                    .sequence
                    .clips()
                    .filter(|(_, c)| c.asset == args.graphic)
                    .map(|(_, c)| c.id.clone())
                    .collect();
                if clips.is_empty() {
                    return Err(format!(
                        "Graphic {} does not play in short \"{}\"",
                        args.graphic, short.title
                    ));
                }
                for clip in clips {
                    if slot == crate::shorts::GraphicSlot::Full {
                        short.layout.graphic_slots.remove(&clip);
                    } else {
                        short.layout.graphic_slots.insert(clip, slot);
                    }
                }
                let size = crate::shorts::graphic_box(document, short, slot);
                Ok((short.title.clone(), shorts, size))
            })?;
            commands::project_shorts_set_impl(ctx.state, now.handle, now.revision, shorts)?;
            lines.push(format!(
                "In short \"{title}\" it plays {}, in {}.",
                slot.describe(),
                crate::shorts::describe_box(size)
            ));
        }
        if let Some(length) = args.length_us {
            let now = current(ctx)?;
            let clip = clip_of(ctx)?;
            let length = length.clamp(
                crate::graphics::MIN_LENGTH_US,
                crate::graphics::MAX_LENGTH_US,
            );
            commands::project_sequence_edit_impl(
                ctx.state,
                now.handle,
                now.revision,
                crate::sequence::edit::SequenceEdit::TrimClip {
                    clip_id: clip.0,
                    edge: crate::sequence::edit::Edge::End,
                    to_us: clip.1 + length,
                    ripple: None,
                },
                on_take.clone(),
            )?;
            lines.push(format!("It plays for {:.1} s.", length as f64 / 1e6));
        }
        Ok(())
    })();
    if let Err(error) = steps {
        if lines.is_empty() {
            return Err(error);
        }
        let done = applied(ctx, "graphic_set", &before, lines)?;
        return Err(format!("{done}\nThen it stopped: {error}"));
    }
    if lines.is_empty() {
        return Err(
            "Give `variables`, `name`, `lengthUs`, `moveToUs`/`moveToWord`, `brand`, or `short` \
             with `slot`"
                .into(),
        );
    }
    lines.push("It renders again by itself.".into());
    text(applied(ctx, "graphic_set", &before, lines)?)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GraphicWriteArgs {
    pub graphic: String,
    /// A path inside its folder, like index.html or assets/logo.svg.
    pub path: String,
    /// The whole file's text (for a binary file, base64 with `base64: true`).
    #[serde(default)]
    pub contents: Option<String>,
    #[serde(default)]
    pub base64: bool,
    /// Or, to change part of the file in its folder: each `old` (found exactly once, as the
    /// file is now) becomes `new`, in order; all or none.
    #[serde(default)]
    pub edits: Vec<TextEdit>,
}

#[derive(Deserialize, JsonSchema)]
pub struct TextEdit {
    pub old: String,
    pub new: String,
}

/// `text` with every edit applied in order, each `old` found exactly once.
fn apply_edits(mut text: String, edits: &[TextEdit]) -> Result<String, String> {
    for (n, edit) in edits.iter().enumerate() {
        let found = if edit.old.is_empty() {
            0
        } else {
            text.matches(&edit.old).count()
        };
        if found != 1 {
            return Err(format!(
                "Edit {}: its `old` is found {found} times in the file, not once; nothing was \
                 written. Give more of the text around it.",
                n + 1
            ));
        }
        text = text.replacen(&edit.old, &edit.new, 1);
    }
    Ok(text)
}

fn graphic_folder(ctx: &Ctx, graphic: &str) -> Result<std::path::PathBuf, String> {
    with_reader(ctx.state, |reader| {
        reader
            .document()
            .asset(graphic)
            .filter(|a| a.is_graphic())
            .ok_or_else(|| format!("No graphic {graphic} in the project (see `graphics`)"))?;
        Ok(crate::graphics::folder(reader.root(), graphic))
    })
}

fn graphic_write_file(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: GraphicWriteArgs = params(args)?;
    let dir = graphic_folder(ctx, &args.graphic)?;
    let bytes = match (args.contents, args.edits.is_empty()) {
        (Some(_), false) => return Err("Give `contents` or `edits`, not both".into()),
        (None, true) => return Err("Give the file's `contents`, or `edits` to change it".into()),
        (None, false) => {
            let now = crate::graphics::read_file(&dir, &args.path)?;
            apply_edits(now, &args.edits)?.into_bytes()
        }
        (Some(contents), true) if args.base64 => {
            use base64::Engine;
            base64::engine::general_purpose::STANDARD
                .decode(contents.trim())
                .map_err(|e| format!("Not base64: {e}"))?
        }
        (Some(contents), true) => contents.into_bytes(),
    };
    let before = opened(ctx)?;
    // One undo step (SAFE-3).
    commands::graphics::project_graphic_write_file_impl(
        ctx.state,
        before.handle.clone(),
        before.revision,
        args.graphic.clone(),
        &args.path,
        &bytes,
    )?;
    let mut lines = vec![format!("Wrote {} ({} bytes).", args.path, bytes.len())];
    if args.path.ends_with(".html") {
        match crate::graphics::render::lint(&dir) {
            Ok(lint) => lines.push(format!("Lint: {lint}")),
            Err(why) => lines.push(format!("Not linted: {why}")),
        }
    }
    text(applied(ctx, "graphic_write_file", &before, lines)?)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GraphicRenderArgs {
    /// One graphic's id; default every graphic on the timeline.
    #[serde(default)]
    pub graphic: Option<String>,
    /// A short or clip (id or title): its graphics, rendered for its 9:16 frame or their part of its
    /// split.
    #[serde(default)]
    pub short: Option<String>,
}

fn graphic_render(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: GraphicRenderArgs = params(args)?;
    let short = args
        .short
        .as_deref()
        .map(|s| short_named(ctx, s))
        .transpose()?;
    let (root, specs) = with_reader(ctx.state, |reader| {
        // A version that doesn't play yet renders where its family plays.
        let swapped;
        let base = match args.graphic.as_deref().filter(|g| {
            crate::graphics::versions::playing_instead(reader.document(), reader.root(), g)
                .is_some()
        }) {
            Some(version) => {
                swapped =
                    crate::graphics::versions::swap(reader.document(), reader.root(), version);
                &swapped
            }
            None => reader.document(),
        };
        // A short's graphics render on its own timeline at its own size, as its export does.
        let shown;
        let document = match &short {
            Some(short) => {
                shown = crate::shorts::short_document(
                    base,
                    short,
                    commands::has_speech_transcript(reader),
                )?;
                &shown
            }
            None => base,
        };
        let canvas = document.layout.preview_dimensions()?;
        let specs: Vec<_> =
            crate::graphics::render::specs_for(reader.root(), document, canvas, Default::default())
                .into_iter()
                .filter(|s| args.graphic.as_ref().is_none_or(|g| &s.asset_id == g))
                .collect();
        Ok((reader.root().to_path_buf(), specs))
    })?;
    if specs.is_empty() {
        return Err(match args.graphic {
            Some(id) => format!("Graphic {id} is not on the timeline"),
            None => "There are no graphics on the timeline".into(),
        });
    }
    let mut lines = Vec::new();
    let mut linted = std::collections::BTreeSet::new();
    for spec in &specs {
        if linted.insert(spec.asset_id.clone()) {
            let dir = crate::graphics::folder(&root, &spec.asset_id);
            if let Ok(lint) = crate::graphics::render::lint(&dir) {
                lines.push(format!("{} \"{}\" lint: {lint}", spec.asset_id, spec.name));
            }
        }
    }
    for spec in &specs {
        lines.push(format!(
            "{} \"{}\" ({:.1} s): {} x {} (data-mode {}), {}",
            spec.asset_id,
            spec.name,
            spec.length_us as f64 / 1e6,
            spec.width,
            spec.height,
            spec.mode,
            match spec.entrance {
                crate::graphics::Entrance::Cut => "cuts in and out",
                crate::graphics::Entrance::Ease => "eases in and out over the full-screen camera",
            }
        ));
    }
    let started = std::time::Instant::now();
    crate::graphics::render::ensure(&specs, ctx.stop_flag(), &mut |fraction, label, _| {
        ctx.progress(fraction, label)
    })
    .map_err(|error| match ctx.stopped() {
        true => super::tools::STOPPED_MESSAGE.to_string(),
        false => error,
    })?;
    lines.push(format!(
        "{} rendered, each at its box's size, in {:.0} s; check them with frame_render inside each.",
        plural(specs.len(), "graphic"),
        started.elapsed().as_secs_f64()
    ));
    text(lines.join("\n"))
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GraphicOnlyArgs {
    /// The graphic's id (from `graphics`).
    pub graphic: String,
}

/// How to turn a graphic into a template for the library. The gate (graphic_check) tests each
/// point without a model.
const TEMPLATE_RULES: &str = "Rewrite the files (graphic_write_file, or the folder directly), \
keeping its design and motion, so it takes any text, fits anywhere and takes the video's look:
1. Text: every visible text and number becomes a variable in data-composition-variables on \
<html> (type string, or number for counts), shown with data-var-text or set by the script from \
window.__hyperframes.getVariables(). Defaults are good example text; a list is one string with \
an item per line. No text written into the markup that no variable fills.
2. Colours: only the palette's roles (var(--color-ground), surface, ink, muted, line, accent, \
accent-2, on-accent, good, bad), no colour variables, so the user's styles apply. Tints come \
from color-mix() of roles or opacity. A mark that must stay goes in graphic.json signature with why.
3. Motion: load gsap.min.js then motion.js, take const m = AeroMotion.timeline() and place each \
move with its verbs (m.enter, exit, reveal, emphasize, stagger, count, draw, turn, idle) in \
seconds, ending with m.done(). No ease or duration of its own; every move ends before half the \
clip (m.length), so it holds and fits any clip length.
4. Layout: vw/vh/vmin with flex or grid, no px sizes; text wraps (max-width, never nowrap) and \
long text still fits; an @media (orientation: portrait) block re-flows it for 9:16 shorts. \
The same block lays it out in a part of a short's split up to 3:2 wide (1080x864 at most), so it \
must fit there too.
5. In and out: the page is transparent, with a card (var(--color-ground)). A graphic that fills \
the frame never eases in or out: the app sets data-entrance=\"cut\" on the root and the card \
shows whole from the first frame to the last. Only a graphic over the full-screen camera eases: \
the app sets data-entrance=\"ease\" and the card fades (or slides) in and out, so the first and \
last frames are see-through. So fade only when root.dataset.entrance === \"ease\". A graphic \
that covers only part of the frame (a lower third, a callout) puts data-overlay on the root; \
without it the app treats it as full screen and always cuts it. A graphic meant to hold to the \
end of its clip (an end card) puts data-holds-end on the root and, when it eases, fades in only.
6. No network: no CDN scripts, web fonts or http(s) URLs; images and fonts go beside index.html.
7. Type and surface: fonts as var(--type-font-title), var(--type-font-body), \
var(--type-font-data); sizes, corners, borders, shadows and gaps from --type-* and --surface-* \
(blank shows them), so one change to the style restyles it.
Then graphic_check, which renders it at 16:9, 9:16 and a split part, 3 s and 8 s, eased and cut, with long \
text, with each text variable changed and in light and dark, calm and snappy, and says what fails. Fix and check again until it passes; then ask \
the user to keep it and call library_save with a label, a one-line useWhen and lengthUs.";

fn graphic_templatize(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: GraphicOnlyArgs = params(args)?;
    let dir = graphic_folder(ctx, &args.graphic)?;
    let source = crate::graphics::read_source(&dir)?;
    let entry = dir.join(crate::graphics::ENTRY);
    let html = std::fs::read_to_string(&entry).map_err(|e| format!("{}: {e}", entry.display()))?;
    let declared = crate::graphics::parse_declarations(&html)?;
    let mut files = Vec::new();
    crate::graphics::render::list_files(&dir, &dir, &mut files)?;
    let texts: Vec<(String, String)> = files
        .iter()
        .filter(|(relative, _)| relative != crate::graphics::SOURCE_FILE)
        .filter_map(|(relative, path)| {
            Some((relative.clone(), std::fs::read_to_string(path).ok()?))
        })
        .collect();
    let mut lines = vec![
        format!(
            "Graphic {} \"{}\" in {}{}.",
            args.graphic,
            source.name,
            dir.display(),
            source
                .template
                .as_deref()
                .map(|t| format!(" (from template {t})"))
                .unwrap_or_default()
        ),
        format!(
            "Files: {}.",
            files
                .iter()
                .map(|(relative, _)| relative.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        format!(
            "Variables now: {}.",
            if declared.is_empty() {
                "none".to_string()
            } else {
                declared
                    .iter()
                    .map(|d| format!("{} ({})", d.id, d.kind))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        ),
    ];
    let seen: Vec<String> =
        crate::graphics::gate::static_checks(&html, &texts, &source.manifest.signature)
            .into_iter()
            .filter(|c| c.status != crate::graphics::gate::Status::Pass)
            .map(|c| format!("- {}: {}", c.label, c.reason))
            .collect();
    if !seen.is_empty() {
        lines.push("What the app sees already:".into());
        lines.extend(seen);
    }
    let ids: Vec<String> = declared.iter().map(|d| d.id.clone()).collect();
    if let Some(close) = crate::graphics::library::closest(
        &crate::graphics::library::dir(),
        &source.name,
        "",
        &ids,
        None,
    ) {
        lines.push(close_line(&close));
    }
    lines.push(String::new());
    lines.push(TEMPLATE_RULES.into());
    lines.push(String::new());
    lines.push("index.html:".into());
    lines.push(html);
    text(lines.join("\n"))
}

fn close_line(close: &crate::graphics::library::CloseMatch) -> String {
    match close.kind.as_str() {
        "template" => format!(
            "Close to the bundled template {} (\"{}\"): {}. Ask the user whether a library item \
             is worth it (library_save asNew: true) or the template does the job.",
            close.id, close.label, close.why
        ),
        _ => format!(
            "Close to library item {} \"{}\" (version {}): {}. Ask the user: update it as its \
             next version (library_save update: {}) or keep both (asNew: true).",
            close.id,
            close.label,
            close.version.unwrap_or(1),
            close.why,
            close.id
        ),
    }
}

/// The gate's answer as lines, and its contact sheet.
fn gate_outputs(
    report: &crate::graphics::gate::Report,
    mut lines: Vec<String>,
) -> Result<Vec<Output>, String> {
    lines.extend(report.lines());
    let mut out = Vec::new();
    if let Some(png) = report.sheet.as_ref().and_then(|s| std::fs::read(s).ok()) {
        out.push(Output::Png(png));
        lines.push(
            "The contact sheet: 16:9 with its text, then with long text; 9:16 the same.".into(),
        );
    }
    out.push(Output::Text(lines.join("\n")));
    Ok(out)
}

fn graphic_check(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: GraphicOnlyArgs = params(args)?;
    let open = opened(ctx)?;
    graphic_folder(ctx, &args.graphic)?;
    let report = commands::graphics::project_graphic_check_impl(
        ctx.state,
        open.handle,
        args.graphic.clone(),
        &mut |fraction, message| ctx.progress(fraction, message),
    )?;
    let head = vec![
        format!(
            "Gate for graphic {}: {} ({} s).",
            args.graphic,
            if report.passed { "passed" } else { "failed" },
            report.seconds
        ),
        if report.passed {
            "It can go to the library as a template: ask the user, then library_save.".into()
        } else {
            "Fix what failed (graphic_templatize has the rules) and check again.".into()
        },
    ];
    gate_outputs(&report, head)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySaveArgs {
    /// The graphic's id (from `graphics`).
    pub graphic: String,
    /// What the library shows, like "Quote card"; default the graphic's name.
    #[serde(default)]
    pub label: Option<String>,
    /// One line on when to use it, for agents picking from the library.
    pub use_when: String,
    /// Its short name for graphic_add (lowercase words joined with -); default from the label.
    #[serde(default)]
    pub name: Option<String>,
    /// What to find it by, like ["gta", "gaming", "myth"].
    #[serde(default)]
    pub tags: Vec<String>,
    /// How long it plays when used; default its clip's length here.
    #[serde(default)]
    pub length_us: Option<u64>,
    /// A library item (id or name) to replace as its next version.
    #[serde(default)]
    pub update: Option<String>,
    /// Save a new item although a close one exists.
    #[serde(default)]
    pub as_new: bool,
    /// Save it although it fails the gate, marked not general. Only at the user's word.
    #[serde(default)]
    pub as_is: bool,
}

fn library_save(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: LibrarySaveArgs = params(args)?;
    let open = opened(ctx)?;
    graphic_folder(ctx, &args.graphic)?;
    if args.use_when.trim().is_empty() {
        return Err("Give `useWhen`: one line on when to use it".into());
    }
    let outcome = commands::graphics::project_graphic_library_save_impl(
        ctx.state,
        open.handle,
        commands::graphics::LibrarySave {
            asset_id: args.graphic.clone(),
            label: args.label,
            name: args.name,
            tags: args.tags,
            use_when: Some(args.use_when),
            length_us: args.length_us,
            as_is: args.as_is,
            update: args.update,
            as_new: args.as_new,
        },
        &mut |fraction, message| ctx.progress(fraction, message),
    )?;
    let report = &outcome.check.report;
    let head = match (&outcome.saved, &outcome.close) {
        (Some(saved), _) => vec![
            format!(
                "Saved to the library as \"{}\" ({}, {}), version {}, {}.",
                saved.item.label,
                saved.item.name,
                saved.id,
                saved.item.version,
                if saved.item.general {
                    "a general template"
                } else {
                    "as is, not general"
                }
            ),
            format!(
                "Any project can use it: graphic_add with library: {}.",
                saved.item.name
            ),
        ],
        (None, Some(close)) => vec![format!("Not saved yet. {}", close_line(close))],
        (None, None) => vec![
            "Not saved: it fails the gate. Fix what failed and try again; only if the user \
             says so, save it as is (asIs: true), marked not general."
                .into(),
        ],
    };
    gate_outputs(report, head)
}

fn graphics_install(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    params::<NoArgs>(args)?;
    if crate::graphics::runtime::status().installed {
        return text("The graphics renderer is already installed.");
    }
    let status = commands::graphics::graphics_runtime_install_impl(&mut |p| {
        let fraction = p
            .bytes_total
            .map_or(0.0, |total| p.bytes_done as f64 / total.max(1) as f64);
        ctx.progress(fraction, &p.step)
    })?;
    text(format!(
        "Installed the graphics renderer (HyperFrames {}) in {}.",
        status.hyperframes, status.dir
    ))
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryRemoveArgs {
    /// The library item's id or name (from `graphics`).
    pub item: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryTagArgs {
    /// The library item's id or name.
    pub item: String,
    pub tags: Vec<String>,
}

fn library_tag(_ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: LibraryTagArgs = params(args)?;
    let item = commands::graphics::graphics_library_tag_impl(args.item, args.tags)?;
    text(format!(
        "{} is tagged {}.",
        item.item.name,
        if item.item.tags.is_empty() {
            "with nothing".into()
        } else {
            item.item.tags.join(", ")
        }
    ))
}

fn library_remove(_ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: LibraryRemoveArgs = params(args)?;
    let dir = crate::graphics::library::dir();
    let item = crate::graphics::library::list(&dir)
        .into_iter()
        .find(|i| i.id == args.item || i.item.name == args.item)
        .ok_or_else(|| format!("No library item {} (see graphics)", args.item))?;
    commands::graphics::graphics_library_remove_impl(item.id.clone())?;
    text(format!(
        "Removed {} ({}) from the library.",
        item.item.name, item.id
    ))
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WordFix {
    /// The word's id, from transcript_get.
    pub word: String,
    /// What was said.
    pub text: String,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptFixArgs {
    pub fixes: Vec<WordFix>,
    /// The sound bare words are from. Default: any in the edit.
    #[serde(default)]
    pub stream: Option<String>,
}

fn transcript_fix(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: TranscriptFixArgs = params(args)?;
    let open = opened(ctx)?;
    if args.fixes.is_empty() {
        return Err("Give `fixes`: `word` and `text` for each".into());
    }
    // Every word is found first: a wrong name changes nothing.
    let speech = speech(ctx, args.stream.as_deref())?;
    let mut by_sound: std::collections::BTreeMap<&str, Vec<(String, String)>> = Default::default();
    let mut lines = Vec::with_capacity(args.fixes.len());
    for fix in &args.fixes {
        let found = speech.find(&fix.word)?;
        let (word, sound) = (found.word(), found.voice);
        lines.push(format!(
            "{}: \"{}\" -> \"{}\"",
            speech.name(sound, &word.id),
            word.text,
            fix.text.trim()
        ));
        by_sound
            .entry(&sound.key)
            .or_default()
            .push((word.id.clone(), fix.text.clone()));
    }
    // Checked whole before anything is saved, as each transcript is a file of its own.
    for (key, fixes) in &by_sound {
        let mut trial = speech
            .voices
            .iter()
            .find(|v| v.key == *key)
            .ok_or(NOTHING_SAID)?
            .transcript
            .clone();
        for (word, text) in fixes {
            trial.set_word_text(word, text)?;
        }
    }
    // One load and one save for all of a recording's fixes.
    let mut asked = Vec::new();
    for (key, fixes) in &by_sound {
        asked.extend(crate::commands::transcript::transcript_set_words_text_impl(
            ctx.state,
            &open.handle,
            key,
            fixes,
        )?);
    }
    ctx.changed_project();
    let mut out = format!(
        "Fixed {}:\n{}",
        plural(lines.len(), "word"),
        lines.join("\n")
    );
    if let Some(line) = crate::names::noticed_line(&asked) {
        out.push_str(&format!("\n{line}"));
    }
    text(out)
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CaptionPick {
    /// The line's number, as listed.
    pub line: usize,
    /// The word as it reads in the line; left out clears the line's emphasis.
    #[serde(default)]
    pub word: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CaptionsArgs {
    /// Emphasis words to set; without these the lines are listed.
    #[serde(default)]
    pub emphasis: Vec<CaptionPick>,
    /// A new line starts at each `word` of `line`.
    #[serde(default)]
    pub split: Vec<CaptionPick>,
    /// These lines join the line before them.
    #[serde(default)]
    pub join: Vec<usize>,
    /// Hides `word` of `line` from the captions, or the whole line without `word`.
    #[serde(default)]
    pub hide: Vec<CaptionPick>,
    /// A short or clip (id or title): its caption lines.
    #[serde(default)]
    pub short: Option<String>,
    /// Pop words to add.
    #[serde(default)]
    pub pop: Vec<super::pop_words::PopAdd>,
    /// Pop word ids to remove.
    #[serde(default)]
    pub unpop: Vec<String>,
    /// List only the lines from here (seconds on the edited timeline).
    #[serde(default)]
    pub from_s: Option<f64>,
    /// ...to here.
    #[serde(default)]
    pub to_s: Option<f64>,
}

fn captions(ctx: &Ctx, args: Value) -> Result<Vec<Output>, String> {
    let args: CaptionsArgs = params(args)?;
    if !args.pop.is_empty() || !args.unpop.is_empty() {
        return text(super::pop_words::edit(ctx, &args.pop, &args.unpop)?);
    }
    let open = opened(ctx)?;
    let listing = args.emphasis.is_empty()
        && args.split.is_empty()
        && args.join.is_empty()
        && args.hide.is_empty();
    // A version's lines can be listed; they are changed on its clip.
    let picked = args
        .short
        .as_deref()
        .map(|s| match listing {
            true => super::clips::named_or_version(ctx, s),
            false => short_named(ctx, s),
        })
        .transpose()?;
    let short = picked.as_ref().map(|s| s.id.clone());
    let track = commands::transcript::project_caption_cues_impl(
        ctx.state,
        open.handle.clone(),
        short.clone(),
    )?;
    if track.track_id.is_none() {
        return Err("No captions yet: nothing is transcribed.".into());
    }
    if listing {
        let from = args.from_s.map(|s| (s.max(0.0) * 1e6) as u64).unwrap_or(0);
        let to = args
            .to_s
            .map(|s| (s.max(0.0) * 1e6) as u64)
            .unwrap_or(u64::MAX);
        let (settings, look) = with_reader(ctx.state, |reader| {
            let document = match &picked {
                Some(short) => crate::shorts::short_document(reader.document(), short, true)?,
                None => reader.document().clone(),
            };
            // As they export: the style dresses them (its caption style, a short's own).
            let mut captions = document.captions.clone();
            crate::style::dress_captions(
                &mut captions,
                &crate::style::of(&document),
                crate::style::is_portrait(&document),
            );
            Ok((captions, crate::captions::CaptionLook::of(&document)))
        })?;
        let mut lines = vec![format!(
            "{} caption lines ({}{}, {}; emphasis in {}, font {}).",
            track.cues.len(),
            if settings.enabled { "on" } else { "off" },
            if short.is_some() {
                " in this short"
            } else {
                ""
            },
            settings.style.label(),
            look.accent,
            look.face.label
        )];
        lines.extend(counts_line(&track.counts, settings.min_on_screen_ms));
        if settings.key_lines_only {
            let keys = track.cues.iter().filter(|c| c.key).count();
            let marked = track.cues.iter().filter(|c| c.emphasis.is_some()).count();
            lines.push(format!(
                "Key lines only: {} of {} show, {marked} with an emphasis word{}.",
                marked + keys,
                track.cues.len(),
                if keys > 0 {
                    format!(" and {keys} where a myth is said or answered (marked \"key\")")
                } else {
                    String::new()
                }
            ));
        }
        let mut without = 0;
        for (i, cue) in track.cues.iter().enumerate() {
            if cue.emphasis.is_none() {
                without += 1;
            }
            if cue.end_us <= from || cue.start_us >= to {
                continue;
            }
            let words: Vec<&str> = cue.text.split(' ').collect();
            let text = if words.len() == cue.word_ids.len() {
                cue.word_ids
                    .iter()
                    .zip(&words)
                    .map(|(id, w)| {
                        if cue.emphasis.as_ref() == Some(id) {
                            format!("*{w}*")
                        } else {
                            w.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            } else {
                cue.text.clone()
            };
            let covered = if cue.under_graphic {
                " (a full-frame graphic covers it there: not shown)"
            } else {
                ""
            };
            let key = if cue.key { " (key)" } else { "" };
            lines.push(format!("{i} {} {text}{key}{covered}", clock(cue.start_us)));
        }
        lines.push(format!("{without} without an emphasis word."));
        if short.is_none() {
            lines.extend(super::pop_words::listed(ctx)?);
        }
        return text(lines.join("\n"));
    }
    // Each pick names a line and one of its words as listed now: all are found before any
    // change renumbers the lines.
    let line = |n: usize| {
        track.cues.get(n).ok_or_else(|| {
            format!(
                "There is no line {n} (there are {}); list them again",
                track.cues.len()
            )
        })
    };
    let word_of = |pick: &CaptionPick| -> Result<Option<String>, String> {
        let cue = line(pick.line)?;
        let Some(word) = pick
            .word
            .as_deref()
            .map(str::trim)
            .filter(|w| !w.is_empty())
        else {
            return Ok(None);
        };
        let wanted = crate::transcript::vocabulary::letters(word);
        let index = cue
            .text
            .split(' ')
            .position(|w| crate::transcript::vocabulary::letters(w) == wanted)
            .filter(|i| *i < cue.word_ids.len())
            .ok_or_else(|| {
                format!(
                    "Line {} (\"{}\") has no word \"{word}\"",
                    pick.line, cue.text
                )
            })?;
        Ok(Some(cue.word_ids[index].clone()))
    };
    use crate::commands::transcript::CaptionEdit;
    let mut edits = Vec::new();
    // By recording: each has its own transcript, and their word ids repeat.
    type Words = std::collections::BTreeMap<String, Vec<String>>;
    let mut on = Words::new();
    let mut off = Words::new();
    for pick in &args.emphasis {
        match word_of(pick)? {
            None => off
                .entry(line(pick.line)?.track_id.clone())
                .or_default()
                .extend(line(pick.line)?.emphasis.clone()),
            Some(id) => on
                .entry(line(pick.line)?.track_id.clone())
                .or_default()
                .push(id),
        }
    }
    for (words, on) in [(off, false), (on, true)] {
        for (track, word_ids) in words {
            if !word_ids.is_empty() {
                edits.push((track, CaptionEdit::Emphasis { word_ids, on }));
            }
        }
    }
    for pick in &args.split {
        let word_id = word_of(pick)?.ok_or("`split` needs the word a new line starts at")?;
        edits.push((
            line(pick.line)?.track_id.clone(),
            CaptionEdit::Split { word_id },
        ));
    }
    for &n in &args.join {
        let word_id = line(n)?
            .word_ids
            .first()
            .cloned()
            .ok_or("That line is empty")?;
        edits.push((line(n)?.track_id.clone(), CaptionEdit::Merge { word_id }));
    }
    let mut hidden = Words::new();
    for pick in &args.hide {
        let hidden = hidden.entry(line(pick.line)?.track_id.clone()).or_default();
        match word_of(pick)? {
            Some(id) => hidden.push(id),
            None => hidden.extend(line(pick.line)?.word_ids.iter().cloned()),
        }
    }
    for (track, word_ids) in hidden {
        edits.push((
            track,
            CaptionEdit::Hide {
                word_ids,
                hidden: true,
            },
        ));
    }
    for (track_id, edit) in edits {
        commands::transcript::transcript_caption_edit_impl(
            ctx.state,
            open.handle.clone(),
            track_id,
            edit,
            short.clone(),
        )?;
    }
    ctx.changed_project();
    let now = commands::transcript::project_caption_cues_impl(ctx.state, open.handle, short)?;
    // What the marks did (from the track's by-hand counts before and after), and whether more
    // lines than that changed on screen as the ones around re-flowed to fit.
    let (was, is) = (track.counts, now.counts);
    // A join that takes back a hand split counts as a join, and the other way round.
    let done = crate::captions::CueCounts {
        split: is.split.saturating_sub(was.split) + was.joined.saturating_sub(is.joined),
        joined: is.joined.saturating_sub(was.joined) + was.split.saturating_sub(is.split),
        held: 0,
        hidden: is.hidden.saturating_sub(was.hidden),
    };
    let seen = commands::transcript::caption_changes(&track.cues, &now.cues);
    let reflowed = seen.split + seen.joined > done.split + done.joined;
    let mut said = edit_said(&args, done, (track.cues.len(), now.cues.len()));
    if reflowed {
        said.push_str(" Lines around them moved to fit.");
    }
    text(said)
}

/// The caption track's counts as a line of the list; `None` when nothing was split, joined
/// or hidden.
fn counts_line(counts: &crate::captions::CueCounts, min_on_screen_ms: u32) -> Option<String> {
    let mut said = Vec::new();
    if counts.split > 0 {
        said.push(format!("{} split", plural(counts.split as usize, "line")));
    }
    if counts.joined > 0 {
        said.push(format!(
            "{} joined",
            plural(counts.joined as usize, "break")
        ));
    }
    if counts.hidden > 0 {
        said.push(format!("{} hidden", plural(counts.hidden as usize, "word")));
    }
    let mut out = String::new();
    if !said.is_empty() {
        out = format!("By hand: {}.", said.join(", "));
    }
    if counts.held > 0 {
        out = format!(
            "{out}{}{} joined to the line before so it stays {} s on screen.",
            if out.is_empty() { "" } else { " " },
            plural(counts.held as usize, "short line"),
            min_on_screen_ms as f64 / 1000.0
        );
    }
    (!out.is_empty()).then_some(out)
}

/// The answer to a caption edit: what changed on screen (`done`, from the lines before and
/// after), and the splits or joins asked for that changed nothing.
fn edit_said(
    args: &CaptionsArgs,
    done: crate::captions::CueCounts,
    lines: (usize, usize),
) -> String {
    let mut said = Vec::new();
    if !args.emphasis.is_empty() {
        said.push(format!(
            "emphasis set on {}",
            plural(args.emphasis.len(), "line")
        ));
    }
    for (what, n) in [("split", done.split), ("joined", done.joined)] {
        if n > 0 {
            said.push(format!("{} {what}", plural(n as usize, "line")));
        }
    }
    if done.hidden > 0 {
        said.push(format!("{} hidden", plural(done.hidden as usize, "word")));
    }
    if said.is_empty() {
        said.push("nothing changed on screen".into());
    }
    let mut out = format!(
        "Captions: {}; {} now, {} before (list them again for the new numbers).",
        said.join(", "),
        plural(lines.1, "line"),
        lines.0
    );
    let missed = |asked: usize, done: u32| asked.saturating_sub(done as usize);
    let split = missed(args.split.len(), done.split);
    if split > 0 {
        out.push_str(&format!(
            " {} changed nothing: the word already starts a line.",
            plural(split, "split")
        ));
    }
    let join = missed(args.join.len(), done.joined);
    if join > 0 {
        out.push_str(&format!(
            " {} changed nothing: the line is the first, or another recording's.",
            plural(join, "join")
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tests_support::lesson;

    #[test]
    fn a_library_items_use_when_ends_as_a_sentence() {
        assert_eq!(sentence("A share got smaller "), "A share got smaller.");
        assert_eq!(sentence("For numbers."), "For numbers.");
        assert_eq!(sentence(""), "");
    }

    fn call(ctx: &Ctx, name: &str, args: Value) -> Result<String, String> {
        let tool = crate::mcp::tools::find(name).unwrap();
        (tool.run)(ctx, args).map(|outputs| {
            outputs
                .into_iter()
                .filter_map(|o| match o {
                    Output::Text(text) => Some(text),
                    Output::Png(_) | Output::Jpeg(_) => None,
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
    }

    /// MUS-2: music takes `short`, placed on its own timeline by time only.
    #[test]
    fn music_for_a_short_names_the_short_and_takes_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "test", false);
        let music = |extra: Value| {
            let mut args = json!({ "kind": "music", "op": "use", "name": "any" });
            args.as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            call(&ctx, "library", args).unwrap_err()
        };
        assert!(music(json!({ "short": "Nope" })).contains("No short"));
        let short = call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Hook", "fromUs": 0, "toUs": 3_500_000, "scenes": false }),
        );
        short.unwrap();
        let refused = music(json!({ "short": "Hook", "atWord": "w-1" }));
        assert!(refused.contains("`atUs`"), "{refused}");
    }

    /// GAP-029: a checkpoint call for a project that is no longer open (switched after the
    /// first check) saves nothing; for the open project it saves.
    #[test]
    fn a_checkpoint_for_another_project_is_refused_under_the_lock() {
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let mut ctx = Ctx::new(&host, "test", false);
        let count = || {
            host.state
                .opened_project
                .lock()
                .as_ref()
                .unwrap()
                .history()
                .steps()
                .checkpoints()
                .len()
        };
        let before = count();
        ctx.project = Some("a-project-closed-since".into());
        let args = json!({ "op": "save", "name": "clean cut" });
        let error = checkpoint(&ctx, args.clone()).unwrap_err();
        assert_eq!(error, crate::mcp::tools::OTHER_PROJECT_MESSAGE);
        assert_eq!(count(), before);
        ctx.project = None;
        checkpoint(&ctx, args).unwrap();
        assert_eq!(count(), before + 1);
    }

    fn length(ctx: &Ctx) -> u64 {
        opened(ctx).unwrap().duration
    }

    fn history(ctx: &Ctx) -> Vec<crate::proposals::BatchView> {
        with_reader(ctx.state, |reader| {
            Ok(crate::proposals::view(reader, &crate::proposals::load(reader.root())?).batches)
        })
        .unwrap()
    }

    /// The `stamp` a review page asks to save cuts with.
    fn review_stamp(page: &str) -> String {
        page.split("stamp: \"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap()
            .to_string()
    }

    #[test]
    fn a_graphic_file_changes_in_place_by_edits() {
        let edit = |old: &str, new: &str| TextEdit {
            old: old.into(),
            new: new.into(),
        };
        let page = "<h1>Old title</h1><p>Old title below</p>".to_string();
        let done = apply_edits(
            page.clone(),
            &[edit("<h1>Old", "<h1>New"), edit("below", "under")],
        );
        assert_eq!(done.unwrap(), "<h1>New title</h1><p>Old title under</p>");
        // Ambiguous or missing text changes nothing.
        let twice = apply_edits(page.clone(), &[edit("Old title", "x")]).unwrap_err();
        assert!(
            twice.contains("2 times") && twice.contains("nothing was written"),
            "{twice}"
        );
        assert!(apply_edits(page, &[edit("", "x")]).is_err());
        // Reading for edits stays inside the graphic's folder.
        let dir = tempfile::tempdir().unwrap();
        crate::graphics::write_file(dir.path(), "index.html", b"<p>hi</p>").unwrap();
        assert_eq!(
            crate::graphics::read_file(dir.path(), "index.html").unwrap(),
            "<p>hi</p>"
        );
        assert!(crate::graphics::read_file(dir.path(), "../outside.html").is_err());
    }

    #[test]
    fn transcribe_from_reads_a_file_of_timed_words() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let file = dir.path().join("words.srt");
        std::fs::write(
            &file,
            "1\n00:00:00,500 --> 00:00:01,000\nHello there\n\n2\n00:00:09,000 --> 00:00:09,500\nlate\n",
        )
        .unwrap();
        let from = file.to_string_lossy().into_owned();
        let line = call(&ctx, "transcribe", json!({"stream": key, "from": from})).unwrap();
        assert!(line.starts_with(&format!("Imported {key} from")), "{line}");
        assert!(
            line.contains("2 words") && line.contains("1 word starts after"),
            "{line}"
        );
        let root = with_reader(ctx.state, |reader| Ok(reader.root().to_path_buf())).unwrap();
        let saved = crate::transcript::store::load_transcript(&root, &key)
            .unwrap()
            .unwrap();
        assert_eq!(saved.provider, crate::transcript::ProviderKind::Imported);
        let texts: Vec<&str> = saved.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["Hello", "there"]);
        assert!(call(&ctx, "transcribe", json!({"from": "/no/such/file.json"})).is_err());
    }

    #[test]
    fn imported_greek_subtitles_are_greek_and_spell_the_scripts_names() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let root = with_reader(ctx.state, |reader| Ok(reader.root().to_path_buf())).unwrap();
        crate::script::save(&root, "Σήμερα ανοίγουμε το HyperFrames.").unwrap();
        let file = dir.path().join("words.srt");
        std::fs::write(
            &file,
            "1\n00:00:00,500 --> 00:00:02,000\nΣήμερα ανοίγουμε το hyperframes\n",
        )
        .unwrap();
        let from = file.to_string_lossy().into_owned();
        let line = call(&ctx, "transcribe", json!({"stream": key, "from": from})).unwrap();
        assert!(line.contains("Key terms respelled"), "{line}");
        let saved = crate::transcript::store::load_transcript(&root, &key)
            .unwrap()
            .unwrap();
        assert_eq!(saved.language.as_deref(), Some("el"));
        let texts: Vec<&str> = saved.words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, ["Σήμερα", "ανοίγουμε", "το", "HyperFrames"]);
    }

    #[test]
    fn candidate_review_shows_only_the_windows() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        // 120 words in the lesson's 4 s: "and like" at 59-60, a filler sound at 100.
        let root = with_reader(ctx.state, |reader| Ok(reader.root().to_path_buf())).unwrap();
        let mut transcript = crate::transcript::store::load_transcript(&root, &key)
            .unwrap()
            .unwrap();
        transcript.words = (0..120u64)
            .map(|i| crate::transcript::TranscriptWord {
                id: format!("w-{i}"),
                text: match i {
                    59 => "and".into(),
                    60 => "like".into(),
                    100 => "um".into(),
                    _ => format!("w{i}"),
                },
                kind: crate::transcript::WordKind::Word,
                source_start_us: i * 32_000,
                source_end_us: i * 32_000 + 30_000,
                confidence: None,
                speaker: None,
            })
            .collect();
        crate::transcript::store::save_transcript(&root, &transcript).unwrap();

        let page = call(&ctx, "fillers_review", json!({})).unwrap();
        assert!(
            page.contains("candidates only: page 0 of 1")
                && page.contains("1 possible filler and 0 possible retakes in 1 window")
                && page.contains("31 words to read instead of 120 for a full read (1 page with")
                && page.contains("26% of it")
                && page.contains("The rules already cut 1 filler sound")
                && page.contains("[60] \"like\" (filler?)\n[45]w45 ")
                && page.contains("[75]w75\n"),
            "{page}"
        );
        assert!(!page.contains("[44]") && !page.contains("[76]"), "{page}");
        assert!(call(&ctx, "fillers_review", json!({ "page": 1 }))
            .unwrap_err()
            .contains("There are 1 pages"));
        // Cuts are saved as from a full read.
        let saved = call(
            &ctx,
            "fillers_review",
            json!({ "cuts": [{ "type": "filler", "from": 60, "to": 60, "why": "filler" }],
                    "stamp": review_stamp(&page) }),
        )
        .unwrap();
        assert!(saved.starts_with("Saved 1 of 1 cuts"), "{saved}");
        let listed = call(&ctx, "fillers", json!({ "apply": false })).unwrap();
        assert!(
            listed.starts_with(&format!("Found 2 fillers and 0 retakes in {key}")),
            "{listed}"
        );
    }

    #[test]
    fn an_agent_run_is_undone_as_one_step_with_its_batches() {
        use crate::project::history::as_agent;
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let agent =
            |name: &str, args: Value| as_agent("claude-code", name, || call(&ctx, name, args));
        let start = length(&ctx);
        agent("fillers", json!({})).unwrap();
        agent(
            "settings",
            json!({ "area": "captions", "set": { "enabled": true } }),
        )
        .unwrap();
        assert!(length(&ctx) < start);

        let undone = agent("undo", json!({ "run": true })).unwrap();
        assert!(
            undone.starts_with("Undid claude-code's run: 2 changes"),
            "{undone}"
        );
        assert_eq!(length(&ctx), start);
        assert!(history(&ctx)
            .iter()
            .all(|b| b.status == crate::proposals::Status::Undone));
        // The run undo is itself a step, so Undo brings the run back.
        let back = call(&ctx, "undo", json!({})).unwrap();
        assert!(
            back.starts_with("Undid \"Undo claude-code's run (2 changes)\""),
            "{back}"
        );
        assert!(length(&ctx) < start);
        // A new workflow starts a new run: only what came after `preset` goes.
        agent("preset", json!({})).unwrap();
        agent(
            "settings",
            json!({ "area": "captions", "set": { "fontSizePct": 7 } }),
        )
        .unwrap();
        let undone = agent("undo", json!({ "run": true })).unwrap();
        assert!(
            undone.starts_with("Undid claude-code's run: 1 change"),
            "{undone}"
        );
        assert!(length(&ctx) < start);
        // Not another agent's run.
        let other = as_agent("codex", "undo", || {
            call(&ctx, "undo", json!({ "run": true }))
        });
        assert!(other.is_err());
    }

    #[test]
    fn each_agent_run_is_a_version_to_go_back_to() {
        use crate::project::history::as_agent;
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let agent =
            |name: &str, args: Value| as_agent("claude-code", name, || call(&ctx, name, args));
        let versions = |ctx: &Ctx| {
            let opened = ctx.state.opened_project.lock();
            opened.as_ref().unwrap().history().steps().versions()
        };
        assert!(
            agent("checkpoint", json!({ "op": "describe", "words": "x" }))
                .unwrap_err()
                .contains("changed nothing yet")
        );
        agent("fillers", json!({})).unwrap();
        let cut = length(&ctx);
        agent(
            "settings",
            json!({ "area": "captions", "set": { "enabled": true } }),
        )
        .unwrap();
        let said = agent(
            "checkpoint",
            json!({ "op": "describe", "words": "cut the\n ums", "model": "Opus" }),
        )
        .unwrap();
        assert!(said.starts_with("This run is V1"), "{said}");
        // Said later: what was said before stays.
        agent(
            "checkpoint",
            json!({ "op": "describe", "summary": "Fillers out" }),
        )
        .unwrap();
        // The next run, then back to the first: a version of its own, and nothing is lost.
        agent("preset", json!({})).unwrap();
        agent(
            "settings",
            json!({ "area": "captions", "set": { "enabled": false } }),
        )
        .unwrap();
        let back = agent("checkpoint", json!({ "op": "back", "version": 1 })).unwrap();
        assert!(
            back.starts_with("Went back to V1; the edit is now V3."),
            "{back}"
        );
        assert_eq!(length(&ctx), cut);
        let list = versions(&ctx);
        assert_eq!(list.iter().map(|v| v.number).collect::<Vec<_>>(), [3, 2, 1]);
        assert_eq!(list[0].back_to, Some(1));
        assert!(list[0].current && !list[1].current);
        assert_eq!(list[2].note.words.as_deref(), Some("cut the ums"));
        assert_eq!(list[2].note.model.as_deref(), Some("Opus"));
        assert_eq!(list[2].note.summary.as_deref(), Some("Fillers out"));
        assert_eq!(list[2].changes.len(), 2);
        assert!(agent("checkpoint", json!({ "op": "back", "version": 9 })).is_err());

        // Undone, the version waits on Redo; its number is not used again.
        agent("undo", json!({})).unwrap();
        assert!(versions(&ctx)[0].undone);
        agent("preset", json!({})).unwrap();
        agent(
            "settings",
            json!({ "area": "captions", "set": { "fontSizePct": 7 } }),
        )
        .unwrap();
        assert_eq!(versions(&ctx)[0].number, 4);

        // Opened again, the versions and what was said are still there.
        let before = versions(&ctx);
        let opened = ctx.state.opened_project.lock();
        let reader = opened.as_ref().unwrap();
        let (again, _) =
            crate::project::history::History::open(reader.root(), &reader.history().current);
        assert_eq!(again.versions(), before);
        drop(opened);
        // Nor is a dropped version's number used again: the log keeps the highest given.
        agent("undo", json!({})).unwrap();
        call(
            &ctx,
            "settings",
            json!({ "area": "captions", "set": { "fontSizePct": 8 } }),
        )
        .unwrap();
        assert!(versions(&ctx).iter().all(|v| v.number < 4));
        let opened = ctx.state.opened_project.lock();
        let reader = opened.as_ref().unwrap();
        for _ in 0..2 {
            crate::project::history::History::open(reader.root(), &reader.history().current);
            let log = std::fs::read_to_string(reader.root().join("history/log.jsonl")).unwrap();
            assert!(log.lines().next().unwrap().contains("\"lastVersion\":4"));
        }
    }

    #[test]
    fn the_app_saves_a_checkpoint_before_an_agent_run_and_the_agent_can_go_back_to_it() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let mut ctx = Ctx::new(&host, "claude-code", false);
        let mut through_the_server = |name: &str, args: Value| {
            let tool = crate::mcp::tools::find(name).unwrap();
            crate::mcp::tools::call(tool, &mut ctx, args).map(|outputs| {
                outputs
                    .into_iter()
                    .filter_map(|o| match o {
                        Output::Text(text) => Some(text),
                        Output::Png(_) | Output::Jpeg(_) => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            })
        };
        let start = through_the_server("status", json!({})).unwrap();
        assert!(!start.contains("Checkpoints:"), "{start}");
        through_the_server("fillers", json!({})).unwrap();
        through_the_server(
            "settings",
            json!({ "area": "captions", "set": { "enabled": true } }),
        )
        .unwrap();
        let listed = through_the_server("checkpoint", json!({ "op": "list" })).unwrap();
        // One for the run, not one per call.
        assert_eq!(listed.lines().count(), 1, "{listed}");
        assert!(
            listed.starts_with("c-1: \"Before claude-code's run\""),
            "{listed}"
        );

        let saved =
            through_the_server("checkpoint", json!({ "op": "save", "name": "Cleaned" })).unwrap();
        assert!(
            saved.starts_with("Saved checkpoint c-2 \"Cleaned\""),
            "{saved}"
        );
        let status = through_the_server("status", json!({})).unwrap();
        assert!(
            status.contains("Checkpoints: 2; newest named \"Cleaned\" (c-2"),
            "{status}"
        );

        let back =
            through_the_server("checkpoint", json!({ "op": "restore", "id": "c-1" })).unwrap();
        assert!(
            back.starts_with("Went back to checkpoint \"Before claude-code's run\"."),
            "{back}"
        );
        assert!(back.contains("Length 0:03"), "{back}");
        let captions = through_the_server("settings", json!({ "area": "captions" })).unwrap();
        assert!(captions.contains("\"enabled\":false"), "{captions}");
    }

    #[test]
    fn broll_goes_over_the_video_as_pictures_only_from_a_noted_moment() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", true);
        let screen = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../test/fixtures/screen.mp4")
            .canonicalize()
            .unwrap();
        let imported = call(
            &ctx,
            "media_import",
            json!({ "paths": [screen.display().to_string()] }),
        )
        .unwrap();
        let media = imported
            .split(" as ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .unwrap()
            .to_string();
        call(
            &ctx,
            "media_import",
            json!({ "notes": [{ "media": media, "description": "Settings",
                "moments": [{ "atS": 2.0, "text": "Dark mode toggle" }] }] }),
        )
        .unwrap();
        let (revision, length, mic_clips) = with_reader(ctx.state, |r| {
            let d = r.document();
            Ok((
                d.revision,
                d.duration_us(),
                d.sequence
                    .audio_tracks()
                    .map(|t| t.clips.len())
                    .sum::<usize>(),
            ))
        })
        .unwrap();
        let answer = call(
            &ctx,
            "propose_edit",
            json!({ "expectedRevision": revision, "reason": "Show the toggle",
                "broll": [{ "media": media, "select": "dark toggle", "lengthS": 1.5, "atS": 0.5 }] }),
        )
        .unwrap();
        assert!(answer.contains("ccepted"), "{answer}");
        let (placed, length_after, mic_after) = with_reader(ctx.state, |r| {
            let d = r.document();
            let placed: Vec<(u64, u64, u64, String)> = d
                .sequence
                .video_tracks()
                .flat_map(|t| t.clips.iter())
                .filter(|c| c.asset == media)
                .map(|c| (c.start_us, c.in_us, c.duration_us, c.stream.clone()))
                .collect();
            Ok((
                placed,
                d.duration_us(),
                d.sequence
                    .audio_tracks()
                    .map(|t| t.clips.len())
                    .sum::<usize>(),
            ))
        })
        .unwrap();
        assert_eq!(placed.len(), 1, "{placed:?}");
        assert_eq!(placed[0].0, 500_000);
        assert_eq!(placed[0].1, 2_000_000, "from the noted moment");
        assert_eq!(placed[0].2, 1_500_000);
        assert_eq!(length_after, length, "nothing moved");
        assert_eq!(mic_after, mic_clips, "no sound placed");
        let missing = call(
            &ctx,
            "propose_edit",
            json!({ "expectedRevision": revision + 1, "reason": "x",
                "broll": [{ "media": media, "select": "nothing like it", "atS": 0.0 }] }),
        );
        assert!(missing.unwrap_err().contains("No moment"));
    }

    #[test]
    fn a_recording_as_broll_shows_its_screen_and_not_its_camera() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", true);
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/fixtures");
        let voice = std::fs::read(fixtures.join("voice.wav")).unwrap();
        let recording =
            crate::smoke::recording_with(dir.path(), &fixtures.join("screen.mp4"), &voice, true);
        call(
            &ctx,
            "media_import",
            json!({ "paths": [recording.display().to_string()] }),
        )
        .unwrap();
        let (revision, media) = with_reader(ctx.state, |r| {
            let d = r.document();
            let recording = d.assets.iter().find(|a| a.is_recording()).unwrap();
            Ok((d.revision, recording.id.clone()))
        })
        .unwrap();
        let roles = |ctx: &Ctx| {
            with_reader(ctx.state, |r| {
                let d = r.document();
                let asset = d.asset(&media).unwrap();
                Ok(d.sequence
                    .video_tracks()
                    .flat_map(|t| t.clips.iter())
                    .filter(|c| c.asset == media)
                    .map(|c| {
                        asset
                            .streams
                            .iter()
                            .find(|s| s.id == c.stream)
                            .unwrap()
                            .role
                    })
                    .collect::<Vec<_>>())
            })
            .unwrap()
        };
        let place = |revision: u64, at: f64, camera: bool| {
            call(
                &ctx,
                "propose_edit",
                json!({ "expectedRevision": revision, "reason": "Show it again",
                    "broll": [{ "media": media, "fromS": 1.0, "lengthS": 1.0, "atS": at,
                        "camera": camera }] }),
            )
            .unwrap()
        };
        use crate::sequence::Role;
        place(revision, 0.5, false);
        assert_eq!(roles(&ctx), [Role::Screen], "the live camera stays in view");
        let revision = with_reader(ctx.state, |r| Ok(r.document().revision)).unwrap();
        place(revision, 2.0, true);
        let with_camera = roles(&ctx);
        assert_eq!(with_camera.len(), 3, "{with_camera:?}");
        assert!(with_camera.contains(&Role::Webcam));
    }

    #[test]
    fn takes_are_put_together_from_a_script_with_the_missing_line_listed() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", true);
        let clip =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/fixtures/clip.mp4");
        let paths: Vec<String> = ["take 2.mp4", "take 10.mp4"]
            .iter()
            .map(|name| {
                let to = dir.path().join(name);
                std::fs::copy(&clip, &to).unwrap();
                to.display().to_string()
            })
            .collect();
        call(&ctx, "media_import", json!({ "paths": paths })).unwrap();
        let root = with_reader(ctx.state, |reader| Ok(reader.root().to_path_buf())).unwrap();
        let lesson_transcript = crate::transcript::store::load_transcript(&root, &key)
            .unwrap()
            .unwrap();
        let (revision, length, ids) = with_reader(ctx.state, |r| {
            let d = r.document();
            let ids: Vec<(String, String, String)> = d
                .assets
                .iter()
                .filter(|a| a.name.starts_with("take"))
                .map(|a| {
                    let sound = a
                        .streams
                        .iter()
                        .find(|s| s.kind == StreamKind::Sound)
                        .unwrap();
                    (
                        a.name.clone(),
                        a.id.clone(),
                        format!("{}.{}", a.id, sound.id),
                    )
                })
                .collect();
            Ok((d.revision, d.duration_us(), ids))
        })
        .unwrap();
        assert_eq!(ids.len(), 2, "{ids:?}");
        for (name, _, stream) in &ids {
            let said = if name.starts_with("take 10") {
                "welcome everyone to the course"
            } else {
                "um now open the settings panel"
            };
            let mut transcript = lesson_transcript.clone();
            transcript.track_id = stream.clone();
            transcript.words = said
                .split(' ')
                .enumerate()
                .map(|(i, text)| crate::transcript::TranscriptWord {
                    id: format!("w-{i}"),
                    text: text.into(),
                    kind: crate::transcript::WordKind::Word,
                    source_start_us: i as u64 * 500_000,
                    source_end_us: i as u64 * 500_000 + 400_000,
                    confidence: None,
                    speaker: None,
                })
                .collect();
            crate::transcript::store::save_transcript(&root, &transcript).unwrap();
        }
        let id_of = |prefix: &str| {
            ids.iter()
                .find(|i| i.0.starts_with(prefix))
                .unwrap()
                .1
                .clone()
        };
        let answer = call(
            &ctx,
            "propose_edit",
            json!({ "expectedRevision": revision, "reason": "Put the takes together",
                "assemble": { "script": ["Welcome everyone to the course.",
                    "Open the settings panel.", "Then export it."] } }),
        )
        .unwrap();
        assert!(
            answer.contains("ccepted") && answer.contains("Missing: line 3"),
            "{answer}"
        );
        let placed = with_reader(ctx.state, |r| {
            let mut placed: Vec<(u64, u64, u64, String)> = r
                .document()
                .sequence
                .video_tracks()
                .flat_map(|t| t.clips.iter())
                .filter(|c| c.start_us >= length)
                .map(|c| (c.start_us, c.in_us, c.duration_us, c.asset.clone()))
                .collect();
            placed.sort();
            Ok(placed)
        })
        .unwrap();
        // Line 1 from take 10 (0-2.4 s with room), then line 2 from take 2 trimmed past "um now".
        assert_eq!(
            placed,
            vec![
                (length, 0, 2_550_000, id_of("take 10")),
                (length + 2_550_000, 900_000, 2_150_000, id_of("take 2")),
            ]
        );
        // Dogfood 19 Dec: a pass on the edit's words reads every take's.
        let takes: Vec<&str> = ids.iter().map(|i| i.2.as_str()).collect();
        for (tool, args) in [
            ("transcript_get", json!({})),
            ("fillers", json!({ "apply": false, "review": "in-house" })),
        ] {
            let answer = call(&ctx, tool, args).unwrap();
            assert!(takes.iter().all(|t| answer.contains(t)), "{tool}: {answer}");
        }
        let answer = call(&ctx, "transcript_get", json!({ "stream": takes[0] })).unwrap();
        assert!(!answer.contains(takes[1]), "{answer}");
    }

    #[test]
    fn stock_is_shown_proposed_and_downloaded_only_once_the_user_accepts() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        // Autopilot on: stock still waits for the user.
        let ctx = Ctx::new(&host, "claude-code", true);
        let clip =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../test/fixtures/clip.mp4");
        let fake = crate::stock::tests::Fake {
            file: std::fs::read(clip).unwrap(),
            ..Default::default()
        };
        let args: super::super::search::SearchArgs =
            serde_json::from_value(json!({ "stock": "harbour", "limit": 2 })).unwrap();
        let shown = super::super::search::stock_results(&fake, "harbour", &args, None).unwrap();
        assert!(
            matches!(&shown[0], Output::Text(t) if t.contains("1. pexels-video-11: Pexels, 12 s"))
        );
        assert!(matches!(shown.get(1), Some(Output::Jpeg(_))));

        let answer =
            match &propose_stock(&ctx, &fake, &["pexels-video-11".into()], None).unwrap()[0] {
                Output::Text(t) => t.clone(),
                _ => panic!("text first"),
            };
        assert!(answer.contains("waits for the user"), "{answer}");
        let root = with_reader(ctx.state, |r| Ok(r.root().to_path_buf())).unwrap();
        assert!(!root.join("media/stock").exists(), "nothing downloaded yet");
        let view = crate::commands::proposals::proposals_list_impl(
            ctx.state,
            opened(&ctx).unwrap().handle,
        )
        .unwrap();
        let batch = view
            .batches
            .iter()
            .find(|b| b.kind == "stock")
            .unwrap()
            .clone();
        assert!(batch.summary.iter().any(|l| l.contains("Pexels licence")));

        let handle = opened(&ctx).unwrap().handle;
        let items =
            crate::proposals::pending_stock(&crate::proposals::load(&root).unwrap(), &batch.id)
                .unwrap()
                .unwrap();
        let outcome =
            crate::commands::proposals::accept_stock(ctx.state, &handle, &batch.id, &items, &fake)
                .unwrap();
        let asset = outcome
            .project
            .unwrap()
            .assets
            .into_iter()
            .find(|a| a.name == "pexels-video-11.mp4")
            .expect("imported");
        let licence = asset.licence.unwrap();
        assert!(licence.kind.needs_no_credit());
        assert!(licence.source.unwrap().contains("Ana Lee"));
        let decided = outcome
            .proposals
            .batches
            .iter()
            .find(|b| b.id == batch.id)
            .unwrap();
        assert_eq!(decided.status, crate::proposals::Status::Accepted);
        assert!(decided.can_undo);
        assert!(decided
            .summary
            .iter()
            .any(|l| l.starts_with("Imported pexels-video-11.mp4 as ")));
    }

    #[test]
    fn footage_is_described_once_from_its_board_and_found_by_its_notes() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let _ = key;
        let ctx = Ctx::new(&host, "claude-code", false);
        let screen = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../test/fixtures/screen.mp4")
            .canonicalize()
            .unwrap();
        let imported = call(
            &ctx,
            "media_import",
            json!({ "paths": [screen.display().to_string()] }),
        )
        .unwrap();
        let media = imported
            .split(" as ")
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .unwrap()
            .to_string();
        let board = (crate::mcp::tools::find("source_search").unwrap().run)(
            &ctx,
            json!({ "media": media }),
        )
        .unwrap();
        let Output::Text(first) = &board[0] else {
            panic!("no text")
        };
        assert!(first.contains("has no notes yet"), "{first}");
        let Some(Output::Jpeg(jpeg)) = board.get(1) else {
            panic!("no board")
        };
        if let Ok(out) = std::env::var("FOOTAGE_BOARD_OUT") {
            std::fs::write(out, jpeg).unwrap();
        }

        let kept = call(
            &ctx,
            "media_import",
            json!({ "notes": [{ "media": media, "description": "A settings screen",
                "tags": ["preferences"], "moments": [{ "atS": 2.0, "text": "Dark mode toggle" }] }] }),
        )
        .unwrap();
        assert!(kept.contains("Kept notes on"), "{kept}");
        let found = call(&ctx, "source_search", json!({ "query": "dark toggle" })).unwrap();
        assert!(
            found.contains(&media) && found.contains("at 0:02.00: Dark mode toggle"),
            "{found}"
        );
        let again = (crate::mcp::tools::find("source_search").unwrap().run)(
            &ctx,
            json!({ "media": media }),
        )
        .unwrap();
        let Output::Text(again) = &again[0] else {
            panic!("no text")
        };
        assert!(again.contains("don't describe it again"), "{again}");
    }

    #[test]
    fn status_of_a_faceless_video_names_its_stage_and_no_camera_layout() {
        let dir = tempfile::tempdir().unwrap();
        let root =
            crate::faceless::create(dir.path(), "Status", crate::faceless::Format::Short, &[])
                .unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        commands::open_project_impl(&host.state, root.to_string_lossy().into()).unwrap();
        let ctx = Ctx::new(&host, "claude-code", false);
        let status = call(&ctx, "status", json!({})).unwrap();
        assert!(status.contains("Layout: none (no camera)"), "{status}");
        assert!(
            status.contains("Faceless short: no stage done; next: research"),
            "{status}"
        );
    }

    #[test]
    fn status_says_what_is_left_to_record_for_an_idea() {
        let dir = tempfile::tempdir().unwrap();
        let root = crate::project::folder::create_project_folder(dir.path(), "Idea", None).unwrap();
        let idea = crate::tracking::page::ProjectIdea {
            title: "ΜΠΗΚΑ ΚΡΥΦΑ ΣΤΗ ΦΥΛΑΚΗ".into(),
            profile: "gta6".into(),
            record: vec!["Drive to the prison".into(), "Climb the wall".into()],
            ..Default::default()
        };
        crate::files::save_json(&root.join(crate::tracking::page::IDEA_FILE), &idea).unwrap();
        crate::tracking::page::tick(&root, 0, true).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        commands::open_project_impl(&host.state, root.to_string_lossy().into()).unwrap();
        let ctx = Ctx::new(&host, "claude-code", false);
        let status = call(&ctx, "status", json!({})).unwrap();
        assert!(
            status.contains(
                "Made from the idea \"ΜΠΗΚΑ ΚΡΥΦΑ ΣΤΗ ΦΥΛΑΚΗ\": 1 of 2 recorded on the Record \
                 page; still to record: Climb the wall."
            ),
            "{status}"
        );
    }

    #[test]
    fn status_says_what_this_video_spent_and_lists_it_when_asked() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let status = call(&ctx, "status", json!({})).unwrap();
        assert!(!status.contains("Paid calls"), "{status}");
        let root = with_reader(ctx.state, |r| Ok(r.root().to_path_buf())).unwrap();
        crate::spend::record(&root, "Narration", "OpenRouter", Some(0.02), "4 scenes");
        crate::spend::record(&root, "Transcription", "ElevenLabs", None, "");
        let status = call(&ctx, "status", json!({})).unwrap();
        assert!(
            status.contains("Paid calls for this video: $0.020 spent, 1 call of unknown cost"),
            "{status}"
        );
        let listed = call(&ctx, "status", json!({ "spend": true })).unwrap();
        assert!(
            listed.contains("- Narration: $0.020 over 1 call"),
            "{listed}"
        );
        assert!(listed.contains("Not counted"), "{listed}");
    }

    #[test]
    fn fillers_are_cut_listed_in_the_panel_and_undone() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let status = call(&ctx, "status", json!({})).unwrap();
        assert!(
            status.contains(&format!("{key} (speech): transcribed, 7 of 7 words kept")),
            "{status}"
        );

        let dry = call(&ctx, "fillers", json!({ "apply": false })).unwrap();
        assert!(
            dry.starts_with(&format!("Found 1 filler and 0 retakes in {key}")),
            "{dry}"
        );
        assert!(dry.contains("\"um\""), "{dry}");
        // No review saved yet: the rules only, and how to review in-house.
        assert!(
            dry.contains("(the rules only)") && dry.contains("`fillers_review`"),
            "{dry}"
        );
        assert!(history(&ctx).is_empty(), "a dry run changes nothing");

        // The in-house review: read the page, save cuts against its stamp.
        let page = call(&ctx, "fillers_review", json!({ "review": "thorough" })).unwrap();
        assert!(
            page.contains("page 0 of 1") && page.contains("\"retake\""),
            "{page}"
        );
        let stamp = review_stamp(&page);
        assert!(
            page.contains("(7 kept words") && page.contains("Pages overlap"),
            "{page}"
        );
        // By default only the flags' windows, here all of it: "So" opens a sentence, and the
        // rules cut "um" already.
        let flagged = call(&ctx, "fillers_review", json!({})).unwrap();
        assert!(
            flagged.contains("candidates only: page 0 of 1")
                && flagged.contains("[3] \"So\" (filler?)")
                && flagged.contains("The rules already cut 1 filler sound")
                && flagged.contains("7 words to read instead of 7"),
            "{flagged}"
        );
        assert_eq!(review_stamp(&flagged), stamp);
        let last = 6;
        let saved = call(
            &ctx,
            "fillers_review",
            json!({ "cuts": [
                { "type": "filler", "from": last, "to": last, "why": "trailing" },
                { "type": "joke", "from": 0, "to": 0 },
            ], "stamp": stamp }),
        )
        .unwrap();
        assert!(
            saved.starts_with("Saved 1 of 2 cuts as the in-house review"),
            "{saved}"
        );
        assert!(call(
            &ctx,
            "fillers_review",
            json!({ "cuts": [], "stamp": "nope" })
        )
        .unwrap_err()
        .contains("read the pages again"));
        let reviewed = call(&ctx, "fillers", json!({ "apply": false })).unwrap();
        assert!(
            reviewed.contains("from the in-house review") && !reviewed.contains("`fillers_review`"),
            "{reviewed}"
        );
        assert!(history(&ctx).is_empty(), "saving a review cuts nothing");

        let before = length(&ctx);
        let done = call(&ctx, "fillers", json!({})).unwrap();
        // The dry run listed them: the cut gives the count and the time, not the list again.
        assert!(
            done.starts_with("Found 2 fillers") && done.contains("They cut "),
            "{done}"
        );
        assert!(
            !done.contains("For example") && !done.contains("not in the list"),
            "{done}"
        );
        assert!(
            done.contains("Cut them all.") && done.contains("Length 0:04.00 →"),
            "{done}"
        );
        assert!(length(&ctx) < before);
        assert!(ctx.project_was_changed() && ctx.proposals_were_changed());
        let listed = history(&ctx);
        assert_eq!(listed[0].kind, "action");
        assert_eq!(listed[0].action.as_deref(), Some("fillers"));
        assert_eq!(listed[0].agent, "claude-code");
        assert!(listed[0].can_undo);

        let undone = call(&ctx, "undo", json!({})).unwrap();
        assert!(undone.starts_with("Undid \"Cut "), "{undone}");
        assert_eq!(length(&ctx), before);
    }

    #[test]
    fn a_cut_names_what_no_dry_run_listed() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let stamp =
            review_stamp(&call(&ctx, "fillers_review", json!({ "review": "thorough" })).unwrap());
        // A dry run of another kind lists nothing of this one, and an empty list is no list.
        call(
            &ctx,
            "fillers",
            json!({ "apply": false, "kinds": ["retake"] }),
        )
        .unwrap();
        let first = call(&ctx, "fillers", json!({})).unwrap();
        assert!(
            first.contains("For example: 0:00.32 \"um\""),
            "no list before: {first}"
        );
        call(&ctx, "undo", json!({})).unwrap();

        call(&ctx, "fillers", json!({ "apply": false })).unwrap();
        // Found after the dry run: only that one is named.
        call(
            &ctx,
            "fillers_review",
            json!({ "cuts": [{ "type": "filler", "from": 6, "to": 6 }], "stamp": stamp }),
        )
        .unwrap();
        let more = call(&ctx, "fillers", json!({})).unwrap();
        assert!(
            more.contains("1 not in the list before: ") && more.contains("\"now.\""),
            "{more}"
        );
        assert!(!more.contains("\"um\""), "{more}");
        call(&ctx, "undo", json!({})).unwrap();

        // Another agent, or a new edit, has read no list.
        call(&ctx, "fillers", json!({ "apply": false })).unwrap();
        let other = Ctx::new(&host, "codex", false);
        let theirs = call(&other, "fillers", json!({})).unwrap();
        assert!(theirs.contains("For example"), "{theirs}");
        call(&ctx, "undo", json!({})).unwrap();
        call(&ctx, "fillers", json!({ "apply": false })).unwrap();
        call(&ctx, "preset", json!({ "name": "tutorial" })).unwrap();
        let fresh = call(&ctx, "fillers", json!({})).unwrap();
        assert!(fresh.contains("For example"), "{fresh}");
    }

    #[test]
    fn sentences_said_twice_are_listed_once_then_only_where_they_moved() {
        let heard = |shift: u64, um: bool| -> Vec<crate::script::Heard> {
            [
                "Let's", "um", "hear", "the", "engine", "sound.", "Let's", "hear", "the", "engine",
                "outside.",
            ]
            .iter()
            .enumerate()
            .filter(|(_, w)| um || **w != "um")
            .map(|(i, w)| crate::script::Heard {
                id: format!("w-{i}"),
                text: w.to_string(),
                start_us: shift + i as u64 * 200_000,
                end_us: shift + i as u64 * 200_000 + 150_000,
            })
            .collect()
        };
        let mut known = Vec::new();
        let first = said_twice(&heard(5_000_000, true), &mut known).unwrap();
        assert!(first.contains("1 neighbouring pair") && first.contains("\n1. 0:05.00"));
        // After a cut before it and in it: its number and its new times, no text.
        let then = said_twice(&heard(3_000_000, false), &mut known).unwrap();
        assert_eq!(
            then,
            "Still in the edit of the pairs listed before, at their times now: \
             1 [3000000-4150000] / [4200000-5150000]."
        );
        assert_eq!(known.len(), 1);
        // A pair no list had is whole, with the next number.
        let mut others = vec![[vec!["w-90 x".to_string()], vec!["w-91 y".to_string()]]];
        let new = said_twice(&heard(0, true), &mut others).unwrap();
        assert!(new.contains("\n2. 0:00.00"), "{new}");
        assert!(said_twice(&[], &mut others).is_none());
    }

    #[test]
    fn a_saved_review_that_found_nothing_is_not_asked_for_again() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let page = call(&ctx, "fillers_review", json!({ "review": "thorough" })).unwrap();
        let stamp = review_stamp(&page);
        call(
            &ctx,
            "fillers_review",
            json!({ "cuts": [], "stamp": stamp }),
        )
        .unwrap();
        let dry = call(&ctx, "fillers", json!({ "apply": false })).unwrap();
        assert!(
            dry.starts_with(&format!("Found 1 filler and 0 retakes in {key}"))
                && dry.contains("the in-house review, saved, found nothing more")
                && !dry.contains("`fillers_review`"),
            "{dry}"
        );
    }

    #[test]
    fn an_agent_places_lists_changes_and_removes_its_own_zooms() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        // A picture as the screen, set with `roles` on import.
        let png = dir.path().join("screen.png");
        image::RgbaImage::from_pixel(64, 36, image::Rgba([40, 80, 120, 255]))
            .save(&png)
            .unwrap();
        let imported = call(
            &ctx,
            "media_import",
            json!({ "paths": [png.to_string_lossy()] }),
        )
        .unwrap();
        let media = imported
            .split_whitespace()
            .skip_while(|w| *w != "as")
            .nth(1)
            .unwrap()
            .to_string();
        let roles = call(
            &ctx,
            "media_import",
            json!({ "roles": [{ "media": media, "stream": "picture", "role": "screen" }] }),
        )
        .unwrap();
        assert!(roles.contains("Set the role of 1 stream"), "{roles}");
        let open = opened(&ctx).unwrap();
        commands::project_sequence_edit_impl(
            ctx.state,
            open.handle,
            open.revision,
            serde_json::from_value(json!({ "kind": "placeAsset", "assetId": media, "atUs": 0 }))
                .unwrap(),
            None,
        )
        .unwrap();

        let made = call(
            &ctx,
            "zooms",
            json!({ "op": "create", "startUs": 500_000, "endUs": 2_000_000, "scale": 1.8,
                    "centerX": 0.25, "centerY": 0.75 }),
        )
        .unwrap();
        assert!(made.starts_with("Added a 1.8x zoom"), "{made}");
        let listed = call(&ctx, "zooms", json!({ "op": "list" })).unwrap();
        assert!(listed.contains("1.8x at (0.25, 0.75), manual"), "{listed}");
        let id = listed
            .lines()
            .nth(1)
            .unwrap()
            .split(':')
            .next()
            .unwrap()
            .to_string();
        call(
            &ctx,
            "zooms",
            json!({ "op": "update", "id": id, "scale": 2.0, "fixed": true }),
        )
        .unwrap();
        let listed = call(&ctx, "zooms", json!({ "op": "list" })).unwrap();
        assert!(
            listed.contains("2.0x") && listed.contains("fixed"),
            "{listed}"
        );
        assert!(call(
            &ctx,
            "zooms",
            json!({ "op": "update", "id": id, "startUs": 0 })
        )
        .unwrap_err()
        .contains("remove"));
        assert!(call(
            &ctx,
            "zooms",
            json!({ "op": "create", "startUs": 0, "endUs": 9, "centerX": 2 })
        )
        .unwrap_err()
        .contains("0 to 1"));
        let removed = call(&ctx, "zooms", json!({ "op": "remove", "ids": [id] })).unwrap();
        assert!(removed.starts_with("Removed 1 zoom"), "{removed}");
        assert_eq!(
            call(&ctx, "zooms", json!({ "op": "list" })).unwrap(),
            "No zooms in the edit."
        );
        // Each change was one undo step.
        let undone = call(&ctx, "undo", json!({})).unwrap();
        assert!(undone.starts_with("Undid \"Zooms\"."), "{undone}");
        assert!(call(&ctx, "zooms", json!({ "op": "list" }))
            .unwrap()
            .contains("2.0x"));
    }

    /// A zoom over a cut is listed and measured where it plays in the edit: 22-37 s of the
    /// recording with two pauses cut out plays 12.8-21.8 s, 9 s on screen, not 15.
    #[test]
    fn zooms_across_cuts_are_listed_and_measured_on_the_edit() {
        use crate::zoom::{EditedRange, ZoomOrigin, ZoomSuggestion};
        let ranges = vec![
            EditedRange {
                start_us: 12_800_000,
                end_us: 15_900_000,
            },
            EditedRange {
                start_us: 15_900_000,
                end_us: 19_400_000,
            },
            EditedRange {
                start_us: 19_400_000,
                end_us: 21_800_000,
            },
        ];
        assert_eq!(zoom_span(&ranges), Some((12_800_000, 21_800_000)));
        assert_eq!(zoom_span(&[]), None);
        let suggestion = |edited_ranges: Vec<EditedRange>| ZoomSuggestion {
            id: "z".into(),
            source_start_us: 22_200_000,
            source_end_us: 37_200_000,
            center_x: 0.3,
            center_y: 0.4,
            scale: 1.6,
            transition_us: 1,
            origin: ZoomOrigin::Cluster,
            contributing_event_seqs: Vec::new(),
            edited_ranges,
            media: None,
            path: Vec::new(),
            score: 0.0,
            kept: Vec::new(),
            curve: Default::default(),
        };
        assert_eq!(
            describe_zooms(&[suggestion(ranges)]),
            "1 zoom, 9.0 s on average (9.0 to 9.0 s), 1.6x in"
        );
        // Nothing cut: the recording's own length.
        assert_eq!(
            describe_zooms(&[suggestion(Vec::new())]),
            "1 zoom, 15.0 s on average (15.0 to 15.0 s), 1.6x in"
        );
    }

    /// 24 Dec: a clip counts its own myths, and its graphics change without the video's.
    #[test]
    fn a_clips_graphics_change_in_the_clip_only() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let myth = |n: u32, at: u64| {
            json!({ "template": "myth-verdict", "atUs": at, "lengthUs": 1_000_000,
                    "variables": { "label": format!("Myth #{n}") } })
        };
        call(
            &ctx,
            "graphic_add",
            json!({ "items": [myth(6, 200_000), myth(2, 2_200_000)] }),
        )
        .unwrap();
        // The label each graphic of a timeline shows, as they play.
        let labels = |title: Option<&str>| -> Vec<(String, String)> {
            with_reader(ctx.state, |r| {
                let document = r.document();
                let sequence = match title {
                    Some(title) => {
                        let clip = document.shorts.iter().find(|s| s.title == title).unwrap();
                        &clip.edit.as_ref().unwrap().sequence
                    }
                    None => &document.sequence,
                };
                let mut clips: Vec<_> = sequence
                    .clips()
                    .filter(|(_, c)| document.asset(&c.asset).is_some_and(|a| a.is_graphic()))
                    .map(|(_, c)| (c.start_us, c.asset.clone()))
                    .collect();
                clips.sort();
                Ok(clips
                    .into_iter()
                    .map(|(_, id)| {
                        let dir = crate::graphics::folder(r.root(), &id);
                        let source = crate::graphics::read_source(&dir).unwrap();
                        (id, source.variables["label"].as_str().unwrap().to_string())
                    })
                    .collect())
            })
            .unwrap()
        };
        let revision = opened(&ctx).unwrap().revision;
        let made = call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Two myths", "scenes": false, "pieces": [
                { "fromUs": 2_000_000, "toUs": 4_000_000 },
                { "fromUs": 0, "toUs": 1_500_000 },
            ] }),
        )
        .unwrap();
        assert!(made.contains("the video keeps its own numbers"), "{made}");
        let now = opened(&ctx).unwrap().revision;
        assert!(
            now > revision && made.contains(&format!("Revision {now};")),
            "{made}"
        );
        let names = |labels: &[(String, String)]| -> Vec<String> {
            labels.iter().map(|l| l.1.clone()).collect()
        };
        let own = labels(Some("Two myths"));
        assert_eq!(names(&own), ["Myth #1", "Myth #2"]);
        let video = labels(None);
        assert_eq!(names(&video), ["Myth #6", "Myth #2"]);

        // Its words, and taking one out, for the clip only.
        let changed = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": own[0].0, "short": "Two myths", "variables": { "label": "First" } }),
        )
        .unwrap();
        assert!(changed.contains("the video keeps its own"), "{changed}");
        let own = labels(Some("Two myths"));
        assert_eq!(names(&own), ["First", "Myth #2"]);
        call(
            &ctx,
            "graphic_set",
            json!({ "graphic": own[1].0, "short": "Two myths", "remove": true }),
        )
        .unwrap();
        assert_eq!(names(&labels(Some("Two myths"))), ["First"]);
        assert_eq!(labels(None), video);
        let again = call(
            &ctx,
            "clips",
            json!({ "op": "number", "clip": "Two myths" }),
        )
        .unwrap();
        assert!(again.contains("already count"), "{again}");
    }

    /// GAM-1: gameplay clips by time, framed by hand, two stacked, and a
    /// ranking card on a clip's own timeline.
    #[test]
    fn gameplay_clips_take_time_framing_stacks_and_cards() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        // The game: a picture as the screen, under the 4 s voice.
        let png = dir.path().join("game.png");
        image::RgbaImage::from_pixel(64, 36, image::Rgba([40, 80, 120, 255]))
            .save(&png)
            .unwrap();
        let imported = call(
            &ctx,
            "media_import",
            json!({ "paths": [png.to_string_lossy()] }),
        )
        .unwrap();
        let media = imported
            .split_whitespace()
            .skip_while(|w| *w != "as")
            .nth(1)
            .unwrap()
            .to_string();
        call(
            &ctx,
            "media_import",
            json!({ "roles": [{ "media": media, "stream": "picture", "role": "screen" }] }),
        )
        .unwrap();
        let open = opened(&ctx).unwrap();
        commands::project_sequence_edit_impl(
            ctx.state,
            open.handle,
            open.revision,
            serde_json::from_value(json!({ "kind": "placeAsset", "assetId": media, "atUs": 0 }))
                .unwrap(),
            None,
        )
        .unwrap();
        let clip_of = |title: &str| {
            with_reader(ctx.state, |r| {
                Ok(r.document()
                    .shorts
                    .iter()
                    .find(|s| s.title == title)
                    .cloned()
                    .unwrap())
            })
            .unwrap()
        };

        let made = call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Stunts", "scenes": false, "pieces": [
                { "fromUs": 0, "toUs": 1_500_000 },
                { "fromUs": 2_000_000, "toUs": 4_000_000 },
            ] }),
        )
        .unwrap();
        assert!(made.contains("from 2 pieces"), "{made}");
        assert!(call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "x", "fromUs": 3_000_000, "toUs": 1_000_000 })
        )
        .unwrap_err()
        .contains("after `fromUs`"));

        let framed = call(
            &ctx,
            "clips",
            json!({ "op": "frame", "clip": "Stunts", "piece": 2, "focusX": 0.3, "focusY": 0.6, "zoom": 1.5 }),
        )
        .unwrap();
        assert!(
            framed.contains("piece 2 centres on 0.30, 0.60 at 1.50x"),
            "{framed}"
        );
        let stunts = clip_of("Stunts");
        assert!(!stunts.layout.screen_clips.is_empty());
        assert!(stunts.layout.screen_clips.values().all(|f| f.zoom == 1.5));
        // Framed closer: the screen shows a smaller part of the picture there.
        let screen_uv = |at: u64| {
            let (scene, _, _) = super::super::frames::with_evaluator(
                ctx.state,
                Some("Stunts"),
                at,
                360,
                |e, at| e.scene_at(at),
            )
            .unwrap();
            let layer = scene
                .layers
                .iter()
                .find(|l| l.role == crate::render::LayerRole::Screen)
                .unwrap()
                .clone();
            (layer.uv_w, layer.uv_h)
        };
        let (loose, close) = (screen_uv(500_000), screen_uv(2_500_000));
        assert!(
            (close.1 - loose.1 / 1.5).abs() < 0.02,
            "{loose:?} {close:?}"
        );
        assert!(call(
            &ctx,
            "clips",
            json!({ "op": "frame", "clip": "Stunts", "zoom": 5.0 })
        )
        .is_err());

        let listed = call(&ctx, "clips", json!({})).unwrap();
        assert!(listed.contains(", framed by hand "), "{listed}");
        let unframed = call(&ctx, "clips", json!({ "op": "frame", "clip": "Stunts" })).unwrap();
        assert!(unframed.contains("own framing again"), "{unframed}");
        assert!(clip_of("Stunts").layout.screen_clips.is_empty());

        let stacked = call(
            &ctx,
            "clips",
            json!({ "op": "stack", "title": "Both", "pieces": [
                { "fromUs": 0, "toUs": 3_500_000 },
                { "fromUs": 500_000, "toUs": 4_000_000 },
            ], "alignUs": [600_000, 1_000_000] }),
        )
        .unwrap();
        // 0.5 s before the moments (all the bottom one has), 2.9 s after (the top one's).
        assert!(stacked.contains(", 3.4 s:"), "{stacked}");
        let both = clip_of("Both");
        let fits: Vec<crate::sequence::Fit> = both
            .edit
            .as_ref()
            .unwrap()
            .sequence
            .clips()
            .map(|(_, c)| c.fit)
            .collect();
        assert!(fits.contains(&crate::sequence::Fit::Top));
        assert!(fits.contains(&crate::sequence::Fit::Bottom));
        let listed = call(&ctx, "clips", json!({})).unwrap();
        let line = listed.lines().find(|l| l.contains("\"Both\"")).unwrap();
        // A still has no place in the video to name.
        assert!(line.ends_with(", stacked"), "{listed}");
        call(
            &ctx,
            "frame_render",
            json!({ "short": "Both", "atUs": 1_000_000 }),
        )
        .unwrap();
        // One picture fills each half of the 9:16 frame.
        let (scene, _, _) = super::super::frames::with_evaluator(
            ctx.state,
            Some("Both"),
            1_000_000,
            360,
            |e, at| e.scene_at(at),
        )
        .unwrap();
        let halves: Vec<(u32, u32, u32, u32)> = scene
            .layers
            .iter()
            .filter(|l| l.role == crate::render::LayerRole::Overlay)
            .map(|l| (l.x, l.y, l.width, l.height))
            .collect();
        let (w, h) = (scene.width, scene.height);
        assert_eq!(
            halves,
            [(0, 0, w, h / 2), (0, h / 2, w, h - h / 2)],
            "{w}x{h}"
        );
        assert!(call(
            &ctx,
            "clips",
            json!({ "op": "stack", "title": "One", "fromUs": 0, "toUs": 4_000_000 })
        )
        .unwrap_err()
        .contains("two `pieces`"));

        // The Clips tab's controls do the same through their commands.
        let id_of = |title: &str| clip_of(title).id;
        let open = opened(&ctx).unwrap();
        let framed = commands::project_clip_frame_impl(
            ctx.state,
            open.handle.clone(),
            open.revision,
            id_of("Stunts"),
            None,
            Some(crate::shorts::ScreenFraming {
                focus_x: 0.2,
                focus_y: 0.8,
                zoom: 2.0,
            }),
        )
        .unwrap();
        assert!(clip_of("Stunts")
            .layout
            .screen_clips
            .values()
            .all(|f| f.zoom == 2.0 && f.focus_x == 0.2));
        let whole = |title: &str, at: u64| commands::StackPart {
            clip: id_of(title),
            piece: None,
            align_us: at,
        };
        let stacked = commands::project_clip_stack_impl(
            ctx.state,
            open.handle.clone(),
            framed.revision,
            "Twice".into(),
            whole("Both", 0),
            whole("Both", 0),
        );
        // "Both" is one stretch of the video: stacked on itself it plays twice, in step.
        let stacked = stacked.unwrap();
        assert!(clip_of("Twice").edit.is_some());
        let pieces = |n| commands::StackPart {
            clip: id_of("Stunts"),
            piece: Some(n),
            align_us: 0,
        };
        assert!(commands::project_clip_stack_impl(
            ctx.state,
            open.handle.clone(),
            stacked.revision,
            "Short".into(),
            pieces(1),
            pieces(2),
        )
        .unwrap_err()
        .contains("less than 3 s"));
        assert!(commands::project_clip_stack_impl(
            ctx.state,
            open.handle,
            stacked.revision,
            "Gathered".into(),
            whole("Stunts", 0),
            whole("Both", 0),
        )
        .unwrap_err()
        .contains("pick one"));

        let card = call(
            &ctx,
            "graphic_add",
            json!({ "short": "Stunts", "template": "rank", "atUs": 0,
                    "variables": { "rank": 5, "total": 5, "title": "First try" } }),
        )
        .unwrap();
        assert!(card.contains("Clip \"Stunts\""), "{card}");
        // Its id, for graphic_set and graphic_render.
        let card_id = with_reader(ctx.state, |r| {
            Ok(r.document()
                .assets
                .iter()
                .find(|a| a.is_graphic())
                .unwrap()
                .id
                .clone())
        })
        .unwrap();
        assert!(card.contains(&format!("graphic {card_id} \"")), "{card}");
        let graphic = |sequence: &crate::sequence::Sequence| {
            with_reader(ctx.state, |r| {
                let document = r.document();
                Ok(sequence
                    .clips()
                    .any(|(_, c)| document.asset(&c.asset).is_some_and(|a| a.is_graphic())))
            })
            .unwrap()
        };
        assert!(graphic(&clip_of("Stunts").edit.unwrap().sequence));
        let video = with_reader(ctx.state, |r| Ok(r.document().sequence.clone())).unwrap();
        assert!(!graphic(&video), "the card stays out of the video");
    }

    #[test]
    fn an_agent_fixes_words_writes_chapters_and_edits_shorts() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);

        let fixed = call(
            &ctx,
            "transcript_fix",
            json!({ "fixes": [{ "word": "w-0", "text": "Hullo" }] }),
        )
        .unwrap();
        assert!(fixed.contains("w-0: \"Hello\" -> \"Hullo\""), "{fixed}");
        let words = call(&ctx, "transcript_get", json!({})).unwrap();
        assert!(
            words.contains("Hullo") && !words.contains("Hello"),
            "{words}"
        );
        assert!(call(
            &ctx,
            "transcript_fix",
            json!({ "fixes": [{ "word": "w-99", "text": "x" }] })
        )
        .unwrap_err()
        .contains("No word w-99"));

        let set = call(
            &ctx,
            "chapters",
            json!({ "set": [
                { "title": "Hello", "atWord": "w-0" },
                { "title": "Next step", "atUs": 1_600_000 },
            ] }),
        )
        .unwrap();
        assert!(set.starts_with("Set 2 chapters:"), "{set}");
        assert!(
            set.contains("0:00.00 Hello") && set.contains("0:01.60 Next step"),
            "{set}"
        );
        assert_eq!(history(&ctx)[0].action.as_deref(), Some("chapters"));
        assert!(call(&ctx, "chapters", json!({ "set": [{ "title": "x" }] }))
            .unwrap_err()
            .contains("give one of"));

        call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Whole", "fromWord": "w-0", "toWord": "w-6", "scenes": false }),
        )
        .unwrap();
        let listed = call(&ctx, "clips", json!({})).unwrap();
        assert!(
            listed.starts_with("1 clip:") && listed.contains("\"Whole\""),
            "{listed}"
        );
        // Lively moments read the speech and change nothing (too few lines here to compare).
        let lively = call(&ctx, "clips", json!({ "op": "lively" })).unwrap();
        assert!(
            lively.starts_with("No line stands out") || lively.contains("moment"),
            "{lively}"
        );
        // A hook opens the clip on its loudest words, gathered in front of the whole stretch.
        let hooked = call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Hooked", "fromWord": "w-0", "toWord": "w-6", "hook": true, "scenes": false }),
        )
        .unwrap();
        assert!(
            hooked.contains(" pieces, ") && hooked.contains("opens on its loudest")
                || hooked.contains("No hook"),
            "{hooked}"
        );
        call(&ctx, "clips", json!({ "op": "remove", "clip": "Hooked" })).unwrap();
        // Exports pick by kind: "clips" is every clip, "shorts" every short (none here).
        assert_eq!(chosen_shorts(&ctx, "clips").unwrap().len(), 1);
        assert_eq!(chosen_shorts(&ctx, "all").unwrap().len(), 1);
        assert!(chosen_shorts(&ctx, "shorts").is_err());
        // Shorts are the ones made from a take: listing them changes nothing and finds none.
        let revision = with_reader(ctx.state, |r| Ok(r.document().revision)).unwrap();
        let shorts = call(&ctx, "shorts", json!({})).unwrap();
        assert!(shorts.starts_with("No shorts made from a take"), "{shorts}");
        assert_eq!(
            with_reader(ctx.state, |r| Ok(r.document().revision)).unwrap(),
            revision
        );
        let wrong = call(&ctx, "shorts", json!({ "op": "remove", "short": "Whole" })).unwrap_err();
        assert!(
            wrong.contains("is a clip (cut from the video)") && wrong.contains("`clips`"),
            "{wrong}"
        );
        let ranged = call(
            &ctx,
            "clips",
            json!({ "op": "range", "clip": "Whole", "fromWord": "w-0", "toWord": "w-6" }),
        )
        .unwrap();
        assert!(ranged.contains("now plays w-0..w-6"), "{ranged}");
        assert!(
            call(&ctx, "clips", json!({ "op": "range", "clip": "Whole" }))
                .unwrap_err()
                .contains("Give `fromWord` and `toWord`")
        );
        let renamed = call(
            &ctx,
            "clips",
            json!({ "op": "rename", "clip": "whole", "title": "The whole lesson" }),
        )
        .unwrap();
        assert!(renamed.contains("to \"The whole lesson\""), "{renamed}");
        let removed = call(
            &ctx,
            "clips",
            json!({ "op": "remove", "clip": "The whole lesson" }),
        )
        .unwrap();
        assert!(
            removed.starts_with("Removed clip \"The whole lesson\""),
            "{removed}"
        );
        let shorts = with_reader(ctx.state, |r| Ok(r.document().shorts.len())).unwrap();
        assert_eq!(shorts, 0);
    }

    /// Word ids repeat between recordings: a pick lands in its own line's transcript.
    #[test]
    fn caption_picks_land_in_their_own_recording() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, first) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let state = &host.state;
        let again = dir.path().join("again.wav");
        std::fs::copy(dir.path().join("voice.wav"), &again).unwrap();
        let open = opened(&ctx).unwrap();
        let project = commands::project_media_import_impl(
            state,
            open.handle.clone(),
            open.revision,
            vec![again.to_string_lossy().into()],
        )
        .unwrap();
        let asset = project.assets.last().unwrap().clone();
        let stream = asset.streams[0].id.clone();
        let project = commands::project_media_roles_impl(
            state,
            project.project_handle.clone(),
            project.revision,
            asset.id.clone(),
            vec![commands::StreamRoleInput {
                stream: stream.clone(),
                role: crate::sequence::Role::Mic,
            }],
        )
        .unwrap();
        commands::project_sequence_edit_impl(
            state,
            project.project_handle.clone(),
            project.revision,
            serde_json::from_value(json!({
                "kind": "placeAsset", "assetId": asset.id, "atUs": 4_000_000
            }))
            .unwrap(),
            None,
        )
        .unwrap();
        let root = with_reader(state, |r| Ok(r.root().to_path_buf())).unwrap();
        let second = format!("{}.{stream}", asset.id);
        let load = |key: &str| {
            crate::transcript::store::load_transcript(&root, key)
                .unwrap()
                .unwrap()
        };
        let mut copy = load(&first);
        copy.track_id = second.clone();
        crate::transcript::store::save_transcript(&root, &copy).unwrap();
        let listed = call(&ctx, "captions", json!({})).unwrap();
        let lines: Vec<&str> = listed.lines().filter(|l| l.contains("next step")).collect();
        assert_eq!(lines.len(), 2, "{listed}");
        let number = |l: &str| l.split(' ').next().unwrap().parse::<usize>().unwrap();
        call(
            &ctx,
            "captions",
            json!({ "emphasis": [
                { "line": number(lines[0]), "word": "next" },
                { "line": number(lines[1]), "word": "step" }
            ] }),
        )
        .unwrap();
        let marked = |key: &str| {
            let marks = load(key).caption_marks;
            let mut ids: Vec<String> = marks
                .into_iter()
                .filter(|(_, m)| m.emphasis)
                .map(|(id, _)| id)
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(marked(&first), ["w-4"]);
        assert_eq!(marked(&second), ["w-5"]);
    }

    #[test]
    fn a_shorts_caption_breaks_are_its_own_and_undo() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Whole", "fromWord": "w-0", "toWord": "w-6", "scenes": false }),
        )
        .unwrap();
        let count = |short: bool| {
            let args = if short {
                json!({ "short": "Whole" })
            } else {
                json!({})
            };
            let listed = call(&ctx, "captions", args).unwrap();
            listed.split(' ').next().unwrap().parse::<usize>().unwrap()
        };
        let (video, short) = (count(false), count(true));
        // Each lists the caption style it exports with: the style's, a short's own.
        let head = |args| {
            call(&ctx, "captions", args)
                .unwrap()
                .lines()
                .next()
                .unwrap()
                .to_string()
        };
        assert!(
            head(json!({})).contains(", karaoke;"),
            "{}",
            head(json!({}))
        );
        let short_head = head(json!({ "short": "Whole" }));
        assert!(short_head.contains("in this short, pop;"), "{short_head}");
        // The first line's second word starts a new line, in the short only.
        let listed = call(&ctx, "captions", json!({ "short": "Whole" })).unwrap();
        let first = listed.lines().nth(1).unwrap();
        let word = first.split(' ').nth(3).unwrap().trim_matches('*');
        let split = call(
            &ctx,
            "captions",
            json!({ "short": "Whole", "split": [{ "line": 0, "word": word }] }),
        )
        .unwrap();
        assert!(split.starts_with("Captions: 1 line split"), "{split}");
        assert_eq!((count(false), count(true)), (video, short + 1));
        let step = with_reader(ctx.state, |r| {
            Ok(r.history().steps().undo_step().unwrap().label.clone())
        })
        .unwrap();
        assert_eq!(step, "Short captions");
        call(&ctx, "undo", json!({})).unwrap();
        assert_eq!(count(true), short);
        // A split at a line's first word changes nothing, and says so.
        let first_word = first.split(' ').nth(2).unwrap().trim_matches('*');
        let nothing = call(
            &ctx,
            "captions",
            json!({ "short": "Whole", "split": [{ "line": 0, "word": first_word }] }),
        )
        .unwrap();
        assert!(
            nothing.starts_with("Captions: nothing changed on screen")
                && nothing.contains("1 split changed nothing"),
            "{nothing}"
        );
        // Split, listed as made by hand, then joined back.
        call(
            &ctx,
            "captions",
            json!({ "short": "Whole", "split": [{ "line": 0, "word": word }] }),
        )
        .unwrap();
        let listed = call(&ctx, "captions", json!({ "short": "Whole" })).unwrap();
        assert!(listed.contains("By hand: 1 line split."), "{listed}");
        let joined = call(&ctx, "captions", json!({ "short": "Whole", "join": [1] })).unwrap();
        assert!(joined.starts_with("Captions: 1 line joined;"), "{joined}");
        assert_eq!(count(true), short);
    }

    #[test]
    fn the_caption_counts_read_as_said() {
        use crate::captions::CueCounts;
        assert_eq!(counts_line(&CueCounts::default(), 800), None);
        let counts = CueCounts {
            split: 2,
            joined: 1,
            held: 3,
            hidden: 4,
        };
        assert_eq!(
            counts_line(&counts, 800).unwrap(),
            "By hand: 2 lines split, 1 break joined, 4 words hidden. 3 short lines joined to \
             the line before so it stays 0.8 s on screen."
        );
        let held = CueCounts {
            held: 1,
            ..Default::default()
        };
        assert_eq!(
            counts_line(&held, 1500).unwrap(),
            "1 short line joined to the line before so it stays 1.5 s on screen."
        );
        let args: CaptionsArgs = serde_json::from_value(json!({
            "split": [{ "line": 0, "word": "a" }, { "line": 2, "word": "b" }],
            "join": [0],
        }))
        .unwrap();
        let done = CueCounts {
            split: 1,
            ..Default::default()
        };
        assert_eq!(
            edit_said(&args, done, (5, 6)),
            "Captions: 1 line split; 6 lines now, 5 before (list them again for the new \
             numbers). 1 split changed nothing: the word already starts a line. 1 join changed \
             nothing: the line is the first, or another recording's."
        );
    }

    #[test]
    fn cuts_in_a_take_short_stay_in_the_short_when_the_video_plays_the_take_too() {
        // FIX-8: the same recording on the video and as a take; cutting the short's words
        // must leave the video alone.
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let voice = key.split('.').next().unwrap().to_string();
        call(
            &ctx,
            "short_from_take",
            json!({ "title": "Take", "media": [voice] }),
        )
        .unwrap();
        let lengths = |ctx: &Ctx| {
            with_reader(ctx.state, |reader| {
                let document = reader.document();
                let short = document.shorts.iter().find(|s| s.title == "Take").unwrap();
                let own = crate::shorts::short_timeline(document, short)?.duration_us();
                Ok((document.duration_us(), own))
            })
            .unwrap()
        };
        let (video, short) = lengths(&ctx);
        // Named by its title, the short's words are its voice's on its own timeline.
        let words = call(&ctx, "transcript_get", json!({ "short": "take" })).unwrap();
        assert!(words.contains("on short take-"), "{words}");
        // AGT-9: by its stream alone, a recording the video plays is read on the video.
        let words = call(&ctx, "transcript_get", json!({ "stream": key })).unwrap();
        assert!(!words.contains("on short take-"), "{words}");
        assert!(
            words.contains("its words in the video; short take-"),
            "{words}"
        );
        let done = call(&ctx, "fillers", json!({ "short": "Take" })).unwrap();
        assert!(done.contains("Cut them all from short"), "{done}");
        assert!(done.contains(": length "), "the short's own length: {done}");
        let (video_after, short_after) = lengths(&ctx);
        assert_eq!(video_after, video, "the video keeps its words");
        assert!(short_after < short, "the short lost the filler");
        // A proposed cut with `short` is checked and applied on the short's timeline too.
        let revision = with_reader(ctx.state, |r| Ok(r.document().revision)).unwrap();
        let proposed = call(
            &ctx,
            "propose_cuts",
            json!({ "expectedRevision": revision, "reason": "A retake", "short": "Take",
                    "cuts": [{ "fromWord": "w-6", "toWord": "w-6" }] }),
        )
        .unwrap();
        let batch = proposed
            .split_whitespace()
            .find(|w| w.starts_with("b-"))
            .unwrap()
            .trim_end_matches('.')
            .to_string();
        let handle = with_reader(ctx.state, |r| Ok(r.summary.project_handle.clone())).unwrap();
        commands::proposals::proposal_accept_impl(ctx.state, handle, revision, batch, None, false)
            .unwrap();
        let (video_cut, short_cut) = lengths(&ctx);
        assert_eq!(video_cut, video, "the video still keeps its words");
        assert!(short_cut < short_after, "the short lost \"now.\"");
        // A clip is the video itself: its cuts are made there.
        assert!(call(
            &ctx,
            "propose_cuts",
            json!({ "expectedRevision": revision + 1, "reason": "r", "short": "nope",
                    "cuts": [{ "fromWord": "w-6" }] }),
        )
        .is_err());
    }

    #[test]
    fn status_and_boards_read_a_take_on_its_short() {
        // A take not on the video: status counts its words on the short, the storyboard reads
        // what it says there, and a cut on the short gives the short's length.
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let voice = key.split('.').next().unwrap().to_string();
        call(
            &ctx,
            "short_from_take",
            json!({ "title": "Take", "media": [voice] }),
        )
        .unwrap();
        let (handle, revision, clips) = with_reader(ctx.state, |reader| {
            let document = reader.document();
            let clips: Vec<String> = document
                .sequence
                .tracks
                .iter()
                .flat_map(|t| t.clips.iter().map(|c| c.id.clone()))
                .collect();
            Ok((
                reader.summary.project_handle.clone(),
                document.revision,
                clips,
            ))
        })
        .unwrap();
        commands::project_sequence_edit_impl(
            ctx.state,
            handle,
            revision,
            serde_json::from_value(json!({ "kind": "delete", "clipIds": clips })).unwrap(),
            None,
        )
        .unwrap();
        let id = with_reader(ctx.state, |r| Ok(r.document().shorts[0].id.clone())).unwrap();
        let status = call(&ctx, "status", json!({})).unwrap();
        assert!(
            status.contains(&format!(
                "{key} (speech, the take of short {id}): transcribed, 7 of 7 words kept"
            )),
            "{status}"
        );
        let spoken = with_reader(ctx.state, |reader| {
            Ok(super::super::storyboard::spoken_stream(
                reader,
                Some("Take"),
            ))
        })
        .unwrap();
        assert_eq!(spoken.as_deref(), Some(key.as_str()));
        let done = call(&ctx, "fillers", json!({ "stream": key })).unwrap();
        assert!(
            done.contains(&format!("Short {id}: length 0:04.00 →")),
            "{done}"
        );
    }

    #[test]
    fn an_agent_puts_graphics_under_a_take() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        // A graphic on the video, and a short made from a take (here the voice file alone).
        call(
            &ctx,
            "graphic_add",
            json!({ "template": "step", "atUs": 0, "lengthUs": 1_000_000 }),
        )
        .unwrap();
        let (video_graphic, voice) = with_reader(ctx.state, |reader| {
            let document = reader.document();
            let graphic = document
                .assets
                .iter()
                .find(|a| a.is_graphic())
                .unwrap()
                .id
                .clone();
            let voice = document
                .assets
                .iter()
                .find(|a| !a.is_graphic())
                .unwrap()
                .id
                .clone();
            Ok((graphic, voice))
        })
        .unwrap();
        call(
            &ctx,
            "short_from_take",
            json!({ "title": "Take", "media": [voice] }),
        )
        .unwrap();
        let listed = call(&ctx, "shorts", json!({})).unwrap();
        assert!(
            listed.starts_with("1 short made from a take:") && listed.contains("\"Take\""),
            "{listed}"
        );
        let wrong = call(
            &ctx,
            "clips",
            json!({ "op": "rename", "clip": "Take", "title": "x" }),
        )
        .unwrap_err();
        assert!(
            wrong.contains("is a short (made from a take)") && wrong.contains("`shorts`"),
            "{wrong}"
        );
        assert!(call(&ctx, "clips", json!({}))
            .unwrap()
            .starts_with("No clips yet"));
        // Everything under the take goes in at once, one undo step (no Accept card): a
        // template, and a copy of the video's own graphic with new text.
        let revision = |ctx: &Ctx| with_reader(ctx.state, |r| Ok(r.document().revision)).unwrap();
        let graphics_made = |ctx: &Ctx| {
            with_reader(ctx.state, |r| {
                Ok(r.document()
                    .assets
                    .iter()
                    .filter(|a| a.is_graphic())
                    .count())
            })
            .unwrap()
        };
        let before = revision(&ctx);
        let added = call(
            &ctx,
            "short_footage",
            json!({ "short": "Take", "op": "add", "reason": "Graphics for the take",
                    "items": [
                        { "atS": 0.5, "toS": 1.5, "template": "title", "mode": "overFace" },
                        { "atS": 2.0, "graphic": video_graphic,
                          "variables": { "title": "In the short" } }
                    ] }),
        )
        .unwrap();
        assert!(
            added.contains("added 2 graphics")
                && added.contains("(template title)")
                && added.contains("a copy of the video's")
                && added.contains("over the face, which fills the frame"),
            "{added}"
        );
        assert_eq!(revision(&ctx), before + 1, "one undo step");
        assert_eq!(graphics_made(&ctx), 3);
        // The Agent panel lists it as done, with Undo.
        let listed = call(&ctx, "proposals_list", json!({})).unwrap();
        assert!(
            listed.contains("\"kind\": \"action\"") && listed.contains("\"canUndo\": true"),
            "{listed}"
        );
        // The title's mode came with it, set before it ever rendered.
        let modes = with_reader(ctx.state, |r| {
            Ok(r.document().shorts[0]
                .layout
                .graphic_slots
                .values()
                .copied()
                .collect::<Vec<_>>())
        })
        .unwrap();
        assert_eq!(modes, vec![crate::shorts::GraphicSlot::OverFace]);
        let (on_video, in_short, copy_title) = with_reader(ctx.state, |reader| {
            let document = reader.document();
            let graphics = |clips: Vec<&crate::sequence::Clip>| {
                clips
                    .iter()
                    .filter(|c| document.asset(&c.asset).is_some_and(|a| a.is_graphic()))
                    .count()
            };
            let short = document.shorts.iter().find(|s| s.title == "Take").unwrap();
            let own = &short.edit.as_ref().unwrap().sequence;
            // The copy is the one placed at 2 s.
            let copy = own
                .clips()
                .find(|(_, c)| c.start_us == 2_000_000)
                .map(|(_, c)| c.asset.clone())
                .unwrap();
            assert_ne!(copy, video_graphic);
            let source =
                crate::graphics::read_source(&crate::graphics::folder(reader.root(), &copy)).ok();
            Ok((
                graphics(document.sequence.clips().map(|(_, c)| c).collect()),
                graphics(own.clips().map(|(_, c)| c).collect()),
                source.and_then(|s| s.variables.get("title").cloned()),
            ))
        })
        .unwrap();
        assert_eq!(on_video, 1, "the video keeps its one graphic");
        assert_eq!(in_short, 2);
        // The copy took the new text; the video's graphic is its own.
        assert_eq!(copy_title, Some(json!("In the short")));
        // The list says where the copies play, so none reads as unused.
        let listed = call(&ctx, "graphics", json!({ "rules": false })).unwrap();
        assert_eq!(listed.matches("\"playsInShorts\"").count(), 2, "{listed}");
        assert!(listed.contains("\"short\":\"Take\""), "{listed}");
        // Graphics that would play over each other are refused, and nothing is left behind.
        let overlap = call(
            &ctx,
            "short_footage",
            json!({ "short": "Take", "op": "add",
                    "items": [{ "atS": 1.0, "toS": 2.5, "template": "key-point" }] }),
        )
        .unwrap_err();
        assert!(overlap.contains("would overlap"), "{overlap}");
        assert_eq!(revision(&ctx), before + 1);
        assert_eq!(graphics_made(&ctx), 3);
        // The footage and B-roll sound share one track: its volume and ducking are set once.
        let listed = call(&ctx, "short_footage", json!({ "short": "Take" })).unwrap();
        assert!(
            listed.contains("Footage sound: +0 dB, lowered 12 dB"),
            "{listed}"
        );
        let sound = call(
            &ctx,
            "short_footage",
            json!({ "short": "Take", "op": "sound", "volumeDb": -6, "duckDb": 18 }),
        )
        .unwrap();
        assert!(
            sound.contains("Footage sound: -6 dB, lowered 18 dB"),
            "{sound}"
        );
        assert!(call(
            &ctx,
            "short_footage",
            json!({ "short": "Take", "op": "sound", "duckDb": 50 })
        )
        .is_err());
        let ducked = with_reader(ctx.state, |reader| {
            let document = reader.document();
            let short = document.shorts.iter().find(|s| s.title == "Take").unwrap();
            let timeline = crate::shorts::short_timeline(document, short)?;
            let track = crate::take_short::footage_sound_track(short)
                .unwrap()
                .id
                .clone();
            Ok(timeline.audio.tracks[&track].clone())
        })
        .unwrap();
        assert_eq!((ducked.volume_db, ducked.duck_db), (-6.0, Some(18.0)));
        // graphic_add points to short_footage; a clip cut from the video takes neither.
        assert!(call(
            &ctx,
            "graphic_add",
            json!({ "short": "Take", "template": "title", "atUs": 0 })
        )
        .unwrap_err()
        .contains("short_footage"));
        call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Clip", "fromWord": "w-0", "toWord": "w-6", "scenes": false }),
        )
        .unwrap();
        let refused = call(
            &ctx,
            "short_footage",
            json!({ "short": "Clip", "op": "add", "items": [{ "atS": 0.0, "template": "title" }] }),
        )
        .unwrap_err();
        assert!(
            refused.contains("is a clip (cut from the video)"),
            "{refused}"
        );
        assert!(call(
            &ctx,
            "graphic_add",
            json!({ "graphic": video_graphic, "atUs": 0 })
        )
        .is_err());

        // A graphic under the take moves and lengthens on the short's own timeline.
        let under = |ctx: &Ctx| {
            with_reader(ctx.state, |reader| {
                let document = reader.document();
                let short = document.shorts.iter().find(|s| s.title == "Take").unwrap();
                Ok(short
                    .edit
                    .as_ref()
                    .unwrap()
                    .sequence
                    .clips()
                    .find(|(_, c)| document.asset(&c.asset).is_some_and(|a| a.is_graphic()))
                    .map(|(_, c)| (c.asset.clone(), c.start_us, c.duration_us))
                    .unwrap())
            })
            .unwrap()
        };
        let (key_point, ..) = under(&ctx);
        let on_video = with_reader(ctx.state, |r| Ok(r.document().sequence.clone())).unwrap();
        let set = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": key_point, "short": "Take", "moveToUs": 300_000,
                    "lengthUs": 800_000 }),
        )
        .unwrap();
        assert!(
            set.contains("Moved graphic") && set.contains("0.8 s"),
            "{set}"
        );
        assert_eq!(under(&ctx), (key_point.clone(), 300_000, 800_000));
        let after = with_reader(ctx.state, |r| Ok(r.document().sequence.clone())).unwrap();
        assert_eq!(after, on_video, "the video's timeline is left alone");
        // A batch whose graphic would play over that one is refused, with the times.
        let overlap = call(
            &ctx,
            "short_footage",
            json!({ "short": "Take", "op": "add",
                    "items": [{ "atS": 0.5, "toS": 1.0, "template": "title" }] }),
        )
        .unwrap_err();
        assert!(
            overlap.contains("would overlap")
                && overlap.contains("play together at 0:00.50-0:01.00"),
            "{overlap}"
        );
    }

    #[test]
    fn a_graphic_with_much_to_read_goes_beside_the_face_not_over_it() {
        use crate::shorts::GraphicSlot::{Full, OverFace, Screen};
        let vars = |v: Value| v.as_object().unwrap().clone();
        let long = vars(json!({ "statement": "Only one chain has high potential: Solana" }));
        assert_eq!(room_beside_face(Some(OverFace), &long), Some(Screen));
        assert_eq!(room_beside_face(Some(Full), &long), Some(Full));
        assert_eq!(room_beside_face(None, &long), None);
        // Numbers, colours and settings are not read.
        let short = vars(
            json!({ "label": "Bitcoin below", "number": "50,000", "prefix": "$",
                                 "glow": "#ff0000", "cue": 0.3 }),
        );
        assert_eq!(room_beside_face(Some(OverFace), &short), Some(OverFace));
    }

    #[test]
    fn an_agent_moves_and_removes_a_graphic() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(
            &ctx,
            "graphic_add",
            json!({ "template": "step", "atWord": "w-0", "lengthUs": 1_000_000 }),
        )
        .unwrap();
        let graphic = |ctx: &Ctx| {
            with_reader(ctx.state, |reader| {
                let document = reader.document();
                Ok(document.assets.iter().find(|a| a.is_graphic()).map(|a| {
                    let start = document
                        .sequence
                        .clips()
                        .find(|(_, c)| c.asset == a.id)
                        .map(|(_, c)| c.start_us);
                    (a.id.clone(), start)
                }))
            })
            .unwrap()
        };
        let (id, start) = graphic(&ctx).unwrap();
        assert_eq!(start, Some(0));
        let total = length(&ctx);
        let moved = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "moveToWord": "w-3" }),
        )
        .unwrap();
        assert!(moved.contains("Moved graphic"), "{moved}");
        assert_eq!(graphic(&ctx).unwrap().1, Some(1_600_000));
        assert_eq!(length(&ctx), total, "moving a graphic changes nothing else");
        // Moved and renamed in one call: both go in.
        let both = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "moveToWord": "w-0", "name": "Renamed" }),
        )
        .unwrap();
        assert!(
            both.contains("Moved graphic") && both.contains("\"Renamed\""),
            "{both}"
        );
        assert_eq!(graphic(&ctx).unwrap().1, Some(0));
        // A call with a wrong part changes nothing, not even the parts that were right.
        let wrong = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "moveToWord": "w-3", "style": "No Such Style" }),
        )
        .unwrap_err();
        assert!(wrong.contains("There is no style"), "{wrong}");
        assert_eq!(graphic(&ctx).unwrap().1, Some(0));
        let removed = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "remove": true }),
        )
        .unwrap();
        assert!(removed.starts_with("Removed graphic"), "{removed}");
        assert!(graphic(&ctx).is_none());
        assert_eq!(length(&ctx), total);
    }

    #[test]
    fn word_fixes_go_in_together_or_not_at_all() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let words = |ctx: &Ctx| {
            let key = spoken_keys(ctx, None).unwrap().remove(0);
            with_reader(ctx.state, |reader| {
                let transcript = store::load_transcript(reader.root(), &key)?.unwrap();
                Ok(transcript
                    .words
                    .iter()
                    .take(2)
                    .map(|w| w.text.clone())
                    .collect::<Vec<_>>())
            })
            .unwrap()
        };
        let before = words(&ctx);
        let refused = call(
            &ctx,
            "transcript_fix",
            json!({ "fixes": [{ "word": "w-0", "text": "First" }, { "word": "w-1", "text": " " }] }),
        )
        .unwrap_err();
        assert!(refused.contains("cannot be empty"), "{refused}");
        assert_eq!(words(&ctx), before, "the good fix waits for the bad one");
        let fixed = call(
            &ctx,
            "transcript_fix",
            json!({ "fixes": [{ "word": "w-0", "text": "First" }, { "word": "w-1", "text": "Second" }] }),
        )
        .unwrap();
        assert!(fixed.starts_with("Fixed 2 words"), "{fixed}");
        assert_eq!(words(&ctx), ["First", "Second"]);
    }

    #[test]
    fn a_graphics_plan_is_a_table_and_adds_nothing() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let revision = with_reader(ctx.state, |reader| Ok(reader.document().revision)).unwrap();
        let plan = call(
            &ctx,
            "graphic_add",
            json!({ "plan": true, "items": [
                { "template": "step", "atWord": "w-0", "lengthUs": 1_000_000,
                  "variables": { "title": "Install | run" } },
                { "template": "key-point", "atUs": 500_000,
                  "variables": { "statement": "Keep the plan", "accent": "#ff0000" } },
            ] }),
        )
        .unwrap();
        let lines: Vec<&str> = plan.lines().collect();
        assert_eq!(lines[0], "| # | Start | End | Said there | From | Shows |");
        assert!(
            lines[2].starts_with("| 1 | 0:00.00 | 0:01.00 | ")
                && lines[2].ends_with("| step | title: Install / run |"),
            "{plan}"
        );
        assert!(
            lines[3].contains("key-point (overlaps one above) | statement: Keep the plan |"),
            "{plan}"
        );
        assert!(plan.contains("Nothing was added"), "{plan}");
        let after = with_reader(ctx.state, |reader| Ok(reader.document().revision)).unwrap();
        assert_eq!(after, revision);
        // A wrong template is found here too, before anything is shown.
        let wrong = call(
            &ctx,
            "graphic_add",
            json!({ "plan": true, "items": [{ "template": "nope", "atUs": 0 }] }),
        )
        .unwrap_err();
        assert!(wrong.starts_with("Graphic 1:"), "{wrong}");
        // An own composition shows as "own" and goes only with `blank`.
        let own = call(
            &ctx,
            "graphic_add",
            json!({ "plan": true, "items": [
                { "template": "blank", "atUs": 0, "html": "<div>Mine</div>" },
            ] }),
        )
        .unwrap();
        assert!(own.lines().nth(2).unwrap().contains("| own |"), "{own}");
        let misplaced = call(
            &ctx,
            "graphic_add",
            json!({ "plan": true, "items": [{ "template": "step", "atUs": 0, "html": "<p/>" }] }),
        )
        .unwrap_err();
        assert!(
            misplaced.contains("`html` goes with `template: blank`"),
            "{misplaced}"
        );
    }

    #[test]
    fn an_own_composition_is_written_when_added() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let html = "<!doctype html><div id=\"mine\">Reset the chat</div>";
        call(
            &ctx,
            "graphic_add",
            json!({ "items": [{ "template": "blank", "atUs": 0, "html": html }] }),
        )
        .unwrap();
        let (root, id) = with_reader(ctx.state, |reader| {
            let graphic = reader.document().assets.iter().find(|a| a.is_graphic());
            Ok((reader.root().to_path_buf(), graphic.unwrap().id.clone()))
        })
        .unwrap();
        let written =
            crate::graphics::read_file(&crate::graphics::folder(&root, &id), "index.html").unwrap();
        assert!(written.contains("Reset the chat"), "{written}");
    }

    #[test]
    fn a_graphics_text_and_files_come_back_with_undo_and_redo() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(
            &ctx,
            "graphic_add",
            json!({ "template": "key-point", "atUs": 0, "lengthUs": 2_000_000,
                    "variables": { "statement": "First" } }),
        )
        .unwrap();
        let (id, root) = with_reader(ctx.state, |reader| {
            let id = reader
                .document()
                .assets
                .iter()
                .find(|a| a.is_graphic())
                .unwrap()
                .id
                .clone();
            Ok((id, reader.root().to_path_buf()))
        })
        .unwrap();
        let folder = crate::graphics::folder(&root, &id);
        let statement = || {
            crate::graphics::read_source(&folder).unwrap().variables["statement"]
                .as_str()
                .unwrap()
                .to_string()
        };
        let undo_steps =
            |ctx: &Ctx| with_reader(ctx.state, |r| Ok(r.history().steps().undo_len())).unwrap();
        let steps = undo_steps(&ctx);
        // Text and length in one call: one undo step.
        call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "variables": { "statement": "Second" }, "lengthUs": 3_000_000 }),
        )
        .unwrap();
        assert_eq!(statement(), "Second");
        assert_eq!(undo_steps(&ctx), steps + 1, "one undo step");
        call(&ctx, "undo", json!({})).unwrap();
        assert_eq!(statement(), "First", "undo puts the text back");
        call(&ctx, "redo", json!({})).unwrap();
        assert_eq!(statement(), "Second", "redo brings it again");

        // A file an agent writes, and one it adds.
        let page = std::fs::read_to_string(folder.join("index.html")).unwrap();
        call(
            &ctx,
            "graphic_write_file",
            json!({ "graphic": id, "path": "index.html", "contents": page.replace("<body", "<!-- mine --><body") }),
        )
        .unwrap();
        call(
            &ctx,
            "graphic_write_file",
            json!({ "graphic": id, "path": "notes.txt", "contents": "extra" }),
        )
        .unwrap();
        assert!(folder.join("notes.txt").is_file());
        call(&ctx, "undo", json!({})).unwrap();
        assert!(
            !folder.join("notes.txt").exists(),
            "an added file goes again"
        );
        call(&ctx, "undo", json!({})).unwrap();
        assert_eq!(
            std::fs::read_to_string(folder.join("index.html")).unwrap(),
            page,
            "the page as it was"
        );
        assert_eq!(statement(), "Second", "a step the undo didn't reach stays");
    }

    #[test]
    fn graphics_can_leave_out_the_rules_already_read() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let full = call(&ctx, "graphics", json!({})).unwrap();
        let list = call(&ctx, "graphics", json!({ "rules": false })).unwrap();
        let rules = super::super::skill::graphics_guide(false);
        // How to write one of your own comes only when asked for, and is not lost.
        let own = call(&ctx, "graphics", json!({ "own": true })).unwrap();
        for said in [
            "AeroMotion.timeline()",
            "three passes",
            "graphic_templatize",
        ] {
            assert!(own.contains(said) && !full.contains(said), "{said}");
        }
        assert!(full.contains("`own: true`") && !own.contains("Renderer:"));
        assert!(full.starts_with(&rules[..200]));
        assert!(
            !list.contains(&rules[..200]) && list.starts_with("Renderer:"),
            "{list}"
        );
        assert!(list.len() + rules.len() <= full.len() + 2);
    }

    /// AUTO-4: the list is the preset's graphics; the rest by name, and whole when asked.
    /// `cargo test --lib graphics_are_listed_for -- --nocapture` prints the sizes.
    #[test]
    fn graphics_are_listed_for_the_preset_and_every_one_when_asked() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let wear = |preset: &str| {
            let open = opened(&ctx).unwrap();
            commands::preset::project_preset_set_impl(
                ctx.state,
                open.handle,
                open.revision,
                preset.into(),
                commands::preset::PresetTarget::Video,
            )
            .unwrap();
        };
        let line = |name: &str| format!("\n- {name} [");
        for preset in ["GTA 6", "Tutorial", "Gaming"] {
            wear(preset);
            let first = call(&ctx, "graphics", json!({})).unwrap();
            let all = call(&ctx, "graphics", json!({ "all": true })).unwrap();
            eprintln!("{preset}: {} characters, all {}", first.len(), all.len());
            for t in crate::graphics::templates::all() {
                assert!(all.contains(&line(t.name)), "{} in the full list", t.name);
                // Nothing is hidden: at least its name.
                assert!(first.contains(t.name), "{preset}: {}", t.name);
            }
            assert!(first.contains("`all: true`"));
            assert!(first.len() * 3 < all.len() * 2, "{preset}");
        }
        // No kinds: every template by its job, none whole.
        let gaming = call(&ctx, "graphics", json!({ "rules": false })).unwrap();
        assert!(
            gaming.contains("names no graphics of its own")
                && gaming.contains("count-up (pin one number)")
                && !gaming.contains("Variables:"),
            "{gaming}"
        );
        // A word finds any of them, whole, whatever the preset.
        let found = call(
            &ctx,
            "graphics",
            json!({ "rules": false, "query": "count-up" }),
        )
        .unwrap();
        assert!(found.contains(&line("count-up")) && !found.contains(&line("title")));
        wear("GTA 6");
        let gta = call(&ctx, "graphics", json!({ "rules": false })).unwrap();
        assert!(
            gta.contains("the preset GTA 6 uses")
                && gta.contains(&line("myth-card"))
                && !gta.contains(&line("count-up")),
            "{gta}"
        );
        // What the method names is there too, kind or not.
        wear("Tutorial");
        let tutorial = call(&ctx, "graphics", json!({ "rules": false })).unwrap();
        assert!(tutorial.contains(&line("video-map")) && tutorial.contains(&line("app-click")));
    }

    /// AUTO-4: the last pass shows the edit. `check` ends with a storyboard when this agent has
    /// not seen one of the edit as it is now, and with none when it has.
    #[test]
    fn check_ends_with_a_storyboard_once_per_change() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "storyboard-agent", true);
        let pictures = |ctx: &Ctx, name: &str, args: Value| {
            let tool = crate::mcp::tools::find(name).unwrap();
            let out = (tool.run)(ctx, args).unwrap();
            let images = out.iter().filter(|o| matches!(o, Output::Png(_))).count();
            let words: Vec<String> = out
                .into_iter()
                .filter_map(|o| match o {
                    Output::Text(t) => Some(t),
                    _ => None,
                })
                .collect();
            (images, words.join("\n"))
        };
        let (images, first) = pictures(&ctx, "check", json!({}));
        assert_eq!(images, 1, "{first}");
        assert!(first.contains("here is its storyboard"), "{first}");
        assert!(first.contains("Storyboard of the video"), "{first}");
        // The same edit again: nothing new to see.
        let (images, again) = pictures(&ctx, "check", json!({}));
        assert_eq!(images, 0, "{again}");
        // Another agent has seen nothing; a storyboard of its own counts as seen.
        let other = Ctx::new(&host, "other-agent", false);
        assert_eq!(pictures(&other, "storyboard", json!({})).0, 1);
        assert_eq!(pictures(&other, "check", json!({})).0, 0);
        // A stretch is not the whole edit.
        let third = Ctx::new(&host, "third-agent", false);
        pictures(
            &third,
            "storyboard",
            json!({ "fromUs": 0, "toUs": 1_000_000 }),
        );
        assert_eq!(pictures(&third, "check", json!({})).0, 1);
        // An edit changes what there is to see.
        let seen = with_reader(ctx.state, |r| Ok(r.history().current.revision)).unwrap();
        let added = call(
            &ctx,
            "chapters",
            json!({ "set": [{ "title": "Hello", "atWord": "w-0" }] }),
        )
        .unwrap();
        let now = with_reader(ctx.state, |r| Ok(r.history().current.revision)).unwrap();
        assert_ne!(seen, now, "{added}");
        let (images, changed) = pictures(&ctx, "check", json!({}));
        assert_eq!(images, 1, "{changed}");
        // A new edit (`preset`) starts with nothing seen.
        call(&ctx, "preset", json!({ "name": "tutorial" })).unwrap();
        assert_eq!(pictures(&ctx, "check", json!({})).0, 1);
    }

    #[test]
    fn check_reads_a_short_as_its_export_plays_it() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Next step", "fromWord": "w-1", "toWord": "w-6", "scenes": false }),
        )
        .unwrap();
        let video = call(&ctx, "check", json!({})).unwrap();
        let short = call(&ctx, "check", json!({ "short": "Next step" })).unwrap();
        assert!(short.starts_with("\"Next step\": "), "{short}");
        assert_ne!(short, video);
        // The lesson's 4 s and the clip's few seconds: each check measures its own length.
        let length = |report: &str| report.contains("0:04");
        assert!(length(&video) && !length(&short), "{video}\n{short}");
        // Its fixes are made on its own timeline: the video keeps its cuts.
        let sequence =
            || with_reader(ctx.state, |reader| Ok(reader.document().sequence.clone())).unwrap();
        let had = sequence();
        let fixed = call(
            &ctx,
            "check",
            json!({ "short": "Next step", "fix": ["all"] }),
        );
        assert!(
            fixed.as_ref().is_ok() || fixed.as_ref().is_err_and(|e| e == "Nothing to fix"),
            "{fixed:?}"
        );
        assert_eq!(sequence(), had);
    }

    #[test]
    fn options_are_versions_with_their_own_parts_shown_on_one_board() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        assert!(call(
            &ctx,
            "graphic_add",
            json!({ "items": [
                { "template": "key-point", "atUs": 0 },
                { "template": "key-point", "atUs": 3_000_000 }
            ], "options": 3 }),
        )
        .unwrap_err()
        .contains("one graphic"));
        let added = call(
            &ctx,
            "graphic_add",
            json!({ "template": "key-point", "atUs": 0, "lengthUs": 2_000_000, "options": 3 }),
        )
        .unwrap();
        assert!(added.contains("Option 3 is"), "{added}");
        let (root, ids) = with_reader(ctx.state, |reader| {
            Ok((
                reader.root().to_path_buf(),
                reader
                    .document()
                    .assets
                    .iter()
                    .filter(|a| a.is_graphic())
                    .map(|a| a.id.clone())
                    .collect::<Vec<_>>(),
            ))
        })
        .unwrap();
        assert_eq!(ids.len(), 3, "{added}");
        let source =
            |id: &str| crate::graphics::read_source(&crate::graphics::folder(&root, id)).unwrap();
        assert!(source(&ids[0]).colours.is_none());
        assert!(source(&ids[1]).colours.is_some() && source(&ids[1]).motion.is_none());
        assert!(source(&ids[2]).colours.is_some() && source(&ids[2]).motion.is_some());
        assert_eq!(source(&ids[2]).version_of.as_deref(), Some(ids[0].as_str()));

        // The board needs the renderer (tests get one only through AEROEDITS_GRAPHICS_RUNTIME).
        if crate::graphics::runtime::status().installed {
            let outputs = (crate::mcp::tools::find("frame_render").unwrap().run)(
                &ctx,
                json!({ "graphic": ids[0], "options": true }),
            )
            .unwrap();
            let Output::Png(png) = &outputs[0] else {
                panic!("the board comes first")
            };
            let image = image::load_from_memory(png).unwrap();
            // Two 640-pixel options across: readable when a phone fits the board's width.
            assert!(image.width() < 1400, "{}", image.width());
            if let Ok(out) = std::env::var("OPTIONS_BOARD_OUT") {
                std::fs::write(out, png).unwrap();
            }
            let Output::Text(board) = &outputs[1] else {
                panic!("then the lines")
            };
            assert!(board.contains("1: ") && board.contains("3: "), "{board}");
            assert!(board.contains("(plays now)"), "{board}");
        }

        assert!(call(
            &ctx,
            "graphic_set",
            json!({ "graphic": ids[1], "colours": "no-such-palette" }),
        )
        .unwrap_err()
        .contains("No part"));
        call(
            &ctx,
            "graphic_set",
            json!({ "graphic": ids[1], "colours": "" }),
        )
        .unwrap();
        assert!(source(&ids[1]).colours.is_none());
    }

    #[test]
    fn a_version_is_changed_beside_the_graphic_then_used_in_one_undo_step() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(
            &ctx,
            "graphic_add",
            json!({ "template": "key-point", "atUs": 0, "lengthUs": 2_000_000,
                    "variables": { "statement": "Old take" } }),
        )
        .unwrap();
        let graphic_ids = |ctx: &Ctx| {
            with_reader(ctx.state, |reader| {
                Ok(reader
                    .document()
                    .assets
                    .iter()
                    .filter(|a| a.is_graphic())
                    .map(|a| a.id.clone())
                    .collect::<Vec<_>>())
            })
            .unwrap()
        };
        let first = graphic_ids(&ctx)[0].clone();
        let made = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": first, "newVersion": "a sharper line" }),
        )
        .unwrap();
        let version = graphic_ids(&ctx)[1].clone();
        assert!(
            made.starts_with(&format!("Made {version}, a version of {first}")),
            "{made}"
        );
        assert!(!made.contains("  "), "{made}");
        call(
            &ctx,
            "graphic_set",
            json!({ "graphic": version, "variables": { "statement": "New take" } }),
        )
        .unwrap();
        let statement = |id: &str| {
            let root = with_reader(ctx.state, |reader| Ok(reader.root().to_path_buf())).unwrap();
            crate::graphics::read_source(&crate::graphics::folder(&root, id))
                .unwrap()
                .variables["statement"]
                .clone()
        };
        assert_eq!(
            statement(&first),
            "Old take",
            "the graphic that plays is untouched"
        );
        assert_eq!(statement(&version), "New take");
        let listed = call(&ctx, "graphics", json!({})).unwrap();
        assert!(
            listed.contains(&format!("\"versionOf\":\"{first}\""))
                && listed.contains("a sharper line"),
            "{listed}"
        );

        let plays = |ctx: &Ctx, id: &str| {
            with_reader(ctx.state, |reader| {
                Ok(crate::graphics::versions::plays(reader.document(), id))
            })
            .unwrap()
        };
        assert!(plays(&ctx, &first) && !plays(&ctx, &version));
        call(
            &ctx,
            "graphic_set",
            json!({ "graphic": version, "use": true }),
        )
        .unwrap();
        assert!(plays(&ctx, &version) && !plays(&ctx, &first));
        let undo = with_reader(ctx.state, |reader| {
            Ok(reader.history().undo_label().map(String::from))
        })
        .unwrap();
        assert_eq!(
            undo.as_deref(),
            Some("Use another version of \"Key point\"")
        );
        call(&ctx, "undo", json!({})).unwrap();
        assert!(plays(&ctx, &first) && !plays(&ctx, &version));
        // A version used already, or one with nothing of its family playing, is refused.
        let again = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": first, "use": true }),
        );
        assert!(again.unwrap_err().contains("plays already"));
    }

    #[test]
    fn the_first_graphic_waits_for_the_video_format() {
        // FPS-1: the footage's resolution and rate are confirmed before anything is drawn.
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        {
            let mut project = ctx.state.opened_project.lock();
            let reader = project.as_mut().unwrap();
            let mut next = reader.document().clone();
            next.confirmed_format = None;
            let recording = &mut next.assets[0];
            recording.kind = crate::sequence::AssetKind::Video;
            (recording.width, recording.height) = (1920, 1080);
            recording.streams.push(crate::sequence::Stream {
                id: "cam".into(),
                kind: crate::sequence::StreamKind::Picture,
                role: crate::sequence::Role::Webcam,
                name: "Camera".into(),
                audio_path: None,
                fps: Some(30),
            });
            let revision = next.revision;
            reader.commit_document(revision, next).unwrap();
        }
        let add = json!({ "template": "title", "atUs": 0 });
        let refused = call(&ctx, "graphic_add", add.clone()).unwrap_err();
        assert!(
            refused.contains("The footage is 1080p, 30 fps") && refused.contains("confirm"),
            "{refused}"
        );
        assert!(call(&ctx, "status", json!({}))
            .unwrap()
            .contains("The footage is 1080p"));
        // The quality alone is no answer.
        let set = |set: Value| call(&ctx, "settings", json!({ "area": "export", "set": set }));
        set(json!({ "quality": "max" })).unwrap();
        assert!(call(&ctx, "graphic_add", add.clone()).is_err());
        set(json!({ "resolution": "1080p", "fps": 30 })).unwrap();
        call(&ctx, "graphic_add", add).unwrap();
    }

    #[test]
    fn graphic_add_keeps_to_the_presets_placements() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let mut preset = crate::preset::builtin().into_iter().next().unwrap();
        preset.choices["graphics"]["placements"] = json!(["overlay"]);
        let saved = crate::preset::store::save(&crate::preset::store::PresetInput {
            name: "Overlays only".into(),
            previous: None,
            method: preset.method.clone(),
            rules: String::new(),
            preset,
        })
        .unwrap();
        let open = opened(&ctx).unwrap();
        commands::preset::project_preset_set_impl(
            ctx.state,
            open.handle,
            open.revision,
            saved.name,
            commands::preset::PresetTarget::Video,
        )
        .unwrap();
        // A full-screen template is refused, with what the preset allows.
        let refused = call(
            &ctx,
            "graphic_add",
            json!({ "template": "title", "atUs": 0, "plan": true }),
        )
        .unwrap_err();
        assert!(
            refused.contains("full graphic") && refused.contains("allow only overlay"),
            "{refused}"
        );
        // An overlay of its own goes in; the plan says what is allowed.
        let html = "<div id=\"root\" data-composition-id=\"graphic\" data-overlay></div>";
        let planned = call(
            &ctx,
            "graphic_add",
            json!({ "items": [{ "template": "blank", "html": html, "atUs": 0 }], "plan": true }),
        )
        .unwrap();
        assert!(
            planned.contains("The preset allows these placements: overlay."),
            "{planned}"
        );
        // A kind takes its first graphic in an allowed placement, or is refused.
        let kinds = |graphics: Value| {
            call(
                &ctx,
                "library",
                json!({ "kind": "preset", "op": "set", "set": {
                    "kinds": [{ "name": "note", "trigger": "a note", "graphics": graphics }]
                } }),
            )
            .unwrap();
        };
        kinds(json!(["title", "blank"]));
        let picked = call(
            &ctx,
            "graphic_add",
            json!({ "items": [{ "kind": "note", "atUs": 0 }], "plan": true }),
        )
        .unwrap();
        assert!(picked.contains("| blank |"), "{picked}");
        kinds(json!(["title", "quote"]));
        let none = call(
            &ctx,
            "graphic_add",
            json!({ "items": [{ "kind": "note", "atUs": 0 }], "plan": true }),
        )
        .unwrap_err();
        assert!(none.contains("allow (overlay)"), "{none}");
    }

    /// AUTO-4 (George, 26 Dec): the preset's limits are kept by the app. GTA 6: a sticker every
    /// 10 s (the minutes' counts are in `limits`).
    #[test]
    fn the_app_keeps_the_presets_limits() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(
            &ctx,
            "library",
            json!({ "kind": "preset", "op": "use", "name": "GTA 6" }),
        )
        .unwrap();
        let stickers = json!({ "items": [
            { "template": "sticker", "atUs": 500_000 },
            { "template": "sticker", "atUs": 3_000_000 },
            { "template": "key-point", "atUs": 2_000_000 }
        ] });
        let said = call(&ctx, "graphic_add", stickers).unwrap();
        assert_eq!(said.matches("Added graphic").count(), 2, "{said}");
        assert!(said.contains("a sticker at 0:03.0 would go over"), "{said}");
        let alone = json!({ "template": "sticker", "atUs": 1_000_000 });
        assert!(call(&ctx, "graphic_add", alone)
            .unwrap_err()
            .contains("Not placed"));
    }

    /// KIT-15: which graphics is the preset's, how they look the style's. GTA 6 in every other
    /// style still finds a graphic for each of its kinds, and a style may bring its own.
    #[test]
    fn a_genre_keeps_its_graphics_in_any_style() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(
            &ctx,
            "library",
            json!({ "kind": "preset", "op": "use", "name": "GTA 6" }),
        )
        .unwrap();
        let plan = |kind: &str| {
            call(
                &ctx,
                "graphic_add",
                json!({ "items": [{ "kind": kind, "atUs": 0 }], "plan": true }),
            )
            .unwrap()
        };
        let wear = |style: &str| {
            call(
                &ctx,
                "library",
                json!({ "kind": "style", "op": "use", "name": style }),
            )
            .unwrap()
        };
        for style in crate::style::builtin() {
            wear(&style.name);
            assert!(plan("myth").contains("| myth-card |"), "{}", style.name);
            assert!(
                plan("verdict").contains("| myth-verdict |"),
                "{}",
                style.name
            );
            assert!(plan("myth opener").contains("| swoosh-title |"));
        }
        // A new style: no preset and no graphic changes, and its own graphic does one job.
        let presets = crate::preset::builtin();
        wear("App");
        call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "set", "saveAs": "Test board", "set": {
                "ownGraphics": [{ "kind": "Myth", "graphic": "key-point" }]
            } }),
        )
        .unwrap();
        assert_eq!(crate::preset::builtin(), presets);
        assert!(plan("myth").contains("| key-point |"));
        assert!(plan("verdict").contains("| myth-verdict |"));
        let error = call(
            &ctx,
            "graphic_add",
            json!({ "items": [{ "kind": "chart", "atUs": 0 }], "plan": true }),
        )
        .unwrap_err();
        assert!(error.contains("Preset \"GTA 6\" has no kind"), "{error}");
    }

    #[test]
    fn graphics_are_added_at_a_word_changed_and_skipped_by_cuts() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        let added = call(
            &ctx,
            "graphic_add",
            json!({ "template": "step", "atWord": "w-0", "lengthUs": 1_000_000,
                    "variables": { "title": "Install" } }),
        )
        .unwrap();
        assert!(
            added.contains("(template step) at 0:00.00 for 1.0 s"),
            "{added}"
        );
        assert_eq!(history(&ctx)[0].action.as_deref(), Some("graphic_add"));
        let id = with_reader(ctx.state, |reader| {
            Ok(reader
                .document()
                .assets
                .iter()
                .find(|a| a.is_graphic())
                .unwrap()
                .id
                .clone())
        })
        .unwrap();
        let listed = call(&ctx, "graphics", json!({})).unwrap();
        assert!(
            listed.contains("\"Install\"") && listed.contains(&id),
            "{listed}"
        );

        let bad = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "variables": { "titel": "x" } }),
        )
        .unwrap_err();
        assert!(bad.contains("\"titel\"") && bad.contains("title"), "{bad}");
        let set = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "variables": { "step": 4 }, "lengthUs": 1_500_000 }),
        )
        .unwrap();
        assert!(set.contains("\"step\":4") && set.contains("1.5 s"), "{set}");

        // Styles: the graphic's own and the project's.
        let own = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "style": "Workbench" }),
        )
        .unwrap();
        assert!(own.contains("style Workbench"), "{own}");
        let missing = call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "use", "name": "No Such Style" }),
        )
        .unwrap_err();
        assert!(missing.contains("There is no style"), "{missing}");
        let project = call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "use", "name": "workbench", "colorSet": "dark" }),
        )
        .unwrap();
        assert!(
            project.contains("dressed in style Workbench") && project.contains("dark colour set"),
            "{project}"
        );
        assert_eq!(history(&ctx)[0].action.as_deref(), Some("library"));
        let (ours, set) = with_reader(ctx.state, |r| {
            Ok((r.document().style.clone(), r.document().color_set))
        })
        .unwrap();
        assert_eq!(ours, "Workbench");
        assert_eq!(set, crate::style::parts::ColorSet::Dark);
        let listed = call(&ctx, "graphics", json!({})).unwrap();
        assert!(listed.contains("\"style\":\"Workbench\""), "{listed}");
        // The graphics rules come with the list, once, instead of in every edit's rules.
        assert!(listed.starts_with("# Graphics"), "{listed}");
        call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "style": "project" }),
        )
        .unwrap();

        // A style: shown, never changed when built in, copied and changed app-wide.
        let shown = call(&ctx, "library", json!({ "kind": "style", "op": "show" })).unwrap();
        assert!(
            shown.starts_with("# Style Workbench (built in)")
                && shown.contains("Parts: colours workbench, type workbench, motion firm")
                && shown.contains("Dark: ground #1B1E24")
                && shown.contains("radius"),
            "{shown}"
        );
        // Its parts, listed and shown.
        let parts = call(&ctx, "library", json!({ "kind": "style", "op": "part" })).unwrap();
        assert!(parts.contains("- motion: calm, snappy, firm"), "{parts}");
        let calm = call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "part", "part": "motion", "name": "calm" }),
        )
        .unwrap();
        assert!(
            calm.contains("\"ease\": \"expo.out\"") && calm.contains("built in"),
            "{calm}"
        );
        // The project wears App: a change to it goes into a copy the project then wears.
        call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "use", "name": "App" }),
        )
        .unwrap();
        let shown = call(&ctx, "library", json!({ "kind": "style", "op": "show" })).unwrap();
        assert!(shown.contains("only its parts"), "{shown}");
        let built_in = call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "set", "set": { "graphics": { "speed": 1.5 } } }),
        )
        .unwrap();
        assert!(built_in.contains("style My app"), "{built_in}");
        let ours = with_reader(ctx.state, |r| Ok(r.document().style.clone())).unwrap();
        assert_eq!(ours, "My app");
        assert_eq!(
            crate::style::store::load("App").unwrap().graphics.speed,
            1.0
        );
        let bad = call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "set", "saveAs": "Mine", "set": { "graphics": { "speed": 9 } } }),
        )
        .unwrap_err();
        assert!(bad.contains("speed"), "{bad}");
        // A style saved under a new name (copied or suggested for this video) goes on the
        // project at once, so its graphics are made in it.
        let saved = call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "set", "saveAs": "Mine", "set": { "parts": { "motion": "snappy" } } }),
        )
        .unwrap();
        assert!(saved.contains("This project wears it now"), "{saved}");
        let ours = with_reader(ctx.state, |r| Ok(r.document().style.clone())).unwrap();
        assert_eq!(ours, "Mine");
        let listed = call(&ctx, "library", json!({ "kind": "style" })).unwrap();
        assert!(listed.contains("\"name\": \"Mine\""), "{listed}");
        // How its graphics move, what kinds it uses and its sound, read back as a brief.
        call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "set", "set": {
                "motion": ["Enter with ease-out; hold the result"],
                "ownGraphics": [{ "kind": "quote card", "graphic": "no-such-graphic" }],
                "sound": { "policy": "Minimal", "cues": [{ "role": "pop", "sound": "no-such-sound" }, { "role": "hit", "sound": "hit-soft" }] }
            } }),
        )
        .unwrap();
        let shown = call(&ctx, "library", json!({ "kind": "style", "op": "show" })).unwrap();
        assert!(
            shown.contains("## Motion\n- Enter with ease-out")
                && shown.contains("- quote card:\n")
                && shown.contains("  - no-such-graphic: not in the graphics library")
                && shown.contains("- pop: no-such-sound, not in the sound library")
                && shown.contains("- hit: hit-soft (Soft hit, 0.53 s)")
                && !shown.contains("only its parts"),
            "{shown}"
        );
        let problems = call(&ctx, "library", json!({ "kind": "style", "op": "check" })).unwrap();
        assert!(
            problems.contains("graphic no-such-graphic is not in the graphics library")
                && problems.contains("pop cue's sound no-such-sound"),
            "{problems}"
        );
        // A graphic is added by its kind (the preset's): the style's own for it first.
        let made = call(
            &ctx,
            "library",
            json!({ "kind": "preset", "op": "set", "saveAs": "Quotes", "set": {
                "kinds": [{ "name": "quote card", "trigger": "a line worth reading", "shorts": "overFace", "graphics": ["quote"] }]
            } }),
        )
        .unwrap();
        assert!(made.contains("Quotes"), "{made}");
        let shown = call(&ctx, "library", json!({ "kind": "preset", "op": "show" })).unwrap();
        assert!(
            shown
                .contains("- quote card: trigger: a line worth reading. In a short: over the face")
                && shown.contains("  - template quote"),
            "{shown}"
        );
        let unknown = call(
            &ctx,
            "graphic_add",
            json!({ "kind": "chart", "atUs": 0, "plan": true }),
        )
        .unwrap_err();
        assert!(unknown.contains("(it has: quote card)"), "{unknown}");
        let missing = call(
            &ctx,
            "graphic_add",
            json!({ "kind": "Quote Card", "atUs": 0, "plan": true }),
        )
        .unwrap_err();
        assert!(missing.contains("no-such-graphic"), "{missing}");
        call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "set", "set": { "ownGraphics": null } }),
        )
        .unwrap();
        let planned = call(
            &ctx,
            "graphic_add",
            json!({ "items": [{ "kind": "quote card", "atUs": 0 }], "plan": true }),
        )
        .unwrap();
        assert!(planned.contains("| quote |"), "{planned}");
        // Beside a template the kind names its scene type (KIT-13); an unknown one is refused.
        let own = call(
            &ctx,
            "graphic_add",
            json!({ "items": [{ "kind": "Quote Card", "template": "title", "atUs": 0 }], "plan": true }),
        )
        .unwrap();
        assert!(own.contains("| title |"), "{own}");
        assert!(call(
            &ctx,
            "graphic_add",
            json!({ "kind": "chart", "template": "quote", "atUs": 0, "plan": true }),
        )
        .unwrap_err()
        .contains("no kind \"chart\""));

        // A part that isn't there is refused.
        let part = call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "set", "set": { "parts": { "type": "no-such-type" } } }),
        )
        .unwrap_err();
        assert!(part.contains("There is no type part"), "{part}");
        call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "set", "set": { "motion": null, "sound": null } }),
        )
        .unwrap();

        // A graphic's own tokens put it out of line: one batch brings it back.
        let own = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "look": { "radius": "0" } }),
        )
        .unwrap();
        assert!(own.contains("\"radius\":\"0\""), "{own}");
        let listed = call(&ctx, "graphics", json!({})).unwrap();
        assert!(listed.contains("\"look\":{\"radius\":\"0\"}"), "{listed}");
        let check = call(&ctx, "library", json!({ "kind": "style", "op": "check" })).unwrap();
        assert!(check.contains("Step card"), "{check}");
        // Applied at once, one undo step like every pass.
        let done = call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "bring_in_line" }),
        )
        .unwrap();
        assert!(
            done.contains("Brought 1 graphic in line") && done.contains("its own look (radius)"),
            "{done}"
        );
        let in_line = with_reader(ctx.state, |reader| {
            let document = reader.document();
            let graphic = document.assets.iter().find(|a| a.is_graphic()).unwrap();
            let on_timeline = document
                .sequence
                .clips()
                .any(|(_, c)| c.asset == graphic.id);
            let source =
                crate::graphics::read_source(&crate::graphics::folder(reader.root(), &graphic.id))?;
            Ok((graphic.id.clone(), on_timeline, source.look.is_empty()))
        })
        .unwrap();
        assert_ne!(in_line.0, id, "a copy, so undo has the old one");
        assert!(in_line.1 && in_line.2, "{in_line:?}");
        assert!(call(
            &ctx,
            "library",
            json!({ "kind": "style", "op": "bring_in_line" })
        )
        .unwrap_err()
        .contains("nothing to bring in line"));
        let id = in_line.0;
        let slot = call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "short": "nope", "slot": "camera" }),
        )
        .unwrap_err();
        assert!(slot.contains("No short or clip nope"), "{slot}");
        assert!(call(
            &ctx,
            "graphic_set",
            json!({ "graphic": id, "slot": "camera" })
        )
        .is_err());

        // The filler "um" (0.35-0.6 s) is under the graphic: the cut is refused, not made.
        let before = length(&ctx);
        let refused = call(&ctx, "fillers", json!({})).unwrap_err();
        assert!(refused.contains("A graphic plays here"), "{refused}");
        assert_eq!(length(&ctx), before);
    }

    #[test]
    fn automatic_passes_hold_what_looks_wrong_and_graphics_go_in_one_call() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "codex", false);
        let before = length(&ctx);
        // Everything quieter than -10 dB "is silence": far more than a quarter, held.
        let held = call(
            &ctx,
            "silence",
            json!({ "guard": true, "thresholdDb": -10.0, "minDurationMs": 50 }),
        )
        .unwrap();
        assert!(held.contains("Not applied: it would cut"), "{held}");
        assert!(held.contains("more than a quarter"), "{held}");
        assert_eq!(length(&ctx), before, "a held pass changes nothing");
        // Gaps between words may go up to half of the video without asking.
        let open = opened(&ctx).unwrap();
        let wrong = |cut: u64, no_words| cut_looks_wrong(&ctx, &open, cut, no_words, None).unwrap();
        assert!(wrong(open.duration * 34 / 100, false).is_some());
        assert_eq!(wrong(open.duration * 34 / 100, true), None);
        assert!(wrong(open.duration * 60 / 100, true).is_some());
        // A pass that looks right applies in the same one call: muting, guarded by the words.
        let muted = call(&ctx, "mouth_noises", json!({ "guard": true })).unwrap();
        assert!(muted.contains("Muted 1."), "{muted}");

        // Two graphics in one call are one undo step.
        let revision = |ctx: &Ctx| with_reader(ctx.state, |r| Ok(r.document().revision)).unwrap();
        let at = revision(&ctx);
        let added = call(
            &ctx,
            "graphic_add",
            json!({ "items": [
                { "template": "title", "atWord": "w-0", "lengthUs": 1_000_000 },
                { "template": "key-point", "atUs": 1_500_000, "lengthUs": 1_000_000 }
            ] }),
        )
        .unwrap();
        assert_eq!(added.matches("Added graphic").count(), 2, "{added}");
        assert_eq!(revision(&ctx), at + 1, "{added}");
        let graphics = with_reader(ctx.state, |r| {
            Ok(r.document()
                .assets
                .iter()
                .filter(|a| a.is_graphic())
                .count())
        })
        .unwrap();
        assert_eq!(graphics, 2);
        // One bad item places none of them.
        let bad = call(
            &ctx,
            "graphic_add",
            json!({ "items": [
                { "template": "title", "atUs": 0 },
                { "template": "no-such-template", "atUs": 0 }
            ] }),
        )
        .unwrap_err();
        assert!(bad.starts_with("Graphic 2:"), "{bad}");
        assert_eq!(revision(&ctx), at + 1);
    }

    #[test]
    fn mute_only_mutes_the_microphone_and_keeps_the_length() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "codex", false);
        let before = length(&ctx);
        let set = call(
            &ctx,
            "settings",
            json!({ "area": "cleanup", "set": { "muteOnly": true } }),
        );
        assert!(set.is_ok(), "{set:?}");
        let mutes = |ctx: &Ctx| {
            with_reader(ctx.state, |r| {
                Ok(r.document()
                    .noise_mutes
                    .values()
                    .map(Vec::len)
                    .sum::<usize>())
            })
            .unwrap()
        };
        let muted_before = mutes(&ctx);
        let done = call(&ctx, "silence", json!({ "preset": "tight" })).unwrap();
        assert!(done.contains(MUTED_ONLY), "{done}");
        assert_eq!(length(&ctx), before, "nothing is cut");
        assert!(mutes(&ctx) > muted_before, "{done}");
        // One undo step takes it all back.
        call(&ctx, "undo", json!({})).unwrap();
        assert_eq!(mutes(&ctx), muted_before);
    }

    #[test]
    fn silence_and_gaps_cut_the_pauses_with_presets_and_overrides() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "codex", false);
        let before = length(&ctx);
        // The click at 1.2 s splits the first pause in two...
        let dry = call(&ctx, "silence", json!({ "apply": false })).unwrap();
        assert!(dry.starts_with("Found 3 pauses"), "{dry}");
        assert!(
            dry.contains("below -42 dB, at least 0.25 s, 40 ms room"),
            "{dry}"
        );
        assert_eq!(length(&ctx), before);
        // ...until it is muted, as the mouth-noise pass is meant to run first.
        let muted = call(&ctx, "mouth_noises", json!({})).unwrap();
        assert!(
            muted.starts_with("Found 1 mouth noise in") && muted.contains("(1 click)"),
            "{muted}"
        );
        assert!(muted.contains("Muted 1."), "{muted}");
        assert_eq!(length(&ctx), before, "muting keeps the length");
        let dry = call(&ctx, "silence", json!({ "apply": false })).unwrap();
        assert!(dry.starts_with("Found 2 pauses"), "{dry}");
        // Only pauses of a second or more: neither is.
        let none = call(&ctx, "silence", json!({ "minDurationMs": 1000 })).unwrap();
        assert!(none.starts_with("Found 0 pauses"), "{none}");
        assert_eq!(length(&ctx), before);

        // Transcript gaps come back unticked for the UI; the action still counts and cuts them.
        let gaps = call(&ctx, "silence", json!({ "mode": "gaps", "apply": false })).unwrap();
        assert!(!gaps.starts_with("Found 0 gaps"), "{gaps}");
        let cut = call(&ctx, "silence", json!({ "mode": "gaps" })).unwrap();
        assert!(cut.contains("Cut them from every track."), "{cut}");
        assert!(length(&ctx) < before, "{cut}");
        call(&ctx, "undo", json!({})).unwrap();
        assert_eq!(length(&ctx), before);

        let cut = call(&ctx, "silence", json!({ "preset": "tight" })).unwrap();
        assert!(cut.contains("Cut them from every track."), "{cut}");
        let after_silence = length(&ctx);
        assert!(after_silence + 1_000_000 < before, "{cut}");

        let gaps = call(&ctx, "silence", json!({ "mode": "gaps", "apply": false })).unwrap();
        assert!(
            gaps.contains("gaps without words of at least 0.15 s"),
            "{gaps}"
        );
        assert!(call(&ctx, "silence", json!({ "preset": "fierce" }))
            .unwrap_err()
            .contains("Invalid arguments"));
    }

    #[test]
    fn a_pass_cuts_the_blips_it_leaves_in_the_same_undo_step() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "codex", false);
        let before = length(&ctx);
        let blips = |ctx: &Ctx| {
            let report = call(ctx, "check", json!({})).unwrap();
            report.matches("Blip between two cuts").count()
        };
        // The click at 1.2 s is left between two pause cuts: the dry run counts it.
        let dry = call(&ctx, "silence", json!({ "apply": false })).unwrap();
        assert!(
            dry.starts_with("Found 3 pauses") && dry.contains("and 1 blip (0.1 s)"),
            "{dry}"
        );
        assert!(dry.contains("1.2 s in all"), "{dry}");
        let cut = call(&ctx, "silence", json!({})).unwrap();
        assert!(cut.contains("Removed 1 blip (0.1 s)."), "{cut}");
        assert_eq!(length(&ctx), 2_780_000, "{cut}");
        assert_eq!(blips(&ctx), 0);
        // One undo step takes back the pauses and the blip.
        call(&ctx, "undo", json!({})).unwrap();
        assert_eq!(length(&ctx), before);
        // Off: the click stays and the check still flags it.
        call(
            &ctx,
            "settings",
            json!({ "area": "cleanup", "set": { "blipMaxMs": 0 } }),
        )
        .unwrap();
        let cut = call(&ctx, "silence", json!({})).unwrap();
        assert!(!cut.contains("blip"), "{cut}");
        assert!(length(&ctx) > 2_780_000, "{cut}");
        assert_eq!(blips(&ctx), 1);
    }

    #[test]
    fn scan_says_what_a_gaming_edit_keeps_of_the_game_sound() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let state = &host.state;
        // Game sound: a loud burst in the first pause, quiet elsewhere.
        let rate = 48_000u64;
        let samples: Vec<i16> = (0..rate * 4)
            .map(|i| {
                let ms = i * 1000 / rate;
                if (1000..1400).contains(&ms) {
                    ((i as f64 * 440.0 * std::f64::consts::TAU / rate as f64).sin() * 20000.0)
                        as i16
                } else {
                    0
                }
            })
            .collect();
        let wav = dir.path().join("game.wav");
        std::fs::write(
            &wav,
            crate::fixtures::generate_pcm16_wav(rate as u32, 1, &samples),
        )
        .unwrap();
        let ctx = Ctx::new(&host, "agent", false);
        let open = opened(&ctx).unwrap();
        let opened = commands::project_media_import_impl(
            state,
            open.handle,
            open.revision,
            vec![wav.to_string_lossy().into()],
        )
        .unwrap();
        let asset = opened.assets.last().unwrap().clone();
        // An imported sound is game or desktop sound until said otherwise.
        assert_eq!(asset.streams[0].role, Role::Background);
        commands::project_sequence_edit_impl(
            state,
            opened.project_handle.clone(),
            opened.revision,
            serde_json::from_value(json!({
                "kind": "placeAsset", "assetId": asset.id, "atUs": 0
            }))
            .unwrap(),
            None,
        )
        .unwrap();
        let game = format!("{}.{}", asset.id, asset.streams[0].id);
        let report = call(&ctx, "scan", json!({})).unwrap();
        assert!(
            report.contains(&format!("Other sound: {game} (game or desktop;"))
                && report.contains("`moments` finds the jokes, fails and wins"),
            "{report}"
        );
        assert!(history(&ctx).is_empty(), "a scan changes nothing");
    }

    #[test]
    fn scan_reports_what_each_pass_would_do_and_changes_nothing() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        let start = opened(&ctx).unwrap();
        let report = call(&ctx, "scan", json!({})).unwrap();
        let has = |part: &str| assert!(report.contains(part), "{part} in:\n{report}");
        assert!(
            report.starts_with(
                "Scan of \"Lesson\", 0:04.00 long, measured with the project's cleanup settings"
            ),
            "{report}"
        );
        has(&format!("Microphones: 1, {key} (transcribed)."));
        has("Cameras: none, so no webcam questions.");
        has("Mouse data: none");
        has("Transcribers: online by default");
        has("AI key: ");
        has("Mouth noises: Found 1 mouth noise");
        has("1 would be muted.");
        // The click is not muted yet, so it splits the first pause.
        has("Silence from the audio (optional): Found 3 pauses");
        has("Gaps between words (the jump cut): Found ");
        // The gap pass leads: it is a tutorial's jump cut.
        assert!(
            report.find("Gaps between words").unwrap()
                < report.find("Silence from the audio").unwrap(),
            "{report}"
        );
        // The scan's dry run never spends the AI key, and says the review finds more.
        has("Fillers and retakes (the rules, plus any saved review): Found 1 filler and 0 retakes");
        has("(the rules only)");
        assert!(
            !report.contains("Webcam focus:") && !report.contains("Zooms:"),
            "{report}"
        );
        let end = opened(&ctx).unwrap();
        assert_eq!(
            (end.revision, end.duration),
            (start.revision, start.duration)
        );
        assert!(
            history(&ctx).is_empty(),
            "a scan lists nothing in the panel"
        );

        // Every microphone at once, which with one is that one.
        let all = call(
            &ctx,
            "silence",
            json!({ "stream": "speech", "apply": false }),
        )
        .unwrap();
        assert!(
            all.starts_with("Found 3 pauses (speech below -42 dB"),
            "{all}"
        );
        let zooms = call(&ctx, "zooms", json!({ "apply": false })).unwrap();
        assert!(zooms.starts_with("No zoom suggestions to add."), "{zooms}");
        assert!(call(&ctx, "zooms", json!({ "apply": false, "op": "dismiss" })).is_err());
        // A dry run tries other settings without saving them.
        let before = call(&ctx, "settings", json!({ "area": "zoom" })).unwrap();
        let tried = call(
            &ctx,
            "zooms",
            json!({ "apply": false, "settings": { "minHoldMs": 7000, "clickScale": 2.0 } }),
        )
        .unwrap();
        assert!(tried.contains("Nothing was saved"), "{tried}");
        assert_eq!(
            call(&ctx, "settings", json!({ "area": "zoom" })).unwrap(),
            before
        );
        assert!(call(
            &ctx,
            "zooms",
            json!({ "apply": false, "settings": { "nope": 1 } })
        )
        .is_err());
    }

    #[test]
    fn settings_read_and_patch_and_refuse_unknown_fields() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        let captions = call(&ctx, "settings", json!({ "area": "captions" })).unwrap();
        assert!(
            captions.starts_with("captions: {") && captions.contains("\"enabled\":false"),
            "{captions}"
        );
        let revision = opened(&ctx).unwrap().revision;
        let set = call(
            &ctx,
            "settings",
            json!({ "area": "captions", "set": { "enabled": true } }),
        )
        .unwrap();
        assert!(
            set.contains("\"enabled\":true") && set.contains(&format!("Revision {}", revision + 1)),
            "{set}"
        );
        let error = call(
            &ctx,
            "settings",
            json!({ "area": "captions", "set": { "enabeld": true } }),
        )
        .unwrap_err();
        assert!(
            error.contains("Unknown captions setting enabeld") && error.contains("enabled"),
            "{error}"
        );
        let presets = call(&ctx, "settings", json!({ "area": "cleanup" })).unwrap();
        assert!(
            presets.contains("\"preset\":\"tight\"") && presets.contains("\"thresholdDb\":-36.0"),
            "{presets}"
        );
        let export = call(&ctx, "settings", json!({ "area": "export" })).unwrap();
        assert!(export.contains("\"resolution\":\"1080p\""), "{export}");
        // The project's cleanup and export settings can be changed, one undo step each.
        let set = call(
            &ctx,
            "settings",
            json!({ "area": "cleanup", "set": { "silence": { "paddingMs": 60 } } }),
        )
        .unwrap();
        assert!(set.contains("\"paddingMs\":60"), "{set}");
        let set = call(
            &ctx,
            "settings",
            json!({ "area": "export", "set": { "resolution": "4K" } }),
        )
        .unwrap();
        assert!(set.contains("\"resolution\":\"4K\""), "{set}");
        assert!(call(
            &ctx,
            "settings",
            json!({ "area": "export", "set": { "fps": 7 } })
        )
        .is_err());
    }

    #[test]
    fn an_agent_cannot_allow_itself_online() {
        // FIX-9: only the user's Settings record that agents may transcribe online. Refused
        // before anything is read or saved, so no project is needed.
        let host = super::super::tests_support::BareHost::default();
        let ctx = Ctx::new(&host, "agent", false);
        for value in [json!("on"), Value::Null] {
            let refused = call(
                &ctx,
                "settings",
                json!({ "area": "transcription", "set": { "agentsOnline": value } }),
            )
            .unwrap_err();
            assert!(refused.contains("Only the user"), "{refused}");
        }
    }

    #[test]
    fn settings_take_fields_the_current_values_leave_out() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, key) = lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        let track = with_reader(ctx.state, |reader| {
            let sequence = &reader.document().sequence;
            Ok(sequence
                .tracks
                .iter()
                .find(|t| t.kind == crate::sequence::TrackKind::Audio)
                .unwrap()
                .id
                .clone())
        })
        .unwrap();
        let mix =
            |mix: Value| json!({ "area": "audio", "set": { "tracks": { track.as_str(): mix } } });
        // No track has a mix of its own yet, so `tracks` is left out of the current settings.
        let audio = call(&ctx, "settings", json!({ "area": "audio" })).unwrap();
        assert!(!audio.contains("\"tracks\""), "{audio}");
        let set = call(&ctx, "settings", mix(json!({ "volumeDb": -6.0 }))).unwrap();
        assert!(set.contains("\"volumeDb\":-6.0"), "{set}");
        // An option set, then cleared back to unset.
        call(
            &ctx,
            "settings",
            json!({ "area": "captions", "set": { "trackId": key } }),
        )
        .unwrap();
        let cleared = call(
            &ctx,
            "settings",
            json!({ "area": "captions", "set": { "trackId": null } }),
        )
        .unwrap();
        assert!(!cleared.contains("\"trackId\""), "{cleared}");
        // Typos are still caught, inside map entries too.
        let error = call(&ctx, "settings", mix(json!({ "volumDb": -3.0 }))).unwrap_err();
        assert!(error.contains("Unknown audio setting tracks."), "{error}");
        assert!(error.contains("volumDb"), "{error}");
    }

    #[test]
    fn a_chapter_on_a_cut_word_starts_at_the_next_kept_one() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "claude-code", false);
        call(&ctx, "fillers", json!({})).unwrap(); // cuts w-1 "um"
        let set = |chapters: Value| call(&ctx, "chapters", json!({ "set": chapters }));
        let out = set(json!([
            { "title": "Hello", "atWord": "w-0" },
            { "title": "There", "atWord": "w-1" },
            { "title": "Next", "atWord": "w-4" },
        ]))
        .unwrap();
        assert!(out.starts_with("Set 3 chapters:"), "{out}");
        assert!(
            out.contains("\"There\" moved: w-1 was cut")
                && out.contains("next word kept, w-2 \"there.\""),
            "{out}"
        );
        assert_eq!(out.matches("moved:").count(), 1, "{out}");
        // Onto another chapter: that one stays, in whichever order they came.
        for list in [
            json!([{ "title": "Um", "atWord": "w-1" }, { "title": "There", "atWord": "w-2" }]),
            json!([{ "title": "There", "atWord": "w-2" }, { "title": "Um", "atWord": "w-1" }]),
        ] {
            let out = set(list).unwrap();
            assert!(out.starts_with("Set 1 chapter:"), "{out}");
            assert!(
                out.contains("Left out \"Um\"") && out.contains("where \"There\" starts"),
                "{out}"
            );
        }
        // Nothing kept after the word: left out, and alone it changes nothing.
        let now = current(&ctx).unwrap();
        let end = with_reader(ctx.state, |r| Ok(r.document().duration_us())).unwrap();
        let from = word_edited_us(&ctx, None, "w-6").unwrap() - 100_000;
        commands::project_ripple_cuts_impl(
            ctx.state,
            now.handle,
            now.revision,
            vec![commands::EditCut {
                start_us: from,
                end_us: end,
            }],
        )
        .unwrap();
        let out = set(json!([
            { "title": "Start", "atWord": "w-0" },
            { "title": "Now", "atWord": "w-6" },
        ]))
        .unwrap();
        assert!(out.starts_with("Set 1 chapter:"), "{out}");
        assert!(
            out.contains("Left out \"Now\": w-6 was cut and nothing"),
            "{out}"
        );
        let error = set(json!([{ "title": "Now", "atWord": "w-6" }])).unwrap_err();
        assert!(error.contains("No chapter was set."), "{error}");
        let kept = with_reader(ctx.state, |r| Ok(r.document().chapters.clone())).unwrap();
        assert_eq!(kept[0].title, "Start", "the chapters that were there stay");
        // Clearing them still works.
        assert!(set(json!([])).unwrap().starts_with("Set 0 chapters"));
    }

    #[test]
    fn chapters_made_before_a_later_cut_are_reported_out_of_date() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        // Chapters as the `chapters` action leaves them (its AI pass needs a key).
        let before = opened(&ctx).unwrap();
        commands::project_chapters_set_impl(
            ctx.state,
            before.handle.clone(),
            before.revision,
            vec![crate::chapters::Chapter {
                id: "c1".into(),
                source_us: 0,
                title: "Intro".into(),
                media: None,
                edited_us: None,
            }],
        )
        .unwrap();
        applied(&ctx, "chapters", &before, vec!["Made 1 chapter.".into()]).unwrap();
        let status = call(&ctx, "status", json!({})).unwrap();
        assert!(!status.contains("Chapters were made"), "{status}");

        call(&ctx, "silence", json!({})).unwrap();
        let status = call(&ctx, "status", json!({})).unwrap();
        assert!(
            status.contains("Chapters were made at revision")
                && status.contains("run `chapters` again, as the last step before export"),
            "{status}"
        );
    }

    #[test]
    fn an_agent_makes_a_short_and_sets_its_layouts() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        let made = call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Next step", "fromWord": "w-0", "toWord": "w-6", "reason": "A tip" }),
        )
        .unwrap();
        // The voice is a file, not a recording: there is no mouse data to pick layouts from.
        assert!(made.contains("Made clip clip-0 \"Next step\""), "{made}");
        assert!(made.contains("Layouts not picked"), "{made}");
        assert!(call(
            &ctx,
            "clips",
            json!({ "op": "create", "title": "Too short", "fromWord": "w-0", "toWord": "w-1" })
        )
        .unwrap_err()
        .contains("a clip is 3 s to 3 min"));

        let set = call(
            &ctx,
            "layouts",
            json!({ "short": "Next step", "op": "add", "sections": [{ "fromS": 0, "toS": 1.5, "layout": "Camera only" }] }),
        )
        .unwrap();
        assert!(
            set.contains("s1 0:00.00-0:01.50 Camera only: Camera only (100 %) (by hand)"),
            "{set}"
        );
        // A second camera section right after it plays as one piece with it: both show.
        let set = call(
            &ctx,
            "layouts",
            json!({ "short": "Next step", "op": "add", "sections": [{ "fromS": 1.5, "toS": 3, "layout": "Camera only" }] }),
        )
        .unwrap();
        assert!(!set.contains("not shown"), "{set}");
        let listed = call(&ctx, "layouts", json!({ "short": "clip-0" })).unwrap();
        assert!(
            listed.contains("base Side by side (camera first, 35 %)"),
            "{listed}"
        );
        assert!(
            listed.contains("Built-in layouts: Camera bubble"),
            "{listed}"
        );
        assert!(call(
            &ctx,
            "layouts",
            json!({ "short": "clip-0", "op": "add", "sections": [{ "fromS": 0, "toS": 1, "layout": "Nope" }] }),
        )
        .unwrap_err()
        .contains("No layout \"Nope\""));
        let cleared = call(&ctx, "layouts", json!({ "short": "clip-0", "op": "clear" })).unwrap();
        assert!(
            cleared.contains("No sections: the base shows throughout."),
            "{cleared}"
        );
    }

    #[test]
    fn subtitles_transcript_and_sound_are_saved_next_to_the_project() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        let saved = call(&ctx, "export", json!({ "file": "srt" })).unwrap();
        assert!(saved.starts_with("The video: "), "{saved}");
        let srt = std::fs::read_to_string(dir.path().join("Lesson.srt")).unwrap();
        assert!(
            srt.starts_with("1\r\n00:00:00,000 --> 00:00:01,190\r\nHello um there.\r\n\r\n2\r\n00:00:01,600 --> "),
            "{srt}"
        );
        call(&ctx, "export", json!({ "file": "md" })).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("Lesson.md")).unwrap(),
            "# Lesson\n\nHello um there. So next step now.\n"
        );
        call(&ctx, "export", json!({ "file": "wav" })).unwrap();
        let wav = std::fs::read(dir.path().join("Lesson.wav")).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav.len(), 44 + 4 * 48_000 * 4);
        // Another editor gets a folder: the cut as timeline files (no graphics here).
        call(&ctx, "export", json!({ "file": "editor" })).unwrap();
        let folder = dir.path().join("Lesson for editors");
        let fcpxml = std::fs::read_to_string(folder.join("Lesson.fcpxml")).unwrap();
        assert!(fcpxml.contains("<asset-clip"), "{fcpxml}");
        assert!(std::fs::read_to_string(folder.join("Lesson.xml"))
            .unwrap()
            .contains("<clipitem"));
        assert!(folder.join("Read me.txt").is_file());
        assert!(!folder.join("Graphics").exists());
        assert!(call(&ctx, "export", json!({ "file": "srt", "short": "x" }))
            .unwrap_err()
            .contains("No shorts or clips yet"));
    }

    #[test]
    fn a_project_is_created_and_exported() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let (host, _) = lesson(dir.path());
        let ctx = Ctx::new(&host, "agent", false);
        let out = dir.path().join("lesson.mp4");
        let exported = call(
            &ctx,
            "export",
            json!({ "destination": out.to_string_lossy(), "settings": { "width": 640, "height": 360 } }),
        )
        .unwrap();
        assert!(
            exported.starts_with("Exported 640x360 h264 to"),
            "{exported}"
        );
        // The finished file is checked by itself, and says what it found.
        assert!(exported.contains("The file check found"), "{exported}");
        assert!(out.metadata().unwrap().len() > 0);
        assert!(call(&ctx, "export_status", json!({}))
            .unwrap()
            .contains("done"));
        // The whole video at 9:16, named after the project beside it.
        let vertical = call(
            &ctx,
            "export",
            json!({ "vertical": true, "settings": { "width": 1280, "height": 720 } }),
        )
        .unwrap();
        assert!(
            vertical.starts_with("Exported the 9:16 version, 720x1280, to"),
            "{vertical}"
        );
        assert!(
            dir.path().join("Lesson (vertical).mp4").is_file(),
            "{vertical}"
        );
        // What changed since the video went out (DLV-6): the 9:16 version is not the video.
        let changes = |ctx: &Ctx| call(ctx, "export_status", json!({ "changes": true })).unwrap();
        assert!(
            changes(&ctx).starts_with("Nothing changed"),
            "{}",
            changes(&ctx)
        );
        let (handle, revision) = with_reader(ctx.state, |r| {
            Ok((r.summary.project_handle.clone(), r.document().revision))
        })
        .unwrap();
        let cut = commands::EditCut {
            start_us: 1_000_000,
            end_us: 1_500_000,
        };
        commands::project_ripple_cuts_impl(ctx.state, handle, revision, vec![cut]).unwrap();
        let listed = changes(&ctx);
        assert!(listed.contains("\n- 0:01.0 Cut 0.5 s"), "{listed}");
        assert!(
            call(&ctx, "export", json!({ "settings": { "widht": 640 } }))
                .unwrap_err()
                .contains("Unknown export setting widht")
        );

        let made = call(
            &ctx,
            "create",
            json!({ "name": "Second", "location": dir.path().to_string_lossy() }),
        )
        .unwrap();
        assert!(made.contains("Project \"Second\", revision"), "{made}");
        // A recording that doesn't open leaves no folder behind to take the name.
        let broken = dir.path().join("broken.aero");
        std::fs::create_dir_all(&broken).unwrap();
        std::fs::write(broken.join("manifest.json"), "{}").unwrap();
        let refused = call(
            &ctx,
            "create",
            json!({ "name": "Third", "recording": broken.to_string_lossy(),
                    "location": dir.path().to_string_lossy() }),
        )
        .unwrap_err();
        assert!(refused.contains("not made"), "{refused}");
        assert!(!dir.path().join("Third").exists());
        assert!(call(&ctx, "fillers", json!({}))
            .unwrap_err()
            .contains("Nothing is transcribed yet"));
    }

    #[test]
    fn no_mouse_data_is_said_plainly_when_no_zoom_is_suggested() {
        let missing = vec![
            "No telemetry geometry file".to_string(),
            "No telemetry events file".to_string(),
        ];
        let said = no_zoom_reasons(missing);
        assert_eq!(said.len(), 1);
        assert!(said[0].contains("no mouse or key data") && said[0].contains("`op: create`"));
        let other = vec!["No zoom interest; telemetry is empty".to_string()];
        assert_eq!(no_zoom_reasons(other.clone()), other);
    }
}
