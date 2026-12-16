import { Component, ElementRef, EventEmitter, HostListener, Input, NgZone, OnDestroy, OnInit, Output, ViewChild } from '@angular/core';
import { DomSanitizer, SafeUrl } from '@angular/platform-browser';
import { ConfirmationService } from 'primeng/api';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { cmAction, cmCount, cmStrong, confirmMessage } from '../../../../../common/app/utils/confirm-message';
import { ISsrCompressOptions, ISsrCompressResult, ISsrImage, ISsrWebsiteDetails, TSsrImageFormat } from '../services/ssr.i';
import { SsrS } from '../services/ssr.s';
import {
    chunk,
    COMPRESS_PRESETS,
    dataUrl,
    defaultCompressOptions,
    describeOptions,
    expectedSize,
    extensionOfFormat,
    FORMATS,
    formatBytes,
    ISsrCompressPreset,
    ISsrCompressTotals,
    mimeOf,
    newImageName,
    newImagePath,
    optionsKey,
    pathAs,
    presetOf,
    runQueue,
    savedPercent,
    scaledBox,
    SIZE_PRESETS,
    targetFormat,
    totalsOf,
    whyNot,
} from '../services/ssr-images';
import { pathProblem } from '../services/ssr-tree';

/** What is made smaller : a folder (`''` : the whole website), or one image. */
export interface ISsrCompressTarget {
    path: string;
    folder: boolean;
    /** One image : the dialog starts with a new image of it, the original left as it is. */
    asNew?: boolean;
}

/** What a run wrote, for the page which opened the dialog. */
export interface ISsrCompressDone {
    results: ISsrCompressResult[];
    references: { path: string; count: number }[];
    /** The path of the new image a run made of one image. */
    created?: string;
}

/** An image of the list. */
interface IRow {
    image: ISsrImage;
    name: string;
    folder: string;
    selected: boolean;
    /** Why it will not be tried with the settings, `null` when it will. */
    blocked: string | null;
    expected: { width: number; height: number; resized: boolean } | null;
    /** Its format once written, and its path then. */
    format: string;
    newPath: string;
    state: 'idle' | 'waiting' | 'working' | 'done';
    /** What a trial said, with the settings of now. */
    estimate?: ISsrCompressResult;
    /** What the run did. */
    result?: ISsrCompressResult;
}

/** The images go two at a time, two requests at a time : short requests, the results as they come. */
const PER_REQUEST = 2;
const AT_ONCE = 2;

/**
 * Makes the images of a website smaller, a folder of them or one : MozJPEG for JPEG, libwebp for WebP, PNG without
 * loss (or with a palette of 256 colours), the size of each made to fit a box. The settings start at the defaults ;
 * the image in the preview is made again as they change, and shown against its original under a slider. A trial
 * says what every image would become without writing it ; the run writes them, the sizes going down row by row.
 */
@Component({
    selector: 'app-ssr-compress',
    templateUrl: './ssr-compress.c.html',
    styleUrls: ['../ssr-websites.scss', './ssr-compress.c.scss'],
})
export class SsrCompressC implements OnInit, OnDestroy {
    @Input() website!: ISsrWebsiteDetails;
    @Input() target: ISsrCompressTarget = { path: '', folder: true };

    @Output() closed = new EventEmitter<void>();
    /** Images were written : the page reads the website again, follows the moved files. */
    @Output() done = new EventEmitter<ISsrCompressDone>();

    @ViewChild('stage') stageElement?: ElementRef<HTMLElement>;

    readonly presets = COMPRESS_PRESETS;
    readonly sizes = SIZE_PRESETS;
    readonly formats = FORMATS;
    /** One image : shares of its sides. */
    readonly scales = [75, 50, 25];
    readonly formatBytes = formatBytes;
    readonly savedPercent = savedPercent;

    options: ISsrCompressOptions = defaultCompressOptions();
    advancedOpen = false;
    recursive = true;

    /** One image : written again where it is (`replace`), or as a new file of the name typed (`new`). */
    output: 'replace' | 'new' = 'replace';
    /** The name of the new image, in the folder of the image, without its extension (the one of its format). */
    newName = '';
    /** A name was typed : the settings change it no more. */
    private nameTyped = false;
    /** What the run of a new image did : made, or why not. */
    newResult: ISsrCompressResult | null = null;

