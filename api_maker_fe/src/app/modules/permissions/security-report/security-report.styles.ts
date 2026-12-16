/**
 * Colours of the API Security Report, shared by its components : one variable per severity and per grade (dark theme
 * first, then the light one), and `.sev-*` / `.g-*` classes which point `--sev` / `--grade` (and their `-rgb`
 * channels) at them, so a pill, a stripe or a ring only ever reads `var(--sev)`.
 *
 * Text sizes are the ones of the other pages : `--sr-fs` is the body text of the panel ($font-size), `--sr-fs-sm` its
 * small text ($font-size-small), `--sr-fs-xs` the smallest (counts, tags).
 */
export const SECURITY_REPORT_TOKENS = `
    :host {
        --sr-fs: .875rem;
        --sr-fs-sm: .775rem;
        --sr-fs-xs: .7rem;
        --sev-critical: var(--am-red-61);
        --sev-critical-rgb: var(--am-red-61-rgb);
        --sev-high: var(--am-orange-62);
        --sev-high-rgb: var(--am-orange-62-rgb);
        --sev-medium: var(--am-amber-56);
        --sev-medium-rgb: var(--am-amber-56-rgb);
        --sev-low: var(--am-blue-66);
        --sev-low-rgb: var(--am-blue-66-rgb);
        --sev-info: var(--am-slate-59);
        --sev-info-rgb: var(--am-slate-59-rgb);
        --grade-a: var(--am-green-44);
        --grade-a-rgb: var(--am-green-44-rgb);
        --grade-b: var(--am-lime-62);
        --grade-b-rgb: var(--am-lime-62-rgb);
        --grade-c: var(--am-amber-56);
        --grade-c-rgb: var(--am-amber-56-rgb);
        --grade-d: var(--am-orange-62);
        --grade-d-rgb: var(--am-orange-62-rgb);
        --grade-f: var(--am-red-61);
        --grade-f-rgb: var(--am-red-61-rgb);
        --sr-ok: var(--am-green-44);
        --sr-ok-rgb: var(--am-green-44-rgb);
        --sr-card-border: rgba(var(--am-blue-66-rgb), .16);
        --sr-hairline: rgba(var(--am-blue-66-rgb), .1);
    }
    :host-context(html.LIGHT) {
        --sev-critical: var(--am-red-46);
        --sev-critical-rgb: var(--am-red-46-rgb);
        --sev-high: var(--am-orange-38);
        --sev-high-rgb: var(--am-orange-38-rgb);
        --sev-medium: var(--am-amber-35);
        --sev-medium-rgb: var(--am-amber-35-rgb);
        --sev-low: var(--am-blue-39);
        --sev-low-rgb: var(--am-blue-39-rgb);
        --sev-info: var(--am-slate-43);
        --sev-info-rgb: var(--am-slate-43-rgb);
        --grade-a: var(--am-green-27);
        --grade-a-rgb: var(--am-green-27-rgb);
        --grade-b: var(--am-green-38);
        --grade-b-rgb: var(--am-green-38-rgb);
        --grade-c: var(--am-amber-35);
        --grade-c-rgb: var(--am-amber-35-rgb);
        --grade-d: var(--am-orange-38);
        --grade-d-rgb: var(--am-orange-38-rgb);
        --grade-f: var(--am-red-46);
        --grade-f-rgb: var(--am-red-46-rgb);
        --sr-ok: var(--am-green-27);
        --sr-ok-rgb: var(--am-green-27-rgb);
        --sr-card-border: rgba(var(--am-blue-35-rgb), .16);
        --sr-hairline: rgba(var(--am-blue-35-rgb), .1);
    }
    .sev-CRITICAL { --sev: var(--sev-critical); --sev-rgb: var(--sev-critical-rgb); }
    .sev-HIGH { --sev: var(--sev-high); --sev-rgb: var(--sev-high-rgb); }
    .sev-MEDIUM { --sev: var(--sev-medium); --sev-rgb: var(--sev-medium-rgb); }
    .sev-LOW { --sev: var(--sev-low); --sev-rgb: var(--sev-low-rgb); }
    .sev-INFO { --sev: var(--sev-info); --sev-rgb: var(--sev-info-rgb); }
    .g-A { --grade: var(--grade-a); --grade-rgb: var(--grade-a-rgb); }
    .g-B { --grade: var(--grade-b); --grade-rgb: var(--grade-b-rgb); }
    .g-C { --grade: var(--grade-c); --grade-rgb: var(--grade-c-rgb); }
    .g-D { --grade: var(--grade-d); --grade-rgb: var(--grade-d-rgb); }
    .g-F { --grade: var(--grade-f); --grade-rgb: var(--grade-f-rgb); }
`;
