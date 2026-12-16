# __SITE_TITLE__

A website of docs, rendered by the server at `/ssr/__ACCOUNT_PATH__/__SITE_NAME__/`. The pages are in `data/docs.json`, in sections ;
one file of `pages/` shows them all.

| Path | File | What it shows |
|---|---|---|
| `/` | `pages/index.tsx` | The sections and their pages. |
| `/docs/:section/:page` | `pages/docs/[...slug].tsx` | A page : the navigation, its headings (with anchors), the page before and after. `[...slug]` takes the parts of the path. |
| `/search?q=` | `pages/search.tsx` | The pages whose title or text hold the words. |
| `/sitemap.xml` | `pages/sitemap.xml.ts` | Every page of the docs. |

A page is a list of blocks : `p`, `h2`, `h3`, `code` (with `lang`), `list`, `note`, `warning`. Nothing of a page is
written as HTML : a page someone wrote can not slip a script into the website. `components/Blocks.tsx` writes them.

To keep the pages in a table instead, read them in `lib/docs.ts` with `ctx.db` (and list the table in
`site.config.ts`), the pages call those functions only.

Docs : https://docs.apimaker.dev/v4/docs/ssr/index.html
