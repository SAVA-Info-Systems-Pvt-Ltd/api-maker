#!/usr/bin/env node
'use strict';
// `api-maker` : starts API Maker v4 for the system and the processor of this machine.
//
// npm installs this package with the one package of its platform (`optionalDependencies` : each platform package says
// its `os` and `cpu`, npm takes the one that matches) : the server `api_maker_be`, the agents of its sandboxes and the
// admin panel. This file finds that package and starts its server in the current folder, with what the server can not
// find by itself :
// - the admin panel of the package (`am__adminPanel__folder`), unless the settings already name one ;
// - on macOS and Windows, the agents of the sandboxes : the sandboxes are Linux containers, so their agents are the
//   ones of the sandbox package of the same processor (`-sandbox-linux-<arch>` : the launcher am_agent and the four
//   agent libraries of Linux, nothing of the server), which npm installs next to the one of the machine
//   (`AM_SANDBOX_AGENT`, `AM_SANDBOX_CORE`). The agents for code which runs on the Mac or the Windows machine itself are
//   next to its server.
// The package of the platform also holds the engine as a library of an app (`libam_engine` and its addon of Node-API,
// `am_engine.node`, next to the server) : the clients of every language load it into the app's own process, this
// command never does.
//
// No dependency : only Node.js (18 or newer) itself. Built into the package by scripts/release/release.sh, tested by
// scripts/release/npm/test/api-maker.test.js.

const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const { spawn, spawnSync } = require('node:child_process');

const ROOT = path.join(__dirname, '..');
const PKG = JSON.parse(fs.readFileSync(path.join(ROOT, 'package.json'), 'utf8'));
const [SCOPE, BASE] = PKG.name.split('/');

/** The platforms a package is built for, as `<process.platform>-<process.arch>`. */
const PLATFORMS = ['linux-x64', 'linux-arm64', 'darwin-arm64', 'darwin-x64', 'win32-x64'];
const PROGRAM = 'api_maker_be';
/** The program of the sandboxes and the two agent libraries, as a sandbox package (and a Linux package) delivers them. */
const SANDBOX_FILES = ['am_agent', 'am_agent.node', 'libam_agent.so'];
/** The agent libraries for code which runs on a Mac itself, next to its server. */
const MAC_FILES = ['libam_napi.dylib', 'libam_ffi.dylib'];
/** The agent libraries for code which runs on a Windows machine itself, next to its server. */
const WINDOWS_FILES = ['am_napi.dll', 'am_ffi.dll'];
/** The engine as a library of an app and its addon of Node-API, next to the server of each system. */
const ENGINE_FILES = {
    linux: ['libam_engine.so', 'am_engine.node'],
    darwin: ['libam_engine.dylib', 'am_engine.node'],
    win32: ['am_engine.dll', 'am_engine.node'],
};

const DEFAULTS = { port: 48246, panelPort: 4626, redisPort: 6379 };
const REDIS_IMAGE = 'redis:7.0.5-alpine';

/** An error that is told to the person as it is, without a stack. */
class Told extends Error {}

// ───────────────────────────────────────────── the platform

/** `linux-x64`… for this machine, `null` where no package is built. */
function platformKey(platform = process.platform, arch = process.arch) {
    const key = `${platform}-${arch}`;
    return PLATFORMS.includes(key) ? key : null;
}

/** The npm package of a platform : `@sava-info-systems/api-maker-linux-x64`. */
function packageOf(key) {
    return `${SCOPE}/${BASE}-${key}`;
}

/** The file of the server in the package of a system : `api_maker_be.exe` on Windows. */
function programOf(platform) {
    return platform === 'win32' ? `${PROGRAM}.exe` : PROGRAM;
}

/**
 * Whether the sandboxes of a platform take their agents from the sandbox package of its processor : a Mac and Windows
 * run them as Linux containers.
 */
function sandboxesFromLinux(key) {
    return !key.startsWith('linux-');
}

