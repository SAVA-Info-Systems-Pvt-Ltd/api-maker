/* eslint-disable */
// The card "Upload a bundle" of Deploy API Maker (src/app/modules/utility/deploy-api-maker) : a bundle of a release is
// about 120 MB, more than the 100 MB the card took, and more than one request of the panel should carry (every request
// is sealed whole in the browser and read whole by the server, within five minutes). The card sends it in pieces of
// 4 MiB, a request each, then asks for the deployment of the pieces (`self_update.rs` of the server). What the
// servers have already is not sent again.
//
//   node --test tests/
//
// The component is the real one, its TypeScript transpiled here ; the services it is given are stand-ins which keep
// what they were sent. The template is read with the compiler of Angular.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const crypto = require('node:crypto');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PAGE = path.join(ROOT, 'src/app/modules/utility/deploy-api-maker/deploy-api-maker.c');
const MIB = 1024 * 1024;

/** An enum of the panel : each name is its own value. */
const named = new Proxy({}, { get: (target, name) => name });

function load(file) {
    const source = `${file}.ts`;
    const { outputText } = ts.transpileModule(fs.readFileSync(source, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, experimentalDecorators: true, useDefineForClassFields: false },
        fileName: source,
    });
    const module = { exports: {} };
    const decorator = () => target => target;
    const ask = id => {
        if (id === '@angular/core') return { Component: decorator, ViewChild: () => () => undefined };
        if (id.endsWith('/schema-types/types')) return { EDeployAPIMakerEventType: named, EDeployAPIMakerStage: named };
        if (id.endsWith('/environments/environment')) return { environment: { VERSION: '4.0.0-beta.3', BE_HOST_PORT: 'http://server' } };
        if (id.endsWith('/EThemeType')) return { EThemeType: named };
        if (id.endsWith('/secure-crypto')) return { sha256: bytes => new Uint8Array(crypto.createHash('sha256').update(bytes).digest()) };
        return {};
    };
    // The page makes its deployId with the `crypto` of the window.
    const window = { crypto: globalThis.crypto, location: { reload: () => undefined } };
    new Function('module', 'exports', 'require', 'window', outputText)(module, module.exports, ask, window);
    return module.exports;
}

const { DeployApiMakerC } = load(PAGE);

/** A request of the panel which failed, as Angular throws it. */
function failed(status, message) {
    return Object.assign(new Error(message), { status, error: { success: false, errors: [{ message }] } });
}

/**
 * The page with stand-ins for its services. `answer(piece, attempt)` says what the server does with a piece : nothing
 * (it keeps it), or an error it throws. The deployment itself answers `deployed`.
 */
function page({ answer = () => undefined, deployed = { success: true, data: [{ serverId: 'a', deployedVersion: '4.0.0-beta.4' }] }, kept = [] } = {}) {
    const sent = { pieces: [], deployments: [], questions: [], errors: [], sleeps: [], succeeded: [], attempts: new Map() };
    const instanceS = {
        async deployAPIMakerPiece(form, deployId) {
            const piece = Number(form.get('piece'));
            const attempt = (sent.attempts.get(piece) || 0) + 1;
            sent.attempts.set(piece, attempt);
            const file = form.get('files');
            sent.pieces.push({
                deployId,
                fields: { deployId: form.get('deployId'), bundleId: form.get('bundleId'), piece: form.get('piece'), pieces: form.get('pieces') },
                name: file.name,
                bytes: Buffer.from(await file.arrayBuffer()),
                attempt,
            });
            const thrown = answer(piece, attempt);
            if (thrown) throw thrown;
            return { success: true, data: { piece } };
        },
        async deployAPIMakerAPICall(body) {
            if (body.askKept) {
                sent.questions.push(body);
                if (kept instanceof Error) throw kept;
                return { success: true, data: { kept } };
            }
            sent.deployments.push(body);
            return deployed;
        },
        async sleep(ms) {
            sent.sleeps.push(ms);
        },
        getAllNativeProcessLogs: () => ({ toPromise: async () => ({ data: [] }) }),
    };
    const ns = {
        showError: message => sent.errors.push(message),
        showErrorFromResponse: (error, message) => sent.errors.push(message),
        showInfo: () => undefined,
        showSuccess: () => undefined,
    };
    const generalS = { setNewTitle: () => undefined, unsubscribe: () => undefined };
    const component = new DeployApiMakerC(instanceS, ns, generalS, {}, {}, {}, {}, {}, { markForCheck: () => undefined });
    component.newDeployId();
    component.bundleUpload = {
        uploading: false,
        progress: 0,
        cleared: false,
        clear() {
            this.cleared = true;
        },
    };
    // What comes after a deployment (a restart, a wait for the servers, a reload) is not this test's.
    component.onDeploySucceeded = async data => {
        sent.succeeded.push(data);
    };
    return { component, sent };
}