    loading = true;
    loadError = '';
    rows: IRow[] = [];
    /** Images below the folder past the ones listed (2 000). */
    unlisted = 0;
    search = '';
    sort: 'size' | 'name' | 'gain' = 'size';

    phase: 'ready' | 'estimating' | 'running' | 'done' = 'ready';
    private stopAsked = false;
    progress = { done: 0, total: 0, current: '' };
    references: { path: string; count: number }[] = [];

    // ── The preview of one image ──────────────────────────────────────────────
    focused: IRow | null = null;
    original?: SafeUrl;
    compressed?: SafeUrl;
    previewResult?: ISsrCompressResult;
    previewLoading = false;
    previewError = '';
    /** Where the slider is, in percent of the width : the original left of it, the result right of it. */
    split = 50;
    zoom: 'fit' | '1' | '2' = 'fit';
    /** The size of the original, read from the picture once it is shown. */
    natural = { width: 0, height: 0 };
    private previewTimer: any;
    private previewToken = 0;
    private originals = new Map<string, string>();
    private previews = new Map<string, ISsrCompressResult>();

    constructor(
        private ssrS: SsrS,
        private sanitizer: DomSanitizer,
        private notificationCS: NotificationCS,
        private confirmationService: ConfirmationService,
        private ngZone: NgZone,
    ) {
    }

    ngOnInit() {
        if (this.target.asNew && !this.target.folder) this.output = 'new';
        this.load().then();
    }

    ngOnDestroy() {
        clearTimeout(this.previewTimer);
        this.stopAsked = true;
        this.previewToken++;
    }

    @HostListener('document:keydown.escape')
    escape() {
        if (this.phase !== 'running' && this.phase !== 'estimating') this.close();
    }

    // ── What is made smaller ──────────────────────────────────────────────────

    get single(): boolean {
        return !this.target.folder;
    }

    get title(): string {
        if (this.single) return this.target.path.slice(this.target.path.lastIndexOf('/') + 1);
        return this.target.path ? `${this.target.path}/` : 'The whole website';
    }

    async load() {
        this.loading = true;
        this.loadError = '';
        try {
            const listed = await this.ssrS.images(this.website._id, this.target.path, this.single ? false : this.recursive);
            this.unlisted = Math.max(0, listed.total - listed.images.length);
            this.rows = listed.images.map((image) => {
                const at = image.path.lastIndexOf('/');
                const row: IRow = {
                    image,
                    name: image.path.slice(at + 1),
                    folder: at < 0 ? '' : image.path.slice(0, at + 1),
                    selected: true,
                    blocked: null,
                    expected: null,
                    format: image.format,
                    newPath: image.path,
                    state: 'idle',
                };
                return row;
            });
            this.applyOptionsToRows();
            this.suggestName();
            for (const row of this.rows) row.selected = !row.blocked;
            const first = [...this.rows].filter((row) => !row.blocked).sort((a, b) => b.image.size - a.image.size)[0] ?? this.rows[0];
            if (first) this.focus(first);
        } catch (error) {
            this.loadError = 'The images could not be read.';
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.loading = false;
        }
    }

    toggleRecursive() {
        this.recursive = !this.recursive;
        this.resetRun();
        this.load().then();
    }

    /** What each row becomes with the settings : its format, its path, its pixels, whether it is tried. */
    private applyOptionsToRows() {
        for (const row of this.rows) {
            row.blocked = whyNot(row.image, this.options);
            row.format = targetFormat(row.image, this.options);
            row.newPath = pathAs(row.image.path, row.format);
            row.expected = expectedSize(row.image, this.options);
            if (row.blocked) row.selected = false;
        }
    }

    // ── The settings ──────────────────────────────────────────────────────────

    get preset(): string {
        return presetOf(this.options);
    }

    applyPreset(preset: ISsrCompressPreset) {
        this.options = { ...this.options, ...preset.values };
        this.optionsChanged();
    }

    setFormat(format: TSsrImageFormat) {
        if (this.options.format === format) return;
        this.options = { ...this.options, format };
        this.optionsChanged();
    }

