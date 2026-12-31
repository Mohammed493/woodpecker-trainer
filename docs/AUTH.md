# Google sign-in and progress sync

Sign-in is optional. The trainer stays fully offline without an account; signing in with
Google adds a two-way sync of training progress between devices.

Only Google is enabled as a provider. Supabase is used for authentication and one private
snapshot row per account.

## What syncs

| Synced | Stays on the device |
|---|---|
| Puzzle progress (attempts, due dates, streaks) | Board coordinates, animation, sounds |
| Session history | Installed Lichess puzzle packs |
| Woodpecker cycle records | Journal / daily quest counters |
| Saved drill sets | App version, settings |
| Streak days | |
| Imported courses (positions, lines, comments) | |
| Unfinished and paused sessions (positions, cursor, attempts) | |

Courses are serialized into the same private `progress` row as the rest of the snapshot, so a
device that signs in gets the imported Woodpecker PGN, its chapters, exercise comments and
preamble, and the synced cycle records line up with their chapters again. Signing out does not
remove already-installed courses; they stay on the device like any other local course. Nothing
is uploaded unless you sign in, and row-level security keeps the row visible only to its
owner.

The active session and up to five paused sessions also travel in the row. Start or play part
of a Woodpecker pass on the desktop, let it sync, and the phone's **Home** shows **Continue**
or **Paused sessions**; resume it there and finish the cycle on the phone. Attempts already
recorded count toward the session total, and finishing on either device records the cycle and
propagates back. Active-session changes are last-write-wins by timestamp, so only continue a
session on one device at a time (the other device drops its stale copy on its next sync).
Paused sessions merge by id, and a small tombstone list stops a resumed, finished or
discarded paused session from reappearing from another device.

The client merges before writing:

- Project: for each position, the entry with the latest `lastSeen` wins.
- History: union, newest 60 kept.
- Cycles: union by `setKey + number`, newest completion wins.
- Saved sets: union by id, local wins a tie.
- Streak days: union.
- Courses: matched by title; the copy with the newer file timestamp wins, ties keep local.
  Installing a remote course preserves its timestamp so devices converge instead of
  re-uploading each other's files.
- Active session: the side with the newer `sessionUpdatedAt` wins (including a finish or
  discard, which clears it). Paused sessions: union by id minus torn-down ids, newest five
  kept.

This avoids double-counting attempts while keeping work from both devices. Sync runs on
sign-in, on launch, when the app returns to the foreground (window focus/visibility on desktop,
Android activity resume, throttled to once every few seconds), from **Settings → Account →
Sync now**, after a course import, a few seconds after session work changes (start, attempt,
advance, pause, finish, discard), and in the background after a session ends.

## Supabase setup

### 1. Create the project

Create a project at <https://supabase.com/dashboard>. Note the project URL, for example
`https://abcdefghijklmnop.supabase.co`.

### 2. Create the table

Open **SQL Editor** and run
[`supabase/migrations/20261206000000_progress.sql`](../supabase/migrations/20261206000000_progress.sql).
It creates `public.progress` with row-level security: each account can only read and write
its own row.

### 3. Enable Google

1. In **Google Cloud Console → APIs & Services → Credentials**, create an OAuth client ID of
   type **Web application**.
2. Add this authorized redirect URI (replace the project ref):
   `https://<project-ref>.supabase.co/auth/v1/callback`
3. In Supabase, open **Authentication → Providers → Google**, enable it, and paste the
   Google client ID and client secret.

### 4. Redirect URLs

Both apps use the system browser for Google and exchange the PKCE code in the app, but they
receive the return trip differently:

- **Desktop:** binds a free port on `127.0.0.1` and passes
  `http://127.0.0.1:<port>/callback` to Supabase, which accepts loopback redirects on any
  port (RFC 8252). The listener closes as soon as the browser returns, so it cannot collide
  with AnkiConnect or any other program that uses a fixed port such as 8765.
- **Android:** passes the custom scheme `woodpecker://auth-callback`. The app declares it in
  `app/src-tauri/tauri.conf.json` (`plugins.deep-link.mobile`), and the
  `tauri-plugin-deep-link` build script adds the matching `VIEW`/`BROWSABLE` intent filter to
  the generated Android manifest on every Android build. It is not an https App Link, so no
  `assetlinks.json` hosting is needed. If Android shows a chooser for the scheme, pick
  Woodpecker Trainer and choose "Always".

In the Supabase dashboard, open **Authentication → URL Configuration** and add **both** URLs
to **Redirect URLs**:

```text
http://127.0.0.1:*/callback
woodpecker://auth-callback
```

This is required for Android: Supabase checks the allow-list only after Google returns to the
Supabase callback. If `woodpecker://auth-callback` is missing, Supabase silently falls back to
the project's **Site URL** instead of showing an error. When the Site URL is still a desktop
loopback URL, the phone browser ends on `http://127.0.0.1:<port>/callback` and the app never
receives the sign-in. Add the URL above and retry; no APK rebuild is needed because the
redirect URL is sent by the installed app at sign-in time.

