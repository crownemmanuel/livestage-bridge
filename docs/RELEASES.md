# Releases

Installed copies check `https://github.com/crownemmanuel/livestage-bridge/releases/latest/download/latest.json` under *Settings → Check for updates*, and install only when the operator presses **Install** (the app restarts and the projector goes black for a few seconds: never during the show).

## Cut a release

```bash
pnpm release 0.2.0 --notes "What changed"   # sets the version, commits, tags v0.2.0 (pushes nothing)
git push origin HEAD v0.2.0                 # the tag starts .github/workflows/release.yml
```

The workflow builds macOS (Apple silicon, `.dmg`) and Windows x64 (NSIS `-setup.exe`), signs the update files, uploads them with `latest.json` to a draft release, checks that `latest.json` covers both platforms and publishes it. A tag with a suffix (`v0.2.0-beta.1`) is published as a pre-release, which installed apps do not offer.

The very first release (v0.1.0, the version already in the files) has nothing to bump: tag it by hand, `git tag -a v0.1.0 -m "LiveStage Bridge 0.1.0"`, then push the tag.

## Signing key

Update files are signed with the minisign key `~/.tauri/livestage-bridge.key` (password in `~/.tauri/livestage-bridge.key.password`); its public key is in `src-tauri/tauri.conf.json`. The repository needs two secrets:

- `TAURI_SIGNING_PRIVATE_KEY`: the contents of `~/.tauri/livestage-bridge.key`
- `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the contents of `~/.tauri/livestage-bridge.key.password`

Lose the key and installed copies can no longer update themselves (they must be reinstalled by hand with a new key's build).

## Not signed by Apple or Microsoft yet

- macOS: after dragging the app to Applications, run `xattr -cr "/Applications/LiveStage Bridge.app"` once.
- Windows: SmartScreen may say "Windows protected your PC": *More info → Run anyway*.

An unsigned local build: `pnpm build:installer`.
