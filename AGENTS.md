# Agent notes

LiveStage Bridge: Tauri 2 (Rust) + React. It shows one picture full screen on a projector, driven by LiveStage. Read [README.md](README.md).

- **The protocol is shared with LiveStage**: `shared/bridgeProtocol.ts` (HTTP, port 1465) and `shared/stagenet.ts` (UDP 1449 discovery) are the same files in the LiveStage repository. Change them in both, and bump `BRIDGE_PROTOCOL` for a change an older app would misread. The Rust side implements them in `src-tauri/src/http.rs` and `src-tauri/src/stagenet.rs`.
- **Never cover a screen nobody chose.** The output window opens only on the screen picked in Settings: on a show computer the other screen can be the LED wall's feed. When testing on a computer that runs LiveStage, keep `outputEnabled` false or no screen chosen.
- Rust map: `store.rs` (settings, library, images by sha256, default pack), `core.rs` (shared state, what is showing), `http.rs`, `stagenet.rs`, `output.rs` (projector window, screen watcher), `updater.rs`, `lib.rs` (setup, UI commands).
- UI: `src/App.tsx` (operator window), `src/Output.tsx` (projector window, chosen by window label), `src/Picture.tsx` (the crossfade both use: stills, muted videos started at `offset` + time since `showing.at`, black).
- Uploads are streamed to disk while hashed (`Disk::store_stream`): videos up to 1 GB are never held in memory.
- Dev port 1437 (LiveStage uses 1430/1431 and 1440/1441 for test copies).
- Releases: docs/RELEASES.md. Ask before tagging or pushing.
- Commits carry no AI attribution lines.
