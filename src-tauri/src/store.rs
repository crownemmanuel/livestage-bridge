//! What the bridge keeps on disk, in the app's data folder:
//!
//!   settings.json   this computer's settings (name, port, projector screen, follow LiveStage, fade)
//!   library.json    the scenes: the ones LiveStage pushed (source "livestage") and the ones added here ("local")
//!   images/<sha256>.<jpg|png|webp>   every picture, named by the sha256 of its file
//!
//! On the first start the default pack bundled with the app (resources/defaults: library.json + images/) is
//! copied in, so the bridge already knows the show's scenes before LiveStage ever pushes them.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};

pub const BRIDGE_PORT: u16 = 1465;
pub const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;
const EXTS: [&str; 3] = ["jpg", "png", "webp"];

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /** Random per install, kept across restarts (StageNet id). */
    pub id: String,
    /** What the operator calls this bridge ("Projector"). */
    pub name: String,
    pub port: u16,
    /** The projector screen's name, or None: not chosen yet (the output stays closed). */
    pub monitor: Option<String>,
    pub output_enabled: bool,
    /** false = manual takeover: LiveStage's show commands are refused. */
    pub follow: bool,
    /** Seconds a picture picked by hand fades in. */
    pub fade: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { id: String::new(), name: String::new(), port: BRIDGE_PORT, monitor: None, output_enabled: true, follow: true, fade: 1.0 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Scene {
    pub id: String,
    #[serde(default)]
    pub code: String,
    pub name: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    /** "livestage" (pushed by LiveStage, replaced on every push) or "local" (added on the bridge). */
    #[serde(default = "local")]
    pub source: String,
}

fn local() -> String {
    "local".into()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    pub version: u32,
    #[serde(default)]
    pub show: Option<String>,
    #[serde(default)]
    pub synced_at: Option<f64>,
    #[serde(default)]
    pub scenes: Vec<Scene>,
}

impl Default for Library {
    fn default() -> Self {
        Library { version: 1, show: None, synced_at: None, scenes: Vec::new() }
    }
}

pub fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

pub fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/** The file type from the first bytes (JPEG, PNG, WebP), else from the Content-Type. */
pub fn image_ext(bytes: &[u8], mime: Option<&str>) -> Option<&'static str> {
    if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        return Some("jpg");
    }
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some("png");
    }
    if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("webp");
    }
    match mime.map(|m| m.split(';').next().unwrap_or("").trim().to_ascii_lowercase()).as_deref() {
        Some("image/jpeg") | Some("image/jpg") => Some("jpg"),
        Some("image/png") => Some("png"),
        Some("image/webp") => Some("webp"),
        _ => None,
    }
}

pub struct Disk {
    pub dir: PathBuf,
}

impl Disk {
    pub fn new(dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(dir.join("images"));
        Disk { dir }
    }

    pub fn images_dir(&self) -> PathBuf {
        self.dir.join("images")
    }

    /** The file of an image held here. */
    pub fn image_path(&self, sha: &str) -> Option<PathBuf> {
        if !is_sha256(sha) {
            return None;
        }
        EXTS.iter().map(|e| self.images_dir().join(format!("{sha}.{e}"))).find(|p| p.is_file())
    }

    pub fn has_image(&self, sha: &str) -> bool {
        self.image_path(sha).is_some()
    }

    /** sha256 of every image held. */
    pub fn image_list(&self) -> Vec<String> {
        let mut out: Vec<String> = fs::read_dir(self.images_dir())
            .map(|rd| {
                rd.filter_map(|e| e.ok())
                    .filter_map(|e| {
                        let name = e.file_name().to_string_lossy().to_string();
                        let (stem, ext) = name.rsplit_once('.')?;
                        (is_sha256(stem) && EXTS.contains(&ext)).then(|| stem.to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.sort();
        out.dedup();
        out
    }

    /** Store an image's bytes under their sha256 (written to a temporary name, then renamed). */
    pub fn store_image(&self, bytes: &[u8], mime: Option<&str>) -> Result<String, String> {
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err(format!("Image too large ({} MB, at most 64 MB)", bytes.len() / 1_048_576));
        }
        let ext = image_ext(bytes, mime).ok_or("Not a JPEG, PNG or WebP image")?;
        let sha = sha256_hex(bytes);
        if self.has_image(&sha) {
            return Ok(sha);
        }
        let tmp = self.images_dir().join(format!(".{sha}.{}.part", std::process::id()));
        fs::write(&tmp, bytes).map_err(|e| format!("Could not save the image: {e}"))?;
        fs::rename(&tmp, self.images_dir().join(format!("{sha}.{ext}"))).map_err(|e| format!("Could not save the image: {e}"))?;
        Ok(sha)
    }

    fn read_json<T: for<'de> Deserialize<'de>>(&self, name: &str) -> Option<T> {
        let text = fs::read_to_string(self.dir.join(name)).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn write_json<T: Serialize>(&self, name: &str, v: &T) -> Result<(), String> {
        let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
        let tmp = self.dir.join(format!(".{name}.part"));
        fs::write(&tmp, text).map_err(|e| format!("Could not save {name}: {e}"))?;
        fs::rename(&tmp, self.dir.join(name)).map_err(|e| format!("Could not save {name}: {e}"))
    }

    pub fn load_settings(&self, computer: &str) -> Settings {
        let mut s: Settings = self.read_json("settings.json").unwrap_or_default();
        let mut dirty = false;
        if s.id.is_empty() {
            s.id = format!("bridge-{:016x}", rand::random::<u64>());
            dirty = true;
        }
        if s.name.trim().is_empty() {
            s.name = computer.to_string();
            dirty = true;
        }
        if s.port == 0 {
            s.port = BRIDGE_PORT;
        }
        if dirty {
            let _ = self.save_settings(&s);
        }
        s
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), String> {
        self.write_json("settings.json", s)
    }

    pub fn has_library(&self) -> bool {
        self.dir.join("library.json").is_file()
    }

    pub fn load_library(&self) -> Library {
        self.read_json("library.json").unwrap_or_default()
    }

    pub fn save_library(&self, l: &Library) -> Result<(), String> {
        self.write_json("library.json", l)
    }
}

/** The default pack bundled with the app: its library and where its images are. */
pub fn read_defaults(dir: &Path) -> Option<Library> {
    let text = fs::read_to_string(dir.join("library.json")).ok()?;
    serde_json::from_str(&text).ok()
}

/** Copy the default pack's images that are not held yet. Returns how many were copied. */
pub fn copy_default_images(disk: &Disk, defaults: &Path, lib: &Library) -> usize {
    let mut n = 0;
    for sha in lib.scenes.iter().filter_map(|s| s.image.as_deref()) {
        if disk.has_image(sha) {
            continue;
        }
        let from = EXTS.iter().map(|e| defaults.join("images").join(format!("{sha}.{e}"))).find(|p| p.is_file());
        if let Some(from) = from {
            if let Ok(bytes) = fs::read(&from) {
                if disk.store_image(&bytes, None).is_ok() {
                    n += 1;
                }
            }
        }
    }
    n
}
