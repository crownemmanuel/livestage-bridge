// The operator window: what is on the projector, the scenes to pick from, and Settings.

import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  addScene,
  closeOutput,
  deleteScene,
  getState,
  imageUrl,
  isVideo,
  onChanged,
  onShowing,
  openOutput,
  renameScene,
  restoreDefaults,
  sceneLabel,
  setSceneImage,
  setSettings,
  showBlack,
  showScene,
  updateCheck,
  updateInstall,
  updateProgress,
  type Scene,
  type UiState,
  type UpdateInfo,
} from "./api";
import { Picture } from "./Picture";

type Page = "scenes" | "settings";

const ago = (ms: number) => {
  const s = Math.round(ms / 1000);
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.round(s / 60)} min ago`;
  if (s < 86400) return `${Math.round(s / 3600)} h ago`;
  return new Date(Date.now() - ms).toLocaleDateString();
};

export function App() {
  const [st, setSt] = useState<UiState | null>(null);
  const [page, setPage] = useState<Page>("scenes");
  const [fadeNow, setFadeNow] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);

  const load = useCallback(
    () =>
      getState()
        .then((x) => {
          setSt(x);
          setLoadError(null);
        })
        .catch((e) => setLoadError(String(e))),
    [],
  );
  useEffect(() => {
    void load();
    const t = setInterval(load, 2000);
    const un = [onChanged(() => void load()), onShowing((e) => {
      setFadeNow(e.fade);
      setSt((s) => (s ? { ...s, showing: e.showing } : s));
    })];
    // Quietly look for a newer version once at start.
    updateCheck().then((u) => u.version && setUpdate(u)).catch(() => {});
    return () => {
      clearInterval(t);
      un.forEach((p) => void p.then((f) => f()));
    };
  }, [load]);

  const act = (p: Promise<unknown>) => p.then(() => setError(null)).catch((e) => setError(String(e)));

  if (!st) return <div className="loading">Starting…</div>;
  const s = st.settings;
  const lsUp = !!st.livestage;
  const onAir = imageUrl(st.images, st.showing.image);

  return (
    <div className="app">
      <header className="topbar">
        <div className="onair">
          <Picture className="onair-pic" src={onAir} fade={fadeNow} version={st.showing.at} video={st.showing.video} />
          <span className="onair-tag">ON AIR</span>
        </div>
        <div className="now">
          <div className="now-label" title={st.showing.label}>{st.showing.image ? st.showing.label : "Black"}</div>
          <div className="now-sub">
            {st.showing.video ? `video${st.showing.video.loop ? ", looping" : ""} · ` : ""}
            {st.showing.from === "livestage" ? "from LiveStage" : st.showing.from === "manual" ? "picked here" : "at start"} · {new Date(st.showing.at).toLocaleTimeString([], { hour12: false })}
          </div>
        </div>
        <button className="btn black-btn" onClick={() => act(showBlack())} title="Fade the projector to black">BLACK</button>
        <div className="status">
          <span className={`pill ${lsUp ? "ok" : ""}`} title={st.livestage ? `${st.livestage.ip}` : "LiveStage finds this bridge on the network, or by its address (Settings)"}>
            <i className="dot" />
            {lsUp ? `LiveStage · ${st.livestage!.name ?? st.livestage!.ip}${st.livestage!.show ? ` · ${st.livestage!.show}` : ""}` : "Waiting for LiveStage"}
          </span>
          <span className={`pill ${st.output.open ? "ok" : "warn"}`} title={st.output.warning ?? ""}>
            <i className="dot" />
            {st.output.open ? `Projector: ${st.output.monitor}` : (st.output.warning ?? "Output closed")}
          </span>
        </div>
        <label className={`follow ${s.follow ? "" : "takeover"}`} title="Off: LiveStage's cues are ignored until you switch it back on">
          <input type="checkbox" checked={s.follow} onChange={(e) => act(setSettings({ follow: e.target.checked }))} />
          <span>{s.follow ? "Follow LiveStage" : "MANUAL TAKEOVER"}</span>
        </label>
        <nav className="tabs">
          <button className={page === "scenes" ? "on" : ""} onClick={() => setPage("scenes")}>Scenes</button>
          <button className={page === "settings" ? "on" : ""} onClick={() => setPage("settings")}>
            Settings{update?.version && <span className="badge">Update</span>}
          </button>
        </nav>
      </header>
      {!s.follow && <div className="banner">MANUAL TAKEOVER: LiveStage's cues are ignored. Switch Follow LiveStage back on to hand the projector back.</div>}
      {(st.httpError || error || loadError) && <div className="banner error">{st.httpError ?? error ?? loadError}</div>}
      <main>{page === "scenes" ? <ScenesPage st={st} act={act} /> : <SettingsPage st={st} act={act} update={update} setUpdate={setUpdate} />}</main>
    </div>
  );
}

function ScenesPage({ st, act }: { st: UiState; act: (p: Promise<unknown>) => void }) {
  const [adding, setAdding] = useState(false);
  const groups = useMemo(() => {
    const out: { name: string | null; scenes: Scene[] }[] = [];
    for (const sc of st.library.scenes) {
      const last = out[out.length - 1];
      if (last && last.name === sc.group) last.scenes.push(sc);
      else out.push({ name: sc.group, scenes: [sc] });
    }
    return out;
  }, [st.library.scenes]);
  const lib = st.library;
  return (
    <div className="scenes">
      <div className="scenes-head">
        <div className="muted">
          {lib.show ? (
            <>
              Scenes from LiveStage: <b>{lib.show}</b>
              {lib.syncedAt && ` · updated ${ago(st.now - lib.syncedAt)}`}
            </>
          ) : (
            "No show pushed from LiveStage yet."
          )}{" "}
          · {lib.scenes.filter((x) => x.image).length} of {lib.scenes.length} with a picture · click a scene to put it on the projector
        </div>
        <button className="btn" onClick={() => setAdding(true)}>+ Add scene</button>
      </div>
      {adding && <AddScene onDone={() => setAdding(false)} act={act} />}
      {lib.scenes.length === 0 && <div className="empty">No scenes yet. Connect LiveStage (it pushes the show's scenes and pictures), or add one here.</div>}
      {groups.map((g, i) => (
        <section key={i} className="group">
          {g.name && <h3>{g.name}</h3>}
          <div className="grid">
            {g.scenes.map((sc) => (
              <SceneCard key={sc.id} sc={sc} st={st} act={act} />
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}

function SceneCard({ sc, st, act }: { sc: Scene; st: UiState; act: (p: Promise<unknown>) => void }) {
  const url = imageUrl(st.images, sc.image);
  const video = isVideo(st.images, sc.image);
  const live = st.showing.scene === sc.id;
  const file = useRef<HTMLInputElement>(null);
  return (
    <div className={`card ${live ? "live" : ""}`}>
      <button className="thumb" onClick={() => act(showScene(sc.id))} title={sc.image ? (video ? "Put on the projector (a video picked here loops from the top)" : "Put on the projector") : "This scene has no picture: the projector goes black"}>
        {url && video ? (
          <video src={`${url}#t=0.1`} muted playsInline preload="metadata" disablePictureInPicture />
        ) : url ? (
          <img src={url} alt="" loading="lazy" draggable={false} />
        ) : (
          <span className="black-tile">{sc.image ? "Picture missing" : "Black"}</span>
        )}
        {url && video && <span className="video-tag">VIDEO</span>}
        {live && <span className="live-tag">ON AIR</span>}
      </button>
      <div className="card-text">
        <div className="card-name" title={sceneLabel(sc)}>
          {sc.code && <span className="code">{sc.code}</span>}
          {sc.name}
        </div>
        {sc.source === "livestage" ? (
          <span className="tag">LiveStage</span>
        ) : (
          <span className="card-tools">
            <button className="link" onClick={() => {
              const n = prompt("Scene name", sc.name);
              if (n !== null) act(renameScene(sc.id, n));
            }}>Rename</button>
            <button className="link" onClick={() => file.current?.click()}>Picture…</button>
            <button className="link danger" onClick={() => confirm(`Delete "${sc.name}"?`) && act(deleteScene(sc.id))}>Delete</button>
            <input ref={file} type="file" accept="image/jpeg,image/png,image/webp,video/mp4,video/webm,video/quicktime,.mp4,.mov,.webm" hidden onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) act(setSceneImage(sc.id, f));
              e.target.value = "";
            }} />
          </span>
        )}
      </div>
    </div>
  );
}

