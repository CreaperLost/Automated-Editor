//! Playback audio through cpal (WASAPI on Windows, CoreAudio on macOS). The mixer's 48 kHz
//! stereo PCM is queued here and resampled to the device rate in the output callback. The clock
//! is the number of source frames the callback has consumed; on macOS, the number heard, which
//! is later by the device's latency (Bluetooth headphones: a fifth of a second or more).
use crate::media::audio::SAMPLE_RATE;
use std::collections::VecDeque;
#[cfg(any(target_os = "macos", test))]
use std::time::Instant;

/// Queued 48 kHz stereo PCM plus the linear resampler state, shared with the audio callback.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
#[derive(Default)]
pub(crate) struct PcmQueue {
    samples: VecDeque<i16>,
    /// Source frames fully played out, which is the playback clock.
    consumed: u64,
    /// Position between the first two queued frames, in source frames.
    phase: f64,
    pub(crate) playing: bool,
    pub(crate) failed: Option<String>,
    /// Source frames played per frame of real time (0 means 1): faster playback plays its
    /// sound faster, higher in pitch.
    pub(crate) speed: f64,
    #[cfg(target_os = "macos")]
    heard: HeardClock,
    /// When the device last asked for sound (or was opened): a device that went away stops.
    #[cfg(target_os = "macos")]
    last_callback: Option<Instant>,
}

/// Which source frame is being heard: the callback marks when each buffer leaves the speaker.
/// Marks carry their own time, so a speed change or the end of the sound needs no special case.
#[cfg(any(target_os = "macos", test))]
#[derive(Default)]
struct HeardClock {
    /// The newest mark already heard: a time and the source frames played out by then.
    reached: Option<(Instant, u64)>,
    /// Marks still on their way through the device, oldest first.
    coming: VecDeque<(Instant, u64)>,
}

#[cfg(any(target_os = "macos", test))]
impl HeardClock {
    /// One buffer, heard from `start` to `end`, took the source from frame `before` to `after`.
    fn mark(
        &mut self,
        now: Instant,
        (start, before): (Instant, u64),
        (end, after): (Instant, u64),
    ) {
        self.advance(now);
        if self.coming.is_empty() && self.reached.is_none_or(|(at, _)| at < start) {
            self.coming.push_back((start, before));
        }
        // Callbacks come a little early or late: keep the marks in order.
        let end = self.coming.back().map_or(end, |(last, _)| end.max(*last));
        self.coming.push_back((end, after));
    }

    fn advance(&mut self, now: Instant) {
        while let Some(mark) = self.coming.front().copied().filter(|(at, _)| *at <= now) {
            self.reached = Some(mark);
            self.coming.pop_front();
        }
    }

    fn position(&mut self, now: Instant) -> u64 {
        self.advance(now);
        let Some((from, frame)) = self.reached else {
            return 0;
        };
        let Some((to, next)) = self.coming.front().copied() else {
            return frame;
        };
        let span = to.saturating_duration_since(from).as_secs_f64();
        let part = now.saturating_duration_since(from).as_secs_f64() / span.max(1e-9);
        frame + (next.saturating_sub(frame) as f64 * part.min(1.0)) as u64
    }

    /// The device was replaced: what was still inside the old one is not heard any more.
    fn restart(&mut self, now: Instant, consumed: u64) {
        self.coming.clear();
        self.reached = Some((now, consumed));
    }
}

#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
impl PcmQueue {
    pub(crate) fn push(&mut self, pcm: &[i16]) {
        self.samples.extend(pcm.iter().copied());
    }

    pub(crate) fn consumed(&self) -> u64 {
        self.consumed
    }

    fn frame(&self, index: usize) -> Option<[f32; 2]> {
        let left = *self.samples.get(index * 2)?;
        let right = *self.samples.get(index * 2 + 1)?;
        Some([
            f32::from(left) / f32::from(i16::MAX),
            f32::from(right) / f32::from(i16::MAX),
        ])
    }

    /// Fills `out` (interleaved, `channels` per frame) at `device_rate`. Plays silence while
    /// paused or starved, without advancing the clock.
    pub(crate) fn render(&mut self, out: &mut [f32], channels: usize, device_rate: u32) {
        let channels = channels.max(1);
        let speed = if self.speed > 0.0 { self.speed } else { 1.0 };
        let step = f64::from(SAMPLE_RATE) / f64::from(device_rate.max(1)) * speed;
        for frame in out.chunks_mut(channels) {
            let sample = if self.playing {
                self.next_frame(step)
            } else {
                None
            };
            let [left, right] = sample.unwrap_or([0.0, 0.0]);
            match frame {
                [mono] => *mono = (left + right) * 0.5,
                [l, r, rest @ ..] => {
                    *l = left;
                    *r = right;
                    rest.fill(0.0);
                }
                [] => {}
            }
        }
    }

