import light from './light.json';
import dark from './dark.json';
import highContrast from './high-contrast.json';

/** An app theme: CSS variables only. (Book styles, i.e. how the finished book looks, are separate.) */
export interface ThemeDef {
  id: string;
  name: string;
  variables: Record<string, string>;
}

export const BUILTIN_THEMES: ThemeDef[] = [light, dark, highContrast];
export const DEFAULT_THEME_ID = 'light';
/** Every variable a theme may set (the Light theme defines them all; the Rust loader uses the same list). */
export const VARIABLE_NAMES: string[] = Object.keys(light.variables);

/** The theme with this id, or Light when it is unknown (e.g. a deleted theme file). */
export function resolveTheme(all: ThemeDef[], id: string | null | undefined): ThemeDef {
  return all.find((t) => t.id === id) ?? BUILTIN_THEMES[0];
}

/**
 * Default for a variable a theme omits, before falling back to Light. Themes saved before `--divider` existed
 * drew every line with their `--border`, so that is what they keep drawing.
 */
export function legacyDefault(vars: Record<string, string>, name: string): string | undefined {
  return name === '--divider' ? vars['--border'] : undefined;
}

/**
 * Applies a theme by setting CSS variables on `root`. Every known variable is set each time (missing ones
 * fall back to Light), so nothing from a previously applied theme lingers; names outside the known list
 * are ignored.
 */
export function applyTheme(root: HTMLElement, theme: ThemeDef, base: ThemeDef = BUILTIN_THEMES[0]) {
  for (const name of VARIABLE_NAMES) {
    const value = theme.variables[name] ?? legacyDefault(theme.variables, name) ?? base.variables[name];
    if (value !== undefined) root.style.setProperty(name, value);
  }
  root.dataset.theme = theme.id;
}
