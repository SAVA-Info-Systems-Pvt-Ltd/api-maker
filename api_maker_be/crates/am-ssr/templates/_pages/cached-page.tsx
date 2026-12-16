import { formatDate } from 'am-ssr';
import type { PageConfig, PageProps } from 'am-ssr';

/**
 * Kept by the server for 5 minutes, sent 10 more while a new one is made : one answer for every anonymous visitor.
 * Nothing of the visitor goes into it (its cookies, its name) : what is kept is shown to everyone.
 * `await ctx.revalidate('news')` (in an action or an endpoint) drops it at once ; a save of the website too.
 */
export const config: PageConfig = {
    title: 'News',
    cache: { maxAge: 300, staleWhileRevalidate: 600, scope: 'public', tags: ['news'], query: ['page'] },
};

export async function loader() {
    return { madeAt: new Date() };
}

export default function News({ data }: PageProps<typeof loader>) {
    return (
        <section>
            <h1>News</h1>
            <p>Made at {formatDate(data.madeAt, 'HH:mm:ss')} UTC.</p>
        </section>
    );
}
