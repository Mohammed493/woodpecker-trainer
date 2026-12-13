# UX & interaction spec

Version 1 · 2026-11-18

Principles: the board is the interface. One primary action per screen. No modal dialogs during solving.
Everything reachable with one thumb on mobile and one hand on a keyboard on desktop.

---

## 1. Navigation

```
Home ── Train ── Summary
 │       │
 │       └── Set up session (filters / course / review)
 ├── Library (Lichess filters, motifs)
 ├── Courses (Woodpecker + imported PGNs) ── Course ── Chapter ── Cycle
 ├── Lab (motif radar, name-the-motif quiz, weakness drill)
 ├── Stats (overview, motifs, calendar, leeches)
 └── Settings (board, training, data, about)
```

Desktop: left sidebar. Mobile: bottom tab bar (Home, Train, Courses, Lab, Stats, Settings).

---

## 2. Home

- **Continue** card: the active cycle or unfinished session, with progress and time.
- **Paused sessions** card: sessions set aside when another one started (up to five), each with
  Resume and Discard. A paused cycle is also reachable from its chapter in Courses.
- **Today** card: belt and progress to the next belt, the daily pattern (motif + *Solve 5*),
  and three quests with counters. The daily card reads "done" after a full solve today.
- **Quick start** buttons: *Train 10*, *Due review*, *Speed round* (ten positions),
  *Weakness drill*, *Pattern lab*.
- **Recent** list: last five sessions with accuracy and time.
- Empty state (first run): *Import puzzles* and *Import a PGN course*.

No account, no onboarding wizard longer than one screen.

---

## 3. Trainer screen

```
┌──────────────────────────────────────────────┐
│  ←  Cycle 3 · 41/222      12:34   ⏸  ⚙       │  top bar
├───────────────────────────────┬──────────────┤
│                               │  Move list   │
│                               │  Comments    │
│            BOARD              │  Motif chips │
│                               │  Source      │
│                               │              │
├───────────────────────────────┴──────────────┤
│  [ Hint ]        [ Show solution ]   [ Next ] │  action bar
└──────────────────────────────────────────────┘
```

Mobile: board on top (max width), comments in a collapsible sheet, action bar pinned to the bottom
with large targets (≥ 48 px).

Board:

- auto-oriented to the solver; flip button available.
- last move highlighted; check highlighted; coordinates optional.
- click-click and drag; tap a piece shows legal destinations as dots.
- promotion: inline picker over the promotion square.
- wrong move: red flash + shake, piece returns after 200 ms.
- correct move: sound + green flash; opponent reply animates after 250 ms.

---

## 4. Puzzle player state machine

```
        ┌──────────┐
        │  loading │
        └────┬─────┘
             ▼
      ┌─────────────┐   setup move exists
      │  setup      │──────────────► animating opponent move
      └──────┬──────┘
             ▼
      ┌─────────────┐   user moves, correct
      │  solving    │──────────────► playing continuation
      └──────┬──────┘
             │ wrong / give up
             ▼
      ┌─────────────┐
      │  failed     │── retry (optional) ──► solving
      └──────┬──────┘
             ▼
      ┌─────────────┐
      │  solved     │── next ──► loading
      └─────────────┘
```

State fields: `ply`, `attempts`, `first_move_ms`, `total_ms`, `hint_used`, `retry_used`.

Rules:

- Timer starts when the board is interactive (after the setup animation), stops on the first move.
  Total time keeps running until solved or skipped.
- Hint reveals the piece to move (1st hint) then the destination (2nd hint); each hint costs a
  rating/score penalty and marks the attempt.
- "Show solution" = fail, plays the line, still records the puzzle as seen.
- Key-move mode: after the first correct move, play the rest automatically with comments.
- Full-line mode: the user plays every solver move; wrong at any point fails the attempt.

Persistence: after each attempt, write `attempts` + `reviews`; sync the session cursor so closing
the app resumes at the same position. Starting another session parks the current one locally
instead of discarding it: per-position timers restart on resume, so paused time never counts,
and a cycle is recorded only after a full pass over every position.

---

## 5. Session summary

- Score: solved / attempted, first-try %, median time, total time.
- For cycles: total vs target, delta vs previous cycle, per-puzzle deltas table
  (faster/slower/failed), "start next cycle" primary action.
- Mistakes list with *Retry now* and *Add to review*.
- Chart: cycle times over time (small, sparkline-style).

---

## 6. Library / filters

Filter builder (all optional, live count):

- rating range (slider, default ±150 around user level)
- motif group → individual tags
- length: one move / short / long / very long
- phase: opening / middlegame / endgame
- outcome: mate / crushing / advantage / equality
- minimum popularity
- source: any pack

Saved filters become **sets**. Sets keep their filter (dynamic) or snapshot ids (fixed).

---

## 7. Courses

Course screen: cover-less list with level chips, exercise counts, cycle history.

Chapter screen: exercise grid (solved/unsolved/failed color), *Start cycle* / *Resume*.

Cycle setup: chapter or custom range, order (book order / shuffled), mode (key move / full line),
timer on/off, target (auto or manual).

---

## 8. Stats

- Overview: puzzles solved, accuracy, median time, rating estimate, streak, heatmap, belt and
  today's counters.
- Motifs: bar list sorted by weakness (accuracy × speed), tap → train that motif.
- Speed: time-to-first-move trend, per motif.
- Leeches: failed ≥ 3 times.
- Cycle history: table + chart per set.

Pattern Lab (own tab):

- Motif radar: six most-trained tactical motifs; radius is accuracy, so the outer edge is where
  you miss more. Labels use pretty names, and the weakest three are listed in words.
- Name the motif: a sampled position (after its setup move, read-only board) with four motif
  buttons from the position's own tags plus distractors. Answer reveals every correct tag and
  the running score. No timer; *Next position* only after answering.
- *Drill weakest* starts a weakness session without leaving the tab.

Charts are plain SVG, responsive, with accessible tables behind a toggle.

---

## 9. Settings

| Group | Options |
|---|---|
| Board | piece set, board theme, coordinates, animation speed, sounds, brightness |
| Training | key-move vs full-line, retry policy, hint policy, auto-next delay, timer visibility |
| Data | packs, import PGN, import a shared PGN link, import Lichess DB, export/import progress, clear data |
| About | licenses, credits, Lichess donation link, app version |

---

## 10. Keyboard (desktop)

| Key | Action |
|---|---|
| `←` / `→` | previous / next puzzle |
| `F` | flip board |
| `H` | hint |
| `S` | show solution |
| `Space` | next (in summary/review) |
| `1`–`8` | promote to piece |
| `Esc` | close sheet / cancel selection |
| `?` | shortcuts overlay |

---

## 11. Accessibility

- All actions reachable by keyboard; visible focus rings.
- Board squares announced as coordinates; pieces as "white knight e5".
- Respect `prefers-reduced-motion` (no animations).
- Minimum contrast 4.5:1 for text, 3:1 for UI.
- Touch targets ≥ 44 px; board squares never below 36 px on phones.

---

## 12. Performance budgets

| Action | Budget |
|---|---|
| App start (native) | < 1.5 s |
| Next puzzle (pack) | < 50 ms |
| Legal move overlay | < 16 ms |
| Session save | < 10 ms, async |
| Pack build (250k) | < 3 min |
| PWA first load (cached) | < 2 s |
