// What the projector shows: stacked layers, the newest fading in over the one before (black = a black layer).
// A layer is a still, a video or black. A still is decoded and a video loaded at the right second before its fade
// starts (never waiting longer than 2 s), so a fade never begins on a half-loaded picture.
// The projector window and the ON AIR preview both use it, so they fade the same way.
//
// Videos are always muted. One starts `offset` seconds in at `at` (ms, this computer's clock), so a command that
// arrives or loads late still lands where the show is; it plays once and holds its last frame, or loops.
// Layers that faded out are paused and their video released.

import { useEffect, useRef, useState } from "react";

export interface VideoStart {
  offset: number;
  loop: boolean;
}

interface Layer {
  id: number;
  src: string | null;
  shown: boolean;
  fade: number;
  video: HTMLVideoElement | null;
}

interface Top {
  src: string | null;
  video: (VideoStart & { at: number }) | null;
  el: HTMLVideoElement | null;
}

let seq = 0;
const MAX_WAIT_MS = 2000;

/** Wait for an element's event, at most `ms`. */
function waitFor(el: HTMLVideoElement, event: string, ms: number): Promise<void> {
  return new Promise((resolve) => {
    const done = () => {
      el.removeEventListener(event, done);
      el.removeEventListener("error", done);
      window.clearTimeout(t);
      resolve();
    };
    const t = window.setTimeout(done, ms);
    el.addEventListener(event, done);
    el.addEventListener("error", done);
  });
}

/** Where a video started at `at` with `offset` should be now (seconds), for a file `duration` long. */
function position(v: VideoStart & { at: number }, duration: number): number {
  const t = v.offset + Math.max(0, Date.now() - v.at) / 1000;
  if (!Number.isFinite(duration) || duration <= 0) return t;
  // Once through: hold a frame just before the end (the last frame stays up).
  return v.loop ? t % duration : Math.min(t, Math.max(0, duration - 0.04));
}

function release(el: HTMLVideoElement | null) {
  if (!el) return;
  el.pause();
  el.removeAttribute("src");
  el.load();
  el.remove();
}

async function prepareVideo(src: string, v: VideoStart & { at: number }): Promise<HTMLVideoElement> {
  const el = document.createElement("video");
  el.muted = true;
  el.defaultMuted = true;
  el.volume = 0;
  el.playsInline = true;
  el.preload = "auto";
  el.loop = v.loop;
  el.disablePictureInPicture = true;
  el.src = src;
  const start = Date.now();
  if (el.readyState < 1) await waitFor(el, "loadedmetadata", MAX_WAIT_MS);
  el.currentTime = position(v, el.duration);
  const left = Math.max(200, MAX_WAIT_MS - (Date.now() - start));
  if (el.readyState < 3) await waitFor(el, "canplay", left);
  // Loading took a moment: catch up before it shows.
  const now = position(v, el.duration);
  if (Math.abs(now - el.currentTime) > 0.25) el.currentTime = now;
  const ended = !v.loop && Number.isFinite(el.duration) && v.offset + (Date.now() - v.at) / 1000 >= el.duration - 0.04;
  if (!ended) void el.play().catch(() => {});
  return el;
}

/** Is this new start the one already up (same file, same loop, within half a second of where it is)? */
function sameAsTop(top: Top, src: string | null, video: (VideoStart & { at: number }) | null): boolean {
  if (top.src !== src) return false;
  if (!video || !top.video) return !video && !top.video;
  if (video.loop !== top.video.loop) return false;
  const d = top.el?.duration ?? NaN;
  const gap = Math.abs(position(top.video, d) - position(video, d));
  return gap < 0.5 || (video.loop && Number.isFinite(d) && d - gap < 0.5);
}

export function Picture({ src, fade, version, video, className }: { src: string | null; fade: number; version: number; video?: VideoStart | null; className?: string }) {
  const [layers, setLayers] = useState<Layer[]>([]);
  const top = useRef<Top | undefined>(undefined);
  const offset = video?.offset;
  const loop = video?.loop;

  useEffect(() => {
    const v = src && offset !== undefined && loop !== undefined ? { offset, loop, at: version } : null;
    if (top.current && sameAsTop(top.current, src, v)) return;
    const before = top.current;
    const mine: Top = { src, video: v, el: null };
    top.current = mine;
    let cancelled = false;
    let added = false;
    const id = ++seq;
    const f = Math.max(0, fade);
    void (async () => {
      let el: HTMLVideoElement | null = null;
      if (src && v) {
        el = await prepareVideo(src, v);
        mine.el = el;
      } else if (src) {
        const im = new Image();
        im.src = src;
        // Wait until it can be drawn, but never longer than 2 s (a covered window may never decode it).
        await Promise.race([im.decode().catch(() => {}), new Promise((r) => window.setTimeout(r, MAX_WAIT_MS))]);
      }
      if (cancelled) {
        release(el);
        return;
      }
      added = true;
      setLayers((l) => [...l.slice(-3), { id, src, shown: f === 0, fade: f, video: el }]);
      // A timer, not requestAnimationFrame: a window that is covered gets no frames, and its picture must still change.
      if (f > 0) window.setTimeout(() => setLayers((l) => l.map((x) => (x.id === id ? { ...x, shown: true } : x))), 30);
      // Once it is fully up, the layers under it go.
      window.setTimeout(
        () =>
          setLayers((l) => {
            const i = l.findIndex((x) => x.id === id);
            return i > 0 ? l.slice(i) : l;
          }),
        f * 1000 + 150,
      );
    })();
    return () => {
      cancelled = true;
      // Replaced before it went up (a newer picture, or React running the effect twice): it never counted.
      if (!added) top.current = before;
    };
  }, [src, fade, version, offset, loop]);

  // Videos of layers that are gone: stop and release them.
  const held = useRef(new Map<number, HTMLVideoElement>());
  useEffect(() => {
    const ids = new Set(layers.map((l) => l.id));
    for (const l of layers) if (l.video) held.current.set(l.id, l.video);
    for (const [id, el] of held.current) {
      if (!ids.has(id)) {
        release(el);
        held.current.delete(id);
      }
    }
  }, [layers]);
  useEffect(() => {
    const map = held.current;
    return () => map.forEach((el) => release(el));
  }, []);

  return (
    <div className={`picture ${className ?? ""}`}>
      {layers.map((l) => (
        <div key={l.id} className="picture-layer" style={{ opacity: l.shown ? 1 : 0, transition: `opacity ${l.fade}s linear` }}>
          {l.video ? <VideoSlot el={l.video} /> : l.src && <img src={l.src} alt="" draggable={false} />}
        </div>
      ))}
    </div>
  );
}

/** Puts an already-loaded video element into the layer (it keeps playing where it is). */
function VideoSlot({ el }: { el: HTMLVideoElement }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    el.className = "picture-video";
    ref.current?.appendChild(el);
  }, [el]);
  return <div ref={ref} className="picture-video-slot" />;
}
