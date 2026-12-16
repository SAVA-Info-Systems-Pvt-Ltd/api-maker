/* eslint-disable */
// The tree of the files of an SSR website (src/app/modules/ssr-websites/services/ssr-tree.ts) : what the tree shows,
// where a file may go, the names of copies, what a new file starts as, the size of the preview.
//
//   node --test tests/
//
// The module is plain TypeScript without Angular : it is compiled here by the TypeScript of the project and run.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const ts = require('typescript');

const SOURCE = path.join(__dirname, '../../src/app/modules/ssr-websites/services/ssr-tree.ts');

function load() {
    const { outputText } = ts.transpileModule(fs.readFileSync(SOURCE, 'utf8'), {
        compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
    });
    const module = { exports: {} };
    new Function('module', 'exports', 'require', outputText)(module, module.exports, require);
    return module.exports;
}

const tree = load();

/** The tree as `folder/` and `file` lines, indented by depth. */
function lines(nodes, depth = 0) {
    return nodes.flatMap((node) => [
        '  '.repeat(depth) + node.name + (node.folder ? '/' : '') + (node.empty ? ' (empty)' : ''),
        ...lines(node.children, depth + 1),
    ]);
}

test('the tree : the folders of a website first, folders before files, special files first', () => {
    const files = ['site.config.ts', 'README.md', 'public/logo.png', 'lib/posts.ts', 'pages/about.tsx', 'pages/_layout.tsx', 'pages/blog/[slug].tsx', 'pages/index.tsx', 'components/Card.tsx', 'libraries.json']
        .map((path) => ({ path }));
    assert.deepEqual(lines(tree.buildTree(files)), [
        'pages/',
        '  blog/',
        '    [slug].tsx',
        '  _layout.tsx',
        '  about.tsx',
        '  index.tsx',
        'components/',
        '  Card.tsx',
        'lib/',
        '  posts.ts',
        'public/',
        '  logo.png',
        'libraries.json',
        'README.md',
        'site.config.ts',
    ]);
    const blog = tree.buildTree(files)[0].children[0];
    assert.equal(blog.path, 'pages/blog');
    assert.equal(blog.depth, 1);
    assert.equal(blog.children[0].file.path, 'pages/blog/[slug].tsx');
});

test('the tree : an empty folder made in the panel shows, empty until a file is in it', () => {
    const nodes = tree.buildTree([{ path: 'pages/index.tsx' }], ['pages/docs', 'assets/fonts', '']);
    assert.deepEqual(lines(nodes), ['pages/', '  docs/ (empty)', '  index.tsx', 'assets/ (empty)', '  fonts/ (empty)']);
    assert.equal(nodes[0].empty, false, 'a folder with a file is not empty');
});

test('a search keeps the files whose paths hold every word, with their folders', () => {
    const nodes = tree.buildTree(['pages/blog/index.tsx', 'pages/blog/[slug].tsx', 'pages/about.tsx', 'lib/blog.ts'].map((path) => ({ path })));
    assert.deepEqual(lines(tree.filterTree(nodes, 'blog slug')), ['pages/', '  blog/', '    [slug].tsx']);
    assert.deepEqual(lines(tree.filterTree(nodes, 'BLOG')), ['pages/', '  blog/', '    [slug].tsx', '    index.tsx', 'lib/', '  blog.ts']);
    assert.equal(tree.filterTree(nodes, '  '), nodes, 'no word : the whole tree');
    assert.deepEqual(tree.filterTree(nodes, 'nothing'), []);
});

test('the rows shown : the nodes of the open folders, in order', () => {
    const nodes = tree.buildTree(['pages/blog/index.tsx', 'pages/about.tsx', 'lib/a.ts'].map((path) => ({ path })));
    const closed = new Set(['pages/blog']);
    assert.deepEqual(
        tree.visibleRows(nodes, (node) => !closed.has(node.path)).map((node) => node.path),
        ['pages', 'pages/blog', 'pages/about.tsx', 'lib', 'lib/a.ts'],
    );
});

test('paths : folders, names, the folders a path is in', () => {
    assert.equal(tree.parentOf('pages/blog/index.tsx'), 'pages/blog');
    assert.equal(tree.parentOf('site.config.ts'), '');
    assert.equal(tree.nameOf('pages/blog/index.tsx'), 'index.tsx');
    assert.equal(tree.joinPath('', 'a.ts'), 'a.ts');
    assert.equal(tree.joinPath('lib', 'a.ts'), 'lib/a.ts');
    assert.deepEqual(tree.ancestorsOf('pages/blog/index.tsx'), ['pages', 'pages/blog']);
    assert.deepEqual(tree.ancestorsOf('a.ts'), []);
    assert.ok(tree.isInside('pages/blog/x.tsx', 'pages/blog'));
    assert.ok(tree.isInside('pages/blog', 'pages/blog'));
    assert.ok(!tree.isInside('pages/blog-old/x.tsx', 'pages/blog'), 'a folder whose name starts so is another one');
});

test('a move takes the path itself and what is below it', () => {
    assert.equal(tree.movedPath('pages/blog/index.tsx', 'pages/blog', 'pages/news'), 'pages/news/index.tsx');
    assert.equal(tree.movedPath('pages/blog', 'pages/blog', 'pages/news'), 'pages/news');
    assert.equal(tree.movedPath('pages/blog-old/a.tsx', 'pages/blog', 'pages/news'), null);
});

