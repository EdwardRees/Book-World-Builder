/**
 * Which extension frames are alive and where each is shown. Frames live in one fixed layer (`FrameLayer.svelte`) and
 * are never moved in the DOM, because moving an iframe reloads it. Whoever wants a frame visible (a docked panel, a page)
 * *claims* a placeholder element for it; the layer lays the frame over that element. With no claim the frame stays
 * alive, hidden with `visibility:hidden`, so it keeps its state and its timers.
 */
import type { SessionState } from './session';

class FrameStore {
  /** Keys (`extensionId/surfaceId`) of frames that exist, in the order they were first needed. */
  alive = $state<string[]>([]);
  urls = $state<Record<string, string>>({});
  states = $state<Record<string, SessionState>>({});
  generation = $state<Record<string, number>>({});
  /** The element each frame is currently shown over, if any. */
  slots = $state<Record<string, HTMLElement | null>>({});

  /** Makes sure the frame exists (it starts loading at once). */
  ensure(key: string, url: string): void {
    this.urls[key] = url;
    if (!this.alive.includes(key)) this.alive = [...this.alive, key];
  }

  /** Shows the frame over `el`. */
  show(key: string, el: HTMLElement): void {
    this.slots[key] = el;
  }

  /** Stops showing it over `el`. A later claim by someone else is left alone. */
  hide(key: string, el: HTMLElement | null): void {
    if (this.slots[key] === el) this.slots[key] = null;
  }

  /** Destroys the frame (the extension was switched off or removed). */
  drop(key: string): void {
    this.alive = this.alive.filter((k) => k !== key);
    delete this.urls[key];
    delete this.states[key];
    delete this.slots[key];
  }

  /** Loads the frame afresh (a new handshake). */
  reload(key: string): void {
    this.generation[key] = (this.generation[key] ?? 0) + 1;
  }

  reset(): void {
    this.alive = [];
    this.urls = {};
    this.states = {};
    this.generation = {};
    this.slots = {};
  }
}

export const frames = new FrameStore();
export const frameKey = (extId: string, surfaceId: string) => `${extId}/${surfaceId}`;
