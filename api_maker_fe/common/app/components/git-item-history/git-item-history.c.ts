import { ChangeDetectorRef, Component, ElementRef, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { MonacoEditorC } from '../monaco-editor/monaco-editor.c';
import { GeneralCS } from '../../services/general-c.s';
import { ConfirmationService } from 'primeng/api';
import { NotificationCS } from '../../services/notification-c.s';
import { cmAction, cmName, cmStrong, confirmMessage } from '../../utils/confirm-message';
import { EGitHistoryCompareBase, EGitHistoryView } from '../../../../src/app/enums/pages/git/EGitHistory';
import { EMonacoLanguage } from '../../../../src/app/enums/shared/EMonacoLanguage';
import { IGitItemHistoryConfig, IGitItemHistoryItem } from '../../../../src/app/interfaces/pages/git/IGitItemHistory';
import { IGitFileHistory, IGitFileHistoryFile } from '../../../../src/app/interfaces/shared/git/IGitFileHistory';
import { DiffS } from '../../../../src/app/services/utils/diff.s';
import { GitS } from '../../../../src/app/services/utils/git.s';

import { editor } from '../../../../src/types/monaco/monaco';
import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

declare let moment: any;

/** More than one history dialog can sit on a screen, so each one gets its own modal id. */
let modalCounter = 0;

/**
 * What the dialog takes from the place its icon sits in, and keeps on <body> (see "moveToBody") : the letters of that
 * header (bold in the header of a form) and their colour. Its line height is kept too, apart : it is a factor.
 */
const TAKEN_FROM_ITS_PLACE = ['color', 'cursor', 'font-family', 'font-size', 'font-style', 'font-weight', 'letter-spacing',
    'text-align', 'text-transform', 'white-space', 'word-spacing'];

/**
 * History of one item in git: the version which is live in the database on top, then every commit of the branch which
 * touched the folder of the item, newest first. The selected version is read in a monaco diff editor, and any of them
 * can be written back into the database in one click.
 *
 * Nothing here knows what a schema is. The caller passes an "IGitItemHistoryConfig" (which kind of item & which row),
 * and the backend answers with the files, the language & the paths, so the same dialog serves every kind of item.
 *
 * A version carries both of the files which an item is stored as, so switching the file, the diff base or the version
 * never goes back to the server. Only "Load more", "Refresh" & a revert do.
 */
@Component({
    selector: 'app-git-item-history',
    templateUrl: './git-item-history.c.html',
    styles: [`
        /* The dialog is rendered inside whatever opened it (a header icon, a toolbar), so it pins its own text size
           instead of inheriting one. 0.875rem is the base size of the app. */
        .gih-dialog, .gih-dialog .modal-content { font-size: 0.875rem; }

        /* The dialog takes the whole screen, the diff editor is the whole point of it. */
        .gih-dialog {
            width: 100%;
            max-width: 100%;
            height: 100%;
            margin: 0;
        }

        .gih-dialog .modal-content {
            height: 100%;
            border: 0;
            border-radius: 0;
            /* "bootstrap-overrides.scss" caps every modal at "calc(100vh - 68px)", this one wants the whole screen. */
            max-height: calc(100vh - 0px) !important;
        }

        /* Only the body of the dialog grows, so the editor gets every pixel the two bars do not need. */
        .gih-dialog .modal-header,
        .gih-dialog .modal-footer { flex-shrink: 0; }

        /* "bootstrap-overrides.scss" sizes the action glyphs of a modal header at 1.15rem, which next to the sole
           other icon here — the X of the round close button, at 0.95rem — read as oversized. Match that X. */
        .gih-dialog .modal-header .gih-refresh i { font-size: 0.95rem; }

        .gih-layout {
            display: flex;
            flex-direction: column;
            flex: 1 1 auto;
            min-height: 0;
        }

        .gih-body {
            display: flex;
            flex-grow: 1;
            min-height: 0;
        }

        /* ───────── Left: the versions ───────── */

        .gih-list {
            width: 300px;
            flex-shrink: 0;
            display: flex;
            flex-direction: column;
            min-height: 0;
            border-right: 1px solid rgba(var(--am-blue-66-rgb), .18);
        }

        .gih-list-head {
            flex-shrink: 0;
            padding: 6px 8px;
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .18);
        }

        .gih-list-body {
            flex-grow: 1;
            overflow-y: auto;
        }

        .gih-item {
            position: relative;
            padding: 6px 8px 6px 26px;
            cursor: pointer;
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .08);
            font-size: 11px;
        }

        .gih-item:hover {
            background: rgba(var(--am-blue-35-rgb), .14);
        }

        .gih-item.gih-selected {
            background: rgba(var(--am-blue-35-rgb), .24);
        }

        /* The timeline runs through the dots, so a version reads as a point in time instead of a plain row. */
        .gih-item:before {
            content: '';
            position: absolute;
            left: 12px;
            top: 0;
            bottom: 0;
            width: 1px;
            background: rgba(var(--am-blue-66-rgb), .28);
        }

        .gih-item:first-child:before { top: 12px; }

        .gih-item:last-child:before { bottom: calc(100% - 12px); }

        .gih-dot {
            position: absolute;
            left: 8px;
            top: 9px;
            width: 9px;
            height: 9px;
            border-radius: 50%;
            background: var(--am-slate-13c);
            border: 2px solid var(--am-blue-66);
        }

        .gih-dot.gih-dot-db {
            border-color: var(--am-green-40);
            background: var(--am-green-40);
        }

        .gih-dot.gih-dot-deleted { border-color: var(--am-red-63); }

        /* One line only, the whole message is in the tooltip. */
        .gih-item-title {
            font-weight: 600;
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
        }

        .gih-item-meta {
            font-size: 10px;
            opacity: .85;
        }

        .gih-oid {
            font-family: monospace;
            font-size: 10px;
        }

        /* The row actions stay out of the way until the version is hovered or read. */
        .gih-item-actions {
            flex-shrink: 0;
            opacity: 0;
            transition: opacity .15s ease;
        }

        .gih-item:hover .gih-item-actions,
        .gih-item.gih-selected .gih-item-actions { opacity: 1; }

        .gih-badge {
            display: inline-block;
            padding: 0 5px;
            border-radius: 8px;
            background: var(--am-slate-18b);
            color: var(--am-blue-76);
            border: 1px solid rgba(var(--am-blue-66-rgb), .30);
            font-weight: 600;
            font-size: 8px;
            line-height: 14px;
            vertical-align: middle;
        }

        .gih-badge.gih-badge-warning {
            background: rgba(var(--am-amber-58-rgb), .16);
            color: var(--am-amber-58);
            border-color: rgba(var(--am-amber-58-rgb), .40);
        }

        .gih-badge.gih-badge-danger {
            background: rgba(var(--am-red-63-rgb), .16);
            color: var(--am-red-80);
            border-color: rgba(var(--am-red-63-rgb), .40);
        }

        /* ───────── Right: the selected version ───────── */

        .gih-detail {
            flex-grow: 1;
            display: flex;
            flex-direction: column;
            min-width: 0;
            min-height: 0;
        }

        /* One tab per file of the item. An item can be stored as a handful of them (code, docs, hooks), so the bar
           scrolls sideways instead of wrapping and eating the height of the editor. */
        .gih-files {
            flex-shrink: 0;
            display: flex;
            gap: 2px;
            padding: 4px 8px 0 8px;
            overflow-x: auto;
            white-space: nowrap;
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .18);
        }

        .gih-file {
            flex-shrink: 0;
            padding: 3px 10px;
            cursor: pointer;
            font-size: 11px;
            border: 1px solid transparent;
            border-bottom: 0;
            border-radius: 4px 4px 0 0;
            opacity: .75;
        }

        .gih-file:hover { opacity: 1; background: rgba(var(--am-blue-35-rgb), .14); }

        /* The close of a tab stays quiet until the tab is hovered or is the one being read. */
        .gih-file-close {
            opacity: 0;
            font-size: 9px;
            transition: opacity .15s ease;
        }

        .gih-file:hover .gih-file-close,
        .gih-file.gih-file-active .gih-file-close { opacity: .55; }

        .gih-file-close:hover { opacity: 1 !important; color: var(--am-red-63); }

        .gih-file.gih-file-active {
            opacity: 1;
            font-weight: 600;
            background: rgba(var(--am-blue-35-rgb), .24);
            border-color: rgba(var(--am-blue-66-rgb), .30);
        }

        .gih-toolbar {
            flex-shrink: 0;
            display: flex;
            align-items: center;
            flex-wrap: wrap;
            gap: 8px;
            padding: 6px 10px;
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .18);
        }

        .gih-commit-bar {
            flex-shrink: 0;
            padding: 6px 10px;
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .18);
            font-size: 11px;
        }

        .gih-commit-message {
            font-family: monospace;
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
        }

        /* The monaco editor sizes itself to this box, which takes whatever the toolbars left over. */
        .gih-editor {
            flex-grow: 1;
            min-height: 0;
            position: relative;
        }

        .gih-empty {
            padding: 12px;
            font-size: 11px;
        }

        /* ───────── LIGHT theme ───────── */
        :host-context(html.LIGHT) .gih-list,
        :host-context(html.LIGHT) .gih-list-head,
        :host-context(html.LIGHT) .gih-files,
        :host-context(html.LIGHT) .gih-toolbar,
        :host-context(html.LIGHT) .gih-commit-bar { border-color: rgba(var(--am-blue-35-rgb), .18); }
        :host-context(html.LIGHT) .gih-file:hover { background: rgba(var(--am-blue-35-rgb), .08); }
        :host-context(html.LIGHT) .gih-file.gih-file-active {
            background: rgba(var(--am-blue-35-rgb), .16);
            border-color: rgba(var(--am-blue-35-rgb), .30);
        }
        :host-context(html.LIGHT) .gih-item { border-bottom-color: rgba(var(--am-blue-35-rgb), .08); }
        :host-context(html.LIGHT) .gih-item:hover { background: rgba(var(--am-blue-35-rgb), .08); }
        :host-context(html.LIGHT) .gih-item.gih-selected { background: rgba(var(--am-blue-35-rgb), .16); }
        :host-context(html.LIGHT) .gih-item:before { background: rgba(var(--am-blue-35-rgb), .24); }
        :host-context(html.LIGHT) .gih-dot { background: var(--am-slate-100); border-color: var(--am-blue-35); }
        :host-context(html.LIGHT) .gih-dot.gih-dot-db { background: var(--am-green-40); border-color: var(--am-green-40); }
        :host-context(html.LIGHT) .gih-dot.gih-dot-deleted { border-color: var(--am-red-49); }
        :host-context(html.LIGHT) .gih-badge {
            background: var(--am-slate-96);
            color: var(--am-blue-35);
            border-color: rgba(var(--am-blue-35-rgb), .30);
        }
    `],
})
export class GitItemHistoryC implements OnInit, OnDestroy {
    modalId = `idGitItemHistoryModal${++modalCounter}`;
    loading = { form: false };

    EGitHistoryView = EGitHistoryView;
    EGitHistoryCompareBase = EGitHistoryCompareBase;

    config: IGitItemHistoryConfig;
    history: IGitFileHistory;

    items: IGitItemHistoryItem[] = [];
    visibleItems: IGitItemHistoryItem[] = [];
    selected: IGitItemHistoryItem;
    /** Version the selected one is diffed against when the base is PINNED. */
    pinned: IGitItemHistoryItem;

    /** "IGitFileHistoryFile.path" of the file which is on screen. */
    filePath: string;
    /**
     * Files the user closed. Only for as long as the dialog stays open: an item is stored as the same handful of files
     * every time, so a tab closed once should not stay gone the next time the dialog is opened on it.
     */
    closedFiles: string[] = [];
    view: EGitHistoryView = EGitHistoryView.DIFF;
    compareBase: EGitHistoryCompareBase = EGitHistoryCompareBase.PREVIOUS;

    filterText = '';
    /** How many commits of the branch the backend clones, raised by "Load more". */
    depth: number;
    /** false inlines both sides into one single editor, which reads better on a narrow window. */
    isSideBySide = true;

    // The editor iframe is expensive, so it is created with the first open & then reused.
    isEditorLoaded = false;
    isEditorReady = false;
    editorOptions: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        contextmenu: true,
        language: EMonacoLanguage.typescript,
    };

    @ViewChild('editorC') editorC: MonacoEditorC;

    /** Where the dialog is written : next to the icon which opens it. It is shown on <body>. */
    private home: HTMLElement;

    constructor(public generalS: GeneralCS,
                public gitS: GitS,
                public diffS: DiffS,
                private ns: NotificationCS,
                private confirmationService: ConfirmationService,
                private cd: ChangeDetectorRef,
                private host: ElementRef<HTMLElement>) {
    }

    ngOnInit(): void {
    }

    ngOnDestroy(): void {
        // The screen can go while the dialog is open (a navigation) : the backdrop Bootstrap put on <body> goes
        // with it, and so does the dialog, which is on <body> too since it was first opened.
        $(`#${this.modalId}`).modal('hide');
        this.host.nativeElement.remove();
    }

    // <editor-fold desc="Open / load">

    /**
     * Bootstrap puts the backdrop of a modal on <body> and leaves the modal where it is written. This one is written
     * next to the icon which opens it, wherever a screen placed that icon. Inside a bar which has a z-index of its own
     * (the sticky bar of Sandbox Settings), the z-index of the modal counts inside that bar only : the backdrop of
     * the body then lies over the whole dialog, which shows dimmed and takes no click. On <body> the dialog is above
     * its backdrop whatever opened it.
     *
     * The whole component moves, not only the modal : the rules of the LIGHT theme find the dialog through its host.
     * It moves once and stays there : an iframe which changes its place in the page is loaded again, and the editor
     * of the dialog is one.
     */
    private moveToBody() {
        const el = this.host.nativeElement;
        if (!this.home) this.home = el.parentElement;
        this.lookAsAtHome(el);
        if (el.parentNode !== document.body) document.body.appendChild(el);

        // Over the dialogs it was opened from. With their z-index it is : it comes later in the page. A form which
        // sets a higher one (the form of a secret does, to lie over the form of an instance) would cover it, and so
        // would an editor which takes the whole window (its IDE, its zoom).
        const modal = document.getElementById(this.modalId);
        modal.style.zIndex = '';
        const covering = Array.from(document.querySelectorAll('.monaco-editor-shell--ide, .monaco-editor-shell--zoomed'));
        const highest = Math.max(0, ...[...this.openers(), ...covering].map(opener => Number(getComputedStyle(opener).zIndex) || 0));
        if (highest > Number(getComputedStyle(modal).zIndex)) modal.style.zIndex = String(highest + 1);
    }

    /** The dialogs this one was opened from : the form its icon sits in, and whatever that form is written inside. */
    private openers(): Element[] {
        const found: Element[] = [];
        for (let opener = this.home?.closest('.modal'); opener; opener = opener.parentElement?.closest('.modal')) {
            found.push(opener);
        }
        return found;
    }

    /**
     * The dialog has few letters of its own : it is read in those of the place its icon sits in. On <body> it would
     * take the letters of the page instead, with taller lines and no bold in the header of a form. Read again every
     * time it opens : the theme of the panel can have changed since.
     */
    private lookAsAtHome(el: HTMLElement) {
        if (!this.home?.isConnected) return;
        const there = getComputedStyle(this.home);
        const look = TAKEN_FROM_ITS_PLACE.map(name => [name, there.getPropertyValue(name)]);
        // A line height is inherited as it was written : the "1" of the history icon stays 1 for the small letters
        // of the dialog too. getComputedStyle tells it in pixels, which every size of letter would then share.
        const written = (<any>this.home).computedStyleMap?.().get('line-height');
        const factor = parseFloat(there.lineHeight) / parseFloat(there.fontSize);
        look.push(['line-height', written ? String(written) : (factor ? String(factor) : there.lineHeight)]);
        for (const [name, value] of look) el.style.setProperty(name, value);
    }

    async showModal(config: IGitItemHistoryConfig) {
        this.config = config;
        this.history = undefined;
        this.items = [];
        this.visibleItems = [];
        this.selected = undefined;
        this.pinned = undefined;
        this.filterText = '';
        this.depth = undefined; // let the backend pick its default for the first call.
        this.filePath = undefined;
        this.closedFiles = [];
        this.view = EGitHistoryView.DIFF;
        this.compareBase = EGitHistoryCompareBase.PREVIOUS;
        this.isEditorLoaded = true;

        // Before the view makes the editor : it is then made where it stays.
        this.moveToBody();
        $(`#${this.modalId}`).modal('show');
        await this.load();
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    /**
     * The close button of the dialog. As long as the dialog was written inside the form its icon sits in, Bootstrap
     * handed this click to that form too (it listens for "dismiss" clicks of everything inside it), and the form
     * closed with the history. It still does now that the dialog is on <body> : a form left open would go on showing
     * what its item was before a revert.
     */
    closeByButton() {
        this.hideModal();
        for (const opener of this.openers()) $(opener).modal('hide');
    }

    async refresh() {
        await this.load();
    }

    /** Digs further back into the branch. The backend caps it, so "isHistoryComplete" ends up true sooner or later. */
    async loadMore() {
        this.depth = (this.history?.depth || 50) * 4;
        await this.load();
    }

    private async load() {
        if (!this.config?.itemId && !this.config?.guid && !this.config?.loadHistory) {
            this.ns.showInfo('Please save the item first, the history is available only for a saved item.');
            return;
        }

        this.loading.form = true;
        // The version read before a refresh, else (the first time) the one the caller asked for.
        const previousOid = this.selected ? this.selected.version?.oid : this.config?.preferredOid;
        try {
            const history = this.config.loadHistory
                ? await this.config.loadHistory(this.depth)
                : await this.gitS.getGitItemHistory(this.config.gitSyncType, this.config.itemId, this.config.guid, this.depth, this.config.hookId);
            this.applyHistory(history, previousOid);
        } catch (e) {
            this.ns.showErrorFromResponse(e?.error || e, 'The history could not be read.');
        }
        this.loading.form = false;
        this.cd.detectChanges();
    }

    private applyHistory(history: IGitFileHistory, keepOid?: string) {
        this.history = history;

        // Stay on the file the user was reading when it is still one of the files of the item, otherwise fall back to
        // the one the caller asked for, then to the code of the item ("<name>.ts", what most kinds are really about),
        // then to anything which is not the row, and finally to the row yaml, which every kind has.
        const files = this.visibleFiles;
        if (!files.some(o => o.path === this.filePath)) {
            const preferred = this.config?.preferredFile && files.find(o => o.path.endsWith(this.config.preferredFile));
            const code = history?.name && files.find(o => o.path === `${history.name}.ts`);
            this.filePath = (preferred || code || files.find(o => !o.isRow) || files[0])?.path;
        }

        this.buildItems();

        // Keep the user on the version they were reading before "Load more" / "Refresh" / a revert.
        const sameItem = keepOid && this.items.find(o => o.version?.oid === keepOid);
        this.select(sameItem || this.items[0]);
    }

    /** The database version is the first row, so the list, the diff & the actions treat it like any other version. */
    private buildItems() {
        const items: IGitItemHistoryItem[] = [{
            index: 0,
            isDatabase: true,
            title: 'Current version',
            subTitle: 'Live in the database',
            contents: this.history.currentContents || {},
        }];

        for (const version of this.history.versions || []) {
            items.push({
                index: items.length,
                isDatabase: false,
                version,
                title: this.getFirstLineOfMessage(version.message),
                fullMessage: (version.message || '').trim(),
                subTitle: version.authorName || version.authorEmail || '',
                shortOid: version.shortOid,
                date: version.timestamp ? new Date(version.timestamp * 1000) : undefined,
                isDeleted: version.isDeleted,
                isMerge: (version.parents || []).length > 1,
                isContentOmitted: version.isContentOmitted,
                contents: version.contents || {},
            });
        }

        this.items = items;
        this.applyFilter();
        this.computeListStats();
    }

    /**
     * Only the summary line of a commit is listed, the rest of the message is left to the tooltip. The three dots say
     * that there is more to read, the ones which are simply too wide for the list get theirs from the css instead.
     */
    private getFirstLineOfMessage(message: string): string {
        const messageTemp = (message || '').trim();
        if (!messageTemp) return '(no commit message)';

        const firstLine = messageTemp.split(/\r\n|\r|\n/)[0].trim();
        return firstLine === messageTemp ? firstLine : `${firstLine} ...`;
    }

    /**
     * "+x -y" of every row against the row below it, which is what makes the list readable at a glance. The monaco diff
     * editor only ever shows the selected version, so the counts of the whole list are computed here.
     */
    private computeListStats() {
        for (const item of this.items) {
            const previous = this.items[item.index + 1];
            const stat = this.diffS.computeFileDiff(this.getContent(previous), this.getContent(item), 0);
            item.stats = {
                additions: stat.additions,
                deletions: stat.deletions,
            };
        }
    }

    // </editor-fold>

    // <editor-fold desc="Selection & filter">

    select(item: IGitItemHistoryItem) {
        if (!item) return;
        this.selected = item;
        this.renderInEditor();
    }

    /** Pins a version as the base of the diff, so any two versions can be compared, not only the neighbouring ones. */
    pin(event: any, item: IGitItemHistoryItem) {
        this.generalS.stopPropagation(event);
        this.pinned = this.pinned === item ? undefined : item;
        this.compareBase = this.pinned ? EGitHistoryCompareBase.PINNED : EGitHistoryCompareBase.PREVIOUS;
        this.view = EGitHistoryView.DIFF;
        this.renderInEditor();
    }

    applyFilter() {
        const filter = (this.filterText || '').toLowerCase().trim();
        this.visibleItems = !filter
            ? this.items
            : this.items.filter(item => `${item.title} ${item.subTitle} ${item.shortOid || ''}`.toLowerCase().includes(filter));
    }

    clearFilter() {
        this.filterText = '';
        this.applyFilter();
    }

    setView(view: EGitHistoryView) {
        this.view = view;
        this.renderInEditor();
    }

    /** Monaco renders the two sides either next to each other or inlined in one editor, so this only re-renders it. */
    toggleDiffLayout() {
        this.isSideBySide = !this.isSideBySide;
        this.view = EGitHistoryView.DIFF;
        this.renderInEditor();
    }

    setCompareBase(compareBase: EGitHistoryCompareBase) {
        if (compareBase === EGitHistoryCompareBase.PINNED && !this.pinned) return;
        this.compareBase = compareBase;
        this.view = EGitHistoryView.DIFF;
        this.renderInEditor();
    }

    // </editor-fold>

    // <editor-fold desc="Monaco">

    getContent(item: IGitItemHistoryItem): string {
        if (!item || !this.filePath) return '';
        return item.contents?.[this.filePath] || '';
    }

    /** The version the selected one is read against. */
    get baseItem(): IGitItemHistoryItem {
        if (!this.selected) return undefined;
        if (this.compareBase === EGitHistoryCompareBase.DATABASE) return this.items[0];
        if (this.compareBase === EGitHistoryCompareBase.PINNED) return this.pinned;
        return this.items[this.selected.index + 1]; // the version right below it, which is the older one.
    }

    getLabel(item: IGitItemHistoryItem): string {
        if (!item) return 'nothing';
        return item.isDatabase ? 'Database' : item.shortOid;
    }

    private getLanguage(): string {
        return this.selectedFile?.monacoLanguage || EMonacoLanguage.plaintext;
    }

    get selectedFile(): IGitFileHistoryFile {
        return (this.history?.files || []).find(o => o.path === this.filePath);
    }

    /** A file which is not in this version at all (added later, or removed by it) reads as empty rather than missing. */
    isFileInVersion(item: IGitItemHistoryItem): boolean {
        return !!item && !!this.filePath && item.contents?.[this.filePath] !== undefined;
    }

    setFilePath(filePath: string) {
        this.filePath = filePath;
        this.computeListStats();
        this.renderInEditor();
    }

    get visibleFiles(): IGitFileHistoryFile[] {
        return (this.history?.files || []).filter(o => !this.closedFiles.includes(o.path));
    }

    /** Closes a tab for this run of the dialog. The last one is kept, an empty editor would say nothing. */
    closeFile(event: any, file: IGitFileHistoryFile) {
        this.generalS.stopPropagation(event);
        const visible = this.visibleFiles;
        if (visible.length <= 1) return;

        this.closedFiles.push(file.path);
        if (this.filePath !== file.path) return;

        // Move to the neighbour the closed tab was sitting next to, so the reading position barely changes.
        const index = visible.findIndex(o => o.path === file.path);
        const next = visible[index + 1] || visible[index - 1];
        this.setFilePath(next?.path);
    }

    /**
     * The first EDITOR_READY is the iframe coming up. The later ones are answers to the reset which
     * "renderInEditor" does itself, and those already carry their content, so they are ignored here.
     */
    editorGenerated() {
        if (this.isEditorReady) return;
        this.isEditorReady = true;
        this.renderInEditor();
    }

    /**
     * "initDiffEditor" & "createEditor" both replace whatever the iframe is showing, so the two views simply render
     * over each other instead of being kept alive side by side.
     */
    private renderInEditor() {
        if (!this.isEditorReady || !this.editorC || !this.selected) return;
        const language = this.getLanguage();

        if (this.view === EGitHistoryView.DIFF) {
            this.editorC.initDiffEditor(this.getContent(this.baseItem), this.getContent(this.selected), language, false, true, this.isSideBySide);
        } else {
            // The language travels to the iframe inside the options of the reset, so it is set before the reset.
            this.editorC.editorOptions = {
                readOnly: true,
                contextmenu: true,
                language,
            };
            this.editorC.createEditor(this.getContent(this.selected));
        }
    }

    // </editor-fold>

    // <editor-fold desc="Actions">

    async copyContent() {
        const copied = await this.generalS.copyToClipboard(this.getContent(this.selected));
        if (copied) this.ns.showSuccess('Copied to the clipboard.');
        else this.ns.showError('Could not copy to the clipboard.');
    }

    get isRestoreAvailable(): boolean {
        return !!this.config?.onRestore
            && !!this.selected
            && !this.selected.isDatabase
            && !this.selected.isDeleted
            && !this.selected.isContentOmitted
            && this.isFileInVersion(this.selected);
    }

    /**
     * Puts the code of the version into the editor of the caller without touching the database, so the user can read
     * it (and keep editing it) before deciding to save.
     */
    restoreIntoEditor() {
        if (!this.isRestoreAvailable) return;
        this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'info',
                question: `${cmAction('Load')} the version ${cmName(this.selected.shortOid)} into the editor?`,
                details: ['Nothing is saved : you can still review it, and close without updating.'],
            }),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: () => {
                this.config.onRestore(this.getContent(this.selected), this.filePath);
                this.hideModal();
                this.ns.showSuccess(`Version ${this.selected.shortOid} is loaded into the editor.`);
            },
        });
    }

    isRevertAvailable(item: IGitItemHistoryItem): boolean {
        return !!item && !item.isDatabase && !item.isDeleted && !!this.history?.isGitConfigured;
    }

    /**
     * Writes the whole version back into the database. Everything the item is stored as in that commit is restored,
     * not only the file which is on screen, which is why it asks first.
     */
    revertToVersion(event: any, item: IGitItemHistoryItem) {
        this.generalS.stopPropagation(event);
        if (!this.isRevertAvailable(item)) return;

        this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'warning',
                question: `${cmAction('Revert')} to the version ${cmName(item.shortOid)} of ${cmStrong(moment(item.date).format('lll'))}?`,
                details: ['It replaces the current version in the database. Nothing is committed to git, so you can still review it and push it afterwards.'],
            }),
            header: 'Revert to this version',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                this.loading.form = true;
                try {
                    const history = this.config.revertToVersion
                        ? await this.config.revertToVersion(item.version.oid, this.depth)
                        : await this.gitS.revertGitItemToVersion(this.config.gitSyncType, this.config.itemId, this.config.guid, item.version.oid, this.depth, this.config.hookId);
                    // The database version changed, so the dialog is rebuilt from what the revert answered with.
                    this.applyHistory(history, item.version.oid);
                    this.ns.showSuccess(`Reverted to the version ${item.shortOid}.`);
                    if (this.config.onReverted) await this.config.onReverted(history);
                } catch (e) {
                    this.ns.showErrorFromResponse(e?.error || e, 'The revert failed.');
                }
                this.loading.form = false;
                this.cd.detectChanges();
            },
        });
    }

    // </editor-fold>

    // <editor-fold desc="Template helpers">

    getRelativeTime(date: Date): string {
        if (!date) return '';
        return moment(date).fromNow();
    }

    trackByIndex(index: number, item: IGitItemHistoryItem): number { return item.index; }

    // </editor-fold>
}
