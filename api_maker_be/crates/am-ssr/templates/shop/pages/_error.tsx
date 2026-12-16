import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Error', index: false };

export default function ErrorPage({ error }: ErrorProps) {
    return (
        <div class="container py-5" style={{ maxWidth: '40rem' }}>
            <h1 class="h3">{error.status === 403 ? 'Not for you' : 'Something went wrong'}</h1>
            <p class="text-body-secondary">{error.message}</p>
            {error.stack && <pre class="bg-body-tertiary p-3 rounded small">{error.stack}</pre>}
            <a class="btn btn-primary" href="/">Back home</a>
        </div>
    );
}
