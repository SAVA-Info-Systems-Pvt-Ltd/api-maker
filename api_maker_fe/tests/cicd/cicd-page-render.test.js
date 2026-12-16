/* eslint-disable */
// The page CI/CD Integration (src/app/modules/utility/cicd/page-c) drawn by Angular itself in jsdom : its real template
// with the real table and tooltips of PrimeNG ; the services, the router link and the dialog of a hook are stand-ins.
//
//   node --test tests/cicd/cicd-page-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, text, words } = require('../render/angular');

const HOOKS = [
    { _id: 'h1', hookUrl: 'release_hook', hookAccessToken: 'the_token', active: true, user: 'u1', allowedIPs: [] },
    { _id: 'h2', hookUrl: 'nightly_hook', hookAccessToken: 'token_2', active: false, user: 'u1', allowedIPs: [{ _id: 'a', hookAllowedIP: '203.0.113.9' }, { _id: 'b', hookAllowedIP: '203.0.113.10' }] },
];
const ACCOUNT = { _id: 'u1', gitUrlWithCredentials: 'https://diya:secret-token@github.com/calmhome/shop-api.git', gitBranch: 'main' };

let testing, found, stands, CicdPageC, GitInsightsS, declared, HookFormStand;
let current = null;

test.afterEach(() => {
    current?.fixture.destroy();
    current = null;
});

test.before(async () => {
    ({ testing } = await angular());
    found = await modules('@angular/platform-browser/animations', 'primeng/api', 'primeng/table', 'primeng/tooltip', 'primeng/progressspinner');
    const core = found['@angular/core'];
    stands = {
        AuthCS: class AuthCS {},
        ConstantsCS: class ConstantsCS {},
        GeneralCS: class GeneralCS {},
        NotificationCS: class NotificationCS {},
        DeploymentHooksS: class DeploymentHooksS {},
        UserS: class UserS {},
        FEStoreCS: class FEStoreCS {},
    };
    // The dialog of a hook : it keeps how it was opened.
    HookFormStand = class HookFormStand {
        constructor() {
            this.opened = [];
            HookFormStand.last = this;
        }

        showModal(data, mode, callback) {
            this.opened.push({ data, mode });
            this.callback = callback;
        }
    };
    const Form = Reflect.decorate([core.Component({ selector: 'app-deployment-hooks-form', template: '' })], HookFormStand);
    const environment = { environment: { BE_HOST_PORT: 'https://server.example' } };
    const cache = new Map();
    ({ GitInsightsS } = load('src/app/modules/utility/git/services/git-insights.s.ts', found, {
        '../../../../../../common/app/services/auth-c.s': { AuthCS: stands.AuthCS },
        '../../../../../../common/app/services/fe-store-c.s': { FEStoreCS: stands.FEStoreCS },
        '../../../../../../common/app/services/general-c.s': { GeneralCS: stands.GeneralCS },
        '../../../../../environments/environment': environment,
    }, cache));
    ({ CicdPageC } = load('src/app/modules/utility/cicd/page-c/cicd-page.c.ts', found, {
        'common/app/services/auth-c.s': { AuthCS: stands.AuthCS },
        'common/app/services/constants-c.s': { ConstantsCS: stands.ConstantsCS },
        'common/app/services/general-c.s': { GeneralCS: stands.GeneralCS },
        'common/app/services/notification-c.s': { NotificationCS: stands.NotificationCS },
        'src/environments/environment': environment,
        '../../../../services/models/deployment-hooks-s': { DeploymentHooksS: stands.DeploymentHooksS },
        '../../../../services/models/user.s': { UserS: stands.UserS },
        '../../../../shared/c/deployment-hooks-form/deployment-hooks-form.c': { DeploymentHooksFormC: Form },
    }, cache));
    class ThemeIconPipe {
        transform(path) {
            return path;
        }
    }
    const Pipe = Reflect.decorate([core.Pipe({ name: 'themeIcon' })], ThemeIconPipe);
    class RouterLinkStand {
        get link() {
            return this.routerLink;
        }
    }
    const Link = Reflect.decorate([core.Directive({ selector: '[routerLink]', inputs: ['routerLink'], host: { '[attr.data-link]': 'link' } })], RouterLinkStand);
    declared = {
        imports: [
            found['@angular/common'].CommonModule, found['@angular/platform-browser/animations'].NoopAnimationsModule,
            found['primeng/table'].TableModule, found['primeng/tooltip'].TooltipModule, found['primeng/progressspinner'].ProgressSpinnerModule,
        ],
        declarations: [CicdPageC, Form, Pipe, Link],
    };
});

