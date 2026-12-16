import { asset, classNames } from 'am-ssr';
import type { LayoutProps } from 'am-ssr';

const LINKS = [
    { href: '/', label: 'Home' },
    { href: '/examples', label: 'Examples' },
    { href: '/about', label: 'About' },
];

/**
 * The HTML around every page of the website : `children` is the page. A `_layout.tsx` in a folder wraps the pages of
 * that folder inside this one. The server writes the title, the description, the CSRF token and the UI libraries into
 * the head by itself.
 */
export default function Layout({ children, ctx }: LayoutProps) {
    const current = (href: string) => (href === '/' ? ctx.path === '/' : ctx.path === href || ctx.path.startsWith(href + '/'));
    return (
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="icon" href={asset('/favicon.svg')} type="image/svg+xml" />
                <link rel="stylesheet" href={asset('/styles.css')} />
            </head>
            <body>
                <header class="site-header">
                    <div class="container header-row">
                        <a class="brand" href="/">
                            <img src={asset('/favicon.svg')} alt="" width="28" height="28" />
                            <span>{ctx.site.title}</span>
                        </a>
                        <nav class="nav">
                            {LINKS.map((link) => (
                                <a href={link.href} class={classNames('nav-link', { active: current(link.href) })} aria-current={current(link.href) ? 'page' : undefined}>
                                    {link.label}
                                </a>
                            ))}
                        </nav>
                    </div>
                </header>
                <main class="container main">
                    {ctx.flashes.map((flash) => (
                        <div class={classNames('flash', 'flash-' + flash.type)} role="status">
                            {flash.text}
                        </div>
                    ))}
                    {children}
                </main>
                <footer class="site-footer">
                    <div class="container">
                        Rendered on the server in {ctx.dev ? 'the preview' : 'production'} · <a href="/api/hello">/api/hello</a> ·{' '}
                        <a href="/sitemap.xml">sitemap.xml</a>
                    </div>
                </footer>
                <script src={asset('/app.js')} defer></script>
            </body>
        </html>
    );
}
