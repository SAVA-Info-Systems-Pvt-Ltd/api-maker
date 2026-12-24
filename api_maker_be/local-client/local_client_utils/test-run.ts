/**
 * `npm run test` of the local client (see "startTestMode" in local-client.ts) : the arguments, the report printed
 * while the server runs the test cases, and the coverage files written for the IDE. Everything here is pure, the
 * local client does the socket and the file system work around it. Bundled into the local client like sync-merge.ts,
 * so nothing is imported at runtime : the shapes of the server are typed here again (they are never renamed there).
 */
import type { ICoverageFile, ICoverageReport, ITestRunProgress, ITestRunResult, ITestRunTestCaseResult } from '../shared/ITestRun';

/** Values of ETestRunEventType and ETestRunStatus of the server, copied : the local client can not import them. */
export const TEST_RUN_EVENT = {
    PLAN: 'PLAN',
    TEST_CASE_STARTED: 'TEST_CASE_STARTED',
    TEST_CASE_FINISHED: 'TEST_CASE_FINISHED',
    FINISHED: 'FINISHED',
};

export const TEST_RUN_STATUS = {
    RUNNING: 'RUNNING',
    PASSED: 'PASSED',
    FAILED: 'FAILED',
    CANCELLED: 'CANCELLED',
    ERROR: 'ERROR',
};

export interface ITestRunCliArgs {
    /** Only the test cases whose name, custom API or utility class contains this (case insensitive). */
    filter?: string;
    coverage: boolean;
    bail: boolean;
    /** Send the changes of this folder to the server first (a full sync), so the run is the code of the folder. */
    sync: boolean;
    /** The folder wins where it differs from the server, also in its first sync (a CI job : the code of the commit runs). */
    push: boolean;
    /** Write the whole result of the run to this file. */
    json?: string;
    timeoutMS?: number;
    /** Where the coverage files go, "coverage" by default. */
    coverageDir: string;
    /** Print the messages, the stacks and the logs of failed tests whole. */
    verbose: boolean;
    help: boolean;
    /** What could not be understood. */
    errors: string[];
}

/** `npm run test -- --filter orders --no-coverage`. Words which are not options are the filter. */
export function parseTestArgs(argv: string[]): ITestRunCliArgs {
    const args: ITestRunCliArgs = {
        coverage: true,
        bail: false,
        sync: true,
        push: false,
        coverageDir: 'coverage',
        verbose: false,
        help: false,
        errors: [],
    };
    const words: string[] = [];
    const list = [...(argv || [])];
    const valueOf = (name: string, inline: string | undefined): string | undefined => {
        if (inline !== undefined) return inline;
        const next = list.shift();
        if (next === undefined) args.errors.push(`${name} needs a value.`);
        return next;
    };
    while (list.length) {
        const arg = list.shift();
        if (arg === undefined) break;
        const eq = arg.indexOf('=');
        const name = arg.startsWith('--') && eq > 0 ? arg.slice(0, eq) : arg;
        const inline = arg.startsWith('--') && eq > 0 ? arg.slice(eq + 1) : undefined;
        switch (name) {
        case '--filter':
        case '-f': {
            const value = valueOf(name, inline);
            if (value !== undefined) words.push(value);
            break;
        }
        case '--no-coverage':
            args.coverage = false;
            break;
        case '--coverage':
            args.coverage = inline === undefined ? true : inline !== 'false';
            break;
        case '--bail':
        case '-b':
            args.bail = true;
            break;
        case '--verbose':
            args.verbose = true;
            break;
        case '--no-sync':
            args.sync = false;
            break;
        case '--push':
            args.push = true;
            args.sync = true;
            break;
        case '--sync':
            args.sync = inline === undefined ? true : inline !== 'false';
            break;
        case '--json': {
            const value = valueOf(name, inline);
            if (value !== undefined) args.json = value;
            break;
        }
        case '--timeout': {
            const value = valueOf(name, inline);
            const millis = Number(value);
            if (value !== undefined && (!(millis > 0) || !Number.isFinite(millis))) args.errors.push(`--timeout needs a number of milliseconds, got '${value}'.`);
            else if (value !== undefined) args.timeoutMS = Math.round(millis);
            break;
        }
        case '--coverage-dir': {
            const value = valueOf(name, inline);
            if (value !== undefined) args.coverageDir = value;
            break;
        }
        case '--help':
        case '-h':
            args.help = true;
            break;
        default:
            if (arg.startsWith('-')) args.errors.push(`Unknown option '${arg}'.`);
            else words.push(arg);
        }
    }
    if (words.length) args.filter = words.join(' ').trim();
    return args;
}

