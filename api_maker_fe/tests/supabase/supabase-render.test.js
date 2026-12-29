/* eslint-disable */
// The Supabase section of a project's account (src/app/modules/supabase) : its home of tiles, a page which shows what the
// project has, and the page Mail. Drawn by Angular itself in jsdom, with stand-ins of its services.
//
//   node --test tests/supabase/supabase-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, words } = require('../render/angular');

let testing;
let found;
let parts;
let stands;
let current = null;

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

test.before(async () => {
    ({ testing } = await angular());
    found = await modules(
        '@angular/platform-browser', '@angular/platform-browser/animations', '@angular/router', '@angular/router/testing',
        'primeng/api', 'primeng/table', 'primeng/progressspinner', 'primeng/tooltip', 'primeng/checkbox', 'primeng/dropdown', 'rxjs',
    );
    stands = {
        SupabaseS: class SupabaseS {},
        GeneralCS: class GeneralCS {},
        NotificationCS: class NotificationCS {},
        AuthCS: class AuthCS {},
    };
    const stand = {
        '../../../services/models/supabase.s': { SupabaseS: stands.SupabaseS },
        'common/app/services/general-c.s': { GeneralCS: stands.GeneralCS },
        'common/app/services/notification-c.s': { NotificationCS: stands.NotificationCS },
        'common/app/services/auth-c.s': { AuthCS: stands.AuthCS },
    };
    const cache = new Map();
    parts = {
        ...load('src/app/modules/supabase/sb-home-c/sb-home.c.ts', found, stand, cache),
        ...load('src/app/modules/supabase/sb-page-c/sb-page.c.ts', found, stand, cache),
        ...load('src/app/modules/supabase/sb-mail-c/sb-mail.c.ts', found, stand, cache),
        ...load('src/app/modules/supabase/sb-graphql-c/sb-graphql.c.ts', found, stand, cache),
        ...load('src/app/modules/supabase/sb-queues-c/sb-queues.c.ts', found, stand, cache),
        ...load('src/app/modules/utility/sandbox-settings/help-tip-c/help-tip.c.ts', found, stand, cache),
    };
    class ThemeIconPipe {
        transform(path) {
            return path;
        }
    }
    found['@angular/core'].Pipe({ name: 'themeIcon' })(ThemeIconPipe);
    parts.ThemeIconPipe = ThemeIconPipe;
});

/** Draws a component with the answers its routes give, by route name. */
async function draw(component, answers, { page = 'overview', confirmAll = true } = {}) {
    const { of } = found['rxjs'];
    const asked = [];
    const told = [];
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        imports: [
            found['@angular/common'].CommonModule, found['@angular/forms'].FormsModule, found['@angular/platform-browser/animations'].NoopAnimationsModule,
            found['@angular/router/testing'].RouterTestingModule, found['primeng/table'].TableModule, found['primeng/progressspinner'].ProgressSpinnerModule,
            found['primeng/tooltip'].TooltipModule, found['primeng/checkbox'].CheckboxModule, found['primeng/dropdown'].DropdownModule,
        ],
        declarations: [component, parts.ThemeIconPipe, parts.HelpTipC],
        providers: [
            { provide: stands.SupabaseS, useValue: { call: async (route, body) => {
                asked.push([route, JSON.parse(JSON.stringify(body ?? {}))]);
                const answer = typeof answers[route] === 'function' ? answers[route](body) : answers[route];
                if (answer instanceof Error) throw answer;
                return { success: true, data: JSON.parse(JSON.stringify(answer ?? {})) };
            } } },
            { provide: stands.GeneralCS, useValue: { setNewTitle() {} } },
            { provide: stands.NotificationCS, useValue: { showSuccess: (m) => told.push(['success', m]), showError: (m) => told.push(['error', m]) } },
            { provide: stands.AuthCS, useValue: { gUser: { email: 'dev@team.test' }, getUserPath: () => 'team' } },
            { provide: found['@angular/router'].ActivatedRoute, useValue: { paramMap: of(found['@angular/router'].convertToParamMap({ page })) } },
            { provide: found['primeng/api'].ConfirmationService, useValue: { confirm: (asking) => confirmAll && asking.accept() } },
        ],
    });
    const fixture = testing.TestBed.createComponent(component);
    fixture.detectChanges();
    await settle(fixture);
    const element = fixture.nativeElement;
    const at = (hook) => element.querySelector(`[data-test="${hook}"]`);
    current = { fixture, component: fixture.componentInstance, element, at, asked, told };
    return current;
}

