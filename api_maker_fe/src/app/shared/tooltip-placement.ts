import { Tooltip } from 'primeng/tooltip';

/**
 * A bound `[pTooltip]` leaves no text in the page : it lives in the directive until the pointer comes. Explain mode reads
 * what a control does from the page, so its text is written on the control as `data-tip`, and follows it.
 *
 * Called once before the panel starts, for every tooltip of the panel.
 */
export function keepTooltipTextOnPage(): void {
    const { ngAfterViewInit, ngOnChanges } = Tooltip.prototype;

    function note(tooltip: Tooltip): void {
        const element: HTMLElement | undefined = tooltip.el?.nativeElement;
        const text = tooltip.getOption('tooltipLabel');
        if (!element?.setAttribute) return;
        if (typeof text === 'string' && text.trim()) element.setAttribute('data-tip', text);
        else element.removeAttribute('data-tip');
    }

    Tooltip.prototype.ngAfterViewInit = function(this: Tooltip) {
        ngAfterViewInit.call(this);
        note(this);
    };

    Tooltip.prototype.ngOnChanges = function(this: Tooltip, changes: Parameters<Tooltip['ngOnChanges']>[0]) {
        ngOnChanges.call(this, changes);
        if (changes.content) note(this);
    };
}

/**
 * A tooltip of PrimeNG moves to another side of its control only when it runs off the screen. A tooltip on the right of
 * a control at the right edge of the screen never runs off : the browser narrows it to the room left there, down to a
 * word a line. Here a tooltip narrower than its own width counts as off the screen too, so it moves to the next side
 * PrimeNG tries : the left one for a tooltip on the right, then above and below. A tooltip above or below a control at
 * the right edge moves the same way. When no side has room for all of it, PrimeNG places it as it does alone.
 *
 * Its own width is the one it has where PrimeNG parks it before trying each side : far to the left, with the whole page
 * for room.
 *
 * Called once before the panel starts, for every tooltip of the panel.
 */
export function keepTooltipsWhole(): void {
    const { align, preAlign, isOutOfBounds } = Tooltip.prototype;
    let whole = false; // while align looks for a side which has room for all of the tooltip
    let parkedWidth = 0;

    Tooltip.prototype.preAlign = function(this: Tooltip, position: string) {
        preAlign.call(this, position);
        if (whole) parkedWidth = this.container.getBoundingClientRect().width;
    };

    Tooltip.prototype.isOutOfBounds = function(this: Tooltip) {
        // half a pixel for rounding
        return isOutOfBounds.call(this) || (whole && this.container.getBoundingClientRect().width < parkedWidth - 0.5);
    };

    Tooltip.prototype.align = function(this: Tooltip) {
        whole = true;
        try {
            align.call(this);
            if (!this.isOutOfBounds()) return;
        } finally {
            whole = false;
        }
        // no side has room for all of it
        align.call(this);
    };
}
