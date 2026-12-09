<script lang="ts">
  import { onDestroy } from 'svelte';
  import Board from './board/Board.svelte';
  import { applyUci, inCheck, isPromotion, legalDests, moveList, sideToMove } from './chess';
  import { explainWrong, type WrongReport } from './engine';
  import { formatMs } from './format';
  import { playSound } from './sound';
  import type { Attempt, Outcome, Puzzle } from './types';

  interface Props {
    puzzle: Puzzle;
    mode: 'key' | 'full';
    showTimer: boolean;
    sound: boolean;
    animationMs: number;
    autoNextMs: number;
    coordinates: boolean;
    /** Explain wrong moves with Stockfish; off skips loading the engine. */
    engine: boolean;
    index: number;
    total: number;
    onresult: (attempt: Attempt) => void;
    onnext: () => void;
  }

  let {
    puzzle,
    mode,
    showTimer,
    sound,
    animationMs,
    autoNextMs,
    coordinates,
    engine,
    index,
    total,
    onresult,
    onnext,
  }: Props = $props();

  type Phase = 'intro' | 'solving' | 'reply' | 'solved' | 'failed';

  const solver = $derived(puzzle.setup ? opposite(sideToMove(puzzle.fen)) : sideToMove(puzzle.fen));
  const startFen = $derived.by(() => {
    try {
      return puzzle.setup ? applyUci(puzzle.fen, puzzle.setup).fen : puzzle.fen;
    } catch {
      return puzzle.fen;
    }
  });

  let phase = $state<Phase>('intro');
  let boardFen = $state('');
  let lastMove = $state<[string, string] | null>(null);
  let ply = $state(0);
  let elapsedMs = $state(0);
  let firstMoveMs = $state<number | null>(null);
  let hints = $state(0);
  let retries = $state(0);
  let refresh = $state(0);
  let wrongFlash = $state(false);
  let pendingPromotion = $state<{ from: string; to: string } | null>(null);
  let alreadyRecorded = $state(false);
  let playing = $state(false);
  /** True once a failed position has finished revealing the solution. */
  let revealed = $state(false);
  /** Stockfish's explanation of the rejected move, once it arrives. */
  let report = $state<WrongReport | null>(null);
  let analysing = $state(false);
  let lastWrong = $state<{ fen: string; played: string; book: string } | null>(null);
  /** Bumped on reset so a late analysis never lands on the next puzzle. */
  let analysisGeneration = 0;

  let timers: ReturnType<typeof setTimeout>[] = [];
  let tick: ReturnType<typeof setInterval> | null = null;

  const dests = $derived.by(() =>
    phase === 'solving' ? legalDests(boardFen, solver) : new Map<string, string[]>(),
  );
  const canMove = $derived(phase === 'solving' && !playing ? solver : null);
  const checkColor = $derived(phase === 'solving' || phase === 'reply' ? inCheck(boardFen) : null);
  const played = $derived(moveList(startFen, puzzle.solution.slice(0, ply)));
  const hintShapes = $derived.by(() => {
    if (hints === 0 || phase !== 'solving') return [];
    const move = puzzle.solution[ply];
    if (!move) return [];
    const shapes: { orig: string; brush?: string }[] = [{ orig: move.slice(0, 2), brush: 'green' }];
    if (hints >= 2) shapes.push({ orig: move.slice(2, 4), brush: 'blue' });
    return shapes;
  });

  function opposite(side: 'white' | 'black'): 'white' | 'black' {
    return side === 'white' ? 'black' : 'white';
  }

  function after(ms: number, fn: () => void): void {
    timers.push(setTimeout(fn, ms));
  }

  function clearTimers(): void {
    for (const t of timers) clearTimeout(t);
    timers = [];
    if (tick) {
      clearInterval(tick);
      tick = null;
    }
  }

  function reset(keepStats = false): void {
    clearTimers();
    analysisGeneration += 1;
    phase = 'intro';
    ply = 0;
    boardFen = puzzle.fen;
    lastMove = null;
    hints = 0;
    pendingPromotion = null;
    wrongFlash = false;
    playing = false;
    alreadyRecorded = false;
    revealed = false;
    report = null;
    analysing = false;
    lastWrong = null;
    elapsedMs = 0;
    firstMoveMs = null;
    if (!keepStats) {
      retries = 0;
    }
    if (puzzle.setup) {
      after(420, playSetup);
    } else {
      beginSolving();
    }
  }

  function playSetup(): void {
    const setup = puzzle.setup;
    if (!setup) {
      beginSolving();
      return;
    }
    try {
      const applied = applyUci(boardFen, setup);
      boardFen = applied.fen;
      lastMove = [setup.slice(0, 2), setup.slice(2, 4)];
      playSound('move', sound);
    } catch {
      /* invalid setup: leave the board as is */
    }
    beginSolving();
  }

  function beginSolving(): void {
    phase = 'solving';
    startClock();
  }

  function startClock(): void {
    if (tick) return;
    tick = setInterval(() => {
      elapsedMs += 100;
    }, 100);
  }

  function stopClock(): void {
    if (tick) {
      clearInterval(tick);
      tick = null;
    }
  }

  function onBoardMove(from: string, to: string): void {
    if (phase !== 'solving' || playing) return;
    if (firstMoveMs === null) firstMoveMs = elapsedMs;
    if (isPromotion(boardFen, from, to)) {
      pendingPromotion = { from, to };
      return;
    }
    submit(from, to);
  }

  function submit(from: string, to: string, promotion?: string): void {
    pendingPromotion = null;
    const uci = from + to + (promotion ?? '');
    const expected = puzzle.solution[ply];
    if (uci !== expected) {
      failMove(uci);
      return;
    }
    advance(uci);
    if (ply >= puzzle.solution.length) {
      solved();
      return;
    }
    if (mode === 'key') {
      autoplay(true);
    } else {
      phase = 'reply';
      after(Math.max(160, animationMs), opponentReply);
    }
  }

  function advance(uci: string): void {
    const applied = applyUci(boardFen, uci);
    boardFen = applied.fen;
    lastMove = [uci.slice(0, 2), uci.slice(2, 4)];
    ply += 1;
    if (applied.checkmate) playSound('solved', sound);
    else playSound(applied.san.includes('x') ? 'capture' : 'move', sound);
  }

  function opponentReply(): void {
    // A failure can cancel the pending reply; never resurrect it then.
    if (phase !== 'reply') return;
    if (ply >= puzzle.solution.length) {
      phase = 'solving';
      return;
    }
    advance(puzzle.solution[ply]);
    phase = ply >= puzzle.solution.length ? 'solved' : 'solving';
    if (phase === 'solved') solved();
  }

  /** Play out the rest of the line (key-move mode or "show solution"). */
  function autoplay(solvedByUser: boolean, onDone?: () => void): void {
    playing = true;
    const step = (): void => {
      if (ply >= puzzle.solution.length) {
        playing = false;
        if (solvedByUser) solved();
        onDone?.();
        return;
      }
      advance(puzzle.solution[ply]);
      after(Math.max(220, animationMs + 120), step);
    };
    after(Math.max(220, animationMs + 120), step);
  }

  function failMove(playedUci: string): void {
    playSound('wrong', sound);
    wrongFlash = true;
    refresh = -refresh - 1; // force a redraw, toggling the shake class
    after(220, () => {
      wrongFlash = false;
    });
    fail('failed', playedUci);
  }

  function fail(reason: Outcome, playedUci?: string): void {
    if (phase === 'solved') return;
    stopClock();
    phase = 'failed';
    record('failed');
    playing = true;
    const settled = requestExplanation(playedUci);
    // Reveal the remaining moves so the position is never left hanging, then move
    // on like a solved position instead of waiting for a click. Hold the position
    // until the engine has had its say, so the explanation can be read — but never
    // longer than a few seconds, even if the engine is slow or stuck.
    const cap = new Promise<void>((resolve) => {
      after(10_000, resolve);
    });
    after(520, () => {
      autoplay(false, () => {
        revealed = true;
        playing = false;
        void Promise.race([settled, cap]).finally(() => {
          const wait = report ? Math.max(6500, autoNextMs) : Math.max(1400, autoNextMs);
          after(wait, onnext);
        });
      });
    });
    void reason;
  }

  /** Ask Stockfish about the rejected move in the background. */
  function requestExplanation(playedUci?: string): Promise<void> {
    report = null;
    lastWrong = null;
    if (!engine || !playedUci) return Promise.resolve();
    const book = puzzle.solution[ply];
    if (!book) return Promise.resolve();
    lastWrong = { fen: boardFen, played: playedUci, book };
    return explain(lastWrong.fen, lastWrong.played, lastWrong.book);
  }

  function explain(fen: string, played: string, book: string): Promise<void> {
    const generation = analysisGeneration;
    analysing = true;
    return explainWrong({ fen, playedUci: played, bookUci: book, solver })
      .then((result) => {
        if (generation === analysisGeneration) report = result;
      })
      .catch(() => {
        // Engine unavailable (or too slow): keep the plain "not quite" banner.
      })
      .finally(() => {
        if (generation === analysisGeneration) analysing = false;
      });
  }

  /** Retry after a failed analysis, or explain without waiting for the auto-run. */
  function why(): void {
    if (!lastWrong || analysing) return;
    void explain(lastWrong.fen, lastWrong.played, lastWrong.book);
  }

  function solved(): void {
    if (phase === 'solved') return;
    stopClock();
    phase = 'solved';
    playing = false;
    playSound('solved', sound);
    record('solved');
    const wait = Math.max(0, autoNextMs);
    after(wait, onnext);
  }

  function record(outcome: Outcome): void {
    if (alreadyRecorded) return;
    alreadyRecorded = true;
    onresult({
      puzzleId: puzzle.id,
      outcome,
      ms: elapsedMs,
      firstMoveMs,
      hints,
      retries,
      at: Date.now(),
    });
  }

  function giveUp(): void {
    if (phase === 'solved' || phase === 'failed') return;
    fail('failed');
  }

  function retry(): void {
    retries += 1;
    reset(true);
  }

  function hint(): void {
    if (phase !== 'solving' && phase !== 'reply') return;
    hints += 1;
  }

  $effect(() => {
    // Restart whenever the parent hands us a different puzzle.
    const id = puzzle.id;
    void id;
    reset();
    return clearTimers;
  });

  onDestroy(clearTimers);
