import { Injectable } from '@angular/core';
import {
    ESecurityApiFamily,
    ESecurityFindingStatus,
    ESecuritySeverity,
    SECURITY_API_FAMILIES,
    SECURITY_SEVERITY_ORDER,
    SECURITY_SEVERITY_WEIGHT,
    getSecurityCodeLanguage,
} from '../../../../enums/shared/security/ESecurityReport';
import { ISecurityFinding, ISecurityHistoryPoint, ISecurityHookReview, ISecurityReport } from '../../../../interfaces/shared/models/ISecurityReport';
import { themeToken } from '../../../../shared/theme-tokens';
import {
    SECURITY_CATEGORIES,
    SECURITY_CODE_KINDS,
    SECURITY_HOOK_VERDICTS,
    SECURITY_IDENTITY_LABELS,
    SECURITY_MERGE_STYLES,
    SECURITY_SEVERITIES,
    parseSecurityApiList,
    summarizeSecurityApis,
} from '../security-report-labels';

type TSecurityPrintOptions = { generatedFor: string; includeSkipped: boolean; includeCode: boolean };

/** What the summary page lists at most, so it always fits one A4 page : "Fix first" rows, scan warnings, instances. */
const PRIORITY_LIMIT = 5;
const SUMMARY_WARNING_LIMIT = 2;
const INSTANCE_LIMIT = 4;
/** Blocks of code up to this many lines are kept on one page, longer ones may continue on the next. */
const KEEP_TOGETHER_LINES = 14;

/**
 * The printed report : a self contained, light, A4 friendly HTML document written into a hidden iframe and handed
 * to the print dialog of the browser, where "Save as PDF" makes the file. Nothing is fetched again : what is on the
 * page is what gets printed.
 *
 * Page 1 is the summary (score, severities, categories, what to fix first, scope, history) and ends with a page
 * break, the findings follow from page 2. Colours print whatever the "Background graphics" switch of the dialog
 * says (print-color-adjust), and nothing but short blocks refuses to break, so no page is left half empty.
 */
@Injectable({ providedIn: 'root' })
export class SecurityPrintS {
    print(report: ISecurityReport, options: TSecurityPrintOptions) {
        const html = this.buildHtml(report, options);
        const frame = document.createElement('iframe');
        frame.setAttribute('aria-hidden', 'true');
        frame.style.cssText = 'position:fixed; right:0; bottom:0; width:0; height:0; border:0; opacity:0;';
        document.body.appendChild(frame);
        const doc = frame.contentDocument;
        doc.open();
        doc.write(html);
        doc.close();

        const win = frame.contentWindow;
        const appTitle = document.title;
        let removed = false;
        const remove = () => {
            if (removed) return;
            removed = true;
            frame.remove();
        };
        win.addEventListener('afterprint', () => setTimeout(remove, 100));
        const stamp = (report.generatedAt ? new Date(report.generatedAt) : new Date()).toISOString().slice(0, 10);
        document.title = `api-security-report-${stamp}`;
        setTimeout(() => {
            try {
                win.focus();
                win.print();
            } finally {
                document.title = appTitle;
            }
            setTimeout(remove, 60 * 1000);
        }, 150);
    }

    buildHtml(report: ISecurityReport, options: TSecurityPrintOptions): string {
        const open = (report.findings || []).filter(f => f.status === ESecurityFindingStatus.OPEN);
        const skipped = (report.findings || []).filter(f => f.status === ESecurityFindingStatus.SKIPPED);
        const fixed = (report.findings || []).filter(f => f.status === ESecurityFindingStatus.FIXED);
        const warnings = report.scope?.warnings || [];

        const sections = SECURITY_CATEGORIES.map(category => {
            const list = this.sorted(open.filter(f => f.category === category.key));
            if (!list.length) return '';
            return `<section class="cat-sec">
    <h2><span>${this.esc(category.title)}</span> <span class="question">${this.esc(category.question)}</span> <span class="count">${list.length}</span></h2>
    ${list.map(f => this.finding(f, options.includeCode)).join('')}
</section>`;
        }).join('');

        const skippedPart = options.includeSkipped && skipped.length
            ? `<h2>Skipped findings <span class="count">${skipped.length}</span></h2>
    <p class="muted">Marked as acceptable by the user, left out of the score.</p>
    ${this.sorted(skipped).map(f => `<div class="skip"><span class="sev sev-${f.severity.toLowerCase()}">${f.severity}</span> <b>${this.esc(f.title)}</b><div class="muted">Reason : ${this.esc(f.statusNote || '')}${f.statusBy ? ` (${this.esc(f.statusBy)}, ${this.esc(this.date(f.statusAt))})` : ''}</div></div>`).join('')}`
            : '';
        const fixedPart = fixed.length
            ? `<h2>Fixed since the previous scan <span class="count">${fixed.length}</span></h2>
    <ul class="fixed">${fixed.map(f => `<li><b>${this.esc(f.title)}</b>${f.statusNote ? ` <span class="muted">${this.esc(f.statusNote)}</span>` : ''}</li>`).join('')}</ul>`
            : '';
        const notesPart = warnings.length > SUMMARY_WARNING_LIMIT
            ? `<h2>Scan notes <span class="count">${warnings.length}</span></h2>
    <p class="muted">What the scan could not look at.</p>
    <ul class="warns">${warnings.map(w => `<li>${this.esc(w)}</li>`).join('')}</ul>`
            : '';

        const seesAll = report.scope?.seesAllRows || [];
        const seesPart = seesAll.length
            ? `<h2>Who sees all rows <span class="count">${seesAll.length}</span></h2>
    <p class="muted">These tables limit each person to their own rows. These callers get every row.</p>
    <ul class="fixed">${seesAll.map(o => `<li><b>${this.esc(o.table)}</b> ${this.esc(o.who)} <span class="muted">${this.esc(o.by)}</span></li>`).join('')}</ul>`
            : '';

        // Nothing to list after the summary : the report is that one page, no second page saying "no open finding".
        const onePage = !open.length && !skippedPart && !fixedPart && !notesPart && !seesPart;
        const main = onePage
            ? ''
            : `<main>
    ${open.length ? sections : '<p class="clean">No open finding. Nice work : rescan after every change to keep it that way.</p>'}
    ${skippedPart}
    ${fixedPart}
    ${seesPart}
    ${notesPart}
</main>`;

        return `<!doctype html><html><head><meta charset="utf-8"><title>APIs Security Report</title><style>${this.css(options.generatedFor)}</style></head><body>
${this.summaryPage(report, options, open, onePage)}
${main}
<footer>APIs Security Report &amp; Actions &middot; ${this.esc(this.date(new Date()))}</footer>
</body></html>`;
    }

