//! The Faceless tab's commands (FCL-0): list productions, make one, and say where the open one
//! stands. The MCP `faceless` tool calls the same functions.
use super::AppState;
use crate::faceless::{self, Format, Made, ProductionSummary};
use crate::project::OpenedProject;
use serde::Serialize;

/// A production just made and opened.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FacelessCreated {
    pub opened: OpenedProject,
    pub production: ProductionSummary,
    /// A video already made on the same topic, so the user can stop before repeating a story.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub already_made: Option<Made>,
}

/// Every production in the Faceless folder, newest first.
pub fn faceless_list_impl() -> Vec<ProductionSummary> {
    faceless::list(&faceless::home())
}

/// The videos already made.
pub fn faceless_made_impl() -> Vec<Made> {
    faceless::load_made(&crate::transcript::settings::config_dir())
}

/// One discovery at a time: two would race on the stories file.
static DISCOVERING: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// What a discovery did.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscoverResult {
    pub funnels: Vec<faceless::discover::FunnelReport>,
    pub stories: usize,
    pub new_stories: usize,
    /// What the paid sources (Treg) cost, in micro-dollars.
    pub cost_micro: u64,
}

/// Searches the web for stories with the channel profile's funnels (about a minute). Never runs
/// by itself. `progress` hears the funnel starting, as a fraction and its name.
pub fn faceless_discover_impl(progress: &dyn Fn(f64, &str)) -> Result<DiscoverResult, String> {
    let _running = DISCOVERING
        .try_lock()
        .ok_or("A story search is already running")?;
    let config = crate::transcript::settings::config_dir();
    let profile = faceless::profile::load(&config)?;
    let web = faceless::discover::Web::new()?;
    let mut store = faceless::stories::Store::load(&config);
    // X and Reddit come through Treg when a key is set.
    let treg = faceless::treg::Web::from_keychain();
    let funnels = faceless::discover::discover(
        &web,
        &profile,
        &mut store,
        chrono::Utc::now(),
        treg.as_ref().map(|t| t as &dyn faceless::treg::Call),
        &|index, name| {
            progress(
                index as f64 / faceless::discover::FUNNELS.len() as f64,
                name,
            )
        },
    );
    // Keep the ranking as it now stands, so the next one shows how stories moved.
    let made = faceless::load_made(&config);
    let snapshot = faceless::ideas::snapshot(&profile, &store, &made, chrono::Utc::now());
    // Each tracked account in this top 10 gets a hit, for the watchlist's hit rate.
    let top: Vec<Vec<u64>> = snapshot
        .long
        .iter()
        .take(10)
        .chain(snapshot.short.iter().take(10))
        .cloned()
        .collect();
    faceless::watch::count_top10(&mut store, &top);
    store.keep_snapshot(snapshot);
    store.save(&config)?;
    Ok(DiscoverResult {
        new_stories: funnels.iter().map(|f| f.new_stories).sum(),
        cost_micro: funnels.iter().map(|f| f.cost_micro).sum(),
        stories: store.topics.len(),
        funnels,
    })
}

/// The ranked ideas from the stories found so far.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IdeasView {
    pub profile: String,
    pub about: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_discover_at: Option<chrono::DateTime<chrono::Utc>>,
    pub stories: usize,
    pub ideas: Vec<faceless::ideas::Idea>,
}

/// Stories of the last `days` (3 by default), grouped and ranked for `format`, `limit` per lane.
pub fn faceless_ideas_impl(
    days: Option<i64>,
    limit: Option<usize>,
    format: Format,
) -> Result<IdeasView, String> {
    let config = crate::transcript::settings::config_dir();
    let profile = faceless::profile::load(&config)?;
    let store = faceless::stories::Store::load(&config);
    let made = faceless::load_made(&config);
    let ideas = faceless::ideas::rank(
        &profile,
        &store,
        &made,
        chrono::Utc::now(),
        days.unwrap_or(3).clamp(1, faceless::stories::MAX_AGE_DAYS),
        limit.unwrap_or(30).clamp(1, 100),
        format,
    );
    Ok(IdeasView {
        profile: profile.profile.name.clone(),
        about: profile.profile.about.clone(),
        last_discover_at: store.last_discover_at,
        stories: store.topics.len(),
        ideas,
    })
}

/// Sets stories aside (not interesting) so they leave the ideas, or brings them back.
pub fn faceless_set_aside_impl(ids: &[u64], aside: bool) -> Result<(), String> {
    let _running = DISCOVERING
        .try_lock()
        .ok_or("Wait for the story search to finish")?;
    let config = crate::transcript::settings::config_dir();
    let mut store = faceless::stories::Store::load(&config);
    for id in ids {
        store.set_status(*id, if aside { "set-aside" } else { "new" })?;
    }
    store.save(&config)
}

/// The watchlist with what the searches learned about each account.
pub fn faceless_watchlist_impl() -> Result<Vec<faceless::watch::Watched>, String> {
    let config = crate::transcript::settings::config_dir();
    let profile = faceless::profile::load(&config)?;
    let store = faceless::stories::Store::load(&config);
    Ok(faceless::watch::list(&profile, &store))
}

/// Adds an account to the watchlist (`x`, `youtube`, `tiktok`, `instagram`).
pub fn faceless_watch_add_impl(
    platform: &str,
    handle: &str,
    group: Option<&str>,
    name: &str,
    followers: f64,
) -> Result<(), String> {
    faceless::watch::add(
        &crate::transcript::settings::config_dir(),
        platform,
        handle,
        group,
        name,
        followers,
    )
}

pub fn faceless_watch_remove_impl(platform: &str, handle: &str) -> Result<(), String> {
    faceless::watch::remove(&crate::transcript::settings::config_dir(), platform, handle)
}

/// Accounts worth tracking on X: who the tracked accounts follow (about half a cent).
pub fn faceless_suggest_x_impl() -> Result<(Vec<faceless::watch::Candidate>, u64), String> {
    let treg = faceless::treg::Web::from_keychain()
        .ok_or("Suggestions need a Treg key: File → Accounts")?;
    let profile = faceless::profile::load(&crate::transcript::settings::config_dir())?;
    Ok(faceless::watch::suggest_x(&profile, &treg, 8))
}

/// Creators worth watching on TikTok or Instagram: who posts the most-watched videos on the
/// channel's topics (about a cent).
pub fn faceless_find_creators_impl(
    platform: &str,
    queries: Option<Vec<String>>,
) -> Result<(Vec<faceless::watch::Candidate>, u64), String> {
    let treg = faceless::treg::Web::from_keychain()
        .ok_or("Finding creators needs a Treg key: File → Accounts")?;
    let profile = faceless::profile::load(&crate::transcript::settings::config_dir())?;
    let queries = queries.filter(|q| !q.is_empty()).unwrap_or_else(|| {
        [
            "AI news",
            "ChatGPT",
            "Claude AI",
            "OpenAI",
            "AI tools",
            "Gemini AI",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect()
    });
    faceless::watch::find_creators(&profile, &treg, platform, &queries, chrono::Utc::now())
}

/// What a demand check did.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DemandResult {
    pub checked: usize,
    pub problems: Vec<String>,
    pub cost_micro: u64,
}

/// Checks demand (YouTube videos and views, Google searches, reels for shorts) for the top
/// `top` stories of the `format` ranking through Treg, and keeps it with them.
pub fn faceless_demand_impl(format: Format, top: usize) -> Result<DemandResult, String> {
    let treg = faceless::treg::Web::from_keychain()
        .ok_or("The demand check needs a Treg key: File → Accounts")?;
    let _running = DISCOVERING
        .try_lock()
        .ok_or("Wait for the story search to finish")?;
    let config = crate::transcript::settings::config_dir();
    let profile = faceless::profile::load(&config)?;
    let mut store = faceless::stories::Store::load(&config);
    let made = faceless::load_made(&config);
    let now = chrono::Utc::now();
    let ideas: Vec<faceless::ideas::Idea> =
        faceless::ideas::rank(&profile, &store, &made, now, 3, top.clamp(1, 20), format)
            .into_iter()
            .filter(|i| i.lane == faceless::ideas::Lane::Stories && !i.made)
            .collect();
    // What each watched channel usually gets (refreshed at most weekly), then the stories.
    let (usual, channel_cost) =
        faceless::demand::refresh_channels(&profile, &treg, &mut store, now);
    let (found, problems, story_cost) =
        faceless::demand::check(&profile, &treg, &ideas, format, &usual, now);
    let cost_micro = channel_cost + story_cost;
    let checked = found.len();
    for (id, demand) in found {
        if let Ok(topic) = store.topic_mut(id) {
            topic.demand = Some(demand);
        }
    }
    store.save(&config)?;
    Ok(DemandResult {
        checked,
        problems,
        cost_micro,
    })
}

/// YouTube videos for a query, through Treg: what is already made on a story, and how it does.
pub fn faceless_youtube_impl(query: &str) -> Result<(Vec<faceless::treg::Video>, u64), String> {
    let treg = faceless::treg::Web::from_keychain()
        .ok_or("YouTube search needs a Treg key: File → Accounts")?;
    faceless::treg::youtube_search(&treg, query, chrono::Utc::now())
}

