# Woodpecker Trainer — Product & Technical Plan

Working title: **Woodpecker Trainer** (rename later)
Status: in development · 2026-11-19

---

## 1. Input recon (verified on this machine)

### Lichess puzzle database

| Property | Value |
|---|---|
| File | `C:\Users\mahmm\AppData\Roaming\org.encroissant.app\puzzles\Lichess Puzzles 2026.db3` |
| Size | 1.09 GB |
| Format | SQLite 3 (the En Croissant puzzle DB, derived from Lichess CC0 data) |
| Puzzles | 5,751,400 |
| Themes | 70 |
| Theme links | 26,056,919 (~4.5 per puzzle) |
| Rating range | 399 – 3317 |

Schema: `puzzles(id, fen, moves, rating, rating_deviation, popularity, nb_plays)`,
`themes(id, name)`, `puzzle_themes(puzzle_id, theme_id)`.

Semantics confirmed by replaying puzzles: `moves` is a UCI sequence.
`moves[0]` is the **opponent's setup move** (played automatically, by the side to move in `fen`);
the solver plays the opposite side starting at `moves[1]`. 2,000 sampled setup moves were all legal.

Performance on the original file: a theme + rating-window query takes ~0.4–0.8 s.
Fine for prefetching, too slow to feel instant → we build our own indexed packs.

### Woodpecker Method PGN

| Property | Value |
|---|---|
| File | `D:\Chess\PGNs\Tactics\The Woodpecker Method (September 2024).pgn` |
| Size | 740 KB |
| Games / chapters | 1,168 |
| Chapters with a FEN (trainable positions) | 1,145 |
| Informational chapters (no FEN) | 23 |
| Exercise sections | Easy 222 · Intermediate 763 · Advanced 144 = **1,129** (book says 1,128 — one extra to reconcile) |
| Legal-move / FEN validation | 100% clean (all 1,145 parsed with python-chess, zero illegal moves) |
| Average solution length | 6.3 plies (max 31) |
| Positions ending in mate | 128 |
| Checkmark (`✔`) present on mainline | 943 games |
| Checkmark noisy (inside variations / multiple) | 23+ games |
| Key move before end of line | 242 games |

**Important:** the `✔` marker is not a reliable "key move" index — it appears after forced continuations and inside alternative branches.
The importer will therefore default to *first move = answer*, and store the full mainline plus comments/variations for review.
The book itself scores only the first move ("Finding the correct first move always gives one point"), which matches this design.

Chapter map:
1. Introduction (3 FEN examples)
2. Summary of Tactical Motifs (13 FEN examples)
3. Instructions
4. Easy Exercises — 222
5.1–5.3 Intermediate Exercises I — 50/50/154
6.1–6.2 Intermediate Exercises I — 50/205
7. Intermediate Exercises III — 254
8. Advanced Exercises — 144

### Benchmark: Kihon (from its Play Store listing)

Worth copying: one set per day, cycle target times, belts/stripes, five branches (Vision / Calculation / Mating / Defence / Endgame),
placement test, speed rounds, streak with rest days, 1/3/7-day spaced review, daily quests, pattern album, offline-first, no account, one-time price.

Worth beating: deep per-motif analytics, real desktop/web ergonomics, import of *any* PGN book, and the actual Woodpecker book sets.

---

## 2. Product definition

An offline-first tactics trainer built on three pillars:

1. **Lichess library** — 5.7M CC0 puzzles, filtered by rating, motif, phase and length; adaptive sessions, themed drills, spaced review.
2. **Woodpecker courses** — the book's 1,129 positions (and any imported PGN) trained in cycles with target times, per-cycle history and mistake queues.
3. **Pattern Lab** — motif-level analytics: what you miss, how fast you see it, and drill sets built from your weaknesses.

Everything works without an account. Progress is local; export/import is a JSON or SQLite file.

---

## 3. Platform strategy

One UI codebase, one Rust core, three shells.

```
                    ┌───────────────────────────────┐
                    │  Svelte 5 + TypeScript UI     │
                    │  (board, trainer, stats)      │
                    └──────────────┬────────────────┘
                                   │  AppApi (typed)
              ┌────────────────────┼────────────────────┐
              │                    │                    │
      ┌───────▼────────┐  ┌────────▼─────────┐  ┌───────▼──────────┐
      │ Tauri (desktop)│  │ Tauri (Android/  │  │ Browser PWA      │
      │ Rust backend   │  │ iOS) Rust backend│  │ WASM core +      │
      │ rusqlite       │  │ rusqlite         │  │ sqlite-wasm/OPFS │
      └────────────────┘  └──────────────────┘  └──────────────────┘
```

| Target | Shell | Data | Notes |
|---|---|---|---|
| Windows / macOS / Linux | Tauri v2.12 | rusqlite, bundled SQLite | full library possible |
| Android | Tauri v2 mobile | rusqlite | build on Windows via SDK/NDK |
| iOS | Tauri v2 mobile | rusqlite | needs a Mac + Xcode; code ready, build later |
| Web | Static PWA | sqlite-wasm + OPFS | curated packs, offline after first load |

Why the web target needs its own storage: Tauri has no browser target. The web build reuses the exact same Svelte UI and a WASM build of the pure Rust core (rules, scheduling, scoring); only the ~300-line storage layer is reimplemented in TypeScript on `@sqlite.org/sqlite-wasm`.

Alternative if hosting is acceptable: a small axum server exposing the same `AppApi` over HTTP, reusing the Rust crate 1:1, with the full 5.7M DB server-side. Decide later; the client interface stays the same.

---

## 4. Stack

| Layer | Choice | License |
|---|---|---|
| App shell | Tauri 2.12 (Rust + WebView) | MIT / Apache-2.0 |
| UI | Svelte 5, Vite, TypeScript, Tailwind 4 | MIT |
| Chess rules / SAN / FEN | `shakmaty` 0.30 | GPL-3.0-or-later |
| PGN parsing | `pgn-reader` 0.29 | GPL-3.0-or-later |
| Native DB | `rusqlite` (bundled SQLite) | MIT |
| Web DB | `@sqlite.org/sqlite-wasm` + OPFS | Apache-2.0 |
| Board | `chessground` (if GPL app) / `cm-chessboard` (MIT fallback) | GPL-3.0 / MIT |
| Types | `serde` + `ts-rs` (generate TS from Rust) | MIT / Apache-2.0 |
| Engine (optional) | Stockfish sidecar / stockfish.wasm | GPL-3.0 |
| Charts | hand-rolled SVG (no dependency) | — |
| Tests | cargo test, Vitest, Playwright | MIT |

