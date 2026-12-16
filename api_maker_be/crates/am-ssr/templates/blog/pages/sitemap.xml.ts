import { escape } from 'am-ssr';
import type { PageConfig, PageContext } from 'am-ssr';
import { allPosts, allAuthors, tagsOf } from '@/lib/posts';

/**
 * `/sitemap.xml` of the blog. The server makes one by itself, of the pages whose paths take no value ; a website
 * which has a page or an endpoint at that path answers with its own : this one lists the posts, tags and authors.
 */
export const config: PageConfig = { cache: { maxAge: 3600, scope: 'public', tags: ['posts'] } };

export async function GET(ctx: PageContext) {
    const home = ctx.site.origin + ctx.site.base;
    const posts = await allPosts(ctx);
    const urls: { path: string; modified?: string; priority: number }[] = [
        { path: '/', modified: posts[0]?.date, priority: 1 },
        { path: '/about', priority: 0.3 },
        { path: '/tags', priority: 0.4 },
        ...posts.map((post) => ({ path: `/posts/${encodeURIComponent(post.slug)}`, modified: post.date, priority: 0.8 })),
        ...tagsOf(posts).map(({ tag }) => ({ path: `/tags/${encodeURIComponent(tag)}`, priority: 0.4 })),
        ...allAuthors().map((author) => ({ path: `/authors/${encodeURIComponent(author.id)}`, priority: 0.3 })),
    ];
    const body = urls
        .map(
            (url) =>
                `<url><loc>${escape(home + (url.path === '/' && ctx.site.base ? '' : url.path))}</loc>` +
                (url.modified ? `<lastmod>${url.modified}</lastmod>` : '') +
                `<priority>${url.priority.toFixed(1)}</priority></url>`,
        )
        .join('\n');
    ctx.setHeader('content-type', 'application/xml; charset=utf-8');
    return ctx.text(`<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${body}\n</urlset>\n`);
}
