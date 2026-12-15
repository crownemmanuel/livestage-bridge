//! LiveStage Bridge: one picture full screen on the projector behind the set, chosen by LiveStage over the
//! network (shared/bridgeProtocol.ts, found through StageNet) or by hand in this window.

mod core;
mod http;
mod output;
mod stagenet;
mod store;
mod updater;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::{Manager, RunEvent, State, WindowEvent};

use crate::core::{Contact, Core, OutputStatus, Showing};
use crate::output::MonitorInfo;
use crate::store::{copy_default_images, now_ms, read_defaults, Disk, Library, Scene, Settings};

type CoreState<'a> = State<'a, Arc<Core>>;

#[derive(Default)]
struct NetStatus(Mutex<Option<String>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct UiState {
    version: String,
    host: String,
    addrs: Vec<String>,
    data_dir: String,
    settings: Settings,
    library: Library,
    showing: Showing,
    /** sha256 → file path, for every image held (the UI shows them through the asset protocol). */
    images: HashMap<String, String>,
    monitors: Vec<MonitorInfo>,
    output: OutputStatus,
    /** The LiveStage that talked to us lately (none when not heard for 15 s). */
    livestage: Option<Contact>,
    http_error: Option<String>,
    stagenet_error: Option<String>,
    has_defaults: bool,
    now: f64,
}

#[tauri::command]
fn get_state(core: CoreState<'_>, net: State<'_, NetStatus>) -> UiState {
    let images = core.disk.image_list().into_iter().filter_map(|sha| core.disk.image_path(&sha).map(|p| (sha, p.to_string_lossy().to_string()))).collect();
    UiState {
        version: core.app.package_info().version.to_string(),
        host: core.host.clone(),
        addrs: stagenet::addresses(),
        data_dir: core.disk.dir.to_string_lossy().to_string(),
        settings: core.settings.lock().unwrap().clone(),
        library: core.library.lock().unwrap().clone(),
        showing: core.showing.lock().unwrap().clone(),
        images,
        monitors: output::monitors(&core.app),
        output: core.output.lock().unwrap().clone(),
        livestage: core.contact_fresh(),
        http_error: core.http_error.lock().unwrap().clone(),
        stagenet_error: net.0.lock().unwrap().clone(),
        has_defaults: core.defaults.as_ref().and_then(|d| read_defaults(d)).is_some(),
        now: now_ms(),
    }
}

#[tauri::command]
fn show_scene(core: CoreState<'_>, id: String) -> Result<(), String> {
    let (image, label) = core.image_label(&id).ok_or("No such scene")?;
    let fade = core.settings.lock().unwrap().fade;
    // Picked by hand, a video loops from the top (LiveStage sends its own start and loop).
    core.show(image, Some(id), label, "manual", fade, 0.0, true);
    Ok(())
}

#[tauri::command]
fn show_black(core: CoreState<'_>) {
    let fade = core.settings.lock().unwrap().fade;
    core.show(None, None, "Black".into(), "manual", fade, 0.0, false);
}

/** Percent-decoding for the names the UI sends in headers (encodeURIComponent). */
fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn raw_body<'a>(request: &'a tauri::ipc::Request<'_>) -> Result<&'a [u8], String> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(b) => Ok(b),
        _ => Err("Expected the image's bytes".into()),
    }
}

fn header(request: &tauri::ipc::Request<'_>, name: &str) -> Option<String> {
    request.headers().get(name).and_then(|v| v.to_str().ok()).map(decode)
}

/** A scene added here: a name and a picture (the request body is the image file). */
#[tauri::command]
fn add_scene(core: CoreState<'_>, request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let bytes = raw_body(&request)?;
    let name = header(&request, "x-name").map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).unwrap_or_else(|| "New scene".into());
    let sha = core.disk.store_image(bytes, header(&request, "x-mime").as_deref())?;
    let id = format!("local_{:012x}", rand::random::<u64>() & 0xffff_ffff_ffff);
    {
        let mut lib = core.library.lock().unwrap();
        lib.scenes.push(Scene { id: id.clone(), code: String::new(), name, group: Some("Added on the bridge".into()), image: Some(sha), source: "local".into() });
        core.disk.save_library(&lib)?;
    }
    core.changed();
    Ok(id)
}

fn edit_local(core: &Core, id: &str, f: impl FnOnce(&mut Scene)) -> Result<(), String> {
    let mut lib = core.library.lock().unwrap();
    let s = lib.scenes.iter_mut().find(|s| s.id == id).ok_or("No such scene")?;
    if s.source != "local" {
        return Err("Scenes from LiveStage are changed in LiveStage (scene settings → Bridge image).".into());
    }
    f(s);
    core.disk.save_library(&lib)
}

#[tauri::command]
fn set_scene_image(core: CoreState<'_>, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let bytes = raw_body(&request)?;
    let id = header(&request, "x-id").ok_or("Which scene?")?;
    let sha = core.disk.store_image(bytes, header(&request, "x-mime").as_deref())?;
    edit_local(&core, &id, |s| s.image = Some(sha))?;
    core.changed();
    Ok(())
}

#[tauri::command]
fn rename_scene(core: CoreState<'_>, id: String, name: String) -> Result<(), String> {
    let name = name.trim().to_string();
    if name.is_empty() {
        return Err("A scene needs a name".into());
    }
    edit_local(&core, &id, |s| s.name = name)?;
    core.changed();
    Ok(())
}

