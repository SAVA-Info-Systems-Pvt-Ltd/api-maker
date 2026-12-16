import { HttpClient } from '@angular/common/http';
import { ApplicationRef, ComponentRef, createComponent, EnvironmentInjector, Injectable } from '@angular/core';
import { NavigationEnd, Router } from '@angular/router';
import { Subscription } from 'rxjs';
import { IAPIResponse } from 'src/assets/schema-types/types';
import { environment } from '../../../environments/environment';
import { IBackendSettings, TInstalledBy } from '../../interfaces/shared/IBackendSettings';
import {
    choiceAfter,
    choiceWhenShown,
    hintIsFor,
    IHintChoice,
    readChoices,
    shouldShowHint,
    suggestsLaunchpad,
    THintAnswer,
    writeChoice,
} from '../../shared/c/launchpad-hint/launchpad-hint-rule';
import { AuthS } from './auth.s';

/** What the tour of Launchpad does for the top bar : it loads on first use. */
export interface ILaunchpadHintView {
    /** Shows the tour from its first slide. */
    show(): void;
}

/** How long the dashboard has to settle before the tour comes by itself. */
const SETTLE_MS = 900;

/**
 * The suggestion of API Maker Launchpad, for a server that Launchpad does not run (the install script, the Docker
 * image run by hand, npm, a folder of one's own). A short tour comes by itself on the dashboard, once a week at most,
 * to the root user and administrators. The user menu opens it at any time. Never on a server that Launchpad runs.
 */
@Injectable({ providedIn: 'root' })
export class LaunchpadHintS {
    /** How the server was installed. Unknown until the backend settings are read. */
    installedBy?: TInstalledBy;
    /** The person may see the tour. */
    private allowed = false;
    private person = '';
    private view?: Promise<ComponentRef<ILaunchpadHintView>>;
    private waiting?: Subscription;

    constructor(
        private http: HttpClient,
        private authS: AuthS,
        private router: Router,
        private appRef: ApplicationRef,
        private injector: EnvironmentInjector,
    ) {
    }

    /** The user menu offers the tour : a server that Launchpad does not run, and a person who runs servers. */
    get offered(): boolean {
        return this.allowed && suggestsLaunchpad(this.installedBy);
    }

    /**
     * After the sign in, once the product tour had its say : reads how the server was installed, then shows the tour
     * on the dashboard when it is time. `busy` says whether something else has the screen. Nothing here stops the panel.
     */
    async boot(at: { root: boolean; admin: boolean; person: string; busy: () => boolean }): Promise<void> {
        this.allowed = hintIsFor(at);
        this.person = at.person;
        if (!this.allowed) return;
        try {
            this.installedBy = (await this.backendSettings())?.installedBy;
        } catch (e) {
            return;
        }
        if (!suggestsLaunchpad(this.installedBy) || at.busy()) return;
        const tryNow = (): boolean => {
            if (!this.dueOn(this.router.url, false)) return false;
            // The dashboard draws first : the tour comes once it is on screen, if nothing else came meanwhile.
            setTimeout(() => {
                if (this.dueOn(this.router.url, at.busy() || this.dialogOnScreen())) this.showByItself().then();
            }, SETTLE_MS);
            return true;
        };
        if (tryNow()) return;
        this.waiting = this.router.events.subscribe((event) => {
            if (event instanceof NavigationEnd && tryNow()) this.stopWaiting();
        });
    }

    /** The tour, from the user menu. */
    async open(): Promise<void> {
        (await this.hostView()).instance.show();
    }

    /** How the person left the tour : kept in this browser. */
    answer(answer: THintAnswer): void {
        writeChoice(localStorage, this.person, choiceAfter(this.choice(), answer, Date.now()));
    }

    private async showByItself(): Promise<void> {
        this.stopWaiting();
        writeChoice(localStorage, this.person, choiceWhenShown(this.choice(), Date.now()));
        await this.open();
    }

    private dueOn(url: string, busy: boolean): boolean {
        return shouldShowHint(this.installedBy, this.choice(), {
            url,
            now: Date.now(),
            busy,
        });
    }

    private choice(): IHintChoice | undefined {
        return readChoices(localStorage)[this.person];
    }

    /** A dialog of the page, or of the product tour, is open. */
    private dialogOnScreen(): boolean {
        return !!document.querySelector('.modal.show, .tour-overlay, [data-test="lp-hint"]');
    }

    /** The settings an administrator's panel read at the sign in. The root user's panel asks for them here. */
    private async backendSettings(): Promise<IBackendSettings | undefined> {
        if (this.authS.backendSettings) return this.authS.backendSettings;
        const resp = await this.http.get<IAPIResponse<IBackendSettings>>(`${environment.BE_HOST_PORT_SITES}/instances/settings/backend-settings`).toPromise();
        return resp?.success ? resp.data : undefined;
    }

    private stopWaiting(): void {
        this.waiting?.unsubscribe();
        this.waiting = undefined;
    }

    /** The tour, loaded once and kept on the page. */
    private hostView(): Promise<ComponentRef<ILaunchpadHintView>> {
        this.view ||= import('../../shared/c/launchpad-hint/launchpad-hint.c').then(({ LaunchpadHintC }) => {
            const view = createComponent<ILaunchpadHintView>(LaunchpadHintC, { environmentInjector: this.injector });
            this.appRef.attachView(view.hostView);
            document.body.appendChild(view.location.nativeElement);
            return view;
        });
        return this.view;
    }
}
