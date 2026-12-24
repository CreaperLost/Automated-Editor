//! Project-scoped silence analysis over E2 PCM segments.
use super::manifest::TrackType;
use super::pcm::{PcmReader, READ_FRAME_CHUNK};
use super::reader::safe_path;
use super::waveform::WaveformTrackContext;
use crate::dsp::silence::{
    channel_policy_name, finalize_regions, resolve_threshold, silent_runs, ChannelPolicy,
    KeptMoment, LevelBlock, SilenceConfig, SilenceCutInterval, SilenceDetectionResult,
    SoundThreshold, StreamingSilenceDetector,
};
use crate::sequence::Clip;
use crate::timeline::TimelineMapper;
use std::fs;

const MAX_DIAGNOSTICS: usize = 32;
/// A segment file that ends this close to its stated end is whole (frame rounding).
const SEGMENT_SEAM_US: u64 = 1_000;

/// Fixed protection for the secondary source: even quiet, brief sounds count. It is
/// independent of silence presets and has no minimum sound duration. Only measured,
/// near-zero PCM is cuttable; unavailable audio remains protected by the coverage scan.
/// Apply sound margins after mapping onto timeline clips, so they survive trimmed edges.
pub(crate) fn secondary_audio_guard_config() -> SilenceConfig {
    SilenceConfig {
        threshold_db: -90.0,
        min_duration_ms: 1,
        padding_ms: 0,
        window_ms: Some(10),
        step_ms: Some(5),
        channel_policy: Some("max_peak".into()),
        ..SilenceConfig::default()
    }
}

/// Silence found on one audio track, in source time, before it is mapped onto the edit.
pub(crate) struct SilenceScan {
    /// Silent ranges after the minimum-duration filter and padding.
    pub source_ranges: Vec<(u64, u64)>,
    /// Source ranges whose audio was actually read. Anything outside is a gap, not silence.
    pub covered: Vec<(u64, u64)>,
    pub sample_rate: u32,
    pub channels: u16,
    pub policy: ChannelPolicy,
    pub diagnostics: Vec<String>,
    pub threshold_db: f32,
}

pub(crate) fn scan_track_silence(
    ctx: &WaveformTrackContext,
    config: &SilenceConfig,
) -> Result<SilenceScan, String> {
    let raw = scan_pcm_blocks(ctx, config)?;
    let threshold_db = resolve_threshold(&raw.blocks, config);
    let runs = crate::dsp::speech::without(silent_runs(&raw.blocks, threshold_db), &raw.speech);
    Ok(SilenceScan {
        source_ranges: finalize_regions(runs, config),
        covered: raw.covered,
        sample_rate: raw.sample_rate,
        channels: raw.channels,
        policy: raw.policy,
        diagnostics: raw.diagnostics,
        threshold_db,
    })
}

struct RawPcmScan {
    blocks: Vec<LevelBlock>,
    speech: Vec<(u64, u64)>,
    covered: Vec<(u64, u64)>,
    sample_rate: u32,
    channels: u16,
    policy: ChannelPolicy,
    diagnostics: Vec<String>,
}