/// Keywords people search around a seed, with their monthly Google volume and trend, most
/// searched first: for titles, descriptions and tags.
pub fn keyword_suggestions_impl(seed: &str) -> Result<(Vec<faceless::treg::Keyword>, u64), String> {
    let treg = faceless::treg::Web::from_keychain()
        .ok_or("Keyword data needs a Treg key: File → Accounts")?;
    let seed = seed.trim().to_lowercase();
    if seed.is_empty() {
        return Err("Give a word or phrase to start from".into());
    }
    let (mut ideas, idea_cost) = faceless::treg::keyword_ideas(&treg, &seed, 15)?;
    if !ideas.contains(&seed) {
        ideas.insert(0, seed);
    }
    ideas.truncate(16);
    let (mut volumes, volume_cost) = faceless::treg::keyword_volume(&treg, &ideas)?;
    volumes.sort_by(|a, b| b.volume.total_cmp(&a.volume));
    Ok((volumes, idea_cost + volume_cost))
}

/// Changes stories under the search lock and saves them.
fn edit_stories(
    change: impl FnOnce(&mut faceless::stories::Store) -> Result<(), String>,
) -> Result<(), String> {
    let _running = DISCOVERING
        .try_lock()
        .ok_or("Wait for the story search to finish")?;
    let config = crate::transcript::settings::config_dir();
    let mut store = faceless::stories::Store::load(&config);
    change(&mut store)?;
    store.save(&config)
}

/// One editorial read, as the agent or the user gives it.
#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Triage {
    /// A story id (an idea's id, or any of its `ids`).
    pub id: u64,
    /// `keep` (rate it) or `reject` (set it aside with the reason).
    #[serde(default)]
    pub verdict: Option<String>,
    #[serde(flatten)]
    pub editorial: faceless::stories::Editorial,
}

/// Saves editorial reads: ratings blend into the ranking; a reject sets the story aside.
pub fn faceless_triage_impl(reads: Vec<Triage>, by: &str) -> Result<usize, String> {
    let count = reads.len();
    edit_stories(|store| {
        for mut read in reads {
            for v in [
                read.editorial.importance,
                read.editorial.long_fit,
                read.editorial.short_fit,
            ] {
                if !(1..=5).contains(&v) && read.verdict.as_deref() != Some("reject") {
                    return Err(format!(
                        "Story {}: importance, longFit and shortFit are 1 to 5",
                        read.id
                    ));
                }
            }
            read.editorial.by = by.to_string();
            let topic = store.topic_mut(read.id)?;
            if read.verdict.as_deref() == Some("reject") {
                topic.status = "set-aside".into();
            }
            topic.editorial = Some(read.editorial);
        }
        Ok(())
    })?;
    Ok(count)
}

/// Pins a story first in the ranking (or unpins it).
pub fn faceless_pin_impl(id: u64, pinned: bool) -> Result<(), String> {
    edit_stories(|store| {
        store.topic_mut(id)?.pinned = pinned;
        Ok(())
    })
}

/// Takes a report out of the group it was put in wrongly (or lets it group again).
pub fn faceless_separate_impl(id: u64, separate: bool) -> Result<(), String> {
    edit_stories(|store| {
        let topic = store.topic_mut(id)?;
        topic.separate = separate;
        if separate {
            topic.joined_to = None;
        }
        Ok(())
    })
}

/// Joins stories (by their ids) to another story's group: one event worded differently.
pub fn faceless_join_impl(ids: &[u64], to: u64) -> Result<(), String> {
    edit_stories(|store| {
        store.topic_mut(to)?;
        for id in ids.iter().filter(|id| **id != to) {
            let topic = store.topic_mut(*id)?;
            topic.joined_to = Some(to);
            topic.separate = false;
        }
        Ok(())
    })
}

/// Makes a production for `topic` in the Faceless folder, opens it, and puts it on `preset`, a
/// genre (GEN-1), or else the format's explainer preset (Faceless long or short: the method,
/// 9:16 and captions for a short; one undo step). The production runs the genre's stages.
pub fn faceless_create_impl(
    state: &AppState,
    topic: String,
    format: Format,
    links: Vec<String>,
    preset: Option<String>,
) -> Result<FacelessCreated, String> {
    let preset = match preset.as_deref().map(str::trim).filter(|p| !p.is_empty()) {
        Some(name) => crate::preset::store::load(name)?,
        None => crate::preset::store::resolve(match format {
            Format::Long => crate::preset::FACELESS_LONG,
            Format::Short => crate::preset::FACELESS_SHORT,
        }),
    };
    faceless_create_in(state, topic, format, links, preset, None)
}

/// Like [`faceless_create_impl`], with `genre` in place of the preset's own (a faceless niche's,
/// TRK-7); the preset still gives the look and the method.
pub fn faceless_create_in(
    state: &AppState,
    topic: String,
    format: Format,
    links: Vec<String>,
    preset: crate::preset::Preset,
    genre: Option<faceless::genre::Genre>,
) -> Result<FacelessCreated, String> {
    let genre = genre.or_else(|| preset.faceless.clone()).ok_or_else(|| {
        format!(
            "Preset {} is not a faceless genre: it has no `faceless` part",
            preset.name
        )
    })?;
    fits_the_format(&preset, format)?;
    let made = faceless_made_impl();
    let already_made = links
        .iter()
        .find_map(|link| faceless::already_made(&made, &topic, Some(link)))
        .or_else(|| faceless::already_made(&made, &topic, None))
        .cloned();
    let folder = faceless::create_in(&faceless::home(), &topic, format, &links, &genre)?;
    let opened = super::open_project_impl(state, folder.to_string_lossy().into_owned())?;
    let opened = super::preset::project_preset_set_impl(
        state,
        opened.project_handle.clone(),
        opened.revision,
        preset.name.clone(),
        super::preset::PresetTarget::Video,
    )?;
    let production = faceless::summary(&folder).ok_or("The production was not saved")?;
    Ok(FacelessCreated {
        opened,
        production,
        already_made,
    })
}

/// Refuses a preset made for the other shape: the other format's explainer, or one whose frame
/// is fixed to the other side (Stickman long for a short would make a 16:9 short). The
/// Faceless page leaves these out the same way (`genresFor`).
fn fits_the_format(preset: &crate::preset::Preset, format: Format) -> Result<(), String> {
    let (other, explainer) = match format {
        Format::Long => (crate::preset::FACELESS_SHORT, crate::preset::FACELESS_LONG),
        Format::Short => (crate::preset::FACELESS_LONG, crate::preset::FACELESS_SHORT),
    };
    let frame = preset
        .values
        .get("layout")
        .and_then(|l| l.get("aspectRatio"))
        .and_then(serde_json::Value::as_str);
    let wrong = preset.name == other || frame.is_some_and(|f| f != format.aspect_ratio());
    if !wrong {
        return Ok(());
    }
    let shape = if format == Format::Long {
        "short"
    } else {
        "long"
    };
    let theirs = if format == Format::Long {
        "long"
    } else {
        "short"
    };
    // "Stickman long" ↔ "Stickman short", when the other one exists.
    let twin = preset
        .name
        .strip_suffix(&format!(" {shape}"))
        .map(|base| format!("{base} {theirs}"))
        .filter(|name| crate::preset::store::cached(name).is_some())
        .unwrap_or_else(|| explainer.to_string());
    Err(format!(
        "Preset {} is made for a {shape} video, so a {theirs} one can't use it. Give `preset` \
         \"{twin}\", or `format` {shape}.",
        preset.name
    ))
}

/// The open project's production; `None` when no project is open or it is an ordinary one.
pub fn faceless_status_impl(state: &AppState) -> Option<ProductionSummary> {
    let root = {
        let guard = state.opened_project.lock();
        guard.as_ref()?.root().to_path_buf()
    };
    faceless::summary(&root)
}

/// The open project's folder, when it is a faceless production.
pub fn production_root(state: &AppState) -> Result<std::path::PathBuf, String> {
    let root = {
        let guard = state.opened_project.lock();
        guard
            .as_ref()
            .ok_or(crate::mcp::tools::NO_PROJECT_MESSAGE)?
            .root()
            .to_path_buf()
    };
    faceless::load(&root).ok_or("The open project is not a faceless video")?;
    Ok(root)
}

/// The open production's research, or none yet.
pub fn faceless_dossier_impl(
    state: &AppState,
) -> Result<Option<faceless::evidence::Dossier>, String> {
    Ok(faceless::evidence::load(&production_root(state)?))
}

/// Fetches pages into the open production's research.
pub fn faceless_fetch_impl(
    state: &AppState,
    urls: &[String],
    again: bool,
) -> Result<Vec<faceless::evidence::Source>, String> {
    let root = production_root(state)?;
    let own = faceless::evidence::WebPages::new()?;
    // With a Treg key, Treg reads the PDFs and Google News links the app can't.
    match faceless::treg::Web::from_keychain() {
        Some(treg) => {
            let pages = faceless::evidence::WithTreg::new(own, treg);
            let read = faceless::evidence::fetch(&root, &pages, urls, again);
            pages.record_spend(&root, "Page reads");
            read
        }
        None => faceless::evidence::fetch(&root, &own, urls, again),
    }
}

/// Searches the web through Treg for the open production's research.
pub fn faceless_web_search_impl(
    state: &AppState,
    query: &str,
    limit: usize,
) -> Result<(Vec<faceless::treg::SearchResult>, u64), String> {
    let root = production_root(state)?;
    let treg = faceless::treg::Web::from_keychain()
        .ok_or("Web search needs a Treg key: File → Accounts (or search with your own tools)")?;
    let (results, cost) = faceless::treg::web_search(&treg, query, limit)?;
    crate::spend::record(
        &root,
        "Web search",
        "Treg",
        Some(crate::spend::from_micro(cost)),
        query,
    );
    Ok((results, cost))
}

