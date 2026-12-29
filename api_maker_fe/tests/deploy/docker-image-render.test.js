/* eslint-disable */
// Upgrade/Downgrade Engine (src/app/modules/utility/deploy-api-maker) in a container of an image, drawn by Angular itself in
// jsdom : its real template, the services stand-ins. What a person reads there depends on who runs the container : API
// Maker Cloud, API Maker Launchpad, or the person.
//
//   node --test tests/deploy/docker-image-render.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { angular, modules, load, settle, words } = require('../render/angular');

const COMMON = '../../../../../common/app/services';
const IMAGE = 'savainfosystems/api-maker:4.8.2';
const named = new Proxy({}, { get: (target, name) => name });

let testing, declared, DeployApiMakerC, stands;
let current = null;

test.before(async () => {
    ({ testing } = await angular());
    const { Component } = await import('@angular/core');
    const found = await modules('@angular/platform-browser/animations', 'primeng/dropdown', 'primeng/fileupload', 'primeng/inputswitch');
    stands = {
        EventCenterCS: class EventCenterCS {}, FEStoreCS: class FEStoreCS {}, GeneralCS: class GeneralCS {}, NotificationCS: class NotificationCS {},
        ThemeCS: class ThemeCS {}, InstanceS: class InstanceS {}, AuthS: class AuthS {},
    };
    ({ DeployApiMakerC } = load('src/app/modules/utility/deploy-api-maker/deploy-api-maker.c.ts', found, {
        [`${COMMON}/event-center-c.s`]: stands, [`${COMMON}/fe-store-c.s`]: stands, [`${COMMON}/general-c.s`]: stands,
        [`${COMMON}/notification-c.s`]: stands, [`${COMMON}/theme-c.s`]: stands, [`${COMMON}/secure-crypto`]: {},
        '../../../services/models/instance.s': stands, '../../../services/utils/auth.s': stands,
        '../../../../assets/schema-types/types': { EDeployAPIMakerEventType: named, EDeployAPIMakerStage: named },
        '../../../../environments/environment': { environment: { VERSION: '4.8.2', BE_HOST_PORT: 'http://server' } },
    }));
    const Webhooks = Reflect.decorate([Component({ selector: 'app-engine-hooks', template: '' })], class Webhooks {});
    declared = {
        imports: [
            found['@angular/common'].CommonModule, found['@angular/forms'].FormsModule, found['@angular/platform-browser/animations'].NoopAnimationsModule,
            found['primeng/dropdown'].DropdownModule, found['primeng/fileupload'].FileUploadModule, found['primeng/inputswitch'].InputSwitchModule,
        ],
        declarations: [DeployApiMakerC, Webhooks],
    };
});

test.afterEach(() => {
    current?.destroy();
    current = null;
});

/** The page of a server with these settings of the backend, as it opens. */
async function page(backendSettings) {
    testing.TestBed.resetTestingModule();
    testing.TestBed.configureTestingModule({
        ...declared,
        providers: [
            { provide: stands.InstanceS, useValue: {} }, { provide: stands.NotificationCS, useValue: { showError() {}, showErrorFromResponse() {} } },
            { provide: stands.GeneralCS, useValue: { setNewTitle() {}, unsubscribe() {} } },
            { provide: stands.FEStoreCS, useValue: { getNpmPackageVersions: async () => ({ success: true, data: ['4.8.2'] }) } },
            { provide: stands.EventCenterCS, useValue: { deployAPIMakerProgress: { subscribe: () => ({ unsubscribe() {} }) } } },
            { provide: stands.AuthS, useValue: { backendSettings } }, { provide: stands.ThemeCS, useValue: { theme: { value: 'DARK' } } },
        ],
    });
    current = testing.TestBed.createComponent(DeployApiMakerC);
    await settle(current);
    return current.nativeElement;
}

/** The card of a container which this one runs. */
async function card(selfUpdateBy) {
    const el = await page({ extensions: true, osType: 'Linux', edition: 'rust', dockerImage: IMAGE, selfUpdateRefusal: 'This server runs in a Docker container…', selfUpdateBy });
    assert.equal(el.querySelector('p-fileUpload'), null, 'no upload in a container');
    assert.equal(el.querySelector('p-dropdown'), null, 'no version to choose in a container');
    assert.equal(el.querySelector('app-engine-hooks'), null, 'no webhook in a container : each of its calls would be refused');
    const shown = el.querySelector('[data-test="deploy-docker"]');
    assert.equal(words(shown.querySelector('.deploy-card-sub')), `Image ${IMAGE}`);
    return { title: words(shown.querySelector('.deploy-card-title')), body: [...shown.querySelectorAll('.deploy-card-body')].map(words), links: [...shown.querySelectorAll('a')].map((a) => a.getAttribute('href')) };
}

test('API Maker Cloud runs the container : it brings the versions, and nobody is sent to Launchpad or to Docker', async () => {
    const { title, body, links } = await card('cloud');
    assert.equal(title, 'API Maker Cloud runs this engine');
    assert.deepEqual(body, ['API Maker Cloud brings new versions to this server. There is nothing for you to do.']);
    assert.deepEqual(links, []);
});

test('API Maker Launchpad runs the container : the version is chosen there', async () => {
    const { title, body, links } = await card('launchpad');
    assert.equal(title, 'API Maker Launchpad runs this engine');
    assert.equal(body.length, 1);
    assert.match(body[0], /^The version is the version of the image\. Choose another version in API Maker Launchpad\. Launchpad pulls its image and starts it\./);
    assert.equal(links.length, 1);
});

test('a person runs the container : the command which pulls the next image', async () => {
    const { title, body, links } = await card('docker');
    assert.equal(title, 'This engine runs in Docker');
    assert.equal(body.length, 1);
    assert.match(body[0], /docker compose pull && docker compose up -d/);
    assert.doesNotMatch(body[0], /Launchpad|API Maker Cloud/);
    assert.equal(links.length, 1);
});

test('a server of a machine keeps both ways to deploy, and its webhooks', async () => {
    const el = await page({ extensions: true, osType: 'Linux', edition: 'rust' });
    assert.equal(el.querySelector('[data-test="deploy-docker"]'), null);
    assert.ok(el.querySelector('p-fileUpload') && el.querySelector('p-dropdown') && el.querySelector('app-engine-hooks'));
});
