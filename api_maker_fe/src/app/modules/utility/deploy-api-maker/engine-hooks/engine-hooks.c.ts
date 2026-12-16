import { Component, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { ConfirmationService } from 'primeng/api';
import { Subscription } from 'rxjs';
import { EFormMode } from '../../../../../../common/app/enums/EFormMode';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { ConstantsCS } from '../../../../../../common/app/services/constants-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { GeneralCS } from '../../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../../common/app/services/notification-c.s';
import { environment } from '../../../../../environments/environment';
import { EModelApiPaths } from '../../../../enums/shared/EAPIId';
import { IEngineHook, IEngineHookCall } from '../../../../interfaces/shared/models/IEngineHook';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { EngineHooksS } from '../../../../services/models/engine-hooks.s';
import { EngineHookFormC } from './engine-hook-form.c';

/** What a call can be shown as. */
const STATES: Record<string, { label: string; chip: string }> = {
    CHECKED: { label: 'Checked', chip: 'g-chip--info' },
    REFUSED: { label: 'Refused', chip: 'g-chip--danger' },
    UNCHANGED: { label: 'Up to date', chip: 'g-chip--muted' },
    RUNNING: { label: 'Installing', chip: 'g-chip--warn' },
    INSTALLED: { label: 'Restarting', chip: 'g-chip--warn' },
    RESTARTING: { label: 'Restarting', chip: 'g-chip--warn' },
    DONE: { label: 'Done', chip: 'g-chip--success' },
    FAILED: { label: 'Failed', chip: 'g-chip--danger' },
};

type TSample = 'CALL' | 'STATUS' | 'PIPELINE';

/**
 * The webhooks which upgrade or downgrade the engine, on the page Upgrade/Downgrade Engine (`sites/engine_hooks.rs` of
 * the server) : for each one how to call it, and what its calls became.
 */
@Component({
    selector: 'app-engine-hooks',
    templateUrl: './engine-hooks.c.html',
    styles: [`
        :host { display: block; margin-top: 18px; }
        .eh-card {
            position: relative;
            border-radius: 14px;
            padding: 18px 20px;
            border: 1px solid transparent;
            background-image:
                linear-gradient(var(--am-slate-12), var(--am-slate-12)),
                linear-gradient(150deg, var(--am-blue-39) 0%, var(--am-blue-35) 45%, var(--am-accent-20) 100%);
            background-origin: border-box;
            background-clip: padding-box, border-box;
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .06), 0 4px 16px rgba(var(--am-slate-00-rgb), .35);
        }
        .eh-head { display: flex; align-items: center; gap: 12px; }
        .eh-badge {
            width: 44px; height: 44px; flex: 0 0 44px;
            display: inline-flex; align-items: center; justify-content: center;
            border-radius: 11px; font-size: 20px;
            color: var(--am-slate-100);
            background: linear-gradient(135deg, var(--am-blue-35) 0%, var(--am-bridge-23) 50%, var(--am-accent-27) 100%);
            box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .35);
        }
        .eh-head-text { flex: 1 1 auto; min-width: 0; }
        .eh-title {
            display: flex; align-items: center; gap: 8px;
            font-size: 16px; font-weight: 600; line-height: 1.2; color: var(--am-slate-95);
        }
        .eh-sub { font-size: 12.5px; line-height: 1.4; color: var(--am-slate-74); margin-top: 3px; }
        .eh-add { flex: 0 0 auto; white-space: nowrap; }
        ::ng-deep .eh-table.p-datatable { margin-top: 14px; }

        .eh-details { display: flex; flex-direction: column; gap: 14px; padding: 12px 10px 14px 42px; }
        .eh-part { min-width: 0; }
        .eh-part-title {
            display: flex; align-items: center; gap: 6px; min-height: 31px; margin-bottom: 6px;
            font-size: 13px; font-weight: 600; color: var(--am-slate-90);
        }
        .eh-switch, .eh-clear { margin-left: auto; }
        .eh-code { position: relative; border-radius: 8px; background: var(--g-fill, rgba(var(--am-slate-100-rgb), .04)); border: 1px solid var(--g-line, rgba(var(--am-blue-66-rgb), .18)); }
        .eh-code pre {
            margin: 0; padding: 10px 44px 10px 12px; overflow-x: auto;
            font-family: 'SFMono-Regular', 'JetBrains Mono', Menlo, Consolas, monospace;
            font-size: 12px; line-height: 1.55; white-space: pre; color: var(--am-slate-90);
        }
        .eh-copy { position: absolute; top: 6px; right: 6px; }
        .eh-hint { margin-top: 6px; font-size: 12px; line-height: 1.45; color: var(--am-slate-74); }
        .eh-message { white-space: normal; }
        .eh-no-calls { padding: 12px; font-size: 12.5px; }

        .eh-empty { display: flex; gap: 10px; margin-top: 14px; flex-wrap: wrap; }
        .eh-step {
            flex: 1 1 200px; display: flex; align-items: flex-start; gap: 9px;
            padding: 10px 12px; border-radius: 10px; font-size: 12.5px; line-height: 1.4; color: var(--am-slate-83);
            background: rgba(var(--am-slate-100-rgb), .02); border: 1px solid rgba(var(--am-blue-66-rgb), .18);
        }
        .eh-step-n {
            flex: 0 0 22px; width: 22px; height: 22px; display: inline-flex; align-items: center; justify-content: center;
            border-radius: 50%; font-size: 11.5px; font-weight: 700; color: var(--am-blue-81); background: rgba(var(--am-blue-66-rgb), .16);
        }

        :host-context(html.LIGHT) .eh-card {
            background-image:
                linear-gradient(var(--am-slate-100), var(--am-slate-100)),
                linear-gradient(150deg, var(--am-blue-39) 0%, var(--am-bridge-29) 100%);
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .6), 0 4px 16px rgba(var(--am-blue-14-rgb), .08);
        }
        :host-context(html.LIGHT) .eh-title,
        :host-context(html.LIGHT) .eh-part-title { color: var(--am-slate-16); }
        :host-context(html.LIGHT) .eh-sub,
        :host-context(html.LIGHT) .eh-hint { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .eh-code pre { color: var(--am-slate-16); }
        :host-context(html.LIGHT) .eh-step {
            color: var(--am-slate-24); background: rgba(var(--am-blue-35-rgb), .02); border-color: rgba(var(--am-blue-35-rgb), .16);
        }
        :host-context(html.LIGHT) .eh-step-n { color: var(--am-blue-35); background: rgba(var(--am-blue-35-rgb), .1); }
    `],
})
export class EngineHooksC implements OnInit, OnDestroy {
    /** How often calls which are still going are read again. */
    private readonly POLL_MS = 5000;

    loading = { list: false };
    hooks: IEngineHook[] = [];
    /** The rows which are open, by the id of their webhook. */
    expanded: { [id: string]: boolean } = {};
    /** The calls of each webhook, the newest first. */
    calls: { [id: string]: IEngineHookCall[] } = {};
    /** The webhook whose code was just copied : its button shows a tick for a moment. */
    copied: string = null;
    readonly samples: { key: TSample; label: string }[] = [
        { key: 'CALL', label: 'Install a version' },
        { key: 'STATUS', label: 'Ask how it goes' },
        { key: 'PIPELINE', label: 'Whole step' },
    ];
    private shownSamples: { [id: string]: TSample } = {};
    private pollTimer: any;
    private subscriptions: Subscription[] = [];

    @ViewChild('hookForm') hookForm: EngineHookFormC;

    constructor(
        private engineHooksS: EngineHooksS,
        private ns: NotificationCS,
        private confirmationService: ConfirmationService,
        private generalS: GeneralCS,
        private constantsCS: ConstantsCS,
        private eventCenterCS: EventCenterCS,
        private authCS: AuthCS<IUser>,
    ) {
    }

    trackHook = (index: number, hook: IEngineHook) => hook._id;

    trackCall = (index: number, call: IEngineHookCall) => call.deployId;

    ngOnInit(): void {
        this.load().then();
        // A run a webhook started tells the tabs of the account how it goes : what the list says follows it.
        let refreshing = false;
        this.subscriptions.push(this.eventCenterCS.deployAPIMakerProgress.subscribe(() => {
            if (refreshing) return;
            refreshing = true;
            setTimeout(() => {
                refreshing = false;
                this.readCalls().then();
            }, 1500);
        }));
        // A pipeline calls whenever it likes : a row which is open shows its calls as they come.
        this.pollTimer = setInterval(() => {
            const watched = this.hooks.filter(hook => this.expanded[hook._id] || this.callGoing(hook));
            if (watched.length) this.readCalls(watched).then();
        }, this.POLL_MS);
    }

    ngOnDestroy(): void {
        clearInterval(this.pollTimer);
        this.generalS.unsubscribe(this.subscriptions);
    }

    async load() {
        this.loading.list = true;
        try {
            const answer = await this.engineHooksS.query<IEngineHook[]>({ find: { user: this.authCS.getUserId() } }).toPromise();
            this.hooks = answer?.data || [];
            await this.readCalls();
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to read the engine webhooks.');
        }
        this.loading.list = false;
    }

    private async readCalls(hooks: IEngineHook[] = this.hooks) {
        await Promise.all(hooks.map(async hook => {
            try {
                this.calls[hook._id] = (await this.engineHooksS.recentCalls(hook._id).toPromise())?.data || [];
            } catch (e) {
                // A server which restarts on a new version answers nothing for a moment : the next read comes.
            }
        }));
    }

    private callGoing(hook: IEngineHook): boolean {
        return this.callsOf(hook).some(call => ['RUNNING', 'INSTALLED', 'RESTARTING'].includes(call.state));
    }

    add() {
        this.hookForm.showModal(<any>{}, EFormMode.ADD, (saved: boolean) => {
            if (saved) this.load().then();
        });
    }

    edit(hook: IEngineHook) {
        this.hookForm.showModal(hook, EFormMode.EDIT, (saved: boolean) => {
            if (saved) this.load().then();
        });
    }

    remove(hook: IEngineHook) {
        this.confirmationService.confirm({
            message: this.constantsCS.engineHooks.removePermanentConfirm(hook.name),
            header: 'Confirmation',
            icon: 'pi pi-exclamation-triangle',
            accept: async () => {
                this.loading.list = true;
                try {
                    await this.engineHooksS.permanentDelete<IEngineHook>(hook._id).toPromise();
                    this.ns.showSuccess(this.constantsCS.engineHooks.removePermanent);
                    delete this.expanded[hook._id];
                    await this.load();
                } catch (e) {
                    this.ns.showErrorFromResponse(e.error || e, this.constantsCS.engineHooks.removePermanentError);
                }
                this.loading.list = false;
            },
        });
    }

    toggle(hook: IEngineHook) {
        if (this.expanded[hook._id]) {
            delete this.expanded[hook._id];
        } else {
            this.expanded[hook._id] = true;
            this.readCalls([hook]).then();
        }
        this.expanded = { ...this.expanded };
    }

    callsOf(hook: IEngineHook): IEngineHookCall[] {
        return this.calls[hook._id] || [];
    }

    lastCall(hook: IEngineHook): IEngineHookCall | undefined {
        return this.callsOf(hook)[0];
    }

    labelOf(call: IEngineHookCall): string {
        return STATES[call.state]?.label || call.state;
    }

    chipOf(call: IEngineHookCall): string {
        return STATES[call.state]?.chip || 'g-chip--muted';
    }

    /** `4.0.0 to 4.1.0`, what was asked for when that differs. */
    versionTitleOf(call: IEngineHookCall): string {
        const asked = call.asked && call.asked !== call.version ? ` (asked : ${call.asked})` : '';
        return call.from && call.version ? `${call.from} to ${call.version}${asked}` : call.asked || '';
    }

    addressesOf(hook: IEngineHook): string {
        return (hook.allowedIPs || []).map(allowed => allowed.hookAllowedIP).join(', ');
    }

    async clearCalls(hook: IEngineHook) {
        try {
            await this.engineHooksS.clearRecentCalls(hook._id).toPromise();
            this.calls[hook._id] = [];
        } catch (e) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to clear the calls.');
        }
    }

    // ── How to call it ──

    /** The address a pipeline calls. */
    addressOf(hook: IEngineHook): string {
        return `${environment.BE_HOST_PORT}${EModelApiPaths.API}${EModelApiPaths.SITES}/engine-update/${this.authCS.getUserPath()}/${hook.hookUrl}`;
    }

    sampleOf(hook: IEngineHook): TSample {
        return this.shownSamples[hook._id] || 'CALL';
    }

    showSample(hook: IEngineHook, sample: TSample) {
        this.shownSamples[hook._id] = sample;
    }

    codeOf(hook: IEngineHook): string {
        const address = this.addressOf(hook);
        const credentials = `"token":"${hook.hookAccessToken}","secret":"YOUR_SECRET_VALUE"`;
        const json = `-H 'content-type: application/json'`;
        switch (this.sampleOf(hook)) {
        case 'STATUS':
            return `curl -X POST '${address}/status' \\\n  ${json} \\\n  -d '{${credentials},"deployId":"DEPLOY_ID_OF_THE_ANSWER"}'`;
        case 'PIPELINE':
            return [
                `VERSION=latest`,
                `AUTH='${credentials}'`,
                `DEPLOY_ID=$(curl -fsS -X POST '${address}' ${json} \\`,
                `  -d "{$AUTH,\\"version\\":\\"$VERSION\\"}" | jq -r .data.deployId)`,
                ``,
                `# The servers restart on the new version : a call may find nobody for a moment.`,
                `for try in $(seq 1 120); do`,
                `  STATE=$(curl -fsS -X POST '${address}/status' ${json} \\`,
                `    -d "{$AUTH,\\"deployId\\":\\"$DEPLOY_ID\\"}" | jq -r .data.state)`,
                `  echo "$STATE"`,
                `  [ "$STATE" = DONE ] && exit 0`,
                `  [ "$STATE" = FAILED ] && exit 1`,
                `  sleep 5`,
                `done`,
                `exit 1`,
            ].join('\n');
        default:
            return `curl -X POST '${address}' \\\n  ${json} \\\n  -d '{${credentials},"version":"latest"}'`;
        }
    }

    async copyCode(hook: IEngineHook) {
        if (await this.generalS.copyToClipboard(this.codeOf(hook))) {
            this.copied = hook._id;
            setTimeout(() => {
                if (this.copied === hook._id) this.copied = null;
            }, 1500);
        }
    }
}
