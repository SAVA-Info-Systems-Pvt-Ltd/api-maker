import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Not found', index: false };

export default function NotFound({ error }: ErrorProps) {
    return (
        <section class="error-page">
            <h1>404</h1>
            <p>{error.message || 'This page does not exist.'}</p>
            <p>
                <a href="/">Read the latest posts</a> or <a href="/search">search</a>.
            </p>
        </section>
    );
}
