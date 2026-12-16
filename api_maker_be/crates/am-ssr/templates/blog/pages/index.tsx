import { paginate } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { allPosts } from '@/lib/posts';
import PostCard from '@/components/PostCard';
import Pager from '@/components/Pager';

export const config: PageConfig = {
    title: 'Latest posts',
    // The query names which make another page : `?page=2` does, `?utm_source=...` does not.
    cache: { maxAge: 300, staleWhileRevalidate: 600, scope: 'public', tags: ['posts'], query: ['page'] },
};

export async function loader(ctx: PageContext) {
    const posts = await allPosts(ctx);
    const pages = paginate({ page: String(ctx.query.page ?? '1'), perPage: 6, total: posts.length });
    if (pages.page !== Number(ctx.query.page ?? 1) && ctx.query.page !== undefined) ctx.notFound();
    return { posts: posts.slice(pages.skip, pages.skip + pages.limit), pages };
}

export default function Home({ data, ctx }: PageProps<typeof loader>) {
    const [first, ...rest] = data.posts;
    return (
        <>
            {data.pages.page === 1 && (
                <section class="intro">
                    <h1>{ctx.site.title}</h1>
                    <p class="lead">Notes on building websites, data and the web.</p>
                </section>
            )}
            {first && data.pages.page === 1 ? <PostCard post={first} large /> : first && <PostCard post={first} />}
            <div class="posts">
                {rest.map((post) => (
                    <PostCard post={post} />
                ))}
            </div>
            <Pager pages={data.pages} path="/" />
        </>
    );
}