/** A bundle of `size` bytes whose every byte says where it is. */
function bundle(size, name = 'sava-info-systems-api-maker-linux-x64-4.0.0-beta.4.tgz') {
    const bytes = Buffer.alloc(size);
    for (let at = 0; at < size; at++) bytes[at] = at % 251;
    return { file: new File([bytes], name), bytes };
}

test('a bundle of more than 100 MB is taken : the card says 512 MB, as the server', () => {
    const { component } = page();
    assert.equal(component.maxBundleBytes, 512 * MIB);
    assert.equal(component.maxBundleMB, 512);
    assert.ok(126_793_933 < component.maxBundleBytes, 'the linux-x64 package of 4.0.0-beta.4');
});

test('a bundle goes in pieces of 4 MiB, a few at a time, all named by the file, then its deployment is asked for', async () => {
    const { component, sent } = page();
    const { file, bytes } = bundle(10 * MIB + 5);
    const deployId = component.deployId;
    await component.uploadBundle({ files: [file] });
    component.ngOnDestroy();

    assert.deepEqual(sent.errors, []);
    const pieces = [...sent.pieces].sort((a, b) => Number(a.fields.piece) - Number(b.fields.piece));
    const bundleId = pieces[0].fields.bundleId;
    assert.match(bundleId, /^[0-9a-f]{40}$/, 'what the server takes as a name : 8 to 64 letters, digits and hyphens');
    assert.deepEqual(pieces.map(piece => piece.fields), [0, 1, 2].map(piece => ({ deployId, bundleId, piece: String(piece), pieces: '3' })));
    assert.deepEqual(pieces.map(piece => piece.bytes.length), [4 * MIB, 4 * MIB, 2 * MIB + 5]);
    assert.ok(pieces.every(piece => piece.deployId === deployId && piece.name === file.name));
    assert.ok(Buffer.concat(pieces.map(piece => piece.bytes)).equals(bytes), 'the pieces are the file');
    // Then the deployment of the pieces : how many, and how many bytes the server has to find.
    assert.deepEqual(sent.deployments, [{ deployId, bundleId, uploadedPieces: 3, uploadedBytes: 10 * MIB + 5 }]);
    // Before them : which pieces of this file the servers have.
    assert.deepEqual(sent.questions, [{ deployId, bundleId, askKept: true, uploadedPieces: 3, uploadedBytes: 10 * MIB + 5 }]);
    assert.deepEqual(sent.succeeded, [[{ serverId: 'a', deployedVersion: '4.0.0-beta.4' }]]);
    assert.ok(component.bundleUpload.cleared, 'the card is emptied once the bundle is deployed');
    assert.equal(component.overallPercent >= 40, true, 'the upload owns the first 40% of the bar');
    // The console says it (its lines are rendered a moment later, in bursts).
    const lines = [...component.deployLines, ...component.pendingLines].map(line => line.text);
    assert.ok(lines.includes(`Uploaded ${file.name} : 10.0 MB in 3 piece(s)`), lines.join('\n'));
});

test('what the servers have of the file is not sent again : an upload goes on where it stopped', async () => {
    const { component, sent } = page({ kept: [0, 2] });
    const { file } = bundle(13 * MIB);
    await component.uploadBundle({ files: [file] });
    component.ngOnDestroy();
    assert.deepEqual(sent.pieces.map(piece => piece.fields.piece), ['1', '3'], 'only the pieces which are missing');
    assert.deepEqual(sent.deployments.map(body => [body.uploadedPieces, body.uploadedBytes]), [[4, 13 * MIB]]);
    const lines = [...component.deployLines, ...component.pendingLines].map(line => line.text);
    assert.ok(lines.includes('2 of them were on the servers already, and were not sent again.'), lines.join('\n'));
});

test('every piece kept : nothing goes, the deployment is asked for at once', async () => {
    const { component, sent } = page({ kept: [0, 1] });
    await component.uploadBundle({ files: [bundle(5 * MIB).file] });
    component.ngOnDestroy();
    assert.deepEqual(sent.pieces, []);
    assert.equal(sent.deployments.length, 1);
});

test('a server which does not answer the question gets every piece', async () => {
    const { component, sent } = page({ kept: failed(400, 'Please provide tar file or tarPath.') });
    await component.uploadBundle({ files: [bundle(5 * MIB).file] });
    component.ngOnDestroy();
    assert.equal(sent.pieces.length, 2);
    assert.equal(sent.deployments.length, 1);
    assert.deepEqual(sent.errors, []);
});

