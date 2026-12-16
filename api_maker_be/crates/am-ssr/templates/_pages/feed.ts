import { escape } from 'am-ssr';
import type { PageConfig, PageContext } from 'am-ssr';

/** `pages/feed.xml.ts` is `/feed.xml` : an RSS feed of the latest items. Kept for 10 minutes. */
export const config: PageConfig = { cache: { maxAge: 600, scope: 'public', tags: ['feed'] } };

const ITEMS = [{ slug: 'hello', title: 'Hello', summary: 'The first post.', date: '2026-01-01' }];

export function GET(ctx: PageContext) {
    // An address in a feed is whole : the origin and the base path of the website.
    const home = ctx.site.origin + ctx.site.base;
    const items = ITEMS.map(
        (item) =>
            `<item><title>${escape(item.title)}</title><link>${home}/posts/${encodeURIComponent(item.slug)}</link>` +
            `<guid>${home}/posts/${encodeURIComponent(item.slug)}</guid><pubDate>${new Date(item.date).toUTCString()}</pubDate>` +
            `<description>${escape(item.summary)}</description></item>`,
    ).join('');
    const xml = `<?xml version="1.0" encoding="UTF-8"?><rss version="2.0"><channel><title>${escape(ctx.site.title ?? ctx.site.name)}</title><link>${home}/</link><description>The latest posts</description>${items}</channel></rss>`;
    ctx.setHeader('content-type', 'application/rss+xml; charset=utf-8');
    return ctx.text(xml);
}
