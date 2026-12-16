/* eslint-disable */
// Where the preview of an SSR website goes when a file opens (src/app/modules/ssr-websites/ssr-workspace) : the page of
// the file, when the routes of the website know it. A page made from the files panel is opened at once while the
// routes are read again (`changed`, then `open`) : when its file came back before the routes, the preview stayed on
// the page it showed (seen 31 Oct in the capture of video 48 : "Make the file", the preview still on /). The class of
// the workspace is run here with stand-ins of its services ; nothing is drawn.
//
//   node --test tests/ssr/ssr-workspace-preview.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const { modules, load } = require('../render/angular');

const ROUTES = [
    { file: 'pages/index.tsx', path: '/', kind: 'page' },
    { file: 'pages/products/index.tsx', path: '/products', kind: 'page' },
];
const ABOUT = { file: 'pages/about.tsx', path: '/about', kind: 'page' };
const website = (routes) => ({ _id: 'w1', name: 'store', title: 'Calm Home', files: [], problems: [], version: 1, routes });

let SsrWorkspaceC;

test.before(async () => {
    const found = await modules();
    const stand = {
        '../../../../../common/app/components/monaco-editor/monaco-editor.c': { MonacoEditorC: class {} },
        '../../../../../common/app/components/git-item-history/git-item-history.c': { GitItemHistoryC: class {} },
        '../../../../../common/app/services/notification-c.s': { NotificationCS: class {} },
        '../../../../../common/app/services/auth-c.s': { AuthCS: class {} },
    };
    ({ SsrWorkspaceC } = load('src/app/modules/ssr-websites/ssr-workspace/ssr-workspace.c.ts', found, stand));
});

/** The workspace of a website whose routes are `routes`, its preview open on `/` ; `get` answers the routes read again. */
function workspace(routes, get) {
    const ssrS = {
        get,
        file: async (id, path) => ({ path, content: `export default function Page() { return <p>${path}</p>; }`, encoding: 'utf8', error: null }),
        saveFile: async () => ({ error: null, problems: [], version: 2 }),
        sources: async () => ({}),
        previewUrl: async (id, path) => ({ url: `http://localhost:48266/ssr-preview${path}`, public: `https://shop.example${path}` }),
    };
    const sanitizer = { bypassSecurityTrustResourceUrl: (url) => url, bypassSecurityTrustUrl: (url) => url };
    const notification = {
        showErrorMessageFromErrorObject: (error) => { throw error; },
        showSuccess: () => {},
        showError: (message) => { throw new Error(message); },
    };
    const zone = { run: (done) => done(), runOutsideAngular: (done) => done() };
    const one = new SsrWorkspaceC({}, {}, ssrS, sanitizer, notification, {}, zone);
    one.id = 'w1';
    one.website = website(routes);
    one.layout.previewOpen = true;
    one.previewPath = '/';
    return one;
}

/** An answer the test gives when it wants : the routes read again come back after the file. */
function held() {
    let give;
    const answer = new Promise((resolve) => (give = resolve));
    return { get: () => answer, give };
}

test('a new page goes to the preview when the routes read again come back after its file', async () => {
    const routes = held();
    const one = workspace(ROUTES, routes.get);
    // What the files panel does once the page is made : `changed`, then `open`, at once
    const changed = one.filesChanged();
    await one.openFile('pages/about.tsx');
    assert.equal(one.current.path, 'pages/about.tsx');
    assert.equal(one.previewPath, '/', 'its route is not known yet');
    routes.give(website([...ROUTES, ABOUT]));
    await changed;
    assert.equal(one.previewPath, '/about');
    assert.match(one.previewAddress, /\/about$/);
});

test('a new page goes to the preview when the routes come back first, as before', async () => {
    const one = workspace(ROUTES, async () => website([...ROUTES, ABOUT]));
    await one.filesChanged();
    await one.openFile('pages/about.tsx');
    assert.equal(one.previewPath, '/about');
});

test('the routes read again move the preview only for the page opened before they knew it', async () => {
    // A page the routes know : the preview the user moved stays where it is after a save
    const one = workspace(ROUTES, async () => website(ROUTES));
    await one.openFile('pages/index.tsx');
    one.previewRoute('/products');
    await new Promise((resolve) => setTimeout(resolve, 0));
    assert.equal(one.previewPath, '/products');
    await one.save();
    assert.equal(one.previewPath, '/products');

    // A new page left for another file before the routes came back : the preview stays with the file shown
    const routes = held();
    const two = workspace(ROUTES, routes.get);
    const changed = two.filesChanged();
    await two.openFile('pages/about.tsx');
    await two.openFile('pages/products/index.tsx');
    assert.equal(two.previewPath, '/products');
    routes.give(website([...ROUTES, ABOUT]));
    await changed;
    assert.equal(two.previewPath, '/products');

    // A file of pages/ which is no page (a layout) : no route, the preview stays
    const three = workspace(ROUTES, async () => website(ROUTES));
    const read = three.filesChanged();
    await three.openFile('pages/_layout.tsx');
    await read;
    assert.equal(three.previewPath, '/');
});
