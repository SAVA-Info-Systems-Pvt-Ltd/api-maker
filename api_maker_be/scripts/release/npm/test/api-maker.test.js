'use strict';
// Tests of bin/api-maker.js, the `api-maker` command of @sava-info-systems/api-maker :
//     node --test scripts/release/npm/test/
// Each test installs the launcher the way npm does (a node_modules folder with the main package and the packages of
// the platforms), with a fake api_maker_be which says how it was started.

const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const { spawn, spawnSync } = require('node:child_process');

const LAUNCHER = path.join(__dirname, '..', 'bin', 'api-maker.js');
const SCOPE = '@sava-info-systems';
const VERSION = '9.8.7';

// Every folder a test makes, removed when the tests end.
const made = [];
test.after(() => {
    for (const folder of made) fs.rmSync(folder, { recursive: true, force: true });
});

// A server which prints its arguments and what the launcher gave it, and ends with FAKE_EXIT. With FAKE_WAIT it waits
// for a SIGTERM, which it says it got.
const FAKE_SERVER = `#!/bin/sh
if [ "$1" = "--version" ]; then echo "api_maker_be ${VERSION}"; exit 0; fi
echo "ARGS:$*"
echo "AGENT:\${AM_SANDBOX_AGENT:-}"
echo "CORE:\${AM_SANDBOX_CORE:-}"
echo "PANEL:\${am__adminPanel__folder:-}"
if [ -n "\${FAKE_WAIT:-}" ]; then
    trap 'echo GOT_TERM; exit 0' TERM
    echo READY
    while :; do sleep 0.1; done
fi
exit \${FAKE_EXIT:-0}
`;

/** The launcher of the sandboxes and the two agent libraries : the files of a sandbox package, and of a Linux one. */
const SANDBOX_FILES = ['am_agent', 'am_agent.node', 'libam_agent.so'];
/** The engine as a library of an app and its addon, next to the server of each system. */
const ENGINE_FILES = {
    linux: ['libam_engine.so', 'am_engine.node'],
    darwin: ['libam_engine.dylib', 'am_engine.node'],
    win32: ['am_engine.dll', 'am_engine.node'],
};

/**
 * node_modules with the main package and the packages of `platforms`, as npm lays them out : `sandbox-linux-<arch>` is
 * the sandbox package of a processor (the launcher and the agent libraries alone, no server, no admin panel).
 */
function install(
    platforms = ['linux-x64', 'linux-arm64', 'darwin-arm64', 'darwin-x64', 'win32-x64', 'sandbox-linux-x64', 'sandbox-linux-arm64'],
) {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), 'am-launcher-'));
    made.push(root);
    const modules = path.join(root, 'node_modules', SCOPE);
    const main = path.join(modules, 'api-maker');
    fs.mkdirSync(path.join(main, 'bin'), { recursive: true });
    fs.writeFileSync(path.join(main, 'package.json'), JSON.stringify({ name: `${SCOPE}/api-maker`, version: VERSION }));
    fs.copyFileSync(LAUNCHER, path.join(main, 'bin', 'api-maker.js'));
    for (const key of platforms) {
        const folder = path.join(modules, `api-maker-${key}`);
        fs.mkdirSync(folder, { recursive: true });
        fs.writeFileSync(path.join(folder, 'package.json'), JSON.stringify({ name: `${SCOPE}/api-maker-${key}`, version: VERSION }));
        fs.writeFileSync(path.join(folder, 'VERSION'), `${VERSION}\n`);
        if (key.startsWith('sandbox-')) {
            for (const file of SANDBOX_FILES) fs.writeFileSync(path.join(folder, file), 'x');
            continue;
        }
        fs.mkdirSync(path.join(folder, 'admin-panel'));
        fs.writeFileSync(path.join(folder, 'admin-panel', 'index.html'), '<html></html>');
        fs.writeFileSync(path.join(folder, key.startsWith('win32-') ? 'api_maker_be.exe' : 'api_maker_be'), FAKE_SERVER, { mode: 0o755 });
        const files = key.startsWith('linux-')
            ? SANDBOX_FILES
            : key.startsWith('darwin-')
              ? ['libam_napi.dylib', 'libam_ffi.dylib']
              : ['am_napi.dll', 'am_ffi.dll'];
        for (const file of [...files, ...ENGINE_FILES[key.split('-')[0]]]) fs.writeFileSync(path.join(folder, file), 'x');
    }
    const launcher = path.join(main, 'bin', 'api-maker.js');
    return { root, modules, launcher, load: () => require(launcher), folder: (key) => path.join(modules, `api-maker-${key}`) };
}