/// Saves the Treg key in the keychain.
pub fn treg_set_key_impl(key: String) -> Result<(), String> {
    crate::secrets::set(
        &crate::transcript::settings::config_dir(),
        faceless::treg::KEY,
        &key,
    )
}

/// Whether a Treg key is set, and where it comes from.
pub fn treg_key_source_impl() -> Option<String> {
    crate::secrets::get(
        &crate::transcript::settings::config_dir(),
        faceless::treg::KEY,
    )
    .map(|(_, source)| source.to_string())
}

/// Checks and keeps facts in the open production's research.
pub fn faceless_add_facts_impl(
    state: &AppState,
    facts: Vec<faceless::evidence::FactInput>,
) -> Result<faceless::evidence::Added, String> {
    let root = production_root(state)?;
    let profile = faceless::profile::load(&crate::transcript::settings::config_dir())?;
    faceless::evidence::add_facts(&root, facts, &profile.profile.primary_domains)
}

/// What voicing did, for the panel and the agent.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceResult {
    pub voice: faceless::voice::Voice,
    /// The stage is done: nothing to listen to, or the user accepted it.
    pub done: bool,
    /// What the transcription said besides the words (provider fallbacks, language).
    pub diagnostics: Vec<String>,
    /// Graphics moved to stay on their words in the new take.
    #[serde(skip_serializing_if = "is_zero")]
    pub graphics_moved: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opened: Option<OpenedProject>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Voices the open production's reviewed script with the channel's voice (OpenRouter, the
/// user's key), puts the narration on the timeline as speech in place of an earlier one (one
/// undo step), transcribes it with the saved transcription settings and checks the names and
/// numbers heard. `redo`: scenes (1-based) to voice again even though they didn't change.
/// `draft`: the free local voice (Kokoro, FCL-12) instead, for checking timing and visuals
/// before a paid take; Parakeet on this computer times its words, so a draft spends nothing.
pub fn faceless_voice_impl(
    state: &AppState,
    transcripts: &super::transcript::TranscriptState,
    redo: &[usize],
    draft: bool,
    progress: &mut dyn FnMut(f64, &str),
) -> Result<VoiceResult, String> {
    use faceless::voice;
    let root = production_root(state)?;
    let production = faceless::load(&root).ok_or("Not a faceless video")?;
    let states = faceless::stage_states(&root, &production);
    let review = states.iter().find(|s| s.id == "review");
    if review.is_none_or(|s| s.state != faceless::StageState::Done) {
        return Err(
            "Voice comes after the review: write the script and review it with no \
                    blocker open"
                .into(),
        );
    }
    // A cast genre voices after the cast: said before any download or payment.
    if states
        .iter()
        .any(|s| s.id == "cast" && s.state != faceless::StageState::Done)
    {
        let cast = faceless::genre::cast_status(&root)?;
        if !cast.done {
            return Err(format!(
                "Voice comes after the cast: give {} a voice (`faceless` `op: cast` with \
                 `characters` or `voices`)",
                cast.missing.join(", ")
            ));
        }
    }
    let profile = faceless::profile::load(&crate::transcript::settings::config_dir())?;
    let mut settings = profile.profile.voice.clone();
    let (speak, with): (Box<dyn voice::Speak>, _) = if draft {
        if !faceless::kokoro::compiled_in() {
            return Err(
                "This build has no free draft voice (it comes with the `parakeet` feature): \
                 nothing was voiced or paid for. Voice without `draft` for the channel's voice."
                    .into(),
            );
        }
        settings.model = faceless::kokoro::MODEL.into();
        settings.voice = faceless::kokoro::VOICE.into();
        let config =
            crate::transcript::settings::load_settings(&crate::transcript::settings::config_dir());
        let with = draft_transcription();
        let dir = config.parakeet_dir();
        if !config.parakeet_model.present(&dir) {
            progress(0.0, "Downloading Parakeet to time the draft, once");
            crate::transcript::parakeet::download_model(
                config.parakeet_model,
                &dir,
                &transcripts.cancel,
                &mut |done, total| {
                    if let Some(total) = total.filter(|&t| t > 0) {
                        progress(
                            0.0,
                            &format!(
                                "Downloading Parakeet to time the draft, once: {:.0}%",
                                done as f64 / total as f64 * 100.0
                            ),
                        );
                    }
                },
            )
            .map_err(|e| {
                format!(
                    "The draft is timed by Parakeet on this computer, which did not download: {e}"
                )
            })?;
        }
        progress(0.0, "Loading the draft voice");
        let downloading = std::sync::Mutex::new(&mut *progress);
        let kokoro = faceless::kokoro::Kokoro::load(&faceless::kokoro::model_dir(), &|f| {
            if let Ok(mut p) = downloading.lock() {
                p(
                    0.0,
                    &format!("Downloading the draft voice, once: {:.0}%", f * 100.0),
                );
            }
        })?;
        (Box::new(kokoro), with)
    } else {
        let speak = voice::OpenRouter::from_keychain().ok_or(
            "Voice needs an OpenRouter key: add it in Settings → Transcription (it is the same \
             key), or use the free draft voice",
        )?;
        (Box::new(speak), Default::default())
    };
    voice_take(
        state,
        transcripts,
        &root,
        &settings,
        speak.as_ref(),
        with,
        redo,
        progress,
    )
}

/// How a draft take is transcribed: Parakeet on this computer, in English (the draft voice's
/// language), whatever the saved settings say, so a free take stays free.
fn draft_transcription() -> super::transcript::TranscribeWith {
    super::transcript::TranscribeWith {
        provider: Some(crate::transcript::ProviderKind::Parakeet),
        language: Some(crate::transcript::SpokenLanguage::English),
    }
}

/// Voices the reviewed script with `speak` in `settings` (the draft voice when its model is
/// Kokoro's), places it, transcribes it `with` and checks what was heard.
#[allow(clippy::too_many_arguments)]
fn voice_take(
    state: &AppState,
    transcripts: &super::transcript::TranscriptState,
    root: &std::path::Path,
    settings: &faceless::voice::VoiceSettings,
    speak: &dyn faceless::voice::Speak,
    with: super::transcript::TranscribeWith,
    redo: &[usize],
    progress: &mut dyn FnMut(f64, &str),
) -> Result<VoiceResult, String> {
    use faceless::voice;
    let root = root.to_path_buf();
    let draft = settings.model == faceless::kokoro::MODEL;
    let production = faceless::load(&root).ok_or("Not a faceless video")?;
    // What this narration is made from: it can only certify this reviewed script.
    let inputs = faceless::ready_inputs(&root, "voice").ok_or("Review the script first")?;
    let script = faceless::script::load_script(&root).ok_or("Write the script first")?;
    // The review itself, not only its stage record: of this script, with no blocker open,
    // before anything is paid for.
    let review = faceless::script::load_review(&root).ok_or("Review the script first")?;
    if review.script != faceless::script::script_hash(&root) {
        return Err("The review is of another script: review this one".into());
    }
    if !review.open_blockers().is_empty() {
        return Err("A blocker in the review is still open".into());
    }
    // A cast reads each line in its speaker's voice; the draft gives each speaker the free
    // voice nearest their own, the same on every draft.
    let mut cast = if production.genre.voices == faceless::genre::Voices::Cast {
        faceless::genre::load_cast(&root)
            .ok_or("Cast the speakers first (`faceless` `op: cast`)")?
            .voices
    } else {
        Default::default()
    };
    if draft {
        cast = faceless::kokoro::draft_cast(cast.iter().map(|(n, v)| (n.as_str(), v.as_str())));
    }
    let redo: Vec<usize> = redo.iter().filter_map(|n| n.checked_sub(1)).collect();
    let previous = voice::load(&root);
    let mut made = {
        let progress = std::sync::Mutex::new(&mut *progress);
        voice::make(&root, &script, settings, &cast, speak, &redo, &|f, m| {
            if let Ok(mut p) = progress.lock() {
                p(f * 0.7, m)
            }
        })?
    };
    if made.generated > 0 && !draft {
        crate::spend::record(
            &root,
            "Narration",
            "OpenRouter",
            made.cost_usd,
            &format!("{} scene(s), {}", made.generated, made.model),
        );
    }
    // Measured before anything else can fail, so a take over the format's length is always
    // said.
    let spoken_words: usize = script
        .scenes
        .iter()
        .map(|s| s.spoken().split_whitespace().count())
        .sum();
    made.length_problem = voice::length_problem(made.duration_us, production.format, spoken_words);
    let with_length = |e: String| match &made.length_problem {
        Some(problem) => format!("{e}\nLength: {problem}"),
        None => e,
    };
    let placed = place_and_transcribe(
        state,
        transcripts,
        &root,
        &made,
        previous.as_ref(),
        with,
        progress,
    )
    .map_err(with_length)?;
    let PlacedTake {
        asset_id,
        sound,
        transcript,
        diagnostics,
        graphics_moved,
        opened,
        same_file,
    } = placed;
    made.asset_id = asset_id;
    made.sound = Some(sound);
    let words: Vec<(String, u64, u64)> = transcript
        .words
        .iter()
        .filter(|w| w.kind == crate::transcript::WordKind::Word)
        .map(|w| (w.text.clone(), w.source_start_us, w.source_end_us))
        .collect();
    made.heard_words = words.len();
    made.issues = voice::heard_issues(&script, &made, &words);
    // A listen already given stays with the same audio.
    made.accepted = same_file && previous.as_ref().is_some_and(|p| p.accepted);
    made.inputs = inputs;
    let mut result = finish_voice(&root, made, diagnostics, opened)?;
    result.graphics_moved = graphics_moved;
    Ok(result)
}

/// A take on the timeline with its transcript.
struct PlacedTake {
    asset_id: Option<String>,
    sound: String,
    transcript: crate::transcript::Transcript,
    diagnostics: Vec<String>,
    graphics_moved: usize,
    opened: Option<OpenedProject>,
    /// The audio is the take already on the timeline.
    same_file: bool,
}

/// Puts `made` on the timeline in place of `previous` (kept when it is the same audio),
/// transcribes it `with`, and moves the graphics placed on the old take's words.
fn place_and_transcribe(
    state: &AppState,
    transcripts: &super::transcript::TranscriptState,
    root: &std::path::Path,
    made: &faceless::voice::Voice,
    previous: Option<&faceless::voice::Voice>,
    with: super::transcript::TranscribeWith,
    progress: &mut dyn FnMut(f64, &str),
) -> Result<PlacedTake, String> {
    progress(0.72, "Putting the narration on the timeline");
    let same_file = previous.is_some_and(|v| v.narration == made.narration && v.asset_id.is_some())
        && narration_on_timeline(state, previous.and_then(|v| v.asset_id.as_deref()));
    let (handle, asset_id, sound, opened) = if same_file {
        // Nothing changed in the audio: the narration on the timeline stays.
        let p = previous.expect("checked");
        let handle = {
            let guard = state.opened_project.lock();
            guard
                .as_ref()
                .ok_or("No opened project")?
                .summary
                .project_handle
                .clone()
        };
        (
            handle,
            p.asset_id.clone(),
            p.sound.clone().unwrap_or_default(),
            None,
        )
    } else {
        let previous_asset = previous.and_then(|v| v.asset_id.clone());
        let (opened, asset_id, sound) =
            place_narration(state, root, &made.narration, previous_asset.as_deref())?;
        (
            opened.project_handle.clone(),
            Some(asset_id),
            sound,
            Some(opened),
        )
    };
    let mut diagnostics = Vec::new();
    let transcript = match crate::transcript::store::load_transcript(root, &sound)? {
        Some(t) if same_file => t,
        _ => {
            progress(0.75, "Transcribing the narration");
            let result = super::transcript::transcript_run_impl(
                state,
                transcripts,
                handle,
                sound.clone(),
                with,
                &mut |p| progress(0.75 + p.fraction * 0.2, &p.message),
            )?;
            diagnostics = result.diagnostics;
            crate::transcript::store::load_transcript(root, &sound)?
                .ok_or("The transcript was not saved")?
        }
    };
    // A new take moves its words: the graphics placed on the old one's go with them.
    let mut opened = opened;
    let mut graphics_moved = 0;
    if !same_file {
        let old = previous.and_then(|p| {
            let sound = p.sound.as_deref()?;
            let transcript = crate::transcript::store::load_transcript(root, sound).ok()??;
            Some((narration_words(&transcript), p.duration_us))
        });
        if let Some((old, old_len)) = old {
            let pairs = faceless::visuals::narration_map(
                &old,
                old_len,
                &narration_words(&transcript),
                made.duration_us,
            );
            let (project, moved) = graphics_follow_narration(state, root, &pairs)?;
            graphics_moved = moved;
            opened = project.or(opened);
        }
    }
    Ok(PlacedTake {
        asset_id,
        sound,
        transcript,
        diagnostics,
        graphics_moved,
        opened,
        same_file,
    })
}

/// The narration's words (start, text), in its own time: it plays from 0:00.
fn narration_words(transcript: &crate::transcript::Transcript) -> Vec<(u64, String)> {
    transcript
        .words
        .iter()
        .filter(|w| w.kind == crate::transcript::WordKind::Word)
        .map(|w| (w.source_start_us, w.text.clone()))
        .collect()
}

/// Moves every graphic so it stays on the words it was placed on in the old take: its start,
/// end and action (`cue`) go where those moments fall in the new take (`pairs`, from
/// `visuals::narration_map`), as one undo step. Returns the project when anything moved, and
/// how many graphics did.
fn graphics_follow_narration(
    state: &AppState,
    root: &std::path::Path,
    pairs: &[(u64, u64)],
) -> Result<(Option<OpenedProject>, usize), String> {
    use faceless::visuals;
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    if reader.root() != root {
        return Err("The project changed while the narration was made".into());
    }
    let document = reader.document();
    let revision = document.revision;
    let mut next = document.clone();
    let mut moved = 0;
    let mut cues = Vec::new();
    for beat in visuals::gather(&next, root) {
        let start = visuals::map_time(pairs, beat.start_us);
        let end = visuals::map_time(pairs, beat.end_us).max(start + 1);
        let placed = (start, end) != (beat.start_us, beat.end_us);
        if placed {
            let clip = next
                .sequence
                .tracks
                .iter_mut()
                .flat_map(|t| t.clips.iter_mut())
                .find(|c| c.id == beat.clip_id)
                .ok_or("A graphic's clip is gone")?;
            clip.start_us = start;
            clip.duration_us = end - start;
        }
        let dir = crate::graphics::folder(root, &beat.asset_id);
        let cue = beat
            .cue_us
            .map(|at| {
                (visuals::map_time(pairs, at).saturating_sub(start) as f64 / 1e4).round() / 100.0
            })
            .filter(|&cue| {
                crate::graphics::read_source(&dir)
                    .ok()
                    .and_then(|s| s.variables.get("cue").and_then(|v| v.as_f64()))
                    != Some(cue)
            });
        if let Some(cue) = cue {
            cues.push((beat.asset_id.clone(), cue));
        }
        if placed || cue.is_some() {
            moved += 1;
        }
    }
    if moved == 0 {
        return Ok((None, 0));
    }
    for track in &mut next.sequence.tracks {
        track.clips.sort_by_key(|c| c.start_us);
    }
    crate::sequence::validate_sequence(&next.sequence, &next.assets)?;
    let mut kept_files = Vec::new();
    for (asset_id, cue) in cues {
        let dir = crate::graphics::folder(root, &asset_id);
        let mut source = crate::graphics::read_source(&dir)?;
        kept_files.push((asset_id.clone(), reader.keep_graphic_files(&asset_id)?));
        source
            .variables
            .insert("cue".into(), serde_json::json!(cue));
        crate::graphics::write_source(&dir, &source)?;
    }
    let label = "Graphics follow the new narration".to_string();
    let project = if kept_files.is_empty() {
        reader.name_next_step(label);
        Some(reader.commit_document(revision, next)?)
    } else {
        reader.commit_graphic_files(revision, kept_files, Some(next), label)?
    };
    state
        .playback
        .lock()
        .apply_document(&reader.history().current)?;
    Ok((project, moved))
}

/// Whether the open project's timeline still plays asset `id`.
fn narration_on_timeline(state: &AppState, id: Option<&str>) -> bool {
    let Some(id) = id else {
        return false;
    };
    let guard = state.opened_project.lock();
    guard
        .as_ref()
        .is_some_and(|r| r.document().sequence.clips().any(|(_, c)| c.asset == id))
}

/// Saves the voice stage's file and records the stage when there is nothing left to hear.
fn finish_voice(
    root: &std::path::Path,
    voice: faceless::voice::Voice,
    diagnostics: Vec<String>,
    opened: Option<OpenedProject>,
) -> Result<VoiceResult, String> {
    faceless::voice::save(root, &voice)?;
    let mut diagnostics = diagnostics;
    // A draft is for timing and visuals: what it was heard to say is checked on the real take,
    // so only its length holds it.
    let heard = voice.accepted
        || (voice.length_problem.is_none() && (voice.issues.is_empty() || voice.is_draft()));
    let fresh = faceless::ready_inputs(root, "voice").as_deref() == Some(voice.inputs.as_str());
    let done = if fresh && heard {
        faceless::record_stage_for(root, "voice", &voice.inputs)?
    } else {
        faceless::clear_stage(root, "voice")?;
        false
    };
    if !fresh || (heard && !done) {
        diagnostics.push(SCRIPT_CHANGED.into());
    }
    Ok(VoiceResult {
        voice,
        done,
        diagnostics,
        graphics_moved: 0,
        opened,
    })
}

/// The open production's narration, if voiced.
pub fn faceless_voice_get_impl(state: &AppState) -> Result<Option<faceless::voice::Voice>, String> {
    Ok(faceless::voice::load(&production_root(state)?))
}

const SCRIPT_CHANGED: &str = "The script or its review changed after this narration was \
     started, so it may not say what the script says now: voice it again (unchanged scenes are \
     not paid for again).";

const DRAFT_NOT_ACCEPTED: &str = "This is the free draft voice, for timing and visuals only: \
     voice the script without `draft` (the channel's voice) and accept that take.";

/// The user listened: the names and numbers flagged are right, and the length will do.
/// `narration`: the take they listened to (`Voice::narration`); a newer take is not accepted
/// for them. Narration made from an older script is never accepted.
pub fn faceless_voice_accept_impl(
    state: &AppState,
    narration: Option<&str>,
) -> Result<VoiceResult, String> {
    let root = production_root(state)?;
    let mut voice = faceless::voice::load(&root).ok_or("Voice the script first")?;
    if voice.is_draft() {
        return Err(DRAFT_NOT_ACCEPTED.into());
    }
    if narration.is_some_and(|n| n != voice.narration) {
        return Err("The narration was voiced again since: listen to the new take".into());
    }
    if faceless::ready_inputs(&root, "voice").as_deref() != Some(voice.inputs.as_str()) {
        return Err(SCRIPT_CHANGED.into());
    }
    voice.accepted = true;
    finish_voice(&root, voice, Vec::new(), None)
}

/// Imports the narration and puts it at the start of the timeline as speech, taking out an
/// earlier narration's clips and asset: one undo step. Returns the project, the asset's id and
/// its sound key.
fn place_narration(
    state: &AppState,
    root: &std::path::Path,
    narration: &str,
    previous: Option<&str>,
) -> Result<(OpenedProject, String, String), String> {
    use crate::sequence::edit::{apply, SequenceEdit};
    use crate::sequence::{Role, StreamKind};
    let file = root.join(faceless::DIR).join(narration);
    let mut asset = crate::media_bin::import(root, &file)?;
    asset.name = "Narration".into();
    let stream = asset
        .streams
        .iter_mut()
        .find(|s| s.kind == StreamKind::Sound)
        .ok_or("The narration has no sound")?;
    stream.role = Role::Mic;
    stream.name = "Narration".into();
    let sound = format!("{}.{}", asset.id, stream.id);
    let asset_id = asset.id.clone();
    let placed = (|| {
        let _guard = state.command_lock.lock();
        let mut opened = state.opened_project.lock();
        let reader = opened.as_mut().ok_or("No opened project")?;
        if reader.root() != root {
            return Err("The project changed while the narration was made".to_string());
        }
        let mut next = reader.document().clone();
        if let Some(old) = previous {
            let clip_ids: Vec<String> = next
                .sequence
                .clips()
                .filter(|(_, c)| c.asset == old)
                .map(|(_, c)| c.id.clone())
                .collect();
            if !clip_ids.is_empty() {
                next.sequence = apply(
                    &next.sequence,
                    &next.assets,
                    &SequenceEdit::Delete {
                        clip_ids,
                        ripple: Some(false),
                    },
                )?
                .0;
            }
            next.assets.retain(|a| a.id != old);
        }
        next.assets.push(asset.clone());
        next.sequence = apply(
            &next.sequence,
            &next.assets,
            &SequenceEdit::PlaceAsset {
                asset_id: asset_id.clone(),
                at_us: 0,
                track_id: None,
                streams: Vec::new(),
                range: None,
            },
        )?
        .0;
        let revision = reader.document().revision;
        reader.name_next_step("Narration".into());
        let project = reader.commit_document(revision, next)?;
        state
            .playback
            .lock()
            .apply_document(&reader.history().current)?;
        state
            .waveform_epoch
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(project)
    })();
    match placed {
        Ok(project) => Ok((project, asset_id, sound)),
        Err(error) => {
            crate::media_bin::remove_files(root, &asset);
            Err(error)
        }
    }
}

/// What the visuals check found.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VisualsResult {
    pub visuals: faceless::visuals::Visuals,
    /// Graphics stretched to meet the next.
    pub filled: usize,
    /// Where the first graphic started before `fill` moved it to 0:00.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opening_from_us: Option<u64>,
    pub done: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opened: Option<OpenedProject>,
}

