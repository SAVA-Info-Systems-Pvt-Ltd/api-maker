import { AfterViewInit, ChangeDetectorRef, Component, ElementRef, HostListener, NgZone, OnInit, ViewChild } from '@angular/core';
import { IUtilityClassTab, UtilityClassesListC } from '../../../../../../common/app/components/utility-classes-list/utility-classes-list.c';
import { UtilityClassesFormC } from '../../../../../../common/app/components/utility-classes-form/utility-classes-form.c';
import { environment } from '../../../../../environments/environment';
import { IAPIListTab } from '../../../../interfaces/shared/pages/api-list/IAPIListTab';
import { ApiS } from '../../../../services/utils/api.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import { editor } from '../../../../../types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

/** How the page is laid out, kept in this browser : the panel of the classes shown or not, and its width. */
interface IUtilityClassesLayout {
    filesOpen: boolean;
    /** The width of the panel of the classes, in pixels. */
    filesWidth: number;
}

const LAYOUT_KEY = 'am-utility-classes-layout';
const DEFAULT_LAYOUT: IUtilityClassesLayout = {
    filesOpen: true,
    filesWidth: 320,
};
const MIN_FILES_WIDTH = 240;

/**
 * The Utility Classes page, laid out as the code view of an SSR website : the classes in a tree on the left (its width
 * dragged, hidden with « or Ctrl+\ (⌘\)), the classes open in tabs above the editor.
 */
@Component({
    selector: 'app-utility-classes-layout',
    templateUrl: './utility-classes-layout.c.html',
    styleUrls: ['./utility-classes-layout.c.scss'],
})
export class UtilityClassesLayoutC implements OnInit, AfterViewInit {
    projectType: string = 'AM';
    BE_HOST_PORT: string = environment.BE_HOST_PORT;
    DOCS_HOST_PORT = environment.DOCS_HOST_PORT;
    loading = {
        form: false,
        response: false,
    };

