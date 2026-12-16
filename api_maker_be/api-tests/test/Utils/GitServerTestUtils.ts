import { execFileSync, spawn } from 'child_process';
import * as fs from 'fs';
import * as http from 'http';
import * as os from 'os';
import * as path from 'path';
import S from '../../Settings';
import ST from '../../SettingsTest';
import { EApiPaths, ERequestMethod } from '../../src/assets/schema-types/types';

/**
 * The remote of the sheet GIT_TESTS (test/data/ts/sheets/41_GIT_TESTS.ts) : a bare repository of its own with one commit on
 * `master`, served over HTTP by `git http-backend` from this process, on a free port. The accounts of the sheet pull from
 * it and push to it as they do to any remote : no token, no network, and what a run pushed ends with it.
 */
class GitServerTestUtils {
    public isLoaded: boolean = true;

    private server: http.Server | null = null;
    private root = '';

    /** The address of the repository, with its credentials. Starts the server when it is not there. */
    async start(): Promise<string> {
        if (this.server) return ST.g.gitUrlWithCredentials;
        this.root = fs.mkdtempSync(path.join(os.tmpdir(), 'am-git-tests-'));
        const bare = path.join(this.root, 'am-git-tests.git');
        const work = path.join(this.root, 'work');
        fs.mkdirSync(bare);
        fs.mkdirSync(work);
        execFileSync('git', ['init', '--quiet', '--bare', '--initial-branch', 'master'], { cwd: bare });
        execFileSync('git', ['config', 'http.receivepack', 'true'], { cwd: bare });
        const git = (...args: string[]) => execFileSync('git', ['-c', 'user.name=Tests', '-c', 'user.email=tests@apimaker.dev', ...args], { cwd: work, stdio: 'pipe' });
        git('init', '--quiet', '--initial-branch', 'master');
        fs.writeFileSync(path.join(work, 'README.md'), '# The remote of the sheet GIT_TESTS\n');
        git('add', 'README.md');
        git('commit', '--quiet', '-m', 'The first commit');
        git('push', '--quiet', bare, 'master');
        fs.rmSync(work, { recursive: true, force: true });

        this.server = http.createServer((request, response) => this.answer(request, response));
        await new Promise<void>(resolve => this.server.listen(0, '127.0.0.1', () => resolve()));
        const port = (<any> this.server.address()).port;
        ST.g.gitUrlWithCredentials = `http://tests:tests@127.0.0.1:${port}/am-git-tests.git`;
        return ST.g.gitUrlWithCredentials;
    }

    /**
     * Gives accounts the remote, as the User Info dialog does : the address travels encrypted, and each account works on
     * the branch `master` until it says otherwise.
     */
    async connect(...accounts: any[]) {
        const url = await this.start();
        const sent = S.ML.m.EncryptionUtilsAM.getEncryptedStringAESRandom(url, S.ML.m.GeneralUtils.getCommunicationSecretAM());
        for (const account of accounts) {
            await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.PUT, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/users/${account._id}`, undefined, undefined, undefined, {
                gitUrlWithCredentials: sent,
                gitBranch: 'master',
            }, undefined, undefined, false, true);
        }
    }

    /**
     * The changes of `get-git-status`, as a row of the sheet says them : what happened to each file, sorted. A schema and the
     * settings of an instance API are in a folder named by their guid, new for every run : they are written by what they
     * are of (`src/schemas/<instance>/<database>/<table>.yaml`, `src/instance_api_settings/<instance>/<database>/<table>/<api>.yaml`).
     */
    changes(status: any[]): string[] {
        this.learnLabels(status);
        return status.map(change => `${change.gitStatus} : ${this.fileOf(change)}`).sort();
    }

    /** The change of a file among the ones of a status, named as in `changes`. */
    find(status: any[], file: string): any {
        this.learnLabels(status);
        return status.find(change => this.fileOf(change) === file);
    }

    /**
     * The body of `revert-git-changes` : the changes of these files of a status, named as in `changes`. `HOOKS:<folder>` is
     * every hook of that folder : each hook is an item of its own, its YAML brings it back.
     */
    picks(status: any[], files: string[]): any[] {
        const picked: any[] = [];
        for (const file of files) {
            if (file.startsWith('HOOKS:')) {
                const folder = `src/${file.substring('HOOKS:'.length)}/`;
                picked.push(...status.filter(change => change.filePathOriginal.startsWith(folder) && change.filePathOriginal.endsWith('.yaml')));
                continue;
            }
            const change = this.find(status, file);
            if (!change) throw new Error(`The status has no change of ${file} : ${JSON.stringify(this.changes(status))}`);
            picked.push(change);
        }
        return picked;
    }

    private labels = new Map<string, string>();

    /** What the items in a folder of their guid are of, from their YAML, which says it. */
    private learnLabels(status: any[]) {
        for (const change of status) {
            const found = /^src\/(schemas|instance_api_settings)\/([0-9A-Z]{26})\/\2\.yaml$/.exec(change.filePathOriginal);
            if (!found) continue;
            const yaml = change.newContent || change.oldContent || '';
            const field = (name: string) => (new RegExp(`^${name}: (.*)$`, 'm').exec(yaml) || [])[1];
            const of = [field('instanceName'), field('databaseName'), field('collectionName')];
            if (found[1] === 'instance_api_settings') of.push(field('apiId'));
            if (of.every(Boolean)) this.labels.set(found[2], of.join('/'));
        }
    }

    private fileOf(change: any): string {
        const found = /^src\/(schemas|instance_api_settings)\/([0-9A-Z]{26})\/\2(\.yaml|\.config\.ts)$/.exec(change.filePathOriginal);
        if (!found) return change.filePathOriginal;
        return `src/${found[1]}/${this.labels.get(found[2]) || '<guid>'}${found[3]}`;
    }

    /**
     * An API user of an account, with a group which opens everything : an account the sheet made without its defaults has
     * none, and a pull takes away what the branch does not hold. Its password is the one of the secret of the account.
     */
    async ensureApiUser(account: any, username = 'git_tests') {
        const base = `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites`;
        const call = (method: ERequestMethod, path: string, body: any) => ST.ML.m.TestUtils.commonSitesApiServiceCall(method, `${base}${path}`, undefined, undefined, undefined, body, undefined, undefined, false, true);
        const user = account._id.toString();
        const found = await call(ERequestMethod.POST, '/api-users/query', { find: { user, username }, select: { username: 1 } });
        if (found.length) return;
        await call(ERequestMethod.POST, '/groups', {
            user,
            name: username,
            apisRegex: {
                allInstances: true, allDatabases: true, allCollections: true, allInstanceApis: true, allFields: true, allCustomApis: true, allSystemApis: true, allEvents: true, allSchedulers: true, allWebSocketEvents: true,
            },
        });
        await call(ERequestMethod.POST, '/api-users', {
            user,
            name: username,
            username,
            enablePasswordPath: true,
            apiUserPasswordPath: 'common.apiUserPasswords.default',
            groupNames: [username],
        });
    }

    /** The id of the instance of an account, by its name : what a pull made has an id of its own in each account. */
    async instanceId(account: any, name: string): Promise<string> {
        const found = await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.POST, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/instances/query`, undefined, undefined, undefined, {
            find: { user: account._id.toString(), name },
            select: { name: 1 },
        }, undefined, undefined, false, true);
        return found[0]._id;
    }

