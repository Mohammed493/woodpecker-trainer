# Woodpecker Trainer

An offline-first chess tactics trainer for **pattern recognition**, built on two sources:

- the **Lichess puzzle database** (5.7M puzzles, CC0)
- **Woodpecker Method** style cycles over a fixed set of positions (bring your own PGN)

Rust + Tauri, with one Svelte UI that runs on desktop, Android and the web.

> Status: early development. See [`docs/PLAN.md`](docs/PLAN.md) for the full product and technical plan.

## Why

The Woodpecker Method works by re-solving the same set faster each cycle until the patterns are automatic. Existing tools either lock the method to one book, or lock you to one platform. This project keeps the method open:

- train the same set in timed cycles with target times and full history
- pause any session and come back to it — a cycle survives a detour into a Lichess drill
- keep progress safe with rolling local backups and signed self-updates on Windows and Android
- drill any motif from the Lichess library, or one tap for a set built from the motifs you miss most
- see your blind spots on a motif radar and train naming the idea in Pattern Lab
- a daily pattern, three daily quests and a belt ladder that turn a long grind into short sessions
- after a wrong move, the bundled Stockfish explains what it allowed and what was stronger
- import any PGN book as a course, and export a course as PGN to share it (or import a shared link)
- works offline out of the box; optional Google sign-in syncs courses, training progress and
  unfinished sessions across desktop and Android (no tracking)

## Targets

| Target | Shell | Storage |
|---|---|---|
| Windows / macOS / Linux | Tauri 2 | SQLite (rusqlite) |
| Android / iOS | Tauri 2 mobile | SQLite (rusqlite) |
| Web | PWA | sqlite-wasm + OPFS |

## Repository layout

```
app/src/          Svelte 5 UI (shared)
app/src-tauri/    Tauri shell and Rust commands
crates/core       shakmaty chess primitives (authoritative)
crates/pack       Lichess DB -> .wpack builder and queries
crates/course     PGN -> .wcourse import/read
crates/cli        `wt` data tool
packs/            local packs (gitignored)
courses/          local courses (gitignored)
docs/             plan, schema, design notes
```

## Development

Requires Rust 1.94+ (MSVC toolchain), Node.js LTS and, on Windows, the Visual Studio C++ build
tools.

```bash
cd app
npm install
npm run tauri dev          # desktop
npm run dev                # web UI in the browser
npm run tauri android dev  # Android
```

For an Android APK, install JDK 21, the Android SDK (platform 37, build-tools 37,
platform-tools) and NDK 27.2, add the Rust Android targets, then run:

```bash
npx tauri android init             # once, generates app/src-tauri/gen/android
powershell -File ../scripts/build-android.ps1            # debug APK for arm64
powershell -File ../scripts/build-android.ps1 -Release   # signed release APK
```

Release signing uses a keystore outside the repository; see [`docs/ANDROID.md`](docs/ANDROID.md).

On Android the system file picker returns a `content://` URI, so Settings reads the
selected pack or PGN in the web layer and sends the bytes to Rust. The desktop build
keeps the native file dialog.

Build data with the Rust CLI (paths are examples):

```bash
cargo run --release -p wt-cli -- pack build \
  --source "<Lichess Puzzles 2026.db3>" --out packs/starter.wpack --preset starter
cargo run -p wt-cli -- course import "<book.pgn>" --out courses/book.wcourse --name "My course"
```

Packs and courses are then installed from **Settings → Data** inside the app.

### Optional Google sign-in

Sign-in is optional; the trainer works fully offline. To enable it, create a Supabase
project, run the SQL in `supabase/migrations/`, enable the Google provider and copy
`app/.env.example` to `app/.env.local` with your project URL and anon public key. Full
steps, including the desktop loopback redirect and the Android `woodpecker://auth-callback`
deep-link redirect: [`docs/AUTH.md`](docs/AUTH.md).

```bash
cp app/.env.example app/.env.local   # then fill in the two values
```

Neither the anon key nor any other credential is committed, and the service-role key is
never used by the app.

Build signed Windows installers with updater artifacts:

```powershell
powershell -File scripts/build-windows.ps1
# dist/windows/…-setup.exe, … .msi, latest.json, SHA256SUMS.txt
```

The script needs the updater signing key; see [`docs/UPDATES.md`](docs/UPDATES.md) for the key
location, release steps and the `latest.json` contract.

The app does not ship any puzzle or book data. Import your own copy of the
Lichess puzzle database and any PGN you have the right to use.

## Status

Working today: pack build/import/sample, themed drills with motif and rating filters,
saved sets, PGN course import and PGN export for sharing (plus import from an https link),
chessground trainer with key-move and full-line modes, Woodpecker cycles with targets and
history, pause/resume for any session, spaced review, stats with a motif breakdown, Pattern Lab
(motif radar and name-the-motif quiz), a date-seeded daily pattern, daily quests and a belt
ladder, progress export/import, rolling local backups, optional Google sign-in with Supabase sync
on desktop and Android, a Tauri desktop shell, signed Windows installers that self-update from
GitHub Releases, a signed arm64 Android APK that updates in-app, and a bundled Stockfish that
explains rejected moves.
Remaining for v2: iOS, macOS and Linux builds, which need their native build hosts. The PWA data
path is still outstanding.

## License

GPL-3.0. Chess puzzle data © Lichess, CC0. Third-party components, including the bundled
Stockfish engine, are listed in [`NOTICE`](NOTICE).
"Woodpecker Method" is a book by Axel Smith and Hans Tikkanen; this project is
not affiliated with the authors or Quality Chess, and ships none of their content.
