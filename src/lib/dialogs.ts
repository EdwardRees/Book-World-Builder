import { open as tauriOpen, save as tauriSave } from '@tauri-apps/plugin-dialog';
import { fileNameOf, pickWebFile, type OpenTarget, type SaveTarget } from './files';

/** The answer to anything that needs the desktop's file system, in plain words. */
export const WEB_UNAVAILABLE = "This isn't available in the web version yet.";

const inBrowser = () => typeof window !== 'undefined' && !('__TAURI_INTERNALS__' in window);

/** False in a browser, which cannot write into a chosen folder (a .zip download does the same job). */
export const canPickFolder = (): boolean => !inBrowser();

export interface OpenOptions {
  multiple?: boolean;
  directory?: boolean;
  canCreateDirectories?: boolean;
  title?: string;
  filters?: { name: string; extensions: string[] }[];
}
export interface SaveOptions {
  defaultPath?: string;
  title?: string;
  filters?: { name: string; extensions: string[] }[];
}

/**
 * Picks one file. On the desktop: Tauri's native dialog, answering the path (null when cancelled). In a browser the
 * native dialog does not exist (the call fails), so the browser's own file chooser is used and the answer is the file's
 * bytes (`WebFile`); the data layer takes either. Folders cannot be chosen in a browser.
 */
export async function open(options: OpenOptions = {}): Promise<OpenTarget | null> {
  try {
    const r = await tauriOpen({ ...options, multiple: false });
    return typeof r === 'string' ? r : null;
  } catch (e) {
    if (!inBrowser()) throw e;
    if (options.directory) throw WEB_UNAVAILABLE;
    return pickWebFile(options.filters?.flatMap((f) => f.extensions) ?? []);
  }
}

/**
 * Chooses where to save. On the desktop: Tauri's native dialog, answering the path (null when cancelled). In a
 * browser there is nothing to choose: the answer is the name the download will have, and the file is downloaded once it
 * has been built.
 */
export async function save(options: SaveOptions = {}): Promise<SaveTarget | null> {
  try {
    return (await tauriSave(options)) ?? null;
  } catch (e) {
    if (!inBrowser()) throw e;
    return { webSave: true, name: fileNameOf(options.defaultPath) };
  }
}