    // ------------------------------------------------------------------------------------------------ summary page

    private summaryPage(report: ISecurityReport, options: TSecurityPrintOptions, open: ISecurityFinding[], onePage: boolean): string {
        const s = report.summary;
        const grade = (s?.grade || 'F').toLowerCase();
        const score = s?.score ?? 0;
        const scanned = [
            this.date(report.generatedAt),
            report.durationMs ? `${(report.durationMs / 1000).toFixed(1)} s` : '',
        ].filter(Boolean).join(' &middot; ');

        return `<section class="sum${onePage ? ' sum-only' : ''}">
    <header class="sum-head">
        <div class="brand">Security</div>
        <h1>APIs Security Report <span>&amp; Actions</span></h1>
        <div class="meta">
            <div><div class="meta-k">Account</div><div class="meta-v">${this.esc(options.generatedFor) || '-'}</div></div>
            <div><div class="meta-k">Scanned</div><div class="meta-v">${scanned || '-'}${report.generatedBy ? `<div class="muted">by ${this.esc(report.generatedBy)}</div>` : ''}</div></div>
            <div><div class="meta-k">Printed</div><div class="meta-v">${this.esc(this.date(new Date()))}</div></div>
        </div>
    </header>

    <div class="hero g-${grade}">
        <div class="ring">
            ${this.ringSvg(score)}
            <div class="ring-txt"><div class="ring-n">${score}</div><div class="ring-of">of 100</div></div>
            <div class="ring-grade">${this.esc(s?.grade || '-')}</div>
        </div>
        <div class="hero-body">
            <div class="verdict-row">
                <div>
                    <div class="verdict">${this.esc(s?.gradeLabel || '')}</div>
                    <div class="verdict-sub">${this.esc(this.verdictLine(report))}</div>
                </div>
                <div class="states">
                    <div><span>Skipped by the user</span><b>${s?.skipped ?? 0}</b></div>
                    <div><span>Fixed since the previous scan</span><b>${s?.fixed ?? 0}</b></div>
                </div>
            </div>
            ${this.distributionBar(report)}
            <div class="tiles">${SECURITY_SEVERITY_ORDER.map(sev => this.severityTile(report, sev)).join('')}</div>
        </div>
    </div>

    <div class="cols">
        <section class="panel">
            <h3><span>Where the findings are</span><span class="panel-note">by category</span></h3>
            ${this.categoryRows(open)}
        </section>
        <section class="panel">
            <h3><span>Fix first</span><span class="panel-note">worst open findings</span></h3>
            ${this.priorityList(open)}
        </section>
    </div>

    <div class="cols">
        <section class="panel">
            <h3><span>What was scanned</span>${report.scope?.liveCatalog ? '<span class="panel-note">with the live databases</span>' : ''}</h3>
            ${this.scopePanel(report)}
        </section>
        <section class="panel">
            ${this.historyPanel(report.history || [])}
        </section>
    </div>

    <p class="how"><b>Score</b> 100 minus every open finding (${SECURITY_SEVERITY_ORDER.filter(sev => SECURITY_SEVERITY_WEIGHT[sev]).map(sev => `${SECURITY_SEVERITIES[sev].label.toLowerCase()} ${SECURITY_SEVERITY_WEIGHT[sev]}`).join(', ')}), skipped and fixed ones take nothing &middot; <b>Grades</b> A 90+, B 75+, C 60+, D 40+, F below</p>
</section>`;
    }

    /** "25 open findings · 9 critical", like the page. */
    private verdictLine(report: ISecurityReport): string {
        const s = report.summary;
        if (!s) return '';
        if (!s.open) return 'No open finding';
        const worst = SECURITY_SEVERITY_ORDER.find(sev => (s.counts?.[sev] || 0) > 0);
        const worstPart = worst && worst !== ESecuritySeverity.INFO ? ` · ${s.counts[worst]} ${SECURITY_SEVERITIES[worst].label.toLowerCase()}` : '';
        return `${s.open} open finding${s.open === 1 ? '' : 's'}${worstPart}`;
    }

    private ringSvg(score: number): string {
        const r = 52;
        const circumference = 2 * Math.PI * r;
        const filled = Math.max(0, Math.min(100, score)) / 100 * circumference;
        const value = filled > 0
            ? `<circle class="ring-value" cx="60" cy="60" r="${r}" stroke-dasharray="${filled.toFixed(2)} ${(circumference - filled).toFixed(2)}" transform="rotate(-90 60 60)"/>`
            : '';
        return `<svg viewBox="0 0 120 120" aria-hidden="true"><circle class="ring-track" cx="60" cy="60" r="${r}"/>${value}</svg>`;
    }

