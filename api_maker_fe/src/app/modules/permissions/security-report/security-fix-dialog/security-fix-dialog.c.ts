import { ChangeDetectionStrategy, ChangeDetectorRef, Component, Input } from '@angular/core';
import { MonacoEditorC } from 'common/app/components/monaco-editor/monaco-editor.c';
import { GeneralCS } from 'common/app/services/general-c.s';
import { MonacoCS } from 'common/app/services/monaco-c.s';
import { environment } from 'src/environments/environment';
import { AuthCS } from '../../../../../../common/app/services/auth-c.s';
import { MonacoEditorProxy } from '../../../../../../common/app/interfaces/shared/MonacoEditorProxy';
import { EMonacoLanguage } from '../../../../enums/shared/EMonacoLanguage';
import {
    ESecurityActionKind,
    ESecurityCategory,
    ESecurityHookLevel,
    ESecurityIdentity,
    ESecuritySeverity,
    SECURITY_CODE_ACTIONS,
    SECURITY_CODE_LANGUAGES,
    SECURITY_PUBLIC_CHECKS,
    getSecurityCodeLanguage,
} from '../../../../enums/shared/security/ESecurityReport';
import {
    ISecurityActionOption,
    ISecurityActionParams,
    ISecurityActionRequest,
    ISecurityFinding,
    ISecurityIdentityChoice,
    ISecurityLanguageChoice,
    ISecurityPreviewResponse,
    ISecurityThroughStep,
} from '../../../../interfaces/shared/models/ISecurityReport';
import { IUser } from '../../../../interfaces/shared/models/IUser';
import { editor } from '../../../../../types/monaco/monaco';
import {
    SECURITY_API_FAMILY_LABELS,
    SECURITY_GRANT_FIELDS,
    SECURITY_GROUP_FLAGS,
    SECURITY_HOOK_VERDICTS,
    SECURITY_SEVERITIES,
    describeSecurityGrant,
    getSecurityApiLabel,
    securityActionIcon,
} from '../security-report-labels';
import { SecurityReportS } from '../services/security-report.s';
import { SECURITY_REPORT_TOKENS } from '../security-report.styles';

import IStandaloneEditorConstructionOptions = editor.IStandaloneEditorConstructionOptions;

/** The flags a freeze can turn into explicit grants (the others can only be turned off). */
const FREEZABLE_FLAGS = ['allInstances', 'allDatabases', 'allCollections', 'allInstanceApis'];

/** The actions which write settings a person answers for first : whose the rows are, who calls a public API. */
const SETTINGS_ACTIONS = [
    ESecurityActionKind.SET_ROW_ACCESS,
    ESecurityActionKind.MARK_WRITABLE_COLUMNS,
    ESecurityActionKind.SET_SERVER_WRITES,
    ESecurityActionKind.SET_PUBLIC_ACCESS,
];

/** The actions whose change of code is shown before and after, side by side, before it is made. */
const DIFF_ACTIONS = [
    ...SETTINGS_ACTIONS,
    ESecurityActionKind.REPLACE_HOOK_CODE,
    ESecurityActionKind.ADD_INTERNAL_GUARD,
    ESecurityActionKind.APPLY_CODE_FIX,
    ESecurityActionKind.REQUIRE_TOKEN_ACCESS,
    ESecurityActionKind.ADD_TOKEN_FIELD,
];

/** Where a secret is kept in the default secret : common.apiToken. */
const SECRET_KEY = /^\p{L}[\p{L}\p{N}_]*(\.\p{L}[\p{L}\p{N}_]*)+$/u;

type TApply = (request: ISecurityActionRequest) => Promise<boolean>;

/** The tabs of the row scoping hook, in their order. */
const TABS: ('settings' | 'code')[] = ['settings', 'code'];

/** The page of the report in the docs, for a finding which names none. */
const DOCS_URL = 'https://docs.apimaker.dev/v4/docs/apis-security/api-security-report.html';

/**
 * Collects the parameters of an action before the backend applies it : the owner column, the identity and the
 * language of the row scoping hook (with its code, which can be edited), the providers to require, the way a group is
 * narrowed, the reason of a skip. An action which changes code shows the change first, as the backend would make it
 * (`preview`) : the new hook, or the code before and after side by side, and what the report reads in a hook after
 * it. Everything else has no parameter and never opens the dialog.
 */