/**
 * The sandbox package of a processor : what the sandboxes of a Mac and of Windows run, the launcher am_agent and the
 * agent libraries of Linux alone (`@sava-info-systems/api-maker-sandbox-linux-arm64`).
 */
function sandboxPackageOf(arch) {
    return packageOf(`sandbox-linux-${arch}`);
}

/** The folder npm installed a package in, as Node.js finds it from this package, `null` when it is not installed. */
function folderOf(name, from = ROOT) {
    try {
        return path.dirname(require.resolve(`${name}/package.json`, { paths: [from] }));
    } catch {
        return null;
    }
}

function readVersion(folder) {
    try {
        return fs.readFileSync(path.join(folder, 'VERSION'), 'utf8').trim();
    } catch {
        return null;
    }
}

function unsupported(platform = process.platform, arch = process.arch) {
    const lines = [`API Maker v4 is not built for ${platform}-${arch}.`, `It runs on ${PLATFORMS.join(', ')}.`];
    if (platform === 'win32') {
        lines.push('On Windows, install it inside WSL 2 (Ubuntu) : https://learn.microsoft.com/windows/wsl/install');
    }
    return lines.join('\n');
}

/**
 * What runs on this machine : the folder of its server, the folder of the agents of its sandboxes (the same one on
 * Linux, the sandbox package of the same processor on a Mac and on Windows) and the admin panel. Throws a `Told` error
 * when the package of the platform is not there.
 */
function resolveRuntime(platform = process.platform, arch = process.arch, env = process.env) {
    // AM_ENGINE_PATH : a server named by the person (a build of the sources, another package) wins over the package.
    const named = env.AM_ENGINE_PATH;
    if (named) {
        if (!fs.existsSync(named)) throw new Told(`AM_ENGINE_PATH names ${named}, which is not there.`);
        const server = path.dirname(path.resolve(named));
        const panel = path.join(server, 'admin-panel');
        return {
            key: platformKey(platform, arch),
            name: 'AM_ENGINE_PATH',
            server,
            program: path.resolve(named),
            sandboxes: server,
            panel: fs.existsSync(path.join(panel, 'index.html')) ? panel : null,
            version: readVersion(server),
        };
    }
    const key = platformKey(platform, arch);
    if (!key) throw new Told(unsupported(platform, arch));
    const name = packageOf(key);
    const server = folderOf(name);
    if (!server) {
        throw new Told(
            `${name} is not installed : it holds API Maker for this machine.\n` +
                'npm installs it with this package unless optional dependencies are left out (--omit=optional, ' +
                `--no-optional). Install again : npm install -g ${PKG.name}`,
        );
    }
    const program = path.join(server, programOf(platform));
    if (!fs.existsSync(program)) throw new Told(`${name} has no ${programOf(platform)} (${server}) : install it again.`);
    // On a Mac and on Windows, the sandbox package ; the Linux package holds the same files besides its server, and is
    // taken when it is the one installed (a package of Linux installed by hand).
    const sandboxes = sandboxesFromLinux(key) ? folderOf(sandboxPackageOf(arch)) || folderOf(packageOf(`linux-${arch}`)) : server;
    const panel =
        [server, sandboxes]
            .filter(Boolean)
            .map((folder) => path.join(folder, 'admin-panel'))
            .find((folder) => fs.existsSync(path.join(folder, 'index.html'))) || null;
    return { key, name, server, program, sandboxes, panel, version: readVersion(server) };
}

// ───────────────────────────────────────────── the settings the person gave

/** The arguments of the server by name, as it reads them (`--name=value`, a bare `--name` is true). */
function argumentsByName(args) {
    const named = new Map();
    for (const argument of args) {
        const at = argument.indexOf('=');
        const name = (at < 0 ? argument : argument.slice(0, at)).replace(/^-+/, '');
        named.set(name, at < 0 ? true : argument.slice(at + 1));
    }
    return named;
}

