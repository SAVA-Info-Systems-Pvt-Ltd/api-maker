import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Not found', index: false };

/** The page of a path no page answers, and of `notFound()`. It renders in the layouts of its folder. */
export default function NotFound({ error, ctx }: ErrorProps) {
    return (
        <section class="error-page">
            <p class="error-code">404</p>
            <h1>This page does not exist</h1>
            <p>
                Nothing answers <code>{ctx.path}</code>. {error.message !== 'This page does not exist.' ? error.message : ''}
            </p>
            <a class="button" href="/">Back home</a>
        </section>
    );
}