fn scan_pcm_blocks(
    ctx: &WaveformTrackContext,
    config: &SilenceConfig,
) -> Result<RawPcmScan, String> {
    config.validate()?;
    if !matches!(ctx.track_type, TrackType::MicAudio | TrackType::SystemAudio) {
        return Err("Track is not audio".into());
    }
    let policy = config.resolved_policy()?;
    let mut diagnostics = Vec::new();
    let mut blocks: Vec<LevelBlock> = Vec::new();
    let mut detector: Option<StreamingSilenceDetector> = None;
    let mut sample_rate = 0u32;
    let mut channels = 0u16;

    if ctx.segments.is_empty() {
        push_diagnostic(
            &mut diagnostics,
            "Audio track is empty; no PCM segments to analyze",
        );
        return Ok(RawPcmScan {
            blocks,
            speech: Vec::new(),
            covered: Vec::new(),
            sample_rate,
            channels,
            policy,
            diagnostics,
        });
    }
    let mut covered = Vec::new();
    // Speech the model hears is never silence (SND-6).
    let guarding = config.speech_guard.unwrap_or(false);
    let mut guard: Option<(u32, crate::dsp::speech::SpeechDetector)> = None;
    let mut speech: Vec<(u64, u64)> = Vec::new();

    for segment in &ctx.segments {
        let path = match safe_path(&ctx.root, &segment.relative_path) {
            Ok(path) => path,
            Err(error) => {
                reset_detector(&mut detector, &mut blocks);
                push_diagnostic(
                    &mut diagnostics,
                    &format!(
                        "Unsafe audio path treated as a gap, not silence: {} ({error})",
                        segment.relative_path
                    ),
                );
                continue;
            }
        };
        if !segment.available || !path.is_file() {
            reset_detector(&mut detector, &mut blocks);
            push_diagnostic(
                &mut diagnostics,
                &format!(
                    "Missing file treated as a gap, not silence: {}",
                    segment.relative_path
                ),
            );
            continue;
        }
        let file_len = match fs::metadata(&path) {
            Ok(meta) => meta.len(),
            Err(_) => {
                reset_detector(&mut detector, &mut blocks);
                push_diagnostic(
                    &mut diagnostics,
                    &format!(
                        "Missing file treated as a gap, not silence: {}",
                        segment.relative_path
                    ),
                );
                continue;
            }
        };
        if file_len != segment.size_bytes {
            reset_detector(&mut detector, &mut blocks);
            push_diagnostic(
                &mut diagnostics,
                &format!(
                    "Size-mismatched audio treated as a gap, not silence: {}",
                    segment.relative_path
                ),
            );
            continue;
        }

        let mut reader = match PcmReader::open(&path) {
            Ok(reader) => reader,
            Err(error) => {
                reset_detector(&mut detector, &mut blocks);
                push_diagnostic(
                    &mut diagnostics,
                    &format!(
                        "Unsupported encoding treated as a gap, not silence: {} ({error})",
                        segment.relative_path
                    ),
                );
                continue;
            }
        };
        let info = reader.info().clone();
        if guarding
            && guard
                .as_ref()
                .is_none_or(|(rate, _)| *rate != info.sample_rate)
        {
            if let Some((_, done)) = guard.take() {
                speech.extend(done.finish());
            }
            guard = Some((
                info.sample_rate,
                crate::dsp::speech::SpeechDetector::new(info.sample_rate),
            ));
        }
        if let Some(active) = detector.as_mut() {
            if active.sample_rate() != info.sample_rate || active.channels() != info.channels {
                blocks.extend(active.take_blocks());
                detector = None;
            }
        }
        if detector.is_none() {
            match StreamingSilenceDetector::new(info.sample_rate, info.channels, config) {
                Ok(created) => {
                    sample_rate = info.sample_rate;
                    channels = info.channels;
                    if let ChannelPolicy::Channel(index) = policy {
                        if index as usize >= info.channels as usize {
                            return Err("Selected silence channel is out of range".into());
                        }
                    }
                    detector = Some(created);
                }
                Err(error) => {
                    push_diagnostic(&mut diagnostics, &error);
                    continue;
                }
            }
        }

        let ch = info.channels as usize;
        let mut interleaved = vec![0.0f32; READ_FRAME_CHUNK * ch];
        let mut frame_index = 0u64;
        let mut feed_failed = None;
        let mut read_failed = false;
        loop {
            let frames = match reader.read_frames(&mut interleaved, READ_FRAME_CHUNK) {
                Ok(0) => break,
                Ok(frames) => frames,
                Err(error) => {
                    push_diagnostic(
                        &mut diagnostics,
                        &format!(
                            "Unreadable audio treated as a gap, not silence: {} ({error})",
                            segment.relative_path
                        ),
                    );
                    reset_detector(&mut detector, &mut blocks);
                    read_failed = true;
                    break;
                }
            };
            let local_us = info.frame_us(frame_index);
            let source_us = segment.start_us.saturating_add(local_us);
            if source_us >= segment.end_us {
                break;
            }
            let mut use_frames = frames;
            while use_frames > 0 {
                let end_us = segment
                    .start_us
                    .saturating_add(info.frame_us(frame_index + use_frames as u64));
                if end_us <= segment.end_us {
                    break;
                }
                use_frames -= 1;
            }
            if use_frames == 0 {
                break;
            }
            // Muted moments (mouth noises) are silence to pause detection.
            let chunk_end = segment
                .start_us
                .saturating_add(info.frame_us(frame_index + use_frames as u64));
            let first = ctx.muted.partition_point(|&(_, b)| b <= source_us);
            if ctx.muted.get(first).is_some_and(|&(a, _)| a < chunk_end) {
                for i in 0..use_frames {
                    let at = segment
                        .start_us
                        .saturating_add(info.frame_us(frame_index + i as u64));
                    let k = ctx.muted.partition_point(|&(_, b)| b <= at);
                    if ctx.muted.get(k).is_some_and(|&(a, _)| a <= at) {
                        interleaved[i * ch..(i + 1) * ch].fill(0.0);
                    }
                }
            }
            let samples = &interleaved[..use_frames * ch];
            if let Some((rate, speech)) = guard.as_mut() {
                speech.feed(samples, ch, source_us, *rate);
            }
            if let Some(active) = detector.as_mut() {
                if let Err(error) = active.feed(samples, source_us) {
                    feed_failed = Some(error);
                    break;
                }
            }
            frame_index += use_frames as u64;
        }
        if let Some(error) = feed_failed {
            return Err(error);
        }
        if !read_failed && detector.is_some() {
            let mut read_end = segment.start_us.saturating_add(info.frame_us(frame_index));
            // Frame rounding leaves a file a few microseconds short of where the next one
            // starts; that is not a hole, and treating it as one dropped every word gap
            // spanning two segment files.
            if read_end < segment.end_us && segment.end_us - read_end <= SEGMENT_SEAM_US {
                read_end = segment.end_us;
            }
            if read_end > segment.start_us {
                covered.push((segment.start_us, read_end.min(segment.end_us)));
            }
        }
    }

    if let Some(mut active) = detector.take() {
        blocks.extend(active.take_blocks());
    }

    if let Some((_, done)) = guard.take() {
        speech.extend(done.finish());
    }
    speech.sort_unstable();
    Ok(RawPcmScan {
        blocks,
        speech,
        covered,
        sample_rate,
        channels,
        policy,
        diagnostics,
    })
}

