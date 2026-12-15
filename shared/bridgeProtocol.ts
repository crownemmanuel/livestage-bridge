// The LiveStage Bridge protocol: how LiveStage drives a LiveStage Bridge (the projector computer).
// This file is identical in LiveStage (shared/bridgeProtocol.ts) and LiveStage Bridge (shared/bridgeProtocol.ts):
// change it in both, and bump BRIDGE_PROTOCOL for a change an older app would misread.
//
// Finding each other: the bridge announces itself on StageNet (shared/stagenet.ts, app "bridge", UDP 1449) with
// ports.http = its HTTP port. A bridge on another subnet is reached by typing its address in LiveStage.
//
// Talking: plain HTTP/1.1 with JSON bodies on the bridge's port (BRIDGE_PORT unless changed in its settings).
// Every answer carries Access-Control-Allow-Origin: *. Nothing here waits on the bridge during the show:
// LiveStage sends and moves on.
//
//   GET  /bridge/hello                 → BridgeHello
//   GET  /bridge/images                → { images: string[] }        sha256 (hex) of every image the bridge holds
//   PUT  /bridge/images/<sha256>       body: the file's bytes   (Content-Type image/jpeg | image/png | image/webp, and from
//                                      protocol 2 video/mp4 | video/webm | video/quicktime: a picture can be a video)
//                                      → { ok: true } | 400 { ok: false, error } when the bytes do not hash to <sha256>
//   POST /bridge/scenes                body: BridgeScenesBody         the show's scenes and their pictures
//                                      → { ok: true } | 409 { ok: false, missing: string[] } (send those images first)
//   POST /bridge/show                  body: BridgeShowBody           put a picture (or black) on the projector now
//                                      → { ok: true } | 404 { ok: false, missing: true } (image not held: it goes black)
//                                        | 423 { ok: false, error: "Manual takeover" } (the bridge ignores LiveStage)
//
// Images are named by the sha256 of their file, so a picture is sent once and the show can be pushed again any
// time: only what the bridge does not hold travels.
//
// Videos (protocol 2): any "image" may be a video file (H.264 MP4 plays everywhere). The bridge plays it muted, from
// BridgeShowBody.offset seconds in, once (then holds its last frame) or looped (`loop`). LiveStage sends offset > 0
// when it puts a video up late (a reconnect, a reload), so the projector stays in step with the show. A bridge with
// protocol 1 holds no videos: LiveStage sends it none.
//
// No imports and only erasable TypeScript.

export const BRIDGE_PROTOCOL = 2;
/** The bridge's HTTP port. */
export const BRIDGE_PORT = 1465;
/** The largest image the bridge takes (bytes). */
export const BRIDGE_MAX_IMAGE_BYTES = 1024 * 1024 * 1024;

export interface BridgeShowing {
  /** sha256 of the picture on the projector, or null for black. */
  image: string | null;
  /** Protocol 2: the picture is a video, its start (seconds in) and whether it loops. */
  video?: { offset: number; loop: boolean };
  /** The bridge scene it belongs to (a LiveStage scene id, or a local scene's id), when known. */
  scene: string | null;
  /** What the operator reads ("3.1 · Eli's lane, night"). */
  label: string;
  /** Who put it up. */
  from: "livestage" | "manual" | "start";
  /** Wall-clock ms on the bridge when it was put up. */
  at: number;
}

export interface BridgeHello {
  app: "bridge";
  protocol: number;
  version: string;
  /** What the operator calls it ("Projector"). */
  name: string;
  /** The computer's name. */
  host: string;
  /**
   * false = manual takeover: the bridge's operator runs the picture by hand and every /bridge/show is refused
   * (423) until it is switched back.
   */
  follow: boolean;
  showing: BridgeShowing;
  /** The projector window is up, and on which screen. */
  output: { open: boolean; monitor: string | null };
  /** How many images it holds. */
  images: number;
  /** The show its scene list came from, and when (ms), or null when it was never pushed. */
  show: string | null;
  syncedAt: number | null;
}

export interface BridgeScene {
  /** LiveStage scene id. */
  id: string;
  /** Running-order code ("3", "2.1"). */
  code: string;
  name: string;
  /** Its group's name, when it is in one. */
  group: string | null;
  /** sha256 of its picture, or null: the projector stays black for this scene. */
  image: string | null;
}

export interface BridgeScenesBody {
  show: string;
  /** Which LiveStage sent it (computer name). */
  from: string;
  /** Every scene in running order. Replaces the scenes that came from LiveStage; scenes added on the bridge stay. */
  scenes: BridgeScene[];
}

export interface BridgeShowBody {
  /** sha256 of the picture, or null for black. */
  image: string | null;
  /** Seconds to fade (crossfade from what is up). 0 = cut. */
  fade: number;
  /** The LiveStage scene it is for, if any. */
  scene: string | null;
  label: string;
  /** Protocol 2, for a video: start this many seconds in (0 = the top). Ignored for a still. */
  offset?: number;
  /** Protocol 2, for a video: loop it (default false: play once, then hold the last frame). */
  loop?: boolean;
}

/** A sha256 in hex, as the bridge names images. */
export const isSha256 = (s: unknown): s is string => typeof s === "string" && /^[0-9a-f]{64}$/.test(s);
