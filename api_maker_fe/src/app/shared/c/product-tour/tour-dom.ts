import { TOP_BAR } from './guides/top-bar';
import { ITourGuide, ITourGuideItem } from './tour-types';

/** What the tour itself draws : it marks no control of its own. */
export const TOUR_UI = '[data-tour-ui]';

/** Every kind of control a person can use. */
const CONTROLS = [
    'button',
    'a[href]',
    '[role="button"]',
    '[role="tab"]',
    'input:not([type="hidden"])',
    'select',
    'textarea',
    'p-dropdown',
    'p-inputswitch',
    'p-checkbox',
    'p-multiselect',
    '[data-tour]',
    // Icons with a tooltip are controls of the grids : most of them are neither buttons nor links.
    '[data-tip]',
].join(',');

/** The parts of a kit control which are not controls of their own. */
const INSIDE_A_KIT_CONTROL = 'p-dropdown,p-inputswitch,p-checkbox,p-multiselect';

/** The most marks on screen : past that a page is unreadable, and Next still walks what is in view. */
export const MOST_MARKS = 60;

/** A place on the screen. */
export interface ITourBox {
    top: number;
    left: number;
    width: number;
    height: number;
}

/** Where an element is on screen, or nothing when a person can not see it. */
export function boxOf(element: Element | null | undefined): ITourBox | undefined {
    if (!element) return undefined;
    const box = element.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) return undefined;
    const style = window.getComputedStyle(element);
    if (style.visibility === 'hidden' || style.display === 'none' || style.opacity === '0') return undefined;
    return {
        top: box.top,
        left: box.left,
        width: box.width,
        height: box.height,
    };
}

/** The first element of a selector a person can see : the same control can be in a hidden tab too. */
export function seenElement(selector: string): HTMLElement | undefined {
    return Array.from(document.querySelectorAll<HTMLElement>(selector)).find((element) => !!boxOf(element));
}

/** Whether a box is in the window. */
function inWindow(box: ITourBox): boolean {
    return box.top + box.height > 0 && box.left + box.width > 0 && box.top < window.innerHeight && box.left < window.innerWidth;
}

/** The dialog on top, when one is open : Explain mode explains that. */
export function openDialog(): HTMLElement | undefined {
    const dialogs = Array.from(document.querySelectorAll<HTMLElement>('.modal.show .modal-content'));
    // A dialog can hold another one which is not open (the history of git).
    return dialogs.filter((dialog) => !dialog.closest(TOUR_UI) && !!boxOf(dialog)).pop();
}

/** The text of an element, its spaces made one. */
function textOf(element: Element | null): string {
    return (element?.textContent || '').replace(/\s+/g, ' ').trim();
}

/** The label of a field : a `<label for>`, the label around it, or the label before it in a row of a form. */
function labelOf(element: HTMLElement): string {
    const id = element.getAttribute('id');
    const named = id ? document.querySelector(`label[for="${id.replace(/"/g, '\\"')}"]`) : null;
    return textOf(named || element.closest('label'));
}

/** A text without its HTML tags. */
function plain(text: string | null | undefined): string {
    return (text || '').replace(/<[^>]+>/g, '').trim();
}

/** The tooltip of a control, or of what holds it. */
function tipOf(element: HTMLElement): string {
    return plain(element.getAttribute('data-tip') || element.closest('[data-tip]')?.getAttribute('data-tip'));
}

/** The fields : their text is what a person typed or chose, not their name. */
const FIELDS = `input,select,textarea,${INSIDE_A_KIT_CONTROL}`;

/**
 * The name of a control, its tooltip left out : `data-tour-name` when the page gives one (a tile which shows its
 * description too), its label, or its text.
 */
function nameOf(element: HTMLElement): string {
    return plain(element.getAttribute('data-tour-name')
        || element.getAttribute('aria-label')
        || element.getAttribute('title')
        // the title of the element under the pointer, while its tooltip shows (title-tooltips.ts)
        || element.getAttribute('data-title-shown')
        || element.getAttribute('placeholder')
        || labelOf(element)
        || (element.matches(FIELDS) ? '' : textOf(element)));
}

/** A mark of Explain mode. */
export interface ITourMark {
    element: HTMLElement;
    title: string;
    say: string;
}

/** A control in a reading order : rows of about the same height go left to right. */
function readingOrder(a: ITourBox, b: ITourBox): number {
    return Math.abs(a.top - b.top) < 12 ? a.left - b.left : a.top - b.top;
}

/** The longest title of a mark. */
const TITLE_MOST = 48;

/** The title of a mark without a guide : the first words of what it says. */
function titleOf(words: string): string {
    return words.length > TITLE_MOST ? `${words.slice(0, TITLE_MOST - 1).trim()}…` : words;
}

/** The words of a mark without a guide : a control with a name and a tooltip is called by its name and says its tooltip. */
function sayOf(element: HTMLElement): { title: string; say: string } {
    const tip = tipOf(element);
    const name = nameOf(element);
    if (tip && name && name !== tip && name.length <= TITLE_MOST) return { title: name, say: tip };
    const words = tip || name;
    return { title: titleOf(words), say: words };
}

/** The controls on screen, in the dialog on top when there is one, the ones with no words left out. */
export function controlsOnScreen(guide?: ITourGuide): ITourMark[] {
    const root: Document | HTMLElement = openDialog() || document;
    // The top bar is on every page : its guide comes after the one of the page. A dialog holds none of it.
    const items = [...(guide?.items || []), ...TOP_BAR];
    const marks: { mark: ITourMark; box: ITourBox; guided: number }[] = [];
    const seen = new Set<HTMLElement>();
    const add = (element: HTMLElement, item?: ITourGuideItem, at = -1) => {
        const box = boxOf(element);
        if (!box || !inWindow(box) || seen.has(element) || element.closest(TOUR_UI)) return;
        const words = item ? { title: item.title, say: item.say } : sayOf(element);
        if (!words.say) return;
        seen.add(element);
        marks.push({
            mark: {
                element,
                title: words.title,
                say: words.say,
            },
            box,
            guided: at,
        });
    };
    items.forEach((item, at) => {
        const element = root.querySelector<HTMLElement>(item.at);
        if (element) add(element, item, at);
    });
    Array.from(root.querySelectorAll<HTMLElement>(CONTROLS)).forEach((element) => {
        // A part of a control the page marks as a whole (the field of a search box) : no mark of its own.
        if (element.hasAttribute('data-tour-part')) return;
        // The input inside a dropdown is the dropdown.
        const kit = element.parentElement?.closest<HTMLElement>(INSIDE_A_KIT_CONTROL);
        add(kit || element);
    });
    return marks
        .sort((a, b) => {
            if (a.guided >= 0 || b.guided >= 0) return (a.guided < 0 ? Infinity : a.guided) - (b.guided < 0 ? Infinity : b.guided);
            return readingOrder(a.box, b.box);
        })
        .slice(0, MOST_MARKS)
        .map(({ mark }) => mark);
}

/** The people who asked for less motion : the tour then shows without moving. */
export function calmMotion(): boolean {
    return !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}