/** The page with stand-in services which answer `answers`, drawn once its first reads are done. */
async function page(answers = {}) {
    const sent = { queries: [], users: [], removed: [], successes: [], warnings: [], errors: [], copied: [], confirms: [], titles: [] };
    // A failed request comes later, as an answer of HTTP does.
    const answer = (value) => ({ toPromise: () => (value instanceof Error ? new Promise((_, reject) => setTimeout(() => reject(value), 0)) : Promise.resolve(value)) });
    const hooks = () => (answers.hooks instanceof Error ? answers.hooks : { success: true, data: answers.hooks ?? HOOKS });
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        ...declared,
        providers: [
            { provide: stands.AuthCS, useValue: { getUserId: () => 'u1', getUserPath: () => 'calmhome' } },
            { provide: stands.ConstantsCS, useValue: { deploymentHooks: { removePermanentConfirm: 'Remove it?', removePermanent: 'removed', removePermanentError: 'not removed' } } },
            { provide: stands.GeneralCS, useValue: { setNewTitle: (title) => sent.titles.push(title), copyToClipboard: async (value) => { sent.copied.push(value); return answers.copied ?? true; } } },
            { provide: stands.NotificationCS, useValue: { showSuccess: (m) => sent.successes.push(m), showWarning: (m) => sent.warnings.push(m), showErrorFromResponse: (r, m) => sent.errors.push(m) } },
            { provide: stands.DeploymentHooksS, useValue: {
                query: (body) => { sent.queries.push(body); return answer(hooks()); },
                permanentDelete: (id) => { sent.removed.push(id); return answer(answers.remove ?? { success: true }); },
            } },
            { provide: stands.UserS, useValue: { getById: (id, params) => { sent.users.push([id, params]); return answer({ success: true, data: answers.account ?? ACCOUNT }); } } },
            { provide: found['primeng/api'].ConfirmationService, useValue: { confirm: (asked) => { sent.confirms.push(asked); if (answers.accept !== false) asked.accept(); } } },
        ],
    });
    testing.TestBed.overrideComponent(CicdPageC, { set: { providers: [{ provide: GitInsightsS, useValue: new GitInsightsS({}, {}, {}) }] } });
    const fixture = testing.TestBed.createComponent(CicdPageC);
    await settle(fixture);
    current = { fixture, component: fixture.componentInstance, page: fixture.nativeElement, sent };
    return current;
}

const at = (page, name) => page.querySelector(`[data-test="${name}"]`);
const all = (page, name) => [...page.querySelectorAll(`[data-test="${name}"]`)];

test('the page reads the hooks of the account and the one repository they pull, from the Git settings', async () => {
    const { page: view, sent, component } = await page();
    assert.deepEqual(sent.titles, ['CI/CD Integration']);
    assert.deepEqual(sent.queries, [{ find: { user: 'u1' } }]);
    assert.deepEqual(sent.users.map(([id]) => id), ['u1']);
    assert.equal(component.branch, 'main');
    // The repository without its credentials : its host and its path, linked to its page.
    const link = at(view, 'cicd-repo-link');
    assert.equal(text(link), 'github.com/calmhome/shop-api');
    assert.equal(link.getAttribute('href'), 'https://github.com/calmhome/shop-api');
    assert.ok(!text(view).includes('secret-token') && !text(view).includes('diya'), 'no credential on the page');
    assert.match(words(at(view, 'cicd-repo-branch')), /main/);
    assert.equal(at(view, 'cicd-open-git').getAttribute('data-link'), '/utility/git/main');
    assert.equal(at(view, 'cicd-no-repository'), null);
    assert.equal(words(at(view, 'cicd-fact-hooks')), '2 deployment hooks');
});

