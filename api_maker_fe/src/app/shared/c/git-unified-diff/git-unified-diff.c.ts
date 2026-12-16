import { ChangeDetectorRef, Component, ElementRef, OnInit, ViewChild } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { EDiffLineType } from '../../../enums/pages/git/EDiffLineType';
import { EGitStatus } from '../../../enums/shared/git/EGitStatus';
import { IUnifiedDiffFile } from '../../../interfaces/pages/git/IUnifiedDiff';
import { IGitStatus } from '../../../interfaces/shared/git/IGitStatus';
import { DiffS } from '../../../services/utils/diff.s';

@Component({
    selector: 'app-git-unified-diff',
    templateUrl: './git-unified-diff.c.html',
    styles: [`
        /* Toolbar + diff area share the modal body height, the diff area takes whatever is left. */
        .udiff-layout {
            display: flex;
            flex-direction: column;
            height: 100%;
        }

        .udiff-toolbar {
            flex-shrink: 0;
            gap: 8px;
            padding: 6px 10px;
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .18);
        }

        .udiff-body {
            flex-grow: 1;
            min-height: 0;
        }

        /* Left file index — click to jump to the file in the diff stream. */
        .udiff-sidebar {
            width: 250px;
            flex-shrink: 0;
            overflow-y: auto;
            border-right: 1px solid rgba(var(--am-blue-66-rgb), .18);
            font-size: 11px;
        }

        .udiff-sidebar-item {
            padding: 3px 8px;
            cursor: pointer;
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .08);
        }

        .udiff-sidebar-item:hover {
            background: rgba(var(--am-blue-35-rgb), .14);
        }

        .udiff-sidebar-item.udiff-active {
            background: rgba(var(--am-blue-35-rgb), .22);
        }

        .udiff-content {
            flex-grow: 1;
            overflow-y: auto;
            padding: 8px;
            min-width: 0;
        }

        .udiff-file {
            border: 1px solid rgba(var(--am-blue-66-rgb), .18);
            border-radius: 6px;
            margin-bottom: 10px;
            overflow: hidden;
        }

        .udiff-file-header {
            position: sticky;
            top: 0;
            z-index: 2;
            gap: 8px;
            padding: 5px 8px;
            cursor: pointer;
            user-select: none;
            background: var(--am-slate-12);
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .18);
            font-size: 11px;
        }

        .udiff-file-header:hover {
            background: var(--am-slate-16);
        }

        .udiff-path {
            font-family: monospace;
            font-size: 11px;
            min-width: 0;
        }

        .udiff-file .badge {
            background: var(--am-slate-17) !important;
            color: var(--am-blue-77) !important;
            border: 1px solid rgba(var(--am-blue-66-rgb), .3) !important;
            font-weight: 600;
            font-size: 8px;
        }

        .udiff-file-body {
            overflow-x: auto;
        }

        .udiff-table {
            width: 100%;
            border-collapse: collapse;
            font-family: monospace;
            font-size: 11px;
            line-height: 17px;
        }

        .udiff-num {
            width: 1%;
            min-width: 42px;
            padding: 0 6px;
            text-align: right;
            color: var(--am-slate-51);
            background: rgba(var(--am-blue-35-rgb), .06);
            border-right: 1px solid rgba(var(--am-blue-66-rgb), .1);
            user-select: none;
            white-space: nowrap;
            vertical-align: top;
        }

        .udiff-code {
            padding: 0 8px;
            white-space: pre;
            tab-size: 4;
        }

        .udiff-hunk td {
            padding: 2px 8px;
            background: rgba(var(--am-blue-35-rgb), .16);
            color: var(--am-blue-77);
            border-top: 1px solid rgba(var(--am-blue-66-rgb), .14);
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .14);
            font-family: monospace;
            font-size: 10px;
        }

        .udiff-add .udiff-code {
            background: rgba(var(--am-green-31-rgb), .18);
            color: var(--am-green-65);
        }

        .udiff-add .udiff-num {
            background: rgba(var(--am-green-31-rgb), .12);
        }

        .udiff-del .udiff-code {
            background: rgba(var(--am-red-61-rgb), .16);
            color: var(--am-red-74);
        }

        .udiff-del .udiff-num {
            background: rgba(var(--am-red-61-rgb), .1);
        }

        .udiff-empty {
            padding: 10px;
            font-size: 11px;
        }

        /* ───────── LIGHT theme ───────── */
        :host-context(html.LIGHT) .udiff-file-header {
            background: var(--am-slate-95);
            border-bottom-color: rgba(var(--am-blue-35-rgb), .18);
        }
        :host-context(html.LIGHT) .udiff-file-header:hover { background: var(--am-slate-96); }
        :host-context(html.LIGHT) .udiff-toolbar,
        :host-context(html.LIGHT) .udiff-sidebar,
        :host-context(html.LIGHT) .udiff-file { border-color: rgba(var(--am-blue-35-rgb), .18); }
        :host-context(html.LIGHT) .udiff-sidebar-item { border-bottom-color: rgba(var(--am-blue-35-rgb), .08); }
        :host-context(html.LIGHT) .udiff-sidebar-item:hover { background: rgba(var(--am-blue-35-rgb), .08); }
        :host-context(html.LIGHT) .udiff-sidebar-item.udiff-active { background: rgba(var(--am-blue-35-rgb), .14); }
        :host-context(html.LIGHT) .udiff-file .badge {
            background: var(--am-slate-96) !important;
            color: var(--am-blue-35) !important;
            border-color: rgba(var(--am-blue-35-rgb), .3) !important;
        }
        :host-context(html.LIGHT) .udiff-num { color: var(--am-slate-59); }
        :host-context(html.LIGHT) .udiff-hunk td { color: var(--am-blue-35); }
        :host-context(html.LIGHT) .udiff-add .udiff-code {
            background: rgba(var(--am-green-31-rgb), .16);
            color: var(--am-green-28);
        }
        :host-context(html.LIGHT) .udiff-del .udiff-code {
            background: rgba(var(--am-red-61-rgb), .14);
            color: var(--am-red-24);
        }
    `],
})
export class GitUnifiedDiffC implements OnInit {
    modalId = 'idGitUnifiedDiffModal';
    loading = { form: false };