/// Game-audio analysis for `keepGameMoments` (GAM-2): bridged speech (cutscenes) and
/// loudness spikes above the track's own baseline (action).
pub(crate) struct GameMomentScan {
    pub dialogue: Vec<(u64, u64)>,
    pub loudness_action: Vec<(u64, u64)>,
    /// Each spike's start (unpadded) and its loudest point over the normal level, in dB
    /// (HYP-1's moments).
    pub spikes: Vec<(u64, f32)>,
    /// Where the game sound drops suddenly from its normal level to near silence (HYP-1).
    pub quiet_drops: Vec<u64>,
    pub covered: Vec<(u64, u64)>,
    pub diagnostics: Vec<String>,
}

/// Scans a secondary sound track for speech (cutscenes) and relative loudness spikes (action).
pub(crate) fn scan_secondary_game_moments(
    ctx: &WaveformTrackContext,
    sensitivity: f32,
    transcript: Option<&crate::transcript::Transcript>,
) -> Result<GameMomentScan, String> {
    const DIALOGUE_BRIDGE_US: u64 = 1_500_000;
    const SPIKE_BRIDGE_US: u64 = 1_500_000;
    const SPIKE_MIN_US: u64 = 150_000;
    const SPIKE_PAD_US: u64 = 400_000;

    let raw = scan_pcm_blocks(
        ctx,
        &SilenceConfig {
            threshold_db: -90.0,
            min_duration_ms: 1,
            padding_ms: 0,
            window_ms: Some(50),
            step_ms: Some(25),
            channel_policy: Some("max_peak".into()),
            speech_guard: Some(true),
            ..SilenceConfig::default()
        },
    )?;

    let mut speech = raw.speech;
    if let Some(saved) = transcript {
        for w in &saved.words {
            if w.kind == crate::transcript::WordKind::Word && w.source_end_us > w.source_start_us {
                speech.push((w.source_start_us, w.source_end_us));
            }
        }
    }
    let dialogue = crate::ranges::merge_near(speech, DIALOGUE_BRIDGE_US);

    let windows = crate::dsp::silence::window_levels(&raw.blocks);
    let mut sounding: Vec<f32> = windows
        .iter()
        .map(|&(_, _, db)| db)
        .filter(|db| db.is_finite() && *db > -90.0)
        .collect();
    let (baseline_db, loudness_action, spikes, quiet_drops) = if sounding.is_empty() {
        (None, Vec::new(), Vec::new(), Vec::new())
    } else {
        sounding.sort_by(|a, b| a.total_cmp(b));
        let baseline = sounding[sounding.len() / 2];
        let s = sensitivity.clamp(0.0, 1.0);
        let spike_db = (baseline + (14.0 - s * 8.0)).max(-45.0);
        let mut spikes: Vec<(u64, u64)> = Vec::new();
        for &(start, end, db) in &windows {
            if db >= spike_db {
                match spikes.last_mut() {
                    Some(last) if start <= last.1 => last.1 = last.1.max(end),
                    _ => spikes.push((start, end)),
                }
            }
        }
        let bridged: Vec<(u64, u64)> = crate::ranges::merge_near(spikes, SPIKE_BRIDGE_US)
            .into_iter()
            .filter(|(a, b)| b.saturating_sub(*a) >= SPIKE_MIN_US)
            .collect();
        let peaks = bridged
            .iter()
            .map(|&(a, b)| {
                let loudest = windows
                    .iter()
                    .filter(|w| w.0 >= a && w.0 < b)
                    .map(|w| w.2)
                    .fold(f32::MIN, f32::max);
                (a, loudest - baseline)
            })
            .collect();
        let merged = bridged
            .into_iter()
            .map(|(a, b)| {
                (
                    a.saturating_sub(SPIKE_PAD_US),
                    b.saturating_add(SPIKE_PAD_US),
                )
            })
            .collect();
        (
            Some(baseline),
            crate::ranges::merge(merged),
            peaks,
            quiet_drops(&windows, baseline),
        )
    };

    Ok(GameMomentScan {
        dialogue,
        loudness_action,
        spikes,
        quiet_drops,
        covered: raw.covered,
        diagnostics: {
            let mut lines = raw.diagnostics;
            if let Some(db) = baseline_db {
                lines.push(format!(
                    "Game sound's normal level {db:.0} dB; louder spikes count as action."
                ));
            }
            lines
        },
    })
}

/// The loudness of `ctx` over time as the game scan hears it: (time, dB), every 50 ms.
#[cfg(test)]
pub(crate) fn game_levels(ctx: &WaveformTrackContext) -> Result<Vec<(u64, f32)>, String> {
    let raw = scan_pcm_blocks(
        ctx,
        &SilenceConfig {
            threshold_db: -90.0,
            min_duration_ms: 1,
            padding_ms: 0,
            window_ms: Some(50),
            step_ms: Some(50),
            channel_policy: Some("max_peak".into()),
            ..SilenceConfig::default()
        },
    )?;
    Ok(crate::dsp::silence::window_levels(&raw.blocks)
        .into_iter()
        .map(|w| (w.0, w.2.max(-120.0)))
        .collect())
}