function emptyFolder() {
    const folder = fs.mkdtempSync(path.join(os.tmpdir(), 'am-folder-'));
    made.push(folder);
    return folder;
}

const runsHere = ['linux-x64', 'linux-arm64', 'darwin-arm64', 'darwin-x64'].includes(`${process.platform}-${process.arch}`);

test('the platform of a machine is one a package is built for, or none', () => {
    const { platformKey, packageOf } = install().load();
    assert.equal(platformKey('linux', 'x64'), 'linux-x64');
    assert.equal(platformKey('linux', 'arm64'), 'linux-arm64');
    assert.equal(platformKey('darwin', 'arm64'), 'darwin-arm64');
    assert.equal(platformKey('darwin', 'x64'), 'darwin-x64');
    assert.equal(platformKey('win32', 'x64'), 'win32-x64');
    assert.equal(platformKey('win32', 'arm64'), null);
    assert.equal(platformKey('linux', 'ia32'), null);
    assert.equal(packageOf('darwin-arm64'), '@sava-info-systems/api-maker-darwin-arm64');
});

test('Linux runs the server and the sandboxes of its own package', () => {
    const installed = install();
    const { resolveRuntime } = installed.load();
    for (const arch of ['x64', 'arm64']) {
        const runtime = resolveRuntime('linux', arch);
        assert.equal(runtime.server, fs.realpathSync(installed.folder(`linux-${arch}`)));
        assert.equal(runtime.sandboxes, runtime.server);
        assert.equal(runtime.program, path.join(runtime.server, 'api_maker_be'));
        assert.equal(runtime.panel, path.join(runtime.server, 'admin-panel'));
        assert.equal(runtime.version, VERSION);
    }
});

test('a Mac runs its own server, and the sandboxes of the sandbox package of its processor', () => {
    const installed = install();
    const { resolveRuntime, sandboxPackageOf } = installed.load();
    for (const arch of ['arm64', 'x64']) {
        const runtime = resolveRuntime('darwin', arch);
        assert.equal(runtime.server, fs.realpathSync(installed.folder(`darwin-${arch}`)));
        assert.equal(runtime.sandboxes, fs.realpathSync(installed.folder(`sandbox-linux-${arch}`)));
        assert.equal(runtime.panel, path.join(runtime.server, 'admin-panel'));
        assert.equal(sandboxPackageOf(arch), `${SCOPE}/api-maker-sandbox-linux-${arch}`);
    }
    // npm gives a Mac the sandbox package, never the Linux one ; a Linux package installed by hand holds the same files.
    const byHand = install(['darwin-arm64', 'linux-arm64']);
    assert.equal(byHand.load().resolveRuntime('darwin', 'arm64').sandboxes, fs.realpathSync(byHand.folder('linux-arm64')));
    // Without either the server still runs : its sandboxes have no agent.
    const alone = install(['darwin-arm64']);
    assert.equal(alone.load().resolveRuntime('darwin', 'arm64').sandboxes, null);
    // The sandbox package of the other processor is not one of this Mac.
    const other = install(['darwin-arm64', 'sandbox-linux-x64']);
    assert.equal(other.load().resolveRuntime('darwin', 'arm64').sandboxes, null);
});

test('Windows runs its own server, api_maker_be.exe, and the sandboxes of the sandbox package of its processor', () => {
    const installed = install();
    const runtime = installed.load().resolveRuntime('win32', 'x64');
    assert.equal(runtime.key, 'win32-x64');
    assert.equal(runtime.server, fs.realpathSync(installed.folder('win32-x64')));
    assert.equal(runtime.program, path.join(runtime.server, 'api_maker_be.exe'));
    assert.equal(runtime.sandboxes, fs.realpathSync(installed.folder('sandbox-linux-x64')));
    assert.equal(runtime.panel, path.join(runtime.server, 'admin-panel'));
    assert.equal(runtime.version, VERSION);
    const alone = install(['win32-x64']);
    assert.equal(alone.load().resolveRuntime('win32', 'x64').sandboxes, null);
});

