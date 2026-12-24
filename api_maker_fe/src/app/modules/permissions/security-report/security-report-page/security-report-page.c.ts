import { ChangeDetectionStrategy, ChangeDetectorRef, Component, ElementRef, OnDestroy, OnInit, ViewChild } from '@angular/core';
import { Router } from '@angular/router';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { cmLabel, cmText, confirmMessage } from 'common/app/utils/confirm-message';
import { ConfirmationService } from 'primeng/api';
import { Subscription } from 'rxjs';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { EventCenterCS } from '../../../../../../common/app/services/event-center-c.s';
import { NavigationCS } from '../../../../../../common/app/services/navigation-c.s';
import { ELocalStorage } from '../../../../../../common/app/enums/ELocalStorage';
import { EQueryParam } from '../../../../../../common/app/enums/EQueryParam';
import { EGitSyncType } from '../../../../enums/shared/git/EGitSyncType';
import { gitKindFolder } from '../../../../services/utils/git-folder-names';
import {
    ESecurityActionKind,
    ESecurityAutoScanOutcome,
    ESecurityCategory,
    ESecurityFindingStatus,
    ESecuritySeverity,
    SECURITY_DATABASE_PURPOSES,
    SECURITY_SEVERITY_ORDER,
    SECURITY_SEVERITY_WEIGHT,
    getSecurityGradeLabel,
} from '../../../../enums/shared/security/ESecurityReport';
import {
    ISecurityActionOption,
    ISecurityActionRequest,
    ISecurityAutoScanStatus,
    ISecurityFinding,
    ISecurityReport,
    ISecurityScanSettings,
    ISecurityScopeDatabase,
    TSecurityExportFormat,
} from '../../../../interfaces/shared/models/ISecurityReport';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { SecurityFixDialogC } from '../security-fix-dialog/security-fix-dialog.c';
import { SECURITY_CATEGORIES, SECURITY_CODE_KINDS, SECURITY_SEVERITIES } from '../security-report-labels';
import { SECURITY_REPORT_TOKENS } from '../security-report.styles';
import { SecurityPrintS } from '../services/security-print.s';
import { SecurityReportS } from '../services/security-report.s';

/** One line of the list : the finding and what it is about, in words. */
interface IFindingRow {
    finding: ISecurityFinding;
    icon: string;
    primary: string;
    secondary: string;
    /** The findings which go with it, listed under it. */
    below: IFindingRow[];
}

interface ICategoryGroup {
    key: ESecurityCategory;
    title: string;
    question: string;
    icon: string;
    rows: IFindingRow[];
    /** The findings of the group, with the ones listed under another one. */
    count: number;
    /** The worst severity of the visible findings, the colour of the count. */
    worst: ESecuritySeverity;
}

interface ITrend {
    width: number;
    height: number;
    line: string;
    area: string;
    lastX: number;
    lastY: number;
    delta: number;
    tooltip: string;
}

/** One card of the overview : a question of the scan and how many open findings answer it. */
interface ICategoryCard {
    key: ESecurityCategory;
    title: string;
    question: string;
    icon: string;
    open: number;
    /** Open, skipped and fixed. */
    total: number;
    worst: ESecuritySeverity;
    segments: { severity: ESecuritySeverity; count: number }[];
}

type TStatusFilter = 'OPEN' | 'SKIPPED' | 'FIXED' | 'ALL';

/** The overview (score, severities, categories, what to fix first) or the findings (list and detail). */
type TView = 'overview' | 'findings';

/** How often the page asks the backend what the automatic scans did (a cheap route : one document and one redis key). */
const AUTO_STATUS_REFRESH_MS = 30_000;

/** How many scans the trend of the score shows. */
const TREND_POINTS = 24;

/** The actions with nothing to choose and no code to show : asked once, then made. */
const SAID_IN_ONE_SENTENCE = [
    ESecurityActionKind.ADD_TOKEN_FIELD,
    ESecurityActionKind.ACTIVATE_HOOK,
    ESecurityActionKind.SET_HOOK_GROUPS,
    ESecurityActionKind.SET_COLUMN_RULES,
    ESecurityActionKind.DELETE_GROUP,
];

const OUTCOME_LABELS: { [outcome: string]: string } = {
    [ESecurityAutoScanOutcome.CHANGED]: 'the report changed',
    [ESecurityAutoScanOutcome.UNCHANGED]: 'scanned, no change',
    [ESecurityAutoScanOutcome.NO_INPUT_CHANGE]: 'nothing changed, no scan needed',
    [ESecurityAutoScanOutcome.BUSY]: 'postponed, the server was busy',
    [ESecurityAutoScanOutcome.FAILED]: 'failed',
    [ESecurityAutoScanOutcome.DISABLED]: 'switched off',
};

/**
 * APIs Security Report & Actions.
 *
 * Two views. The overview, where the page opens : the score, the open findings by severity and by category, the
 * findings to fix first, what was scanned and the automatic scans. The findings : on the left the summary folded to
 * one line and the findings grouped by category, on the right the selected finding with its evidence, the request
 * which exploits it, and the actions which fix or skip it. Every action goes back to the backend, which changes the
 * account and scans it again, so the page always shows the state after the change.
 */
