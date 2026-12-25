/**
 * The bodies of sheet 54_SEPARATE_SANDBOXES : custom APIs whose code runs in the sandboxes of a group
 * (`separateSandboxSettings`), on the machine of the server (`runOnNativeProcess`), in every language.
 */
import * as mongodb from 'mongodb';

/** The settings of a custom API of the sheet, in TypeScript : a POST API open to the token of the API user, with more settings. */
function settingsTs(name: string, more: string) {
    return `
        import * as T from 'types';
        let customApi: T.ICustomApiSettingsTypes = <any>{
            name: '${name}',
            label: '${name}',
            path: '/${name}',
            enableCaching: false,
            requestMethod: T.ERequestMethod.POST,
            apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,
            authProviders: [],
            ${more}
        };module.exports = customApi;`;
}

/**
 * A Dockerfile of a group which leaves a file named after the group in the image, after everything API Maker puts there :
 * the steps before it are the ones of every image of the runtime, which the machine may have built already.
 */
function marked(group: string) {
    return `FROM {{AM_BASE_IMAGE}}\\n{{AM_PACKAGES}}\\n{{AM_RUNNER}}\\nRUN echo ${group} > /opt/am-group`;
}

/** TypeScript which says where it runs : the runtime, the file of the Dockerfile of its group, the packages it finds, its process. */
const PROBE = `
    import * as T from 'types';
    async function main(g: T.IAMGlobal) {
        const fs = require('fs');
        const read = (path: string) => { try { return fs.readFileSync(path, 'utf8').trim(); } catch (e) { return null; } };
        const load = (name: string) => { try { return typeof require(name); } catch (e) { return null; } };
        const versions: any = process.versions;
        // Deno asks before its code reaches out of itself : the name of the error when it may not.
        const tried = async (what: () => any) => { try { await what(); return 'done'; } catch (e) { return e.name; } };
        return {
            bun: versions.bun || null,
            deno: versions.deno || null,
            // (Nothing listens on that port of the sandbox : a fetch which is let through is a TypeError.)
            ...(versions.deno ? { reaches: await tried(() => fetch('http://127.0.0.1:59999')), starts: await tried(() => new (globalThis as any).Deno.Command('echo').output()) } : {}),
            node: versions.node || null,
            marker: read('/opt/am-group'),
            isOdd: load('is-odd'),
            leftPad: load('left-pad'),
            moment: load('moment'),
            inSandbox: process.env.IS_INSIDE_SANDBOX === 'true',
            pid: process.pid,
            hookPid: (g.req.body || {}).hookPid || null,
        };
    }
    module.exports = main;
`;

/** A hook before the code of an API : it says the process it ran in. */
const HOOK = `
    import * as T from 'types';
    async function main(g: T.IAMGlobal) {
        g.req.body.hookPid = process.pid;
    }
    module.exports = main;
`;

class Body11 {
    /** A custom API in TypeScript with these separate sandbox settings (`separate`, TypeScript) and more settings. */
    api(name: string, separate: string, more: string = '') {
        return {
            apiDocs: '',
            functionBasicInfo: settingsTs(name, `${more}\n            separateSandboxSettings: ${separate},`),
            functionCode: PROBE,
            codeLanguage: 'typescript',
        };
    }

    /** The custom API on Bun of the group `sep_reports` : its version of Bun, a package, a sandbox count, its Dockerfile. */
    bunReports() {
        return this.api(
            'sep_bun_reports',
            `{ enableSeparateSandboxForThis: 'sep_reports', runtime: 'bun', version: '1', sandboxCount: 1, packages: { sandboxPackages: [{ name: 'is-odd', version: '3.0.1' }] }, dockerFileOfSandbox: '${marked('sep_reports')}' }`,
        );
    }

    /** A second custom API of the group `sep_reports`, which names only the group and a package, with a hook in its version. */
    bunReportsMore() {
        const api: any = this.api(
            'sep_bun_more',
            `{ enableSeparateSandboxForThis: 'sep_reports', packages: { sandboxPackages: [{ name: 'left-pad', version: '1.3.0' }] } }`,
        );
        api.versions = [{
            version: '-1', name: 'Original', apiCodeStr: PROBE, isActive: true,
            // A hook as the panel sends it : with an id of its own.
            preHooks: [{ _id: new mongodb.ObjectId().toHexString(), name: 'where', isActive: true, hookCode: HOOK }],
            postHooks: [],
        }];
        return api;
    }

    /** A custom API on Deno, in no group, which tries what its sandbox may forbid, and says each answer or the name of its error. */
    denoWhichReaches() {
        return {
            apiDocs: '',
            functionBasicInfo: settingsTs('sep_deno_reaches', ''),
            functionCode: `
                import * as T from 'types';
                async function main(g: T.IAMGlobal) {
                    const Deno: any = (globalThis as any).Deno;
                    const tried = async (what: () => any) => { try { return await what(); } catch (error) { return error.name; } };
                    return {
                        version: Deno.version.deno.split('.')[0],
                        server: await tried(async () => (await fetch('http://host.docker.internal:48246/ping')).status),
                        elsewhere: await tried(async () => (await fetch('http://127.0.0.1:59999')).status),
                        program: await tried(async () => new TextDecoder().decode((await new Deno.Command('echo', { args: ['ran'] }).output()).stdout).trim()),
                        variable: await tried(() => process.env.IS_INSIDE_SANDBOX || 'none'),
                        rows: await tried(async () => typeof (await g.sys.cache.getKey('sep_no_such_key'))),
                    };
                }
                module.exports = main;
            `,
            codeLanguage: 'typescript',
            codeRuntime: 'deno',
        };
    }

    /** The settings of an account with a version for Deno, and what its code may do there. */
    withDeno(settings: any, permissions: any) {
        const changed = JSON.parse(JSON.stringify(settings || {}));
        changed.sandbox = changed.sandbox || {};
        changed.sandbox.environments = changed.sandbox.environments || {};
        const javascript = changed.sandbox.environments.javascript = changed.sandbox.environments.javascript || { runtime: 'node', packages: [] };
        javascript.runtimes = { ...(javascript.runtimes || {}), deno: { version: '2.9.9', permissions } };
        return changed;
    }
}

export default new Body11();
