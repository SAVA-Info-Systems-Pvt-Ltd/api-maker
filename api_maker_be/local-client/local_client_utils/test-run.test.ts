import { ICoverageReport, ITestRunProgress, ITestRunResult } from '../shared/ITestRun';
import { coverageSummaryJson, coverageTableLines, exitCodeOf, formatDuration, lcovReport, makeColors, parseTestArgs, TEST_RUN_EVENT, TEST_RUN_STATUS, TestRunReporter, usage } from './test-run';

describe('parseTestArgs', () => {
    test('defaults', () => {
        expect(parseTestArgs([])).toEqual({
            coverage: true,
            bail: false,
            sync: true,
            push: false,
            coverageDir: 'coverage',
            verbose: false,
            help: false,
            errors: [],
        });
    });

    test('every option, in both spellings', () => {
        const args = parseTestArgs(['--filter', 'orders', '--no-coverage', '--bail', '--json=out/run.json', '--timeout', '9000', '--coverage-dir=cov', '--no-sync']);
        expect(args).toEqual({
            filter: 'orders',
            coverage: false,
            bail: true,
            sync: false,
            push: false,
            json: 'out/run.json',
            timeoutMS: 9000,
            coverageDir: 'cov',
            verbose: false,
            help: false,
            errors: [],
        });
        expect(parseTestArgs(['-f', 'a', '-b', '-h'])).toMatchObject({
            filter: 'a',
            bail: true,
            help: true,
        });
        expect(parseTestArgs(['--coverage=false']).coverage).toBe(false);
        expect(parseTestArgs(['--coverage']).coverage).toBe(true);
        expect(parseTestArgs(['--sync=false']).sync).toBe(false);
        expect(parseTestArgs(['--no-sync', '--sync']).sync).toBe(true);
        expect(parseTestArgs(['--no-sync', '--push'])).toMatchObject({ sync: true, push: true });
    });

    test('words which are not options are the filter', () => {
        expect(parseTestArgs(['customer', 'orders']).filter).toBe('customer orders');
        expect(parseTestArgs(['--filter', 'a', 'b']).filter).toBe('a b');
    });

    test('what can not be understood is reported, not guessed', () => {
        expect(parseTestArgs(['--timeout', 'soon']).errors).toEqual(['--timeout needs a number of milliseconds, got \'soon\'.']);
        expect(parseTestArgs(['--timeout']).errors).toEqual(['--timeout needs a value.']);
        expect(parseTestArgs(['--wat']).errors).toEqual(['Unknown option \'--wat\'.']);
        expect(parseTestArgs(['--json']).errors.length).toBe(1);
    });

    test('the usage names every option', () => {
        const text = usage();
        for (const option of ['--filter', '--no-sync', '--push', '--no-coverage', '--bail', '--timeout', '--json', '--coverage-dir', '--help', 'AM_SYNC_TOKEN', 'lcov.info', 'WebStorm', 'VS Code']) expect(text).toContain(option);
    });
});

describe('formatDuration', () => {
    test('ms, s and min', () => {
        expect(formatDuration(0)).toBe('0 ms');
        expect(formatDuration(999)).toBe('999 ms');
        expect(formatDuration(1234)).toBe('1.23 s');
        expect(formatDuration(12345)).toBe('12.3 s');
        expect(formatDuration(125_000)).toBe('2 min 5 s');
        expect(formatDuration(<any>undefined)).toBe('0 ms');
    });
});

const coverage: ICoverageReport = {
    files: [{
        path: 'src/Custom APIs/Hello/Hello.ts',
        kind: <any>'CUSTOM_API',
        name: 'Hello',
        lines: {
            3: 1,
            5: 0,
            4: 2,
            9: 0,
            10: 0,
        },
        totals: {
            lines: 5,
            covered: 2,
            percent: 40,
        },
    }, {
        path: 'src/Utility classes/utils -- Calc/Calc.ts',
        kind: <any>'UTILITY_CLASS',
        name: 'utils/Calc',
        lines: { 1: 3 },
        totals: {
            lines: 1,
            covered: 1,
            percent: 100,
        },
    }],
    totals: {
        lines: 6,
        covered: 3,
        percent: 50,
    },
    warnings: ['one warning'],
};

