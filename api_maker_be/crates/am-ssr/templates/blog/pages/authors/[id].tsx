import { notFound } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { allPosts, authorOf } from '@/lib/posts';
import PostCard from '@/components/PostCard';

export async function loader(ctx: PageContext) {
    const author = authorOf(String(ctx.params.id));
    if (!author) notFound();
    const posts = (await allPosts(ctx)).filter((post) => post.author === author.id);
    return { author, posts };
}

export const config: PageConfig = {
    title: (data) => data.author.name,
    description: (data) => data.author.bio,
};

export default function AuthorPage({ data }: PageProps<typeof loader>) {
    return (
        <>
            <section class="author-card">
                <span class="avatar large" aria-hidden="true">{data.author.name.slice(0, 1)}</span>
                <div>
                    <h1>{data.author.name}</h1>
                    <p class="muted">{data.author.role}</p>
                    <p>{data.author.bio}</p>
                </div>
            </section>
            <h2>Posts</h2>
            <div class="posts">
                {data.posts.map((post) => (
                    <PostCard post={post} />
                ))}
            </div>
        </>
    );
}
