//! Depth for stills (FCL-11): a picture brought into a graphic that declares `depth` (the
//! picture part) gets a depth map beside it, `<name>.depth.png`, near white and far black, and
//! the graphic pushes a slow 3D camera into the picture with it instead of holding it flat.
//! Depth Anything V2 Small (Apache-2.0; Base and Large are non-commercial), quantized, 27 MB,
//! downloads on first use and runs through ONNX Runtime on the CPU (the `parakeet` feature).
use crate::models::Part;
use std::path::PathBuf;

/// The graphic variable that names the depth map.
pub const VARIABLE: &str = "depth";
/// The model's input: the short side, and both sides a multiple of its patch.
const SHORT_SIDE: u32 = 518;
const PATCH: u32 = 14;

fn parts() -> [Part; 1] {
    [Part {
        url: concat!(
            "https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/",
            "4472b7362082ad9968fee890ca0f1e5aca36b93d/onnx/model_quantized.onnx"
        ),
        file: "model_quantized.onnx",
        bytes: 27_258_801,
        sha256: "fcf51f1b230362b28690bb9d1809bf0431f29cad20534e3f589bd7285547f20d",
    }]
}

pub fn model_dir() -> PathBuf {
    crate::transcript::parakeet::sibling_model_dir("depth-anything-v2-small")
}

/// Depth runs with ONNX Runtime, which comes with the `parakeet` feature.
pub fn compiled_in() -> bool {
    cfg!(feature = "parakeet")
}

/// Where `picture`'s depth map goes in the graphic's folder, or None for a picture that has
/// none (a drawing in SVG).
pub fn file_for(picture: &str) -> Option<String> {
    let (stem, ext) = picture.rsplit_once('.')?;
    let raster = ["png", "jpg", "jpeg", "webp"].contains(&ext.to_ascii_lowercase().as_str());
    (raster && !stem.is_empty()).then(|| format!("{stem}.depth.png"))
}

/// The model's input size for a `w`×`h` picture: the short side 518, the shape kept, both
/// sides rounded to a multiple of 14.
fn input_size(w: u32, h: u32) -> (u32, u32) {
    let scale = SHORT_SIDE as f64 / w.min(h).max(1) as f64;
    let side = |v: u32| (((v as f64 * scale) / PATCH as f64).round() as u32).max(1) * PATCH;
    (side(w), side(h))
}

/// The picture as the model takes it: RGB planes scaled to 0–1 and normalized (ImageNet).
fn pixels(img: &image::RgbImage) -> Vec<f32> {
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const STD: [f32; 3] = [0.229, 0.224, 0.225];
    let (w, h) = img.dimensions();
    let plane = (w * h) as usize;
    let mut out = vec![0f32; plane * 3];
    for (i, p) in img.pixels().enumerate() {
        for c in 0..3 {
            out[c * plane + i] = (p[c] as f32 / 255.0 - MEAN[c]) / STD[c];
        }
    }
    out
}

