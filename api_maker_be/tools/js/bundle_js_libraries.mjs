// Writes the JavaScript libraries the program am_tools runs with QuickJS (the server starts it when a page asks for one),
// bundled and compressed with Brotli, for crates/am-tools :
//
//   quicktype.js.br  quicktype-core : the models of a JSON value in 20 languages (POST /api/sites/mock/get-model-from-json)
//   postman.js.br    postman-code-generators with postman-collection and qs : a request as code in 37 languages
//                    (POST /api/sites/postman/language-list and /get-snippet)
//   versions.json    the version of every library bundled
//
// The packages are the ones of tools/package.json (`npm install` in tools/ once), esbuild among them. What the
// libraries ask of Node.js : `path` (only `path.sep`), `url` (`URL`, `parse`), and what node-fetch loads (quicktype
// reads no URL here) ; the rest (TextEncoder, crypto, timers) is in crates/am-tools/assets/prelude.js.
//
//   node tools/js/bundle_js_libraries.mjs
//
// AM_BUNDLE_LIST=<folder> also writes there, for each bundle, the packages it is made of with their versions
// (`<name>.packages.txt`) and the bundle as it is before it is compressed (`<name>.js`) : what to look at when a
// bundle is no longer the one which is kept.
import fs from 'node:fs';
import path from 'node:path';
import zlib from 'node:zlib';
import { createRequire } from 'node:module';

const here = path.dirname(new URL(import.meta.url).pathname);
const out = path.resolve(here, '../../crates/am-tools/assets');
const require = createRequire(import.meta.url);
const esbuild = require('esbuild');

// What the pages do with the libraries, as functions QuickJS calls.
const entries = {
    quicktype: `
        const { quicktype, InputData, jsonInputForTargetLanguage, defaultTargetLanguages } = require('quicktype-core');
        // A language by the name the page shows it by (\`TypeScript\`, \`C#\`) : since its version 24 quicktype-core
        // knows a language only by the names it gives it itself (\`typescript\`, \`cs\`), which are taken as they are.
        function named(language) {
            const shown = defaultTargetLanguages.find(target => target.displayName === language);
            return shown ? shown.name : language;
        }
        // QuickTypeUtils.generateInterfaceFromJson(language, className, jsonObj)
        globalThis.__amLibrary = {
            async model(language, className, jsonObj) {
                const lang = named(language);
                const jsonInput = jsonInputForTargetLanguage(lang);
                await jsonInput.addSource({ name: className, samples: [JSON.stringify(jsonObj)] });
                const inputData = new InputData();
                inputData.addInput(jsonInput);
                const made = await quicktype({ inputData, lang, rendererOptions: { 'just-types': 'true' } });
                return made.lines;
            },
        };
    `,
    postman: `
        if (typeof globalThis.URL === 'undefined') globalThis.URL = require('whatwg-url').URL;
        const codegen = require('postman-code-generators');
        const sdk = require('postman-collection');
        const qs = require('qs');
        // PostmanCGUtils.getLanguageList : one row per variant of a language.
        function languageList() {
            const newArr = [];
            for (const item of codegen.getLanguageList()) {
                for (const variant of item.variants) {
                    const newItem = { ...item };
                    newItem.variant = variant.key;
                    newItem.label = newItem.label + ' - ' + newItem.variant;
                    newArr.push(newItem);
                    delete newItem.variants;
                }
            }
            return newArr;
        }
        function getDefaultOptions() {
            return { indentCount: 4, indentType: 'Space', trimRequestBody: true, followRedirect: true };
        }
        // PostmanCGUtils.getSnippet
        function getSnippet(language, variant, tempOptions, url, queryParams, method, header, body, bodyMode) {
            return new Promise((resolve, reject) => {
                try {
                    const tempBody = { mode: bodyMode, [bodyMode]: bodyMode === 'raw' ? JSON.stringify(body) : body };
                    if (tempBody.mode === 'raw') {
                        tempBody.options = { raw: { language: 'json' } };
                        header['Content-Type'] = 'application/json';
                    }
                    for (const key in header) header[key] = header[key].toString();
                    const request = new sdk.Request({ url, method, header, body: tempBody });
                    // A request without query params gets none : PostmanCGUtils added "?=null" to its URL (an empty
                    // string is one param without a name), the snippets of Node.js still do.
                    const query = qs.stringify(queryParams || {});
                    if (query) request.addQueryParams(query);
                    codegen.convert(language, variant, request, tempOptions, function (error, snippet) {
                        if (error) reject(error);
                        else resolve(snippet);
                    });
                } catch (e) {
                    reject(e);
                }
            });
        }
        // PostmanCGUtils.getSampleForNodeJs
        async function snippet(payloadBody) {
            const language = payloadBody.key;
            const variant = payloadBody.variant;
            if (!language || !variant) return '';
            const tempOptions = payloadBody.options || getDefaultOptions();
            return await getSnippet(language, variant, tempOptions, payloadBody.url, payloadBody.queryParams, payloadBody.method,
                payloadBody.header, payloadBody.body, payloadBody.bodyMode);
        }
        globalThis.__amLibrary = { languageList, snippet };
    `,
};

