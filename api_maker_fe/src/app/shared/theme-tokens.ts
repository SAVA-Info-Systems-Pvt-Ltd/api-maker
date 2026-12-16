/**
 * Reads design tokens out of `src/assets/styles/root-styles.css`.
 *
 * Every colour and gradient in the app is declared there. CSS reaches them with
 * `var(--token)`; this is the equivalent for the handful of places that need a
 * real colour *string* instead — chart libraries (ApexCharts), canvas drawing
 * and anything that is handed a value rather than a stylesheet.
 *
 * `getComputedStyle().getPropertyValue()` returns the **resolved** value, so a
 * semantic token that is itself an alias (`--series-1: var(--am-blue-66)`)
 * comes back as `#61afef`, and a theme-scoped token comes back with the value
 * of the theme that is currently on `<html>`.
 *
 * Values are cached per theme; the cache drops itself as soon as the theme
 * class on `<html>` changes, so callers never have to invalidate it.
 */

const cache = new Map<string, string>();
let cachedFor = '';

/**
 * @param name     token name, with the leading dashes — e.g. `--series-1`.
 * @param fallback returned when the token is undefined or the document is not
 *                 available (SSR, unit tests).
 */
export function themeToken(name: string, fallback = 'transparent'): string {
    if (typeof document === 'undefined') return fallback;

    const themeKey = document.documentElement.className;
    if (themeKey !== cachedFor) {
        cache.clear();
        cachedFor = themeKey;
    }

    const hit = cache.get(name);
    if (hit !== undefined) return hit || fallback;

    const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    cache.set(name, value);
    return value || fallback;
}

/** `themeToken` for a list of tokens — handy for a chart's colour array. */
export function themeTokens(names: string[], fallback = 'transparent'): string[] {
    return names.map(n => themeToken(n, fallback));
}

/** The `--series-N` rotation, in order. Category N always gets colour N. */
export const SERIES_TOKENS = [
    '--series-1', '--series-2', '--series-3', '--series-4',
    '--series-5', '--series-6', '--series-7', '--series-8',
];