test('the sandbox package is never the server, nor the admin panel, and Linux never takes it', () => {
    const installed = install();
    const { resolveRuntime } = installed.load();
    for (const arch of ['x64', 'arm64']) {
        // Linux runs the agents next to its server, whatever else npm put there.
        const linux = resolveRuntime('linux', arch);
        assert.equal(linux.sandboxes, linux.server);
        assert.equal(linux.sandboxes, fs.realpathSync(installed.folder(`linux-${arch}`)));
    }
    // A Mac whose own package has no admin panel does not find one in the sandbox package.
    const bare = install(['darwin-arm64', 'sandbox-linux-arm64']);
    fs.rmSync(path.join(bare.folder('darwin-arm64'), 'admin-panel'), { recursive: true });
    const runtime = bare.load().resolveRuntime('darwin', 'arm64');
    assert.equal(runtime.sandboxes, fs.realpathSync(bare.folder('sandbox-linux-arm64')));
    assert.equal(runtime.panel, null);
    assert.equal(runtime.program, path.join(fs.realpathSync(bare.folder('darwin-arm64')), 'api_maker_be'));
    // A sandbox package alone is no installation of API Maker.
    const { resolveRuntime: sandboxOnly, Told } = install(['sandbox-linux-arm64']).load();
    assert.throws(() => sandboxOnly('darwin', 'arm64'), (error) => error instanceof Told && /is not installed/.test(error.message));
});

test('a missing package of the platform, or a platform without one, is said in words', () => {
    const { resolveRuntime, Told } = install(['linux-x64']).load();
    assert.throws(() => resolveRuntime('linux', 'arm64'), (error) => error instanceof Told && /--omit=optional/.test(error.message));
    assert.throws(() => resolveRuntime('win32', 'x64'), (error) => error instanceof Told && /--omit=optional/.test(error.message));
    assert.throws(() => resolveRuntime('win32', 'arm64'), (error) => error instanceof Told && /WSL 2/.test(error.message));
});

test('the server is told where the agents of the Linux sandboxes and the admin panel are', () => {
    const installed = install();
    const { resolveRuntime, environmentFor } = installed.load();
    const cwd = emptyFolder();
    const mac = resolveRuntime('darwin', 'arm64');
    const env = environmentFor(mac, [], { PATH: '/bin' }, cwd);
    assert.equal(env.AM_SANDBOX_AGENT, path.join(mac.sandboxes, 'am_agent'));
    assert.equal(env.AM_SANDBOX_CORE, mac.sandboxes);
    assert.equal(env.am__adminPanel__folder, mac.panel);
    assert.equal(env.PATH, '/bin');
    // Windows takes them from the sandbox package of its processor too.
    const windows = resolveRuntime('win32', 'x64');
    const fromWindows = environmentFor(windows, [], {}, cwd);
    assert.equal(fromWindows.AM_SANDBOX_AGENT, path.join(windows.sandboxes, 'am_agent'));
    assert.equal(fromWindows.AM_SANDBOX_CORE, windows.sandboxes);
    assert.equal(fromWindows.am__adminPanel__folder, windows.panel);
    // On Linux the server finds the agents next to itself.
    const linux = environmentFor(resolveRuntime('linux', 'x64'), [], {}, cwd);
    assert.equal(linux.AM_SANDBOX_AGENT, undefined);
    assert.equal(linux.AM_SANDBOX_CORE, undefined);
    assert.equal(linux.am__adminPanel__folder, resolveRuntime('linux', 'x64').panel);
});

