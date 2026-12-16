import { DomHandler } from 'primeng/dom';
import { ZIndexUtils } from 'primeng/utils';

/**
 * Every tooltip of the panel is the one of the top bar : PrimeNG's tooltip, dark navy to green, below its control.
 *
 * A `title` attribute makes the browser draw a tooltip of its own instead : a plain grey box, late, in the font of the
 * system. Here the box of the browser never shows. While the pointer is on an element with a title, its title is
 * emptied (an empty title shows nothing) and the panel draws the tooltip of PrimeNG with its text : the same classes,
 * so the theme paints both alike, in the dark and in the light. The text waits in `data-title-shown` meanwhile, and the
 * title comes back when the pointer leaves : screen readers, Explain mode and the tests still find it.
 *
 * The bars of the charts drawn in SVG have their tooltip in a `<title>` inside them : the same.
 *
 * Where a `pTooltip` is on the way to the title, PrimeNG shows that one and the title shows nothing.
 *
 * Called once before the panel starts, for every title of the panel.
 */
export function drawTitlesAsTooltips(): void {
    if (typeof document === 'undefined' || typeof MutationObserver === 'undefined') return;
    if (started) return;
    started = true;

    /** The element under the pointer whose title shows, while it shows. */
    let held: ITitled | undefined;
    /** Its title as the page gave it : null when the page took it away meanwhile. */
    let given: string | null = null;
    /** The words of a `<title>` of SVG, out of it while they show. */
    let svgWords: DocumentFragment | undefined;
    /** Hidden by a click or a scroll : shown again when the pointer comes back. */
    let shut = false;
    let pointer = { x: 0, y: 0 };
    let box: HTMLDivElement | undefined;
    let arrow: HTMLDivElement | undefined;
    let label: HTMLDivElement | undefined;
    let gone: ReturnType<typeof setInterval> | undefined;

    // A title the page writes while it shows : its new words show, and the box of the browser still does not.
    const watcher = new MutationObserver(() => {
        if (!held || held.svgTitle) return;
        const now = held.element.getAttribute('title');
        given = now;
        held.text = now || '';
        if (now) {
            held.element.setAttribute('title', '');
            watcher.takeRecords();
            held.element.setAttribute(TITLE_SHOWN, now);
        } else {
            held.element.removeAttribute(TITLE_SHOWN);
        }
        if (now?.trim() && !held.quiet && !shut) draw();
        else hideBox();
    });

    function hold(found: ITitled): void {
        held = found;
        given = found.text;
        if (found.svgTitle) {
            svgWords = document.createDocumentFragment();
            while (found.svgTitle.firstChild) svgWords.appendChild(found.svgTitle.firstChild);
        } else {
            found.element.setAttribute('title', '');
            watcher.observe(found.element, { attributes: true, attributeFilter: ['title'] });
        }
        found.element.setAttribute(TITLE_SHOWN, found.text);
    }

    /** The title back where it was, as the page last gave it. */
    function release(): void {
        hideBox();
        if (!held) return;
        const { element, svgTitle } = held;
        if (svgTitle) {
            if (svgWords && !svgTitle.firstChild) svgTitle.appendChild(svgWords);
        } else {
            // A change the watcher has not seen yet : the title is the page's own already.
            const changed = watcher.takeRecords().length > 0;
            watcher.disconnect();
            if (!changed && given) element.setAttribute('title', given);
        }
        element.removeAttribute(TITLE_SHOWN);
        held = undefined;
        svgWords = undefined;
        given = null;
        shut = false;
    }

    function draw(): void {
        if (!held) return;
        if (!box) {
            box = document.createElement('div');
            box.setAttribute('role', 'tooltip');
            arrow = document.createElement('div');
            arrow.className = 'p-tooltip-arrow';
            label = document.createElement('div');
            label.className = 'p-tooltip-text';
            box.append(arrow, label);
        }
        label!.textContent = held.text;
        const shown = box.isConnected;
        box.style.display = 'inline-block';
        box.style.pointerEvents = 'none';
        if (!shown) document.body.appendChild(box);
        place(box, arrow!, held.element.getBoundingClientRect(), pointer);
        if (shown) return;
        DomHandler.fadeIn(box, 250);
        ZIndexUtils.set('tooltip', box, TOOLTIP_Z_INDEX);
        // An element taken out of the page under the pointer : no mouse event tells.
        gone = setInterval(() => {
            if (held && !held.element.isConnected) release();
        }, 250);
    }

    function hideBox(): void {
        if (gone !== undefined) clearInterval(gone);
        gone = undefined;
        if (!box?.isConnected) return;
        ZIndexUtils.clear(box);
        box.remove();
    }

    function shutBox(): void {
        if (!held) return;
        shut = true;
        hideBox();
    }

    document.addEventListener('mouseover', (event: MouseEvent) => {
        pointer = { x: event.clientX, y: event.clientY };
        const found = titledOf(event.target);
        if (found && found.element === held?.element) return;
        release();
        // An empty title : the browser shows nothing, nor do we.
        if (!found?.text.trim()) return;
        hold(found);
        // A drag (selecting text, moving a splitter) : no tooltip on the way.
        if (found.quiet || event.buttons) shut = true;
        else draw();
    }, true);
    document.addEventListener('mouseout', (event: MouseEvent) => {
        if (!event.relatedTarget) release();
    }, true);
    // As PrimeNG : a click, a scroll of what holds the element, or a wheel hides it.
    document.addEventListener('mousedown', shutBox, true);
    document.addEventListener('wheel', shutBox, { capture: true, passive: true });
    document.addEventListener('scroll', (event: Event) => {
        const scrolled = event.target;
        if (held && (scrolled === document || (scrolled instanceof Node && scrolled.contains(held.element)))) shutBox();
    }, { capture: true, passive: true });
    document.addEventListener('keydown', (event: KeyboardEvent) => {
        if (event.key === 'Escape') shutBox();
    }, true);
    window.addEventListener('resize', release);
    window.addEventListener('blur', release);
}

