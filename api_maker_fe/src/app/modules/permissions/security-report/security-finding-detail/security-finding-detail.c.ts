import { ChangeDetectionStrategy, ChangeDetectorRef, Component, EventEmitter, Input, OnChanges, Output, SimpleChanges } from '@angular/core';
import { GeneralCS } from 'common/app/services/general-c.s';
import { NotificationCS } from 'common/app/services/notification-c.s';
import { MonacoEditorProxy } from '../../../../../../common/app/interfaces/shared/MonacoEditorProxy';
import { ESecurityActionKind, ESecurityApiFamily, ESecurityFindingStatus, ESecurityFindingType, SECURITY_API_FAMILIES, getSecurityCodeLanguage } from '../../../../enums/shared/security/ESecurityReport';
import { ISecurityActionOption, ISecurityEvidenceItem, ISecurityFinding, ISecurityHookReview, ISecurityReport } from '../../../../interfaces/shared/models/ISecurityReport';
import { editor } from '../../../../../types/monaco/monaco';
import {
    ISecurityApiKindGroup,
    ISecurityApiRef,
    ISecurityCategoryMeta,
    ISecurityVerdictMeta,
    SECURITY_CODE_KINDS,
    SECURITY_GROUP_FLAGS,
    SECURITY_HOOK_VERDICTS,
    SECURITY_IDENTITY_LABELS,
    SECURITY_MERGE_STYLES,
    SECURITY_SEVERITIES,
    getSecurityCategory,
    groupSecurityApis,
    parseSecurityApiList,
    parseSecurityApiRef,
    securityActionIcon,
} from '../security-report-labels';
import { SECURITY_REPORT_TOKENS } from '../security-report.styles';

import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

/** The Monaco language of the suggested code of a finding. */
const CODE_LANGUAGES: { [language: string]: string } = {
    typescript: 'typescript',
    javascript: 'javascript',
    json: 'json',
    yaml: 'yaml',
    text: 'plaintext',
};

/** How many of the findings which go with one are named under it. */
const BELOW_SHOWN = 6;

/** What the highlighted APIs of a finding do, when a finding concerns only some of the reachable APIs. */
const API_FLAGGED_WORDS: { [type: string]: string } = {
    [ESecurityFindingType.ROW_SCOPE_PARTIAL]: 'not scoped',
    [ESecurityFindingType.ROW_SCOPE_BYPASS_APIS]: 'bypass the scoping',
    [ESecurityFindingType.ROW_SCOPE_OWNER_NOT_STAMPED]: 'keep the owner sent by the caller',
};

/** Evidence labels whose value is a list of group names or API user names. */
const GROUP_LIST_LABELS = ['Granted through groups', 'Groups not covered'];
const USER_LIST_LABELS = ['Active API users in this group'];

interface ITargetPart {
    icon: string;
    kind: string;
    value: string;
}

interface IApiPanel {
    title: string;
    summary: string;
    groups: ISecurityApiKindGroup[];
    /** Some APIs are what the finding is about and the others are only reachable : both are shown, apart. */
    mixed: boolean;
    flaggedWord: string;
    /** A name stands for the schema API and its gen twin. */
    hasTwins: boolean;
}

interface IEvidenceView {
    label: string;
    kind: 'text' | 'chips' | 'fields' | 'token' | 'owner' | 'code' | 'snippet';
    value: string;
    chips?: string[];
    chipIcon?: string;
    good?: boolean;
    column?: string;
    pct?: number;
    reason?: string;
    note?: string;
}

interface IHookView {
    name: string;
    level: string;
    isActive: boolean;
    groups: string;
    identities: string;
    verdict: ISecurityVerdictMeta;
    verdictKey: string;
    checks: { label: string; code: string; ok: boolean }[];
    merge: string;
    parseError?: string;
    /** The language of a hook which is not TypeScript, by its name. */
    language: string;
}

interface IAttackLine {
    comment: boolean;
    tokens: { text: string; cls: string }[];
}

