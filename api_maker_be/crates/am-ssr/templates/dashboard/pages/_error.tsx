import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Error' };

/** A 403 (a page of a group the person is not in), or what failed. */
export default function ErrorPage({ error }: ErrorProps) {
    return (
        <div class="text-center py-5">
            <i class={`bi ${error.status === 403 ? 'bi-shield-lock' : 'bi-exclamation-triangle'} fs-1 text-body-secondary`} aria-hidden="true"></i>
            <h1 class="h4 mt-3">{error.status === 403 ? 'This page is for another group' : 'Something went wrong'}</h1>
            <p class="text-body-secondary">{error.message}</p>
            {error.stack && <pre class="text-start bg-body p-3 rounded small">{error.stack}</pre>}
            <a class="btn btn-primary" href="/">Overview</a>
        </div>
    );
}
