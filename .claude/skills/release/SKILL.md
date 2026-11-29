---
name: release
description: Release a new Exile Lens version - bump the version in Cargo.toml and tauri.conf.json, tag vX.Y.Z and push so the Release workflow builds the installer and portable zip; or build locally with scripts/build.ps1. Use when asked to release, publish, version or ship a build of Exile Lens.
---

# Release (exile-lens)

1. `main` is clean and pushed, CI is green
   (`gh run list -R vspsecond/exile-lens -L 5`), the frontends are bumped
   (skill `bump-frontends`).
2. Choose the version (SemVer): patch for fixes, minor for features or a new
   league, major for breaking config changes.
3. Set it in both `src-tauri/Cargo.toml` (`version = "X.Y.Z"`) and
   `src-tauri/tauri.conf.json` (`"version": "X.Y.Z"`); run `cargo check` in
   `src-tauri` so `Cargo.lock` follows.
4. Commit `Release X.Y.Z`, then `git tag vX.Y.Z` and
   `git push origin main vX.Y.Z`.
5. Watch: `gh run watch -R vspsecond/exile-lens` on the Release run. It fails
   if the tag and the version differ. Result: a GitHub release with
   `Exile Lens_X.Y.Z_x64-setup.exe` and `Exile Lens_X.Y.Z_x64-portable.zip`.

Local build instead (or to test first): `./scripts/build.ps1` writes the
installer and `portable\` to `..\exile-lens-build`.
