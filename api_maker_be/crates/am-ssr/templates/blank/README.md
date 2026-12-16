# __SITE_TITLE__

A website, rendered by the server at `/ssr/__ACCOUNT_PATH__/__SITE_NAME__/`.

- `pages/` : the routes. `index.tsx` is `/`, `about.tsx` would be `/about`, `blog/[slug].tsx` `/blog/:slug`.
- `pages/_layout.tsx` : the HTML around every page. `pages/_404.tsx` : what a path no page answers shows.
- `public/` : files sent as they are (`public/styles.css` is `/styles.css`).
- `site.config.ts` : the settings ; `libraries.json` : the UI libraries of the pages.

The button "New file" of the panel starts a page, a layout, an endpoint or a component from a model. The template
"Starter" has an example of every feature.

Docs : https://docs.apimaker.dev/v4/docs/ssr/index.html