</script>

<div class="player">
  <div class="board-wrap" class:flash-wrong={wrongFlash}>
    <Board
      fen={boardFen || puzzle.fen}
      orientation={solver}
      {dests}
      {lastMove}
      {animationMs}
      {coordinates}
      check={checkColor}
      color={canMove}
      shapes={hintShapes}
      refresh={refresh}
      onmove={onBoardMove}
    />

    {#if pendingPromotion}
      <div class="promotion" role="dialog" aria-label="Choose a promotion piece">
        {#each ['q', 'r', 'b', 'n'] as piece}
          <button
            class="promo"
            onclick={() => submit(pendingPromotion!.from, pendingPromotion!.to, piece)}>{piece.toUpperCase()}</button
          >
        {/each}
        <button class="promo cancel" onclick={() => (pendingPromotion = null)}>✕</button>
      </div>
    {/if}
  </div>

  <div class="side">
    <div class="meta">
      <span class="chip">
        {puzzle.source === 'book' ? 'Book' : 'Lichess'}
        {#if puzzle.rating}· {puzzle.rating}{/if}
      </span>
      <span class="chip">{index + 1} / {total}</span>
      {#if showTimer}
        <span class="chip timer" class:over={puzzle.rating !== undefined && elapsedMs > 20_000}>
          {formatMs(elapsedMs)}
        </span>
      {/if}
      {#if solver === 'black'}
        <span class="chip">Black to move</span>
      {:else}
        <span class="chip">White to move</span>
      {/if}
    </div>

    {#if puzzle.name}
      <h2 class="name">{puzzle.name}</h2>
    {/if}

    {#if puzzle.themes.length}
      <div class="chips">
        {#each puzzle.themes.slice(0, 5) as theme}
          <span class="motif">{theme}</span>
        {/each}
      </div>
    {/if}

    <ol class="moves">
      {#each played as row}
        <li>{row}</li>
      {/each}
      {#if phase === 'solving' || phase === 'reply'}
        <li class="pending">…</li>
      {/if}
    </ol>

    {#if phase === 'failed'}
      <p class="banner bad">
        {revealed ? 'Not quite — solution shown.' : 'Not quite. The line is playing out.'}
      </p>
      {#if analysing}
        <p class="banner hint">Asking Stockfish…</p>
      {:else if report}
        <div
          class="banner why"
          class:why-bad={report.tone === 'bad'}
          class:why-warn={report.tone === 'warn'}
        >
          <strong>{report.headline}</strong>
          <span>{report.detail}</span>
        </div>
      {/if}
    {:else if phase === 'solved'}
      <p class="banner good">Solved in {formatMs(elapsedMs)}</p>
    {:else if hints > 0}
      <p class="banner hint">
        Hint {hints}: {hints === 1 ? 'piece to move' : 'destination'} highlighted on the board
      </p>
    {/if}

    <div class="actions">
      {#if phase === 'solving' || phase === 'reply'}
        <button class="btn ghost" onclick={hint} disabled={hints >= 2}>Hint {hints}/2</button>
        <button class="btn ghost" onclick={giveUp}>Show solution</button>
      {:else if phase === 'failed'}
        <button class="btn" onclick={retry}>Retry</button>
        <button class="btn primary" onclick={onnext}>Next</button>
        {#if engine && lastWrong && !report && !analysing}
          <button class="btn ghost" onclick={why}>Explain with Stockfish</button>
        {/if}
      {:else if phase === 'solved'}
        <button class="btn" onclick={onnext}>Next</button>
      {:else}
        <button class="btn ghost" disabled>Get ready…</button>
      {/if}
    </div>
  </div>
</div>

<script lang="ts" module>
</script>

<style>
  .player {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(260px, 340px);
    gap: 24px;
    align-items: start;
  }

  .board-wrap {
    position: relative;
    max-width: min(100%, 72vh);
    margin-inline: auto;
    width: 100%;
  }

  .board-wrap.flash-wrong :global(.cg-host) {
    outline: 2px solid var(--bad);
    outline-offset: 3px;
  }

  .promotion {
    position: absolute;
    inset: 0;
    display: grid;
    place-content: center;
    grid-auto-flow: column;
    gap: 8px;
    background: rgb(8 10 14 / 72%);
    border-radius: 10px;
  }

  .promo {
    width: 56px;
    height: 56px;
    font-size: 24px;
    font-weight: 700;
    border-radius: 12px;
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--text);
    cursor: pointer;
  }

  .promo.cancel {
    font-size: 16px;
  }

  .side {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-width: 0;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chip {
    font-size: 12px;
    padding: 4px 8px;
    border-radius: 999px;
    background: var(--panel);
    border: 1px solid var(--line);
    color: var(--muted);
  }

  .chip.timer {
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }

  .chip.over {
    border-color: var(--bad);
    color: var(--bad);
  }

  .name {
    font-size: 20px;
    margin: 0;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .motif {
    font-size: 12px;
    padding: 3px 8px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    color: var(--accent);
  }

  .moves {
    list-style: none;
    margin: 0;
    padding: 10px 12px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 10px;
    min-height: 84px;
    max-height: 220px;
    overflow: auto;
    font-variant-numeric: tabular-nums;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 14px;
  }

  .moves .pending {
    color: var(--muted);
  }

  .banner {
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    font-size: 14px;
  }

  .banner.bad {
    background: color-mix(in srgb, var(--bad) 16%, transparent);
    color: var(--bad);
  }

  .banner.good {
    background: color-mix(in srgb, var(--good) 16%, transparent);
    color: var(--good);
  }

  .banner.hint {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    color: var(--accent);
  }

  .banner.why {
    display: grid;
    gap: 4px;
    background: color-mix(in srgb, var(--good) 12%, transparent);
    border-left: 3px solid var(--good);
    color: var(--text);
  }

  .banner.why.why-warn {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    border-left-color: var(--accent);
  }

  .banner.why.why-bad {
    background: color-mix(in srgb, var(--bad) 14%, transparent);
    border-left-color: var(--bad);
  }

  .banner.why span {
    font-size: 13px;
    color: var(--muted);
  }

  .actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  @media (max-width: 900px) {
    .player {
      grid-template-columns: minmax(0, 1fr);
      gap: 14px;
    }

    .board-wrap {
      max-width: 100%;
    }

    .moves {
      min-height: 48px;
      max-height: 150px;
    }
  }
</style>