/** The `.env` file the server reads : `--envPath`, else `.env` of `--appRoot` (the current folder by default). */
function envFileOf(args, cwd = process.cwd()) {
    const named = argumentsByName(args);
    const envPath = named.get('envPath');
    if (typeof envPath === 'string' && envPath) return path.resolve(cwd, envPath);
    const appRoot = named.get('appRoot');
    return path.join(typeof appRoot === 'string' && appRoot ? path.resolve(cwd, appRoot) : cwd, '.env');
}

/** Whether the text of a `.env` file sets one of these names (to anything, empty included). */
function envFileSets(text, names) {
    return names.some((name) =>
        new RegExp(`^\\s*(?:export\\s+)?${name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*=`, 'm').test(text),
    );
}

/**
 * Whether the person set a setting already : on the command line (`arguments`), in the environment, or in the `.env`
 * file the server reads (`envNames`). What they set is never replaced.
 */
function isSet({ argNames, envNames }, args, env, envText) {
    const named = argumentsByName(args);
    return (
        argNames.some((name) => named.has(name)) ||
        envNames.some((name) => env[name] !== undefined) ||
        envFileSets(envText, envNames)
    );
}

const PANEL_SETTING = { argNames: ['am.adminPanel.folder', 'am__adminPanel__folder'], envNames: ['am__adminPanel__folder'] };
const AGENT_SETTING = { argNames: ['sandboxAgent'], envNames: ['AM_SANDBOX_AGENT'] };
const CORE_SETTING = { argNames: ['sandboxCore'], envNames: ['AM_SANDBOX_CORE'] };

/** The environment the server starts with : the one of this process, with what the package adds. */
function environmentFor(runtime, args, env = process.env, cwd = process.cwd()) {
    const out = { ...env };
    let envText = '';
    try {
        envText = fs.readFileSync(envFileOf(args, cwd), 'utf8');
    } catch {
        // No .env : the settings come from the environment and the arguments.
    }
    if (sandboxesFromLinux(runtime.key) && runtime.sandboxes) {
        const agent = path.join(runtime.sandboxes, 'am_agent');
        if (fs.existsSync(agent) && !isSet(AGENT_SETTING, args, env, envText)) out.AM_SANDBOX_AGENT = agent;
        if (fs.existsSync(path.join(runtime.sandboxes, 'am_agent.node')) && !isSet(CORE_SETTING, args, env, envText)) {
            out.AM_SANDBOX_CORE = runtime.sandboxes;
        }
    }
    if (runtime.panel && !isSet(PANEL_SETTING, args, env, envText)) out.am__adminPanel__folder = runtime.panel;
    return out;
}

// ───────────────────────────────────────────── start

/** npm keeps the modes of the files of a package, a copy made another way may not : the programs are made executable. */
function ensureExecutable(file) {
    // Windows runs a program by its name (.exe) : files have no executable mode there.
    if (process.platform === 'win32') return;
    try {
        const mode = fs.statSync(file).mode;
        if ((mode & 0o111) === 0) fs.chmodSync(file, mode | 0o755);
    } catch {
        // Read only (a global install of root) : the start says so if it can not run.
    }
}

function start(args) {
    const runtime = resolveRuntime();
    ensureExecutable(runtime.program);
    if (sandboxesFromLinux(runtime.key) && !runtime.sandboxes) {
        process.stderr.write(
            `⚠️  ${sandboxPackageOf(process.arch)} is not installed : the sandboxes have no agent of their own, so ` +
                'API Maker answers what their code asks of g.sys itself. Install again to get it.\n',
        );
    }
    run(runtime, args, environmentFor(runtime, args));
}

/**
 * The verbs of a project folder (`api_maker/`) the server program does itself (`api_maker_be project <verb>`) : the
 * ones made for Supabase projects under `supabase`. `init` and `start` stay the ones of a server folder.
 */
const PROJECT_VERBS = ['project', 'supabase', 'dev', 'stop', 'status', 'attach', 'doctor', 'logs', 'hook', 'hooks'];

/** The arguments of the server program for a project verb : `supabase status -o env` -> `project supabase status -o env`. */
function projectArguments(command, rest) {
    return command === 'project' ? ['project', ...rest] : ['project', command, ...rest];
}

