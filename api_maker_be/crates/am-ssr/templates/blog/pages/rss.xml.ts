import { escape } from 'am-ssr';
import type { PageConfig, PageContext } from 'am-ssr';
import { allPosts } from '@/lib/posts';

/** `/rss.xml` : the 20 latest posts. Kept 10 minutes, dropped with the tag `posts`. */
export const config: PageConfig = { cache: { maxAge: 600, scope: 'public', tags: ['posts'] } };

export async function GET(ctx: PageContext) {
    // The addresses of a feed are whole : the origin and the base path of the website.
    const home = ctx.site.origin + ctx.site.base;
    const posts = (await allPosts(ctx)).slice(0, 20);
    const items = posts
        .map((post) => {
            const link = `${home}/posts/${encodeURIComponent(post.slug)}`;
            return (
                `<item><title>${escape(post.title)}</title><link>${link}</link><guid isPermaLink="true">${link}</guid>` +
                `<pubDate>${new Date(post.date + 'T00:00:00Z').toUTCString()}</pubDate>` +
                post.tags.map((tag) => `<category>${escape(tag)}</category>`).join('') +
                `<description>${escape(post.summary)}</description></item>`
            );
        })
        .join('');
    const title = escape(ctx.site.title ?? ctx.site.name);
    const xml =
        `<?xml version="1.0" encoding="UTF-8"?>\n<rss version="2.0" xmlns:atom="http://www.w3.org/2005/Atom"><channel>` +
        `<title>${title}</title><link>${home}/</link><description>The latest posts of ${title}</description>` +
        `<atom:link href="${home}/rss.xml" rel="self" type="application/rss+xml"/>${items}</channel></rss>`;
    ctx.setHeader('content-type', 'application/rss+xml; charset=utf-8');
    return ctx.text(xml);
}