test('what the person set is never replaced : environment, arguments, or the .env file', () => {
    const installed = install();
    const { resolveRuntime, environmentFor } = installed.load();
    const mac = resolveRuntime('darwin', 'arm64');
    const cwd = emptyFolder();

    const fromEnv = environmentFor(mac, [], { AM_SANDBOX_AGENT: '/mine/agent', AM_SANDBOX_CORE: '/mine', am__adminPanel__folder: '/panel' }, cwd);
    assert.equal(fromEnv.AM_SANDBOX_AGENT, '/mine/agent');
    assert.equal(fromEnv.AM_SANDBOX_CORE, '/mine');
    assert.equal(fromEnv.am__adminPanel__folder, '/panel');

    const fromArgs = environmentFor(mac, ['--am.adminPanel.folder=/p', '--sandboxAgent=/a', '--sandboxCore=/c'], {}, cwd);
    assert.equal(fromArgs.am__adminPanel__folder, undefined);
    assert.equal(fromArgs.AM_SANDBOX_AGENT, undefined);
    assert.equal(fromArgs.AM_SANDBOX_CORE, undefined);

    // An empty value in .env is a choice too : no admin panel on this server.
    fs.writeFileSync(path.join(cwd, '.env'), 'am__port=1\nam__adminPanel__folder=""\nexport AM_SANDBOX_CORE=/x\n');
    const fromFile = environmentFor(mac, [], {}, cwd);
    assert.equal(fromFile.am__adminPanel__folder, undefined);
    assert.equal(fromFile.AM_SANDBOX_CORE, undefined);
    assert.equal(fromFile.AM_SANDBOX_AGENT, path.join(mac.sandboxes, 'am_agent'));

    // The .env read is the one the server reads : --envPath, else the one of --appRoot.
    const other = emptyFolder();
    fs.writeFileSync(path.join(other, 'custom.env'), 'am__adminPanel__folder=/elsewhere\n');
    assert.equal(environmentFor(mac, [`--envPath=${path.join(other, 'custom.env')}`], {}, emptyFolder()).am__adminPanel__folder, undefined);
    fs.writeFileSync(path.join(other, '.env'), 'am__adminPanel__folder=/elsewhere\n');
    assert.equal(environmentFor(mac, [`--appRoot=${other}`], {}, emptyFolder()).am__adminPanel__folder, undefined);
});

test('a .env file sets a name only on a line of its own', () => {
    const { envFileSets } = install().load();
    assert.equal(envFileSets('am__adminPanel__folder=/x', ['am__adminPanel__folder']), true);
    assert.equal(envFileSets('  export am__adminPanel__folder = "/x"', ['am__adminPanel__folder']), true);
    assert.equal(envFileSets('# am__adminPanel__folder=/x', ['am__adminPanel__folder']), false);
    assert.equal(envFileSets('am__adminPanel__folderX=/x', ['am__adminPanel__folder']), false);
    assert.equal(envFileSets('xam__adminPanel__folder=/x', ['am__adminPanel__folder']), false);
});

test('init writes a .env with new secrets, and keeps one that is there', () => {
    const { init, Told } = install().load();
    const cwd = emptyFolder();
    const quiet = (work) => {
        const write = process.stdout.write;
        process.stdout.write = () => true;
        try {
            return work();
        } finally {
            process.stdout.write = write;
        }
    };
    quiet(() => init(['--port=5001', '--redis_port=6390'], cwd));
    const env = fs.readFileSync(path.join(cwd, '.env'), 'utf8');
    const value = (name) => env.match(new RegExp(`^${name}="?([^"\\n]*)"?`, 'm'))[1];
    assert.match(value('am__passCommunication'), /^[A-Za-z0-9_]{20}$/);
    assert.match(value('am__passJWT'), /^[A-Za-z0-9_]{32}$/);
    assert.match(value('am__passDBEncryptDecrypt'), /^[A-Za-z0-9_]{32}$/);
    assert.match(env, /^am__port=5001 /m);
    assert.match(env, /^BE_HOST_PORT="http:\/\/__ip_address__:5001"$/m);
    assert.match(env, /^am__redisInternal='\{"nodes": \[\{port:6390, host:"127\.0\.0\.1", pass: ""\}\]\}'$/m);
    assert.equal(fs.statSync(path.join(cwd, '.env')).mode & 0o777, 0o600);

    // Kept without --force : its secrets encrypt data already.
    quiet(() => init([], cwd));
    assert.equal(fs.readFileSync(path.join(cwd, '.env'), 'utf8'), env);
    quiet(() => init(['--force'], cwd));
    assert.notEqual(fs.readFileSync(path.join(cwd, '.env'), 'utf8'), env);

    assert.throws(() => init(['--port=70000'], cwd), Told);
    assert.throws(() => init(['--mongo'], cwd), Told);
    assert.throws(() => init(['--what=1'], cwd), Told);
});

