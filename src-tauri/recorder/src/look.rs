//! What the Record page shows before recording, and during a tutorial: a small picture of the
//! screen with the camera in its corner, and the sound levels. The editor runs in another
//! process, so the picture goes over the control pipe as a small JPEG, only when the page asks
//! for it and only when it changed. A game being recorded feeds no picture at all.
use base64::Engine;
use serde::Serialize;

/// The picture's size: enough to check the framing, cheap to send ten times a second.
pub const SIZE: (u32, u32) = (640, 360);
/// The camera's box, bottom right, as in the recorder's own preview (280×158 of 1280×720).
const CAMERA_BOX: (u32, u32, u32, u32) = (490, 271, 140, 79);
const QUALITY: u8 = 70;

/// A picture in NV12 (BT.709, 16-235): the Y rows, then the interleaved UV rows.
pub struct Nv12<'a> {
    pub width: u32,
    pub height: u32,
    pub data: &'a [u8],
    /// Bytes from one row to the next, in both planes.
    pub pitch: usize,
}

impl Nv12<'_> {
    fn complete(&self) -> bool {
        let (w, h) = (self.width as usize, self.height as usize);
        w > 1 && h > 1 && self.pitch >= w && self.data.len() >= self.pitch * (h + h / 2)
    }

    fn rgb(&self, x: u32, y: u32) -> [u8; 3] {
        let (x, y) = (
            x.min(self.width - 1) as usize,
            y.min(self.height - 1) as usize,
        );
        let luma = self.data[y * self.pitch + x];
        let chroma = self.pitch * self.height as usize + (y / 2) * self.pitch + (x / 2) * 2;
        let (u, v) = (self.data[chroma], self.data[chroma + 1]);
        bt709(luma, u, v)
    }
}

fn bt709(y: u8, u: u8, v: u8) -> [u8; 3] {
    let y = (f32::from(y) - 16.0) * 1.164;
    let (u, v) = (f32::from(u) - 128.0, f32::from(v) - 128.0);
    let clamp = |c: f32| c.round().clamp(0.0, 255.0) as u8;
    [
        clamp(y + 1.793 * v),
        clamp(y - 0.213 * u - 0.533 * v),
        clamp(y + 2.112 * u),
    ]
}

/// Draws `picture` into `rgb` (`SIZE`), fitted into the box at `(x, y, w, h)` with bars.
fn draw(rgb: &mut [u8], picture: &Nv12, (bx, by, bw, bh): (u32, u32, u32, u32)) {
    if !picture.complete() {
        return;
    }
    let scale = (bw as f32 / picture.width as f32).min(bh as f32 / picture.height as f32);
    let (w, h) = (
        ((picture.width as f32 * scale).round() as u32).clamp(1, bw),
        ((picture.height as f32 * scale).round() as u32).clamp(1, bh),
    );
    let (left, top) = (bx + (bw - w) / 2, by + (bh - h) / 2);
    for row in 0..h {
        let source_y = ((row as f32 + 0.5) / scale) as u32;
        let line = ((top + row) * SIZE.0) as usize * 3;
        for column in 0..w {
            let source_x = ((column as f32 + 0.5) / scale) as u32;
            let at = line + (left + column) as usize * 3;
            rgb[at..at + 3].copy_from_slice(&picture.rgb(source_x, source_y));
        }
    }
}

/// The screen (or a dark canvas) with the camera in its corner, as RGB at `SIZE`.
pub fn compose(screen: Option<&Nv12>, camera: Option<&Nv12>) -> Vec<u8> {
    let mut rgb = [5u8, 5, 8].repeat((SIZE.0 * SIZE.1) as usize);
    if let Some(screen) = screen {
        draw(&mut rgb, screen, (0, 0, SIZE.0, SIZE.1));
    }
    if let Some(camera) = camera {
        // A camera alone fills the picture.
        let place = if screen.is_some() {
            CAMERA_BOX
        } else {
            (0, 0, SIZE.0, SIZE.1)
        };
        draw(&mut rgb, camera, place);
    }
    rgb
}

pub fn jpeg(rgb: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, QUALITY)
        .encode(
            rgb,
            SIZE.0 as u16,
            SIZE.1 as u16,
            jpeg_encoder::ColorType::Rgb,
        )
        .map_err(|e| e.to_string())?;
    Ok(out)
}

/// One answer to the page's `look`.
#[derive(Clone, Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    /// Changes with every new picture; the page sends it back as `since`.
    pub sequence: u64,
    /// A `data:image/jpeg` URL, left out when nothing changed since `since` or nothing is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// Peaks in dBFS, while the preview listens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mic_peak_db: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_audio_peak_db: Option<f64>,
}

