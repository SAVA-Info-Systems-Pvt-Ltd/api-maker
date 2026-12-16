/* eslint-disable */
// The page Secrets (src/app/modules/accounts/secret-management/secret-man-w) with the read-only cards of the
// environment : drawn by Angular itself in jsdom, with stand-ins of its services. The cards come after the secrets of
// the account, show how many values they hold, and open a table of names, sources and digests : never a value.
//
//   node --test tests/secrets/env-cards-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, words } = require('../render/angular');

let testing;
let found;
let SecManWC;
let declared;
let stands;
let current = null;

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

test.before(async () => {
    ({ testing } = await angular());
    found = await modules('@angular/platform-browser/animations', 'primeng/api', 'primeng/table', 'primeng/progressspinner', 'primeng/tooltip', 'rxjs');
    stands = {
        SecretS: class SecretS {},
        EnvSecretsS: class EnvSecretsS {},
        GeneralCS: class GeneralCS {},
        NotificationCS: class NotificationCS {},
        NavigationCS: class NavigationCS {},
        AuthCS: class AuthCS {},
        ConstantsCS: class ConstantsCS {},
        EventCenterCS: class EventCenterCS {},
        EventCenterS: class EventCenterS {},
        ConstantsS: class ConstantsS {},
    };
    ({ SecManWC } = load('src/app/modules/accounts/secret-management/secret-man-w/sec-man-w.c.ts', found, {
        'src/app/services/models/secret.s': { SecretS: stands.SecretS },
        'src/app/services/models/env-secrets.s': { EnvSecretsS: stands.EnvSecretsS },
        'common/app/services/general-c.s': { GeneralCS: stands.GeneralCS },
        'common/app/services/notification-c.s': { NotificationCS: stands.NotificationCS },
        '../../../../../../common/app/services/navigation-c.s': { NavigationCS: stands.NavigationCS },
        '../../../../../../common/app/services/auth-c.s': { AuthCS: stands.AuthCS },
        '../../../../../../common/app/services/constants-c.s': { ConstantsCS: stands.ConstantsCS },
        '../../../../../../common/app/services/event-center-c.s': { EventCenterCS: stands.EventCenterCS },
        '../../../../services/utils/event-center.s': { EventCenterS: stands.EventCenterS },
        '../../../../services/utils/constants.s': { ConstantsS: stands.ConstantsS },
        'rxjs-compat/Subscription': {},
    }));
    class ThemeIconPipe {
        transform(path) {
            return path;
        }
    }
    found['@angular/core'].Pipe({ name: 'themeIcon' })(ThemeIconPipe);
    declared = {
        imports: [
            found['@angular/common'].CommonModule, found['@angular/forms'].FormsModule, found['@angular/platform-browser/animations'].NoopAnimationsModule,
            found['primeng/table'].TableModule, found['primeng/progressspinner'].ProgressSpinnerModule, found['primeng/tooltip'].TooltipModule,
        ],
        declarations: [SecManWC, ThemeIconPipe],
    };
});

const DIGEST = '92493e6fad3e4152df1bd7fe5c168d281fd1e0817f9a07c6e51d49d3c88f144a';

function cards(change = {}) {
    return [
        { key: 'environment', name: 'Environment', readOnly: true, patterns: ['STRIPE_*'], setting: 'am__secretsFromEnvironment',
            items: [{ name: 'STRIPE_KEY', source: 'Environment of the server', digest: DIGEST }], ...change.environment },
        ...(change.withProject === false ? [] : [{ key: 'supabase', name: 'Supabase', readOnly: true, patterns: [], project: 'teamboard',
            items: [
                { name: 'SUPABASE_URL', source: 'Set by the engine', digest: DIGEST },
                { name: 'WEBHOOK_SECRET', source: 'supabase/functions/.env', digest: DIGEST },
            ] }]),
    ];
}