let started = false;

/** Where the title of the element under the pointer waits while the tooltip shows it. */
export const TITLE_SHOWN = 'data-title-shown';

/** The z-index PrimeNG starts its tooltips from (PrimeNGConfig zIndex.tooltip) : above the dialogs open. */
const TOOLTIP_Z_INDEX = 1100;

/** Room kept between a tooltip and the edges of the window. */
const EDGE = 4;

/** The least room between the tip of the arrow and the ends of the tooltip : its rounded corners. */
const ARROW_ROOM = 8;

const SVG = 'http://www.w3.org/2000/svg';

/** An element whose title shows. */
interface ITitled {
    element: Element;
    text: string;
    /** A `pTooltip` is on the way : PrimeNG shows that one. */
    quiet: boolean;
    /** The `<title>` of an SVG shape. */
    svgTitle?: Element;
}

/** The element the browser takes a tooltip from for what is under the pointer : the nearest with a title. */
export function titledOf(target: EventTarget | null): ITitled | undefined {
    let quiet = false;
    for (let node = target instanceof Element ? target : null; node; node = node.parentElement) {
        // The name of a frame for screen readers : what is inside has tooltips of its own.
        if (node.localName === 'iframe') return undefined;
        if (node.hasAttribute('data-tip')) quiet = true;
        if (node.hasAttribute('title')) return { element: node, text: node.getAttribute('title') || '', quiet };
        if (node.namespaceURI === SVG) {
            const svgTitle = Array.from(node.children).find((child) => child.localName === 'title' && child.namespaceURI === SVG);
            if (svgTitle) return { element: node, text: svgTitle.textContent || '', quiet, svgTitle };
        }
    }
    return undefined;
}

/** A box on the screen, as getBoundingClientRect gives it. */
interface IRect {
    left: number;
    top: number;
    width: number;
    height: number;
    bottom: number;
}

/**
 * The tooltip below the element, its arrow on the middle of it, as `tooltipPosition="bottom"` of the top bar : above it
 * when the room below is short. Moved sideways to stay inside the window, its arrow still on the middle of the element.
 * An element taller than the window (a long text field) : at the pointer, as the browser places its own.
 */
export function place(box: HTMLElement, arrow: HTMLElement, rect: IRect, pointer: { x: number; y: number }): void {
    box.className = 'p-tooltip p-component p-tooltip-bottom';
    box.style.left = '0px';
    box.style.top = '0px';
    const width = box.offsetWidth;
    const height = box.offsetHeight;
    const viewWidth = document.documentElement.clientWidth || window.innerWidth;
    const viewHeight = document.documentElement.clientHeight || window.innerHeight;

    let middle = rect.left + rect.width / 2;
    let top = rect.bottom;
    let side = 'bottom';
    if (top + height > viewHeight) {
        if (rect.top - height >= 0) {
            side = 'top';
            top = rect.top - height;
        } else {
            middle = pointer.x;
            top = pointer.y + 16;
            if (top + height > viewHeight) {
                side = 'top';
                top = Math.max(0, pointer.y - height - 4);
            }
        }
    }
    const left = Math.max(EDGE, Math.min(middle - width / 2, viewWidth - width - EDGE));
    box.className = `p-tooltip p-component p-tooltip-${side}`;
    box.style.left = `${left + window.scrollX}px`;
    box.style.top = `${top + window.scrollY}px`;
    arrow.style.left = `${Math.max(ARROW_ROOM, Math.min(middle - left, width - ARROW_ROOM))}px`;
}
