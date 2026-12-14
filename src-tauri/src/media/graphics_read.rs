//! Graphics over a video's shots, measured for research (RES-2): how many appear a minute and
//! how long each stays. It reads no content. Within a shot, a graphic is a part of the frame
//! that differs from the shot's median frame and holds still while it does, then goes. So it is
//! an estimate: a graphic on screen for most of its shot becomes the median (its absence is
//! counted instead), a full-screen card is a shot, not a graphic, and a speaker who moves and
//! holds still, or a screen that changes and stays, can count as one.
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

/// Frames a second read.
pub const FPS: u32 = 4;
const STEP_US: u64 = 1_000_000 / FPS as u64;
/// Frames are read this wide, grey (their shape kept).
const READ_W: u32 = 96;
/// A pixel this far from the shot's median (grey levels) is off it.
const DIFFERS: u8 = 30;
/// A pixel holds still when it moves at most this far to the frame before or after.
const STILL: u8 = 8;
/// A graphic covers at least this share of the frame...
const LEAST: f32 = 0.004;
/// ...and at most this share: more is a zoom or a new picture, not a graphic.
const MOST: f32 = 0.5;
/// Frames a graphic shows at least (0.75 s), and the gap that still joins two runs (0.5 s).
const SHORTEST: usize = 3;
const JOIN: usize = 2;
/// A run longer than this is the shot changing, not a graphic.
const LONGEST_US: u64 = 30_000_000;

/// What was measured.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub duration_us: u64,
    /// Each graphic found, (from, to).
    pub shown: Vec<(u64, u64)>,
}

impl Reading {
    pub fn per_minute(&self) -> f64 {
        self.shown.len() as f64 / (self.duration_us as f64 / 60e6).max(1.0 / 60.0)
    }

    /// The median time a graphic stays on screen, seconds.
    pub fn median_s(&self) -> Option<f64> {
        let mut lengths: Vec<u64> = self.shown.iter().map(|(a, b)| b - a).collect();
        lengths.sort_unstable();
        (!lengths.is_empty()).then(|| lengths[lengths.len() / 2] as f64 / 1e6)
    }
}

/// Reads all of `path`; `cuts` are where its shots start (the first not included).
pub fn read(path: &Path, cuts: &[u64], stop: &dyn Fn() -> bool) -> Result<Reading, String> {
    let info = super::ffmpeg::probe_video(path)?;
    let w = READ_W & !1;
    let h = ((info.height as f64 * w as f64 / info.width.max(1) as f64).round() as u32).max(8) & !1;
    let mut command = Command::new(super::ffmpeg::ffmpeg_path()?);
    crate::graphics::runtime::hide_window(&mut command);
    let mut child = command
        .args(["-hide_banner", "-nostdin", "-loglevel", "error"])
        .arg("-i")
        .arg(path)
        .args([
            "-map",
            "0:v:0",
            "-an",
            "-vf",
            &format!("fps={FPS},scale={w}:{h}:flags=area,format=gray"),
            "-f",
            "rawvideo",
            "-",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Reading the video could not start: {e}"))?;
    let mut stdout = child.stdout.take().expect("piped");
    let mut frames = Vec::new();
    let mut frame = vec![0u8; (w * h) as usize];
    loop {
        if stop() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Stopped".into());
        }
        match stdout.read_exact(&mut frame) {
            Ok(()) => frames.push(frame.clone()),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Reading the video failed: {e}"));
            }
        }
    }
    let _ = child.wait();
    if frames.is_empty() {
        return Err("No frames to read".into());
    }
    Ok(analyse(&frames, cuts))
}

/// Finds graphics in grey frames read at [`FPS`] from the start.
pub fn analyse(frames: &[Vec<u8>], cuts: &[u64]) -> Reading {
    let n = frames.len();
    let mut bounds: Vec<usize> = cuts
        .iter()
        .map(|&c| ((c + STEP_US / 2) / STEP_US) as usize)
        .filter(|&i| i > 0 && i < n)
        .collect();
    bounds.insert(0, 0);
    bounds.push(n);
    bounds.dedup();
    let mut shown = Vec::new();
    for shot in bounds.windows(2) {
        let (a, b) = (shot[0], shot[1]);
        if b - a < SHORTEST + 2 {
            continue;
        }
        let on = graphic_frames(&frames[a..b]);
        for (from, to) in runs(&on) {
            let (from_us, to_us) = ((a + from) as u64 * STEP_US, (a + to) as u64 * STEP_US);
            if to_us - from_us <= LONGEST_US {
                shown.push((from_us, to_us));
            }
        }
    }
    Reading {
        duration_us: n as u64 * STEP_US,
        shown,
    }
}

