//! The HTTP side of shared/bridgeProtocol.ts: what LiveStage calls on the bridge's port (1465).
//! Each request runs on its own thread, so a large image upload never holds up a show command.

use serde::Deserialize;
use serde_json::{json, Value};
use std::io::Read;
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::core::Core;
use crate::store::{is_sha256, now_ms, Scene, MAX_IMAGE_BYTES};

pub const BRIDGE_PROTOCOL: u32 = 2;

/** The running listener, so a port change can stop it and start another. */
#[derive(Default)]
pub struct Http {
    server: Mutex<Option<Arc<Server>>>,
}

pub fn start(core: Arc<Core>, http: &Http) {
    if let Some(old) = http.server.lock().unwrap().take() {
        old.unblock();
    }
    let port = core.settings.lock().unwrap().port;
    match Server::http(("0.0.0.0", port)) {
        Ok(server) => {
            let server = Arc::new(server);
            *http.server.lock().unwrap() = Some(server.clone());
            *core.http_error.lock().unwrap() = None;
            std::thread::Builder::new()
                .name("bridge-http".into())
                .spawn(move || {
                    for req in server.incoming_requests() {
                        let core = core.clone();
                        std::thread::spawn(move || handle(&core, req));
                    }
                })
                .ok();
        }
        Err(e) => {
            *core.http_error.lock().unwrap() = Some(format!("Port {port} could not be opened: {e}"));
        }
    }
}

fn header(k: &str, v: &str) -> Header {
    Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap()
}

fn respond(req: Request, status: u16, body: Value) {
    let resp = Response::from_string(body.to_string())
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json; charset=utf-8"))
        .with_header(header("Access-Control-Allow-Origin", "*"))
        .with_header(header("Cache-Control", "no-store"));
    let _ = req.respond(resp);
}

fn read_body(req: &mut Request, max: usize) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    req.as_reader().take(max as u64 + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() > max {
        return Err(format!("Body too large (at most {} MB)", max / 1_048_576));
    }
    Ok(buf)
}

#[derive(Deserialize)]
struct ShowBody {
    image: Option<String>,
    #[serde(default)]
    fade: f64,
    #[serde(default)]
    scene: Option<String>,
    #[serde(default)]
    label: String,
    /** Protocol 2, videos: seconds in to start, and loop (default: once, then hold the last frame). */
    #[serde(default)]
    offset: f64,
    #[serde(default, rename = "loop")]
    looped: bool,
}

#[derive(Deserialize)]
struct PushedScene {
    id: String,
    #[serde(default)]
    code: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    group: Option<String>,
    #[serde(default)]
    image: Option<String>,
}

#[derive(Deserialize)]
struct ScenesBody {
    show: String,
    #[serde(default)]
    from: String,
    scenes: Vec<PushedScene>,
}

pub fn hello(core: &Core) -> Value {
    let s = core.settings.lock().unwrap().clone();
    let showing = core.showing.lock().unwrap().clone();
    let out = core.output.lock().unwrap().clone();
    let lib = core.library.lock().unwrap();
    json!({
        "app": "bridge",
        "protocol": BRIDGE_PROTOCOL,
        "version": core.app.package_info().version.to_string(),
        "name": s.name,
        "host": core.host,
        "follow": s.follow,
        "showing": showing,
        "output": { "open": out.open, "monitor": out.monitor },
        "images": core.disk.image_list().len(),
        "show": lib.show,
        "syncedAt": lib.synced_at,
    })
}