export function usage(): string {
    return [
        'Usage : npm run test -- [filter] [options]',
        '',
        'Runs the test cases of this account on the server and prints the result here.',
        'The changes of this folder are sent to the server first (unless "npm run start" runs here : it keeps the folder',
        'in sync), then the test cases run on the server, with their mocks, in the sandbox of the account.',
        '',
        '  filter, --filter <text>   only the test cases whose name, custom API or utility class contains <text>',
        '  --no-sync                 run what the server has, without sending the changes of this folder first',
        '  --push                    this folder wins where it differs from the server, also in its first sync (a CI job)',
        '  --no-coverage             do not collect the code coverage',
        '  --bail                    stop after the first test case file which fails',
        '  --verbose                 print the messages and the logs of failed tests whole (else their first lines)',
        '  --timeout <ms>            how long one test case file may run (default 60000)',
        '  --json <file>             write the whole result of the run to <file>',
        '  --coverage-dir <folder>   where the coverage files go (default "coverage")',
        '  --help                    this text',
        '',
        'Settings : local-client.config.js, or the variables AM_WEB_SOCKET_URL, AM_SYNC_TOKEN and AM_ADMIN_USER_PATH (a CI job).',
        'Exit code : 0 everything passed, 1 a test failed, 2 the run did not complete.',
        '',
        'Coverage : coverage/lcov.info is written for the IDE.',
        '  VS Code   : install "Coverage Gutters", then "Coverage Gutters: Watch" (or Display Coverage).',
        '  WebStorm  : Run > Show Coverage Data..., "+" and pick coverage/lcov.info.',
    ].join('\n');
}

