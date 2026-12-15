// What the Rust side tells the windows, and the commands they call (src-tauri/src/lib.rs).

import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface Settings {
  id: string;
  name: string;
  port: number;
  /** Projector screen name, or null = not chosen yet (the output stays closed). */
  monitor: string | null;
  outputEnabled: boolean;
  /** false = manual takeover: LiveStage's show commands are refused. */
  follow: boolean;
  fade: number;
}

export interface Scene {
  id: string;
  code: string;
  name: string;
  group: string | null;
  image: string | null;
  source: "livestage" | "local";
}

export interface Library {
  version: number;
  show: string | null;
  syncedAt: number | null;
  scenes: Scene[];
}

export interface Showing {
  image: string | null;
  /** The picture is a video: it started `offset` seconds in at `at`, and loops or holds its last frame. */
  video?: { offset: number; loop: boolean };
  scene: string | null;
  label: string;
  from: "livestage" | "manual" | "start";
  at: number;
}

export interface MonitorInfo {
  name: string;
  x: number;
  y: number;
  width: number;
  height: number;
  scale: number;
  primary: boolean;
}

export interface OutputStatus {
  open: boolean;
  monitor: string | null;
  warning: string | null;
  closedByUser: boolean;
}

export interface Contact {
  ip: string;
  name: string | null;
  show: string | null;
  at: number;
}

export interface UiState {
  version: string;
  host: string;
  addrs: string[];
  dataDir: string;
  settings: Settings;
  library: Library;
  showing: Showing;
  images: Record<string, string>;
  monitors: MonitorInfo[];
  output: OutputStatus;
  livestage: Contact | null;
  httpError: string | null;
  stagenetError: string | null;
  hasDefaults: boolean;
  now: number;
}

export interface ShowingEvent {
  showing: Showing;
  fade: number;
}

export interface UpdateInfo {
  current: string;
  version: string | null;
  notes: string | null;
  date: string | null;
  dev: boolean;
}

export const getState = () => invoke<UiState>("get_state");
export const showScene = (id: string) => invoke<void>("show_scene", { id });
export const showBlack = () => invoke<void>("show_black");
export const setSettings = (patch: Partial<Omit<Settings, "monitor" | "id">> & { monitor?: string }) => invoke<void>("set_settings", { patch });
export const openOutput = () => invoke<void>("open_output");
export const closeOutput = () => invoke<void>("close_output");
export const renameScene = (id: string, name: string) => invoke<void>("rename_scene", { id, name });
export const deleteScene = (id: string) => invoke<void>("delete_scene", { id });
export const restoreDefaults = () => invoke<number>("restore_defaults");
export const updateCheck = () => invoke<UpdateInfo>("update_check");
export const updateInstall = () => invoke<void>("update_install");
export const updateProgress = () => invoke<{ done: number; total: number }>("update_progress");

async function fileBytes(file: File): Promise<Uint8Array> {
  return new Uint8Array(await file.arrayBuffer());
}

/** A new scene on the bridge from a picture file. */
export async function addScene(name: string, file: File): Promise<string> {
  return invoke<string>("add_scene", await fileBytes(file), { headers: { "x-name": encodeURIComponent(name), "x-mime": file.type || "" } });
}

export async function setSceneImage(id: string, file: File): Promise<void> {
  return invoke<void>("set_scene_image", await fileBytes(file), { headers: { "x-id": encodeURIComponent(id), "x-mime": file.type || "" } });
}

export const onShowing = (fn: (e: ShowingEvent) => void): Promise<UnlistenFn> => listen<ShowingEvent>("bridge://showing", (e) => fn(e.payload));
export const onChanged = (fn: () => void): Promise<UnlistenFn> => listen("bridge://changed", () => fn());

/** The URL a window loads an image from (asset protocol). */
export function imageUrl(images: Record<string, string>, sha: string | null): string | null {
  if (!sha) return null;
  const p = images[sha];
  return p ? convertFileSrc(p) : null;
}

/** A video file (by the extension the bridge stored it under)? */
export function isVideo(images: Record<string, string>, sha: string | null): boolean {
  return !!sha && /\.(mp4|webm|mov)$/i.test(images[sha] ?? "");
}

export const sceneLabel = (s: Scene) => (s.code ? `${s.code} · ${s.name}` : s.name);