    setSide(side: number) {
        this.options = { ...this.options, resize: true, maxWidth: side, maxHeight: side };
        this.optionsChanged();
    }

    isSide(side: number): boolean {
        return this.options.resize && this.options.maxWidth === side && this.options.maxHeight === side;
    }

    /** One image : made a share of its size, `null` when its pixels are not known. */
    scaleBox(percent: number): { width: number; height: number } | null {
        const image = this.rows[0]?.image;
        return this.single && image?.width && image.height ? scaledBox(image.width, image.height, percent) : null;
    }

    setScale(percent: number) {
        const box = this.scaleBox(percent);
        if (!box) return;
        this.options = { ...this.options, resize: true, maxWidth: box.width, maxHeight: box.height };
        this.optionsChanged();
    }

    isScale(percent: number): boolean {
        const box = this.scaleBox(percent);
        return !!box && this.options.resize && this.options.maxWidth === box.width && this.options.maxHeight === box.height;
    }

    resetOptions() {
        this.options = defaultCompressOptions();
        this.optionsChanged();
    }

    /** A setting changed : what the rows become is read again, the trials are no more true, the preview is made again. */
    optionsChanged() {
        this.options.quality = clamp(this.options.quality, 1, 100, 80);
        this.options.effort = clamp(this.options.effort, 0, 6, 4);
        this.options.maxWidth = side(this.options.maxWidth);
        this.options.maxHeight = side(this.options.maxHeight);
        if (this.phase === 'done') return;
        const wasSelected = new Set(this.rows.filter((row) => row.selected).map((row) => row));
        const wasBlocked = new Set(this.rows.filter((row) => row.blocked).map((row) => row));
        this.applyOptionsToRows();
        this.suggestName();
        // An image which can be tried now is chosen again ; one the person left out stays out.
        for (const row of this.rows) {
            if (!row.blocked && wasBlocked.has(row)) row.selected = true;
            else if (!row.blocked) row.selected = wasSelected.has(row);
            row.estimate = undefined;
        }
        clearTimeout(this.previewTimer);
        this.previewTimer = setTimeout(() => this.loadPreview(), 350);
    }

    get optionsSummary(): string {
        return describeOptions(this.options);
    }

    get converting(): boolean {
        return this.options.format !== 'keep';
    }

    get qualityLabel(): string {
        const quality = this.options.quality;
        if (quality >= 90) return 'High';
        if (quality >= 75) return 'Balanced';
        if (quality >= 55) return 'Small';
        return 'Smallest';
    }

    /** The quality says nothing to a PNG, which keeps every pixel. */
    get qualityApplies(): boolean {
        return this.options.format !== 'png';
    }

    // ── A new image ───────────────────────────────────────────────────────────

    get savingAsNew(): boolean {
        return this.single && this.output === 'new';
    }

    /** The settings sent : a new image is made smaller or not, it was asked for (the server does not keep it back). */
    private get sentOptions(): ISsrCompressOptions {
        return this.savingAsNew ? { ...this.options, onlySmaller: false } : { ...this.options };
    }

    /** The folder of the image, with its `/` : the new image is made there. */
    get newFolder(): string {
        return this.target.path.slice(0, this.target.path.lastIndexOf('/') + 1);
    }

    /** The extension of the new image : the one of the format it is written as. */
    get newExtension(): string {
        const row = this.rows[0];
        return row ? extensionOfFormat(row.format) : '';
    }

    /** The path the new image is written at. */
    get newPath(): string {
        const row = this.rows[0];
        return row ? newImagePath(this.newFolder + this.newName.trim(), row.format) : '';
    }

    /** What is wrong with the name of the new image, `''` when nothing. */
    get newNameProblem(): string {
        if (!this.newName.trim()) return 'Name the new image.';
        const path = this.newPath;
        const problem = pathProblem(path);
        if (problem) return problem;
        if (path === this.target.path) return 'This is the image itself : name another file, or choose Replace.';
        if (this.taken(path)) return `${path} is there already : choose another name.`;
        return '';
    }

    /** Whether the website has a file of the path, or below it. */
    private taken(path: string): boolean {
        return this.website.files.some((file) => file.path === path || file.path.startsWith(path + '/'));
    }

