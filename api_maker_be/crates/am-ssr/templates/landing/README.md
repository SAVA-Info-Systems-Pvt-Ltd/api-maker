# __SITE_TITLE__

A product page made with Tailwind CSS, rendered by the server at `/ssr/__ACCOUNT_PATH__/__SITE_NAME__/`.

| Path | File | What it shows |
|---|---|---|
| `/` | `pages/index.tsx` | A hero, features, words of customers, questions (`<details>`, no script), and a form for the newsletter. Kept 10 minutes. |
| `/pricing` | `pages/pricing.tsx` | Three plans ; `?billing=yearly` shows the yearly prices (a link, no script). |
| `/subscribe` | `pages/subscribe.ts` | What the forms of the newsletter post to : checks the address, keeps it, goes back with a message. |

Tailwind comes from `libraries.json` (its build for browsers) : write its classes in the pages, its theme in the
`<style type="text/tailwindcss">` of `pages/_layout.tsx`.

## Keep the addresses of the newsletter

1. Make a table `subscribers` (`email` unique, `createdAt`) in the database `marketing` of a MongoDB instance.
2. It is listed in `site.config.ts` already, with `allow: ['create']` : the website adds addresses and never reads,
   changes nor removes one. Change the instance or the database there and in `lib/newsletter.ts` if yours differ.

Docs : https://docs.apimaker.dev/v4/docs/ssr/index.html
