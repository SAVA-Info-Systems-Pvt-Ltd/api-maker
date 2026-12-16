import { Component, OnDestroy, OnInit } from '@angular/core';
import { ISubscription } from 'rxjs-compat/Subscription';
import { GeneralCS } from '../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { IOrderByProps } from '../../../../assets/schema-types/InterfaceProps';
import { EInstanceType } from '../../../enums/shared/EInstanceType';
import { IDetailedSystemInfoObject } from '../../../interfaces/shared/dashboard/IDetailedSystemInfoObject';
import { InstanceS } from '../../../services/models/instance.s';

declare const _: any;

@Component({
    selector: 'app-dash-root-nodes',
    templateUrl: './dash-root-nodes.c.html',
    styles: [`
        /* ════════════════════════════════════════════════════════════════
           Servers — one rail of servers + spec panels.
           Brand palette: blue #0C53A4 / #61AFEF, green #00893F, navy surfaces.
           Dark is the base; light-theme overrides live at the bottom.
           ════════════════════════════════════════════════════════════════ */
        .snc { padding: 12px 16px 20px; }

        /* ── Loading / empty ──────────────────────────────────────────── */
        .snc-loading {
            display: flex; align-items: center; justify-content: center; height: 40vh;
        }
        .snc-empty {
            display: flex; flex-direction: column; align-items: center; justify-content: center;
            gap: 10px; height: 40vh; color: var(--am-slate-51);
        }
        .snc-empty i { font-size: 36px; opacity: 0.5; }

        /* ── Rail (server selector) ──────────────────────────── */
        .snc-rail {
            display: flex; align-items: flex-start; gap: 12px;
            padding: 8px 10px; margin-bottom: 10px;
            border-radius: 12px;
            border: 1px solid rgba(var(--am-blue-66-rgb), .16);
            background: linear-gradient(160deg, rgba(var(--am-slate-17-rgb), .55) 0%, rgba(var(--am-slate-12-rgb), .45) 100%);
        }
        .snc-rail--servers { margin-bottom: 16px; }
        .snc-rail__label {
            flex: 0 0 auto; padding: 6px 2px 6px 6px;
            font-size: 0.62rem; font-weight: 700; letter-spacing: 0.08em; text-transform: uppercase;
            color: var(--am-slate-51); white-space: nowrap;
        }
        .snc-rail__label i { color: var(--am-blue-66); opacity: 0.8; }
        .snc-rail__items { display: flex; flex-wrap: wrap; gap: 8px; min-width: 0; }

        .snc-pill {
            display: inline-flex; align-items: center; gap: 7px;
            padding: 6px 12px; border-radius: 999px;
            font-size: 0.8rem; font-weight: 600; line-height: 1.2;
            color: var(--am-slate-74); text-decoration: none; cursor: pointer;
            background: rgba(var(--am-blue-66-rgb), .08);
            border: 1px solid rgba(var(--am-blue-66-rgb), .18);
            transition: background 0.15s ease, border-color 0.15s ease, color 0.15s ease;
        }
        .snc-pill:hover { color: var(--am-slate-92); background: rgba(var(--am-blue-66-rgb), .16); border-color: rgba(var(--am-blue-66-rgb), .4); }
        .snc-pill--active,
        .snc-pill--active:hover {
            color: var(--am-slate-100);
            background-image: var(--am-grad-brand-3);
            border-color: rgba(var(--am-blue-66-rgb), .55);
            box-shadow: 0 2px 10px rgba(var(--am-blue-35-rgb), .35);
        }
        .snc-pill__text { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 320px; }
        .snc-pill__count {
            font-size: 0.66rem; font-weight: 700; line-height: 1;
            padding: 3px 6px; border-radius: 999px;
            color: var(--am-slate-91); background: rgba(var(--am-slate-07-rgb), .45);
        }
        .snc-pill--active .snc-pill__count { color: var(--am-slate-100); background: rgba(var(--am-slate-00-rgb), .25); }

        /* ── Identity strip for the selected server ───────────────────── */
        .snc-hero {
            display: flex; align-items: center; gap: 14px;
            padding: 14px 16px; margin-bottom: 16px;
            border-radius: 14px;
            border: 1px solid rgba(var(--am-blue-66-rgb), .22);
            background: linear-gradient(160deg, rgba(var(--am-slate-17-rgb), .65) 0%, rgba(var(--am-slate-12-rgb), .55) 100%);
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .08), 0 4px 16px rgba(var(--am-slate-00-rgb), .28);
        }
        .snc-hero__ico {
            flex: 0 0 auto; width: 44px; height: 44px; border-radius: 12px;
            display: inline-flex; align-items: center; justify-content: center;
            font-size: 20px; color: var(--am-blue-66);
            background: rgba(var(--am-blue-66-rgb), .12); border: 1px solid rgba(var(--am-blue-66-rgb), .22);
        }
        .snc-hero__meta { min-width: 0; }
        .snc-hero__title { display: flex; align-items: center; gap: 10px; min-width: 0; }
        .snc-hero__host {
            font-size: 1rem; font-weight: 600; color: var(--am-slate-95);
            white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
        }
        .snc-hero__sub { display: flex; flex-wrap: wrap; gap: 6px 14px; margin-top: 5px; }
        .snc-hero__chip { font-size: 0.78rem; color: var(--am-slate-59); white-space: nowrap; }
        .snc-hero__chip i { color: var(--am-blue-66); opacity: 0.75; margin-right: 2px; }

        .snc-badge {
            display: inline-flex; align-items: center; gap: 4px;
            font-size: 0.62rem; font-weight: 700; letter-spacing: 0.06em; text-transform: uppercase;
            padding: 3px 8px; border-radius: 999px; white-space: nowrap;
        }
        .snc-badge--threads {
            color: var(--am-blue-66); background: rgba(var(--am-blue-66-rgb), .12); border: 1px solid rgba(var(--am-blue-66-rgb), .35);
        }

        /* ── Panel grid ───────────────────────────────────────────────── */
        .snc-grid {
            display: grid;
            grid-template-columns: repeat(auto-fit, minmax(420px, 1fr));
            gap: 16px;
            align-items: start;
        }
        .snc-panel--wide { grid-column: 1 / -1; }

        .snc-panel {
            border-radius: 14px; overflow: hidden;
            border: 1px solid rgba(var(--am-blue-66-rgb), .22);
            background: linear-gradient(160deg, rgba(var(--am-slate-17-rgb), .65) 0%, rgba(var(--am-slate-12-rgb), .55) 100%);
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .08), 0 4px 16px rgba(var(--am-slate-00-rgb), .28);
        }
        .snc-panel__head {
            display: flex; align-items: center; gap: 8px;
            padding: 10px 14px;
            font-size: 0.82rem; font-weight: 600; letter-spacing: 0.02em;
            color: var(--am-slate-95);
            background-image: linear-gradient(90deg, rgba(var(--am-blue-35-rgb), .4) 0%, rgba(var(--am-bridge-23-rgb), .3) 55%, rgba(var(--am-accent-27-rgb), .3) 100%);
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .25);
        }
        .snc-panel__head i { color: var(--am-blue-77); }
        .snc-panel__badge {
            margin-left: auto;
            font-size: 0.66rem; font-weight: 700; line-height: 1;
            padding: 3px 7px; border-radius: 999px;
            color: var(--am-slate-91); background: rgba(var(--am-slate-07-rgb), .4);
        }
        .snc-panel__body { padding: 6px 14px 10px; }
        .snc-panel__body--flush { padding: 0; }
        /* Env vars: always exactly two columns (one on narrow viewports). */
        .snc-panel__body--2col {
            display: grid; grid-template-columns: repeat(2, minmax(0, 1fr));
            column-gap: 26px;
        }
        @media (max-width: 1100px) {
            .snc-panel__body--2col { grid-template-columns: minmax(0, 1fr); }
        }

        /* ── Key / value rows ─────────────────────────────────────────── */
        .snc-kv {
            display: flex; align-items: baseline; gap: 12px;
            padding: 7px 4px;
            border-bottom: 1px dashed rgba(var(--am-blue-66-rgb), .12);
        }
        .snc-kv:last-child { border-bottom: none; }
        /* Labels here are short and values long (paths, CPU model, uptime), so the
           value side gets the bulk of the row. The env-var panel is the reverse —
           long labels, short values — and widens its key column below. */
        .snc-kv__k {
            flex: 0 0 34%; min-width: 0;
            font-size: 0.8rem; font-weight: 500; color: var(--am-slate-74);
        }
        /* Env-var rows have long labels, so the key may grow up to 56% — but it
           only claims what its text needs, leaving the rest to the value. A fixed
           basis wrapped short values (paths, counts) while the key sat half empty. */
        .snc-panel__body--2col .snc-kv__k { flex: 0 1 auto; max-width: 56%; }
        .snc-kv__k i { color: var(--am-blue-66); opacity: 0.85; margin-right: 2px; }
        /* Values wrap rather than truncate — paths, CPU models and node options
           are long, and hiding part of them would lose information. */
        .snc-kv__v {
            flex: 1 1 auto; min-width: 0;
            font-size: 0.82rem; color: var(--am-slate-86); text-align: right;
            overflow-wrap: anywhere;
        }
        .snc-kv__v i { color: var(--am-blue-77); margin-right: 2px; }
        .snc-kv__v--mono { font-family: 'JetBrains Mono', monospace; font-size: 0.76rem; color: var(--am-slate-91); }
        .snc-kv__v--ok { color: var(--am-green-52); }

        /* ── DB connections table ─────────────────────────────────────── */
        .snc-table { width: 100%; border-collapse: collapse; }
        .snc-table th {
            padding: 8px 14px;
            font-size: 0.66rem; font-weight: 700; letter-spacing: 0.06em; text-transform: uppercase;
            color: var(--am-blue-77); text-align: left;
            background: rgba(var(--am-blue-66-rgb), .08);
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .16);
        }
        .snc-table td {
            padding: 8px 14px;
            font-size: 0.82rem; color: var(--am-slate-86); vertical-align: middle;
            border-bottom: 1px solid rgba(var(--am-blue-66-rgb), .1);
        }
        .snc-table tbody tr:last-child td { border-bottom: none; }
        .snc-table tbody tr:hover td {
            background-image: linear-gradient(90deg, rgba(var(--am-blue-35-rgb), .22) 0%, rgba(var(--am-accent-27-rgb), .14) 100%);
            color: var(--am-slate-100);
        }
        .snc-num--ok { color: var(--am-green-52); font-weight: 700; }
        .snc-num--danger { color: var(--am-red-71); font-weight: 700; }
        .snc-table__empty { padding: 16px; text-align: center; font-size: 0.82rem; color: var(--am-slate-51); }

        /* ════════════════════════ LIGHT THEME ════════════════════════ */
        :host-context(html.LIGHT) .snc-empty,
        :host-context(html.LIGHT) .snc-table__empty { color: var(--am-slate-59); }

        :host-context(html.LIGHT) .snc-rail {
            border-color: rgba(var(--am-blue-35-rgb), .14);
            background: linear-gradient(160deg, rgba(var(--am-slate-100-rgb), .95) 0%, rgba(var(--am-slate-95-rgb), .9) 100%);
        }
        :host-context(html.LIGHT) .snc-rail__label { color: var(--am-slate-59); }
        :host-context(html.LIGHT) .snc-rail__label i { color: var(--am-blue-35); }
        /* background-color, not the background shorthand: the shorthand resets
           background-image and these rules outrank the base .snc-pill--active,
           which left the selected pill white on white. */
        :host-context(html.LIGHT) .snc-pill {
            color: var(--am-slate-34); background-color: rgba(var(--am-blue-35-rgb), .06); border-color: rgba(var(--am-blue-35-rgb), .18);
        }
        :host-context(html.LIGHT) .snc-pill:hover {
            color: var(--am-slate-17); background-color: rgba(var(--am-blue-35-rgb), .12); border-color: rgba(var(--am-blue-35-rgb), .4);
        }
        :host-context(html.LIGHT) .snc-pill--active,
        :host-context(html.LIGHT) .snc-pill--active:hover {
            color: var(--am-slate-100);
            background-image: var(--am-grad-brand-3);
            border-color: rgba(var(--am-blue-35-rgb), .55);
            box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .25);
        }
        :host-context(html.LIGHT) .snc-pill__count { color: var(--am-slate-21); background: rgba(var(--am-blue-35-rgb), .1); }
        :host-context(html.LIGHT) .snc-pill--active .snc-pill__count { color: var(--am-slate-100); background: rgba(var(--am-slate-00-rgb), .22); }

        :host-context(html.LIGHT) .snc-hero,
        :host-context(html.LIGHT) .snc-panel {
            border-color: rgba(var(--am-blue-35-rgb), .16);
            background: linear-gradient(160deg, rgba(var(--am-slate-100-rgb), .95) 0%, rgba(var(--am-slate-95-rgb), .9) 100%);
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .8), 0 2px 10px rgba(var(--am-blue-14-rgb), .08);
        }
        :host-context(html.LIGHT) .snc-hero__ico {
            color: var(--am-blue-35); background: rgba(var(--am-blue-35-rgb), .08); border-color: rgba(var(--am-blue-35-rgb), .18);
        }
        :host-context(html.LIGHT) .snc-hero__host { color: var(--am-slate-16); }
        :host-context(html.LIGHT) .snc-hero__chip { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .snc-hero__chip i { color: var(--am-blue-35); }
        :host-context(html.LIGHT) .snc-badge--threads {
            color: var(--am-blue-35); background: rgba(var(--am-blue-35-rgb), .1); border-color: rgba(var(--am-blue-35-rgb), .3);
        }

        :host-context(html.LIGHT) .snc-panel__head {
            color: var(--am-slate-17);
            background-image: var(--am-grad-brand-tint-45);
            border-bottom-color: rgba(var(--am-blue-35-rgb), .2);
        }
        :host-context(html.LIGHT) .snc-panel__head i { color: var(--am-blue-35); }
        :host-context(html.LIGHT) .snc-panel__badge { color: var(--am-slate-21); background: rgba(var(--am-blue-35-rgb), .1); }

        :host-context(html.LIGHT) .snc-kv { border-bottom-color: rgba(var(--am-blue-35-rgb), .1); }
        :host-context(html.LIGHT) .snc-kv__k { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .snc-kv__k i { color: var(--am-blue-35); }
        :host-context(html.LIGHT) .snc-kv__v { color: var(--am-slate-21); }
        :host-context(html.LIGHT) .snc-kv__v i { color: var(--am-blue-35); }
        :host-context(html.LIGHT) .snc-kv__v--mono { color: var(--am-slate-21); }
        :host-context(html.LIGHT) .snc-kv__v--ok { color: var(--am-green-27); }

        :host-context(html.LIGHT) .snc-table th {
            color: var(--am-blue-35); background: rgba(var(--am-blue-35-rgb), .06); border-bottom-color: rgba(var(--am-blue-35-rgb), .16);
        }
        :host-context(html.LIGHT) .snc-table td { color: var(--am-slate-21); border-bottom-color: rgba(var(--am-blue-35-rgb), .1); }
        :host-context(html.LIGHT) .snc-table tbody tr:hover td {
            background-image: linear-gradient(90deg, rgba(var(--am-blue-35-rgb), .08) 0%, rgba(var(--am-accent-27-rgb), .06) 100%);
            color: var(--am-slate-17);
        }
        :host-context(html.LIGHT) .snc-num--ok { color: var(--am-green-27); }
        :host-context(html.LIGHT) .snc-num--danger { color: var(--am-red-46); }
    `],
})
export class DashRootNodesC implements OnInit, OnDestroy {
    /** The servers of the installation, by their names. Every server runs one process of API Maker. */
    servers: IDetailedSystemInfoObject[] = [];
    loading = { grid: false };
    /** The server chosen in the rail. */
    selectedIdx = 0;
    private subscriptions: ISubscription[] = [];

    constructor(
        private instanceS: InstanceS,
        private ns: NotificationCS,
        public generalS: GeneralCS,
    ) {
    }

    ngOnInit(): void {
        this.getOriginal();
        this.generalS.setNewTitle('Servers');
    }

    get selectedServer(): IDetailedSystemInfoObject {
        return this.servers?.[this.selectedIdx];
    }

    selectServer(index: number) {
        this.selectedIdx = index;
    }

    async getOriginal() {
        this.loading.grid = true;
        try {
            const data: IDetailedSystemInfoObject[] = <any>(await this.instanceS.getFullSystemInfo().toPromise()).data || [];
            for (const server of data) server.beHostPort = this.generalS.withBrowserHost(server.beHostPort);
            this.servers = _.orderBy(data, [(item: IDetailedSystemInfoObject) => (item.hostName || item.serverId || '').toLowerCase()], [IOrderByProps.asc]);
            // Keep the rail selection pointing at something that still exists after a re-poll.
            if (this.selectedIdx >= this.servers.length) this.selectedIdx = 0;
        } catch (e) {
            console.log(e);
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load server information.');
        }
        this.loading.grid = false;
    }

    getInstanceIconUrl(name) {
        return `./assets/images/svg/${name}.svg`;
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
    }
}
