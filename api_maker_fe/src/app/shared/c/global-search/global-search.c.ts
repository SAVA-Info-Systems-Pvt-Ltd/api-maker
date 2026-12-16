import {
    AfterViewInit, ChangeDetectionStrategy, ChangeDetectorRef, Component, ElementRef,
    HostListener, OnDestroy, OnInit, ViewChild,
} from '@angular/core';
import { Router } from '@angular/router';
import { Subscription } from 'rxjs';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import { docsUrlWithTheme, ThemeCS } from '../../../../../common/app/services/theme-c.s';
import { EThemeType } from '../../../../../common/app/enums/EThemeType';
import { IUser } from '../../../interfaces/shared/models/IUser';
import { AuthS } from '../../../services/utils/auth.s';
import { EventCenterS } from '../../../services/utils/event-center.s';
import {
    DASH_SECTIONS, dashSectionOf, EDashSection, IDashPage, rankedMatches, visiblePages,
    supabaseShown,
} from '../../../modules/dashboard/am-welcome/page-registry';
import { dashBandNameOf, dashBands, TDashBand } from '../../../modules/dashboard/am-welcome/dash-bands';

/**
 * A group of results : a column of the dashboard (the menus of the top bar), in its colour, or the docs links and the
 * deprecated pages, which no column holds.
 */
interface IGroupedResults {
    title: string;
    faIcon: string;
    /** The column : the colour of its icon. */
    band?: TDashBand;
    pages: IDashPage[];
}

/** The section a page is shown in here, whose words find it ("testing" lists the Testing pages). */
const shownIn = (page: IDashPage): string => dashBandNameOf(page) ?? dashSectionOf(page);

/**
 * App-wide command palette. Opens on Cmd/Ctrl+K, searches every navigable page from the
 * shared DASH_PAGES registry, and jumps to the selected one. Keyboard: ↑/↓ to move,
 * Enter to go, Esc to close. Respects the same visibility guards as the dashboard tiles.
 * The results are grouped as the dashboard and the menus of the top bar : Development, Testing, Deployment, Security,
 * Maintenance (dash-bands.ts), then the docs links and the deprecated pages.
 */
@Component({
    selector: 'app-global-search',
    templateUrl: './global-search.c.html',
    styleUrls: ['./global-search.c.scss'],
    changeDetection: ChangeDetectionStrategy.OnPush,
})
export class GlobalSearchC implements OnInit, OnDestroy, AfterViewInit {
    open = false;
    query = '';
    /** Flat list of currently-matching pages, as they are shown, used for keyboard nav. */
    flat: IDashPage[] = [];
    /** The same list grouped by section, used for rendering. */
    grouped: IGroupedResults[] = [];
    activeIndex = 0;

    @ViewChild('searchInput') searchInput?: ElementRef<HTMLInputElement>;

    private openRequests?: Subscription;

    constructor(
        private router: Router,
        private cdr: ChangeDetectorRef,
        private authCS: AuthCS<IUser>,
        private authS: AuthS,
        private eventCenterS: EventCenterS,
        public themeS: ThemeCS,
    ) {}

    ngOnInit(): void {
        this.compute();
        // the search box of the top header opens the palette too
        this.openRequests = this.eventCenterS.globalSearch.open.subscribe(() => this.openPalette());
    }

    ngAfterViewInit(): void {}
    ngOnDestroy(): void { this.openRequests?.unsubscribe(); }

    get isLight(): boolean { return this.themeS.theme.value === EThemeType.LIGHT; }

    @HostListener('document:keydown', ['$event'])
    onGlobalKeydown(e: KeyboardEvent): void {
        // Cmd/Ctrl+K toggles the palette from anywhere — EXCEPT on the welcome
        // dashboard, which has its own in-page search that Cmd/Ctrl+K focuses.
        if ((e.metaKey || e.ctrlKey) && (e.key === 'k' || e.key === 'K')) {
            if (this.router.url.startsWith('/dashboard/welcome')) return;
            e.preventDefault();
            this.toggle();
            return;
        }
        if (!this.open) return;

        switch (e.key) {
        case 'Escape':
            e.preventDefault();
            this.close();
            break;
        case 'ArrowDown':
            e.preventDefault();
            this.move(1);
            break;
        case 'ArrowUp':
            e.preventDefault();
            this.move(-1);
            break;
        case 'Enter':
            e.preventDefault();
            this.go(this.flat[this.activeIndex]);
            break;
        default:
            break;
        }
    }

