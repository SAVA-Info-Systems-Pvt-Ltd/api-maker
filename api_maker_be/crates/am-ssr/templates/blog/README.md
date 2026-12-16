# __SITE_TITLE__

A blog, rendered by the server at `/ssr/__ACCOUNT_PATH__/__SITE_NAME__/`. Posts are in `data/posts.json` ; `lib/posts.ts`
reads them, and says how to read them from a table of the account instead.

## The pages

| Path | File | What it shows |
|---|---|---|
| `/` | `pages/index.tsx` | The latest posts, 6 per page, the first one large. Kept by the server for 5 minutes. |
| `/posts/:slug` | `pages/posts/[slug].tsx` | A post : Open Graph, canonical address, JSON-LD for search engines, reading time, the posts next to it. |
| `/tags`, `/tags/:tag` | `pages/tags/` | The tags with their counts, the posts of a tag. |
| `/authors/:id` | `pages/authors/[id].tsx` | An author and its posts. |
| `/search?q=` | `pages/search.tsx` | Posts whose title, summary or tags hold the words. |
| `/rss.xml` | `pages/rss.xml.ts` | The RSS feed. |
| `/sitemap.xml`, `/robots.txt` | made by the server | The pages without values in their paths, and the posts (the post page says `sitemap`). |

## Posts from a table

1. Make a table `posts` (`slug`, `title`, `summary`, `date`, `tags`, `author`, `blocks`) in a database of the account.
2. List it in `site.config.ts` : `data: { read: ['mongodb/blog/posts'] }`.
3. In `lib/posts.ts`, set `SOURCE` to `'table'` and name the table in `TABLE`.

When a post is saved by an API, drop the kept pages : `await ctx.revalidate('posts')` in an endpoint, or a save of
the website.

Docs : https://docs.apimaker.dev/v4/docs/ssr/index.html
