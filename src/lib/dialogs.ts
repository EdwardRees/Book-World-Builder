import { open as tauriOpen, save as tauriSave } from '@tauri-apps/plugin-dialog';

/** Same wording as the web core's answer to file-based commands. */
export const WEB_UNAVAILABLE = "This isn't available in the web version yet.";

const inBrowser = () => typeof window !== 'undefined' && !('__TAURI_INTERNALS__' in window);

/** Tauri's native file pickers. In a plain browser there is no native dialog, so they say so (callers show the message; thrown as a string, like a rejected invoke). */
export const open: typeof tauriOpen = async (options) => {
  try {
    return await tauriOpen(options);
  } catch (e) {
    throw inBrowser() ? WEB_UNAVAILABLE : e;
  }
};

export const save: typeof tauriSave = async (options) => {
  try {
    return await tauriSave(options);
  } catch (e) {
    throw inBrowser() ? WEB_UNAVAILABLE : e;
  }
};
