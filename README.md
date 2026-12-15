# LiveStage Bridge

LiveStage Bridge runs on the computer that drives a projector behind the set. It shows one picture full screen on the projector (for the Salvation show: the night sky behind the set), chosen by [LiveStage](https://github.com/crownemmanuel/livestage) over the network or by hand.

- **Scenes**: the bridge keeps a list of scenes, each with a 16:9 picture (a still or a video) or none (black). LiveStage pushes its show's scenes and pictures; scenes can also be added on the bridge.
- **Follows LiveStage**: every TAKE in LiveStage puts that scene's picture up (or fades to black for scenes without one, during transition videos and in a blackout). Cues can change it mid-scene.
- **Manual takeover**: switch *Follow LiveStage* off and the bridge ignores LiveStage until it is switched back on; pick scenes or BLACK by hand.
- **Updates itself** from this repository's GitHub releases (*Settings → Check for updates*).

## Set up on the projector computer

1. Install the latest release (macOS `.dmg` or Windows `-setup.exe`) from [Releases](https://github.com/crownemmanuel/livestage-bridge/releases).
2. Start it. The first time, macOS asks whether it may accept incoming network connections (choose **Allow**); Windows shows a Defender Firewall prompt (tick **Private networks**, and Public if the show network is marked public, then **Allow**).
3. Open **Settings → Projector screen** and choose the projector. The picture goes full screen there, on top of everything; the operator window stays on the main screen. Nothing is put on any screen until one is chosen (on a show computer the second screen could be the LED wall's feed). Press **Esc** on the projector to close it; **Open output** brings it back. If the projector is unplugged, the output closes and comes back when it is plugged in again.

## How LiveStage finds it

- The bridge announces itself on **StageNet** (UDP broadcast on port **1449**, the same discovery StageMics, StageLight and LiveStage use: [shared/stagenet.ts](shared/stagenet.ts)). In LiveStage, *Settings → LiveStage Bridge* lists every bridge on the network: press **Use**.
- On another subnet, or a network that drops broadcasts, type the bridge's address in LiveStage. *Settings → This bridge on the network* on the bridge shows its addresses and port.
- LiveStage talks to the bridge over HTTP on TCP port **1465** ([shared/bridgeProtocol.ts](shared/bridgeProtocol.ts)): it sends pictures and videos once (named by their sha256, up to 1 GB each), pushes the scene list, and tells the bridge what to show with a fade.

## Scenes and pictures

- **Videos** (a sunrise, dusk turning to night) work like pictures. LiveStage starts them in step with its cues: from the top, or part-way in when it puts one up late, then once (holding the last frame) or looped. They always play muted. Use **H.264 MP4 at 1920×1080** (MOV and WebM also play); no audio track is needed. A video picked by hand on the bridge loops from the top.
- Scenes from LiveStage carry a *LiveStage* tag; they are replaced on every push. Change them in LiveStage (scene settings → Bridge image).
- **+ Add scene** adds a scene of the bridge's own: a name and a picture (JPEG, PNG, WebP, or an MP4 / MOV / WebM video; 16:9 at the projector's size looks best). These stay when LiveStage pushes, and can be renamed, given another picture or deleted.
- The app ships with a default pack (`defaults/`: `library.json` and `images/<sha256>.jpg`), copied in on the first start. *Settings → Restore default scenes* puts it back.
- Everything lives in the app's data folder (*Settings → Data folder*): `settings.json`, `library.json`, `images/` (stills and videos).

## Develop

```bash
pnpm install
pnpm tauri dev        # UI on http://localhost:1437, bridge HTTP on 1465
pnpm typecheck
```

Releases: see [docs/RELEASES.md](docs/RELEASES.md).
