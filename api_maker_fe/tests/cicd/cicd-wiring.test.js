/* eslint-disable */
// How CI/CD Integration is wired into the panel : its address, loaded only when it is opened, for admins only, its tile
// on the dashboard, the dialog of a hook in the shared module, and a hook which only pulls the one repository of the
// project.
//
//   node --test tests/cicd/cicd-wiring.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.join(__dirname, '../..');
const read = (file) => fs.readFileSync(path.join(ROOT, file), 'utf8');

test('the page has its own address under /utility, and its code loads only when it is opened', () => {
    const utility = read('src/app/modules/utility/utility.m.ts');
    assert.match(utility, /path: 'cicd',\s*loadChildren: \(\) => import\('\.\/cicd\/cicd\.m'\)\.then\(m => m\.CicdM\)/);
    const module = read('src/app/modules/utility/cicd/cicd.m.ts');
    assert.match(module, /\{ path: '', component: CicdPageC, canActivate: \[CicdAdminG\] \}/);
    assert.match(module, /userType === EUserType\.ADMIN/, 'admins only');
    assert.match(module, /navigate\(\['\/dashboard\/welcome'\]\)/, 'anybody else goes to the welcome page');
});

test('the dashboard has its tile in Deployment, for admins only, and its icon is there in both themes', () => {
    const registry = read('src/app/modules/dashboard/am-welcome/page-registry.ts');
    const at = registry.indexOf("label: 'CI/CD Integration'");
    assert.ok(at > 0, 'the tile');
    const tile = registry.slice(at, registry.indexOf('},', at));
    assert.match(tile, /route: '\/utility\/cicd'/);
    assert.match(tile, /visible: \(c\) => c\.userType === EUserType\.ADMIN/);
    assert.match(tile, /icon: `\$\{ICONS\}\/cicd-deployment\.svg`/);
    assert.match(read('src/app/modules/dashboard/am-welcome/dash-bands.ts'), /pages: \['CI\/CD Integration',/);
    for (const icon of ['cicd-deployment.svg', 'cicd-deployment-light.svg']) {
        assert.ok(fs.existsSync(path.join(ROOT, 'src/assets/images/icons', icon)), icon);
    }
});

test('the dialog of a hook loads with the page, and the dialog of an address is the shared one', () => {
    const shared = read('src/app/shared/app-shared.m.ts');
    const module = read('src/app/modules/utility/cicd/cicd.m.ts');
    // The first page of the panel does not carry them : they come with CI/CD Integration.
    for (const name of ['DeploymentHooksFormC', 'RecentHitsFromIpsModelC']) {
        assert.ok(!shared.includes(name), `${name} is not in the shared module`);
        assert.match(module, new RegExp(`declarations: \\[[^\\]]*\\b${name}\\b`), `${name} is declared by the page's module`);
    }
    assert.equal(shared.split('\n    AddIpModelC,').length - 1, 1, 'the dialog of an address is declared once, shared');
    assert.match(read('src/app/enums/shared/EAPIId.ts'), /DEPLOYMENT_HOOKS = '\/deployment-hooks'/);
    assert.match(read('src/app/services/models/deployment-hooks-s.ts'), /get-list-of-recent-hits-from-ips/);
    // The engine webhooks use the same dialog of an address.
    assert.match(read('src/app/modules/utility/deploy-api-maker/engine-hooks/engine-hook-form.c.ts'), /shared\/c\/deployment-hooks-form\/add-ip-model\/add-ip-model\.c/);
});

test('a hook pulls the one repository of the project : it names no other repository and no other action', () => {
    const model = read('src/app/interfaces/shared/models/IDeploymentHooks.ts');
    for (const field of ['action', 'pipeline', 'repository']) assert.ok(!new RegExp(`\\b${field}\\??:`).test(model), field);
    const dialog = read('src/app/shared/c/deployment-hooks-form/deployment-hooks-form.c.ts') + read('src/app/shared/c/deployment-hooks-form/deployment-hooks-form.c.html');
    assert.ok(!/pipeline/i.test(dialog.replace(/CI pipeline/g, '')), 'no pipeline to run');
    const page = read('src/app/modules/utility/cicd/page-c/cicd-page.c.ts');
    assert.match(page, /gitUrlWithCredentials/, 'the repository comes from the account');
    assert.ok(!/repositories/i.test(page), 'no list of repositories');
});