    toggle(): void { this.open ? this.close() : this.openPalette(); }

    openPalette(): void {
        this.open = true;
        this.query = '';
        this.activeIndex = 0;
        this.compute();
        this.cdr.markForCheck();
        // focus after the overlay renders
        setTimeout(() => this.searchInput?.nativeElement.focus(), 0);
    }

    close(): void {
        this.open = false;
        this.cdr.markForCheck();
    }

    onQueryChange(): void {
        this.activeIndex = 0;
        this.compute();
        this.cdr.markForCheck();
    }

    /** Recompute results from the registry honouring visibility guards + the query. */
    private compute(): void {
        const ctx = {
            extensions: !!this.authS.backendSettings?.extensions,
            userType: this.authCS.gUser?.userType,
            supabase: supabaseShown(this.authS.backendSettings, this.authCS.getUserPath()),
        };
        const visible = visiblePages(ctx);
        // The best answers first : a page named as typed before one which only names it among its keywords
        const matching = rankedMatches(visible, this.query, shownIn);
        const typed = !!this.query.trim();

        // The columns of the dashboard, their pages in its order ; then what no column holds
        const groups: IGroupedResults[] = dashBands(visible).map((band) => ({
            title: band.name,
            faIcon: band.faIcon,
            band: band.key,
            pages: band.tiles.concat(band.more),
        }));
        for (const section of [EDashSection.RESOURCES, EDashSection.DEPRECATED]) {
            groups.push({
                title: section,
                faIcon: DASH_SECTIONS.find((s) => s.key === section)?.faIcon || '',
                pages: visible.filter((p) => dashSectionOf(p) === section),
            });
        }
        // a query keeps the order of the best answers inside a group, none the order of the dashboard
        this.grouped = groups
            .map((g) => ({
                ...g,
                pages: typed ? matching.filter((p) => g.pages.includes(p)) : g.pages.filter((p) => matching.includes(p)),
            }))
            .filter((g) => g.pages.length > 0);
        // While a query is typed, the group of the best answer comes first, so Enter opens it ; without one, the
        // groups keep the order of the dashboard
        if (this.query.trim()) this.grouped.sort((a, b) => matching.indexOf(a.pages[0]) - matching.indexOf(b.pages[0]));
        // ↑/↓ walk the rows in the order they are shown : deprecated pages come last, whatever their place in the registry
        this.flat = this.grouped.reduce((all, g) => all.concat(g.pages), <IDashPage[]>[]);
    }

    /** Index of a page within the flat list (used for active-row highlighting in the template). */
    indexOf(page: IDashPage): number { return this.flat.indexOf(page); }

    private move(delta: number): void {
        const n = this.flat.length;
        if (!n) return;
        this.activeIndex = (this.activeIndex + delta + n) % n;
        this.cdr.markForCheck();
        // keep the active row in view
        setTimeout(() => {
            const el = document.querySelector('.gs-row.active');
            el?.scrollIntoView({ block: 'nearest' });
        }, 0);
    }

    setActive(i: number): void { this.activeIndex = i; this.cdr.markForCheck(); }

    go(page?: IDashPage): void {
        if (!page) return;
        this.close();
        if (page.href) {
            window.open(docsUrlWithTheme(page.href), '_blank');
        } else if (page.route) {
            this.router.navigateByUrl(page.route);
        }
    }

    /** Light/dark icon variant, mirroring the dashboard's icon() helper. */
    iconSrc(page: IDashPage): string | undefined {
        if (!page.icon) return undefined;
        if (this.isLight && page.icon.endsWith('.svg')) return page.icon.replace(/\.svg$/, '-light.svg');
        return page.icon;
    }

    trackByLabel(_: number, p: IDashPage): string { return p.label; }
}
