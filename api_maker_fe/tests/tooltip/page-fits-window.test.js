/* eslint-disable */
// In a window narrower than 1349px (or a zoomed one) the light theme scrolled sideways while the dark one fitted : only
// the dark theme replaced the min-width of styles.scss. The logo and the menus of the top bar left the screen, and a
// tooltip placed past the width of the window was narrowed to a letter a line. Both themes must fit the page the same way.
//
//   node --test tests/
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const STYLES = path.join(__dirname, '../../src/assets/styles');

// the min-width of the first `body { … }` block of a theme : nested in html.DARK or html.LIGHT, so it beats styles.scss
const bodyMinWidth = (file) => {
    const source = fs.readFileSync(path.join(STYLES, file), 'utf8');
    return /\n\s*body\s*\{[^}]*?min-width:\s*([^;]+);/.exec(source)?.[1];
};

test('both themes fit the page to the window', () => {
    const dark = bodyMinWidth('colors-dark.scss');
    assert.ok(dark?.includes('100vw'), `dark theme : ${dark}`);
    assert.equal(bodyMinWidth('colors-light.scss'), dark);
});