/// Where a sound at its normal level (`baseline` dB) drops to near silence: the 2 s before are
/// within 3 dB of the normal level or louder, the 1 s after at least 25 dB under the 2 s
/// before and 20 dB under the normal level. Each drop is the window where the fall is
/// steepest, in source time.
fn quiet_drops(windows: &[(u64, u64, f32)], baseline: f32) -> Vec<u64> {
    const BEFORE_US: u64 = 2_000_000;
    const AFTER_US: u64 = 1_000_000;
    let level = |db: f32| {
        if db.is_finite() {
            db.max(-100.0)
        } else {
            -100.0
        }
    };
    // Running sums, so each window's means before and after cost two lookups.
    let mut sums = vec![0.0f64; windows.len() + 1];
    for (i, w) in windows.iter().enumerate() {
        sums[i + 1] = sums[i] + level(w.2) as f64;
    }
    let mean = |from: usize, to: usize| (sums[to] - sums[from]) / (to - from).max(1) as f64;
    let mut out = Vec::new();
    let mut best: Option<(f64, u64)> = None;
    let (mut lo, mut hi) = (0, 0);
    for (i, w) in windows.iter().enumerate() {
        let t = w.0;
        while windows[lo].0 + BEFORE_US < t {
            lo += 1;
        }
        hi = hi.max(i);
        while hi < windows.len() && windows[hi].0 < t + AFTER_US {
            hi += 1;
        }
        let whole = t >= windows[0].0 + BEFORE_US && hi < windows.len();
        let (before, after) = (mean(lo, i), mean(i, hi));
        let drop = before - after;
        let quiet = whole
            && i > lo
            && before >= (baseline - 3.0) as f64
            && drop >= 25.0
            && after <= (baseline - 20.0) as f64;
        match (quiet, best) {
            (true, Some((d, _))) if drop <= d => {}
            (true, _) => best = Some((drop, t)),
            (false, Some((_, at))) => {
                out.push(at);
                best = None;
            }
            (false, None) => {}
        }
    }
    out.extend(best.map(|(_, at)| at));
    out
}

/// Filters `primary_pauses` (timeline ranges) under `keepGameMoments`: keeps game dialogue,
/// action (input bursts + game loudness spikes) and uncovered secondary spans with a short
/// lead-in, and cuts only dead stretches at least 4 s long. Returns `(cuts, kept_moments)`.
pub(crate) fn apply_keep_game_moments(
    primary_pauses: Vec<(u64, u64)>,
    secondary_clips: &[Clip],
    secondary_scan: &GameMomentScan,
    input_bursts: &[(&[Clip], Vec<(u64, u64)>)],
    min_duration_ms: u32,
) -> (Vec<(u64, u64)>, Vec<KeptMoment>) {
    const KEEP_LEAD_US: u64 = 300_000;
    const DEAD_MIN_MS: u32 = 4_000;

    let map_clips = |clips: &[Clip], source_ranges: &[(u64, u64)]| -> Vec<(u64, u64)> {
        let mut out = Vec::new();
        for clip in clips {
            for &(a, b) in source_ranges {
                if let Some(mapped) = clip.timeline_range(a, b) {
                    out.push(mapped);
                }
            }
        }
        crate::ranges::merge(out)
    };

    let dialogue_tl = map_clips(secondary_clips, &secondary_scan.dialogue);
    let mut action_tl = map_clips(secondary_clips, &secondary_scan.loudness_action);
    for (clips, bursts) in input_bursts {
        action_tl.extend(map_clips(clips, bursts));
    }
    let action_tl = crate::ranges::merge(action_tl);

    // Unavailable audio on the secondary track stays protected (conservative gap scan).
    let covered = crate::ranges::merge(secondary_scan.covered.clone());
    let mut uncovered_tl = Vec::new();
    for clip in secondary_clips {
        let mut cursor = clip.in_us;
        let first = covered.partition_point(|&(_, b)| b <= cursor);
        for &(a, b) in &covered[first..] {
            if a >= clip.out_us() {
                break;
            }
            if a > cursor {
                if let Some(mapped) = clip.timeline_range(cursor, a.min(clip.out_us())) {
                    uncovered_tl.push(mapped);
                }
            }
            cursor = cursor.max(b.min(clip.out_us()));
        }
        if cursor < clip.out_us() {
            if let Some(mapped) = clip.timeline_range(cursor, clip.out_us()) {
                uncovered_tl.push(mapped);
            }
        }
    }

    let primary_merged = crate::ranges::merge(primary_pauses);
    let overlap_reasons = |ranges: &[(u64, u64)], reason: &str, out: &mut Vec<KeptMoment>| {
        for &(a, b) in ranges {
            let first = primary_merged.partition_point(|&(_, pe)| pe <= a);
            let mut hit: Option<(u64, u64)> = None;
            for &(pa, pb) in &primary_merged[first..] {
                if pa >= b {
                    break;
                }
                let s = a.max(pa);
                let e = b.min(pb);
                if e > s {
                    hit = Some(match hit {
                        Some((ha, hb)) => (ha.min(s), hb.max(e)),
                        None => (s, e),
                    });
                }
            }
            if let Some((start_us, end_us)) = hit {
                out.push(KeptMoment {
                    start_us,
                    end_us,
                    reason: reason.to_string(),
                });
            }
        }
    };
    let mut kept_moments = Vec::new();
    overlap_reasons(&dialogue_tl, "game dialogue", &mut kept_moments);
    overlap_reasons(&action_tl, "action", &mut kept_moments);
    kept_moments.sort_by_key(|m| m.start_us);

    let protected = crate::ranges::merge(
        dialogue_tl
            .into_iter()
            .chain(action_tl)
            .chain(uncovered_tl)
            .map(|(a, b)| {
                (
                    a.saturating_sub(KEEP_LEAD_US),
                    b.saturating_add(KEEP_LEAD_US),
                )
            })
            .collect(),
    );
    let min_us = u64::from(min_duration_ms.max(DEAD_MIN_MS)) * 1_000;
    let cuts: Vec<(u64, u64)> = crate::ranges::subtract(&primary_merged, &protected)
        .into_iter()
        .filter(|(a, b)| b.saturating_sub(*a) >= min_us)
        .collect();
    (cuts, kept_moments)
}

