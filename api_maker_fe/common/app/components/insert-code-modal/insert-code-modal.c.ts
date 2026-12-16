import { ChangeDetectionStrategy, Component, Input, OnDestroy, OnInit } from '@angular/core';
import { Subscription } from 'rxjs';
import { EComponentNames } from '../../enums/shared/fe/EComponentNames';
import { EDocsEventType, IDocsEventData } from '../../interfaces/shared/monaco-types/IEditorTypesLoadRequest';
import { GeneralCS } from '../../services/general-c.s';
import { docsUrlWithTheme } from '../../services/theme-c.s';

declare const $: any;

@Component({
    selector: 'app-insert-code-modal',
    templateUrl: './insert-code-modal.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class InsertCodeModalC implements OnInit, OnDestroy {
    loading = { form: false };
    searchText = '';
    public key = 'name';
    public selectedKeys: any[] = [];
    @Input('modalId') modalId!: string;

    frameId?: string;
    docsHostPort?: string;
    private docsFramePoller?: any;
    private subscription?: Subscription;

    @Input('frameId') set setFrameId(value: string) {
        this.frameId = value;
        this.setDocsInPage();
    }

    @Input('docsHostPort') set setDocsHostPort(value: string) {
        this.docsHostPort = value;
        this.setDocsInPage();
    }

    constructor(
        public generalCS: GeneralCS,
    ) {
    }

    async ngOnInit() {
        this.subscription = this.generalCS.messageReceived.subscribe((eventData: IDocsEventData) => {
            if (eventData.type === EDocsEventType.TEXT_COPIED && eventData.componentName === 'TestCaseFormC') {
                this.hideModal();
            }
        });
    }

    ngOnDestroy() {
        if (this.subscription) {
            this.subscription.unsubscribe();
            this.subscription = undefined;
        }
    }

    async showModal(fromComponentName: EComponentNames) {
        this.generalCS.componentName = fromComponentName;
        $(`#${this.modalId}`).modal('show');
        setTimeout(() => this.setDocsInPage(), 0);
    }

    hideModal() {
        this.generalCS.componentName = undefined as any;
        $(`#${this.modalId}`).modal('hide');
    }

    setDocsInPage() {
        if (!this.frameId || !this.docsHostPort) return;

        if (this.docsFramePoller) {
            clearInterval(this.docsFramePoller);
            this.docsFramePoller = undefined;
        }

        const setFrameSrc = () => {
            const $frame = $(`#${this.frameId}`);
            if ($frame && $frame.length) {
                const currentSrc = $frame.attr('src') || '';
                const src = docsUrlWithTheme(this.docsHostPort);
                if (!currentSrc || currentSrc !== src) {
                    $frame.attr('src', src);
                }
                if (this.docsFramePoller) {
                    clearInterval(this.docsFramePoller);
                    this.docsFramePoller = undefined;
                }
                return true;
            }
            return false;
        };

        if (setFrameSrc()) return;

        let attempts = 0;
        this.docsFramePoller = setInterval(() => {
            attempts += 1;
            if (setFrameSrc() || attempts >= 20) {
                if (this.docsFramePoller) {
                    clearInterval(this.docsFramePoller);
                    this.docsFramePoller = undefined;
                }
            }
        }, 100);
    }

    public contains(name: string, term: string): boolean {
        return name.toLowerCase().indexOf(term.toLowerCase()) >= 0;
    }

    public search(items: any[], term: string): any[] {
        return items.reduce((acc, item) => {
            if (this.contains(item.name, term)) {
                acc.push(item);
            } else if (item.items && item.items.length > 0) {
                const newItems = this.search(item.items, term);

                if (newItems.length > 0) {
                    acc.push({
                        name: item.name,
                        items: newItems,
                    });
                }
            }

            return acc;
        }, []);
    }
}
