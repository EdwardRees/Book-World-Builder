/** The address of an outside link (web page or mail) that a click landed on, or null for anything the app handles itself. */
export function externalHref(target: EventTarget | null): string | null {
  const a = target instanceof Element ? target.closest('a[href]') : null;
  const href = a?.getAttribute('href') ?? '';
  return /^(https?:|mailto:)/i.test(href) ? href : null;
}