/// Checks the open production's graphics against its narration and, with `fill`, first
/// starts the first one at 0:00 and stretches each to meet the next (one undo step). Records the stage when nothing blocks it.
pub fn faceless_visuals_impl(state: &AppState, fill: bool) -> Result<VisualsResult, String> {
    use faceless::visuals;
    let root = production_root(state)?;
    let production = faceless::load(&root).ok_or("Not a faceless video")?;
    let voice_done = faceless::stage_states(&root, &production)
        .iter()
        .any(|s| s.id == "voice" && s.state == faceless::StageState::Done);
    if !voice_done {
        return Err(
            "Visuals come after the voice: graphics are timed on the narration's words".into(),
        );
    }
    let sound = faceless::voice::load(&root)
        .and_then(|v| v.sound)
        .ok_or("Voice the script first")?;
    let _guard = state.command_lock.lock();
    let mut opened = state.opened_project.lock();
    let reader = opened.as_mut().ok_or("No opened project")?;
    if reader.root() != root {
        return Err("The project changed".into());
    }
    let mut project = None;
    let mut filled = 0;
    let mut opening_from_us = None;
    if fill {
        let document = reader.document();
        let revision = document.revision;
        let mut next = document.clone();
        // The first graphic starts at 0:00, its action still on its word.
        let mut kept_files = Vec::new();
        if let Some((asset_id, clip_id, start_us)) =
            visuals::late_opening(&visuals::gather(&next, &root))
        {
            next.sequence = crate::sequence::edit::apply(
                &next.sequence,
                &next.assets,
                &crate::sequence::edit::SequenceEdit::MoveClips {
                    clip_ids: vec![clip_id],
                    delta_us: -(start_us as i64),
                    track_id: None,
                    anchor_id: None,
                },
            )?
            .0;
            let dir = crate::graphics::folder(&root, &asset_id);
            let mut source = crate::graphics::read_source(&dir)?;
            let declared = crate::graphics::declarations(&dir)?;
            let cue = source.variables.get("cue").cloned().or_else(|| {
                declared
                    .iter()
                    .find(|d| d.id == "cue")
                    .map(|d| d.default.clone())
            });
            if let Some(cue) = cue.and_then(|v| v.as_f64()) {
                let shifted = ((cue + start_us as f64 / 1e6) * 100.0).round() / 100.0;
                kept_files.push((asset_id.clone(), reader.keep_graphic_files(&asset_id)?));
                source
                    .variables
                    .insert("cue".into(), serde_json::json!(shifted));
                crate::graphics::write_source(&dir, &source)?;
            }
            opening_from_us = Some(start_us);
        }
        let fills = visuals::fills(&visuals::gather(&next, &root), next.duration_us());
        if opening_from_us.is_some() || !fills.is_empty() {
            for (clip_id, to_us) in &fills {
                next.sequence = crate::sequence::edit::apply(
                    &next.sequence,
                    &next.assets,
                    &crate::sequence::edit::SequenceEdit::TrimClip {
                        clip_id: clip_id.clone(),
                        edge: crate::sequence::edit::Edge::End,
                        to_us: *to_us,
                        ripple: Some(false),
                    },
                )?
                .0;
            }
            let label = "Graphics meet each other".to_string();
            project = if kept_files.is_empty() {
                reader.name_next_step(label);
                Some(reader.commit_document(revision, next)?)
            } else {
                reader.commit_graphic_files(revision, kept_files, Some(next), label)?
            };
            state
                .playback
                .lock()
                .apply_document(&reader.history().current)?;
            filled = fills.len();
        }
    }
    let document = reader.document();
    let words: Vec<(u64, String)> = match crate::transcript::store::load_transcript(&root, &sound)?
    {
        Some(transcript) => crate::transcript::edit::view(
            &transcript,
            &document.transcript_clock(&sound)?,
            document.revision,
        )
        .words
        .into_iter()
        .filter(|w| w.word.kind == crate::transcript::WordKind::Word)
        .filter_map(|w| Some((w.edited_start_us?, w.word.text)))
        .collect(),
        None => Vec::new(),
    };
    let duration_us = document.duration_us();
    let mut beats = visuals::gather(document, &root);
    visuals::caption(&mut beats, &words);
    let hold = visuals::hold_for(&crate::preset::of(document), &production.genre);
    let (errors, notes) = visuals::judge(
        &beats,
        &words,
        duration_us,
        production.format,
        (hold.0, &hold.1),
        &production.genre,
    );
    let result = visuals::Visuals {
        beats,
        duration_us,
        errors,
        notes,
        at: chrono::Utc::now().to_rfc3339(),
    };
    drop(opened);
    visuals::save(&root, &result)?;
    let done = result.errors.is_empty();
    if done {
        faceless::record_stage(&root, "visuals")?;
    } else {
        faceless::clear_stage(&root, "visuals")?;
    }
    Ok(VisualsResult {
        visuals: result,
        filled,
        opening_from_us,
        done,
        opened: project,
    })
}