function project(command, rest) {
    const runtime = resolveRuntime();
    ensureExecutable(runtime.program);
    run(runtime, projectArguments(command, rest), environmentFor(runtime, rest));
}

/** Runs the server program with its arguments, its signals given to it, and ends as it ends. */
function run(runtime, args, env) {
    const child = spawn(runtime.program, args, { stdio: 'inherit', env });
    // The signals a terminal or a service manager sends this process go to the server ; it stops on its own. Windows
    // has no signals : Ctrl+C reaches the server itself, through the console both share, and a `kill` of Node.js would
    // end it at once, whatever the signal. There this process only waits for the server to end.
    for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
        process.on(signal, () => {
            if (process.platform === 'win32') return;
            if (child.exitCode === null && child.signalCode === null) child.kill(signal);
        });
    }
    child.on('error', (error) => {
        process.stderr.write(`❌  ${runtime.program} could not be started : ${error.message}\n`);
        process.exit(1);
    });
    child.on('exit', (code, signal) => {
        if (signal) {
            process.removeAllListeners(signal);
            process.kill(process.pid, signal);
            return;
        }
        process.exit(code === null ? 1 : code);
    });
}

// ───────────────────────────────────────────── init

/** Characters at random, as the installer makes its secrets : letters, digits and `_`. */
function randomText(length) {
    const alphabet = 'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789_';
    let text = '';
    while (text.length < length) {
        for (const byte of crypto.randomBytes(length)) {
            // 252 = 4 × 63 : no letter is more likely than another.
            if (byte < 252 && text.length < length) text += alphabet[byte % alphabet.length];
        }
    }
    return text;
}

function portOption(named, name, fallback) {
    const value = named.get(name);
    if (value === undefined) return fallback;
    const port = Number(value);
    if (!Number.isInteger(port) || port < 1 || port > 65535) throw new Told(`--${name} is a port (1 to 65535), not '${value}'.`);
    return port;
}

/** The `.env` of a new installation on this machine : new secrets, its data in SQLite inside API Maker (no database to
 *  run), and a Redis of this machine. */
function envText({ port, panelPort, redisPort }) {
    return `# The settings of API Maker v4, written by \`api-maker init\`. A setting is its path in the "am" block, with "__"
# between the names (am__logs__enableLogs=false is am.logs.enableLogs). Every setting :
# https://docs.apimaker.dev/v4/docs/am-resources/api-maker-configurations.html

# Where the admin panel (and the browsers of your users) reach API Maker : its web sockets too, ws:// or wss://.
BE_HOST_PORT="http://__ip_address__:${port}"

am__serverName=server1
am__port=${port} # the APIs and the web sockets
am__adminPanel__port=${panelPort} # the admin panel (\`api-maker\` serves the one of its package)

# API Maker's own data : SQLite inside API Maker, files in data/ of this folder (keep them : they are the data).
# https://docs.apimaker.dev/v4/docs/features/where-api-maker-keeps-its-data.html
am__dataStore="sqlite:data/api_maker.db"
am__logs__dataStore="sqlite:data/api_maker_logs.db"
am__redisInternal='{"nodes": [{port:${redisPort}, host:"127.0.0.1", pass: ""}]}'

# Three secrets of this installation. Keep them : what API Maker encrypts can only be read with them.
am__passCommunication="${randomText(20)}"
am__passJWT="${randomText(32)}"
am__passDBEncryptDecrypt="${randomText(32)}" # 👈 32 characters : the data of the databases and of the git repositories is encrypted with it.
`;
}

function writeSecretFile(file, text) {
    fs.writeFileSync(file, text, { mode: 0o600 });
    try {
        fs.chmodSync(file, 0o600);
    } catch {
        // A file system without modes.
    }
}

function docker(args, options = {}) {
    return spawnSync('docker', args, { encoding: 'utf8', ...options });
}

function sleep(milliseconds) {
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, milliseconds);
}