@Component({
    selector: 'app-security-report-page',
    templateUrl: './security-report-page.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [SECURITY_REPORT_TOKENS, `
        :host { display: block; }
        .sr-page { position: relative; display: flex; flex-direction: column; gap: 8px; height: calc(100vh - 52px); font-size: var(--sr-fs); }
        .sr-card { background: var(--surface-1); border: 1px solid var(--sr-card-border); border-radius: 10px; display: flex; flex-direction: column; min-height: 0; box-shadow: 0 1px 3px rgba(var(--am-slate-00-rgb), .16); }
        .sr-spacer { flex: 1; }
        .sr-muted { color: var(--content-tertiary); }
        .sr-page > p-progressspinner { position: absolute; left: 50%; top: 45%; transform: translate(-50%, -50%); z-index: 5; }

        /* bar */
        .sr-bar { flex: 0 0 auto; flex-direction: row; align-items: center; gap: 12px; padding: 6px 8px 6px 14px; background-image: var(--am-grad-brand-tint-16); }
        .sr-bar-title { display: flex; align-items: center; gap: 8px; font-weight: 700; color: var(--content-primary); white-space: nowrap; }
        .sr-head-icon { width: 18px; height: 18px; }
        .sr-amp { color: var(--content-tertiary); font-weight: 600; }
        .sr-views { margin-left: 6px; }
        .sr-views .dlg-seg__btn:not(.is-on) .dlg-seg__count[class*="sev-"] { color: var(--sev); background: rgba(var(--sev-rgb), .15); }
        .sr-bar-meta { min-width: 0; color: var(--content-tertiary); font-size: var(--sr-fs-sm); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; cursor: default; }
        .sr-bar-meta i { margin-right: 3px; }
        .sr-head-tools { display: flex; align-items: center; gap: 4px; flex: 0 0 auto; }
        .sr-icon-btn { display: inline-flex; align-items: center; justify-content: center; min-width: 30px; height: 30px; padding: 0 7px; border-radius: 7px; border: 1px solid transparent; background: transparent; color: var(--content-secondary); cursor: pointer; }
        .sr-icon-btn:hover:not(:disabled) { background: var(--surface-hover); color: var(--content-primary); border-color: var(--sr-hairline); }
        .sr-icon-btn:disabled { opacity: .4; cursor: default; }
        .sr-docs-logo { height: 18px; }
        .sr-scan-btn { display: inline-flex; align-items: center; gap: 7px; height: 30px; padding: 0 14px; border-radius: 7px; border: 0; background-image: var(--am-grad-brand); color: var(--content-on-brand); font-weight: 600; cursor: pointer; box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .3); white-space: nowrap; }
        .sr-scan-btn:hover:not(:disabled) { background-image: var(--am-grad-brand-3-hover); }
        .sr-scan-btn:disabled { opacity: .75; cursor: default; }
        .sr-scan-btn.big { height: 38px; padding: 0 20px; }

        /* score ring, shared by the overview and the folded summary */
        .sr-ring { position: relative; flex: 0 0 auto; width: 76px; height: 76px; cursor: help; }
        .sr-ring svg { width: 100%; height: 100%; transform: rotate(-90deg); overflow: visible; }
        .sr-ring circle { fill: none; stroke-width: 11; }
        .sr-ring .track { stroke: rgba(var(--grade-rgb), .15); }
        .sr-ring .value { stroke: var(--grade); stroke-linecap: round; transition: stroke-dasharray .8s ease; }
        .sr-ring-txt { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; }
        .sr-ring-txt .n { font-size: 1.5rem; font-weight: 800; line-height: 1; color: var(--content-primary); font-variant-numeric: tabular-nums; }
        .sr-ring-txt .of { font-size: var(--sr-fs-xs); color: var(--content-tertiary); margin-top: 2px; }
        .sr-grade { position: absolute; right: -4px; bottom: -1px; width: 24px; height: 24px; border-radius: 50%; display: flex; align-items: center; justify-content: center; font-weight: 800; font-size: var(--sr-fs-sm); color: var(--content-on-brand); background: var(--grade); box-shadow: 0 0 0 3px var(--surface-1); }
        .sr-ring.sm { width: 44px; height: 44px; cursor: inherit; }
        .sr-ring.sm circle { stroke-width: 12; }
        .sr-ring.sm .sr-ring-txt .n { font-size: 1rem; }
        .sr-ring.sm .sr-grade { width: 18px; height: 18px; right: -5px; bottom: -3px; font-size: var(--sr-fs-xs); box-shadow: 0 0 0 2px var(--surface-1); }
        .sr-verdict-label { font-size: 1.125rem; font-weight: 800; color: var(--grade); line-height: 1.25; }
        .sr-verdict-sub { color: var(--content-secondary); margin-top: 2px; }

        /* ── overview : one narrow column in the middle of the page ── */
        .sr-overview { flex: 1 1 auto; min-height: 0; overflow: auto; padding: 6px 2px 20px; }
        .sr-ov { width: 100%; max-width: 980px; margin: 0 auto; display: flex; flex-direction: column; gap: 10px; }
        .sr-ov > * { flex-shrink: 0; }
        .sr-card-head { display: flex; align-items: center; gap: 8px; padding: 8px 14px; border-bottom: 1px solid var(--sr-hairline); }
        .sr-card-head .t { font-weight: 700; color: var(--content-primary); }

        /* score and severities */
        .sr-hero { padding: 14px 18px 12px; gap: 12px; background: radial-gradient(70% 140% at 0% 0%, rgba(var(--grade-rgb), .12) 0%, transparent 60%), var(--surface-1); }
        .sr-score { display: flex; align-items: center; gap: 18px; min-width: 0; }
        .sr-verdict { flex: 1; min-width: 0; }
        .sr-verdict-sub { display: flex; align-items: center; flex-wrap: wrap; gap: 6px 14px; }
        .sr-trend { display: inline-flex; align-items: center; gap: 8px; color: var(--grade); }
        .sr-trend svg { overflow: visible; }
        .sr-trend .line { fill: none; stroke: currentColor; stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
        .sr-trend .area { fill: currentColor; fill-opacity: .14; stroke: none; }
        .sr-trend .last { fill: currentColor; stroke: var(--surface-1); stroke-width: 2; }
        .sr-delta { font-size: var(--sr-fs-xs); font-weight: 700; padding: 1px 8px; border-radius: 999px; cursor: help; white-space: nowrap; }
        .sr-delta i { font-size: var(--sr-fs-xs); }
        .sr-delta.up { color: var(--sr-ok); background: rgba(var(--sr-ok-rgb), .14); }
        .sr-delta.down { color: var(--sev-critical); background: rgba(var(--sev-critical-rgb), .14); }
        .sr-delta.flat { color: var(--content-tertiary); background: var(--surface-hover); }
        .sr-review-btn { flex: 0 0 auto; }
        .sr-review-btn i { font-size: var(--sr-fs-xs); }
        .sr-sev-tiles { display: flex; flex-wrap: wrap; gap: 6px; padding-top: 12px; border-top: 1px solid var(--sr-hairline); }
        .sr-sev-tile { display: inline-flex; align-items: center; gap: 6px; padding: 3px 12px 3px 10px; border-radius: 999px; border: 1px solid rgba(var(--sev-rgb), .3); background: rgba(var(--sev-rgb), .08); color: var(--content-secondary); cursor: pointer; line-height: 1.5; transition: background-color .15s, border-color .15s; }
        .sr-sev-tile b { color: var(--sev); font-weight: 800; font-variant-numeric: tabular-nums; }
        .sr-sev-tile .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--sev); }
        .sr-sev-tile:hover:not(:disabled) { background: rgba(var(--sev-rgb), .18); border-color: var(--sev); }
        .sr-sev-tile.zero { opacity: .45; cursor: default; background: transparent; }

        /* what brings the next grade, and what was done */
        .sr-next { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 14px; font-size: var(--sr-fs-sm); color: var(--content-tertiary); }
        .sr-next b { color: var(--content-primary); }
        .sr-next .done { color: var(--sr-ok); }

        /* who sees every row, the databases */
        .sr-facts-list { display: flex; flex-direction: column; padding: 4px 14px 10px; font-size: var(--sr-fs-sm); }
        .sr-fact { display: flex; align-items: center; gap: 12px; min-width: 0; padding: 5px 0; color: var(--content-secondary); }
        .sr-fact b { flex: 0 1 34%; min-width: 0; font-weight: 600; color: var(--content-primary); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .sr-fact span { flex: 1 1 0; min-width: 0; }
        .sr-fact .by { color: var(--content-tertiary); }
        .sr-fact p-dropdown { flex: 0 0 170px; }

        /* categories : one line each, two columns */
        .sr-cat-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); grid-template-rows: repeat(3, auto); grid-auto-flow: column; gap: 2px 12px; padding: 6px 8px; }
        .sr-cat { display: flex; align-items: center; gap: 10px; min-width: 0; padding: 7px 8px; border: 0; border-radius: 8px; background: transparent; color: var(--content-secondary); text-align: left; cursor: pointer; }
        .sr-cat:hover:not(.static):not(:disabled) { background: var(--surface-hover); }
        .sr-cat:disabled, .sr-cat.static { cursor: default; }
        .sr-cat-icon { width: 26px; height: 26px; flex: 0 0 auto; border-radius: 7px; display: inline-flex; align-items: center; justify-content: center; font-size: var(--sr-fs-xs); background: rgba(var(--am-blue-66-rgb), .12); color: var(--content-link); }
        .sr-cat-title { flex: 0 0 auto; font-weight: 600; color: var(--content-primary); white-space: nowrap; }
        .sr-cat-q { flex: 1; min-width: 0; color: var(--content-tertiary); font-size: var(--sr-fs-sm); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .sr-cat-bar { flex: 0 1 150px; min-width: 40px; margin-left: auto; display: flex; gap: 2px; height: 5px; border-radius: 999px; overflow: hidden; }
        .sr-cat-bar span { flex: 1 1 0; min-width: 4px; background: var(--sev); }
        .sr-cat.clear .sr-cat-title { margin-right: auto; }
        .sr-cat-count { flex: 0 0 auto; min-width: 26px; height: 22px; padding: 0 8px; border-radius: 999px; display: inline-flex; align-items: center; justify-content: center; font-size: var(--sr-fs-sm); font-weight: 800; color: var(--sev); background: rgba(var(--sev-rgb), .15); }
        .sr-cat-ok { flex: 0 0 auto; color: var(--sr-ok); font-size: var(--sr-fs-sm); font-weight: 600; white-space: nowrap; }
        .sr-cat-ok i { font-size: var(--sr-fs-xs); }

        /* what was scanned and the automatic scans */
        .sr-scanned-line { display: flex; align-items: center; gap: 12px; padding: 9px 14px; border-bottom: 1px solid var(--sr-hairline); min-width: 0; }
        .sr-scanned-label { flex: 0 0 auto; font-weight: 600; color: var(--content-primary); }
        .sr-scanned-label i { font-size: var(--sr-fs-xs); color: var(--content-tertiary); margin-right: 4px; }
        .sr-scope { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 16px; min-width: 0; font-size: var(--sr-fs-sm); color: var(--content-tertiary); }
        .sr-stat { white-space: nowrap; }
        .sr-stat b { font-weight: 700; color: var(--content-primary); font-variant-numeric: tabular-nums; }
        .sr-scope-warn { color: var(--sev-medium); cursor: help; white-space: nowrap; }

        /* first scan */
        .sr-first { flex-direction: row; align-items: center; gap: 18px; padding: 18px 20px; }
        .sr-first-icon { width: 48px; height: 48px; flex: 0 0 auto; border-radius: 14px; display: flex; align-items: center; justify-content: center; font-size: 1.3rem; color: var(--content-on-brand); background-image: var(--am-grad-brand); box-shadow: 0 4px 14px rgba(var(--am-blue-35-rgb), .3); }
        .sr-first-body { flex: 1; min-width: 0; }
        .sr-first-title { font-size: 1.05rem; font-weight: 700; color: var(--content-primary); }
        .sr-first-text { color: var(--content-tertiary); margin: 2px 0 6px; line-height: 1.5; }
        .sr-first .sr-switch-row { color: var(--content-tertiary); font-size: var(--sr-fs-sm); }

        /* automatic scans */
        .sr-auto-head { display: flex; align-items: center; gap: 8px; padding: 8px 10px 8px 14px; cursor: pointer; user-select: none; border-radius: 10px; }
        .sr-auto-head:hover { background: var(--surface-hover); }
        .sr-auto-icon { color: var(--content-tertiary); font-size: var(--sr-fs-sm); }
        .sr-auto-title { font-weight: 600; color: var(--content-primary); white-space: nowrap; }
        .sr-state { display: inline-flex; align-items: center; gap: 6px; font-size: var(--sr-fs-xs); padding: 1px 8px; border-radius: 999px; background: var(--surface-hover); color: var(--content-tertiary); white-space: nowrap; }
        .sr-state .dot { position: relative; width: 7px; height: 7px; border-radius: 50%; background: currentColor; }
        .sr-state.st-on { color: var(--sr-ok); background: rgba(var(--sr-ok-rgb), .12); }
        .sr-state.st-on .dot::after { content: ''; position: absolute; inset: 0; border-radius: 50%; background: currentColor; animation: sr-ping 2s ease-out infinite; }
        .sr-state.st-off { color: var(--sev-medium); background: rgba(var(--sev-medium-rgb), .12); }
        @keyframes sr-ping { 0% { transform: scale(1); opacity: .7; } 70%, 100% { transform: scale(2.6); opacity: 0; } }
        .sr-chevron { font-size: var(--sr-fs-xs); color: var(--content-tertiary); transition: transform .2s; margin-left: 2px; }
        .sr-chevron.open { transform: rotate(180deg); }
        .play { color: var(--sr-ok); font-size: var(--sr-fs-sm); }
        .sr-auto-line { flex: 1; min-width: 0; font-size: var(--sr-fs-sm); color: var(--content-tertiary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .sr-scanned .sr-auto-head { border-radius: 0 0 10px 10px; }
        .sr-auto-body { padding: 0 14px 12px; }
        .sr-switch-row { display: flex; align-items: center; gap: 10px; margin: 0; padding: 4px 0; color: var(--content-secondary); cursor: pointer; font-weight: 400; }
        .sr-switch-row.off { color: var(--content-muted); }
        .sr-facts { display: grid; grid-template-columns: auto 1fr; gap: 5px 14px; margin-top: 8px; padding: 10px 12px; border-radius: 8px; background: var(--surface-inset); border: 1px solid var(--sr-hairline); font-size: var(--sr-fs-sm); line-height: 1.45; }
        .sr-facts .k { color: var(--content-tertiary); white-space: nowrap; }
        .sr-facts .v { color: var(--content-secondary); min-width: 0; }
        .sr-facts .v.ko { color: var(--sev-critical); }
        .sr-facts b { font-weight: 600; }
        .sr-facts .o-CHANGED { color: var(--sr-ok); }
        .sr-facts .o-FAILED { color: var(--sev-critical); }
        .sr-facts .o-BUSY, .sr-facts .o-DISABLED { color: var(--sev-medium); }
        .sr-auto-none { margin-top: 8px; font-size: var(--sr-fs-sm); color: var(--content-tertiary); line-height: 1.5; }

        /* ── findings ── */
        .sr-layout { flex: 1 1 auto; display: flex; gap: 8px; min-height: 0; }
        .sr-left { width: 470px; min-width: 410px; display: flex; flex-direction: column; gap: 8px; min-height: 0; }
        .sr-right { flex: 1; min-width: 0; display: flex; flex-direction: column; }
        .sr-findings { flex: 1 1 auto; overflow: hidden; }

        /* the folded summary */
        .sr-mini { flex: 0 0 auto; overflow: hidden; background: radial-gradient(80% 160% at 0% 0%, rgba(var(--grade-rgb), .12) 0%, transparent 60%), var(--surface-1); }
        .sr-mini-head { display: flex; align-items: center; gap: 14px; padding: 10px 14px 8px; cursor: pointer; user-select: none; }
        .sr-mini-text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
        .sr-mini .sr-verdict-label { font-size: 1rem; }
        .sr-mini .sr-verdict-sub { font-size: var(--sr-fs-sm); margin-top: 0; }
        .sr-mini .sr-chevron { font-size: var(--sr-fs-sm); }
        .sr-sev-chips { display: flex; flex-wrap: wrap; gap: 6px; padding: 0 14px 10px; }
        .sr-sev-chip { display: inline-flex; align-items: center; gap: 5px; padding: 2px 10px 2px 8px; border-radius: 999px; border: 1px solid rgba(var(--sev-rgb), .28); background: rgba(var(--sev-rgb), .07); color: var(--content-secondary); font-size: var(--sr-fs-sm); line-height: 1.4; cursor: pointer; transition: background-color .15s, border-color .15s; }
        .sr-sev-chip b { color: var(--sev); font-weight: 800; font-variant-numeric: tabular-nums; }
        .sr-sev-chip .dot { width: 7px; height: 7px; border-radius: 50%; background: var(--sev); }
        .sr-sev-chip:hover { background: rgba(var(--sev-rgb), .15); }
        .sr-sev-chip.active { background: rgba(var(--sev-rgb), .22); border-color: var(--sev); color: var(--content-primary); }
        .sr-mini-more { border-top: 1px solid var(--sr-hairline); max-height: 46vh; overflow: auto; }
        .sr-mini-more .sr-scope { padding: 9px 14px; }
        .sr-mini-more .sr-auto { border-top: 1px solid var(--sr-hairline); }
        .sr-mini-more .sr-auto-head { border-radius: 0; }

        /* toolbar */
        .sr-toolbar { display: flex; flex-direction: column; align-items: stretch; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--sr-hairline); }
        .sr-seg { flex: 0 0 auto; display: flex; }
        .sr-seg .dlg-seg__btn { flex: 1 1 0; justify-content: center; }
        .sr-search { position: relative; }
        .sr-search input { width: 100%; height: 30px; padding: 0 26px 0 28px; border-radius: 8px; border: 1px solid var(--sr-hairline); background: var(--surface-inset); color: var(--content-primary); font-size: var(--sr-fs-sm); outline: none; }
        .sr-search input::placeholder { color: var(--content-muted); }
        .sr-search input:focus { border-color: var(--border-brand); box-shadow: 0 0 0 3px rgba(var(--am-blue-66-rgb), .12); }
        .sr-search > .fa-search { position: absolute; left: 10px; top: 50%; transform: translateY(-50%); font-size: var(--sr-fs-xs); color: var(--content-muted); }
        .sr-search-clear { position: absolute; right: 9px; top: 50%; transform: translateY(-50%); color: var(--content-muted); cursor: pointer; font-size: var(--sr-fs-sm); }
        .sr-filter-note { display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 6px 14px; font-size: var(--sr-fs-sm); color: var(--content-tertiary); border-bottom: 1px solid var(--sr-hairline); background: rgba(var(--am-blue-66-rgb), .04); }
        .sr-filter-note a { white-space: nowrap; }
        .sr-filter-note b { color: var(--content-secondary); font-weight: 600; }
        .sr-sev-tag { color: var(--sev); font-weight: 700; }

        /* list */
        .sr-list { overflow: auto; flex: 1; min-height: 0; padding-bottom: 8px; outline: none; }
        .sr-list:focus-visible .sr-row.selected { box-shadow: 0 0 0 2px rgba(var(--am-blue-66-rgb), .45); }
        .sr-group-head { display: flex; align-items: center; gap: 8px; padding: 9px 14px 7px 12px; cursor: pointer; position: sticky; top: 0; z-index: 1; background: var(--surface-1); user-select: none; }
        .sr-group-head::after { content: ''; position: absolute; left: 12px; right: 12px; bottom: 0; height: 1px; background: var(--sr-hairline); }
        .sr-caret { font-size: var(--sr-fs-xs); color: var(--content-muted); width: 10px; transition: transform .15s; }
        .sr-caret.open { transform: rotate(90deg); }
        .sr-group-icon { width: 24px; height: 24px; border-radius: 7px; display: inline-flex; align-items: center; justify-content: center; background: rgba(var(--am-blue-66-rgb), .1); color: var(--content-link); font-size: var(--sr-fs-xs); flex: 0 0 auto; }
        .sr-group-title { flex: 1; min-width: 0; font-weight: 700; color: var(--content-primary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .sr-group-count { flex: 0 0 auto; min-width: 24px; height: 20px; padding: 0 7px; border-radius: 999px; display: inline-flex; align-items: center; justify-content: center; font-size: var(--sr-fs-xs); font-weight: 800; color: var(--sev); background: rgba(var(--sev-rgb), .14); }
        .sr-group + .sr-group { margin-top: 4px; }
        .sr-row { display: flex; align-items: flex-start; gap: 10px; margin: 6px 8px; padding: 8px 10px; border-radius: 8px; cursor: pointer; position: relative; border: 1px solid var(--border-subtle); }
        .sr-group-head + .sr-row { margin-top: 8px; }
        .sr-row:hover { background: var(--surface-hover); border-color: var(--border-brand); }
        .sr-row.selected { background: rgba(var(--am-blue-66-rgb), .1); border-color: rgba(var(--am-blue-66-rgb), .3); }
        .sr-row-body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
        .sr-row-title { line-height: 1.4; color: var(--content-primary); display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
        .sr-row-meta { display: flex; align-items: baseline; gap: 8px; min-width: 0; font-size: var(--sr-fs-sm); }
        .sr-pill { flex: 0 0 auto; font-weight: 700; color: var(--sev); white-space: nowrap; }
        .sr-pill::before { content: ''; display: inline-block; width: 7px; height: 7px; margin-right: 6px; border-radius: 50%; background: var(--sev); vertical-align: 1px; }
        .sr-row-target { min-width: 0; color: var(--content-tertiary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
        .sr-row-target i { margin-right: 5px; font-size: var(--sr-fs-xs); opacity: .8; }
        .sr-row-target b { font-weight: 600; color: var(--content-secondary); margin-right: 6px; }
        .sr-row.skipped, .sr-row.fixed { opacity: .6; }
        .sr-row.sub { margin-left: 26px; }
        .sr-closes { flex: 0 0 auto; align-self: center; display: inline-flex; align-items: center; gap: 5px; padding: 1px 8px; border-radius: 999px; border: 1px solid var(--sr-hairline); background: var(--surface-inset); color: var(--content-secondary); font-size: var(--sr-fs-xs); cursor: pointer; }
        .sr-closes:hover { border-color: var(--border-brand); color: var(--content-primary); }
        .sr-closes i { transition: transform .15s; }
        .sr-closes.open i { transform: rotate(90deg); }
        .sr-row.fixed .sr-row-title { text-decoration: line-through; }
        .sr-row-status { flex: 0 0 auto; align-self: center; display: inline-flex; align-items: center; gap: 4px; font-size: var(--sr-fs-xs); padding: 1px 8px; border-radius: 999px; }
        .sr-row-status i { font-size: var(--sr-fs-xs); }
        .st-SKIPPED { color: var(--sev-medium); background: rgba(var(--sev-medium-rgb), .12); }
        .st-FIXED { color: var(--sr-ok); background: rgba(var(--sr-ok-rgb), .12); }
        .sr-list-empty { padding: 40px 20px; text-align: center; color: var(--content-tertiary); }
        .sr-list-empty .icon { width: 54px; height: 54px; border-radius: 16px; margin: 0 auto 12px; display: flex; align-items: center; justify-content: center; font-size: 1.4rem; background: var(--surface-hover); color: var(--content-tertiary); }
        .sr-list-empty .icon.ok { background: rgba(var(--sr-ok-rgb), .14); color: var(--sr-ok); }
        .sr-list-empty .t { font-weight: 700; color: var(--content-primary); margin-bottom: 4px; }

        ::ng-deep .sr-tooltip-wide { max-width: 440px !important; }
    `],
})
export class SecurityReportPageC implements OnInit, OnDestroy {
    @ViewChild('fixDialogC') fixDialogC: SecurityFixDialogC;

    report: ISecurityReport | null = null;
    loading = {
        page: false,
        scan: false,
        action: false,
        export: false,
        settings: false,
        autoRun: false,
    };

    includeLiveCatalog = true;
    /** The switches of the automatic scans, mirrored from the settings of the report. */
    autoScanEnabled = true;
    /** What the automatic scans did, refreshed every AUTO_STATUS_REFRESH_MS and after every change of the report. */
    autoStatus: ISecurityAutoScanStatus | null = null;
    /** The "Automatic scans" panel shows its switches and details, remembered in the browser. */
    autoPanelOpen = false;
    private statusTimer: any = null;
    private reloadTimer: any = null;
    private subscriptions: Subscription[] = [];

    /** The page opens on the overview ; a link to a finding (or `am_security_view=findings`) opens the findings. */
    view: TView = 'overview';
    /** The summary above the findings is folded to one line until it is clicked. */
    summaryOpen = false;

    severityFilter: ESecuritySeverity | null = null;
    categoryFilter: ESecurityCategory | null = null;
    statusFilter: TStatusFilter = 'OPEN';
    search = '';
    groups: ICategoryGroup[] = [];
    visibleCount = 0;
    selected: ISecurityFinding | null = null;
    collapsed: { [category: string]: boolean } = {};
    /** The findings whose others (the ones which go with them) are listed under them, by their keys. */
    unfolded: { [findingKey: string]: boolean } = {};

    /** Views of the summary, rebuilt with the report. */
    distribution: { severity: ESecuritySeverity; count: number }[] = [];
    trend: ITrend | null = null;
    statusTabs: { key: TStatusFilter; label: string; count: number }[] = [];
    categoryCards: ICategoryCard[] = [];
    /** The worst severity among the open findings, the colour of their count on the "Findings" tab. */
    worstOpen: ESecuritySeverity = ESecuritySeverity.INFO;

    SECURITY_SEVERITY_ORDER = SECURITY_SEVERITY_ORDER;
    SECURITY_SEVERITIES = SECURITY_SEVERITIES;
    SECURITY_DATABASE_PURPOSES = SECURITY_DATABASE_PURPOSES;
    ESecurityFindingStatus = ESecurityFindingStatus;
    ringCircumference = 2 * Math.PI * 52;
    scoreTooltip = `100 minus the weight of every open finding : critical ${SECURITY_SEVERITY_WEIGHT[ESecuritySeverity.CRITICAL]}, high ${SECURITY_SEVERITY_WEIGHT[ESecuritySeverity.HIGH]}, medium ${SECURITY_SEVERITY_WEIGHT[ESecuritySeverity.MEDIUM]}, low ${SECURITY_SEVERITY_WEIGHT[ESecuritySeverity.LOW]}. Skipped and fixed findings take nothing. A 90+, B 75+, C 60+, D 40+.`;

    constructor(
        private securityReportS: SecurityReportS,
        private printS: SecurityPrintS,
        private generalS: GeneralCS,
        private ns: NotificationCS,
        private navigationCS: NavigationCS,
        private confirmationService: ConfirmationService,
        private eventCenterCS: EventCenterCS,
        public authCS: AuthCS<IUser>,
        public router: Router,
        private cd: ChangeDetectorRef,
        private elementRef: ElementRef<HTMLElement>,
    ) {
    }

    async ngOnInit() {
        this.generalS.setNewTitle('APIs Security Report & Actions');
        this.autoPanelOpen = this.readPanelState();
        const linkedFinding = this.navigationCS.getQueryParam(EQueryParam.am_security_finding);
        if (linkedFinding || this.navigationCS.getQueryParam(EQueryParam.am_security_view) === 'findings') this.view = 'findings';
        this.buildSummary(); // the six questions of the empty page
        this.loading.page = true;
        this.cd.detectChanges();
        try {
            const res = await this.securityReportS.getReport();
            this.setReport(res?.data || null, linkedFinding);
            if (!this.report) this.view = 'overview';
        } catch (e: any) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to load the security report.');
        }
        this.loading.page = false;
        this.cd.detectChanges();

        this.refreshStatus().then();
        this.statusTimer = setInterval(() => this.refreshStatus(), AUTO_STATUS_REFRESH_MS);
        // The report folder reached the local client (an automatic scan saved it, or an action did) : show it.
        this.subscriptions.push(this.eventCenterCS.dataChangedInDatabase.subscribe((files: any) => {
            const reportFolders = [`/${gitKindFolder(EGitSyncType.SECURITY_REPORT)}/`, `/${EGitSyncType.SECURITY_REPORT}/`]; // of today, and of a repository written before
            if (!files || !Object.keys(files).some(filePath => reportFolders.some(folder => filePath.indexOf(folder) >= 0))) return;
            clearTimeout(this.reloadTimer);
            this.reloadTimer = setTimeout(() => this.reloadReport(), 500);
        }));
    }

    ngOnDestroy() {
        clearInterval(this.statusTimer);
        clearTimeout(this.reloadTimer);
        for (const s of this.subscriptions) s.unsubscribe();
    }

    /** The stored report again, silently, keeping the selection and the filters. */
    private async reloadReport() {
        if (this.loading.scan || this.loading.action) return; // the answer of that call carries the report already.
        try {
            const res = await this.securityReportS.getReport();
            this.setReport(res?.data || null);
            this.cd.detectChanges();
            this.refreshStatus().then();
        } catch (e) {
            // A refresh which fails is not worth a message : the next one, or the user, will bring the report.
        }
    }

    // ------------------------------------------------------------------------------------------------ automatic scans

    async refreshStatus() {
        try {
            const res = await this.securityReportS.autoScanStatus();
            this.autoStatus = res?.data || null;
            if (this.autoStatus) this.autoScanEnabled = this.autoStatus.autoScan;
            this.cd.detectChanges();
        } catch (e) {
            // The status is a convenience : the page works without it.
        }
    }

    /** One of the switches of the report (live catalog, automatic scans) : saved without a scan. */
    async saveSetting(key: keyof ISecurityScanSettings, value: boolean) {
        if (!this.report) return; // the switches are shown once a report exists ; a scan carries the live catalog switch itself.
        this.loading.settings = true;
        this.cd.detectChanges();
        try {
            const res = await this.securityReportS.saveSettings({ [key]: value });
            if (res?.data?.settings) this.report.settings = res.data.settings;
            this.ns.showSuccess(`${this.settingLabel(key)} : ${value ? 'on' : 'off'}.`);
            await this.refreshStatus();
        } catch (e: any) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to save the setting.');
        }
        this.loading.settings = false;
        this.cd.detectChanges();
    }

    private settingLabel(key: keyof ISecurityScanSettings): string {
        switch (key) {
        case 'autoScan': return 'Automatic scans';
        default: return 'Live catalog';
        }
    }

    /** What the loop would do at its next tick, now. */
    async runAutoScanNow() {
        if (this.loading.autoRun) return;
        this.loading.autoRun = true;
        this.cd.detectChanges();
        try {
            const res = await this.securityReportS.runAutoScan({});
            const out = res.data;
            if (out.report) this.setReport(out.report, this.selected?.key);
            const label = this.outcomeLabel(out.outcome);
            if (out.outcome === ESecurityAutoScanOutcome.FAILED) this.ns.showError(out.message || label);
            else this.ns.showSuccess(`Automatic scan : ${label}.${out.message ? ` ${out.message}` : ''}`);
            await this.refreshStatus();
        } catch (e: any) {
            this.ns.showErrorFromResponse(e.error || e, 'The automatic scan failed.');
        }
        this.loading.autoRun = false;
        this.cd.detectChanges();
    }

    outcomeLabel(outcome: ESecurityAutoScanOutcome | undefined): string {
        return (outcome && OUTCOME_LABELS[outcome]) || 'not run yet';
    }

    /** The pace of the automatic scans, in words, for the tooltip. */
    paceText(): string {
        const pace = this.autoStatus?.pace;
        if (!pace) return '';
        return `While a local client is connected, the account is scanned on its own : the next scan comes ${pace.factor} times the duration of the last one later (between ${Math.round(pace.minIntervalMs / 60000)} and ${Math.round(pace.maxIntervalMs / 60000)} minutes), and only when a group, an API user, an auth provider, a hook, a setting or a schema changed. A scan which finds the same report saves nothing ; one which finds a different report saves it and sends it to the local client. Nothing is committed for you : commit it from the Git page when you want it in the repository.`;
    }

    get autoState() {
        return this.autoStatus?.state || this.report?.autoScan || null;
    }

    /** on : scans follow the changes ; idle : no local client to follow ; off : switched off. */
    autoTone(): 'on' | 'idle' | 'off' {
        if (!this.autoScanEnabled) return 'off';
        return this.autoStatus?.localClientConnected ? 'on' : 'idle';
    }

    autoToneLabel(): string {
        switch (this.autoTone()) {
        case 'on': return 'Watching';
        case 'off': return 'Off';
        default: return this.autoStatus ? 'No local client' : '…';
        }
    }

    autoToneTooltip(): string {
        switch (this.autoTone()) {
        case 'on': return 'A local client is connected : the account is scanned on its own and the report follows your changes.';
        case 'off': return 'Automatic scans are switched off. Scan by hand, or switch them on below.';
        default: return 'No local client is connected. Start it in the folder of the project (localClient.js) and the report is kept fresh on your disk while you work.';
        }
    }

    /** The folded panel in one line : the last scan and what it found. */
    autoSummaryLine(): string {
        const st = this.autoState;
        if (!st || (!st.lastRunAt && !st.lastCheckedAt)) return this.autoStatus?.localClientConnected ? 'No automatic scan yet, the first one comes within a minute.' : 'Connect the local client and the report follows your changes.';
        return [`Last ${st.lastRunAt ? 'scan' : 'check'} ${this.shortDate(st.lastRunAt || st.lastCheckedAt)}`, this.outcomeLabel(st.lastOutcome)].join(' · ');
    }

    toggleAutoPanel() {
        this.autoPanelOpen = !this.autoPanelOpen;
        try {
            localStorage.setItem(ELocalStorage.SECURITY_REPORT_AUTO_SCAN_OPEN, this.autoPanelOpen ? '1' : '0');
        } catch (e) {
            // A browser which refuses the storage only forgets the panel.
        }
        this.cd.detectChanges();
    }

    private readPanelState(): boolean {
        try {
            return localStorage.getItem(ELocalStorage.SECURITY_REPORT_AUTO_SCAN_OPEN) === '1';
        } catch (e) {
            return false;
        }
    }

    // ------------------------------------------------------------------------------------------------ data

    private setReport(report: ISecurityReport | null, selectKey?: string | null) {
        this.report = report;
        if (report?.settings?.includeLiveCatalog !== undefined) this.includeLiveCatalog = report.settings.includeLiveCatalog;
        if (report?.settings) this.autoScanEnabled = report.settings.autoScan !== false;
        this.buildSummary();
        this.rebuildGroups();
        const wanted = selectKey || this.selected?.key;
        const found = wanted ? (report?.findings || []).find(f => f.key === wanted) : null;
        this.select(found || this.firstVisible(), false);
    }

    /** The severity bar, the trend of the score and the counts of the status tabs. */
    private buildSummary() {
        const s = this.report?.summary;
        this.distribution = SECURITY_SEVERITY_ORDER
            .map(severity => ({
                severity,
                count: s?.counts?.[severity] || 0,
            }))
            .filter(o => o.count > 0);
        this.statusTabs = [
            {
                key: 'OPEN',
                label: 'Open',
                count: s?.open || 0,
            },
            {
                key: 'SKIPPED',
                label: 'Skipped',
                count: s?.skipped || 0,
            },
            {
                key: 'FIXED',
                label: 'Fixed',
                count: s?.fixed || 0,
            },
            {
                key: 'ALL',
                label: 'All',
                count: s?.total || 0,
            },
        ];
        this.trend = this.buildTrend();

        const open = (this.report?.findings || []).filter(f => f.status === ESecurityFindingStatus.OPEN);
        this.worstOpen = this.distribution[0]?.severity || ESecuritySeverity.INFO;
        this.categoryCards = SECURITY_CATEGORIES.map(meta => {
            const mine = open.filter(f => f.category === meta.key);
            const segments = SECURITY_SEVERITY_ORDER
                .map(severity => ({
                    severity,
                    count: mine.filter(f => f.severity === severity).length,
                }))
                .filter(o => o.count > 0);
            return {
                key: meta.key,
                title: meta.title,
                question: meta.question,
                icon: meta.icon,
                open: mine.length,
                total: (this.report?.findings || []).filter(f => f.category === meta.key).length,
                worst: segments[0]?.severity || ESecuritySeverity.INFO,
                segments,
            };
        });
    }

    private buildTrend(): ITrend | null {
        const history = (this.report?.history || []).slice(-TREND_POINTS);
        if (history.length < 2) return null;
        const width = 96;
        const height = 34;
        const pad = 3;
        const step = (width - pad * 2) / (history.length - 1);
        const points = history.map((h, i) => ({
            x: pad + i * step,
            y: pad + (100 - Math.max(0, Math.min(100, h.score || 0))) / 100 * (height - pad * 2),
        }));
        const line = points.map((p, i) => `${i ? 'L' : 'M'}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join(' ');
        const last = points[points.length - 1];
        const delta = (history[history.length - 1].score || 0) - (history[history.length - 2].score || 0);
        const scores = history.map(h => h.score);
        return {
            width,
            height,
            line,
            area: `${line} L${last.x.toFixed(1)} ${height} L${points[0].x.toFixed(1)} ${height} Z`,
            lastX: last.x,
            lastY: last.y,
            delta,
            tooltip: `${delta === 0 ? 'Same score as' : (delta > 0 ? `${delta} points better than` : `${-delta} points worse than`)} the previous scan. Last ${history.length} scans : ${scores.join(', ')}.`,
        };
    }

    rebuildGroups() {
        const findings = this.report?.findings || [];
        const needle = this.search.trim().toLowerCase();
        const rank = (f: ISecurityFinding) => SECURITY_SEVERITY_ORDER.indexOf(f.severity);
        // The worst first, and of equals the one whose fix closes the most.
        const byImpact = (a: ISecurityFinding, b: ISecurityFinding) => rank(a) - rank(b) || (b.closes || 0) - (a.closes || 0) || a.title.localeCompare(b.title);
        const shown = findings
            .filter(f => this.statusFilter === 'ALL' || f.status === this.statusFilter)
            .filter(f => !this.severityFilter || f.severity === this.severityFilter)
            .filter(f => !this.categoryFilter || f.category === this.categoryFilter)
            .filter(f => !needle || this.haystack(f).indexOf(needle) >= 0)
            .sort(byImpact);
        // A finding which goes with another one is listed under it : fixing that one closes both.
        const keys = new Set(shown.map(f => f.key));
        const below = new Map<string, ISecurityFinding[]>();
        for (const f of shown) {
            if (f.status !== ESecurityFindingStatus.OPEN || !f.cause || f.cause.key === f.key || !keys.has(f.cause.key)) continue;
            below.set(f.cause.key, [...(below.get(f.cause.key) || []), f]);
        }
        const folded = new Set(Array.from(below.values()).reduce((all, list) => all.concat(list), <ISecurityFinding[]>[]).filter(f => !below.has(f.key)));
        this.groups = SECURITY_CATEGORIES.map(meta => {
            const visible = shown.filter(f => f.category === meta.key && !folded.has(f));
            const rows = visible.map(f => ({
                ...this.row(f),
                below: (below.get(f.key) || []).filter(o => folded.has(o)).map(o => this.row(o)),
            }));
            return {
                key: meta.key,
                title: meta.title,
                question: meta.question,
                icon: meta.icon,
                rows,
                count: rows.reduce((all, r) => all + 1 + r.below.length, 0),
                worst: visible.length ? visible[0].severity : ESecuritySeverity.INFO,
            };
        })
            .filter(g => g.rows.length)
            // the category with the worst finding first, the order of the categories between equals
            .sort((a, b) => SECURITY_SEVERITY_ORDER.indexOf(a.worst) - SECURITY_SEVERITY_ORDER.indexOf(b.worst));
        this.visibleCount = this.allRows().length;
    }

    /** Every row of the list : the findings, each followed by the ones which go with it. */
    private allRows(onlyUnfolded = false): IFindingRow[] {
        const rows: IFindingRow[] = [];
        for (const g of this.groups) {
            if (onlyUnfolded && this.collapsed[g.key]) continue;
            for (const r of g.rows) {
                rows.push(r);
                if (!onlyUnfolded || this.unfolded[r.finding.key]) rows.push(...r.below);
            }
        }
        return rows;
    }

    toggleBelow(row: IFindingRow, event?: Event) {
        event?.stopPropagation();
        this.unfolded[row.finding.key] = !this.unfolded[row.finding.key];
        this.cd.detectChanges();
    }

    /** A finding under another one is in sight once that one is unfolded. */
    private unfoldFor(finding: ISecurityFinding | null) {
        if (!finding?.cause) return;
        for (const g of this.groups) {
            for (const r of g.rows) if (r.below.some(o => o.finding === finding)) this.unfolded[r.finding.key] = true;
        }
    }

    /** Another finding, from the detail of one or from the overview. */
    showByKey(key: string) {
        const finding = (this.report?.findings || []).find(f => f.key === key);
        if (finding) this.showFindings({ finding });
    }

    /** What a finding is about, for its line in the list : an icon, the name and where it lives. */
    private row(f: ISecurityFinding): IFindingRow {
        const t = f.target || {};
        const out = (icon: string, primary: string, secondary: string): IFindingRow => ({
            finding: f,
            icon,
            primary,
            secondary,
            below: [],
        });
        if (t.collectionName) return out('fas fa-table', t.collectionName, [[t.instanceName, [t.databaseName, ...(t.alsoIn || [])].filter(o => !!o).join(', ')].filter(o => !!o).join(' / '), t.hookName ? `hook ${t.hookName}` : ''].filter(o => !!o).join(' · '));
        if (t.databaseName) return out('fas fa-database', t.databaseName, t.instanceName || '');
        if (t.groupName) return out('fas fa-users', t.groupName, 'group');
        if (t.apiUserName) return out('fas fa-user', t.apiUserName, 'API user');
        if (t.providerName) return out('fas fa-id-badge', t.providerName, 'auth provider');
        // A leak of the code : the piece of code (a scheduler, a hook, a custom API ...) and its line.
        if (t.codeKind) return out('fas fa-file-code', t.codeName || '', [(SECURITY_CODE_KINDS[t.codeKind] || 'code').toLowerCase(), t.line ? `line ${t.line}` : ''].filter(o => !!o).join(' · '));
        if (t.customApiName) return out('fas fa-code', t.customApiName, 'custom API');
        if (t.systemApiId) return out('fas fa-cogs', t.systemApiName || t.systemApiId, 'system API');
        return out('', '', '');
    }

    private haystack(f: ISecurityFinding): string {
        const t = f.target || {};
        return [f.title, f.type, f.key, f.description, t.instanceName, t.databaseName, t.collectionName, t.groupName, t.apiUserName, t.providerName, t.customApiName, t.codeName, t.systemApiName, t.systemApiId, t.hookName, ...(t.apiIds || [])].join(' ').toLowerCase();
    }

    private firstVisible(): ISecurityFinding | null {
        for (const g of this.groups) if (g.rows.length) return g.rows[0].finding;
        return null;
    }

    filtersChanged() {
        this.rebuildGroups();
        if (!this.selected || !this.allRows().some(r => r.finding === this.selected)) this.select(this.firstVisible(), false);
        this.cd.detectChanges();
    }

    toggleSeverity(severity: ESecuritySeverity) {
        this.severityFilter = this.severityFilter === severity ? null : severity;
        this.filtersChanged();
    }

    setStatusFilter(status: TStatusFilter) {
        this.statusFilter = status;
        this.filtersChanged();
    }

    clearFilters() {
        this.severityFilter = null;
        this.categoryFilter = null;
        this.statusFilter = 'OPEN';
        this.search = '';
        this.filtersChanged();
    }

    /** Up and down move the selection through the visible findings, the list scrolls to keep it in view. */
    onListKey(event: KeyboardEvent) {
        if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') return;
        const rows = this.allRows(true);
        if (!rows.length) return;
        event.preventDefault();
        const index = rows.findIndex(r => r.finding === this.selected);
        const next = rows[Math.max(0, Math.min(rows.length - 1, index + (event.key === 'ArrowDown' ? 1 : -1)))];
        if (next.finding === this.selected) return;
        this.select(next.finding);
        this.scrollToSelected();
    }

    toggleGroup(category: ESecurityCategory) {
        this.collapsed[category] = !this.collapsed[category];
        this.cd.detectChanges();
    }

    select(finding: ISecurityFinding | null, detect: boolean = true) {
        this.selected = finding;
        this.unfoldFor(finding);
        // The address names the finding on the findings view only : the overview has no selection to share.
        if (this.view === 'findings') this.navigationCS.setQueryParam(EQueryParam.am_security_finding, finding ? finding.key : null).then();
        if (detect) this.cd.detectChanges();
    }

    // ------------------------------------------------------------------------------------------------ views

    /**
     * The findings view, from the overview : every open finding, or those of a severity, of a category, or one finding
     * selected. The summary above the list starts folded.
     */
    showFindings(focus: { severity?: ESecuritySeverity; category?: ESecurityCategory; finding?: ISecurityFinding; all?: boolean } = {}) {
        if (!this.report) return;
        if (this.view !== 'findings') this.summaryOpen = false;
        this.view = 'findings';
        if (focus.severity || focus.category || focus.finding || focus.all) {
            this.severityFilter = focus.severity || null;
            this.categoryFilter = focus.category || null;
            this.search = '';
            const card = focus.category ? this.categoryCards.find(c => c.key === focus.category) : null;
            // A category without an open finding shows its skipped and fixed ones ; a finding shows in its own tab.
            this.statusFilter = card && !card.open ? 'ALL' : (focus.finding ? <TStatusFilter>focus.finding.status : 'OPEN');
            for (const key of Object.keys(this.collapsed)) this.collapsed[key] = false;
        }
        this.rebuildGroups();
        const visible = (f: ISecurityFinding | null) => !!f && this.allRows().some(r => r.finding === f);
        this.selected = focus.finding || (visible(this.selected) ? this.selected : this.firstVisible());
        this.unfoldFor(this.selected);
        // One navigation for both : a second one started before the first ends would merge into the old address.
        this.navigationCS.setQueryParams({
            [EQueryParam.am_security_view]: 'findings',
            [EQueryParam.am_security_finding]: this.selected?.key || null,
        }).then();
        this.cd.detectChanges();
        if (focus.finding) setTimeout(() => this.scrollToSelected(), 0);
    }

    showOverview() {
        if (this.view === 'overview') return;
        this.view = 'overview';
        this.navigationCS.setQueryParams({
            [EQueryParam.am_security_view]: null,
            [EQueryParam.am_security_finding]: null,
        }).then();
        this.cd.detectChanges();
    }

    toggleSummary() {
        this.summaryOpen = !this.summaryOpen;
        this.cd.detectChanges();
    }

    private scrollToSelected() {
        if (!this.selected) return;
        const rowElements = this.elementRef.nativeElement.querySelectorAll<HTMLElement>('.sr-row[data-finding]');
        Array.from(rowElements).find(o => o.getAttribute('data-finding') === this.selected.key)?.scrollIntoView({ block: 'nearest' });
    }

    // ------------------------------------------------------------------------------------------------ actions

    async scan() {
        if (this.loading.scan) return;
        this.loading.scan = true;
        this.cd.detectChanges();
        try {
            const res = await this.securityReportS.scan({ includeLiveCatalog: this.includeLiveCatalog });
            this.setReport(res.data);
            const s = res.data.summary;
            this.ns.showSuccess(`Scan done : score ${s.score} / 100, ${s.open} open finding${s.open === 1 ? '' : 's'}.`);
        } catch (e: any) {
            this.ns.showErrorFromResponse(e.error || e, 'The scan failed.');
        }
        this.loading.scan = false;
        this.cd.detectChanges();
    }

    /** What a database is for, chosen on the overview : written into its settings, then the account is scanned again. */
    setPurpose(database: ISecurityScopeDatabase, databasePurpose: string) {
        if (this.loading.action || database.purpose === databasePurpose) return;
        this.apply({
            kind: ESecurityActionKind.SET_DATABASE_PURPOSE,
            params: {
                instanceName: database.instanceName,
                databaseName: database.databaseName,
                databasePurpose,
            },
        }).then(ok => {
            if (ok || !this.report?.scope?.databaseList) return;
            // It was not saved : the lists show again what is.
            this.report.scope.databaseList = this.report.scope.databaseList.map(o => ({ ...o }));
            this.cd.detectChanges();
        });
    }

    /** "What it is for" of a database, in words. */
    purposeHint(database: ISecurityScopeDatabase): string {
        const purpose = SECURITY_DATABASE_PURPOSES.find(o => o.value === database.purpose);
        return purpose ? purpose.hint : 'Say what the database is for : its settings keep it, in git too.';
    }

    /** An action chosen on the detail pane : the dialog collects its parameters, then the backend applies it. */
    onAction(event: { finding: ISecurityFinding; action: ISecurityActionOption }) {
        const { finding, action } = event;
        if (action.kind === ESecurityActionKind.OPEN_PAGE) {
            this.openPage(finding, action);
            return;
        }
        if (action.kind === ESecurityActionKind.UNSKIP) {
            this.apply({
                findingKey: finding.key,
                kind: ESecurityActionKind.UNSKIP,
            }).then();
            return;
        }
        // A hook turned on, the groups of a hook, a column added to a token, a group which goes : said in one sentence. The
        // changes of code open the dialog, which shows the change before it is made.
        if (SAID_IN_ONE_SENTENCE.indexOf(action.kind) >= 0) {
            this.confirmationService.confirm({
                message: confirmMessage({
                    tone: 'warning',
                    question: `${cmLabel(action.label)}?`,
                    details: [cmText(action.description || '')],
                }),
                header: 'Confirmation',
                icon: 'pi pi-exclamation-triangle',
                accept: () => this.apply({
                    findingKey: finding.key,
                    kind: action.kind,
                    params: action.params,
                }),
            });
            return;
        }
        this.fixDialogC.show(finding, action, (request: ISecurityActionRequest) => this.apply(request));
    }

    async apply(request: ISecurityActionRequest): Promise<boolean> {
        this.loading.action = true;
        this.cd.detectChanges();
        let ok = false;
        try {
            const res = await this.securityReportS.action(request);
            const { report, record } = res.data;
            this.setReport(report, request.findingKey);
            if (record.success) {
                this.ns.showSuccess(record.message || 'Done.');
                ok = true;
            } else this.ns.showError(record.message || 'The action failed.');
        } catch (e: any) {
            this.ns.showErrorFromResponse(e.error || e, 'The action failed.');
        }
        this.loading.action = false;
        this.cd.detectChanges();
        return ok;
    }

    /**
     * The page of a finding opens in a new tab : the report stays where it is. It is the page its link names (the auth
     * providers, the default secret ...) when that is another page than the one of its target, else the page of the
     * target (collection, group, provider ...), on the target.
     */
    openPage(finding: ISecurityFinding, action?: ISecurityActionOption) {
        const t = finding.target || {};
        const link = action || (finding.actions || []).find(a => a.kind === ESecurityActionKind.OPEN_PAGE);
        const route = link?.description?.startsWith('/') ? link.description : t.pageRoute;
        if (!route) return;
        // A link which names its own item (the utility class a finding of a custom API is in) opens on that one.
        const queryParams = link?.params?.pageQuery || (route === t.pageRoute ? (t.pageQuery || {}) : {});
        const url = this.router.serializeUrl(this.router.createUrlTree([route], { queryParams }));
        window.open(url, '_blank', 'noopener');
    }

    async exportAs(format: TSecurityExportFormat) {
        if (this.loading.export) return;
        this.loading.export = true;
        this.cd.detectChanges();
        try {
            const res = await this.securityReportS.export({ format });
            this.generalS.downloadFile(res.data.content, res.data.fileName);
        } catch (e: any) {
            this.ns.showErrorFromResponse(e.error || e, 'Unable to export the report.');
        }
        this.loading.export = false;
        this.cd.detectChanges();
    }

    print(includeSkipped: boolean) {
        if (!this.report) return;
        const user = <IUser>this.authCS.gUser;
        this.printS.print(this.report, {
            generatedFor: user?.email ? `${user.name} (${user.email})` : (user?.name || ''),
            includeSkipped,
            includeCode: true,
        });
    }

    // ------------------------------------------------------------------------------------------------ view helpers

    get counts() {
        return this.report?.summary?.counts;
    }

    ringDash(score: number): string {
        const filled = Math.max(0, Math.min(100, score || 0)) / 100 * this.ringCircumference;
        return `${filled} ${this.ringCircumference - filled}`;
    }

    gradeLabel(): string {
        return this.report?.summary ? getSecurityGradeLabel(this.report.summary.grade) : '';
    }

    /** "29 open findings · 7 critical" under the grade. */
    verdictLine(): string {
        const s = this.report?.summary;
        if (!s) return '';
        if (!s.open) return 'No open finding';
        const worst = SECURITY_SEVERITY_ORDER.find(sev => (s.counts?.[sev] || 0) > 0);
        const worstPart = worst && worst !== ESecuritySeverity.INFO ? ` · ${s.counts[worst]} ${SECURITY_SEVERITIES[worst].label.toLowerCase()}` : '';
        return `${s.open} open finding${s.open === 1 ? '' : 's'}${worstPart}`;
    }

    /** "41 of 99 fixed · 26 → 9 critical" : what was done since the scan which had the most open findings. */
    progressLine(): string {
        const s = this.report?.summary;
        const p = s?.progress;
        if (!s || !p || !p.fixed) return '';
        const parts = [`${p.fixed} of ${p.open} fixed`];
        for (const severity of [ESecuritySeverity.CRITICAL, ESecuritySeverity.HIGH]) {
            const before = p.counts?.[severity] || 0;
            const now = s.counts?.[severity] || 0;
            if (before && before !== now) parts.push(`${before} → ${now} ${SECURITY_SEVERITIES[severity].label.toLowerCase()}`);
        }
        return parts.join(' · ');
    }

    /** "the 2 critical findings" on the button of the overview : the worst ones first. */
    ctaLabel(): string {
        const s = this.report?.summary;
        const worst = this.worstOpen;
        const n = s?.counts?.[worst] || 0;
        if (!s?.open || !n || worst === ESecuritySeverity.INFO) return `the ${s?.open || 0} open finding${s?.open === 1 ? '' : 's'}`;
        return n === 1 ? `the ${SECURITY_SEVERITIES[worst].label.toLowerCase()} finding` : `the ${n} ${SECURITY_SEVERITIES[worst].label.toLowerCase()} findings`;
    }

    /** The button of the overview : the findings of the worst open severity, or every open one when only info is left. */
    reviewWorst() {
        const worst = this.worstOpen;
        if (worst === ESecuritySeverity.INFO) this.showFindings({ all: true });
        else this.showFindings({ severity: worst });
    }

    categoryTitle(category: ESecurityCategory): string {
        return SECURITY_CATEGORIES.find(c => c.key === category)?.title || String(category);
    }

    /** Who scanned, when, and how long it took, behind "Scanned 11:57 AM" of the bar. */
    scannedTooltip(): string {
        const r = this.report;
        if (!r) return '';
        const parts = [`Scanned ${r.generatedAt ? new Date(r.generatedAt).toLocaleString() : ''}`];
        if (r.generatedBy) parts.push(`by ${r.generatedBy}`);
        if (r.durationMs) parts.push(`in ${(r.durationMs / 1000).toFixed(1)} s`);
        return parts.join(' ');
    }

    /** The calls into utility classes the scan could not follow : said, so nobody takes silence for a clean bill. */
    notFollowedTooltip(): string {
        const calls = this.report?.scope?.codeNotFollowed || [];
        return `The scan does not follow what these pass on. Look at them yourself :\n${calls.join('\n')}`;
    }

    instancesTooltip(): string {
        const instances = this.report?.scope?.instances || [];
        return instances.map(i => `${i.name} (${i.type}${this.report.scope.liveCatalog && !i.reachable ? ', not reachable' : ''}) : ${(i.databases || []).join(', ') || 'no database'}`).join('\n');
    }

    shortDate(d: Date | string | undefined): string {
        if (!d) return '';
        const date = new Date(d);
        if (isNaN(date.getTime())) return '';
        const sameDay = date.toDateString() === new Date().toDateString();
        return date.toLocaleString(undefined, sameDay
            ? {
                hour: 'numeric',
                minute: '2-digit',
            }
            : {
                month: 'short',
                day: 'numeric',
                hour: 'numeric',
                minute: '2-digit',
            });
    }

    trackByRow(_index: number, r: IFindingRow) {
        return r.finding.key;
    }

    trackByCategory(_index: number, g: ICategoryGroup) {
        return g.key;
    }
}
