<script lang="ts">
  import Board from '../board/Board.svelte';
  import { app, isTacticalTheme } from '../stores.svelte';
  import { SAMPLE_PUZZLES } from '../sample';
  import { applyUci, sideToMove } from '../chess';
  import { COMMON_MOTIFS } from '../daily';
  import { prettyTheme, percent, shuffle } from '../format';
  import type { Puzzle } from '../types';

  interface Quiz {
    puzzle: Puzzle;
    fen: string;
    orientation: 'white' | 'black';
    answer: string;
    answers: string[];
    options: string[];
  }

  // --- motif radar ----------------------------------------------------------
  function ringPoints(count: number, center: number, radius: number): string {
    const points: string[] = [];
    for (let i = 0; i < count; i += 1) {
      const angle = ((-90 + (360 / count) * i) * Math.PI) / 180;
      points.push(
        `${(center + Math.cos(angle) * radius).toFixed(1)},${(center + Math.sin(angle) * radius).toFixed(1)}`,
      );
    }
    return points.join(' ');
  }

  const radar = $derived.by(() => {
    const rows = app.motifStats.slice(0, 6);
    if (rows.length < 3) return null;
    const center = 148;
    const radius = 98;
    const axes = rows.map((row, i) => {
      const angle = ((-90 + (360 / rows.length) * i) * Math.PI) / 180;
      const cos = Math.cos(angle);
      const sin = Math.sin(angle);
      const miss = row.attempts > 0 ? row.failed / row.attempts : 0;
      return {
        theme: row.theme,
        label: prettyTheme(row.theme),
        gridX: center + cos * radius,
        gridY: center + sin * radius,
        labelX: center + cos * (radius + 24),
        labelY: center + sin * (radius + 24),
        anchor: Math.abs(cos) < 0.2 ? 'middle' : cos > 0 ? 'start' : 'end',
        miss,
        x: center + cos * radius * miss,
        y: center + sin * radius * miss,
        rate: percent(row.solved / row.attempts),
      };
    });
    return {
      center,
      axes,
      rings: [0.25, 0.5, 0.75, 1].map((scale) => ringPoints(rows.length, center, radius * scale)),
      shape: axes.map((axis) => `${axis.x.toFixed(1)},${axis.y.toFixed(1)}`).join(' '),
    };
  });

  const weak = $derived(app.weakMotifs(3));

  async function drillWeakest(): Promise<void> {
    const themes = await app.startWeaknessDrill({ count: 10, minRating: 1000, maxRating: 1800 });
    if (!themes) app.notify('Solve a few positions to rank your motifs');
  }

  // --- name the motif -------------------------------------------------------
  let pool = $state<Puzzle[]>([]);
  let poolLoading = $state(false);
  let loadError = $state<string | null>(null);
  let current = $state<Quiz | null>(null);
  let picked = $state<string | null>(null);
  let score = $state({ asked: 0, correct: 0 });
  let building = $state(false);

  function tacticalThemes(puzzle: Puzzle): string[] {
    return puzzle.themes.filter(isTacticalTheme);
  }

  async function ensurePool(): Promise<boolean> {
    if (pool.length > 0) return true;
    if (poolLoading) return false;
    poolLoading = true;
    loadError = null;
    try {
      let items: Puzzle[] = [];
      const pack = app.packs[0];
      if (pack) {
        items = await app.sampleFiltered({
          packPath: pack.path,
          themes: [],
          minRating: 800,
          maxRating: 2200,
          count: 60,
        });
      }
      const source = items.length > 0 ? items : SAMPLE_PUZZLES;
      const candidates = source.filter((puzzle) => tacticalThemes(puzzle).length > 0);
      if (candidates.length < 4) {
        loadError = 'Not enough tagged positions to run the quiz. Import a Lichess pack first.';
        return false;
      }
      pool = candidates;
      return true;
    } catch (error) {
      loadError = String(error);
      return false;
    } finally {
      poolLoading = false;
    }
  }

  function distractors(answers: string[]): string[] {
    const forbidden = new Set(answers);
    const out: string[] = [];
    const seen = new Set<string>();
    for (const theme of shuffle(pool.flatMap(tacticalThemes))) {
      if (forbidden.has(theme) || seen.has(theme)) continue;
      seen.add(theme);
      out.push(theme);
    }
    for (const theme of shuffle(COMMON_MOTIFS)) {
      if (out.length >= 3) break;
      if (forbidden.has(theme) || seen.has(theme)) continue;
      seen.add(theme);
      out.push(theme);
    }
    return out.slice(0, 3);
  }

  async function next(): Promise<void> {
    if (building) return;
    building = true;
    picked = null;
    try {
      if (!(await ensurePool())) return;
      const choices = pool.filter((puzzle) => puzzle.id !== current?.puzzle.id);
      const puzzle = (choices.length > 0 ? choices : pool)[
        Math.floor(Math.random() * (choices.length > 0 ? choices.length : pool.length))
      ];
      const answers = tacticalThemes(puzzle);
      const answer = answers[Math.floor(Math.random() * answers.length)];
      const fen = puzzle.setup ? applyUci(puzzle.fen, puzzle.setup).fen : puzzle.fen;
      current = {
        puzzle,
        fen,
        orientation: sideToMove(fen),
        answer,
        answers,
        options: shuffle([answer, ...distractors(answers)]),
      };
    } catch (error) {
      loadError = String(error);
    } finally {
      building = false;
    }
  }

  function choose(option: string): void {
    if (!current || picked) return;
    picked = option;
    score = {
      asked: score.asked + 1,
      correct: score.correct + (current.answers.includes(option) ? 1 : 0),
    };
  }
