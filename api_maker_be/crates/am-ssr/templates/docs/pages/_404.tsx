import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Not found', index: false };

export default function NotFound({ error, ctx }: ErrorProps) {
    return (
        <main class="home">
            <h1>Not found</h1>
            <p>{error.message || `Nothing answers ${ctx.path}.`}</p>
            <p>
                <a href="/">All the docs</a> · <a href="/search">Search</a>
            </p>
        </main>
    );
}
