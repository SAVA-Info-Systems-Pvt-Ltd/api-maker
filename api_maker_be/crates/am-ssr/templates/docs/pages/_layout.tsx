import { asset } from 'am-ssr';
import type { LayoutProps } from 'am-ssr';

/** The bar at the top of every page : the name of the docs and the search. */
export default function Layout({ children, ctx }: LayoutProps) {
    return (
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="icon" href={asset('/favicon.svg')} type="image/svg+xml" />
                <link rel="stylesheet" href={asset('/styles.css')} />
            </head>
            <body>
                <header class="topbar">
                    <a class="brand" href="/">
                        <img src={asset('/favicon.svg')} alt="" width="24" height="24" />
                        {ctx.site.title} <span class="muted">docs</span>
                    </a>
                    <form method="get" action="/search" role="search">
                        <input type="search" name="q" placeholder="Search the docs" aria-label="Search the docs" />
                    </form>
                </header>
                {children}
            </body>
        </html>
    );
}