function AddScene({ onDone, act }: { onDone: () => void; act: (p: Promise<unknown>) => void }) {
  const [name, setName] = useState("");
  const [file, setFile] = useState<File | null>(null);
  const [busy, setBusy] = useState(false);
  return (
    <div className="add">
      <input className="input" placeholder="Scene name" value={name} autoFocus onChange={(e) => setName(e.target.value)} />
      <input type="file" accept="image/jpeg,image/png,image/webp,video/mp4,video/webm,video/quicktime,.mp4,.mov,.webm" onChange={(e) => setFile(e.target.files?.[0] ?? null)} />
      <button className="btn primary" disabled={!file || !name.trim() || busy} onClick={() => {
        setBusy(true);
        act(addScene(name.trim(), file!).then(onDone).finally(() => setBusy(false)));
      }}>{busy ? "Adding…" : "Add"}</button>
      <button className="btn ghost" onClick={onDone}>Cancel</button>
      <span className="muted small">A 16:9 picture or video the size of the projector (1920×1080) looks best. Videos: H.264 MP4, no sound needed (they always play muted).</span>
    </div>
  );
}

function Row({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="row">
      <div className="row-label">
        <div>{label}</div>
        {hint && <div className="muted small">{hint}</div>}
      </div>
      <div className="row-control">{children}</div>
    </div>
  );
}

