//! Transcription commands. Transcripts are per audio track and stored in the project folder;
//! word deletions and suggestions become ordinary ripple cuts on the edit document.
use super::AppState;
use crate::project::reader::SegmentSummary;
use crate::project::OpenedProject;
use crate::transcript::edit;
use crate::transcript::elevenlabs::ScribeTranscriber;
use crate::transcript::parakeet::{self, ParakeetTranscriber};
use crate::transcript::provider::transcribe_segments;
use crate::transcript::settings::{self, config_dir};
use crate::transcript::{
    store, Language, ProviderKind, SpokenLanguage, TranscriptCutSuggestion, TranscriptSettings,
    TranscriptSettingsView, TranscriptView, TranscriptionProgress,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

/// One transcription or model download at a time; `cancel` stops whichever is running.
#[derive(Default)]
pub struct TranscriptState {
    pub running: Mutex<Option<String>>,
    /// Shared with AI clients so Cancel also stops a request waiting on the network.
    pub cancel: std::sync::Arc<AtomicBool>,
}

struct RunGuard<'a>(&'a TranscriptState);

impl<'a> RunGuard<'a> {
    fn start(state: &'a TranscriptState, what: String) -> Result<Self, String> {
        let mut running = state.running.lock();
        if let Some(current) = running.as_ref() {
            return Err(format!("Already busy: {current}"));
        }
        *running = Some(what);
        state.cancel.store(false, Ordering::SeqCst);
        Ok(Self(state))
    }
}

impl Drop for RunGuard<'_> {
    fn drop(&mut self) {
        *self.0.running.lock() = None;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TranscriptRunResult {
    pub view: TranscriptView,
    pub diagnostics: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadProgress {
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
}

struct TrackContext {
    root: PathBuf,
    segments: Vec<SegmentSummary>,
}

/// The sound stream (`<asset>.<stream>`) to transcribe, over its own time.
fn audio_track(
    state: &AppState,
    project_handle: &str,
    track_id: &str,
) -> Result<TrackContext, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    super::require_handle(reader, project_handle)?;
    let ctx = super::sound_context(reader, track_id, false)?;
    Ok(TrackContext {
        root: ctx.root,
        segments: ctx.segments,
    })
}

fn current_view(
    state: &AppState,
    project_handle: &str,
    track_id: &str,
    short: Option<&str>,
) -> Result<Option<TranscriptView>, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    super::require_handle(reader, project_handle)?;
    let Some(mut transcript) = store::load_transcript(reader.root(), track_id)? else {
        return Ok(None);
    };
    if let Some(short) = short.and_then(|id| reader.document().shorts.iter().find(|s| s.id == id)) {
        crate::shorts::overlay_caption_marks(short, &mut transcript);
    }
    Ok(Some(edit::view(
        &transcript,
        &transcript_clock(reader, track_id, short)?,
        reader.history().current.revision,
    )))
}

/// The short whose own timeline a sound's words are placed on and cut from: `short` when it
/// names one, else the take short the sound is the voice of (it plays only there), else none.
fn target_short<'a>(
    document: &'a crate::project::revision::EditDocument,
    key: &str,
    short: Option<&str>,
) -> Option<&'a crate::shorts::Short> {
    short
        .and_then(|id| document.shorts.iter().find(|s| s.id == id))
        .or_else(|| crate::shorts::take_short_of(document, key))
}

/// Where a sound's words play: a short's own timeline (see [`target_short`]), else the
/// video's.
fn transcript_clock(
    reader: &crate::project::ProjectReader,
    key: &str,
    short: Option<&str>,
) -> Result<crate::timeline::TimelineMapper, String> {
    let document = &reader.history().current;
    match target_short(document, key, short) {
        Some(short) => crate::shorts::short_timeline(document, short)?.transcript_clock(key),
        None => document.transcript_clock(key),
    }
}

/// Playback keeps its own copy of the captions; rebuild it after the transcript changes.
pub(crate) fn refresh_playback(state: &AppState) {
    let opened = state.opened_project.lock();
    if let Some(reader) = opened.as_ref() {
        let document = &reader.history().current;
        let mut playback = state.playback.lock();
        // A short in focus shows captions by its own setting, whatever the video's.
        let short_captions = playback
            .short_focus()
            .and_then(|id| document.shorts.iter().find(|s| s.id == id))
            .is_some_and(|short| short.layout.captions);
        if document.captions.enabled || short_captions {
            let _ = playback.apply_document(document);
        }
    }
}

/// Loads, changes and saves the transcript of `track_id` in the open project.
fn modify_transcript<T>(
    state: &AppState,
    project_handle: &str,
    track_id: &str,
    change: impl FnOnce(&mut crate::transcript::Transcript) -> Result<T, String>,
) -> Result<T, String> {
    modify_transcript_noticing(state, project_handle, track_id, change).map(|(out, _)| out)
}

/// [`modify_transcript`], and the names it newly asks the user to add to the channel's names
/// list: words the change wrote that read like a name (NAM-1).
fn modify_transcript_noticing<T>(
    state: &AppState,
    project_handle: &str,
    track_id: &str,
    change: impl FnOnce(&mut crate::transcript::Transcript) -> Result<T, String>,
) -> Result<(T, Vec<String>), String> {
    let _guard = state.command_lock.lock();
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    super::require_handle(reader, project_handle)?;
    let mut transcript =
        store::load_transcript(reader.root(), track_id)?.ok_or("Transcribe this track first")?;
    let before = transcript.words.clone();
    let out = change(&mut transcript)?;
    store::save_transcript(reader.root(), &transcript)?;
    let found = crate::names::noticed(&before, &transcript.words);
    let asked = if found.is_empty() {
        Vec::new()
    } else {
        crate::names::notice(&config_dir(), reader.root(), found)
    };
    Ok((out, asked))
}

pub fn transcript_settings_get_impl() -> TranscriptSettingsView {
    settings::settings_view(&config_dir())
}

pub fn transcript_settings_set_impl(
    mut new_settings: TranscriptSettings,
) -> Result<TranscriptSettingsView, String> {
    let dir = config_dir();
    // The app stamps when the user allowed agents online: any value turns it on, and the
    // date it was first turned on stays.
    new_settings.agents_online = match (
        new_settings.agents_online,
        settings::load_settings(&dir).agents_online,
    ) {
        (None, _) => None,
        (Some(_), Some(since)) => Some(since),
        (Some(_), None) => {
            Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        }
    };
    settings::save_settings(&dir, &new_settings)?;
    Ok(settings::settings_view(&dir))
}

pub fn transcript_set_api_key_impl(key: String) -> Result<TranscriptSettingsView, String> {
    let dir = config_dir();
    settings::set_api_key(&dir, &key)?;
    Ok(settings::settings_view(&dir))
}

/// The words of `track_id` where they play: in `short`'s own timeline when one is named.
pub fn transcript_get_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    short: Option<String>,
) -> Result<Option<TranscriptView>, String> {
    current_view(state, &project_handle, &track_id, short.as_deref())
}

/// What a transcription runs with instead of the saved settings (an agent's choice).
#[derive(Clone, Copy, Debug, Default)]
pub struct TranscribeWith {
    /// Parakeet, or the online route to try first. `None`: the saved provider.
    pub provider: Option<ProviderKind>,
    /// `None`: the saved language.
    pub language: Option<SpokenLanguage>,
}

