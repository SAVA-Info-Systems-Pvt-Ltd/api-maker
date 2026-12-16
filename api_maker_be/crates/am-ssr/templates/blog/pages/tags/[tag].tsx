import { notFound } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { allPosts } from '@/lib/posts';
import PostCard from '@/components/PostCard';

export async function loader(ctx: PageContext) {
    const tag = String(ctx.params.tag);
    const posts = (await allPosts(ctx)).filter((post) => post.tags.includes(tag));
    if (posts.length === 0) notFound(`No post has the tag #${tag}.`);
    return { tag, posts };
}

export const config: PageConfig = {
    title: (data) => `#${data.tag}`,
    description: (data) => `The posts of the tag ${data.tag}.`,
};

export default function Tag({ data }: PageProps<typeof loader>) {
    return (
        <>
            <p>
                <a href="/tags">← Tags</a>
            </p>
            <h1>#{data.tag}</h1>
            <p class="lead">
                {data.posts.length} {data.posts.length === 1 ? 'post' : 'posts'}
            </p>
            <div class="posts">
                {data.posts.map((post) => (
                    <PostCard post={post} />
                ))}
            </div>
        </>
    );
}