function waitFor(what, test, seconds) {
    const until = Date.now() + seconds * 1000;
    while (Date.now() < until) {
        if (test()) return;
        sleep(1000);
    }
    throw new Told(`${what} did not answer within ${seconds} seconds.`);
}

/** A container of Docker by name : `running`, `stopped`, or `null` when there is none. */
function containerState(name) {
    const found = docker(['ps', '-a', '--filter', `name=^/${name}$`, '--format', '{{.State}}']);
    const state = (found.stdout || '').trim();
    if (!state) return null;
    return state === 'running' ? 'running' : 'stopped';
}

function ensureContainer(name, runArgs) {
    const state = containerState(name);
    if (state === 'running') return `${name} runs already`;
    const done = state === 'stopped' ? docker(['start', name]) : docker(['run', '-d', '--name', name, ...runArgs]);
    if (done.status !== 0) throw new Told(`Docker could not start ${name} :\n${(done.stderr || done.stdout || '').trim()}`);
    return state === 'stopped' ? `${name} started again` : `${name} started`;
}

/** Redis in Docker, on a port of this machine only. */
function startDatabases({ redisPort }) {
    const info = docker(['info', '--format', '{{.ServerVersion}}']);
    if (info.error || info.status !== 0) {
        throw new Told('Docker does not answer : start Docker (Docker Desktop, OrbStack, or the docker service) and run this again.');
    }
    const redis = `api_maker_redis_${redisPort}`;
    say(`🔶  ${ensureContainer(redis, ['--restart', 'unless-stopped', '-p', `127.0.0.1:${redisPort}:6379`, REDIS_IMAGE])}`);
    waitFor('Redis', () => (docker(['exec', redis, 'redis-cli', 'ping']).stdout || '').trim() === 'PONG', 30);
    say(`✅  Redis on 127.0.0.1:${redisPort}`);
}

function init(args, cwd = process.cwd()) {
    const named = argumentsByName(args);
    const known = new Set(['force', 'docker', 'port', 'panel_port', 'redis_port']);
    for (const name of named.keys()) {
        if (!known.has(name)) throw new Told(`api-maker init : unknown option --${name} (api-maker help).`);
    }
    const ports = {
        port: portOption(named, 'port', DEFAULTS.port),
        panelPort: portOption(named, 'panel_port', DEFAULTS.panelPort),
        redisPort: portOption(named, 'redis_port', DEFAULTS.redisPort),
    };
    const force = named.get('force') === true;
    const envFile = path.join(cwd, '.env');
    if (fs.existsSync(envFile) && !force) {
        say(`👉  ${envFile} is there already : it is kept (--force writes a new one, with new secrets).`);
    } else {
        writeSecretFile(envFile, envText(ports));
        say(`✅  Settings written : ${envFile}`);
    }
    if (named.get('docker') === true) startDatabases(ports);
    say('');
    say(`API Maker keeps its data in SQLite inside it : ${path.join(cwd, 'data')} (made at its first start). No database to run.`);
    if (named.get('docker') !== true) {
        say('API Maker needs a Redis, as the .env names it. In Docker :');
        say(`  docker run -d --name api_maker_redis_${ports.redisPort} -p 127.0.0.1:${ports.redisPort}:6379 ${REDIS_IMAGE}`);
        say('(or run `api-maker init --docker`, which does it)');
        say('');
    }
    say('Start API Maker in this folder :  api-maker');
    say(`The admin panel :                 http://localhost:${ports.panelPort}`);
}

// ───────────────────────────────────────────── info, help

