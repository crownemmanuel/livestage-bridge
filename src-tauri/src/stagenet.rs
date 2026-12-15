//! StageNet (shared/stagenet.ts): the bridge announces itself so LiveStage finds it without an IP address.
//!
//! Two sockets, as in LiveStage: the beacon socket on 0.0.0.0:1449, shared with the other show apps on this
//! computer through SO_REUSEADDR / SO_REUSEPORT so every one of them hears the broadcasts, and the `ctl`
//! socket on a port of its own, which sends everything so answers come back to it. The bridge broadcasts
//! `here` every 2 s, answers `who` and `ping`, says `bye` when it quits, and notes the LiveStage apps it hears.

use serde_json::{json, Value};
use socket2::{Domain, Protocol, Socket, Type};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use crate::core::{Core, LiveStagePeer};
use crate::store::now_ms;

const MAGIC: &str = "StageNet/1\n";
const PORT: u16 = 1449;
const BEAT: Duration = Duration::from_millis(2000);

static CTL: OnceLock<UdpSocket> = OnceLock::new();

fn beacon_socket(port: u16) -> std::io::Result<UdpSocket> {
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    s.set_reuse_address(true)?;
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos", target_os = "cygwin"))))]
    s.set_reuse_port(true)?;
    s.set_broadcast(true)?;
    s.bind(&SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).into())?;
    Ok(s.into())
}

/** The computer's name as people know it ("Show Mac"), not its network host name where the system has one. */
pub fn computer_name() -> String {
    #[cfg(target_os = "macos")]
    {
        if let Ok(o) = std::process::Command::new("scutil").args(["--get", "ComputerName"]).output() {
            let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
            if o.status.success() && !s.is_empty() {
                return s;
            }
        }
    }
    #[cfg(windows)]
    {
        if let Ok(s) = std::env::var("COMPUTERNAME") {
            if !s.is_empty() {
                return s;
            }
        }
    }
    #[cfg(not(windows))]
    {
        if let Ok(o) = std::process::Command::new("hostname").output() {
            let s = String::from_utf8_lossy(&o.stdout).trim().trim_end_matches(".local").to_string();
            if !s.is_empty() {
                return s;
            }
        }
    }
    "Computer".to_string()
}

pub fn networks() -> Vec<(String, Ipv4Addr, Ipv4Addr)> {
    let mut out = Vec::new();
    if let Ok(list) = if_addrs::get_if_addrs() {
        for i in list {
            if let if_addrs::IfAddr::V4(v4) = &i.addr {
                if v4.ip.is_loopback() || v4.ip.is_unspecified() {
                    continue;
                }
                out.push((i.name.clone(), v4.ip, v4.netmask));
            }
        }
    }
    out
}

/** Show network first: private ranges, then the rest, then VPN (100.64/10) and self-assigned (169.254) last. */
fn rank(ip: &Ipv4Addr) -> u8 {
    let o = ip.octets();
    if o[0] == 192 && o[1] == 168 || o[0] == 10 || (o[0] == 172 && (16..=31).contains(&o[1])) {
        0
    } else if o[0] == 100 && (64..=127).contains(&o[1]) {
        3
    } else if o[0] == 169 && o[1] == 254 {
        4
    } else {
        1
    }
}

/** This computer's IPv4 addresses, show network first. */
pub fn addresses() -> Vec<String> {
    let mut ips: Vec<Ipv4Addr> = networks().into_iter().map(|(_, ip, _)| ip).collect();
    ips.sort_by_key(|ip| (rank(ip), *ip));
    ips.dedup();
    ips.into_iter().map(|i| i.to_string()).collect()
}

fn broadcast_of(ip: Ipv4Addr, mask: Ipv4Addr) -> Option<Ipv4Addr> {
    let m = u32::from(mask);
    if m >= 0xffff_fffe {
        return None;
    }
    Some(Ipv4Addr::from((u32::from(ip) & m) | !m))
}