pub fn detect_track_silence(
    ctx: &WaveformTrackContext,
    config: &SilenceConfig,
) -> Result<SilenceDetectionResult, String> {
    detect_track_silence_with_words(ctx, config, None).map(|(result, _)| result)
}

/// The silences in a sound, its words kept. With words, also the dead air before the first,
/// after the last and around each recording pause, however noisy
/// ([`crate::transcript::pauses::edge_ranges`]), which also come back on their own in source
/// time, for callers that let no other sound keep them.
pub(crate) fn detect_track_silence_with_words(
    ctx: &WaveformTrackContext,
    config: &SilenceConfig,
    transcript: Option<&crate::transcript::Transcript>,
) -> Result<(SilenceDetectionResult, Vec<(u64, u64)>), String> {
    let SilenceScan {
        source_ranges,
        sample_rate,
        channels,
        policy,
        diagnostics,
        threshold_db,
        covered,
    } = scan_track_silence(ctx, config)?;
    let mapper = TimelineMapper::try_new(
        ctx.retained
            .iter()
            .enumerate()
            .map(|(i, interval)| interval.interval(format!("ret-{i}")))
            .collect(),
    )?;

    let mut edges = Vec::new();
    let source_ranges = if let Some(transcript) = transcript {
        // Parakeet's words swallow the pauses next to them: guarded as they are, the pauses
        // inside them would never be cut.
        let tightened;
        let words = if transcript.provider == crate::transcript::ProviderKind::Parakeet {
            tightened = crate::transcript::pauses::tighten_loose_words(
                transcript,
                &source_ranges,
                &covered,
                false,
            );
            &tightened
        } else {
            transcript
        };
        // Tagged sounds stay, as this pass keeps whatever it hears.
        edges = crate::transcript::pauses::edge_ranges(
            words,
            &covered,
            config.padding_ms,
            config.min_duration_ms,
            true,
        );
        let mut ranges =
            crate::transcript::pauses::protect_words(source_ranges, words, config.padding_ms);
        ranges.extend(edges.iter().copied());
        crate::ranges::merge(ranges)
    } else {
        source_ranges
    };
    let min_us =
        u64::from(config.min_duration_ms).saturating_sub(2 * u64::from(config.padding_ms)) * 1_000;
    let mut suggestions = Vec::new();
    for (source_start, source_end) in source_ranges {
        for (edited_start, edited_end) in mapper.source_range_to_edited(source_start, source_end) {
            if edited_end.saturating_sub(edited_start) < min_us.max(1) {
                continue;
            }
            suggestions.push(SilenceCutInterval {
                id: format!("silence-{}", suggestions.len() + 1),
                start_us: edited_start,
                end_us: edited_end,
                duration_ms: edited_end.saturating_sub(edited_start) / 1_000,
                selected: true,
                source_start_us: source_start,
                source_end_us: source_end,
            });
        }
    }
    // Reordered clips map later source time earlier: list suggestions in timeline order.
    suggestions.sort_by_key(|s| s.start_us);
    for (index, suggestion) in suggestions.iter_mut().enumerate() {
        suggestion.id = format!("silence-{}", index + 1);
    }

    Ok((
        SilenceDetectionResult {
            track_id: ctx.track_id.clone(),
            sample_rate,
            channels,
            channel_policy: channel_policy_name(policy),
            suggestions,
            diagnostics,
            thresholds: vec![SoundThreshold {
                track_id: ctx.track_id.clone(),
                threshold_db,
            }],
            transcript_dependencies: transcript.map(|t| vec![t.dependency()]).unwrap_or_default(),
            kept_moments: Vec::new(),
        },
        edges,
    ))
}

/// Where a sound plays on the timeline, and its pauses there.
pub(crate) type PlaysAndPauses = (Vec<(u64, u64)>, Vec<(u64, u64)>);