const OVERVIEW = {
    name: 'teamboard', folder: '/apps/teamboard/api_maker', adminPath: 'team', fromSupabase: true,
    urls: { api: 'http://127.0.0.1:54321', rest: 'http://127.0.0.1:54321/rest/v1' },
    ports: { api: 54321, panel: 54323, mail: 54324 },
    keys: { anon: 'eyJanon', publishable: ['sb_publishable_x'], serviceRole: 'eyJhbGci…abcd', secret: ['sb_secret…wxyz'] },
    database: 'postgresql://postgres:••••@127.0.0.1:54322/postgres', schemas: ['public'], policies: 'native', webhooks: 'events', changes: 'logical-replication',
    files: { loadedAt: 1765800000000, saved: { CustomApis: 2 }, deleted: {}, errors: [], changes: [], watching: true },
};

test('the home shows one tile per page, and the project', async () => {
    const { element, at } = await draw(parts.SbHomeC, { overview: OVERVIEW });
    const tiles = [...element.querySelectorAll('a.sb-tile')];
    assert.equal(tiles.length, 13);
    assert.deepEqual(tiles.map((tile) => tile.getAttribute('href')).slice(0, 3), ['/supabase/overview', '/supabase/auth', '/supabase/storage']);
    assert.deepEqual(tiles.map((tile) => tile.getAttribute('href')).slice(-2), ['/supabase/graphql', '/supabase/queues']);
    assert.match(words(at('sb-tile-queues')), /^Queues Messages for your jobs, kept in the database\.$/);
    assert.match(words(at('sb-tile-mail')), /^Mail and SMS Mails and SMS of Auth\. Mailpit or your own provider\.$/);
    assert.match(words(at('sb-home-project')), /teamboard/);
    assert.match(words(at('sb-home-intro')), /http:\/\/127\.0\.0\.1:54321/);
});

test('the overview shows the addresses and the keys, the secret ones in part', async () => {
    const { at } = await draw(parts.SbPageC, { overview: OVERVIEW }, { page: 'overview' });
    assert.match(words(at('sb-page-title')), /Overview/);
    assert.match(words(at('sb-urls')), /api http:\/\/127\.0\.0\.1:54321/);
    assert.match(words(at('sb-page')), /eyJhbGci…abcd/);
    assert.match(words(at('sb-files-watching')), /Changes are read as you save/);
});

test('the page Auth lists the users, finds them, and removes one after asking', async () => {
    const auth = {
        signIn: { email: true, phone: false, anonymous: true, signup: true, emailConfirmations: true, providers: ['github'], manualLinking: false,
            passkeys: true, saml: true, totp: true, webauthn: false, siteUrl: 'http://localhost:3000', redirectUrls: [], jwtExpiry: 3600 },
        users: [
            { id: 'u1', email: 'ann@team.test', phone: '', providers: ['email', 'github'], createdAt: '2026-12-01T10:00:00Z', lastSignInAt: null, confirmed: true, banned: false, anonymous: false, sso: false },
            { id: 'u2', email: 'bob@team.test', phone: '', providers: ['email'], createdAt: '2026-12-02T10:00:00Z', lastSignInAt: null, confirmed: false, banned: false, anonymous: false, sso: false },
        ],
        total: 2, page: 0, pageSize: 100, sso: [{ id: 'p1', entityId: 'https://idp.team.test/metadata', domains: ['team.test'] }],
    };
    const { fixture, at, asked, told } = await draw(parts.SbPageC, { auth, 'auth-user-delete': { deleted: 'u2' } }, { page: 'auth' });
    assert.match(words(at('sb-sign-in')), /Email Phone Anonymous Passkeys/);
    assert.match(words(at('sb-sign-in')), /github/);
    // Sign-in with SAML : on, and its identity provider with its domains.
    assert.match(words(at('sb-sign-in')), /SSO \(SAML\)/);
    assert.match(words(at('sb-sso')), /^https:\/\/idp\.team\.test\/metadata team\.test$/);
    const rows = [...at('sb-users').querySelectorAll('tbody tr')].map(words);
    assert.equal(rows.length, 2);
    assert.match(rows[0], /^ann@team\.test email github/);
    assert.match(rows[1], /bob@team\.test Not confirmed/);
    const search = at('sb-user-search');
    search.value = 'bob';
    search.dispatchEvent(new Event('input'));
    search.dispatchEvent(new KeyboardEvent('keyup', { key: 'Enter' }));
    await settle(fixture);
    assert.deepEqual(asked.filter(([route]) => route === 'auth').pop(), ['auth', { search: 'bob', page: 0 }]);
    at('sb-user-remove-u2').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'auth-user-delete'), ['auth-user-delete', { id: 'u2' }]);
    assert.deepEqual(told, [['success', 'The user was removed.']]);
});

