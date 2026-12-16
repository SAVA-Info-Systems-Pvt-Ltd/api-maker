import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Error', index: false };

/**
 * What a page which failed shows : `error.status`, and `error.message` (the message of an error thrown on purpose,
 * a sentence for the others). `error.stack` is there in the preview of the panel only.
 */
export default function ErrorPage({ error }: ErrorProps) {
    return (
        <section>
            <h1>{error.status}</h1>
            <p>{error.message}</p>
            {error.stack && <pre>{error.stack}</pre>}
        </section>
    );
}
