<script lang="ts">
  import { app, type SavedSet } from '../stores.svelte';
  import { SAMPLE_PUZZLES } from '../sample';
  import { openCourse, packThemes, puzzlesById, type PackTheme } from '../backend';
  import { DAILY_PREFIX, dailyMotif } from '../daily';
  import { dayKey, formatDuration, prettyTheme, shuffle } from '../format';
  import Icon from '../Icon.svelte';
  import type { Puzzle } from '../types';

  const continueSession = $derived(app.session);
  const recent = $derived(app.history.slice(0, 5));
  let busy = $state(false);

  // New session (themed drill) state.
  let selectedPack = $state('');
  let themes = $state<PackTheme[]>([]);
  let themesFor = '';
  let themesLoading = $state(false);
  let themeSearch = $state('');
  let selectedThemes = $state<string[]>([]);
  let minRating = $state(1100);
  let maxRating = $state(1700);
  let count = $state(10);

  const activePack = $derived(
    app.packs.find((pack) => pack.path === selectedPack) ?? app.packs[0] ?? null,
  );
  /** Worst motifs with enough history; updates as attempts land. */
  const weakMotifs = $derived(app.weakMotifs(3));
  const daily = $derived(dailyMotif());
  const quests = $derived(app.quests);
  const belt = $derived(app.belt);
  const today = $derived(dayKey(new Date()));
  const dailyDone = $derived(
    app.history.some(
      (entry) =>
        entry.label.startsWith(DAILY_PREFIX) &&
        dayKey(new Date(entry.at)) === today &&
        entry.total > 0 &&
        entry.solved === entry.total,
    ),
  );
  const weaknessHint = $derived.by(() => {
    if (weakMotifs.length > 0) {
      return weakMotifs.map((row) => prettyTheme(row.theme)).join(', ');
    }
    return app.attemptTotal > 0
      ? 'Solve a few more positions to rank your motifs'
      : 'Solve a few positions to find your weak spots';
  });
  const startCount = $derived(Math.max(1, Math.min(200, Math.round(count) || 10)));
  const visibleThemes = $derived.by(() => {
    const query = themeSearch.trim().toLowerCase();
    return query
      ? themes.filter((theme) => theme.name.toLowerCase().includes(query))
      : themes;
  });

  $effect(() => {
    if (app.packs.length === 0) {
      if (selectedPack) selectedPack = '';
      return;
    }
    if (!app.packs.some((pack) => pack.path === selectedPack)) {
      selectedPack = app.packs[0].path;
    }
  });

  // Motif names only exist inside the pack, so fetch them when the pack changes.
  $effect(() => {
    const path = activePack?.path ?? '';
    if (!path || path === themesFor) return;
    themesFor = path;
    themes = [];
    selectedThemes = [];
    themesLoading = true;
    void packThemes(path)
      .then((list) => {
        if (themesFor === path) themes = list;
      })
      .catch(() => {
        if (themesFor === path) themes = [];
      })
      .finally(() => {
        if (themesFor === path) themesLoading = false;
      });
  });

  // Motif tags for older attempts live in the pack; fill them in once it is loaded.
  $effect(() => {
    if (app.packs.length > 0) void app.backfillThemes();
  });

  function toggleTheme(name: string): void {
    selectedThemes = selectedThemes.includes(name)
      ? selectedThemes.filter((theme) => theme !== name)
      : [...selectedThemes, name];
  }

  function themeLabel(): string | null {
    if (selectedThemes.length === 0) return null;
    if (selectedThemes.length <= 2) return selectedThemes.map(prettyTheme).join(' + ');
    return `${prettyTheme(selectedThemes[0])} +${selectedThemes.length - 1}`;
  }

  function describeSet(set: SavedSet): string {
    const parts = [`${set.count} positions`, `${set.minRating}–${set.maxRating}`];
    if (set.themes.length > 0) {
      const shown = set.themes.slice(0, 3).map(prettyTheme).join(', ');
      parts.push(set.themes.length > 3 ? `${shown} +${set.themes.length - 3}` : shown);
    }
    return parts.join(' · ');
  }

  function newSetId(): string {
    return `set-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 7)}`;
  }

  async function startFiltered(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const wanted = startCount;
      const low = Math.min(minRating, maxRating);
      const high = Math.max(minRating, maxRating);
      count = wanted;
      minRating = low;
      maxRating = high;

      if (!activePack) {
        // No pack installed: the built-in sample still gives a usable session.
        app.startSession(shuffle(SAMPLE_PUZZLES).slice(0, wanted), 'pack', 'Sample pack');
        return;
      }

      const items = await app.sampleFiltered({
        packPath: activePack.path,
        themes: selectedThemes,
        minRating: low,
        maxRating: high,
        count: wanted,
      });
      if (items.length === 0) {
        app.notify('No positions match those filters');
        return;
      }
      app.startSession(items, 'pack', themeLabel() ?? `${activePack.name} · custom`);
    } finally {
      busy = false;
    }
  }

  async function replaySet(set: SavedSet): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const items = await app.sampleFiltered({
        packPath: set.packPath,
        themes: set.themes,
        minRating: set.minRating,
        maxRating: set.maxRating,
        count: set.count,
      });
      if (items.length === 0) {
        app.notify('No positions match this set. Is its pack still installed?');
        return;
      }
      app.startSession(items, 'pack', set.name);
    } finally {
      busy = false;
    }
  }

  function saveCurrentSet(): void {
    if (!activePack) {
      app.notify('Install a puzzle pack to save a filtered set');
      return;
    }
    const suggested = themeLabel() ?? `${activePack.name} drill`;
    const name = prompt('Name this set', suggested);
    if (!name?.trim()) return;
    app.addSet({
      id: newSetId(),
      name: name.trim(),
      packPath: activePack.path,
      themes: [...selectedThemes],
      minRating: Math.min(minRating, maxRating),
      maxRating: Math.max(minRating, maxRating),
      count: startCount,
    });
    app.notify('Set saved');
  }

  async function quickStart(count: number, label = 'Quick start'): Promise<void> {
    if (busy) return;
    busy = true;
    const fromPack = await app.sampleFromLibrary(count);
    busy = false;
    const items: Puzzle[] = fromPack ?? shuffle(SAMPLE_PUZZLES).slice(0, count);
    const title = fromPack && app.packs[0] ? `${app.packs[0].name} · ${count}` : label;
    app.startSession(items, 'pack', title);
  }

  /** Ten positions from the library with the session clock running. */
  async function speedRound(): Promise<void> {
    if (busy) return;
    busy = true;
    const fromPack = await app.sampleFromLibrary(10);
    busy = false;
    const items: Puzzle[] = fromPack ?? shuffle(SAMPLE_PUZZLES).slice(0, 10);
    app.startSession(items, 'pack', 'Speed round');
  }

  /**
   * Today's motif, sampled from the pack at the chosen band. The motif itself is
   * deterministic for the date, so the same idea is featured on every device;
   * the positions come from whatever pack this install has.
   */
  async function dailyPattern(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const motif = dailyMotif();
      const low = Math.min(minRating, maxRating);
      const high = Math.max(minRating, maxRating);
      let items = await app.sampleFiltered({
        themes: [motif],
        minRating: low,
        maxRating: high,
        count: 5,
      });
      if (items.length < 5) {
        const wider = await app.sampleFiltered({
          themes: [motif],
          minRating: 400,
          maxRating: 3200,
          count: 5,
        });
        if (wider.length > items.length) items = wider;
      }

      let label = `${DAILY_PREFIX} · ${prettyTheme(motif)}`;
      if (items.length === 0) {
        const sample = SAMPLE_PUZZLES.filter((puzzle) => puzzle.themes.includes(motif));
        items = sample.length > 0 ? shuffle(sample).slice(0, 5) : shuffle(SAMPLE_PUZZLES).slice(0, 5);
        if (sample.length === 0) label = `${DAILY_PREFIX} · Mixed tactics`;
      }
      if (items.length === 0) {
        app.notify('No positions available for today’s pattern');
        return;
      }
      app.startSession(items.slice(0, 5), 'pack', label);
    } finally {
      busy = false;
    }
  }

  /** A mixed set drawn from the motifs this player misses most. */
  async function weaknessDrill(): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const themes = await app.startWeaknessDrill({
        count: startCount,
        minRating: Math.min(minRating, maxRating),
        maxRating: Math.max(minRating, maxRating),
      });
      if (!themes) app.notify('Solve a few positions to find your weak motifs');
    } finally {
      busy = false;
    }
  }

  async function reviewSession(count: number): Promise<void> {
    if (busy) return;
    busy = true;
    try {
      const due = Object.entries(app.progress)
        .filter(([, p]) => p.dueAt !== null && p.dueAt <= Date.now())
        .sort((a, b) => (a[1].dueAt ?? 0) - (b[1].dueAt ?? 0))
        .map(([id]) => id);

      const byId = new Map<string, Puzzle>(SAMPLE_PUZZLES.map((p) => [p.id, p]));

      // Lichess puzzles from the largest installed pack.
      const packDue: number[] = [];
      for (const id of due) {
        if (!byId.has(id) && id.startsWith('lichess:')) {
          packDue.push(Number(id.slice('lichess:'.length)));
        }
      }
      if (packDue.length > 0 && app.packs[0]) {
        try {
          for (const puzzle of await puzzlesById(app.packs[0].path, packDue)) {
            byId.set(puzzle.id, puzzle);
          }
        } catch {
          // Pack removed or replaced: skip those.
        }
      }

      // Book positions live inside .wcourse files; open them only when needed.
      if (due.some((id) => id.startsWith('book:') && !byId.has(id))) {
        for (const summary of app.courses) {
          try {
            const course = await openCourse(summary.path);
            for (const chapter of course.chapters) {
              for (const item of chapter.items) byId.set(item.id, item);
            }
          } catch {
            // Skip a course that moved.
          }
        }
      }

      let items = due
        .map((id) => byId.get(id))
        .filter((puzzle): puzzle is Puzzle => puzzle !== undefined);

      if (items.length === 0) {
        const fromPack = await app.sampleFromLibrary(count);
        items = fromPack ?? shuffle(SAMPLE_PUZZLES).slice(0, count);
      }

      app.startSession(items.slice(0, count), 'review', 'Spaced review');
    } finally {
      busy = false;
    }
  }

  function resume(): void {
    app.resume();
  }

  function abandon(): void {
    app.abandon();
  }

  function pausedWhen(at: number): string {
    const date = new Date(at);
    const now = new Date();
    const sameDay =
      date.getFullYear() === now.getFullYear() &&
      date.getMonth() === now.getMonth() &&
      date.getDate() === now.getDate();
    return sameDay
      ? `paused ${date.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })}`
      : `paused ${date.toLocaleDateString()}`;
  }

  function attemptsText(attempts: number): string {
    return `${attempts} attempt${attempts === 1 ? '' : 's'}`;
  }