function SettingsPage({ st, act, update, setUpdate }: { st: UiState; act: (p: Promise<unknown>) => void; update: UpdateInfo | null; setUpdate: (u: UpdateInfo | null) => void }) {
  const s = st.settings;
  const [checking, setChecking] = useState<string | null>(null);
  const [progress, setProgress] = useState<{ done: number; total: number } | null>(null);
  const auto = !s.monitor;
  const check = () => {
    setChecking("Checking…");
    updateCheck()
      .then((u) => {
        setUpdate(u.version ? u : null);
        setChecking(u.version ? null : `Up to date (${u.current}).`);
      })
      .catch((e) => setChecking(String(e)));
  };
  const install = () => {
    if (!update?.version) return;
    if (!confirm(`Install LiveStage Bridge ${update.version}? The app restarts and the projector goes black for a few seconds. Never during the show.`)) return;
    const t = setInterval(() => updateProgress().then(setProgress).catch(() => {}), 300);
    setChecking("Downloading…");
    updateInstall()
      .catch((e) => setChecking(String(e)))
      .finally(() => clearInterval(t));
  };
  return (
    <div className="settings">
      <h2>Projector</h2>
      <Row label="Projector screen" hint="The picture goes full screen here, on top of everything. Nothing opens until you choose a screen.">
        <div className="monitors">
          {auto && <div className="small warn-text">No screen chosen yet: the projector output stays closed until you pick its screen.</div>}
          {st.monitors.map((m) => (
            <label key={m.name} className={`mon ${s.monitor === m.name ? "on" : ""}`}>
              <input type="radio" checked={s.monitor === m.name} onChange={() => act(setSettings({ monitor: m.name }))} />
              <span>
                {m.name}
                <small>
                  {m.width}×{m.height}
                  {m.primary ? " · main screen" : ""}
                  {st.output.open && st.output.monitor === m.name ? " · projector is here" : ""}
                </small>
              </span>
            </label>
          ))}
          {s.monitor && !st.monitors.some((m) => m.name === s.monitor) && (
            <label className="mon on warn">
              <input type="radio" checked readOnly />
              <span>{s.monitor}<small>not connected</small></span>
            </label>
          )}
        </div>
      </Row>
      <Row label="Projector output" hint={st.output.open ? `Up on ${st.output.monitor}. Esc on the projector closes it.` : (st.output.warning ?? "")}>
        <label className="switch">
          <input type="checkbox" checked={s.outputEnabled} onChange={(e) => act(setSettings({ outputEnabled: e.target.checked }))} />
          <span>{s.outputEnabled ? "On at start" : "Off"}</span>
        </label>
        {st.output.open ? (
          <button className="btn" onClick={() => act(closeOutput())}>Close output now</button>
        ) : (
          <button className="btn" onClick={() => act(openOutput())}>Open output</button>
        )}
      </Row>
      <Row label="Fade for pictures picked here" hint="Seconds. LiveStage sends its own fade with each cue.">
        <input className="input num" type="number" min={0} max={30} step={0.5} defaultValue={s.fade} key={s.fade} onBlur={(e) => act(setSettings({ fade: Number(e.target.value) || 0 }))} />
      </Row>

      <h2>LiveStage</h2>
      <Row label="Follow LiveStage" hint="Off = manual takeover: LiveStage's cues for the projector are ignored until you switch it back on.">
        <label className="switch">
          <input type="checkbox" checked={s.follow} onChange={(e) => act(setSettings({ follow: e.target.checked }))} />
          <span>{s.follow ? "On" : "MANUAL TAKEOVER"}</span>
        </label>
      </Row>
      <Row label="This bridge on the network" hint="LiveStage finds it by itself on the same network (Settings → LiveStage Bridge). From another network, type one of these addresses there.">
        <div className="addrs">
          {st.addrs.length ? st.addrs.map((a) => <code key={a}>{a}:{s.port}</code>) : <span className="muted">No network</span>}
        </div>
        {st.stagenetError && <div className="small warn-text">{st.stagenetError}: LiveStage will not find it by itself; type the address.</div>}
      </Row>
      <Row label="Name" hint="What LiveStage lists it as.">
        <input className="input" defaultValue={s.name} key={s.name} onBlur={(e) => e.target.value.trim() && e.target.value.trim() !== s.name && act(setSettings({ name: e.target.value.trim() }))} />
      </Row>
      <Row label="Port" hint="TCP port LiveStage talks to (1465). Change it on both sides.">
        <input className="input num" type="number" min={1024} max={65535} defaultValue={s.port} key={s.port} onBlur={(e) => Number(e.target.value) !== s.port && act(setSettings({ port: Number(e.target.value) }))} />
      </Row>
      <Row label="LiveStage" hint={st.livestage ? `Last heard ${ago(st.now - st.livestage.at)} from ${st.livestage.ip}` : undefined}>
        <span className={`pill ${st.livestage ? "ok" : ""}`}>
          <i className="dot" />
          {st.livestage ? `Connected · ${st.livestage.name ?? st.livestage.ip}${st.livestage.show ? ` · ${st.livestage.show}` : ""}` : "Not connected"}
        </span>
      </Row>

      <h2>Scenes</h2>
      <Row label="Default scenes" hint="Put back the scenes and pictures this app came with. Scenes added here stay; LiveStage replaces them again on its next push.">
        <button className="btn" disabled={!st.hasDefaults} onClick={() => confirm("Put back the default scenes?") && act(restoreDefaults())}>Restore default scenes</button>
      </Row>
      <Row label="Data folder" hint="Scenes, pictures and settings of this computer.">
        <code className="path">{st.dataDir}</code>
      </Row>

      <h2>Updates</h2>
      <Row label={`LiveStage Bridge ${st.version}`} hint="Updates come from GitHub releases. Installing restarts the app: never during the show.">
        <button className="btn" onClick={check}>Check for updates</button>
        {update?.version && (
          <button className="btn primary" onClick={install} disabled={update.dev}>Install {update.version}</button>
        )}
        {update?.dev && <span className="small muted">Development build: update from git.</span>}
        {checking && <span className="small muted">{checking}{progress && progress.total ? ` ${Math.round((progress.done / progress.total) * 100)}%` : ""}</span>}
      </Row>
      {update?.notes && <pre className="notes">{update.notes}</pre>}
    </div>
  );
}