    /** One bar split by severity, as wide as the open findings are many. */
    private distributionBar(report: ISecurityReport): string {
        const counts = report.summary?.counts;
        const segments = SECURITY_SEVERITY_ORDER
            .filter(sev => (counts?.[sev] || 0) > 0)
            .map(sev => `<i class="sev-${sev.toLowerCase()}" style="flex-grow:${counts[sev]}"></i>`)
            .join('');
        return `<div class="dist${segments ? '' : ' dist-clean'}">${segments || '<i></i>'}</div>`;
    }

    private severityTile(report: ISecurityReport, sev: ESecuritySeverity): string {
        const count = report.summary?.counts?.[sev] || 0;
        const points = count * (SECURITY_SEVERITY_WEIGHT[sev] || 0);
        return `<div class="tile sev-${sev.toLowerCase()}${count ? '' : ' zero'}">
    <div class="tile-n">${count}</div>
    <div class="tile-k">${this.esc(SECURITY_SEVERITIES[sev]?.label || sev)}</div>
    <div class="tile-pts">${points ? `&minus;${points} points` : 'no points'}</div>
</div>`;
    }

    /** The categories with their question, a bar split by severity scaled to the busiest one, and the count. */
    private categoryRows(open: ISecurityFinding[]): string {
        const rows = SECURITY_CATEGORIES.map(category => {
            const list = open.filter(f => f.category === category.key);
            const bySeverity = SECURITY_SEVERITY_ORDER.map(sev => ({
                sev,
                n: list.filter(f => f.severity === sev).length,
            })).filter(o => o.n);
            return {
                category,
                count: list.length,
                bySeverity,
            };
        });
        const max = Math.max(1, ...rows.map(o => o.count));
        return `<div class="cats">${rows.map(({ category, count, bySeverity }) => `<div class="cat${count ? '' : ' cat-clear'}">
    <div class="cat-name"><b>${this.esc(category.title)}</b><span>${this.esc(category.question)}</span></div>
    <div class="cat-track">${count
        ? `<div class="cat-fill" style="width:${(count / max * 100).toFixed(1)}%">${bySeverity.map(o => `<i class="sev-${o.sev.toLowerCase()}" style="flex-grow:${o.n}"></i>`).join('')}</div>`
        : '<span class="cat-ok">Nothing open</span>'}</div>
    <div class="cat-n">${count || '&#10003;'}</div>
</div>`).join('')}</div>`;
    }

    private priorityList(open: ISecurityFinding[]): string {
        // One which goes with another open one is closed by its fix : it is no fix of its own.
        const openKeys = new Set(open.map(f => f.key));
        const actionable = this.sorted(open.filter(f => f.severity !== ESecuritySeverity.INFO && !(f.cause && f.cause.key !== f.key && openKeys.has(f.cause.key))));
        if (!actionable.length) {
            return `<div class="all-clear"><b>&#10003; Nothing to fix first.</b><span>${open.length ? 'Only informational findings are open.' : 'No open finding : rescan after every change to keep it that way.'}</span></div>`;
        }
        const top = actionable.slice(0, PRIORITY_LIMIT);
        const rest = open.length - top.length;
        return `<ol class="prio">${top.map((f, i) => {
            const target = this.targetLine(f);
            return `<li><span class="prio-n">${i + 1}</span><div class="prio-body"><div class="prio-title"><span class="sev sev-${f.severity.toLowerCase()}">${f.severity}</span> ${this.esc(f.title)}</div>${target || f.closes ? `<div class="prio-target">${this.esc([target, f.closes ? `closes ${f.closes} more` : ''].filter(Boolean).join(' · '))}</div>` : ''}</div></li>`;
        }).join('')}</ol>${rest > 0 ? `<div class="prio-more">and ${rest} more open finding${rest === 1 ? '' : 's'} in the pages that follow</div>` : ''}`;
    }

    private scopePanel(report: ISecurityReport): string {
        const sc = report.scope;
        if (!sc) return '<p class="muted">The scope of the scan was not recorded.</p>';
        const stat = (n: number, label: string, sub = '') => `<div class="stat"><b>${n ?? 0}</b><span>${label}</span>${sub ? `<em>${sub}</em>` : ''}</div>`;
        const instances = sc.instances || [];
        const warnings = sc.warnings || [];
        const shownWarnings = warnings.slice(0, SUMMARY_WARNING_LIMIT);
        return `<div class="stats">
    ${stat(instances.length, 'Instances')}
    ${stat(sc.databases, 'Databases')}
    ${stat(sc.collections, 'Collections', sc.liveCatalog && sc.collectionsFromLiveCatalog ? `${sc.collectionsFromLiveCatalog} from live DBs` : '')}
    ${stat(sc.hooksAnalyzed, 'Pre-hooks read')}
    ${stat(sc.groups, 'Groups')}
    ${stat(sc.apiUsers, 'API users')}
    ${stat(sc.authProviders, 'Auth providers')}
    ${stat(sc.customApis, 'Custom APIs')}
</div>
${instances.length
        ? `<div class="insts">${instances.slice(0, instances.length > INSTANCE_LIMIT ? INSTANCE_LIMIT - 1 : INSTANCE_LIMIT).map(i => {
            const down = sc.liveCatalog && !i.reachable;
            return `<div class="inst${down ? ' down' : ''}"><b>${this.esc(i.name)}</b> <i>${down ? 'not reachable' : this.esc(i.type)}</i></div>`;
        }).join('')}${instances.length > INSTANCE_LIMIT ? `<div class="inst more">and ${instances.length - INSTANCE_LIMIT + 1} more</div>` : ''}</div>`
        : ''}
${shownWarnings.length ? `<ul class="warns">${shownWarnings.map(w => `<li>${this.esc(w)}</li>`).join('')}${warnings.length > shownWarnings.length ? `<li class="more">${warnings.length - shownWarnings.length} more in the scan notes at the end</li>` : ''}</ul>` : ''}`;
    }