test('a path the server takes : parts of letters, digits and . - _ ( ) [ ] @ + and spaces inside', () => {
    for (const ok of ['pages/index.tsx', 'pages/blog/[slug].tsx', 'pages/(shop)/cart.tsx', 'public/img/logo@2x.png', 'pages/docs/[[...path]].tsx', 'data/my notes.md', 'pages/über.tsx']) {
        assert.equal(tree.pathProblem(ok), '', ok);
    }
    for (const bad of ['', '/pages/x.tsx', 'pages/', 'pages//x', '../x', 'pages/../x', 'a\\b', 'pages/<x>.tsx', 'pages/ x.tsx', 'pages/x.tsx ', 'a'.repeat(301), 'pages/./x']) {
        assert.notEqual(tree.pathProblem(bad), '', JSON.stringify(bad));
    }
});

test('a copy gets a name no file has', () => {
    const taken = new Set(['pages/about.tsx', 'pages/about-copy.tsx', 'lib', 'README']);
    const has = (path) => taken.has(path);
    assert.equal(tree.copyPathFor('pages/about.tsx', has), 'pages/about-copy-2.tsx');
    assert.equal(tree.copyPathFor('pages/index.tsx', has), 'pages/index-copy.tsx');
    assert.equal(tree.copyPathFor('lib', has), 'lib-copy', 'a folder');
    assert.equal(tree.copyPathFor('README', has), 'README-copy', 'a file without an extension');
    assert.equal(tree.copyPathFor('.env', has), '.env-copy', 'a name which starts with its dot');
});

test('a drop : into another folder, never into itself, nor where it is', () => {
    assert.equal(tree.dropTarget('pages/about.tsx', 'pages/blog'), 'pages/blog/about.tsx');
    assert.equal(tree.dropTarget('pages/about.tsx', ''), 'about.tsx', 'the root');
    assert.equal(tree.dropTarget('pages/blog', 'components'), 'components/blog', 'a folder');
    assert.equal(tree.dropTarget('pages/about.tsx', 'pages'), null, 'where it is');
    assert.equal(tree.dropTarget('pages/blog', 'pages/blog'), null, 'into itself');
    assert.equal(tree.dropTarget('pages/blog', 'pages/blog/posts'), null, 'below itself');
    assert.equal(tree.dropTarget('pages/blog', 'pages/blog-old'), 'pages/blog-old/blog', 'a folder whose name starts so');
});

test('a new file starts as the template of its kind', () => {
    const cases = {
        'pages/about.tsx': 'page',
        'pages/blog/_layout.tsx': 'layout',
        'pages/_middleware.ts': 'middleware',
        'pages/_404.tsx': 'not-found',
        'pages/_error.tsx': 'error-page',
        'pages/api/items.ts': 'endpoint',
        'components/ProductCard.tsx': 'component',
        'lib/format.ts': 'module',
        'pages/notes.md': null,
        'public/app.js': null,
        'components/card.css': null,
        'data/posts.json': null,
    };
    for (const [path, id] of Object.entries(cases)) assert.equal(tree.templateIdFor(path), id, path);
    assert.equal(tree.componentNameOf('components/product-card.tsx'), 'ProductCard');
    assert.equal(tree.componentNameOf('components/Card.tsx'), 'Card');
    assert.equal(tree.componentNameOf('components/404.tsx'), 'New404', 'a name of code starts with a letter');
});

test('the import of a file, as the code of the website writes it', () => {
    assert.equal(tree.importPathOf('components/Card.tsx'), '@/components/Card');
    assert.equal(tree.importPathOf('lib/posts.ts'), '@/lib/posts');
    assert.equal(tree.importPathOf('data/posts.json'), '@/data/posts.json');
    assert.equal(tree.importPathOf('pages/about.tsx'), null, 'a page is a route, not imported');
    assert.equal(tree.importPathOf('public/app.js'), null, 'public/ is sent to the browser');
    assert.equal(tree.importPathOf('README.md'), null);
});

test('the size of the preview : the sides typed are kept between the limits, the page made smaller to fit', () => {
    assert.equal(tree.clampSide('390', 100), 390);
    assert.equal(tree.clampSide(50, 100), 200);
    assert.equal(tree.clampSide(99999, 100), 4000);
    assert.equal(tree.clampSide('abc', 1024), 1024);
    assert.equal(tree.clampSide(-5, 768), 768);
    assert.equal(tree.fitScale({ width: 390, height: 844 }, { width: 800, height: 900 }), 1, 'it fits');
    assert.equal(tree.fitScale({ width: 1440, height: 900 }, { width: 720, height: 900 }), 0.5);
    assert.equal(tree.fitScale({ width: 1000, height: 1000 }, { width: 800, height: 400 }), 0.4, 'the side which fits least');
    assert.equal(tree.fitScale({ width: 1000, height: 1000 }, { width: 0, height: 0 }), 1, 'no room measured yet');
    const ids = tree.DEVICES.map((device) => device.id);
    assert.deepEqual([ids[0], ids[ids.length - 1]], ['fill', 'custom']);
    assert.ok(tree.DEVICES.every((device) => ['fill', 'custom'].includes(device.id) || (device.width >= 200 && device.height >= 200)));
});
