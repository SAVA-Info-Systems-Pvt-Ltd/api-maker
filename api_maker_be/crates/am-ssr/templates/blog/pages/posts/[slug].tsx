import { formatDate, notFound, serialize } from 'am-ssr';
import type { Head, PageConfig, PageContext, PageProps } from 'am-ssr';
import { allPosts, authorOf, postOf, readingTime } from '@/lib/posts';
import Blocks from '@/components/Blocks';
import PostCard from '@/components/PostCard';

export async function loader(ctx: PageContext) {
    const post = await postOf(ctx, String(ctx.params.slug));
    if (!post) notFound('This post does not exist, or not any more.');
    const posts = await allPosts(ctx);
    const index = posts.findIndex((other) => other.slug === post.slug);
    return {
        post,
        author: authorOf(post.author),
        minutes: readingTime(post),
        newer: posts[index - 1] ?? null,
        older: posts[index + 1] ?? null,
    };
}

export const config: PageConfig = {
    title: (data) => data.post.title,
    description: (data) => data.post.summary,
    canonical: (data) => `/posts/${data.post.slug}`,
    image: '/og.png',
};

/** Open Graph says it is an article, with its date and its tags ; JSON-LD tells search engines the same. */
export function head({ data }: PageProps<typeof loader>): Head {
    const { post, author } = data;
    return {
        meta: [
            { property: 'og:type', content: 'article' },
            { property: 'article:published_time', content: post.date },
            ...post.tags.map((tag) => ({ property: 'article:tag', content: tag })),
            { name: 'author', content: author?.name ?? '' },
        ],
    };
}

export default function PostPage({ data, ctx }: PageProps<typeof loader>) {
    const { post, author } = data;
    const structured = {
        '@context': 'https://schema.org',
        '@type': 'BlogPosting',
        headline: post.title,
        description: post.summary,
        datePublished: post.date,
        author: author ? { '@type': 'Person', name: author.name } : undefined,
        url: ctx.site.origin + ctx.site.base + '/posts/' + post.slug,
    };
    return (
        <article class="post">
            <header class="post-header">
                <div class="post-meta">
                    <time datetime={post.date}>{formatDate(post.date, 'dddd D MMMM YYYY')}</time> · {data.minutes} min read
                </div>
                <h1>{post.title}</h1>
                <p class="lead">{post.summary}</p>
                {author && (
                    <a class="author" href={`/authors/${author.id}`}>
                        <span class="avatar" aria-hidden="true">{author.name.slice(0, 1)}</span>
                        {author.name}, {author.role}
                    </a>
                )}
            </header>
            <div class="prose">
                <Blocks blocks={post.blocks} />
            </div>
            <p class="tags">
                {post.tags.map((tag) => (
                    <a class="tag" href={`/tags/${encodeURIComponent(tag)}`}>#{tag}</a>
                ))}
            </p>
            <nav class="post-nav">
                {data.newer ? <PostCard post={data.newer} /> : <span />}
                {data.older ? <PostCard post={data.older} /> : <span />}
            </nav>
            {/* Data for search engines : `serialize` writes JSON a script can hold. */}
            <script type="application/ld+json">{serialize(structured)}</script>
            {/* highlight.js is in libraries.json for /posts/* : it colours the code once the page is read. */}
            <script>{`document.addEventListener('DOMContentLoaded', () => window.hljs && hljs.highlightAll());`}</script>
        </article>
    );
}
