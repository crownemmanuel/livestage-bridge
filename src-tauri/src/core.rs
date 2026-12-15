//! The bridge's state, shared by the HTTP server, StageNet, the output window and the UI commands.
//! The picture on the projector (`showing`) lives here; every window gets it as a `bridge://showing` event.

use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter};

use crate::store::{now_ms, Disk, Library, Settings};

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Showing {
    pub image: Option<String>,
    /** The picture is a video: where it starts (seconds in, at `at`) and whether it loops. */
    #[serde(skip_serializing_if = "Option::is_none")]
    pub video: Option<VideoPlay>,
    pub scene: Option<String>,
    pub label: String,
    /** "livestage", "manual" or "start". */
    pub from: String,
    pub at: f64,
}

#[derive(Serialize, Clone, Copy, Debug)]
pub struct VideoPlay {
    pub offset: f64,
    #[serde(rename = "loop")]
    pub looped: bool,
}

#[derive(Serialize, Clone)]
pub struct ShowingEvent {
    pub showing: Showing,
    /** Seconds to fade. */
    pub fade: f64,
}

/** The LiveStage that last talked to this bridge. */
#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub ip: String,
    /** Its name and show from StageNet, when heard there. */
    pub name: Option<String>,
    pub show: Option<String>,
    pub at: f64,
}

/** A LiveStage heard on StageNet. */
#[derive(Clone, Debug)]
pub struct LiveStagePeer {
    pub name: String,
    pub show: Option<String>,
    pub seen: f64,
}

#[derive(Serialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct OutputStatus {
    pub open: bool,
    /** The screen it is on (or would be on). */
    pub monitor: Option<String>,
    /** Why it is not up ("Projector screen not connected"…). */
    pub warning: Option<String>,
    /** The operator closed it (Esc or Close output): it stays closed until opened again. */
    pub closed_by_user: bool,
}

pub struct Core {
    pub app: AppHandle,
    pub disk: Disk,
    pub defaults: Option<PathBuf>,
    pub host: String,
    pub settings: Mutex<Settings>,
    pub library: Mutex<Library>,
    pub showing: Mutex<Showing>,
    pub contact: Mutex<Option<Contact>>,
    pub peers: Mutex<HashMap<String, LiveStagePeer>>,
    pub output: Mutex<OutputStatus>,
    pub http_error: Mutex<Option<String>>,
}

/** LiveStage counts as connected when heard within this long (it asks for /bridge/hello every few seconds). */
pub const CONTACT_FRESH_MS: f64 = 15_000.0;

impl Core {
    /** Something the UI shows changed: it reads the state again. */
    pub fn changed(&self) {
        let _ = self.app.emit("bridge://changed", ());
    }

    /**
     * Put a picture (or black, `image` None) on the projector. A video starts `offset` seconds in (now) and loops
     * or holds its last frame; for a still, `offset` and `looped` are ignored.
     */
    pub fn show(&self, image: Option<String>, scene: Option<String>, label: String, from: &str, fade: f64, offset: f64, looped: bool) {
        let video = image.as_deref().filter(|sha| self.disk.is_video(sha)).map(|_| VideoPlay { offset: if offset.is_finite() { offset.max(0.0) } else { 0.0 }, looped });
        let showing = Showing { image, video, scene, label, from: from.to_string(), at: now_ms() };
        *self.showing.lock().unwrap() = showing.clone();
        let fade = if fade.is_finite() { fade.clamp(0.0, 30.0) } else { 0.0 };
        let _ = self.app.emit("bridge://showing", ShowingEvent { showing, fade });
        self.changed();
    }

    pub fn image_label(&self, scene: &str) -> Option<(Option<String>, String)> {
        let lib = self.library.lock().unwrap();
        let s = lib.scenes.iter().find(|s| s.id == scene)?;
        let label = if s.code.is_empty() { s.name.clone() } else { format!("{} · {}", s.code, s.name) };
        Some((s.image.clone(), label))
    }

    /** Note that LiveStage talked to us from `ip`. */
    pub fn touch(&self, ip: &str) {
        let peer = self.peers.lock().unwrap().get(ip).cloned();
        let was_fresh = self.contact.lock().unwrap().as_ref().map(|c| c.ip == ip && now_ms() - c.at < CONTACT_FRESH_MS).unwrap_or(false);
        let show = peer.as_ref().and_then(|p| p.show.clone()).or_else(|| self.library.lock().unwrap().show.clone());
        *self.contact.lock().unwrap() = Some(Contact { ip: ip.to_string(), name: peer.map(|p| p.name), show, at: now_ms() });
        if !was_fresh {
            self.changed();
        }
    }

    pub fn contact_fresh(&self) -> Option<Contact> {
        self.contact.lock().unwrap().clone().filter(|c| now_ms() - c.at < CONTACT_FRESH_MS)
    }

    /** One line for StageNet and the window title: what is up and where. */
    pub fn status_line(&self) -> String {
        let showing = self.showing.lock().unwrap().clone();
        let out = self.output.lock().unwrap().clone();
        let what = if showing.image.is_some() { format!("{} {}", if showing.video.is_some() { "Playing" } else { "Showing" }, showing.label) } else { "Black".to_string() };
        let wher = if out.open { format!("Output on {}", out.monitor.unwrap_or_else(|| "screen".into())) } else { out.warning.unwrap_or_else(|| "Output closed".into()) };
        format!("{what} · {wher}")
    }
}