pub fn transcript_run_impl(
    state: &AppState,
    transcripts: &TranscriptState,
    project_handle: String,
    track_id: String,
    with: TranscribeWith,
    progress: &mut dyn FnMut(TranscriptionProgress),
) -> Result<TranscriptRunResult, String> {
    let _run = RunGuard::start(transcripts, format!("transcribing {track_id}"))?;
    let ctx = audio_track(state, &project_handle, &track_id)?;
    let job = crate::jobs::start(
        crate::jobs::Task::new(
            "transcribe",
            "Writing down what is said",
            "For the transcript, the captions and cutting by words.",
        )
        .cancelled_by(transcripts.cancel.clone()),
    );
    let progress = &mut |p: TranscriptionProgress| {
        job.progress(p.fraction as f32, Some(&p.message));
        progress(p);
    };
    let dir = config_dir();
    let mut config = settings::load_settings(&dir);
    config.provider = with.provider.unwrap_or(config.provider);
    // A video of a channel is spoken in the channel's language, unless the call says another.
    config.language = with
        .language
        .or_else(|| crate::channels::language_of(&dir, &ctx.root))
        .unwrap_or(config.language);
    config.validate()?;
    add_project_names(&dir, &ctx.root, &mut config.keyterms);
    let spoken = config.language.fixed();
    let mut output = if config.provider == ProviderKind::Parakeet {
        progress(TranscriptionProgress {
            track_id: track_id.clone(),
            fraction: 0.0,
            message: "Loading the Parakeet model".into(),
        });
        let mut transcriber =
            ParakeetTranscriber::new(config.parakeet_model, &config.parakeet_dir())?;
        transcribe_segments(
            &mut transcriber,
            &ctx.root,
            &track_id,
            &ctx.segments,
            &transcripts.cancel,
            progress,
        )?
    } else {
        transcribe_online(&dir, &config, &ctx, &track_id, transcripts, progress)?
    };
    // Cancel pressed while the last chunk finished keeps the transcript there was.
    if transcripts.cancel.load(Ordering::SeqCst) {
        return Err("Transcription cancelled".into());
    }
    let language = settled_language(
        spoken,
        output.transcript.language.as_deref(),
        &mut output.diagnostics,
    );
    // Every later pass (fillers, retakes, AI review) reads the language from here.
    output.transcript.language = language;
    let respelled = crate::transcript::vocabulary::apply(
        &mut output.transcript.words,
        &config.keyterms,
        config.provider == ProviderKind::Parakeet,
    );
    if !respelled.is_empty() {
        output
            .diagnostics
            .push(format!("Key terms respelled: {}.", respelled.join(", ")));
    }
    {
        let _guard = state.command_lock.lock();
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        super::require_handle(reader, &project_handle)?;
        if reader.root() != ctx.root {
            return Err("The project changed during transcription".into());
        }
        store::save_transcript(reader.root(), &output.transcript)?;
    }
    refresh_playback(state);
    let view = current_view(state, &project_handle, &track_id, None)?
        .ok_or("The transcript was saved but could not be read back")?;
    Ok(TranscriptRunResult {
        view,
        diagnostics: output.diagnostics,
    })
}

/// The channel's names list and the script's names are spelled their way in this project;
/// the user's own terms come first. A script that can't be read is no reason not to
/// transcribe.
fn add_project_names(dir: &std::path::Path, root: &std::path::Path, keyterms: &mut Vec<String>) {
    let script_names = crate::script::load(root)
        .ok()
        .flatten()
        .map(|s| crate::script::names(&s))
        .unwrap_or_default();
    for name in crate::names::of_project(dir, root)
        .into_iter()
        .chain(script_names)
    {
        if keyterms.len() < 100 && !keyterms.contains(&name) {
            keyterms.push(name);
        }
    }
}

/// Reads a word transcript made in another tool (FTG-5) as the transcript of sound
/// `track_id`, replacing the one there was. The file's times count from the sound's start.
pub fn transcript_import_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    path: &std::path::Path,
) -> Result<TranscriptRunResult, String> {
    use std::io::Read;
    let ctx = audio_track(state, &project_handle, &track_id)?;
    let file =
        std::fs::File::open(path).map_err(|e| format!("Can't open {}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(crate::transcript::import::MAX_IMPORT_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > crate::transcript::import::MAX_IMPORT_BYTES {
        return Err("The transcript file is too big".into());
    }
    let text = String::from_utf8_lossy(&bytes);
    let first = ctx.segments.iter().map(|s| s.start_us).min().unwrap_or(0);
    let last = ctx.segments.iter().map(|s| s.end_us).max().unwrap_or(0);
    let length = last.saturating_sub(first);
    let imported = crate::transcript::import::parse(&text, length)?;
    let mut diagnostics = imported.notes;
    let total = imported.words.len();
    let words: Vec<_> = imported
        .words
        .into_iter()
        .filter(|w| length == 0 || w.source_start_us < length)
        .map(|mut w| {
            w.source_start_us += first;
            w.source_end_us = (w.source_end_us + first)
                .min(first + length.max(1))
                .max(w.source_start_us);
            w
        })
        .collect();
    if words.is_empty() {
        return Err(
            "Every word in the file starts after this sound ends: is it for another recording?"
                .into(),
        );
    }
    let late = total - words.len();
    if late > 0 {
        diagnostics.push(format!(
            "{} after the sound ends and {} left out: check the file is for this recording.",
            if late == 1 {
                "1 word starts".to_string()
            } else {
                format!("{late} words start")
            },
            if late == 1 { "was" } else { "were" }
        ));
    }
    let model = path
        .file_name()
        .map(|n| n.to_string_lossy().chars().take(120).collect())
        .unwrap_or_default();
    // Greek subtitles that name no language are Greek, so every later pass reads them so.
    let language = crate::transcript::import::language(imported.language.as_deref(), &words);
    let mut transcript = crate::transcript::Transcript::new(
        track_id.clone(),
        ProviderKind::Imported,
        model,
        language,
        words,
    );
    // Names are spelled as the names list, the script and the key terms have them, as after
    // a transcription.
    let dir = config_dir();
    let mut terms = settings::load_settings(&dir).keyterms;
    add_project_names(&dir, &ctx.root, &mut terms);
    let respelled = crate::transcript::vocabulary::apply(&mut transcript.words, &terms, false);
    if !respelled.is_empty() {
        diagnostics.push(format!("Key terms respelled: {}.", respelled.join(", ")));
    }
    {
        let _guard = state.command_lock.lock();
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        super::require_handle(reader, &project_handle)?;
        if reader.root() != ctx.root {
            return Err("The project changed during the import".into());
        }
        store::save_transcript(reader.root(), &transcript)?;
    }
    refresh_playback(state);
    let view = current_view(state, &project_handle, &track_id, None)?
        .ok_or("The transcript was saved but could not be read back")?;
    Ok(TranscriptRunResult { view, diagnostics })
}

/// The language a new transcript keeps. Scribe says what it heard: with a set language, a
/// mismatch means the setting is probably wrong for this recording; on auto, what it heard is
/// the language.
fn settled_language(
    spoken: Option<Language>,
    heard_code: Option<&str>,
    diagnostics: &mut Vec<String>,
) -> Option<String> {
    let heard = heard_code.and_then(Language::from_code);
    match (spoken, heard) {
        (Some(spoken), Some(heard)) if heard != spoken => {
            diagnostics.push(format!(
                "The language is set to {}, but Scribe heard {}: check the language in \
                 transcription settings",
                spoken.label(),
                heard.label()
            ));
            Some(spoken.code().to_string())
        }
        (Some(spoken), _) => Some(spoken.code().to_string()),
        (None, Some(heard)) => {
            diagnostics.push(format!("Detected {}.", heard.label()));
            Some(heard.code().to_string())
        }
        // A language the passes have no rules for: kept as Scribe gave it (they use English's).
        // A muffled or robotic voice can be heard as the wrong one, spelled in its alphabet.
        (None, None) => {
            if let Some(code) = heard_code.filter(|c| !c.trim().is_empty()) {
                diagnostics.push(format!(
                    "Scribe heard a language AeroEdits has no rules for ({code}), so the \
                     passes use English rules. If it is English or Greek, set the language and \
                     transcribe again."
                ));
            }
            heard_code.map(str::to_string)
        }
    }
}

/// Transcribes online: the saved route first (ElevenLabs by default), then the other one when
/// the first has no key or fails, such as when its account is out of credits.
fn transcribe_online(
    dir: &std::path::Path,
    config: &TranscriptSettings,
    ctx: &TrackContext,
    track_id: &str,
    transcripts: &TranscriptState,
    progress: &mut dyn FnMut(TranscriptionProgress),
) -> Result<crate::transcript::provider::TranscriptionOutput, String> {
    let order = match config.provider {
        ProviderKind::OpenRouter => [ProviderKind::OpenRouter, ProviderKind::ElevenLabs],
        _ => [ProviderKind::ElevenLabs, ProviderKind::OpenRouter],
    };
    let language = config.language.fixed().map(|l| l.code().to_string());
    let mut failed: Vec<String> = Vec::new();
    for route in order {
        let transcriber = match route {
            ProviderKind::ElevenLabs => settings::api_key(dir).map(|(key, _)| {
                ScribeTranscriber::new(
                    key,
                    Some(config.scribe_model.clone()),
                    language.clone(),
                    config.keyterms.clone(),
                )
            }),
            _ => settings::openrouter_key(dir).map(|(key, _)| {
                ScribeTranscriber::via_openrouter(key, language.clone(), config.keyterms.clone())
            }),
        };
        let Some(transcriber) = transcriber else {
            continue;
        };
        let mut transcriber = transcriber?.with_cancel(transcripts.cancel.clone());
        match transcribe_segments(
            &mut transcriber,
            &ctx.root,
            track_id,
            &ctx.segments,
            &transcripts.cancel,
            progress,
        ) {
            Ok(mut output) => {
                // OpenRouter says what each chunk cost; ElevenLabs doesn't (unknown).
                let seconds: u64 = ctx
                    .segments
                    .iter()
                    .map(|s| s.end_us.saturating_sub(s.start_us))
                    .sum::<u64>()
                    / 1_000_000;
                crate::spend::record(
                    &ctx.root,
                    "Transcription",
                    match route {
                        ProviderKind::ElevenLabs => "ElevenLabs",
                        _ => "OpenRouter",
                    },
                    output.cost_usd,
                    &format!("{seconds} s of audio"),
                );
                if !failed.is_empty() {
                    output.diagnostics.insert(
                        0,
                        format!(
                            "{}, so {} transcribed it.",
                            failed.join("; "),
                            route.label()
                        ),
                    );
                }
                return Ok(output);
            }
            Err(error) if transcripts.cancel.load(Ordering::SeqCst) => return Err(error),
            Err(error) => failed.push(format!("{} failed ({error})", route.label())),
        }
    }
    Err(if failed.is_empty() {
        "Add an ElevenLabs or OpenRouter API key in transcription settings to transcribe online"
            .into()
    } else {
        failed.join("; ")
    })
}

pub fn transcript_cancel_impl(transcripts: &TranscriptState) {
    transcripts.cancel.store(true, Ordering::SeqCst);
}

pub fn transcript_suggestions_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    short: Option<String>,
) -> Result<Vec<TranscriptCutSuggestion>, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    super::require_handle(reader, &project_handle)?;
    let transcript =
        store::load_transcript(reader.root(), &track_id)?.ok_or("Transcribe this track first")?;
    let found = edit::suggestions(
        &transcript,
        &transcript_clock(reader, &track_id, short.as_deref())?,
    );
    let short = target_short(reader.document(), &track_id, short.as_deref());
    Ok(crate::proposals::with_agent_suggestions(
        reader,
        &transcript,
        &track_id,
        short.map(|s| s.id.as_str()),
        found,
    ))
}

