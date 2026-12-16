/**
 * Look of the System Logs modal, shared by its two components (the list and the modal around the log) : the colours
 * of a success and a failure in both themes, the segmented filter, the icon buttons and the status pill.
 */
export const SYSTEM_LOGS_TOKENS = `
    :host {
        --sl-good: var(--am-green-44);
        --sl-good-rgb: var(--am-green-44-rgb);
        --sl-bad: var(--am-red-61);
        --sl-bad-rgb: var(--am-red-61-rgb);
        --sl-info: var(--am-blue-66);
        --sl-info-rgb: var(--am-blue-66-rgb);
        --sl-hair: rgba(var(--am-blue-66-rgb), .12);
        --sl-line: rgba(var(--am-blue-66-rgb), .2);
        --sl-pane: var(--surface-1);
        --sl-glow: rgba(var(--am-blue-66-rgb), .12);
    }
    :host-context(html.LIGHT) {
        --sl-good: var(--am-green-27);
        --sl-good-rgb: var(--am-green-27-rgb);
        --sl-bad: var(--am-red-46);
        --sl-bad-rgb: var(--am-red-46-rgb);
        --sl-info: var(--am-blue-39);
        --sl-info-rgb: var(--am-blue-39-rgb);
        --sl-hair: rgba(var(--am-blue-35-rgb), .12);
        --sl-line: rgba(var(--am-blue-35-rgb), .2);
        --sl-glow: rgba(var(--am-blue-35-rgb), .1);
    }
    .sl-spacer { flex: 1 1 auto; }
    .sl-seg { display: inline-flex; align-items: center; gap: 2px; padding: 2px; border-radius: 9px; background: var(--surface-inset); border: 1px solid var(--sl-hair); flex: 0 0 auto; }
    .sl-seg button { display: inline-flex; align-items: center; gap: 6px; height: 26px; padding: 0 10px; border: 0; border-radius: 7px; background: transparent; color: var(--content-tertiary); font-size: 12px; font-weight: 600; line-height: 1; cursor: pointer; white-space: nowrap; transition: background-color .15s, color .15s, box-shadow .15s; }
    .sl-seg button i { font-size: 12px; }
    .sl-seg button:hover { color: var(--content-primary); }
    .sl-seg button.on { background: var(--surface-2); color: var(--content-primary); box-shadow: 0 1px 3px rgba(var(--am-slate-00-rgb), .22), inset 0 0 0 1px var(--sl-hair); }
    .sl-seg button.on i { color: var(--sl-info); }
    .sl-icon-btn { display: inline-flex; align-items: center; justify-content: center; width: 30px; height: 30px; padding: 0; border-radius: 8px; border: 1px solid var(--sl-hair); background: transparent; color: var(--content-secondary); cursor: pointer; transition: background-color .15s, border-color .15s, color .15s; }
    .sl-icon-btn:hover { background: var(--surface-hover); border-color: var(--sl-line); color: var(--content-primary); }
    .sl-icon-btn.on { color: var(--sl-info); border-color: rgba(var(--sl-info-rgb), .45); background: rgba(var(--sl-info-rgb), .1); }
    .sl-icon-btn.danger { color: var(--sl-bad); }
    .sl-icon-btn.danger:hover { border-color: rgba(var(--sl-bad-rgb), .5); background: rgba(var(--sl-bad-rgb), .1); }
    .sl-status { display: inline-flex; align-items: center; gap: 4px; flex: 0 0 auto; padding: 0 8px; border-radius: 999px; font-size: 10.5px; font-weight: 700; line-height: 18px; white-space: nowrap; color: var(--sl-bad); background: rgba(var(--sl-bad-rgb), .13); }
    .sl-status i { font-size: 9px; }
    .sl-status.ok { color: var(--sl-good); background: rgba(var(--sl-good-rgb), .13); }
`;