#[tauri::command]
fn delete_scene(core: CoreState<'_>, id: String) -> Result<(), String> {
    {
        let mut lib = core.library.lock().unwrap();
        let s = lib.scenes.iter().find(|s| s.id == id).ok_or("No such scene")?;
        if s.source != "local" {
            return Err("Scenes from LiveStage come back with every push: remove them in LiveStage.".into());
        }
        lib.scenes.retain(|s| s.id != id);
        core.disk.save_library(&lib)?;
    }
    core.changed();
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SettingsPatch {
    name: Option<String>,
    port: Option<u16>,
    /** "" = none (the output stays closed). */
    monitor: Option<String>,
    output_enabled: Option<bool>,
    follow: Option<bool>,
    fade: Option<f64>,
}

#[tauri::command]
async fn set_settings(core: CoreState<'_>, http_state: State<'_, http::Http>, patch: SettingsPatch) -> Result<(), String> {
    let core = core.inner().clone();
    let (port_changed, screen_changed) = {
        let mut s = core.settings.lock().unwrap();
        let before = s.clone();
        if let Some(n) = patch.name {
            if !n.trim().is_empty() {
                s.name = n.trim().chars().take(60).collect();
            }
        }
        if let Some(p) = patch.port {
            if p >= 1024 {
                s.port = p;
            } else {
                return Err("Use a port from 1024 to 65535".into());
            }
        }
        if let Some(m) = patch.monitor {
            s.monitor = if m.is_empty() { None } else { Some(m) };
        }
        if let Some(v) = patch.output_enabled {
            s.output_enabled = v;
        }
        if let Some(v) = patch.follow {
            s.follow = v;
        }
        if let Some(v) = patch.fade {
            if v.is_finite() {
                s.fade = v.clamp(0.0, 30.0);
            }
        }
        core.disk.save_settings(&s)?;
        (before.port != s.port, before.monitor != s.monitor || before.output_enabled != s.output_enabled)
    };
    if port_changed {
        http::start(core.clone(), &http_state);
    }
    if screen_changed {
        core.output.lock().unwrap().closed_by_user = false;
        output::sync(&core);
    }
    core.changed();
    Ok(())
}

#[tauri::command]
async fn open_output(core: CoreState<'_>) -> Result<(), String> {
    let core = core.inner().clone();
    core.output.lock().unwrap().closed_by_user = false;
    {
        let mut s = core.settings.lock().unwrap();
        if !s.output_enabled {
            s.output_enabled = true;
            core.disk.save_settings(&s)?;
        }
    }
    output::sync(&core);
    core.changed();
    Ok(())
}

#[tauri::command]
async fn close_output(core: CoreState<'_>) -> Result<(), String> {
    let core = core.inner().clone();
    core.output.lock().unwrap().closed_by_user = true;
    output::sync(&core);
    core.changed();
    Ok(())
}

/** Put the default pack's scenes back (scenes added on the bridge stay) and copy any of its images not held. */
#[tauri::command]
fn restore_defaults(core: CoreState<'_>) -> Result<usize, String> {
    let dir = core.defaults.clone().ok_or("This copy of the app has no default scenes.")?;
    let def = read_defaults(&dir).ok_or("This copy of the app has no default scenes.")?;
    copy_default_images(&core.disk, &dir, &def);
    let n = def.scenes.len();
    {
        let mut lib = core.library.lock().unwrap();
        let locals: Vec<Scene> = lib.scenes.iter().filter(|s| s.source == "local").cloned().collect();
        let mut scenes: Vec<Scene> = def.scenes.into_iter().filter(|s| s.source != "local").map(|mut s| {
            s.source = "livestage".into();
            s
        }).collect();
        scenes.extend(locals);
        lib.scenes = scenes;
        lib.show = def.show;
        lib.synced_at = def.synced_at;
        core.disk.save_library(&lib)?;
    }
    core.changed();
    Ok(n)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updater::Updates::default())
        .manage(http::Http::default())
        .manage(NetStatus::default())
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let disk = Disk::new(dir);
            let host = stagenet::computer_name();
            let settings = disk.load_settings(&host);
            let defaults = app.path().resource_dir().ok().map(|r| r.join("defaults")).filter(|p| p.is_dir());
            if !disk.has_library() {
                let lib = match defaults.as_ref().and_then(|d| read_defaults(d).map(|l| (d, l))) {
                    Some((d, l)) => {
                        copy_default_images(&disk, d, &l);
                        l
                    }
                    None => Library::default(),
                };
                let _ = disk.save_library(&lib);
            }
            let library = disk.load_library();
            let core = Arc::new(Core {
                app: app.handle().clone(),
                disk,
                defaults,
                host,
                settings: Mutex::new(settings),
                library: Mutex::new(library),
                showing: Mutex::new(Showing { image: None, video: None, scene: None, label: "Black".into(), from: "start".into(), at: now_ms() }),
                contact: Mutex::new(None),
                peers: Mutex::new(HashMap::new()),
                output: Mutex::new(OutputStatus::default()),
                http_error: Mutex::new(None),
            });
            app.manage(core.clone());
            http::start(core.clone(), &app.state::<http::Http>());
            *app.state::<NetStatus>().0.lock().unwrap() = stagenet::start(core.clone());
            output::watch(core);
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the operator window quits the app (the projector window would otherwise keep it running unseen).
            if window.label() == "main" && matches!(event, WindowEvent::CloseRequested { .. }) {
                window.app_handle().exit(0);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            show_scene,
            show_black,
            add_scene,
            set_scene_image,
            rename_scene,
            delete_scene,
            set_settings,
            open_output,
            close_output,
            restore_defaults,
            updater::update_check,
            updater::update_progress,
            updater::update_install,
        ])
        .build(tauri::generate_context!())
        .expect("error while building LiveStage Bridge")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                if let Some(core) = app.try_state::<Arc<Core>>() {
                    stagenet::bye(&core);
                }
            }
        });
}
