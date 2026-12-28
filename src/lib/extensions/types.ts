/** Mirrors the JSON of `src-tauri/src/extensions` (desktop only). Struct fields are snake_case; settings-field options are camelCase. */
import type { Grant, PermissionName } from './protocol';

export type ScopeKind = 'all' | 'chosen';
export interface PermissionRequest { permission: PermissionName; scope: ScopeKind }
export interface Surface { id: string; type: 'panel' | 'page'; title: string; icon: string }
export interface Choice { value: string; label: string }
export type FieldKind =
  | { type: 'boolean'; default: boolean }
  | { type: 'string'; default: string; maxLength?: number | null; multiline?: boolean }
  | { type: 'number'; default: number; min?: number | null; max?: number | null; step?: number | null }
  | { type: 'integer'; default: number; min?: number | null; max?: number | null }
  | { type: 'choice'; default: string; choices: Choice[] };
export type SettingField = { key: string; label: string; description?: string | null; section?: string | null } & FieldKind;

export interface Manifest {
  id: string;
  name: string;
  version: string;
  description: string;
  author: string;
  api_version: number;
  min_app_version: string | null;
  entry: string;
  permissions: PermissionRequest[];
  contributes: { surfaces: Surface[]; settings: SettingField[] };
}

export interface ExtensionInfo {
  id: string;
  name: string;
  version: string;
  pending_version: string | null;
  enabled: boolean;
  source: string;
  last_error: string | null;
  manifest: Manifest;
  grants: Grant[];
}

export interface StagePreview { token: string; manifest: Manifest; installed_version: string | null; dev: boolean; asks_for_more: boolean }
export type InstallOutcome = 'installed' | 'updated' | 'pending_approval';
export interface InstallReport { info: ExtensionInfo; outcome: InstallOutcome; reset_settings: string[] }

/** What the Rust side rejects with. `message` is already plain language. */
export interface ExtErrorInfo { code: string; message: string }

export interface ExtensionsApi {
  list(): Promise<ExtensionInfo[]>;
  /** Asks the person to pick an extension file; null if they cancel. */
  pickFile(): Promise<string | null>;
  /** Asks the person to pick a folder to load as a developer extension; null if they cancel. */
  pickFolder(): Promise<string | null>;
  stage(path: string): Promise<StagePreview>;
  stageDir(path: string): Promise<StagePreview>;
  confirm(token: string, grants: Grant[], enable: boolean): Promise<InstallReport>;
  cancel(token: string): Promise<void>;
  setEnabled(id: string, enabled: boolean): Promise<ExtensionInfo>;
  setGrants(id: string, grants: Grant[]): Promise<ExtensionInfo>;
  remove(id: string, keepData: boolean): Promise<void>;
  settings(id: string): Promise<Record<string, unknown>>;
  setSetting(id: string, key: string, value: unknown): Promise<unknown>;
  resetSettings(id: string): Promise<void>;
  /** The books the person has, for choosing which an extension may read. */
  worlds(): Promise<{ id: string; name: string }[]>;
}