@Component({
    selector: 'app-security-fix-dialog',
    templateUrl: './security-fix-dialog.c.html',
    changeDetection: ChangeDetectionStrategy.OnPush,
    styles: [SECURITY_REPORT_TOKENS, `
        /* Header */
        .fx-title { display: inline-flex; align-items: center; min-width: 0; }
        .fx-head-note { display: inline-block; min-width: 0; max-width: 60vw; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
        /* The help of a field : read on hover or with the keyboard */
        .fx-help { margin-left: .3rem; font-size: .72rem; font-weight: 400; color: var(--dlg-text-3); opacity: .8; cursor: help; text-transform: none; letter-spacing: 0; vertical-align: 1px; transition: opacity .12s, color .12s; }
        .fx-help:hover, .fx-help:focus { opacity: 1; color: var(--dlg-accent); outline: none; }
        .dlg-hero__side .fx-help { margin-left: 0; font-size: .9rem; }
        .dlg-hero__title { flex-wrap: wrap; }
        /* The tabs of the row scoping hook (p-tabView) : an icon before the name, what is missing or what the code reads after it */
        .fx-tab { display: inline-flex; align-items: center; gap: .45rem; }
        .fx-tab-ico { font-size: .78rem; opacity: .8; }
        .fx-tab-note { font-size: .72rem; font-weight: 400; color: var(--dlg-text-3); }
        .fx-tab-badge { min-width: 18px; height: 18px; padding: 0 5px; border-radius: 999px; font-size: .66rem; font-weight: 700; line-height: 18px; text-align: center; color: var(--am-slate-07); background: var(--dlg-warn); }
        .fx-tab-state { font-size: .75rem; color: var(--dlg-text-3); }
        .fx-tab-state.v-good { color: var(--dlg-ok); }
        .fx-tab-state.v-warn, .fx-tab-state.v-edited { color: var(--dlg-warn); }
        .fx-tab-state.v-none, .fx-tab-state.v-bad { color: var(--dlg-bad); }
        /* Settings : one readable column in the middle, a titled section per question, label left and control right */
        .fx-section { margin-top: 1.25rem; }
        .fx-form { --dlg-label: 11rem; margin-top: 0; }
        .fx-form .dlg-row { align-items: center; }
        .fx-form .dlg-label { padding-top: 0; white-space: nowrap; }
        /* The way to the rows of the person, for a collection whose rows hang on rows persons own */
        .fx-way { display: inline-block; max-width: 100%; overflow-wrap: anywhere; font-size: .8rem; color: var(--dlg-text-2); }
        .fx-section .dlg-opt__name { display: inline-flex; align-items: center; }
        .fx-section .dlg-opt.is-on .dlg-opt__ico { color: var(--dlg-accent); }
        @media (max-width: 767px) { .fx-form .dlg-row { grid-template-columns: minmax(0, 1fr); row-gap: .3rem; } .fx-form .dlg-label { text-align: left; } }
        /* Code : the tool strip above the editor, which takes the rest of the tab */
        .fx-code-head { flex: 0 0 auto; flex-wrap: wrap; row-gap: .35rem; }
        .fx-cap { margin: 0; font-size: .64rem; font-weight: 700; letter-spacing: .6px; text-transform: uppercase; color: var(--dlg-text-3); white-space: nowrap; }
        .fx-code-head ::ng-deep .fx-lang-dd { min-width: 14rem; }
        .fx-locked { font-size: .74rem; color: var(--dlg-text-3); white-space: nowrap; }
        .fx-locked i { font-size: .62rem; margin-right: .2rem; }
        .fx-sep { align-self: stretch; width: 1px; margin: .15rem .2rem; background-color: var(--dlg-line); }
        .fx-state { display: inline-flex; align-items: center; gap: .4rem; font-size: .8rem; color: var(--dlg-text-2); white-space: nowrap; }
        .fx-state > i { font-size: .7rem; }
        .fx-state.is-edited { color: var(--dlg-warn); }
        .fx-code-read { margin-left: auto; min-width: 0; }
        .fx-code-read .fx-read { justify-content: flex-end; }
        /* The change of the code : what is changed over the two sides, then the editor */
        .fx-strip .dlg-strip__field--grow { flex: 1 1 18rem; }
        .fx-strip .fx-switches { display: flex; flex-wrap: wrap; gap: 0 1.1rem; }
        .fx-diff { margin-top: .75rem; }
        .fx-diff:first-child { margin-top: 0; }
        .fx-what { flex-wrap: wrap; row-gap: .3rem; padding-top: .35rem; padding-bottom: .35rem; }
        .fx-what__name { color: var(--dlg-text); }
        .fx-what > .dlg-pill, .fx-what > .dlg-frame__note { margin-left: 0; }
        .fx-what .fx-read { margin-left: auto; }
        .fx-what__help { margin-left: .5rem; font-size: .85rem; }
        .fx-diff .dlg-sides { margin: 0; padding: .3rem 0; border-bottom: 1px solid var(--dlg-line-soft); background-color: var(--dlg-surface); }
        .fx-diff .dlg-editor { border: 0; border-radius: 0; }
        .fx-wait, .fx-refused, .fx-unchanged { flex: 1 1 auto; }
        .fx-refused .dlg-empty__ico { color: var(--dlg-warn); border-color: rgba(var(--dlg-warn-rgb), .4); background-color: rgba(var(--dlg-warn-rgb), .1); }
        .fx-unchanged .dlg-empty__ico { color: var(--dlg-ok); border-color: rgba(var(--dlg-ok-rgb), .4); background-color: rgba(var(--dlg-ok-rgb), .1); }
        .fx-strip ~ .dlg-empty { margin-top: .75rem; border: 1px dashed var(--dlg-line); border-radius: 10px; }
        /* What the report reads in a hook */
        .fx-read { display: inline-flex; flex-wrap: wrap; align-items: center; gap: .35rem; }
        .fx-verdict { text-transform: none; letter-spacing: 0; font-size: .72rem; font-weight: 600; }
        .fx-verdict i { font-size: .66rem; }
        .fx-chip { font-size: .7rem; line-height: 1.5; padding: .05rem .5rem; border-radius: 999px; color: var(--dlg-text-2); background-color: var(--dlg-surface-2); border: 1px solid var(--dlg-line-soft); white-space: nowrap; }
        .fx-read__wait { font-size: .75rem; color: var(--dlg-text-3); }
        /* A form dialog : the headline, then what is asked, at the distance of a section */
        .fx-hero + .dlg-note, .fx-hero + .dlg-form { margin-top: 1rem; }
        .fx-impact + .dlg-form { margin-top: 1rem; }
        .fx-impact + .dlg-frame { margin-top: .75rem; }
        /* NARROW_GROUP */
        .fx-flag { gap: .6rem; flex-wrap: wrap; font-weight: 600; }
        .fx-flag .dlg-code { font-weight: 400; }
        .fx-modes .dlg-tile:disabled { opacity: .45; cursor: not-allowed; }
        /* REVOKE_GRANT */
        .fx-grants .dlg-list { max-height: 18rem; }
        .fx-grant { cursor: pointer; }
        .fx-grant.off .dlg-item__name, .fx-grant.off .m, .fx-grant.off .fx-grant__detail { opacity: .5; }
        .fx-grant .p-checkbox { flex: 0 0 auto; pointer-events: none; }
        .fx-grant .p-checkbox-box { display: inline-flex; align-items: center; justify-content: center; }
        .fx-check { font-size: .7rem; line-height: 1; color: var(--am-slate-100); }
        .fx-grants .dlg-frame__head > .dlg-frame__note { margin-left: auto; }
        .fx-grants .dlg-frame__head > .dlg-link { margin-left: .25rem; }
        .fx-grant__detail { flex: 0 0 auto; font-size: .72rem; color: var(--dlg-text-3); }
        .fx-grant .m { flex: 0 0 auto; font-family: "JetBrains Mono", SFMono-Regular, Menlo, monospace; font-size: 9px; font-weight: 700; padding: 1px 5px; border-radius: 4px; min-width: 34px; text-align: center; }
        .m-GET { color: var(--am-green-52); background: rgba(var(--am-green-52-rgb), .12); }
        .m-POST { color: var(--am-amber-56); background: rgba(var(--am-amber-56-rgb), .12); }
        .m-PUT { color: var(--am-blue-66); background: rgba(var(--am-blue-66-rgb), .14); }
        .m-DELETE { color: var(--am-red-71); background: rgba(var(--am-red-61-rgb), .14); }
        :host-context(html.LIGHT) .m-GET { color: var(--am-green-27); background: rgba(var(--am-green-27-rgb), .1); }
        :host-context(html.LIGHT) .m-POST { color: var(--am-amber-35); background: rgba(var(--am-amber-35-rgb), .12); }
        :host-context(html.LIGHT) .m-PUT { color: var(--am-blue-39); background: rgba(var(--am-blue-39-rgb), .1); }
        :host-context(html.LIGHT) .m-DELETE { color: var(--am-red-46); background: rgba(var(--am-red-46-rgb), .1); }
        /* MOVE_SECRET : the places which hold the secret */
        .fx-places .dlg-list { max-height: 14rem; }
        .fx-places .dlg-item { cursor: default; }
        /* SKIP : one click reasons under the reason */
        .fx-quick { display: flex; flex-wrap: wrap; align-items: center; gap: .4rem; margin-top: .6rem; }
        .fx-quick__label { font-size: .74rem; color: var(--dlg-text-3); margin-right: .1rem; }
        .fx-quick__btn { display: inline-flex; align-items: center; gap: .4rem; padding: .15rem .65rem; border-radius: 999px; border: 1px solid var(--dlg-line); background-color: var(--dlg-surface); color: var(--dlg-text-2); font-size: .76rem; line-height: 1.5; text-align: left; cursor: pointer; transition: background-color .15s ease, color .15s ease, border-color .15s ease; }
        .fx-quick__btn i { font-size: .6rem; color: var(--dlg-accent); }
        .fx-quick__btn:hover { color: var(--dlg-text); border-color: rgba(var(--dlg-accent-rgb), .45); background-color: rgba(var(--dlg-accent-rgb), .14); }
        .fx-quick__btn.is-on { color: var(--dlg-text); font-weight: 600; border-color: rgba(var(--dlg-accent-rgb), .55); background-color: rgba(var(--dlg-accent-rgb), .22); }
        .fx-quick__btn.is-on i { color: var(--dlg-ok); }
    `],
})
export class SecurityFixDialogC {
    @Input() modalId = 'idSecurityFixDialog';