> **Licensing fork in the road.** `shakmaty`, `pgn-reader`, `chessground` and Stockfish are GPL-3.0. If the app is distributed, GPL applies to the app as a whole. If it must be closed-source, swap to `cozy-chess` (MIT) + own PGN parser + `cm-chessboard` (MIT), and skip bundled Stockfish. This decision changes library-level details but not the architecture.

---

## 5. Data architecture

### 5.1 Library packs (read-only, rebuildable)

A pack is a plain SQLite file with a versioned schema, generated by a Rust CLI (and later by the app itself).

```sql
meta(key TEXT PRIMARY KEY, value TEXT);          -- schema_version, source, filters, built_at
puzzles(
  id INTEGER PRIMARY KEY,                        -- stable id (lichess id or hash)
  fen TEXT NOT NULL, moves TEXT NOT NULL,        -- UCI, includes setup move
  rating INTEGER, rd INTEGER, popularity INTEGER, plays INTEGER
);
themes(id INTEGER PRIMARY KEY, name TEXT UNIQUE);
puzzle_themes(puzzle_id INTEGER, theme_id INTEGER);
CREATE INDEX ix_theme_rating ON puzzle_themes(theme_id, rating, puzzle_id);  -- denormalized rating
CREATE INDEX ix_rating ON puzzles(rating);
theme_bands(theme_id, band INTEGER, n INTEGER);  -- precomputed counts for O(1) sampling
```

Presets:

| Preset | Rows | SQLite size (est.) | Use |
|---|---|---|---|
| Starter | 20k | ~4 MB | bundled with mobile/web first run |
| Standard | 250k | ~40 MB | default download; balanced by rating + motif |
| Full | 5.75M | ~1.0 GB | desktop, built from the local .db3 |

Selection for Starter/Standard: popularity ≥ 80, plays ≥ 100, RD ≤ 100, rating 600–2400, with per-motif and per-rating-band quotas so rare motifs are not starved.