/// The model's relative depth (larger is nearer) as a grey PNG, near white: stretched
/// between its 1st and 99th percentile so one bright speck doesn't flatten the rest.
fn to_png(depth: &[f32], w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut sorted: Vec<f32> = depth.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return Err("The depth map came back empty".into());
    }
    sorted.sort_by(f32::total_cmp);
    let low = sorted[sorted.len() / 100];
    let high = sorted[sorted.len() * 99 / 100];
    let span = (high - low).max(1e-6);
    let grey: Vec<u8> = depth
        .iter()
        .map(|v| (((v - low) / span).clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect();
    let img = image::GrayImage::from_raw(w, h, grey).ok_or("The depth map has the wrong size")?;
    let mut png = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(png)
}

/// The depth map of a picture (its file's bytes), as a grey PNG at the model's size,
/// downloading the model first if it isn't here.
pub fn map(picture: &[u8]) -> Result<Vec<u8>, String> {
    let img = image::load_from_memory(picture)
        .map_err(|e| format!("Could not read the picture for its depth: {e}"))?
        .to_rgb8();
    let (w, h) = input_size(img.width(), img.height());
    let input = image::imageops::resize(&img, w, h, image::imageops::FilterType::CatmullRom);
    let depth = run(&pixels(&input), w, h)?;
    to_png(&depth, w, h)
}

#[cfg(feature = "parakeet")]
fn run(pixels: &[f32], w: u32, h: u32) -> Result<Vec<f32>, String> {
    static SESSION: std::sync::OnceLock<parking_lot::Mutex<ort::session::Session>> =
        std::sync::OnceLock::new();
    static LOADING: parking_lot::Mutex<()> = parking_lot::Mutex::new(());
    let session = match SESSION.get() {
        Some(session) => session,
        None => {
            let _loading = LOADING.lock();
            match SESSION.get() {
                Some(session) => session,
                None => {
                    let dir = model_dir();
                    if !crate::models::present(&dir, &parts()) {
                        crate::models::download(&dir, &parts(), "the depth model", &|_| {})?;
                    }
                    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
                    let session = parakeet_rs::ExecutionConfig::new()
                        .with_intra_threads(threads)
                        .with_inter_threads(1)
                        .build_session(&dir.join("model_quantized.onnx"))
                        .map_err(|e| format!("Could not load the depth model: {e}"))?;
                    let _ = SESSION.set(parking_lot::Mutex::new(session));
                    SESSION.get().expect("just set")
                }
            }
        }
    };
    let input =
        ort::value::Tensor::from_array(([1usize, 3, h as usize, w as usize], pixels.to_vec()))
            .map_err(|e| e.to_string())?;
    let mut session = session.lock();
    let outputs = session
        .run(ort::inputs!["pixel_values" => input])
        .map_err(|e| format!("The depth model failed: {e}"))?;
    let (_, depth) = outputs["predicted_depth"]
        .try_extract_tensor::<f32>()
        .map_err(|e| e.to_string())?;
    if depth.len() != (w * h) as usize {
        return Err(format!(
            "The depth model answered {} values for a {w}x{h} picture",
            depth.len()
        ));
    }
    Ok(depth.to_vec())
}

#[cfg(not(feature = "parakeet"))]
fn run(_pixels: &[f32], _w: u32, _h: u32) -> Result<Vec<f32>, String> {
    Err("This build of Aero Studio does not include the depth model".into())
}

/// Whether the depth model's file is here.
pub fn present() -> bool {
    crate::models::present(&model_dir(), &parts())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_depth_map_sits_beside_a_raster_picture_only() {
        assert_eq!(
            file_for("drawn-a-cat.jpg").as_deref(),
            Some("drawn-a-cat.depth.png")
        );
        assert_eq!(
            file_for("pics/own-x.PNG").as_deref(),
            Some("pics/own-x.depth.png")
        );
        assert_eq!(file_for("library-arrow.svg"), None);
        assert_eq!(file_for("noext"), None);
    }

    #[test]
    fn the_input_keeps_the_shape_on_the_patch_grid() {
        assert_eq!(input_size(1920, 1080), (924, 518));
        assert_eq!(input_size(1080, 1920), (518, 924));
        assert_eq!(input_size(500, 500), (518, 518));
        let (w, h) = input_size(1365, 768);
        assert_eq!((w % PATCH, h % PATCH), (0, 0));
    }

    #[test]
    fn depth_is_stretched_near_white() {
        let depth: Vec<f32> = (0..200).map(|i| i as f32).collect();
        let png = to_png(&depth, 20, 10).unwrap();
        let img = image::load_from_memory(&png).unwrap().to_luma8();
        assert_eq!(img.get_pixel(0, 0)[0], 0);
        assert_eq!(img.get_pixel(19, 9)[0], 255);
        assert!(img.get_pixel(10, 5)[0] > 100 && img.get_pixel(10, 5)[0] < 160);
    }

    /// The real model on a picture: `DEPTH_IN=<picture> DEPTH_OUT=<png> cargo test --lib
    /// --features parakeet depth_probe -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn depth_probe() {
        let input = std::env::var("DEPTH_IN").expect("DEPTH_IN");
        let out = std::env::var("DEPTH_OUT").expect("DEPTH_OUT");
        let started = std::time::Instant::now();
        let png = map(&std::fs::read(input).unwrap()).unwrap();
        std::fs::write(&out, png).unwrap();
        eprintln!("depth in {:?} -> {out}", started.elapsed());
    }
}
