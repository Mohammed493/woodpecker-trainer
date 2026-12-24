<script lang="ts">
  import PuzzlePlayer from '../PuzzlePlayer.svelte';
  import Icon from '../Icon.svelte';
  import { app } from '../stores.svelte';
  import type { Attempt } from '../types';

  const session = $derived(app.session);
  const puzzle = $derived(session ? session.items[session.index] : undefined);

  function onresult(attempt: Attempt): void {
    app.record(attempt);
  }

  function onnext(): void {
    const current = app.session;
    if (!current) return;
    if (current.index + 1 >= current.items.length) {
      app.finish(true);
      return;
    }
    current.index += 1;
    app.touchSession();
  }

  function endSession(): void {
    app.finish(false);
  }

  function backHome(): void {
    if (app.session) app.touchSession();
    app.route = 'home';
  }
</script>

{#if !session || !puzzle}
  <div class="empty">
    <div class="stack">
      <h1 class="screen-title">Nothing to solve</h1>
      <p class="muted">Pick a set on Home to start a session.</p>
      <button class="btn primary" onclick={() => (app.route = 'home')}>Go to Home</button>
    </div>
  </div>
{:else}
  <section class="stack">
    <header class="topbar">
      <button class="icon-btn" onclick={backHome} aria-label="Back to home">
        <Icon name="back" />
      </button>
      <div class="title">
        <strong>{session.label}</strong>
        <span class="muted">
          {session.index + 1} / {session.items.length} · {session.results.length} attempts
        </span>
      </div>
      <div class="progress" aria-hidden="true">
        <span style={`width:${(session.index / session.items.length) * 100}%`}></span>
      </div>
      <button class="btn ghost" onclick={endSession}>End</button>
    </header>

    {#key puzzle.id}
      <PuzzlePlayer
        {puzzle}
        mode={app.settings.mode}
        showTimer={app.settings.showTimer}
        sound={app.settings.sound}
        animationMs={app.settings.animationMs}
        autoNextMs={app.settings.autoNextMs}
        coordinates={app.settings.coordinates}
        engine={app.settings.engine}
        index={session.index}
        total={session.items.length}
        {onresult}
        {onnext}
      />
    {/key}
  </section>
{/if}

<style>
  .topbar {
    display: flex;
    align-items: center;
    gap: 14px;
  }

  .icon-btn {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--panel);
    color: var(--text);
    cursor: pointer;
  }

  .title {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }

  .title strong {
    font-size: 16px;
  }

  .title span {
    font-size: 12px;
  }

  .progress {
    flex: 1;
    height: 4px;
    background: var(--line);
    border-radius: 999px;
    overflow: hidden;
    min-width: 60px;
  }

  .progress span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 200ms ease;
  }
</style>
