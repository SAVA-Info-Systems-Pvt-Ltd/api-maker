import type { PageConfig, PageProps } from 'am-ssr';
import { allAuthors } from '@/lib/posts';

export const config: PageConfig = {
    title: 'About',
    description: 'Who writes this blog, and how it is made.',
};

export default function About({ ctx }: PageProps) {
    return (
        <article class="prose">
            <h1>About {ctx.site.title}</h1>
            <p>
                This blog is a website : pages in TSX, rendered by the server, kept for a few minutes, and sent as
                plain HTML. There is no script to run before you read.
            </p>
            <h2>The authors</h2>
            <ul>
                {allAuthors().map((author) => (
                    <li>
                        <a href={`/authors/${author.id}`}>{author.name}</a>, {author.role}. {author.bio}
                    </li>
                ))}
            </ul>
        </article>
    );
}
