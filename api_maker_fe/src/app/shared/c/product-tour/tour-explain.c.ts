import { NgFor, NgIf } from '@angular/common';
import { AfterViewInit, ChangeDetectorRef, Component, ElementRef, HostListener, NgZone, OnDestroy, ViewChild } from '@angular/core';
import { boxOf, controlsOnScreen, ITourMark } from './tour-dom';
import { TourEngineS } from './tour-engine.s';
import { docsUrl, lengthOf, videoUrl } from './tour-logic';
import { ITourStep } from './tour-types';
import { ITourVideo } from './tour-videos';

/** A mark on the screen : where its number is drawn. */
interface ITourPlaced extends ITourMark {
    top: number;
    left: number;
}

/** Room around the control on screen. */
const RING_ROOM = 4;
/** The time a dialog of the page takes to open or close before the marks are read again. */
const SETTLE_MS = 350;

/**
 * Explain this page : a number on every control on screen, in the open dialog when there is one. Next and Back walk them,
 * and a click on a number goes there. The words come from the page guide when it has one, else from the tooltip, label
 * or text of the control. The marks take no click but their own, so the page stays the page.
 */
@Component({
    selector: 'app-tour-explain',
    standalone: true,
    imports: [NgIf, NgFor],
    templateUrl: './tour-explain.c.html',
    styleUrls: ['./tour-explain.c.scss'],
})
export class TourExplainC implements AfterViewInit, OnDestroy {
    marks: ITourPlaced[] = [];
    at = 0;
    docsUrl = docsUrl;
    videoUrl = videoUrl;
    lengthOf = lengthOf;
    /** What the bar of the guide says. */
    about = '';

    @ViewChild('ring') ring?: ElementRef<HTMLElement>;

    private frame = 0;
    private settle?: ReturnType<typeof setTimeout>;
    private ran = false;

    constructor(public engine: TourEngineS, private cd: ChangeDetectorRef, private zone: NgZone) {
    }

    ngAfterViewInit(): void {
        this.zone.runOutsideAngular(() => {
            window.addEventListener('scroll', this.onMove, true);
            window.addEventListener('resize', this.onMove);
            document.addEventListener('click', this.onPageClick, true);
        });
        // A frame later : what just closed for this (the tour dialog) is gone.
        setTimeout(() => this.read());
    }

    ngOnDestroy(): void {
        cancelAnimationFrame(this.frame);
        clearTimeout(this.settle);
        window.removeEventListener('scroll', this.onMove, true);
        window.removeEventListener('resize', this.onMove);
        document.removeEventListener('click', this.onPageClick, true);
    }

    get mark(): ITourPlaced | undefined {
        return this.marks[this.at];
    }

    /** The first step about this page : where to learn more. */
    get step(): ITourStep | undefined {
        return this.engine.pageSteps[0];
    }

    get video(): ITourVideo | undefined {
        const slug = this.step?.videos?.[0];
        return slug ? this.engine.videoOf(slug) : undefined;
    }

    get docs(): string | undefined {
        return this.step?.docs?.[0];
    }

    /** Reads the controls on screen again. */
    private read(): void {
        const guide = this.engine.guide;
        this.about = guide?.about || '';
        this.marks = controlsOnScreen(guide).map((mark) => {
            const box = boxOf(mark.element);
            return {
                ...mark,
                top: Math.max(box?.top ?? 0, 0),
                left: Math.max(box?.left ?? 0, 0),
            };
        });
        if (this.at >= this.marks.length) this.at = 0;
        this.placeRing();
        this.cd.markForCheck();
        if (!this.ran && this.marks.length) {
            this.ran = true;
            this.engine.explained().then();
        }
    }

    private placeRing(): void {
        const ring = this.ring?.nativeElement;
        const box = boxOf(this.mark?.element);
        if (!ring) return;
        ring.hidden = !box;
        if (!box) return;
        ring.style.transform = `translate(${box.left - RING_ROOM}px, ${box.top - RING_ROOM}px)`;
        ring.style.width = `${box.width + RING_ROOM * 2}px`;
        ring.style.height = `${box.height + RING_ROOM * 2}px`;
    }

    go(at: number): void {
        this.at = at;
        this.placeRing();
    }

    next(): void {
        if (this.marks.length) this.go((this.at + 1) % this.marks.length);
    }

    back(): void {
        if (this.marks.length) this.go((this.at - 1 + this.marks.length) % this.marks.length);
    }

    stop(): void {
        this.engine.explain(false);
    }

    private onMove = (): void => {
        cancelAnimationFrame(this.frame);
        this.frame = requestAnimationFrame(() => this.zone.run(() => this.read()));
    };

    /** A click on the page can open or close a dialog : the marks follow. */
    private onPageClick = (e: MouseEvent): void => {
        if (e.target instanceof Element && e.target.closest('[data-tour-ui]')) return;
        clearTimeout(this.settle);
        this.settle = setTimeout(() => this.zone.run(() => this.read()), SETTLE_MS);
    };

    @HostListener('document:keydown', ['$event'])
    onKey(e: KeyboardEvent): void {
        const target = e.target instanceof HTMLElement ? e.target : null;
        if (target?.closest('input, textarea, select, [contenteditable="true"]')) return;
        if (e.key === 'ArrowRight') this.next();
        else if (e.key === 'ArrowLeft') this.back();
        else if (e.key === 'Escape') this.stop();
    }

    trackByIndex(at: number): number {
        return at;
    }
}
