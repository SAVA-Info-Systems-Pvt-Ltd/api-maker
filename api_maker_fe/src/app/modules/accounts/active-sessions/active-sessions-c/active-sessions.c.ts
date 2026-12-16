import { Component, OnDestroy, OnInit } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { AuthCS } from 'common/app/services/auth-c.s';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { IUserSession, IUserSessionPerson, IUserSessionsPage } from '../../../../interfaces/shared/models/IUserSession';
import { UserSessionsS } from '../../../../services/models/user-sessions.s';
import {
    agoText,
    browserIcon,
    dateText,
    deviceIcon,
    deviceText,
    filtering,
    inText,
    ISessionMark,
    ISessionRow,
    ISessionsSummary,
    marks,
    mayEndEveryOne,
    methodText,
    networkText,
    othersOfMine,
    peopleOptions,
    personOf,
    reasonText,
    roleText,
    rowsOf,
    showsPeople,
    standing,
    stands,
    summary,
    tabsText,
} from '../active-sessions-logic';

/** The reason the login page shows after a sign out the person did not ask for here (`AuthCS.logout`). */
export const SIGNED_OUT_HERE = 'You signed out this session.';

/** How often the page reads the sessions again : a tab closed somewhere shows here within it. */
export const RELOAD_EVERY = 10_000;

/**
 * Active Sessions : every place the person is signed in (the root user : every person ; an admin : its account),
 * each with its device, where it came from, when it was used, and when its tokens run out. Two tabs : the active
 * sessions, which have a tab of the panel open (with how many), and the inactive ones : the ones with no tab open,
 * which still stand and can be signed out, and the ones which ended or ran out in the last days, with why. A session
 * signed out here ends at once on every server (`/api/sites/users/sessions…`).
 */
@Component({
    selector: 'app-active-sessions',
    templateUrl: './active-sessions.c.html',
    styleUrls: ['./active-sessions.c.scss'],
})
export class ActiveSessionsC implements OnInit, OnDestroy {
    page: IUserSessionsPage | null = null;
    loading = false;
    loadError = '';
    tab: 'active' | 'inactive' = 'active';
    /** The person of the filter : every one when empty. The server reads their sessions. */
    person = '';
    /** Whether a column filter of the table holds a value (the empty row then says so). */
    filtered = false;
    /** The column filters of the table : every field from the start (PrimeNG fills only the missing ones). */
    filters: Record<string, { value: any; matchMode: string }> = {
        findDevice: { value: null, matchMode: 'contains' },
        findIp: { value: null, matchMode: 'contains' },
    };
    now = Date.now();
    /** The session, or the person, whose end is under way. */
    busy = '';
    /** The rows of the tab : the same objects as the page holds. The column filters of the table narrow them. */
    rows: ISessionRow[] = [];
    people: { label: string; value: string }[] = [];
    numbers: ISessionsSummary = summary(null);
    private marks = new Map<string, ISessionMark[]>();
    private timer: any = null;

    readonly agoText = agoText;
    readonly browserIcon = browserIcon;
    readonly dateText = dateText;
    readonly deviceIcon = deviceIcon;
    readonly deviceText = deviceText;
    readonly inText = inText;
    readonly methodText = methodText;
    readonly networkText = networkText;
    readonly reasonText = reasonText;
    readonly roleText = roleText;
    readonly stands = stands;
    readonly tabsText = tabsText;

    constructor(
        private sessionsS: UserSessionsS,
        private authCS: AuthCS<IUser>,
        private notificationCS: NotificationCS,
        private generalCS: GeneralCS,
        private confirmationService: ConfirmationService,
    ) {
    }

    ngOnInit() {
        this.generalCS.setNewTitle('Active Sessions');
        this.load();
        // A tab opened or closed somewhere, and what « last active » says : the page reads the sessions again, without
        // a spinner, while it is in sight.
        this.timer = setInterval(() => {
            if (typeof document !== 'undefined' && document.hidden) return;
            this.load(true);
        }, RELOAD_EVERY);
    }

    ngOnDestroy() {
        if (this.timer) clearInterval(this.timer);
        this.timer = null;
    }

    get showsPeople(): boolean {
        return showsPeople(this.page);
    }

    get scopeText(): string {
        switch (this.page?.scope) {
            case 'all':
                return 'Every person of this server';
            case 'account':
                return 'You and the developers of your account';
            default:
                return 'Your own sessions';
        }
    }

    get scopeIcon(): string {
        switch (this.page?.scope) {
            case 'all':
                return 'fa-globe';
            case 'account':
                return 'fa-users';
            default:
                return 'fa-user';
        }
    }

    /** How many other sessions the reader has : what « Sign out other sessions » ends. */
    get otherSessions(): number {
        return othersOfMine(this.page);
    }

    /** The person of the filter. */
    get chosen(): IUserSessionPerson | undefined {
        return personOf(this.page, this.person);
    }

    get chosenIsMe(): boolean {
        return !!this.chosen && this.chosen.id === this.page?.me;
    }

    get mayEndChosen(): boolean {
        return mayEndEveryOne(this.page, this.chosen);
    }

    /** The sessions of the person of the filter which still stand, idle ones too. */
    get chosenSessions(): number {
        return this.chosen ? standing(this.page).filter(session => session.user === this.chosen.id).length : 0;
    }

    get columns(): number {
        return (this.showsPeople ? 7 : 6) + (this.tab === 'active' ? 1 : 0);
    }

