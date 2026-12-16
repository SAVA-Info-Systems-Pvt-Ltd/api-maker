import { ApplicationRef, ComponentRef, createComponent, EnvironmentInjector, Injectable } from '@angular/core';
import { NavigationEnd, Router } from '@angular/router';
import { shouldAsk } from '../../shared/c/product-tour/tour-ask-rule';
import { ITourState } from '../../shared/c/product-tour/tour-types';
import { ProductTourS } from '../models/product-tour.s';

/** What the parts of the tour which load on first use do for the top bar. */
export interface ITourHost {
    /** The first question. */
    ask(): void;
    /** The tour dialog, on a step when one is named. */
    open(stepId?: string): void;
    /** A step goes on after a reload of the page. */
    resume(stepId: string): void;
    /** Explain mode on the page on screen. */
    explain(): void;
}

/** What a step on screen is noted under, in this tab (`tour-engine.s.ts` writes it). */
const RUNNING_STEP = 'am-tour-running-step';

/**
 * The state of the tour for the top bar : all of the tour which joins the main bundle. The dialogs, the coach and the
 * words load by `import()` on first use, so the panel starts as fast as it did.
 */
@Injectable({ providedIn: 'root' })
export class TourStateS {
    state: ITourState = {};
    /** The state was read : before that the icon shows no ring. */
    loaded = false;

    private host?: Promise<ComponentRef<ITourHost>>;

    constructor(
        private productTourS: ProductTourS,
        private appRef: ApplicationRef,
        private injector: EnvironmentInjector,
        private router: Router,
    ) {
    }

    /** The tour is on : the icon shows its ring. */
    get on(): boolean {
        return this.loaded && !this.state.off;
    }

    get percent(): number {
        return Math.round(this.state.percent || 0);
    }

    /** The dash of the ring, on a circle of a length of 100. */
    get ringDash(): string {
        return `${this.percent} 100`;
    }

    get tip(): string {
        return this.on ? `Product tour · ${this.percent} %` : 'Product tour';
    }

    /**
     * The tour has the screen in this page load : its first question comes, a step goes on, or a shared link opens it.
     * Other suggestions (the Launchpad tour) wait for the next load then.
     */
    holdsTheScreen(root: boolean): boolean {
        const asks = this.loaded && !!this.state.ask && !this.state.off && !root;
        return asks || !!sessionStorage.getItem(RUNNING_STEP) || new URLSearchParams(window.location.search).has('tour');
    }

    /**
     * After the sign in, once the Database Migration dialog had its say : reads the state, then asks the first question
     * when it is time, or opens the step a shared link names. Nothing here stops the panel : a failure leaves a plain icon.
     */
    async boot(at: { root: boolean; migrationOpen: boolean }): Promise<void> {
        try {
            const answer = await this.productTourS.state();
            this.state = answer.data?.productTour || {};
            this.loaded = true;
        } catch (e) {
            console.log(e);
            return;
        }
        const shared = new URLSearchParams(window.location.search).get('tour');
        const running = sessionStorage.getItem(RUNNING_STEP);
        if (shared) {
            this.open(shared).then();
        } else if (running && !this.state.off) {
            this.hostView().then((host) => host.instance.resume(running));
        } else if (this.state.ask) {
            this.askOnTheDashboard(at);
        }
    }

    /** Right after the form of the sign in the dashboard is not on screen yet : the question waits for it. */
    private askOnTheDashboard(at: { root: boolean; migrationOpen: boolean }): void {
        const askNow = () => shouldAsk(this.state, {
            root: at.root,
            url: this.router.url,
            migrationOpen: at.migrationOpen,
        });
        if (askNow()) {
            this.hostView().then((host) => host.instance.ask());
            return;
        }
        const waiting = this.router.events.subscribe((event) => {
            if (!(event instanceof NavigationEnd) || !askNow()) return;
            waiting.unsubscribe();
            this.hostView().then((host) => host.instance.ask());
        });
    }

    /** The tour dialog, on a step when one is named. */
    async open(stepId?: string): Promise<void> {
        (await this.hostView()).instance.open(stepId);
    }

    /** Explain mode on the page on screen. */
    async explain(): Promise<void> {
        (await this.hostView()).instance.explain();
    }

    /** Saves keys of the state, and keeps what the server says. A tick is never worth an error on screen. */
    async save(changes: ITourState): Promise<void> {
        this.state = {
            ...this.state,
            ...changes,
            steps: {
                ...this.state.steps,
                ...changes.steps,
            },
            dismissed: {
                ...this.state.dismissed,
                ...changes.dismissed,
            },
        };
        try {
            const answer = await this.productTourS.save(changes);
            if (answer.data?.productTour) this.state = answer.data.productTour;
        } catch (e) {
            console.log(e);
        }
    }

    /** The parts of the tour, loaded once and kept on the page : a step goes on across pages. */
    private hostView(): Promise<ComponentRef<ITourHost>> {
        this.host ||= import('../../shared/c/product-tour/tour-host.c').then(({ TourHostC }) => {
            const host = createComponent<ITourHost>(TourHostC, { environmentInjector: this.injector });
            this.appRef.attachView(host.hostView);
            document.body.appendChild(host.location.nativeElement);
            return host;
        });
        return this.host;
    }
}
