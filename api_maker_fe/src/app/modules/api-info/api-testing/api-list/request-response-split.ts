// The line between the request and the response of API Testing, dragged : the share of the width each takes, kept by
// the browser. tests/api-testing/request-response-split.test.js reads this file in node.

/** Where the browser keeps the share of the request. */
export const SPLIT_KEY = 'AM_API_TESTING_SPLIT';
/** The share of the request when nothing was kept : half and half. */
export const SPLIT_DEFAULT = 50;
/** The narrowest a side gets, in pixels : its tabs and its editors stay usable. */
export const SPLIT_MIN_PX = 360;
/** The narrowest a side gets, as a share, when the page is too narrow for two of the narrowest sides. */
const SPLIT_MIN_SHARE = 20;

/** A share between its bounds : each side at least {@link SPLIT_MIN_PX} wide when the width allows it. */
export function clampShare(share: number, width: number): number {
    if (!Number.isFinite(share)) return SPLIT_DEFAULT;
    const least = width > 2 * SPLIT_MIN_PX ? (SPLIT_MIN_PX / width) * 100 : SPLIT_MIN_SHARE;
    return Math.round(Math.min(Math.max(share, least), 100 - least) * 10) / 10;
}

/** The share of the request where the pointer is, in a row which starts at `left` and is `width` wide. */
export function shareAt(clientX: number, left: number, width: number): number {
    if (!(width > 0)) return SPLIT_DEFAULT;
    return clampShare(((clientX - left) / width) * 100, width);
}

/** The share the browser kept, else half and half. */
export function keptShare(storage: { getItem(key: string): string | null } | null): number {
    try {
        const kept = Number(storage?.getItem(SPLIT_KEY));
        return kept > 0 && kept < 100 ? kept : SPLIT_DEFAULT;
    } catch (e) {
        return SPLIT_DEFAULT;
    }
}

/** What the request takes of the row (`flex`), beside the response and the line between them (6 pixels). */
export function requestFlex(share: number, responseCollapsed: boolean): string {
    return responseCollapsed ? '1 1 100%' : `0 0 calc(${share}% - 3px)`;
}