    /// Renders one device buffer and marks when it will be heard: after the buffer before it
    /// has played, plus the device's own latency.
    #[cfg(target_os = "macos")]
    fn render_heard(
        &mut self,
        out: &mut [f32],
        channels: usize,
        device_rate: u32,
        latency: std::time::Duration,
    ) {
        let now = Instant::now();
        let before = self.consumed;
        self.render(out, channels, device_rate);
        let frames = (out.len() / channels.max(1)) as f64;
        let buffer = std::time::Duration::from_secs_f64(frames / f64::from(device_rate.max(1)));
        let start = now + buffer + latency;
        self.heard
            .mark(now, (start, before), (start + buffer, self.consumed));
        self.last_callback = Some(now);
    }

    fn next_frame(&mut self, step: f64) -> Option<[f32; 2]> {
        let a = self.frame(0)?;
        // With one frame left there is nothing to interpolate towards yet.
        let b = self.frame(1).unwrap_or(a);
        let t = self.phase as f32;
        let out = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        self.phase += step;
        while self.phase >= 1.0 && !self.samples.is_empty() {
            self.samples.drain(..2);
            self.consumed += 1;
            self.phase -= 1.0;
        }
        if self.samples.is_empty() {
            self.phase = 0.0;
        }
        Some(out)
    }
}

#[cfg(any(windows, target_os = "macos"))]
mod device {
    use super::PcmQueue;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use parking_lot::Mutex;
    use std::sync::{mpsc, Arc};

    /// cpal streams are not `Send`, so each one lives on its own thread until dropped.
    pub struct AudioOutput {
        queue: Arc<Mutex<PcmQueue>>,
        stop: Option<mpsc::Sender<()>>,
        thread: Option<std::thread::JoinHandle<()>>,
    }

    fn build<T>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        queue: Arc<Mutex<PcmQueue>>,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: cpal::SizedSample + cpal::FromSample<f32>,
    {
        let channels = config.channels as usize;
        let rate = config.sample_rate.0;
        let errors = Arc::clone(&queue);
        let mut scratch = Vec::new();
        #[cfg(target_os = "macos")]
        let latency = super::coreaudio::output_latency(rate);
        device.build_output_stream(
            config,
            move |out: &mut [T], _| {
                scratch.resize(out.len(), 0.0f32);
                #[cfg(windows)]
                queue.lock().render(&mut scratch, channels, rate);
                #[cfg(target_os = "macos")]
                queue
                    .lock()
                    .render_heard(&mut scratch, channels, rate, latency);
                for (dst, src) in out.iter_mut().zip(&scratch) {
                    *dst = T::from_sample(*src);
                }
            },
            move |error| {
                errors.lock().failed = Some(format!("Audio device error: {error}"));
            },
            None,
        )
    }