pub fn transcript_set_word_text_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    word_id: String,
    text: String,
    short: Option<String>,
) -> Result<TranscriptView, String> {
    modify_transcript(state, &project_handle, &track_id, |t| {
        t.set_word_text(&word_id, &text)
    })?;
    refresh_playback(state);
    current_view(state, &project_handle, &track_id, short.as_deref())?
        .ok_or_else(|| "Transcript disappeared".into())
}

/// Sets the text of several words in one load and save: all of them, or none when one fails.
/// Returns the names it asked the user to add to the channel's list.
pub fn transcript_set_words_text_impl(
    state: &AppState,
    project_handle: &str,
    track_id: &str,
    fixes: &[(String, String)],
) -> Result<Vec<String>, String> {
    let ((), asked) = modify_transcript_noticing(state, project_handle, track_id, |t| {
        fixes
            .iter()
            .try_for_each(|(word_id, text)| t.set_word_text(word_id, text))
    })?;
    refresh_playback(state);
    Ok(asked)
}

/// Takes the punctuation off every word of the transcript (captions follow).
pub fn transcript_strip_punctuation_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    short: Option<String>,
) -> Result<TranscriptView, String> {
    modify_transcript(state, &project_handle, &track_id, |t| {
        if t.strip_punctuation() == 0 {
            return Err("There is no punctuation to remove".into());
        }
        Ok(())
    })?;
    refresh_playback(state);
    current_view(state, &project_handle, &track_id, short.as_deref())?
        .ok_or_else(|| "Transcript disappeared".into())
}

pub fn transcript_dismiss_suggestions_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    ids: Vec<String>,
    dismissed: bool,
    short: Option<String>,
) -> Result<Vec<TranscriptCutSuggestion>, String> {
    modify_transcript(state, &project_handle, &track_id, |t| {
        t.set_dismissed(&ids, dismissed)
    })?;
    transcript_suggestions_impl(state, project_handle, track_id, short)
}

pub fn transcript_cut_words_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    track_id: String,
    word_ids: Vec<String>,
) -> Result<OpenedProject, String> {
    transcript_cut_words_checked_impl(
        state,
        project_handle,
        expected_revision,
        track_id,
        word_ids,
        None,
        None,
    )
}

pub fn transcript_cut_words_checked_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    track_id: String,
    word_ids: Vec<String>,
    expected_word_stamp: Option<String>,
    short: Option<String>,
) -> Result<OpenedProject, String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    super::require_handle(reader, &project_handle)?;
    if reader.history().current.revision != expected_revision {
        return Err("Stale edit revision".into());
    }
    let (ranges, short) = word_cut_ranges(
        reader,
        &track_id,
        &word_ids,
        expected_word_stamp.as_ref(),
        short.as_deref(),
    )?;
    super::edit_sequence_locked(
        state,
        reader,
        expected_revision,
        &crate::sequence::edit::SequenceEdit::DeleteRange {
            ranges,
            ripple: Some(true),
        },
        short.as_deref(),
    )
}

/// The timeline ranges that cutting `word_ids` of `track_id` takes, and the short whose
/// timeline they are on (a short's words, a take's too, are cut from its own). Every track
/// loses the same time, so pictures and sound elsewhere stay in step with the words.
fn word_cut_ranges(
    reader: &crate::project::ProjectReader,
    track_id: &str,
    word_ids: &[String],
    expected_word_stamp: Option<&String>,
    short: Option<&str>,
) -> Result<(Vec<crate::zoom::EditedRange>, Option<String>), String> {
    let transcript =
        store::load_transcript(reader.root(), track_id)?.ok_or("Transcribe this track first")?;
    if expected_word_stamp
        .is_some_and(|stamp| transcript.dependency().word_stamp.as_ref() != Some(stamp))
    {
        return Err("The transcript changed. Review the words again before cutting.".into());
    }
    let cuts = edit::word_cuts(
        &transcript,
        word_ids,
        &transcript_clock(reader, track_id, short)?,
    )?;
    let short = target_short(reader.document(), track_id, short).map(|s| s.id.clone());
    let ranges = cuts
        .into_iter()
        .map(|(start_us, end_us)| crate::zoom::EditedRange { start_us, end_us })
        .collect();
    Ok((ranges, short))
}