/// Which frames of one shot show a graphic: enough of the frame off the shot's median and still.
fn graphic_frames(frames: &[Vec<u8>]) -> Vec<bool> {
    let pixels = frames[0].len();
    let mut median = vec![0u8; pixels];
    let mut column = Vec::with_capacity(frames.len());
    for (p, m) in median.iter_mut().enumerate() {
        column.clear();
        column.extend(frames.iter().map(|f| f[p]));
        column.sort_unstable();
        *m = column[column.len() / 2];
    }
    (0..frames.len())
        .map(|i| {
            let before = i.checked_sub(1).map(|j| &frames[j]);
            let after = frames.get(i + 1);
            let off = (0..pixels)
                .filter(|&p| {
                    let v = frames[i][p];
                    v.abs_diff(median[p]) > DIFFERS
                        && (before.is_some_and(|f| f[p].abs_diff(v) <= STILL)
                            || after.is_some_and(|f| f[p].abs_diff(v) <= STILL))
                })
                .count() as f32
                / pixels as f32;
            (LEAST..=MOST).contains(&off)
        })
        .collect()
}

/// Runs of `true` at least [`SHORTEST`] long, short gaps joined: (first, past the last).
fn runs(on: &[bool]) -> Vec<(usize, usize)> {
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < on.len() {
        if !on[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < on.len() && on[i] {
            i += 1;
        }
        match out.last_mut() {
            Some(last) if start - last.1 <= JOIN => last.1 = i,
            _ => out.push((start, i)),
        }
    }
    out.retain(|(a, b)| b - a >= SHORTEST);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_join_short_gaps_and_drop_blips() {
        let on: Vec<bool> = "0110001111001101000001".chars().map(|c| c == '1').collect();
        assert_eq!(runs(&on), vec![(6, 16)]);
    }

    /// Two 10 s shots with boxes laid over them for known times, and a moving picture-in-picture
    /// (a speaker) that is not a graphic.
    #[test]
    fn boxes_over_shots_are_counted_and_timed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("made.mp4");
        let shot = |colour: &str| {
            format!(
                "color=c={colour}:s=640x360:d=10:r=25[bg{colour}];\
                 testsrc2=s=160x120:d=10:r=25[pip{colour}];\
                 [bg{colour}][pip{colour}]overlay=x=460:y=220[s{colour}]"
            )
        };
        let graph = format!(
            "{};{};[s0x2A4D6E][s0x6E2A2A]concat=n=2:v=1,\
             drawbox=x=40:y=40:w=240:h=60:color=0xF2C230:t=fill:enable='between(t,2,5)',\
             drawbox=x=60:y=260:w=300:h=50:color=white:t=fill:enable='between(t,12,13.5)',\
             drawbox=x=200:y=100:w=200:h=120:color=0x30C2F2:t=fill:enable='between(t,15,18)'[out]",
            shot("0x2A4D6E"),
            shot("0x6E2A2A")
        );
        let status = std::process::Command::new(super::super::ffmpeg::ffmpeg_path().unwrap())
            .args(["-y", "-loglevel", "error", "-filter_complex", &graph])
            .args(["-map", "[out]", "-pix_fmt", "yuv420p"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        let read = read(&path, &[10_000_000], &|| false).unwrap();
        let want = [(2.0, 5.0), (12.0, 13.5), (15.0, 18.0)];
        assert_eq!(read.shown.len(), want.len(), "{:?}", read.shown);
        for ((a, b), (wa, wb)) in read.shown.iter().zip(want) {
            let (a, b) = (*a as f64 / 1e6, *b as f64 / 1e6);
            assert!((a - wa).abs() <= 0.5 && (b - wb).abs() <= 0.5, "{a}-{b}");
        }
        assert!((read.median_s().unwrap() - 3.0).abs() <= 0.5);
        assert!((read.per_minute() - 9.0).abs() <= 0.5);
    }
}
