/** Mirrors the JSON of `src-tauri/src/local_ai` (desktop only). */

export type ModelRole = 'embedding' | 'chat';

export type ModelNeed = { role: ModelRole; size_bytes: number };

export type AiStatus =
  | { state: 'ready'; embedding_id: string }
  | { state: 'needs_setup'; step: 'install_ollama'; download_url: string }
  | { state: 'needs_setup'; step: 'start_ollama'; can_auto_start: boolean }
  | { state: 'needs_setup'; step: 'update_ollama'; found: string; download_url: string }
  | { state: 'needs_setup'; step: 'download_models'; models: ModelNeed[]; total_bytes: number; free_disk_bytes: number | null }
  | { state: 'unavailable'; reason: 'too_little_memory'; ram_gb: number; needed_gb: number }
  | { state: 'unavailable'; reason: 'remote_endpoint' }
  | { state: 'unavailable'; reason: 'port_in_use' };

export type PullPhase = 'preparing' | 'downloading' | 'verifying';

export type PullEvent =
  | { kind: 'progress'; role: ModelRole; phase: PullPhase; completed: number; total: number; overall_completed: number; overall_total: number }
  | { kind: 'model_done'; role: ModelRole }
  | { kind: 'done' };

/** What the Rust side rejects with. `message` is already plain language; `detail` is the raw text for a disclosure. */
export type AiErrorInfo = { code: string; message: string; detail?: string };

export type ChatModelInfo = { tag: string; size_bytes: number; recommended: boolean };

/** `selected` may be missing from `models` if Ollama could not describe it a moment ago. */
export type ChatChoices = { models: ChatModelInfo[]; selected: string; custom: boolean; fell_back_from: string | null };

export interface LocalAiApi {
  status(): Promise<AiStatus>;
  /** Asks the app to start an installed Ollama. Resolves to whether a start was attempted. */
  startOllama(): Promise<boolean>;
  /** Downloads whatever is missing. Resolves when done; rejects with an AiErrorInfo (code `cancelled` after `cancelPull`). */
  pull(onEvent: (e: PullEvent) => void): Promise<void>;
  cancelPull(): Promise<void>;
  openUrl(url: string): Promise<void>;
  /** The installed chat models, and which one is in use. */
  chatChoices(): Promise<ChatChoices>;
  /** Uses this installed model for chat; `null` goes back to the recommended one. */
  setChatModel(tag: string | null): Promise<void>;
}