test('the pages of storage, the import report and shadow mode say what the project has', async () => {
    const storage = {
        buckets: [{ id: 'avatars', name: 'avatars', public: true, fileSizeLimit: null, allowedMimeTypes: null, createdAt: '', files: 3, bytes: 1536 }],
        url: 'http://127.0.0.1:54321/storage/v1',
        s3: { url: 'http://127.0.0.1:54321/storage/v1/s3', region: 'local', accessKeyId: 'abc', secretAccessKey: 'abcdefgh…wxyz' },
        transforms: true, resumable: 'http://127.0.0.1:54321/storage/v1/upload/resumable', fileSizeLimit: '50MiB',
        backend: { kind: 'folder', folder: '/app/api_maker/data/storage' },
    };
    let drawn = await draw(parts.SbPageC, { storage }, { page: 'storage' });
    assert.match(words(drawn.at('sb-buckets').querySelector('tbody tr')), /^avatars Public 3 1\.5 KB 50MiB$/);
    assert.match(words(drawn.at('sb-storage-backend')), /Folder \/app\/api_maker\/data\/storage Files of your Supabase project come over with npx api-maker supabase storage pull ?\.$/);
    current.fixture.destroy();
    current = null;
    // A bucket of S3 : its place, never its keys.
    const inS3 = { ...storage, backend: { kind: 's3', bucket: 'team-files', endpoint: 'https://s3.eu-central-1.amazonaws.com', region: 'eu-central-1', prefix: 'stub/', pathStyle: false } };
    drawn = await draw(parts.SbPageC, { storage: inS3 }, { page: 'storage' });
    assert.match(words(drawn.at('sb-storage-backend')), /^Where the files are kept Bucket team-files S3 Endpoint https:\/\/s3\.eu-central-1\.amazonaws\.com Region eu-central-1 Folder in the bucket stub\//);
    current.fixture.destroy();
    current = null;
    const report = { found: true, report: { compatibility: { percent: 96, works: 48, total: 50 },
        objects: [
            // As `reports/import.json` writes them.
            { file: 'a.sql', line: 3, object: { kind: 'table', name: 'public.tasks' }, outcome: 'kept', became: 'Applied as SQL.' },
            { file: 'a.sql', line: 5, object: { kind: 'row_level_security', table: 'public.tasks', enabled: true }, outcome: 'served', became: 'Enforced by PostgreSQL.' },
            { file: 'a.sql', line: 9, object: { kind: 'extension', name: 'pg_net' }, outcome: 'needs_look', became: 'Not served by this engine.' },
        ], auth: ['Mails : run `npx api-maker hook new send-email --provider=resend`.'], notes: ['One note.'] } };
    drawn = await draw(parts.SbPageC, { 'import-report': report }, { page: 'import-report' });
    assert.match(words(drawn.at('sb-import-percent')), /^96 % works as on Supabase$/);
    assert.match(words(drawn.at('sb-page')), /1 needs a look\./);
    assert.match(words(drawn.at('sb-import-look')), /Extension pg_net Not served by this engine\. a\.sql:9/);
    const objects = [...drawn.at('sb-import-objects').querySelectorAll('tbody tr')].map(words);
    assert.equal(objects[0], 'Table public.tasks Works Applied as SQL.');
    assert.equal(objects[1], 'Row level security public.tasks Works Enforced by PostgreSQL.');
    assert.match(objects[2], /^Extension pg_net Needs a look/);
    assert.match(words(drawn.at('sb-import-auth')), /^Mails, SMS and the hooks of Auth Mails : run npx api-maker hook new send-email --provider=resend\.$/);
    current.fixture.destroy();
    current = null;
    // The settings which do something else here, and what the app asked for in vain : told with a report and without one.
    const settings = [
        { file: 'supabase/config.toml', settings: ['auth.web3.solana.enabled'], state: 'absent', said: 'Nobody signs in with a wallet (Web3).' },
        { file: 'supabase/config.toml', settings: ['auth.colour', 'auth.taste'], state: 'unknown', said: 'API Maker does not know this setting.' },
    ];
    const unmet = [{ service: 'Storage', what: 'the field "colour" (POST /object/list/{…})', times: 3, first: 1798460000000, last: 1798460000000 }];
    drawn = await draw(parts.SbPageC, { 'import-report': { ...report, settings } }, { page: 'import-report' });
    assert.match(words(drawn.at('sb-page')), /48 of 50 objects, functions and settings\. 3 need a look\./);
    current.fixture.destroy();
    current = null;
    const none = { found: false, command: 'npx api-maker supabase import' };
    drawn = await draw(parts.SbPageC, { 'import-report': { ...none, settings, unmet }, 'unmet-clear': { ...none, settings, unmet: [] } }, { page: 'import-report' });
    const told = [...drawn.at('sb-import-settings').querySelectorAll('tbody tr')].map(words);
    assert.equal(told[0], 'auth.web3.solana.enabled supabase/config.toml Not there Nobody signs in with a wallet (Web3).');
    assert.match(told[1], /^auth\.colour auth\.taste supabase\/config\.toml Not known/);
    assert.match(words(drawn.at('sb-unmet').querySelector('tbody tr')), /^Storage the field "colour" \(POST \/object\/list\/\{…\}\) 3 /);
    drawn.at('sb-unmet-clear').click();
    await settle(drawn.fixture);
    assert.equal(drawn.at('sb-unmet'), null, 'the list is empty again');
    current.fixture.destroy();
    current = null;
    const shadow = { entries: [{ at: '2026-12-15T10:00:00Z', method: 'GET', path: '/rest/v1/tasks', query: 'select=*', status: { supabase: 200, engine: 200 }, difference: '$[0].title' }], total: 1, endpoint: 'x' };
    drawn = await draw(parts.SbPageC, { shadow, 'shadow-clear': { entries: [], total: 0, endpoint: 'x' } }, { page: 'shadow' });
    assert.match(words(drawn.at('sb-shadow').querySelector('tbody tr')), /GET \/rest\/v1\/tasks\?select=\* 200 \/ 200 \$\[0\]\.title/);
    drawn.at('sb-shadow-clear').click();
    await settle(drawn.fixture);
    assert.match(words(drawn.at('sb-shadow')), /No difference seen yet\./);
});

test('the page Policies shows the tables and the policies of PostgreSQL, which applies them', async () => {
    const native = { mode: 'native', tables: [{ schema: 'public', table: 'tasks', rls: true, forced: false }],
        policies: [{ schema: 'public', table: 'tasks', name: 'own', permissive: true, roles: ['authenticated'], command: 'SELECT', using: '(auth.uid() = user_id)', check: null }] };
    const shown = await draw(parts.SbPageC, { policies: native }, { page: 'policies' });
    assert.match(words(shown.at('sb-policy-tables')), /public\.tasks Row level security on/);
    assert.match(words(shown.at('sb-policies')), /own public\.tasks SELECT authenticated using \(auth\.uid\(\) = user_id\)/);
});

const FUNCTIONS = {
    folder: 'edge_functions',
    runtime: { version: '2.9.9', program: '/caches/api_maker/deno/2.9.9/deno', from: 'API Maker', missing: false },
    functions: [
        { name: 'hello', url: 'http://127.0.0.1:54321/functions/v1/hello', verifyJwt: false, entry: 'edge_functions/hello/index.ts', running: true, problem: null },
        { name: 'digest', url: 'http://127.0.0.1:54321/functions/v1/digest', verifyJwt: true, entry: 'edge_functions/digest/index.ts', running: false, problem: 'error: Module not found "file:///app/x.ts".' },
        { name: 'quiet', url: 'http://127.0.0.1:54321/functions/v1/quiet', verifyJwt: true, entry: null, running: false, problem: null },
    ],
    lines: [
        { at: 1765800000000, function: 'hello', error: false, text: 'first line' },
        { at: 1765800001000, function: 'digest', error: true, text: 'Module not found' },
        { at: 1765800002000, function: 'hello', error: false, text: 'second line' },
    ],
};

test('the page Edge Functions says what runs, why one does not start, and what they wrote', async () => {
    const { fixture, component, at } = await draw(parts.SbPageC, { functions: FUNCTIONS }, { page: 'functions' });
    assert.match(words(at('sb-functions-runtime')), /^They run in Deno, each in a process of its own\. \/caches\/api_maker\/deno\/2\.9\.9\/deno$/);
    const rows = [...at('sb-functions').querySelectorAll('tbody tr')].map(words);
    assert.match(rows[0], /^hello edge_functions\/hello\/index\.ts .*\/functions\/v1\/hello Running Anyone$/);
    assert.match(rows[1], /Module not found "file:\/\/\/app\/x\.ts"\. Broken Signed-in users$/);
    assert.match(rows[2], /Ready Signed-in users$/);
    const lines = () => [...at('sb-function-lines').querySelectorAll('.sb-line')].map((line) => words(line).replace(/^\S+ /, ''));
    assert.deepEqual(lines(), ['hello second line', 'digest Module not found', 'hello first line'], 'the last one first');
    assert.deepEqual(component.lineChoices.map((choice) => choice.label), ['All functions', 'hello', 'digest', 'quiet']);
    component.linesOf = 'digest';
    await settle(fixture);
    assert.deepEqual(lines(), ['digest Module not found']);
    component.linesOf = 'quiet';
    await settle(fixture);
    assert.match(words(at('sb-function-lines')), /What a function prints with console\.log shows here\./);
    current.fixture.destroy();
    current = null;
    // In a sandbox : its name once it is there, and where that is set.
    const HOME = { runIn: 'automatic', fromConfig: false, in: 'sandbox', sandbox: { name: 'AM____48246____user____41000', image: 'am/sandbox-rs:1' }, version: '2.9.9', why: null };
    const housed = await draw(parts.SbPageC, { functions: { ...FUNCTIONS, home: HOME, runtime: { version: '2.9.9', program: null, from: 'sandbox', missing: false } } }, { page: 'functions' });
    assert.match(words(housed.at('sb-functions-runtime')), /^They run in a sandbox of Deno 2\.9\.9, each in a process of its own\. AM____48246____user____41000/);
    assert.ok(housed.at('sb-functions-settings'));
    assert.equal(housed.at('sb-functions-why'), null);
    current.fixture.destroy();
    current = null;
    const alone = await draw(parts.SbPageC, { functions: { ...FUNCTIONS, home: { ...HOME, in: 'process', sandbox: null, why: 'Docker does not answer' } } }, { page: 'functions' });
    assert.match(words(alone.at('sb-functions-runtime')), /^They run in Deno, each in a process of its own\./);
    assert.match(words(alone.at('sb-functions-why')), /They have no sandbox, and run on the server itself : Docker does not answer$/);
    current.fixture.destroy();
    current = null;
    // No Deno yet, or one which can not be used.
    const later = await draw(parts.SbPageC, { functions: { ...FUNCTIONS, runtime: { version: '2.9.9', program: null, missing: true } } }, { page: 'functions' });
    assert.match(words(later.at('sb-functions-runtime')), /The engine downloads it when a function needs it\.$/);
    current.fixture.destroy();
    current = null;
    const wrong = await draw(parts.SbPageC, { functions: { ...FUNCTIONS, runtime: { problem: 'AM_DENO_PATH names /x : it is no Deno' } } }, { page: 'functions' });
    assert.match(words(wrong.at('sb-functions-runtime')), /^AM_DENO_PATH names \/x : it is no Deno$/);
});

test('the cells of its tables stay cells : the one-line class of the kit is on the cell itself', () => {
    // `.g-cell` alone is a flex box : on a `<td>` it would put the columns of a row below each other (seen in a browser).
    const styles = require('node:fs').readFileSync(require('node:path').join(__dirname, '../../src/assets/styles/grids.scss'), 'utf8');
    const [flex, cell] = [styles.indexOf('\n.g-cell {'), styles.indexOf('\ntd.g-cell {')];
    assert.ok(flex >= 0 && cell > flex, 'the rule of the cell comes after the one of the box');
    assert.match(styles.slice(cell), /^\ntd\.g-cell \{\s*display: table-cell;/);
});

test('a page the section does not have says so, and reads nothing', async () => {
    const { at, asked } = await draw(parts.SbPageC, {}, { page: 'nothing' });
    assert.match(words(at('sb-no-page')), /The section has no such page\./);
    assert.deepEqual(asked, []);
});

const SMS = { sending: 'catcher', hook: null, phoneSignIn: false, provider: null };
const MAIL = {
    sending: 'catcher', keepCopy: true, hook: null, sms: SMS, local: true,
    catcher: { url: 'http://127.0.0.1:54324', total: 1 },
    mails: [{ id: 'm1', from: { name: 'Admin', address: 'admin@email.com' }, to: ['ann@team.test'], subject: 'Confirm Your Signup', created: '2026-12-15T10:00:00Z', snippet: 'Follow this link' }],
};

test('the page Mail lists the mails Mailpit keeps, and says nobody receives them', async () => {
    const { at, asked } = await draw(parts.SbMailC, { mail: MAIL });
    assert.deepEqual(asked, [['mail', {}]]);
    assert.match(words(at('sb-mail-chip')), /^1 message$/);
    assert.match(words(at('sb-mail-state')), /^Mails stay in Mailpit, below\. Nobody receives them\.$/);
    assert.match(words(at('sb-mail-inbox')), /Mailpit 1 http:\/\/127\.0\.0\.1:54324/);
    const rows = [...at('sb-mail-list').querySelectorAll('tbody tr')].map(words);
    assert.equal(rows.length, 1);
    assert.match(rows[0], /^Confirm Your Signup Follow this link ann@team\.test from admin@email\.com/);
    assert.match(words(at('sb-mail-hook-command')), /^npx api-maker hook new send-email --provider=resend$/);
    assert.match(words(at('sb-sms-state')), /^SMS stay in Mailpit, below\./);
    assert.equal(at('sb-sms-hook-command'), null, 'nobody signs in by phone : nothing to set');
});

test('a kept mail opens in a frame where nothing runs, and as text', async () => {
    const mail = { ...MAIL.mails[0], html: '<p>Follow <a href="x">this link</a></p><script>alert(1)</script>', text: 'Follow this link' };
    const { fixture, at, asked } = await draw(parts.SbMailC, { mail: MAIL, 'mail-message': mail });
    at('sb-mail-row-m1').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'mail-message'), ['mail-message', { id: 'm1' }]);
    const frame = at('sb-mail-frame');
    assert.equal(frame.getAttribute('sandbox'), '', 'no script of a mail runs');
    assert.match(words(at('sb-mail-open')), /Confirm Your Signup/);
    assert.match(words(at('sb-mail-open')), /From Admin <admin@email\.com> to ann@team\.test/);
    [...at('sb-mail-open').querySelectorAll('[role="tab"]')].find((tab) => words(tab) === 'Text').click();
    await settle(fixture);
    assert.equal(at('sb-mail-frame'), null);
    assert.equal(words(at('sb-mail-text')), 'Follow this link');
});

