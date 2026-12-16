/* eslint-disable */
// The Database Installer : what its service asks the server, what the install dialog checks before it sends, the tile of
// the dashboard and its icons, and the way in from the Add Instance dialog (a new database and its instance in one click).
//
//   node --test tests/database-installer/database-installer.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { load, ROOT } = require('../support/loader');

const ENVIRONMENT = { 'src/environments/environment': { environment: { BE_HOST_PORT_SITES: 'http://be/api/sites' } } };
const service = load('src/app/services/models/db-installer.s.ts', ENVIRONMENT);
const read = (relative) => fs.readFileSync(path.join(ROOT, relative), 'utf8');

/** A HttpClient which keeps what it was asked, and answers `data`. */
function http(data = {}) {
    const asked = [];
    return {
        asked,
        post(url, body) {
            asked.push({ url, body });
            return { toPromise: async () => ({ success: true, data }) };
        },
    };
}

test('the engines are the ones of the instance types, with their logos', () => {
    assert.equal(service.engineOfInstanceType('POSTGRE_SQL_DB'), 'postgresql');
    assert.equal(service.engineOfInstanceType('MONGO_DB'), 'mongodb');
    assert.equal(service.engineOfInstanceType('MYSQL_DB'), 'mysql');
    assert.equal(service.engineOfInstanceType('MARIA_DB'), 'mariadb');
    assert.equal(service.engineOfInstanceType('NO_SUCH_DB'), undefined, 'a kind the installer does not install');
    for (const engine of ['mongodb', 'postgresql', 'mysql', 'mariadb']) {
        const logo = service.engineLogo(engine);
        assert.ok(fs.existsSync(path.join(ROOT, 'src', logo.replace('./', ''))), logo);
    }
    assert.equal(service.engineName([{ id: 'mysql', name: 'MySQL' }], 'mysql'), 'MySQL');
    assert.equal(service.engineName([], 'mysql'), 'mysql');
});

test('the state of Docker reads as a tone of the kit', () => {
    assert.equal(service.stateTone('running'), 'on');
    assert.equal(service.stateTone('exited'), 'off');
    assert.equal(service.stateTone('restarting'), 'warn');
    assert.equal(service.stateTone('dead'), 'danger');
    assert.equal(service.isRunning({ state: 'running' }), true);
    assert.equal(service.isRunning({ state: 'exited' }), false);
    assert.equal(service.isJobRunning({ state: 'running' }), true);
    assert.equal(service.isJobRunning({ state: 'failed' }), false);
});

test('the service asks the page of the account, the root user under root', async () => {
    const client = http({ job: { id: 'j1' } });
    const auth = { path: 'shop', getUserPath() { return this.path; } };
    const s = new service.DbInstallerS(client, auth);
    await s.install({ engine: 'postgresql', version: '17', name: 'shop_db', port: 5433, server: 's1', attach: true });
    assert.equal(client.asked[0].url, 'http://be/api/sites/database-installer/shop/install');
    assert.deepEqual(client.asked[0].body.engine, 'postgresql');
    const db = { server: 's1', container: 'db_shop_db' };
    await s.remove(db, true, false);
    assert.deepEqual(client.asked[1], { url: 'http://be/api/sites/database-installer/shop/remove', body: { server: 's1', container: 'db_shop_db', deleteData: true, removeInstance: false } });
    await s.action(db, 'restart');
    assert.deepEqual(client.asked[2].body, { server: 's1', container: 'db_shop_db', action: 'restart' });
    auth.path = '';
    await s.catalog();
    assert.equal(client.asked[3].url, 'http://be/api/sites/database-installer/root/catalog');
});

test('the install dialog says what keeps it from being sent', () => {
    const dialog = load('src/app/shared/c/db-install-dialog/db-install-dialog.c.ts', { 'src/app/services/models/db-installer.s': service });
    const c = new dialog.DbInstallDialogC({}, {}, {});
    c.server = { id: 's1', name: 'One', docker: true };
    c.form = { engine: 'postgresql', version: '17', name: 'shop', port: 5433, username: 'postgres', password: 'Abcdefgh23456789Jkmnpqrs', database: 'app_db', reach: 'local', attach: true };
    assert.equal(c.problem, '');
    assert.match(Object.assign(c, { form: { ...c.form, name: '1shop' } }).problem, /name/);
    c.form.name = 'shop';
    c.form.port = 80;
    assert.match(c.problem, /port/);
    c.form.port = 5433;
    c.form.password = 'short';
    assert.match(c.problem, /password/);
    c.form.password = 'Abcdefgh23456789Jkmnpqrs';
    c.form.database = 'app-db';
    assert.match(c.problem, /database/);
    c.form.database = 'app_db';
    c.server = { id: 's2', name: 'Two', docker: false, error: 'Docker does not answer on this server.' };
    assert.equal(c.problem, 'Docker does not answer on this server.');
    c.newPassword();
    assert.match(c.form.password, /^[A-Za-z0-9]{24}$/);
});

