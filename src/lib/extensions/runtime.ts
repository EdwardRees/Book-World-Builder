/**
 * The desktop app's side of extensions at run time: which extensions are enabled and what they may do, one broker per
 * frame, the change feed, and the few things an extension can ask the app to do (badge, message, open something).
 * Everything the broker needs comes in through `deps`, so this is tested without a browser or Tauri.
 */
import { Broker } from './broker';
import { ChangeFeed, type ChangeKind } from './changes';
import type { Host, ReadAdapter } from './methods';
import { BrokerError, type Grant, type Outgoing } from './protocol';
import type { FrameSession } from './session';
import type { ExtensionInfo } from './types';

export interface RuntimeDeps {
  list(): Promise<ExtensionInfo[]>;
  data: ReadAdapter;
  /** The host without its `ui` part; the runtime supplies that. */
  host: Omit<Host, 'ui'>;
  nav: { openChapter(id: string, offset?: number): void; openEntry(id: string): void; openSettings(extId: string): void; openPage(extId: string, surfaceId: string): void };
  /** Subscribes to writes of book data; returns the unsubscribe. */
  onDataChange(fn: (kinds: readonly ChangeKind[]) => void): () => void;
  changeWindowMs?: number;
}

export class ExtensionRuntime {
  private infos = new Map<string, ExtensionInfo>();
  private sessions = new Map<string, Set<FrameSession>>();
  private feed: ChangeFeed;
  private off: () => void;
  badges = new Map<string, string>();
  notices: { extId: string; text: string }[] = [];
  private subscribers = new Set<() => void>();

  /** Calls `fn` whenever the extension list, a badge or a notice changes; returns the unsubscribe. */
  subscribe(fn: () => void): () => void {
    this.subscribers.add(fn);
    return () => this.subscribers.delete(fn);
  }

  private changed(): void {
    for (const fn of [...this.subscribers]) fn();
  }

  constructor(private d: RuntimeDeps) {
    this.feed = new ChangeFeed(d.changeWindowMs ?? 300, (e) => this.deliver(e));
    this.off = d.onDataChange((kinds) => this.feed.note(kinds));
  }

  dispose(): void {
    this.off();
    this.feed.dispose();
  }

  async refresh(): Promise<void> {
    this.infos = new Map((await this.d.list()).map((i) => [i.id, i]));
    // A switched-off or removed extension keeps no badge.
    for (const id of [...this.badges.keys()]) if (!this.infos.get(id)?.enabled) this.badges.delete(id);
    this.changed();
  }

  /** Enabled extensions only. */
  enabled(): ExtensionInfo[] {
    return [...this.infos.values()].filter((i) => i.enabled);
  }

  grants(extId: string): Grant[] {
    const i = this.infos.get(extId);
    return i?.enabled ? i.grants : [];
  }

  /** The broker factory for one extension's frame: pass it to the frame component as `makeBroker`. */
  brokerFor(extId: string): (send: (m: Outgoing) => void, abuse: () => void) => Broker {
    return (send, abuse) =>
      new Broker({
        extId,
        data: this.d.data,
        host: { ...this.d.host, ui: this.ui() },
        grants: () => this.grants(extId),
        send,
        onAbuse: abuse,
      });
  }

  /** Remembers a running session so it can be sent events; returns the function that forgets it. */
  track(extId: string, s: FrameSession): () => void {
    const set = this.sessions.get(extId) ?? new Set();
    set.add(s);
    this.sessions.set(extId, set);
    return () => set.delete(s);
  }

  /** The app restored or replaced its data: every listening extension should read it all again. */
  resync(): void {
    this.feed.resync();
  }

  private deliver(e: { kinds: ChangeKind[] } | { resync: true }): void {
    for (const [id, set] of this.sessions) {
      // Read live: switching the grant off stops events at once. Scope is enforced again when the extension reads.
      if (!this.grants(id).some((g) => g.permission === 'book.changes')) continue;
      for (const s of set) s.event('changes', e);
    }
  }

  private ui(): Host['ui'] {
    const allowed = (extId: string) => this.infos.get(extId)?.enabled === true;
    return {
      openChapter: (id, offset) => this.d.nav.openChapter(id, offset),
      openEntry: (id) => this.d.nav.openEntry(id),
      openSettings: (id) => this.d.nav.openSettings(id),
      openPage: (extId, surfaceId) => {
        const info = this.infos.get(extId);
        if (!info?.enabled || !info.manifest.contributes.surfaces.some((s) => s.type === 'page' && s.id === surfaceId)) {
          throw new BrokerError('not_found', 'This extension has no such page.');
        }
        this.d.nav.openPage(extId, surfaceId);
      },
      setBadge: (extId, text) => {
        if (!allowed(extId)) return;
        if (text) this.badges.set(extId, text);
        else this.badges.delete(extId);
        this.changed();
      },
      notify: (extId, text) => {
        if (!allowed(extId)) return;
        this.notices = [...this.notices, { extId, text }].slice(-5);
        this.changed();
      },
    };
  }
}