test('Empty asks first, takes every mail away, and reads the list again', async () => {
    let total = 1;
    const { fixture, at, asked } = await draw(parts.SbMailC, {
        mail: () => (total ? MAIL : { ...MAIL, catcher: { url: MAIL.catcher.url, total: 0 }, mails: [] }),
        'mail-clear': () => {
            total = 0;
            return { total: 0 };
        },
    });
    at('sb-mail-clear').click();
    await settle(fixture);
    assert.deepEqual(asked.map(([route]) => route), ['mail', 'mail-clear', 'mail']);
    assert.match(words(at('sb-mail-chip')), /^0 messages$/);
    assert.match(words(at('sb-mail-list')), /Nothing yet\. Sign up in your app, and its mail or SMS shows here\./);
    assert.equal(at('sb-mail-clear').disabled, true, 'nothing left to empty');
});

test('the page Mail and SMS says how each goes out, and tests it', async () => {
    const answers = { mail: { ...MAIL, sms: { ...SMS, phoneSignIn: true, provider: 'vonage' } }, 'mail-test': { success: true, message: 'The catcher kept it : it is in the list.' } };
    const { fixture, at, asked } = await draw(parts.SbMailC, answers);
    assert.match(words(at('sb-sms-hook-command')), /--provider=vonage$/, 'the provider the settings of Supabase name');
    assert.equal(at('sb-mail-test-to').value, 'dev@team.test');
    at('sb-mail-test-send').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'mail-test'), ['mail-test', { to: 'dev@team.test' }]);
    const phone = at('sb-sms-test-to');
    phone.value = '+15550001111';
    phone.dispatchEvent(new Event('input'));
    await settle(fixture);
    at('sb-sms-test-send').click();
    await settle(fixture);
    assert.deepEqual(asked.filter(([route]) => route === 'mail-test').pop(), ['mail-test', { phone: '+15550001111' }]);
    assert.match(words(at('sb-mail-test-result')), /The catcher kept it/);
    current.fixture.destroy();
    current = null;
    // Hooks which are on : one which works, one which can not be called.
    const uri = 'http://127.0.0.1:54321/functions/v1/send-email';
    const on = await draw(parts.SbMailC, { mail: { ...MAIL, sending: 'hook', hook: { uri, problem: null }, sms: { sending: 'hook', hook: { uri: 'https://x.test/sms', problem: '[auth.hook.send_sms] has no secrets' }, phoneSignIn: true, provider: null } } });
    assert.match(words(on.at('sb-mail-hook')), /functions\/v1\/send-email$/);
    assert.match(words(on.at('sb-mail-state')), /^Your function sends the mails\. Mailpit keeps a copy\.$/);
    assert.match(words(on.at('sb-sms-state')), /\[auth\.hook\.send_sms\] has no secrets/);
    current.fixture.destroy();
    current = null;
    // On the Internet without a provider : said.
    const none = await draw(parts.SbMailC, { mail: { ...MAIL, sending: 'none', local: false, sms: { ...SMS, sending: 'none', phoneSignIn: true } } });
    assert.match(words(none.at('sb-mail-state')), /^Nothing sends the mails of this project\./);
    assert.match(words(none.at('sb-sms-state')), /Nobody can sign in by phone\./);
    assert.equal(none.at('sb-sms-test-to'), null);
});

