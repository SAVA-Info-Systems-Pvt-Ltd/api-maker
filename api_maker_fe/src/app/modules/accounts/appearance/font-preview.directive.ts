import { Directive, ElementRef, Input, OnDestroy, OnInit } from '@angular/core';
import { loadGoogleFonts } from '../../../shared/appearance/appearance-dom';
import { IFont } from '../../../shared/appearance/appearance-engine';

/** The fonts of Google Fonts asked for already, to show their names in a list : each once while the panel is open. */
const previewed = new Set<string>();
/** The fonts which came into view since the last request : asked for together, in one request. */
let waiting: IFont[] = [];
let timer: ReturnType<typeof setTimeout> | null = null;

/** Asks Google for a font of a list (its regular weight), with the others which come into view at the same moment. */
export function previewFont(font: IFont): void {
    if (!font?.google || previewed.has(font.key)) return;
    previewed.add(font.key);
    waiting.push(font);
    if (timer) return;
    timer = setTimeout(() => {
        const fonts = waiting;
        waiting = [];
        timer = null;
        loadGoogleFonts(document, fonts, 'preview');
    }, 60);
}

/**
 * `[apFontPreview]="font"` : the element shows its text in the font, so the font is asked of Google once the element
 * comes into view (a list of some hundred fonts fetches only the ones the person scrolls to). Without
 * IntersectionObserver, at once.
 */
@Directive({
    selector: '[apFontPreview]',
})
export class FontPreviewD implements OnInit, OnDestroy {
    @Input('apFontPreview') font: IFont;

    private observer: IntersectionObserver | null = null;

    constructor(private element: ElementRef<HTMLElement>) {
    }

    ngOnInit(): void {
        if (!this.font?.google || previewed.has(this.font.key)) return;
        if (typeof IntersectionObserver !== 'function') {
            previewFont(this.font);
            return;
        }
        this.observer = new IntersectionObserver((entries) => {
            if (!entries.some((one) => one.isIntersecting)) return;
            previewFont(this.font);
            this.stop();
        });
        this.observer.observe(this.element.nativeElement);
    }

    ngOnDestroy(): void {
        this.stop();
    }

    private stop(): void {
        this.observer?.disconnect();
        this.observer = null;
    }
}