Sampling algorithm: pick a rating band (weighted around the user's level) → look up `theme_bands` → pick a random offset → index range scan. Target < 10 ms.

### 5.2 User database (precious, never rebuilt)

```sql
settings(key TEXT PRIMARY KEY, value TEXT);
packs(id, name, kind, path, puzzle_count, created_at);         -- registered packs
courses(id, name, source_path, kind, created_at);              -- imported PGN books
chapters(id, course_id, name, ord, level);

-- immutable snapshot of a training item (so set progress survives pack changes)
items(
  id INTEGER PRIMARY KEY,
  source_kind TEXT,            -- 'lichess' | 'course'
  fen TEXT, setup_uci TEXT, solution_uci TEXT,   -- JSON array
  rating INTEGER, themes TEXT, comment TEXT, source_ref TEXT
);

sets(id, name, kind, source_id, config_json, created_at);
set_items(set_id, item_id, ord, PRIMARY KEY(set_id, ord));
cycles(id, set_id, number, target_ms, started_at, finished_at, total_ms, correct, total);
attempts(id, cycle_id, set_item_id, ms, correct, moves_played, hint_used, ts);
reviews(item_id PRIMARY KEY, due_at, interval_days, ease, reps, lapses);
daily(id TEXT PRIMARY KEY, puzzles, correct, ms);               -- rollup for charts
```

### 5.3 Course packs (from PGN)

Parsed from the PGN into chapters + items, stored in the user DB and optionally exported as a `.wcourse` file (SQLite) for sharing. No PGN text is bundled in the app.

---

## 6. Training engine

### 6.1 Puzzle player

- Show the position from the solver's side; flip automatically.
- Play `setup_uci` with animation (lichess), or nothing (book puzzles start at the position).
- Accept drag & drop, click-click, promotion picker, keyboard move entry.
- Validate against the solution; on wrong move: shake, optionally one retry, then reveal.
- Correct: play the rest of the mainline with per-ply comments; optional "play it out" mode.
- Track: time to first move, total time, retries, hint usage.
- After solving: rating change, motif chips, source citation, "analyse" link (lichess), "add to review".

### 6.2 Session types

| Mode | Description |
|---|---|
| Quick train | N puzzles around your current level, mixed motifs |
| Themed drill | One motif family, rating band, length filter |
| Pattern of the day | 10 puzzles from a rotating motif, same position each day for everyone |
| Spaced review | Due items, 1/3/7/16/35-day ladder |
| Weakness mix | Weighted by per-motif accuracy and median solve time |
| Speed round | 3 minutes on already-solved positions |
| Custom | Full filter builder, save as a set |

### 6.3 Woodpecker cycles

- A set is a fixed ordered list (e.g. Easy 222, Intermediate 763, Advanced 144, or any chapter/subset).
- Each pass is a **cycle**: `cycle n+1` target = `max(prev_total × 0.6, n_items × 3s)` (factor configurable; the book says halve).
- Per-puzzle result and time are stored, so cycle history is exact.
- Mistakes can be re-queued at the end of the cycle and enter the spaced-review ladder.
- Modes: **Key move** (first move only, rest auto-played — the book's scoring) and **Full line** (every solver move).
- Resume mid-cycle after closing the app.
- Cycle summary: total time vs target, accuracy, slowest puzzles, time trend chart, "start next cycle" CTA.

### 6.4 Scoring & metrics

- Puzzle rating estimate via a light Glicko-ish update (honest, local, no server).
- Per motif: attempts, accuracy, median time-to-first-move, trend.
- Heatmap calendar, streak with configurable rest days, daily goal.
- Leeches: puzzles failed ≥ 3 times.
- Export CSV/JSON for anyone who wants their raw data.

---

## 7. Feature scope

### v1 (first releasable)
- Lichess pack import + starter pack
- Puzzle player (touch + mouse + keyboard)
- Quick train, themed drill, custom filters, saved sets
- Spaced review
- Woodpecker course import, cycles, key-move/full-line modes, cycle history
- Basic stats: accuracy, speed, motif breakdown, calendar
- Settings: board/pieces, sounds, coordinates, timer, strictness
- Desktop (Windows) + Android + PWA

### v2
- Pattern Lab (motif radar, weakness-driven sets, "name the motif" mode) — **shipped**
- Speed rounds, daily pattern, quests, belts — **shipped**
- Stockfish hints ("why was my move wrong") — **shipped**; alternative-move acceptance is
  deliberately omitted because Woodpecker cycles score exact recall (the explanation carries
  that nuance)
- Cloud sync / accounts (optional server) – **shipped** (desktop and Android; plain browser builds stay local)
- Any-PGN course sharing, course marketplace-style import — **shipped** (PGN export + https link)
- iOS build, macOS/Linux installers — **blocked**: iOS needs macOS + Xcode, macOS needs a Mac
  and Linux needs a Linux toolchain/CI; no code change is required beyond the existing Tauri
  targets, but none can be built or signed on the current Windows machine

### Later
- Opening/endgame trainers, game analysis import, coach mode, multi-user profiles.

---

## 8. Repository layout

```
/
├─ src/                     # Svelte UI (shared by all targets)
│  ├─ lib/board/            # chessground wrapper, pieces, sounds
│  ├─ lib/trainer/          # player state machine, timers
│  ├─ lib/api/              # AppApi interface + tauri/web implementations
│  └─ routes/               # home, train, sets, courses, stats, settings, import
├─ src-tauri/               # Tauri shell + Rust commands
├─ crates/
│  ├─ core/                 # rules, puzzle validation, cycles, SRS (pure, wasm-ready)
│  ├─ pack/                 # pack schema, builder, queries
│  ├─ course/               # PGN → course importer
│  ├─ cli/                  # `wt pack build`, `wt course import`, `wt validate`
│  └─ wasm/                 # wasm-bindgen facade for the web build
├─ packs/                   # generated, gitignored
├─ docs/                    # this plan, schema notes, design
└─ tests/                   # golden fixtures, e2e
```

---

## 9. Licensing

| Asset | License | Action |
|---|---|---|
| Lichess puzzles | CC0 | free to use; credit Lichess in About |
| Woodpecker PGN | © Quality Chess | **personal import only**; never bundle or publish; app ships no book data |
| `shakmaty`, `pgn-reader`, `chessground`, Stockfish | GPL-3.0 | app must be GPL-3.0 if distributed with them |
| cburnett pieces (Kihon uses these) | CC BY-SA 3.0 | attribute Colin Burnett; share-alike applies to the artwork |
| Tauri, Svelte, rusqlite | MIT / Apache-2.0 | keep notices |

If the app is ever sold closed-source, the MIT-only stack is the fallback. Plan for a clean `chess-core` boundary so this swap is contained.

---

## 10. Milestones

**M0 — Toolchain & skeleton (½ day)**
Install Rust (MSVC), Node LTS, VS Build Tools C++ workload. `cargo create-tauri-app` with Svelte+TS. App window opens; `cargo test` and `pnpm test` run.

**M1 — Data pipeline (foundation)**
`wt pack build` (from the 1.09 GB .db3, with presets) and `wt course import` (Woodpecker PGN).
Acceptance: pack of 250k builds in < 3 min; course import yields 1,129 exercises across 8 chapters; first exercise (Steinitz, `Rxh2+`) round-trips; all solutions validate.

**M2 — Playable trainer**
Board, move input, validation, timer, feedback, solution playback, keyboard shortcuts, mobile layout. Runs in the browser against a small fixture.

**M3 — Lichess mode**
Pack-backed filters, quick train, themed drill, saved sets, spaced review, basic stats.

**M4 — Woodpecker mode**
Courses screen, cycle engine, targets, resume, history, mistakes queue.

**M5 — Native shells**
Tauri desktop build (Windows installer), Android APK/AAB, file pickers, import UI, app data dir, backup/export.

**M6 — Web + polish**
PWA with sqlite-wasm/OPFS, pack downloads, offline caching, Pattern Lab, performance pass, accessibility, release.

---

## 11. Risks

| Risk | Mitigation |
|---|---|
| 1.09 GB DB too big for mobile/web | curated packs; streaming builder; starter pack bundled |
| Web storage differs from native | thin storage layer; WASM core shared; test on Chrome/Safari |
| `✔` markers unreliable in the PGN | first-move scoring, mainline stored verbatim, human spot-check of 50 random exercises |
| Copyright of the book | import-only; no bundled data; document it in the About screen |
| GPL obligations | decide early; keep chess logic behind a crate boundary |
| iOS build impossible on Windows | structure now, build on a Mac later |
| Tauri mobile maturity | Android first; fall back to a Capacitor shell if a blocker appears (UI is portable) |
| Query latency on the full DB | packs with covering indexes + prefetch queue |

---

## 12. Decisions (locked 2026-11-18)

1. **License:** GPL-3.0 open source. `shakmaty` + `pgn-reader` + `chessground` + Stockfish allowed. Source published with releases.
2. **Web:** offline PWA with curated downloadable packs (sqlite-wasm + OPFS). No server in v1.
3. **Frontend:** Svelte 5 + Vite + TypeScript.
4. **v1 scope:** core trainer — Lichess sessions, Woodpecker cycles, spaced review, basic stats, Windows + Android + PWA. Gamification in v2.
5. **Toolchain:** installed via winget (VS 2022 Build Tools C++ workload, Rustup MSVC, Node LTS).
6. **Book data:** imported by the user at runtime; never bundled, committed, or published.

### Consequences

- The repo is public-ready from day one: GPL-3.0 `LICENSE`, `NOTICE` with third-party credits, and no copyrighted PGN/pack files in git.
- All generated data (`packs/`, `courses/`, `*.db`) is gitignored.
- iOS stays in the codebase but is built later on a Mac.

---

## 13. Implementation log

**2026-12-23**

- Android **Google sign-in and sync**: the phone app now opens the system browser for Google, returns through the custom-scheme deep link `woodpecker://auth-callback`, and exchanges the PKCE code in-app with the same `AuthState`/`SyncBlob` merge as desktop. Added `tauri-plugin-deep-link` 2.6.3 and `@tauri-apps/plugin-deep-link`, with the mobile deep-link config in `tauri.conf.json` (so the plugin's build script adds the `VIEW`/`BROWSABLE` intent filter for `woodpecker` / `auth-callback` automatically) and `deep-link:default` in `capabilities/mobile.json`. `AuthState` waits for the deep link while the browser is open, deduplicates callbacks with `sessionStorage`, and handles cold returns where Android relaunched the app via `getCurrent()` after the PKCE verifier persisted in local storage. The Account card now shows the Google button on Android and an app-only note in plain browsers, and the sidebar account chip is hidden in browsers. Desktop keeps its loopback listener; sync triggers (sign-in, launch, Settings → Sync now, after a session), merge rules and device-local exclusions (journal, board settings, packs/courses, active session) are unchanged. The deep-link plugin requires Rust 1.94, so `app/src-tauri/Cargo.toml` now declares `rust-version = "1.94"` (toolchain here is 1.100).
- Verified: `svelte-check` 0/0, `vite build` clean, `cargo check -p woodpecker` clean, `cargo test -p woodpecker` 6 passed + 1 ignored. The Supabase `/auth/v1/authorize` endpoint answers 302 to Google for both `redirect_to=woodpecker://auth-callback` and the loopback URL, so the existing project accepts the Android redirect. Rebuilt the signed arm64 release APK: 11.0 MiB (11,554,171 bytes), SHA-256 `2073B9F1A15C129C80CEF938C94EC2B080FC1277DA17B6D1021CC3BC9D318ABE`, `versionCode 3000` / `versionName 0.3.0`, v3 signature, and `aapt2` shows the `<data android:scheme="woodpecker" />` + `<data android:host="auth-callback" />` intent filter in the packaged manifest.
- Released as **v0.4.0** (`https://github.com/Mohammed493/woodpecker-trainer/releases/tag/v0.4.0`, tag on `d7cda5e`): bumped to 0.4.0 / Android `versionCode 4000`, rebuilt Windows installers (setup SHA-256 `88379814D3C718D66E3786875D96D8E3207C07AD8FC184F0B58A7B1DB913470C`, MSI `64DC8B59086404940B00D90033DEA09C458AE78599F11584776491E7DF046045`) and the signed arm64 APK (11,554,171 bytes, SHA-256 `3E161C9FC62BFC6B669357B124138B98208B54BAE0F3FA09CC8EBD638E66FDDE`, v2/v3 signatures valid, `woodpecker`/`auth-callback` intent filter present). Published non-draft/non-prerelease with `latest.json`, `.sig`, MSI and `SHA256SUMS.txt`; `/releases/latest` serves 0.4.0 and `latest.json` matches the signed local artifact. Desktop copies on 0.3.0 and phones on 0.2.0/0.3.0 can update in-app.
- **Course sync** (fixes "after login I can't see my Woodpecker exercises, sessions and details on Android"): `SyncBlob` gained a `courses` array inside the existing private `progress.data` JSONB row (no migration). Rust now exposes `export_courses` (reads every installed `.wcourse` with its file modification time) and `import_courses` (validates non-empty courses, writes via `wt_course::write_course` with safe file names, keeps newer local copies, restores the remote timestamp so identical copies converge). New unit tests in `course_sync_tests` cover round-trip timestamp preservation, idempotent re-install, and newer-wins/older-ignored. The client merges courses by lower-cased title with newer `modifiedAt` winning, installs missing or older remote courses on sync, refreshes the library (`app.loadLibrary()`, now sequence-guarded) so the Courses/Cycles UI updates immediately, and pushes local courses after Settings imports (`auth.scheduleSync()`). Settings/Courses copy and `docs/AUTH.md`, `docs/ANDROID.md`, `docs/DATA.md` now state that imported courses sync in the private account row while Lichess packs, board settings and unfinished sessions stay device-local. Note: a 0.4.0 client still overwrites the row without `courses`, so both apps must be on 0.5.0.
- Released as **v0.5.0** (`https://github.com/Mohammed493/woodpecker-trainer/releases/tag/v0.5.0`, tag on `49ed3aa`): bumped to 0.5.0 / Android `versionCode 5000`, rebuilt signed Windows installers (setup SHA-256 `C778255989E2BF297749F5AD185D815A653DAD1AF1F047992E4404D97FFC5732`, MSI `2B5688C8DB1D4DB6F424E38267816A57267B3A329FA9F6B7FE03E5098CC57983`) and the signed arm64 APK (11,586,939 bytes, SHA-256 `D05A0C6FCC25F18B5FED128CFD70DB03EA2E55559DDC19C3656EFAF8947AC9BA`, v3 signature, `woodpecker`/`auth-callback` intent filter present). Published non-draft/non-prerelease with `latest.json`, `.sig`, MSI and `SHA256SUMS.txt`; `/releases/latest` serves 0.5.0 and the remote `latest.json` matches the signed local manifest. Verified `svelte-check` 0/0, `vite build`, `cargo check`, `cargo test -p wt-course`, and `cargo test -p woodpecker course_sync_tests`.
- **Session sync** (lets a pass started on desktop be completed on Android): `SyncBlob` now carries `session`, `sessionUpdatedAt`, `parked` and `parkedRemoved` inside the same private `progress.data` row (still no migration). `AppState` persists `sessionUpdatedAt` and `parkedRemoved` in `wt.v1`; old snapshots without a timestamp treat an existing session as current so it uploads. Starting, recording, advancing (`touchSession`), pausing, resuming, discarding, finishing and abandoning call an `onWorkChanged` hook that `AuthState.init()` wires to a debounced 1.5 s sync. Merge rules: active session is last-write-wins by `sessionUpdatedAt` (a finish/discard stores `null` with a fresh timestamp so the clear propagates), paused sessions union by id, tombstones newer than `parkedAt` remove ids, newest five kept, tombstones capped at 100. `applyBlob` refreshes `app.session`/`app.parked` so Home's **Continue** and **Paused sessions** cards update after sync; `Settings → Reset progress` clears the active session with a fresh timestamp and tombstones all parked sessions. Docs and Settings/Courses copy updated (`AUTH.md`, `DATA.md`, `ANDROID.md`, README). Verified desktop end to end: running the 0.6.0 release binary synced the existing local snapshot to Supabase — row updated 2026-12-24T15:08:12Z, 960,685 JSON bytes, `session` = "The Woodpecker Method · 4) Easy Exercises" at index 19/222 with 22 results and cycle 1, two `parked` sessions (Weakness drill 1/10, opening-drills Queen's Gambit 5/125), and both courses. `svelte-check` 0/0, `vite build` clean.
- Released as **v0.6.0** (`https://github.com/Mohammed493/woodpecker-trainer/releases/tag/v0.6.0`, tag on `69333a3`): bumped to 0.6.0 / Android `versionCode 6000`, Windows setup SHA-256 `39418749F2FF6975F1824DFE4A99040CA3A05E131F8E403570BDFD2515634FF7`, MSI `62A578EF9B9A56E57F8609403263176C765BEB3A70EF0A6A3FED3F51DD559308`; signed arm64 APK 11,586,939 bytes, SHA-256 `EB0BA99218E11DCCAB5E184D9BDEE4B8347E512207EAA4239691E4F6239ABEAD`, v3 signature, `woodpecker`/`auth-callback` intent filter present. Published non-draft/non-prerelease with 6 assets (the PowerShell uploader timed out on the first attempt, so the assets were uploaded with `curl`); `/releases/latest` serves 0.6.0 and remote `latest.json` matches local.
- Remaining: on-device verification is still blocked by the lack of a phone or emulator (Chrome → app return, cold-start return, touch flow, course install after phone sync, and now resuming a desktop session on Android).
- **Sync on app resume** (so an already-open app catches up without a restart): `AuthState.bindResumeSync()` registers `visibilitychange` (visible) and window `focus` listeners plus Tauri's `WINDOW_RESUMED` event (emitted on Android activity resume), all routed through `syncOnResume()`, which skips while signing in or syncing and throttles to once every 3 s before calling `syncProgress({ silent: true })`. Works in the plain-browser PWA too; launch, sign-in, **Sync now**, session edits and course imports are unchanged. `svelte-check` 0/0 and `vite build` clean. Docs updated (`AUTH.md`, `ANDROID.md`).
- Released as **v0.6.1** (`https://github.com/Mohammed493/woodpecker-trainer/releases/tag/v0.6.1`, tag on `2c78bc5`): bumped to 0.6.1 / Android `versionCode 6001`, Windows setup SHA-256 `E6AC0BBB35C551BD5CE09C52DAD2BBDC74EB8271B2F8D742DBBC50296D5A8A5E`, MSI `61F69CF424B5A2038482F4433AA46A519662A8F258513640F9531B0921C00A90`; signed arm64 APK 11,586,939 bytes, SHA-256 `401282222EAB597000FD39C733849A379B7BC889F4C35979A057AA5A98BAEBFD`, v3 signature (same release certificate), `woodpecker`/`auth-callback` intent filter present. Published non-draft/non-prerelease with 7 assets (one MSI `.sig` upload hit a DNS failure and was re-uploaded with `curl`); `/releases/latest` serves 0.6.1 and remote `latest.json` matches local.

**2026-12-09**

- Pattern Lab (new `Lab` tab, `app/src/lib/screens/Lab.svelte`): an SVG motif radar plots accuracy on the six most-trained tactical motifs, with the outer edge meaning "miss more often", plus a plain-language weakest list and a **Drill weakest** shortcut that reuses `startWeaknessDrill`. A **name-the-motif** quiz samples up to 60 tagged positions from the installed pack (800–2200 rating, falling back to the built-in sample), shows the position after its setup move with a read-only board, and asks which motif it tests. Answers are the position's own Lichess tags; distractors are drawn from other sampled tags and then from a fixed common-motif list, so every option is a real motif. It keeps a session score, reveals every correct tag on answer, and needs no engine or timer.
- Daily pattern on Home: `app/src/lib/daily.ts` rotates a 22-motif list by UTC date, so every install features the same idea on the same day. **Solve 5** samples five positions of that motif inside the chosen rating band, widens the band before giving up, falls back to the built-in sample, and labels the session `Daily pattern · <motif>`; the card switches to "done" once a session with that prefix was fully solved today.
- Quests and belts: `AppState.journal` keeps `attempts/solved/clean/reviews` per local calendar day (sanitised on load, last 90 days, included in export/backup, deliberately not synced so two devices cannot double-count). `app.quests` derives three goals — solve 5, solve 3 without hints, clear 3 due positions — and `app.belt` maps `solvedTotal` onto White → Yellow → Orange → Green → Blue → Brown → Black (0/25/75/150/300/600/1200). Home gained a belt bar, the daily card and today's quests; Stats repeats the belt with totals and today's counters.
- Course sharing: `openCourse` now keeps `solution_san`, and `app/src/lib/pgn.ts` rebuilds a course as PGN (chapter → `White`, exercise → `Black`, `SetUp`/`FEN` from the post-setup position, per-ply comments) so **Export PGN** in Courses round-trips through the importer. Settings gains **Import link**: a new Rust command `import_course_url` downloads an `https://` PGN with `ureq` (20 s timeout, 5 MB cap) and feeds the same `install_course` path, so hosts without CORS headers work. The action lives inside the desktop/Android branch because the browser build has no course store.
- Speed round is now an explicit ten-position session (`speedRound()` samples the library and labels the history entry "Speed round"), instead of silently inheriting the pack label. The sidebar version tag moved to v0.3.
- Verified in the browser: radar renders six axes from cached tags, the quiz scored a wrong pick, revealed "Rook Endgame, Exposed King" and advanced to a new position; a seeded `record` moved all three quests to 1, `belt` to White 4% with 24 to Yellow, and `restoreSnapshot` reverted both; Daily pattern started a 5-position session labelled "Daily pattern · Mixed tactics" (the sample has no x-ray position) and the card turned done only after a full solve. `courseToPgn` on the sample produced valid PGN starting from the post-setup FEN (`27... Rd8 28. Qxd8+ Bxd8 *`). `svelte-check` 0/0, `vite build` clean.
- `cargo test -p woodpecker` covers the new download path: the https-only guard runs offline, and an ignored test (`-- --ignored`) fetches a real shared PGN (TLS + redirect + UTF-8) and checks its contents; 6 pass, 1 ignored. `cargo check -p woodpecker` clean.
- Released **0.3.0**: NSIS setup 3.77 MiB (SHA256 `3EB5A1CE…DCA6132`), MSI 4.57 MiB (`3E568C43…C63A3A`), signed arm64 APK 10.9 MiB (`8CCE768F…9BEC6`). `aapt2` reports `versionCode 3000`, `versionName 0.3.0`, `native-code arm64-v8a`; the APK carries a v3 signature from the same certificate. The APK grew from ~8.0 MB to 10.9 MB because the link importer adds rustls/ring, which is the price of CORS-free downloads. `releases/latest/download/latest.json` serves version 0.3.0, and both the setup and APK asset URLs return 200. The release is public, not a draft and not a prerelease, so 0.2.0 installs can update in-app.
- The ignored download test now fetches `docs/fixtures/link-import.pgn` from `raw.githubusercontent.com`, so the fixture lives beside the code instead of in a throwaway gist.
- Remaining: iOS/macOS/Linux builds need their native hosts (documented as blocked in §7); Android on-device testing still waits for hardware.

- Stockfish explanations: a wrong move is now replayed against a bundled engine. `app/src/lib/engine.ts` runs the lite single-threaded Stockfish 19 WASM build (28 KB JS + 1.8 MB WASM, no COOP/COEP) in one serialised, cached worker; `explainWrong` evaluates the position before the move and after it, normalises both to the solver's point of view and reports mate, a blunder (≥250 cp), mistake (≥120), inaccuracy (≥60) or "about as strong as the book line", with the engine's refutation in scoresheet form. The player holds a failed position for 6.5 s while the text is read (capped at 10 s if the engine stalls), offers the explanation from Settings, and never starts the worker when the toggle is off.
- CSP gained `script-src 'wasm-unsafe-eval'` and `worker-src 'self'`. Verified both directions against the built `dist/` served with the exact header: with the directive the worker answers `bestmove e2e4`, without it the page fails with `CompileError: WebAssembly.instantiateStreaming() ... violates Content Security Policy`.
- Verified in the browser: `analyse(startpos)` returns e2e4 at depth 12 in 0.6 s; `explainWrong(1.g4)` gives "mistake", refutation 1…d5, +0.3 → −1.3; and a real rejected move in a sample session (Qxf7?? instead of Ng6+) produced "That throws away a forced mate … After 44…Ke7 you are at -3.9 (best was mate in 2)".
- Android 0.2.0: Settings → Updates now reads the newest public GitHub release, compares the tag, downloads the APK into the app cache with `tauri-plugin-upload` and hands it to `tauri-plugin-android-installer` (FileProvider + the one-time "install unknown apps" permission). Both plugins are mobile-only dependencies with permissions in `capabilities/mobile.json`. The APK keeps `REQUEST_INSTALL_PACKAGES` and versionCode 2000.
- Two publishing bugs fixed in `scripts/build-windows.ps1`: the bundle folder's older installers made `latest.json` describe 0.1.0 (now only files matching the current version are considered), and `latest.json` was written with a UTF-8 BOM, which serde_json rejects (now written BOM-free). The 0.2.0 release carries the APK, setup + sig, MSI, `latest.json` and `SHA256SUMS.txt`; the signature's key id matches the updater pubkey, and `releases/latest/download/latest.json` points at an installer that returns 200.
- Added `NOTICE` (Stockfish, chessground, chess.js, shakmaty, Lichess data) and `app/public/engine/README.md` with provenance and hashes; `docs/ENGINE.md` documents the design, budgets, CSP requirement and the console test recipe.

**2026-12-08**

- Weakness-driven drill: each attempt now caches its position's Lichess themes in `PuzzleProgress.themes`, so motif accuracy needs no pack lookup. `backfillThemes()` fills tags for entries recorded by older builds or synced from another device (500 ids per call). `motifStats` aggregates attempts per theme while skipping length, phase and quality tags; `weakMotifs` ranks with a prior pulled from the player's overall miss rate and requires 3 attempts over 2 positions, so a single lucky miss cannot top the list. `startWeaknessDrill` splits the requested count across the worst three motifs, dedupes, tops up inside the rating band and falls back to the built-in sample in a browser. Home gained a **Weakness drill** card that names the current weak motifs; Stats now uses the cached stats, prints pretty motif names, explains the meta-tag filter and offers **Drill weakest**. The sync merge keeps cached themes when the newer side lacks them.
- Verified in the browser with seeded progress: Pin 0/6, Exposed King 2/6, Advanced Pawn 3/6 produced the card "Pin, Exposed King, Advanced Pawn" and a 5-position sample drill. Verified on the installed desktop app with real history: the card showed Advanced Pawn, Hanging Piece, Sacrifice (ranked by smoothed miss rate), a 10-position session started from the 19,999-puzzle pack, and Stats matched (Fork 71% 15/21, Advanced Pawn 33% 1/3). `svelte-check` 0/0, `vite build` clean.

- Scoped `tauri-plugin-updater` and `tauri-plugin-process` to desktop: both are target-specific dependencies and their permissions moved to `capabilities/desktop.json` (`platforms: windows, macOS, linux`), with plugin registration under `#[cfg(desktop)]`. Android therefore compiles without the updater and never exposes its IPC.
- Rebuilt and signed the arm64 release APK with the new parking and backup code: 8.05 MB, APK Signature Scheme v3 valid (RSA-4096, alias `woodpecker`), SHA256 `6A262B6848D3C51F821AA0C972B024CF3BB24FE477B53B25CD353F2D83A0C86E`. Backups work on Android too because the backup commands are plain Rust and stay registered on mobile.
- Verified the installed Windows build through UI Automation: Settings shows **Backups** (2 kept, dates, sizes, Restore/Delete) and **Updates** (`v0.1.0`, Check for updates). Clicking the check with no published release now reports "No update feed yet. Publish a GitHub release to enable updates." The updater returns `Could not fetch a valid release JSON` for the 404, which the first error mapping mistook for a network failure because it matched the word "fetch". A launch-time silent check still shows nothing, as intended.
- `scripts/build-android.ps1` now runs `gradlew --stop` before returning. The Gradle daemon inherits the caller's stdout and otherwise keeps a piped shell open after the build is finished.
- Rebuilt both release artifacts from `e39d189`: signed NSIS/MSI with updater signatures and `latest.json` in `dist/windows/` (setup SHA256 `FA585DDB…22A3C`), and the signed arm64 APK at `dist/android/woodpecker-trainer-0.1.0-aarch64-release.apk` (8.05 MB, v3 signature, SHA256 `FA649E00…98A1`), replacing the pre-drill APK hashed above.

**2026-12-07**

- Desktop auto-update: `tauri-plugin-updater` + `tauri-plugin-process`, updater signing key generated outside the repo (`%USERPROFILE%\.woodpecker\updater.key`, password in `updater-secret.txt`), public key in `tauri.conf.json`, endpoint `https://github.com/Mohammed493/woodpecker-trainer/releases/latest/download/latest.json`, NSIS passive install. Settings → Updates shows the installed version, checks on demand, and installs + relaunches; a silent check runs on launch. Android builds are excluded (APK updates stay manual). `scripts/build-windows.ps1` loads the key, builds NSIS + MSI with `createUpdaterArtifacts`, copies them to `dist/windows/`, writes `latest.json` and `SHA256SUMS.txt`. Release steps are in `docs/UPDATES.md`.
- Rolling local backups: Rust commands `backup_write/list/read/delete` keep the newest ten `wt-<ms>.json` snapshots in `<app data>/backups`, validate names, reject non-object JSON and files over 16 MB, and prune on write. The frontend snapshots after launch (newest older than 12 h) and after a session (older than an hour; Summary hook), and Settings → Backups lists, restores and deletes them. Snapshots include settings, progress, cycles, sets, streak, active session and paused sessions; `app.snapshot()` also backs export/import so the two paths cannot drift.
- Verified: `svelte-check` 0/0, `vite build` clean, `cargo test -p woodpecker` 5 passed (2 new backup-name tests), signed Windows build produced `Woodpecker Trainer_0.1.0_x64-setup.exe` with a valid `.sig` plus `latest.json`. Ran the release binary: an automatic 16 KB backup appeared in `%APPDATA%\org.woodpecker.trainer\backups` on the real profile.
- Desktop session parking: starting a new session now sets the previous one aside in `wt.v1` (`parked`, max 5) instead of overwriting it. Home lists paused sessions with Resume/Discard; Courses marks a chapter "Paused" and offers "Resume cycle N". A paused cycle keeps its index, attempts, `setKey`/`cycle` and target, so finishing it still records a `CycleRecord`; per-position timers restart on resume, so paused time never counts. A session whose first position was not touched is dropped rather than parked.
- Verified in the browser: Ten puzzles → Show solution → Speed round parked the first session; after a reload, Resume returned to position 2 with 1 attempt, and the untouched Speed round was dropped as intended. Store-level test: a 5-item cycle parked at 5/5 and resumed recorded cycle 1 with 5000 ms and next target 15000 ms (the 3 s/position floor). `svelte-check` 0/0, `vite build` clean.
- Android release build: arm64 APK signed with a repo-external keystore (RSA-4096, alias `woodpecker`) via `zipalign` + `apksigner` in `scripts/build-android.ps1 -Release`. Result: 8.02 MB, APK Signature Scheme v2 + v3 valid, `minSdk 24`, `targetSdk 37`, versionCode 1000. Keystore and password live in `%USERPROFILE%\.woodpecker` and are documented in `docs/ANDROID.md`; losing them means every installed copy must be reinstalled.
- Phone layout audit at 412×915 (Chromium device emulation, since no phone or emulator is attached): the bottom tab bar was rendering as a vertical stack because the sidebar's `nav { flex-direction: column }` also matched `<nav class="tabbar">`. Scoped the rule to `.sidebar nav` and set the tab bar to a row.
- Android-only polish: the Account card no longer shows a dead "Continue with Google" button (it explains that sign-in is desktop-only); mobile main padding includes `env(safe-area-inset-top)` for edge-to-edge WebViews; the move list no longer reserves 84 px when empty on phones.
- Verified: `svelte-check` 0 errors, frontend built into the APK, board geometry 384×384 with no horizontal overflow at 412 dp, signed APK installs are pending a real device.
- Next: bump to 0.2.0, publish the GitHub release with the signed installer + `latest.json` to activate updates, install the rebuilt signed APK on the phone when hardware is available (touch input, status-bar inset, and that a backup appears under Settings → Backups), then pick up the PWA data path.

**2026-12-06**

- Optional **Google-only sign-in** with Supabase. The desktop app opens the system browser, catches the OAuth redirect on an OS-assigned loopback port (`http://127.0.0.1:<port>/callback`), and exchanges the PKCE code in-app; the session is persisted and refreshed by supabase-js. New Rust commands `oauth_begin`, `oauth_wait`, `oauth_cancel` (3 tests) plus `tauri-plugin-opener`.
- The first build used a fixed port (8765), which failed on this machine because AnkiConnect owns it; the bind error was also mislabelled as a network error by the client's message mapping. The listener now asks the OS for a free port, and only genuine fetch failures map to the network message. Supabase accepts loopback redirects on any port, so no dashboard entry is needed.
- Two-way progress sync of puzzle progress, session history, cycle records, saved sets and streak days. The client merges before writing: latest `lastSeen` per position, unioned history/cycles/sets/streaks, local wins ties. Sync runs on sign-in, on demand (`Sync now`) and in the background after a session ends.
- Schema: `supabase/migrations/20261206000000_progress.sql` — one `public.progress` row per account, RLS with four owner-only policies, applied to project `fkwxjuzhupjxidyvvsds` (eu-west-2) and verified (`rls=true`, 4 policies).
- UI: Account panel in Settings (avatar/initials, email, sync state, Sync now, Sign out, setup hint when unconfigured) and an account chip in the sidebar footer. Board settings, installed packs and the in-flight session stay device-local.
- CSP now allows `https://*.supabase.co` and `https:` images (Google avatars); credentials live in gitignored `app/.env.local`, documented in `docs/AUTH.md`.
- Verified end to end on the desktop build: Google sign-in created `auth.users` + one Google identity, the first snapshot (16 KB) landed in `public.progress`, Settings showed the account with a last-synced time, and the session survived a page reload. `svelte-check` 0 errors, `vite build` clean, `cargo test -p woodpecker` green.
- Next: background sync check after a real training session; PWA sign-in (redirect flow) is still desktop-only.

**2026-11-24**

- Home: **New session** panel with pack selector, a searchable picker for all 70 Lichess motifs, rating band, position count and Start. Filtered drills call `sample_pack` with the pack's theme index; with no pack installed the panel falls back to the built-in sample.
- Saved sets: the current filters can be named and stored (`wt.v1`), replayed from Home, and deleted; they are included in progress export/import and cleared by "Clear all data".
- Stats: motif breakdown (top 12 by attempts) aggregating attempts and accuracy per Lichess motif via `puzzles_by_id` and the pack's theme tags.
- Board coordinates setting is now wired through Train → PuzzlePlayer → Board, with a toggle in Settings.
- Fixed mojibake in four Settings strings (em dash, ellipsis, middle dot).
- Windows installers built from the release profile: MSI (2.40 MiB) and NSIS setup (1.77 MiB). Silent install/uninstall smoke-tested: per-user install, Start Menu and Desktop shortcuts, version 0.1.0, app launches with the starter pack.
- Verified: `svelte-check` 0 errors, `vite build` clean, `cargo test --workspace` green. A CDP-driven UI pass checked the fork drill (5/5 puzzles tagged `fork`), saved-set replay, Stats motif rows, and the coordinates toggle (2 coordinate labels on, 0 off).
- Next: signed Android release APK; PWA data path.

**2026-11-23**

- Android toolchain on the Windows dev box: Temurin JDK 21, Android SDK command-line tools, platform 37 / build-tools 37 / platform-tools, NDK 27.2.12479018, Rust targets `aarch64-linux-android`, `armv7-linux-androideabi`, `x86_64-linux-android` (`i686` added by `tauri android init`).
- `npx tauri android init` generated `app/src-tauri/gen/android` (gitignored). Local network workaround: the JVM stalls on large `dl.google.com` downloads, so the generated Gradle files list the Aliyun Google Maven mirror first; the Gradle 9.6.1 wrapper zip was pre-seeded into `~/.gradle/wrapper/dists`.
- First test APK: arm64-v8a only, `minSdk 24`, `targetSdk 37`, debug-signed, 22.9 MB. Built with `CARGO_PROFILE_DEV_STRIP=symbols` so the Rust debug library ships without debug info (133 MB → 15 MB); without it the APK is ~140 MB.
- Android import: SAF pickers return `content://` URIs, which native code cannot open. Added `import_pack_base64` / `import_course_base64` commands plus a hidden `<input type="file">` path in Settings that reads the file in the web layer and sends base64 over IPC. Desktop keeps the native path dialog.
- Verified: `svelte-check` 0 errors, `vite build` clean, `cargo check -p woodpecker` clean, `aapt2 dump badging` reports `org.woodpecker.trainer` / arm64-v8a / MainActivity, `apksigner verify` reports a valid v2 signature.
- Next: install on the phone, check touch input and the small-screen layout, then set up a real release keystore and build a signed arm64 release APK.

**2026-11-21**

- Woodpecker cycles: every completed pass over a chapter is stored (number, items, solved, time, target, dates) and the next target is `max(0.6 × last time, 3 s/position)`; cycle 1 keeps the 12 s/position allowance. The factor is configurable in Settings (40–100%).
- Courses screen: per-chapter cycle number, live target, last-cycle result, `Start cycle N`, and a History panel with a time chart and table (solved, time, target, over/under). Example and text chapters no longer show a Start button.
- Summary: records the pass, shows target vs actual and the delta, and offers `Start cycle N+1 · <target>`. Ending a pass early records no cycle.
- Answer mode now defaults to **Full line**; Key move remains for book-style scoring.
- Failed position: after the solution is revealed the app shows "solution shown" and advances on its own (was: banner stayed on "line is playing out" until a click).
- Verified end to end with a 3-position course: cycle 1 (61 s vs 36 s target) and cycle 2 (2 s vs 37 s) recorded, cycle 3 target clamped to the 9 s floor, early end not recorded; the Courses history panel was checked with three seeded cycles (chart bars, targets, deltas).
- `svelte-check` 0 errors, `vite build` clean, `cargo test --workspace` green, shipping debug build has remote debugging disabled.

**2026-11-19**

- Rust: `wt-core` (16 tests), `wt-course` (5 tests + Woodpecker golden test), `wt-pack` (starter pack integration test).
- Data verified: starter pack = 19,999 puzzles / 70 themes / 90,063 theme links / 4.5 MB in 145 s.
- Woodpecker PGN: 1,168 games → 1,145 positions → 1,129 exercises in 11 chapters.
- Desktop: Tauri 2 commands for packs (`list`, `import`, `delete`, `themes`, `sample`, `by id`) and courses (`list`, `import`, `open`, `delete`), dialog plugin, capability.
- UI: Home quick train + spaced review (packs and book positions), Courses with chapter cycles (12 s/position target), trainer state machine, Stats, Settings with pack/course import and progress export.
- Checks: `svelte-check` 0 errors, `vite build` ≈155 kB JS, `cargo check -p woodpecker` clean.
- Desktop end-to-end (debug build): Settings lists the starter pack (19,999) and the Woodpecker course (1,129); key mode solved Exercise 1 as Rxh2+ / Kxh2 / Rh8# and auto-advanced; full-line mode accepted both solver moves; Summary and Stats recorded the results.
- `wt-pack` ignored integration test passes (71 s) including the new review lookup by id (order preserved, themes attached).
- Next: PWA data path, Android APK.