    setOutput(output: 'replace' | 'new') {
        if (this.output === output || this.busy || this.phase === 'done') return;
        this.output = output;
        this.optionsChanged();
    }

    nameChanged() {
        this.nameTyped = true;
    }

    /** The name the new image starts with (its pixels in it), made again as the settings change until one is typed. */
    private suggestName() {
        const row = this.rows[0];
        if (!this.single || this.nameTyped || !row) return;
        this.newName = newImageName(row.image.path, row.format, row.expected, (path) => this.taken(path));
    }

    /** The address of the new image, for a file of `public/` : `/img/hero-800x533.webp`. */
    get newAddress(): string {
        const path = this.newResult?.newPath ?? '';
        return path.startsWith('public/') ? path.slice('public'.length) : '';
    }

    // ── The list ──────────────────────────────────────────────────────────────

    get shown(): IRow[] {
        const search = this.search.trim().toLowerCase();
        const rows = search ? this.rows.filter((row) => row.image.path.toLowerCase().includes(search)) : [...this.rows];
        const gain = (row: IRow) => (row.result ?? row.estimate)?.saved ?? -1;
        if (this.sort === 'name') rows.sort((a, b) => a.image.path.localeCompare(b.image.path));
        else if (this.sort === 'gain') rows.sort((a, b) => gain(b) - gain(a) || b.image.size - a.image.size);
        else rows.sort((a, b) => b.image.size - a.image.size);
        return rows;
    }

    trackRow(_: number, row: IRow): string {
        return row.image.path;
    }

    get tryable(): IRow[] {
        return this.rows.filter((row) => !row.blocked);
    }

    get selected(): IRow[] {
        return this.rows.filter((row) => row.selected && !row.blocked);
    }

    get allSelected(): boolean {
        const tryable = this.tryable;
        return tryable.length > 0 && tryable.every((row) => row.selected);
    }

    toggleAll() {
        const on = !this.allSelected;
        for (const row of this.tryable) row.selected = on;
    }

    toggle(row: IRow, event?: Event) {
        event?.stopPropagation();
        if (row.blocked || this.busy) return;
        row.selected = !row.selected;
    }

    /** What a row says now : what the run did, or what a trial said. */
    outcome(row: IRow): ISsrCompressResult | undefined {
        return row.result ?? row.estimate;
    }

    /** The width of the bar of the new size, in percent of the bar of the size of now. */
    barOf(row: IRow): number {
        const outcome = this.outcome(row);
        if (!outcome || outcome.status !== 'compressed' || !outcome.before) return 100;
        return Math.max(2, Math.min(100, (outcome.after / outcome.before) * 100));
    }

    badgeOf(format: string): string {
        return (format === 'JPEG' ? 'JPG' : format || '?').toUpperCase();
    }

    // ── The totals ────────────────────────────────────────────────────────────

    get busy(): boolean {
        return this.phase === 'running' || this.phase === 'estimating';
    }

    /** The size of the chosen images now. */
    get sizeNow(): number {
        return this.selected.reduce((sum, row) => sum + row.image.size, 0);
    }

    /** The totals the tiles show : of the run, of the trial, or nothing yet. */
    get totals(): (ISsrCompressTotals & { complete: boolean; kind: 'run' | 'trial' }) | null {
        const ran = this.rows.filter((row) => row.result);
        if (ran.length || this.phase === 'running') {
            // While it runs, the images not done yet count at their size : the new size goes down as they come.
            const done = totalsOf(ran.map((row) => row.result!));
            const waiting = this.rows.filter((row) => !row.result && row.state !== 'idle');
            const rest = waiting.reduce((sum, row) => sum + row.image.size, 0);
            const before = done.before + rest;
            const after = done.after + rest;
            return { ...done, before, after, saved: before - after, percent: savedPercent(before, after), complete: !waiting.length, kind: 'run' };
        }
        const chosen = this.selected;
        const tried = chosen.filter((row) => row.estimate);
        if (!tried.length) return null;
        const trial = totalsOf(tried.map((row) => row.estimate!));
        const rest = chosen.filter((row) => !row.estimate).reduce((sum, row) => sum + row.image.size, 0);
        const before = trial.before + rest;
        const after = trial.after + rest;
        return { ...trial, before, after, saved: before - after, percent: savedPercent(before, after), complete: tried.length === chosen.length, kind: 'trial' };
    }