    /** The accounts leave the remote, which stops : what follows the sheet finds them as they were. */
    async disconnect(...accounts: any[]) {
        for (const account of accounts) {
            await ST.ML.m.TestUtils.commonSitesApiServiceCall(ERequestMethod.PUT, `http://127.0.0.1:${S.am.port}${EApiPaths.API}/sites/users/${account._id}`, undefined, undefined, undefined, {
                gitUrlWithCredentials: '',
                gitBranch: '',
            }, undefined, undefined, false, true);
        }
        await this.stop();
    }

    /** The branches the remote has now. */
    branches(): string[] {
        const said = execFileSync('git', ['for-each-ref', '--format=%(refname:short)', 'refs/heads'], { cwd: path.join(this.root, 'am-git-tests.git') });
        return said.toString().split('\n').filter(Boolean);
    }

    /** The files of a branch of the remote. */
    filesOf(branch: string): string[] {
        const said = execFileSync('git', ['ls-tree', '-r', '--name-only', branch], { cwd: path.join(this.root, 'am-git-tests.git') });
        return said.toString().split('\n').filter(Boolean);
    }

    /** What a file of a branch of the remote holds. */
    textOf(branch: string, file: string): string {
        return execFileSync('git', ['show', `${branch}:${file}`], { cwd: path.join(this.root, 'am-git-tests.git') }).toString();
    }

    async stop() {
        if (!this.server) return;
        const server = this.server;
        this.server = null;
        await new Promise(resolve => server.close(resolve));
        fs.rmSync(this.root, { recursive: true, force: true });
        ST.g.gitUrlWithCredentials = undefined;
    }

    private answer(request: http.IncomingMessage, response: http.ServerResponse) {
        const url = new URL(request.url, 'http://local');
        const env: NodeJS.ProcessEnv = {
            ...process.env,
            GIT_PROJECT_ROOT: this.root,
            GIT_HTTP_EXPORT_ALL: '1',
            REMOTE_USER: 'tests',
            REMOTE_ADDR: request.socket.remoteAddress || '',
            REQUEST_METHOD: request.method,
            PATH_INFO: decodeURIComponent(url.pathname),
            QUERY_STRING: url.search.replace(/^\?/, ''),
            CONTENT_TYPE: request.headers['content-type'] || '',
        };
        if (request.headers['content-length']) env.CONTENT_LENGTH = request.headers['content-length'];
        if (request.headers['content-encoding']) env.HTTP_CONTENT_ENCODING = <string>request.headers['content-encoding'];
        if (request.headers['git-protocol']) env.GIT_PROTOCOL = <string>request.headers['git-protocol'];

        const backend = spawn('git', ['http-backend'], { env });
        let head = Buffer.alloc(0);
        let written = false;
        backend.stdout.on('data', (chunk: Buffer) => {
            if (written) {
                response.write(chunk);
                return;
            }
            // What a CGI program says first : its headers, then an empty line.
            head = Buffer.concat([head, chunk]);
            const end = head.indexOf('\r\n\r\n');
            if (end < 0) return;
            written = true;
            let status = 200;
            for (const line of head.subarray(0, end).toString().split('\r\n')) {
                const at = line.indexOf(':');
                const [name, value] = [line.slice(0, at), line.slice(at + 1).trim()];
                if (name.toLowerCase() === 'status') status = parseInt(value, 10);
                else response.setHeader(name, value);
            }
            response.writeHead(status);
            response.write(head.subarray(end + 4));
        });
        backend.on('close', () => {
            if (!written) response.writeHead(500);
            response.end();
        });
        backend.stdin.on('error', () => undefined);
        request.pipe(backend.stdin);
    }
}

const temp = new GitServerTestUtils();
export default temp;