    ESecurityActionKind = ESecurityActionKind;
    ESecurityHookLevel = ESecurityHookLevel;

    finding: ISecurityFinding | null = null;
    action: ISecurityActionOption | null = null;
    params: ISecurityActionParams = {};
    /** The identity choice the user picked (provider + field) for the row scoping hook. */
    identityChoice: ISecurityIdentityChoice | null = null;
    /** What the dropdowns of the row scoping hook offer, made when the dialog opens : a dropdown keeps the list it was given. */
    ownerOptions: { label: string; items: { label: string; value: string }[] }[] = [];
    ownerColumnCount = 0;
    identityOptions: ISecurityIdentityChoice[] = [];
    levelOptions: { label: string; value: ESecurityHookLevel }[] = [];
    /** The languages a new hook can be written in. */
    languageOptions: ISecurityLanguageChoice[] = [];
    /** The groups the hook can be limited to, each with its API users, the ones reaching the collection first. */
    groupOptions: { label: string; value: string; reaches: boolean }[] = [];
    /** The columns the report found, for the ones persons decide themselves. */
    columnOptions: { label: string; value: string }[] = [];
    /** How a public custom API can know its callers. */
    checkOptions: { label: string; value: string; hint: string }[] = [];
    /** The grants a revoke takes away, in words. */
    grantRows: { value: string; label: string; method: string; detail: string }[] = [];
    /** One click reasons for a skip. */
    skipReasons: string[] = [];
    /** The hook code shown in the editor, regenerated from the parameters until the user edits it. */
    codeEdited = false;
    /** What the backend says the action changes in the code, nothing saved : the code before and after, and what the
     * report reads in a hook after the change. */
    preview: ISecurityPreviewResponse | null = null;
    previewing = false;
    loading = { apply: false };
    error = '';
    /** The tab of the row scoping hook : its settings, or its code and language. */
    tab: 'settings' | 'code' = 'settings';
    /** Where the target of the finding lives : instance, database, collection. */
    trail: string[] = [];
    /** The target when it is no collection : a group, a custom API ... */
    targetLabel: { kind: string; value: string } | null = null;

