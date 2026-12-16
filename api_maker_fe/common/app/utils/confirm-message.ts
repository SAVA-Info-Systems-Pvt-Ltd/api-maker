/**
 * The one format of every confirmation dialog, in the admin panel and in the store.
 *
 * The p-confirmDialog of the app shell (app.c.html) shows `message` as HTML, next to the badge of its icon :
 *
 *     ( ! )  Delete the scanning period [Nightly scan]?     <- the question : verb first, ends with "?"
 *            Its recorded queries are deleted with it.      <- details : what else happens (optional)
 *            This action cannot be undone.                  <- warning : in the colour of the tone (optional)
 *
 * The tone says what the action costs. It colours the verb, the warning and the badge (primeng-theme-overrides.scss,
 * dark and light) :
 *   danger  : data is deleted or running work is cut (delete, flush, revert, restart everything)
 *   warning : something that matters changes, and can be changed back (deactivate, run a script, commit, reset)
 *   info    : nothing is lost (clone, load, generate, check again)
 *
 * The parts are escaped here : a name typed by a user never becomes markup.
 */

export type TConfirmTone = 'danger' | 'warning' | 'info';

export interface IConfirmMessage {
    tone: TConfirmTone;
    /** The yes/no question, as HTML : build it from cmAction, cmName, cmStrong and cmText. */
    question: string;
    /** Lines under the question, as HTML. Empty ones are skipped. */
    details?: string[];
    /** The last line, in the colour of the tone, as HTML. */
    warning?: string;
}

export const CM_NO_UNDO = 'This action cannot be undone.';

/** A text made safe for the HTML of a message. */
export function cmText(text: unknown): string {
    return String(text ?? '')
        .replace(/&/g, '&amp;')
        .replace(/</g, '&lt;')
        .replace(/>/g, '&gt;')
        .replace(/"/g, '&quot;')
        .replace(/'/g, '&#39;');
}

/** The verb of the question, in the colour of the tone. */
export function cmAction(text: string): string {
    return `<span class="cm-action">${cmText(text)}</span>`;
}

/** A verb-first label written elsewhere ("Activate the hook X") : its first word is the action. */
export function cmLabel(label: string): string {
    const [verb, ...rest] = (label || '').trim().split(/\s+/);
    return rest.length ? `${cmAction(verb)} ${cmText(rest.join(' '))}` : cmAction(verb);
}

/** A name the user knows the item by (a row of a grid, a key, a branch, a script) : shown as a chip. */
export function cmName(text: unknown): string {
    return `<span class="cm-name">${cmText(text)}</span>`;
}

/** A word which matters inside a sentence : a count, a place, a scope. */
export function cmStrong(text: unknown): string {
    return `<b>${cmText(text)}</b>`;
}

/** "1 index definition", "3 index definitions". */
export function cmCount(count: number, singular: string, plural: string): string {
    return `${count} ${count === 1 ? singular : plural}`;
}

/** What the question is about : "the scanning period [Nightly scan]" with a name, "this scanning period" without one. */
export function cmTarget(what: string, name?: unknown): string {
    const named = name !== undefined && name !== null && String(name).trim() !== '';
    return named ? `the ${cmText(what)} ${cmName(name)}` : `this ${cmStrong(what)}`;
}

export function confirmMessage(message: IConfirmMessage): string {
    return `<div class="cm cm--${message.tone}">`
        + `<p class="cm-question">${cmTypography(message.question)}</p>`
        + (message.details || []).filter(o => !!o).map(o => `<p class="cm-detail">${cmTypography(o)}</p>`).join('')
        + (message.warning ? `<p class="cm-warning">${cmTypography(message.warning)}</p>` : '')
        + '</div>';
}

/** No line starts with the punctuation that ends a chip ("[name]?"), or with the colon of " : ". */
function cmTypography(html: string): string {
    return html
        .replace(/(<span class="cm-name">[^<]*<\/span>)([?.,:;!)]+)/g, '<span class="cm-glue">$1$2</span>')
        .replace(/ :/g, '&nbsp;:');
}

/** Deleting one item : "Delete the scanning period [Nightly scan]?", or "Delete this scanning period?" without a name. */
export function confirmDelete(what: string, name?: unknown, details?: string[]): string {
    return confirmMessage({
        tone: 'danger',
        question: `${cmAction('Delete')} ${cmTarget(what, name)}?`,
        details,
        warning: CM_NO_UNDO,
    });
}

/** Deleting the rows selected in a grid : "Delete the 3 selected custom APIs?". */
export function confirmDeleteSelected(count: number, what: string, whatPlural: string, details?: string[]): string {
    const items = count === 1 ? `selected ${what}` : `${count} selected ${whatPlural}`;
    return confirmMessage({
        tone: 'danger',
        question: `${cmAction('Delete')} the ${cmStrong(items)}?`,
        details,
        warning: CM_NO_UNDO,
    });
}
