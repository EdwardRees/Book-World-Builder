/**
 * What a file picker hands to the data layer. On the desktop a pick is a path string (the Rust command reads or writes
 * the file). In a browser there are no paths: an "open" pick is the file's bytes, and a "save" pick is just the name the
 * download will have (the bytes are produced by the core and downloaded afterwards).
 */

/** A file the user picked in a browser. */
export interface WebFile {
  readonly webFile: true;
  name: string;
  bytes: Uint8Array;
}

/** A browser "save": the name the downloaded file will have. */
export interface WebSave {
  readonly webSave: true;
  name: string;
}

export type OpenTarget = string | WebFile;
export type SaveTarget = string | WebSave;

export const isWebFile = (x: unknown): x is WebFile => typeof x === 'object' && x !== null && (x as WebFile).webFile === true;
export const isWebSave = (x: unknown): x is WebSave => typeof x === 'object' && x !== null && (x as WebSave).webSave === true;

/** A file name from a path or a suggested path: the last segment, with characters browsers dislike in downloads replaced. */
export function fileNameOf(pathOrName: string | undefined, fallback = 'download'): string {
  const base = (pathOrName ?? '').split(/[\\/]/).pop() ?? '';
  const clean = base.replace(/[\u0000-\u001f<>:"|?*]/g, ' ').replace(/\s+/g, ' ').trim();
  return clean || fallback;
}

/** `dest` with the extension `ext` (no dot) added when its name does not end in it. */
export function ensureExt(dest: SaveTarget, ext: string): SaveTarget {
  const fix = (n: string) => (n.toLowerCase().endsWith(`.${ext}`) ? n : `${n}.${ext}`);
  return typeof dest === 'string' ? fix(dest) : { ...dest, name: fix(dest.name) };
}

/** "to <path>" on the desktop, "as <name> (see your Downloads folder)" in a browser. */
export function savedWhere(dest: SaveTarget): string {
  return typeof dest === 'string' ? `to ${dest}` : `as ${dest.name}. Look in your Downloads folder`;
}

/** The file's type from its name, for the download. */
export function mimeFor(name: string): string {
  const ext = name.toLowerCase().split('.').pop() ?? '';
  const types: Record<string, string> = {
    docx: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
    odt: 'application/vnd.oasis.opendocument.text',
    epub: 'application/epub+zip',
    zip: 'application/zip',
    csv: 'text/csv;charset=utf-8',
    svg: 'image/svg+xml',
    png: 'image/png',
    json: 'application/json',
    db: 'application/vnd.sqlite3'
  };
  return types[ext] ?? 'application/octet-stream';
}

/** Hands `bytes` to the browser as a download called `filename`. */
export function downloadFile(bytes: Uint8Array, filename: string, mime = mimeFor(filename), doc: Document = document): void {
  const blob = new Blob([bytes.slice().buffer as ArrayBuffer], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = doc.createElement('a');
  a.href = url;
  a.download = filename;
  a.rel = 'noopener';
  doc.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 30_000); // not at once: the browser may still be reading it
}

/**
 * Opens the browser's file chooser (an <input type=file>, which works everywhere, unlike showOpenFilePicker) and reads
 * the chosen file. Resolves null when the user cancels. Call it straight from a click so the browser allows the dialog.
 */
export function pickWebFile(accept: string[] = [], doc: Document = document): Promise<WebFile | null> {
  return new Promise((resolve, reject) => {
    const input = doc.createElement('input');
    input.type = 'file';
    if (accept.length) input.accept = accept.map((e) => (e.startsWith('.') ? e : `.${e}`)).join(',');
    input.style.display = 'none';
    let settled = false;
    const done = (fn: () => void) => {
      if (settled) return;
      settled = true;
      input.remove();
      fn();
    };
    input.addEventListener('change', () => {
      const f = input.files?.[0];
      if (!f) return done(() => resolve(null));
      f.arrayBuffer().then(
        (buf) => done(() => resolve({ webFile: true, name: f.name, bytes: new Uint8Array(buf) })),
        () => done(() => reject(`Could not read ${f.name}.`))
      );
    });
    input.addEventListener('cancel', () => done(() => resolve(null)));
    doc.body.appendChild(input);
    input.click();
  });
}
