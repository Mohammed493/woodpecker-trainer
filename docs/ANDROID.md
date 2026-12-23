# Android build and signing

The Android app uses the same Svelte UI and Rust core as the desktop build. Only
`aarch64` (64-bit ARM) is built for v1; that covers essentially every phone from the last
several years and keeps the APK around 23 MB in debug and smaller in release.

## Toolchain

- Temurin JDK 21
- Android SDK: platform 37, build-tools 37, platform-tools
- NDK 27.2
- Rust targets: `aarch64-linux-android` (`rustup target add aarch64-linux-android`)
- A generated project: `cd app && npx tauri android init` (once; `gen/` is gitignored)

`scripts/build-android.ps1` finds the JDK, SDK and NDK itself, sets the environment and
strips Rust debug symbols so test APKs stay small.

## Build

```powershell
# Debug, arm64
powershell -File scripts/build-android.ps1

# Release, zipaligned and signed, written to dist/android/
powershell -File scripts/build-android.ps1 -Release
```

`tauri android build` builds release by default; `--debug` selects the debug APK.

## Signing

The release APK is signed with the key at:

```
%USERPROFILE%\.woodpecker\woodpecker-release.keystore
```

Its password is in `%USERPROFILE%\.woodpecker\release-secret.txt`, or set
`$env:WOODPECKER_KEYSTORE_PASS`. Alias: `woodpecker`.

> **Back up both files.** Android refuses to install an update signed with a different key,
> and a lost keystore means every installed copy must be uninstalled before installing a
> new build. Keep a copy of the keystore and password in a password manager.

Both files live outside the repository and are never committed. Share the signed APK, not
the keystore, if you hand builds to other people.

## Install

```powershell
adb install -r dist/android/woodpecker-trainer-<version>-aarch64-release.apk
```

Or copy the APK to the phone and open it (allow "install unknown apps" for the file
manager).

## Google sign-in and sync

Android uses the same Google/Supabase account and sync code as desktop, but returns from the
system browser through a custom-scheme deep link instead of the desktop's loopback listener.

- Redirect URL: `woodpecker://auth-callback`
- Declared in `app/src-tauri/tauri.conf.json` under `plugins.deep-link.mobile`; the
  `tauri-plugin-deep-link` build script writes the `VIEW` / `BROWSABLE` intent filter into
  `gen/android/app/src/main/AndroidManifest.xml` on each Android build. The generated manifest
  is gitignored, so rebuilding after `tauri android init` restores the filter automatically.
- The app's WebView keeps the PKCE verifier in local storage, and the callback is exchanged
  in the app. Warm returns arrive through `onNewIntent`; if Android killed the app while the
  browser was open, the cold-start callback is read with `getCurrent()`.
- The mobile capability includes `deep-link:default`; `opener:default` (from
  `capabilities/default.json`) opens the system browser.
- The Supabase project accepts both `woodpecker://auth-callback` and the desktop loopback
  redirect; if you restrict redirect URLs in the dashboard, add this one.
- `app/.env.local` must be present when building, because the Supabase URL and anon key are
  compiled in. No app version bump is required to build a local APK, but a new GitHub release
  (with a new `versionCode`) is needed for installed phones to receive it in-app.

See [`docs/AUTH.md`](AUTH.md) for the full sign-in and sync documentation.

## In-app updates

The first install is manual. After that, **Settings → Updates → Check for updates** reads the
newest GitHub release (the repository must be public), downloads the release APK and opens the
system installer. The user confirms once; Android replaces the app because it is signed with the
same key. See `docs/UPDATES.md`.

Android never installs silently, so the system dialog always appears. The app asks for the
one-time **Install unknown apps** permission the first time it launches the installer.
