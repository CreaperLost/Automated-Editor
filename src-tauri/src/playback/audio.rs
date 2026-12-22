//! The playback sound output: cpal on Windows and macOS, none elsewhere. The Mac's older Swift
//! output (`native/macos/AeroShootPlayback.swift`) is still built but no longer called.
#[cfg(any(windows, target_os = "macos"))]
pub use super::audio_cpal::AudioOutput;

#[cfg(not(any(windows, target_os = "macos")))]
pub struct AudioOutput;

#[cfg(not(any(windows, target_os = "macos")))]
impl AudioOutput {
    pub fn new() -> Result<Self, String> {
        Err("Audio playback is not supported on this platform".into())
    }
    pub fn queue(&mut self, pcm: &[i16]) -> Result<(), String> {
        if pcm.is_empty()
            || !pcm.len().is_multiple_of(2)
            || pcm.len() / 2 > crate::media::audio::CHUNK_FRAMES
        {
            return Err("Invalid playback PCM chunk".into());
        }
        Ok(())
    }
    pub fn play(&mut self) {}
    /// This output plays at normal speed only.
    pub fn set_speed(&mut self, speed: f64) -> bool {
        speed == 1.0
    }
    pub fn position_frames(&self) -> Result<u64, String> {
        Err("No audio output".into())
    }
}