/** The selected finding : what is wrong, the proof, how it is exploited, and what the page can do about it. */
@Component({
    selector: 'app-security-finding-detail',
    templateUrl: './security-finding-detail.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [SECURITY_REPORT_TOKENS, `
        :host { display: block; }
        .fd-card { position: relative; background: var(--surface-1); border: 1px solid var(--sr-card-border); border-radius: 10px; display: flex; flex-direction: column; height: 100%; min-height: 0; overflow: hidden; box-shadow: 0 1px 3px rgba(var(--am-slate-00-rgb), .16); }
        .fd-card.has-finding::before { content: ''; position: absolute; left: 0; right: 0; top: 0; height: 3px; z-index: 2; }

        /* head */
        .fd-head { padding: 16px 20px 14px; border-bottom: 1px solid var(--sr-hairline); background: radial-gradient(120% 180% at 0% 0%, rgba(var(--sev-rgb), .12) 0%, transparent 50%), var(--am-grad-brand-tint-08); }
        .fd-kicker { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; font-size: var(--sr-fs-sm); }
        .fd-sev { display: inline-flex; align-items: center; gap: 6px; padding: 3px 10px; border-radius: 999px; font-size: var(--sr-fs-xs); font-weight: 800; letter-spacing: .06em; text-transform: uppercase; color: var(--sev); background: rgba(var(--sev-rgb), .14); border: 1px solid rgba(var(--sev-rgb), .35); }
        .fd-cat { display: inline-flex; align-items: center; gap: 6px; color: var(--content-tertiary); }
        .fd-cat i { color: var(--content-link); }
        .fd-status { display: inline-flex; align-items: center; gap: 5px; padding: 2px 9px; border-radius: 999px; font-size: var(--sr-fs-xs); font-weight: 700; text-transform: uppercase; letter-spacing: .05em; }
        .st-SKIPPED { color: var(--sev-medium); background: rgba(var(--sev-medium-rgb), .12); }
        .st-FIXED { color: var(--sr-ok); background: rgba(var(--sr-ok-rgb), .12); }
        .fd-key { margin-left: auto; font-family: "JetBrains Mono", SFMono-Regular, Menlo, monospace; font-size: var(--sr-fs-xs); color: var(--content-muted); cursor: pointer; padding: 2px 6px; border-radius: 5px; }
        .fd-key:hover { color: var(--content-secondary); background: var(--surface-hover); }
        .fd-title { font-size: 1.15rem; font-weight: 700; line-height: 1.3; margin: 10px 0 12px; color: var(--content-primary); }
        .fd-target { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 8px; font-size: var(--sr-fs-sm); }
        .fd-part { display: inline-flex; align-items: center; gap: 6px; padding: 3px 9px; border-radius: 7px; background: var(--surface-inset); border: 1px solid var(--sr-hairline); color: var(--content-secondary); max-width: 100%; }
        .fd-part i { color: var(--content-tertiary); font-size: var(--sr-fs-sm); }
        .fd-part .k { color: var(--content-tertiary); }
        .fd-part b { font-weight: 600; color: var(--content-primary); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        .fd-path { display: inline-flex; align-items: center; gap: 6px; flex-wrap: wrap; }
        .fd-path .sep { font-size: 8px; color: var(--content-muted); }
        .fd-link { display: inline-flex; align-items: center; gap: 5px; padding: 3px 9px; border-radius: 7px; color: var(--content-link); cursor: pointer; white-space: nowrap; }
        .fd-link:hover { background: rgba(var(--am-blue-66-rgb), .1); text-decoration: none; }

        /* body */
        .fd-body { overflow: auto; padding: 18px 20px 8px; flex: 1; min-height: 0; }
        .fd-section { margin-bottom: 22px; }
        .fd-label { display: flex; align-items: center; gap: 8px; margin-bottom: 9px; font-size: var(--sr-fs-sm); font-weight: 800; letter-spacing: .08em; text-transform: uppercase; color: var(--content-tertiary); }
        .fd-label > i { width: 22px; height: 22px; border-radius: 6px; display: inline-flex; align-items: center; justify-content: center; font-size: var(--sr-fs-xs); background: rgba(var(--am-blue-66-rgb), .1); color: var(--content-link); }
        .fd-label .aside { margin-left: auto; text-transform: none; letter-spacing: 0; font-weight: 500; font-size: var(--sr-fs-sm); color: var(--content-tertiary); }
        .fd-label .copy { cursor: pointer; color: var(--content-link); }
        .fd-desc { font-size: var(--sr-fs); line-height: 1.65; color: var(--content-primary); padding: 12px 14px; border-radius: 8px; background: rgba(var(--sev-rgb), .06); border: 1px solid rgba(var(--sev-rgb), .18); }
        .fd-note { display: flex; gap: 10px; align-items: flex-start; font-size: var(--sr-fs); line-height: 1.5; padding: 10px 14px; border-radius: 8px; margin-bottom: 18px; }
        .fd-note > i { margin-top: 3px; }
        .fd-note.skip { background: rgba(var(--sev-medium-rgb), .1); border: 1px solid rgba(var(--sev-medium-rgb), .3); }
        .fd-note.skip > i { color: var(--sev-medium); }
        .fd-note.fixed { background: rgba(var(--sr-ok-rgb), .1); border: 1px solid rgba(var(--sr-ok-rgb), .3); }
        .fd-note.fixed > i { color: var(--sr-ok); }
        .fd-note.goes { background: rgba(var(--am-blue-66-rgb), .07); border: 1px solid rgba(var(--am-blue-66-rgb), .22); }
        .fd-note.goes > i { color: var(--content-link); }
        .fd-below { list-style: none; margin: 4px 0 0; padding: 0; font-size: var(--sr-fs-sm); }
        .fd-below li { padding: 1px 0; overflow: hidden; text-overflow: ellipsis; }
        .fd-note .who { color: var(--content-tertiary); font-size: var(--sr-fs-sm); margin-top: 2px; }

        /* APIs */
        .fd-apis { border: 1px solid var(--sr-hairline); border-radius: 10px; overflow: hidden; background: var(--surface-inset); }
        .fd-legend { display: inline-flex; gap: 12px; margin-left: 14px; }
        .fd-legend i { margin-right: 4px; }
        .fd-legend .bad { color: var(--sev); }
        .fd-legend .others { display: inline-block; width: 16px; height: 10px; margin-right: 5px; vertical-align: -1px; border: 1px dashed var(--content-muted); border-radius: 3px; }
        .fd-kind { display: flex; gap: 12px; padding: 10px 14px; align-items: flex-start; }
        .fd-kind + .fd-kind { border-top: 1px dashed var(--sr-hairline); }
        .fd-kind-label { flex: 0 0 104px; display: flex; align-items: center; gap: 8px; padding-top: 3px; font-size: var(--sr-fs-sm); font-weight: 700; color: var(--content-primary); }
        .fd-kind-label i { width: 22px; height: 22px; border-radius: 6px; display: inline-flex; align-items: center; justify-content: center; font-size: 10px; }
        .fd-kind-label small { font-weight: 600; color: var(--content-muted); font-size: var(--sr-fs-sm); }
        .k-READ .fd-kind-label i { color: var(--am-cyan-53); background: rgba(var(--am-cyan-53-rgb), .14); }
        .k-WRITE .fd-kind-label i { color: var(--sev-medium); background: rgba(var(--sev-medium-rgb), .14); }
        .k-DELETE .fd-kind-label i { color: var(--sev-critical); background: rgba(var(--sev-critical-rgb), .14); }
        .k-SYSTEM .fd-kind-label i { color: var(--am-indigo-76); background: rgba(var(--am-indigo-76-rgb), .14); }
        .fd-chips { flex: 1; min-width: 0; display: flex; flex-wrap: wrap; gap: 6px; }
        .fd-api { display: inline-flex; align-items: center; gap: 7px; padding: 3px 10px 3px 4px; border-radius: 7px; font-size: var(--sr-fs-sm); line-height: 1.5; color: var(--content-primary); background: var(--surface-1); border: 1px solid var(--sr-card-border); cursor: default; white-space: nowrap; }
        .fd-api .m { font-family: "JetBrains Mono", SFMono-Regular, Menlo, monospace; font-size: .65rem; font-weight: 700; letter-spacing: .02em; padding: 1px 5px; border-radius: 4px; min-width: 34px; text-align: center; }
        .m-GET { color: var(--am-green-52); background: rgba(var(--am-green-52-rgb), .12); }
        .m-POST { color: var(--am-amber-56); background: rgba(var(--am-amber-56-rgb), .12); }
        .m-PUT { color: var(--am-blue-66); background: rgba(var(--am-blue-66-rgb), .14); }
        .m-DELETE { color: var(--am-red-71); background: rgba(var(--am-red-61-rgb), .14); }
        .fd-api .col { color: var(--content-tertiary); font-size: var(--sr-fs-sm); padding-left: 7px; border-left: 1px solid var(--sr-hairline); }
        .fd-api .x2 { font-size: 10px; color: var(--content-muted); }
        .fd-api.bad { border-color: rgba(var(--sev-rgb), .55); background: rgba(var(--sev-rgb), .1); }
        .fd-api.bad .st { color: var(--sev); font-size: 10px; }
        .fd-api.other { color: var(--content-tertiary); background: transparent; border-style: dashed; }
        .fd-api.other .m { opacity: .55; }
        .fd-apis-foot { padding: 7px 14px; font-size: var(--sr-fs-sm); color: var(--content-muted); border-top: 1px solid var(--sr-hairline); }

        /* evidence */
        .fd-ev { display: grid; grid-template-columns: minmax(150px, 210px) 1fr; border: 1px solid var(--sr-hairline); border-radius: 10px; overflow: hidden; font-size: var(--sr-fs); }
        .fd-ev > * { padding: 8px 14px; border-top: 1px solid var(--sr-hairline); min-width: 0; }
        .fd-ev > :nth-child(1), .fd-ev > :nth-child(2) { border-top: 0; }
        .fd-ev .k { color: var(--content-tertiary); background: rgba(var(--am-blue-66-rgb), .03); }
        .fd-ev .v { color: var(--content-primary); word-break: break-word; line-height: 1.5; }
        .fd-ev .v .fd-snippet { margin: 0; padding: 6px 10px; font-family: "JetBrains Mono", SFMono-Regular, Menlo, monospace; font-size: .8125rem; line-height: 1.5; white-space: pre-wrap; color: var(--content-primary); background: var(--surface-inset); border-radius: 6px; }
        .fd-ev .chip { display: inline-flex; align-items: center; gap: 5px; margin: 1px 6px 1px 0; padding: 1px 8px; border-radius: 999px; background: rgba(var(--am-blue-66-rgb), .1); color: var(--content-primary); font-size: var(--sr-fs-sm); }
        .fd-ev .chip i { font-size: 9.5px; color: var(--content-link); }
        .fd-ev code, .fd-ev .field { font-family: "JetBrains Mono", SFMono-Regular, Menlo, monospace; font-size: .8125rem; color: var(--am-cyan-53); background: rgba(var(--am-cyan-53-rgb), .1); padding: 1px 6px; border-radius: 4px; }
        .fd-ev .field { display: inline-block; margin: 1px 5px 1px 0; }
        .fd-ev .state { display: inline-flex; align-items: center; gap: 6px; font-weight: 600; }
        .fd-ev .state.good { color: var(--sr-ok); }
        .fd-ev .state.bad { color: var(--sev-critical); }
        .fd-ev .rest { color: var(--content-tertiary); margin-left: 6px; }
        .fd-meter { display: inline-block; vertical-align: middle; width: 64px; height: 6px; border-radius: 999px; background: rgba(var(--am-blue-66-rgb), .14); margin: 0 8px; overflow: hidden; }
        .fd-meter span { display: block; height: 100%; border-radius: 999px; background: var(--sr-ok); }

        /* hooks */
        .fd-hooks { display: grid; grid-template-columns: repeat(auto-fill, minmax(290px, 1fr)); gap: 10px; }
        .fd-hook { border: 1px solid var(--sr-hairline); border-radius: 10px; padding: 11px 13px; background: var(--surface-inset); }
        .fd-hook-top { display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-bottom: 8px; }
        .fd-hook-level { font-size: var(--sr-fs-xs); color: var(--content-muted); text-transform: uppercase; letter-spacing: .06em; font-weight: 700; }
        .fd-hook-name { font-weight: 700; font-size: var(--sr-fs); color: var(--content-primary); overflow-wrap: anywhere; line-height: 1.35; }
        .fd-hook-sub { font-size: var(--sr-fs-sm); color: var(--content-tertiary); margin-top: 3px; }
        .fd-hook-sub i { font-size: 6px; vertical-align: middle; margin-right: 2px; }
        .fd-hook-sub .on { color: var(--sr-ok); }
        .fd-hook-sub .off { color: var(--sev-medium); }
        .fd-verdict { flex: 0 0 auto; display: inline-flex; align-items: center; gap: 5px; padding: 2px 9px; border-radius: 999px; font-size: var(--sr-fs-xs); font-weight: 700; white-space: nowrap; cursor: help; }
        .v-good { color: var(--sr-ok); background: rgba(var(--sr-ok-rgb), .13); }
        .v-warn { color: var(--sev-medium); background: rgba(var(--sev-medium-rgb), .14); }
        .v-none { color: var(--content-tertiary); background: var(--surface-hover); }
        .fd-checks { display: flex; flex-direction: column; gap: 4px; margin-top: 10px; padding-top: 9px; border-top: 1px dashed var(--sr-hairline); font-size: var(--sr-fs-sm); }
        .fd-check { display: flex; align-items: baseline; gap: 7px; color: var(--content-tertiary); line-height: 1.4; }
        .fd-check i { font-size: 10px; width: 10px; text-align: center; }
        .fd-check span { flex: 1; min-width: 0; }
        .fd-check code { flex: 0 0 auto; font-family: "JetBrains Mono", SFMono-Regular, Menlo, monospace; font-size: var(--sr-fs-xs); color: var(--content-muted); background: none; padding: 0; }
        .fd-check.ok { color: var(--content-primary); }
        .fd-check.ok i { color: var(--sr-ok); }
        .fd-check:not(.ok) i { color: var(--content-muted); }
        .fd-hook-foot { margin-top: 8px; font-size: var(--sr-fs-sm); color: var(--content-tertiary); }
        .fd-hook-foot b { color: var(--content-secondary); font-weight: 600; }

        /* exploit */
        .fd-term { border-radius: 10px; overflow: hidden; border: 1px solid rgba(var(--am-slate-00-rgb), .35); background: var(--am-slate-07); }
        .fd-term-head { display: flex; align-items: center; gap: 6px; padding: 7px 12px; background: var(--am-slate-12); border-bottom: 1px solid rgba(var(--am-slate-100-rgb), .06); font-size: var(--sr-fs-sm); color: var(--am-slate-59); }
        .fd-term-head .d { width: 9px; height: 9px; border-radius: 50%; background: var(--am-slate-24); }
        .fd-term-head .d:nth-child(1) { background: rgba(var(--am-red-61-rgb), .75); }
        .fd-term-head .d:nth-child(2) { background: rgba(var(--am-amber-56-rgb), .75); }
        .fd-term-head .d:nth-child(3) { background: rgba(var(--am-green-44-rgb), .75); }
        .fd-term-head .t { margin-left: 8px; }
        .fd-term-head .copy { margin-left: auto; cursor: pointer; color: var(--am-blue-66); }
        .fd-term pre { margin: 0; padding: 12px 14px; font-size: .8125rem; line-height: 1.6; white-space: pre-wrap; word-break: break-word; color: var(--am-slate-86); max-height: 360px; overflow: auto; }
        .fd-term .c { color: var(--am-slate-51); font-style: italic; }
        .fd-term .k { color: var(--am-green-52); font-weight: 700; }
        .fd-term .s { color: var(--am-amber-69); }
        .fd-term .f { color: var(--am-blue-66); }
        .fd-term .v { color: var(--am-indigo-76); }

        /* fix */
        .fd-remedy { display: flex; gap: 12px; align-items: flex-start; font-size: var(--sr-fs); line-height: 1.6; padding: 12px 14px; border-radius: 8px; background: rgba(var(--sr-ok-rgb), .07); border: 1px solid rgba(var(--sr-ok-rgb), .22); color: var(--content-primary); }
        .fd-remedy > i { color: var(--sr-ok); margin-top: 4px; }
        .fd-code-head { display: flex; align-items: center; gap: 8px; margin: 14px 0 8px; font-size: var(--sr-fs-sm); color: var(--content-secondary); }
        .fd-code-head .lang { font-size: var(--sr-fs-xs); padding: 1px 7px; border-radius: 999px; background: rgba(var(--am-blue-66-rgb), .12); color: var(--content-link); }
        .fd-code-head .ro { color: var(--content-muted); font-size: var(--sr-fs-sm); }
        .fd-code-head .copy { margin-left: auto; cursor: pointer; color: var(--content-link); font-size: var(--sr-fs-sm); }
        .fd-editor { position: relative; height: 400px; border: 1px solid var(--sr-hairline); border-radius: 10px; overflow: hidden; }
        .fd-editor > div { position: absolute; inset: 0; }

        /* actions */
        .fd-actions { display: flex; flex-wrap: wrap; gap: 8px; padding: 12px 20px; border-top: 1px solid var(--sr-hairline); align-items: center; background: var(--surface-1); }
        .fd-actions .spacer { flex: 1; }
        .fd-btn { display: inline-flex; align-items: center; gap: 7px; height: 32px; padding: 0 14px; border-radius: 8px; font-size: var(--sr-fs); font-weight: 600; cursor: pointer; border: 1px solid var(--sr-card-border); background: var(--surface-2); color: var(--content-primary); white-space: nowrap; }
        .fd-btn:hover:not(:disabled) { border-color: var(--border-brand); background: rgba(var(--am-blue-66-rgb), .1); }
        .fd-btn:disabled { opacity: .55; cursor: default; }
        .fd-btn.rec { border: 0; background-image: var(--am-grad-brand); color: var(--content-on-brand); box-shadow: 0 2px 10px rgba(var(--am-blue-35-rgb), .35); }
        .fd-btn.rec:hover:not(:disabled) { background-image: var(--am-grad-brand-3-hover); }
        .fd-btn.rec .star { color: var(--am-amber-56); }
        .fd-btn.skip { background: transparent; color: var(--sev-medium); border-color: rgba(var(--sev-medium-rgb), .45); }
        .fd-btn.skip:hover:not(:disabled) { background: rgba(var(--sev-medium-rgb), .1); border-color: var(--sev-medium); }
        .fd-busy { font-size: var(--sr-fs-sm); color: var(--content-link); }

        /* empty */
        .fd-empty { height: 100%; display: flex; align-items: center; justify-content: center; padding: 30px; overflow: auto; }
        .fd-empty-inner { max-width: 720px; text-align: center; color: var(--content-tertiary); font-size: var(--sr-fs); }
        .fd-empty-icon { width: 60px; height: 60px; margin: 0 auto 14px; border-radius: 18px; display: flex; align-items: center; justify-content: center; font-size: 24px; background: rgba(var(--am-blue-66-rgb), .1); color: var(--content-link); }
        .fd-empty h3 { font-size: 1.15rem; font-weight: 700; color: var(--content-primary); margin: 0 0 6px; }

        :host-context(html.LIGHT) .fd-term { border-color: var(--am-slate-21); }
        :host-context(html.LIGHT) .fd-ev code, :host-context(html.LIGHT) .fd-ev .field { color: var(--am-teal-23); background: rgba(var(--am-teal-23-rgb), .08); }
        :host-context(html.LIGHT) .k-READ .fd-kind-label i { color: var(--am-cyan-41); background: rgba(var(--am-cyan-41-rgb), .12); }
        :host-context(html.LIGHT) .k-SYSTEM .fd-kind-label i { color: var(--am-indigo-57); background: rgba(var(--am-indigo-57-rgb), .12); }
        :host-context(html.LIGHT) .m-GET { color: var(--am-green-27); background: rgba(var(--am-green-27-rgb), .1); }
        :host-context(html.LIGHT) .m-POST { color: var(--am-amber-35); background: rgba(var(--am-amber-35-rgb), .12); }
        :host-context(html.LIGHT) .m-PUT { color: var(--am-blue-39); background: rgba(var(--am-blue-39-rgb), .1); }
        :host-context(html.LIGHT) .m-DELETE { color: var(--am-red-46); background: rgba(var(--am-red-46-rgb), .1); }
    `],
})
export class SecurityFindingDetailC implements OnChanges {
    @Input() finding: ISecurityFinding | null = null;
    @Input() report: ISecurityReport | null = null;
    @Input() busy = false;
    @Output() action = new EventEmitter<{ finding: ISecurityFinding; action: ISecurityActionOption }>();
    @Output() openPage = new EventEmitter<ISecurityActionOption>();
    /** Another finding of the report, by its key : the cause of this one, or one which goes with it. */
    @Output() show = new EventEmitter<string>();

    ESecurityFindingStatus = ESecurityFindingStatus;
    ESecurityActionKind = ESecurityActionKind;
    SECURITY_SEVERITIES = SECURITY_SEVERITIES;

    /** The finding in words, rebuilt when the finding changes. */
    category: ISecurityCategoryMeta | null = null;
    targetParts: ITargetPart[] = [];
    pathParts: string[] = [];
    apiPanels: IApiPanel[] = [];
    evidence: IEvidenceView[] = [];
    hooks: IHookView[] = [];
    attackLines: IAttackLine[] = [];
    /** The pages of the finding : of its item, of the utility class the mistake is in. */
    pageActions: ISecurityActionOption[] = [];
    /** The open findings which go with this one, the first few of them. */
    below: ISecurityFinding[] = [];
    belowMore = 0;

    /** The suggested code is shown in a read only Monaco editor, with the language of the finding. */
    editorOptions: IStandaloneEditorConstructionOptions = {
        readOnly: true,
        language: CODE_LANGUAGES.typescript,
        minimap: { enabled: false },
        contextmenu: false,
        scrollBeyondLastLine: false,
        lineNumbersMinChars: 3,
    };

    private monacoEditor: MonacoEditorProxy | null = null;

    constructor(private generalS: GeneralCS, private ns: NotificationCS, private cd: ChangeDetectorRef) {
    }

    ngOnChanges(changes: SimpleChanges) {
        if (!changes.finding) return;
        this.buildView();
        const language = this.codeLanguage();
        if (language !== this.editorOptions.language) {
            this.editorOptions = {
                ...this.editorOptions,
                language,
            };
        }
        this.pushCode();
    }

    /** The editor of the suggested code is ready (it is created again whenever a finding with code follows one without). */
    editorGenerated(monacoEditor: MonacoEditorProxy) {
        this.monacoEditor = monacoEditor;
        this.pushCode();
    }

    private pushCode() {
        if (!this.monacoEditor) return;
        const code = this.finding?.suggestedCode || '';
        if (this.monacoEditor.getValue() !== code) this.monacoEditor.setValue(code);
    }

    codeLanguage(): string {
        return CODE_LANGUAGES[this.finding?.suggestedCodeLanguage || 'typescript'] || CODE_LANGUAGES.typescript;
    }

    // ------------------------------------------------------------------------------------------------ the view

    private buildView() {
        const f = this.finding;
        this.category = f ? getSecurityCategory(f.category) : null;
        this.buildTarget(f);
        this.evidence = [];
        this.apiPanels = [];
        this.hooks = (f?.hooksReviewed || []).map(h => this.hookView(h));
        this.attackLines = f?.attackExample ? this.attackView(f.attackExample) : [];
        this.pageActions = (f?.actions || []).filter(a => a.kind === ESecurityActionKind.OPEN_PAGE);
        const below = !f?.closes ? [] : (this.report?.findings || []).filter(o => o.cause?.key === f.key && o.key !== f.key && o.status === ESecurityFindingStatus.OPEN);
        this.below = below.slice(0, BELOW_SHOWN);
        this.belowMore = below.length - this.below.length;
        if (!f) return;

        const apiItems: { label: string; refs: ISecurityApiRef[] }[] = [];
        for (const e of f.evidence || []) {
            const refs = parseSecurityApiList(e.value);
            if (refs) {
                apiItems.push({
                    label: e.label,
                    refs,
                });
            } else if (!(e.label === 'Pre-hooks reviewed' && this.hooks.length)) this.evidence.push(this.evidenceView(e));
        }
        this.buildApiPanels(f, apiItems);
    }

    /** Where the finding lives : the path of its collection, then the group, user, provider ... it is about. */
    private buildTarget(f: ISecurityFinding | null) {
        const t = f?.target || {};
        this.pathParts = [t.instanceName, t.databaseName, t.collectionName].filter(o => !!o);
        const parts: ITargetPart[] = [];
        const add = (icon: string, kind: string, value: string | undefined) => {
            if (!value) return;
            parts.push({
                icon,
                kind,
                value,
            });
        };
        add('fas fa-users', 'group', t.groupName);
        add('fas fa-user', 'API user', t.apiUserName);
        add('fas fa-id-badge', 'auth provider', t.providerName);
        // A leak of the code : the piece of code and its line, in its language.
        if (t.codeKind) {
            add('fas fa-file-code', (SECURITY_CODE_KINDS[t.codeKind] || 'code').toLowerCase(), `${t.codeName}${t.line ? `, line ${t.line}` : ''}`);
            add('fas fa-language', 'language', getSecurityCodeLanguage(t.codeLanguage).label);
        } else add('fas fa-code', 'custom API', t.customApiName);
        add('fas fa-cogs', 'system API', t.systemApiName || t.systemApiId);
        add('fas fa-code-branch', `${String(t.hookLevel || '').toLowerCase()} hook`.trim(), t.hookName);
        this.targetParts = parts;
    }

    /**
     * The API lists of the evidence as readable names, grouped by read / change / delete. When the finding concerns
     * only some of the reachable APIs (unscoped, bypassing ...), one panel shows every reachable API with those apart.
     */
    private buildApiPanels(f: ISecurityFinding, apiItems: { label: string; refs: ISecurityApiRef[] }[]) {
        const flagged = f.target?.apiIds?.length ? f.target.apiIds : null;
        const collection = f.target?.collectionName;
        const sameAsFlagged = (refs: ISecurityApiRef[]) => !!flagged && refs.length === flagged.length && refs.every(r => flagged.indexOf(r.id) >= 0);
        const reachable = apiItems.find(o => o.label === 'Reachable APIs');
        if (reachable) this.apiPanels.push(this.apiPanel(f, reachable.label, reachable.refs, flagged, collection));
        for (const item of apiItems) {
            if (item === reachable || (reachable && sameAsFlagged(item.refs))) continue;
            this.apiPanels.push(this.apiPanel(f, item.label, item.refs, null, collection));
        }
        if (!apiItems.length && flagged) {
            const refs = flagged.map(o => parseSecurityApiRef(o)).filter(o => !!o);
            if (refs.length) this.apiPanels.push(this.apiPanel(f, 'APIs', refs, null, collection));
        }
    }

    private apiPanel(f: ISecurityFinding, title: string, refs: ISecurityApiRef[], flagged: string[] | null, collection?: string): IApiPanel {
        const groups = groupSecurityApis(refs, flagged, collection);
        const total = groups.reduce((n, g) => n + g.count, 0);
        const flaggedCount = groups.reduce((n, g) => n + g.flaggedCount, 0);
        const names = groups.reduce((n, g) => n + g.chips.length, 0);
        const mixed = flaggedCount > 0 && flaggedCount < total;
        const flaggedWord = API_FLAGGED_WORDS[f.type] || 'concerned';
        const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`;
        return {
            title,
            summary: mixed ? `${flaggedCount} of ${total} ${flaggedWord}` : `${plural(total, 'API')}${names !== total ? ` · ${plural(names, 'name')}` : ''}`,
            groups,
            mixed,
            flaggedWord,
            hasTwins: groups.some(g => g.chips.some(c => c.variants.length > 1)),
        };
    }

    private evidenceView(e: ISecurityEvidenceItem): IEvidenceView {
        const value = String(e.value ?? '');
        const view: IEvidenceView = {
            label: e.label,
            kind: 'text',
            value,
        };
        const list = value.split(',').map(o => o.trim()).filter(o => !!o);
        if (GROUP_LIST_LABELS.indexOf(e.label) >= 0 || (USER_LIST_LABELS.indexOf(e.label) >= 0 && value !== 'none')) {
            view.kind = 'chips';
            view.chips = list;
            view.chipIcon = GROUP_LIST_LABELS.indexOf(e.label) >= 0 ? 'fas fa-users' : 'fas fa-user';
        } else if (/^Token of .+ carries$/.test(e.label)) {
            view.kind = 'fields';
            view.chips = list;
        } else if (e.label === 'Person token') {
            view.kind = 'token';
            view.good = /^required\b/.test(value);
            const m = /^(not required|required)\s*\((.*)\)$/.exec(value);
            view.value = m ? m[1] : value;
            view.note = m ? m[2] : '';
        } else if (e.label === 'Owner column') {
            const m = /^(.+?) \((\d{1,3})%(?:, (.*))?\)$/.exec(value);
            if (m) {
                view.kind = 'owner';
                view.column = m[1];
                view.pct = Math.min(100, +m[2]);
                view.reason = m[3] || '';
            }
        } else if (e.label === 'Flag') {
            const m = /^apisRegex\.(\w+) = true$/.exec(value);
            view.kind = 'code';
            view.note = m && SECURITY_GROUP_FLAGS[m[1]] ? SECURITY_GROUP_FLAGS[m[1]] : '';
        } else if (e.label === 'expiresInSeconds' && /^\d+$/.test(value)) {
            view.kind = 'code';
            view.note = this.duration(+value);
        } else if (e.label === 'select' || e.label === 'Switch' || e.label === 'Path') {
            view.kind = 'code';
        } else if (e.label === 'Code') {
            // The lines of a leak of the code, as they are written.
            view.kind = 'snippet';
        }
        return view;
    }

    private hookView(h: ISecurityHookReview): IHookView {
        const verdict = SECURITY_HOOK_VERDICTS[h.verdict] || SECURITY_HOOK_VERDICTS.NOT_A_ROW_SCOPE;
        return {
            name: h.name,
            level: String(h.level || '').toLowerCase(),
            isActive: h.isActive,
            groups: h.groupNames?.length ? h.groupNames.join(', ') : 'every group',
            identities: (h.identities || []).map(i => SECURITY_IDENTITY_LABELS[i] || i).join(', '),
            verdict,
            verdictKey: h.verdict,
            checks: [
                {
                    label: 'Filters get all and the by id APIs' + this.pickedNote(h, ESecurityApiFamily.QUERY_FIND),
                    code: 'query.find',
                    ok: h.scopesQueryFind && this.reachesFamily(h, ESecurityApiFamily.QUERY_FIND),
                },
                {
                    label: 'Filters query, count and the bulk APIs' + this.pickedNote(h, ESecurityApiFamily.BODY_FIND),
                    code: 'body.find',
                    ok: h.scopesBodyFind && this.reachesFamily(h, ESecurityApiFamily.BODY_FIND),
                },
                {
                    label: 'Stamps the owner on writes' + this.pickedNote(h, ESecurityApiFamily.STAMP_OWNER),
                    code: 'body',
                    ok: h.stampsBody && this.reachesFamily(h, ESecurityApiFamily.STAMP_OWNER),
                },
                {
                    label: 'Refuses aggregate and distinct',
                    code: '',
                    ok: h.deniesUnscopable,
                },
            ],
            merge: SECURITY_MERGE_STYLES[h.mergeStyle] || h.mergeStyle,
            parseError: h.parseError,
            language: h.codeLanguage ? getSecurityCodeLanguage(h.codeLanguage).label : '',
        };
    }

    /** Whether what a hook does reaches every API of a family : it picks none of them by their id, or all. */
    private reachesFamily(h: ISecurityHookReview, family: ESecurityApiFamily): boolean {
        const picked = h.pickedApis || [];
        return !picked.length || SECURITY_API_FAMILIES[family].every(api => picked.indexOf(api) >= 0);
    }

    /** ` : only for SCHEMA_GET_ALL` when a hook picks some APIs of a family by their id. */
    private pickedNote(h: ISecurityHookReview, family: ESecurityApiFamily): string {
        const picked = (h.pickedApis || []).filter(api => SECURITY_API_FAMILIES[family].indexOf(api) >= 0);
        return this.reachesFamily(h, family) || !picked.length ? '' : ' : only for ' + picked.join(', ');
    }

    /** The request of the attacker with its comments, strings, flags and variables told apart. */
    private attackView(text: string): IAttackLine[] {
        return text.split('\n').map(line => {
            if (/^\s*#/.test(line)) {
                return {
                    comment: true,
                    tokens: [{
                        text: line,
                        cls: 'c',
                    }],
                };
            }
            const tokens: { text: string; cls: string }[] = [];
            const push = (text: string, cls: string) => {
                tokens.push({
                    text,
                    cls,
                });
            };
            const re = /("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|(?:^|\s)-[A-Za-z](?=\s)|\bcurl\b|\$[A-Z_]+)/g;
            let last = 0;
            let m: RegExpExecArray | null;
            while ((m = re.exec(line))) {
                if (m.index > last) push(line.slice(last, m.index), '');
                const t = m[0];
                push(t, t[0] === '"' || t[0] === '\'' ? 's' : (t.trim()[0] === '-' ? 'f' : (t === 'curl' ? 'k' : 'v')));
                last = m.index + t.length;
            }
            if (last < line.length) push(line.slice(last), '');
            return {
                comment: false,
                tokens,
            };
        });
    }

    private duration(seconds: number): string {
        if (seconds >= 86400) return `${Math.round(seconds / 86400)} days`;
        if (seconds >= 3600) return `${Math.round(seconds / 3600)} hours`;
        return `${Math.round(seconds / 60)} minutes`;
    }

    // ------------------------------------------------------------------------------------------------ actions

    /** The buttons : the fixes of the finding, then skip / unskip, never the "open page" ones (shown as a link). */
    fixActions(): ISecurityActionOption[] {
        return (this.finding?.actions || []).filter(a => a.kind !== ESecurityActionKind.OPEN_PAGE);
    }

    /** Whether a fix of the finding writes the code shown above it. Code which shows how something is done is written by hand. */
    isInstalledByAFix(): boolean {
        const installs = [ESecurityActionKind.ADD_ROW_SCOPE_HOOK, ESecurityActionKind.REPLACE_HOOK_CODE, ESecurityActionKind.APPLY_CODE_FIX];
        return this.fixActions().some(a => installs.includes(a.kind));
    }

    run(option: ISecurityActionOption) {
        if (this.busy || !this.finding) return;
        this.action.emit({
            finding: this.finding,
            action: option,
        });
    }

    skip() {
        if (!this.finding) return;
        this.action.emit({
            finding: this.finding,
            action: {
                kind: ESecurityActionKind.SKIP,
                label: 'Skip this finding',
                description: 'Marks the finding as acceptable. The reason is kept with the report, in git too, and the finding leaves the score.',
            },
        });
    }

    unskip() {
        if (!this.finding) return;
        this.action.emit({
            finding: this.finding,
            action: {
                kind: ESecurityActionKind.UNSKIP,
                label: 'Open it again',
            },
        });
    }

    async copy(text: string, what: string) {
        const ok = await this.generalS.copyToClipboard(text);
        if (ok) this.ns.showSuccess(`${what} copied.`);
        else this.ns.showError('Unable to copy.');
    }

    iconOf(kind: ESecurityActionKind): string {
        return securityActionIcon(kind);
    }
}
