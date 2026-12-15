// What the projector shows: stacked layers, the newest fading in over the one before (black = a black layer).
// A picture is decoded before its fade starts, so a fade never begins on a half-loaded image.
// The projector window and the ON AIR preview both use it, so they fade the same way.

import { useEffect, useRef, useState } from "react";

interface Layer {
  id: number;
  src: string | null;
  shown: boolean;
  fade: number;
}

let seq = 0;

export function Picture({ src, fade, version, className }: { src: string | null; fade: number; version: number; className?: string }) {
  const [layers, setLayers] = useState<Layer[]>([]);
  const top = useRef<string | null | undefined>(undefined);

  useEffect(() => {
    if (top.current === src) return;
    const before = top.current;
    top.current = src;
    let cancelled = false;
    let added = false;
    const id = ++seq;
    const f = Math.max(0, fade);
    void (async () => {
      if (src) {
        const im = new Image();
        im.src = src;
        // Wait until it can be drawn, but never longer than 2 s (a covered window may never decode it).
        await Promise.race([im.decode().catch(() => {}), new Promise((r) => window.setTimeout(r, 2000))]);
      }
      if (cancelled) return;
      added = true;
      setLayers((l) => [...l.slice(-3), { id, src, shown: f === 0, fade: f }]);
      // A timer, not requestAnimationFrame: a window that is covered gets no frames, and its picture must still change.
      if (f > 0) window.setTimeout(() => setLayers((l) => l.map((x) => (x.id === id ? { ...x, shown: true } : x))), 30);
      // Once it is fully up, the layers under it go.
      window.setTimeout(() => setLayers((l) => {
        const i = l.findIndex((x) => x.id === id);
        return i > 0 ? l.slice(i) : l;
      }), f * 1000 + 150);
    })();
    return () => {
      cancelled = true;
      // Replaced before it went up (a newer picture, or React running the effect twice): it never counted.
      if (!added) top.current = before;
    };
    // `version` makes a repeated show of the same picture count as new only if it differs from the top layer.
  }, [src, fade, version]);

  return (
    <div className={`picture ${className ?? ""}`}>
      {layers.map((l) => (
        <div key={l.id} className="picture-layer" style={{ opacity: l.shown ? 1 : 0, transition: `opacity ${l.fade}s linear` }}>
          {l.src && <img src={l.src} alt="" draggable={false} />}
        </div>
      ))}
    </div>
  );
}