/// The pauses in several speech sounds at once, in timeline time: where some speech plays and
/// every speech playing there is silent. Each sound comes as where its clips play on the
/// timeline and its own pauses there (from [`detect_track_silence`]). Pieces shorter than
/// `min_us` (left where one sound's pause ends inside another's) are dropped.
pub(crate) fn common_pauses(sounds: &[PlaysAndPauses], min_us: u64) -> Vec<(u64, u64)> {
    let merged = |mut ranges: Vec<(u64, u64)>| {
        ranges.retain(|(a, b)| b > a);
        ranges.sort_unstable();
        let mut out: Vec<(u64, u64)> = Vec::new();
        for (a, b) in ranges {
            match out.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => out.push((a, b)),
            }
        }
        out
    };
    let sounds: Vec<PlaysAndPauses> = sounds
        .iter()
        .map(|(plays, silent)| (merged(plays.clone()), merged(silent.clone())))
        .collect();
    // Sweep play/pause boundaries once. A source with many clips (or repeated clips) must
    // not require checking every clip at every boundary.
    let mut edges: Vec<(u64, i64, i64)> = Vec::new();
    for (plays, silent) in &sounds {
        for &(a, b) in plays {
            edges.extend([(a, 1, 0), (b, -1, 0)]);
            let first = silent.partition_point(|&(_, end)| end <= a);
            for &(start, end) in &silent[first..] {
                if start >= b {
                    break;
                }
                edges.extend([(start.max(a), 0, 1), (end.min(b), 0, -1)]);
            }
        }
    }
    edges.sort_unstable_by_key(|edge| edge.0);
    let mut pauses: Vec<(u64, u64)> = Vec::new();
    let (mut playing, mut quiet) = (0i64, 0i64);
    let mut previous = 0;
    for (at, play_delta, quiet_delta) in edges {
        let (a, b) = (previous, at);
        if b > a && playing > 0 && playing == quiet {
            match pauses.last_mut() {
                Some(last) if last.1 == a => last.1 = b,
                _ => pauses.push((a, b)),
            }
        }
        playing += play_delta;
        quiet += quiet_delta;
        previous = at;
    }
    pauses.retain(|(a, b)| b - a >= min_us.max(1));
    pauses
}

fn reset_detector(detector: &mut Option<StreamingSilenceDetector>, blocks: &mut Vec<LevelBlock>) {
    if let Some(active) = detector.as_mut() {
        active.notify_discontinuity();
        blocks.extend(active.take_blocks());
    }
}