The **Site URL** itself can stay as-is for desktop, but setting it to a real https page (for
example your GitHub repository or Pages site) makes a misconfigured redirect easier to spot.

### 5. Configure the build

Copy the example file and fill in the project URL and the **anon public** key from
**Project Settings → API**:

```bash
cp app/.env.example app/.env.local
```

```dotenv
VITE_SUPABASE_URL=https://<project-ref>.supabase.co
VITE_SUPABASE_ANON_KEY=<anon public key>
```

`app/.env.local` is gitignored. Never put the `service_role` key or the database password in
the frontend: the anon key is designed to be public, and row-level security protects the
data. This app never needs the database password.

### 6. Rebuild

```bash
cd app
npx tauri build                                  # desktop
powershell -File ../scripts/build-android.ps1    # debug Android APK
powershell -File ../scripts/build-android.ps1 -Release   # signed release APK
```

The Supabase URL and anon key are compiled in at build time, so rebuild after changing
`app/.env.local`. Sign-in is enabled in the desktop app and the Android app. A plain browser
or PWA build has no Tauri shell, so the Account card there explains that sign-in is available
in the desktop and Android apps; training in the browser stays local. The Rust deep-link
plugin requires Rust 1.94 or newer.

If you regenerate the Android project with `npx tauri android init`, the intent filter is
recreated by the next Android build; there is no manual manifest edit to preserve.

## How sign-in works

**Desktop**

1. The app binds a free loopback port on `127.0.0.1` (for example `127.0.0.1:53187`).
2. Supabase returns a PKCE authorization URL; the app opens it in the system browser.
3. Google authenticates the user; Supabase redirects back to `127.0.0.1:<port>/callback?code=…`.
4. The Rust command returns the code to the app, which exchanges it for a session using the
   PKCE verifier kept in the app.
5. The session is persisted in the app's local storage and refreshed automatically.

**Android**

1. Supabase returns a PKCE authorization URL with redirect
   `woodpecker://auth-callback`; the app opens it with `@tauri-apps/plugin-opener` in the
   system browser (Chrome or the default browser).
2. Google authenticates the user; Supabase redirects back to
   `woodpecker://auth-callback?code=…`.
3. Android matches the app's `woodpecker` / `auth-callback` intent filter and delivers the URL
   to the running app (`onNewIntent`). `tauri-plugin-deep-link` forwards it to the web layer,
   which exchanges the code for a session using the PKCE verifier in local storage.
4. If Android killed the app while the browser was open, launching from the redirect reloads
   the app with the callback URL; the app still exchanges the code with the persisted
   verifier, so cold returns work too.
5. The session is persisted in the app's local storage and refreshed automatically. Sync then
   merges local and remote progress as on desktop.

The browser tab never receives the refresh token; only the app exchanges the one-time code.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `cannot open a loopback listener` | Desktop only, and very rare; restart the app. The app uses an OS-assigned port, so another program cannot be holding it. |
| `redirect_uri_mismatch` from Google | The Supabase callback URI is missing from the Google OAuth client, or the project ref is wrong. |
| Signed in on Android, progress synced, but Courses is empty | The desktop app must also be on 0.5.0 or newer at least once so it uploads the imported courses into the account row; then press **Sync now** on the phone. Older 0.4.0 clients did not include courses in the snapshot and overwrite the row without them. |
| Supabase says the redirect is not allowed | Include `http://127.0.0.1:*/callback` (desktop) and `woodpecker://auth-callback` (Android) in the redirect allow-list. |
| After Google on Android the browser lands on `127.0.0.1:<port>/callback` instead of returning to the app | `woodpecker://auth-callback` is not in **Authentication → URL Configuration → Redirect URLs**, so Supabase fell back to the Site URL. Add it, click Save, and retry sign-in; no rebuild is needed. |
| Android returns from the browser but the app stays signed out | Check that the project accepts `woodpecker://auth-callback`, that the Android APK was built after the deep-link plugin was added, and that no other app intercepts the `woodpecker` scheme. |
| Android shows a chooser when returning from Google | Pick Woodpecker Trainer and "Always"; an older build or another app may also claim the scheme. |
| `Google sign-in timed out` | The browser never returned to the app. Press Cancel and try again; on Android make sure Chrome is allowed to open apps from links. |
| Sign-in fails with an invalid flow state / PKCE error | Start sign-in again from Settings. The one-time code was already used or its verifier was cleared (for example by clearing app storage). |
| Button says the build is not configured | `app/.env.local` is missing, or the app was built before the values were added. Rebuild. |
| `Cannot reach Supabase` | Network/firewall issue; the app's CSP already allows `https://*.supabase.co`. |