/// GEN-3: places the planned shots of `scenes` (1-based; none: every scene with shots), each
/// from its shot maker, back to back from the scene's first word, in one undo step. A
/// character's block for the maker comes from the library through the cast.
pub fn faceless_shots_impl(
    state: &AppState,
    project_handle: String,
    expected_revision: u64,
    scenes: &[usize],
) -> Result<(OpenedProject, Vec<super::graphics::VideoGraphicPlaced>), String> {
    let root = production_root(state)?;
    let production = faceless::load(&root).ok_or("Not a faceless video")?;
    let script = faceless::script::load_script(&root).ok_or("No script yet")?;
    let voice = faceless::voice::load(&root)
        .ok_or("Voice the script first: a scene's shots start where it is said")?;
    let sound = voice.sound.clone().ok_or("Voice the script first")?;
    // Each scene starts at its first word on the timeline; the first at 0:00. The words on the
    // timeline, each with who says it, go to the makers (a stick figure's mouth).
    let spoken: Vec<faceless::shots::SpokenWord>;
    let starts: Vec<u64> = {
        let opened = state.opened_project.lock();
        let reader = opened.as_ref().ok_or("No opened project")?;
        let document = reader.document();
        let view = match crate::transcript::store::load_transcript(&root, &sound)? {
            Some(transcript) => {
                crate::transcript::edit::view(
                    &transcript,
                    &document.transcript_clock(&sound)?,
                    document.revision,
                )
                .words
            }
            None => Vec::new(),
        };
        let words: Vec<(u64, u64)> = view
            .iter()
            .filter_map(|w| Some((w.word.source_start_us, w.edited_start_us?)))
            .collect();
        spoken = view
            .iter()
            .filter_map(|w| {
                Some(faceless::shots::SpokenWord {
                    text: w.word.text.clone(),
                    start_us: w.edited_start_us?,
                    end_us: w.edited_end_us?,
                    speaker: speaker_at(&voice, w.word.source_start_us),
                })
            })
            .collect();
        voice
            .scenes
            .iter()
            .enumerate()
            .map(|(i, scene)| match i {
                0 => 0,
                _ => words
                    .iter()
                    .find(|(source, _)| *source >= scene.start_us)
                    .map_or(scene.start_us, |(_, edited)| *edited),
            })
            .collect()
    };
    let cast = faceless::genre::load_cast(&root).unwrap_or_default();
    let library = crate::character_library::list(&crate::character_library::dir());
    let graphics = faceless::shots::plan(
        &script,
        &production.genre,
        &starts,
        scenes,
        &spoken,
        |name, maker| {
            let id = cast.characters.get(name)?;
            library
                .iter()
                .find(|c| &c.id == id)?
                .makers
                .get(maker)
                .cloned()
        },
    )?;
    super::graphics::project_graphics_add_impl(state, project_handle, expected_revision, graphics)
}

