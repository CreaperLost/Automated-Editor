//! Files a local model needs: downloaded on first use, each checked by its size and hash.
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::Path;

/// A file a model needs: where from, its name here, size and SHA-256.
pub struct Part {
    pub url: &'static str,
    pub file: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// Holds `dir` for one download at a time in this process. A second call for the same model
/// (an agent's retry while the first still downloads) waits, then finds the files there,
/// instead of downloading them again beside the first.
pub fn hold_dir(dir: &Path) -> std::sync::Arc<std::sync::Mutex<()>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static HELD: OnceLock<Mutex<HashMap<std::path::PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let mut held = HELD
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    held.entry(dir.to_path_buf()).or_default().clone()
}

/// Whether every part is in `dir` at its size.
pub fn present(dir: &Path, parts: &[Part]) -> bool {
    parts
        .iter()
        .all(|p| std::fs::metadata(dir.join(p.file)).is_ok_and(|m| m.len() == p.bytes))
}

/// Downloads the parts not in `dir` yet, each checked against its hash. `what` names the
/// model in errors ("the draft voice").
pub fn download(
    dir: &Path,
    parts: &[Part],
    what: &str,
    progress: &dyn Fn(f64),
) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let held = hold_dir(dir);
    let _held = held.lock().unwrap_or_else(|e| e.into_inner());
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(600))
        .connect_timeout(std::time::Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let total: u64 = parts.iter().map(|p| p.bytes).sum();
    let mut done = 0u64;
    for part in parts {
        let path = dir.join(part.file);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() == part.bytes) {
            done += part.bytes;
            continue;
        }
        let mut response = client
            .get(part.url)
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|e| format!("Could not download {what} ({}): {e}", part.file))?;
        let mut bytes = Vec::with_capacity(part.bytes as usize);
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            let n = response
                .read(&mut buf)
                .map_err(|e| format!("The download of {what} was interrupted: {e}"))?;
            if n == 0 || bytes.len() as u64 > part.bytes {
                break;
            }
            bytes.extend_from_slice(&buf[..n]);
            progress((done + bytes.len() as u64) as f64 / total as f64);
        }
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if bytes.len() as u64 != part.bytes || hash != part.sha256 {
            return Err(format!(
                "The download of {what} ({}) is not the expected file",
                part.file
            ));
        }
        crate::files::write_durable(&path, &bytes)?;
        done += part.bytes;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    /// Everything that runs on ONNX Runtime comes with the `parakeet` feature, together.
    /// `-- --nocapture` lists what this build has.
    #[test]
    fn the_onnx_models_are_in_a_build_together() {
        let features = [
            (
                "Local transcription",
                crate::transcript::parakeet::compiled_in(),
            ),
            ("Face detection", crate::face::yunet::compiled_in()),
            ("Person cut-out", crate::face::matte::compiled_in()),
            ("Picture depth", crate::graphics::depth::compiled_in()),
            (
                "Draft voice (Kokoro)",
                crate::faceless::kokoro::compiled_in(),
            ),
            ("Sound split", crate::media::sound_split::compiled_in()),
        ];
        for (name, there) in features {
            println!("{name}: {}", if there { "available" } else { "left out" });
            assert_eq!(there, cfg!(feature = "parakeet"), "{name}");
        }
        println!("Runs on: {}", crate::transcript::parakeet::accelerator());
    }
}
