/**
 * Colours of the Test Cases page, shared by its components : one variable per state of a test (passed, failed,
 * running, queued) and per level of coverage, dark theme first, then the light one. A row, a pill or a bar only
 * ever reads `var(--tc-pass)` and friends.
 */
export const TEST_CASES_TOKENS = `
    :host {
        --tc-pass: var(--am-green-44);
        --tc-pass-rgb: var(--am-green-44-rgb);
        --tc-fail: var(--am-red-61);
        --tc-fail-rgb: var(--am-red-61-rgb);
        --tc-run: var(--am-blue-66);
        --tc-run-rgb: var(--am-blue-66-rgb);
        --tc-wait: var(--am-slate-59);
        --tc-wait-rgb: var(--am-slate-59-rgb);
        --tc-warn: var(--am-amber-56);
        --tc-warn-rgb: var(--am-amber-56-rgb);
        --tc-card-border: rgba(var(--am-blue-66-rgb), .16);
        --tc-hairline: rgba(var(--am-blue-66-rgb), .1);
    }
    :host-context(html.LIGHT) {
        --tc-pass: var(--am-green-27);
        --tc-pass-rgb: var(--am-green-27-rgb);
        --tc-fail: var(--am-red-46);
        --tc-fail-rgb: var(--am-red-46-rgb);
        --tc-run: var(--am-blue-39);
        --tc-run-rgb: var(--am-blue-39-rgb);
        --tc-wait: var(--am-slate-43);
        --tc-wait-rgb: var(--am-slate-43-rgb);
        --tc-warn: var(--am-amber-35);
        --tc-warn-rgb: var(--am-amber-35-rgb);
        --tc-card-border: rgba(var(--am-blue-35-rgb), .16);
        --tc-hairline: rgba(var(--am-blue-35-rgb), .1);
    }
    .st-passed { --st: var(--tc-pass); --st-rgb: var(--tc-pass-rgb); }
    .st-failed { --st: var(--tc-fail); --st-rgb: var(--tc-fail-rgb); }
    .st-running { --st: var(--tc-run); --st-rgb: var(--tc-run-rgb); }
    .st-queued, .st-none { --st: var(--tc-wait); --st-rgb: var(--tc-wait-rgb); }
    .st-cancelled { --st: var(--tc-warn); --st-rgb: var(--tc-warn-rgb); }

    .tc-card { background: var(--surface-1); border: 1px solid var(--tc-card-border); border-radius: 10px; display: flex; flex-direction: column; min-height: 0; box-shadow: 0 1px 3px rgba(var(--am-slate-00-rgb), .16); position: relative; }
    .tc-head { display: flex; align-items: center; gap: 8px; padding: 8px 10px 8px 14px; border-bottom: 1px solid var(--tc-hairline); background-image: var(--am-grad-brand-tint-16); min-height: 46px; }
    .tc-head-title { flex: 1; min-width: 0; display: flex; align-items: center; gap: 8px; font-weight: 700; font-size: 14px; color: var(--content-primary); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .tc-head-icon { width: 18px; height: 18px; }
    .tc-tools { display: flex; align-items: center; gap: 4px; }
    .tc-icon-btn { display: inline-flex; align-items: center; justify-content: center; gap: 5px; min-width: 28px; height: 28px; padding: 0 7px; border-radius: 7px; border: 1px solid transparent; background: transparent; color: var(--content-secondary); cursor: pointer; font-size: 12px; white-space: nowrap; }
    .tc-icon-btn:hover:not(:disabled) { background: var(--surface-hover); color: var(--content-primary); border-color: var(--tc-hairline); }
    .tc-icon-btn:disabled { opacity: .4; cursor: default; }
    .tc-icon-btn.danger:hover:not(:disabled) { color: var(--tc-fail); }
    .tc-primary-btn { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 12px; border-radius: 7px; border: 0; background-image: var(--am-grad-brand); color: var(--content-on-brand); font-weight: 600; font-size: 12.5px; cursor: pointer; box-shadow: 0 2px 8px rgba(var(--am-blue-35-rgb), .3); white-space: nowrap; }
    .tc-primary-btn:hover:not(:disabled) { background-image: var(--am-grad-brand-3-hover); }
    .tc-primary-btn:disabled { opacity: .6; cursor: default; }
    .tc-primary-btn.stop { background-image: none; background: var(--tc-fail); box-shadow: 0 2px 8px rgba(var(--tc-fail-rgb), .3); }
    .tc-pill { display: inline-flex; align-items: center; gap: 5px; font-size: 11px; font-weight: 700; padding: 1px 8px; border-radius: 999px; color: var(--st); background: rgba(var(--st-rgb), .13); white-space: nowrap; }
    .tc-pill .dot { width: 7px; height: 7px; border-radius: 50%; background: var(--st); }
    .tc-muted { color: var(--content-tertiary); }
    .tc-docs-logo { height: 17px; }
    ::ng-deep .tc-tooltip-wide { max-width: 440px !important; }
`;
