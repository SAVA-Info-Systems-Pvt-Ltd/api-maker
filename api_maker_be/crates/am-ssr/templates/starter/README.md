# __SITE_TITLE__

A website written in TSX and rendered by the server at `/ssr/__ACCOUNT_PATH__/__SITE_NAME__/`. Every page of
`pages/examples/` shows one feature, with comments which say why it is written so : open one, change it, save, and
the preview shows the change.

Docs : https://docs.apimaker.dev/v4/docs/ssr/index.html

## The files

| Path | What it is |
|---|---|
| `site.config.ts` | The settings of the website : title, tables `ctx.db` may reach, auth providers, CSP, cache, SEO, redirects. Values only, read when the file is saved. |
| `libraries.json` | The UI libraries the pages load in the browser (Chart.js here, on one page only). |
| `pages/` | The routes. `index.tsx` is `/`, `about.tsx` is `/about`, `examples/products/[id].tsx` is `/examples/products/:id`. |
| `pages/_layout.tsx` | The HTML around every page : head, navigation, messages, footer. |
| `pages/_middleware.ts` | Code which runs before every page and endpoint. |
| `pages/_404.tsx`, `pages/_error.tsx` | What a path no page answers shows, and what a page which failed shows. |
| `pages/api/*.ts` | Endpoints : functions named after the methods (`GET`, `POST`...) which answer JSON, text or HTML. |
| `components/` | Components the pages share. Import them with `@/components/Card`. |
| `lib/` | Code the pages share. |
| `data/` | JSON the pages import : `import products from '@/data/products.json'`. |
| `public/` | Files sent as they are : `public/styles.css` is `/styles.css`. Link them with `asset('/styles.css')`. |

## The examples

| Page | Shows |
|---|---|
| `/examples/loader` | `loader` : the data of a page, read on the server ; the query of the address ; pagination. |
| `/examples/products/1` | A part of the path which takes a value (`[id]`), `notFound()`, a title made from the data. |
| `/examples/docs/a/b` | `[[...path]]` : any number of parts. |
| `/examples/form` | A form, its `action`, checks with messages, `ctx.flash`, the redirect after a post. |
| `/examples/components` | Components, children, async components, lists, `classNames`, `style`, `raw`. |
| `/examples/cache` | A page kept by the server for 30 seconds, and dropped by a tag. |
| `/examples/cookies` | A preference kept in a cookie. |
| `/examples/client` | A script in the browser : data handed by the server, `fetch` of an endpoint with the CSRF token. |
| `/examples/ui-libraries` | Chart.js from `libraries.json`, loaded by this page only. |
| `/examples/partials` | HTML from an endpoint, swapped in by a script. |
| `/examples/database` | A grid of the rows of a table : `ctx.db` with a search, a sort by column and pages, read on the server. |
| `/examples/database/new` | A form for signed-in visitors which inserts a row : its checks, `ctx.db.saveSingleOrMultiple`, the rule of `data.write`. |
| `/examples/login` | Sign in with an auth provider of the account (`ctx.auth.login`), then back to the page asked for. `/examples/logout` signs out. |
| `/examples/private` | `access` : a page for signed-in visitors, with the contacts the visitor added. The others are sent to `/examples/login`. |
| `/api/hello` | An endpoint : JSON for `GET`, the body of a `POST`. |

## Connect the database and the sign-in

The grid, the form and the private page use the table `mongodb/starter/contacts` (`lib/contacts.ts`), and the sign-in
uses the auth provider `customers`. Until they are there, the pages say what the server answered and what is missing.

1. In a MongoDB instance of the account (named `mongodb` here), make the database `starter` with the table `contacts` :
   `name`, `email`, `company`, `city`, `createdBy`, `createdAt`. Another instance, database or table : change
   `CONTACTS` in `lib/contacts.ts` and the table in `data` of `site.config.ts`.
2. Make a table of users (`customers` : `email`, `password` with hashing, `name`, `groups`) and an
   auth provider (a token generator) named `customers` on it, with `email` as the user name. Add a user to it.
3. Open `/examples/database/new` : the website sends you to `/examples/login`, then back to the form. Save a contact :
   the grid of `/examples/database` shows it, and `/examples/private` lists the contacts you added.

What `site.config.ts` lets the pages do :

- Every visitor reads the contacts (`data.read`).
- A signed-in visitor adds contacts and never changes nor removes one (`data.write` : `requireUser`,
  `allow: ['create']`) ; every row gets the id of the visitor in `createdBy` (`set`), whatever the form sent.

## Rules worth knowing

- Every value written into a page is escaped. HTML which is not is asked for by name (`raw()`) : never give it what
  a visitor wrote.
- An address of the website (`/about`) gets the base path of the website by itself (`/ssr/__ACCOUNT_PATH__/__SITE_NAME__/about`, or
  `/about` behind a domain of its own). Write paths from the root of the website.
- A `<form method="post">` gets its CSRF field by itself. A script which posts sends `x-csrf-token`
  (`window.__AM_SSR__.csrf`).
- A `<script>` gets the nonce of the page by itself. Attributes such as `onclick="..."` do not run (the CSP refuses
  them) : listen to events in a script.
- `ctx.db` reaches nothing until `site.config.ts` lists the table (`data.read`, `data.write`), with the rows each
  visitor may reach (`where: { customer_id: '$user._id' }`).
- `ctx` is one per request : never keep it, nor what a visitor sent, in a variable of a module.
