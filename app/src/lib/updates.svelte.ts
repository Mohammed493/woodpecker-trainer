import type { Update } from '@tauri-apps/plugin-updater';
import { isAndroid, isTauri } from './backend';
import { app } from './stores.svelte';

/** Tauri's updater supports desktop only; Android builds update through a new APK. */
class UpdateState {
  readonly available = isTauri && !isAndroid;

  currentVersion = $state<string | null>(null);
  version = $state<string | null>(null);
  notes = $state<string | null>(null);
  checking = $state(false);
  installing = $state(false);
  error = $state<string | null>(null);

  private update: Update | null = null;
  private autoStarted = false;

  async init(): Promise<void> {
    if (!this.available || this.currentVersion) return;
    try {
      const { getVersion } = await import('@tauri-apps/api/app');
      this.currentVersion = await getVersion();
    } catch {
      // The version chip is cosmetic.
    }
  }

  /** Silent check once per launch; a missing release feed is ignored. */
  async auto(): Promise<void> {
    if (!this.available || this.autoStarted) return;
    this.autoStarted = true;
    await this.init();
    const version = await this.check(true);
    if (version) app.notify(`Update ${version} is available in Settings`, 4000);
  }

  /** Returns the new version when one is available. */
  async check(silent = false): Promise<string | null> {
    if (!this.available || this.checking) return null;
    this.checking = true;
    this.error = null;
    try {
      const { check } = await import('@tauri-apps/plugin-updater');
      const found = await check();
      if (found) {
        this.update = found;
        this.version = found.version;
        this.notes = found.body?.trim() || null;
        return found.version;
      }
      this.update = null;
      this.version = null;
      this.notes = null;
      if (!silent) app.notify('You are up to date');
      return null;
    } catch (error) {
      const message = friendly(error);
      // Before the first published release the endpoint is a 404: not worth alarming anyone.
      if (!silent) this.error = message;
      return null;
    } finally {
      this.checking = false;
    }
  }

  async install(): Promise<void> {
    const update = this.update;
    if (!update || this.installing) return;
    this.installing = true;
    this.error = null;
    try {
      await update.downloadAndInstall();
      const { relaunch } = await import('@tauri-apps/plugin-process');
      await relaunch();
    } catch (error) {
      this.error = friendly(error);
    } finally {
      this.installing = false;
    }
  }
}

function friendly(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  // The updater reports a missing/unparseable feed as "Could not fetch a valid release JSON".
  if (/valid release json|release json|404/i.test(message)) {
    return 'No update feed yet. Publish a GitHub release to enable updates.';
  }
  if (/error sending request|connect|dns|offline|timed out|network/i.test(message)) {
    return 'Cannot reach the update server. Check your connection.';
  }
  if (/signature|verify|minisign/i.test(message)) {
    return 'The update signature could not be verified.';
  }
  return message || 'Update check failed';
}

export const updates = new UpdateState();