</script>

<section class="stack">
  <header>
    <h1 class="screen-title">Pattern lab</h1>
    <p class="screen-sub">See which ideas you miss, then learn to name them.</p>
  </header>

  <div class="grid">
    <div class="card stack">
      <div class="spread">
        <div>
          <h2 class="section">Motif radar</h2>
          <p class="muted small">
            The outer edge is where you miss more often. Tags are cached on each attempt.
          </p>
        </div>
        {#if weak.length > 0}
          <button class="btn ghost" onclick={drillWeakest}>Drill weakest</button>
        {/if}
      </div>

      {#if radar}
        <svg class="radar" viewBox="0 0 296 296" role="img" aria-label="Accuracy by motif">
          {#each radar.rings as points}
            <polygon class="grid" points={points} />
          {/each}
          {#each radar.axes as axis}
            <line class="grid" x1={radar.center} y1={radar.center} x2={axis.gridX} y2={axis.gridY} />
          {/each}
          <polygon class="shape" points={radar.shape} />
          {#each radar.axes as axis}
            <circle class="dot" cx={axis.x} cy={axis.y} r="3.4">
              <title>{axis.label}: {axis.rate} accuracy</title>
            </circle>
            <text
              class="label"
              x={axis.labelX}
              y={axis.labelY}
              text-anchor={axis.anchor}
              dominant-baseline="middle"
            >{axis.label}</text>
          {/each}
        </svg>
        {#if weak.length > 0}
          <p class="muted small">
            Weakest right now: {weak.map((row) => prettyTheme(row.theme)).join(', ')}.
          </p>
        {/if}
      {:else}
        <div class="empty-note">
          <p class="muted">
            Solve a few Lichess positions from an installed pack and at least three motifs will
            appear here.
          </p>
        </div>
      {/if}
    </div>

    <div class="card stack">
      <div class="spread">
        <div>
          <h2 class="section">Name the motif</h2>
          <p class="muted small">Read the position, pick the tactical idea it tests.</p>
        </div>
        {#if score.asked > 0}
          <span class="tag">{score.correct}/{score.asked} · {percent(score.correct / score.asked)}</span>
        {/if}
      </div>

      {#if loadError}
        <p class="error small">{loadError}</p>
      {/if}

      {#if current}
        <div class="quiz">
          <Board
            fen={current.fen}
            orientation={current.orientation}
            coordinates={app.settings.coordinates}
            animationMs={0}
          />
          <div class="quiz-side">
            <div class="meta">
              <span class="chip">
                {current.puzzle.source === 'book' ? 'Book' : 'Lichess'}
                {#if current.puzzle.rating}· {current.puzzle.rating}{/if}
              </span>
              <span class="chip">{current.orientation === 'black' ? 'Black' : 'White'} to move</span>
            </div>

            <p class="question">Which motif does this position test?</p>
            <div class="options">
              {#each current.options as option}
                <button
                  class="option"
                  class:correct={picked !== null && current.answers.includes(option)}
                  class:wrong={picked === option && !current.answers.includes(option)}
                  class:muted-option={picked !== null && picked !== option && !current.answers.includes(option)}
                  onclick={() => choose(option)}
                  disabled={picked !== null}
                >
                  {prettyTheme(option)}
                </button>
              {/each}
            </div>

            {#if picked}
              <p class="feedback" class:good={current.answers.includes(picked)} class:bad={!current.answers.includes(picked)}>
                {#if current.answers.includes(picked)}
                  Correct. The position tests {current.answers.map(prettyTheme).join(', ')}.
                {:else}
                  Not quite — it tests {current.answers.map(prettyTheme).join(', ')}.
                {/if}
              </p>
              <button class="btn primary" onclick={next} disabled={building}>Next position</button>
            {:else}
              <p class="muted small">Every answer is a Lichess motif tag from the position.</p>
            {/if}
          </div>
        </div>
      {:else}
        <div class="quiz-start">
          <p class="muted">
            {poolLoading ? 'Loading positions…' : 'Ten quick positions from your pack. No timer.'}
          </p>
          <button class="btn primary" onclick={next} disabled={building || poolLoading}>
            {building || poolLoading ? 'Loading…' : 'Start the quiz'}
          </button>
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 380px), 1fr));
    gap: 14px;
    align-items: start;
  }

  .section {
    margin: 0 0 4px;
    font-size: 16px;
  }

  .radar {
    width: 100%;
    max-width: 420px;
    margin-inline: auto;
    overflow: visible;
  }

  .radar .grid {
    fill: none;
    stroke: var(--line);
    stroke-width: 1;
  }

  .radar .shape {
    fill: color-mix(in srgb, var(--accent) 28%, transparent);
    stroke: var(--accent);
    stroke-width: 2;
  }

  .radar .dot {
    fill: var(--accent);
  }

  .radar .label {
    fill: var(--muted);
    font-size: 10px;
    font-family: inherit;
  }

  .empty-note {
    display: grid;
    place-items: center;
    min-height: 180px;
    text-align: center;
    padding: 12px;
  }

  .quiz {
    display: grid;
    gap: 14px;
  }

  .quiz :global(.cg-host) {
    max-width: 460px;
    margin-inline: auto;
  }

  .quiz-side {
    display: flex;
    flex-direction: column;
    gap: 10px;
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

  .question {
    margin: 0;
    font-weight: 600;
  }

  .options {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 8px;
  }

  .option {
    padding: 10px 12px;
    border-radius: 9px;
    border: 1px solid var(--line);
    background: var(--panel-2);
    color: var(--text);
    font-size: 14px;
    text-align: left;
    cursor: pointer;
  }

  .option:hover:not(:disabled) {
    border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
  }

  .option.correct {
    border-color: var(--good);
    background: color-mix(in srgb, var(--good) 18%, var(--panel-2));
    color: var(--good);
  }

  .option.wrong {
    border-color: var(--bad);
    background: color-mix(in srgb, var(--bad) 16%, var(--panel-2));
    color: var(--bad);
  }

  .option.muted-option {
    opacity: 0.55;
  }

  .feedback {
    margin: 0;
    padding: 9px 11px;
    border-radius: 8px;
    font-size: 14px;
  }

  .feedback.good {
    background: color-mix(in srgb, var(--good) 14%, transparent);
    color: var(--good);
  }

  .feedback.bad {
    background: color-mix(in srgb, var(--bad) 14%, transparent);
    color: var(--bad);
  }

  .quiz-start {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    min-height: 220px;
    text-align: center;
  }

  .error {
    margin: 0;
    padding: 10px 12px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--bad) 14%, transparent);
    color: var(--bad);
    font-size: 13px;
  }
</style>
