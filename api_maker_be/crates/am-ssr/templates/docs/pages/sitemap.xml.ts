import { escape } from 'am-ssr';
import type { PageContext } from 'am-ssr';
import { allPages } from '@/lib/docs';

/** `/sitemap.xml` : every page of the docs (the one of the server lists the pages without values in their paths). */
export function GET(ctx: PageContext) {
    const home = ctx.site.origin + ctx.site.base;
    const urls = ['/', ...allPages().map((item) => item.path)].map((path) => `<url><loc>${escape(home + (path === '/' && ctx.site.base ? '' : path))}</loc></url>`);
    ctx.setHeader('content-type', 'application/xml; charset=utf-8');
    return ctx.text(`<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${urls.join('\n')}\n</urlset>\n`);
}
