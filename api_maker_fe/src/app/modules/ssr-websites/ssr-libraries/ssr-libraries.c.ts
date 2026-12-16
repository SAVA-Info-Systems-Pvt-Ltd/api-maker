import { Component, EventEmitter, Input, OnChanges, OnInit, Output } from '@angular/core';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { ISsrKnownLibrary, ISsrLibraryEntry, ISsrWebsiteDetails } from '../services/ssr.i';
import { SsrS } from '../services/ssr.s';

/** What a form of the page adds : a library of the catalog, a package of npm, or an address. */
type TAdding = 'catalog' | 'package' | 'url';

/**
 * The UI libraries of a website : `libraries.json`, loaded in the browser of its visitors (CSS frameworks, icons,
 * charts...). Apart from the packages of the sandboxes, which run on the server. Each file is loaded with its hash
 * (SRI) and allowed by the CSP of the pages which load it.
 */
@Component({
    selector: 'app-ssr-libraries',
    templateUrl: './ssr-libraries.c.html',
    styleUrls: ['../ssr-websites.scss', './ssr-libraries.c.scss'],
})
export class SsrLibrariesC implements OnInit, OnChanges {
    @Input() website!: ISsrWebsiteDetails;
    @Output() changed = new EventEmitter<void>();

    entries: ISsrLibraryEntry[] = [];
    catalog: ISsrKnownLibrary[] = [];
    categories: string[] = [];
    category = '';
    search = '';
    busy = false;

    adding: TAdding | null = null;
    /** The library of the catalog being added, with its options. */
    chosen: ISsrKnownLibrary | null = null;
    pages = '';
    selfHost = false;
    custom = { package: '', version: '', files: '', url: '', type: 'css' };

    constructor(private ssrS: SsrS, private notificationCS: NotificationCS) {
    }

    async ngOnInit() {
        try {
            this.catalog = (await this.ssrS.catalog()).libraries;
            this.categories = [...new Set(this.catalog.map((library) => library.category))];
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        }
    }

    ngOnChanges() {
        this.entries = [...(this.website?.libraries?.libraries ?? [])];
    }

    get shown(): ISsrKnownLibrary[] {
        const words = this.search.trim().toLowerCase();
        return this.catalog.filter((library) =>
            (!this.category || library.category === this.category)
            && (!words || `${library.title} ${library.id} ${library.package} ${library.description}`.toLowerCase().includes(words)));
    }

    nameOf(entry: ISsrLibraryEntry): string {
        if (entry.id) return this.catalog.find((library) => library.id === entry.id)?.title ?? entry.id;
        return entry.package ?? entry.url ?? '?';
    }

    versionOf(entry: ISsrLibraryEntry): string {
        if (entry.url) return '';
        return entry.version ?? this.catalog.find((library) => library.id === entry.id)?.version ?? '';
    }

    has(library: ISsrKnownLibrary): boolean {
        return this.entries.some((entry) => entry.id === library.id);
    }

    choose(library: ISsrKnownLibrary) {
        this.adding = 'catalog';
        this.chosen = library;
        this.pages = '';
        this.selfHost = false;
    }

    private patterns(): string[] | undefined {
        const pages = this.pages.split(',').map((page) => page.trim()).filter(Boolean);
        return pages.length ? pages : undefined;
    }

    async add() {
        let entry: ISsrLibraryEntry;
        if (this.adding === 'catalog' && this.chosen) {
            entry = { id: this.chosen.id };
        } else if (this.adding === 'package') {
            entry = {
                package: this.custom.package.trim(),
                version: this.custom.version.trim(),
                files: this.custom.files.split(',').map((file) => file.trim()).filter(Boolean),
            };
        } else if (this.adding === 'url') {
            entry = { url: this.custom.url.trim(), type: this.custom.type };
        } else {
            return;
        }
        const pages = this.patterns();
        if (pages) entry.pages = pages;
        if (this.selfHost && this.adding !== 'url') entry.selfHost = true;
        this.busy = true;
        try {
            const added = await this.ssrS.addLibrary(this.website._id, entry);
            this.entries = added.libraries.libraries;
            this.notificationCS.showSuccess(added.copied.length
                ? `Added : ${added.copied.length} files copied to public/_lib, checked against their hashes.`
                : 'Added to libraries.json.');
            this.adding = null;
            this.chosen = null;
            this.changed.emit();
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.busy = false;
        }
    }

    /** Writes the list as it is now into `libraries.json`. */
    private async write() {
        this.busy = true;
        try {
            const text = JSON.stringify({ libraries: this.entries }, null, 4) + '\n';
            const saved = await this.ssrS.saveFile(this.website._id, 'libraries.json', { text });
            if (saved.problems.some((problem) => problem.file === 'libraries.json')) {
                this.notificationCS.showError(saved.problems.find((problem) => problem.file === 'libraries.json')!.message);
            }
            this.changed.emit();
        } catch (error) {
            this.notificationCS.showErrorMessageFromErrorObject(error);
        } finally {
            this.busy = false;
        }
    }

    async toggle(entry: ISsrLibraryEntry) {
        if (entry.enabled === false) delete entry.enabled;
        else entry.enabled = false;
        await this.write();
    }

    async remove(entry: ISsrLibraryEntry) {
        this.entries = this.entries.filter((other) => other !== entry);
        await this.write();
        if (entry.selfHost) this.notificationCS.showSuccess('Removed. Its copied files stay in public/_lib until you remove that folder.');
    }

    async move(entry: ISsrLibraryEntry, by: number) {
        const at = this.entries.indexOf(entry);
        const to = at + by;
        if (to < 0 || to >= this.entries.length) return;
        this.entries.splice(at, 1);
        this.entries.splice(to, 0, entry);
        await this.write();
    }
}
