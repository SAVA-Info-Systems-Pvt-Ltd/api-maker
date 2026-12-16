/**
 * Look of the mock editor of a test case : one colour per meaning (dark theme first, then the light one), the value
 * types read from the text, the list of mocks, the three steps of the selected one and the method picker, whose panel
 * is appended to the body (hence ::ng-deep).
 */
export const TEST_CASE_MOCKS_STYLES = `
    :host {
        display: block;
        height: 100%;
        --mk-good: var(--am-green-44);
        --mk-good-rgb: var(--am-green-44-rgb);
        --mk-warn: var(--am-amber-56);
        --mk-warn-rgb: var(--am-amber-56-rgb);
        --mk-bad: var(--am-red-61);
        --mk-bad-rgb: var(--am-red-61-rgb);
        --mk-info: var(--am-blue-66);
        --mk-info-rgb: var(--am-blue-66-rgb);
        --mk-violet: var(--am-indigo-76);
        --mk-violet-rgb: var(--am-indigo-76-rgb);
        --mk-teal: var(--am-teal-56);
        --mk-teal-rgb: var(--am-teal-56-rgb);
        --mk-muted: var(--am-slate-59);
        --mk-muted-rgb: var(--am-slate-59-rgb);
        --mk-line: rgba(var(--am-blue-66-rgb), .18);
        --mk-hair: rgba(var(--am-blue-66-rgb), .1);
        --mk-glow: rgba(var(--am-blue-66-rgb), .14);
        --mk-mono: "JetBrains Mono", SFMono-Regular, Menlo, Monaco, Consolas, monospace;
    }
    :host-context(html.LIGHT) {
        --mk-good: var(--am-green-27);
        --mk-good-rgb: var(--am-green-27-rgb);
        --mk-warn: var(--am-amber-35);
        --mk-warn-rgb: var(--am-amber-35-rgb);
        --mk-bad: var(--am-red-46);
        --mk-bad-rgb: var(--am-red-46-rgb);
        --mk-info: var(--am-blue-39);
        --mk-info-rgb: var(--am-blue-39-rgb);
        --mk-violet: var(--am-violet-44);
        --mk-violet-rgb: var(--am-violet-44-rgb);
        --mk-teal: var(--am-teal-29);
        --mk-teal-rgb: var(--am-teal-29-rgb);
        --mk-muted: var(--am-slate-43);
        --mk-muted-rgb: var(--am-slate-43-rgb);
        --mk-line: rgba(var(--am-blue-35-rgb), .2);
        --mk-hair: rgba(var(--am-blue-35-rgb), .11);
        --mk-glow: rgba(var(--am-blue-35-rgb), .12);
    }
    .mk { display: flex; gap: 10px; height: 100%; min-height: 0; }
    /* the app sets its font on every input and button with !important : code needs the same weight to stay monospace. */
    code { background: none; padding: 0; font-family: var(--mk-mono); }

    /* buttons */
    .mk-btn { display: inline-flex; align-items: center; justify-content: center; gap: 6px; height: 28px; padding: 0 10px; border-radius: 7px; border: 1px solid var(--mk-line); background: transparent; color: var(--content-secondary); font-size: 12px; font-weight: 600; line-height: 1; cursor: pointer; white-space: nowrap; transition: background-color .15s, border-color .15s, color .15s; }
    .mk-btn:hover { background: var(--surface-hover); border-color: rgba(var(--mk-info-rgb), .45); color: var(--content-primary); }
    .mk-btn i { font-size: 11px; }
    .mk-btn--primary { border: 0; background-image: var(--am-grad-brand); color: var(--content-on-brand); box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .3); }
    .mk-btn--primary:hover { background-image: var(--am-grad-brand-3-hover); color: var(--content-on-brand); }
    .mk-btn--danger:hover { color: var(--mk-bad); border-color: rgba(var(--mk-bad-rgb), .5); background: rgba(var(--mk-bad-rgb), .08); }
    .mk-icon-btn { display: inline-flex; align-items: center; justify-content: center; width: 28px; height: 28px; flex: 0 0 auto; border-radius: 7px; border: 1px solid transparent; background: transparent; color: var(--content-tertiary); cursor: pointer; }
    .mk-icon-btn:hover { background: var(--surface-hover); border-color: var(--mk-line); color: var(--content-primary); }
    .mk-link { border: 0; background: transparent; padding: 0; color: var(--content-link); font-size: 11.5px; font-weight: 600; cursor: pointer; white-space: nowrap; }
    .mk-link:hover { text-decoration: underline; }
    .mk-link i { margin-right: 3px; }

    /* no mock yet */
    .mk-start { flex: 1; overflow: auto; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 10px; padding: 24px; text-align: center; font-size: 12.5px; line-height: 1.55; color: var(--content-tertiary); }
    .mk-start-icon { width: 60px; height: 60px; border-radius: 18px; display: flex; align-items: center; justify-content: center; font-size: 25px; color: var(--content-on-brand); background-image: var(--am-grad-brand); box-shadow: 0 6px 20px rgba(var(--am-blue-35-rgb), .3); }
    .mk-start-title { font-size: 16px; font-weight: 700; color: var(--content-primary); }
    .mk-start-text { max-width: 540px; }
    .mk-start-text code, .mk-start-note code, .mk-list-foot code { color: var(--content-link); }
    .mk-templates { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; width: 100%; max-width: 720px; margin: 4px 0; }
    .mk-template { display: flex; align-items: center; gap: 10px; min-width: 0; padding: 10px 12px; border-radius: 12px; border: 1px solid var(--mk-line); background: var(--surface-inset); color: var(--content-secondary); text-align: left; cursor: pointer; transition: border-color .15s, background-color .15s, transform .15s, box-shadow .15s; }
    .mk-template:hover { border-color: rgba(var(--mk-info-rgb), .55); background: var(--surface-hover); transform: translateY(-1px); box-shadow: 0 4px 14px rgba(var(--am-slate-00-rgb), .18); }
    .mk-template-icon { flex: 0 0 auto; width: 34px; height: 34px; border-radius: 10px; display: inline-flex; align-items: center; justify-content: center; font-size: 14px; color: var(--mk-info); background: rgba(var(--mk-info-rgb), .12); }
    .mk-template-text { display: flex; flex-direction: column; min-width: 0; line-height: 1.35; }
    .mk-template-text b { font-size: 12.5px; color: var(--content-primary); }
    .mk-template-text code { font-size: 11px; color: var(--content-tertiary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .mk-start-note { font-size: 11.5px; color: var(--content-muted); }
    .mk-start-note i { margin-right: 4px; }

    /* the list */
    .mk-list { flex: 0 0 300px; width: 300px; display: flex; flex-direction: column; min-height: 0; border: 1px solid var(--mk-line); border-radius: 10px; background: var(--surface-1); overflow: hidden; }
    .mk-list-head { display: flex; align-items: center; gap: 8px; min-height: 44px; padding: 7px 10px 7px 12px; border-bottom: 1px solid var(--mk-hair); background-image: var(--am-grad-brand-tint-16); }
    .mk-list-title { font-size: 13px; font-weight: 700; color: var(--content-primary); white-space: nowrap; }
    .mk-list-sub { flex: 1; min-width: 0; font-size: 11px; color: var(--content-tertiary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; cursor: help; }
    .mk-cards { flex: 1; min-height: 0; overflow: auto; padding: 6px; display: flex; flex-direction: column; gap: 3px; }
    .mk-card { display: flex; align-items: flex-start; gap: 9px; padding: 8px 6px 8px 9px; border-radius: 9px; border: 1px solid transparent; cursor: pointer; outline: none; transition: background-color .15s, border-color .15s; }
    .mk-card:hover { background: var(--surface-hover); }
    .mk-card.on { background: rgba(var(--mk-info-rgb), .1); border-color: rgba(var(--mk-info-rgb), .35); }
    .mk-card:focus-visible { box-shadow: 0 0 0 2px rgba(var(--mk-info-rgb), .45); }
    .mk-card-n { flex: 0 0 auto; width: 20px; height: 20px; margin-top: 1px; border-radius: 50%; display: inline-flex; align-items: center; justify-content: center; font-size: 10.5px; font-weight: 800; color: var(--mk-info); background: rgba(var(--mk-info-rgb), .14); font-variant-numeric: tabular-nums; }
    .mk-card.warn .mk-card-n { color: var(--mk-warn); background: rgba(var(--mk-warn-rgb), .16); }
    .mk-card.bad .mk-card-n { color: var(--mk-bad); background: rgba(var(--mk-bad-rgb), .16); }
    .mk-card-body { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 1px; }
    .mk-card-method { font-family: var(--mk-mono); font-size: 12px; font-weight: 700; color: var(--content-primary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .mk-card-method i { width: 14px; margin-right: 5px; font-size: 10px; text-align: center; color: var(--content-tertiary); }
    .mk-card-method.none { font-family: inherit; font-weight: 600; font-style: italic; color: var(--content-tertiary); }
    .mk-card-line { display: flex; align-items: baseline; gap: 4px; min-width: 0; font-size: 11px; color: var(--content-tertiary); white-space: nowrap; }
    .mk-card-value { flex: 1 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
    /* The count of calls is never cut : the value gives way */
    .mk-card-times { flex: 0 0 auto; }
    .mk-card-line em { flex: 0 0 60px; font-style: normal; font-size: 9.5px; font-weight: 800; letter-spacing: .06em; text-transform: uppercase; color: var(--content-muted); }
    .mk-card-side { flex: 0 0 auto; display: flex; flex-direction: column; align-items: center; gap: 3px; min-width: 20px; }
    .mk-flag { font-size: 12px; margin-top: 3px; }
    .mk-flag.bad { color: var(--mk-bad); }
    .mk-flag.warn { color: var(--mk-warn); }
    .mk-card-move { display: flex; flex-direction: column; gap: 1px; visibility: hidden; }
    .mk-card:hover .mk-card-move, .mk-card.on .mk-card-move { visibility: visible; }
    .mk-card-move button { width: 20px; height: 18px; border: 0; border-radius: 5px; background: transparent; color: var(--content-tertiary); font-size: 9.5px; cursor: pointer; display: inline-flex; align-items: center; justify-content: center; }
    .mk-card-move button:hover:not(:disabled) { background: var(--surface-2); color: var(--content-primary); }
    .mk-card-move button:disabled { opacity: .3; cursor: default; }
    .mk-list-foot { padding: 7px 12px; border-top: 1px solid var(--mk-hair); font-size: 11px; line-height: 1.45; color: var(--content-muted); }
    .mk-list-foot i { margin-right: 4px; }

    /* the selected mock */
    .mk-edit { flex: 1; min-width: 0; display: flex; flex-direction: column; min-height: 0; border: 1px solid var(--mk-line); border-radius: 10px; background: var(--surface-1); overflow: hidden; }
    .mk-edit-head { display: flex; align-items: center; gap: 8px; min-height: 44px; padding: 7px 10px 7px 14px; border-bottom: 1px solid var(--mk-hair); background-image: var(--am-grad-brand-tint-16); }
    .mk-edit-title { flex: 1; min-width: 0; font-size: 13px; font-weight: 700; color: var(--content-primary); white-space: nowrap; }
    .mk-edit-title small { font-size: 12px; font-weight: 500; color: var(--content-tertiary); }
    .mk-edit-body { flex: 1; min-height: 0; overflow: auto; padding: 14px 16px 4px 14px; }
    .mk-banner { display: flex; align-items: center; gap: 10px; margin-bottom: 14px; padding: 8px 8px 8px 12px; border-radius: 9px; font-size: 12px; line-height: 1.45; color: var(--mk-warn); background: rgba(var(--mk-warn-rgb), .1); border: 1px solid rgba(var(--mk-warn-rgb), .3); }
    .mk-banner span { flex: 1; min-width: 0; }
    .mk-banner .mk-btn { color: var(--mk-warn); border-color: rgba(var(--mk-warn-rgb), .45); }
    .mk-banner .mk-btn:hover { color: var(--content-primary); }
    .mk-step { position: relative; display: flex; gap: 12px; padding-bottom: 18px; }
    .mk-step::before { content: ''; position: absolute; left: 12px; top: 30px; bottom: 4px; width: 2px; border-radius: 2px; background: var(--mk-hair); }
    .mk-step:last-child::before { display: none; }
    .mk-step-n { position: relative; flex: 0 0 auto; width: 26px; height: 26px; border-radius: 50%; display: inline-flex; align-items: center; justify-content: center; font-size: 12px; font-weight: 800; color: var(--content-on-brand); background-image: var(--am-grad-brand); box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .3); }
    .mk-step-main { flex: 1; min-width: 0; }
    .mk-step-title { margin: 3px 0 8px; font-size: 12.5px; font-weight: 700; color: var(--content-primary); }
    .mk-step-title small { margin-left: 6px; font-size: 11.5px; font-weight: 500; color: var(--content-tertiary); }
    .mk-step-title--kinds { margin-top: 0; }
    .mk-kinds { display: inline-flex; padding: 2px; border-radius: 9px; border: 1px solid var(--mk-line); background: var(--surface-inset); }
    .mk-kind { display: inline-flex; align-items: center; gap: 6px; padding: 3px 10px; border: 0; border-radius: 7px; background: transparent; color: var(--content-tertiary); font-size: 12.5px; font-weight: 700; cursor: pointer; transition: background-color .15s, color .15s; }
    .mk-kind i { font-size: 10px; }
    .mk-kind:hover { color: var(--content-primary); }
    .mk-kind.on { background: var(--surface-card); color: var(--content-primary); box-shadow: 0 1px 2px rgba(var(--am-slate-00-rgb), .12); }
    .mk-kind.on .fa-bug { color: var(--mk-bad); }
    .mk-times { display: flex; align-items: center; gap: 8px; font-size: 12.5px; color: var(--content-secondary); }
    .mk-input.mk-input--times { width: 84px; flex: 0 0 auto; }
    .mk-chips { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-top: 8px; }
    .mk-chips-k { font-size: 11px; color: var(--content-muted); }
    .mk-chip { padding: 2px 10px; border-radius: 999px; border: 1px solid var(--mk-line); background: var(--surface-inset); color: var(--content-secondary); font-family: var(--mk-mono) !important; font-size: 11.5px; cursor: pointer; transition: border-color .15s, color .15s; }
    .mk-chip:hover { border-color: rgba(var(--mk-info-rgb), .55); color: var(--content-primary); }
    .mk-sig { margin-top: 6px; font-size: 11.5px; color: var(--content-tertiary); }
    .mk-sig code { font-size: 11.5px; color: var(--content-link); }
    .mk-any { display: flex; align-items: center; gap: 8px; padding: 8px 12px; margin-bottom: 8px; border-radius: 9px; border: 1px dashed var(--mk-line); font-size: 12px; color: var(--content-tertiary); }
    .mk-any i { font-size: 10px; color: var(--mk-good); }
    .mk-any code { color: var(--content-link); }
    .mk-arg { display: flex; align-items: flex-start; gap: 8px; margin-bottom: 10px; }
    .mk-arg-label { flex: 0 0 118px; display: flex; flex-direction: column; padding-top: 4px; font-size: 11px; line-height: 1.35; color: var(--content-tertiary); }
    .mk-arg-label b { font-family: var(--mk-mono); font-size: 12px; color: var(--content-primary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .mk-arg-field { flex: 1; min-width: 0; }
    .mk-arg .mk-icon-btn { margin-top: 2px; }
    .mk-arg .mk-icon-btn:hover { color: var(--mk-bad); background: rgba(var(--mk-bad-rgb), .1); border-color: rgba(var(--mk-bad-rgb), .3); }
    .mk-add-arg { display: inline-flex; align-items: center; gap: 6px; padding: 5px 10px; border-radius: 8px; border: 1px dashed var(--mk-line); background: transparent; color: var(--content-link); font-size: 12px; cursor: pointer; transition: background-color .15s, border-color .15s; }
    .mk-add-arg:hover { border-style: solid; border-color: rgba(var(--mk-info-rgb), .45); background: rgba(var(--mk-info-rgb), .06); }
    .mk-add-arg i { font-size: 10px; }
    .mk-input { display: block; width: 100%; padding: 6px 10px; border-radius: 8px; border: 1px solid var(--mk-line); background: var(--surface-inset); color: var(--content-primary); font-family: var(--mk-mono) !important; font-size: 12px; line-height: 1.5; outline: none; resize: none; white-space: pre; overflow: auto; transition: border-color .15s, box-shadow .15s; }
    .mk-input::placeholder { color: var(--content-muted); opacity: 1; }
    .mk-input:focus { border-color: var(--border-brand); box-shadow: 0 0 0 3px var(--mk-glow); }
    .mk-input.bad, .mk-input.bad:focus { border-color: rgba(var(--mk-bad-rgb), .65); }
    .mk-input--answer { min-height: 96px; resize: vertical; }
    .mk-note { display: flex; align-items: flex-start; gap: 8px; margin-top: 5px; font-size: 11.5px; line-height: 1.45; color: var(--content-tertiary); }
    .mk-note-text { flex: 1; min-width: 0; }
    .mk-note-text.bad { color: var(--mk-bad); }
    .mk-note-text.warn { color: var(--mk-warn); }
    .mk-note-tools { flex: 0 0 auto; display: flex; gap: 12px; }
    .mk-type { flex: 0 0 auto; display: inline-flex; align-items: center; height: 18px; padding: 0 7px; border-radius: 999px; font-size: 10.5px; font-weight: 700; white-space: nowrap; color: var(--tone); background: rgba(var(--tone-rgb), .13); border: 1px solid rgba(var(--tone-rgb), .3); }
    .t-object, .t-array { --tone: var(--mk-info); --tone-rgb: var(--mk-info-rgb); }
    .t-text { --tone: var(--mk-good); --tone-rgb: var(--mk-good-rgb); }
    .t-number { --tone: var(--mk-teal); --tone-rgb: var(--mk-teal-rgb); }
    .t-boolean { --tone: var(--mk-violet); --tone-rgb: var(--mk-violet-rgb); }
    .t-null, .t-empty { --tone: var(--mk-muted); --tone-rgb: var(--mk-muted-rgb); }
    .t-invalid { --tone: var(--mk-bad); --tone-rgb: var(--mk-bad-rgb); }
    .mk-code { display: flex; align-items: center; gap: 10px; min-height: 40px; padding: 5px 8px 5px 14px; border-top: 1px solid var(--mk-hair); background: var(--surface-inset); }
    .mk-code-k { font-size: 10px; font-weight: 800; letter-spacing: .08em; text-transform: uppercase; color: var(--content-muted); white-space: nowrap; }
    .mk-code-text { flex: 1; min-width: 0; font-size: 11.5px; color: var(--content-secondary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

    /* the method picker */
    :host ::ng-deep .mk-method .p-dropdown-label { font-family: var(--mk-mono); font-size: 12.5px; }
    :host ::ng-deep .mk-method .p-dropdown-label.p-placeholder { font-family: inherit; }
    ::ng-deep .mk-method-panel .p-dropdown-item-group { padding: 8px 12px 4px !important; font-size: 10.5px; font-weight: 800; letter-spacing: .06em; text-transform: uppercase; }
    ::ng-deep .mk-method-panel .p-dropdown-item-group i { width: 16px; margin-right: 6px; text-align: center; }
    ::ng-deep .mk-method-panel .mk-opt { display: flex; align-items: baseline; gap: 8px; min-width: 0; }
    ::ng-deep .mk-method-panel .mk-opt-name { font-family: "JetBrains Mono", SFMono-Regular, Menlo, Monaco, Consolas, monospace; font-size: 12.5px; }
    ::ng-deep .mk-method-panel .mk-opt-args { font-size: 11px; opacity: .6; white-space: nowrap; }
    ::ng-deep .mk-tooltip { max-width: 380px !important; }
`;
