import type { PageConfig, PageProps } from 'am-ssr';

export const config: PageConfig = { title: 'Home' };

export default function Home({ ctx }: PageProps) {
    return (
        <section>
            <h1>{ctx.site.title}</h1>
            <p>Change <code>pages/index.tsx</code> and save : the preview shows it.</p>
        </section>
    );
}