export function formatDuration(millis: number): string {
    const ms = Math.max(0, Math.round(Number(millis) || 0));
    if (ms < 1000) return `${ms} ms`;
    if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 2 : 1)} s`;
    const minutes = Math.floor(ms / 60_000);
    const seconds = Math.round((ms % 60_000) / 1000);
    return `${minutes} min ${seconds} s`;
}

/** How a path of the report (posix, relative to the git repository of the account) becomes the path written for the IDE. */
export type TResolveCoveragePath = (repoPath: string) => string;

/**
 * The lcov text of a coverage report : one record per file, with the executions of every executable line (DA), the
 * number of executable lines (LF) and of the lines which ran (LH). The paths are the ones of the git repository of
 * the account, or what `resolvePath` makes of them : the local client writes them absolute, from its folder, since
 * that is what the IDEs read without a doubt (istanbul writes the same), while a relative path depends on where the
 * IDE resolves it from.
 */
export function lcovReport(coverage: ICoverageReport | undefined | null, resolvePath?: TResolveCoveragePath): string {
    const out: string[] = [];
    for (const file of coverage?.files || []) {
        out.push('TN:');
        out.push(`SF:${resolvePath ? resolvePath(file.path) : file.path}`);
        const lines = Object.keys(file.lines || {}).map(line => Number(line)).filter(line => line > 0).sort((a, b) => a - b);
        let hit = 0;
        for (const line of lines) {
            const count = Math.max(0, Math.round(Number(file.lines[line]) || 0));
            if (count > 0) hit++;
            out.push(`DA:${line},${count}`);
        }
        out.push(`LF:${lines.length}`);
        out.push(`LH:${hit}`);
        out.push('end_of_record');
    }
    return out.length ? out.join('\n') + '\n' : '';
}

/** `coverage/coverage-summary.json`, in the shape istanbul uses for the same file (the same paths as the lcov), so the tools which read that one read this one. */
export function coverageSummaryJson(coverage: ICoverageReport | undefined | null, resolvePath?: TResolveCoveragePath): any {
    const summary: any = {};
    const entry = (totals: { lines: number; covered: number; percent: number }) => ({
        lines: {
            total: totals.lines,
            covered: totals.covered,
            skipped: 0,
            pct: totals.percent,
        },
    });
    summary.total = entry(coverage?.totals || {
        lines: 0,
        covered: 0,
        percent: 100,
    });
    for (const file of coverage?.files || []) summary[resolvePath ? resolvePath(file.path) : file.path] = entry(file.totals);
    return summary;
}

/** The lines of the coverage table printed at the end of a run. */
export function coverageTableLines(coverage: ICoverageReport | undefined | null, colors: IColors): string[] {
    if (!coverage) return [];
    const lines: string[] = [];
    const files = [...(coverage.files || [])].sort((a, b) => a.path.localeCompare(b.path));
    const width = Math.min(70, Math.max(20, ...files.map(file => file.path.length)));
    const pct = (value: number) => `${value.toFixed(1).padStart(5)} %`;
    const tone = (value: number) => value >= 80 ? colors.green : (value >= 50 ? colors.yellow : colors.red);
    lines.push(`${colors.bold('Coverage')} : ${tone(coverage.totals.percent)(pct(coverage.totals.percent))} of the lines ran (${coverage.totals.covered}/${coverage.totals.lines}) in ${files.length} file${files.length === 1 ? '' : 's'}`);
    for (const file of files) {
        const name = file.path.length > width ? '…' + file.path.slice(file.path.length - width + 1) : file.path;
        lines.push(`  ${name.padEnd(width)}  ${tone(file.totals.percent)(pct(file.totals.percent))}  ${String(file.totals.covered).padStart(4)}/${String(file.totals.lines).padEnd(4)}${uncoveredLines(file, colors)}`);
    }
    for (const warning of coverage.warnings || []) lines.push(`  ${colors.yellow('!')} ${warning}`);
    return lines;
}

/** The lines which did not run, as ranges : " 12-14, 20". Empty when everything ran or nothing is known. */
function uncoveredLines(file: ICoverageFile, colors: IColors): string {
    const missed = Object.keys(file.lines || {}).map(line => Number(line)).filter(line => !(file.lines[line] > 0)).sort((a, b) => a - b);
    if (!missed.length) return '';
    const ranges: string[] = [];
    let start = missed[0];
    let previous = missed[0];
    for (let index = 1; index <= missed.length; index++) {
        const line = missed[index];
        if (line === previous + 1) {
            previous = line;
            continue;
        }
        ranges.push(start === previous ? `${start}` : `${start}-${previous}`);
        start = line;
        previous = line;
    }
    let text = ranges.join(', ');
    if (text.length > 40) text = text.slice(0, 37) + '...';
    return `  ${colors.dim('missed ' + text)}`;
}

/** The most lines of a message which are printed without `--verbose`. */
const MESSAGE_LINES = 10;

/** The lines of a message : up to ten of them, everything with `--verbose`. Blank lines at its ends are left out. */
export function messageLines(message: any, verbose: boolean): string[] {
    const lines = String(message ?? '').replace(/\r\n?/g, '\n').replace(/^\s*\n/, '').trimEnd().split('\n');
    if (verbose || lines.length <= MESSAGE_LINES) return lines;
    return [...lines.slice(0, MESSAGE_LINES), `… ${lines.length - MESSAGE_LINES} more line${lines.length - MESSAGE_LINES === 1 ? '' : 's'} (--verbose prints them)`];
}

export interface IColors {
    green(text: string): string;
    red(text: string): string;
    yellow(text: string): string;
    cyan(text: string): string;
    dim(text: string): string;
    bold(text: string): string;
}

export function makeColors(enabled: boolean): IColors {
    const wrap = (open: string, close: string) => (text: string) => enabled ? `\x1b[${open}m${text}\x1b[${close}m` : text;
    return {
        green: wrap('32', '39'),
        red: wrap('31', '39'),
        yellow: wrap('33', '39'),
        cyan: wrap('36', '39'),
        dim: wrap('2', '22'),
        bold: wrap('1', '22'),
    };
}

/**
 * Prints a run as the server reports it, the way mocha does : one line per test case file with its small tests
 * under it, the failures with their message, their expected and actual values and the line of the test, then the
 * totals and the coverage.
 */
export class TestRunReporter {
    private colors: IColors;
    private plan: Map<string, number> = new Map();
    private failures: ITestRunTestCaseResult[] = [];
    private startedAt = Date.now();

    constructor(private out: (line: string) => void, colorsEnabled: boolean, private verbose = false) {
        this.colors = makeColors(colorsEnabled);
    }

    /** A message of an error, line by line : a database and generated code often say the important part later on. */
    private printMessage(message: any, indent: string) {
        const lines = messageLines(message, this.verbose);
        for (const line of lines) this.out(`${indent}${this.colors.red(line)}`);
    }

    onProgress(progress: ITestRunProgress) {
        const c = this.colors;
        if (progress.eventType === TEST_RUN_EVENT.PLAN) {
            this.startedAt = progress.at || Date.now();
            const files = progress.plan || [];
            for (const item of files) this.plan.set(item._id, item.smallTests.length);
            const tests = progress.totalSmallTests || 0;
            const where = progress.serverName ? ` on ${progress.serverName}` : '';
            this.out('');
            this.out(`${c.bold(`Running ${files.length} test case file${files.length === 1 ? '' : 's'}, ${tests} test${tests === 1 ? '' : 's'}`)}${c.dim(where)}`);
            this.out('');
            if (!files.length) this.out(c.yellow('  No test case matches. Write one in the Test Cases page of the admin panel, or in "src/Test cases" of this folder.'));
        } else if (progress.eventType === TEST_RUN_EVENT.TEST_CASE_FINISHED && progress.result) {
            this.printTestCase(progress.result);
        }
    }

    private printTestCase(result: ITestRunTestCaseResult) {
        const c = this.colors;
        const passed = result.smallTestCases.filter(test => test.testCasePass).length;
        const total = result.smallTestCases.length;
        const mark = result.testCasePass ? c.green('✔') : c.red('✖');
        const target = result.target ? c.dim(` (${result.testCaseType === 'UTILITY_CLASS' ? 'utility class' : 'custom API'} ${result.target})`) : '';
        const counts = result.testCasePass ? c.dim(`${total} test${total === 1 ? '' : 's'}, ${formatDuration(result.durationMS)}`) : c.red(`${total - passed} of ${total} failed`) + c.dim(`, ${formatDuration(result.durationMS)}`);
        this.out(`${mark} ${c.bold(result.name)}${target}  ${counts}`);
        if (result.message && !result.smallTestCases.length) {
            this.printMessage(result.message, '      ');
            this.printStack(result.stack);
        }
        for (const test of result.smallTestCases) {
            if (test.testCasePass) this.out(`    ${c.green('✔')} ${c.dim(test.name)}${test.durationMS > 250 ? c.yellow(` (${formatDuration(test.durationMS)})`) : ''}`);
            else {
                this.out(`    ${c.red('✖')} ${test.name}`);
                if (test.message) this.printMessage(test.message, '        ');
                if (test.expected !== undefined || test.actual !== undefined) {
                    this.out(`        ${c.green('expected')} : ${this.oneLine(test.expected)}`);
                    this.out(`        ${c.red('actual  ')} : ${this.oneLine(test.actual)}`);
                }
                this.printStack(test.stack);
            }
        }
        const logs = result.logs || [];
        for (const log of this.verbose ? logs : logs.slice(0, 20)) this.out(`      ${c.dim('log')} ${this.verbose ? String(log) : this.oneLine(log)}`);
        if (!this.verbose && logs.length > 20) this.out(`      ${c.dim(`… and ${logs.length - 20} more logs (--verbose prints them)`)}`);
        if (!result.testCasePass) this.failures.push(result);
    }

    /** The frames of the code of the account : a test file (MainSandbox.ts), a utility class or a custom API, never the ones of the server. */
    private printStack(stack: any) {
        const lines: string[] = Array.isArray(stack) ? stack : (typeof stack === 'string' ? stack.split('\n') : []);
        const internal = /[\\/](src|node_modules|bundle_am|bundle_store)[\\/]|node:internal|EvalUtils|SandboxUtils|OverrideRequire/;
        const all = lines.map(line => String(line).trim()).filter(line => line.startsWith('at '));
        const at = this.verbose ? all : all.filter(line => !internal.test(line)).slice(0, 3);
        for (const line of at) this.out(`        ${this.colors.dim(line)}`);
    }

    private oneLine(value: any): string {
        let text = typeof value === 'string' ? value : JSON.stringify(value);
        if (text === undefined) text = 'undefined';
        text = text.replace(/\s*\n\s*/g, ' ');
        return text.length > 160 ? text.slice(0, 157) + '...' : text;
    }

    /** The end : the totals, the coverage, and where the failures are. Returns the exit code of the process. */
    onFinished(result: ITestRunResult): number {
        const c = this.colors;
        const summary = result.summary;
        this.out('');
        if (result.status === TEST_RUN_STATUS.ERROR) {
            this.out(`${c.red('✖ The run failed')} : ${result.error || 'unknown error'}`);
            return 2;
        }
        const parts: string[] = [];
        parts.push(c.green(`${summary.passed} passed`));
        if (summary.failed) parts.push(c.red(`${summary.failed} failed`));
        parts.push(`${summary.total} total`);
        if (summary.testCasesFailed) parts.push(c.red(`${summary.testCasesFailed} of ${summary.testCases} file${summary.testCases === 1 ? '' : 's'} failed`));
        this.out(`${c.bold('Tests')} : ${parts.join(', ')} ${c.dim(`in ${formatDuration(result.durationMS || (Date.now() - this.startedAt))}`)}`);
        if (result.status === TEST_RUN_STATUS.CANCELLED) this.out(c.yellow('The run was cancelled before every test case ran.'));
        for (const line of coverageTableLines(result.coverage, c)) this.out(line);
        if (result.status === TEST_RUN_STATUS.CANCELLED) return 2;
        return result.status === TEST_RUN_STATUS.PASSED ? 0 : 1;
    }
}

/** The exit code of `npm run test` for a run : 0 when everything passed, 1 when a test failed, 2 when the run did not complete. */
export function exitCodeOf(result: ITestRunResult | undefined | null): number {
    if (!result) return 2;
    if (result.status === TEST_RUN_STATUS.PASSED) return 0;
    if (result.status === TEST_RUN_STATUS.FAILED) return 1;
    return 2;
}
