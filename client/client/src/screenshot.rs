//! Screenshots (F12, or `--screenshot-after SECS`): the renderer copies one
//! presented frame, saved here as a PNG in `<user folder>/screenshots/`.
//! `--record SECS` saves every frame for a while, to be made into a GIF.

use crate::interface::config_dir;
use client_render::Screenshot;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn folder() -> Result<PathBuf, String> {
    // A page has no folder to save into: the browser's own capture is there.
    if cfg!(target_arch = "wasm32") {
        return Err("screenshots are not saved in a browser".into());
    }
    Ok(config_dir()
        .ok_or("no user folder for screenshots")?
        .join("screenshots"))
}

/// `--record`: every frame between `from_ms` and `until_ms` (since start),
/// each a PNG named by its milliseconds since the first, in one folder.
pub struct Recording {
    from_ms: f64,
    until_ms: f64,
    dir: Option<PathBuf>,
}

impl Recording {
    pub fn new(from_ms: f64, until_ms: f64) -> Recording {
        Recording {
            from_ms,
            until_ms,
            dir: None,
        }
    }

    pub fn active(&self, now_ms: f64) -> bool {
        (self.from_ms..self.until_ms).contains(&now_ms)
    }

    pub fn done(&self, now_ms: f64) -> bool {
        now_ms >= self.until_ms
    }

    pub fn save(&mut self, shot: &Screenshot, now_ms: f64) -> Result<PathBuf, String> {
        let dir = match &self.dir {
            Some(dir) => dir.clone(),
            None => {
                let dir = folder()?.join(format!("record-{}", unix_secs()));
                std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                self.dir = Some(dir.clone());
                dir
            }
        };
        // Whole milliseconds: the frame's place in time, for the GIF's delays.
        let ms = (now_ms - self.from_ms).max(0.0) as u64;
        write_png(shot, &dir.join(format!("{ms:08}.png")), png::Compression::Fast)
    }
}

/// Writes `shot` as `<user folder>/screenshots/<unix seconds>.png`.
pub fn save(shot: &Screenshot) -> Result<PathBuf, String> {
    let dir = folder()?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let secs = unix_secs();
    let mut path = dir.join(format!("{secs}.png"));
    let mut n = 1;
    while path.exists() {
        path = dir.join(format!("{secs}-{n}.png"));
        n += 1;
    }
    write_png(shot, &path, png::Compression::Balanced)
}

fn write_png(
    shot: &Screenshot,
    path: &std::path::Path,
    compression: png::Compression,
) -> Result<PathBuf, String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), shot.width, shot.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(compression);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(&shot.rgba))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path.to_path_buf())
}