    /** The share of the size of now the new size is, for the bar of the tiles. */
    get keptShare(): number {
        const totals = this.totals;
        if (!totals || !totals.before) return 100;
        return Math.max(1, Math.min(100, (totals.after / totals.before) * 100));
    }

    // ── The preview ───────────────────────────────────────────────────────────

    focus(row: IRow) {
        if (this.focused === row) return;
        this.focused = row;
        this.split = 50;
        this.zoom = 'fit';
        this.natural = { width: 0, height: 0 };
        this.loadPreview().then();
    }

    /** The original of the image in the preview, and what the settings make of it (a trial, its bytes answered). */
    async loadPreview() {
        const row = this.focused;
        const token = ++this.previewToken;
        this.previewError = '';
        this.compressed = undefined;
        this.previewResult = undefined;
        if (!row) return;
        this.previewLoading = true;
        try {
            let original = this.originals.get(row.image.path);
            if (!original) {
                const file = await this.ssrS.file(this.website._id, row.image.path);
                original = dataUrl(file.content, mimeOf(row.image.format || row.image.path));
                this.originals.set(row.image.path, original);
            }
            if (token !== this.previewToken) return;
            this.original = this.sanitizer.bypassSecurityTrustUrl(original);
            if (row.blocked) return;
            const options = this.sentOptions;
            const key = `${row.image.path}|${optionsKey(options)}`;
            let result = this.previews.get(key);
            // Once written, the file is the result : no trial of it is made again, the one made before it is shown.
            if (!result && this.phase !== 'done') {
                const answer = await this.ssrS.compressImages(this.website._id, [row.image.path], options, { dryRun: true, preview: true });
                result = answer.results[0];
                if (result) this.previews.set(key, result);
            }
            if (token !== this.previewToken || !result) return;
            this.previewResult = result;
            if (result.preview) this.compressed = this.sanitizer.bypassSecurityTrustUrl(dataUrl(result.preview, result.mime || mimeOf(result.newFormat || '')));
            // What the preview made is what a trial says of the image.
            if (this.phase !== 'done' && !row.result) row.estimate = { ...result, preview: undefined };
        } catch (error) {
            if (token !== this.previewToken) return;
            this.previewError = 'The preview could not be made.';
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            if (token === this.previewToken) this.previewLoading = false;
        }
    }

    originalLoaded(event: Event) {
        const image = event.target as HTMLImageElement;
        this.natural = { width: image.naturalWidth, height: image.naturalHeight };
    }

    /** The stage of the two pictures : the box of the panel (fit), or the pixels of the original (100 %, 200 %). */
    get stageStyle(): Record<string, string> {
        if (this.zoom === 'fit' || !this.natural.width) return {};
        const scale = this.zoom === '2' ? 2 : 1;
        return { width: `${this.natural.width * scale}px`, height: `${this.natural.height * scale}px` };
    }

    /** The slider follows the pointer while it is pressed on the stage. */
    startSlide(event: PointerEvent) {
        const stage = this.stageElement?.nativeElement;
        if (!stage) return;
        event.preventDefault();
        const handle = event.currentTarget as HTMLElement;
        handle.setPointerCapture?.(event.pointerId);
        const move = (moved: PointerEvent) => {
            const box = stage.getBoundingClientRect();
            if (box.width <= 0) return;
            this.split = Math.max(0, Math.min(100, ((moved.clientX - box.left) / box.width) * 100));
        };
        move(event);
        const follow = (moved: PointerEvent) => this.ngZone.run(() => move(moved));
        const stop = () => {
            handle.removeEventListener('pointermove', follow);
            handle.removeEventListener('pointerup', stop);
            handle.removeEventListener('pointercancel', stop);
        };
        this.ngZone.runOutsideAngular(() => {
            handle.addEventListener('pointermove', follow);
            handle.addEventListener('pointerup', stop);
            handle.addEventListener('pointercancel', stop);
        });
    }

    slideKey(event: KeyboardEvent) {
        const step = event.shiftKey ? 10 : 2;
        if (event.key === 'ArrowLeft') this.split = Math.max(0, this.split - step);
        else if (event.key === 'ArrowRight') this.split = Math.min(100, this.split + step);
        else if (event.key === 'Home') this.split = 0;
        else if (event.key === 'End') this.split = 100;
        else return;
        event.preventDefault();
    }