/// The fillers pass's cut: `word_ids` with the blips they leave, one undo step. With `apply`
/// false nothing changes. Gives the time the words take and the blips.
pub fn transcript_cut_words_pass_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    track_id: String,
    word_ids: Vec<String>,
    short: Option<String>,
    apply: bool,
) -> Result<(u64, Vec<crate::zoom::EditedRange>), String> {
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    super::require_handle(reader, &project_handle)?;
    if reader.history().current.revision != expected_revision {
        return Err("Stale edit revision".into());
    }
    let (ranges, short) = word_cut_ranges(reader, &track_id, &word_ids, None, short.as_deref())?;
    let cut: u64 = ranges.iter().map(|r| r.end_us - r.start_us).sum();
    let blips = match apply {
        true => {
            super::cut_pass_locked(
                state,
                reader,
                expected_revision,
                ranges,
                short.as_deref(),
                None,
            )?
            .1
        }
        false => super::pass_blips(reader, short.as_deref(), &ranges, None)?,
    };
    Ok((cut, blips))
}

/// Downloads the Parakeet model; with `model` `gpu` the NVIDIA GPU pack (CUDA and cuDNN),
/// `llm` the local review model.
pub fn transcript_download_model_impl(
    transcripts: &TranscriptState,
    model: Option<&str>,
    progress: &mut dyn FnMut(ModelDownloadProgress),
) -> Result<TranscriptSettingsView, String> {
    let model = model.unwrap_or("parakeet");
    let what = match model {
        "parakeet" => "downloading the Parakeet model",
        "gpu" => "downloading the NVIDIA GPU pack",
        "llm" => "downloading the local model",
        other => return Err(format!("Unknown model {other}")),
    };
    let _run = RunGuard::start(transcripts, what.into())?;
    let job = crate::jobs::start(
        crate::jobs::Task::new(
            "download model",
            format!("{}{}", what[..1].to_uppercase(), &what[1..]),
            "Once; it stays on this computer.",
        )
        .cancelled_by(transcripts.cancel.clone()),
    );
    let dir = config_dir();
    let mut report = |bytes_done: u64, bytes_total: Option<u64>| {
        if let Some(total) = bytes_total.filter(|t| *t > 0) {
            job.progress((bytes_done as f64 / total as f64) as f32, None);
        }
        progress(ModelDownloadProgress {
            bytes_done,
            bytes_total,
        })
    };
    match model {
        "gpu" => {
            if !crate::cuda::wanted() {
                return Err(
                    "This build does not use CUDA, so it has no use for the GPU pack".into(),
                );
            }
            crate::cuda::download(
                &crate::cuda::default_dir(),
                &transcripts.cancel,
                &mut report,
            )?
        }
        "llm" => crate::ai::local::download(
            &crate::ai::local::default_dir(),
            &transcripts.cancel,
            &mut report,
        )?,
        _ => {
            let config = settings::load_settings(&dir);
            parakeet::download_model(
                config.parakeet_model,
                &config.parakeet_dir(),
                &transcripts.cancel,
                &mut report,
            )?;
        }
    }
    Ok(settings::settings_view(&dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_language_without_rules_is_kept_and_said() {
        let mut said = Vec::new();
        // A robotic Greek voice that Scribe heard as Esperanto.
        assert_eq!(
            settled_language(None, Some("epo"), &mut said).as_deref(),
            Some("epo")
        );
        assert!(
            said[0].contains("(epo)") && said[0].contains("set the language"),
            "{said:?}"
        );
        said.clear();
        assert_eq!(
            settled_language(None, Some("ell"), &mut said).as_deref(),
            Some("el")
        );
        assert_eq!(said, ["Detected Greek."]);
        said.clear();
        let set = settled_language(Some(Language::Greek), Some("epo"), &mut said);
        assert_eq!((set.as_deref(), said.len()), (Some("el"), 0));
        assert_eq!(settled_language(None, None, &mut said), None);
        assert!(said.is_empty());
    }

    #[test]
    fn only_one_job_runs_at_a_time() {
        let state = TranscriptState::default();
        let guard = RunGuard::start(&state, "a".into()).unwrap();
        assert!(RunGuard::start(&state, "b".into()).is_err());
        drop(guard);
        assert!(RunGuard::start(&state, "b".into()).is_ok());
    }

    fn lines(lines: &[&[&str]]) -> Vec<CaptionCueView> {
        lines
            .iter()
            .map(|words| CaptionCueView {
                track_id: "mic".into(),
                start_us: 0,
                end_us: 1,
                text: words.join(" "),
                word_ids: words.iter().map(|w| w.to_string()).collect(),
                word_starts_us: vec![0; words.len()],
                emphasis: None,
                under_graphic: false,
                counts: Default::default(),
                key: false,
            })
            .collect()
    }

    #[test]
    fn caption_changes_count_what_changed_on_screen() {
        let counts = |before: &[&[&str]], after: &[&[&str]]| {
            let c = caption_changes(&lines(before), &lines(after));
            (c.split, c.joined, c.hidden)
        };
        let before: &[&[&str]] = &[&["a", "b", "c"], &["d", "e"], &["f"]];
        assert_eq!(counts(before, before), (0, 0, 0));
        // A split, and a join.
        assert_eq!(
            counts(before, &[&["a"], &["b", "c"], &["d", "e"], &["f"]]),
            (1, 0, 0)
        );
        assert_eq!(
            counts(before, &[&["a", "b", "c"], &["d", "e", "f"]]),
            (0, 1, 0)
        );
        // Max words moved a word over: one break gone, one made.
        assert_eq!(
            counts(before, &[&["a", "b"], &["c", "d", "e"], &["f"]]),
            (1, 1, 0)
        );
        // Hiding a line's first word or a whole line splits and joins nothing.
        assert_eq!(
            counts(before, &[&["a", "b", "c"], &["e"], &["f"]]),
            (0, 0, 1)
        );
        assert_eq!(counts(before, &[&["a", "b", "c"], &["f"]]), (0, 0, 2));
        // A line that plays twice counts each time.
        let twice: &[&[&str]] = &[&["a", "b"], &["a", "b"]];
        assert_eq!(counts(twice, &[&["a"], &["b"], &["a"], &["b"]]), (2, 0, 0));
    }
}

pub fn ai_settings_get_impl() -> crate::ai::AiSettingsView {
    crate::ai::settings_view(&config_dir())
}

pub fn ai_settings_set_impl(
    new_settings: crate::ai::AiSettings,
) -> Result<crate::ai::AiSettingsView, String> {
    let dir = config_dir();
    crate::ai::save_settings(&dir, &new_settings)?;
    Ok(crate::ai::settings_view(&dir))
}

pub fn ai_set_api_key_impl(
    provider: crate::ai::AiProvider,
    key: String,
) -> Result<crate::ai::AiSettingsView, String> {
    let dir = config_dir();
    crate::secrets::set(&dir, provider.key_spec(), &key)?;
    Ok(crate::ai::settings_view(&dir))
}

/// Reviews the kept words for fillers and retakes with `engine` (the settings' choice when
/// `None`) and stores the spans it finds with the transcript. The cloud review reads every
/// word; the local model reads only the windows the local pass flagged. Returns the merged
/// suggestion list. With `short`, the words that short keeps (a take's own timeline).
pub fn transcript_ai_suggest_impl(
    state: &AppState,
    transcripts: &TranscriptState,
    project_handle: String,
    track_id: String,
    engine: Option<crate::ai::FillerEngine>,
    short: Option<String>,
    progress: &mut dyn FnMut(TranscriptionProgress),
) -> Result<Vec<TranscriptCutSuggestion>, String> {
    use crate::ai::client::JsonModel;
    use crate::ai::{local, FillerEngine};
    let dir = config_dir();
    let engine = engine.unwrap_or_else(|| {
        let settings = crate::ai::load_settings(&dir);
        // The cloud review without a key: the local model stands in when it is downloaded.
        let provider = crate::ai::provider_in_use(&dir, &settings);
        let keyless = crate::secrets::get(&dir, provider.key_spec()).is_none();
        match settings.filler_engine {
            FillerEngine::Cloud if keyless && local::ready() => FillerEngine::Local,
            chosen => chosen,
        }
    });
    // Missing settings, key or model fail here, before the job slot or the project is touched.
    let client = match engine {
        FillerEngine::Cloud => {
            Some(crate::ai::client_from_settings(&dir)?.with_cancel(transcripts.cancel.clone()))
        }
        FillerEngine::Local => {
            if !local::compiled_in() {
                return Err("This build of Aero Studio does not include the local model".into());
            }
            if !local::present(&local::default_dir()) {
                return Err(
                    "Download the local model first: Transcription and AI settings, Local review"
                        .into(),
                );
            }
            None
        }
    };
    let _run = RunGuard::start(transcripts, format!("AI review of {track_id}"))?;
    let (root, dependency, words, language, plan) = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        super::require_handle(reader, &project_handle)?;
        let transcript = store::load_transcript(reader.root(), &track_id)?
            .ok_or("Transcribe this track first")?;
        let mapper = transcript_clock(reader, &track_id, short.as_deref())?;
        let kept: Vec<&crate::transcript::TranscriptWord> = transcript
            .words
            .iter()
            .filter(|w| w.kind == crate::transcript::WordKind::Word && edit::kept(w, &mapper))
            .collect();
        let plan = (engine == FillerEngine::Local).then(|| {
            let (_, settled) = settled_by_rules(&transcript, &mapper, &kept);
            crate::ai::candidates::plan(&kept, &settled)
        });
        (
            reader.root().to_path_buf(),
            transcript.dependency(),
            kept.into_iter().cloned().collect::<Vec<_>>(),
            crate::transcript::Language::of(&transcript),
            plan,
        )
    };
    // No lock is held while the model reads.
    let refs: Vec<&crate::transcript::TranscriptWord> = words.iter().collect();
    let label = match engine {
        FillerEngine::Cloud => "AI review",
        FillerEngine::Local => "Local AI review",
    };
    let mut report = |fraction: f32| {
        progress(TranscriptionProgress {
            track_id: track_id.clone(),
            fraction: fraction as f64,
            message: format!("{label} {}%", (fraction * 100.0).round()),
        })
    };
    let keep_going = || !transcripts.cancel.load(Ordering::SeqCst);
    let (spans, model) = match (client, plan) {
        (Some(mut client), _) => {
            let found =
                crate::ai::fillers::detect(&mut client, language, &refs, &mut report, &keep_going);
            // Paid for even when the pass then fails or is cancelled.
            let provider = client.provider_label();
            crate::spend::record_pass(&root, "AI review", provider, client.spent(), &track_id);
            (found?, client.describe())
        }
        (None, Some(plan)) => {
            report(0.0);
            let mut model = local::LocalModel::load(&local::default_dir())?
                .with_cancel(transcripts.cancel.clone());
            let spans = if refs.is_empty() {
                Vec::new()
            } else {
                crate::ai::fillers::detect_candidates(
                    &mut model,
                    language,
                    &refs,
                    &plan,
                    &mut report,
                    &keep_going,
                )?
            };
            (spans, model.describe())
        }
        (None, None) => return Err("No AI review was set up".into()),
    };
    modify_transcript(state, &project_handle, &track_id, |t| {
        if t.dependency() != dependency {
            return Err(
                "The track was transcribed again during the AI review; run it again".into(),
            );
        }
        t.ai_suggestions = spans;
        t.ai_model = Some(model);
        Ok(())
    })?;
    transcript_suggestions_impl(state, project_handle, track_id, short)
}

/// The model name an in-house review is stored under (the connected agent's own name follows).
pub const IN_HOUSE: &str = "in-house";

/// One page of the kept words for an in-house filler and retake review: the connected agent
/// reads them itself instead of the app sending them to OpenRouter or OpenAI.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPage {
    pub page: usize,
    pub pages: usize,
    /// Kept words in all.
    pub words: usize,
    /// Words as `[index]word`, pauses as `(pause 1.2s)`; indexes count over all pages.
    pub text: String,
    /// Names these kept words: the review is saved against it.
    pub stamp: String,
    /// What is spoken: the review criteria follow it.
    pub language: crate::transcript::Language,
}

