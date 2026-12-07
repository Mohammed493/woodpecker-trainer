# Google sign-in and progress sync

Sign-in is optional. The trainer stays fully offline without an account; signing in with
Google adds a two-way sync of training progress between devices.

Only Google is enabled as a provider. Supabase is used for authentication and one private
snapshot row per account.

## What syncs

| Synced | Stays on the device |
|---|---|
| Puzzle progress (attempts, due dates, streaks) | Board coordinates, animation, sounds |
| Session history | Installed packs and courses |
| Woodpecker cycle records | Current unfinished session |
| Saved drill sets | App version |

The client merges before writing:

- Project: for each position, the entry with the latest `lastSeen` wins.
- History: union, newest 60 kept.
- Cycles: union by `setKey + number`, newest completion wins.
- Saved sets: union by id, local wins a tie.
- Streak days: union.

This avoids double-counting attempts while keeping work from both devices. Sync runs on
sign-in, from **Settings → Account → Sync now**, and in the background after a session ends.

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

### 4. Loopback redirect

Nothing to configure. At sign-in the desktop app binds a free port on `127.0.0.1` and passes
`http://127.0.0.1:<port>/callback` to Supabase, which accepts loopback redirects on any port
(RFC 8252). The listener closes as soon as the browser returns, so it cannot collide with
AnkiConnect or any other program that uses a fixed port such as 8765.

If you later maintain an explicit redirect allow-list, add `http://127.0.0.1:*/callback`.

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
npx tauri build
```

The sign-in button stays hidden/disabled in a plain browser build and on Android for now;
the flow uses the desktop app's loopback listener and the system browser.

## How sign-in works

1. The app binds a free loopback port on `127.0.0.1` (for example `127.0.0.1:53187`).
2. Supabase returns a PKCE authorization URL; the app opens it in the system browser.
3. Google authenticates the user; Supabase redirects back to `127.0.0.1:<port>/callback?code=…`.
4. The Rust command returns the code to the app, which exchanges it for a session using the
   PKCE verifier kept in the app.
5. The session is persisted in the app's local storage and refreshed automatically.

The browser tab never receives the refresh token; only the app exchanges the one-time code.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `cannot open a loopback listener` | Very rare; restart the app. The app uses an OS-assigned port, so another program cannot be holding it. |
| `redirect_uri_mismatch` from Google | The Supabase callback URI is missing from the Google OAuth client, or the project ref is wrong. |
| Supabase says the redirect is not allowed | Only if you added an explicit allow-list: include `http://127.0.0.1:*/callback`. |
| Button says the build is not configured | `app/.env.local` is missing, or the app was built before the values were added. Rebuild. |
| `Cannot reach Supabase` | Network/firewall issue; the desktop app's CSP already allows `https://*.supabase.co`. |