    fn open(queue: Arc<Mutex<PcmQueue>>) -> Result<cpal::Stream, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("No audio output device is available")?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("Could not read the audio device format: {e}"))?;
        let config = supported.config();
        let shared = queue;
        let stream = match supported.sample_format() {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, shared),
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, shared),
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, shared),
            cpal::SampleFormat::I32 => build::<i32>(&device, &config, shared),
            other => return Err(format!("Unsupported audio device format: {other}")),
        }
        .map_err(|e| format!("Could not start the audio output device: {e}"))?;
        stream
            .play()
            .map_err(|e| format!("Could not start the audio output device: {e}"))?;
        Ok(stream)
    }

    /// Keeps the sound going until the owner drops its sender. cpal says nothing when the
    /// default output changes or goes away (headphones), so this looks four times a second and
    /// opens the new device on the same queue; the clock waits meanwhile. With no device for
    /// five seconds the output fails, and the next Play opens a new one.
    #[cfg(target_os = "macos")]
    fn follow_default_device(
        stream: cpal::Stream,
        queue: Arc<Mutex<PcmQueue>>,
        stop: mpsc::Receiver<()>,
    ) {
        use std::time::{Duration, Instant};
        const STALLED: Duration = Duration::from_secs(1);
        const GIVE_UP: Duration = Duration::from_secs(5);
        let mut stream = Some(stream);
        let mut device = super::coreaudio::default_output();
        // Since when there has been no working device.
        let mut lost: Option<Instant> = None;
        queue.lock().last_callback.get_or_insert_with(Instant::now);
        loop {
            // A message asks for a new stream (tests); the owner going away ends it.
            let asked = match stop.recv_timeout(Duration::from_millis(250)) {
                Ok(()) => true,
                Err(mpsc::RecvTimeoutError::Timeout) => false,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            let now_default = super::coreaudio::default_output();
            let quiet = queue
                .lock()
                .last_callback
                .map_or(STALLED, |at| at.elapsed());
            if !asked && stream.is_some() && now_default == device && quiet < STALLED {
                if quiet < Duration::from_millis(200) {
                    lost = None;
                }
                continue;
            }
            let since = *lost.get_or_insert_with(Instant::now);
            if since.elapsed() > GIVE_UP {
                queue.lock().failed = Some("The audio output device stopped".into());
                break;
            }
            // The old stream must be gone before the clock restarts.
            drop(stream.take());
            {
                let mut queue = queue.lock();
                let (now, consumed) = (Instant::now(), queue.consumed());
                queue.heard.restart(now, consumed);
                queue.last_callback = Some(now);
            }
            device = now_default;
            stream = open(Arc::clone(&queue)).ok();
        }
        if let Some(stream) = stream {
            let _ = stream.pause();
        }
    }

    impl AudioOutput {
        /// Replaces the stream as a change of output device does.
        #[cfg(all(test, target_os = "macos"))]
        pub(super) fn reopen(&self) {
            let _ = self.stop.as_ref().unwrap().send(());
        }

        pub fn new() -> Result<Self, String> {
            let queue = Arc::new(Mutex::new(PcmQueue::default()));
            let shared = Arc::clone(&queue);
            let (ready_tx, ready_rx) = mpsc::channel();
            let (stop_tx, stop_rx) = mpsc::channel::<()>();
            let thread = std::thread::spawn(move || match open(Arc::clone(&shared)) {
                Ok(stream) => {
                    let _ = ready_tx.send(Ok(()));
                    #[cfg(windows)]
                    {
                        // Blocks until the owner drops its sender.
                        let _ = stop_rx.recv();
                        let _ = stream.pause();
                    }
                    #[cfg(target_os = "macos")]
                    follow_default_device(stream, shared, stop_rx);
                }
                Err(error) => {
                    let _ = ready_tx.send(Err(error));
                }
            });
            ready_rx
                .recv()
                .map_err(|_| "The audio output thread stopped".to_string())??;
            Ok(Self {
                queue,
                stop: Some(stop_tx),
                thread: Some(thread),
            })
        }

        pub fn queue(&mut self, pcm: &[i16]) -> Result<(), String> {
            self.queue.lock().push(pcm);
            Ok(())
        }

        pub fn play(&mut self) {
            self.queue.lock().playing = true;
        }

        /// Plays the queued sound `speed` times as fast. The clock counts source frames, so
        /// it runs at that speed too. Always possible here.
        pub fn set_speed(&mut self, speed: f64) -> bool {
            self.queue.lock().speed = speed;
            true
        }

        pub fn position_frames(&self) -> Result<u64, String> {
            #[cfg_attr(windows, allow(unused_mut))]
            let mut queue = self.queue.lock();
            match queue.failed.clone() {
                Some(error) => Err(error),
                #[cfg(windows)]
                None => Ok(queue.consumed()),
                #[cfg(target_os = "macos")]
                None => Ok(queue.heard.position(std::time::Instant::now())),
            }
        }
    }

    impl Drop for AudioOutput {
        fn drop(&mut self) {
            drop(self.stop.take());
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }
}

/// What cpal does not tell about the default output device, asked of CoreAudio.
#[cfg(target_os = "macos")]
mod coreaudio {
    use coreaudio_sys as sys;
    use std::{ptr, time::Duration};

    /// Reads one number (or the first of a list) from an audio object.
    fn read(object: u32, selector: u32, scope: u32) -> Option<u32> {
        let address = sys::AudioObjectPropertyAddress {
            mSelector: selector,
            mScope: scope,
            mElement: 0, // The main element.
        };
        let mut value = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        // SAFETY: every property read here is a u32 or a list of them, and CoreAudio writes at
        // most `size` bytes.
        let status = unsafe {
            sys::AudioObjectGetPropertyData(
                object,
                &address,
                0,
                ptr::null(),
                &mut size,
                ptr::from_mut(&mut value).cast(),
            )
        };
        (status == 0 && size == 4).then_some(value)
    }

    /// The default output device's id.
    pub(super) fn default_output() -> Option<u32> {
        read(
            sys::kAudioObjectSystemObject,
            sys::kAudioHardwarePropertyDefaultOutputDevice,
            sys::kAudioObjectPropertyScopeGlobal,
        )
        .filter(|id| *id != 0)
    }

    /// How long after its buffer's turn the default output device is heard, as it reports it.
    pub(super) fn output_latency(rate: u32) -> Duration {
        let Some(device) = default_output() else {
            return Duration::ZERO;
        };
        let output = sys::kAudioObjectPropertyScopeOutput;
        let stream = read(device, sys::kAudioDevicePropertyStreams, output).and_then(|stream| {
            read(
                stream,
                sys::kAudioStreamPropertyLatency,
                sys::kAudioObjectPropertyScopeGlobal,
            )
        });
        let frames = [
            read(device, sys::kAudioDevicePropertyLatency, output),
            read(device, sys::kAudioDevicePropertySafetyOffset, output),
            stream,
        ]
        .into_iter()
        .flatten()
        .map(f64::from)
        .sum::<f64>();
        // A driver's nonsense must not hold the picture back.
        Duration::from_secs_f64((frames / f64::from(rate.max(1))).min(2.0))
    }
}

#[cfg(any(windows, target_os = "macos"))]
pub use device::AudioOutput;

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(frames: i16) -> Vec<i16> {
        (0..frames).flat_map(|i| [i * 100, -i * 100]).collect()
    }

    #[test]
    fn same_rate_plays_frames_in_order_and_counts_them() {
        let mut queue = PcmQueue::default();
        queue.push(&ramp(10));
        queue.playing = true;
        let mut out = vec![0.0f32; 4 * 2];
        queue.render(&mut out, 2, 48_000);
        let scale = f32::from(i16::MAX);
        for frame in 0..4 {
            assert!((out[frame * 2] - frame as f32 * 100.0 / scale).abs() < 1e-6);
            assert!((out[frame * 2 + 1] + frame as f32 * 100.0 / scale).abs() < 1e-6);
        }
        assert_eq!(queue.consumed(), 4);
    }

    #[test]
    fn resamples_to_the_device_rate() {
        let mut queue = PcmQueue::default();
        queue.push(&ramp(100));
        queue.playing = true;
        // 24 kHz device: each output frame advances two source frames.
        let mut out = vec![0.0f32; 10];
        queue.render(&mut out, 1, 24_000);
        assert_eq!(queue.consumed(), 20);
        // 96 kHz device: halfway frames are interpolated.
        let mut queue = PcmQueue::default();
        queue.push(&ramp(100));
        queue.playing = true;
        let mut out = vec![0.0f32; 4];
        queue.render(&mut out, 2, 96_000);
        let half = 50.0 / f32::from(i16::MAX);
        assert!((out[2] - half).abs() < 1e-6, "interpolated {}", out[2]);
        assert_eq!(queue.consumed(), 1);
    }

    #[test]
    fn faster_playback_plays_through_the_sound_faster() {
        let mut queue = PcmQueue::default();
        queue.push(&ramp(100));
        queue.playing = true;
        queue.speed = 2.0;
        let mut out = vec![0.0f32; 10 * 2];
        queue.render(&mut out, 2, 48_000);
        assert_eq!(queue.consumed(), 20, "two source frames per output frame");
    }

    #[test]
    fn paused_or_starved_output_is_silent_and_holds_the_clock() {
        let mut queue = PcmQueue::default();
        queue.push(&ramp(4));
        let mut out = vec![1.0f32; 8];
        queue.render(&mut out, 2, 48_000);
        assert!(out.iter().all(|s| *s == 0.0));
        assert_eq!(queue.consumed(), 0);
        queue.playing = true;
        let mut out = vec![1.0f32; 32];
        queue.render(&mut out, 2, 48_000);
        assert_eq!(queue.consumed(), 4, "every queued frame is played out");
        assert!(out[8..].iter().all(|s| *s == 0.0), "then silence");
    }

    #[test]
    fn extra_device_channels_are_silent() {
        let mut queue = PcmQueue::default();
        queue.push(&[i16::MAX, i16::MAX, i16::MAX, i16::MAX]);
        queue.playing = true;
        let mut out = vec![9.0f32; 6];
        queue.render(&mut out, 6, 48_000);
        assert_eq!(&out[..2], &[1.0, 1.0]);
        assert!(out[2..].iter().all(|s| *s == 0.0));
    }

    #[test]
    fn the_heard_clock_lags_by_the_latency_and_still_reaches_the_end() {
        use std::time::Duration;
        let ms = Duration::from_millis;
        let t = Instant::now();
        let mut clock = HeardClock::default();
        assert_eq!(clock.position(t), 0);
        // Two 10 ms buffers at 1x, one at 2x, one of silence, heard 200 ms after the callback.
        let mut frame = 0;
        for (i, frames) in [480, 480, 960, 0].into_iter().enumerate() {
            let now = t + ms(10 * i as u64);
            let start = now + ms(200);
            clock.mark(now, (start, frame), (start + ms(10), frame + frames));
            frame += frames;
        }
        assert_eq!(clock.position(t + ms(199)), 0, "nothing is heard yet");
        assert_eq!(clock.position(t + ms(205)), 240);
        assert_eq!(clock.position(t + ms(220)), 960);
        assert_eq!(
            clock.position(t + ms(225)),
            1440,
            "2x from its own buffer on"
        );
        assert_eq!(clock.position(t + ms(500)), 1920, "the end is reached");
        // Another device: what the old one still held is skipped, never played back.
        clock.mark(t + ms(500), (t + ms(700), 1920), (t + ms(710), 2400));
        clock.restart(t + ms(510), 2400);
        assert_eq!(clock.position(t + ms(511)), 2400);
        clock.mark(t + ms(520), (t + ms(540), 2400), (t + ms(550), 2880));
        assert_eq!(clock.position(t + ms(530)), 2400);
        assert_eq!(clock.position(t + ms(545)), 2640);
    }

    /// Opens the real output device and plays a very quiet tone for about seven seconds:
    /// `cargo test --lib real_device_clock -- --ignored --nocapture`
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn real_device_clock_follows_the_speed() {
        use std::time::Duration;
        let rate = f64::from(SAMPLE_RATE);
        println!(
            "device {:?}, reported latency {:.1} ms at 48 kHz, besides its buffer",
            coreaudio::default_output(),
            coreaudio::output_latency(SAMPLE_RATE).as_secs_f64() * 1000.0
        );
        // 440 Hz at about -60 dBFS.
        let tone = |seconds: f64| -> Vec<i16> {
            (0..(rate * seconds) as usize)
                .flat_map(|i| {
                    let s = (i as f64 / rate * 440.0 * std::f64::consts::TAU).sin() * 33.0;
                    [s as i16; 2]
                })
                .collect()
        };
        // Source frames per second of real time, over `ms`.
        let measure = |output: &AudioOutput, ms: u64| {
            let (from, at) = (output.position_frames().unwrap(), Instant::now());
            std::thread::sleep(Duration::from_millis(ms));
            let moved = output.position_frames().unwrap() - from;
            moved as f64 / at.elapsed().as_secs_f64() / rate
        };
        for speed in [1.0, 1.25, 1.5, 2.0] {
            let mut output = AudioOutput::new().unwrap();
            assert!(output.set_speed(speed));
            output.queue(&tone(4.0)).unwrap();
            output.play();
            let pressed = Instant::now();
            while output.position_frames().unwrap() == 0 {
                assert!(pressed.elapsed() < Duration::from_secs(3), "no sound came");
                std::thread::sleep(Duration::from_millis(1));
            }
            let first = pressed.elapsed().as_secs_f64() * 1000.0;
            let measured = measure(&output, 1000);
            println!("{speed}x: heard after {first:.0} ms, clock ran at {measured:.3}x");
            assert!(
                (measured / speed - 1.0).abs() < 0.03,
                "{measured} at {speed}x"
            );
        }
        // The stream is replaced while it plays, as when headphones are plugged in.
        let mut output = AudioOutput::new().unwrap();
        output.queue(&tone(3.0)).unwrap();
        output.play();
        std::thread::sleep(Duration::from_millis(400));
        let before = output.position_frames().unwrap();
        output.reopen();
        std::thread::sleep(Duration::from_millis(500));
        let after = output.position_frames().unwrap();
        let measured = measure(&output, 500);
        println!("new stream while playing: frame {before} -> {after}, then {measured:.3}x");
        assert!(after > before && (measured - 1.0).abs() < 0.05);
        // The clock reaches the last frame, so playback ends.
        let mut output = AudioOutput::new().unwrap();
        output.queue(&tone(0.3)).unwrap();
        output.play();
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(output.position_frames().unwrap(), 14_400);
        println!("end of the sound: frame 14400 of 14400");
    }
}
