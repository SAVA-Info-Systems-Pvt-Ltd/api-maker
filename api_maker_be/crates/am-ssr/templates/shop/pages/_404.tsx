import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Not found', index: false };

export default function NotFound({ error }: ErrorProps) {
    return (
        <div class="container text-center py-5">
            <i class="bi bi-signpost-split fs-1 text-body-secondary" aria-hidden="true"></i>
            <h1 class="h3 mt-3">Not found</h1>
            <p class="text-body-secondary">{error.message || 'This page does not exist.'}</p>
            <a class="btn btn-primary" href="/products">Back to the shop</a>
        </div>
    );
}