test('the same file finds its pieces under the same name, a bundle built again is another one', async () => {
    const bytes = Buffer.alloc(MIB, 1);
    const idOf = async lastModified => {
        const { component, sent } = page();
        await component.uploadBundle({ files: [new File([bytes], 'bundle.tgz', { lastModified })] });
        component.ngOnDestroy();
        return sent.questions[0].bundleId;
    };
    assert.equal(await idOf(1000), await idOf(1000));
    assert.notEqual(await idOf(1000), await idOf(2000));
});

test('the bar and the line above it say how far the upload is, how fast and how long it takes', async t => {
    t.mock.timers.enable({ apis: ['setInterval', 'Date'] });
    const { component } = page();
    let onPiece;
    component.instanceS.deployAPIMakerPiece = () => new Promise(resolve => {
        onPiece = resolve;
    });
    component.instanceS.deployAPIMakerAPICall = () => new Promise(() => undefined);
    component.beginRun('x');
    component.bundleStartedAt = Date.now();
    t.mock.timers.tick(2000);
    component.onBundleProgress(8 * MIB, 40 * MIB);
    assert.equal(component.subHeadline, 'Uploading bundle — 20% (8.0 MB of 40.0 MB) · 4.0 MB/s · 8s left');
    assert.equal(component.overallPercent, 8);
    component.onBundleProgress(40 * MIB, 40 * MIB);
    assert.equal(component.subHeadline, 'Upload complete, waiting for the servers…');
    assert.equal(component.overallPercent, 40);
    assert.equal(onPiece, undefined);
    component.ngOnDestroy();
});

test('the pieces which come through quickly make room for more, a slow connection goes down to two', () => {
    const { component } = page();
    component.piecesAtOnce = 4;
    component.pacePieces(100);
    assert.equal(component.piecesAtOnce, 5);
    component.pacePieces(100);
    component.pacePieces(100);
    assert.equal(component.piecesAtOnce, 6, 'what a browser opens to one server');
    component.pacePieces(8000);
    assert.equal(component.piecesAtOnce, 6, 'neither quick nor slow');
    for (let times = 0; times < 6; times++) component.pacePieces(20_000);
    assert.equal(component.piecesAtOnce, 2);
});

test('the whole package of a release : 31 pieces, at most 6 on their way at once', async () => {
    let onTheWay = 0;
    let most = 0;
    const { component, sent } = page({
        answer: () => undefined,
    });
    const original = component.instanceS.deployAPIMakerPiece;
    component.instanceS.deployAPIMakerPiece = async (form, deployId) => {
        onTheWay++;
        most = Math.max(most, onTheWay);
        await new Promise(resolve => setImmediate(resolve));
        try {
            return await original(form, deployId);
        } finally {
            onTheWay--;
        }
    };
    const { file } = bundle(126_793_933);
    await component.uploadBundle({ files: [file] });
    component.ngOnDestroy();
    assert.equal(sent.pieces.length, 31);
    assert.equal(most, 6);
    assert.deepEqual(sent.deployments.map(body => [body.uploadedPieces, body.uploadedBytes]), [[31, 126_793_933]]);
});

test('a piece whose request fails on the way is sent again ; the upload goes on', async () => {
    const { component, sent } = page({
        answer: (piece, attempt) => (piece === 1 && attempt < 3 ? failed(attempt === 1 ? 0 : 503, 'busy') : undefined),
    });
    const { file } = bundle(9 * MIB);
    await component.uploadBundle({ files: [file] });
    component.ngOnDestroy();
    assert.equal(sent.attempts.get(1), 3);
    assert.deepEqual(sent.sleeps, [1000, 2000]);
    assert.equal(sent.deployments.length, 1);
    assert.equal(sent.succeeded.length, 1);
});

test('a piece the server refuses ends the upload : no deployment is asked for, the reason is said, Upload can send it again', async () => {
    const refusal = 'A piece of a bundle has 4194304 bytes at most : piece 1 has more.';
    const { component, sent } = page({ answer: piece => (piece === 1 ? failed(400, refusal) : undefined) });
    const { file } = bundle(60 * MIB);
    const deployId = component.deployId;
    await component.uploadBundle({ files: [file] });
    component.ngOnDestroy();
    assert.equal(sent.attempts.get(1), 1, 'a refusal is not sent again');
    // The pieces already on their way end ; no other one starts : 15 pieces, a handful sent.
    assert.ok(sent.pieces.length <= 8, `the upload stops at the refusal : ${sent.pieces.length} of 15 pieces sent`);
    assert.deepEqual(sent.deployments, []);
    assert.equal(component.phase, 'FAILED');
    assert.equal(component.resultMessage, 'The bundle could not be uploaded');
    assert.equal(component.resultError, refusal);
    assert.deepEqual(sent.errors, [`The bundle could not be uploaded : ${refusal}`]);
    assert.equal(component.bundleUpload.uploading, false);
    assert.equal(component.bundleUpload.cleared, false, 'the bundle stays selected');
    assert.notEqual(component.deployId, deployId, 'a new attempt has a deployment of its own');
    assert.equal(component.loading.grid, false);
});