    async load(quiet = false) {
        if (!quiet) {
            this.loading = true;
            this.loadError = '';
        }
        try {
            const res = await this.sessionsS.list(this.person || undefined);
            if (!res?.success) {
                if (!quiet) this.loadError = errorText(res, 'The sessions could not be read.');
                return;
            }
            this.page = res.data;
            this.now = res.data.now || Date.now();
            this.marks.clear();
            this.people = peopleOptions(this.page);
            this.numbers = summary(this.page);
            this.refreshRows();
        } catch (e) {
            if (!quiet) this.loadError = errorText(e, 'The sessions could not be read.');
        } finally {
            if (!quiet) this.loading = false;
        }
    }

    /** The rows of the tab. */
    refreshRows() {
        this.rows = rowsOf(this.tab === 'active' ? this.page?.active : this.page?.inactive);
    }

    /** The table filtered its rows : remembers whether a filter holds a value. */
    onFilter(event: { filters?: Record<string, any> }) {
        this.filtered = filtering(event?.filters);
    }

    show(tab: 'active' | 'inactive') {
        this.tab = tab;
        this.refreshRows();
    }

    /** A person is chosen, or the filter cleared : their sessions are read. */
    pick() {
        this.person = this.person || '';
        this.load();
    }

    /** What is worth a look in a session : read once a load. */
    marksOf(session: IUserSession): ISessionMark[] {
        let found = this.marks.get(session.id);
        if (!found) {
            found = marks(session, this.page?.keptDays || 30);
            this.marks.set(session.id, found);
        }
        return found;
    }

    markTone(mark: ISessionMark): string {
        return mark.tone === 'bad' ? 'danger' : mark.tone;
    }

    /** Asks the person before something which can not be taken back. */
    private sure(header: string, message: string, acceptLabel: string): Promise<boolean> {
        return new Promise(resolve => this.confirmationService.confirm({
            header,
            message,
            icon: 'pi pi-exclamation-triangle',
            acceptLabel,
            rejectLabel: 'Cancel',
            accept: () => resolve(true),
            reject: () => resolve(false),
        }));
    }

    /** Signs out one session. The one of this browser is a sign out of the panel. */
    async end(session: IUserSession) {
        if (session.current) {
            if (!await this.sure('Sign out', 'Sign out of this browser ? You will sign in again.', 'Sign out')) return;
            this.authCS.logout(SIGNED_OUT_HERE);
            return;
        }
        const whose = session.user === this.page?.me ? 'your session' : `the session of ${session.name}`;
        const message = `Sign out ${whose} on ${deviceText(session)} ? It ends at once. That browser must sign in again.`;
        if (!await this.sure('Sign out a session', message, 'Sign out')) return;
        this.busy = session.id;
        try {
            const res = await this.sessionsS.end(session.id);
            if (!res?.success) {
                this.notificationCS.showError(errorText(res, 'The session could not be ended.'));
                return;
            }
            if (res.data.current) {
                this.authCS.logout(SIGNED_OUT_HERE);
                return;
            }
            this.notificationCS.showSuccess('Signed out. That session has ended.');
            await this.load();
        } catch (e) {
            this.notificationCS.showError(errorText(e, 'The session could not be ended.'));
        } finally {
            this.busy = '';
        }
    }

    /** Signs out every other session of the reader. */
    async endOthers() {
        const count = this.otherSessions;
        const message = `Sign out ${count} other session${count === 1 ? '' : 's'} of yours ? Every other browser and program must sign in again. This one stays.`;
        if (!await this.sure('Sign out other sessions', message, 'Sign out others')) return;
        this.busy = 'others';
        try {
            const res = await this.sessionsS.endOthers();
            if (!res?.success) {
                this.notificationCS.showError(errorText(res, 'The sessions could not be ended.'));
                return;
            }
            this.notificationCS.showSuccess(`Signed out ${res.data.ended} other session${res.data.ended === 1 ? '' : 's'}.`);
            await this.load();
        } catch (e) {
            this.notificationCS.showError(errorText(e, 'The sessions could not be ended.'));
        } finally {
            this.busy = '';
        }
    }

    /** Signs out every session of the person of the filter. */
    async endPerson() {
        const chosen = this.chosen;
        if (!chosen) return;
        const message = this.chosenIsMe
            ? 'Sign out every session of yours, this one too ? You will sign in again.'
            : `Sign out every session of ${chosen.name} ? They must sign in again on every device.`;
        if (!await this.sure('Sign out everywhere', message, 'Sign out everywhere')) return;
        this.busy = chosen.id;
        try {
            const res = await this.sessionsS.endPerson(chosen.id);
            if (!res?.success) {
                this.notificationCS.showError(errorText(res, 'The sessions could not be ended.'));
                return;
            }
            if (res.data.current) {
                this.authCS.logout(SIGNED_OUT_HERE);
                return;
            }
            this.notificationCS.showSuccess(`Signed out ${res.data.ended} session${res.data.ended === 1 ? '' : 's'} of ${chosen.name}.`);
            await this.load();
        } catch (e) {
            this.notificationCS.showError(errorText(e, 'The sessions could not be ended.'));
        } finally {
            this.busy = '';
        }
    }

    trackSession(at: number, session: IUserSession) {
        return session.id;
    }

    trackMark(at: number, mark: ISessionMark) {
        return mark.id;
    }
}

/** A text which an error of the server or of the network gives, in words. */
function errorText(error: any, fallback: string): string {
    const message = error?.errors?.[0]?.message || error?.error?.errors?.[0]?.message || error?.message;
    return typeof message === 'string' && message.trim() ? message : fallback;
}