    /** How a change of code is saved, behind the help of the change. */
    readonly SAVE_NOTE = 'The code is saved through the route of its page : it is compiled and checked as when you save it there, and the account is scanned again. Git sees the change as any other.';

    editorOptions: IStandaloneEditorConstructionOptions = {
        readOnly: false,
        language: EMonacoLanguage.typescript,
        minimap: { enabled: false },
    };

    diffEditorOptions: IStandaloneEditorConstructionOptions = {
        language: EMonacoLanguage.typescript,
        minimap: { enabled: false },
        scrollBeyondLastLine: false,
    };

    private monacoEditor: MonacoEditorProxy | null = null;
    /** The editor of the code before and after : the component, which shows two codes side by side. */
    private diffEditor: MonacoEditorC | null = null;
    private apply: TApply | null = null;
    /** The code the editor of the hook was last given : what the person changes from it is theirs. */
    private lastGenerated = '';
    private previewTimer: any = null;
    /** The previews asked, so an answer which an other one followed is dropped. */
    private previewCount = 0;

    constructor(
        private generalS: GeneralCS,
        private monacoS: MonacoCS,
        private authCS: AuthCS<IUser>,
        private securityReportS: SecurityReportS,
        private cd: ChangeDetectorRef,
    ) {
    }

    show(finding: ISecurityFinding, action: ISecurityActionOption, apply: TApply) {
        this.finding = finding;
        this.action = action;
        this.apply = apply;
        this.error = '';
        this.codeEdited = false;
        this.preview = null;
        this.diffEditor = null;
        this.tab = 'settings';
        const t = finding.target || {};
        this.trail = [t.instanceName, t.databaseName, t.collectionName].filter(o => !!o);
        this.targetLabel = t.groupName ? { kind: 'Group', value: t.groupName }
            : t.customApiName ? { kind: 'Custom API', value: t.customApiName }
                : t.hookName ? { kind: 'Hook', value: t.hookName }
                    : t.providerName ? { kind: 'Auth provider', value: t.providerName }
                        : null;
        this.params = {
            ...(action.params || {}),
            groupNames: [...(action.params?.groupNames || [])],
            providerNames: [...(action.params?.providerNames || [])],
            grantValues: [...(action.params?.grantValues || [])],
            ...(action.params?.columns ? { columns: [...action.params.columns] } : {}),
            ...(action.kind === ESecurityActionKind.SET_SERVER_WRITES ? { values: { ...(action.choices?.values || {}), ...(action.params?.values || {}) } } : {}),
        };
        this.columnOptions = (action.params?.columns || []).map(c => ({
            label: c,
            value: c,
        }));
        const checks = action.choices?.checks;
        this.checkOptions = SECURITY_PUBLIC_CHECKS.filter(o => !checks || checks.indexOf(o.value) >= 0);
        if (this.isRowScope && !this.params.codeLanguage) this.params.codeLanguage = 'typescript';
        this.languageOptions = action.choices?.languages?.length ? action.choices.languages : SECURITY_CODE_LANGUAGES;
        const identities = action.choices?.identities || [];
        this.identityChoice = identities.find(o => o.identity === this.params.identity && o.identityField === this.params.identityField) || identities[0] || null;
        this.identityOptions = identities;
        // The columns the report suggests as the owner, with why, then every other column of the collection.
        const suggested = this.ownerChoices;
        const others = this.otherColumns;
        this.ownerColumnCount = suggested.length + others.length;
        this.ownerOptions = [
            {
                label: 'Suggested',
                items: suggested.map(c => ({
                    label: `${c.name} (${c.score}%) - ${c.reason}`,
                    value: c.name,
                })),
            },
            {
                label: 'Other columns',
                items: others.map(c => ({
                    label: c,
                    value: c,
                })),
            },
        ].filter(group => group.items.length);
        this.levelOptions = [
            {
                label: `Collection : only "${finding.target?.collectionName}"`,
                value: ESecurityHookLevel.COLLECTION,
            },
            {
                label: `Database : a hook on "${finding.target?.databaseName}" which picks this collection by name`,
                value: ESecurityHookLevel.DATABASE,
            },
        ];
        this.groupOptions = (action.choices?.groups || []).map(g => ({
            value: g.name,
            reaches: g.reachesCollection,
            label: `${g.name} - ${g.apiUserNames.length ? `API users : ${g.apiUserNames.join(', ')}` : 'no active API user'}${g.reachesCollection ? '' : ' (does not reach this collection)'}`,
        }));
        this.grantRows = (action.params?.grantValues || []).map(value => ({
            value,
            ...describeSecurityGrant(value),
        }));
        this.skipReasons = [
            ...(finding.category === ESecurityCategory.ROW_GATE ? ['Reference data : every person may read every row.'] : []),
            ...(finding.category === ESecurityCategory.CODE ? ['Test code : it never runs with real data.'] : []),
            'Only our own services use it, no end user can reach it.',
            `Accepted risk, reviewed on ${new Date().toISOString().slice(0, 10)}.`,
        ];
        if (this.identityChoice) this.syncIdentity();
        // The code of the report shows at once ; the backend writes it for the parameters and the language just after.
        this.lastGenerated = this.finding.suggestedCode || '';
        const language = getSecurityCodeLanguage(this.isRowScope ? this.params.codeLanguage : finding.target?.codeLanguage).editor;
        this.editorOptions = {
            ...this.editorOptions,
            language,
        };
        this.diffEditorOptions = {
            ...this.diffEditorOptions,
            language,
        };
        $(`#${this.modalId}`).modal('show');
        this.cd.detectChanges();
        if (this.monacoEditor && this.isRowScope) {
            setTimeout(() => {
                this.monacoEditor.setLanguage(language);
                this.setHookCode(this.lastGenerated);
            }, 200);
        }
        if (this.changesCode) this.refreshPreview().then();
    }