describe('lcovReport', () => {
    test('one record per file, the lines in order', () => {
        expect(lcovReport(coverage)).toBe([
            'TN:',
            'SF:src/Custom APIs/Hello/Hello.ts',
            'DA:3,1',
            'DA:4,2',
            'DA:5,0',
            'DA:9,0',
            'DA:10,0',
            'LF:5',
            'LH:2',
            'end_of_record',
            'TN:',
            'SF:src/Utility classes/utils -- Calc/Calc.ts',
            'DA:1,3',
            'LF:1',
            'LH:1',
            'end_of_record',
            '',
        ].join('\n'));
    });

    test('the paths go through resolvePath when there is one : the local client makes them absolute', () => {
        const resolvePath = (repoPath: string) => '/home/me/repo/' + repoPath;
        const text = lcovReport(coverage, resolvePath);
        expect(text.split('\n').filter(line => line.startsWith('SF:'))).toEqual([
            'SF:/home/me/repo/src/Custom APIs/Hello/Hello.ts',
            'SF:/home/me/repo/src/Utility classes/utils -- Calc/Calc.ts',
        ]);
        expect(text.split('\n').filter(line => line.startsWith('DA:')).length).toBe(6); // the lines are the same.
        const summary = coverageSummaryJson(coverage, resolvePath);
        expect(Object.keys(summary)).toEqual(['total', '/home/me/repo/src/Custom APIs/Hello/Hello.ts', '/home/me/repo/src/Utility classes/utils -- Calc/Calc.ts']);
        expect(summary['/home/me/repo/src/Custom APIs/Hello/Hello.ts'].lines.pct).toBe(40);
    });

    test('nothing for no coverage', () => {
        expect(lcovReport(undefined)).toBe('');
        expect(lcovReport({
            files: [],
            totals: {
                lines: 0,
                covered: 0,
                percent: 100,
            },
            warnings: [],
        })).toBe('');
    });

    test('the summary json has the shape of istanbul', () => {
        const summary = coverageSummaryJson(coverage);
        expect(summary.total).toEqual({
            lines: {
                total: 6,
                covered: 3,
                skipped: 0,
                pct: 50,
            },
        });
        expect(summary['src/Custom APIs/Hello/Hello.ts'].lines.pct).toBe(40);
        expect(coverageSummaryJson(null).total.lines.total).toBe(0);
    });

    test('the table shows every file with the lines it missed, and the warnings', () => {
        const lines = coverageTableLines(coverage, makeColors(false));
        expect(lines[0]).toBe('Coverage :  50.0 % of the lines ran (3/6) in 2 files');
        expect(lines[1]).toContain('src/Custom APIs/Hello/Hello.ts');
        expect(lines[1]).toContain('40.0 %');
        expect(lines[1]).toContain('missed 5, 9-10');
        expect(lines[2]).toContain('100.0 %');
        expect(lines[2]).not.toContain('missed');
        expect(lines[3]).toBe('  ! one warning');
        expect(coverageTableLines(undefined, makeColors(false))).toEqual([]);
    });
});