    files: IUnifiedDiffFile[] = [];
    visibleFiles: IUnifiedDiffFile[] = [];
    activeFileIndex: number;
    filterText = '';
    /** Left file index can be hidden to give the diff stream the whole modal width. */
    isSidebarVisible = true;

    summary = {
        files: 0,
        additions: 0,
        deletions: 0,
    };

    /** Diffs are computed for every file, but only the smaller ones are opened by default. */
    private readonly autoExpandLineBudget = 3000;
    private readonly autoExpandFileBudget = 30;

    EDiffLineType = EDiffLineType;

    private onCompare: (item: IGitStatus) => void;

    @ViewChild('diffContentC') diffContentC: ElementRef<HTMLDivElement>;

    constructor(public generalS: GeneralCS,
                public diffS: DiffS,
                public cd: ChangeDetectorRef) {
    }

    ngOnInit(): void {
    }

    showModal(gitStatusList: IGitStatus[], onCompare?: (item: IGitStatus) => void) {
        this.onCompare = onCompare;
        this.filterText = '';
        this.activeFileIndex = undefined;
        this.files = (gitStatusList || []).map((status, index) => (<IUnifiedDiffFile>{
            index,
            domId: `udiffFile${index}`,
            status,
            path: this.getDisplayPath(status),
            typeLabel: status.gitSyncTypeMain,
            statusLetter: this.getStatusLetter(status),
            isExpanded: false,
        }));
        this.visibleFiles = this.files;
        this.summary = {
            files: this.files.length,
            additions: 0,
            deletions: 0,
        };

        $(`#${this.modalId}`).modal('show');
        this.loading.form = true;
        // Let the modal paint first, diffing every file blocks the UI thread for a moment.
        setTimeout(() => {
            this.computeAllDiffs();
            this.loading.form = false;
            this.cd.detectChanges();
        }, 100);
    }

    hideModal() {
        $(`#${this.modalId}`).modal('hide');
    }

    private computeAllDiffs() {
        let expandedLines = 0;
        let expandedFiles = 0;
        for (const file of this.files) {
            file.diff = this.diffS.computeFileDiff(file.status.oldContent, file.status.newContent);
            this.summary.additions += file.diff.additions;
            this.summary.deletions += file.diff.deletions;

            const fitsBudget = expandedLines + file.diff.lineCount <= this.autoExpandLineBudget
                && expandedFiles < this.autoExpandFileBudget;
            file.isExpanded = !file.diff.isTooLarge && (file.diff.isEmpty || fitsBudget);
            if (file.isExpanded && !file.diff.isEmpty) {
                expandedLines += file.diff.lineCount;
                expandedFiles++;
            }
        }
        this.applyFilter();
    }

    applyFilter() {
        const filter = (this.filterText || '').toLowerCase().trim();
        this.visibleFiles = !filter
            ? this.files
            : this.files.filter(file => file.path.toLowerCase().includes(filter));
    }

    clearFilter() {
        this.filterText = '';
        this.applyFilter();
    }

    toggleSidebar() {
        this.isSidebarVisible = !this.isSidebarVisible;
    }

    toggleFile(file: IUnifiedDiffFile) {
        file.isExpanded = !file.isExpanded;
    }

    expandAll() {
        for (const file of this.visibleFiles) file.isExpanded = !file.diff?.isTooLarge;
    }

    collapseAll() {
        for (const file of this.visibleFiles) file.isExpanded = false;
    }

    scrollToFile(file: IUnifiedDiffFile) {
        this.activeFileIndex = file.index;
        file.isExpanded = file.isExpanded || !file.diff?.isTooLarge;
        setTimeout(() => {
            const element = this.diffContentC?.nativeElement?.querySelector(`#${file.domId}`);
            if (element) element.scrollIntoView({ block: 'start' });
        });
    }

    compare(event: any, file: IUnifiedDiffFile) {
        this.generalS.stopPropagation(event);
        if (this.onCompare) this.onCompare(file.status);
    }

    getStatusLetter(item: IGitStatus): string {
        switch (item.gitStatus) {
        case EGitStatus.ADDED_STAGED:
        case EGitStatus.ADDED_STAGED_WITH_UNSTAGED_CHANGES:
        case EGitStatus.NEW_UNTRACKED:
            return 'A';
        case EGitStatus.MODIFIED_STAGED:
        case EGitStatus.MODIFIED_STAGED_WITH_UNSTAGED_CHANGES:
        case EGitStatus.MODIFIED_UNSTAGED:
            return 'M';
        case EGitStatus.DELETED_STAGED:
        case EGitStatus.DELETED_UNSTAGED:
            return 'D';
        default:
            return '?';
        }
    }

    getStatusClass(file: IUnifiedDiffFile): string {
        if (file.statusLetter === 'A') return 'text-success';
        if (file.statusLetter === 'M') return 'text-warning';
        if (file.statusLetter === 'D') return 'text-danger';
        return 'text-secondary';
    }

    getDisplayPath(item: IGitStatus): string {
        return (item.filePathOriginal || item.filePath || '').replace(/^(\/repo\/)?/, '');
    }

    trackByIndex(_: number, file: IUnifiedDiffFile): number { return file.index; }
    trackByHeader(_: number, hunk: any): string { return hunk.header; }
    trackByLine(index: number): number { return index; }
}
