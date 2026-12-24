import { exitCodeOfScan, ISecurityScanned, parseSecurityArgs, scanLine, scanLines, securityUsage } from './security-run';

const scanned = (more: Partial<ISecurityScanned> = {}): ISecurityScanned => ({
    outcome: 'CHANGED',
    message: 'The report changed.',
    durationMs: 850,
    score: 71,
    grade: 'C',
    open: 3,
    skipped: 1,
    counts: { CRITICAL: 1, HIGH: 0, MEDIUM: 1, LOW: 1, INFO: 0 },
    findings: [
        { key: 'a', severity: 'CRITICAL', title: 'orders is not scoped', file: 'findings/ROW_SCOPE_MISSING/orders.md' },
        { key: 'b', severity: 'MEDIUM', title: 'invoices is not scoped', cause: 'a' },
        { key: 'c', severity: 'LOW', title: 'A public API' },
    ],
    ...more,
});

describe('npm run security', () => {
    it('reads its arguments', () => {
        expect(parseSecurityArgs([])).toEqual({ sync: true, push: false, failOn: 'HIGH', help: false, errors: [] });
        expect(parseSecurityArgs(['--fail-on', 'low', '--json=out.json', '--push'])).toMatchObject({ failOn: 'LOW', json: 'out.json', push: true, sync: true });
        expect(parseSecurityArgs(['--fail-on=none', '--no-sync'])).toMatchObject({ failOn: 'NONE', sync: false });
        expect(parseSecurityArgs(['--fail-on', 'bad']).errors[0]).toContain("not 'bad'");
        expect(parseSecurityArgs(['--fail-on']).errors).toEqual(['--fail-on needs a value.']);
        expect(parseSecurityArgs(['orders']).errors).toEqual(["Unknown option 'orders'."]);
        expect(parseSecurityArgs(['-h']).help).toBe(true);
        for (const option of ['--fail-on', '--json', '--no-sync', '--push', '--help']) expect(securityUsage()).toContain(option);
    });

    it('ends with 1 when something as bad as asked for is open, with 2 when nothing was scanned', () => {
        for (const [failOn, code] of <[string, number][]>[['CRITICAL', 1], ['HIGH', 1], ['NONE', 0]]) expect(exitCodeOfScan(scanned(), failOn)).toBe(code);
        const mild = scanned({ counts: { LOW: 2 }, findings: [{ key: 'c', severity: 'LOW', title: 'x' }] });
        expect(['HIGH', 'MEDIUM', 'LOW', 'INFO'].map(failOn => exitCodeOfScan(mild, failOn))).toEqual([0, 0, 1, 1]);
        expect(exitCodeOfScan(scanned({ counts: {}, findings: [] }), 'INFO')).toBe(0);
        expect(exitCodeOfScan(scanned({ outcome: 'FAILED' }), 'NONE')).toBe(2);
        expect(exitCodeOfScan(scanned({ outcome: 'BUSY' }), 'HIGH')).toBe(2);
        expect(exitCodeOfScan(scanned({ findings: undefined }), 'HIGH')).toBe(2);
        expect(exitCodeOfScan(undefined, 'HIGH')).toBe(2);
        // More findings than are listed : the counts say what is open.
        expect(exitCodeOfScan(scanned({ counts: { CRITICAL: 1 }, findings: [] }), 'HIGH')).toBe(1);
    });

    it('lists the findings, the ones which go with another one counted with it', () => {
        const text = scanLines(scanned(), false, 'src/api_security_report').join('\n');
        expect(text).toContain('CRITICAL orders is not scoped  (closes 1 more)\n         src/api_security_report/findings/ROW_SCOPE_MISSING/orders.md');
        expect(text).not.toContain('invoices');
        expect(text).toContain('Score 71 / 100, grade C : 3 open (1 critical, 1 medium, 1 low), 1 skipped · scanned in 850 ms');
        expect(scanLines(scanned({ findings: [], open: 0, counts: {} }), false, 'x')[0]).toBe('✔ No open finding.');
        expect(scanLines(scanned({ outcome: 'FAILED', message: 'The scan failed : x' }), false, 'x')).toEqual(['✖ The scan failed : x']);
    });

    it('says a scan which ran on its own in one line', () => {
        expect(scanLine(scanned())).toBe('scanned, 3 open (score 71, C)');
        expect(scanLine(scanned({ outcome: 'UNCHANGED' }))).toBe('scanned, 3 open (score 71, C), nothing new');
        expect(scanLine(scanned({ outcome: 'FAILED', message: 'no answer' }))).toBe('the scan failed : no answer');
    });
});
