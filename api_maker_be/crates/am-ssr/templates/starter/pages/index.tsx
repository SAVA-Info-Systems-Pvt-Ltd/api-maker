import type { PageConfig, PageProps } from 'am-ssr';
import examples from '@/data/examples.json';
import Card from '@/components/Card';

export const config: PageConfig = {
    title: 'Home',
    description: 'A website in TSX, rendered by the server, with one example per feature.',
    // Kept by the server for a minute, the same page for every anonymous visitor.
    cache: { maxAge: 60, scope: 'public' },
};

export default function Home({ ctx }: PageProps) {
    return (
        <>
            <section class="hero">
                <p class="eyebrow">Server-side rendered</p>
                <h1>{ctx.site.title}</h1>
                <p class="lead">
                    Pages written in TSX, rendered by the server, with data of your tables, signed-in visitors and forms. Every
                    value is escaped, every form has its CSRF token, and a page reads only the tables the website lists.
                </p>
                <div class="actions">
                    <a class="button" href="/examples">See the examples</a>
                    <a class="button button-ghost" href="/about">How it works</a>
                </div>
            </section>
            <section>
                <h2>Start with an example</h2>
                <div class="grid">
                    {examples.slice(0, 6).map((example) => (
                        <Card title={example.title} href={example.path} tag={example.tag}>
                            {example.summary}
                        </Card>
                    ))}
                </div>
            </section>
        </>
    );
}
