import { TInstalledBy } from '../../../interfaces/shared/IBackendSettings';

/**
 * When the panel suggests API Maker Launchpad : the rules of the Launchpad tour. Small on purpose : it joins the main
 * bundle. The tour itself (launchpad-hint.c.ts) loads on first use.
 */

/** Where the answer of each person is kept, in this browser. */
export const HINT_STORE = 'am-launchpad-hint';

/** The tour comes again a week after it showed, unless the person said "Don't show again". */
export const AGAIN_AFTER_MS = 7 * 24 * 60 * 60 * 1000;

/** The pages the tour comes on by itself : the dashboards. */
export const HINT_PAGES = ['/dashboard/welcome', '/dashboard/root'];

/** The download page of Launchpad on the website. */
export const LAUNCHPAD_DOWNLOAD_URL = 'https://apimaker.dev/download';

/** What a person said, in this browser. */
export interface IHintChoice {
    /** The tour does not come by itself before this time (ms). */
    again?: number;
    /** "Don't show again", or Launchpad was downloaded : the tour never comes by itself. */
    off?: boolean;
}

/** How the person left the tour. */
export type THintAnswer = 'later' | 'off' | 'download';

/**
 * Whether the panel suggests Launchpad for a server installed this way. API Maker Cloud (it runs the server for its
 * customer), Launchpad itself, the sources and an older server : no.
 */
export function suggestsLaunchpad(by?: TInstalledBy | null): boolean {
    return by === 'script' || by === 'docker' || by === 'npm' || by === 'manual';
}

/** Whether the person may see the tour : the root user and administrators. They install and run the servers. */
export function hintIsFor(at: { root: boolean; admin: boolean }): boolean {
    return at.root || at.admin;
}

/**
 * Whether the tour comes by itself now : on a dashboard, once a week at most, never after "Don't show again", and
 * never while something else has the screen (the question of the product tour, a dialog).
 */
export function shouldShowHint(
    by: TInstalledBy | null | undefined,
    choice: IHintChoice | undefined,
    at: { url: string; now: number; busy: boolean },
): boolean {
    if (!suggestsLaunchpad(by) || choice?.off || at.busy) return false;
    if (choice?.again && at.now < choice.again) return false;
    return HINT_PAGES.includes(at.url.split(/[?#]/)[0]);
}

/** What is kept once the tour showed by itself : it does not come again for a week, whatever happens next. */
export function choiceWhenShown(choice: IHintChoice | undefined, now: number): IHintChoice {
    return {
        ...choice,
        again: now + AGAIN_AFTER_MS,
    };
}

/** What is kept after an answer. */
export function choiceAfter(choice: IHintChoice | undefined, answer: THintAnswer, now: number): IHintChoice {
    if (answer === 'later') {
        return {
            ...choice,
            again: now + AGAIN_AFTER_MS,
        };
    }
    return {
        ...choice,
        off: true,
    };
}

/** The key of a person in the store : the id of an administrator, `root` for the root user. */
export function personKey(user: { _id?: string; userType?: string } | null | undefined): string {
    return user?._id || (user?.userType === 'ROOT' ? 'root' : '');
}

/** The answers kept in this browser. A store that can not be read is empty. */
export function readChoices(storage: Pick<Storage, 'getItem'>): Record<string, IHintChoice> {
    try {
        const kept = JSON.parse(storage.getItem(HINT_STORE) || '{}');
        return kept && typeof kept === 'object' && !Array.isArray(kept) ? kept : {};
    } catch (e) {
        return {};
    }
}

/** Keeps the answer of a person. A full or closed store keeps nothing : the tour may come again, nothing breaks. */
export function writeChoice(storage: Pick<Storage, 'getItem' | 'setItem'>, person: string, choice: IHintChoice): void {
    if (!person) return;
    try {
        storage.setItem(HINT_STORE, JSON.stringify({
            ...readChoices(storage),
            [person]: choice,
        }));
    } catch (e) {
        // nothing to do
    }
}
