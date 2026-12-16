import { NgFor, NgIf } from '@angular/common';
import { Component, ElementRef, HostListener } from '@angular/core';
import { ILaunchpadHintView, LaunchpadHintS } from '../../../services/utils/launchpad-hint.s';
import { LAUNCHPAD_DOWNLOAD_URL, THintAnswer } from './launchpad-hint-rule';
import { IHintSlide, lengthOfVideo, slidesFor } from './launchpad-hint-slides';

/**
 * The tour of API Maker Launchpad : a few slides on what Launchpad does, then how to get it. For a server that
 * Launchpad does not run. Drawn without Bootstrap's script, as the dialogs of the product tour.
 */
@Component({
    selector: 'app-launchpad-hint',
    standalone: true,
    imports: [NgIf, NgFor],
    templateUrl: './launchpad-hint.c.html',
    styleUrls: ['./launchpad-hint.c.scss'],
})
export class LaunchpadHintC implements ILaunchpadHintView {
    readonly downloadUrl = LAUNCHPAD_DOWNLOAD_URL;
    readonly lengthOf = lengthOfVideo;
    visible = false;
    index = 0;
    slides: IHintSlide[] = [];
    /** The slide moved forward (true) or back : the way its content slides in. */
    forward = true;

    constructor(public hint: LaunchpadHintS, private host: ElementRef<HTMLElement>) {
    }

    get slide(): IHintSlide {
        return this.slides[this.index];
    }

    get last(): boolean {
        return this.index === this.slides.length - 1;
    }

    show(): void {
        this.slides = slidesFor(this.hint.installedBy);
        this.index = 0;
        this.forward = true;
        this.visible = true;
        // The first button takes the focus : the keys work at once.
        setTimeout(() => this.host.nativeElement.querySelector<HTMLElement>('[data-test="lp-hint-next"]')?.focus());
    }

    go(index: number): void {
        if (index < 0 || index >= this.slides.length || index === this.index) return;
        this.forward = index > this.index;
        this.index = index;
    }

    next(): void {
        this.go(this.index + 1);
    }

    back(): void {
        this.go(this.index - 1);
    }

    close(answer: THintAnswer): void {
        this.hint.answer(answer);
        this.visible = false;
    }

    /** The download page opens in a new tab : the tour is done. */
    downloaded(): void {
        this.close('download');
    }

    videoUrl(slug: string): string {
        return `https://apimaker.dev/videos/${slug}`;
    }

    trackByIndex(index: number): number {
        return index;
    }

    @HostListener('document:keydown', ['$event'])
    onKey(e: KeyboardEvent): void {
        if (!this.visible) return;
        if (e.key === 'Escape') {
            e.stopPropagation();
            this.close('later');
        } else if (e.key === 'ArrowRight') {
            this.next();
        } else if (e.key === 'ArrowLeft') {
            this.back();
        }
    }
}
