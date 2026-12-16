import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Not found', index: false };

/** What a path no page answers shows, and `notFound()`. It renders in the layouts of its folder. */
export default function NotFound({ ctx }: ErrorProps) {
    return (
        <section>
            <h1>404</h1>
            <p>Nothing answers {ctx.path}.</p>
            <a href="/">Back home</a>
        </section>
    );
}
