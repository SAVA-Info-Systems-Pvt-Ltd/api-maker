/* eslint-disable */
// A new version of the engine (`GET /instances/settings/engine-version`) : the quiet chip of the top bar and the dot on
// Upgrade Engine of the dashboard. Only a newer version marks anything ; an error, an older server or a server without
// internet marks nothing and says nothing.
//
//   node --test tests/deploy/engine-update.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { load, ROOT } = require('../support/loader');

const { EngineUpdateS, updateOf, updateTipOf, ENGINE_UPDATE_ROUTE } = load('src/app/services/utils/engine-update.s.ts', {
    '../../../environments/environment': { environment: { BE_HOST_PORT_SITES: 'http://server/api/sites' } },
});

/** The service, its server saying `said` (or failing with it). */
function service(said) {
    const asked = [];
    const http = {
        get: (url) => {
            asked.push(url);
            return { toPromise: () => (said instanceof Error ? Promise.reject(said) : Promise.resolve(said)) };
        },
    };
    return { it: new EngineUpdateS(http), asked };
}

test('only a newer version is an update', () => {
    assert.deepEqual(updateOf({ current: '4.5.0', latest: '4.6.0', newer: true }), { current: '4.5.0', latest: '4.6.0' });
    assert.equal(updateOf({ current: '4.6.0', latest: '4.6.0', newer: false }), null);
    assert.equal(updateOf({ current: '4.5.0', newer: false }), null, 'npm could not be reached');
    assert.equal(updateOf(null), null);
    assert.equal(updateOf(undefined), null);
});

test('the tooltip says both versions in short words', () => {
    assert.equal(updateTipOf({ current: '4.5.0', latest: '4.6.0' }), 'Version 4.6.0 is available. This server runs 4.5.0. Upgrade when it suits you.');
});

test('a newer version marks Upgrade Engine, and no other page', async () => {
    const { it, asked } = service({ success: true, data: { current: '4.5.0', latest: '4.6.0', newer: true } });
    await it.check();
    assert.deepEqual(asked, ['http://server/api/sites/instances/settings/engine-version']);
    assert.deepEqual(it.update, { current: '4.5.0', latest: '4.6.0' });
    assert.equal(ENGINE_UPDATE_ROUTE, '/utility/deploy-api-maker');
    assert.equal(it.marks('/utility/deploy-api-maker'), true);
    assert.equal(it.marks('/utility/sandbox-settings/main'), false);
    assert.equal(it.marks(undefined), false);
    assert.match(it.tip, /^Version 4\.6\.0 is available/);
});

test('the same version, an error or an older server : no mark, no words', async () => {
    for (const said of [
        { success: true, data: { current: '4.6.0', latest: '4.6.0', newer: false } },
        { success: false, errors: [{ message: 'no' }] },
        Object.assign(new Error('Not Found'), { status: 404 }),
    ]) {
        const { it } = service(said);
        it.update = { current: '1.0.0', latest: '9.0.0' };
        await it.check();
        assert.equal(it.update, null, JSON.stringify(said));
        assert.equal(it.marks('/utility/deploy-api-maker'), false);
        assert.equal(it.tip, '');
    }
});

test('the check starts once, however often the top bar refreshes', () => {
    const { it, asked } = service({ success: true, data: { current: '4.5.0', newer: false } });
    it.start();
    it.start();
    it.start();
    assert.equal(asked.length, 1);
    it.stop();
});

test('the chip and the dot are quiet : no animation, no message', () => {
    const header = fs.readFileSync(path.join(ROOT, 'src/app/shared/c/header/header.c.scss'), 'utf8');
    const dashboard = fs.readFileSync(path.join(ROOT, 'src/app/modules/dashboard/am-welcome/am-welcome.c.scss'), 'utf8');
    const block = (css, name) => css.slice(css.indexOf(`${name} {`), css.indexOf('\n}\n', css.indexOf(`${name} {`)));
    for (const [css, name] of [[header, '.hdr-update'], [header, '.hdr-dot'], [dashboard, '.dash-dot']]) {
        assert.ok(css.includes(`${name} {`), name);
        assert.doesNotMatch(block(css, name), /animation/, `${name} never moves`);
    }
    const service = fs.readFileSync(path.join(ROOT, 'src/app/services/utils/engine-update.s.ts'), 'utf8');
    assert.doesNotMatch(service, /showError|showInfo|showSuccess|NotificationCS/, 'it never says anything by itself');
});
