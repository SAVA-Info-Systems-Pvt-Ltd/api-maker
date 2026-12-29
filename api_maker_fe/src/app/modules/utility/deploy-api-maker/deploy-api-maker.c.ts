import { AfterViewChecked, ChangeDetectorRef, Component, ElementRef, NgZone, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { FileSelectEvent, FileUpload } from 'primeng/fileupload';
import { Subscription } from 'rxjs';
import { EventCenterCS } from '../../../../../common/app/services/event-center-c.s';
import { sha256 } from '../../../../../common/app/services/secure-crypto';
import { FEStoreCS } from '../../../../../common/app/services/fe-store-c.s';
import { GeneralCS } from '../../../../../common/app/services/general-c.s';
import { NotificationCS } from '../../../../../common/app/services/notification-c.s';
import { ThemeCS } from '../../../../../common/app/services/theme-c.s';
import { EThemeType } from '../../../../../common/app/enums/EThemeType';
import {
    EDeployAPIMakerEventType,
    EDeployAPIMakerStage,
    IDeployAPIMakerProgress,
} from '../../../../assets/schema-types/types';
import { environment } from '../../../../environments/environment';
import { IBaseDropdown } from '../../../interfaces/shared/IBaseDropdown';
import { IDetailedSystemInfoObject } from '../../../interfaces/shared/dashboard/IDetailedSystemInfoObject';
import { InstanceS } from '../../../services/models/instance.s';
import { AuthS } from '../../../services/utils/auth.s';

declare const _: any;

/** What the page as a whole is doing. Drives which half of the template is on screen. */
type TDeployPhase = 'IDLE' | 'DEPLOYING' | 'RESTARTING' | 'DONE' | 'FAILED';

/**
 * One rendered line of either console.
 *
 * `id` is what `trackBy` keys on, so appending lines leaves every existing row's DOM node untouched
 * — which is the whole reason the browser keeps the scroll position steady while output streams in.
 */
interface ILogLine {
    id: number;
    time?: string;
    src?: string;
    text: string;
    err?: boolean;
}

/** One server of the cluster, as far as this deployment is concerned. */
interface IDeployServerCard {
    serverId: string;
    serverName: string;
    stage: EDeployAPIMakerStage;
    stageLabel: string;
    message: string;
    percent: number;
    status: 'PENDING' | 'RUNNING' | 'DONE' | 'FAILED';
    error?: string;
    deployedVersion?: string;
    /** When this server last said anything : shown as "no news for 40s" on a stuck install. */
    lastAt?: number;
}

@Component({
    selector: 'app-deploy-api-maker',
    templateUrl: './deploy-api-maker.c.html',
    styles: [`
        /* ===== Deploy API Maker — brand-aligned, theme-aware UI ===== */
        /* Fill the viewport (minus the 44px app header) so the app's page-gradient
           background reads uniformly behind the page instead of leaving a white content
           band over a gradient tail — the seam the plain centered block used to create.
           The inner wrapper keeps the 920px max-width + centers the short content. */
        :host {
            display: block;
            min-height: calc(100vh - 44px);
        }
        .deploy-page {
            min-height: calc(100vh - 44px);
            display: flex;
            flex-direction: column;
            max-width: 920px;
            margin: 0 auto;
            padding: 26px 20px 56px;
        }
        /* Once a deployment starts the page grows a console : stop centring it and give it room. */
        .deploy-page.is-running {
            max-width: 1180px;
            padding-top: 22px;
        }

        /* ---- Header ---- */
        .deploy-header {
            text-align: center;
            margin-bottom: 30px;
        }
        .deploy-page.is-running .deploy-header { margin-bottom: 18px; }
        .deploy-header-icon {
            height: 52px;
            margin-bottom: 8px;
            filter: drop-shadow(0 2px 6px rgba(var(--am-blue-35-rgb), .25));
        }
        .deploy-page.is-running .deploy-header-icon { height: 38px; }
        .deploy-title {
            font-weight: 600;
            font-size: 26px;
            margin: 0 0 12px 0;
            color: var(--am-blue-66);
            text-shadow: 0 1px 3px rgba(var(--am-slate-00-rgb), .4);
            letter-spacing: 0.2px;
        }
        .version-badge {
            display: inline-flex;
            align-items: center;
            font-size: 13px;
            font-weight: 500;
            padding: 4px 12px;
            border-radius: 999px;
            color: var(--am-lime-85);
            background: rgba(var(--am-green-27-rgb), .16);
            border: 1px solid rgba(var(--am-green-27-rgb), .4);
        }
        .version-badge .fa-check-circle { color: var(--am-green-44); }

        /* ---- Two method cards ---- */
        .deploy-methods {
            display: flex;
            align-items: stretch;
            gap: 0;
            flex-wrap: wrap;
        }
        .deploy-card {
            flex: 1 1 0;
            min-width: 280px;
            display: flex;
            flex-direction: column;
            border-radius: 14px;
            padding: 20px;
            border: 1px solid transparent;
            background-image:
                linear-gradient(var(--am-slate-12), var(--am-slate-12)),
                linear-gradient(150deg, var(--am-blue-39) 0%, var(--am-blue-35) 45%, var(--am-accent-20) 100%);
            background-origin: border-box;
            background-clip: padding-box, border-box;
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .06), 0 4px 16px rgba(var(--am-slate-00-rgb), .35);
            transition: transform 0.15s ease, box-shadow 0.15s ease;
        }
        .deploy-card:hover {
            transform: translateY(-2px);
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .08),
                        0 8px 22px rgba(var(--am-blue-35-rgb), .3), 0 2px 10px rgba(var(--am-green-27-rgb), .2);
        }
        .deploy-card-head {
            display: flex;
            align-items: center;
            gap: 12px;
            margin-bottom: 16px;
        }
        .deploy-card-badge {
            width: 44px; height: 44px;
            flex: 0 0 44px;
            display: inline-flex; align-items: center; justify-content: center;
            border-radius: 11px;
            font-size: 20px;
            color: var(--am-slate-100);
            background: linear-gradient(135deg, var(--am-blue-35) 0%, var(--am-bridge-23) 50%, var(--am-accent-27) 100%);
            box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .35);
        }
        .deploy-card-title { font-size: 16px; font-weight: 600; color: var(--am-slate-95); line-height: 1.2; }
        .deploy-card-sub { font-size: 12.5px; color: var(--am-slate-74); margin-top: 2px; }
        .deploy-card-sub code {
            color: var(--am-blue-81); background: rgba(var(--am-blue-66-rgb), .12);
            padding: 0 4px; border-radius: 4px; font-size: 11.5px;
        }
        .deploy-card-body {
            margin-top: auto;
            display: flex;
            flex-direction: column;
            gap: 12px;
        }
        .deploy-card-hint { font-size: 11.5px; color: var(--am-slate-59); }

        /* ---- A container of an image : how its version changes ---- */
        .deploy-docker .deploy-card-body { margin-top: 0; }
        .deploy-docker-text { margin: 0; font-size: 13.5px; line-height: 1.55; color: var(--am-slate-87); }
        .deploy-docker-cmd {
            margin: 0; padding: 10px 14px; border-radius: 8px;
            font-family: SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", monospace; font-size: 13px;
            white-space: pre-wrap; word-break: break-all;
            color: var(--am-blue-81); background: rgba(var(--am-blue-66-rgb), .1);
            border: 1px solid rgba(var(--am-blue-66-rgb), .22);
        }
        .deploy-docker .deploy-card-hint a { color: inherit; text-decoration: underline; }
        :host-context(html.LIGHT) .deploy-docker-text { color: var(--am-slate-27); }
        :host-context(html.LIGHT) .deploy-docker-cmd {
            color: var(--am-blue-35); background: rgba(var(--am-blue-35-rgb), .06); border-color: rgba(var(--am-blue-35-rgb), .2);
        }

        /* OR divider between the two cards */
        .deploy-or {
            display: flex; align-items: center; justify-content: center;
            position: relative; flex: 0 0 64px;
        }
        .deploy-or span {
            font-size: 12px; font-weight: 700; letter-spacing: 1px;
            color: var(--am-slate-74);
            width: 34px; height: 34px; border-radius: 50%;
            display: inline-flex; align-items: center; justify-content: center;
            background: rgba(var(--am-slate-12-rgb), .9);
            border: 1px solid rgba(var(--am-blue-66-rgb), .3);
        }

        /* NPM row: dropdown + deploy button */
        .deploy-npm-row { display: flex; gap: 8px; align-items: stretch; }
        .btn-deploy {
            flex: 0 0 auto;
            display: inline-flex; align-items: center;
            font-weight: 600; font-size: 13px;
            color: var(--am-slate-100); border: none; border-radius: 4px;
            padding: 0 16px;
            background: var(--am-grad-brand);
            box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .3);
            transition: filter 0.15s ease, transform 0.1s ease;
        }
        .btn-deploy:hover:not(:disabled) { filter: brightness(1.08); transform: translateY(-1px); }
        .btn-deploy:disabled { opacity: 0.5; cursor: not-allowed; }

        /* ===================== Live deployment panel ===================== */
        .deploy-live {
            margin-top: 22px;
            /* Breathing room above the panel when scrollIntoView brings it to the top of the viewport. */
            scroll-margin-top: 16px;
            border-radius: 14px;
            border: 1px solid transparent;
            background-image:
                linear-gradient(var(--am-slate-12), var(--am-slate-12)),
                linear-gradient(150deg, var(--am-blue-39) 0%, var(--am-blue-35) 45%, var(--am-accent-20) 100%);
            background-origin: border-box;
            background-clip: padding-box, border-box;
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .06), 0 6px 22px rgba(var(--am-slate-00-rgb), .4);
            overflow: hidden;
        }
        .live-head {
            display: flex; align-items: center; gap: 12px;
            padding: 14px 18px 12px;
        }
        .live-head-icon {
            width: 34px; height: 34px; flex: 0 0 34px;
            display: inline-flex; align-items: center; justify-content: center;
            border-radius: 9px; font-size: 15px; color: var(--am-slate-100);
            background: var(--am-grad-brand);
        }
        .live-head-icon.is-failed { background: var(--am-grad-error); }
        .live-head-text { min-width: 0; flex: 1 1 auto; }
        .live-head-title { font-size: 15px; font-weight: 600; color: var(--am-slate-95); }
        .live-head-sub {
            font-size: 12.5px; color: var(--am-slate-74); margin-top: 2px;
            overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
        }
        .live-head-meta {
            flex: 0 0 auto; text-align: right;
            font-size: 12px; color: var(--am-slate-74); font-variant-numeric: tabular-nums;
        }
        .live-head-pct { font-size: 19px; font-weight: 700; color: var(--am-blue-66); line-height: 1.1; }

        /* Overall bar. The striped animation says "working" during stages that report no sub-progress. */
        .live-bar {
            height: 6px; margin: 0 18px 14px;
            border-radius: 999px; overflow: hidden;
            background: rgba(var(--am-slate-100-rgb), .08);
        }
        .live-bar-fill {
            height: 100%; border-radius: 999px;
            background: var(--am-grad-brand-h);
            transition: width 0.45s ease;
        }
        .live-bar-fill.is-working {
            background-image: var(--am-grad-brand-h),
                repeating-linear-gradient(115deg, rgba(var(--am-slate-100-rgb), .16) 0 10px, rgba(var(--am-slate-100-rgb), 0) 10px 20px);
            background-blend-mode: overlay;
            animation: liveStripes 1s linear infinite;
        }
        .live-bar-fill.is-failed { background: linear-gradient(90deg, var(--am-red-44) 0%, var(--am-red-61) 100%); }
        @keyframes liveStripes { from { background-position: 0 0, 0 0; } to { background-position: 0 0, 40px 0; } }

        /* ---- Server cards ---- */
        .live-servers {
            display: grid;
            grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
            gap: 10px;
            padding: 0 18px 14px;
        }
        .srv {
            border-radius: 10px; padding: 10px 12px;
            background: rgba(var(--am-slate-100-rgb), .02);
            border: 1px solid rgba(var(--am-blue-66-rgb), .18);
        }
        .srv.is-running { border-color: rgba(var(--am-blue-66-rgb), .55); }
        .srv.is-done { border-color: rgba(var(--am-green-44-rgb), .45); }
        .srv.is-failed { border-color: rgba(var(--am-red-61-rgb), .6); }
        .srv-head { display: flex; align-items: center; gap: 7px; }
        .srv-dot {
            width: 8px; height: 8px; border-radius: 50%; flex: 0 0 8px;
            background: var(--am-slate-51);
        }
        .srv.is-running .srv-dot { background: var(--am-blue-66); animation: srvPulse 1.2s ease-in-out infinite; }
        .srv.is-done .srv-dot { background: var(--am-green-44); }
        .srv.is-failed .srv-dot { background: var(--am-red-61); }
        @keyframes srvPulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.25; } }
        .srv-name {
            font-size: 12.5px; font-weight: 600; color: var(--am-slate-90);
            overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
        }
        .srv-pct { margin-left: auto; font-size: 11.5px; color: var(--am-slate-74); font-variant-numeric: tabular-nums; }
        .srv-stage {
            font-size: 11.5px; color: var(--am-slate-74); margin: 5px 0 6px;
            overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
        }
        .srv-stage.is-error { color: var(--am-red-74); }
        .srv-bar { height: 4px; border-radius: 999px; background: rgba(var(--am-slate-100-rgb), .08); overflow: hidden; }
        .srv-bar-fill {
            height: 100%; border-radius: 999px;
            background: var(--am-grad-brand-h);
            transition: width 0.4s ease;
        }
        .srv.is-failed .srv-bar-fill { background: var(--am-red-61); }

        /* ---- Console ---- */
        .live-console { border-top: 1px solid rgba(var(--am-blue-66-rgb), .18); }
        .console-bar {
            display: flex; align-items: center; gap: 8px;
            padding: 8px 12px; flex-wrap: wrap;
            background: rgba(var(--am-slate-100-rgb), .02);
        }
        .console-tab {
            background: transparent; border: 1px solid transparent;
            border-radius: 7px; padding: 4px 11px;
            font-size: 12px; font-weight: 600; color: var(--am-slate-74);
        }
        .console-tab:hover { color: var(--am-slate-90); }
        .console-tab.is-active {
            color: var(--am-slate-95);
            background: rgba(var(--am-blue-66-rgb), .14);
            border-color: rgba(var(--am-blue-66-rgb), .35);
        }
        .console-spacer { margin-left: auto; }
        .console-toggle {
            display: inline-flex; align-items: center; gap: 6px;
            font-size: 11.5px; color: var(--am-slate-74); white-space: nowrap; margin: 0;
        }
        .console-note { font-size: 11.5px; color: var(--am-orange-61); white-space: nowrap; }
        ::ng-deep .am-log-server-dropdown.p-dropdown { height: 30px; display: flex; align-items: center; }

        /* ---- Log view ----
           overflow-anchor:none is load bearing : Chrome's scroll anchoring would otherwise fight the
           tailing, nudging the scroll position every time rows are appended. */
        .log-view {
            height: 340px;
            overflow-y: auto;
            overflow-x: auto;
            overflow-anchor: none;
            padding: 8px 0;
            background: rgba(var(--am-slate-00-rgb), .28);
            font-family: 'SFMono-Regular', 'JetBrains Mono', Menlo, Consolas, monospace;
            font-size: 12px;
            line-height: 1.55;
            scrollbar-width: thin;
        }
        .log-view::-webkit-scrollbar { width: 10px; height: 10px; }
        .log-view::-webkit-scrollbar-thumb {
            background: rgba(var(--am-slate-74-rgb), .28);
            border-radius: 6px;
            border: 2px solid transparent;
            background-clip: content-box;
        }
        .log-view::-webkit-scrollbar-thumb:hover { background: rgba(var(--am-slate-74-rgb), .45); background-clip: content-box; }
        .log-view::-webkit-scrollbar-track { background: transparent; }

        .log-line {
            display: flex;
            align-items: baseline;
            gap: 8px;
            padding: 0 14px;
            white-space: pre-wrap;
            word-break: break-word;
            color: var(--am-slate-83);
        }
        .log-line:hover { background: rgba(var(--am-blue-66-rgb), .08); }
        .log-line.is-err { color: var(--am-red-74); }
        .log-time { flex: 0 0 auto; color: var(--am-slate-43); font-variant-numeric: tabular-nums; }
        .log-src {
            flex: 0 0 auto; max-width: 170px;
            overflow: hidden; text-overflow: ellipsis; white-space: nowrap;
            color: var(--am-blue-66);
        }
        .log-text { flex: 1 1 auto; min-width: 0; }
        .log-empty { padding: 10px 14px; color: var(--am-slate-51); font-style: italic; }

        /* Floats over the bottom of the log rather than displacing it, so turning it on and off does
           not resize the view underneath and shift the very lines being read. */
        .log-jump-wrap {
            position: relative;
            height: 0;
            display: flex;
            justify-content: center;
        }
        .log-jump {
            position: absolute;
            bottom: 12px;
            display: inline-flex; align-items: center;
            font-size: 12px; font-weight: 600;
            color: var(--am-slate-100); border: none; border-radius: 999px;
            padding: 5px 14px;
            background: var(--am-grad-brand);
            box-shadow: 0 3px 12px rgba(var(--am-slate-00-rgb), .45);
            animation: jumpIn 0.18s ease-out;
        }
        .log-jump:hover { filter: brightness(1.1); }
        @keyframes jumpIn { from { opacity: 0; transform: translateY(6px); } to { opacity: 1; transform: none; } }

        /* ---- Result banner ---- */
        .live-result {
            display: flex; align-items: flex-start; gap: 10px;
            margin: 0 18px 16px; padding: 11px 13px; border-radius: 10px;
            font-size: 13px; line-height: 1.45;
        }
        .live-result.is-ok { color: var(--am-lime-85); background: rgba(var(--am-green-27-rgb), .14); border: 1px solid rgba(var(--am-green-27-rgb), .4); }
        .live-result.is-failed { color: var(--am-red-86); background: rgba(var(--am-red-61-rgb), .12); border: 1px solid rgba(var(--am-red-61-rgb), .4); }
        .live-result .btn { font-size: 12px; }

        /* ===================== PrimeNG overrides (scoped) ===================== */
        /* File upload — make the dark default fit the card + brand the choose button. */
        ::ng-deep .am-fileupload .p-fileupload-buttonbar {
            background: transparent !important;
            border: none !important;
            padding: 0 !important;
            gap: 8px;
        }
        ::ng-deep .am-fileupload .p-fileupload-content {
            background: rgba(var(--am-slate-100-rgb), .02) !important;
            border: 1px dashed rgba(var(--am-blue-66-rgb), .3) !important;
            border-radius: 10px !important;
            padding: 12px !important;
            margin-top: 10px;
        }
        ::ng-deep .am-fileupload .p-button.p-fileupload-choose {
            background: var(--am-grad-brand) !important;
            border: none !important;
            border-radius: 4px !important;
            font-weight: 600 !important;
            box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .3);
        }
        ::ng-deep .am-fileupload .p-button.p-fileupload-choose:hover { filter: brightness(1.08); }
        /* secondary Upload / Cancel buttons -> outline style instead of the muddy grey */
        ::ng-deep .am-fileupload .p-fileupload-buttonbar .p-button:not(.p-fileupload-choose) {
            background: transparent !important;
            color: var(--am-slate-83) !important;
            border: 1px solid rgba(var(--am-slate-74-rgb), .4) !important;
            border-radius: 4px !important;
        }
        ::ng-deep .am-fileupload .p-fileupload-buttonbar .p-button:not(.p-fileupload-choose):not(:disabled):hover {
            background: rgba(var(--am-slate-100-rgb), .06) !important;
        }
        ::ng-deep .am-fileupload .p-fileupload-buttonbar .p-button.p-disabled { opacity: 0.45; }

        /* Version dropdown fills its column */
        ::ng-deep .am-version-dropdown { flex: 1 1 auto; }
        ::ng-deep .am-version-dropdown.p-dropdown {
            width: 100% !important;
            border-radius: 8px;
            border: 1px solid rgba(var(--am-blue-66-rgb), .3);
        }

        ::ng-deep .deploy-spinner .p-progress-spinner-circle { stroke: var(--am-blue-35); }

        /* ===================== LIGHT THEME ===================== */
        :host-context(html.LIGHT) .deploy-title {
            color: var(--am-blue-35);
            text-shadow: none;
        }
        :host-context(html.LIGHT) .version-badge {
            color: var(--am-green-28);
            background: rgba(var(--am-green-27-rgb), .1);
            border-color: rgba(var(--am-green-27-rgb), .3);
        }
        :host-context(html.LIGHT) .deploy-card {
            background-image:
                linear-gradient(var(--am-slate-100), var(--am-slate-100)),
                linear-gradient(150deg, var(--am-blue-39) 0%, var(--am-bridge-29) 100%);
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .6), 0 4px 16px rgba(var(--am-blue-14-rgb), .08);
        }
        :host-context(html.LIGHT) .deploy-card:hover {
            box-shadow: 0 8px 22px rgba(var(--am-blue-35-rgb), .18), 0 2px 10px rgba(var(--am-green-27-rgb), .1);
        }
        :host-context(html.LIGHT) .deploy-card-title { color: var(--am-slate-16); }
        :host-context(html.LIGHT) .deploy-card-sub { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .deploy-card-sub code { color: var(--am-blue-35); background: rgba(var(--am-blue-35-rgb), .08); }
        :host-context(html.LIGHT) .deploy-card-hint { color: var(--am-slate-59); }
        :host-context(html.LIGHT) .deploy-or span {
            color: var(--am-slate-43); background: var(--am-slate-100); border-color: rgba(var(--am-blue-35-rgb), .25);
        }
        :host-context(html.LIGHT) .deploy-live {
            background-image:
                linear-gradient(var(--am-slate-100), var(--am-slate-100)),
                linear-gradient(150deg, var(--am-blue-39) 0%, var(--am-bridge-29) 100%);
            box-shadow: inset 0 1px 0 rgba(var(--am-slate-100-rgb), .6), 0 6px 22px rgba(var(--am-blue-14-rgb), .1);
        }
        :host-context(html.LIGHT) .live-head-title { color: var(--am-slate-16); }
        :host-context(html.LIGHT) .live-head-sub,
        :host-context(html.LIGHT) .live-head-meta { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .live-head-pct { color: var(--am-blue-35); }
        :host-context(html.LIGHT) .live-bar { background: rgba(var(--am-blue-35-rgb), .1); }
        :host-context(html.LIGHT) .srv {
            background: rgba(var(--am-blue-35-rgb), .02);
            border-color: rgba(var(--am-blue-35-rgb), .16);
        }
        :host-context(html.LIGHT) .srv-name { color: var(--am-slate-16); }
        :host-context(html.LIGHT) .srv-stage,
        :host-context(html.LIGHT) .srv-pct { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .srv-stage.is-error { color: var(--am-red-46); }
        :host-context(html.LIGHT) .srv-bar,
        :host-context(html.LIGHT) .srv-dot { background-color: rgba(var(--am-blue-35-rgb), .12); }
        :host-context(html.LIGHT) .live-console { border-top-color: rgba(var(--am-blue-35-rgb), .16); }
        :host-context(html.LIGHT) .console-bar { background: rgba(var(--am-blue-35-rgb), .02); }
        :host-context(html.LIGHT) .console-tab { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .console-tab.is-active {
            color: var(--am-blue-35); background: rgba(var(--am-blue-35-rgb), .1); border-color: rgba(var(--am-blue-35-rgb), .28);
        }
        :host-context(html.LIGHT) .console-toggle { color: var(--am-slate-43); }
        :host-context(html.LIGHT) .console-note { color: var(--am-amber-35); }
        :host-context(html.LIGHT) .log-view { background: var(--am-slate-95); }
        :host-context(html.LIGHT) .log-line { color: var(--am-slate-24); }
        :host-context(html.LIGHT) .log-line:hover { background: rgba(var(--am-blue-35-rgb), .06); }
        :host-context(html.LIGHT) .log-line.is-err { color: var(--am-red-46); }
        :host-context(html.LIGHT) .log-time { color: var(--am-slate-59); }
        :host-context(html.LIGHT) .log-src { color: var(--am-blue-35); }
        :host-context(html.LIGHT) .log-empty { color: var(--am-slate-59); }
        :host-context(html.LIGHT) .log-view::-webkit-scrollbar-thumb {
            background: rgba(var(--am-blue-35-rgb), .25); background-clip: content-box;
        }
        :host-context(html.LIGHT) .live-result.is-ok { color: var(--am-green-28); background: rgba(var(--am-green-27-rgb), .08); border-color: rgba(var(--am-green-27-rgb), .28); }
        :host-context(html.LIGHT) .live-result.is-failed { color: var(--am-red-44); background: rgba(var(--am-red-61-rgb), .08); border-color: rgba(var(--am-red-61-rgb), .3); }
        :host-context(html.LIGHT) ::ng-deep .am-fileupload .p-fileupload-content {
            background: rgba(var(--am-blue-35-rgb), .02) !important;
            border-color: rgba(var(--am-blue-35-rgb), .25) !important;
        }
        /* Upload / Cancel secondary buttons (light) — clean white surface, readable text + border. */
        :host-context(html.LIGHT) ::ng-deep .am-fileupload .p-fileupload-buttonbar .p-button:not(.p-fileupload-choose) {
            background: var(--am-slate-100) !important;
            color: var(--am-blue-35) !important;
            border: 1px solid rgba(var(--am-blue-35-rgb), .4) !important;
        }
        :host-context(html.LIGHT) ::ng-deep .am-fileupload .p-fileupload-buttonbar .p-button:not(.p-fileupload-choose):not(:disabled):hover {
            background: rgba(var(--am-blue-35-rgb), .08) !important;
            border-color: rgba(var(--am-blue-35-rgb), .55) !important;
            color: var(--am-blue-35) !important;
        }
        /* disabled state — transparent (no fill block), muted text + faint border only. */
        :host-context(html.LIGHT) ::ng-deep .am-fileupload .p-fileupload-buttonbar .p-button.p-disabled {
            opacity: 1 !important;
            background: transparent !important;
            background-image: none !important;
            color: var(--am-slate-59) !important;
            border-color: rgba(var(--am-blue-35-rgb), .18) !important;
            box-shadow: none !important;
        }
    `],
})
export class DeployApiMakerC implements OnInit, AfterViewChecked, OnDestroy {
    loading = { grid: false };
    uploadedFiles: any[] = [];
    tarFile: File;
    version: string = '';
    versions: IBaseDropdown[] = [];
    /** What the list of versions says when it is empty : npm has no package of this name yet. */
    versionsEmpty = 'No versions found';
    selectedVersion: IBaseDropdown;
    BE_HOST_PORT = environment.BE_HOST_PORT;

    /** The server runs in a container of an image (Docker Hub, API Maker Launchpad or API Maker Cloud) : its version is
     * the one of the image, so the page says how it changes instead of offering an upload. */
    get selfUpdateRefusal(): string { return this.authS.backendSettings?.selfUpdateRefusal || ''; }
    get dockerImage(): string { return this.authS.backendSettings?.dockerImage || ''; }
    get updatedByCloud(): boolean { return this.authS.backendSettings?.selfUpdateBy === 'cloud'; }
    get updatedByLaunchpad(): boolean { return this.authS.backendSettings?.selfUpdateBy === 'launchpad'; }
    readonly dockerUpgradeCommand = 'docker compose pull && docker compose up -d';
    readonly dockerDocs = 'https://docs.apimaker.dev/v4/docs/getting-started/install-with-docker.html#upgrade';

    // ── Upload of a bundle ──────────────────────────────────────────────────
    /**
     * The largest bundle the page sends : the most a server takes (`MOST_PACKAGE` of `self_update.rs` in
     * the server). A bundle of a release is about 120 MB, most of it its programs.
     */
    readonly maxBundleBytes = 512 * 1024 * 1024;
    readonly maxBundleMB = this.maxBundleBytes / (1024 * 1024);

    /**
     * A bundle goes in pieces of this many bytes, a request each (`PIECE_BYTES` of `self_update.rs`). Every request
     * of the panel is sealed whole in the browser and read whole by the server, within five minutes : one request of
     * the whole file would hold it in memory on both sides, freeze the tab while it is sealed (a panel served over
     * plain HTTP seals in JavaScript) and fail on a slow connection. A piece does none of that, and the bar can say
     * how far the upload is.
     */
    private readonly BUNDLE_PIECE_BYTES = 4 * 1024 * 1024;
    /**
     * Pieces on their way at the same time, the first ones. The pieces which come through quickly make room for more,
     * up to what a browser opens to one server (6), and a slow connection goes down to two : a piece stuck behind many
     * others would hold the requests of the page behind it.
     */
    private readonly BUNDLE_PIECES_AT_FIRST = 4;
    private readonly BUNDLE_PIECES_LEAST = 2;
    private readonly BUNDLE_PIECES_MOST = 6;
    /** A piece which took less than this leaves room for one more, and one which took more than the other for one less. */
    private readonly BUNDLE_PIECE_QUICK_MS = 4000;
    private readonly BUNDLE_PIECE_SLOW_MS = 15000;
    /** The share of the bar the upload takes : on most connections it is the longest step of a deployment. */
    private readonly BUNDLE_BAR_SHARE = 40;
    /** How often a piece is sent before the upload gives up : a connection which drops for a moment is no failure. */
    private readonly BUNDLE_PIECE_TRIES = 4;

    @ViewChild('bundleUpload') bundleUpload: FileUpload;

    /** True while the pieces of a bundle are on their way : the servers have nothing to say yet. */
    private uploadingBundle = false;
    private piecesAtOnce = this.BUNDLE_PIECES_AT_FIRST;
    /** When the upload began, and how much of the bundle the servers had already : what the speed is counted from. */
    private bundleStartedAt = 0;
    private bundleKeptBytes = 0;

    // ── Live deployment state ───────────────────────────────────────────────
    /**
     * Correlates the progress events of one run, and names the pieces of an uploaded bundle. Fixed for the lifetime
     * of a run, and a new one after it ends.
     */
    deployId: string;
    /** True once the first deployment of this page visit began : keeps the console mounted afterwards. */
    started = false;
    phase: TDeployPhase = 'IDLE';
    overallPercent = 0;
    headline = '';
    subHeadline = '';
    resultMessage = '';
    resultError = '';

    servers: IDeployServerCard[] = [];
    private serverMap: Map<string, IDeployServerCard> = new Map();

    startedAt = 0;
    elapsedSeconds = 0;
    private elapsedTimer: any;

    /**
     * True while nothing has come back over the websocket yet, long after it should have. The
     * deployment is still running — only the commentary is missing — so the page says so instead of
     * looking frozen.
     */
    liveFeedMissing = false;
    /**
     * When the watchdog below started counting. Pushed forward while the browser is still uploading :
     * during that time silence from the servers is correct, they have not been given anything yet.
     */
    private feedWatchFrom = 0;

    deployedVersion = '';

    // ── Console ─────────────────────────────────────────────────────────────
    consoleTab: 'DEPLOY' | 'SERVER' = 'DEPLOY';

    /**
     * Whether the console is tailing. It is both the switch in the toolbar and the answer to "is the
     * view parked at the bottom?", kept as one value on purpose : scrolling up turns it off, scrolling
     * back down turns it on, and the switch does the same thing by hand. Two separate flags would let
     * the toolbar disagree with what the user can plainly see.
     */
    follow = true;
    /** Lines that arrived while the user was reading further up. Drives the "jump to latest" pill. */
    unseenLines = 0;

    /** Streamed deployment output. Capped : a big npm install can produce tens of thousands of lines. */
    deployLines: ILogLine[] = [];
    /** The "Server logs" tab's lines. Rebuilt on every poll, but keyed so the DOM rows survive. */
    serverLines: ILogLine[] = [];
    private lineIdSeq = 0;
    private readonly MAX_CONSOLE_LINES = 4000;

    /** A line is "at the bottom" within this many pixels. Rounding and sub-pixel rows need the slack. */
    private readonly BOTTOM_THRESHOLD_PX = 28;

    /** Appends land in bursts; the render is coalesced onto one timer tick to keep change detection cheap. */
    private renderTimer: any;
    private pendingLines: ILogLine[] = [];

    private logViewRef: ElementRef<HTMLDivElement>;
    private logScrollHandler: () => void;
    /** Set when new output needs the view tailed, acted on once the rows are actually in the DOM. */
    private scrollLogPending = false;
    /**
     * Scroll events are ignored until this moment. A smooth programmatic scroll reports every
     * intermediate position on its way down, and the handler would read those as the user scrolling
     * away and cancel the jump it is in the middle of performing.
     */
    private ignoreScrollUntil = 0;
    /** Set when the page itself should be brought down to the live panel. */
    private scrollPagePending = false;

    @ViewChild('livePanel') livePanelRef: ElementRef<HTMLDivElement>;

    /**
     * Angular hands the element over as soon as the panel exists and takes it away when it is
     * dismissed, which is exactly when the scroll listener should be attached and removed.
     */
    @ViewChild('logView') set logViewSetter(ref: ElementRef<HTMLDivElement>) {
        if (this.logViewRef === ref) return;
        this.detachLogScrollListener();
        this.logViewRef = ref;
        if (ref?.nativeElement) this.attachLogScrollListener(ref.nativeElement);
    }

    // ── "Server logs" console tab ───────────────────────────────────────────
    serverLogOptions: { name: string; value: string }[] = [];
    selectedLogServerId: string = null;
    serverLogNote = '';
    loadingServerLog = false;
    /** Size of each server's log file the moment the deployment started, so only new output is shown. */
    private logBaselineBytes: Map<string, number> = new Map();
    private serverLogTimer: any;
    private readonly SERVER_LOG_MAX_LINES = 5000;
    private readonly SERVER_LOG_REFRESH_MS = 6000;

    /** Controller-side share of the bar, before the servers start doing anything. */
    private controllerPercent = 0;
    /** Where the servers start on the bar : after the upload, when there was one. */
    private serversStartAt = 10;

    /** Per-server stages, in the order they happen. Used to label a card and to order the timeline. */
    private readonly stageLabels: { [stage: string]: string } = {
        [EDeployAPIMakerStage.PREPARING]: 'Preparing',
        [EDeployAPIMakerStage.DOWNLOADING]: 'Downloading',
        [EDeployAPIMakerStage.DISPATCHING]: 'Dispatching',
        [EDeployAPIMakerStage.WRITING_TAR]: 'Writing bundle',
        [EDeployAPIMakerStage.EXTRACTING]: 'Extracting',
        [EDeployAPIMakerStage.BACKUP]: 'Preserving config',
        [EDeployAPIMakerStage.COPYING]: 'Copying files',
        [EDeployAPIMakerStage.NPM_INSTALL]: 'npm install',
        [EDeployAPIMakerStage.SET_ENV_IN_FE]: 'Frontend env',
        [EDeployAPIMakerStage.CLEANUP]: 'Cleaning up',
        [EDeployAPIMakerStage.COMPLETED]: 'Deployed',
        [EDeployAPIMakerStage.FAILED]: 'Failed',
    };

    private subscriptions: Subscription[] = [];

    constructor(
        private instanceS: InstanceS,
        private ns: NotificationCS,
        public generalS: GeneralCS,
        private feStoreCS: FEStoreCS,
        private eventCenterCS: EventCenterCS,
        public authS: AuthS,
        public themeS: ThemeCS,
        private zone: NgZone,
        private cdr: ChangeDetectorRef,
    ) {
    }

    /** Returns the light-mode (-light.svg) variant of an icon path when in light theme. */
    icon(path: string): string {
        if (this.themeS.theme.value === EThemeType.LIGHT && path.endsWith('.svg')) {
            return path.replace(/\.svg$/, '-light.svg');
        }
        return path;
    }

    ngOnInit(): void {
        this.version = environment.VERSION;
        this.newDeployId();
        this.loadAPIMakerVersions().then();
        this.generalS.setNewTitle('Upgrade/Downgrade Engine');

        this.subscriptions.push(this.eventCenterCS.deployAPIMakerProgress.subscribe(progress => {
            this.onProgressEvent(progress);
        }));
    }

    /**
     * Scrolling is done here rather than where the lines are appended : at append time the rows are
     * still only an array, and `scrollHeight` would be measured against the DOM as it was before them.
     * By this hook the rows exist, so scrolling to the bottom actually reaches the newest line.
     */
    ngAfterViewChecked(): void {
        if (this.scrollLogPending) {
            this.scrollLogPending = false;
            this.scrollLogToBottom(false);
        }
        if (this.scrollPagePending && this.livePanelRef?.nativeElement) {
            this.scrollPagePending = false;
            this.livePanelRef.nativeElement.scrollIntoView({
                behavior: 'smooth',
                block: 'start',
            });
        }
    }

    ngOnDestroy(): void {
        this.generalS.unsubscribe(this.subscriptions);
        this.detachLogScrollListener();
        clearInterval(this.elapsedTimer);
        clearInterval(this.serverLogTimer);
        clearTimeout(this.renderTimer);
    }

    // ══════════════════════════ Starting a deployment ══════════════════════════

    /**
     * A fresh id for the next run. Called at init and again after a run ends without a page reload, so a second
     * attempt never picks up the first one's events, nor its pieces. The server takes 8 to 64 letters, digits and
     * hyphens : both forms are.
     */
    private newDeployId() {
        const cryptoObj: any = window.crypto;
        this.deployId = cryptoObj?.randomUUID
            ? cryptoObj.randomUUID()
            : `${Date.now()}-${Math.random().toString(36).substring(2)}`;
    }

    /** Puts the page into its live state. Shared by both deployment methods. */
    private beginRun(headline: string) {
        this.loading.grid = true;
        this.started = true;
        this.phase = 'DEPLOYING';
        this.overallPercent = 0;
        this.controllerPercent = 0;
        this.serversStartAt = 10;
        this.headline = headline;
        this.subHeadline = 'Waiting for the servers to report in…';
        this.resultMessage = '';
        this.resultError = '';
        this.deployedVersion = '';
        this.liveFeedMissing = false;
        this.servers = [];
        this.serverMap.clear();
        this.deployLines = [];
        this.pendingLines = [];
        this.serverLines = [];
        this.lineIdSeq = 0;
        this.follow = true;
        this.unseenLines = 0;
        this.serverLogNote = '';
        this.consoleTab = 'DEPLOY';
        this.appendLog(`Deployment started at ${new Date().toLocaleTimeString()}`);
        this.flushPendingLines();
        // The panel is appended below the fold on a tall window, so the deployment would otherwise
        // start out of sight. Acted on in ngAfterViewChecked, once the panel is actually in the DOM.
        this.scrollPagePending = true;

        this.startedAt = Date.now();
        this.feedWatchFrom = this.startedAt;
        this.elapsedSeconds = 0;
        clearInterval(this.elapsedTimer);
        this.elapsedTimer = setInterval(() => {
            this.elapsedSeconds = Math.floor((Date.now() - this.startedAt) / 1000);
            // Nothing at all, long after the backend had the bundle, means the websocket is not
            // delivering. The deployment is unaffected — it rides the HTTP request — so this is a note.
            // While the bundle is still being uploaded the servers have nothing to say : no watch then.
            if (this.phase === 'DEPLOYING' && !this.uploadingBundle && !this.servers.length && Date.now() - this.feedWatchFrom > 20_000) this.liveFeedMissing = true;
        }, 1000);

        this.captureServerLogBaseline().then();
    }

    /** Ends the live state without reloading. Leaves the panel on screen so the log can be read. */
    private endRun(phase: TDeployPhase, message: string, error?: string) {
        this.phase = phase;
        this.loading.grid = false;
        this.resultMessage = message;
        this.resultError = error || '';
        clearInterval(this.elapsedTimer);
        if (phase === 'FAILED') {
            this.headline = 'Deployment failed';
            this.subHeadline = error || message;
        }
        this.appendLog(`${phase === 'FAILED' ? '✖' : '✔'} ${message}${error ? ` — ${error}` : ''}`);
        this.flushPendingLines();
        this.newDeployId(); // a retry must not inherit this run's event stream.
        // The bundle stays selected : Upload sends it again, under the new deployId.
        this.uploadingBundle = false;
        if (this.bundleUpload) {
            this.bundleUpload.uploading = false;
            this.bundleUpload.progress = 0;
        }
    }

    async deployAPIMakerVersionFromNPM() {
        if (!this.selectedVersion) {
            this.ns.showError('Please selection version to deploy');
            return;
        }
        const version = this.selectedVersion.name;

        // API Maker v4 : a version, each server downloads the package of its own machine from npm.
        const isV4 = !!this.authS.backendSettings?.releasePackage;
        let tarPath = `https://registry.npmjs.org/@sava-info-systems/api-maker/-/api-maker-${version}.tgz`;
        if (this.authS.backendSettings?.extensions) tarPath = `https://registry.npmjs.org/@sava-info-systems/api-maker-with-extensions/-/api-maker-with-extensions-${version}.tgz`;

        this.beginRun(`Deploying ${version}`);
        const deployId = this.deployId;

        try {
            const body = isV4
                ? {
                    version,
                    deployId,
                }
                : {
                    tarPath,
                    deployId,
                };
            const resp = await this.instanceS.deployAPIMakerAPICall(body);
            const errorMessage = this.firstErrorInResponse(resp?.success ? resp.data : null);
            if (!resp?.success) {
                this.endRun('FAILED', `Unable to install version ${version}`, this.firstErrorMessage(resp));
            } else if (errorMessage) {
                this.endRun('FAILED', `Deployment did not complete on every server`, errorMessage);
                this.ns.showError(errorMessage);
            } else {
                await this.onDeploySucceeded(<any>resp.data);
            }
        } catch (e) {
            this.endRun('FAILED', `Unable to install version ${version}`, this.firstErrorMessage(e.error || e));
            this.ns.showErrorFromResponse(e.error || e, 'Unable to install version ' + version);
        }
    }

    /**
     * The Upload button of the card (p-fileUpload in `customUpload` mode) : sends what the servers do not have of the
     * bundle in pieces ([`BUNDLE_PIECE_BYTES`]), then asks for its deployment. The pieces wait in the Redis of the
     * installation, named by the file ([`bundleIdOf`]), until that last request names them : every server then reads the
     * bundle from there, whichever server a piece reached. An upload which stopped, or a deployment which failed, goes on
     * with what is missing. A per-server failure comes back inside a 200, exactly as on the NPM path.
     */
    async uploadBundle(event: { files: File[] }) {
        const file: File = event?.files?.[0];
        if (!file || this.loading.grid) return;
        if (!file.size) {
            this.ns.showError(`${file.name} is empty.`);
            return;
        }
        const deployId = this.deployId;
        const bundleId = this.bundleIdOf(file);
        const pieces = Math.ceil(file.size / this.BUNDLE_PIECE_BYTES);

        this.beginRun(`Deploying ${file.name}`);
        this.uploadingBundle = true;
        this.serversStartAt = this.BUNDLE_BAR_SHARE;
        this.piecesAtOnce = this.BUNDLE_PIECES_AT_FIRST;
        this.bundleStartedAt = Date.now();
        this.bundleKeptBytes = 0;
        if (this.bundleUpload) this.bundleUpload.uploading = true; // its file stays put while it is sent.
        this.onBundleProgress(0, file.size);

        let kept: Set<number>;
        try {
            kept = await this.piecesOnTheServers(deployId, bundleId, pieces, file.size);
            await this.sendBundlePieces(file, deployId, bundleId, pieces, kept);
        } catch (e) {
            const error = this.firstErrorMessage(e?.error || e) || 'The connection to the server was lost.';
            this.endRun('FAILED', 'The bundle could not be uploaded', error);
            this.ns.showError(`The bundle could not be uploaded : ${error}`);
            return;
        }
        this.uploadingBundle = false;
        this.feedWatchFrom = Date.now(); // the servers have it from now on.
        this.onBundleProgress(file.size, file.size);
        const seconds = (Date.now() - this.bundleStartedAt) / 1000;
        const pace = file.size > this.bundleKeptBytes && seconds >= 1 ? `, ${this.megabytes((file.size - this.bundleKeptBytes) / seconds)}/s` : '';
        this.appendLog(`Uploaded ${file.name} : ${this.megabytes(file.size)} in ${pieces} piece(s)${pace}`);
        if (kept.size) this.appendLog(`${kept.size} of them were on the servers already, and were not sent again.`);

        try {
            const resp = await this.instanceS.deployAPIMakerAPICall({
                deployId,
                bundleId,
                uploadedPieces: pieces,
                uploadedBytes: file.size,
            });
            const errorMessage = this.firstErrorInResponse(resp?.success ? resp.data : null);
            if (!resp?.success) {
                this.endRun('FAILED', 'Unable to deploy the uploaded bundle', this.firstErrorMessage(resp));
            } else if (errorMessage) {
                this.endRun('FAILED', `Deployment did not complete on every server`, errorMessage);
                this.ns.showError(errorMessage);
            } else {
                this.bundleUpload?.clear();
                await this.onDeploySucceeded(<any>resp.data);
            }
        } catch (e) {
            this.endRun('FAILED', 'Unable to deploy the uploaded bundle', this.firstErrorMessage(e?.error || e));
            this.ns.showErrorFromResponse(e?.error || e, 'Unable to deploy the uploaded bundle');
        }
    }

    /**
     * What names the pieces of a bundle on the servers : the file itself, by its name, its size and its date. The same
     * file selected again finds its pieces, a bundle built again is another one.
     */
    private bundleIdOf(file: File): string {
        const digest = sha256(new TextEncoder().encode(`${file.name}|${file.size}|${file.lastModified}`));
        return Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('').substring(0, 40);
    }

    /** The pieces the servers have already. A server which does not answer the question has none : they are all sent. */
    private async piecesOnTheServers(deployId: string, bundleId: string, pieces: number, bytes: number): Promise<Set<number>> {
        try {
            const resp: any = await this.instanceS.deployAPIMakerAPICall({
                deployId,
                bundleId,
                askKept: true,
                uploadedPieces: pieces,
                uploadedBytes: bytes,
            });
            return new Set<number>(Array.isArray(resp?.data?.kept) ? resp.data.kept : []);
        } catch (e) {
            return new Set<number>();
        }
    }

    /** Sends the pieces the servers do not have, a few at a time. Throws the first failure : no piece is sent after it. */
    private sendBundlePieces(file: File, deployId: string, bundleId: string, pieces: number, kept: Set<number>): Promise<void> {
        const sizeOf = (piece: number) => Math.min(file.size - piece * this.BUNDLE_PIECE_BYTES, this.BUNDLE_PIECE_BYTES);
        const waiting: number[] = [];
        let sent = 0;
        for (let piece = 0; piece < pieces; piece++) {
            if (kept.has(piece)) sent += sizeOf(piece);
            else waiting.push(piece);
        }
        this.bundleKeptBytes = sent;
        if (sent) this.onBundleProgress(sent, file.size);
        return new Promise((resolve, reject) => {
            let sending = 0;
            let failure: any = null;
            const more = () => {
                if (failure) {
                    if (!sending) reject(failure);
                    return;
                }
                while (sending < this.piecesAtOnce && waiting.length) {
                    const piece = waiting.shift();
                    const start = piece * this.BUNDLE_PIECE_BYTES;
                    const blob = file.slice(start, start + sizeOf(piece));
                    const startedAt = Date.now();
                    sending++;
                    this.sendBundlePiece(deployId, bundleId, piece, pieces, blob, file.name).then(() => {
                        sending--;
                        sent += blob.size;
                        if (!failure) this.onBundleProgress(sent, file.size);
                        this.pacePieces(Date.now() - startedAt);
                        more();
                    }, e => {
                        sending--;
                        failure = failure || e;
                        more();
                    });
                }
                if (!sending && !waiting.length) resolve();
            };
            more();
        });
    }

    /** How many pieces go at once from now on, by how long the last one took. */
    private pacePieces(ms: number) {
        if (ms < this.BUNDLE_PIECE_QUICK_MS) this.piecesAtOnce = Math.min(this.BUNDLE_PIECES_MOST, this.piecesAtOnce + 1);
        else if (ms > this.BUNDLE_PIECE_SLOW_MS) this.piecesAtOnce = Math.max(this.BUNDLE_PIECES_LEAST, this.piecesAtOnce - 1);
    }

    /**
     * One piece, sent again when its request fails on the way : the connection dropped (0), or the server was busy,
     * restarting or slow (408, 429, 5xx). A refusal (400, 401, 403, 413) is final, and said at once.
     */
    private async sendBundlePiece(deployId: string, bundleId: string, piece: number, pieces: number, blob: Blob, name: string) {
        const form = new FormData();
        form.append('deployId', deployId);
        form.append('bundleId', bundleId);
        form.append('piece', String(piece));
        form.append('pieces', String(pieces));
        form.append('files', blob, name);
        for (let attempt = 1; ; attempt++) {
            try {
                await this.instanceS.deployAPIMakerPiece(form, deployId);
                return;
            } catch (e) {
                const status = e?.status;
                const again = status === 0 || status === 408 || status === 429 || status >= 500;
                if (!again || attempt >= this.BUNDLE_PIECE_TRIES) throw e;
                await this.instanceS.sleep(1000 * attempt);
            }
        }
    }

    /**
     * Bytes which reached the servers. Real progress and worth showing on its own : a bundle of 120 MB on a slow
     * link spends longer here than the install does, and until it is all there no server has anything to do.
     */
    private onBundleProgress(sent: number, total: number) {
        if (this.phase !== 'DEPLOYING') return;
        const progress = total ? Math.min(100, Math.floor((sent * 100) / total)) : 100;
        this.controllerPercent = Math.round((progress * this.BUNDLE_BAR_SHARE) / 100);
        this.subHeadline = progress >= 100
            ? 'Upload complete, waiting for the servers…'
            : `Uploading bundle — ${progress}% (${this.megabytes(sent)} of ${this.megabytes(total)})${this.bundlePace(sent, total)}`;
        if (this.bundleUpload) this.bundleUpload.progress = progress;
        this.recomputeOverall();
    }

    /** ` · 18.2 MB/s · 7s left`, once there is something to count it from. */
    private bundlePace(sent: number, total: number): string {
        const seconds = (Date.now() - this.bundleStartedAt) / 1000;
        const bytes = sent - this.bundleKeptBytes;
        if (seconds < 1 || bytes <= 0) return '';
        const speed = bytes / seconds;
        const left = Math.ceil((total - sent) / speed);
        return ` · ${this.megabytes(speed)}/s · ${left >= 60 ? `${Math.floor(left / 60)}m ${left % 60}s` : `${left}s`} left`;
    }

    private megabytes(bytes: number): string {
        return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    }

    async tarFileSelected(event: FileSelectEvent) {
        this.tarFile = event.currentFiles[0];
        this.ns.showInfo(`Click on upload button to start deployment.`);
    }

    /**
     * The deploy API returns one entry per server. An `error` on one is a failed install; an empty
     * entry is a server that never answered at all, which is just as much a reason not to restart the
     * cluster — half of it would come back on the old build.
     */
    private firstErrorInResponse(data: any): string {
        if (!Array.isArray(data)) return '';
        let silent = 0;
        for (const respObj of data) {
            if (!respObj) silent++;
            else if (respObj.error) return respObj.error.message || `${respObj.error}`;
        }
        return silent ? `${silent} server(s) did not report back before the deployment timed out.` : '';
    }

    private firstErrorMessage(resp: any): string {
        return resp?.errors?.[0]?.message || resp?.message || '';
    }

    // ══════════════════════════ Live progress events ══════════════════════════

    /**
     * Events from every server arrive on one socket, interleaved and out of order between servers.
     * Only `deployId` decides whether an event belongs here : a second admin tab may be watching a
     * different run, and events of a run this page did not start must be ignored outright.
     */
    private onProgressEvent(progress: IDeployAPIMakerProgress) {
        if (!progress || progress.deployId !== this.deployId) return;
        if (this.phase === 'IDLE') return;
        // Redis delivery and the HTTP response race each other, so a server's own COMPLETED event can
        // land after the run is already over. Cards and the log still take it; the headline does not.
        const isLive = this.phase === 'DEPLOYING';
        this.liveFeedMissing = false;

        if (progress.eventType === EDeployAPIMakerEventType.PLAN) {
            for (const server of progress.servers || []) this.ensureServerCard(server.serverId, server.serverName);
            this.refreshServerLogOptions();
            if (isLive) {
                this.subHeadline = this.servers.length === 1
                    ? 'Upgrading 1 server'
                    : `Upgrading ${this.servers.length} servers in parallel`;
            }
            this.appendLog(`Servers taking part : ${this.servers.map(o => o.serverName).join(', ')}`);
        } else if (progress.eventType === EDeployAPIMakerEventType.STAGE) {
            this.applyStageEvent(progress, isLive);
        } else if (progress.eventType === EDeployAPIMakerEventType.LOG) {
            for (const line of progress.logLines || []) this.appendLog(line, progress.serverName, progress.isErrorLog);
        } else if (progress.eventType === EDeployAPIMakerEventType.FINISHED) {
            // Only informational : the HTTP response is what actually ends the run, and it carries the
            // per-server errors. This just gets the headline right a moment earlier.
            if (isLive) this.subHeadline = progress.message || this.subHeadline;
        }

        if (isLive) this.recomputeOverall();
        this.scheduleRender();
    }

    private applyStageEvent(progress: IDeployAPIMakerProgress, isLive: boolean) {
        if (!progress.serverId) {
            // Controller scope : preparing / downloading / dispatching, before any server is involved.
            if (isLive) this.subHeadline = progress.message || this.subHeadline;
            if (progress.downloaded?.total > 0) {
                this.controllerPercent = 2 + Math.round(6 * (progress.downloaded.bytes / progress.downloaded.total));
            } else if (progress.stage) {
                this.controllerPercent = Math.max(this.controllerPercent, progress.percent || 0);
            }
            if (progress.stage !== EDeployAPIMakerStage.DOWNLOADING) this.appendLog(progress.message);
            return;
        }

        const card = this.ensureServerCard(progress.serverId, progress.serverName);
        card.stage = progress.stage;
        card.stageLabel = this.stageLabels[progress.stage] || progress.stage;
        card.message = progress.message || card.message;
        card.percent = Math.max(card.percent, progress.percent || 0);
        card.lastAt = progress.at;

        if (progress.stage === EDeployAPIMakerStage.COMPLETED) {
            card.status = 'DONE';
            card.percent = 100;
            card.deployedVersion = progress.deployedVersion;
            if (progress.deployedVersion) this.deployedVersion = progress.deployedVersion;
        } else if (progress.stage === EDeployAPIMakerStage.FAILED) {
            card.status = 'FAILED';
            card.error = progress.error;
        } else {
            card.status = 'RUNNING';
        }

        this.appendLog(`── ${progress.message}`, card.serverName);
    }

    /**
     * The bar is the mean of the servers once they are working, and the controller's own progress
     * before that. It never goes backwards : a server answering late would otherwise drag the mean
     * down and make a healthy deployment look like it lost ground.
     */
    private recomputeOverall() {
        let computed = this.controllerPercent;
        const working = this.servers.filter(o => o.percent > 0);
        if (working.length) {
            const sum = this.servers.reduce((total, o) => total + o.percent, 0);
            computed = this.serversStartAt + Math.round(((100 - this.serversStartAt) * (sum / this.servers.length)) / 100);
        }
        this.overallPercent = Math.min(100, Math.max(this.overallPercent, computed));

        const running = this.servers.filter(o => o.status === 'RUNNING');
        if (running.length) {
            const stages = Array.from(new Set(running.map(o => o.stageLabel))).filter(o => !!o);
            if (stages.length) this.subHeadline = stages.join(' · ');
        }
    }

    private ensureServerCard(serverId: string, serverName?: string): IDeployServerCard {
        let card = this.serverMap.get(serverId);
        if (!card) {
            card = {
                serverId,
                serverName: serverName || this.shortServerId(serverId),
                stage: null,
                stageLabel: 'Waiting',
                message: 'Waiting for the bundle',
                percent: 0,
                status: 'PENDING',
            };
            this.serverMap.set(serverId, card);
            this.servers = [...this.servers, card].sort((a, b) => a.serverName.localeCompare(b.serverName));
        } else if (serverName && card.serverName !== serverName && card.serverName === this.shortServerId(serverId)) {
            // The roster only knows ids; the real name turns up with that server's first own event.
            card.serverName = serverName;
            this.servers = [...this.servers].sort((a, b) => a.serverName.localeCompare(b.serverName));
            this.refreshServerLogOptions();
        }
        return card;
    }

    private shortServerId(serverId: string): string {
        return serverId ? `server ${serverId.substring(0, 8)}` : 'unknown server';
    }

    // ══════════════════════════ Restart & verification ══════════════════════════

    /**
     * Restarts every process and then waits until they answer again on the new version, showing the
     * count as it climbs. The old flow blanked the whole page behind a fixed 15 second countdown, which
     * was both a guess and the only thing on screen : this keeps the log and the server cards visible
     * and finishes the moment the cluster is actually back.
     */
    private async onDeploySucceeded(data?: any[]) {
        // The response is authoritative : its per-server entries carry the version that actually landed,
        // and it cannot lose a race with the websocket the way the COMPLETED events can.
        this.deployedVersion = (Array.isArray(data) ? data.find(o => o?.deployedVersion)?.deployedVersion : '') || this.deployedVersion;
        this.markAllServersDone();

        this.phase = 'RESTARTING';
        this.overallPercent = 100;
        this.headline = this.deployedVersion ? `Version ${this.deployedVersion} installed` : 'Installed';
        this.subHeadline = 'Restarting every backend process…';
        this.appendLog(`✔ Installed on every server. Restarting backend processes…`);
        this.flushPendingLines();
        this.ns.showSuccess('Your bundle uploaded successfully. System will restart');

        try {
            await this.instanceS.restartAllBackendProcesses();
        } catch (e) {
            // The restart is fire-and-forget on the backend, so a dropped response is expected : the
            // processes are on their way down as it is written.
            this.appendLog(`Restart request returned an error, continuing to wait for the servers.`);
        }

        await this.waitForClusterToComeBack();

        this.subHeadline = 'Reloading the page…';
        this.appendLog(`Reloading the admin UI.`);
        this.flushPendingLines();
        await this.instanceS.sleep(1200);
        window.location.reload();
    }

    /**
     * Polls the fleet until it reports the version that was just installed.
     *
     * "All processes report the new version" is not enough on its own : a redeploy of the same version
     * satisfies it before anything has restarted. Waiting to see the cluster go away first removes that
     * ambiguity, and a hard ceiling means a server that never returns cannot trap the page here.
     */
    private async waitForClusterToComeBack() {
        const deadline = Date.now() + 180_000;
        let sawOutage = false;

        await this.instanceS.sleep(2500); // let the processes actually go down before asking.

        while (Date.now() < deadline) {
            try {
                const processes: IDetailedSystemInfoObject[] = <any>(await this.instanceS.getFullSystemInfo().toPromise()).data || [];
                const upgraded = processes.filter(o => !this.deployedVersion || o.version === this.deployedVersion);

                if (processes.length) {
                    this.subHeadline = this.deployedVersion
                        ? `${upgraded.length} of ${processes.length} servers back on ${this.deployedVersion}`
                        : `${processes.length} servers back online`;
                }

                const allUpgraded = processes.length > 0 && upgraded.length === processes.length;
                if (allUpgraded && (sawOutage || Date.now() - this.startedAt > 20_000)) {
                    this.appendLog(`✔ ${processes.length} server(s) are back${this.deployedVersion ? ` on ${this.deployedVersion}` : ''}.`);
                    this.flushPendingLines();
                    return;
                }
            } catch (e) {
                // Expected while the processes are down : that outage is the signal we are waiting for.
                if (!sawOutage) {
                    sawOutage = true;
                    this.subHeadline = 'Servers are down, waiting for them to come back…';
                    this.appendLog(`Servers went down as expected, waiting for them to come back…`);
                    this.flushPendingLines();
                }
            }
            await this.instanceS.sleep(2000);
        }

        this.appendLog(`Gave up waiting after 3 minutes. Reloading anyway — check the server logs if the page does not come back.`);
        this.flushPendingLines();
    }

    /**
     * Squares the cards up with the response. A server whose COMPLETED event is still in flight would
     * otherwise sit at 96% for the rest of the page's life, next to a banner saying it all worked.
     */
    private markAllServersDone() {
        for (const card of this.servers) {
            if (card.status === 'FAILED') continue;
            card.status = 'DONE';
            card.percent = 100;
            card.stageLabel = this.stageLabels[EDeployAPIMakerStage.COMPLETED];
            card.message = this.deployedVersion ? `Deployed ${this.deployedVersion}` : 'Deployed';
        }
    }

    // ══════════════════════════ Console ══════════════════════════

    /** Rows of whichever tab is on screen. Returns the live array, never a copy, so `trackBy` holds. */
    get logLines(): ILogLine[] {
        return this.consoleTab === 'DEPLOY' ? this.deployLines : this.serverLines;
    }

    /** Keyed on the line's own id so appending never re-creates the rows already on screen. */
    trackLogLine(index: number, line: ILogLine): number {
        return line.id;
    }

    /**
     * Queues one line of deployment output. Nothing is rendered yet : npm can emit hundreds of lines a
     * second and each one would otherwise cost a change detection pass.
     */
    private appendLog(text: string, serverName?: string, err?: boolean) {
        if (!text) return;
        this.pendingLines.push({
            id: this.lineIdSeq++,
            time: new Date().toLocaleTimeString(),
            src: serverName,
            text,
            err,
        });
        this.scheduleRender();
    }

    /** Coalesces queued lines onto one timer tick : one render per burst instead of one per line. */
    private scheduleRender() {
        if (this.renderTimer) return;
        this.renderTimer = setTimeout(() => {
            this.renderTimer = null;
            this.flushPendingLines();
        }, 200);
    }

    /**
     * Moves the queued lines into the rendered array and decides what the scroll should do about it :
     * tail if the user is parked at the bottom, otherwise count them as unseen and leave the view
     * exactly where they put it. Reading the middle of a log must never be yanked away by new output.
     */
    private flushPendingLines() {
        clearTimeout(this.renderTimer);
        this.renderTimer = null;
        if (!this.pendingLines.length) return;
        const added = this.pendingLines;
        this.pendingLines = [];

        this.deployLines = this.deployLines.concat(added);
        if (this.deployLines.length > this.MAX_CONSOLE_LINES) {
            this.deployLines = this.deployLines.slice(this.deployLines.length - this.MAX_CONSOLE_LINES);
        }

        if (this.consoleTab !== 'DEPLOY') return; // not on screen : nothing to scroll, nothing unseen.
        if (this.follow) this.scrollLogPending = true;
        else this.unseenLines += added.length;
    }

    async selectConsoleTab(tab: 'DEPLOY' | 'SERVER') {
        if (this.consoleTab !== tab) {
            this.consoleTab = tab;
            // A tab arrives showing its newest output, which is what anyone switching to it wants.
            this.follow = true;
            this.unseenLines = 0;
            this.scrollLogPending = true;
        }
        clearInterval(this.serverLogTimer);

        if (tab === 'SERVER') {
            if (!this.selectedLogServerId && this.serverLogOptions.length) this.selectedLogServerId = this.serverLogOptions[0].value;
            await this.loadServerLog();
            // Keep it live while it is on screen : a deployment moves faster than a manual refresh.
            this.serverLogTimer = setInterval(() => {
                if (!this.loadingServerLog) this.loadServerLog().then();
            }, this.SERVER_LOG_REFRESH_MS);
        }
    }

    // ── Scrolling ───────────────────────────────────────────────────────────

    /**
     * The scroll listener lives outside Angular : a single drag fires scroll dozens of times, and each
     * one would otherwise run change detection over every rendered row. It re-enters the zone only on
     * the rare tick where the answer to "is the view at the bottom?" actually changed.
     */
    private attachLogScrollListener(el: HTMLDivElement) {
        this.logScrollHandler = () => {
            if (Date.now() < this.ignoreScrollUntil) return; // mid animation, not the user.
            const atBottom = el.scrollHeight - el.scrollTop - el.clientHeight <= this.BOTTOM_THRESHOLD_PX;
            if (atBottom === this.follow) return;

            this.zone.run(() => {
                this.follow = atBottom;
                if (atBottom) this.unseenLines = 0;
                this.cdr.markForCheck();
            });
        };
        this.zone.runOutsideAngular(() => el.addEventListener('scroll', this.logScrollHandler, { passive: true }));
    }

    private detachLogScrollListener() {
        if (this.logViewRef?.nativeElement && this.logScrollHandler) {
            this.logViewRef.nativeElement.removeEventListener('scroll', this.logScrollHandler);
        }
        this.logScrollHandler = null;
    }

    /**
     * @param smooth Animate it. Right for a deliberate jump, wrong for tailing a live stream : a smooth
     * scroll takes longer than the gap between bursts, so it would never actually arrive.
     */
    private scrollLogToBottom(smooth: boolean) {
        const el = this.logViewRef?.nativeElement;
        if (!el) return;
        if (smooth && el.scrollTo) {
            this.ignoreScrollUntil = Date.now() + 900; // longer than the animation, short enough not to feel stuck.
            el.scrollTo({
                top: el.scrollHeight,
                behavior: 'smooth',
            });
        } else {
            // An instant jump lands at the bottom in one event, which the handler reads as agreeing
            // with `follow` and drops : no suppression needed, and none wanted while output streams.
            el.scrollTop = el.scrollHeight;
        }
    }

    /** The "N new lines" pill, and the switch being turned back on : both mean "take me to the end". */
    jumpToLatest() {
        this.follow = true;
        this.unseenLines = 0;
        this.scrollLogToBottom(true);
    }

    onFollowToggled() {
        if (this.follow) this.jumpToLatest();
    }

    // ══════════════════════════ "Server logs" tab ══════════════════════════

    /**
     * Records how large each server's log file is right now. Everything past that mark is output this
     * deployment produced, which is what makes the tab show the deployment's own window of the log
     * rather than whatever the server happened to print earlier today.
     */
    private async captureServerLogBaseline() {
        this.logBaselineBytes.clear();
        try {
            const resp: any[] = <any>(await this.instanceS.getAllNativeProcessLogs(null, 1).toPromise()).data || [];
            for (const item of resp) {
                if (item?.serverId) this.logBaselineBytes.set(item.serverId, item.nativeProcessLogsTotalBytes || 0);
            }
        } catch (e) {
            // Not fatal : without a baseline the tab simply shows the tail of the file instead.
        }
    }

    private refreshServerLogOptions() {
        this.serverLogOptions = this.servers.map(o => ({
            name: o.serverName,
            value: o.serverId,
        }));
        if (!this.selectedLogServerId && this.serverLogOptions.length) this.selectedLogServerId = this.serverLogOptions[0].value;
    }

    async onLogServerChanged() {
        await this.loadServerLog();
    }

    async loadServerLog() {
        if (!this.selectedLogServerId) return;
        this.loadingServerLog = true;

        try {
            const resp: any[] = <any>(await this.instanceS.getAllNativeProcessLogs(this.selectedLogServerId, this.SERVER_LOG_MAX_LINES).toPromise()).data || [];
            const item = resp?.[0];
            const text: string = item?.nativeProcessLogsText || '';
            const totalBytes: number = item?.nativeProcessLogsTotalBytes || 0;
            const returnedBytes: number = item?.nativeProcessLogsReturnedBytes || 0;
            const baseline = this.logBaselineBytes.get(this.selectedLogServerId);

            let visibleText: string;
            if (baseline === undefined) {
                visibleText = text;
                this.serverLogNote = 'Showing the tail of this server log.';
            } else {
                const newBytes = totalBytes - baseline;
                if (newBytes <= 0) {
                    visibleText = '';
                    this.serverLogNote = 'This server has not written anything since the deployment started.';
                } else if (newBytes > returnedBytes) {
                    // More was written than the tail we asked for : show all of it and say so.
                    visibleText = text;
                    this.serverLogNote = `More than the last ${this.SERVER_LOG_MAX_LINES.toLocaleString()} lines were written since the deployment started — showing the newest of them.`;
                } else {
                    visibleText = this.tailByBytes(text, newBytes);
                    this.serverLogNote = 'Showing everything this server logged since the deployment started.';
                }
            }
            this.setServerLines(visibleText);
        } catch (e) {
            // A server in the middle of npm install can be slow enough to time this out. Say so quietly
            // rather than replacing what is already on screen.
            this.serverLogNote = 'Could not read this server log just now — the server is busy deploying. Retrying…';
        }

        this.loadingServerLog = false;
        if (this.consoleTab === 'SERVER') this.renderServerLines();
    }

    /**
     * Turns the polled log text into rows.
     *
     * The poll returns the whole window every few seconds, but that window only ever grows at the end,
     * so the rows are keyed by position : the lines already on screen keep their DOM nodes and the
     * browser keeps the scroll exactly where the reader left it. Only the new tail is really new.
     */
    private setServerLines(text: string) {
        const lines = text ? text.split(/\r?\n/) : [];
        while (lines.length && !lines[lines.length - 1].trim()) lines.pop(); // drop the trailing blank

        const previousCount = this.serverLines.length;
        this.serverLines = lines.map((line, index) => ({
            id: index,
            text: line,
        }));

        if (this.consoleTab !== 'SERVER') return;
        const added = this.serverLines.length - previousCount;
        if (this.follow) this.scrollLogPending = true;
        else if (added > 0) this.unseenLines += added;
    }

    /** Re-tails the server tab after a poll that changed nothing but the note. */
    private renderServerLines() {
        if (this.follow) this.scrollLogPending = true;
    }

    /**
     * Last `byteCount` UTF-8 bytes of `text`, trimmed forward to the next line break so the view never
     * opens on half a line. Byte-accurate rather than character-accurate because the byte count comes
     * from a file size on the server.
     */
    private tailByBytes(text: string, byteCount: number): string {
        if (!text || byteCount <= 0) return '';
        const encoded = new TextEncoder().encode(text);
        if (byteCount >= encoded.length) return text;

        const sliced = new TextDecoder().decode(encoded.slice(encoded.length - byteCount));
        const firstBreak = sliced.indexOf('\n');
        return firstBreak >= 0 ? sliced.substring(firstBreak + 1) : sliced;
    }

    // ══════════════════════════ Misc ══════════════════════════

    async loadAPIMakerVersions() {
        let pkgName = '@sava-info-systems/api-maker';
        if (this.authS.backendSettings?.extensions) pkgName = '@sava-info-systems/api-maker-with-extensions';
        // API Maker v4 : the versions of its own package (every machine has the same ones).
        if (this.authS.backendSettings?.releasePackage) pkgName = this.authS.backendSettings.releasePackage;

        try {
            const resp: any = await this.feStoreCS.getNpmPackageVersions(this.BE_HOST_PORT, pkgName);
            if (resp.success) {
                this.versions = resp.data.map(o => {
                    return { name: o };
                }).reverse();
            } else this.ns.showError(resp.message);
        } catch (e) {
            // npm answers "Not found" for a package it has no version of yet : the list says so, it is no error.
            if (e?.error?.errors?.[0]?.message === 'Not found') {
                this.versionsEmpty = `npm has no version of ${pkgName} yet`;
                return;
            }
            this.ns.showErrorFromResponse(e.error || e, `Unable to get the list of versions.`);
        }
    }

    /** `4m 12s` : minutes only once there are any, so a short deployment does not read as "0m 9s". */
    get elapsedLabel(): string {
        const minutes = Math.floor(this.elapsedSeconds / 60);
        const seconds = this.elapsedSeconds % 60;
        return minutes ? `${minutes}m ${seconds}s` : `${seconds}s`;
    }

    /** True while the bar should animate : a stage is running but reports no sub-progress of its own. */
    get isBarWorking(): boolean {
        return this.phase === 'DEPLOYING' || this.phase === 'RESTARTING';
    }

    /** Lets the user close the panel after a failure and try again without leaving the page. */
    dismissPanel() {
        this.started = false;
        this.phase = 'IDLE';
        this.overallPercent = 0;
        this.controllerPercent = 0;
        this.servers = [];
        this.serverMap.clear();
        clearInterval(this.serverLogTimer);
    }
}
