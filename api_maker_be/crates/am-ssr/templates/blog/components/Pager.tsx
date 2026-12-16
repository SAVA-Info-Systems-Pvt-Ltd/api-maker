import type { Pagination } from 'am-ssr';

/** Newer and older pages of a list. */
export default function Pager({ pages, path }: { pages: Pagination; path: string }) {
    if (pages.pages <= 1) return null;
    const href = (page: number) => (page === 1 ? path : `${path}?page=${page}`);
    return (
        <nav class="pager" aria-label="Pages">
            {pages.hasPrevious ? <a href={href(pages.previous!)} rel="prev">← Newer</a> : <span />}
            <span class="muted">
                Page {pages.page} of {pages.pages}
            </span>
            {pages.hasNext ? <a href={href(pages.next!)} rel="next">Older →</a> : <span />}
        </nav>
    );
}
