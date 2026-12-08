# Auto-update

Both Windows and Android update from GitHub Releases. The repository must be **public**: the
apps fetch the release without an account.

## Windows

1. On launch (and when **Settings → Updates → Check for updates** is pressed), the app fetches
   `latest.json` from the newest release.
2. If its version is newer, Settings offers **Install and restart**.
3. Tauri downloads the NSIS installer, verifies its minisign signature against the public key in
   `tauri.conf.json`, runs it in passive mode, and relaunches the app.

The updater and process plugins are desktop-only dependencies in `Cargo.toml`; their permissions
live in `capabilities/desktop.json`, limited to Windows, macOS and Linux.

## Android

Android cannot use `tauri-plugin-updater` and Android never installs an app silently. The app
does everything up to the system prompt:

1. On launch (and from **Settings → Updates**), it reads the newest release from the public
   GitHub API and compares `tag_name` with the installed version.
2. It picks the release asset whose name ends in `.apk` (preferring `universal`, `aarch64` or
   `arm64`).
3. **Download and install** downloads the APK into the app cache with `tauri-plugin-upload`.
4. The first time, Android sends the user to **Install unknown apps** for Woodpecker Trainer.
5. `tauri-plugin-android-installer` shares the file through a FileProvider and opens the system
   package installer. The user confirms; Android replaces the app because the APK is signed with
   the same release key.

The mobile plugins are target-specific dependencies (Android/iOS only) and their permissions live
in `capabilities/mobile.json`. The APK check uses `https://api.github.com`, allowed in the CSP.

Silent install is impossible by design. Declaring `REQUEST_INSTALL_PACKAGES` also makes the app
ineligible for some store policies; this flow targets sideloaded or self-hosted builds.

## Signing keys

The desktop updater key lives outside the repository:

```
%USERPROFILE%\.woodpecker\updater.key
%USERPROFILE%\.woodpecker\updater-secret.txt
```

> **Back both up.** A lost key or password means future releases cannot update installed copies;
> every user would have to install manually.

The matching public key is committed in `app/src-tauri/tauri.conf.json` under
`plugins.updater.pubkey`. The endpoint is:

```
https://github.com/Mohammed493/woodpecker-trainer/releases/latest/download/latest.json
```

Android uses the release APK signing key instead
(`%USERPROFILE%\.woodpecker\woodpecker-release.keystore`). Android refuses an update signed by a
different key, so back that keystore up too. See `docs/ANDROID.md`.

## Build

```powershell
powershell -File scripts/build-windows.ps1
powershell -File scripts/build-android.ps1 -Release
```

The Windows script loads the updater key and password, builds NSIS + MSI with updater artifacts,
copies them to `dist/windows/`, writes `latest.json` for the NSIS installer and produces
`SHA256SUMS.txt`.

The Android script builds and signs the APK into `dist/android/`. Bumping the version in
`tauri.conf.json` also raises the Android `versionCode`, so the new APK installs over the old one.

Do not run `npx tauri build` directly for a release build: `createUpdaterArtifacts` requires
`TAURI_SIGNING_PRIVATE_KEY`, so the plain command fails once the key is not in the environment.
`npm run tauri dev` is unaffected.

## Publish

1. Bump the version in `app/src-tauri/tauri.conf.json` (and `Cargo.toml`/`package.json` for
   consistency).
2. Run both build scripts.
3. Create a GitHub release tagged `v<version>` and upload:
   - from `dist/windows/`: the setup `.exe`, its `.sig`, the `.msi`, and `latest.json`
   - from `dist/android/`: `woodpecker-trainer-<version>-aarch64-release.apk`
4. Publish the release (not a draft, not a pre-release). Installed copies update from the
   *latest* release, so `latest.json` must always describe the newest version.

## Troubleshooting

- **"No update feed found"** — the repository is private, there is no published release, or the
  asset is missing. The apps cannot authenticate.
- **Windows: "Could not fetch a valid release JSON"** — `latest.json` was saved with a UTF-8 BOM
  (serde_json rejects it). `scripts/build-windows.ps1` writes it BOM-free; do not hand-edit it
  with `Set-Content -Encoding utf8` on Windows PowerShell.
- **`latest.json` describes the previous version** — the bundle folder keeps older installers.
  The script now only picks files matching the current version; check the `url` and the file name
  inside the signature comment before publishing.
- **"The latest release has no APK to install"** — attach the `.apk` to the release.
- **Windows: "The update signature could not be verified"** — the `.sig` belongs to a different
  key, or the installer was replaced after signing.
- **Android: installer opens but the install is blocked** — allow **Install unknown apps** for
  Woodpecker Trainer, then press **Download and install** again.
- **Android: "App not installed"** — the new APK was signed with a different key than the
  installed copy. Sign both with `woodpecker-release.keystore` or uninstall once.
- Updater artifacts are only produced when `bundle.createUpdaterArtifacts` is `true` (already set
  in `tauri.conf.json`).
