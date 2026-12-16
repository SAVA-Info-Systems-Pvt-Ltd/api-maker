import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input, OnInit } from '@angular/core';
import { EAPICategory } from '../../enums/shared/EAPICategory';
import { IAPIListTab } from '../../interfaces/shared/pages/api-list/IAPIListTab';
import { docsUrlWithTheme } from '../../services/theme-c.s';

@Component({
    selector: 'app-docs-loading',
    templateUrl: './docs-loading.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class DocsLoadingC implements OnInit {
    tab: IAPIListTab; // selected tab from tabsList
    @Input('tab') set setTab(value) {
        if (!value) return;
        this.tab = value;
    };

    frameId: string;

    @Input('frameId') set setFrameId(value) {
        this.frameId = value;
        this.setDocsInPage();
    }

    docsHostPort: string;

    /** The button which shows the docs over the whole page : none in the panel of an IDE, which is over the page itself. */
    @Input() fullScreen: boolean = true;

    @Input('docsHostPort') set setDocsHostPort(value) {
        this.docsHostPort = value;
        this.setDocsInPage();
    }

    EAPICategory = EAPICategory;

    constructor(public cd: ChangeDetectorRef,
    ) {
    }

    ngOnInit() {

    }

    setDocsInPage() {
        setTimeout(() => {
            if (this.frameId && this.docsHostPort) $(`#${this.frameId}`).attr('src', docsUrlWithTheme(this.docsHostPort));
        }, 100);
    }

    showFrameInFullScreenModal() {
        $(`#modal_frame_${this.frameId}`).attr('src', $(`#${this.frameId}`).attr('src'));
        $(`#docs_modal_full_${this.frameId}`).modal('show');
    }
}
