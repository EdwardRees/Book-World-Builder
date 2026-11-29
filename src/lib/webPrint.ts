/**
 * Printing in a browser. The Rust core builds the same standalone print document the desktop prints; here it is shown in
 * a hidden iframe on the page (nothing to be blocked as a pop-up) and the browser's own print dialog is opened for it,
 * where the user prints or chooses "Save as PDF". If the iframe cannot be printed, the document is opened in a new tab
 * instead and the user is told to press Ctrl/Cmd+P there.
 */

export const POPUP_BLOCKED = 'Your browser blocked the print window. Allow pop-ups for this site (look for an icon at the right of the address bar), then press the button again.';

/** Waits for the frame's document to load, then a moment for images (they are data: URLs, but still decode). */
function loaded(frame: HTMLIFrameElement): Promise<void> {
  return new Promise((resolve) => {
    let done = false;
    const finish = () => {
      if (done) return;
      done = true;
      setTimeout(resolve, 250);
    };
    frame.addEventListener('load', finish, { once: true });
    setTimeout(finish, 5000); // never hang on a browser that does not fire load for srcdoc
  });
}

/** Opens the print dialog for `html` (a complete HTML document). Rejects with a message fit to show the user. */
export async function printHtml(html: string, title = 'WorldForge', doc: Document = document): Promise<void> {
  const frame = doc.createElement('iframe');
  frame.setAttribute('aria-hidden', 'true');
  frame.title = title;
  // Off-screen but laid out at a real size (a display:none frame prints blank in some browsers).
  frame.style.cssText = 'position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden;';
  const ready = loaded(frame);
  frame.srcdoc = html;
  doc.body.appendChild(frame);
  await ready;
  const win = frame.contentWindow;
  const cleanup = () => frame.remove();
  try {
    if (!win) throw new Error('no frame window');
    win.addEventListener('afterprint', () => setTimeout(cleanup, 500), { once: true });
    win.focus();
    win.print();
  } catch {
    cleanup();
    return printInNewTab(html, doc);
  }
  // Some browsers never report afterprint for a frame; do not leave a large document in the page forever.
  setTimeout(cleanup, 10 * 60_000);
}

/** Fallback: a new tab holding the print document; the user prints it with the browser's menu or Ctrl/Cmd+P. */
function printInNewTab(html: string, doc: Document): void {
  const url = URL.createObjectURL(new Blob([html], { type: 'text/html;charset=utf-8' }));
  const w = (doc.defaultView ?? window).open(url, '_blank');
  if (!w) {
    URL.revokeObjectURL(url);
    throw POPUP_BLOCKED;
  }
  setTimeout(() => URL.revokeObjectURL(url), 5 * 60_000);
}
