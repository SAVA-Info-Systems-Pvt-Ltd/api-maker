/* eslint-disable */
// Deploy API Maker (src/app/modules/utility/deploy-api-maker) on a server which runs in a container of an image (the
// image of Docker Hub, savainfosystems/api-maker, which API Maker Launchpad and API Maker Cloud run too) : the version
// is the one of the image, so the engine refuses an upload (`refusal_here` of self_update.rs of the server) and
// says so in the settings of the backend (`selfUpdateRefusal`, `selfUpdateBy`, `dockerImage`). The page then shows how
// the version changes instead of the two ways to deploy.
//
//   node --test tests/deploy/docker-image.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const ROOT = path.join(__dirname, '../..');
const PAGE = path.join(ROOT, 'src/app/modules/utility/deploy-api-maker/deploy-api-maker.c');
const SETTINGS = path.join(ROOT, 'src/app/interfaces/shared/IBackendSettings.ts');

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
        if (id.endsWith('/environments/environment')) return { environment: { VERSION: '4.6.0', BE_HOST_PORT: 'http://server' } };
        if (id.endsWith('/EThemeType')) return { EThemeType: named };
        return {};
    };
    new Function('module', 'exports', 'require', 'window', outputText)(module, module.exports, ask, { crypto: globalThis.crypto });
    return module.exports;
}

const { DeployApiMakerC } = load(PAGE);

/** The page as a server with these settings of the backend gives it. */
function page(backendSettings) {
    return new DeployApiMakerC({}, {}, {}, {}, {}, { backendSettings }, { theme: { value: 'DARK' } }, {}, {});
}

test('a server of a machine keeps both ways to deploy', () => {
    const p = page({ extensions: true, osType: 'Linux', edition: 'rust' });
    assert.equal(p.selfUpdateRefusal, '');
    assert.equal(p.dockerImage, '');
    assert.equal(p.updatedByLaunchpad, false);
    assert.equal(p.updatedByCloud, false);
});

test('a container of the image of Docker Hub says how to pull the next one', () => {
    const p = page({ selfUpdateRefusal: 'This server runs in a Docker container…', selfUpdateBy: 'docker', dockerImage: 'savainfosystems/api-maker:4.6.0' });
    assert.ok(p.selfUpdateRefusal);
    assert.equal(p.dockerImage, 'savainfosystems/api-maker:4.6.0');
    assert.equal(p.updatedByLaunchpad, false);
    assert.equal(p.updatedByCloud, false);
    assert.equal(p.dockerUpgradeCommand, 'docker compose pull && docker compose up -d');
    assert.match(p.dockerDocs, /^https:\/\/docs\.apimaker\.dev\/v4\/docs\/getting-started\/install-with-docker\.html/);
});

test('a container of API Maker Launchpad sends the person to Launchpad', () => {
    const p = page({ selfUpdateRefusal: 'This server runs in…', selfUpdateBy: 'launchpad', dockerImage: 'savainfosystems/api-maker:4.6.0' });
    assert.equal(p.updatedByLaunchpad, true);
    assert.equal(p.updatedByCloud, false);
});

test('a container of API Maker Cloud sends nobody to Launchpad', () => {
    const p = page({ selfUpdateRefusal: 'This server runs in…', selfUpdateBy: 'cloud', dockerImage: 'savainfosystems/api-maker:4.8.2' });
    assert.equal(p.updatedByCloud, true);
    assert.equal(p.updatedByLaunchpad, false);
});

test('the template shows the card of the image instead of the two ways to deploy', () => {
    const html = fs.readFileSync(`${PAGE}.html`, 'utf8');
    assert.match(html, /<div \*ngIf="selfUpdateRefusal" class="deploy-methods" data-test="deploy-docker">/);
    assert.match(html, /<div class="deploy-methods" \*ngIf="!selfUpdateRefusal">/);
    assert.match(html, /fab fa-docker/);
    assert.match(html, /\{\{ dockerUpgradeCommand \}\}/);
    assert.match(html, /Choose another version in API Maker Launchpad\./);
});