    /** The score of the last scans as bars coloured by grade, the current one solid. */
    private historyPanel(history: ISecurityHistoryPoint[]): string {
        const points = history.slice(-12);
        if (points.length < 2) {
            return `<h3><span>Score history</span></h3><p class="muted">The history starts with this scan : every next scan adds a bar here.</p>`;
        }
        const first = points[0];
        const last = points[points.length - 1];
        const delta = last.score - first.score;
        const deltaText = `${delta > 0 ? '+' : delta < 0 ? '&minus;' : '&plusmn;'}${Math.abs(delta)} since ${this.esc(this.shortDate(first.at))}`;

        const W = 360;
        const H = 128;
        const top = 16;
        const bottom = 18;
        const left = 22;
        const plotH = H - top - bottom;
        const slot = (W - left) / points.length;
        const barW = Math.min(24, slot * 0.58);
        const y = (score: number) => top + plotH - Math.max(0, Math.min(100, score)) / 100 * plotH;
        const dateEvery = points.length > 8 ? 2 : 1;

        const grid = [0, 50, 100].map(v => `<line class="h-grid" x1="${left}" x2="${W}" y1="${y(v)}" y2="${y(v)}"/><text class="h-axis" x="${left - 4}" y="${y(v) + 3}" text-anchor="end">${v}</text>`).join('');
        const bars = points.map((p, i) => {
            const x = left + i * slot + (slot - barW) / 2;
            const barTop = Math.min(y(p.score), top + plotH - 1.5);
            const isLast = i === points.length - 1;
            const showDate = isLast || (points.length - 1 - i) % dateEvery === 0;
            return `<g class="g-${(p.grade || 'F').toLowerCase()}${isLast ? ' h-last' : ''}">
    <rect class="h-bar" x="${x.toFixed(1)}" y="${barTop.toFixed(1)}" width="${barW.toFixed(1)}" height="${(top + plotH - barTop).toFixed(1)}" rx="2"/>
    <text class="h-score" x="${(x + barW / 2).toFixed(1)}" y="${(barTop - 4).toFixed(1)}" text-anchor="middle">${p.score}</text>
    ${showDate ? `<text class="h-date" x="${(x + barW / 2).toFixed(1)}" y="${H - 4}" text-anchor="middle">${this.esc(this.shortDate(p.at))}</text>` : ''}
</g>`;
        }).join('');
        return `<h3><span>Score history</span><span class="panel-note ${delta > 0 ? 'up' : delta < 0 ? 'down' : ''}">${deltaText}</span></h3>
<svg class="history" viewBox="0 0 ${W} ${H}" aria-hidden="true">${grid}${bars}</svg>`;
    }

    // ------------------------------------------------------------------------------------------------ findings

    private finding(f: ISecurityFinding, includeCode: boolean): string {
        const targetParts = this.targetParts(f).map(o => `${o.label} <code>${this.esc(o.value)}</code>`);
        // API lists read as names ("Read : Get all, Get by id · Delete : Remove by id"), the ids stay in report.md.
        const evidence = (f.evidence || [])
            .filter(e => !(e.label === 'Pre-hooks reviewed' && f.hooksReviewed?.length))
            .map(e => {
                const refs = parseSecurityApiList(e.value);
                return {
                    label: e.label,
                    value: refs ? summarizeSecurityApis(refs.map(o => o.raw)) : e.value,
                    isApis: !!refs,
                };
            });
        const t = f.target || {};
        const apiLine = t.apiIds?.length && !evidence.some(e => e.isApis) ? summarizeSecurityApis(t.apiIds) : '';
        const sev = f.severity.toLowerCase();
        return `<article class="finding sev-${sev}">
    <header class="f-head"><span class="sev sev-${sev}">${f.severity}</span><h3>${this.esc(f.title)}</h3></header>
    <div class="f-body">
        <div class="f-intro">
            ${targetParts.length ? `<div class="target">${targetParts.join(' &middot; ')}</div>` : ''}
            ${apiLine ? `<div class="target">APIs : ${this.esc(apiLine)}</div>` : ''}
            ${f.cause && f.cause.key !== f.key ? `<div class="target">Goes with : ${this.esc(f.cause.title)}. Fix that one first.</div>` : ''}
            ${f.closes ? `<div class="target">Fixing this closes ${f.closes} more.</div>` : ''}
            <p>${this.esc(f.description)}</p>
        </div>
        ${evidence.length ? `<table class="evidence">${evidence.map(e => `<tr><th>${this.esc(e.label)}</th><td>${this.esc(e.value)}</td></tr>`).join('')}</table>` : ''}
        ${f.hooksReviewed?.length ? this.hooksTable(f.hooksReviewed) : ''}
        ${f.attackExample ? `<div class="label">How it is exploited</div>${this.pre(f.attackExample)}` : ''}
        <div class="label">What to do</div><p>${this.esc(f.remediation)}</p>
        ${includeCode && f.suggestedCode ? `<div class="label">Suggested code</div>${this.pre(f.suggestedCode.replace(/\n+$/, ''), 'code')}` : ''}
        ${f.docsUrl ? `<div class="docs">Docs : ${this.esc(f.docsUrl)}</div>` : ''}
        <div class="key">${this.esc(f.key)}</div>
    </div>
</article>`;
    }

    /** A short block stays on one page, a long one may continue on the next rather than leave a gap. */
    private pre(text: string, extraClass = ''): string {
        const keep = text.split('\n').length <= KEEP_TOGETHER_LINES;
        const classes = [extraClass, keep ? 'keep' : ''].filter(Boolean).join(' ');
        return `<pre${classes ? ` class="${classes}"` : ''}>${this.esc(text)}</pre>`;
    }

