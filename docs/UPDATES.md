# Desktop auto-update

The Windows build updates itself from GitHub Releases. The flow is:

1. On launch (and when **Settings → Updates → Check for updates** is pressed), the app fetches
   `latest.json` from the newest release.
2. If its version is newer, Settings offers **Install and restart**.
3. Tauri downloads the NSIS installer, verifies its minisign signature against the public key in
   `tauri.conf.json`, runs it in passive mode, and relaunches the app.

Android is not covered by the updater; ship a new APK or use a store channel. Both plugins are
desktop-only dependencies in `Cargo.toml` and their permissions live in
`capabilities/desktop.json`, which is limited to Windows, macOS and Linux, so Android builds
neither compile the updater nor expose it to the frontend.

## Signing key

The private key lives outside the repository:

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

To rotate the key, generate a new pair with
`npx tauri signer generate -w <path>`, replace `pubkey`, and publish one release that users
install manually.

## Build

```powershell
powershell -File scripts/build-windows.ps1
```

The script loads the key and password, builds NSIS + MSI with updater artifacts, copies them to
`dist/windows/`, writes `latest.json` for the NSIS installer and produces `SHA256SUMS.txt`.

Do not run `npx tauri build` directly for a release build: `createUpdaterArtifacts` requires
`TAURI_SIGNING_PRIVATE_KEY`, so the plain command fails once the key is not in the environment.
`npm run tauri dev` is unaffected.

## Publish

1. Bump the version in `app/src-tauri/tauri.conf.json` (and `Cargo.toml`/`package.json` for
   consistency).
2. Run the build script.
3. Create a GitHub release tagged `v<version>` and upload from `dist/windows/`:
   - `Woodpecker Trainer_<version>_x64-setup.exe`
   - `Woodpecker Trainer_<version>_x64-setup.exe.sig`
   - `Woodpecker Trainer_<version>_x64_en-US.msi`
   - `latest.json`
4. Publish the release (not a draft). Installed copies update from the *latest* release, so
   `latest.json` must always describe the newest version.

If the release is private, the update endpoint needs authentication that the app does not have;
keep releases public.

## Troubleshooting

- **"No update feed yet"** — no published release or no `latest.json` asset at the expected URL.
- **"The update signature could not be verified"** — the `.sig` belongs to a different key, or
  the installer was replaced after signing.
- **Nothing happens on install** — the installed build was signed with a different updater key
  than the release; reinstall once manually.
- Updater artifacts are only produced when `bundle.createUpdaterArtifacts` is `true` (already set
  in `tauri.conf.json`).