test('each hook says whether it is on, what it pulls and who may call it', async () => {
    const { page: view } = await page();
    const rows = all(view, 'cicd-hook-row');
    assert.equal(rows.length, 2);
    assert.match(words(rows[0]), /^1 release_hook Active/);
    assert.match(words(rows[1]), /^2 nightly_hook Not active/);
    assert.deepEqual(all(view, 'cicd-hook-branch').map((chip) => words(chip)), ['main', 'main']);
    assert.deepEqual(all(view, 'cicd-hook-callers').map((cell) => words(cell)), ['Any address with the secret', '2 allowed addresses']);
    assert.equal(at(view, 'cicd-hooks-empty'), null);
});

test('an account without a repository is told to connect one first, and no hook says it is empty in another way', async () => {
    const { page: view, component } = await page({ account: { _id: 'u1' }, hooks: [] });
    assert.equal(component.hasRepository, false);
    assert.match(words(at(view, 'cicd-no-repository')), /No repository yet.*Connect it on the page Git Integration first\./);
    assert.equal(at(view, 'cicd-repo-link'), null);
    assert.match(words(at(view, 'cicd-hooks-empty')), /^No deployment hook yet\./);
    assert.equal(words(at(view, 'cicd-fact-hooks')), '0 deployment hooks');
});

test('a repository whose address is no web address is named without a link', async () => {
    const { page: view } = await page({ account: { _id: 'u1', gitUrlWithCredentials: 'git@github.com:calmhome/shop-api.git', gitBranch: 'dev' } });
    assert.equal(at(view, 'cicd-repo-link'), null);
    assert.equal(words(at(view, 'cicd-repo-plain')), 'The repository of the Git settings');
    assert.match(words(at(view, 'cicd-repo-branch')), /dev/);
});

test('the address of a hook is copied with its secret and its branch left to fill in', async () => {
    const { page: view, fixture, sent } = await page();
    all(view, 'cicd-hook-copy')[0].click();
    await settle(fixture);
    assert.deepEqual(sent.copied, ['https://server.example/api/sites/deploy/calmhome/release_hook?token=the_token&branch=DEPLOY_FROM_BRANCH&secret=YOUR_SECRET_VALUE']);
    assert.equal(sent.successes.length, 1);
    assert.match(sent.successes[0], /YOUR_SECRET_VALUE/);

    const refused = await page({ copied: false });
    all(refused.page, 'cicd-hook-copy')[0].click();
    await settle(refused.fixture);
    assert.deepEqual(refused.sent.warnings, ['The browser did not allow the copy.']);
});

test('New hook and Edit open the dialog, and a saved hook reads the list again', async () => {
    const { page: view, fixture, sent } = await page();
    at(view, 'cicd-hook-add').click();
    all(view, 'cicd-hook-edit')[1].click();
    const form = HookFormStand.last;
    assert.deepEqual(form.opened.map((one) => one.mode), ['ADD', 'EDIT']);
    assert.equal(form.opened[1].data._id, 'h2');
    await form.callback(false);
    assert.equal(sent.queries.length, 1, 'nothing saved : nothing read');
    await form.callback(true);
    await settle(fixture);
    assert.equal(sent.queries.length, 2, 'saved : read again');
});

test('a hook is removed once the person says so, and the list is read again', async () => {
    const { page: view, fixture, sent } = await page();
    all(view, 'cicd-hook-remove')[0].click();
    await settle(fixture);
    assert.equal(sent.confirms.length, 1);
    assert.equal(sent.confirms[0].message, 'Remove it?');
    assert.deepEqual(sent.removed, ['h1']);
    assert.deepEqual(sent.successes, ['removed']);
    assert.equal(sent.queries.length, 2);

    const kept = await page({ accept: false });
    all(kept.page, 'cicd-hook-remove')[0].click();
    await settle(kept.fixture);
    assert.deepEqual(kept.sent.removed, [], 'not confirmed : not removed');

    const refused = await page({ remove: { success: false } });
    all(refused.page, 'cicd-hook-remove')[0].click();
    await settle(refused.fixture);
    assert.deepEqual(refused.sent.errors, ['not removed']);
});

test('a list which can not be read says why, and Try again reads it again', async () => {
    const failed = Object.assign(new Error('no'), { error: { errors: [{ message: 'Invalid user path' }] } });
    const { page: view, fixture, sent } = await page({ hooks: failed });
    assert.match(words(at(view, 'cicd-error')), /Invalid user path/);
    view.querySelector('[data-test="cicd-error"] button').click();
    await settle(fixture);
    assert.equal(sent.queries.length, 2);
});