/// Who says the narration at `source_us`: the speaker of a scene's line there, else the narrator.
fn speaker_at(voice: &faceless::voice::Voice, source_us: u64) -> String {
    voice
        .scenes
        .iter()
        .flat_map(|scene| scene.lines.iter())
        .find(|line| (line.start_us..line.end_us).contains(&source_us))
        .map_or_else(
            || faceless::genre::NARRATOR.to_string(),
            |line| line.speaker.clone(),
        )
}

/// The open production's last visuals check, if any.
pub fn faceless_visuals_get_impl(
    state: &AppState,
) -> Result<Option<faceless::visuals::Visuals>, String> {
    Ok(faceless::visuals::load(&production_root(state)?))
}

/// One fact a scene cites, with the page words behind it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CitedFact {
    pub id: String,
    pub statement: String,
    pub quote: String,
    pub url: String,
    pub primary: bool,
}

/// The open production's script as the Script panel shows it (FCL-3).
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptView {
    pub script: faceless::script::Script,
    /// The script checked against the research now: what blocks, words and estimated length.
    pub check: faceless::script::Check,
    /// The format's length, in seconds.
    pub target_seconds: (f64, f64),
    /// Every fact the script cites, in the order first cited.
    pub facts: Vec<CitedFact>,
    /// Ids cited that the research no longer has.
    pub missing_facts: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<faceless::script::Review>,
    /// The review read this very script (not an earlier one).
    pub review_current: bool,
    /// When this revision was accepted: the review stage done with no open blocker.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted_at: Option<String>,
}