test('a connection which stays down gives up after 4 tries', async () => {
    const { component, sent } = page({ answer: () => failed(0, 'Failed to fetch') });
    const { file } = bundle(MIB);
    await component.uploadBundle({ files: [file] });
    component.ngOnDestroy();
    assert.equal(sent.attempts.get(0), 4);
    assert.equal(component.phase, 'FAILED');
    assert.deepEqual(sent.deployments, []);
});

test('a deployment the servers refuse is said : the bundle stays selected', async () => {
    const { component, sent } = page({ deployed: { success: true, data: [{ serverId: 'a', error: { message: 'The package is built for x64, this server is arm64 : it was not installed.' } }] } });
    const { file } = bundle(MIB);
    await component.uploadBundle({ files: [file] });
    component.ngOnDestroy();
    assert.equal(component.phase, 'FAILED');
    assert.equal(component.resultError, 'The package is built for x64, this server is arm64 : it was not installed.');
    assert.deepEqual(sent.succeeded, []);
    assert.equal(component.bundleUpload.cleared, false);
});

test('an empty file is no bundle', async () => {
    const { component, sent } = page();
    await component.uploadBundle({ files: [new File([], 'empty.tgz')] });
    component.ngOnDestroy();
    assert.deepEqual(sent.errors, ['empty.tgz is empty.']);
    assert.equal(component.started, false);
    assert.deepEqual(sent.pieces, []);
});

test('while the bundle is on its way the page does not say the websocket is down ; once it is there, it may', async t => {
    t.mock.timers.enable({ apis: ['setInterval', 'Date'] });
    let release;
    const held = new Promise(resolve => {
        release = resolve;
    });
    const { component } = page();
    const original = component.instanceS.deployAPIMakerPiece;
    component.instanceS.deployAPIMakerPiece = async (form, deployId) => {
        await held;
        return original(form, deployId);
    };
    let deploy;
    component.instanceS.deployAPIMakerAPICall = body => (body.askKept
        ? Promise.resolve({ success: true, data: { kept: [] } })
        : new Promise(resolve => {
            deploy = resolve;
        }));
    const uploading = component.uploadBundle({ files: [bundle(MIB).file] });
    t.mock.timers.tick(60_000);
    assert.equal(component.liveFeedMissing, false, 'a minute of upload : the servers have nothing to say yet');
    release();
    while (!deploy) await new Promise(resolve => setImmediate(resolve));
    t.mock.timers.tick(25_000);
    assert.equal(component.liveFeedMissing, true, 'the bundle is there and no server said anything');
    deploy({ success: true, data: [{ serverId: 'a' }] });
    await uploading;
    component.ngOnDestroy();
});

/** Every element of a template, inside the ones of `*ngIf` and the others. */
function* elements(nodes) {
    for (const node of nodes || []) {
        if (node.name !== undefined && node.outputs) yield node;
        yield* elements(node.children);
    }
}

test('the card sends the bundle itself : no upload of PrimeNG, no 100 MB', async () => {
    const { parseTemplate } = await import('@angular/compiler');
    const file = `${PAGE}.html`;
    const template = fs.readFileSync(file, 'utf8');
    const parsed = parseTemplate(template, file);
    assert.deepEqual(parsed.errors || [], []);
    const upload = [...elements(parsed.nodes)].find(element => element.name === 'p-fileUpload');
    assert.ok(upload, 'the card has its p-fileUpload');
    const input = name => upload.inputs.find(bound => bound.name === name);
    assert.equal(input('customUpload').value.source.trim(), 'true');
    assert.equal(input('maxFileSize').value.source.trim(), 'maxBundleBytes');
    assert.equal(input('url'), undefined, 'no url : PrimeNG does not post the file whole');
    assert.equal(upload.attributes.find(attribute => attribute.name === 'maxFileSize'), undefined);
    const handler = upload.outputs.find(output => output.name === 'uploadHandler');
    assert.ok(handler && handler.handler.source.includes('uploadBundle($event)'));
    assert.ok(upload.references.some(reference => reference.name === 'bundleUpload'));
    assert.ok(!template.includes('100&nbsp;MB') && template.includes('Max size {{ maxBundleMB }}&nbsp;MB'));
});

