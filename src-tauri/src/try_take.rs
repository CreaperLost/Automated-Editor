//! The 10-second check before a long take (TRY-1). The Record page records [`SECONDS`] into
//! [`folder`], then [`check`] reads that recording and says what is wrong in plain words, with
//! a fix for each: a microphone too quiet or too loud, steady noise in the room, a dark camera,
//! a face cut off at the top or at the edge, or no face at all. Every number lives here; the
//! page only shows the lines. The check recording is thrown away once it is read.
use crate::face::{yunet, FaceBox};
use crate::project::TrackType;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// How long the check records.
pub const SECONDS: u32 = 10;
/// The sound is read at this rate: plenty for levels and noise.
const RATE: u32 = 16_000;
/// The voice's level is measured over windows this long.
const WINDOW_S: f32 = 0.05;
/// The room's level is measured over windows this short: someone who talks without stopping
/// leaves only gaps of a few hundredths of a second between words, and a longer window always
/// holds some of a word, so a silent room read as a fan.
const ROOM_WINDOW_S: f32 = 0.02;
/// The first moment holds the click of starting; it is left out.
const SKIP_START_S: f32 = 0.5;
/// A mic whose loudest sample stays under this recorded nothing.
const SILENT_PEAK_DB: f32 = -60.0;
/// Talking is at least this much louder than the quietest moments; less means no one talked.
const TALK_OVER_ROOM_DB: f32 = 12.0;
/// The voice is read as the level of its loudest windows (this share from the top).
const VOICE_PERCENTILE: f32 = 0.95;
/// The room is read as the level of its quietest windows (this share from the bottom). Fluent
/// talk is still silent in about a tenth of its short windows (the gaps between words and the
/// breaths), so the room's share stays under that.
const ROOM_PERCENTILE: f32 = 0.05;
/// A voice under this is too quiet to clean up well.
const QUIET_VOICE_DB: f32 = -30.0;
/// Where a voice sits well: the fix for a quiet one says how far off it is.
const GOOD_VOICE_DB: f32 = -18.0;
/// The mic level slider goes this far either way.
const GAIN_LIMIT_DB: f32 = 24.0;
/// A sample this close to full scale has clipped.
const CLIP_LEVEL: f32 = 0.98;
/// More than this share of clipped samples is heard as crackle.
const CLIP_SHARE: f32 = 0.0005;
/// A room whose quiet moments are over this has steady noise (a fan, an air conditioner).
const NOISY_ROOM_DB: f32 = -50.0;
/// A voice less than this over the room's noise is hard to clean.
const VOICE_OVER_NOISE_DB: f32 = 25.0;
/// Pictures looked at from the camera over the check.
const CAMERA_LOOKS: u32 = 5;
/// The camera picture is scaled to this width to be looked at.
const LOOK_WIDTH: u32 = 640;
/// A picture darker than this on average (0 to 255) is too dark.
const DARK_LEVEL: f32 = 60.0;
/// The top of a head sits about this share of the face's height above the face's box.
const HEAD_ABOVE_FACE: f32 = 0.4;
/// A face whose middle is closer than this share to a side is at the edge.
const EDGE_SHARE: f32 = 0.12;

/// What is wrong, and what to do about it.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TryProblem {
    /// Stable, for the page and tests: `silent`, `noTalk`, `quiet`, `clipping`, `noise`,
    /// `dark`, `noFace`, `headCut`, `edge`.
    pub id: &'static str,
    pub what: String,
    pub fix: String,
}

/// What the check found.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TryReport {
    pub problems: Vec<TryProblem>,
    /// What is fine, in words.
    pub good: Vec<String>,
    /// What could not be checked, and why.
    pub not_checked: Vec<String>,
}

/// Where the check records and for how long, for the Record page.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TryPlan {
    pub folder: String,
    pub seconds: u32,
}

pub fn plan() -> Result<TryPlan, String> {
    Ok(TryPlan {
        folder: folder()?.to_string_lossy().into_owned(),
        seconds: SECONDS,
    })
}