fn kept_words(
    state: &AppState,
    project_handle: &str,
    track_id: &str,
    short: Option<&str>,
) -> Result<
    (
        crate::transcript::TranscriptDependency,
        Vec<crate::transcript::TranscriptWord>,
        crate::transcript::Language,
    ),
    String,
> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    super::require_handle(reader, project_handle)?;
    let transcript =
        store::load_transcript(reader.root(), track_id)?.ok_or("Transcribe this track first")?;
    let mapper = transcript_clock(reader, track_id, short)?;
    let words = transcript
        .words
        .iter()
        .filter(|w| w.kind == crate::transcript::WordKind::Word && edit::kept(w, &mapper))
        .cloned()
        .collect();
    Ok((
        transcript.dependency(),
        words,
        crate::transcript::Language::of(&transcript),
    ))
}

/// The stamp the review pages of `track_id` carry now.
pub fn transcript_review_stamp(
    state: &AppState,
    project_handle: &str,
    track_id: &str,
    short: Option<&str>,
) -> Result<String, String> {
    let (_, words, _) = kept_words(state, project_handle, track_id, short)?;
    Ok(review_stamp(&words))
}

fn review_stamp<'a>(
    words: impl IntoIterator<Item = &'a crate::transcript::TranscriptWord>,
) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for word in words {
        word.id.hash(&mut hasher);
        word.text.hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

/// Page `page` of the kept words of `track_id` (those `short` keeps, with one), numbered as
/// the AI review numbers them.
pub fn transcript_review_page_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    short: Option<&str>,
    page: usize,
) -> Result<ReviewPage, String> {
    let (_, words, language) = kept_words(state, &project_handle, &track_id, short)?;
    let ranges = crate::ai::fillers::chunks(words.len());
    if ranges.is_empty() {
        return Err("There are no kept words to check".into());
    }
    let range = ranges.get(page).cloned().ok_or_else(|| {
        format!(
            "There are {} pages: 0 to {}",
            ranges.len(),
            ranges.len() - 1
        )
    })?;
    let refs: Vec<&crate::transcript::TranscriptWord> = words.iter().collect();
    Ok(ReviewPage {
        page,
        pages: ranges.len(),
        words: words.len(),
        text: crate::ai::fillers::chunk_prompt(&refs, range),
        stamp: review_stamp(&words),
        language,
    })
}

/// One page of a candidate review: only the words around what the local pass flagged as a
/// possible filler or retake, numbered as the full pages number them, with the same stamp.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CandidatePage {
    pub page: usize,
    /// Pages of windows; 0 when nothing was flagged.
    pub pages: usize,
    /// Kept words in all, and how many words and pages a full read is (its pages overlap).
    pub words: usize,
    pub full_words: usize,
    pub full_pages: usize,
    /// Words in all the windows, over every page.
    pub shown_words: usize,
    pub windows: usize,
    /// Flags to check: possible fillers and possible retakes.
    pub fillers: usize,
    pub retakes: usize,
    /// Filler sounds and retakes the rules cut by default.
    pub rule_fillers: usize,
    pub rule_retakes: usize,
    /// The page's windows; empty when nothing was flagged.
    pub text: String,
    pub stamp: String,
    /// What is spoken: the review criteria follow it.
    pub language: crate::transcript::Language,
}

/// The rules' own live suggestions, and the word index ranges (inclusive, in `words`) they
/// cover: a candidate review leaves those alone, since they are cut by default.
fn settled_by_rules(
    transcript: &crate::transcript::Transcript,
    mapper: &crate::timeline::TimelineMapper,
    words: &[&crate::transcript::TranscriptWord],
) -> (Vec<TranscriptCutSuggestion>, Vec<(usize, usize)>) {
    let index: std::collections::HashMap<&str, usize> = words
        .iter()
        .enumerate()
        .map(|(i, w)| (w.id.as_str(), i))
        .collect();
    let rules: Vec<_> = edit::suggestions(transcript, mapper)
        .into_iter()
        .filter(|s| s.source == edit::SuggestionSource::Rules && !s.dismissed)
        .collect();
    let settled = rules
        .iter()
        .filter_map(|s| {
            Some((
                *index.get(s.word_ids.first()?.as_str())?,
                *index.get(s.word_ids.last()?.as_str())?,
            ))
        })
        .collect();
    (rules, settled)
}