pub fn data_url(jpeg: &[u8]) -> String {
    format!(
        "data:image/jpeg;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(jpeg)
    )
}

/// The newest picture and levels. `since` is the sequence the page already shows.
pub fn look(since: Option<u64>) -> Look {
    let levels = crate::capture::preview::audio_levels();
    #[allow(unused_mut)]
    let mut look = Look {
        mic_peak_db: levels.mic_peak_db,
        system_audio_peak_db: levels.system_audio_peak_db,
        ..Look::default()
    };
    #[cfg(windows)]
    {
        let (sequence, screen, camera) = crate::capture::windows::look::latest();
        look.sequence = sequence;
        if since != Some(sequence) && (screen.is_some() || camera.is_some()) {
            let screen = screen.as_ref().map(|data| Nv12 {
                width: SIZE.0,
                height: SIZE.1,
                data,
                pitch: SIZE.0 as usize,
            });
            let camera = camera.as_ref().map(|frame| Nv12 {
                width: frame.width,
                height: frame.height,
                data: &frame.nv12,
                pitch: frame.width as usize,
            });
            let rgb = compose(screen.as_ref(), camera.as_ref());
            look.picture = jpeg(&rgb).ok().map(|bytes| data_url(&bytes));
        }
    }
    #[cfg(not(windows))]
    let _ = since;
    look
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat NV12 picture of one colour.
    fn flat(width: u32, height: u32, (y, u, v): (u8, u8, u8)) -> Vec<u8> {
        let (w, h) = (width as usize, height as usize);
        let mut data = vec![y; w * h];
        data.extend([u, v].repeat(w * h / 4));
        data
    }

    fn at(rgb: &[u8], x: u32, y: u32) -> [u8; 3] {
        let i = ((y * SIZE.0 + x) * 3) as usize;
        [rgb[i], rgb[i + 1], rgb[i + 2]]
    }

    #[test]
    fn the_screen_fills_the_picture_and_the_camera_sits_bottom_right() {
        // White screen, at the picture's size as the GPU scales it.
        let screen = flat(640, 360, (235, 128, 128));
        let screen = Nv12 {
            width: 640,
            height: 360,
            data: &screen,
            pitch: 640,
        };
        // A red-ish 16:9 camera.
        let camera = flat(320, 180, (82, 90, 240));
        let camera = Nv12 {
            width: 320,
            height: 180,
            data: &camera,
            pitch: 320,
        };
        let rgb = compose(Some(&screen), Some(&camera));
        assert_eq!(rgb.len(), (SIZE.0 * SIZE.1 * 3) as usize);
        assert_eq!(at(&rgb, 10, 10), [255, 255, 255]);
        let red = at(&rgb, 560, 310);
        assert!(red[0] > 200 && red[1] < 60 && red[2] < 60, "{red:?}");
        // Outside the camera's box the screen shows.
        assert_eq!(at(&rgb, 480, 310), [255, 255, 255]);
    }

    #[test]
    fn a_tall_camera_alone_gets_bars_at_the_sides() {
        let camera = flat(180, 320, (235, 128, 128));
        let camera = Nv12 {
            width: 180,
            height: 320,
            data: &camera,
            pitch: 180,
        };
        let rgb = compose(None, Some(&camera));
        assert_eq!(at(&rgb, 320, 180), [255, 255, 255]);
        assert_eq!(at(&rgb, 20, 180), [5, 5, 8]);
    }

    #[test]
    fn a_row_pitch_wider_than_the_picture_is_read_right() {
        // The GPU's rows can be longer than the picture: the padding must not show.
        let (w, h, pitch) = (64u32, 36u32, 128usize);
        let mut data = vec![16u8; pitch * h as usize];
        for row in 0..h as usize {
            data[row * pitch..row * pitch + w as usize].fill(235);
        }
        data.extend(vec![128u8; pitch * (h as usize / 2)]);
        let screen = Nv12 {
            width: w,
            height: h,
            data: &data,
            pitch,
        };
        let rgb = compose(Some(&screen), None);
        assert_eq!(at(&rgb, 639, 0), [255, 255, 255]);
    }

    #[test]
    fn a_short_buffer_draws_nothing() {
        let data = vec![0u8; 10];
        let screen = Nv12 {
            width: 640,
            height: 360,
            data: &data,
            pitch: 640,
        };
        assert_eq!(at(&compose(Some(&screen), None), 5, 5), [5, 5, 8]);
    }

    #[test]
    fn the_picture_is_a_jpeg_data_url() {
        let url = data_url(&jpeg(&compose(None, None)).unwrap());
        assert!(url.starts_with("data:image/jpeg;base64,/9j/"));
        assert!(url.len() < 40_000, "{} bytes", url.len());
    }
}