fn here(core: &Core) -> Value {
    let s = core.settings.lock().unwrap().clone();
    let show = core.library.lock().unwrap().show.clone();
    let open = core.output.lock().unwrap().open;
    let ctl = CTL.get().and_then(|c| c.local_addr().ok()).map(|a| a.port()).unwrap_or(0);
    let links: Vec<Value> = core.contact.lock().unwrap().as_ref().map(|c| vec![json!({ "to": "livestage", "target": format!("{}:0", c.ip), "ok": now_ms() - c.at < crate::core::CONTACT_FRESH_MS })]).unwrap_or_default();
    let mut m = json!({
        "t": "here",
        "id": s.id,
        "app": "bridge",
        "name": s.name,
        "version": core.app.package_info().version.to_string(),
        "host": core.host,
        "addrs": addresses().into_iter().take(8).collect::<Vec<_>>(),
        "ctl": ctl,
        "ports": { "http": s.port },
        "protocols": { "stagenet": 1, "bridge": crate::http::BRIDGE_PROTOCOL },
        "show": show,
        "showMachine": open,
        "busy": null,
        "status": core.status_line().chars().take(120).collect::<String>(),
        "links": links,
    });
    if !s.follow {
        m["takeover"] = json!(true);
    }
    m
}

fn send(text: &str, to: SocketAddr) {
    if let Some(c) = CTL.get() {
        let _ = c.send_to(text.as_bytes(), to);
    }
}

fn broadcast(text: &str) {
    let mut targets: Vec<Ipv4Addr> = networks().into_iter().filter_map(|(_, ip, mask)| broadcast_of(ip, mask)).collect();
    targets.push(Ipv4Addr::BROADCAST);
    targets.sort();
    targets.dedup();
    for t in targets {
        send(text, SocketAddr::V4(SocketAddrV4::new(t, PORT)));
    }
}

fn encode(m: &Value) -> String {
    format!("{MAGIC}{m}")
}

fn on_message(core: &Core, text: &str, from: SocketAddr) {
    let Some(body) = text.strip_prefix(MAGIC) else { return };
    let Ok(m) = serde_json::from_str::<Value>(body) else { return };
    let id = m["id"].as_str().unwrap_or("");
    let me = core.settings.lock().unwrap().id.clone();
    if id.is_empty() || id == me {
        return;
    }
    match m["t"].as_str() {
        Some("who") => send(&encode(&here(core)), from),
        Some("ping") => {
            let n = m["n"].as_i64().unwrap_or(0);
            let pong = json!({ "t": "pong", "id": me, "n": n, "app": "bridge", "version": core.app.package_info().version.to_string() });
            send(&encode(&pong), from);
        }
        Some("here") if m["app"] == "livestage" => {
            let peer = LiveStagePeer { name: m["name"].as_str().unwrap_or("LiveStage").chars().take(80).collect(), show: m["show"].as_str().map(|s| s.chars().take(80).collect()), seen: now_ms() };
            let ip = from.ip().to_string();
            let mut peers = core.peers.lock().unwrap();
            peers.retain(|_, p| now_ms() - p.seen < 60_000.0);
            peers.insert(ip, peer);
        }
        _ => {}
    }
}

fn listen(core: Arc<Core>, socket: UdpSocket, name: &'static str) {
    std::thread::Builder::new()
        .name(format!("stagenet-{name}"))
        .spawn(move || {
            let mut buf = vec![0u8; 65536];
            loop {
                match socket.recv_from(&mut buf) {
                    Ok((n, from)) => {
                        if let Ok(text) = std::str::from_utf8(&buf[..n]) {
                            on_message(&core, text, from);
                        }
                    }
                    // A Windows UDP socket reports an ICMP "port unreachable" from an earlier send as an error on the next receive.
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        })
        .ok();
}

/** Open the sockets and start the beacon. Returns why the beacon port could not be opened, if it could not. */
pub fn start(core: Arc<Core>) -> Option<String> {
    let ctl = match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) {
        Ok(c) => c,
        Err(e) => return Some(format!("StageNet sending socket: {e}")),
    };
    let _ = ctl.set_broadcast(true);
    if let Ok(c) = ctl.try_clone() {
        listen(core.clone(), c, "ctl");
    }
    let _ = CTL.set(ctl);
    let error = match beacon_socket(PORT) {
        Ok(b) => {
            listen(core.clone(), b, "beacon");
            None
        }
        Err(e) => Some(format!("StageNet port {PORT}: {e}")),
    };
    std::thread::Builder::new()
        .name("stagenet-beat".into())
        .spawn(move || loop {
            broadcast(&encode(&here(&core)));
            std::thread::sleep(BEAT);
        })
        .ok();
    error
}

/** The bridge is closing: others forget it now instead of after 7 s. */
pub fn bye(core: &Core) {
    let id = core.settings.lock().unwrap().id.clone();
    broadcast(&encode(&json!({ "t": "bye", "id": id })));
}