    hide() {
        clearTimeout(this.previewTimer);
        $(`#${this.modalId}`).modal('hide');
    }

    get isRowScope(): boolean {
        return this.action?.kind === ESecurityActionKind.ADD_ROW_SCOPE_HOOK;
    }

    get isReplace(): boolean {
        return this.action?.kind === ESecurityActionKind.REPLACE_HOOK_CODE;
    }

    /** The settings of a table say whose its rows are : each person's own. */
    get isRowOwner(): boolean {
        return this.action?.kind === ESecurityActionKind.SET_ROW_ACCESS && this.params.rowAccess !== 'shared';
    }

    /** The settings need an answer first : there is no change to show until then. */
    get waitsForAnswer(): boolean {
        return !!this.action && SETTINGS_ACTIONS.indexOf(this.action.kind) >= 0 && !!this.footTodo;
    }

    /** The ways a public API knows its callers, in the help next to them. */
    get checkHelp(): string {
        return this.checkOptions.map(o => `${o.label} : ${o.hint}`).join('\n\n');
    }

    /** The callers of the public API have a key each, which stands in a table. */
    get hasStoredKeys(): boolean {
        return this.params.check === 'STORED_KEY';
    }

    /** The values which were typed for the columns the server writes : an empty one leaves its column to the persons. */
    get writtenValues(): { [column: string]: string } {
        const typed = Object.entries(this.params.values || {}).map(([column, value]) => [column, String(value ?? '').trim()]);
        const values: { [column: string]: string } = {};
        typed.filter(([, value]) => value !== '').forEach(([column, value]) => values[column] = value);
        return values;
    }

    get isSkip(): boolean {
        return this.action?.kind === ESecurityActionKind.SKIP;
    }

    showTab(tab: 'settings' | 'code') {
        this.tab = tab;
        this.cd.detectChanges();
    }

    /** The tab of the p-tabView, by its index. */
    get tabIndex(): number {
        return TABS.indexOf(this.tab);
    }

    set tabIndex(index: number) {
        this.tab = TABS[index] || 'settings';
    }

    /** A dialog of code takes the height of the window : the editor gets the room the rest leaves. */
    get fills(): boolean {
        return this.isRowScope || this.showsDiff;
    }

    get actionIcon(): string {
        return this.action ? securityActionIcon(this.action.kind) : '';
    }

    get docsUrl(): string {
        return this.finding?.docsUrl || DOCS_URL;
    }

    get severityLabel(): string {
        const severity = this.finding?.severity;
        return severity ? (SECURITY_SEVERITIES[severity]?.label || severity) : '';
    }