// Node.js names the libraries ask for : what they use of them.
const nodeNames = {
    path: `module.exports = { sep: '/', delimiter: ':' };`,
    url: `module.exports = { URL: globalThis.URL, parse: require('url-parse-shim') };`,
    // url.parse is only a fallback of a URL the WHATWG parser refused (csharp-restsharp) : refused here too.
    'url-parse-shim': `module.exports = function () { throw new TypeError('Invalid URL'); };`,
    // node-fetch, which quicktype loads to read samples from URLs : the samples here are given, nothing is fetched.
    http: `module.exports = {};`,
    https: `module.exports = {};`,
    zlib: `module.exports = {};`,
    stream: `class Stream {} Stream.Readable = class Readable extends Stream {}; Stream.PassThrough = class PassThrough extends Stream {}; module.exports = Stream;`,
    // postman-collection : what it loads for what a snippet never does. The values of its variables by chance
    // (`{{$randomCity}}` : `@faker-js/faker`, which it names as it is loaded, and nobody asks for here), and the
    // character sets of the answers of requests (`iconv-lite` : a snippet has a request alone). They were 0.8 of the
    // 2 MB of the bundle, and that faker has a known flaw (GHSA : `helpers.fake`).
    '@faker-js/faker/locale/en': `const nothing = new Proxy(function () {}, { get: (_, name) => (typeof name === 'symbol' ? undefined : nothing), apply: () => '' }); module.exports = nothing;`,
    'iconv-lite': `module.exports = { encodingExists: () => false, decode() { throw new Error('No answer of a request is read here.'); }, encode() { throw new Error('No answer of a request is read here.'); } };`,
};
const shims = {
    name: 'node-names',
    setup(build) {
        build.onResolve({ filter: /^(path|url|url-parse-shim|http|https|zlib|stream|@faker-js\/faker\/locale\/en|iconv-lite)$/ }, args => ({ path: args.path, namespace: 'node-names' }));
        build.onLoad({ filter: /.*/, namespace: 'node-names' }, args => ({ contents: nodeNames[args.path], loader: 'js' }));
    },
};

/** Writes what a bundle is made of : every package with its version, and the files of this repository. */
function listed(folder, name, metafile, code) {
    const parts = new Set();
    for (const input of Object.keys(metafile.inputs)) {
        const at = input.lastIndexOf('node_modules/');
        if (at < 0) {
            parts.add(`(source) ${input}`);
            continue;
        }
        const rest = input.slice(at + 'node_modules/'.length).split('/');
        const packageName = rest[0].startsWith('@') ? `${rest[0]}/${rest[1]}` : rest[0];
        const manifest = path.resolve(input.slice(0, at + 'node_modules/'.length) + packageName, 'package.json');
        let version = '?';
        try {
            version = JSON.parse(fs.readFileSync(manifest, 'utf8')).version;
        } catch {
            // A folder inside a package which is no package of its own.
        }
        parts.add(`${packageName}@${version}`);
    }
    fs.mkdirSync(folder, { recursive: true });
    fs.writeFileSync(path.join(folder, `${name}.packages.txt`), `${[...parts].sort().join('\n')}\n`);
    fs.writeFileSync(path.join(folder, `${name}.js`), code);
}

const compress = data => zlib.brotliCompressSync(data, { params: { [zlib.constants.BROTLI_PARAM_QUALITY]: 11, [zlib.constants.BROTLI_PARAM_LGWIN]: 24 } });
const versions = {};
for (const name of ['quicktype-core', 'postman-code-generators', 'postman-collection', 'qs', 'whatwg-url']) {
    versions[name] = require(`${name}/package.json`).version;
}
for (const [name, contents] of Object.entries(entries)) {
    const made = await esbuild.build({
        stdin: { contents, resolveDir: here, loader: 'js' },
        bundle: true,
        platform: 'browser',
        format: 'iife',
        target: 'es2020',
        minify: true,
        keepNames: true,
        legalComments: 'none',
        write: false,
        metafile: true,
        logLevel: 'error',
        plugins: [shims],
        // What Node.js loads of a package : its `main`.
        mainFields: ['main'],
    });
    const code = made.outputFiles[0].contents;
    if (process.env.AM_BUNDLE_LIST) listed(process.env.AM_BUNDLE_LIST, name, made.metafile, code);
    fs.writeFileSync(path.join(out, `${name}.js.br`), compress(code));
    console.log(`${name} : ${(code.length / 1024).toFixed(0)} kB → ${name}.js.br`);
}
fs.writeFileSync(path.join(out, 'versions.json'), `${JSON.stringify(versions, null, 4)}\n`);
console.log(versions);
