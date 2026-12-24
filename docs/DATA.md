# Data model & import rules

Version 1 · 2026-11-18

Two kinds of input, one training model.

---

## 1. Unified training model

Every trainable position, whatever its source, is reduced to:

```
fen            position at the start of the puzzle
setup_uci      optional move played automatically before the solver moves
solution_uci   ordered UCI moves, starting with the solver's first move
solver_color   side the user plays
```

Rules:

- **Lichess:** `fen` is the position *before the opponent's setup move*; `setup_uci = moves[0]`;
  `solution_uci = moves[1..]`; `solver_color` = opposite of `fen` side to move.
- **Book/PGN:** `fen` is the puzzle position; `setup_uci = None`; `solution_uci` = mainline;
  `solver_color` = `fen` side to move.

During solving, moves alternate. The user plays the moves at even indices of `solution_uci`
(0, 2, 4 …); odd indices are auto-played. Validation compares the user's move to the expected UCI.

**Scoring mode**

| Mode | Requirement |
|---|---|
| Full line (default) | every solver move until the end |
| Key move | first solver move only; rest auto-played with comments |

Wrong move → fail (optionally one retry), reveal, enqueue for review.

---

## 2. Lichess pack

### 2.1 Source facts

The En Croissant `.db3` is a subset of the official Lichess dump:

```sql
puzzles(id, fen, moves, rating, rating_deviation, popularity, nb_plays)
themes(id, name)
puzzle_themes(puzzle_id, theme_id)
```

5,751,400 puzzles · 70 themes · 26M theme links · ratings 399–3317.

### 2.2 Pack schema (version 1)

```sql
PRAGMA user_version = 1;

CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT);
-- schema_version, source, source_mtime, preset, filters_json, built_at, app_min_version

CREATE TABLE puzzles(
  id          INTEGER PRIMARY KEY,   -- lichess puzzle id
  fen         TEXT NOT NULL,
  moves       TEXT NOT NULL,         -- as published, includes setup move
  rating      INTEGER NOT NULL,
  rd          INTEGER NOT NULL,
  popularity  INTEGER NOT NULL,
  plays       INTEGER NOT NULL
);

CREATE TABLE themes(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE);

CREATE TABLE puzzle_themes(
  puzzle_id INTEGER NOT NULL,
  theme_id  INTEGER NOT NULL,
  rating    INTEGER NOT NULL,       -- denormalized for covering index
  PRIMARY KEY(theme_id, puzzle_id)
) WITHOUT ROWID;

CREATE INDEX ix_theme_rating ON puzzle_themes(theme_id, rating, puzzle_id);
CREATE INDEX ix_puzzle_rating ON puzzles(rating);

CREATE TABLE theme_bands(theme_id INTEGER, band INTEGER, n INTEGER, PRIMARY KEY(theme_id, band));
-- band = rating / 50
```

### 2.3 Presets

| Preset | Target rows | Est. size | Filters |
|---|---|---|---|
| `starter` | 20,000 | ~4 MB | popularity ≥ 90, plays ≥ 300, rd ≤ 75, rating 600–2200 |
| `standard` | 250,000 | ~40 MB | popularity ≥ 80, plays ≥ 100, rd ≤ 100, rating 600–2400 |
| `full` | all | ~1.0 GB | none |

Selection for `starter`/`standard`:

1. **Rare-theme pass** — include every quality-filtered puzzle for themes with < 3,000 matches
   (under-promotion, en passant, rare mates), so drills exist for them.
2. **Quota fill** — round-robin over rating bands (200-point) × primary motif group until the
   target is reached; within a band, sample by stable hash of the id for reproducibility.
3. Always include `mateIn1`/`mateIn2` coverage at every band.

Output is deterministic for a given source file + preset (`seed` in `meta`).

### 2.4 Runtime sampling

```
band  = rating / 50 (weighted around user level)
n     = theme_bands[theme][band]
k     = random in [0, n)
rows  = SELECT p.* FROM puzzle_themes t JOIN puzzles p ON p.id = t.puzzle_id
        WHERE t.theme_id = ? AND t.rating BETWEEN band*50 AND band*50+49
        ORDER BY t.rating LIMIT 50 OFFSET k
```

