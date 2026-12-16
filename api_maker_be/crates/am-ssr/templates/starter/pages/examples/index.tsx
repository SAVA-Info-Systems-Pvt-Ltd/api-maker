import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import examples from '@/data/examples.json';
import Card from '@/components/Card';

export const config: PageConfig = {
    title: 'Examples',
    description: 'One page per feature of the SSR websites.',
};

/** The query of the address filters the list : `/examples?tag=Data`. */
export function loader(ctx: PageContext) {
    const tag = typeof ctx.query.tag === 'string' ? ctx.query.tag : '';
    const tags = [...new Set(examples.map((example) => example.tag))];
    return { tag, tags, shown: tag ? examples.filter((example) => example.tag === tag) : examples };
}

export default function Examples({ data }: PageProps<typeof loader>) {
    return (
        <>
            <h1>Examples</h1>
            <p class="lead">Each page shows one feature. Open its file in the editor : the comments say why it is written so.</p>
            <nav class="chips" aria-label="Tags">
                <a class={{ chip: true, active: !data.tag }} href="/examples">All</a>
                {data.tags.map((tag) => (
                    <a class={{ chip: true, active: data.tag === tag }} href={'/examples?tag=' + encodeURIComponent(tag)}>
                        {tag}
                    </a>
                ))}
            </nav>
            <div class="grid">
                {data.shown.map((example) => (
                    <Card title={example.title} href={example.path} tag={example.tag}>
                        {example.summary}
                        <code class="file">{example.file}</code>
                    </Card>
                ))}
            </div>
        </>
    );
}