test('an SMS Mailpit keeps opens as its text', async () => {
    const sms = { id: 's1', sms: true, from: { name: 'SMS', address: '' }, to: ['+15550001111'], subject: 'SMS to +15550001111', created: '2026-12-15T10:00:00Z', snippet: 'Your code is 123456' };
    const { fixture, at } = await draw(parts.SbMailC, { mail: { ...MAIL, mails: [sms], catcher: { url: 'http://127.0.0.1:54324', total: 1 } }, 'mail-message': { ...sms, html: '', text: 'Your code is 123456' } });
    assert.ok(at('sb-mail-row-s1').querySelector('.fa-sms'));
    at('sb-mail-row-s1').click();
    await settle(fixture);
    assert.equal(at('sb-mail-frame'), null);
    assert.equal(at('sb-mail-text').textContent, 'Your code is 123456');
});

const GRAPHQL = { installed: null, available: '1.5.11', function: true, exposed: false, url: 'http://127.0.0.1:54321/graphql/v1', schema: 'graphql_public', example: 'query {\n  __typename\n}\n' };

test('the page GraphQL turns pg_graphql on, and runs a query as the key a person picks', async () => {
    const on = { ...GRAPHQL, installed: '1.5.11', exposed: true };
    const { fixture, component, at, asked, told } = await draw(parts.SbGraphqlC, {
        graphql: GRAPHQL,
        'graphql-on': on,
        'graphql-run': (body) => body.role === 'service_role'
            ? { status: 200, body: { data: { tasksCollection: { edges: [{ node: { title: 'one' } }, { node: { title: 'two' } }] } } } }
            : { status: 200, body: { data: null, errors: [{ message: 'Unknown field' }] } },
    });
    assert.match(words(at('sb-graphql-chip')), /pg_graphql is off/);
    assert.match(words(at('sb-graphql-extension')), /Off\. Your database has it \(version 1\.5\.11\)\. Turn it on/);
    assert.match(words(at('sb-graphql-exposed')), /Add "graphql_public" to \[api\] schemas of config\.toml/);
    assert.equal(at('sb-graphql-query').value, GRAPHQL.example.replace(/\n$/, '') + '\n', 'the example to start with');
    at('sb-graphql-on').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'graphql-on'), ['graphql-on', {}]);
    assert.match(words(at('sb-graphql-extension')), /On, version 1\.5\.11\./);
    assert.match(words(at('sb-graphql-exposed')), /graphql_public is exposed\./);
    assert.deepEqual(told, [['success', 'pg_graphql is on.']]);

    // Variables which are no object : nothing runs.
    component.variables = '[1, 2]';
    await settle(fixture);
    assert.match(words(at('sb-graphql-form-problem')), /Write a JSON object/);
    assert.equal(at('sb-graphql-go').disabled, true);
    component.variables = '{"first": 2}';
    component.query = '{ tasksCollection { edges { node { title } } } }';
    await settle(fixture);
    assert.equal(at('sb-graphql-form-problem'), null);
    at('sb-graphql-go').click();
    await settle(fixture);
    assert.deepEqual(asked.filter(([route]) => route === 'graphql-run').pop(), ['graphql-run', { query: '{ tasksCollection { edges { node { title } } } }', variables: '{"first": 2}', role: 'anon' }]);
    assert.match(words(at('sb-graphql-status')), /^200 The answer holds errors\.$/);
    assert.match(at('sb-graphql-result').textContent, /"message": "Unknown field"/);
    at('sb-graphql-role-service_role').click();
    await settle(fixture);
    at('sb-graphql-go').click();
    await settle(fixture);
    assert.equal(asked.filter(([route]) => route === 'graphql-run').pop()[1].role, 'service_role');
    assert.match(words(at('sb-graphql-status')), /^200 The answer of \/graphql\/v1\.$/);
    assert.match(at('sb-graphql-result').textContent, /"title": "two"/);
});