    /** What a finding is about, most specific last : "instance mongodb · database shop · collection orders". */
    private targetParts(f: ISecurityFinding): { label: string; value: string; isPath?: boolean }[] {
        const t = f.target || {};
        return [
            {
                label: 'instance',
                value: t.instanceName,
                isPath: true,
            },
            {
                label: 'database',
                value: t.databaseName,
                isPath: true,
            },
            {
                label: 'collection',
                value: t.collectionName,
                isPath: true,
            },
            {
                label: 'also in',
                value: (t.alsoIn || []).join(', ') || undefined,
            },
            {
                label: 'group',
                value: t.groupName,
            },
            {
                label: 'API user',
                value: t.apiUserName,
            },
            {
                label: 'auth provider',
                value: t.providerName,
            },
            {
                label: 'custom API',
                value: t.codeKind ? undefined : t.customApiName,
            },
            {
                label: 'system API',
                value: t.systemApiName || t.systemApiId,
            },
            {
                label: 'hook',
                value: t.hookName,
            },
            // A leak of the code : the piece of code, its line and its language.
            {
                label: (SECURITY_CODE_KINDS[t.codeKind] || 'code').toLowerCase(),
                value: t.codeKind ? `${t.codeName}${t.line ? `, line ${t.line}` : ''} (${getSecurityCodeLanguage(t.codeLanguage).label})` : undefined,
            },
        ].filter(o => o.value);
    }

    /** The target in one short line for the summary : "mongodb / shop / orders", "group wide · API user app". */
    private targetLine(f: ISecurityFinding): string {
        const parts = this.targetParts(f);
        const path = parts.filter(o => o.isPath).map(o => o.value).join(' / ');
        return [path, ...parts.filter(o => !o.isPath).map(o => `${o.label} ${o.value}`)].filter(Boolean).join(' · ');
    }

    /** The pre-hooks of a row gate finding, one line each, with what they do in words. */
    private hooksTable(hooks: ISecurityHookReview[]): string {
        const mark = (ok: boolean) => (ok ? '&#10003;' : '&ndash;');
        // A hook which picks some APIs of a family by their id : the ones it picks, in place of a mark.
        const family = (h: ISecurityHookReview, ok: boolean, of: ESecurityApiFamily) => {
            const picked = (h.pickedApis || []).filter(api => SECURITY_API_FAMILIES[of].indexOf(api) >= 0);
            const whole = !h.pickedApis?.length || picked.length === SECURITY_API_FAMILIES[of].length;
            return whole || !ok ? mark(ok) : `<span class="muted">only ${this.esc(picked.join(', '))}</span>`;
        };
        const rows = hooks.map(h => {
            const identities = (h.identities || []).map(i => SECURITY_IDENTITY_LABELS[i] || i).join(', ');
            return `<tr><td>${this.esc(h.name)}<div class="muted">${this.esc(h.level.toLowerCase())} level, ${h.isActive ? 'active' : 'inactive'}, runs for ${this.esc(h.groupNames?.length ? h.groupNames.join(', ') : 'every group')}</div></td>`
                + `<td>${this.esc((SECURITY_HOOK_VERDICTS[h.verdict] || SECURITY_HOOK_VERDICTS.NOT_A_ROW_SCOPE).label)}${identities ? `<div class="muted">reads the ${this.esc(identities)}</div>` : ''}</td>`
                + `<td class="mark">${family(h, h.scopesQueryFind, ESecurityApiFamily.QUERY_FIND)}</td><td class="mark">${family(h, h.scopesBodyFind, ESecurityApiFamily.BODY_FIND)}</td><td class="mark">${family(h, h.stampsBody, ESecurityApiFamily.STAMP_OWNER)}</td><td class="mark">${mark(h.deniesUnscopable)}</td>`
                + `<td>${this.esc(h.mergeStyle === 'NONE' ? '-' : SECURITY_MERGE_STYLES[h.mergeStyle] || h.mergeStyle)}</td></tr>`;
        }).join('');
        return `<table class="hooks"><thead><tr><th>Pre-hook</th><th>Verdict</th><th>Filters get all, by id</th><th>Filters query APIs</th><th>Stamps writes</th><th>Refuses aggregate</th><th>Merges the owner filter</th></tr></thead><tbody>${rows}</tbody></table>`;
    }

    // ------------------------------------------------------------------------------------------------ helpers

    /** Worst severity first, then the ones whose fix closes the most, then in the order of the categories, then by title. */
    private sorted(list: ISecurityFinding[]): ISecurityFinding[] {
        const rank = (f: ISecurityFinding) => SECURITY_SEVERITY_ORDER.indexOf(f.severity);
        const categoryRank = (f: ISecurityFinding) => SECURITY_CATEGORIES.findIndex(o => o.key === f.category);
        return [...list].sort((a, b) => rank(a) - rank(b) || (b.closes || 0) - (a.closes || 0) || categoryRank(a) - categoryRank(b) || a.title.localeCompare(b.title));
    }

