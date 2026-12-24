import { AfterViewInit, Component, ElementRef, EventEmitter, HostListener, NgZone, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { NavigationEnd, Router } from '@angular/router';
import { EFormAction } from 'common/app/enums/EFormAction';
import { EThemeType } from 'common/app/enums/EThemeType';
import { ThemeCS } from 'common/app/services/theme-c.s';
import { ConfirmationService } from 'primeng/api';
import { Subscription } from 'rxjs';
import { EUserType } from 'src/app/enums/shared/EUserType';
import { ConstantsS } from 'src/app/services/utils/constants.s';
import { NavigationS } from 'src/app/services/utils/navigation.s';
import { SystemLogsModelC } from '../../../../../common/app/components/system-logs/system-logs-model/system-logs-model.c';
import { EFormMode } from '../../../../../common/app/enums/EFormMode';
import { IFormDataInstance } from '../../../../../common/app/enums/IFormDataInstance';
import { AuthCS } from '../../../../../common/app/services/auth-c.s';
import {
    detailOf,
    ILocalClientPresence,
    initialsOf,
    nameOf,
    newcomers,
    runOfClient,
    sinceOf,
    summaryOf,
} from '../../../../../common/app/services/local-clients';
import { EventCenterCS } from '../../../../../common/app/services/event-center-c.s';
import { GeneralCS } from '../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { environment } from '../../../../environments/environment';
import { ENavigationMenu } from '../../../enums/shared/ENavigationMenu';
import { ISecret } from '../../../interfaces/shared/models/ISecret';
import { IUser } from '../../../interfaces/shared/models/IUser';
import {
    dashSectionOf,
    EDashSection,
    IDashPage,
    pageOfUrl,
    visiblePages,
    supabaseShown,
} from '../../../modules/dashboard/am-welcome/page-registry';
import { DatabasesMigrationS } from '../../../services/models/databases-migration.s';
import { InstanceS } from '../../../services/models/instance.s';
import { AppearanceS } from '../../../services/utils/appearance.s';
import { APPEARANCE_EVENT } from '../../appearance/appearance-dom';
import { AuthS } from '../../../services/utils/auth.s';
import { EngineUpdateS } from '../../../services/utils/engine-update.s';
import { EventCenterS } from '../../../services/utils/event-center.s';
import { LaunchpadHintS } from '../../../services/utils/launchpad-hint.s';
import { TourStateS } from '../../../services/utils/product-tour.s';
import { isExplainKey } from '../product-tour/tour-ask-rule';
import { personKey } from '../launchpad-hint/launchpad-hint-rule';
import { ConsoleLogsViewModelC } from '../console-logs-view-model/console-logs-view-model.c';
import { GitPullMigrationScriptModelC } from '../git-pull-migration-script-model/git-pull-migration-script-model.c';
import { SecManFormC } from '../sec-man-form/sec-man-form.c';
import { bandMenus, IHeaderMenu, ROOT_MENUS } from './header-menus';

declare let show_loading: Function;
declare let hide_loading: Function;

@Component({
    selector: 'app-header',
    templateUrl: './header.c.html',
    styleUrls: ['./header.c.scss'],
})
export class HeaderC implements OnInit, AfterViewInit, OnDestroy {
    EUserType = EUserType;
    EThemeType = EThemeType;
    ENavigationMenu = ENavigationMenu;
    MAX_USER_NAME_LENGTH = 16;
    BE_HOST_PORT: string = environment.BE_HOST_PORT;
    DOCS_HOST_PORT: string = environment.DOCS_HOST_PORT;
    version = '';

    /** Menus of the bar, left to right : the five columns of the dashboard. Empty on the dashboard : there the columns of the page are the menu. */
    menus: IHeaderMenu[] = [];
    /** Links which leave the admin panel (docs, videos) : the "Docs & Learning" menu. */
    resources: IDashPage[] = [];
    /** The page on screen, and the menu it belongs to : the button of that menu is filled, the page is marked inside the menu. */
    activePage?: IDashPage;
    activeMenu?: IHeaderMenu;
    /** Key of the open menu : the name of a section, 'help' or 'user'. */
    openKey: string | null = null;
    /** The open menu took the place of another one : it shows at once, without its entrance. */
    switched = false;
    /** Page of the list of the open menu under the pointer or the focus : the foot of the list says what it is for. */
    hint?: IDashPage;
    isRoot = false;
    /** Admin or developer : the search and the tools of the bar (logs, git, docs) are theirs. */
    isAdmin = false;
    /** Highlight which glides under the pointer from one menu button to the next. */
    glide = {
        x: 0,
        w: 0,
        on: false,
        live: false,
        accent: '',
    };

    /**
     * Where the open menu hangs from : the left edge and the centre of its button inside the menu row, and the left edge
     * of that row in the window. The menu opens under its button, the chip of its head under the chip of the button.
     */
    drop = {
        left: 0,
        x: 0,
        row: 0,
    };

    /**
     * The local clients which sync the account : every developer who runs the local client with its sync token. The bar
     * shows them while one is connected, as a team when several are ; a newcomer makes the button ring for a moment.
     */
    localClients: ILocalClientPresence[] = [];
    localClientsRing = false;
    /** The moment the times of the local clients are counted from : when their menu opened. */
    localClientsNow = Date.now();
    private localClientsSub?: Subscription;
    private ringTimer?: ReturnType<typeof setTimeout>;

    /** Label of the shortcut which opens the page search. */
    shortcut = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘K' : 'Ctrl K';

    @ViewChild('gitPullMigrationScriptModelC') gitPullMigrationScriptModelC: GitPullMigrationScriptModelC;
    @ViewChild('secManFormC') secManFormC: SecManFormC;
    @ViewChild('systemLogsModelC') systemLogsModelC: SystemLogsModelC;
    @ViewChild('consoleLogsViewModelC') consoleLogsViewModelC: ConsoleLogsViewModelC;
    @ViewChild('bar') bar?: ElementRef<HTMLElement>;

    dataSecretForm: IFormDataInstance<ISecret> = {
        mode: EFormMode.ADD,
        eventChannel: new EventEmitter(),
        formData: undefined,
    };

    private navigations?: Subscription;
    /** Every page a URL can belong to : the visible ones, deprecated included. */
    private pages: IDashPage[] = [];

    constructor(
        public authCS: AuthCS<IUser>,
        public authS: AuthS,
        public router: Router,
        public navigationS: NavigationS,
        public eventCenterCS: EventCenterCS,
        public eventCenterS: EventCenterS,
        public constantsS: ConstantsS,
        public themeS: ThemeCS,
        private confirmationService: ConfirmationService,
        private instanceS: InstanceS,
        private generalCS: GeneralCS,
        private dbMigrationS: DatabasesMigrationS,
        private notificationCS: NotificationCS,
        private host: ElementRef<HTMLElement>,
        private zone: NgZone,
        public tourS: TourStateS,
        public engineUpdateS: EngineUpdateS,
        public launchpadHintS: LaunchpadHintS,
        public appearanceS: AppearanceS,
    ) {
        this.eventCenterS.headerC = this;
        this.eventCenterCS.headerC = this;
        this.version = environment.VERSION;
    }

    async ngOnInit() {
        // How the person chose to see the panel : the light or dark mode, colours, font and size, from any browser.
        this.appearanceS.load().then();
        this.refresh();
        this.navigations = this.router.events.subscribe((e) => {
            if (!(e instanceof NavigationEnd)) return;
            this.close();
            this.refresh();
        });
        this.localClientsSub = this.eventCenterCS.localClients.subscribe((clients) => this.onLocalClients(clients));
        await this.showDataMigrationModal().catch((e) => console.log(e));
        // The question of the tour waits for the dialog above : when it opens, the question comes at the next load.
        const migrationOpen = this.remainMigrationList?.length > 0;
        this.tourS.boot({
            root: this.isRoot,
            migrationOpen,
        }).then(() => this.bootLaunchpadHint(migrationOpen));
    }

    ngAfterViewInit(): void {
        // The light which follows the pointer along the bar only writes one CSS variable : no change detection needed.
        this.zone.runOutsideAngular(() => {
            this.bar?.nativeElement.addEventListener('pointermove', this.onPointerMove, { passive: true });
            this.watchTheFit();
        });
    }

    ngOnDestroy(): void {
        this.navigations?.unsubscribe();
        this.localClientsSub?.unsubscribe();
        clearTimeout(this.ringTimer);
        this.bar?.nativeElement.removeEventListener('pointermove', this.onPointerMove);
        if (this.fitWatchers.length) {
            this.fitWatchers.forEach((watcher) => watcher.disconnect());
            window.removeEventListener(APPEARANCE_EVENT, this.fitSoon);
            document.fonts?.removeEventListener?.('loadingdone', this.fitSoon);
            cancelAnimationFrame(this.fitFrame);
        }
    }

    /**
     * The bar never wraps : the window sizes of header.c.scss shed what matters least. Their widths were measured for
     * the text of the panel as it comes ; a larger text or a wider font (Appearance page), or more chips in the dock,
     * need the room sooner. The bar measures whether its content fits, and takes as many of those steps as it needs
     * (`.hdr--fit-<n>`). With nothing more to fit, it takes none : the window sizes alone, as before.
     */
    private fitWatchers: { disconnect(): void }[] = [];
    private fitFrame = 0;

    private watchTheFit(): void {
        const bar = this.bar?.nativeElement;
        if (!bar) return;
        if ('ResizeObserver' in window) {
            const sizes = new ResizeObserver(this.fitSoon);
            sizes.observe(bar);
            this.fitWatchers.push(sizes);
        }
        // What the bar holds : menus, chips of the dock, the name of the person (not the classes it gets here).
        const contents = new MutationObserver(this.fitSoon);
        contents.observe(bar, { childList: true, subtree: true, characterData: true });
        this.fitWatchers.push(contents);
        // Nothing to undo when the bar was never watched (ngOnDestroy).
        window.addEventListener(APPEARANCE_EVENT, this.fitSoon);
        // A font of the Appearance page arrives after it is picked : its letters have their own widths.
        document.fonts?.ready.then(this.fitSoon);
        document.fonts?.addEventListener?.('loadingdone', this.fitSoon);
        this.fitSoon();
    }

    private fitSoon = (): void => {
        if (!this.fitFrame) this.fitFrame = requestAnimationFrame(this.fitTheBar);
    };

    /** The fewest steps with which every part of the bar is inside it. */
    private fitTheBar = (): void => {
        this.fitFrame = 0;
        const bar = this.bar?.nativeElement;
        if (!bar) return;
        const take = (steps: number) => {
            for (let step = 1; step <= 5; step++) bar.classList.toggle(`hdr--fit-${step}`, step === steps);
        };
        const overflows = () => {
            const box = bar.getBoundingClientRect();
            const end = box.right - parseFloat(getComputedStyle(bar).paddingRight || '0');
            return Array.from(bar.children).some((part) => {
                if (getComputedStyle(part).position === 'absolute') return false;
                const edge = part.getBoundingClientRect();
                return edge.width > 0 && edge.right > end + 0.5;
            });
        };
        let steps = 0;
        take(steps);
        while (steps < 5 && overflows()) take(++steps);
    };

    /**
     * The tour of API Maker Launchpad, for a server that Launchpad does not run : after the product tour, never in the
     * same page load as its question, a step of it, or the Database Migration dialog.
     */
    private bootLaunchpadHint(migrationOpen: boolean): void {
        const userType = this.authCS.gUser?.userType;
        this.launchpadHintS.boot({
            root: userType === EUserType.ROOT,
            admin: userType === EUserType.ADMIN,
            person: personKey(this.authCS.gUser),
            busy: () => migrationOpen || this.remainMigrationList?.length > 0 || this.tourS.holdsTheScreen(this.isRoot),
        }).catch((e) => console.log(e));
    }

    /** The tour of Launchpad, from the user menu. */
    openLaunchpadHint(): void {
        this.close();
        this.launchpadHintS.open().then();
    }

    /** Menus, links and the marked page for the user and the URL of the moment. */
    private refresh(): void {
        const userType = this.authCS.gUser?.userType;
        const path = this.router.url.split(/[?#]/)[0];
        this.isRoot = userType === EUserType.ROOT;
        this.isAdmin = userType === EUserType.ADMIN || userType === EUserType.DEVELOPER;
        // Who can open Upgrade Engine hears of a new version : the check starts once, at the first page of a session.
        if (this.isAdmin) this.engineUpdateS.start();

        let menus: IHeaderMenu[] = [];
        if (this.isRoot) {
            menus = ROOT_MENUS;
            this.pages = ROOT_MENUS.reduce((all, m) => all.concat(m.tiles, m.more), <IDashPage[]>[]);
            this.resources = [];
        } else if (this.isAdmin) {
            this.pages = visiblePages({
                extensions: !!this.authS.backendSettings?.extensions,
                userType,
                supabase: supabaseShown(this.authS.backendSettings, this.authCS.getUserPath()),
            });
            menus = bandMenus(this.pages);
            this.resources = this.pages.filter((p) => dashSectionOf(p) === EDashSection.RESOURCES);
        }
        // on its dashboard the user picks a page from the dashboard itself
        const onHome = path === (this.isRoot ? '/dashboard/root' : '/dashboard/welcome');
        this.menus = onHome ? [] : menus;
        this.activePage = onHome ? undefined : pageOfUrl(path, this.pages);
        this.activeMenu = this.activePage
            ? this.menus.find((m) => m.tiles.includes(this.activePage) || m.more.includes(this.activePage))
            : undefined;
    }

    get dark(): boolean {
        return this.themeS.theme.value === EThemeType.DARK;
    }

    get userName(): string {
        return (this.authCS.gUser?.name || '').substr(0, this.MAX_USER_NAME_LENGTH);
    }

    /** Letters of the avatar : the first letters of the first two words of the name. */
    get initials(): string {
        const words = (this.authCS.gUser?.name || '').trim().split(/\s+/).filter(Boolean);
        return words.slice(0, 2).map((w) => w[0]).join('').toUpperCase() || '?';
    }

    /** What the hinted page of the list is for. A large page shows its own description. */
    get hintText(): string | undefined {
        return this.hint?.description;
    }

    get roleLabel(): string {
        switch (this.authCS.gUser?.userType) {
        case EUserType.ROOT:
            return 'Root';
        case EUserType.DEVELOPER:
            return 'Developer';
        default:
            return 'Admin';
        }
    }

    // ---- Local clients ----

    /** Who syncs the account now : a local client which comes while others are there makes the button ring. */
    onLocalClients(clients: ILocalClientPresence[]): void {
        const came = this.localClients.length > 0 && newcomers(this.localClients, clients).length > 0;
        this.localClients = clients;
        this.localClientsNow = Date.now();
        if (came) {
            this.localClientsRing = false;
            clearTimeout(this.ringTimer);
            // A frame later, so that the ring starts again when it was ringing.
            setTimeout(() => {
                this.localClientsRing = true;
                this.ringTimer = setTimeout(() => (this.localClientsRing = false), 2400);
            });
        }
        if (!clients.length && this.openKey === 'clients') this.close();
    }

    /** The menu of the local clients : their times are counted from now. */
    toggleLocalClients(): void {
        this.localClientsNow = Date.now();
        this.toggle('clients');
    }

    get localClientsTip(): string {
        return summaryOf(this.localClients);
    }

    nameOfClient = nameOf;
    initialsOfClient = initialsOf;
    detailOfClient = detailOf;
    runOfClient = runOfClient;

    sinceOfClient(client: ILocalClientPresence): string {
        return sinceOf(client, this.localClientsNow);
    }

    trackByClient(_: number, client: ILocalClientPresence): string {
        return client.id;
    }

    // ---- Menus : open, close, hover ----

    /** Click on a menu button. */
    toggle(key: string): void {
        if (this.openKey === key) {
            this.close();
        } else {
            this.openMenu(key);
        }
    }

    openMenu(key: string): void {
        if (this.openKey === key) return;
        // the settings which decide the pages (extensions) may have arrived after the last navigation
        if (!this.openKey) this.refresh();
        this.switched = !!this.openKey && this.isSection(this.openKey) && this.isSection(key);
        this.openKey = key;
        this.hint = undefined;
        const btn = this.menuButton(key);
        if (btn && this.isSection(key)) {
            this.drop = {
                left: btn.offsetLeft,
                x: btn.offsetLeft + btn.offsetWidth / 2,
                row: btn.offsetParent?.getBoundingClientRect().left ?? 0,
            };
            this.placeGlide(btn, this.menus.find((m) => m.key === key)?.accent);
        }
    }

    /** Close the open menu. `refocus` hands the focus back to its button (keyboard). */
    close(refocus = false): void {
        if (!this.openKey) return;
        const btn = refocus ? this.menuButton(this.openKey) : null;
        this.openKey = null;
        this.switched = false;
        this.hint = undefined;
        if (!this.host.nativeElement.querySelector('.hdr-nav:hover')) this.hideGlide();
        btn?.focus();
    }

    /** The pointer came over a menu button : the highlight glides to it, and an open menu makes way for this one. */
    onNavEnter(menu: IHeaderMenu, btn: HTMLElement): void {
        this.placeGlide(btn, menu.accent);
        if (this.openKey && this.isSection(this.openKey) && this.openKey !== menu.key) this.openMenu(menu.key);
    }

    /** The pointer left the menu row : the highlight goes back to the open menu, or away. */
    onNavLeave(): void {
        const open = this.openKey ? this.menus.find((m) => m.key === this.openKey) : undefined;
        const btn = open ? this.menuButton(open.key) : null;
        if (btn) {
            this.placeGlide(btn, open.accent);
        } else {
            this.hideGlide();
        }
    }

    private isSection(key: string): boolean {
        return this.menus.some((m) => m.key === key);
    }

    private menuButton(key: string): HTMLElement | null {
        const buttons = Array.from(this.host.nativeElement.querySelectorAll<HTMLElement>('[data-menu]'));
        return buttons.find((b) => b.getAttribute('data-menu') === key) ?? null;
    }

    private placeGlide(btn: HTMLElement, accent?: string): void {
        const wasOn = this.glide.on;
        this.glide = {
            x: btn.offsetLeft,
            w: btn.offsetWidth,
            on: true,
            live: wasOn,
            accent: accent || '',
        };
        // it appears in place, and slides only from then on
        if (!wasOn) setTimeout(() => (this.glide.live = this.glide.on), 30);
    }

    private hideGlide(): void {
        this.glide.on = false;
        this.glide.live = false;
    }

    /**
     * Click on a page of a menu. Every entry is a real link, so "open in a new tab" (Cmd/Ctrl/Shift/middle click)
     * and external pages are left to the browser; a plain click on an internal page goes through the router.
     */
    openPage(page: IDashPage, e: MouseEvent): void {
        this.close();
        if (!page.route || e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return;
        e.preventDefault();
        this.router.navigateByUrl(page.route);
    }

    /** The Cmd/Ctrl+K page search. */
    openSearch(): void {
        this.close();
        this.eventCenterS.globalSearch.open.next();
    }

    /** A click anywhere outside the open menu closes it (a click inside a Monaco editor is repeated on its iframe, so it counts too). */
    @HostListener('document:click', ['$event'])
    onDocumentClick(e: MouseEvent): void {
        if (!this.openKey) return;
        const open = this.host.nativeElement.querySelector('.is-open');
        if (!open || !(e.target instanceof Node) || !open.contains(e.target)) this.close();
    }

    @HostListener('document:keydown.escape')
    onEscape(): void {
        this.close(!!this.host.nativeElement.querySelector('.is-open:focus-within'));
    }

    /** The ? key turns Explain mode on and off, on every page. */
    @HostListener('document:keydown', ['$event'])
    onExplainKey(e: KeyboardEvent): void {
        if (!isExplainKey(e)) return;
        e.preventDefault();
        this.tourS.explain().then();
    }

    /** The focus left the open menu for another control (Tab) : the menu closes. */
    onFocusOut(e: FocusEvent): void {
        const wrap = e.currentTarget instanceof HTMLElement ? e.currentTarget : null;
        if (!this.openKey || !wrap?.classList.contains('is-open')) return;
        if (e.relatedTarget instanceof Node && !wrap.contains(e.relatedTarget)) this.close();
    }

    /**
     * Keys of the bar. On a menu button : ↓ opens it and goes to its first page, ← / → go to the next button.
     * Inside a menu : ← / → walk the pages in reading order, ↑ / ↓ go to the row above / below, Home / End.
     */
    onKeydown(e: KeyboardEvent): void {
        const target = e.target instanceof HTMLElement ? e.target : null;
        if (!target || e.metaKey || e.ctrlKey || e.altKey) return;
        const btn = target.closest<HTMLElement>('[data-menu]');
        if (btn) {
            const key = btn.getAttribute('data-menu');
            if (e.key === 'ArrowDown') {
                e.preventDefault();
                this.openMenu(key);
                setTimeout(() => this.menuItems()[0]?.focus());
            } else if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && this.isSection(key)) {
                e.preventDefault();
                const at = this.menus.findIndex((m) => m.key === key);
                const next = this.menus[(at + (e.key === 'ArrowRight' ? 1 : -1) + this.menus.length) % this.menus.length];
                const wasOpen = !!this.openKey;
                this.menuButton(next.key)?.focus();
                if (wasOpen) this.openMenu(next.key);
            }
            return;
        }
        const items = this.menuItems();
        const at = items.indexOf(target.closest<HTMLElement>('[data-item]'));
        if (at < 0) return;
        let to: HTMLElement | undefined;
        switch (e.key) {
        case 'ArrowRight':
            to = items[(at + 1) % items.length];
            break;
        case 'ArrowLeft':
            to = items[(at - 1 + items.length) % items.length];
            break;
        case 'ArrowDown':
        case 'ArrowUp':
            to = this.itemInRow(items, items[at], e.key === 'ArrowDown');
            break;
        case 'Home':
            to = items[0];
            break;
        case 'End':
            to = items[items.length - 1];
            break;
        default:
            return;
        }
        e.preventDefault();
        to?.focus();
    }

    /** The pages (and actions) of the open menu, in reading order. */
    private menuItems(): HTMLElement[] {
        return Array.from(this.host.nativeElement.querySelectorAll<HTMLElement>('.is-open [data-item]'));
    }

    /** The entry of the next row down (or up) which sits closest under (or over) `from`. */
    private itemInRow(items: HTMLElement[], from: HTMLElement, down: boolean): HTMLElement | undefined {
        const box = this.placeInMenu(from);
        const centre = box.left + box.width / 2;
        let best: HTMLElement | undefined;
        let bestScore = Infinity;
        for (const item of items) {
            const b = this.placeInMenu(item);
            const rowGap = down ? b.top - (box.top + box.height) : box.top - (b.top + b.height);
            if (item === from || rowGap < -1) continue;
            // the nearest row first, then the entry nearest to the centre of the current one
            const score = rowGap * 1000 + Math.abs(b.left + b.width / 2 - centre);
            if (score < bestScore) {
                bestScore = score;
                best = item;
            }
        }
        return best;
    }

    /** Where an entry lies inside its menu. Layout values : the entrance of a menu moves its entries, their place does not change. */
    private placeInMenu(el: HTMLElement): { left: number; top: number; width: number; height: number } {
        let left = 0;
        let top = 0;
        for (let at: HTMLElement | null = el; at && !at.matches('.hdr-menu, .hdr-pop'); at = <HTMLElement | null>at.offsetParent) {
            left += at.offsetLeft;
            top += at.offsetTop;
        }
        return {
            left,
            top,
            width: el.offsetWidth,
            height: el.offsetHeight,
        };
    }

    /** Place the light of the bar under the pointer (CSS reads --mx). */
    private onPointerMove = (e: PointerEvent): void => {
        const bar = this.bar?.nativeElement;
        if (bar) bar.style.setProperty('--mx', `${e.clientX - bar.getBoundingClientRect().left}px`);
    };

    trackByKey(_: number, menu: IHeaderMenu): string {
        return menu.key;
    }

    trackByLabel(_: number, page: IDashPage): string {
        return page.label;
    }

    logoClick() {
        this.close();
        if (this.authCS.gUser) {
            this.navigationS.gotoDashboard();
        } else {
            this.router.navigate(['/']);
        }
    }

    applyLightTheme() {
        this.themeS.setTheme(EThemeType.LIGHT);
    }

    applyDarkTheme() {
        this.themeS.setTheme(EThemeType.DARK);
    }

    /** The other theme, saved as the mode of the person (the Appearance page shows it, with System). */
    toggleTheme() {
        this.appearanceS.toggleTheme();
    }

    openUserInfoModal() {
        this.eventCenterCS.userInfo.next({
            action: EFormAction.OPEN_FORM_IN_EDIT_MODE,
            data: this.authCS.gUser,
        });
    }

    openMfaSettingsModal() {
        this.eventCenterCS.mfaSettings.next({
            action: EFormAction.OPEN_FORM_IN_EDIT_MODE,
            data: this.authCS.gUser,
        });
    }

    openLocalClientSyncTokenModal() {
        this.eventCenterCS.localClientSyncToken.next({
            action: EFormAction.OPEN_FORM_IN_EDIT_MODE,
            data: this.authCS.gUser,
        });
    }

    restartAllProcess() {
        this.confirmationService.confirm({
            message: this.constantsS.header.restartAllProcessesConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                await this.instanceS.restartAPICallAndUILoadingAndReloadPage();
            },
        });
    }

    restartAllSandbox() {
        this.confirmationService.confirm({
            message: this.constantsS.header.restartAllSandboxesConfirm,
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                const res = await this.instanceS.restartAllSandbox();
                this.notificationCS.showSuccess('Your sandboxes are removed : they start again with the next requests.');
            },
        });
    }

    remainMigrationList;

    async showDataMigrationModal() {
        this.remainMigrationList = await this.dbMigrationS.listOfRemainDataMigration();
        setTimeout(() => {
            if (this.remainMigrationList.length > 0) this.gitPullMigrationScriptModelC.showModal(this.remainMigrationList);
        }, 100);
    }

    showSystemLogsModal(defaultSelect?: any) {
        this.systemLogsModelC.showModal(defaultSelect);
    }

    openConsoleLogsViewModel() {
        this.consoleLogsViewModelC.showModal();
    }
}
