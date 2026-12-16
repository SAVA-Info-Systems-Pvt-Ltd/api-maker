import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { search } from '@/lib/docs';

export const config: PageConfig = { title: 'Search', index: false, cache: { maxAge: 3600, scope: 'public', query: ['q'] } };

export function loader(ctx: PageContext) {
    const q = String(ctx.query.q ?? '').slice(0, 100);
    return { q, found: search(q) };
}

export default function Search({ data }: PageProps<typeof loader>) {
    return (
        <main class="home">
            <h1>Search</h1>
            <form method="get" class="search-large" role="search">
                <input type="search" name="q" value={data.q} placeholder="Words of a page" autofocus />
                <button type="submit">Search</button>
            </form>
            {data.q && <p class="muted">{data.found.length} {data.found.length === 1 ? 'page' : 'pages'} for “{data.q}”</p>}
            <ul class="results">
                {data.found.map((item) => (
                    <li>
                        <a href={item.path}>{item.page.title}</a>
                        <span class="muted"> · {item.section.title}</span>
                        <p>{item.page.summary}</p>
                    </li>
                ))}
            </ul>
        </main>
    );
}