/// Page `page` of the candidate windows of `track_id`. Flags the rules settle (filler sounds,
/// clear retakes) open no window: they are cut by default.
pub fn transcript_review_candidates_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    short: Option<&str>,
    page: usize,
) -> Result<CandidatePage, String> {
    use crate::ai::candidates::{self, Flag};
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    super::require_handle(reader, &project_handle)?;
    let transcript =
        store::load_transcript(reader.root(), &track_id)?.ok_or("Transcribe this track first")?;
    let mapper = transcript_clock(reader, &track_id, short)?;
    let words: Vec<&crate::transcript::TranscriptWord> = transcript
        .words
        .iter()
        .filter(|w| w.kind == crate::transcript::WordKind::Word && edit::kept(w, &mapper))
        .collect();
    if words.is_empty() {
        return Err("There are no kept words to check".into());
    }
    let (rules, settled) = settled_by_rules(&transcript, &mapper, &words);
    let rule_count = |kind| rules.iter().filter(|s| s.kind == kind).count();
    let plan = candidates::plan(&words, &settled);
    let text = match plan.page_text(&words, page) {
        Some(text) => text,
        None if page == 0 && plan.pages.is_empty() => String::new(),
        None => {
            return Err(format!(
                "There are {} pages: 0 to {}",
                plan.pages.len(),
                plan.pages.len().saturating_sub(1)
            ))
        }
    };
    let full = crate::ai::fillers::chunks(words.len());
    Ok(CandidatePage {
        page,
        pages: plan.pages.len(),
        words: words.len(),
        full_words: full.iter().map(|r| r.len()).sum(),
        full_pages: full.len(),
        shown_words: plan.shown_words(),
        windows: plan.windows.len(),
        fillers: plan.count(Flag::Filler),
        retakes: plan.count(Flag::Retake),
        rule_fillers: rule_count(crate::transcript::TranscriptSuggestionKind::Filler),
        rule_retakes: rule_count(crate::transcript::TranscriptSuggestionKind::Retake),
        text,
        stamp: review_stamp(words.iter().copied()),
        language: crate::transcript::Language::of(&transcript),
    })
}

/// Saves an in-house review of `track_id`: `cuts` as the AI review answers
/// (`[{"type","from","to","why"}]`, indexes from the pages read with `stamp`). It replaces the
/// last review, whoever made it; the spans become ordinary suggestions. Returns how many were
/// kept and the merged suggestion list.
pub fn transcript_review_save_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    short: Option<&str>,
    stamp: &str,
    cuts: serde_json::Value,
    reviewer: &str,
) -> Result<(usize, Vec<TranscriptCutSuggestion>), String> {
    let (dependency, words, _) = kept_words(state, &project_handle, &track_id, short)?;
    if review_stamp(&words) != stamp {
        return Err(
            "The kept words changed since those pages were read (a cut, an undo, a word fixed): \
             read the pages again"
                .into(),
        );
    }
    let given = cuts.as_array().map_or(0, Vec::len);
    let refs: Vec<&crate::transcript::TranscriptWord> = words.iter().collect();
    let spans =
        crate::ai::fillers::parse_spans(&serde_json::json!({ "cuts": cuts }), &refs, 0..refs.len());
    if spans.len() > crate::transcript::MAX_AI_SUGGESTIONS {
        return Err("Too many cuts for one review".into());
    }
    let kept = spans.len();
    if given > 0 && kept == 0 {
        return Err(
            "None of those cuts could be used: each needs \"type\" (filler or retake), \"from\" \
             and \"to\" (indexes from the pages, inclusive; a filler at most 4 words, a retake \
             at most 60)"
                .into(),
        );
    }
    let model: String = format!("{IN_HOUSE} ({reviewer})")
        .chars()
        .take(200)
        .collect();
    modify_transcript(state, &project_handle, &track_id, |t| {
        if t.dependency() != dependency {
            return Err(
                "The track was transcribed again during the review; review it again".into(),
            );
        }
        t.ai_suggestions = spans;
        t.ai_model = Some(model);
        Ok(())
    })?;
    Ok((
        kept,
        transcript_suggestions_impl(state, project_handle, track_id, short.map(str::to_string))?,
    ))
}

/// What an AI pass over the whole edit reads.
struct SaidInEdit {
    root: std::path::PathBuf,
    lines: Vec<crate::ai::chapters::Line>,
    length_us: u64,
    /// The sounds read, for the record of what was spent.
    sounds: String,
}

impl SaidInEdit {
    /// Everything said in the edit, or in sound `only`.
    fn read(state: &AppState, project_handle: &str, only: Option<&str>) -> Result<Self, String> {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        super::require_handle(reader, project_handle)?;
        let document = &reader.history().current;
        let speech = crate::transcript::speech::Speech::read(reader.root(), document, only)?;
        let sounds: Vec<&str> = speech.read_voices().map(|v| v.key.as_str()).collect();
        Ok(Self {
            root: reader.root().to_path_buf(),
            lines: crate::ai::chapters::lines_of(&speech),
            length_us: document.duration_us(),
            sounds: sounds.join(", "),
        })
    }
}

/// Asks the AI provider for chapters from what is said in the edit (in every recording, or only
/// in sound `only`) and replaces the project's chapters with them (one undoable edit).
pub fn project_chapters_generate_impl(
    state: &AppState,
    transcripts: &TranscriptState,
    project_handle: String,
    only: Option<String>,
) -> Result<OpenedProject, String> {
    // Missing settings or key fail here, before the job slot or the project is touched.
    let mut client =
        crate::ai::client_from_settings(&config_dir())?.with_cancel(transcripts.cancel.clone());
    let _run = RunGuard::start(transcripts, "Finding chapters".into())?;
    let said = SaidInEdit::read(state, &project_handle, only.as_deref())?;
    let found = crate::ai::chapters::suggest(&mut client, &said.lines, said.length_us);
    let provider = client.provider_label();
    crate::spend::record_pass(
        &said.root,
        "Chapters",
        provider,
        client.spent(),
        &said.sounds,
    );
    let chapters = found?;
    if transcripts.cancel.load(Ordering::SeqCst) {
        return Err("Cancelled".into());
    }
    // Chapters are anchored in source time, so they apply to whatever the edit is now.
    super::mutate_opened(state, project_handle, |reader| {
        let revision = reader.history().current.revision;
        reader.set_chapters(revision, chapters)
    })
}

/// Asks the AI provider for moments that work as clips and adds them to the project's clips
/// (one undoable edit). Shorts made from a take and the clips already made stay; a moment that
/// overlaps a clip already made is left out.
pub fn project_shorts_generate_impl(
    state: &AppState,
    transcripts: &TranscriptState,
    project_handle: String,
    only: Option<String>,
) -> Result<OpenedProject, String> {
    project_shorts_find_impl(state, transcripts, project_handle, only).map(|(project, _)| project)
}

