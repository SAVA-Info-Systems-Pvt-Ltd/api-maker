import { AfterViewInit, Directive, ElementRef, NgZone, OnDestroy } from '@angular/core';

const ONE_LINE_INPUTS = ['text', 'number', 'password', 'email', 'search', 'url', 'tel'];

/**
 * Keyboard manners of a dialog. Put on the `.modal` element :
 *  - once the dialog has opened, the field marked `data-dlg-focus` gets the focus ;
 *  - Enter in a one line field presses the button marked `data-dlg-default`.
 *
 * The button is really clicked : its disabled state and its double click lock keep their say.
 * A dialog nested inside this one (the git history of a header) is left alone.
 */
@Directive({
    selector: '[appDlg]',
})
export class DlgDirective implements AfterViewInit, OnDestroy {
    private readonly onKeyDown = (event: KeyboardEvent) => this.enter(event);

    constructor(
        private host: ElementRef<HTMLElement>,
        private zone: NgZone,
    ) {
    }

    ngAfterViewInit(): void {
        const el = this.host.nativeElement;
        // Bootstrap announces its modals through jQuery only. A dialog without a fade is "shown" in the same tick it was
        // asked to open, before its view has followed the new mode : the focus waits for that.
        $(el).on('shown.bs.modal.appDlg', (event) => {
            if (event.target === el) this.zone.runOutsideAngular(() => setTimeout(() => this.focus()));
        });
        // Typing must not run a change detection for every key.
        this.zone.runOutsideAngular(() => el.addEventListener('keydown', this.onKeyDown));
    }

    ngOnDestroy(): void {
        const el = this.host.nativeElement;
        $(el).off('.appDlg');
        el.removeEventListener('keydown', this.onKeyDown);
    }

    private focus(): void {
        const field = this.own<HTMLInputElement>('[data-dlg-focus]');
        if (!field || field.disabled || field.offsetParent === null) return;
        field.focus();
    }

    private enter(event: KeyboardEvent): void {
        if (event.key !== 'Enter' || event.defaultPrevented || event.isComposing) return;
        if (event.shiftKey || event.ctrlKey || event.metaKey || event.altKey) return;

        const el = this.host.nativeElement;
        const field = <HTMLInputElement>event.target;
        if (!field || field.localName !== 'input' || !ONE_LINE_INPUTS.includes(field.type)) return;
        // The input of a dropdown, a calendar or a multi select answers Enter itself.
        if (field.closest('.modal') !== el || field.closest('.p-component, [data-dlg-no-enter]')) return;

        const button = this.own<HTMLButtonElement>('[data-dlg-default]');
        if (!button || button.disabled) return;

        event.preventDefault();
        button.click();
    }

    /** First match which belongs to this dialog, not to one nested in it. */
    private own<T extends HTMLElement>(selector: string): T {
        const el = this.host.nativeElement;
        const all = Array.from(el.querySelectorAll<T>(selector));
        return all.find(item => item.closest('.modal') === el);
    }
}
