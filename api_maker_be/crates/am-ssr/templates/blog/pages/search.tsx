import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { allPosts, search } from '@/lib/posts';
import PostCard from '@/components/PostCard';

export const config: PageConfig = {
    title: 'Search',
    // A page of results is no page for search engines.
    index: false,
    cache: { maxAge: 60, scope: 'public', query: ['q'] },
};

export async function loader(ctx: PageContext) {
    const q = String(ctx.query.q ?? '').slice(0, 100);
    return { q, found: q ? search(await allPosts(ctx), q) : [] };
}

export default function Search({ data }: PageProps<typeof loader>) {
    return (
        <>
            <h1>Search</h1>
            <form method="get" class="search-large" role="search">
                <input type="search" name="q" value={data.q} placeholder="Words of a title, a summary or a tag" autofocus />
                <button type="submit">Search</button>
            </form>
            {data.q && (
                <p class="muted">
                    {data.found.length} {data.found.length === 1 ? 'post' : 'posts'} for “{data.q}”
                </p>
            )}
            <div class="posts">
                {data.found.map((post) => (
                    <PostCard post={post} />
                ))}
            </div>
        </>
    );
}
