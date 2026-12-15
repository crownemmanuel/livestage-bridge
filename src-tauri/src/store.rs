//! What the bridge keeps on disk, in the app's data folder:
//!
//!   settings.json   this computer's settings (name, port, projector screen, follow LiveStage, fade)
//!   library.json    the scenes: the ones LiveStage pushed (source "livestage") and the ones added here ("local")
//!   images/<sha256>.<jpg|png|webp|mp4|webm|mov>   every picture (a still or a video), named by the sha256 of its file
//!
//! On the first start the default pack bundled with the app (resources/defaults: library.json + images/) is
//! copied in, so the bridge already knows the show's scenes before LiveStage ever pushes them.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const BRIDGE_PORT: u16 = 1465;
/** The largest picture the bridge takes: 1 GB, so a video fits. */
pub const MAX_IMAGE_BYTES: usize = 1024 * 1024 * 1024;
const EXTS: [&str; 6] = ["jpg", "png", "webp", "mp4", "webm", "mov"];
pub const VIDEO_EXTS: [&str; 3] = ["mp4", "webm", "mov"];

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

/** The file type from the first bytes (JPEG, PNG, WebP, MP4, QuickTime, WebM), else from the Content-Type. */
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
    // ISO media: a box size, then "ftyp" and the brand ("qt  " = QuickTime).
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return Some(if &bytes[8..12] == b"qt  " { "mov" } else { "mp4" });
    }
    if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Some("webm");
    }
    match mime.map(|m| m.split(';').next().unwrap_or("").trim().to_ascii_lowercase()).as_deref() {
        Some("image/jpeg") | Some("image/jpg") => Some("jpg"),
        Some("image/png") => Some("png"),
        Some("image/webp") => Some("webp"),
        Some("video/mp4") => Some("mp4"),
        Some("video/webm") => Some("webm"),
        Some("video/quicktime") => Some("mov"),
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

    /** Is this picture a video? */
    pub fn is_video(&self, sha: &str) -> bool {
        self.image_path(sha).and_then(|p| p.extension().map(|e| VIDEO_EXTS.contains(&e.to_string_lossy().as_ref()))).unwrap_or(false)
    }

    /** Store an image's bytes under their sha256. */
    pub fn store_image(&self, bytes: &[u8], mime: Option<&str>) -> Result<String, String> {
        self.store_stream(&mut std::io::Cursor::new(bytes), None, mime)
    }

    /**
     * Store a picture read from `r` under its sha256, hashing as it goes to a temporary file (a 1 GB video is never
     * held in memory), then renamed. With `expect`, a file that does not hash to it is thrown away.
     */
    pub fn store_stream(&self, r: &mut dyn Read, expect: Option<&str>, mime: Option<&str>) -> Result<String, String> {
        let tmp = self.images_dir().join(format!(".upload-{:016x}.part", rand::random::<u64>()));
        let result = (|| {
            let mut f = fs::File::create(&tmp).map_err(|e| format!("Could not save the file: {e}"))?;
            let mut hasher = Sha256::new();
            let mut head: Vec<u8> = Vec::new();
            let mut total = 0usize;
            let mut buf = vec![0u8; 1 << 20];
            loop {
                let n = r.read(&mut buf).map_err(|e| format!("Upload interrupted: {e}"))?;
                if n == 0 {
                    break;
                }
                total += n;
                if total > MAX_IMAGE_BYTES {
                    return Err("File too large (at most 1 GB)".to_string());
                }
                if head.len() < 16 {
                    head.extend_from_slice(&buf[..n.min(16 - head.len())]);
                }
                hasher.update(&buf[..n]);
                f.write_all(&buf[..n]).map_err(|e| format!("Could not save the file: {e}"))?;
            }
            f.flush().map_err(|e| format!("Could not save the file: {e}"))?;
            drop(f);
            let sha: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
            if let Some(want) = expect {
                if sha != want {
                    return Err("The bytes do not hash to that sha256".to_string());
                }
            }
            let ext = image_ext(&head, mime).ok_or("Not a JPEG, PNG, WebP, MP4, MOV or WebM file")?;
            if !self.has_image(&sha) {
                fs::rename(&tmp, self.images_dir().join(format!("{sha}.{ext}"))).map_err(|e| format!("Could not save the file: {e}"))?;
            }
            Ok(sha)
        })();
        let _ = fs::remove_file(&tmp);
        result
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
            if let Ok(mut f) = fs::File::open(&from) {
                if disk.store_stream(&mut f, None, None).is_ok() {
                    n += 1;
                }
            }
        }
    }
    n
}
