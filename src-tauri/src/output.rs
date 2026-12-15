//! The projector window: borderless, black, always on top, full screen on the chosen screen.
//!
//! It opens only on a screen the operator chose in Settings (never a guess: on a show computer the second
//! screen may be the LED wall's feed). When that screen is not connected it stays closed and the UI says why. Screens are checked every 3 s, so
//! plugging the projector in brings the picture up, and unplugging it closes the window.
//! Window work happens off the main thread (from the watcher thread or async commands).

use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};

use crate::core::Core;

pub const OUTPUT: &str = "output";

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub scale: f64,
    pub primary: bool,
}

/** Serialises output changes (watcher and commands). */
static LOCK: Mutex<()> = Mutex::new(());

fn info(m: &Monitor, primary: &Option<Monitor>) -> MonitorInfo {
    let p = m.position();
    let s = m.size();
    let is_primary = primary.as_ref().map(|pm| pm.position() == p && pm.size() == s && pm.name() == m.name()).unwrap_or(false);
    MonitorInfo { name: m.name().cloned().unwrap_or_else(|| format!("Screen at {},{}", p.x, p.y)), x: p.x, y: p.y, width: s.width, height: s.height, scale: m.scale_factor(), primary: is_primary }
}

pub fn monitors(app: &AppHandle) -> Vec<MonitorInfo> {
    let primary = app.primary_monitor().ok().flatten();
    let mut list: Vec<MonitorInfo> = app.available_monitors().map(|v| v.iter().map(|m| info(m, &primary)).collect()).unwrap_or_default();
    // Some systems report no primary: the screen at 0,0 is the main one.
    if !list.iter().any(|m| m.primary) {
        if let Some(m) = list.iter_mut().find(|m| m.x == 0 && m.y == 0) {
            m.primary = true;
        }
    }
    list
}

/** The screen the output should be on, or why there is none. */
fn target(core: &Core, list: &[MonitorInfo]) -> Result<MonitorInfo, String> {
    let chosen = core.settings.lock().unwrap().monitor.clone();
    match chosen {
        Some(name) => list.iter().find(|m| m.name == name).cloned().ok_or_else(|| format!("Projector screen not connected ({name})")),
        // Never guess: on a show computer the second screen may be the LED wall's feed.
        None => Err("Choose the projector screen in Settings".to_string()),
    }
}

/** Bring the output window in line with the settings and the screens connected now. */
pub fn sync(core: &Arc<Core>) {
    let _guard = LOCK.lock().unwrap();
    let app = &core.app;
    let list = monitors(app);
    let enabled = core.settings.lock().unwrap().output_enabled;
    let closed_by_user = core.output.lock().unwrap().closed_by_user;
    let existing = app.get_webview_window(OUTPUT);
    let want = if !enabled {
        Err("Output switched off".to_string())
    } else if closed_by_user {
        Err("Output closed".to_string())
    } else {
        target(core, &list)
    };
    let before = core.output.lock().unwrap().clone();
    match want {
        Err(warning) => {
            if let Some(w) = existing {
                let _ = w.destroy();
            }
            let mut out = core.output.lock().unwrap();
            out.open = false;
            out.monitor = target(core, &list).ok().map(|m| m.name);
            out.warning = Some(warning);
        }
        Ok(m) => {
            // Already up on that screen: leave it alone (moving a full-screen window is what makes it flicker).
            let on_it = existing.is_some() && before.open && before.monitor.as_deref() == Some(&m.name);
            if !on_it {
                if let Some(w) = existing {
                    let _ = w.destroy();
                    std::thread::sleep(Duration::from_millis(300));
                }
                match open_on(app, &m) {
                    Ok(()) => {
                        let mut out = core.output.lock().unwrap();
                        out.open = true;
                        out.monitor = Some(m.name.clone());
                        out.warning = None;
                    }
                    Err(e) => {
                        let mut out = core.output.lock().unwrap();
                        out.open = false;
                        out.monitor = Some(m.name.clone());
                        out.warning = Some(format!("Could not open the output: {e}"));
                    }
                }
            }
        }
    }
    let after = core.output.lock().unwrap().clone();
    if before.open != after.open || before.monitor != after.monitor || before.warning != after.warning {
        core.changed();
    }
}

fn open_on(app: &AppHandle, m: &MonitorInfo) -> Result<(), String> {
    let w = WebviewWindowBuilder::new(app, OUTPUT, WebviewUrl::App("index.html".into()))
        .title("LiveStage Bridge · Projector")
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .shadow(false)
        .background_color(tauri::window::Color(0, 0, 0, 255))
        .position(m.x as f64 / m.scale, m.y as f64 / m.scale)
        .inner_size(m.width as f64 / m.scale, m.height as f64 / m.scale)
        .build()
        .map_err(|e| e.to_string())?;
    let _ = w.set_position(PhysicalPosition::new(m.x, m.y));
    let _ = w.set_size(PhysicalSize::new(m.width, m.height));
    let _ = w.show();
    let _ = w.set_fullscreen(true);
    let _ = w.set_always_on_top(true);
    Ok(())
}

/** Check the screens every 3 s. */
pub fn watch(core: Arc<Core>) {
    std::thread::Builder::new()
        .name("output-watch".into())
        .spawn(move || {
            let mut last: Vec<MonitorInfo> = Vec::new();
            loop {
                sync(&core);
                let now = monitors(&core.app);
                if now != last {
                    last = now;
                    core.changed();
                }
                std::thread::sleep(Duration::from_secs(3));
            }
        })
        .ok();
}
