import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Not found', index: false };

export default function NotFound({ ctx }: ErrorProps) {
    return (
        <section>
            <h1>404</h1>
            <p>Nothing answers {ctx.path}.</p>
            <a href="/">Back home</a>
        </section>
    );
}