test('init keeps the data in SQLite by default : no database to run, Redis alone', () => {
    const { init } = install().load();
    const cwd = emptyFolder();
    let said = '';
    const write = process.stdout.write;
    process.stdout.write = (chunk) => {
        said += chunk;
        return true;
    };
    try {
        init([], cwd);
    } finally {
        process.stdout.write = write;
    }
    const env = fs.readFileSync(path.join(cwd, '.env'), 'utf8');
    assert.match(env, /^am__dataStore="sqlite:data\/api_maker\.db"$/m);
    assert.match(env, /^am__logs__dataStore="sqlite:data\/api_maker_logs\.db"$/m);
    assert.doesNotMatch(env, /mongodb:\/\//);
    assert.match(said, /API Maker keeps its data in SQLite inside it/);
    assert.match(said, /API Maker needs a Redis/);
});

test('the secrets are letters, digits and _ of the length asked', () => {
    const { randomText } = install().load();
    const seen = new Set();
    for (let index = 0; index < 50; index += 1) {
        const text = randomText(32);
        assert.match(text, /^[A-Za-z0-9_]{32}$/);
        seen.add(text);
    }
    assert.equal(seen.size, 50);
});

test('api-maker starts the server of this machine with its arguments, and ends as it ends', { skip: !runsHere }, () => {
    const installed = install();
    const cwd = emptyFolder();
    const run = (args, env = {}) =>
        spawnSync(process.execPath, [installed.launcher, ...args], { cwd, encoding: 'utf8', env: { PATH: process.env.PATH, ...env } });

    const started = run(['--am.port=5001', '--envPath=x.env']);
    assert.equal(started.status, 0, started.stderr);
    assert.match(started.stdout, /^ARGS:--am\.port=5001 --envPath=x\.env$/m);
    const key = `${process.platform}-${process.arch}`;
    const panel = path.join(fs.realpathSync(installed.folder(key)), 'admin-panel');
    assert.match(started.stdout, new RegExp(`^PANEL:${panel.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`, 'm'));
    if (process.platform === 'darwin') {
        const sandboxes = fs.realpathSync(installed.folder(`sandbox-linux-${process.arch}`));
        assert.match(started.stdout, new RegExp(`^CORE:${sandboxes}$`, 'm'));
        assert.match(started.stdout, new RegExp(`^AGENT:${path.join(sandboxes, 'am_agent')}$`, 'm'));
    } else {
        assert.match(started.stdout, /^CORE:$/m);
    }

    assert.equal(run(['start', '--x=1']).stdout.split('\n')[0], 'ARGS:--x=1');
    assert.equal(run([], { FAKE_EXIT: '3' }).status, 3);
    assert.equal(run(['--version']).stdout.trim(), `api_maker_be ${VERSION}`);
    const information = run(['info']);
    assert.equal(information.status, 0, information.stderr);
    assert.match(information.stdout, new RegExp(`Runs here +yes : api_maker_be ${VERSION.replace(/\./g, '\\.')}`));
    // The engine as a library of an app : what the clients of every language load, next to the server.
    const [library, addon] = ENGINE_FILES[process.platform];
    assert.match(information.stdout, new RegExp(`Engine library +✔ ${library.replace(/\./g, '\\.')} {2}✔ ${addon.replace(/\./g, '\\.')}`));
    fs.rmSync(path.join(installed.folder(key), library));
    assert.match(run(['info']).stdout, new RegExp(`Engine library +✘ ${library.replace(/\./g, '\\.')}`), 'a package without it says so');
});

test('a server that npm left without its executable mode is made executable', { skip: !runsHere }, () => {
    const installed = install();
    const program = path.join(installed.folder(`${process.platform}-${process.arch}`), 'api_maker_be');
    fs.chmodSync(program, 0o644);
    const started = spawnSync(process.execPath, [installed.launcher], { cwd: emptyFolder(), encoding: 'utf8' });
    assert.equal(started.status, 0, started.stderr);
    assert.notEqual(fs.statSync(program).mode & 0o111, 0);
});

test('a SIGTERM to api-maker stops the server it started', { skip: !runsHere }, async () => {
    const installed = install();
    const child = spawn(process.execPath, [installed.launcher], { cwd: emptyFolder(), env: { ...process.env, FAKE_WAIT: '1' } });
    let output = '';
    child.stdout.on('data', (chunk) => {
        output += chunk;
        if (output.includes('READY') && !child.signalled) {
            child.signalled = true;
            child.kill('SIGTERM');
        }
    });
    const code = await new Promise((resolve) => child.on('exit', resolve));
    assert.match(output, /GOT_TERM/);
    assert.equal(code, 0);
});

test('a Mac without the sandbox package of its processor is told which package it misses', { skip: !runsHere || process.platform !== 'darwin' }, () => {
    const installed = install([`darwin-${process.arch}`]);
    const run = (args) => spawnSync(process.execPath, [installed.launcher, ...args], { cwd: emptyFolder(), encoding: 'utf8' });
    const started = run([]);
    assert.equal(started.status, 0, started.stderr);
    assert.match(started.stderr, new RegExp(`api-maker-sandbox-linux-${process.arch} is not installed`));
    assert.match(started.stdout, /^AGENT:$/m);
    const information = run(['info']);
    assert.match(information.stdout, new RegExp(`Sandbox agents +\\(${SCOPE}/api-maker-sandbox-linux-${process.arch} is not installed\\)`));
    // With it, info lists its files.
    const complete = install([`darwin-${process.arch}`, `sandbox-linux-${process.arch}`]);
    const listed = spawnSync(process.execPath, [complete.launcher, 'info'], { cwd: emptyFolder(), encoding: 'utf8' });
    assert.match(listed.stdout, new RegExp(`Sandbox agents +${fs.realpathSync(complete.folder(`sandbox-linux-${process.arch}`))}`));
    assert.match(listed.stdout, /✔ am_agent {2}✔ am_agent\.node {2}✔ libam_agent\.so/);
});

test('without the package of the platform api-maker says what to do and fails', { skip: !runsHere }, () => {
    const installed = install([]);
    const started = spawnSync(process.execPath, [installed.launcher], { cwd: emptyFolder(), encoding: 'utf8' });
    assert.equal(started.status, 1);
    assert.match(started.stderr, /is not installed/);
});

test('the verbs of a project folder go to the server program as project verbs', () => {
    const { projectArguments, PROJECT_VERBS } = install().load();
    assert.deepEqual(projectArguments('supabase', ['status', '-o', 'env']), ['project', 'supabase', 'status', '-o', 'env']);
    assert.deepEqual(projectArguments('dev', ['--dir=./api_maker']), ['project', 'dev', '--dir=./api_maker']);
    assert.deepEqual(projectArguments('project', ['start']), ['project', 'start']);
    assert.ok(PROJECT_VERBS.includes('hook'), 'api-maker hook new send-email');
    // init and start stay the ones of a server folder.
    assert.ok(!PROJECT_VERBS.includes('init'));
    assert.ok(!PROJECT_VERBS.includes('start'));
});

test('AM_ENGINE_PATH names the server program, the package not needed', () => {
    const { resolveRuntime, Told } = install([]).load();
    const folder = emptyFolder();
    const program = path.join(folder, 'api_maker_be');
    fs.writeFileSync(program, FAKE_SERVER, { mode: 0o755 });
    const runtime = resolveRuntime('linux', 'arm64', { AM_ENGINE_PATH: program });
    assert.equal(runtime.program, path.resolve(program));
    assert.equal(runtime.panel, null);
    assert.throws(() => resolveRuntime('linux', 'x64', { AM_ENGINE_PATH: path.join(folder, 'missing') }), (error) => error instanceof Told);
});

test('api-maker supabase status runs project supabase status of the server program', { skip: !runsHere }, () => {
    const folder = emptyFolder();
    const program = path.join(folder, 'api_maker_be');
    fs.writeFileSync(program, FAKE_SERVER, { mode: 0o755 });
    const installed = install([]);
    const ran = spawnSync(process.execPath, [installed.launcher, 'supabase', 'status', '-o', 'env'], {
        cwd: emptyFolder(),
        encoding: 'utf8',
        env: { PATH: process.env.PATH, AM_ENGINE_PATH: program, FAKE_EXIT: '0' },
    });
    assert.equal(ran.status, 0, ran.stderr);
    assert.match(ran.stdout, /^ARGS:project supabase status -o env$/m);
});

test('api-maker hook new runs project hook new of the server program, not a server', { skip: !runsHere }, () => {
    const program = path.join(emptyFolder(), 'api_maker_be');
    fs.writeFileSync(program, FAKE_SERVER, { mode: 0o755 });
    const ran = spawnSync(process.execPath, [install([]).launcher, 'hook', 'new', 'send-email', '--provider=smtp'], {
        cwd: emptyFolder(),
        encoding: 'utf8',
        env: { PATH: process.env.PATH, AM_ENGINE_PATH: program, FAKE_EXIT: '0' },
    });
    assert.equal(ran.status, 0, ran.stderr);
    assert.match(ran.stdout, /^ARGS:project hook new send-email --provider=smtp$/m);
});
