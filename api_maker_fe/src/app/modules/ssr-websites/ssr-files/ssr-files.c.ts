import { Component, ElementRef, EventEmitter, HostListener, Input, NgZone, OnChanges, OnDestroy, Output, SimpleChanges, ViewChild } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { ISsrCompressTarget } from '../ssr-compress/ssr-compress.c';
import { ISsrPageTemplate, ISsrWebsiteDetails } from '../services/ssr.i';
import { SsrS } from '../services/ssr.s';
import { formatBytes, imagesBelow, isImagePath } from '../services/ssr-images';
import {
    ancestorsOf,
    buildTree,
    componentNameOf,
    copyPathFor,
    dropTarget,
    filterTree,
    importPathOf,
    isInside,
    ISsrTreeNode,
    joinPath,
    movedPath,
    nameOf,
    parentOf,
    pathProblem,
    templateIdFor,
    visibleRows,
} from '../services/ssr-tree';

/** A name being typed in the tree : a new file, a new folder, or the new name of a node. */
interface IEditing {
    kind: 'file' | 'folder' | 'rename';
    /** The folder the new node goes into (`''` : the root). */
    parent: string;
    node?: ISsrTreeNode;
    value: string;
}

/** The menu of a node (or of the root, without a node), where the pointer was. */
interface IMenu {
    node: ISsrTreeNode | null;
    x: number;
    y: number;
    /** Moved inside the window : shown from then on. */
    placed?: boolean;
}

