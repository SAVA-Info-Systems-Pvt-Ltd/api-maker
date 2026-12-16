import { formatDate } from 'am-ssr';
import type { Post } from '@/lib/posts';
import { authorOf, readingTime } from '@/lib/posts';

/** A post in a list : large for the first one of the home page. */
export default function PostCard({ post, large = false }: { post: Post; large?: boolean }) {
    const author = authorOf(post.author);
    return (
        <article class={{ 'post-card': true, large }}>
            <div class="post-meta">
                <time datetime={post.date}>{formatDate(post.date, 'D MMM YYYY')}</time> · {readingTime(post)} min read
            </div>
            <h2>
                <a href={`/posts/${post.slug}`}>{post.title}</a>
            </h2>
            <p>{post.summary}</p>
            <div class="post-footer">
                {author && (
                    <a class="author" href={`/authors/${author.id}`}>
                        <span class="avatar" aria-hidden="true">{author.name.slice(0, 1)}</span>
                        {author.name}
                    </a>
                )}
                <span class="tags">
                    {post.tags.map((tag) => (
                        <a class="tag" href={`/tags/${encodeURIComponent(tag)}`}>#{tag}</a>
                    ))}
                </span>
            </div>
        </article>
    );
}