function info() {
    const key = platformKey();
    say(`${PKG.name} ${PKG.version}`);
    say(`Machine           ${process.platform}-${process.arch}${key ? '' : ' (no build for it)'}`);
    say(`Node.js           ${process.version}`);
    if (!key) {
        say('');
        say(unsupported());
        return;
    }
    const runtime = resolveRuntime();
    say(`Package           ${runtime.name} ${runtime.version || '?'}${runtime.version && runtime.version !== PKG.version ? `  ⚠️  not ${PKG.version}` : ''}`);
    say(`Server            ${runtime.program}`);
    say(`Admin panel       ${runtime.panel || '(none)'}`);
    const files = (folder, names) => names.map((name) => `${fs.existsSync(path.join(folder, name)) ? '✔' : '✘'} ${name}`).join('  ');
    say(`Sandbox agents    ${runtime.sandboxes ? `${runtime.sandboxes}\n                  ${files(runtime.sandboxes, SANDBOX_FILES)}` : `(${sandboxPackageOf(process.arch)} is not installed)`}`);
    if (runtime.key.startsWith('darwin-')) say(`Mac agents        ${files(runtime.server, MAC_FILES)}`);
    if (runtime.key.startsWith('win32-')) say(`Windows agents    ${files(runtime.server, WINDOWS_FILES)}`);
    say(`Engine library    ${files(runtime.server, ENGINE_FILES[runtime.key.split('-')[0]])}`);
    const version = spawnSync(runtime.program, ['--version'], { encoding: 'utf8' });
    say(`Runs here         ${version.status === 0 ? `yes : ${version.stdout.trim()}` : `no : ${(version.stderr || version.error?.message || '').trim()}`}`);
}

function help() {
    say(`api-maker : API Maker v4 (${PKG.version}) for this machine.

  api-maker [server options]      Start API Maker in the current folder (.env and uploads/ are there).
                                  Every option of the server works, e.g. api-maker --am.port=5000
  api-maker init [options]        Write a .env with new secrets : API Maker's data in SQLite inside API Maker (data/ of
                                  this folder, no database to run), and a Redis of this machine.
      --docker                      start Redis in Docker
      --port=${DEFAULTS.port} --panel_port=${DEFAULTS.panelPort} --redis_port=${DEFAULTS.redisPort}
      --force                       replace an existing .env
  api-maker info                  The version, the platform and the files API Maker runs from.

A project folder (api_maker/ beside the app) :
  api-maker dev                   Run the engine of the project in the foreground.
  api-maker project start | stop  Run it in the background, stop it.
  api-maker status | attach | logs | doctor
  api-maker hook new send-email   The mails of sign-in go out with your own provider (--provider=resend, smtp…) ; send-sms too.
  api-maker supabase <verb>       The commands made for Supabase projects : put api-maker in front of a Supabase
                                  command (api-maker supabase status -o env, api-maker supabase gen types typescript).
  api-maker project --help        Every verb of a project.
  AM_ENGINE_PATH=<api_maker_be>   Run another server program than the package's.
  api-maker --version             The version of the server.
  api-maker help                  This help, then the options of the server.

Documentation : https://docs.apimaker.dev`);
    if (!platformKey()) return;
    try {
        const runtime = resolveRuntime();
        const server = spawnSync(runtime.program, ['--help'], { encoding: 'utf8' });
        if (server.status === 0) say(`\nThe server :\n${server.stdout.trimEnd()}`);
    } catch {
        // The package of the platform is missing : `api-maker info` says so.
    }
}

function say(line) {
    process.stdout.write(`${line}\n`);
}

function main(argv) {
    const [command, ...rest] = argv;
    switch (command) {
        case 'init':
            return init(rest);
        case 'info':
            return info();
        case 'help':
        case '-h':
        case '--help':
            return help();
        case 'start':
            return start(rest);
        default:
            if (PROJECT_VERBS.includes(command)) return project(command, rest);
            return start(argv);
    }
}

if (require.main === module) {
    try {
        main(process.argv.slice(2));
    } catch (error) {
        if (!(error instanceof Told)) throw error;
        process.stderr.write(`❌  ${error.message}\n`);
        process.exit(1);
    }
}

module.exports = {
    PLATFORMS,
    PROJECT_VERBS,
    projectArguments,
    platformKey,
    packageOf,
    sandboxPackageOf,
    folderOf,
    resolveRuntime,
    argumentsByName,
    envFileOf,
    envFileSets,
    environmentFor,
    envText,
    randomText,
    init,
    Told,
};