Served from the covering index; target < 10 ms. Results are cached per session
(no repeats until the filter's pool is exhausted).

---

## 3. Course (PGN) import

### 3.1 Chapter mapping (Woodpecker file, verified)

| White tag | Chapters | Positions | Role |
|---|---|---|---|
| `1) Introduction` | 10 | 3 | examples |
| `2) Summary Of Tactical Motifs` | 17 | 13 | examples (duplicates of exercises) |
| `3) Instructions` | 9 | 0 | text |
| `4) Easy Exercises` | 223 | 222 | exercises |
| `5.1 … 5.3) Intermediate Exercises I` | 254 | 254 | exercises |
| `6.1 … 6.2) Intermediate Exercises I` | 255 | 255 | exercises |
| `7) Intermediate Exercises III` | 255 | 254 | exercises |
| `8) Advanced Exercises` | 145 | 144 | exercises |

Notes:

- Exercise numbering is continuous 1–1128; Intermediate contains **`Exercise 690a`**, an extra
  position sharing 690's FEN. Total parsed exercises: **1,129** (book states 1,128).
- Chapters 1 and 2 reuse positions from the exercise sections — keep them as `examples`, exclude
  from training sets.
- The `✔` glyph (U+2714) is unreliable: 943 games have it on the mainline, 23 have several, 202 have
  none. **Never use it to determine the answer.** Store the positions of checkmarks only as display
  markers.

### 3.2 Extraction rules

- One game → one item. Skip games without `FEN`.
- `White` tag → chapter name; `Black` tag → exercise name (`Exercise 12`, `Fork`, …).
- Mainline only for the solution; keep the whole movetext (comments + variations) as `pgn_text`
  for the solution viewer.
- Comments: the comment attached after each move belongs to that move; comments before the first
  move become the item's preamble (usually the source citation).
- Drop Chessable null moves (`Z0`) — they only occur in non-FEN informational chapters.
- Source line detection: the first comment often contains
  `"N. White – Black, Event Year"`. Extract it into `source_ref` when present.
- Level: `Easy` / `Intermediate` / `Advanced` from the chapter name.
- `key_ply` = 0 for all exercises (first move is the answer), per the book's own scoring rule.

### 3.3 Stored form

```
chapters(id, course_id, name, ord, level, kind)          -- kind: text | examples | exercises
items(id, source_kind='course', chapter_id, ord,
      fen, setup_uci, solution_uci, pgn_text, comment, source_ref)
```

Course export (`.wcourse`) is the same tables in a standalone SQLite file, so a set can be shared
without sharing the book's text beyond what the user imported.

### 3.5 PGN export

**Export PGN** in Courses rebuilds one PGN from the open course: `Event` = course name,
`White` = chapter (the importer's chapter key), `Black` = exercise name, and `SetUp`/`FEN` point at
the position after the automatic setup move (for a Woodpecker course that is the exercise itself).
The mainline is written from `solution_san` when it is present, otherwise each UCI move is replayed
through `wt-core`; per-ply comments follow their move. Because every rule matches the parser in
§3.2, the export imports back into the same chapters and exercise names.

Settings → **Import link** accepts an `https://` URL instead of a file. The download runs in Rust
(`import_course_url`, `ureq`, 20 s timeout, 5 MB cap) rather than the web view, so hosts without
CORS headers work; it then follows the same `install_course` path as a picked file. The browser
build hides this action because it has no course store.

### 3.4 Golden test expectations

- Parse the Woodpecker PGN → 1,168 games, **1,145 with FEN**, 8 exercise chapters + 2 example chapters.
- Exercise 1: FEN `r6r/1pp3k1/1b6/p2P1p2/P1N1pn2/2P2PP1/BP5P/4RR1K b - - 0 1`,
  mainline `Rxh2+ Kxh2 Rh8#`, comment contains "Carl Hamppe – Wilhelm Steinitz, Vienna 1860".
- Exercise 222 is the last Easy item; Exercise 1128 the last Advanced item.
- All 1,145 mainlines must replay legally (`shakmaty`).

---

## 4. Motif taxonomy

The 70 Lichess tags are grouped for UI and for balanced sampling.

| Group | Tags |
|---|---|
| **Fork & double attack** | `fork` |
| **Line tactics** | `pin`, `skewer`, `discoveredAttack`, `discoveredCheck`, `doubleCheck`, `xRayAttack` |
| **Deflection & decoys** | `deflection`, `attraction`, `clearance`, `interference`, `sacrifice` |
| **Loose pieces** | `hangingPiece`, `trappedPiece`, `capturingDefender` |
| **Quiet & in-between** | `quietMove`, `intermezzo`, `zugzwang` |
| **Pawns & promotion** | `promotion`, `underPromotion`, `enPassant`, `advancedPawn`, `castling` |
| **King attack** | `kingsideAttack`, `queensideAttack`, `exposedKing`, `attackingF2F7` |
| **Mating patterns** | `mate`, `mateIn1`…`mateIn5`, `backRankMate`, `smotheredMate`, `arabianMate`, `anastasiaMate`, `balestraMate`, `blindSwineMate`, `bodenMate`, `cornerMate`, `dovetailMate`, `doubleBishopMate`, `hookMate`, `killBoxMate`, `morphysMate`, `operaMate`, `pillsburysMate`, `triangleMate`, `vukovicMate` |
| **Endgames** | `endgame`, `pawnEndgame`, `bishopEndgame`, `knightEndgame`, `rookEndgame`, `queenEndgame`, `queenRookEndgame` |
| **Phase** | `opening`, `middlegame` |
| **Length / outcome / quality (meta)** | `oneMove`, `short`, `long`, `veryLong`, `crushing`, `advantage`, `equality`, `defensiveMove`, `master`, `masterVsMaster`, `superGM` |

A puzzle has one **primary group** (priority order above, rare groups first) used for balanced
pack sampling; all tags remain available as filters.

---

## 5. Sizing

Measured averages: FEN 52–68 B, moves 19–29 B. With 4.5 theme links per puzzle:

| Pack | Rows | Raw data | SQLite file (est.) |
|---|---|---|---|
| starter | 20k | ~2.5 MB | 4–6 MB |
| standard | 250k | ~30 MB | 40–55 MB |
| full | 5.75M | ~700 MB | 1.0–1.2 GB |

Packs are built once and never mutated; the user DB references pack ids but snapshots every
training item, so a pack upgrade cannot corrupt progress.

---

## 6. Local backups

- `wt.v1` in localStorage is the live store.
- Inside the Tauri shell (desktop and Android) the app also writes the full snapshot to
  `<app data>/backups/wt-<milliseconds>.json` after launch when the newest snapshot is older
  than 12 hours, and after a session when the newest is older than an hour.
- The newest 10 files are kept. The backend accepts only `wt-<digits>.json`, rejects JSON that
  is not an object and files over 16 MB, and prunes older snapshots on every write.
- Settings → Backups lists date and size and offers Restore, Delete and Back up now.
- Snapshots include settings, progress, history, cycles, saved sets, streak days, the per-day
  quest journal, the active session and paused sessions. They are device-local and independent of
  Supabase sync.
- The journal (`{ "YYYY-MM-DD": { attempts, solved, clean, reviews } }`, last 90 days) is
  deliberately **not** synced: merging two devices' counters would double-count the same day.
  Quests and the daily pattern therefore reset at local midnight on each device independently, and
  the belt is derived from the synced `solvedTotal`.
- Restore replaces local state and calls `save()`; the next sync merges the restored state with
  the account snapshot.

## 7. Cloud sync of courses and sessions

Imported courses are stored on disk as `.wcourse` SQLite files and are included in the optional
private Supabase snapshot (`public.progress.data.courses`) so a signed-in phone gets the same
Woodpecker chapters, exercises, comments and preamble as the desktop app. Each entry carries
the parsed course (`name`, `source`, chapters and items) plus `modifiedAt`, the course file's
modification time. Sync matches courses by lower-cased title and keeps the newer timestamp;
installing a remote course writes a `.wcourse` file and restores that timestamp so two devices
converge without re-uploading unchanged files. No schema migration is needed because courses
live inside the existing JSONB `data` column. Installed Lichess packs remain device-local:
they are large third-party databases and are never uploaded.

The snapshot also carries the active session (`session`, `sessionUpdatedAt`) and paused
sessions (`parked`, plus a `parkedRemoved` tombstone map). The active session is the side with
the newest `sessionUpdatedAt`; a finish or discard stores `null` with a fresh timestamp so the
clear reaches other devices. Paused sessions merge by id, ignore ids newer in `parkedRemoved`,
and keep the newest five. Each session embeds its own puzzles (FEN, solution line, comments,
preamble), so resuming works before or without the matching course file.