/// [`project_shorts_generate_impl`], with what it says when parts of a long video could not be
/// read. Those stay in the background list with the reason, and the other parts' clips are added.
pub fn project_shorts_find_impl(
    state: &AppState,
    transcripts: &TranscriptState,
    project_handle: String,
    only: Option<String>,
) -> Result<(OpenedProject, Option<String>), String> {
    // Missing settings or key fail here, before the job slot or the project is touched.
    let mut client =
        crate::ai::client_from_settings(&config_dir())?.with_cancel(transcripts.cancel.clone());
    let _run = RunGuard::start(transcripts, "Finding shorts".into())?;
    let said = SaidInEdit::read(state, &project_handle, only.as_deref())?;
    // A stream is read a part at a time: one AI call each, a few seconds apiece.
    let parts = crate::ai::shorts::parts(&said.lines).len();
    let job = crate::jobs::start(
        crate::jobs::Task::new(
            "find clips",
            "Finding the best moments",
            if parts > 1 {
                format!("Reading the video in {parts} parts of about 20 minutes, one AI call each.")
            } else {
                "One AI call over what is said.".to_string()
            },
        )
        .cancelled_by(transcripts.cancel.clone()),
    );
    let found = crate::ai::shorts::suggest(&mut client, &said.lines, &mut |done, all| {
        job.progress(
            done as f32 / all as f32,
            Some(&format!("{done} of {all} parts read")),
        )
    });
    // Parts left unread keep the row, with why, though the rest worked.
    match &found {
        Ok(crate::ai::shorts::Suggested {
            unread: Some(why), ..
        }) => job.end(&Err::<(), _>(format!(
            "{why}. The clips from the other parts were added."
        ))),
        other => job.end(other),
    }
    let provider = client.provider_label();
    crate::spend::record_pass(&said.root, "Clips", provider, client.spent(), &said.sounds);
    let found = found?;
    if transcripts.cancel.load(Ordering::SeqCst) {
        return Err("Cancelled".into());
    }
    let project = super::mutate_opened(state, project_handle, |reader| {
        let document = reader.document();
        let revision = document.revision;
        let shorts = crate::shorts::with_found_clips(document, found.found)?;
        reader.set_shorts(revision, shorts)
    })?;
    Ok((project, found.unread))
}

/// One caption on the timeline's caption track.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CaptionCueView {
    /// The transcript its words are from (each recording has its own).
    pub track_id: String,
    pub start_us: u64,
    pub end_us: u64,
    pub text: String,
    pub word_ids: Vec<String>,
    /// Where each word starts on the edited timeline.
    pub word_starts_us: Vec<u64>,
    /// Its word drawn in the accent, when one is picked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emphasis: Option<String>,
    /// A graphic fills the frame over some of it, and the caption gives way there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub under_graphic: bool,
    /// What hand splits, joins, hidden words and `minOnScreenMs` made of it.
    #[serde(default, skip_serializing_if = "crate::captions::CueCounts::is_zero")]
    pub counts: crate::captions::CueCounts,
    /// With key lines only, a line the video's parts show (a myth's claim or answer) though it
    /// has no emphasis word of its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub key: bool,
}

/// The caption track: the transcript captions read from and its cues in edited time.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CaptionTrackView {
    pub track_id: Option<String>,
    pub cues: Vec<CaptionCueView>,
    /// The cues' counts summed: how many captions were split, joined or hidden.
    #[serde(default)]
    pub counts: crate::captions::CueCounts,
    /// The short after a change to its own caption marks, which is an edit of the project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<Box<crate::project::reader::OpenedProject>>,
}

/// A change made on the caption track. Text and timing are saved in the transcript, so the
/// video and its shorts share them; in a short, breaks, joins, hidden words and emphasis are
/// the short's own (an undo step of the edit).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum CaptionEdit {
    /// New text for a caption's words.
    SetText { word_ids: Vec<String>, text: String },
    /// Moves or stretches a caption to edited `[start_us, end_us)`.
    Retime {
        word_ids: Vec<String>,
        start_us: u64,
        end_us: u64,
    },
    /// A new caption starts at this word.
    Split { word_id: String },
    /// This caption joins the one before it.
    Merge { word_id: String },
    /// Shows or hides words in the captions; the sound is untouched.
    Hide { word_ids: Vec<String>, hidden: bool },
    /// Draws each word in the accent (`on`), or stops. A caption has one: picking a word
    /// drops the one its caption had.
    Emphasis { word_ids: Vec<String>, on: bool },
}

/// The timeline of the video or the short `short`, and its captions, each with the transcript
/// it reads, or `None` when nothing is transcribed. `written` keeps the words as written, not
/// in capitals: for a transcript rather than captions.
pub(crate) fn caption_cues(
    reader: &crate::project::reader::ProjectReader,
    short: Option<&str>,
    written: bool,
) -> Result<
    (
        crate::project::revision::EditDocument,
        Option<Vec<(String, crate::captions::CaptionCue)>>,
    ),
    String,
> {
    let timeline = caption_timeline(reader, short)?;
    let mut settings = timeline.captions.clone();
    // Every line, so any can be marked; only the picture leaves the others out.
    settings.key_lines_only = false;
    if written {
        settings.uppercase = false;
    }
    let root = reader.root();
    let cues = crate::export::caption_track_cues(&timeline, &settings, |id| {
        store::load_transcript(root, id).ok().flatten()
    });
    Ok((timeline, cues))
}

fn caption_track(
    reader: &crate::project::reader::ProjectReader,
    short: Option<&str>,
) -> Result<CaptionTrackView, String> {
    let (timeline, Some(cues)) = caption_cues(reader, short, false)? else {
        return Ok(CaptionTrackView::default());
    };
    // Shown while anything is transcribed, even before a caption lands on the timeline.
    let track_id = match cues.first() {
        Some((id, _)) => id.clone(),
        None => timeline
            .captions
            .track_id
            .clone()
            .or_else(|| {
                crate::export::caption_candidates(&timeline)
                    .into_iter()
                    .next()
            })
            .unwrap_or_default(),
    };
    // A short's graphics fill its frame or not by their mode, which its own document knows.
    let shown = match short.and_then(|id| crate::shorts::find(&reader.history().current, id).ok()) {
        Some(short) => {
            let mut shown = timeline.clone();
            shown.short_layout = Some(short.layout.clone());
            shown
        }
        None => timeline.clone(),
    };
    let free = crate::graphics::render::caption_free_ranges(reader.root(), &shown);
    let key = key_lines(&timeline, &cues);
    let cues = cues
        .into_iter()
        .zip(key)
        .map(|((track_id, cue), key)| CaptionCueView {
            key,
            track_id,
            under_graphic: crate::graphics::render::meets_ranges(&free, cue.start_us, cue.end_us),
            start_us: cue.start_us,
            end_us: cue.end_us,
            text: cue
                .words
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            word_starts_us: cue.words.iter().map(|w| w.start_us).collect(),
            emphasis: cue.words.iter().find(|w| w.emphasis).map(|w| w.id.clone()),
            word_ids: cue.words.into_iter().map(|w| w.id).collect(),
            counts: cue.counts,
        })
        .collect::<Vec<_>>();
    Ok(CaptionTrackView {
        track_id: Some(track_id),
        counts: cues.iter().map(|cue| cue.counts).sum(),
        cues,
        project: None,
    })
}

/// Which of `cues` the video's parts make key lines of when only key lines show, as the export
/// finds them: each recording's lines on their own.
fn key_lines(
    timeline: &crate::project::revision::EditDocument,
    cues: &[(String, crate::captions::CaptionCue)],
) -> Vec<bool> {
    let mut key = vec![false; cues.len()];
    if !timeline.captions.key_lines_only {
        return key;
    }
    let moments = crate::captions::key_moments(timeline);
    let mut tracks: Vec<&str> = cues.iter().map(|(id, _)| id.as_str()).collect();
    tracks.sort_unstable();
    tracks.dedup();
    for track in tracks {
        let at: Vec<usize> = (0..cues.len()).filter(|&i| cues[i].0 == track).collect();
        let own: Vec<_> = at.iter().map(|&i| cues[i].1.clone()).collect();
        for (line, _) in crate::captions::key_words(&own, &moments) {
            key[at[line]] = true;
        }
    }
    key
}

