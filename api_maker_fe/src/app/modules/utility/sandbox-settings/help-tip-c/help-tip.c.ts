import { Component, ElementRef, HostListener, Input, OnDestroy } from '@angular/core';

/**
 * A help icon : its text shows while the pointer is on it, and stays open after a click until the next click (or Escape, or a
 * click elsewhere). The text is the content of the element, so it can hold bold words and code. Its box is fixed to the window,
 * so no card clips it ; under its icon, or above it when the window has no room below.
 */
@Component({
    selector: 'app-help-tip-c',
    template: `
        <button type="button" class="ht-icon" [class.is-open]="open" [attr.aria-label]="label" [attr.aria-expanded]="open"
                (mouseenter)="hover(true)" (mouseleave)="hover(false)" (click)="toggle($event)" (focus)="hover(true)" (blur)="hover(false)">
            <i class="far fa-question-circle"></i>
        </button>
        <div class="ht-box" role="tooltip" *ngIf="open" [style.top.px]="top" [style.left.px]="left" [style.max-width.px]="boxWidth" (mouseenter)="hover(true)" (mouseleave)="hover(false)"
             (click)="$event.stopPropagation()">
            <ng-content></ng-content>
        </div>
    `,
    styles: [`
        :host { display: inline-flex; vertical-align: middle; }
        .ht-icon { display: inline-flex; align-items: center; justify-content: center; width: 18px; height: 18px; padding: 0; border: 0; border-radius: 50%;
                   background: transparent; color: var(--content-tertiary); font-size: 12px; font-weight: 400; cursor: help; transition: color .12s; }
        .ht-icon:hover, .ht-icon:focus-visible, .ht-icon.is-open { color: var(--content-link); outline: none; }
        .ht-box { position: fixed; z-index: 1100; width: max-content; max-width: 320px; padding: 8px 10px; border-radius: 8px;
                  border: 1px solid var(--border-regular); background: var(--surface-overlay);
                  box-shadow: 0 8px 24px rgba(var(--am-slate-00-rgb), .25); color: var(--content-secondary); font-size: 12px; font-weight: 400; line-height: 1.5;
                  text-align: left; white-space: normal; text-transform: none; letter-spacing: 0; cursor: auto; }
        .ht-box ::ng-deep b { color: var(--content-primary); font-weight: 600; }
    `],
})
export class HelpTipC implements OnDestroy {
    /** What the icon is about, for screen readers. */
    @Input() label = 'Help';
    /** The widest its box is, in pixels : a help of long examples takes more, so it wraps less. */
    @Input() width = 320;

    open = false;
    top = 0;
    left = 0;
    /** The widest the box is now : its width, or the window less a margin. */
    boxWidth = 320;
    /** Opened by a click : the pointer leaving does not close it. */
    private pinned = false;
    private closeTimer: any;

    /** Any scroll, of the page or of a box in it, moves the icon away from the fixed box. */
    private onScroll = () => this.open && this.close();

    constructor(private el: ElementRef<HTMLElement>) {
        document.addEventListener('scroll', this.onScroll, true);
    }

    ngOnDestroy() {
        clearTimeout(this.closeTimer);
        document.removeEventListener('scroll', this.onScroll, true);
    }

    hover(on: boolean) {
        clearTimeout(this.closeTimer);
        if (on) {
            this.show();
        } else if (!this.pinned) {
            // A moment to reach the box from the icon
            this.closeTimer = setTimeout(() => this.open = false, 150);
        }
    }

    toggle(event: MouseEvent) {
        event.stopPropagation();
        this.pinned = !this.pinned;
        this.pinned ? this.show() : this.open = false;
    }

    private show() {
        const icon = this.el.nativeElement.querySelector('.ht-icon')!.getBoundingClientRect();
        const width = Math.min(this.width, window.innerWidth - 16);
        this.boxWidth = width;
        this.top = icon.bottom + 6;
        this.left = Math.max(8, Math.min(icon.left + icon.width / 2 - width / 2, window.innerWidth - width - 8));
        this.open = true;
        // Its height is known once it is drawn.
        setTimeout(() => this.fit(icon));
    }

    /** A box which would go out of the window below is put above its icon, or as high as the window lets it. */
    private fit(icon: DOMRect) {
        const box = this.el.nativeElement.querySelector<HTMLElement>('.ht-box');
        if (!this.open || !box) return;
        const height = box.getBoundingClientRect().height;
        if (icon.bottom + 6 + height <= window.innerHeight - 8) return;
        const above = icon.top - 6 - height;
        this.top = above >= 8 ? above : Math.max(8, window.innerHeight - height - 8);
    }

    private close() {
        clearTimeout(this.closeTimer);
        this.pinned = false;
        this.open = false;
    }

    @HostListener('document:click')
    onDocumentClick() {
        if (this.open) this.close();
    }

    @HostListener('document:keydown.escape')
    onEscape() {
        if (this.open) this.close();
    }
}