    /** What the action still needs before it can be applied, said in the footer. */
    get footTodo(): string {
        if (!this.action) return '';
        switch (this.action.kind) {
        case ESecurityActionKind.ADD_ROW_SCOPE_HOOK:
            return this.missingFields.length ? `Fill in : ${this.missingFields.join(', ')}` : '';
        case ESecurityActionKind.SET_ROW_ACCESS:
        case ESecurityActionKind.REPLACE_HOOK_CODE: {
            if (!this.isReplace && !this.isRowOwner) return '';
            const missing = [
                ...(this.params.ownerColumn ? [] : [this.through.length ? 'Link column' : 'Owner column']),
                ...(this.params.identityField ? [] : ['Identity']),
            ];
            return missing.length ? `Fill in : ${missing.join(', ')}` : '';
        }
        case ESecurityActionKind.MARK_WRITABLE_COLUMNS:
            return (this.params.columns || []).length ? '' : 'Choose : Columns';
        case ESecurityActionKind.SET_SERVER_WRITES:
            return Object.keys(this.writtenValues).length ? '' : 'Fill in : the value of one column at least';
        case ESecurityActionKind.SET_PUBLIC_ACCESS: {
            const missing = [
                ...(this.params.check ? [] : ['How it knows its callers']),
                ...((this.params.reason || '').trim() ? [] : ['Who calls it']),
                ...(this.hasStoredKeys && !(this.params.table || '').trim() ? ['Table'] : []),
                ...(this.hasStoredKeys && !(this.params.column || '').trim() ? ['Column'] : []),
            ];
            return missing.length ? `Fill in : ${missing.join(', ')}` : '';
        }
        case ESecurityActionKind.MOVE_SECRET:
            return SECRET_KEY.test((this.params.secretKey || '').trim()) ? '' : 'Fill in : Key, like common.apiToken';
        case ESecurityActionKind.REQUIRE_PERSON_TOKEN:
            return (this.params.providerNames || []).length ? '' : 'Choose : Auth providers';
        case ESecurityActionKind.REVOKE_GRANT:
            return this.checkedGrantCount ? '' : 'Check at least one grant';
        case ESecurityActionKind.SKIP:
            return (this.params.reason || '').trim() ? '' : 'Fill in : Reason';
        default:
            return '';
        }
    }

    /** What the row scoping hook still needs before it can be installed. */
    get missingFields(): string[] {
        if (!this.isRowScope) return [];
        return [
            ...(this.params.ownerColumn ? [] : [this.through.length ? 'Link column' : 'Owner column']),
            ...(this.params.identityField ? [] : ['Identity']),
            ...((this.params.hookName || '').trim() ? [] : ['Hook name']),
        ];
    }

    /** Why the language of the new hook is the one shown. */
    get languageHelp(): string {
        const name = this.finding?.target?.collectionName;
        return this.languageLocked
            ? `The hooks which run for "${name}" are written in ${this.languageLabel} : an API runs the code of one language, so the new hook is written in it too.`
            : `No hook runs for "${name}" yet : the language most of your code is written in is chosen, any other works. The code is written again in the language picked.`;
    }

    /** The pill of the severity in the headline of a skip. */
    get severityPill(): string {
        switch (this.finding?.severity) {
        case ESecuritySeverity.CRITICAL:
        case ESecuritySeverity.HIGH: return 'dlg-pill--bad';
        case ESecuritySeverity.MEDIUM: return 'dlg-pill--warn';
        default: return 'dlg-pill--info';
        }
    }

    /** The action changes code : the backend shows the change before it is made. */
    get changesCode(): boolean {
        return !!this.action && SECURITY_CODE_ACTIONS.indexOf(this.action.kind) >= 0;
    }

    /** The change is shown as the code before and after, side by side. */
    get showsDiff(): boolean {
        return !!this.action && DIFF_ACTIONS.indexOf(this.action.kind) >= 0;
    }

    /** The language of the hooks of the collection decides the one of a new hook : one API runs code of one language. */
    get languageLocked(): boolean {
        return !!this.params.languageLocked;
    }

    get languageLabel(): string {
        return getSecurityCodeLanguage(this.preview?.codeLanguage || this.params.codeLanguage || this.finding?.target?.codeLanguage).label;
    }

    /** What the report reads in the hook after the change. */
    get verdict() {
        return this.preview?.verdict ? SECURITY_HOOK_VERDICTS[this.preview.verdict] : null;
    }

    /** The pill of the verdict, in the colours of the dialogs. */
    get verdictPill(): string {
        switch (this.verdict?.tone) {
        case 'good': return 'dlg-pill--on';
        case 'warn': return 'dlg-pill--warn';
        default: return 'dlg-pill--bad';
        }
    }

    get coveredLabels(): string[] {
        return (this.preview?.covered || []).map(family => SECURITY_API_FAMILY_LABELS[family] || family);
    }

    get ownerChoices() {
        return this.action?.choices?.ownerColumns || [];
    }

    /** A collection whose rows hang on rows persons own : the tables on the way, the one persons own first. */
    get through(): ISecurityThroughStep[] {
        return this.params?.through || [];
    }

    /** The table the rows of the collection hang on : the last one of the way. */
    get parentTable(): string {
        const way = this.through;
        return way.length ? way[way.length - 1].collection : '';
    }

    /** The way to the rows of the person, said : `orders (customer_id) → order_items (order_id)`. */
    get throughLabel(): string {
        return this.through.map(step => `${step.collection} (${step.by})`).join(' → ');
    }

    /** What the column of the collection the hook filters by is called : the owner, or the link to the parent row. */
    get ownerColumnLabel(): string {
        return this.through.length ? `Column linking to "${this.parentTable}"` : 'Owner column';
    }