/// The open production's script with its check, cited facts and review; none before one is
/// written.
pub fn faceless_script_get_impl(state: &AppState) -> Result<Option<ScriptView>, String> {
    use faceless::script;
    let root = production_root(state)?;
    let production = faceless::load(&root).ok_or("Not a faceless video")?;
    let Some(written) = script::load_script(&root) else {
        return Ok(None);
    };
    let dossier = faceless::evidence::load(&root)
        .unwrap_or_else(|| faceless::evidence::Dossier::new(&production.topic));
    let check = script::check_in(
        &written,
        Some(&dossier),
        &production.genre,
        production.format,
        script::DEFAULT_SPEED,
    );
    let mut facts = Vec::new();
    let mut missing_facts = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for id in written
        .title_fact_ids
        .iter()
        .chain(written.scenes.iter().flat_map(|s| s.fact_ids.iter()))
    {
        if !seen.insert(id.clone()) {
            continue;
        }
        match dossier.facts.iter().find(|f| &f.id == id) {
            Some(f) => facts.push(CitedFact {
                id: f.id.clone(),
                statement: f.input.statement.clone(),
                quote: f.input.quote.clone(),
                url: f.input.url.clone(),
                primary: f.primary,
            }),
            None => missing_facts.push(id.clone()),
        }
    }
    let review = script::load_review(&root);
    let review_current = review
        .as_ref()
        .is_some_and(|r| r.script == script::script_hash(&root));
    let review_done = faceless::stage_states(&root, &production)
        .iter()
        .any(|s| s.id == "review" && s.state == faceless::StageState::Done);
    let accepted_at = review_done
        .then(|| production.stages.get("review").map(|r| r.at.clone()))
        .flatten();
    Ok(Some(ScriptView {
        script: written,
        check,
        target_seconds: script::seconds(production.format),
        facts,
        missing_facts,
        review,
        review_current,
        accepted_at,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(path: &std::path::Path, seconds: u64) {
        let samples: Vec<i16> = (0..48_000 * seconds)
            .map(|i| ((i as f64 * 0.05).sin() * 8000.0) as i16)
            .collect();
        std::fs::write(
            path,
            crate::fixtures::generate_pcm16_wav(48_000, 1, &samples),
        )
        .unwrap();
    }

    /// GEN-5 review: a production of one shape never takes a preset fixed to the other.
    #[test]
    fn a_preset_for_the_other_shape_is_refused() {
        let preset = |name: &str| {
            crate::preset::builtin()
                .into_iter()
                .find(|p| p.name == name)
                .unwrap()
        };
        let long = preset(crate::preset::STICKMAN_LONG);
        let short = preset(crate::preset::STICKMAN_SHORT);
        assert!(fits_the_format(&long, Format::Long).is_ok());
        assert!(fits_the_format(&short, Format::Short).is_ok());
        let wrong = fits_the_format(&long, Format::Short).unwrap_err();
        assert!(
            wrong.contains("\"Stickman short\", or `format` long"),
            "{wrong}"
        );
        let wrong = fits_the_format(&short, Format::Long).unwrap_err();
        assert!(
            wrong.contains("\"Stickman long\", or `format` short"),
            "{wrong}"
        );
        // The explainers: Faceless long sets no frame, but is still the long one.
        let explainer = preset(crate::preset::FACELESS_LONG);
        let wrong = fits_the_format(&explainer, Format::Short).unwrap_err();
        assert!(wrong.contains("\"Faceless short\""), "{wrong}");
        assert!(fits_the_format(&preset(crate::preset::FACELESS_SHORT), Format::Short).is_ok());
    }

    #[test]
    fn the_narration_goes_on_the_timeline_as_speech_and_replaces_the_last() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = faceless::create(dir.path(), "Narrated", Format::Short, &[]).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        let voice_dir = faceless::voice::folder(&root);
        std::fs::create_dir_all(&voice_dir).unwrap();
        tone(&voice_dir.join("a.wav"), 3);
        tone(&voice_dir.join("b.wav"), 5);
        let (_, first, sound) = place_narration(state, &root, "voice/a.wav", None).unwrap();
        assert_eq!(sound, format!("{first}.sound0"));
        let check = |id: &str, seconds: u64| {
            let opened = state.opened_project.lock();
            let document = opened.as_ref().unwrap().document();
            let asset = document.asset(id).unwrap();
            assert_eq!(asset.streams[0].role, crate::sequence::Role::Mic);
            assert_eq!(document.assets.len(), 1, "the last narration is gone");
            let clips: Vec<_> = document.sequence.clips().collect();
            assert_eq!(clips.len(), 1);
            assert_eq!(clips[0].1.start_us, 0);
            assert!(clips.iter().all(|(_, c)| c.asset == id));
            let length = document.duration_us();
            assert!(length.abs_diff(seconds * 1_000_000) < 50_000, "{length}");
        };
        check(&first, 3);
        let (_, second, _) = place_narration(state, &root, "voice/b.wav", Some(&first)).unwrap();
        check(&second, 5);
    }

    /// A voiced production with two parts: visuals block on the empty opening (the narration's
    /// lead-in) and the gap between them until `fill` closes both, and then the stage is done.
    #[test]
    fn visuals_close_their_gaps_and_record_the_stage() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = faceless::create(dir.path(), "Visual", Format::Short, &[]).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        let voice_dir = faceless::voice::folder(&root);
        std::fs::create_dir_all(&voice_dir).unwrap();
        tone(&voice_dir.join("n.wav"), 12);
        let (_, asset, sound) = place_narration(state, &root, "voice/n.wav", None).unwrap();
        for id in ["research", "script", "review"] {
            let stage = faceless::STAGES.iter().find(|s| s.id == id).unwrap();
            std::fs::write(root.join(faceless::DIR).join(stage.file), id).unwrap();
            faceless::record_stage(&root, id).unwrap();
        }
        let voice = faceless::voice::Voice {
            asset_id: Some(asset),
            sound: Some(sound),
            ..Default::default()
        };
        faceless::voice::save(&root, &voice).unwrap();
        faceless::record_stage(&root, "voice").unwrap();
        let (handle, revision) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.summary.revision,
            )
        };
        let graphic = |template: &str, at_us: u64, source: Option<&str>| {
            super::super::graphics::VideoGraphic {
                from: super::super::graphics::ShortGraphicFrom::Template {
                    template: template.into(),
                },
                at_us,
                length_us: Some(3_000_000),
                name: None,
                variables: source
                    .map(|s| serde_json::Map::from_iter([("source".into(), s.into())]))
                    .unwrap_or_default(),
                html: None,
            }
        };
        super::super::graphics::project_graphics_add_impl(
            state,
            handle.clone(),
            revision,
            vec![
                graphic("headline", 500_000, Some("Source: test page")),
                graphic("bars", 6_000_000, Some("")),
            ],
        )
        .unwrap();
        let checked = faceless_visuals_impl(state, false).unwrap();
        assert!(!checked.done);
        assert_eq!(
            checked.visuals.errors.len(),
            3,
            "{:?}",
            checked.visuals.errors
        );
        assert!(
            checked.visuals.errors[0].contains("opens on an empty frame"),
            "{:?}",
            checked.visuals.errors
        );
        let filled = faceless_visuals_impl(state, true).unwrap();
        assert_eq!(filled.filled, 2);
        assert_eq!(filled.opening_from_us, Some(500_000));
        assert!(filled.done, "{:?}", filled.visuals.errors);
        let beats = &filled.visuals.beats;
        assert_eq!(beats[0].start_us, 0);
        assert_eq!(
            beats[0].cue_us,
            Some(1_700_000),
            "the headline's action stays where it was (its own cue 1.2 s in)"
        );
        assert_eq!(beats[0].end_us, beats[1].start_us);
        assert_eq!(beats[1].end_us, filled.visuals.duration_us);
        assert_eq!(beats[1].cue_us, Some(7_000_000), "bars' own cue, 1 s in");
        let production = faceless::load(&root).unwrap();
        assert!(faceless::stage_states(&root, &production)
            .iter()
            .any(|s| s.id == "visuals" && s.state == faceless::StageState::Done));
        // GAP-039: a quote with no `source` would credit the template's example publisher.
        let revision = state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .summary
            .revision;
        super::super::graphics::project_graphics_add_impl(
            state,
            handle,
            revision,
            vec![graphic("quote", 0, None)],
        )
        .unwrap();
        let checked = faceless_visuals_impl(state, false).unwrap();
        assert!(!checked.done);
        assert!(
            checked
                .visuals
                .errors
                .iter()
                .any(|e| e.contains("example source tag")),
            "{:?}",
            checked.visuals.errors
        );
    }

    /// GAP-008: narration made from script A never certifies script B, whether accepted late
    /// or finished after B's review.
    #[test]
    fn graphics_follow_a_new_take_of_the_narration() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = faceless::create(dir.path(), "Retake", Format::Short, &[]).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        let voice_dir = faceless::voice::folder(&root);
        std::fs::create_dir_all(&voice_dir).unwrap();
        tone(&voice_dir.join("n.wav"), 12);
        place_narration(state, &root, "voice/n.wav", None).unwrap();
        let (handle, revision) = {
            let opened = state.opened_project.lock();
            let reader = opened.as_ref().unwrap();
            (
                reader.summary.project_handle.clone(),
                reader.summary.revision,
            )
        };
        let graphic = |template: &str, at_us: u64| super::super::graphics::VideoGraphic {
            from: super::super::graphics::ShortGraphicFrom::Template {
                template: template.into(),
            },
            at_us,
            length_us: Some(3_000_000),
            name: None,
            variables: serde_json::Map::from_iter([("source".into(), "".into())]),
            html: None,
        };
        super::super::graphics::project_graphics_add_impl(
            state,
            handle,
            revision,
            vec![graphic("headline", 1_000_000), graphic("bars", 6_000_000)],
        )
        .unwrap();
        // The new take says the words from 1 s on 40% slower until 6 s, then 2 s later.
        let s = |x: f64| (x * 1e6) as u64;
        let pairs = [
            (0, 0),
            (s(1.0), s(1.0)),
            (s(6.0), s(8.0)),
            (s(12.0), s(14.0)),
        ];
        let (opened, moved) = graphics_follow_narration(state, &root, &pairs).unwrap();
        assert!(opened.is_some());
        assert_eq!(moved, 2);
        let document = state
            .opened_project
            .lock()
            .as_ref()
            .unwrap()
            .document()
            .clone();
        let beats = faceless::visuals::gather(&document, &root);
        let at: Vec<_> = beats
            .iter()
            .map(|b| (b.start_us, b.end_us, b.cue_us))
            .collect();
        assert_eq!(
            at,
            vec![
                // The headline's action, 1.2 s in, was at 2.2 s: now at 2.68 s.
                (s(1.0), s(5.2), Some(s(2.68))),
                (s(8.0), s(11.0), Some(s(9.0))),
            ]
        );
        // The same take again moves nothing.
        let (opened, moved) =
            graphics_follow_narration(state, &root, &[(0, 0), (s(12.0), s(12.0))]).unwrap();
        assert!(opened.is_none());
        assert_eq!(moved, 0);
    }

    #[test]
    fn old_narration_cannot_certify_a_newer_script() {
        let dir = tempfile::tempdir().unwrap();
        let root = faceless::create(dir.path(), "Bound", Format::Short, &[]).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        let write = |id: &str, text: &str| {
            let stage = faceless::STAGES.iter().find(|s| s.id == id).unwrap();
            std::fs::write(root.join(faceless::DIR).join(stage.file), text).unwrap();
            faceless::record_stage(&root, id).unwrap();
        };
        for id in ["research", "script", "review"] {
            write(id, &format!("{id} A"));
        }
        let voice = faceless::voice::Voice {
            narration: "voice/narration-a.wav".into(),
            issues: vec![faceless::voice::Issue {
                scene: 1,
                kind: "number".into(),
                expected: "4".into(),
            }],
            inputs: faceless::ready_inputs(&root, "voice").unwrap(),
            ..Default::default()
        };
        faceless::voice::save(&root, &voice).unwrap();
        // The script and its review move on to B; A's narration is still the voice file.
        write("script", "script B");
        write("review", "review B");
        let voice_state = || {
            let production = faceless::load(&root).unwrap();
            faceless::stage_states(&root, &production)
                .into_iter()
                .find(|s| s.id == "voice")
                .unwrap()
                .state
        };
        let refused = faceless_voice_accept_impl(state, Some("voice/narration-a.wav"));
        assert!(refused.err().unwrap().contains("changed"));
        assert!(faceless_voice_accept_impl(state, None).is_err());
        assert_ne!(voice_state(), faceless::StageState::Done);
        assert!(!faceless::voice::load(&root).unwrap().accepted);
        // A generation started on A that finishes now is kept but not done.
        let late = finish_voice(&root, voice.clone(), Vec::new(), None).unwrap();
        assert!(!late.done);
        assert!(late
            .diagnostics
            .iter()
            .any(|d| d.contains("voice it again")));
        assert_ne!(voice_state(), faceless::StageState::Done);
        // Narration made from B can be accepted, but only the take that was heard.
        let current = faceless::voice::Voice {
            inputs: faceless::ready_inputs(&root, "voice").unwrap(),
            ..voice
        };
        faceless::voice::save(&root, &current).unwrap();
        assert!(faceless_voice_accept_impl(state, Some("voice/narration-old.wav")).is_err());
        let accepted = faceless_voice_accept_impl(state, Some("voice/narration-a.wav")).unwrap();
        assert!(accepted.done && accepted.voice.accepted);
        assert_eq!(voice_state(), faceless::StageState::Done);
    }

    /// A reviewed fiction short (no research) of one scene saying `narration`, opened.
    fn reviewed_short(dir: &std::path::Path, narration: &str) -> std::path::PathBuf {
        let genre = faceless::genre::Genre {
            story: faceless::genre::Story::Fiction,
            ..Default::default()
        };
        let root = faceless::create_in(dir, "Draft", Format::Short, &[], &genre).unwrap();
        let script = faceless::script::Script {
            title: "A draft".into(),
            scenes: vec![faceless::script::Scene {
                narration: narration.into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        crate::files::save_json(&faceless::script::script_path(&root), &script).unwrap();
        faceless::record_stage(&root, "script").unwrap();
        faceless::script::save_review(&root, vec![], serde_json::Value::Null).unwrap();
        root
    }

    /// Silence as long as its words take at 2.4 a second, as WAV, like the draft voice's.
    struct Quiet;

    impl faceless::voice::Speak for Quiet {
        fn speak(&self, _: &str, _: &str, text: &str, _: &str) -> Result<Vec<u8>, String> {
            let seconds = text.split_whitespace().count() as f64 / 2.4;
            let samples = vec![0i16; (16_000.0 * seconds) as usize];
            Ok(crate::fixtures::generate_pcm16_wav(16_000, 1, &samples))
        }

        fn extension(&self) -> &'static str {
            "wav"
        }
    }

    /// FCL-12: a draft take is transcribed by Parakeet on this computer, never online, and a
    /// take over the short's 58 s says so even when what follows fails.
    #[test]
    fn a_draft_is_timed_locally_and_a_long_take_is_reported() {
        if !crate::media::ffmpeg::available() {
            return;
        }
        let with = draft_transcription();
        assert_eq!(
            with.provider,
            Some(crate::transcript::ProviderKind::Parakeet)
        );
        assert_eq!(
            with.language,
            Some(crate::transcript::SpokenLanguage::English)
        );
        let dir = tempfile::tempdir().unwrap();
        // 180 words: 75 s read, 62.5 s at the channel's 1.2x.
        let narration = vec!["word"; 180].join(" ");
        let root = reviewed_short(dir.path(), &narration);
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        let settings = faceless::voice::VoiceSettings {
            model: faceless::kokoro::MODEL.into(),
            voice: faceless::kokoro::VOICE.into(),
            ..Default::default()
        };
        // Parakeet isn't here (no model, or no feature in this build): the take is not sent
        // anywhere else, and its length is still said.
        let error = voice_take(
            state,
            &host.transcripts,
            &root,
            &settings,
            &Quiet,
            with,
            &[],
            &mut |_, _| {},
        )
        .err()
        .unwrap();
        assert!(error.to_lowercase().contains("parakeet"), "{error}");
        assert!(
            error.contains("Length: The narration runs 63 s, outside the short format's 30-58 s"),
            "{error}"
        );
        assert!(
            crate::spend::load(&root).is_empty(),
            "a draft spends nothing"
        );
    }

    /// FCL-12: a draft is never accepted, and holds the voice stage only by its length: what
    /// it was heard to say is checked on the real take.
    #[test]
    fn a_draft_is_not_accepted_and_its_issues_hold_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = reviewed_short(dir.path(), "It walks at 4 km per hour.");
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        let draft = faceless::voice::Voice {
            model: faceless::kokoro::MODEL.into(),
            narration: "voice/narration-d.wav".into(),
            issues: vec![faceless::voice::Issue {
                scene: 1,
                kind: "number".into(),
                expected: "4".into(),
            }],
            inputs: faceless::ready_inputs(&root, "voice").unwrap(),
            ..Default::default()
        };
        let finished = finish_voice(&root, draft.clone(), Vec::new(), None).unwrap();
        assert!(finished.done, "a draft's issues don't hold its visuals");
        let refused = faceless_voice_accept_impl(state, Some("voice/narration-d.wav"));
        assert!(refused.err().unwrap().contains("without `draft`"));
        assert!(!faceless::voice::load(&root).unwrap().accepted);
        let long = faceless::voice::Voice {
            length_problem: Some("The narration runs 62 s".into()),
            ..draft
        };
        assert!(!finish_voice(&root, long, Vec::new(), None).unwrap().done);
    }

    /// GEN-2 dogfood: a cast genre's voice, draft too, says the cast comes first and who
    /// lacks a voice, before any download (it said "Review the script first" after Parakeet's).
    #[test]
    fn a_cast_is_asked_for_before_the_voice_downloads_anything() {
        use faceless::genre::{Genre, ScriptKind, Story, Voices};
        use faceless::script::{Line, Scene, Script};
        let dir = tempfile::tempdir().unwrap();
        let genre = Genre {
            story: Story::Fiction,
            script: ScriptKind::Lines,
            voices: Voices::Cast,
            ..Default::default()
        };
        let root = faceless::create_in(dir.path(), "Cast", Format::Short, &[], &genre).unwrap();
        let line = |speaker: &str| Line {
            speaker: speaker.into(),
            text: "The storm is coming from the west tonight.".into(),
            emotion: String::new(),
        };
        let script = Script {
            title: "A storm".into(),
            scenes: vec![Scene {
                lines: vec![line("narrator"), line("Mara"), line("Robo")],
                ..Default::default()
            }],
            ..Default::default()
        };
        crate::files::save_json(&faceless::script::script_path(&root), &script).unwrap();
        faceless::record_stage(&root, "script").unwrap();
        faceless::script::save_review(&root, vec![], serde_json::Value::Null).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        let mut said = Vec::new();
        let error = faceless_voice_impl(state, &host.transcripts, &[], true, &mut |_, m| {
            said.push(m.to_string())
        })
        .err()
        .unwrap();
        assert!(error.contains("after the cast"), "{error}");
        assert!(
            error.contains("Mara, Robo"),
            "the narrator needs no cast: {error}"
        );
        assert!(said.is_empty(), "nothing downloaded: {said:?}");
    }

    /// The Script panel's view: cited facts in order, a missing one named, and the revision
    /// accepted only once a review of this very script has no open blocker.
    #[test]
    fn the_script_view_shows_cited_facts_and_the_accepted_revision() {
        use faceless::script::{Finding, Scene, Script};
        let dir = tempfile::tempdir().unwrap();
        let root = faceless::create(dir.path(), "Robot", Format::Short, &[]).unwrap();
        let host = crate::mcp::tests_support::BareHost::default();
        let state = &host.state;
        super::super::open_project_impl(state, root.to_string_lossy().into()).unwrap();
        assert!(faceless_script_get_impl(state).unwrap().is_none());
        let mut dossier = faceless::evidence::Dossier::new("Robot");
        dossier.facts.push(faceless::evidence::Fact {
            id: "f1".into(),
            input: faceless::evidence::FactInput {
                statement: "It walks at 4 km per hour".into(),
                quote: "the robot walks at 4 km per hour".into(),
                url: "https://example.com/a".into(),
                kind: None,
                scope: None,
                uncertainty: None,
                counterpoint: None,
                number_context: None,
            },
            domain: "example.com".into(),
            primary: true,
            source_date: None,
        });
        crate::files::save_json(&faceless::evidence::dossier_path(&root), &dossier).unwrap();
        faceless::record_stage(&root, "research").unwrap();
        let script = Script {
            title: "A robot that walks".into(),
            scenes: vec![
                Scene {
                    narration: "It walks at 4 km per hour.".into(),
                    fact_ids: vec!["f1".into()],
                    ..Default::default()
                },
                Scene {
                    narration: "Nobody has tested it outside.".into(),
                    fact_ids: vec!["f1".into(), "f9".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        crate::files::save_json(&faceless::script::script_path(&root), &script).unwrap();
        faceless::record_stage(&root, "script").unwrap();
        let view = faceless_script_get_impl(state).unwrap().unwrap();
        assert_eq!(view.facts.len(), 1);
        assert_eq!(view.facts[0].id, "f1");
        assert_eq!(view.missing_facts, ["f9"]);
        assert!(view.check.words > 0 && view.check.estimated_seconds > 0.0);
        assert_eq!(view.target_seconds, (30.0, 58.0));
        assert!(view.review.is_none() && !view.review_current && view.accepted_at.is_none());

        let finding = |severity: &str| Finding {
            review: "fairness".into(),
            claim: "Nobody has tested it outside.".into(),
            severity: severity.into(),
            ..Default::default()
        };
        faceless::script::save_review(&root, vec![finding("blocker")], serde_json::Value::Null)
            .unwrap();
        let view = faceless_script_get_impl(state).unwrap().unwrap();
        assert!(view.review_current, "the review read this script");
        assert!(view.accepted_at.is_none(), "an open blocker holds it");
        faceless::script::save_review(&root, vec![finding("minor")], serde_json::Value::Null)
            .unwrap();
        let view = faceless_script_get_impl(state).unwrap().unwrap();
        assert!(view.accepted_at.is_some());
        // A changed script is no longer the reviewed one.
        let mut changed = script;
        changed.scenes[1].narration = "It has not been tested outside.".into();
        crate::files::save_json(&faceless::script::script_path(&root), &changed).unwrap();
        let view = faceless_script_get_impl(state).unwrap().unwrap();
        assert!(!view.review_current && view.accepted_at.is_none());
    }

    /// One short sentence through OpenRouter on the real key, with the channel's voice or each
    /// of `AEROEDITS_VOICES=<model>|<voice>|<how>|<text>;…`, into `AEROEDITS_VOICES_OUT`. Run by
    /// hand: `cargo test --lib live_voice -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_voice() {
        use faceless::voice::{OpenRouter, Speak, VoiceSettings};
        let speak = OpenRouter::from_keychain().expect("an OpenRouter key");
        if let Ok(asked) = std::env::var("AEROEDITS_VOICES") {
            let out = std::path::PathBuf::from(std::env::var("AEROEDITS_VOICES_OUT").unwrap());
            let speak = &speak;
            let out = &out;
            std::thread::scope(|scope| {
                for (n, one) in asked.split(';').enumerate() {
                    scope.spawn(move || {
                        let parts: Vec<&str> = one.split('|').collect();
                        let [model, voice, how, text] = parts[..] else {
                            panic!("{one}: not <model>|<voice>|<how>|<text>");
                        };
                        let name = model.rsplit('/').next().unwrap();
                        match speak.speak(model, voice, text, how) {
                            Ok(audio) => {
                                std::fs::write(
                                    out.join(format!("{n:02}-{name}-{voice}.mp3")),
                                    &audio,
                                )
                                .unwrap();
                                println!("ok {n:02} {name} {voice} {} bytes", audio.len());
                            }
                            Err(e) => println!("FAILED {n:02} {name} {voice}: {e}"),
                        }
                    });
                }
            });
            return;
        }
        let settings = VoiceSettings::default();
        let audio = speak
            .speak(
                &settings.model,
                &settings.voice,
                "This is a test of the voice.",
                "",
            )
            .unwrap();
        let file = std::env::temp_dir().join("aeroedits-live-voice.mp3");
        std::fs::write(&file, &audio).unwrap();
        let length = crate::media::ffmpeg::duration_us(&file).unwrap();
        println!(
            "{} bytes, {length} us, price per char {:?}, at {}",
            audio.len(),
            speak.price_per_char(&settings.model),
            file.display()
        );
        assert!(length > 500_000);
    }
}