describe('TestRunReporter', () => {
    function progress(partial: Partial<ITestRunProgress>): ITestRunProgress {
        return {
            runId: 'r',
            eventType: <any>TEST_RUN_EVENT.PLAN,
            at: 1000,
            ...partial,
        };
    }

    test('prints the plan, every file with its tests, then the totals and the coverage', () => {
        const out: string[] = [];
        const reporter = new TestRunReporter(line => out.push(line), false);
        reporter.onProgress(progress({
            eventType: <any>TEST_RUN_EVENT.PLAN,
            plan: [{
                _id: '1',
                name: 'Customers',
                testCaseType: <any>'CUSTOM_APIS',
                target: 'getCustomers',
                smallTests: ['lists', 'counts'],
            }],
            totalSmallTests: 2,
            serverName: 'server1',
        }));
        reporter.onProgress(progress({
            eventType: <any>TEST_RUN_EVENT.TEST_CASE_FINISHED,
            result: {
                _id: '1',
                name: 'Customers',
                testCaseType: <any>'CUSTOM_APIS',
                target: 'getCustomers',
                testCasePass: false,
                durationMS: 320,
                logs: ['hello from the api'],
                smallTestCases: [{
                    name: 'lists',
                    testCasePass: true,
                    durationMS: 12,
                }, {
                    name: 'counts',
                    testCasePass: false,
                    message: 'Expected values to be strictly equal:\n\n1 !== 2\n',
                    expected: 2,
                    actual: 1,
                    stack: 'AssertionError: x\n    at code (MainSandbox.ts:9:20)\n    at EvalUtils.runWithDone (/x/EvalUtils.ts:1:1)',
                }],
            },
        }));
        const result: ITestRunResult = {
            runId: 'r',
            status: <any>TEST_RUN_STATUS.FAILED,
            source: <any>'LOCAL_CLIENT',
            startedAt: 1000,
            finishedAt: 2500,
            durationMS: 1500,
            plan: [],
            results: [],
            summary: {
                total: 2,
                passed: 1,
                failed: 1,
                testCases: 1,
                testCasesFailed: 1,
                durationMS: 1500,
            },
            coverage,
        };
        const code = reporter.onFinished(result);
        const text = out.join('\n');
        expect(text).toContain('Running 1 test case file, 2 tests on server1');
        expect(text).toContain('✖ Customers (custom API getCustomers)  1 of 2 failed, 320 ms');
        expect(text).toContain('    ✔ lists');
        expect(text).toContain('    ✖ counts');
        expect(text).toContain('Expected values to be strictly equal:');
        expect(text).toContain('expected : 2');
        expect(text).toContain('actual   : 1');
        expect(text).toContain('at code (MainSandbox.ts:9:20)');
        expect(text).not.toContain('EvalUtils.runWithDone');
        expect(text).toContain('log hello from the api');
        expect(text).toContain('Tests : 1 passed, 1 failed, 2 total, 1 of 1 file failed in 1.50 s');
        expect(text).toContain('Coverage :  50.0 %');
        expect(code).toBe(1);
    });

    test('a run which broke, and an empty plan', () => {
        const out: string[] = [];
        const reporter = new TestRunReporter(line => out.push(line), false);
        reporter.onProgress(progress({
            eventType: <any>TEST_RUN_EVENT.PLAN,
            plan: [],
            totalSmallTests: 0,
        }));
        expect(out.join('\n')).toContain('No test case matches');
        const code = reporter.onFinished(<any>{
            status: TEST_RUN_STATUS.ERROR,
            error: 'no sandbox',
            summary: {
                total: 0,
                passed: 0,
                failed: 0,
                testCases: 0,
                testCasesFailed: 0,
                durationMS: 0,
            },
        });
        expect(out.join('\n')).toContain('✖ The run failed : no sandbox');
        expect(code).toBe(2);
    });

    test('colors wrap the text only when enabled', () => {
        expect(makeColors(true).green('ok')).toBe('\x1b[32mok\x1b[39m');
        expect(makeColors(false).green('ok')).toBe('ok');
    });
});

describe('exitCodeOf', () => {
    test('0 passed, 1 failed, 2 otherwise', () => {
        expect(exitCodeOf(<any>{ status: TEST_RUN_STATUS.PASSED })).toBe(0);
        expect(exitCodeOf(<any>{ status: TEST_RUN_STATUS.FAILED })).toBe(1);
        expect(exitCodeOf(<any>{ status: TEST_RUN_STATUS.CANCELLED })).toBe(2);
        expect(exitCodeOf(<any>{ status: TEST_RUN_STATUS.ERROR })).toBe(2);
        expect(exitCodeOf(undefined)).toBe(2);
    });
});
