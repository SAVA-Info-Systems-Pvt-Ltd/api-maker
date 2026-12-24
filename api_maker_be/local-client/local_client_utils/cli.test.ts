import { CLIENT_VERSION, cliUsage, parseCommand } from './cli';

describe('the arguments of the local client', () => {
    it('knows its jobs, and starts a sync only when nothing else was asked for', () => {
        for (const [argv, job, force] of <[string[], string, boolean][]>[
            [[], 'start', false],
            [['start'], 'start', false],
            [['--force'], 'start', true],
            [['test'], 'test', false],
            [['security'], 'security', false],
            [['--help'], 'help', false],
            [['-h'], 'help', false],
            [['help'], 'help', false],
            [['--force', '--help'], 'help', false],
            [['--version'], 'version', false],
            [['-v'], 'version', false],
            [['--halp'], 'unknown', false],
            [['tests'], 'unknown', false],
            [['--force', 'now'], 'unknown', false],
            [[''], 'unknown', false],
        ]) {
            const command = parseCommand(argv);
            expect([argv, command.job, command.force]).toEqual([argv, job, force]);
        }
    });

    it('hands the arguments of a job on, and names what it does not know', () => {
        expect(parseCommand(['test', '--help', 'orders']).args).toEqual(['--help', 'orders']);
        expect(parseCommand(['security', '--fail-on', 'low']).args).toEqual(['--fail-on', 'low']);
        expect(parseCommand(['--halp', 'now']).errors).toEqual(["Unknown option '--halp'.", "Unknown command 'now'."]);
        for (const word of ['test', 'security', '--force', '--version', '--help']) expect(cliUsage()).toContain(word);
    });

    it('has a place for the version of the server which writes it', () => {
        expect(CLIENT_VERSION).toBe('__AM_VERSION__');
    });
});
