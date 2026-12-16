import { ITourState } from './tour-types';

/** The page the question comes on. */
export const ASK_PAGE = '/dashboard/welcome';

/** The key of Explain mode : the ? key, outside whatever takes what is typed. */
export function isExplainKey(e: KeyboardEvent): boolean {
    if (e.key !== '?' || e.metaKey || e.ctrlKey || e.altKey) return false;
    const target = e.target as Element | null;
    return !target?.closest?.('input, textarea, select, [contenteditable="true"], .monaco-editor');
}

/**
 * The question comes once : to a person it is noted for, on the page it comes on, and never over the Database Migration
 * dialog. It waits there for the next load. The root user is never asked, and neither is a person who switched the tour
 * off. Small on purpose : it joins the main bundle.
 */
export function shouldAsk(state: ITourState | undefined, at: { root: boolean; url: string; migrationOpen: boolean }): boolean {
    if (!state?.ask || state.off || at.root || at.migrationOpen) return false;
    return at.url.split(/[?#]/)[0] === ASK_PAGE;
}