    editorOptionsVersions: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: 'typescript',
        contextmenu: true,
    };

    @ViewChild('utilityClassesFormC') utilityClassesFormC: UtilityClassesFormC;
    @ViewChild('utilityClassesListC') utilityClassesListC: UtilityClassesListC;
    @ViewChild('code') codeElement?: ElementRef<HTMLElement>;

    panels: IUtilityClassesLayout = { ...DEFAULT_LAYOUT };
    /** The side of the panel of the classes is being dragged. */
    resizing = false;
    readonly mac = /Mac|iPhone|iPad/.test(navigator.platform);

    constructor(
        public cd: ChangeDetectorRef,
        public apiS: ApiS,
        public generalS: GeneralCS,
        private ngZone: NgZone) {
        this.readLayout();
    }

    ngOnInit(): void {
        this.generalS.setNewTitle('Utility Classes');
    }

    // The list and the form are view children : they exist from this hook on, so the classes are loaded right away.
    async ngAfterViewInit() {
        this.utilityClassesFormC.layout = this;
        this.utilityClassesFormC.heightClass = 'height-page';
        // The form hides and shows the panel too (its toggle, Ctrl+\ in the editor) : it starts as this browser left it.
        this.utilityClassesFormC.isResponseCollapsed = this.isResponseCollapsed;
        this.utilityClassesListC.utilityClassesForm = this.utilityClassesFormC;
        await this.utilityClassesListC.init();
        await this.utilityClassesFormC.init();
        this.utilityClassesFormC.cd.detectChanges();
    }

    async saveVersionCode(eventData) {
        const eventDataTemp: { tabTemp: IAPIListTab; savingHook?: boolean; } = eventData;
        await this.apiS.saveVersionCode(eventDataTemp);
    }

    // ── The panel of the classes ──────────────────────────────────────────────

    /** The form flips it (`toggleResponseTab`) : the page keeps it for the next visit. */
    get isResponseCollapsed(): boolean {
        return !this.panels.filesOpen;
    }

    set isResponseCollapsed(collapsed: boolean) {
        this.panels.filesOpen = !collapsed;
        this.writeLayout();
    }

    get shortcutFiles(): string {
        return this.mac ? '⌘\\' : 'Ctrl+\\';
    }

    toggleFiles() {
        this.utilityClassesFormC.toggleResponseTab();
        this.utilityClassesFormC.cd.detectChanges();
    }

    /** Ctrl+\ (⌘\) shows or hides the classes ; the editor has its own action for it. */
    @HostListener('window:keydown', ['$event'])
    keydown(event: KeyboardEvent) {
        if (!(event.metaKey || event.ctrlKey) || event.altKey || event.shiftKey || event.code !== 'Backslash') return;
        event.preventDefault();
        this.toggleFiles();
    }

    /** The width of the panel, as the grid of the page reads it. */
    get gridStyle(): Record<string, string> {
        const width = `${this.panels.filesWidth}px`;
        if (this.gridStyleKept?.['--uc-files-w'] !== width) this.gridStyleKept = { '--uc-files-w': width };
        return this.gridStyleKept;
    }

    private gridStyleKept: Record<string, string>;

    /** Drags the side of the panel : the pointer is followed until it is let go. */
    startResize(event: PointerEvent) {
        const box = this.codeElement?.nativeElement.getBoundingClientRect();
        if (!box) return;
        event.preventDefault();
        const handle = event.target as HTMLElement;
        handle.setPointerCapture?.(event.pointerId);
        this.resizing = true;
        const follow = (moved: PointerEvent) => this.ngZone.run(() => {
            this.panels.filesWidth = Math.round(Math.min(Math.max(moved.clientX - box.left, MIN_FILES_WIDTH), box.width * 0.6));
        });
        const stop = () => {
            handle.removeEventListener('pointermove', follow);
            handle.removeEventListener('pointerup', stop);
            handle.removeEventListener('pointercancel', stop);
            this.ngZone.run(() => {
                this.resizing = false;
                this.writeLayout();
            });
        };
        this.ngZone.runOutsideAngular(() => {
            handle.addEventListener('pointermove', follow);
            handle.addEventListener('pointerup', stop);
            handle.addEventListener('pointercancel', stop);
        });
    }

    /** The default width again (a double click on the side). */
    resetSize() {
        this.panels.filesWidth = DEFAULT_LAYOUT.filesWidth;
        this.writeLayout();
    }

    private readLayout() {
        try {
            const kept = JSON.parse(localStorage.getItem(LAYOUT_KEY) ?? '{}');
            this.panels = {
                ...DEFAULT_LAYOUT,
                ...(kept && typeof kept === 'object' ? kept : {}),
            };
        } catch {
            this.panels = { ...DEFAULT_LAYOUT };
        }
        this.panels.filesOpen = this.panels.filesOpen !== false;
        const width = Number(this.panels.filesWidth);
        this.panels.filesWidth = Number.isFinite(width) ? Math.max(Math.round(width), MIN_FILES_WIDTH) : DEFAULT_LAYOUT.filesWidth;
    }

    private writeLayout() {
        try {
            localStorage.setItem(LAYOUT_KEY, JSON.stringify(this.panels));
        } catch {
            // Storage closed : the layout stays for this page.
        }
    }

    // ── The tabs of the classes ───────────────────────────────────────────────

    /** A click shows the class of a tab ; Ctrl+click (⌘+click) opens it in a new tab of the browser. */
    async tabClick(event: MouseEvent, tab: IUtilityClassTab) {
        const list = this.utilityClassesListC;
        if (list.opensInBrowserTab(event)) {
            this.generalS.stopPropagation(event);
            list.openInBrowserTab(tab._id);
            return;
        }
        await list.openClass(tab._id);
    }

    /** A tab closed with the middle button, as in a browser. */
    async tabAuxClick(event: MouseEvent, tab: IUtilityClassTab) {
        if (event.button !== 1) return;
        await this.utilityClassesListC.closeTab(tab._id, event);
    }

    pathOf(tab: IUtilityClassTab): string {
        const row = this.utilityClassesListC?.rowsMap[tab._id];
        return row ? `${row.folderPath || ''}${row.name}` : '';
    }

    trackTab(_: number, tab: IUtilityClassTab): string {
        return tab._id;
    }
}