test('the install dialog offers the default data with the instance, switched on', async () => {
    const dialog = load('src/app/shared/c/db-install-dialog/db-install-dialog.c.ts', { 'src/app/services/models/db-installer.s': service });
    const asked = [];
    const dbS = {
        suggest: async () => ({ data: { engine: 'mysql', version: '8.4', name: 'shop', port: 3307, username: 'root', password: 'Abcdefgh23456789Jkmnpqrs', database: 'app_db', reach: 'local', attach: true } }),
        install: async (request) => { asked.push(request); return { data: { job: { id: 'j1', steps: [] } } }; },
    };
    const c = new dialog.DbInstallDialogC(dbS, {}, {});
    c.catalog = { canAttach: true };
    c.engine = { id: 'mysql', name: 'MySQL' };
    c.server = { id: 's1', name: 'One', docker: true };
    c.poll = () => {};
    await c.suggest();
    assert.equal(c.form.defaultData, true, 'the default data is asked unless the person says no');
    c.form.defaultData = false;
    await c.install();
    assert.equal(asked[0].defaultData, false);
    assert.equal(asked[0].attach, true);
    const html = read('src/app/shared/c/db-install-dialog/db-install-dialog.c.html');
    assert.match(html, /\*ngIf="canAttach && form\.attach" class="amdb-attach"/, 'only with its instance');
    assert.match(html, /Insert default data/);
});

test('MongoDB runs alone unless the person asks for a replica set', async () => {
    const dialog = load('src/app/shared/c/db-install-dialog/db-install-dialog.c.ts', { 'src/app/services/models/db-installer.s': service });
    const asked = [];
    let suggested = { engine: 'mongodb', version: '8.0', name: 'mongo', port: 27018, username: 'root', password: 'Abcdefgh23456789Jkmnpqrs', database: 'app_db', reach: 'local', attach: false, replicaSet: false };
    const dbS = {
        suggest: async () => ({ data: suggested }),
        install: async (request) => { asked.push(request); return { data: { job: { id: 'j1', steps: [] } } }; },
    };
    const c = new dialog.DbInstallDialogC(dbS, {}, {});
    c.catalog = { canAttach: false };
    c.engine = { id: 'mongodb', name: 'MongoDB' };
    c.server = { id: 's1', name: 'One', docker: true };
    c.poll = () => {};
    await c.suggest();
    assert.equal(c.form.replicaSet, false, 'off by default');
    await c.install();
    assert.equal(asked[0].replicaSet, false);
    c.form.replicaSet = true;
    await c.install();
    assert.equal(asked[1].replicaSet, true);
    // Another engine never asks for one, even with the switch left on.
    c.engine = { id: 'postgresql', name: 'PostgreSQL' };
    c.form = { ...c.form, engine: 'postgresql', replicaSet: true };
    await c.install();
    assert.equal(asked[2].replicaSet, false);
    const html = read('src/app/shared/c/db-install-dialog/db-install-dialog.c.html');
    assert.match(html, /<div \*ngIf="engine\?\.id === 'mongodb'" class="amdb-attach" \[class\.is-on\]="form\.replicaSet"/, 'MongoDB only');
    assert.match(html, /Run as a replica set/);
});

test('the dashboard has its tile in Database, with both icons', () => {
    const registry = read('src/app/modules/dashboard/am-welcome/page-registry.ts');
    const start = registry.indexOf("label: 'Database Installer'");
    const tile = registry.slice(start, registry.indexOf('label:', start + 1));
    assert.match(tile, /section: EDashSection\.DATABASE/);
    assert.match(tile, /route: '\/utility\/database-installer\/main'/);
    assert.ok(fs.existsSync(path.join(ROOT, 'src/assets/images/icons/database-installer.svg')));
    assert.ok(fs.existsSync(path.join(ROOT, 'src/assets/images/icons/database-installer-light.svg')));
    assert.match(read('common/app/pipes/theme-icon.pipe.ts'), /'database-installer'/, 'the light icon is swapped in');
    assert.match(read('src/app/modules/utility/utility.m.ts'), /path: 'database-installer'/);
});

test('the Add Instance dialog offers a new database until the first instance, and always a link to make one', () => {
    const html = read('src/app/modules/dashboard/dash-common/instances/instances-form/instances-form.c.html');
    assert.match(html, /data-test="instance-quick-db"/);
    assert.match(html, /\*ngIf="data\.mode === EFormMode\.ADD && canInstallDatabase && noInstanceYet/);
    assert.match(html, /data-test="instance-create-db"/);
    assert.match(html, /<app-db-install-dialog #dbInstall \[fromInstanceForm\]="true" \(installed\)="onDatabaseInstalled\(\$event\)">/);
    const ts = read('src/app/modules/dashboard/dash-common/instances/instances-form/instances-form.c.ts');
    assert.match(ts, /readFirstInstance/);
    assert.match(ts, /EFormAction\.SAVED/);
});
