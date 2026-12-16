import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Error', index: false };

/**
 * The page of a page which failed : what it threw (`error(400, '...')`, `forbidden()`), or what went wrong. A visitor
 * sees the message of an error thrown on purpose ; for the others, a sentence, while the preview shows where.
 */
export default function ErrorPage({ error, ctx }: ErrorProps) {
    return (
        <section class="error-page">
            <p class="error-code">{error.status}</p>
            <h1>{error.status === 401 ? 'Please sign in' : error.status === 403 ? 'Not for you' : 'Something went wrong'}</h1>
            <p>{error.message}</p>
            {error.stack && <pre class="stack">{error.stack}</pre>}
            <a class="button" href="/">Back home</a>
            {ctx.dev && <p class="muted">Only the preview shows where an error comes from.</p>}
        </section>
    );
}
