import { AfterViewInit, Component, ElementRef, HostListener, NgZone, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { GeneralCS } from '../../../../../common/app/services/general-c.s';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { AuthS } from '../../../services/utils/auth.s';
import { TourStateS } from '../../../services/utils/product-tour.s';
import { EngineUpdateS } from '../../../services/utils/engine-update.s';
import { docsUrlWithTheme, ThemeCS } from '../../../../../common/app/services/theme-c.s';
import { EThemeType } from '../../../../../common/app/enums/EThemeType';
import {
    dashSectionOf,
    EDashSection,
    IDashPage,
    matchesQuery,
    rankedMatches,
    visiblePages,
    supabaseShown,
} from './page-registry';
import { dashBands, IDashBand, TDashBand } from './dash-bands';

@Component({
    selector: 'app-am-welcome',
    templateUrl: './am-welcome.c.html',
    styleUrls: ['./am-welcome.c.scss'],
})
export class AmWelcomeC implements OnInit, AfterViewInit, OnDestroy {
    /** The five columns (dash-bands.ts) : Development, Testing, Deployment, Security, Maintenance. */
    bands: IDashBand[] = [];
    /** Links which leave the admin panel (docs, videos) : next to the search. */
    resources: IDashPage[] = [];
    /** Deprecated pages : a quiet row at the bottom. */
    deprecated: IDashPage[] = [];

    /** Column shown in a small window, where the five columns are tabs (a large window shows all five). */
    tab: TDashBand = 'development';

    /** Live search query. Pages stay where they are : the ones which do not match fade. */
    query = '';
    /** The pages matching the query, in the order they are on screen. Empty without a query. */
    hitList: IDashPage[] = [];
    /** Same pages as a set, `null` without a query (nothing fades then). */
    hits: Set<IDashPage> | null = null;
    /** The match Enter opens; ↑ / ↓ move it. */
    activeHit: IDashPage | null = null;
    /** Columns without a single match : their heading fades too. */
    private quietBands = new Set<TDashBand>();

    greeting = 'Welcome';
    userName = '';
    /** Label of the shortcut which focuses the search. */
    shortcut = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘K' : 'Ctrl K';
    /** Product website, bottom left of the page : change both for a white-label build. */
    readonly siteUrl = 'https://apimaker.dev';
    readonly siteLabel = 'apimaker.dev';

    /** Every page of the dashboard in reading order : columns (large pages, then list), links, deprecated. */
    private ordered: IDashPage[] = [];

    @ViewChild('searchInput') searchInput?: ElementRef<HTMLInputElement>;
    @ViewChild('bento') bento?: ElementRef<HTMLElement>;

    constructor(
        public authCS: AuthCS<IUser>,
        public authS: AuthS,
        public generalCS: GeneralCS,
        public themeS: ThemeCS,
        private router: Router,
        private zone: NgZone,
        public tourS: TourStateS,
        /** A new version of the engine : the top bar checks, the dashboard marks Upgrade Engine. */
        public engineUpdateS: EngineUpdateS,
    ) {}

    ngOnInit(): void {
        this.generalCS.setNewTitle('Dashboard');
        this.buildGreeting();
        this.buildPanels();
        this.applyFilter();
    }

    ngAfterViewInit(): void {
        // The glow which follows the pointer only writes two CSS variables : no change detection needed.
        this.zone.runOutsideAngular(() => {
            this.bento?.nativeElement.addEventListener('pointermove', this.onPointerMove, { passive: true });
        });
    }

    ngOnDestroy(): void {
        this.bento?.nativeElement.removeEventListener('pointermove', this.onPointerMove);
    }

    private buildGreeting(): void {
        const hour = new Date().getHours();
        this.greeting = hour < 12 ? 'Good morning' : hour < 17 ? 'Good afternoon' : 'Good evening';
        this.userName = (this.authCS.gUser?.name || '').trim().split(/\s+/)[0];
    }

    /** Build the columns, the links and the deprecated row from the registry. */
    private buildPanels(): void {
        const pages = visiblePages({
            extensions: !!this.authS.backendSettings?.extensions,
            userType: this.authCS.gUser?.userType,
            supabase: supabaseShown(this.authS.backendSettings, this.authCS.getUserPath()),
        });
        const of = (section: EDashSection) => pages.filter((p) => dashSectionOf(p) === section);
        this.bands = dashBands(pages);
        if (!this.bands.some((band) => band.key === this.tab)) this.tab = this.bands[0]?.key ?? this.tab;
        this.resources = of(EDashSection.RESOURCES);
        this.deprecated = of(EDashSection.DEPRECATED);
        this.ordered = this.bands
            .reduce((all, band) => all.concat(band.tiles, band.more), <IDashPage[]>[])
            .concat(this.resources, this.deprecated);
    }

    /** Mark the pages matching the query. Without a query every page is at full strength. */
    applyFilter(): void {
        const q = this.query.trim();
        if (!q) {
            this.hits = null;
            this.hitList = [];
            this.activeHit = null;
            this.quietBands.clear();
            return;
        }
        this.hitList = this.ordered.filter((p) => matchesQuery(p, q));
        this.hits = new Set(this.hitList);
        // Enter opens the best answer (a page named as typed), ↑ / ↓ go from it in the order of the page
        this.activeHit = rankedMatches(this.hitList, q)[0] ?? null;
        this.quietBands = new Set(
            this.bands
                .filter((band) => !band.tiles.concat(band.more).some((p) => this.hits?.has(p)))
                .map((band) => band.key),
        );
    }

    clearFilter(): void {
        this.query = '';
        this.applyFilter();
        this.searchInput?.nativeElement.focus();
    }

    /** A search is on and this page does not match it. */
    isDim(page: IDashPage): boolean {
        return !!this.hits && !this.hits.has(page);
    }

    /** A search is on and no page of this column matches it. */
    isQuiet(band: IDashBand): boolean {
        return this.quietBands.has(band.key);
    }

    /** Text of the counter inside the search box. */
    get hitText(): string {
        const n = this.hitList.length;
        return n === 0 ? 'No page found' : n === 1 ? '1 page' : `${n} pages`;
    }

    /** Returns the light-mode (-light.svg) icon variant when the app is in light theme. */
    icon(path?: string): string {
        if (!path) return '';
        if (this.themeS.theme.value === EThemeType.LIGHT && path.endsWith('.svg')) {
            return path.replace(/\.svg$/, '-light.svg');
        }
        return path;
    }

    /**
     * Per-icon sizing class. The source SVGs have very different aspect ratios, so a single
     * square box with object-fit:contain makes wide icons look small and tall ones narrow.
     * These classes nudge the outliers so every icon reads at the same visual size.
     * The basename → class map is keyed on the icon filename (no registry edits needed).
     */
    iconSizeClass(path?: string): string {
        if (!path) return '';
        const name = path.split('/').pop()?.replace(/(-light)?\.svg$/, '') ?? '';
        // wide icons (aspect ≳ 1.1): widen so their height grows to the baseline
        const wide: Record<string, string> = {
            process_initializers: 'dash-ico--wide-xl', // 1.51
            'api-maker-deployment': 'dash-ico--wide-lg', // 1.26
            diagram: 'dash-ico--wide-md', // 1.12
            increment: 'dash-ico--wide-md', // 1.09
        };
        return wide[name] ?? '';
    }

    /** Navigate to a page (internal route or external href). */
    go(page: IDashPage): void {
        if (page.route) {
            this.router.navigateByUrl(page.route);
        } else if (page.href) {
            window.open(docsUrlWithTheme(page.href), '_blank');
        }
    }

    /**
     * Click on a page. Every entry is a real link, so "open in a new tab" (Cmd/Ctrl/Shift/middle click)
     * and external pages are left to the browser; a plain click on an internal page goes through the router.
     */
    open(page: IDashPage, e: MouseEvent): void {
        if (!page.route || e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
        e.preventDefault();
        this.router.navigateByUrl(page.route);
    }

    /** Keys of the search box : Enter opens the active match, ↑ / ↓ choose another one, Esc clears. */
    onSearchKeydown(e: KeyboardEvent): void {
        if (e.key === 'Enter' && this.activeHit) {
            e.preventDefault();
            this.go(this.activeHit);
        } else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && this.hitList.length) {
            e.preventDefault();
            const n = this.hitList.length;
            const at = this.activeHit ? this.hitList.indexOf(this.activeHit) : -1;
            this.activeHit = this.hitList[(at + (e.key === 'ArrowDown' ? 1 : -1) + n) % n];
        } else if (e.key === 'Escape' && this.query) {
            e.preventDefault();
            this.clearFilter();
        }
    }

    /**
     * Cmd/Ctrl+K focuses the search (no dialog). Typing anywhere on the page does the same,
     * so a page name can be typed straight away.
     */
    @HostListener('document:keydown', ['$event'])
    onKeydown(e: KeyboardEvent): void {
        const input = this.searchInput?.nativeElement;
        if (!input) return;
        if ((e.metaKey || e.ctrlKey) && (e.key === 'k' || e.key === 'K')) {
            e.preventDefault();
            input.focus();
            input.select();
            return;
        }
        const isCharacter = e.key.length === 1 && e.key !== ' ' && !e.metaKey && !e.ctrlKey && !e.altKey;
        if (isCharacter && !this.isTypingTarget(e.target) && !document.querySelector('.modal.show, .p-dialog-mask')) {
            // the focus moves before the browser inserts the character, so it lands in the search box
            input.focus();
        }
    }

    private isTypingTarget(target: EventTarget | null): boolean {
        const el = target instanceof HTMLElement ? target : null;
        return !!el && (el.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(el.tagName));
    }

    /** Place the glow of a column under the pointer (CSS reads --mx / --my). */
    private onPointerMove = (e: PointerEvent): void => {
        const panel = e.target instanceof Element ? e.target.closest<HTMLElement>('.dash-panel') : null;
        if (!panel) return;
        const box = panel.getBoundingClientRect();
        panel.style.setProperty('--mx', `${e.clientX - box.left}px`);
        panel.style.setProperty('--my', `${e.clientY - box.top}px`);
    };

    trackByLabel(_: number, page: IDashPage): string {
        return page.label;
    }

    trackByKey(_: number, band: IDashBand): string {
        return band.key;
    }
}