async function draw({ rows = [{ _id: 's1', name: 'Default', isDefault: true, active: true }], envCards = cards(), fails = false } = {}) {
    const { of } = found['rxjs'];
    const told = [];
    const eventChannel = { subscribe: () => ({ unsubscribe() {} }) };
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        ...declared,
        providers: [
            { provide: stands.SecretS, useValue: { query: () => of({ success: true, data: JSON.parse(JSON.stringify(rows)) }) } },
            { provide: stands.EnvSecretsS, useValue: { cards: async () => {
                if (fails) throw new Error('down');
                return { success: true, data: { cards: JSON.parse(JSON.stringify(envCards)) } };
            } } },
            { provide: stands.GeneralCS, useValue: { setNewTitle() {}, unsubscribe() {} } },
            { provide: stands.NotificationCS, useValue: { showSuccess: (m) => told.push(['success', m]), showError: (m) => told.push(['error', m]) } },
            { provide: stands.NavigationCS, useValue: { getQueryParam: () => null, setQueryParam: async () => {} } },
            { provide: stands.AuthCS, useValue: { getUserId: () => 'u1' } },
            { provide: stands.ConstantsCS, useValue: { secret: {} } },
            { provide: stands.EventCenterCS, useValue: {} },
            { provide: stands.EventCenterS, useValue: { headerC: { dataSecretForm: { eventChannel } } } },
            { provide: stands.ConstantsS, useValue: { secrets: {} } },
            { provide: found['primeng/api'].ConfirmationService, useValue: { confirm: () => {} } },
        ],
    });
    const fixture = testing.TestBed.createComponent(SecManWC);
    fixture.detectChanges();
    await settle(fixture);
    const element = fixture.nativeElement;
    const at = (hook) => element.querySelector(`[data-test="${hook}"]`);
    current = { fixture, component: fixture.componentInstance, element, at, told };
    return current;
}

test('the read-only cards come after the secrets of the account, with how many values they hold', async () => {
    const { element, at } = await draw();
    const names = [...element.querySelectorAll('.sec-card .sec-card__name')].map(words);
    assert.deepEqual(names, ['Default', 'Environment', 'Supabase']);
    assert.match(words(at('env-card-environment')), /Environment Read only From Environment of the server 1 value/);
    assert.match(words(at('env-card-supabase')), /Supabase Read only Project teamboard 2 values/);
    assert.equal(at('env-card-environment').querySelector('.sec-card__actions'), null, 'no edit, clone or delete');
    assert.equal(at('env-details'), null, 'closed until one is opened');
});

test('a card opens its names, sources and digests ; never a value ; a second click closes it', async () => {
    const { fixture, at } = await draw();
    at('env-card-supabase').click();
    await settle(fixture);
    const details = at('env-details');
    assert.ok(details);
    assert.match(words(details), /Supabase \(read only\)/);
    assert.match(words(details), /npx api-maker supabase secrets set/);
    const rows = [...details.querySelectorAll('tbody tr')].map(words);
    assert.equal(rows.length, 2);
    assert.match(rows[0], /^SUPABASE_URL Set by the engine 92493e6fad3e4152…$/);
    assert.match(rows[1], /^WEBHOOK_SECRET supabase\/functions\/\.env 92493e6fad3e4152…$/);
    at('env-card-supabase').click();
    await settle(fixture);
    assert.equal(at('env-details'), null);
});

test('the environment card says which setting lists the names, and what it lists', async () => {
    const { fixture, at } = await draw({ envCards: cards({ withProject: false, environment: { patterns: [], items: [] } }) });
    at('env-card-environment').click();
    await settle(fixture);
    const said = words(at('env-details'));
    assert.match(said, /am__secretsFromEnvironment/);
    assert.match(said, /It lists none yet\./);
    assert.match(said, /No value yet\./);
    assert.equal(at('env-card-supabase'), null, 'an account of no project has no card of Supabase');
});

test('a server which can not say its cards shows the secrets of the account as before', async () => {
    const { element, at } = await draw({ fails: true });
    assert.deepEqual([...element.querySelectorAll('.sec-card .sec-card__name')].map(words), ['Default']);
    assert.equal(at('env-card-environment'), null);
});

test('a name is copied to write getSecret with it', async () => {
    const { fixture, at, told } = await draw();
    let copied = null;
    Object.defineProperty(global.navigator, 'clipboard', { value: { writeText: (text) => { copied = text; } }, configurable: true });
    at('env-card-environment').click();
    await settle(fixture);
    at('env-details').querySelector('tbody .sec-card__copy').click();
    assert.equal(copied, 'STRIPE_KEY');
    assert.deepEqual(told, [['success', 'STRIPE_KEY copied to clipboard.']]);
});
