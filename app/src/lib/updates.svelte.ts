import type { Update } from '@tauri-apps/plugin-updater';
import { isAndroid, isTauri } from './backend';
import { app } from './stores.svelte';

/**
 * Android has no `tauri-plugin-updater`, so it follows the same GitHub release
 * as the desktop app: the release page must carry the signed APK. The check
 * reads the public GitHub API, the download goes to the app cache, and the
 * system installer (which always asks the user) replaces the app.
 */
const RELEASES_API = 'https://api.github.com/repos/Mohammed493/woodpecker-trainer/releases/latest';

interface AndroidRelease {
  version: string;
  notes: string | null;
  apkUrl: string;
  apkName: string;
  apkSize: number;
}

/** Numeric compare of `1.2.3` style versions; pre-release suffixes are ignored. */
function compareVersions(a: string, b: string): number {
  const parse = (value: string): number[] =>
    value
      .trim()
      .replace(/^v/i, '')
      .split(/[.+-]/)
      .slice(0, 3)
      .map((part) => Number.parseInt(part, 10) || 0);
  const left = parse(a);
  const right = parse(b);
  for (let i = 0; i < 3; i += 1) {
    const delta = (left[i] ?? 0) - (right[i] ?? 0);
    if (delta !== 0) return delta;
  }
  return 0;
}

class UpdateState {
  /** Desktop uses Tauri's updater; Android uses the release APK. The web does neither. */
  readonly available = isTauri;
  readonly android = isTauri && isAndroid;

  currentVersion = $state<string | null>(null);
  version = $state<string | null>(null);
  notes = $state<string | null>(null);
  checking = $state(false);
  installing = $state(false);
  /** 0..1 while the Android APK downloads. */
  progress = $state<number | null>(null);
  /** The Android installer was launched and waits for the user to confirm. */
  installPrompt = $state(false);
  error = $state<string | null>(null);

  private update: Update | null = null;
  private androidRelease: AndroidRelease | null = null;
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
    this.installPrompt = false;
    try {
      return this.android ? await this.checkAndroid(silent) : await this.checkDesktop(silent);
    } catch (error) {
      // Before the first published release the endpoint is a 404: not worth alarming anyone.
      if (!silent) this.error = friendly(error);
      return null;
    } finally {
      this.checking = false;
    }
  }

  private async checkDesktop(silent: boolean): Promise<string | null> {
    const { check } = await import('@tauri-apps/plugin-updater');
    const found = await check();
    if (!found) {
      this.update = null;
      this.clearVersion();
      if (!silent) app.notify('You are up to date');
      return null;
    }
    this.update = found;
    this.version = found.version;
    this.notes = found.body?.trim() || null;
    return found.version;
  }

  private async checkAndroid(silent: boolean): Promise<string | null> {
    await this.init();
    const response = await fetch(RELEASES_API, {
      headers: { Accept: 'application/vnd.github+json' },
      cache: 'no-store',
    });
    if (!response.ok) {
      throw new Error(response.status === 404 ? 'release feed 404' : `GitHub returned ${response.status}`);
    }

    const release = (await response.json()) as {
      tag_name?: string;
      body?: string | null;
      assets?: { name?: string; browser_download_url?: string; size?: number }[];
    };
    const version = String(release.tag_name ?? '').replace(/^v/i, '');
    const current = this.currentVersion ?? '0.0.0';
    if (!version || compareVersions(version, current) <= 0) {
      this.androidRelease = null;
      this.clearVersion();
      if (!silent) app.notify('You are up to date');
      return null;
    }

    const assets = Array.isArray(release.assets) ? release.assets : [];
    const apks = assets.filter(
      (asset) =>
        typeof asset.name === 'string' &&
        /\.apk$/i.test(asset.name) &&
        typeof asset.browser_download_url === 'string',
    );
    const apk =
      apks.find((asset) => /universal|aarch64|arm64/i.test(asset.name ?? '')) ?? apks[0];
    if (!apk?.browser_download_url) {
      throw new Error('The latest release has no APK asset.');
    }

    this.androidRelease = {
      version,
      notes: release.body?.trim() || null,
      apkUrl: apk.browser_download_url,
      apkName: apk.name ?? 'update.apk',
      apkSize: typeof apk.size === 'number' ? apk.size : 0,
    };
    this.version = version;
    this.notes = this.androidRelease.notes;
    return version;
  }

  private clearVersion(): void {
    this.version = null;
    this.notes = null;
    this.androidRelease = null;
    this.update = null;
    this.progress = null;
  }

  async install(): Promise<void> {
    if (this.installing) return;
    if (this.android) {
      await this.installAndroid();
      return;
    }

    const update = this.update;
    if (!update) return;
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

  private async installAndroid(): Promise<void> {
    const release = this.androidRelease;
    if (!release) return;
    this.installing = true;
    this.error = null;
    this.progress = 0;
    try {
      const { canInstall, requestInstallPermission, install } = await import(
        'tauri-plugin-android-installer-api'
      );
      // Android 8+ requires a one-time "install unknown apps" toggle per source.
      if (!(await canInstall())) {
        await requestInstallPermission();
        if (!(await canInstall())) {
          this.error =
            'Allow "Install unknown apps" for Woodpecker Trainer, then try again.';
          return;
        }
      }

      const { download } = await import('@tauri-apps/plugin-upload');
      const { appCacheDir, join } = await import('@tauri-apps/api/path');
      const path = await join(await appCacheDir(), 'woodpecker-update.apk');
      await download(release.apkUrl, path, ({ progressTotal, total }) => {
        const size = total || release.apkSize;
        if (size > 0) this.progress = Math.min(1, progressTotal / size);
      });

      this.progress = 1;
      await install(path);
      this.installPrompt = true;
    } catch (error) {
      this.error = friendly(error);
      this.progress = null;
    } finally {
      this.installing = false;
    }
  }
}

function friendly(error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  // The updater reports a missing/unparseable feed as "Could not fetch a valid release JSON".
  if (/valid release json|release json|404/i.test(message)) {
    return 'No update feed found. The repository must be public and have a published release.';
  }
  if (/no apk/i.test(message)) {
    return 'The latest release has no APK to install.';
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