/// What changed on screen between two lists of the caption track: `split` and `joined` count
/// word pairs that sat in one caption and now sit in two, or the other way (pairs next to each
/// other both times); `hidden` counts the words no longer shown. `held` stays 0.
pub fn caption_changes(
    before: &[CaptionCueView],
    after: &[CaptionCueView],
) -> crate::captions::CueCounts {
    // Each shown word (a line that plays twice has its words twice), with its caption and the
    // word shown before it.
    type Key<'a> = (&'a str, &'a str, usize);
    fn shown(
        cues: &[CaptionCueView],
    ) -> std::collections::HashMap<Key<'_>, (usize, Option<Key<'_>>)> {
        let mut seen = std::collections::HashMap::new();
        let mut out = std::collections::HashMap::new();
        let mut prev: Option<Key> = None;
        for (index, cue) in cues.iter().enumerate() {
            for id in &cue.word_ids {
                let n: &mut usize = seen
                    .entry((cue.track_id.as_str(), id.as_str()))
                    .or_default();
                let key = (cue.track_id.as_str(), id.as_str(), *n);
                *n += 1;
                out.insert(key, (index, prev));
                prev = Some(key);
            }
        }
        out
    }
    let (was, now) = (shown(before), shown(after));
    let mut counts = crate::captions::CueCounts::default();
    for (key, (cue, prev)) in &now {
        let (Some(prev), Some((cue_was, prev_was))) = (prev, was.get(key)) else {
            continue;
        };
        if *prev_was != Some(*prev) {
            continue;
        }
        let together_was = was.get(prev).is_some_and(|(c, _)| c == cue_was);
        let together = now.get(prev).is_some_and(|(c, _)| c == cue);
        match (together_was, together) {
            (true, false) => counts.split += 1,
            (false, true) => counts.joined += 1,
            _ => {}
        }
    }
    counts.hidden = was.keys().filter(|key| !now.contains_key(*key)).count() as u32;
    counts
}

/// The emphasis words to drop so each caption keeps one when `picked` (words of transcript
/// `track_id`) are emphasized; an error when two picked words share a caption.
fn emphasis_replaced(
    track: &CaptionTrackView,
    track_id: &str,
    picked: &[String],
) -> Result<Vec<String>, String> {
    let mut replaced = Vec::new();
    for cue in track.cues.iter().filter(|cue| cue.track_id == track_id) {
        let here: Vec<&String> = picked
            .iter()
            .filter(|id| cue.word_ids.contains(id))
            .collect();
        if here.len() > 1 {
            return Err(format!(
                "{} are in one caption (\"{}\"): pick one word a caption",
                here.iter()
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(" and "),
                cue.text
            ));
        }
        if let (Some(old), Some(new)) = (&cue.emphasis, here.first()) {
            if old != *new {
                replaced.push(old.clone());
            }
        }
    }
    Ok(replaced)
}

/// The timeline captions are placed on: the project's, or short `short`'s own.
fn caption_timeline(
    reader: &crate::project::reader::ProjectReader,
    short: Option<&str>,
) -> Result<crate::project::revision::EditDocument, String> {
    let base = &reader.history().current;
    match short {
        // A version's key too (VAR-1).
        Some(id) => crate::shorts::short_timeline(base, &*crate::shorts::find(base, id)?),
        None => Ok(base.clone()),
    }
}

pub fn project_caption_cues_impl(
    state: &AppState,
    project_handle: String,
    short_id: Option<String>,
) -> Result<CaptionTrackView, String> {
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    super::require_handle(reader, &project_handle)?;
    caption_track(reader, short_id.as_deref())
}

pub fn transcript_caption_edit_impl(
    state: &AppState,
    project_handle: String,
    track_id: String,
    change: CaptionEdit,
    short_id: Option<String>,
) -> Result<CaptionTrackView, String> {
    // Edited times become the file's own time through the transcript's mapper.
    let span = match &change {
        CaptionEdit::Retime {
            start_us, end_us, ..
        } => {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().ok_or("No opened project")?;
            super::require_handle(reader, &project_handle)?;
            let mapper =
                caption_timeline(reader, short_id.as_deref())?.transcript_clock(&track_id)?;
            let start = mapper
                .edited_to_source_us(*start_us)
                .ok_or("A caption has to start over its own sound")?;
            let last = mapper
                .edited_to_source_us(end_us.saturating_sub(1).max(*start_us))
                .ok_or("A caption has to end over its own sound")?;
            if last < start {
                return Err("A caption cannot reach across a reordered clip".into());
            }
            Some((start, last + 1))
        }
        _ => None,
    };
    // The emphasis words picked now replace the ones their captions had.
    let replaced = match &change {
        CaptionEdit::Emphasis { word_ids, on: true } => {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().ok_or("No opened project")?;
            super::require_handle(reader, &project_handle)?;
            emphasis_replaced(
                &caption_track(reader, short_id.as_deref())?,
                &track_id,
                word_ids,
            )?
        }
        _ => Vec::new(),
    };
    if let Some(short_id) = short_id.as_deref().filter(|_| {
        !matches!(
            change,
            CaptionEdit::SetText { .. } | CaptionEdit::Retime { .. }
        )
    }) {
        super::mutate_opened(state, project_handle.clone(), |reader| {
            let transcript = store::load_transcript(reader.root(), &track_id)?
                .ok_or("Transcribe this track first")?;
            let mut next = reader.document().clone();
            let short = next
                .shorts
                .iter_mut()
                .find(|s| s.id == short_id)
                .ok_or("That short no longer exists")?;
            let mut set = |id: &str, change: &dyn Fn(&mut crate::transcript::CaptionMark)| {
                crate::shorts::set_caption_mark(short, &transcript, id, change)
            };
            match &change {
                CaptionEdit::Split { word_id } => set(word_id, &|m| {
                    m.cue_break = true;
                    m.cue_join = false;
                })?,
                CaptionEdit::Merge { word_id } => set(word_id, &|m| {
                    m.cue_join = true;
                    m.cue_break = false;
                })?,
                CaptionEdit::Hide { word_ids, hidden } => {
                    for id in word_ids {
                        set(id, &|m| m.hidden = *hidden)?;
                    }
                }
                CaptionEdit::Emphasis { word_ids, on } => {
                    for id in &replaced {
                        set(id, &|m| m.emphasis = false)?;
                    }
                    for id in word_ids {
                        set(id, &|m| m.emphasis = *on)?;
                    }
                }
                CaptionEdit::SetText { .. } | CaptionEdit::Retime { .. } => {}
            }
            let revision = next.revision;
            reader.name_next_step("Short captions".into());
            reader.commit_document(revision, next)?;
            reader.short_view(short_id)
        })?;
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        let mut track = caption_track(reader, Some(short_id))?;
        track.project = Some(Box::new(reader.short_view(short_id)?));
        return Ok(track);
    }
    modify_transcript(state, &project_handle, &track_id, |t| match &change {
        CaptionEdit::SetText { word_ids, text } => t.replace_words(word_ids, text),
        CaptionEdit::Retime { word_ids, .. } => {
            let (start, end) = span.unwrap_or_default();
            t.retime_words(word_ids, start, end)
        }
        CaptionEdit::Split { word_id } => t.set_caption_mark(word_id, |m| {
            m.cue_break = true;
            m.cue_join = false;
        }),
        CaptionEdit::Merge { word_id } => t.set_caption_mark(word_id, |m| {
            m.cue_join = true;
            m.cue_break = false;
        }),
        CaptionEdit::Hide { word_ids, hidden } => {
            for id in word_ids {
                t.set_caption_mark(id, |m| m.hidden = *hidden)?;
            }
            Ok(())
        }
        CaptionEdit::Emphasis { word_ids, on } => {
            for id in &replaced {
                t.set_caption_mark(id, |m| m.emphasis = false)?;
            }
            for id in word_ids {
                t.set_caption_mark(id, |m| m.emphasis = *on)?;
            }
            Ok(())
        }
    })?;
    refresh_playback(state);
    let opened = state.opened_project.lock();
    let reader = opened.as_ref().ok_or("No opened project")?;
    caption_track(reader, short_id.as_deref())
}
