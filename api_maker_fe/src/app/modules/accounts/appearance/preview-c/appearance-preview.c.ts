import { ChangeDetectionStrategy, Component, Input } from '@angular/core';

/**
 * A small picture of the panel in one theme, whatever theme the page shows : its top bar, a panel with its header, rows,
 * buttons and a line of text. It is drawn with the steps of the palette, so it shows the palette, the flat colours, the
 * font and the size of the text the person sees now (they are on the whole page).
 */
@Component({
    selector: 'app-appearance-preview',
    templateUrl: './appearance-preview.c.html',
    styleUrls: ['./appearance-preview.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class AppearancePreviewC {
    /** The theme it shows. */
    @Input() scheme: 'dark' | 'light' = 'dark';
    /** The logo of its top bar. */
    @Input() logo = '';

    get dark(): boolean {
        return this.scheme === 'dark';
    }
}