const QUEUES = {
    installed: '1.5.1', available: '1.5.1', functions: false, inSchemas: false, exposed: false, schema: 'pgmq_public',
    queues: [{ name: 'emails', partitioned: false, unlogged: false, createdAt: '2026-12-15T10:00:00Z', length: 2, total: 5, oldest: 125, newest: 3, rls: true }],
};
const MESSAGES = { total: 2, messages: [
    { msg_id: 5, read_ct: 0, enqueued_at: '2026-12-15T10:00:00Z', vt: '2026-12-15T10:00:00Z', message: { to: 'ann@team.test' } },
    { msg_id: 4, read_ct: 2, enqueued_at: '2026-12-15T09:00:00Z', vt: '2026-12-15T09:00:00Z', message: 'plain' },
] };

test('the page Queues exposes the queues, makes one, and works the messages of one', async () => {
    const exposed = { ...QUEUES, functions: true, inSchemas: true, exposed: true };
    const made = { ...exposed, queues: [...exposed.queues, { name: 'jobs', partitioned: false, unlogged: true, createdAt: '', length: 0, total: 0, oldest: null, newest: null, rls: false }] };
    // The server's state : what each action made it.
    let state = QUEUES;
    const { fixture, component, at, asked, told } = await draw(parts.SbQueuesC, {
        queues: () => state,
        'queues-expose': () => (state = exposed),
        'queue-create': () => (state = made),
        'queue-messages': (body) => body.archived ? { total: 1, messages: [{ msg_id: 3, read_ct: 1, enqueued_at: '', vt: '', archived_at: '', message: { old: true } }] } : MESSAGES,
        'queue-send': { ...MESSAGES, total: 3, sent: 6 },
        'queue-message-archive': { total: 1, messages: [MESSAGES.messages[1]] },
        'queue-drop': () => (state = exposed),
    });
    assert.match(words(at('sb-queues-chip')), /pgmq 1\.5\.1/);
    assert.match(words(at('sb-queues-api')), /Apps do not reach the queues yet\. Expose to the API/);
    const row = words(at('sb-queues-list').querySelector('tbody tr'));
    assert.match(row, /^emails RLS 2 5 2 min$/);
    at('sb-queues-expose').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'queues-expose'), ['queues-expose', {}]);
    assert.match(words(at('sb-queues-api')), /Apps reach the queues : supabase\.schema\('pgmq_public'\)\.rpc\('send', …\)/);

    // A name pgmq would refuse : said, and nothing is made.
    component.name = 'My Jobs';
    await settle(fixture);
    assert.match(words(at('sb-queue-name-problem')), /Small letters, digits and _ only/);
    assert.equal(at('sb-queue-create').disabled, true);
    component.name = 'jobs';
    component.unlogged = true;
    component.rls = false;
    await settle(fixture);
    at('sb-queue-create').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'queue-create'), ['queue-create', { name: 'jobs', rls: false, signedIn: false, unlogged: true }]);
    assert.equal(component.name, '', 'the field is emptied');
    assert.equal(at('sb-queues-list').querySelectorAll('tbody tr').length, 2);

    // The messages of a queue : sent, archived, the archive read.
    at('sb-queue-open-emails').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'queue-messages'), ['queue-messages', { name: 'emails', archived: false }]);
    const rows = [...at('sb-queue-message-list').querySelectorAll('tbody tr')].map(words);
    assert.match(rows[0], /^5 \{"to":"ann@team\.test"\} 0 /);
    assert.match(rows[1], /^4 plain 2 /);
    component.message = '{ nope';
    await settle(fixture);
    assert.match(words(at('sb-queue-message-problem')), /This is no JSON/);
    assert.equal(at('sb-queue-send').disabled, true);
    component.message = '{"to": "bob@team.test"}';
    component.delay = 30;
    await settle(fixture);
    at('sb-queue-send').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'queue-send'), ['queue-send', { name: 'emails', message: '{"to": "bob@team.test"}', delay: 30 }]);
    at('sb-message-archive-5').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'queue-message-archive'), ['queue-message-archive', { name: 'emails', id: 5 }]);
    assert.equal(at('sb-queue-message-list').querySelectorAll('tbody tr').length, 1);
    at('sb-queue-tab-archive').click();
    await settle(fixture);
    assert.deepEqual(asked.filter(([route]) => route === 'queue-messages').pop(), ['queue-messages', { name: 'emails', archived: true }]);
    assert.match(words(at('sb-queue-message-list')), /3 \{"old":true\} 1/);
    assert.equal(at('sb-queue-send'), null, 'nothing is sent to an archive');

    // Dropped after asking.
    at('sb-queue-drop-jobs').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'queue-drop'), ['queue-drop', { name: 'jobs' }]);
    assert.ok(told.some(([kind, text]) => kind === 'success' && text === 'The queue jobs is dropped.'), JSON.stringify(told));
    assert.equal(at('sb-queues-list').querySelectorAll('tbody tr').length, 1);
    assert.ok(at('sb-queue-messages'), 'the open queue stays open');
});

test('the page Queues says when pgmq is off, and turns it on', async () => {
    const off = { ...QUEUES, installed: null, queues: [] };
    const { fixture, at, asked } = await draw(parts.SbQueuesC, { queues: off, 'queues-on': { ...off, installed: '1.5.1' } });
    assert.match(words(at('sb-queues-extension')), /Off\. Your database has it \(version 1\.5\.1\)\. Turn it on/);
    assert.equal(at('sb-queues-list'), null, 'no list of queues while pgmq is off');
    at('sb-queues-on').click();
    await settle(fixture);
    assert.deepEqual(asked.find(([route]) => route === 'queues-on'), ['queues-on', {}]);
    assert.match(words(at('sb-queues-extension')), /On, version 1\.5\.1\./);
    assert.ok(at('sb-queues-list'), 'the queues show');
});
