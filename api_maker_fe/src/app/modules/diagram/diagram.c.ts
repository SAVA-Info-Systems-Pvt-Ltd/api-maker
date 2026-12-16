import { ChangeDetectionStrategy, ChangeDetectorRef, Component, ElementRef, NgZone, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { AuthCS } from '../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../common/app/services/notification-c.s';
import { IKTreeBaseItem } from '../../interfaces/shared/plugins/k/IKTreeBaseItem';
import { InstanceS } from '../../services/models/instance.s';
import { ThemeCS } from '../../../../common/app/services/theme-c.s';

@Component({
    selector: 'app-diagram',
    templateUrl: './diagram.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class DiagramComponent implements OnInit, OnDestroy {
    loading = false;
    selectedTreeItems: IKTreeBaseItem[] = [];
    selectedSchemaIdArr: string[] = [];
    allSchemasTree: IKTreeBaseItem[] = [];
    showLeftPanel = true;
    isFullscreen = false;

    @ViewChild('diagramIframe') diagramIframeRef!: ElementRef<HTMLIFrameElement>;

    private iframeReady = false;
    private pendingSchemas: any[] | null = null;

    private messageListener = (event: MessageEvent) => {
        if (event.data?.type === 'DIAGRAM_READY') {
            this.iframeReady = true;
            this.sendThemeToIframe();
            if (this.pendingSchemas !== null) {
                this.sendSchemasToIframe(this.pendingSchemas);
                this.pendingSchemas = null;
            }
        }
        if (event.data?.type === 'DIAGRAM_FULLSCREEN') {
            this.zone.run(() => {
                this.isFullscreen = event.data.value;
                this.cd.detectChanges();
                const iframe = this.diagramIframeRef?.nativeElement;
                iframe?.contentWindow?.postMessage({
                    type: 'DIAGRAM_FULLSCREEN_ACK',
                    value: this.isFullscreen,
                }, '*');
            });
        }
    };

    constructor(
        private ns: NotificationCS,
        private instanceS: InstanceS,
        public authCS: AuthCS<any>,
        private generalS: GeneralCS,
        public cd: ChangeDetectorRef,
        public zone: NgZone,
        private themeCS: ThemeCS,
    ) {
    }

    async ngOnInit() {
        window.addEventListener('message', this.messageListener);
        this.themeCS.theme.subscribe(() => this.sendThemeToIframe());
        await this.loadSchemas();
        this.generalS.setNewTitle('Diagram');
    }

    private sendThemeToIframe() {
        if (!this.iframeReady) return;
        this.diagramIframeRef?.nativeElement?.contentWindow?.postMessage(
            {
                type: 'SET_THEME',
                payload: { theme: this.themeCS.theme.value },
            }, '*');
    }

    ngOnDestroy() {
        window.removeEventListener('message', this.messageListener);
    }

    async loadSchemas() {
        const schemaTreeResp = await this.instanceS.getAllSchemasTree({});
        this.allSchemasTree = <any>schemaTreeResp.data;
        for (const item of this.allSchemasTree) this.generalS.convertKTreeItemToPrimeNGTreeItem(item);
        this.cd.detectChanges();
    }

    async loadDiagram(schemaIdArr: string[] | null) {
        this.zone.runOutsideAngular(() => {
            this.loadDiagram_internal(schemaIdArr).then();
        });
    }

    expandAll() {
        this.allSchemasTree = this.generalS.setTreeExpansion(this.allSchemasTree, true);
        this.cd.detectChanges();
    }

    collapseAll() {
        this.allSchemasTree = this.generalS.setTreeExpansion(this.allSchemasTree, false);
        this.cd.detectChanges();
    }

    async loadDiagram_internal(schemaIdArr: string[] | null) {
        if (!schemaIdArr?.length) {
            if (this.iframeReady) this.sendSchemasToIframe([]);
            return;
        }

        this.loading = true;
        this.cd.detectChanges();
        try {
            const resp = await this.instanceS.getDiagramSchemas<any[]>(schemaIdArr);
            const schemas = (resp as any).data ?? [];
            if (this.iframeReady) {
                this.sendSchemasToIframe(schemas);
            } else {
                this.pendingSchemas = schemas;
            }
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load diagram.');
        }
        this.loading = false;
        this.cd.detectChanges();
    }

    private sendSchemasToIframe(schemas: any[]) {
        const iframe = this.diagramIframeRef?.nativeElement;
        if (iframe?.contentWindow) {
            iframe.contentWindow.postMessage({
                type: 'LOAD_DIAGRAM_DATA',
                schemas,
            }, '*');
        }
    }

    fitDiagram() {
        setTimeout(() => {
            const iframe = this.diagramIframeRef?.nativeElement;
            iframe?.contentWindow?.postMessage({ type: 'DIAGRAM_FIT' }, '*');
        }, 1000);
    }

    async selectedKeysChange() {
        setTimeout(() => {
            const idArr: string[] = [];
            for (const item of this.selectedTreeItems) idArr.push(item.data._id);
            this.selectedSchemaIdArr = idArr;
        }, 10);
    }
}
