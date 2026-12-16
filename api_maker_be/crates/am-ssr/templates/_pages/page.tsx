import type { PageConfig, PageProps } from 'am-ssr';

export const config: PageConfig = {
    title: 'New page',
    description: 'What this page is about, for search engines and links shared on social networks.',
};

export default function Page({ ctx }: PageProps) {
    return (
        <section>
            <h1>New page</h1>
            <p>This page answers {ctx.path}. Its layouts (_layout.tsx) write the HTML around it.</p>
        </section>
    );
}
