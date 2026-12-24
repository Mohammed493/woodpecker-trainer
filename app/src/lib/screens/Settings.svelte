<script lang="ts">
  import { onMount } from 'svelte';
  import { app } from '../stores.svelte';
  import { auth } from '../auth.svelte';
  import { backups } from '../backups.svelte';
  import { updates } from '../updates.svelte';
  import { SAMPLE_PUZZLES } from '../sample';
  import {
    isTauri,
    isAndroid,
    pickFile,
    importPack,
    importPackFile,
    importCourse,
    importCourseFile,
    importCourseUrl,
    deletePack,
    formatBytes,
    type BackupInfo,
  } from '../backend';

  let packInput = $state<HTMLInputElement | null>(null);
  let courseInput = $state<HTMLInputElement | null>(null);
  let courseUrl = $state('');

  onMount(() => {
    if (backups.available) void backups.refresh();
    void updates.init();
  });

  /** Run an install with shared busy/error handling. */
  async function install<T>(
    run: () => Promise<T>,
    installed: (value: T) => string,
    failure: string,
  ): Promise<void> {
    app.libraryBusy = true;
    app.libraryError = null;
    try {
      const result = await run();
      app.notify(installed(result));
      await app.loadLibrary();
      auth.scheduleSync();
    } catch (error) {
      app.libraryError = String(error);
      app.notify(failure);
    } finally {
      app.libraryBusy = false;
    }
  }

  async function addPack(): Promise<void> {
    // Android hands the web view content URIs, which native code cannot open.
    if (isAndroid) {
      packInput?.click();
      return;
    }
    const source = await pickFile('pack');
    if (!source) return;
    await install(
      () => importPack(source),
      (pack) => `Installed ${pack.name}`,
      'That file is not a puzzle pack',
    );
  }

  async function addPackFile(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    await install(
      () => importPackFile(file),
      (pack) => `Installed ${pack.name}`,
      'That file is not a puzzle pack',
    );
  }

  async function removePack(path: string): Promise<void> {
    if (!confirm('Remove this pack from the library?')) return;
    try {
      await deletePack(path);
      await app.loadLibrary();
      app.notify('Pack removed');
    } catch (error) {
      app.libraryError = String(error);
    }
  }

  async function addCourse(): Promise<void> {
    // Android hands the web view content URIs, which native code cannot open.
    if (isAndroid) {
      courseInput?.click();
      return;
    }
    const source = await pickFile('pgn');
    if (!source) return;
    await install(
      () => importCourse(source),
      (course) => `Imported ${course.name}`,
      'Could not import that PGN',
    );
  }

  async function addCourseFile(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    await install(
      () => importCourseFile(file),
      (course) => `Imported ${course.name}`,
      'Could not import that PGN',
    );
  }

  /**
   * Marketplace-style import: a course shared as a PGN link. Only https is
   * accepted, and the file is handed to the same importer as a picked file.
   */
  async function addCourseUrl(): Promise<void> {
    const raw = courseUrl.trim();
    if (!raw) return;
    let url: URL;
    try {
      url = new URL(raw);
    } catch {
      app.notify('Enter a full https:// link');
      return;
    }
    if (url.protocol !== 'https:') {
      app.notify('Only https:// links are supported');
      return;
    }

    app.libraryBusy = true;
    app.libraryError = null;
    try {
      const file = decodeURIComponent(url.pathname.split('/').pop() ?? '').replace(/\.pgn$/i, '');
      const summary = await importCourseUrl(url.toString(), file || undefined);
      app.notify(`Imported ${summary.name}`);
      courseUrl = '';
      await app.loadLibrary();
      auth.scheduleSync();
    } catch (error) {
      app.libraryError = String(error);
      app.notify('Could not import that link');
    } finally {
      app.libraryBusy = false;
    }
  }

  function exportProgress(): void {
    const payload = {
      version: 1,
      exportedAt: new Date().toISOString(),
      ...app.snapshot(),
    };
    const blob = new Blob([JSON.stringify(payload, null, 2)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `woodpecker-progress-${new Date().toISOString().slice(0, 10)}.json`;
    link.click();
    URL.revokeObjectURL(url);
  }

  async function importProgress(event: Event): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      if (!app.restoreSnapshot(await file.text())) throw new Error('invalid');
      app.notify('Progress imported');
    } catch {
      app.notify('That file is not a progress export');
    } finally {
      input.value = '';
    }
  }

  async function restoreBackup(backup: BackupInfo): Promise<void> {
    const when = new Date(backup.modifiedAt).toLocaleString();
    if (!confirm(`Restore the backup from ${when}? Progress on this device will be replaced.`)) {
      return;
    }
    await backups.restore(backup.name);
  }

  async function removeBackup(backup: BackupInfo): Promise<void> {
    if (!confirm(`Delete the backup from ${new Date(backup.modifiedAt).toLocaleString()}?`)) return;
    await backups.remove(backup.name);
  }

  function resetProgress(): void {
    if (!confirm('Delete all attempts, sessions, cycles and reviews on this device?')) return;
    app.progress = {};
    app.history = [];
    app.cycles = [];
    app.sets = [];
    app.streakDays = [];
    app.journal = {};
    app.session = null;
    app.sessionUpdatedAt = Date.now();
    const removed: Record<string, number> = { ...app.parkedRemoved };
    for (const entry of app.parked) removed[entry.id] = Date.now();
    app.parkedRemoved = removed;
    app.parked = [];
    app.summary = null;
    app.save();
    auth.scheduleSync();
    app.notify('Progress cleared');
  }

  function clearCycles(): void {
    if (!confirm('Delete the cycle history? Attempt times and reviews are kept.')) return;
    app.cycles = [];
    app.save();
    app.notify('Cycle history cleared');
  }

  function clearSession(): void {
    app.abandon();
    app.notify('Session discarded');
  }
