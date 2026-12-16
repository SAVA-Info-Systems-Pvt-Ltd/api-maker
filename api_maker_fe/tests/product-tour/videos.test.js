/* eslint-disable */
// The videos of the tours : every slug is real, and a person meets a video once in a tour.
//
//   node --test tests/product-tour/videos.test.js
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { TOUR_VIDEOS, ROOT, PANEL_SECTIONS, allSteps, adminSections, rootSections } = require('./tour-content');

const slugs = new Set(TOUR_VIDEOS.map((video) => video.slug));

/** The videos of some sections : of their steps, and of their finish cards. */
function videosOf(sections) {
    return [...allSteps(sections).flatMap((step) => step.videos || []), ...sections.map((section) => section.finishVideo).filter(Boolean)];
}

/** The videos of the slides which suggest Launchpad, read from their file. */
function launchpadVideos() {
    const text = fs.readFileSync(path.join(ROOT, 'src/app/shared/c/launchpad-hint/launchpad-hint-slides.ts'), 'utf8');
    return [...text.matchAll(/videoOf\('([a-z0-9-]+)'\)/g)].map((match) => match[1]);
}

test('the list holds the videos the tours show, and no other', () => {
    const shown = new Set([...videosOf(PANEL_SECTIONS), ...launchpadVideos()]);
    assert.deepEqual([...slugs].filter((slug) => !shown.has(slug)), []);
    for (const video of TOUR_VIDEOS) {
        assert.match(video.slug, /^[a-z0-9-]+$/);
        assert.ok(video.seconds > 0, video.slug);
        assert.ok(video.title, video.slug);
    }
});

test('every slug of a step is real', () => {
    for (const slug of videosOf(PANEL_SECTIONS)) assert.ok(slugs.has(slug), slug);
    for (const slug of launchpadVideos()) assert.ok(slugs.has(slug), slug);
});

test('a person meets a video once in a tour', () => {
    for (const [name, videos] of [['admin', videosOf(adminSections)], ['root', videosOf(rootSections)], ['launchpad', launchpadVideos()]]) {
        const twice = videos.filter((slug, at) => videos.indexOf(slug) !== at);
        assert.deepEqual(twice, [], `${name} : twice`);
    }
});
