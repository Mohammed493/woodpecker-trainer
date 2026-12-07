import {
  backupDelete,
  backupList,
  backupRead,
  backupWrite,
  isTauri,
  type BackupInfo,
} from './backend';
import { app } from './stores.svelte';

/** Write at most one automatic snapshot per window. */
const AUTO_INTERVAL_MS = 12 * 60 * 60 * 1000;
const SESSION_INTERVAL_MS = 60 * 60 * 1000;

/**
 * Rolling local snapshots in the app data directory. They protect against a corrupt
 * or cleared WebView profile and are independent of the optional cloud sync.
 */
class BackupState {
  readonly available = isTauri;
  items = $state<BackupInfo[]>([]);
  lastBackupAt = $state<number | null>(null);
  busy = $state(false);
  loading = $state(false);
  error = $state<string | null>(null);

  private started = false;

  async refresh(): Promise<void> {
    if (!this.available) return;
    this.loading = true;
    this.error = null;
    try {
      this.items = await backupList();
      this.lastBackupAt = this.items[0]?.modifiedAt ?? null;
    } catch (error) {
      this.error = String(error);
    } finally {
      this.loading = false;
    }
  }

  /** Once per launch, after the initial sync has had a chance to merge. */
  async auto(): Promise<void> {
    if (!this.available || this.started) return;
    this.started = true;
    await this.maybeWrite(AUTO_INTERVAL_MS);
  }

  /** After a session, snapshot if the newest backup is more than an hour old. */
  async afterSession(): Promise<void> {
    await this.maybeWrite(SESSION_INTERVAL_MS);
  }

  private async maybeWrite(minIntervalMs: number): Promise<void> {
    if (!this.available) return;
    try {
      const items = await backupList();
      this.items = items;
      this.lastBackupAt = items[0]?.modifiedAt ?? null;
      const newest = items[0]?.modifiedAt ?? 0;
      if (Date.now() - newest >= minIntervalMs) await this.now(true);
    } catch {
      // Backups must never block launch or training.
    }
  }

  async now(silent = false): Promise<void> {
    if (!this.available || this.busy) return;
    this.busy = true;
    this.error = null;
    try {
      await backupWrite(JSON.stringify(app.snapshot()));
      await this.refresh();
      if (!silent) app.notify('Backup saved');
    } catch (error) {
      this.error = String(error);
      if (!silent) app.notify('Backup failed');
    } finally {
      this.busy = false;
    }
  }

  /** Replace local progress from a snapshot. Returns false when the file is invalid. */
  async restore(name: string): Promise<boolean> {
    if (!this.available || this.busy) return false;
    this.busy = true;
    this.error = null;
    try {
      const raw = await backupRead(name);
      if (!app.restoreSnapshot(raw)) throw new Error('That backup is not a valid progress snapshot');
      app.route = 'home';
      app.notify('Backup restored');
      return true;
    } catch (error) {
      this.error = String(error);
      return false;
    } finally {
      this.busy = false;
    }
  }

  async remove(name: string): Promise<void> {
    if (!this.available || this.busy) return;
    this.busy = true;
    this.error = null;
    try {
      await backupDelete(name);
      await this.refresh();
      app.notify('Backup deleted');
    } catch (error) {
      this.error = String(error);
    } finally {
      this.busy = false;
    }
  }
}

export const backups = new BackupState();
