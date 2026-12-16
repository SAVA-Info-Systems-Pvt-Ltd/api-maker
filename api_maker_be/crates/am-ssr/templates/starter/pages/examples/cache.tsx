import { formatDate } from 'am-ssr';
import type { PageConfig, PageProps } from 'am-ssr';

/**
 * The server keeps the answer of this page for 30 seconds, then sends it for 60 more while it makes a new one. One
 * answer for every anonymous visitor (`scope: 'public'`) : a signed-in visitor gets a page of its own, never one made
 * for someone else. A page which shows what depends on the visitor (its cookies, its name) is not kept for everyone.
 *
 * The preview of the panel never keeps pages : open the website at its own address to see the time stand still.
 * A save of the website drops every kept page ; `ctx.revalidate('clock')` drops the pages of the tag `clock`.
 */
export const config: PageConfig = {
    title: 'Cache',
    description: 'A page kept by the server, and dropped by a tag.',
    cache: { maxAge: 30, staleWhileRevalidate: 60, scope: 'public', tags: ['clock'] },
};

export function loader() {
    return { renderedAt: new Date() };
}

export default function CacheExample({ data }: PageProps<typeof loader>) {
    return (
        <>
            <h1>Cache</h1>
            <p class="lead">
                This page was rendered at <strong>{formatDate(data.renderedAt, 'HH:mm:ss')}</strong> UTC. Reload : the time stays
                the same for 30 seconds.
            </p>
            {/* A form which posts to an endpoint : it gets its CSRF token by itself too. */}
            <form method="post" action="/api/revalidate">
                <input type="hidden" name="tag" value="clock" />
                <input type="hidden" name="back" value="/examples/cache" />
                <button type="submit">Drop the kept page now</button>
            </form>
            <p class="muted">
                The header <code>x-am-cache</code> of the answer says <code>HIT</code> when the page came from the cache.
            </p>
        </>
    );
}