const IMAGES = ['png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'ico'];

/** An image above this size is tagged in the tree with its size : a page which shows it waits for it. */
const HEAVY_IMAGE = 300 * 1024;

/** The icon of a file, by its extension. */
function iconOfFile(path: string): string {
    const extension = path.slice(path.lastIndexOf('.') + 1).toLowerCase();
    if (extension === 'tsx' || extension === 'jsx') return 'fab fa-react';
    if (extension === 'ts' || extension === 'js' || extension === 'mjs') return 'fab fa-js-square';
    if (extension === 'json') return 'fas fa-file-code';
    if (extension === 'css' || extension === 'scss') return 'fab fa-css3-alt';
    if (extension === 'md') return 'fab fa-markdown';
    if (IMAGES.includes(extension) || extension === 'svg') return 'fas fa-image';
    if (['woff', 'woff2', 'ttf', 'otf'].includes(extension)) return 'fas fa-font';
    return 'fas fa-file';
}

/**
 * The files of a website, as a tree with the lines of the docs : open a file (a double click), make a file or a folder where you are,
 * rename in place, drag a file or a folder into another folder (or files of the disk, to upload them there), copy,
 * download, and the paths code imports a file with. The menu of a node is on its right click and on its `…`.
 *
 * Keys, when the tree has the focus : ↑ ↓ move, → ← open and close a folder, Enter opens, F2 renames, Delete removes.
 */
@Component({
    selector: 'app-ssr-files',
    templateUrl: './ssr-files.c.html',
    styleUrls: ['../ssr-websites.scss', './ssr-files.c.scss'],
})
export class SsrFilesC implements OnChanges, OnDestroy {
    @Input() website!: ISsrWebsiteDetails;
    /** The path of the file in the editor. */
    @Input() current?: string;
    @Input() templates: ISsrPageTemplate[] = [];
    /** The paths of the pages and the files of `public/`, by the address they answer (for "Preview"). */
    @Input() routeOf: (path: string) => string | null = () => null;

    /** A file to open in the editor. */
    @Output() open = new EventEmitter<string>();
    /** Files were made, written, moved or removed : the website is read again. */
    @Output() changed = new EventEmitter<void>();
    /** A file or a folder went to another path : the open files follow it. */
    @Output() moved = new EventEmitter<{ from: string; to: string }>();
    /** A file or a folder was removed : its open files close. */
    @Output() removed = new EventEmitter<string>();
    /** The address of a page, for the preview. */
    @Output() preview = new EventEmitter<string>();
    /** The panel asks to be hidden (its button, or Ctrl+\). */
    @Output() hide = new EventEmitter<void>();
    /** The images of a folder, or one image, to make smaller. */
    @Output() compress = new EventEmitter<ISsrCompressTarget>();
    /** The history git has of a file, a folder, or the whole website (`''`). */
    @Output() history = new EventEmitter<string>();

    @ViewChild('upload') uploadInput?: ElementRef<HTMLInputElement>;
    @ViewChild('tree') treeElement?: ElementRef<HTMLElement>;
    @ViewChild('menuBox') menuElement?: ElementRef<HTMLElement>;
    @ViewChild('head') set headElement(head: ElementRef<HTMLElement> | undefined) {
        this.headObserver?.disconnect();
        if (!head) return;
        this.headObserver = new ResizeObserver(() => this.ngZone.run(() => this.fit(head.nativeElement)));
        this.headObserver.observe(head.nativeElement);
    }

    /** The actions of the header in ⋮ for want of room : new folder (1), then new file too (2). */
    folded = 0;
    /** The widths of the actions which fold (by their `data-fold`), measured while they show. */
    private foldWidths: number[] = [];
    private headObserver?: ResizeObserver;

    tree: ISsrTreeNode[] = [];
    collapsed = new Set<string>();
    search = '';
    /** The node the keys act on. */
    selected: string | null = null;
    editing: IEditing | null = null;
    menu: IMenu | null = null;
    /** The dialog of a new file from a template. */
    newFile: { template: ISsrPageTemplate | null; path: string } | null = null;

    /** What is dragged in the tree : a path of the website. */
    dragging: string | null = null;
    /** The folder under the pointer which takes what is dropped (`''` : the root). */
    dropFolder: string | null = null;
    private openTimer: any;
    private uploadFolder = 'public';
    /** The folders made here which no file is in yet, kept in this browser : git keeps no empty folder. */
    private emptyFolders = new Set<string>();
    busy = false;

    readonly mac = /Mac|iPhone|iPad/.test(navigator.platform);

    constructor(private ssrS: SsrS, private notificationCS: NotificationCS, private confirmationService: ConfirmationService, private ngZone: NgZone) {
    }

    ngOnChanges(changes: SimpleChanges) {
        if (changes.website && this.website) {
            if (changes.website.previousValue?._id !== this.website._id) this.readEmptyFolders();
            this.build();
        }
        // The folders of the file in the editor open, so the tree shows it.
        if (changes.current && this.current) {
            for (const folder of ancestorsOf(this.current)) this.collapsed.delete(folder);
            this.selected = this.current;
        }
    }

    ngOnDestroy() {
        clearTimeout(this.openTimer);
        this.headObserver?.disconnect();
    }

    // ── The header ────────────────────────────────────────────────────────────

    /** Folds into ⋮ the actions the header has no room for, instead of letting them wrap below it. */
    private fit(head: HTMLElement) {
        // A hidden panel has no width : what it would fold is not known.
        if (!head.clientWidth) return;
        const px = (value: string) => parseFloat(value) || 0;
        const style = getComputedStyle(head);
        let free = head.clientWidth - px(style.paddingLeft) - px(style.paddingRight);
        for (const child of Array.from(head.children) as HTMLElement[]) {
            const margins = getComputedStyle(child);
            const width = child.offsetWidth + px(margins.marginLeft) + px(margins.marginRight);
            if (child.dataset.fold !== undefined) this.foldWidths[+child.dataset.fold] = width;
            else free -= width;
        }
        // The spaces between the title and the count.
        free -= 8;
        let folded = this.foldWidths.length;
        for (let at = this.foldWidths.length - 1; at >= 0 && free >= this.foldWidths[at]; at--) {
            free -= this.foldWidths[at];
            folded = at;
        }
        this.folded = folded;
    }

    // ── The tree ──────────────────────────────────────────────────────────────

    private build() {
        const paths = new Set((this.website?.files ?? []).map((file) => file.path));
        // An empty folder a file went into is no longer kept apart.
        let changed = false;
        for (const folder of [...this.emptyFolders]) {
            if ([...paths].some((path) => path.startsWith(folder + '/'))) {
                this.emptyFolders.delete(folder);
                changed = true;
            }
        }
        if (changed) this.writeEmptyFolders();
        this.tree = buildTree(this.website?.files ?? [], this.emptyFolders);
    }

    /** The tree as the search shows it : made again when the tree or the search changes, the same lists otherwise. */
    get shown(): ISsrTreeNode[] {
        if (this.shownFor.tree !== this.tree || this.shownFor.search !== this.search) {
            this.shownFor = { tree: this.tree, search: this.search, nodes: filterTree(this.tree, this.search) };
        }
        return this.shownFor.nodes;
    }

    private shownFor: { tree: ISsrTreeNode[]; search: string; nodes: ISsrTreeNode[] } = { tree: [], search: '', nodes: [] };

    isOpen(node: ISsrTreeNode): boolean {
        return node.folder && (!!this.search.trim() || !this.collapsed.has(node.path));
    }

    /** The node is the file in the editor, or a folder it is in : the lines up to it take the accent. */
    onPath(node: ISsrTreeNode): boolean {
        return !!this.current && isInside(this.current, node.path);
    }

    toggle(node: ISsrTreeNode) {
        if (this.collapsed.has(node.path)) this.collapsed.delete(node.path);
        else this.collapsed.add(node.path);
    }

    iconOf(node: ISsrTreeNode): string {
        if (node.folder) return this.isOpen(node) ? 'fas fa-folder-open' : 'fas fa-folder';
        return iconOfFile(node.path);
    }

    count(): number {
        return this.website?.files.length ?? 0;
    }

    expandAll() {
        this.collapsed.clear();
    }

    collapseAll() {
        const walk = (nodes: ISsrTreeNode[]) => nodes.forEach((node) => {
            if (node.folder) {
                this.collapsed.add(node.path);
                walk(node.children);
            }
        });
        walk(this.tree);
    }

    /** Shows the file of the editor : its folders open, and its row in view. */
    reveal() {
        if (!this.current) return;
        this.search = '';
        for (const folder of ancestorsOf(this.current)) this.collapsed.delete(folder);
        this.selected = this.current;
        setTimeout(() => this.rowElement(this.current!)?.scrollIntoView({ block: 'nearest' }));
    }

    /** A click chooses a node, and opens or closes a folder : a file opens in the editor on a double click only. */
    click(node: ISsrTreeNode) {
        this.selected = node.path;
        if (node.folder) this.toggle(node);
    }

    dblclick(node: ISsrTreeNode) {
        if (!node.folder) this.open.emit(node.path);
    }

    trackNode(_: number, node: ISsrTreeNode): string {
        return node.path;
    }

    private rowElement(path: string): HTMLElement | null {
        return this.treeElement?.nativeElement.querySelector(`[data-path="${CSS.escape(path)}"]`) ?? null;
    }

    /** The node the keys act on : a new file or folder of the header goes next to it. */
    get selectedNode(): ISsrTreeNode | null {
        return this.selected === null ? null : this.find(this.selected);
    }

    private find(path: string, nodes = this.tree): ISsrTreeNode | null {
        for (const node of nodes) {
            if (node.path === path) return node;
            if (node.folder && path.startsWith(node.path + '/')) return this.find(path, node.children);
        }
        return null;
    }

    private taken(path: string): boolean {
        return (this.website?.files ?? []).some((file) => isInside(file.path, path)) || [...this.emptyFolders].some((folder) => isInside(folder, path));
    }

    // ── Keys ──────────────────────────────────────────────────────────────────

    keydown(event: KeyboardEvent) {
        if (this.editing) return;
        const rows = visibleRows(this.shown, (node) => this.isOpen(node));
        const at = rows.findIndex((row) => row.path === this.selected);
        const node = at >= 0 ? rows[at] : null;
        const go = (index: number) => {
            const next = rows[Math.max(0, Math.min(rows.length - 1, index))];
            if (!next) return;
            this.selected = next.path;
            this.rowElement(next.path)?.scrollIntoView({ block: 'nearest' });
        };
        switch (event.key) {
            case 'ArrowDown': go(at + 1); break;
            case 'ArrowUp': go(at < 0 ? 0 : at - 1); break;
            case 'ArrowRight':
                if (node?.folder && !this.isOpen(node)) this.toggle(node);
                else if (node?.folder) go(at + 1);
                break;
            case 'ArrowLeft':
                if (node?.folder && this.isOpen(node)) this.toggle(node);
                else if (node) go(rows.findIndex((row) => row.path === parentOf(node.path)));
                break;
            case 'Enter': if (node?.folder) this.click(node); else if (node) this.dblclick(node); break;
            case 'F2': if (node) this.startRename(node); break;
            case 'Delete': if (node) this.remove(node); break;
            case 'Backspace': if (node && (event.metaKey || event.ctrlKey)) this.remove(node); else return; break;
            default: return;
        }
        event.preventDefault();
    }

    // ── The menu ──────────────────────────────────────────────────────────────

    /** The menu of a node (or of the root), where the right click was. */
    openMenu(event: MouseEvent, node: ISsrTreeNode | null) {
        event.preventDefault();
        this.showMenu(event, event.clientX, event.clientY, node);
    }

    /** The menu of a node from its `…` button : below the button. */
    openMenuAt(event: MouseEvent, node: ISsrTreeNode) {
        const button = (event.currentTarget as HTMLElement).getBoundingClientRect();
        this.showMenu(event, button.left, button.bottom + 2, node);
    }

    private showMenu(event: Event, x: number, y: number, node: ISsrTreeNode | null) {
        // The click which opens the menu does not reach the document, which closes it.
        event.stopPropagation();
        if (node) this.selected = node.path;
        this.menu = { node, x, y };
        // The menu stays inside the window : moved once it is drawn and its size is known.
        setTimeout(() => {
            const shown = this.menuElement?.nativeElement.getBoundingClientRect();
            if (!this.menu || !shown) return;
            this.menu.x = Math.max(4, Math.min(x, window.innerWidth - shown.width - 8));
            this.menu.y = Math.max(4, Math.min(y, window.innerHeight - shown.height - 8));
            this.menu.placed = true;
        });
    }

    @HostListener('document:click')
    @HostListener('window:blur')
    closeMenu() {
        this.menu = null;
    }

    @HostListener('document:keydown.escape')
    escape() {
        this.menu = null;
        if (this.newFile) this.newFile = null;
    }

    /** The folder a new node goes into, from a node : the folder itself, or the folder of a file. */
    folderOf(node: ISsrTreeNode | null): string {
        if (!node) return '';
        return node.folder ? node.path : parentOf(node.path);
    }

    // ── New files and folders, renames ────────────────────────────────────────

    /** A name typed in the tree, in a folder : a file (`folder` false) or a folder. */
    startNew(kind: 'file' | 'folder', parent: string) {
        this.menu = null;
        this.search = '';
        if (parent) for (const folder of [parent, ...ancestorsOf(parent)]) this.collapsed.delete(folder);
        this.editing = { kind, parent, value: '' };
        this.focusEditor();
    }

    startRename(node: ISsrTreeNode) {
        this.menu = null;
        if (node.path === 'site.config.ts') {
            this.notificationCS.showError('site.config.ts is the settings of the website : it keeps its name.');
            return;
        }
        this.editing = { kind: 'rename', parent: parentOf(node.path), node, value: node.name };
        this.focusEditor(true);
    }

    private focusEditor(selectStem = false) {
        setTimeout(() => {
            const input = this.treeElement?.nativeElement.querySelector<HTMLInputElement>('input.sw-name-input');
            if (!input) return;
            input.focus();
            // A rename selects the name without its extension, as editors do.
            const dot = input.value.lastIndexOf('.');
            if (selectStem && dot > 0) input.setSelectionRange(0, dot);
            else input.select();
        });
    }

    /** The path the name typed gives : a name, or a path below the folder (`blog/index.tsx`). */
    get editedPath(): string {
        if (!this.editing) return '';
        return joinPath(this.editing.parent, this.editing.value.trim().replace(/^\/+|\/+$/g, ''));
    }

    get editingProblem(): string {
        if (!this.editing || !this.editing.value.trim()) return '';
        const path = this.editedPath;
        const problem = pathProblem(path);
        if (problem) return problem;
        if (this.editing.kind === 'rename' && path === this.editing.node?.path) return '';
        if (this.taken(path)) return 'The website has a file or a folder of this path.';
        return '';
    }

    editKey(event: KeyboardEvent) {
        event.stopPropagation();
        if (event.key === 'Enter') {
            event.preventDefault();
            this.commitEdit().then();
        } else if (event.key === 'Escape') {
            event.preventDefault();
            this.editing = null;
            this.treeElement?.nativeElement.focus();
        }
    }

    /** The name typed is taken when the input loses the focus, when it is one ; else it is let go. */
    editBlur() {
        if (!this.editing || this.busy) return;
        if (!this.editing.value.trim() || this.editingProblem) {
            this.editing = null;
            return;
        }
        this.commitEdit().then();
    }

    async commitEdit() {
        const editing = this.editing;
        if (!editing || this.busy) return;
        if (!editing.value.trim()) {
            this.editing = null;
            return;
        }
        if (this.editingProblem) {
            this.notificationCS.showError(this.editingProblem);
            return;
        }
        const path = this.editedPath;
        this.busy = true;
        try {
            if (editing.kind === 'folder') {
                this.emptyFolders.add(path);
                this.writeEmptyFolders();
                this.editing = null;
                this.build();
                this.selected = path;
            } else if (editing.kind === 'file') {
                await this.ssrS.saveFile(this.website._id, path, { text: this.contentFor(path) });
                this.editing = null;
                this.selected = path;
                this.changed.emit();
                this.open.emit(path);
            } else if (editing.node && path !== editing.node.path) {
                await this.moveTo(editing.node.path, path);
                this.editing = null;
            } else {
                this.editing = null;
            }
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.busy = false;
        }
    }

    /** What a new file starts as : the template of its kind (a page in `pages/`, a component...), else nothing. */
    private contentFor(path: string): string {
        const id = templateIdFor(path);
        const template = id ? this.templates.find((one) => one.id === id) : undefined;
        return (template?.content ?? '').split('__NAME__').join(componentNameOf(path));
    }

    /** Moves a file or a folder ; an empty folder moves in this browser alone. */
    private async moveTo(from: string, to: string) {
        const hasFiles = (this.website?.files ?? []).some((file) => isInside(file.path, from));
        if (hasFiles) await this.ssrS.moveFile(this.website._id, from, to);
        let kept = false;
        for (const folder of [...this.emptyFolders]) {
            const moved = movedPath(folder, from, to);
            if (moved !== null) {
                this.emptyFolders.delete(folder);
                this.emptyFolders.add(moved);
                kept = true;
            }
        }
        if (kept) this.writeEmptyFolders();
        // What was open below the old path stays open below the new one.
        for (const folder of [...this.collapsed]) {
            const moved = movedPath(folder, from, to);
            if (moved !== null) {
                this.collapsed.delete(folder);
                this.collapsed.add(moved);
            }
        }
        this.selected = to;
        this.moved.emit({ from, to });
        if (hasFiles) this.changed.emit();
        else this.build();
    }

    // ── The dialog of a new file from a template ─────────────────────────────

    startNewFromTemplate(folder = 'pages') {
        this.menu = null;
        const template = this.templates.find((one) => one.id === 'page') ?? null;
        this.newFile = { template, path: template ? this.suggestedPath(template, folder) : joinPath(folder, 'new-page.tsx') };
    }

    chooseTemplate(template: ISsrPageTemplate | null) {
        if (!this.newFile) return;
        const folder = parentOf(this.newFile.path);
        this.newFile.template = template;
        if (template) this.newFile.path = this.suggestedPath(template, folder);
    }

    /** Where a template goes : its suggested path, or the folder asked for when it is of the same kind. */
    private suggestedPath(template: ISsrPageTemplate, folder: string): string {
        const suggested = template.suggested.replace('__NAME__', 'NewComponent');
        const top = suggested.split('/')[0];
        if (folder && (folder === top || folder.startsWith(top + '/'))) return joinPath(folder, nameOf(suggested));
        return suggested;
    }

    templatesOf(kind: string): ISsrPageTemplate[] {
        return this.templates.filter((template) => template.kind === kind);
    }

    get newFileProblem(): string {
        const path = this.newFile?.path.trim() ?? '';
        if (!path) return 'A path, from the root of the website : pages/about.tsx.';
        const problem = pathProblem(path);
        if (problem) return problem;
        if (this.taken(path)) return 'The website has a file or a folder of this path.';
        return '';
    }

    async createFromTemplate() {
        if (!this.newFile || this.newFileProblem || this.busy) return;
        const path = this.newFile.path.trim();
        const content = (this.newFile.template?.content ?? '').split('__NAME__').join(componentNameOf(path));
        this.busy = true;
        try {
            await this.ssrS.saveFile(this.website._id, path, { text: content });
            this.newFile = null;
            for (const folder of ancestorsOf(path)) this.collapsed.delete(folder);
            this.selected = path;
            this.changed.emit();
            this.open.emit(path);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.busy = false;
        }
    }

    // ── Copies, downloads, paths ──────────────────────────────────────────────

    async duplicate(node: ISsrTreeNode) {
        this.menu = null;
        const to = copyPathFor(node.path, (path) => this.taken(path));
        try {
            if (node.empty) {
                this.emptyFolders.add(to);
                this.writeEmptyFolders();
                this.build();
            } else {
                await this.ssrS.copyFile(this.website._id, node.path, to);
                this.changed.emit();
            }
            this.selected = to;
            this.notificationCS.showSuccess(`${nameOf(to)} is a copy of ${node.name}.`, 1500);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        }
    }

    async download(node: ISsrTreeNode) {
        this.menu = null;
        try {
            const file = await this.ssrS.file(this.website._id, node.path);
            let blob: Blob;
            if (file.encoding === 'base64') {
                const bytes = Uint8Array.from(atob(file.content), (character) => character.charCodeAt(0));
                blob = new Blob([bytes]);
            } else {
                blob = new Blob([file.content], { type: 'text/plain;charset=utf-8' });
            }
            const address = URL.createObjectURL(blob);
            const link = document.createElement('a');
            link.href = address;
            link.download = node.name;
            link.click();
            setTimeout(() => URL.revokeObjectURL(address), 1000);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        }
    }

    importOf(node: ISsrTreeNode | null): string | null {
        return node && !node.folder ? importPathOf(node.path) : null;
    }

    copy(text: string, what: string) {
        this.menu = null;
        navigator.clipboard?.writeText(text).then(() => this.notificationCS.showSuccess(`${what} copied : ${text}`, 1500)).catch(() => undefined);
    }

    showPreview(node: ISsrTreeNode) {
        this.menu = null;
        const route = this.routeOf(node.path);
        if (route) this.preview.emit(route);
    }

    // ── Images, history ───────────────────────────────────────────────────────

    /** Whether a node is an image made smaller here. */
    isImage(node: ISsrTreeNode | null): boolean {
        return !!node && !node.folder && isImagePath(node.path);
    }

    /** The images below a folder (`''` : the whole website), its folders too. */
    imagesIn(folder: string): number {
        return imagesBelow(this.website?.files ?? [], folder, true).length;
    }

    /** The size an image is tagged with in the tree, when it is a large one. */
    heavyOf(node: ISsrTreeNode): string | null {
        const size = node.file?.size ?? 0;
        return this.isImage(node) && size > HEAVY_IMAGE ? formatBytes(size) : null;
    }

    sizeOf(node: ISsrTreeNode): string {
        return formatBytes(node.file?.size ?? 0);
    }

    /** The dialog which makes images smaller : of a folder, of an image, or a new image of one (`asNew`). */
    compressAt(path: string, folder: boolean, asNew = false) {
        this.menu = null;
        this.compress.emit({ path, folder, asNew });
    }

    historyOf(path: string) {
        this.menu = null;
        this.history.emit(path);
    }

    // ── Uploads ───────────────────────────────────────────────────────────────

    /** Files of the disk into a folder : the button of the panel takes them into `public/`. */
    chooseUpload(folder = 'public') {
        this.menu = null;
        this.uploadFolder = folder;
        this.uploadInput?.nativeElement.click();
    }

    async uploadChosen(event: Event) {
        const input = event.target as HTMLInputElement;
        const files = Array.from(input.files ?? []);
        input.value = '';
        await this.upload(files, this.uploadFolder);
    }

    private async upload(files: File[], folder: string) {
        if (!files.length) return;
        this.busy = true;
        let sent = 0;
        try {
            for (const file of files) {
                const base64 = await new Promise<string>((resolve, reject) => {
                    const reader = new FileReader();
                    reader.onload = () => resolve(String(reader.result).split(',')[1] ?? '');
                    reader.onerror = () => reject(reader.error);
                    reader.readAsDataURL(file);
                });
                const path = joinPath(folder, file.name);
                try {
                    await this.ssrS.saveFile(this.website._id, path, { base64 });
                    sent++;
                } catch (error) {
                    this.notificationCS.showErrorMessageFromErrorObject(error);
                }
            }
        } finally {
            this.busy = false;
        }
        if (sent) {
            if (folder) for (const one of [folder, ...ancestorsOf(folder)]) this.collapsed.delete(one);
            this.notificationCS.showSuccess(sent === 1 ? `${joinPath(folder, files[0].name)} is uploaded.` : `${sent} files are uploaded into ${folder || 'the root'}.`, 1500);
            this.changed.emit();
        }
    }

    // ── Removal ───────────────────────────────────────────────────────────────

    remove(node: ISsrTreeNode) {
        this.menu = null;
        if (node.path === 'site.config.ts') {
            this.notificationCS.showError('site.config.ts is the settings of the website : change it, it can not go.');
            return;
        }
        const forget = () => {
            for (const folder of [...this.emptyFolders]) if (isInside(folder, node.path)) this.emptyFolders.delete(folder);
            this.writeEmptyFolders();
        };
        if (node.empty) {
            forget();
            this.build();
            return;
        }
        const what = node.folder ? `the folder ${node.path} and every file in it` : node.path;
        this.confirmationService.confirm({
            header: 'Remove ?',
            message: `Remove ${what} ? A commit of git keeps what was committed.`,
            icon: 'fas fa-trash text-danger',
            acceptLabel: 'Remove',
            rejectLabel: 'Keep',
            accept: async () => {
                try {
                    await this.ssrS.removeFile(this.website._id, node.path);
                    forget();
                    this.removed.emit(node.path);
                    this.changed.emit();
                } catch (error) {
                    this.notificationCS.showErrorMessageFromErrorObject(error);
                }
            },
        });
    }

    // ── Drag and drop ─────────────────────────────────────────────────────────

    canDrag(node: ISsrTreeNode): boolean {
        return node.path !== 'site.config.ts' && !this.editing;
    }

    dragStart(event: DragEvent, node: ISsrTreeNode) {
        if (!this.canDrag(node)) {
            event.preventDefault();
            return;
        }
        this.dragging = node.path;
        this.menu = null;
        event.dataTransfer?.setData('text/plain', node.path);
        if (event.dataTransfer) event.dataTransfer.effectAllowed = 'move';
    }

    dragEnd() {
        this.dragging = null;
        this.dropFolder = null;
        clearTimeout(this.openTimer);
    }

    /** What the pointer is over takes the drop : a folder, the folder of a file, or the root. */
    dragOver(event: DragEvent, node: ISsrTreeNode | null) {
        const folder = this.folderOf(node);
        const files = !this.dragging && Array.from(event.dataTransfer?.types ?? []).includes('Files');
        const allowed = files || (this.dragging !== null && dropTarget(this.dragging, folder) !== null);
        event.stopPropagation();
        if (!allowed) {
            this.dropFolder = null;
            return;
        }
        event.preventDefault();
        if (event.dataTransfer) event.dataTransfer.dropEffect = files ? 'copy' : 'move';
        if (this.dropFolder !== folder) {
            this.dropFolder = folder;
            clearTimeout(this.openTimer);
            // A closed folder opens when the pointer stays on it.
            if (node?.folder && !this.isOpen(node)) this.openTimer = setTimeout(() => this.collapsed.delete(node.path), 650);
        }
    }

    dragLeave(event: DragEvent) {
        const into = event.relatedTarget as Node | null;
        if (!into || !this.treeElement?.nativeElement.contains(into)) {
            this.dropFolder = null;
            clearTimeout(this.openTimer);
        }
    }

    async drop(event: DragEvent, node: ISsrTreeNode | null) {
        event.preventDefault();
        event.stopPropagation();
        const folder = this.folderOf(node);
        const from = this.dragging;
        this.dragEnd();
        if (from === null) {
            await this.upload(Array.from(event.dataTransfer?.files ?? []), folder);
            return;
        }
        const to = dropTarget(from, folder);
        if (!to) return;
        if (this.taken(to)) {
            this.notificationCS.showError(`${folder || 'The root'} has a file or a folder named ${nameOf(from)} already.`);
            return;
        }
        this.busy = true;
        try {
            if (folder) this.collapsed.delete(folder);
            await this.moveTo(from, to);
            this.notificationCS.showSuccess(`${nameOf(from)} is moved to ${folder || 'the root'}.`, 1500);
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.busy = false;
        }
    }

    // ── The empty folders, in this browser ───────────────────────────────────

    private get storageKey(): string {
        return `am-ssr-empty-folders:${this.website?._id}`;
    }

    private readEmptyFolders() {
        this.emptyFolders = new Set();
        try {
            const kept = JSON.parse(localStorage.getItem(this.storageKey) ?? '[]');
            if (Array.isArray(kept)) kept.filter((one) => typeof one === 'string' && !pathProblem(one)).forEach((one) => this.emptyFolders.add(one));
        } catch {
            // Nothing kept, or storage closed : no empty folder.
        }
    }

    private writeEmptyFolders() {
        try {
            if (this.emptyFolders.size) localStorage.setItem(this.storageKey, JSON.stringify([...this.emptyFolders]));
            else localStorage.removeItem(this.storageKey);
        } catch {
            // Storage closed : the folders stay for this page.
        }
    }

    get shortcut(): string {
        return this.mac ? '⌘\\' : 'Ctrl+\\';
    }
}
