# Stockfish explanations

When a move is rejected, the trainer asks a bundled Stockfish why. It says what
the move allows, what was stronger, and how far the evaluation moved. This is
the v2 "why was my move wrong" feature; it needs no network and no account.

## The engine

`app/public/engine/` holds Stockfish 19, **lite single-threaded** WASM
(28 KB JS + 1.8 MB WASM). See the README there for provenance, hashes and how to
upgrade.

That build was chosen because it:

- runs without `SharedArrayBuffer`, so it needs no COOP/COEP headers and works in
  the Tauri webview, Android WebView and a plain static PWA host;
- is small enough to ship inside the APK and the installer instead of downloading
  the engine at first use;
- is still far stronger than any human, which is all an explanation needs.

The full build is ~94 MB of WASM (large embedded network) and would dominate the
app size for no practical gain here.

## How it is used

`app/src/lib/engine.ts` owns a single Web Worker and speaks UCI to it. Analyses
are serialised, cached per position and budget (80 entries), and each search is
bounded by depth *and* wall clock:

| Call | Budget |
|---|---|
| Position before the move | `depth 16`, `movetime 1200` |
| Position after the played move | `depth 16`, `movetime 900` |

The score is normalised to the solver's point of view before anything is
compared (`fromSide`). Mate scores are mapped to a large centipawn value so the
same thresholds work for both.

The explanation (`explainWrong`) compares the two points of view and reports, in
order of severity:

1. the move allows mate (and in how many);
2. the move throws away a forced mate;
3. a swing of 250 cp or more — blunder;
4. 120 cp — mistake;
5. 60 cp — inaccuracy;
6. otherwise the move is about as strong as the book line, and the text says so
   instead of pretending it lost.

The refutation is the engine's first reply, written as a scoresheet move
(`44…Ke7`).

The engine is only loaded on the first rejected move (or when the engine toggle
is on and the explanation is requested), never at startup.

## In the player

- **Failed position**: the solution plays out, then the panel shows
  `Asking Stockfish…`, then the headline and the evaluation line. The position is
  held for 6.5 s (or `auto-next`, whichever is longer) so the text can be read;
  **Next** skips it. The hold is capped at 10 s even if the engine is stuck.
- **Setting**: *Settings → Training → Stockfish explanations* (on by default).
  Turning it off never starts the worker.
- If the engine cannot start (CSP, old webview, corrupt file), the feature hides
  itself and the plain "Not quite" banner stays.

## CSP

WASM compilation needs `'wasm-unsafe-eval'` in `script-src`; the worker itself
needs `worker-src 'self'`. Both are set in `app/src-tauri/tauri.conf.json`.
Removing `'wasm-unsafe-eval'` produces:

```
CompileError: WebAssembly.instantiateStreaming(): ... violates the following
Content Security Policy directive: "script-src 'self'"
```

## Verification

With the dev server running (`npm run dev`), the module can be exercised from the
browser console — Vite serves the TypeScript directly:

```js
const m = await import('/src/lib/engine.ts');
await m.stockfish.analyse('rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', {
  depth: 12,
  movetime: 800,
}); // best: e2e4

await m.explainWrong({
  fen: 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1',
  playedUci: 'g2g4',
  bookUci: 'e2e4',
  solver: 'white',
}); // mistake, 1…d5 refutation, +0.3 -> -1.3
```

To check the production CSP, serve `app/dist` with the exact header from
`tauri.conf.json` and run a worker that posts `uci` / `go depth 8`; it must answer
`bestmove`. The same page without `'wasm-unsafe-eval'` must fail with the
`CompileError` above.

## Limits and next steps

- Single-threaded, so a phone takes about 1–3 s per explanation; the budgets keep
  that bounded.
- The engine can prefer a move the book does not play. Explanations are worded
  against the book move, and only claim a loss when the evaluation actually
  drops.
- Alternative-move *acceptance* is deliberately not implemented: Woodpecker
  cycles score exact recall of the line, so a "good but different" move still
  counts as a miss. The explanation is where that nuance belongs.
- Explanations are English only, like the rest of the UI.