    /** What that column is, in the help next to it. */
    get ownerColumnHelp(): string {
        return this.through.length
            ? `The column of "${this.finding?.target?.collectionName}" which holds the key of a row of "${this.parentTable}". Every request is limited to the rows whose value is the key of a row of "${this.parentTable}" which belongs to the caller.`
            : 'The column whose value says which person a row belongs to. Every request is limited to the rows where it equals the id of the caller.';
    }

    /** Which field of the token to pick, in the help next to it. */
    get identityHelp(): string {
        const first = this.through[0];
        return first
            ? `What the auth provider puts in g.req.auth. Pick the field which holds the same value as "${first.by}" of "${first.collection}".`
            : 'What the auth provider puts in g.req.auth. Pick the field which holds the same value as the owner column.';
    }

    get otherColumns(): string[] {
        const suggested = this.ownerChoices.map(o => o.name);
        return (this.action?.choices?.columns || []).filter(c => suggested.indexOf(c) < 0);
    }

    get identityChoices() {
        return this.action?.choices?.identities || [];
    }

    syncIdentity() {
        if (!this.identityChoice) return;
        this.params.identity = this.identityChoice.identity;
        this.params.identityField = this.identityChoice.identityField;
    }

    /** The code follows the parameters until the user touches it in the editor. */
    paramsChanged() {
        this.syncIdentity();
        if (!this.codeEdited) this.schedulePreview(250);
        this.cd.detectChanges();
    }

    /** A hook of another language is written again, in it. */
    languageChanged() {
        const language = getSecurityCodeLanguage(this.params.codeLanguage).editor;
        this.editorOptions = {
            ...this.editorOptions,
            language,
        };
        if (this.monacoEditor) this.monacoEditor.setLanguage(language);
        this.regenerate();
    }

    regenerate() {
        this.codeEdited = false;
        this.schedulePreview(0);
        this.cd.detectChanges();
    }

    private schedulePreview(delay: number) {
        if (!this.changesCode) return;
        clearTimeout(this.previewTimer);
        this.previewTimer = setTimeout(() => this.refreshPreview(), delay);
    }

    /** Asks the backend what the action would change, nothing saved : the code it writes, and what the report reads in it. */
    async refreshPreview() {
        if (!this.finding || !this.action || !this.changesCode) return;
        const count = ++this.previewCount;
        if (this.waitsForAnswer) {
            this.preview = null;
            this.previewing = false;
            this.showPreview();
            this.cd.detectChanges();
            return;
        }
        this.previewing = true;
        this.cd.detectChanges();
        try {
            const res = await this.securityReportS.preview({
                findingKey: this.finding.key,
                kind: this.action.kind,
                params: this.requestParams(true),
            });
            if (count !== this.previewCount) return;
            this.preview = res.data;
            this.showPreview();
        } catch (e: any) {
            if (count !== this.previewCount) return;
            this.preview = { refused: e?.error?.errors?.[0]?.message || e?.message || 'The change could not be prepared.' };
            this.showPreview();
        } finally {
            if (count === this.previewCount) {
                this.previewing = false;
                this.cd.detectChanges();
            }
        }
    }

    /** The code of the preview goes into the editors : the new hook into its editor (unless the person changed it),
     * the code before and after into the diff. */
    private showPreview() {
        const p = this.preview;
        if (!p || p.refused || p.unchanged || p.after == null) {
            // The editor of the two sides leaves the page with the change : the next one brings its own (diffReady).
            this.diffEditor = null;
            return;
        }
        if (this.isRowScope && !this.codeEdited && this.monacoEditor) this.setHookCode(p.after);
        if (this.showsDiff && this.diffEditor) this.diffEditor.initDiffEditor(p.before || '', p.after, p.editor || 'typescript', false, !this.isReplace, true);
    }

    private setHookCode(code: string) {
        if (!this.monacoEditor) return;
        this.monacoEditor.setValue(code);
        this.lastGenerated = this.monacoEditor.getValue();
    }

    async editorGenerated(monacoEditor: MonacoEditorProxy) {
        this.monacoEditor = monacoEditor;
        await this.monacoS.loadSchemaEditorSettings(environment.BE_HOST_PORT, this.authCS.getUserId(), null);
        if (this.isRowScope) {
            this.monacoEditor.setLanguage(getSecurityCodeLanguage(this.params.codeLanguage).editor);
            this.setHookCode(this.preview?.after ?? this.lastGenerated);
        }
        this.monacoEditor.onDidChangeModelContent(() => {
            if (!this.isRowScope || this.monacoEditor.getValue() === this.lastGenerated) return;
            this.codeEdited = true;
            // What the report reads in the code as it is now : the verdict follows the edits.
            this.schedulePreview(800);
            this.cd.detectChanges();
        });
    }

    /** The editor of the code before and after is ready : the preview goes into it once it is there. */
    diffReady(editorC: MonacoEditorC) {
        this.diffEditor = editorC;
        this.showPreview();
    }