</script>

<section class="stack">
  <header>
    <h1 class="screen-title">Settings</h1>
    <p class="screen-sub">Training rules, board feel and data.</p>
  </header>

  <div class="card stack">
    <div class="spread">
      <h2 class="section">Account</h2>
      <span class="tag">
        {auth.signedIn ? 'Google' : auth.available ? 'Optional' : 'App only'}
      </span>
    </div>

    {#if !auth.configured}
      <p class="muted">
        Google sign-in is not configured in this build. Add
        <code>VITE_SUPABASE_URL</code> and <code>VITE_SUPABASE_ANON_KEY</code> to
        <code>app/.env.local</code>, then rebuild. Setup steps are in
        <code>docs/AUTH.md</code>.
      </p>
    {:else if auth.signedIn}
      <div class="account">
        {#if auth.avatar}
          <img class="avatar" src={auth.avatar} alt="" referrerpolicy="no-referrer" />
        {:else}
          <span class="avatar fallback">{auth.initials}</span>
        {/if}
        <div class="who">
          <strong>{auth.name}</strong>
          <span class="muted small">{auth.email}</span>
        </div>
      </div>
      <p class="muted small">
        {#if auth.syncing}
          Syncing courses, sessions and progress…
        {:else if auth.lastSyncedAt}
          Last synced {new Date(auth.lastSyncedAt).toLocaleString()}
        {:else}
          Not synced yet
        {/if}
        · Courses, progress, cycles, saved sets, streaks and in-progress or paused sessions sync.
        Board settings stay on this device.
      </p>
      {#if auth.syncError}
        <p class="error small">{auth.syncError}</p>
      {/if}
      <div class="row">
        <button class="btn" onclick={() => auth.syncProgress()} disabled={auth.syncing || auth.busy}>
          Sync now
        </button>
        <button class="btn ghost" onclick={() => auth.signOut()} disabled={auth.busy}>
          Sign out
        </button>
      </div>
    {:else}
      <p class="muted">
        Sign in with Google to keep courses, training progress and unfinished sessions in sync
        across devices. Training works fully offline without an account.
      </p>
      {#if auth.available}
        {#if auth.waiting}
          <p class="muted small">
            {auth.mobile
              ? 'Waiting for Google in your browser. Come back to the app after choosing an account…'
              : 'Waiting for Google in your browser…'}
          </p>
          <div class="row">
            <button class="btn ghost" onclick={() => auth.cancelSignIn()}>Cancel</button>
          </div>
        {:else}
          <div class="row">
            <button class="btn primary" onclick={() => auth.signInWithGoogle()} disabled={auth.busy}>
              Continue with Google
            </button>
          </div>
        {/if}
      {:else}
        <p class="muted small">
          Sign-in and sync are available in the desktop and Android apps. Training in this browser
          stays local.
        </p>
      {/if}
      {#if auth.error}
        <p class="error small">{auth.error}</p>
      {/if}
    {/if}
  </div>

  <div class="card stack">
    <h2 class="section">Answer mode</h2>
    <div class="modes">
      <button
        class="mode"
        class:active={app.settings.mode === 'full'}
        onclick={() => ((app.settings.mode = 'full'), app.save())}
      >
        <strong>Full line</strong>
        <span class="muted">Play every solver move. The default — stricter and closer to real calculation.</span>
      </button>
      <button
        class="mode"
        class:active={app.settings.mode === 'key'}
        onclick={() => ((app.settings.mode = 'key'), app.save())}
      >
        <strong>Key move</strong>
        <span class="muted">Play the first move, then watch the rest. The book's own scoring.</span>
      </button>
    </div>

    <label class="switch">
      <span>Show timer</span>
      <input
        type="checkbox"
        checked={app.settings.showTimer}
        onchange={(e) => {
          app.settings.showTimer = e.currentTarget.checked;
          app.save();
        }}
      />
    </label>
    <label class="switch">
      <span>Sounds</span>
      <input
        type="checkbox"
        checked={app.settings.sound}
        onchange={(e) => {
          app.settings.sound = e.currentTarget.checked;
          app.save();
        }}
      />
    </label>

    <label class="switch">
      <span>Board coordinates</span>
      <input
        type="checkbox"
        checked={app.settings.coordinates}
        onchange={(e) => {
          app.settings.coordinates = e.currentTarget.checked;
          app.save();
        }}
      />
    </label>

    <label class="switch">
      <span>Stockfish explanations</span>
      <input
        type="checkbox"
        checked={app.settings.engine}
        onchange={(e) => {
          app.settings.engine = e.currentTarget.checked;
          app.save();
        }}
      />
    </label>
    <p class="muted small">
      After a wrong move, the bundled Stockfish explains what it allows and what was stronger. It
      runs on this device and needs no connection.
    </p>

    <label class="stack range">
      <span>Animation: {app.settings.animationMs} ms</span>
      <input
        type="range"
        min="0"
        max="400"
        step="20"
        value={app.settings.animationMs}
        oninput={(e) => {
          app.settings.animationMs = Number(e.currentTarget.value);
          app.save();
        }}
      />
    </label>

    <label class="stack range">
      <span>Auto-next: {app.settings.autoNextMs} ms</span>
      <input
        type="range"
        min="0"
        max="3000"
        step="100"
        value={app.settings.autoNextMs}
        oninput={(e) => {
          app.settings.autoNextMs = Number(e.currentTarget.value);
          app.save();
        }}
      />
    </label>
  </div>

  <div class="card stack">
    <h2 class="section">Woodpecker cycles</h2>
    <p class="muted small">
      Cycle 1 aims at 12 s per position. Later passes aim at
      {Math.round(app.settings.cycleFactor * 100)}% of the previous cycle time, never below 3 s per
      position, so each cycle has to be faster than the last.
    </p>
    <label class="stack range">
      <span>Next-cycle target: {Math.round(app.settings.cycleFactor * 100)}% of the last cycle</span>
      <input
        type="range"
        min="0.4"
        max="1"
        step="0.05"
        value={app.settings.cycleFactor}
        oninput={(e) => {
          app.settings.cycleFactor = Number(e.currentTarget.value);
          app.save();
        }}
      />
    </label>
    <p class="muted small">
      The book halves the time; 60% is gentler for long chapters. Targets are set when a cycle
      starts, so changing this never moves an existing goal.
    </p>
  </div>

  <div class="card stack">
    <h2 class="section">Data</h2>
    <p class="muted">
      {#if app.packs.length > 0}
        Training from {app.packs[0].name}. Progress lives in this device's local storage.
      {:else}
        Built-in sample: {SAMPLE_PUZZLES.length} CC0 Lichess puzzles. Progress lives in this
        device's local storage.
      {/if}
      {#if backups.available} Snapshots are also written to the app data folder automatically.{/if}
    </p>

    {#if isTauri}
      <div class="library">
        <h3>Puzzle packs</h3>
        {#if app.packs.length === 0}
          <p class="muted small">No packs installed. Build one with <code>wt pack build</code>.</p>
        {:else}
          <ul>
            {#each app.packs as pack (pack.path)}
              <li>
                <span>{pack.name}</span>
                <span class="muted">{pack.puzzles.toLocaleString()} puzzles &middot; {formatBytes(pack.bytes)}</span>
                <button class="link" onclick={() => removePack(pack.path)}>Remove</button>
              </li>
            {/each}
          </ul>
        {/if}
        <button class="btn" onclick={addPack} disabled={app.libraryBusy}>Import a pack…</button>
        <input
          class="hidden-file"
          type="file"
          accept="*/*"
          bind:this={packInput}
          onchange={addPackFile}
        />
      </div>

      <div class="library">
        <h3>Courses</h3>
        {#if app.courses.length === 0}
          <p class="muted small">No courses imported.</p>
        {:else}
          <ul>
            {#each app.courses as course (course.path)}
              <li>
                <span>{course.name}</span>
                <span class="muted">{course.exercises.toLocaleString()} exercises &middot; {formatBytes(course.bytes)}</span>
              </li>
            {/each}
          </ul>
        {/if}
        <button class="btn" onclick={addCourse} disabled={app.libraryBusy}>Import a PGN course…</button>
        <input
          class="hidden-file"
          type="file"
          accept="*/*"
          bind:this={courseInput}
          onchange={addCourseFile}
        />
        <div class="row link-import">
          <input
            class="url"
            type="url"
            placeholder="https://example.com/book.pgn"
            aria-label="Course PGN link"
            bind:value={courseUrl}
          />
          <button
            class="btn ghost"
            onclick={addCourseUrl}
            disabled={app.libraryBusy || !courseUrl.trim()}
          >
            Import link
          </button>
        </div>
        <p class="muted small">
          Share a course by exporting it as PGN from Courses; import someone else’s link here.
          Links must use https.
        </p>
        {#if app.libraryError}
          <p class="muted small error">{app.libraryError}</p>
        {/if}
      </div>
    {/if}

    <div class="row">
      <button class="btn" onclick={exportProgress}>Export progress</button>
      <label class="btn ghost file">
        Import progress
        <input type="file" accept="application/json" onchange={importProgress} />
      </label>
      <button class="btn ghost" onclick={clearSession}>Discard session</button>
      <button class="btn ghost" onclick={clearCycles} disabled={app.cycles.length === 0}>
        Clear cycle history
      </button>
      <button class="btn danger" onclick={resetProgress}>Clear all data</button>
    </div>
  </div>

  {#if backups.available}
    <div class="card stack">
      <div class="spread">
        <h2 class="section">Backups</h2>
        <span class="tag">{backups.items.length} kept</span>
      </div>
      <p class="muted small">
        Snapshots are written to this device automatically (at most every few hours) and the newest
        ten are kept. They survive clearing the app's WebView profile.
        {#if backups.lastBackupAt}
          Last backup {new Date(backups.lastBackupAt).toLocaleString()}.
        {/if}
      </p>
      {#if backups.error}
        <p class="error small">{backups.error}</p>
      {/if}
      <div class="row">
        <button class="btn" onclick={() => backups.now()} disabled={backups.busy}>
          {backups.busy ? 'Working…' : 'Back up now'}
        </button>
        <button class="btn ghost" onclick={() => backups.refresh()} disabled={backups.loading}>
          Refresh
        </button>
      </div>
      <div class="library">
        {#if backups.items.length > 0}
          <ul>
            {#each backups.items as backup (backup.name)}
              <li>
                <span>{new Date(backup.modifiedAt).toLocaleString()}</span>
                <span class="muted">{formatBytes(backup.bytes)}</span>
                <button class="link" onclick={() => restoreBackup(backup)} disabled={backups.busy}>
                  Restore
                </button>
                <button class="link" onclick={() => removeBackup(backup)} disabled={backups.busy}>
                  Delete
                </button>
              </li>
            {/each}
          </ul>
        {:else if backups.loading}
          <p class="muted small">Loading backups…</p>
        {:else}
          <p class="muted small">No backups yet. One will be written automatically.</p>
        {/if}
      </div>
    </div>
  {/if}

  {#if updates.available}
    <div class="card stack">
      <div class="spread">
        <h2 class="section">Updates</h2>
        <span class="tag">
          {updates.currentVersion
            ? `v${updates.currentVersion}`
            : updates.android
              ? 'android'
              : 'desktop'}
        </span>
      </div>
      {#if updates.version}
        <p class="muted small">Version {updates.version} is available.</p>
        {#if updates.notes}
          <p class="muted small">{updates.notes}</p>
        {/if}
        <div class="row">
          <button class="btn primary" onclick={() => updates.install()} disabled={updates.installing}>
            {updates.installing
              ? updates.progress !== null && updates.progress < 1
                ? `Downloading… ${Math.round(updates.progress * 100)}%`
                : 'Installing…'
              : updates.android
                ? 'Download and install'
                : 'Install and restart'}
          </button>
          <button class="btn ghost" onclick={() => updates.check()} disabled={updates.checking}>
            Check again
          </button>
        </div>
        {#if updates.installPrompt}
          <p class="muted small">
            The system installer is open. Confirm the update; the app closes and reopens when
            it finishes.
          </p>
        {/if}
      {:else}
        <p class="muted small">
          {#if updates.android}
            The app checks GitHub Releases on launch, downloads the new APK and opens the system
            installer. Updates are signed with the same key, so Android accepts them.
          {:else}
            The app checks GitHub Releases on launch and installs signed updates. You can check
            now.
          {/if}
        </p>
        <div class="row">
          <button class="btn" onclick={() => updates.check()} disabled={updates.checking}>
            {updates.checking ? 'Checking…' : 'Check for updates'}
          </button>
        </div>
      {/if}
      {#if updates.error}
        <p class="error small">{updates.error}</p>
      {/if}
    </div>
  {/if}

  <div class="card stack">
    <h2 class="section">About</h2>
    <p class="muted">
      Woodpecker Trainer · GPL-3.0-or-later. Puzzle sample from the
      <a href="https://lichess.org" target="_blank" rel="noreferrer">Lichess</a> open puzzle database
      (CC0). The Woodpecker Method book is copyright Quality Chess; PGN courses are imported locally
      and never redistributed.
    </p>
    <p class="muted">Built with Svelte, Tauri, shakmaty and Stockfish (GPL-3.0).</p>
  </div>
</section>

<style>
  .section {
    margin: 0;
    font-size: 16px;
  }

  .account {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .avatar {
    width: 44px;
    height: 44px;
    border-radius: 50%;
    border: 1px solid var(--line);
    object-fit: cover;
    flex: none;
  }

  .avatar.fallback {
    display: grid;
    place-items: center;
    background: var(--panel-2);
    color: var(--accent);
    font-weight: 700;
  }

  .who {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .who strong,
  .who span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  code {
    font-size: 12px;
    background: var(--bg-2);
    padding: 1px 5px;
    border-radius: 4px;
    overflow-wrap: anywhere;
  }

  .modes {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 10px;
  }

  .mode {
    display: flex;
    flex-direction: column;
    gap: 4px;
    text-align: left;
    padding: 14px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--panel-2);
    color: var(--text);
    cursor: pointer;
    font-size: 13px;
  }

  .mode.active {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .range span {
    font-size: 13px;
    color: var(--muted);
  }

  .file {
    position: relative;
    overflow: hidden;
  }

  .library h3 {
    margin: 0 0 6px;
    font-size: 14px;
  }

  .library ul {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    display: grid;
    gap: 6px;
  }

  .library li {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
  }

  .library li span:first-child {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .error {
    color: var(--danger, #ff6b6b);
  }

  .file input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }

  .hidden-file {
    display: none;
  }

  .link-import {
    flex-wrap: wrap;
  }

  .url {
    flex: 1;
    min-width: 180px;
  }
</style>