    /** The notes of a result : what was done to the image beyond its bytes. */
    notesOf(result: ISsrCompressResult | undefined): { icon: string; text: string }[] {
        if (!result || result.status !== 'compressed') return [];
        const notes: { icon: string; text: string }[] = [];
        if (result.resized) notes.push({ icon: 'fas fa-compress-arrows-alt', text: `Resized to ${result.newWidth} × ${result.newHeight}` });
        if (result.newFormat && result.newFormat !== result.format) notes.push({ icon: 'fas fa-exchange-alt', text: `${result.format} → ${result.newFormat}` });
        if (result.turned) notes.push({ icon: 'fas fa-redo', text: 'Turned upright' });
        if (result.metadataRemoved) notes.push({ icon: 'fas fa-user-secret', text: 'EXIF and GPS removed' });
        notes.push(result.lossless ? { icon: 'fas fa-gem', text: 'Every pixel kept' } : { icon: 'fas fa-sliders-h', text: `Quality ${this.options.quality}` });
        return notes;
    }

    // ── A trial, the run ──────────────────────────────────────────────────────

    /** What every chosen image would become, nothing written. */
    async estimate() {
        const rows = this.selected;
        if (!rows.length || this.busy) return;
        this.phase = 'estimating';
        this.stopAsked = false;
        this.progress = { done: 0, total: rows.length, current: '' };
        const options = { ...this.options };
        await runQueue(chunk(rows, PER_REQUEST), AT_ONCE, async (batch) => {
            this.progress.current = batch[0].name;
            try {
                const answer = await this.ssrS.compressImages(this.website._id, batch.map((row) => row.image.path), options, { dryRun: true });
                for (const result of answer.results) {
                    const row = batch.find((one) => one.image.path === result.path);
                    if (row && optionsKey(options) === optionsKey(this.options)) row.estimate = result;
                }
            } catch (error) {
                this.notificationCS.showErrorMessageFromErrorObject(error);
            }
            this.progress.done += batch.length;
        }, () => this.stopAsked);
        this.phase = 'ready';
        const totals = this.totals;
        if (totals && !this.stopAsked) {
            this.notificationCS.showSuccess(`About ${formatBytes(totals.saved)} smaller (${totals.percent} %) : nothing is written yet.`, 3000);
        }
    }

    /** Asks, then writes the chosen images, a few at a time. */
    run() {
        const rows = this.selected;
        if (!rows.length || this.busy) return;
        // A new image replaces nothing : nothing to confirm, a path which is taken is refused.
        if (this.savingAsNew) {
            if (!this.newNameProblem) this.write(rows, this.newPath).then();
            return;
        }
        const moving = rows.filter((row) => row.newPath !== row.image.path).length;
        const details = [
            `${cmStrong(formatBytes(this.sizeNow))} of images are written again with ${cmStrong(this.optionsSummary)}.`,
            moving
                ? `${cmCount(moving, 'image becomes', 'images become')} ${cmStrong(targetFormatName(this.options.format))} with a new extension`
                    + (this.options.replaceOriginal ? ', its original removed' : ', its original kept')
                    + (this.options.updateReferences ? ', and the pages and styles which name it name the new file.' : '.')
                : '',
            this.options.onlySmaller ? 'An image which would not be smaller stays as it is.' : '',
        ];
        this.confirmationService.confirm({
            message: confirmMessage({
                tone: 'warning',
                question: `${cmAction('Compress')} ${cmCount(rows.length, 'image', 'images')}?`,
                details,
                warning: 'The originals are replaced : a commit of git keeps them, and the history of each file brings them back.',
            }),
            header: 'Compress images',
            icon: 'pi pi-exclamation-triangle',
            acceptLabel: 'Compress',
            rejectLabel: 'Cancel',
            accept: () => this.write(rows).then(),
        });
    }