fn push_diagnostic(diagnostics: &mut Vec<String>, message: &str) {
    if diagnostics.len() < MAX_DIAGNOSTICS {
        diagnostics.push(message.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::reader::{RetainedInterval, SegmentSummary};

    #[test]
    fn common_pauses_need_every_speech_playing_to_be_silent() {
        const S: u64 = 1_000_000;
        // A recording's speech plays 0..10s, a video's 10..20s and again 15..20s on another
        // track under it, so 15..20s has both.
        let recording = (vec![(0, 10 * S)], vec![(2 * S, 3 * S), (9 * S, 10 * S)]);
        let video = (
            vec![(10 * S, 20 * S)],
            vec![(10 * S, 11 * S), (12 * S, 13 * S), (16 * S, 18 * S)],
        );
        let under = (vec![(15 * S, 20 * S)], vec![(17 * S, 19 * S)]);
        assert_eq!(
            common_pauses(&[recording.clone(), video.clone()], S / 10),
            // The recording's pause running into the video's is one pause.
            vec![
                (2 * S, 3 * S),
                (9 * S, 11 * S),
                (12 * S, 13 * S),
                (16 * S, 18 * S)
            ]
        );
        assert_eq!(
            common_pauses(&[recording, video, under], S / 10),
            vec![
                (2 * S, 3 * S),
                (9 * S, 11 * S),
                (12 * S, 13 * S),
                (17 * S, 18 * S)
            ]
        );
        // Silence where no speech plays is no pause; slivers go.
        let edge = (vec![(0, 4 * S)], vec![(3 * S, 6 * S)]);
        let other = (vec![(0, 4 * S)], vec![(3 * S + S / 20, 4 * S)]);
        assert_eq!(common_pauses(&[edge.clone()], S / 10), vec![(3 * S, 4 * S)]);
        assert_eq!(common_pauses(&[edge, other], S), Vec::<(u64, u64)>::new());
    }

    #[test]
    fn scan_reports_covered_audio_so_speech_can_be_derived() {
        let dir = tempfile::tempdir().unwrap();
        let rate = 16_000u32;
        // 2s tone, 1s silence, 2s tone.
        let samples: Vec<i16> = (0..rate * 5)
            .map(|i| {
                let t = i as f32 / rate as f32;
                if (2.0..3.0).contains(&t) {
                    0
                } else {
                    ((t * 440.0 * std::f32::consts::TAU).sin() * 12_000.0) as i16
                }
            })
            .collect();
        let wav = crate::fixtures::generate_pcm16_wav(rate, 1, &samples);
        std::fs::create_dir_all(dir.path().join("audio")).unwrap();
        std::fs::write(dir.path().join("audio/mic.wav"), &wav).unwrap();
        let ctx = WaveformTrackContext {
            root: dir.path().to_path_buf(),
            track_id: "mic".into(),
            track_type: TrackType::MicAudio,
            segments: vec![SegmentSummary {
                track_id: "mic".into(),
                relative_path: "audio/mic.wav".into(),
                start_us: 0,
                end_us: 5_000_000,
                size_bytes: wav.len() as u64,
                media_timescale: rate,
                media_start_value: 0,
                host_anchor_us: 0,
                is_keyframe_start: None,
                available: true,
            }],
            retained: vec![RetainedInterval {
                start_us: 0,
                end_us: 5_000_000,
                media: None,
                edited_len_us: None,
            }],
            edited_duration_us: 5_000_000,
            muted: Vec::new(),
        };
        let config = SilenceConfig {
            padding_ms: 0,
            ..SilenceConfig::default()
        };
        let scan = scan_track_silence(&ctx, &config).unwrap();
        assert_eq!(scan.covered, vec![(0, 5_000_000)]);
        let speech = crate::layouts::pick::speech_ranges(&scan.covered, &scan.source_ranges);
        assert_eq!(speech.len(), 2, "{speech:?}");
        assert!(speech[0].1.abs_diff(2_000_000) < 60_000, "{speech:?}");
        assert!(speech[1].0.abs_diff(3_000_000) < 60_000, "{speech:?}");
        // A journal can declare more time than the WAV contains. Transcript gap
        // analysis must not treat that missing tail as available audio.
        let mut longer = ctx;
        longer.segments[0].end_us = 6_000_000;
        let short_file = scan_track_silence(&longer, &config).unwrap();
        assert_eq!(short_file.covered, vec![(0, 5_000_000)]);
    }

    /// Quiet speech under the level threshold is cut as silence, unless the speech guard
    /// hears it (SND-6). Synthetic speech from FFmpeg's flite, where that build has it.
    #[test]
    fn the_speech_guard_keeps_quiet_speech_and_still_cuts_the_pauses() {
        let Ok(ffmpeg) = crate::media::ffmpeg::ffmpeg_path() else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("audio")).unwrap();
        let path = dir.path().join("audio/mic.wav");
        let made = std::process::Command::new(ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg(
                "flite=text='This sentence is spoken very quietly, under the threshold.':voice=slt",
            )
            .args([
                "-af",
                "volume=0.03,adelay=1500,apad=pad_dur=1.5",
                "-ar",
                "48000",
                "-ac",
                "1",
            ])
            .args(["-c:a", "pcm_s16le"])
            .arg(&path)
            .output();
        if !made.is_ok_and(|o| o.status.success()) {
            return; // No flite in this FFmpeg.
        }
        let info = PcmReader::open(&path).unwrap().info().clone();
        let end_us = info.frame_us(info.frame_count);
        let ctx = WaveformTrackContext {
            root: dir.path().to_path_buf(),
            track_id: "mic".into(),
            track_type: TrackType::MicAudio,
            segments: vec![SegmentSummary {
                track_id: "mic".into(),
                relative_path: "audio/mic.wav".into(),
                start_us: 0,
                end_us,
                size_bytes: std::fs::metadata(&path).unwrap().len(),
                media_timescale: 48_000,
                media_start_value: 0,
                host_anchor_us: 0,
                is_keyframe_start: None,
                available: true,
            }],
            retained: vec![RetainedInterval {
                start_us: 0,
                end_us,
                media: None,
                edited_len_us: None,
            }],
            edited_duration_us: end_us,
            muted: Vec::new(),
        };
        let cut = |guard| {
            let config = SilenceConfig {
                threshold_db: -38.0,
                padding_ms: 0,
                speech_guard: Some(guard),
                ..SilenceConfig::default()
            };
            let ranges = scan_track_silence(&ctx, &config).unwrap().source_ranges;
            // How much of the speech (1.5 s to the last 1.5 s) is cut.
            let speech = (1_500_000, end_us - 1_500_000);
            let inside: u64 = ranges
                .iter()
                .map(|&(a, b)| b.min(speech.1).saturating_sub(a.max(speech.0)))
                .sum();
            (inside as f64 / (speech.1 - speech.0) as f64, ranges)
        };
        let (plain, _) = cut(false);
        let (guarded, ranges) = cut(true);
        assert!(
            plain > 0.5,
            "the level alone cuts the quiet speech: {plain}"
        );
        assert!(guarded < 0.2, "the guard keeps it: {guarded} {ranges:?}");
        // The pauses before and after are still cut.
        assert!(
            ranges.first().is_some_and(|r| r.0 == 0 && r.1 > 1_000_000),
            "{ranges:?}"
        );
        assert!(
            ranges.last().is_some_and(|r| r.1 >= end_us - 10_000),
            "{ranges:?}"
        );
    }

    /// A click in a pause splits it; muted, it is silence and the pause is whole again.
    #[test]
    fn a_muted_click_is_silence_to_pause_detection() {
        let dir = tempfile::tempdir().unwrap();
        let rate = 16_000u32;
        // 2s tone, 1s silence with a click at 2.5 s, 2s tone.
        let samples: Vec<i16> = (0..rate * 5)
            .map(|i| {
                let t = i as f32 / rate as f32;
                if (2.5..2.505).contains(&t) {
                    if i % 2 == 0 {
                        20_000
                    } else {
                        -20_000
                    }
                } else if (2.0..3.0).contains(&t) {
                    0
                } else {
                    ((t * 440.0 * std::f32::consts::TAU).sin() * 12_000.0) as i16
                }
            })
            .collect();
        let wav = crate::fixtures::generate_pcm16_wav(rate, 1, &samples);
        std::fs::create_dir_all(dir.path().join("audio")).unwrap();
        std::fs::write(dir.path().join("audio/mic.wav"), &wav).unwrap();
        let mut ctx = WaveformTrackContext {
            root: dir.path().to_path_buf(),
            track_id: "mic".into(),
            track_type: TrackType::MicAudio,
            segments: vec![SegmentSummary {
                track_id: "mic".into(),
                relative_path: "audio/mic.wav".into(),
                start_us: 0,
                end_us: 5_000_000,
                size_bytes: wav.len() as u64,
                media_timescale: rate,
                media_start_value: 0,
                host_anchor_us: 0,
                is_keyframe_start: None,
                available: true,
            }],
            retained: vec![RetainedInterval::recording(0, 5_000_000)],
            edited_duration_us: 5_000_000,
            muted: Vec::new(),
        };
        let config = SilenceConfig {
            padding_ms: 0,
            min_duration_ms: 300,
            ..SilenceConfig::default()
        };
        let clicked = scan_track_silence(&ctx, &config).unwrap().source_ranges;
        assert!(
            clicked
                .iter()
                .all(|&(a, b)| b <= 2_500_000 || a >= 2_505_000),
            "the click is not silence: {clicked:?}"
        );
        ctx.muted = vec![(2_495_000, 2_510_000)];
        let muted = scan_track_silence(&ctx, &config).unwrap().source_ranges;
        assert_eq!(muted.len(), 1, "{muted:?}");
        assert!(muted[0].0.abs_diff(2_000_000) < 60_000, "{muted:?}");
        assert!(muted[0].1.abs_diff(3_000_000) < 60_000, "{muted:?}");
    }

    #[test]
    fn keep_game_moments_preserves_dialogue_and_action_and_cuts_dead_time() {
        let dir = tempfile::tempdir().unwrap();
        let rate = 16_000u32;
        // 16 s game track:
        // 0..3 s: quiet ambient (-55 dB) -> dead
        // 3..6 s: loud gunshot spikes (-6 dB) -> action
        // 6..12 s: quiet ambient (-55 dB) -> dead (6 s >= 4 s)
        // 12..16 s: quiet ambient (-55 dB) -> kept by input burst at 13..15 s
        let samples: Vec<i16> = (0..rate * 16)
            .map(|i| {
                let t = i as f32 / rate as f32;
                let amp = if (3.0..6.0).contains(&t) {
                    16_000.0
                } else {
                    60.0
                };
                ((t * 220.0 * std::f32::consts::TAU).sin() * amp) as i16
            })
            .collect();
        let wav = crate::fixtures::generate_pcm16_wav(rate, 1, &samples);
        std::fs::create_dir_all(dir.path().join("audio")).unwrap();
        std::fs::write(dir.path().join("audio/game.wav"), &wav).unwrap();
        let ctx = WaveformTrackContext {
            root: dir.path().to_path_buf(),
            track_id: "game".into(),
            track_type: TrackType::SystemAudio,
            segments: vec![SegmentSummary {
                track_id: "game".into(),
                relative_path: "audio/game.wav".into(),
                start_us: 0,
                end_us: 16_000_000,
                size_bytes: wav.len() as u64,
                media_timescale: rate,
                media_start_value: 0,
                host_anchor_us: 0,
                is_keyframe_start: None,
                available: true,
            }],
            retained: vec![RetainedInterval::recording(0, 16_000_000)],
            edited_duration_us: 16_000_000,
            muted: Vec::new(),
        };
        let scan = scan_secondary_game_moments(&ctx, 0.5, None).unwrap();
        assert!(!scan.loudness_action.is_empty(), "expected action spike");
        let clip = Clip {
            mix: Default::default(),
            grade: None,
            id: "c1".into(),
            asset: "a".into(),
            stream: "game".into(),
            start_us: 0,
            in_us: 0,
            duration_us: 16_000_000,
            link: None,
            fit: crate::sequence::Fit::Contain,
            speed: 1.0,
        };
        let (cuts, kept) = apply_keep_game_moments(
            vec![(0, 16_000_000)],
            &[clip.clone()],
            &scan,
            &[(&[clip][..], vec![(13_000_000, 15_000_000)])],
            400,
        );
        // Only the 6..12 s dead stretch meets >= 4 s (0..3 s is < 4 s); both spikes and input are kept.
        assert_eq!(cuts.len(), 1, "cuts: {cuts:?}");
        assert!(
            cuts[0].0 >= 6_000_000 && cuts[0].1 <= 13_000_000,
            "{cuts:?}"
        );
        assert!(kept.iter().any(|m| m.reason == "action"), "{kept:?}");
    }
}