    /** The parameters sent : with the code of the hook when the person changed it. A preview of a rewritten hook is
     * always the code of the report : what the person changes on its right side is sent when it is applied. */
    private requestParams(forPreview: boolean): ISecurityActionParams {
        const params: ISecurityActionParams = { ...this.params };
        if (this.action?.kind === ESecurityActionKind.SET_SERVER_WRITES) params.values = this.writtenValues;
        if (this.action?.kind === ESecurityActionKind.SET_PUBLIC_ACCESS && !this.hasStoredKeys) {
            delete params.table;
            delete params.column;
        }
        if (this.isRowScope) {
            params.hookCode = this.codeEdited && this.monacoEditor ? this.monacoEditor.getValue() : undefined;
            if (params.level === ESecurityHookLevel.DATABASE && !this.codeEdited) params.hookCode = undefined;
        }
        if (this.isReplace) {
            const edited = forPreview ? undefined : this.diffEditor?.editorDiff?.getModel?.()?.modified?.getValue?.();
            params.hookCode = typeof edited === 'string' && edited.trim() && this.preview?.after != null && edited !== this.preview.after ? edited : undefined;
        }
        return params;
    }

    /** The change the backend showed can be made : it is ready, not refused, and changes something. */
    private previewReady(): boolean {
        return !!this.preview && !this.previewing && !this.preview.refused && !this.preview.unchanged && !this.preview.parseError;
    }

    canApply(): boolean {
        if (!this.action) return false;
        switch (this.action.kind) {
        case ESecurityActionKind.ADD_ROW_SCOPE_HOOK:
            return !!(this.params.ownerColumn && this.params.identityField && (this.params.hookName || '').trim()) && !this.preview?.parseError && !this.preview?.refused;
        case ESecurityActionKind.REPLACE_HOOK_CODE:
            return !!(this.params.ownerColumn && this.params.identityField) && this.previewReady();
        case ESecurityActionKind.ADD_INTERNAL_GUARD:
        case ESecurityActionKind.APPLY_CODE_FIX:
        case ESecurityActionKind.REQUIRE_TOKEN_ACCESS:
        case ESecurityActionKind.ADD_TOKEN_FIELD:
            return this.previewReady();
        case ESecurityActionKind.SET_ROW_ACCESS:
        case ESecurityActionKind.MARK_WRITABLE_COLUMNS:
        case ESecurityActionKind.SET_SERVER_WRITES:
        case ESecurityActionKind.SET_PUBLIC_ACCESS:
            return !this.footTodo && this.previewReady();
        case ESecurityActionKind.MOVE_SECRET:
            return !this.footTodo;
        case ESecurityActionKind.REQUIRE_PERSON_TOKEN:
            return !!(this.params.providerNames || []).length;
        case ESecurityActionKind.SKIP:
            return !!(this.params.reason || '').trim();
        case ESecurityActionKind.REVOKE_GRANT:
            return !!(this.params.grantValues || []).length;
        default:
            return true;
        }
    }

    async submit() {
        if (!this.finding || !this.action || !this.apply || !this.canApply()) return;
        this.loading.apply = true;
        this.error = '';
        this.cd.detectChanges();
        const ok = await this.apply({
            findingKey: this.finding.key,
            kind: this.action.kind,
            params: this.requestParams(false),
        });
        this.loading.apply = false;
        if (ok) this.hide();
        this.cd.detectChanges();
    }

    /** The broad flag of a group, as what it grants. */
    flagLabel(flag: string | undefined): string {
        return (flag && SECURITY_GROUP_FLAGS[flag]) || flag || '';
    }

    /** A freeze needs a flag which can be written as explicit grants. */
    canFreeze(): boolean {
        return this.action?.params?.mode === 'freeze' || FREEZABLE_FLAGS.indexOf(this.params.flag) >= 0;
    }

    /** What a revoke takes away : "Collection APIs", "System APIs" ... */
    grantFieldLabel(): string {
        const field = this.params.grantField || '';
        return SECURITY_GRANT_FIELDS[field] || field || 'Grants';
    }

    /** The identities as strings for the dropdown. */
    identityLabel(choice: ISecurityIdentityChoice): string {
        return choice.label;
    }

    /** The APIs a narrowed group does not keep, in words : "Aggregate", "generated APIs". */
    get leftOut(): string {
        const without = this.params.without || [];
        if (without.length > 4 && without.every(id => id.startsWith('GEN_'))) return 'generated APIs';
        return [...new Set(without.map(id => getSecurityApiLabel(id)))].join(', ');
    }

    pickMode(mode: 'freeze' | 'off') {
        if (mode === 'freeze' && !this.canFreeze()) return;
        this.params.mode = mode;
        this.cd.detectChanges();
    }

    isGrantChecked(value: string): boolean {
        return (this.params.grantValues || []).indexOf(value) >= 0;
    }

    get checkedGrantCount(): number {
        return this.grantRows.filter(g => this.isGrantChecked(g.value)).length;
    }

    /** Every grant checked, or none when they all are. */
    toggleAllGrants() {
        this.params.grantValues = this.checkedGrantCount === this.grantRows.length ? [] : this.grantRows.map(g => g.value);
        this.cd.detectChanges();
    }

    toggleGrant(value: string) {
        const values = this.params.grantValues || [];
        const index = values.indexOf(value);
        if (index >= 0) values.splice(index, 1);
        else values.push(value);
        this.params.grantValues = [...values];
        this.cd.detectChanges();
    }

    identityOf(identity: ESecurityIdentity): string {
        return identity;
    }
}
