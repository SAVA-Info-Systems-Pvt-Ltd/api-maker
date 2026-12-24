/**
 * The arguments of `node localClient.js` : which of its jobs a process is for. Everything it does not know prints the
 * help text and ends : a word which is not understood never starts a second local client for the folder.
 */

/** The version of API Maker this local client came with : the server writes it here when it writes the file. */
export const CLIENT_VERSION = '__AM_VERSION__';

export interface ICliCommand {
    job: 'start' | 'test' | 'security' | 'help' | 'version' | 'unknown';
    /** The arguments of the job (`npm run test -- <these>`). */
    args: string[];
    /** `start` : also when another local client runs in the folder. */
    force: boolean;
    /** What was not understood. */
    errors: string[];
}

/** What a process is for, from its arguments (without node and the script). */
export function parseCommand(argv: string[]): ICliCommand {
    const [first, ...rest] = argv || [];
    const command = (job: ICliCommand['job'], more: Partial<ICliCommand> = {}): ICliCommand => ({
        job,
        args: [],
        force: false,
        errors: [],
        ...more,
    });
    if (first === 'test' || first === 'security') return command(first, { args: rest });

    let force = false;
    const errors: string[] = [];
    for (const arg of argv || []) {
        switch (arg) {
        case '--help':
        case '-h':
        case 'help':
            return command('help');
        case '--version':
        case '-v':
        case 'version':
            return command('version');
        case '--force':
            force = true;
            break;
        case 'start':
            break;
        default:
            errors.push(arg.startsWith('-') ? `Unknown option '${arg}'.` : `Unknown command '${arg}'.`);
        }
    }
    return errors.length ? command('unknown', { errors }) : command('start', { force });
}

export function cliUsage(): string {
    return [
        'Usage : node localClient.js [command] [options]',
        '',
        'Keeps this folder in sync with your account on the server, and runs its tests and its security scan there.',
        '',
        '  (no command)     npm run start : syncs this folder, until you stop it',
        '  test             npm run test : runs the test cases of the account ("npm run test -- --help")',
        '  security         npm run security : scans the account and lists what is open ("npm run security -- --help")',
        '',
        '  --force          starts also when another local client runs in this folder',
        '  --version        the version of this local client',
        '  --help           this text',
        '',
        'Settings : local-client.config.js, or the variables AM_WEB_SOCKET_URL, AM_SYNC_TOKEN and AM_ADMIN_USER_PATH (a CI job).',
    ].join('\n');
}
