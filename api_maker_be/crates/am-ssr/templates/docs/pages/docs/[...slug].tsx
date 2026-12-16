import { notFound } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import { headingsOf, placed } from '@/lib/docs';
import Blocks from '@/components/Blocks';
import Sidebar from '@/components/Sidebar';

/**
 * Every page of the docs : `[...slug]` takes the parts of the path after /docs (`['guides', 'routing']`). A path
 * which names no page is the page of 404.
 */
export function loader(ctx: PageContext) {
    const parts = Array.isArray(ctx.params.slug) ? ctx.params.slug : [String(ctx.params.slug)];
    const found = placed(parts);
    if (!found) notFound('No page of the docs has this address.');
    return { ...found, headings: headingsOf(found.page) };
}

export const config: PageConfig = {
    title: (data) => data.page.title,
    description: (data) => data.page.summary,
    canonical: (data) => data.path,
};

export default function DocPage({ data }: PageProps<typeof loader>) {
    return (
        <div class="docs">
            <Sidebar current={data.path} />
            <article class="content">
                <p class="crumb">{data.section.title}</p>
                <h1>{data.page.title}</h1>
                <p class="lead">{data.page.summary}</p>
                <Blocks blocks={data.page.blocks} />
                <nav class="pager" aria-label="Pages">
                    {data.previous ? <a href={data.previous.path}>← {data.previous.title}</a> : <span />}
                    {data.next ? <a href={data.next.path}>{data.next.title} →</a> : <span />}
                </nav>
                <script>{`document.addEventListener('DOMContentLoaded', () => window.hljs && hljs.highlightAll());`}</script>
            </article>
            {data.headings.length > 0 && (
                <aside class="toc">
                    <p class="sidebar-title">On this page</p>
                    <ul>
                        {data.headings.map((heading) => (
                            <li class={`level-${heading.level}`}>
                                <a href={`#${heading.id}`}>{heading.text}</a>
                            </li>
                        ))}
                    </ul>
                </aside>
            )}
        </div>
    );
}