fn handle(core: &Arc<Core>, mut req: Request) {
    let ip = req.remote_addr().map(|a| a.ip().to_string()).unwrap_or_default();
    let method = req.method().clone();
    let path = req.url().split('?').next().unwrap_or("").to_string();
    if method == Method::Options {
        let resp = Response::empty(204)
            .with_header(header("Access-Control-Allow-Origin", "*"))
            .with_header(header("Access-Control-Allow-Methods", "GET, PUT, POST, OPTIONS"))
            .with_header(header("Access-Control-Allow-Headers", "Content-Type"))
            .with_header(header("Access-Control-Max-Age", "600"));
        let _ = req.respond(resp);
        return;
    }
    if path.starts_with("/bridge/") {
        core.touch(&ip);
    }
    match (&method, path.as_str()) {
        (Method::Get, "/bridge/hello") => respond(req, 200, hello(core)),
        (Method::Get, "/bridge/images") => respond(req, 200, json!({ "images": core.disk.image_list() })),
        (Method::Put, p) if p.starts_with("/bridge/images/") => {
            let sha = p["/bridge/images/".len()..].to_ascii_lowercase();
            if !is_sha256(&sha) {
                return respond(req, 400, json!({ "ok": false, "error": "Not a sha256" }));
            }
            let mime = req.headers().iter().find(|h| h.field.equiv("Content-Type")).map(|h| h.value.as_str().to_string());
            if req.body_length().unwrap_or(0) > MAX_IMAGE_BYTES {
                return respond(req, 400, json!({ "ok": false, "error": "File too large (at most 1 GB)" }));
            }
            // Streamed to disk while it is hashed: a video is never held in memory.
            match core.disk.store_stream(req.as_reader(), Some(&sha), mime.as_deref()) {
                Ok(_) => {
                    core.changed();
                    respond(req, 200, json!({ "ok": true }))
                }
                Err(e) => respond(req, 400, json!({ "ok": false, "error": e })),
            }
        }
        (Method::Post, "/bridge/scenes") => {
            let body: ScenesBody = match read_body(&mut req, 8 * 1024 * 1024).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())) {
                Ok(b) => b,
                Err(e) => return respond(req, 400, json!({ "ok": false, "error": e })),
            };
            let mut missing: Vec<String> = body.scenes.iter().filter_map(|s| s.image.clone()).filter(|sha| !core.disk.has_image(sha)).collect();
            missing.sort();
            missing.dedup();
            if !missing.is_empty() {
                return respond(req, 409, json!({ "ok": false, "missing": missing }));
            }
            {
                let mut lib = core.library.lock().unwrap();
                let locals: Vec<Scene> = lib.scenes.iter().filter(|s| s.source != "livestage").cloned().collect();
                let mut scenes: Vec<Scene> = body
                    .scenes
                    .into_iter()
                    .filter(|s| !s.id.is_empty())
                    .map(|s| Scene { id: s.id, code: s.code, name: s.name, group: s.group.filter(|g| !g.is_empty()), image: s.image, source: "livestage".into() })
                    .collect();
                scenes.extend(locals);
                lib.scenes = scenes;
                lib.show = Some(body.show);
                lib.synced_at = Some(now_ms());
                let _ = core.disk.save_library(&lib);
            }
            let _ = body.from;
            core.changed();
            respond(req, 200, json!({ "ok": true }))
        }
        (Method::Post, "/bridge/show") => {
            let body: ShowBody = match read_body(&mut req, 64 * 1024).and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string())) {
                Ok(b) => b,
                Err(e) => return respond(req, 400, json!({ "ok": false, "error": e })),
            };
            if !core.settings.lock().unwrap().follow {
                return respond(req, 423, json!({ "ok": false, "error": "Manual takeover" }));
            }
            match body.image {
                Some(sha) if !core.disk.has_image(&sha) => {
                    core.show(None, body.scene, body.label, "livestage", body.fade, 0.0, false);
                    respond(req, 404, json!({ "ok": false, "missing": true }))
                }
                image => {
                    core.show(image, body.scene, body.label, "livestage", body.fade, body.offset, body.looped);
                    respond(req, 200, json!({ "ok": true }))
                }
            }
        }
        _ => respond(req, 404, json!({ "ok": false, "error": "No such route" })),
    }
}