</script>

<section class="stack">
  <header>
    <h1 class="screen-title">Home</h1>
    <p class="screen-sub">Solve tactically, then solve faster.</p>
  </header>

  {#if continueSession}
    <div class="card continue">
      <div>
        <span class="tag">Continue</span>
        <h2 class="continue-title">{continueSession.label}</h2>
        <p class="muted">
          Position {Math.min(continueSession.index + 1, continueSession.items.length)} of
          {continueSession.items.length} · {attemptsText(continueSession.results.length)}{#if continueSession.cycle}
            · cycle {continueSession.cycle}{/if}
        </p>
      </div>
      <div class="row">
        <button class="btn primary" onclick={resume}>Resume</button>
        <button class="btn ghost" onclick={abandon}>Discard</button>
      </div>
    </div>
  {/if}

  {#if app.parked.length > 0}
    <div class="card stack">
      <div class="spread">
        <div>
          <h2 class="section">Paused sessions</h2>
          <p class="muted small">
            Set aside when you started something else. Progress is kept; resume any time.
          </p>
        </div>
        <span class="tag">{app.parked.length}</span>
      </div>
      <div class="saved">
        {#each app.parked as paused (paused.id)}
          <div class="saved-item">
            <button class="saved-play" onclick={() => app.resumeParked(paused.id)}>
              <strong>{paused.label}</strong>
              <span class="muted small">
                Position {Math.min(paused.index + 1, paused.items.length)} of {paused.items.length}
                · {attemptsText(paused.results.length)}
                {#if paused.cycle}· cycle {paused.cycle}{/if}
              </span>
              <span class="muted small">{pausedWhen(paused.parkedAt)}</span>
            </button>
            <button class="link" onclick={() => app.discardParked(paused.id)}>Discard</button>
          </div>
        {/each}
      </div>
    </div>
  {/if}

  <div class="card today">
    <div class="belt-row">
      <span class="belt" style={`--belt:${belt.color}`}>{belt.name} belt</span>
      <div class="belt-bar" aria-hidden="true">
        <span style={`width:${Math.round(belt.progress * 100)}%`}></span>
      </div>
      <span class="muted small">
        {#if belt.next}
          {belt.toNext} more to {belt.next.name}
        {:else}
          Top belt reached
        {/if}
      </span>
    </div>

    <div class="today-grid">
      <div class="daily">
        <span class="tag">{dailyDone ? 'Daily pattern · done' : 'Daily pattern'}</span>
        <strong class="daily-motif">{prettyTheme(daily)}</strong>
        <p class="muted small">
          {dailyDone
            ? 'You cleared today’s pattern. Play it again or keep the streak alive tomorrow.'
            : 'Five positions on the idea of the day, no cycle target.'}
        </p>
        <button class="btn" onclick={dailyPattern} disabled={busy}>
          {dailyDone ? 'Play again' : 'Solve 5'}
        </button>
      </div>

      <div class="quests">
        <div class="spread">
          <h2 class="section">Today’s quests</h2>
          <span class="tag">
            {quests.filter((quest) => quest.done).length}/{quests.length}
          </span>
        </div>
        {#each quests as quest (quest.id)}
          <div class="quest" class:done={quest.done}>
            <span class="quest-check" aria-hidden="true">{quest.done ? '✓' : ''}</span>
            <div class="quest-text">
              <strong>{quest.label}</strong>
              <span class="muted small">{quest.detail}</span>
            </div>
            <div class="quest-meter" aria-label={`${quest.progress} of ${quest.goal}`}>
              <span style={`width:${Math.round((quest.progress / quest.goal) * 100)}%`}></span>
            </div>
            <span class="muted small quest-count">{quest.progress}/{quest.goal}</span>
          </div>
        {/each}
      </div>
    </div>
  </div>

  <div class="grid-cards">
    <button class="action" onclick={() => quickStart(10, 'Ten puzzles')}>
      <Icon name="play" size={20} />
      <strong>Train 10</strong>
      <span class="muted">
        {app.packs[0] ? `A quick set from ${app.packs[0].name}` : 'A quick set from the sample pack'}
      </span>
    </button>
    <button class="action" onclick={() => reviewSession(10)}>
      <Icon name="check" size={20} />
      <strong>Due review</strong>
      <span class="muted">{app.dueCount} position{app.dueCount === 1 ? '' : 's'} due today</span>
    </button>
    <button class="action" onclick={speedRound} disabled={busy}>
      <Icon name="chart" size={20} />
      <strong>Speed round</strong>
      <span class="muted">Ten positions against the clock</span>
    </button>
    <button class="action" onclick={weaknessDrill} disabled={busy}>
      <Icon name="target" size={20} />
      <strong>Weakness drill</strong>
      <span class="muted">{weaknessHint}</span>
    </button>
    <button class="action" onclick={() => (app.route = 'lab')}>
      <Icon name="target" size={20} />
      <strong>Pattern lab</strong>
      <span class="muted">Radar and name-the-motif quiz</span>
    </button>
  </div>

  <div class="card stack">
    <div class="spread">
      <div>
        <h2 class="section">New session</h2>
        <p class="muted small">Pick a pack, motifs and a rating band.</p>
      </div>
      {#if app.packs.length > 0}
        <select bind:value={selectedPack} aria-label="Puzzle pack">
          {#each app.packs as pack (pack.path)}
            <option value={pack.path}>{pack.name}</option>
          {/each}
        </select>
      {:else}
        <span class="tag">sample pack · {SAMPLE_PUZZLES.length}</span>
      {/if}
    </div>

    <div class="fields">
      <label class="field">
        <span>Positions</span>
        <input type="number" min="1" max="200" bind:value={count} />
      </label>
      <label class="field">
        <span>Min rating</span>
        <input type="number" min="400" max="3500" step="50" bind:value={minRating} />
      </label>
      <label class="field">
        <span>Max rating</span>
        <input type="number" min="400" max="3500" step="50" bind:value={maxRating} />
      </label>
    </div>

    {#if activePack}
      <div class="themes">
        <div class="spread">
          <h3 class="sub">Motifs</h3>
          <input
            class="search"
            type="text"
            placeholder="Search motifs…"
            bind:value={themeSearch}
            aria-label="Search motifs"
          />
        </div>
        {#if themesLoading}
          <p class="muted small">Loading motifs…</p>
        {:else if themes.length === 0}
          <p class="muted small">
            This pack has no theme index; rating filters still work.
          </p>
        {:else}
          <div class="chips">
            {#each visibleThemes as theme (theme.id)}
              <button
                class="chip-btn"
                class:on={selectedThemes.includes(theme.name)}
                onclick={() => toggleTheme(theme.name)}
              >
                {theme.name}
              </button>
            {/each}
          </div>
          {#if selectedThemes.length > 0}
            <button class="link" onclick={() => (selectedThemes = [])}>
              Clear motifs ({selectedThemes.length})
            </button>
          {/if}
        {/if}
      </div>
    {/if}

    <div class="row">
      <button class="btn primary" onclick={startFiltered} disabled={busy}>
        Start {startCount} position{startCount === 1 ? '' : 's'}
      </button>
      {#if activePack}
        <button class="btn" onclick={saveCurrentSet} disabled={busy}>Save this set</button>
      {/if}
    </div>
  </div>

  {#if app.sets.length > 0}
    <div class="card stack">
      <h2 class="section">Saved sets</h2>
      <div class="saved">
        {#each app.sets as set (set.id)}
          <div class="saved-item">
            <button class="saved-play" onclick={() => replaySet(set)} disabled={busy}>
              <strong>{set.name}</strong>
              <span class="muted small">{describeSet(set)}</span>
            </button>
            <button
              class="link"
              onclick={() => app.removeSet(set.id)}
              aria-label={`Delete ${set.name}`}
            >
              Delete
            </button>
          </div>
        {/each}
      </div>
    </div>
  {/if}

  <div class="metrics">
    <div class="metric">
      <span class="value">{app.solvedTotal}</span>
      <span class="label">Solved</span>
    </div>
    <div class="metric">
      <span class="value">{app.accuracy}%</span>
      <span class="label">Accuracy</span>
    </div>
    <div class="metric">
      <span class="value">{app.currentStreak}</span>
      <span class="label">Day streak</span>
    </div>
    <div class="metric">
      <span class="value">{app.dueCount}</span>
      <span class="label">Due</span>
    </div>
  </div>

  <div class="card">
    <div class="spread">
      <h2 class="section">Recent sessions</h2>
    </div>
    {#if recent.length === 0}
      <p class="muted">No sessions yet. Ten puzzles is a good start.</p>
    {:else}
      <ul class="recent">
        {#each recent as entry}
          <li>
            <div>
              <strong>{entry.label}</strong>
              <span class="muted"> · {new Date(entry.at).toLocaleDateString()}</span>
            </div>
            <div class="score">
              <span>{entry.solved}/{entry.total}</span>
              <span class="muted">{formatDuration(entry.ms)}</span>
            </div>
          </li>
        {/each}
      </ul>
    {/if}
  </div>

  <div class="card data">
    <div>
      <h2 class="section">Data</h2>
      {#if app.packs.length > 0}
        <p class="muted">
          Training from <strong>{app.packs[0].name}</strong> · {app.packs[0].puzzles.toLocaleString()}
          puzzles. {app.courses.length} course{app.courses.length === 1 ? '' : 's'} installed.
        </p>
      {:else}
        <p class="muted">
          Running on the built-in CC0 sample of 10 Lichess puzzles. Build a pack with
          <code>wt pack build</code> and import it from Settings.
        </p>
      {/if}
    </div>
    <span class="tag">
      {app.packs.length > 0 ? `${app.packs.length} pack${app.packs.length === 1 ? '' : 's'}` : 'sample pack · 10'}
    </span>
  </div>
</section>

<style>
  .continue {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 18px;
    flex-wrap: wrap;
  }

  .continue-title {
    margin: 8px 0 4px;
    font-size: 20px;
  }

  .today {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .belt-row {
    display: flex;
    align-items: center;
    gap: 12px;
    flex-wrap: wrap;
  }

  .belt {
    font-size: 12px;
    font-weight: 650;
    padding: 4px 10px;
    border-radius: 999px;
    border: 1px solid color-mix(in srgb, var(--belt) 50%, var(--line));
    background: color-mix(in srgb, var(--belt) 18%, transparent);
    color: var(--belt);
    text-transform: capitalize;
    white-space: nowrap;
  }

  .belt-bar {
    flex: 1;
    min-width: 90px;
    height: 6px;
    border-radius: 999px;
    background: var(--panel-2);
    overflow: hidden;
  }

  .belt-bar span {
    display: block;
    height: 100%;
    background: var(--belt);
  }

  .today-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 260px), 1fr));
    gap: 16px;
  }

  .daily {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    padding: 14px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--panel-2);
  }

  .daily-motif {
    font-size: 22px;
    text-transform: capitalize;
  }

  .daily p {
    margin: 0 0 4px;
  }

  .quests {
    display: flex;
    flex-direction: column;
    gap: 9px;
  }

  .quest {
    display: grid;
    grid-template-columns: 20px minmax(0, 1fr) minmax(60px, 110px) auto;
    align-items: center;
    gap: 9px;
    padding: 7px 9px;
    border-radius: 9px;
    border: 1px solid var(--line);
    background: var(--panel-2);
    opacity: 0.82;
  }

  .quest.done {
    border-color: color-mix(in srgb, var(--good) 45%, var(--line));
    opacity: 1;
  }

  .quest-check {
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--panel);
    border: 1px solid var(--line);
    color: var(--good);
    font-size: 12px;
    font-weight: 700;
  }

  .quest.done .quest-check {
    border-color: var(--good);
    background: color-mix(in srgb, var(--good) 18%, var(--panel));
  }

  .quest-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .quest-text strong {
    font-size: 13px;
  }

  .quest-meter {
    height: 6px;
    border-radius: 999px;
    background: var(--bg-2);
    overflow: hidden;
  }

  .quest-meter span {
    display: block;
    height: 100%;
    background: var(--accent);
  }

  .quest.done .quest-meter span {
    background: var(--good);
  }

  .quest-count {
    font-variant-numeric: tabular-nums;
  }

  .action {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    text-align: left;
    padding: 18px;
    border-radius: var(--radius);
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--text);
    cursor: pointer;
  }

  .action:hover {
    border-color: color-mix(in srgb, var(--accent) 45%, var(--line));
    background: var(--panel-2);
  }

  .action:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .action:disabled:hover {
    border-color: var(--line);
    background: var(--panel);
  }

  .action :global(svg) {
    color: var(--accent);
  }

  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 10px;
    max-width: 460px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    color: var(--muted);
  }

  .field input {
    width: 100%;
  }

  .themes {
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-top: 1px solid var(--line);
    padding-top: 12px;
  }

  .sub {
    margin: 0;
    font-size: 14px;
  }

  .search {
    flex: 1;
    min-width: 160px;
    max-width: 260px;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    max-height: 168px;
    overflow-y: auto;
    padding: 2px;
  }

  .chip-btn {
    padding: 5px 10px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--panel-2);
    color: var(--muted);
    font-size: 12px;
    text-transform: capitalize;
    cursor: pointer;
  }

  .chip-btn:hover {
    border-color: #33404f;
    color: var(--text);
  }

  .chip-btn.on {
    background: color-mix(in srgb, var(--accent) 20%, var(--panel-2));
    border-color: var(--accent);
    color: var(--text);
  }

  .saved {
    display: grid;
    gap: 8px;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
  }

  .saved-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--panel-2);
  }

  .saved-play {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text);
    text-align: left;
    cursor: pointer;
  }

  .saved-play:hover strong {
    color: var(--accent);
  }

  .metrics {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
    gap: 10px;
  }

  .section {
    margin: 0 0 8px;
    font-size: 16px;
  }

  .recent {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }

  .recent li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
    font-size: 14px;
  }

  .recent li:last-child {
    border-bottom: 0;
  }

  .score {
    display: flex;
    gap: 12px;
    font-variant-numeric: tabular-nums;
  }

  .data {
    display: flex;
    justify-content: space-between;
    gap: 16px;
    align-items: center;
    flex-wrap: wrap;
  }

  code {
    background: var(--bg-2);
    padding: 1px 5px;
    border-radius: 4px;
    font-size: 12px;
  }

  @media (max-width: 560px) {
    .quest {
      grid-template-columns: 20px minmax(0, 1fr) auto;
    }

    .quest-meter {
      grid-column: 2 / -1;
    }
  }
</style>