    /** Writes the images, a few at a time ; `saveAs` : the one image as a new file of this path. */
    private async write(rows: IRow[], saveAs?: string) {
        this.phase = 'running';
        this.stopAsked = false;
        this.references = [];
        this.newResult = null;
        this.progress = { done: 0, total: rows.length, current: '' };
        for (const row of rows) row.state = 'waiting';
        const options = this.sentOptions;
        await runQueue(chunk(rows, PER_REQUEST), AT_ONCE, async (batch) => {
            for (const row of batch) row.state = 'working';
            this.progress.current = batch.map((row) => row.name).join(', ');
            try {
                const answer = await this.ssrS.compressImages(this.website._id, batch.map((row) => row.image.path), options, { saveAs });
                for (const result of answer.results) {
                    const row = batch.find((one) => one.image.path === result.path);
                    if (row) row.result = result;
                }
                for (const reference of answer.references) {
                    const known = this.references.find((one) => one.path === reference.path);
                    if (known) known.count += reference.count;
                    else this.references.push({ ...reference });
                }
            } catch (error) {
                for (const row of batch) {
                    row.result = { path: row.image.path, newPath: row.image.path, status: 'failed', reason: errorText(error), before: row.image.size, after: row.image.size, saved: 0, written: false };
                }
            }
            for (const row of batch) row.state = 'done';
            this.progress.done += batch.length;
        }, () => this.stopAsked);
        // What was left when the run was stopped goes back to waiting for another run.
        for (const row of rows) if (row.state === 'waiting') row.state = 'idle';
        this.phase = 'done';
        const results = this.rows.filter((row) => row.result).map((row) => row.result!);
        const totals = totalsOf(results);
        if (saveAs) {
            const made = results[0] ?? null;
            this.newResult = made;
            if (made?.written) {
                const percent = savedPercent(made.before, made.after);
                this.notificationCS.showSuccess(`${made.newPath} is made : ${formatBytes(made.after)}${percent > 0 ? `, ${percent} % smaller than the original` : ''}.`, 4000);
            } else {
                this.notificationCS.showError(made?.reason || 'The new image was not made.', 5000);
            }
            this.done.emit({ results, references: [], created: made?.written ? made.newPath : undefined });
            return;
        }
        if (totals.written) {
            this.notificationCS.showSuccess(`${cmCountText(totals.written, 'image is', 'images are')} smaller : ${formatBytes(totals.saved)} saved (${totals.percent} %).`, 4000);
        } else {
            this.notificationCS.showInfo('Nothing was written : no image got smaller with these settings.', 4000);
        }
        this.done.emit({ results, references: this.references });
    }

    stop() {
        this.stopAsked = true;
    }

    get stopping(): boolean {
        return this.stopAsked && this.busy;
    }

    /** Another run : the images are listed again, as they are now. */
    startOver() {
        this.resetRun();
        this.nameTyped = false;
        this.originals.clear();
        this.previews.clear();
        this.focused = null;
        this.load().then();
    }

    private resetRun() {
        this.phase = 'ready';
        this.references = [];
        this.newResult = null;
        this.progress = { done: 0, total: 0, current: '' };
    }

    get runTotals(): ISsrCompressTotals {
        return totalsOf(this.rows.filter((row) => row.result).map((row) => row.result!));
    }

    get progressPercent(): number {
        return this.progress.total ? Math.round((this.progress.done / this.progress.total) * 100) : 0;
    }

    close() {
        if (this.busy) return;
        this.closed.emit();
    }
}

/** A number of a field, within its range, its default when it is none. */
function clamp(value: unknown, low: number, high: number, fallback: number): number {
    const number = Math.round(Number(value));
    if (!Number.isFinite(number)) return fallback;
    return Math.min(high, Math.max(low, number));
}

/** A side of the box : 0 (or nothing) is no limit, else 16 to 16 383 pixels. */
function side(value: unknown): number {
    const number = Math.round(Number(value));
    if (!Number.isFinite(number) || number <= 0) return 0;
    return Math.min(16383, Math.max(16, number));
}

function targetFormatName(format: TSsrImageFormat): string {
    return FORMATS.find((one) => one.id === format)?.label ?? format;
}

function cmCountText(count: number, singular: string, plural: string): string {
    return `${count} ${count === 1 ? singular : plural}`;
}

function errorText(error: any): string {
    return error?.error?.errors?.[0]?.message || error?.error?.message || error?.message || 'The request failed.';
}
