/**
 * `npm run security` of the local client (see "startSecurityMode" in local-client.ts) : the arguments, what is printed of
 * a scan, and the exit code. Everything here is pure, the local client does the socket work around it.
 */
import { formatDuration, makeColors } from './test-run';

/** The severities from the worst to the mildest. */
export const SEVERITIES = ['CRITICAL', 'HIGH', 'MEDIUM', 'LOW', 'INFO'];

export interface ISecurityCliArgs {
    /** Send the changes of this folder to the server first, so the scan is of the code of the folder. */
    sync: boolean;
    /** The folder wins where it differs from the server, also in its first sync (a CI job). */
    push: boolean;
    /** The exit code is 1 when a finding of this severity, or a worse one, is open. "NONE" : never. */
    failOn: string;
    /** Write what the scan found to this file. */
    json?: string;
    help: boolean;
    errors: string[];
}

/** An open finding of a scan. */
export interface ISecurityFinding {
    key: string;
    severity: string;
    title: string;
    /** Its file, from the folder of the report. */
    file?: string;
    /** The key of the finding it goes with : fixing that one closes this one. */
    cause?: string;
}

/** What the server says of a scan. */
export interface ISecurityScanned {
    scanId?: string;
    outcome: 'CHANGED' | 'UNCHANGED' | 'FAILED' | 'BUSY' | string;
    message: string;
    at?: string;
    durationMs?: number;
    score?: number;
    grade?: string;
    open?: number;
    skipped?: number;
    fixed?: number;
    counts?: { [severity: string]: number };
    findings?: ISecurityFinding[];
}

/** `npm run security -- --fail-on medium`. */
export function parseSecurityArgs(argv: string[]): ISecurityCliArgs {
    const args: ISecurityCliArgs = {
        sync: true,
        push: false,
        failOn: 'HIGH',
        help: false,
        errors: [],
    };
    const list = [...(argv || [])];
    while (list.length) {
        const arg = list.shift();
        const eq = arg.indexOf('=');
        const name = arg.startsWith('--') && eq > 0 ? arg.slice(0, eq) : arg;
        const inline = arg.startsWith('--') && eq > 0 ? arg.slice(eq + 1) : undefined;
        const value = (): string | undefined => {
            const given = inline !== undefined ? inline : list.shift();
            if (given === undefined) args.errors.push(`${name} needs a value.`);
            return given;
        };
        switch (name) {
        case '--no-sync':
            args.sync = false;
            break;
        case '--push':
            args.push = true;
            args.sync = true;
            break;
        case '--fail-on': {
            const given = value();
            if (given === undefined) break;
            const severity = given.toUpperCase();
            if (severity === 'NONE' || SEVERITIES.includes(severity)) args.failOn = severity;
            else args.errors.push(`--fail-on is one of ${[...SEVERITIES, 'NONE'].join(', ').toLowerCase()}, not '${given}'.`);
            break;
        }
        case '--json': {
            const given = value();
            if (given !== undefined) args.json = given;
            break;
        }
        case '--help':
        case '-h':
            args.help = true;
            break;
        default:
            args.errors.push(`Unknown option '${arg}'.`);
        }
    }
    return args;
}

export function securityUsage(): string {
    return [
        'Usage : npm run security -- [options]',
        '',
        'Scans this account on the server and lists the open findings here. The changes of this folder are sent to the server',
        'first (unless "npm run start" runs here : it keeps the folder in sync).',
        '',
        '  --fail-on <severity>   exit code 1 when a finding this bad is open : critical, high (the default), medium, low, info, none',
        '  --json <file>          write what the scan found to <file>',
        '  --no-sync              scan what the server has, without sending the changes of this folder first',
        '  --push                 this folder wins where it differs from the server, also in its first sync (a CI job)',
        '  --help                 this text',
        '',
        'Exit code : 0 nothing this bad is open, 1 something is, 2 the scan did not complete.',
        'Each finding has a file with its proof and its fixes in src/api_security_report/findings/.',
    ].join('\n');
}

/** The exit code of a scan : 2 when it did not run, 1 when a finding of `failOn` or worse is open. */
export function exitCodeOfScan(scanned: ISecurityScanned, failOn: string): number {
    if (!scanned || scanned.outcome === 'FAILED' || scanned.outcome === 'BUSY' || !Array.isArray(scanned.findings)) return 2;
    if (failOn === 'NONE') return 0;
    const limit = SEVERITIES.indexOf(failOn);
    // A severity nobody knows is taken for a bad one.
    const counts = scanned.counts || {};
    const isOpen = Object.keys(counts).some(severity => counts[severity] > 0 && SEVERITIES.indexOf(severity) <= limit);
    return isOpen || scanned.findings.some(finding => SEVERITIES.indexOf(finding.severity) <= limit) ? 1 : 0;
}

/** One line of a scan which ran on its own : "scanned, 9 open (score 93, A)". */
export function scanLine(scanned: ISecurityScanned): string {
    if (scanned.outcome === 'FAILED') return `the scan failed : ${scanned.message}`;
    const score = scanned.score === undefined ? '' : ` (score ${scanned.score}${scanned.grade ? `, ${scanned.grade}` : ''})`;
    return `scanned, ${scanned.open ?? 0} open${score}${scanned.outcome === 'UNCHANGED' ? ', nothing new' : ''}`;
}

/** What is printed of a scan somebody asked for : the findings, the worst first, the ones which go with another below it. */
export function scanLines(scanned: ISecurityScanned, colorsEnabled: boolean, reportFolder: string): string[] {
    const c = makeColors(colorsEnabled);
    const tone = (severity: string) => severity === 'CRITICAL' || severity === 'HIGH' ? c.red : (severity === 'MEDIUM' ? c.yellow : c.dim);
    const lines: string[] = [];
    if (scanned.outcome === 'FAILED' || scanned.outcome === 'BUSY') return [c.red(`✖ ${scanned.message}`)];
    const findings = scanned.findings || [];
    const keys = new Set(findings.map(finding => finding.key));
    const below: Map<string, ISecurityFinding[]> = new Map();
    for (const finding of findings) {
        if (!finding.cause || !keys.has(finding.cause)) continue;
        if (!below.has(finding.cause)) below.set(finding.cause, []);
        below.get(finding.cause).push(finding);
    }
    for (const finding of findings) {
        if (finding.cause && keys.has(finding.cause)) continue;
        const others = below.get(finding.key) || [];
        lines.push(`${tone(finding.severity)(finding.severity.padEnd(8))} ${finding.title}${others.length ? c.dim(`  (closes ${others.length} more)`) : ''}`);
        if (finding.file) lines.push(`         ${c.dim(`${reportFolder}/${finding.file}`)}`);
    }
    if (!findings.length) lines.push(c.green('✔ No open finding.'));
    lines.push('');
    const counts = SEVERITIES.filter(severity => scanned.counts?.[severity] > 0).map(severity => `${scanned.counts[severity]} ${severity.toLowerCase()}`).join(', ');
    const took = scanned.durationMs === undefined || scanned.durationMs === null ? '' : c.dim(` · scanned in ${formatDuration(scanned.durationMs)}`);
    lines.push(`${c.bold(`Score ${scanned.score ?? 0} / 100${scanned.grade ? `, grade ${scanned.grade}` : ''}`)} : ${scanned.open ?? findings.length} open${counts ? ` (${counts})` : ''}, ${scanned.skipped ?? 0} skipped${took}`);
    return lines;
}
