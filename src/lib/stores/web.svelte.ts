import { data, inTauri } from '$lib/data';
import { webCore } from '$lib/data/wasm';
import { backupDue, backupFileName, downloadBytes, lastBackupText } from '$lib/web/backup';
import { isIosSafari, isStandalone, type InstallPromptEvent } from '$lib/web/install';
import { requestPersistence, type PersistResult } from '$lib/web/opfs';
import { activate, registerServiceWorker, reloadWhenReplaced, type WorkerLike } from '$lib/web/update';

const LAST_BACKUP = 'web.last_backup';
const FIRST_SEEN = 'web.first_seen';
const FIRST_RUN_KEY = 'inkally.firstRunSeen';

/** Wraps localStorage so a blocked or full one never breaks the page. */
function local(op: 'get' | 'set', key: string, value?: string): string | null {
  try {
    if (op === 'set') {
      localStorage.setItem(key, value ?? '');
      return null;
    }
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

/**
 * State for the browser-only UI: where the data lives, backups, the first-run notice and the install prompt. Everything
 * here is inert in the desktop app (`active` is false there and `init` does nothing).
 */
class WebState {
  /** True only on the in-browser (wasm) build. */
  readonly active = !inTauri;
  /** The database is on this device's browser storage; false means in memory and lost when the tab closes. */
  persistent = $state(true);
  /** Why it is not persistent, in plain words. */
  reason = $state<string | null>(null);
  persistResult = $state<PersistResult | null>(null);
  lastBackup = $state<string | null>(null);
  firstSeen = $state<string | null>(null);
  hasData = $state(false);
  firstRunSeen = $state(true);
  /** A backup or restore is in progress. */
  busy = $state(false);
  error = $state<string | null>(null);
  installEvent = $state<InstallPromptEvent | null>(null);
  installed = $state(false);
  ios = $state(false);
  /** Set while a restore replaces the database: stale in-memory edits must not be written over it. */
  restoring = $state(false);
  /** The reminder was dismissed for this visit. */
  reminderDismissed = $state(false);
  /** A new version of the app has been downloaded and is waiting for the person to reload. */
  updateReady = $state(false);
  private waitingWorker: WorkerLike | null = null;

  constructor() {
    // The install event can fire before the app has finished booting, so listen from the start.
    if (this.active && typeof window !== 'undefined') {
      window.addEventListener('beforeinstallprompt', (e) => {
        e.preventDefault();
        this.installEvent = e as InstallPromptEvent;
      });
      window.addEventListener('appinstalled', () => {
        this.installed = true;
        this.installEvent = null;
      });
    }
  }

  get due() {
    return backupDue(this.lastBackup, this.firstSeen, this.hasData);
  }
  get lastBackupText() {
    return lastBackupText(this.lastBackup);
  }

  /** Called once the core is ready. */
  async init() {
    if (!this.active) return;
    const s = webCore.storage();
    this.persistent = s?.persistent ?? false;
    this.reason = s?.reason ?? null;
    this.firstRunSeen = local('get', FIRST_RUN_KEY) === '1';
    this.installed = isStandalone();
    if (!document.querySelector('link[rel="manifest"]')) {
      // Only the browser build is installable, so the manifest is linked here rather than in app.html (the desktop app has none).
      const link = document.createElement('link');
      link.rel = 'manifest';
      link.href = '/manifest.webmanifest';
      document.head.appendChild(link);
    }
    // Offline support and update checks (a no-op in dev builds and where service workers do not exist).
    void registerServiceWorker((w) => {
      this.waitingWorker = w;
      this.updateReady = true;
    });
    this.ios = isIosSafari(navigator.userAgent, navigator.maxTouchPoints);
    if (this.persistent) void requestPersistence().then((r) => (this.persistResult = r));
    try {
      this.lastBackup = await data.getSetting(LAST_BACKUP);
      this.firstSeen = await data.getSetting(FIRST_SEEN);
      if (!this.firstSeen) {
        this.firstSeen = new Date().toISOString();
        await data.setSetting(FIRST_SEEN, this.firstSeen);
      }
    } catch {
      /* the indicator just stays on its defaults */
    }
  }

  /** Re-reads whether there is anything worth backing up (call after the book has loaded or changed). */
  async refreshHasData() {
    if (!this.active) return;
    try {
      const book = await data.getBook();
      const [chapters, entries] = await Promise.all([data.listChapters(book.book_id), data.listEntries(book.world_id)]);
      this.hasData = chapters.length > 0 || entries.length > 0;
    } catch {
      /* keep the previous answer */
    }
  }

  dismissFirstRun() {
    this.firstRunSeen = true;
    local('set', FIRST_RUN_KEY, '1');
  }

  /** Downloads the whole database as `inkally-backup-YYYY-MM-DD.db` and remembers when. */
  async downloadBackup(): Promise<boolean> {
    this.error = null;
    this.busy = true;
    try {
      // Written before the export, so the file itself carries a truthful "last backed up".
      const stamp = new Date().toISOString();
      await data.setSetting(LAST_BACKUP, stamp);
      const bytes = await webCore.exportDb();
      downloadBytes(bytes, backupFileName());
      this.lastBackup = stamp;
      return true;
    } catch (e) {
      this.error = `The backup could not be made: ${e instanceof Error ? e.message : String(e)}`;
      return false;
    } finally {
      this.busy = false;
    }
  }

  /**
   * Replaces everything with a backup file, then reloads. The file is checked and migrated before anything changes;
   * a bad file leaves the current data alone and reports why.
   */
  async restore(file: File, flush: () => Promise<void>): Promise<void> {
    this.error = null;
    this.busy = true;
    try {
      await this.restoreBytes(new Uint8Array(await file.arrayBuffer()), flush);
    } catch (e) {
      this.restoring = false;
      this.error = typeof e === 'string' ? e : e instanceof Error ? e.message : String(e);
      this.busy = false;
    }
  }

  /** The restore itself, then a reload. Throws on failure (the caller reports it and resets `busy`/`restoring`). */
  async restoreBytes(bytes: Uint8Array, flush: () => Promise<void>): Promise<void> {
    await flush(); // what is on screen goes in first, and nothing may write after the restore
    this.restoring = true;
    await webCore.restoreDb(bytes);
    await data.setSetting(LAST_BACKUP, new Date().toISOString());
    location.reload();
  }

  /** Switches to the downloaded version and reloads. The caller saves pending edits first. */
  applyUpdate() {
    const w = this.waitingWorker;
    if (!w) {
      location.reload();
      return;
    }
    reloadWhenReplaced();
    activate(w);
  }

  async install() {
    const ev = this.installEvent;
    if (!ev) return;
    this.installEvent = null;
    try {
      await ev.prompt();
      const { outcome } = await ev.userChoice;
      if (outcome === 'accepted') this.installed = true;
    } catch {
      /* the browser refused; nothing to do */
    }
  }
}

export const web = new WebState();