    private css(generatedFor: string): string {
        const footerLeft = this.cssString(`APIs Security Report${generatedFor ? ` · ${generatedFor}` : ''}`);
        return `
@page {
    size: A4;
    margin: 14mm 13mm 16mm 13mm;
    @bottom-left { content: ${footerLeft}; font: 7pt -apple-system, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; color: ${themeToken('--am-slate-59')}; }
    @bottom-right { content: "Page " counter(page) " of " counter(pages); font: 7pt -apple-system, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; color: ${themeToken('--am-slate-59')}; }
}
@page :first {
    @bottom-left { content: none; }
    @bottom-right { content: none; }
}
* { box-sizing: border-box; }
html { -webkit-print-color-adjust: exact; print-color-adjust: exact; }
body { font-family: -apple-system, "Segoe UI", Roboto, Helvetica, Arial, sans-serif; color: ${themeToken('--am-slate-17')}; font-size: 9.5pt; line-height: 1.45; margin: 0; }
code, pre { font-family: "SFMono-Regular", Menlo, Consolas, monospace; }
code { background: ${themeToken('--am-slate-95c')}; border-radius: 3px; padding: 0 3px; font-size: 8.5pt; }
pre { background: ${themeToken('--am-slate-97e')}; border: 0.3mm solid ${themeToken('--am-slate-87b')}; border-radius: 1.2mm; padding: 2.5mm 3mm; font-size: 8pt; white-space: pre-wrap; word-break: break-word; margin: 1.5mm 0 2.5mm; orphans: 4; widows: 4; -webkit-box-decoration-break: clone; box-decoration-break: clone; }
pre.code { font-size: 7.4pt; }
pre.keep { break-inside: avoid; }
table { border-collapse: collapse; width: 100%; }
.muted { color: ${themeToken('--am-slate-51')}; font-size: 8.5pt; }

.sev-critical { --c: ${themeToken('--am-red-46')}; --tint: ${themeToken('--am-red-95')}; }
.sev-high { --c: ${themeToken('--am-orange-44')}; --tint: ${themeToken('--am-amber-95')}; }
.sev-medium { --c: ${themeToken('--am-amber-41')}; --tint: ${themeToken('--am-amber-94')}; }
.sev-low { --c: ${themeToken('--am-blue-35')}; --tint: ${themeToken('--am-slate-95d')}; }
.sev-info { --c: ${themeToken('--am-slate-51')}; --tint: ${themeToken('--am-slate-95e')}; }
.g-a { --grade: ${themeToken('--am-green-27')}; } .g-b { --grade: ${themeToken('--am-green-42')}; } .g-c { --grade: ${themeToken('--am-amber-41')}; } .g-d { --grade: ${themeToken('--am-orange-44')}; } .g-f { --grade: ${themeToken('--am-red-46')}; }
.sev { display: inline-block; font-size: 7pt; font-weight: 700; letter-spacing: 0.04em; border-radius: 2.5mm; padding: 0.3mm 2mm; color: ${themeToken('--am-slate-100')}; background: var(--c); vertical-align: 0.2mm; white-space: nowrap; }
.count { display: inline-block; font-size: 8pt; font-weight: 600; background: ${themeToken('--am-slate-95c')}; color: ${themeToken('--am-slate-34')}; border-radius: 3mm; padding: 0 2mm; vertical-align: middle; }

/* ---- summary page ---- */
/* at least the page body minus 5 mm (never one more page from rounding), the extra room goes between the blocks */
.sum { break-after: page; display: flex; flex-direction: column; justify-content: space-between; min-height: 262mm; }
/* the whole report : leaves room for the footer on the same page */
.sum.sum-only { break-after: auto; min-height: 250mm; }
.sum-head { border-bottom: 0.6mm solid ${themeToken('--am-blue-35')}; padding-bottom: 3mm; }
.brand { font-size: 8pt; letter-spacing: 0.2em; text-transform: uppercase; color: ${themeToken('--am-green-27')}; font-weight: 700; }
h1 { font-size: 20pt; line-height: 1.15; margin: 0.5mm 0 3mm; color: ${themeToken('--am-blue-35')}; }
h1 span { font-weight: 400; color: ${themeToken('--am-blue-51')}; }
.meta { display: grid; grid-template-columns: 1.3fr 1.3fr 1fr; }
.meta > div { min-width: 0; padding: 0 4mm; border-left: 0.3mm solid ${themeToken('--am-slate-87b')}; }
.meta > div:first-child { padding-left: 0; border-left: 0; }
.meta-k { font-size: 6.8pt; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: ${themeToken('--am-slate-51')}; }
.meta-v { font-size: 8.5pt; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; }
.meta-v .muted { font-size: 7.5pt; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

.hero { display: grid; grid-template-columns: 38mm 1fr; gap: 8mm; align-items: center; padding: 5mm 0 4.5mm; border-bottom: 0.3mm solid ${themeToken('--am-slate-87b')}; }
.ring { position: relative; width: 38mm; height: 38mm; }
.ring svg { width: 100%; height: 100%; display: block; }
.ring-track { fill: none; stroke: ${themeToken('--am-slate-93c')}; stroke-width: 11; }
.ring-value { fill: none; stroke: var(--grade); stroke-width: 11; stroke-linecap: round; }
.ring-txt { position: absolute; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; }
.ring-n { font-size: 26pt; font-weight: 800; line-height: 1; color: var(--grade); }
.ring-of { font-size: 8pt; color: ${themeToken('--am-slate-51')}; margin-top: 1mm; }
.ring-grade { position: absolute; right: -0.5mm; bottom: 0.5mm; width: 10mm; height: 10mm; border-radius: 50%; background: var(--grade); color: ${themeToken('--am-slate-100')}; border: 0.8mm solid ${themeToken('--am-slate-100')}; font-size: 13pt; font-weight: 800; display: flex; align-items: center; justify-content: center; }
.verdict-row { display: flex; justify-content: space-between; align-items: flex-end; gap: 5mm; }
.states { font-size: 7.5pt; color: ${themeToken('--am-slate-34')}; min-width: 46mm; }
.states div { display: flex; justify-content: space-between; gap: 3mm; padding: 0.4mm 0; border-bottom: 0.2mm solid ${themeToken('--am-slate-95')}; }
.states b { color: ${themeToken('--am-slate-17')}; font-size: 8.5pt; }
.verdict { font-size: 17pt; font-weight: 800; line-height: 1.1; color: var(--grade); }
.verdict-sub { font-size: 9.5pt; color: ${themeToken('--am-slate-34')}; margin-top: 0.8mm; }
.dist { display: flex; height: 3mm; border-radius: 1.5mm; overflow: hidden; margin: 3mm 0 3mm; background: ${themeToken('--am-slate-93c')}; gap: 0.5mm; }
.dist i { display: block; background: var(--c); min-width: 1.2mm; }
.dist-clean i { flex-grow: 1; background: ${themeToken('--am-green-27')}; }
.tiles { display: grid; grid-template-columns: repeat(5, 1fr); gap: 2.5mm; }
.tile { border: 0.3mm solid ${themeToken('--am-slate-91b')}; border-top: 1mm solid var(--c); border-radius: 1.5mm; padding: 1.3mm 2.2mm 1.5mm; }
.tile-n { font-size: 15pt; font-weight: 800; line-height: 1.1; color: var(--c); }
.tile-k { font-size: 7pt; font-weight: 700; letter-spacing: 0.08em; text-transform: uppercase; color: ${themeToken('--am-slate-17')}; }
.tile-pts { font-size: 7pt; color: ${themeToken('--am-slate-51')}; }
.tile.zero { border-top-color: ${themeToken('--am-slate-91b')}; }
.tile.zero .tile-n, .tile.zero .tile-k { color: ${themeToken('--am-slate-71')}; }

.cols { display: grid; grid-template-columns: 1fr 1fr; gap: 7mm; margin-top: 4.5mm; }
.panel { min-width: 0; }
.panel h3 { display: flex; justify-content: space-between; align-items: baseline; gap: 3mm; font-size: 7.5pt; font-weight: 700; letter-spacing: 0.12em; text-transform: uppercase; color: ${themeToken('--am-blue-35')}; margin: 0 0 1mm; padding-bottom: 1.3mm; border-bottom: 0.3mm solid ${themeToken('--am-slate-87b')}; }
.panel-note { font-size: 7pt; font-weight: 600; letter-spacing: 0.02em; text-transform: none; color: ${themeToken('--am-slate-51')}; }
.panel-note.up { color: ${themeToken('--am-green-27')}; }
.panel-note.down { color: ${themeToken('--am-red-46')}; }

.cat { display: grid; grid-template-columns: 1fr 24mm 7mm; gap: 3mm; align-items: center; padding: 0.9mm 0; border-bottom: 0.2mm solid ${themeToken('--am-slate-95')}; }
.cat-name { min-width: 0; }
.cat-name b, .cat-name span { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.cat-name b { font-size: 8.8pt; }
.cat-name span { font-size: 6.8pt; color: ${themeToken('--am-slate-51')}; line-height: 1.25; }
.cat-track { height: 2.2mm; border-radius: 1.1mm; background: ${themeToken('--am-slate-95')}; position: relative; }
.cat-fill { display: flex; height: 100%; border-radius: 1.1mm; overflow: hidden; gap: 0.4mm; }
.cat-fill i { display: block; background: var(--c); }
.cat-ok { position: absolute; left: 0; top: 50%; transform: translateY(-50%); font-size: 7pt; font-weight: 600; color: ${themeToken('--am-green-27')}; white-space: nowrap; }
.cat-clear .cat-track { background: transparent; }
.cat-n { text-align: right; font-size: 10pt; font-weight: 800; }
.cat-clear .cat-n { color: ${themeToken('--am-green-27')}; }
.cat-clear .cat-name b { color: ${themeToken('--am-slate-34')}; }

.prio { list-style: none; margin: 0; padding: 0; }
.prio li { display: grid; grid-template-columns: 5.5mm 1fr; gap: 2mm; padding: 1.1mm 0; border-bottom: 0.2mm solid ${themeToken('--am-slate-95')}; }
.prio-n { width: 5mm; height: 5mm; border-radius: 50%; border: 0.3mm solid ${themeToken('--am-slate-83b')}; color: ${themeToken('--am-slate-34')}; font-size: 7pt; font-weight: 700; display: flex; align-items: center; justify-content: center; margin-top: 0.3mm; }
.prio-title { font-size: 8.2pt; font-weight: 600; line-height: 1.3; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; }
.prio-target { font-size: 7.2pt; color: ${themeToken('--am-slate-51')}; margin-top: 0.3mm; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.prio-more { font-size: 7.5pt; color: ${themeToken('--am-slate-51')}; margin-top: 1.5mm; }
.all-clear { border: 0.3mm solid ${themeToken('--am-green-80')}; background: ${themeToken('--am-green-96')}; border-radius: 1.5mm; padding: 4mm; color: ${themeToken('--am-green-27')}; }
.all-clear b { display: block; font-size: 10pt; }
.all-clear span { font-size: 8pt; color: ${themeToken('--am-green-34')}; }

.stats { display: grid; grid-template-columns: repeat(4, 1fr); gap: 1.5mm; margin-top: 1mm; }
.stat { background: ${themeToken('--am-slate-97e')}; border-radius: 1.2mm; padding: 1.2mm 2mm; }
.stat b { display: block; font-size: 11pt; line-height: 1.15; }
.stat span { display: block; font-size: 6.8pt; color: ${themeToken('--am-slate-34')}; }
.stat em { display: block; font-style: normal; font-size: 6.2pt; color: ${themeToken('--am-slate-51')}; }
.insts { display: grid; grid-template-columns: 1fr 1fr; gap: 1mm 3mm; margin-top: 2mm; }
.inst { position: relative; font-size: 7.5pt; padding: 0.5mm 0 0.5mm 3mm; border-bottom: 0.2mm solid ${themeToken('--am-slate-95')}; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.inst::before { content: ""; position: absolute; left: 0; top: 50%; width: 1.5mm; height: 1.5mm; margin-top: -0.75mm; border-radius: 50%; background: ${themeToken('--am-blue-35')}; }
.inst b { font-weight: 600; }
.inst i { font-style: normal; color: ${themeToken('--am-slate-51')}; font-size: 6.8pt; }
.inst.down::before { background: ${themeToken('--am-orange-44')}; }
.inst.down i { color: ${themeToken('--am-amber-35')}; }
.inst.more { padding-left: 0; color: ${themeToken('--am-slate-51')}; }
.inst.more::before { display: none; }
.warns { list-style: none; margin: 2mm 0 0; padding: 1.8mm 2.5mm; background: ${themeToken('--am-amber-96')}; border: 0.3mm solid ${themeToken('--am-amber-81')}; border-radius: 1.2mm; color: ${themeToken('--am-amber-26')}; font-size: 7.5pt; }
.warns li + li { margin-top: 0.6mm; }
.warns li:not(.more)::before { content: "\\26A0\\FE0E  "; }
.sum .warns li:not(.more) { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; overflow: hidden; }
.warns li.more { font-weight: 600; }

.history { display: block; width: 100%; height: auto; }
.h-grid { stroke: ${themeToken('--am-slate-93c')}; stroke-width: 1; }
.h-axis { font-size: 8px; fill: ${themeToken('--am-slate-59')}; }
.h-bar { fill: var(--grade); opacity: 0.45; }
.h-last .h-bar { opacity: 1; }
.h-score { font-size: 9px; font-weight: 700; fill: ${themeToken('--am-slate-34')}; }
.h-last .h-score { fill: var(--grade); font-size: 10px; }
.h-date { font-size: 7.5px; fill: ${themeToken('--am-slate-51')}; }

.how { margin: 4.5mm 0 0; padding-top: 1.8mm; border-top: 0.3mm solid ${themeToken('--am-slate-87b')}; font-size: 7.3pt; color: ${themeToken('--am-slate-51')}; }
.how b { color: ${themeToken('--am-slate-34')}; }

/* ---- findings ---- */
h2 { font-size: 13pt; color: ${themeToken('--am-blue-35')}; border-bottom: 0.3mm solid ${themeToken('--am-slate-87b')}; padding-bottom: 1mm; margin: 7mm 0 3mm; break-after: avoid; }
main > :first-child h2, main > h2:first-child { margin-top: 0; }
h2 .question { font-size: 9pt; font-weight: 400; color: ${themeToken('--am-slate-51')}; }
.finding { border: 0.3mm solid ${themeToken('--am-slate-87b')}; border-radius: 1.8mm; margin: 0 0 4mm; -webkit-box-decoration-break: clone; box-decoration-break: clone; }
.f-head { display: flex; align-items: baseline; gap: 2mm; background: var(--tint); border-bottom: 0.3mm solid ${themeToken('--am-slate-91b')}; border-radius: 1.8mm 1.8mm 0 0; padding: 2.2mm 3.5mm; break-inside: avoid; break-after: avoid; }
.f-head h3 { font-size: 10.5pt; line-height: 1.3; margin: 0; }
.f-body { padding: 2.2mm 3.5mm 3mm; }
.f-intro { break-inside: avoid; }
.target { color: ${themeToken('--am-slate-34')}; font-size: 8.5pt; margin-bottom: 1mm; }
.finding p { margin: 1.5mm 0; }
.label { font-size: 7.5pt; font-weight: 700; text-transform: uppercase; letter-spacing: 0.08em; color: ${themeToken('--am-slate-51')}; margin-top: 2.5mm; break-after: avoid; }
.evidence tr { break-inside: avoid; }
.evidence th { text-align: left; color: ${themeToken('--am-slate-34')}; font-weight: 600; padding: 0.8mm 2mm 0.8mm 0; width: 40mm; vertical-align: top; font-size: 8.5pt; }
.evidence td { padding: 0.8mm 0; font-size: 8.5pt; word-break: break-word; }
.hooks { margin: 2mm 0; font-size: 7.5pt; }
.hooks tr { break-inside: avoid; }
.hooks th, .hooks td { border: 0.2mm solid ${themeToken('--am-slate-87b')}; padding: 0.8mm 1.2mm; text-align: left; }
.hooks th { background: ${themeToken('--am-slate-95c')}; }
.hooks td.mark { text-align: center; }
.hooks .muted { font-size: 7pt; }
.docs { font-size: 8pt; color: ${themeToken('--am-slate-34')}; margin-top: 2mm; }
.key { font-size: 7pt; color: ${themeToken('--am-slate-59')}; margin-top: 1.5mm; font-family: Menlo, monospace; }
.skip { border: 0.3mm dashed ${themeToken('--am-slate-87b')}; border-radius: 1.5mm; padding: 2mm 3mm; margin-bottom: 2mm; break-inside: avoid; }
.fixed { padding-left: 5mm; }
.fixed li { margin-bottom: 1mm; }
.fixed .muted { display: block; }
.clean { border: 0.3mm solid ${themeToken('--am-green-80')}; background: ${themeToken('--am-green-95')}; border-radius: 1.5mm; padding: 5mm; color: ${themeToken('--am-green-27')}; font-weight: 600; }
footer { margin-top: 8mm; border-top: 0.3mm solid ${themeToken('--am-slate-87b')}; padding-top: 2mm; color: ${themeToken('--am-slate-59')}; font-size: 7.5pt; }
`;
    }

    /** A CSS string literal for the page margin boxes. */
    private cssString(v: string): string {
        return `"${String(v).replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/</g, '\\3c ').replace(/[\r\n]+/g, ' ')}"`;
    }

    private date(d: Date | string | undefined): string {
        if (!d) return '';
        const date = new Date(d);
        if (isNaN(date.getTime())) return String(d);
        return date.toLocaleString(undefined, {
            year: 'numeric',
            month: 'short',
            day: 'numeric',
            hour: 'numeric',
            minute: '2-digit',
        });
    }

    private shortDate(d: Date | string | undefined): string {
        if (!d) return '';
        const date = new Date(d);
        if (isNaN(date.getTime())) return '';
        return date.toLocaleDateString(undefined, {
            day: 'numeric',
            month: 'short',
        });
    }

    private esc(v: any): string {
        return String(v ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
    }
}
