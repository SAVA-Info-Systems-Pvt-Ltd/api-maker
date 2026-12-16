import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { allPosts, tagsOf } from '@/lib/posts';

export const config: PageConfig = { title: 'Tags', description: 'Every tag of the blog.' };

export async function loader(ctx: PageContext) {
    return { tags: tagsOf(await allPosts(ctx)) };
}

export default function Tags({ data }: PageProps<typeof loader>) {
    return (
        <>
            <h1>Tags</h1>
            <ul class="tag-cloud">
                {data.tags.map(({ tag, count }) => (
                    <li>
                        <a class="tag" href={`/tags/${encodeURIComponent(tag)}`}>
                            #{tag} <span class="count">{count}</span>
                        </a>
                    </li>
                ))}
            </ul>
        </>
    );
}