/// Where the check records: a folder of its own, emptied first, never the recordings folder.
pub fn folder() -> Result<PathBuf, String> {
    let dir = base();
    if dir.exists() {
        std::fs::remove_dir_all(&dir)
            .map_err(|e| format!("Could not empty {}: {e}", dir.display()))?;
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
    dunce::canonicalize(&dir).map_err(|e| e.to_string())
}

fn base() -> PathBuf {
    std::env::temp_dir().join("AeroEdits 10-second check")
}

/// Checks the recording in `recording`, made in [`folder`], then deletes it.
pub fn check_and_remove(recording: &Path) -> Result<TryReport, String> {
    let root = dunce::canonicalize(base()).map_err(|_| "The check's folder is gone")?;
    let path = dunce::canonicalize(recording).map_err(|_| "The check's recording is gone")?;
    if !path.starts_with(&root) || path == root {
        return Err("That is not a recording of the 10-second check".into());
    }
    let report = match detector() {
        Ok(mut model) => check(&path, Some(model.as_mut()), None),
        Err(why) => check(&path, None, Some(why)),
    };
    let _ = std::fs::remove_dir_all(&path);
    report
}

/// The face detector, downloaded on first use; why not, when this build has none.
fn detector() -> Result<Box<dyn yunet::FaceModel>, String> {
    if !yunet::compiled_in() {
        return Err("this build has no face finder".into());
    }
    let dir = yunet::default_model_dir();
    if !yunet::model_present(&dir) {
        yunet::download_model(&dir, &std::sync::atomic::AtomicBool::new(false))?;
    }
    yunet::load(&dir)
}

/// Reads the mic and the camera of the recording in `root`. `faces` finds faces; without it
/// the face is not checked, for `no_faces` (a reason, in words).
pub fn check(
    root: &Path,
    faces: Option<&mut dyn yunet::FaceModel>,
    no_faces: Option<String>,
) -> Result<TryReport, String> {
    let (tracks, _) = crate::project::reader::recording_tracks(root)?;
    let files = |kind: TrackType| -> Vec<PathBuf> {
        tracks
            .iter()
            .filter(|(t, _)| t.descriptor.track_type == kind)
            .flat_map(|(_, segments)| segments.iter().filter(|s| s.available))
            .filter_map(|s| crate::project::reader::safe_path(root, &s.relative_path).ok())
            .collect()
    };
    let mut report = TryReport::default();

    let mics = files(TrackType::MicAudio);
    if mics.is_empty() {
        report
            .not_checked
            .push("The microphone was off, so your voice was not checked.".into());
    } else {
        let mut samples = Vec::new();
        for path in &mics {
            samples.extend(crate::media::ffmpeg::decode_mono(path, RATE, SECONDS + 5)?);
        }
        sound(&samples, RATE, &mut report);
    }

    let cameras = files(TrackType::Webcam);
    let Some(camera) = cameras.first() else {
        report
            .not_checked
            .push("The camera was off, so where you sit was not checked.".into());
        return Ok(report);
    };
    let info = crate::media::ffmpeg::probe_video(camera)?;
    let (w, h) = yunet::fit(info.width, info.height, LOOK_WIDTH);
    let duration_us = crate::media::ffmpeg::duration_us(camera)?;
    let mut levels = Vec::new();
    let mut found: Vec<Option<FaceBox>> = Vec::new();
    let mut faces = faces;
    let mut failure = None;
    crate::media::ffmpeg::sample_bgr_between(
        camera,
        0,
        duration_us,
        CAMERA_LOOKS,
        w,
        h,
        &mut |_, bgr| {
            levels.push(brightness(bgr));
            if let Some(model) = faces.as_deref_mut() {
                match model.detect(bgr, w as usize, h as usize) {
                    Ok(seen) => found.push(yunet::main_face(&seen, w as usize, h as usize)),
                    Err(e) => {
                        failure = Some(e);
                        return false;
                    }
                }
            }
            true
        },
    )?;
    let reason = failure
        .map(|e| format!("the face finder failed: {e}"))
        .or(no_faces);
    picture(
        &levels,
        faces.is_some().then_some(&found[..]),
        reason,
        &mut report,
    );
    Ok(report)
}

fn db(level: f32) -> f32 {
    20.0 * level.max(1e-9).log10()
}

/// What the mic heard: `samples` mono at `rate`.
pub fn sound(samples: &[f32], rate: u32, report: &mut TryReport) {
    let skip = ((SKIP_START_S * rate as f32) as usize).min(samples.len());
    let samples = &samples[skip..];
    let peak = samples.iter().fold(0f32, |m, s| m.max(s.abs()));
    if samples.is_empty() || db(peak) < SILENT_PEAK_DB {
        report.problems.push(TryProblem {
            id: "silent",
            what: "The microphone recorded nothing.".into(),
            fix: "Pick the mic you talk into above, and check it is not muted in Windows' sound settings.".into(),
        });
        return;
    }
    let at = |window_s: f32, share: f32| {
        let window = ((window_s * rate as f32) as usize).max(1);
        let mut levels: Vec<f32> = samples
            .chunks(window)
            .filter(|c| c.len() == window)
            .map(|c| db((c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32).sqrt()))
            .collect();
        if levels.is_empty() {
            levels.push(db(peak));
        }
        levels.sort_by(f32::total_cmp);
        levels[((levels.len() - 1) as f32 * share).round() as usize]
    };
    let voice = at(WINDOW_S, VOICE_PERCENTILE);
    let room = at(ROOM_WINDOW_S, ROOM_PERCENTILE);
    let talked = voice - room >= TALK_OVER_ROOM_DB;
    let clipped = samples.iter().filter(|s| s.abs() >= CLIP_LEVEL).count() as f32;

    if !talked {
        report.problems.push(TryProblem {
            id: "noTalk",
            what: if room > NOISY_ROOM_DB {
                "Your voice could not be told apart from the noise in the room, or you did not talk."
            } else {
                "You did not talk, so your voice level could not be judged."
            }
            .into(),
            fix: "Check again and talk the way you will in the video.".into(),
        });
    } else if voice < QUIET_VOICE_DB {
        let more = (GOOD_VOICE_DB - voice).round().clamp(1.0, GAIN_LIMIT_DB);
        report.problems.push(TryProblem {
            id: "quiet",
            what: format!("The mic is too quiet: your voice is at {voice:.0} dB, it should be near {GOOD_VOICE_DB:.0} dB."),
            fix: format!("Move the mic closer, or raise Microphone level in More settings by about {more:.0} dB."),
        });
    } else if clipped / samples.len() as f32 > CLIP_SHARE {
        report.problems.push(TryProblem {
            id: "clipping",
            what: "The mic is too loud: your voice distorts.".into(),
            fix: "Lower Microphone level in More settings by about 6 dB, or sit a little further from the mic.".into(),
        });
    } else {
        report
            .good
            .push(format!("Your voice is at a good level ({voice:.0} dB)."));
    }

    let noisy = room > NOISY_ROOM_DB || (talked && voice - room < VOICE_OVER_NOISE_DB);
    if noisy {
        report.problems.push(TryProblem {
            id: "noise",
            what: format!("There is steady noise under your voice ({room:.0} dB), like a fan, an air conditioner or a computer."),
            fix: "Turn it off or move the mic away from it. The noise filter can lower it later, but a quiet room sounds better.".into(),
        });
    } else {
        report.good.push("The room is quiet.".into());
    }
}

/// The average brightness of a BGR picture, 0 to 255.
fn brightness(bgr: &[u8]) -> f32 {
    let pixels = bgr.len() / 3;
    if pixels == 0 {
        return 0.0;
    }
    let sum: f64 = bgr
        .chunks_exact(3)
        .map(|p| 0.114 * p[0] as f64 + 0.587 * p[1] as f64 + 0.299 * p[2] as f64)
        .sum();
    (sum / pixels as f64) as f32
}

/// What the camera showed: each look's brightness, and the face found in each (`None` when
/// faces were not looked for, for `reason`).
pub fn picture(
    levels: &[f32],
    faces: Option<&[Option<FaceBox>]>,
    reason: Option<String>,
    report: &mut TryReport,
) {
    if levels.is_empty() {
        report.problems.push(TryProblem {
            id: "noFace",
            what: "The camera recorded no picture.".into(),
            fix: "Pick another camera above, or close other apps that use it.".into(),
        });
        return;
    }
    let mut sorted = levels.to_vec();
    sorted.sort_by(f32::total_cmp);
    let level = sorted[sorted.len() / 2];
    let dark = level < DARK_LEVEL;
    if dark {
        report.problems.push(TryProblem {
            id: "dark",
            what: "The camera picture is too dark.".into(),
            fix: "Put a light in front of you, behind the camera, not behind you.".into(),
        });
    }
    let Some(faces) = faces else {
        report.not_checked.push(format!(
            "Where your face sits was not checked: {}.",
            reason.unwrap_or_else(|| "the face finder is missing".into())
        ));
        return;
    };
    let mut seen: Vec<FaceBox> = faces.iter().flatten().copied().collect();
    if seen.len() * 2 < faces.len().max(1) {
        report.problems.push(TryProblem {
            id: "noFace",
            what: "The camera did not find your face.".into(),
            fix: if dark {
                "Add light first, then sit facing the camera.".into()
            } else {
                "Sit facing the camera, and check nothing covers it.".into()
            },
        });
        return;
    }
    // The middle look stands for the take: one look while leaning over is no problem.
    seen.sort_by(|a, b| (a.y - HEAD_ABOVE_FACE * a.h).total_cmp(&(b.y - HEAD_ABOVE_FACE * b.h)));
    let face = seen[seen.len() / 2];
    let mut fine = true;
    if face.y - HEAD_ABOVE_FACE * face.h < 0.0 {
        fine = false;
        report.problems.push(TryProblem {
            id: "headCut",
            what: "Your head is cut off at the top.".into(),
            fix: "Tilt the camera down a little, or sit lower, so there is a little room above your head.".into(),
        });
    }
    if face.cx() < EDGE_SHARE || face.cx() > 1.0 - EDGE_SHARE {
        fine = false;
        let side = if face.cx() < 0.5 { "left" } else { "right" };
        report.problems.push(TryProblem {
            id: "edge",
            what: format!("Your face is at the {side} edge of the picture."),
            fix: "Turn the camera toward you, or move to the middle of the picture.".into(),
        });
    }
    if fine {
        report.good.push("Your face is well in the picture.".into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up sound: `talk` (a level, 0 to 1) in bursts over a steady `hum`, for 10 s.
    fn made_up(talk: f32, hum: f32) -> Vec<f32> {
        let n = (RATE * SECONDS) as usize;
        let mut noise = 12345u32;
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                let white = ((noise >> 9) as f32 / (1u32 << 23) as f32) * 2.0 - 1.0;
                // Talk 0.7 s, pause 0.5 s, like speech.
                let talking = (t % 1.2) < 0.7;
                let voice = if talking {
                    talk * (2.0 * std::f32::consts::PI * 180.0 * t).sin()
                } else {
                    0.0
                };
                (voice + hum * white).clamp(-1.0, 1.0)
            })
            .collect()
    }

    /// Made-up fluent talk: words of 0.2 s with gaps of 35 ms between them and a breath of
    /// 0.15 s every 3 s, over a steady `hum`, for 10 s.
    fn fluent(talk: f32, hum: f32) -> Vec<f32> {
        let mut sound = made_up(0.0, hum);
        for (i, s) in sound.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32;
            let breath = (t % 3.0) >= 2.85;
            let word = (t % 3.0 % 0.235) < 0.2;
            if word && !breath {
                *s += talk * (2.0 * std::f32::consts::PI * 180.0 * t).sin();
            }
        }
        sound
    }

    fn ids(report: &TryReport) -> Vec<&'static str> {
        report.problems.iter().map(|p| p.id).collect()
    }

    fn heard(talk: f32, hum: f32) -> TryReport {
        let mut report = TryReport::default();
        sound(&made_up(talk, hum), RATE, &mut report);
        report
    }

    #[test]
    fn a_good_voice_in_a_quiet_room_has_no_problem() {
        let report = heard(0.25, 0.0005);
        assert_eq!(ids(&report), Vec::<&str>::new(), "{report:?}");
        assert!(report.good[0].starts_with("Your voice is at a good level"));
        assert_eq!(report.good[1], "The room is quiet.");
    }

    #[test]
    fn talk_without_pauses_in_a_quiet_room_is_not_noise() {
        // Before, the room was read from 50 ms windows, none of which fits between words: the
        // room read at -20 dB, only 5 dB under the voice, so this was "you did not talk".
        for hum in [0.0001, 0.0005] {
            let mut report = TryReport::default();
            sound(&fluent(0.25, hum), RATE, &mut report);
            assert_eq!(ids(&report), Vec::<&str>::new(), "{report:?}");
            assert_eq!(report.good[1], "The room is quiet.");
        }
        // A fan under the same talk is still heard.
        let mut report = TryReport::default();
        sound(&fluent(0.25, 0.02), RATE, &mut report);
        assert_eq!(ids(&report), ["noise"], "{report:?}");
    }

    #[test]
    fn a_quiet_mic_says_how_far_to_raise_it() {
        let report = heard(0.02, 0.0002);
        assert_eq!(ids(&report), ["quiet"], "{report:?}");
        // 0.02 peak sine ≈ -37 dB RMS; good is -18.
        assert!(
            report.problems[0].fix.contains("by about 19 dB"),
            "{report:?}"
        );
    }

    #[test]
    fn a_fan_under_the_voice_is_named() {
        let report = heard(0.25, 0.02);
        assert_eq!(ids(&report), ["noise"], "{report:?}");
        assert!(report.problems[0].what.contains("fan"));
    }

    #[test]
    fn a_voice_barely_over_the_noise_is_noise_too() {
        // The room (-60 dB) is fine on its own, but the voice is only ~20 dB over it.
        let report = heard(0.012, 0.0017);
        assert!(ids(&report).contains(&"noise"), "{report:?}");
    }

    #[test]
    fn a_voice_that_clips_is_too_loud() {
        let report = heard(1.6, 0.0005);
        assert_eq!(ids(&report), ["clipping"], "{report:?}");
    }

    #[test]
    fn nothing_heard_and_no_talk_are_told_apart() {
        assert_eq!(ids(&heard(0.0, 0.0)), ["silent"]);
        // A steady quiet room and no voice: can't judge the level; the room is still judged.
        let report = heard(0.0, 0.003);
        assert_eq!(ids(&report), ["noTalk"], "{report:?}");
        assert_eq!(report.good, ["The room is quiet."]);
    }

    fn face(y: f32, h: f32, cx: f32) -> Option<FaceBox> {
        Some(FaceBox {
            x: cx - h * 0.4,
            y,
            w: h * 0.8,
            h,
            eye_y: y + h * 0.4,
            score: 0.9,
        })
    }

    fn seen(level: f32, faces: &[Option<FaceBox>]) -> TryReport {
        let mut report = TryReport::default();
        picture(&[level; 5], Some(faces), None, &mut report);
        report
    }

    #[test]
    fn a_face_in_the_middle_is_fine() {
        let report = seen(120.0, &[face(0.3, 0.3, 0.5); 5]);
        assert_eq!(ids(&report), Vec::<&str>::new());
        assert_eq!(report.good, ["Your face is well in the picture."]);
    }

    #[test]
    fn a_head_cut_off_at_the_top_is_named_from_the_middle_look() {
        // The face's box starts 5% down but is 40% tall: the top of the head is out.
        let report = seen(120.0, &[face(0.05, 0.4, 0.5); 5]);
        assert_eq!(ids(&report), ["headCut"]);
        // One look leaning out is not a problem.
        let mut looks = vec![face(0.3, 0.3, 0.5); 4];
        looks.push(face(0.0, 0.5, 0.5));
        assert_eq!(ids(&seen(120.0, &looks)), Vec::<&str>::new());
    }

    #[test]
    fn a_face_at_the_side_says_which_side() {
        let report = seen(120.0, &[face(0.3, 0.3, 0.92); 5]);
        assert_eq!(ids(&report), ["edge"]);
        assert!(report.problems[0].what.contains("right edge"));
    }

    #[test]
    fn a_dark_picture_and_no_face() {
        let report = seen(30.0, &[None; 5]);
        assert_eq!(ids(&report), ["dark", "noFace"]);
        assert!(report.problems[1].fix.starts_with("Add light first"));
        assert_eq!(
            ids(&seen(120.0, &[None, None, None, face(0.3, 0.3, 0.5), None])),
            ["noFace"]
        );
    }

    #[test]
    fn without_a_face_finder_the_face_is_not_checked_but_the_light_is() {
        let mut report = TryReport::default();
        picture(
            &[30.0; 5],
            None,
            Some("this build has no face finder".into()),
            &mut report,
        );
        assert_eq!(ids(&report), ["dark"]);
        assert_eq!(
            report.not_checked,
            ["Where your face sits was not checked: this build has no face finder."]
        );
    }

    /// A model that finds the same face in every picture.
    struct Always(FaceBox);
    impl yunet::FaceModel for Always {
        fn detect(
            &mut self,
            _: &[u8],
            w: usize,
            h: usize,
        ) -> Result<Vec<yunet::Detection>, String> {
            let (w, h) = (w as f32, h as f32);
            let f = self.0;
            Ok(vec![yunet::Detection {
                x: f.x * w,
                y: f.y * h,
                w: f.w * w,
                h: f.h * h,
                eyes: [
                    ((f.x + f.w * 0.3) * w, f.eye_y * h),
                    ((f.x + f.w * 0.7) * w, f.eye_y * h),
                ],
                score: f.score,
            }])
        }
    }

    /// A made-up 10-second recording read end to end: a quiet voice over a fan, a dark
    /// camera, and a head cut off at the top, then deleted.
    #[test]
    fn a_made_up_recording_is_checked_and_removed() {
        if crate::media::ffmpeg::ffmpeg_path().is_err() {
            eprintln!("SKIPPED: no FFmpeg");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let camera = dir.path().join("dark.mp4");
        let made = std::process::Command::new(crate::media::ffmpeg::ffmpeg_path().unwrap())
            .args([
                "-y",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "color=c=0x202020:s=320x180:r=30:d=10",
            ])
            .args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-g", "30"])
            .arg(&camera)
            .status()
            .unwrap();
        assert!(made.success());
        let pcm: Vec<i16> = made_up(0.03, 0.004)
            .iter()
            .map(|s| (s * i16::MAX as f32) as i16)
            .collect();
        let voice = crate::fixtures::generate_pcm16_wav(RATE, 1, &pcm);
        // Made where the Record page has the recorder save the check.
        let check_dir = folder().unwrap();
        let root = crate::smoke::recording_lasting(&check_dir, &camera, &voice, true, 10_000_000);
        let report = check(
            &root,
            Some(&mut Always(face(0.02, 0.4, 0.5).unwrap())),
            None,
        )
        .unwrap();
        let found = ids(&report);
        for id in ["quiet", "noise", "dark", "headCut"] {
            assert!(found.contains(&id), "{id} missing from {report:?}");
        }
        assert!(report.not_checked.is_empty(), "{report:?}");

        // Only the check's own recordings are read and deleted.
        assert!(check_and_remove(dir.path()).is_err());
        assert!(
            check_and_remove(&check_dir).is_err(),
            "not the folder itself"
        );
        let again = check_and_remove(&root).unwrap();
        assert!(ids(&again).contains(&"quiet"));
        assert!(!root.exists(), "the check's recording is thrown away");
    }
}
