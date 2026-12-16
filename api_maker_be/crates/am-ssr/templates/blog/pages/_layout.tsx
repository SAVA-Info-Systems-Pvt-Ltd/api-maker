import { asset } from 'am-ssr';
import type { LayoutProps } from 'am-ssr';

/** The HTML around every page of the blog. */
export default function Layout({ children, ctx }: LayoutProps) {
    return (
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="icon" href={asset('/favicon.svg')} type="image/svg+xml" />
                <link rel="stylesheet" href={asset('/styles.css')} />
                <link rel="alternate" type="application/rss+xml" title={ctx.site.title} href="/rss.xml" />
            </head>
            <body>
                <header class="header">
                    <a class="brand" href="/">{ctx.site.title}</a>
                    <nav class="nav">
                        <a href="/tags">Tags</a>
                        <a href="/about">About</a>
                        <form method="get" action="/search" role="search" class="search">
                            <input type="search" name="q" placeholder="Search" aria-label="Search the blog" />
                        </form>
                    </nav>
                </header>
                <main class="main">{children}</main>
                <footer class="footer">
                    <p>
                        © {new Date().getFullYear()} {ctx.site.title} · <a href="/rss.xml">RSS</a> · Rendered on the server
                    </p>
                </footer>
            </body>
        </html>
    );
}
