import type { Pagination as Pages } from 'am-ssr';

/** The links of a list of pages, from `paginate()` : `href(page)` is the address of a page. */
export default function Pagination({ pages, href }: { pages: Pages; href: (page: number) => string }) {
    if (pages.pages <= 1) return null;
    return (
        <nav class="pagination" aria-label="Pages">
            {pages.hasPrevious ? <a href={href(pages.previous!)} rel="prev">← Previous</a> : <span class="disabled">← Previous</span>}
            {pages.items.map((item) =>
                item === '…' ? (
                    <span class="gap">…</span>
                ) : (
                    <a href={href(item)} class={{ current: item === pages.page }} aria-current={item === pages.page ? 'page' : undefined}>
                        {item}
                    </a>
                ),
            )}
            {pages.hasNext ? <a href={href(pages.next!)} rel="next">Next →</a> : <span class="disabled">Next →</span>}
        </nav>
    );
}
