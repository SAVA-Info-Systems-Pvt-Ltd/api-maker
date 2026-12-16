/**
 * Bootstrap 4 keeps the focus inside an open modal : a field which gets the focus outside of it gives the focus back to
 * the modal at once. The panels of PrimeNG live outside of every modal (a dropdown or a multi select with
 * `appendTo="body"`, its search field, the time of a calendar, a confirm box), so while a dialog was open nothing could
 * be typed into them : the search of the models of an AI provider stayed empty (4 December 2026). The drawer of the AI
 * Assistant is outside of every modal too. The focus may now go to them, and the modal still takes it back from
 * anything else.
 */
export const OVERLAYS = [
    '.p-overlay',
    '.p-component-overlay',
    '.p-dropdown-panel',
    '.p-multiselect-panel',
    '.p-autocomplete-panel',
    '.p-datepicker',
    '.p-overlaypanel',
    '.p-dialog',
    '.p-sidebar',
    '.p-toast',
    '.swal2-container',
].join(', ');

/** Whether a field which got the focus may keep it while a modal is open : it is inside a panel of PrimeNG. */
export function isOverlayField(target: EventTarget | null): boolean {
    const element = target as Element | null;
    return !!element && typeof element.closest === 'function' && !!element.closest(OVERLAYS);
}

/**
 * Puts in place the focus keeper of the modals of Bootstrap, once. Bootstrap's own keeper (`_enforceFocus` of
 * Bootstrap 4.3) gives the focus back to the modal when it goes anywhere outside of it ; this one lets the panels of
 * PrimeNG keep it. Returns whether the modals of Bootstrap were found.
 */
export function letOverlaysKeepFocus(jq: any = (globalThis as any).$): boolean {
    const modal = jq?.fn?.modal?.Constructor;
    if (!modal?.prototype || typeof modal.prototype._enforceFocus !== 'function') return false;
    if (modal.prototype._enforceFocus.overlaysKeepFocus) return true;
    const enforce: any = function (this: any) {
        jq(document)
            .off('focusin.bs.modal')
            .on('focusin.bs.modal', (event: Event) => {
                const target = event.target as any;
                if (target === document || target === this._element || jq(this._element).has(target).length) return;
                if (isOverlayField(target)) return;
                this._element.focus();
            });
    };
    enforce.overlaysKeepFocus = true;
    modal.prototype._enforceFocus = enforce;
    return true;
}
