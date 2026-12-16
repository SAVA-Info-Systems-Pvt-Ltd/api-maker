/* eslint-disable */
// The content of the tours, as the tests read it.
const fs = require('node:fs');
const path = require('node:path');
const { load, ROOT } = (() => {
    const loader = require('../support/loader');
    return { load: loader.load, ROOT: path.join(__dirname, '../..') };
})();

const { PANEL_SECTIONS, PANEL_PATHS } = load('src/app/shared/c/product-tour/content/index.ts');
const { PANEL_GUIDES } = load('src/app/shared/c/product-tour/guides/index.ts');
const { TOUR_VIDEOS } = load('src/app/shared/c/product-tour/tour-videos.ts');
const { DASH_PAGES } = load('src/app/modules/dashboard/am-welcome/page-registry.ts', { '../../../enums/shared/EUserType': { EUserType: { ADMIN: 'ADMIN', DEVELOPER: 'DEVELOPER', ROOT: 'ROOT' } } });

const allSteps = (sections) => sections.reduce((all, section) => all.concat(section.steps), []);
const adminSections = PANEL_SECTIONS.filter((section) => !section.root);
const rootSections = PANEL_SECTIONS.filter((section) => section.root);

/** Every template of the panel. */
function templates(folder = path.join(ROOT, 'src/app'), found = []) {
    for (const entry of fs.readdirSync(folder, { withFileTypes: true })) {
        const full = path.join(folder, entry.name);
        if (entry.isDirectory()) templates(full, found);
        else if (entry.name.endsWith('.html')) found.push(full);
    }
    return found;
}

function allTemplates() {
    return [...templates(), ...templates(path.join(ROOT, 'common/app'))];
}

module.exports = { ROOT, PANEL_SECTIONS, PANEL_PATHS, PANEL_GUIDES, TOUR_VIDEOS, DASH_PAGES, allSteps, adminSections, rootSections, allTemplates };
