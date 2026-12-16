import { asset, classNames } from 'am-ssr';
import type { LayoutProps } from 'am-ssr';

const MENU = [
    { href: '/', label: 'Overview', icon: 'speedometer2' },
    { href: '/tickets', label: 'Tickets', icon: 'inbox' },
    { href: '/reports', label: 'Reports', icon: 'bar-chart' },
    { href: '/admin', label: 'Admin', icon: 'shield-lock', group: 'admin' },
];

/**
 * The app : a menu on the side for signed-in people, the page alone for the sign-in. A link of the menu for a group
 * shows to that group only ; the page itself is refused to the others by the server (its `access`), whatever links
 * show.
 */
export default function Layout({ children, ctx }: LayoutProps) {
    const user = ctx.user;
    const active = (href: string) => (href === '/' ? ctx.path === '/' : ctx.path === href || ctx.path.startsWith(href + '/'));
    return (
        <html lang="en" data-bs-theme="light">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="stylesheet" href={asset('/styles.css')} />
            </head>
            <body class="bg-body-tertiary">
                {user ? (
                    <div class="app">
                        <aside class="sidebar d-flex flex-column p-3">
                            <a class="d-flex align-items-center gap-2 mb-4 text-reset text-decoration-none fw-bold fs-5" href="/">
                                <i class="bi bi-life-preserver text-primary" aria-hidden="true"></i>
                                {ctx.site.title}
                            </a>
                            <nav class="nav nav-pills flex-column gap-1">
                                {MENU.filter((item) => !item.group || ctx.auth.hasGroup(item.group)).map((item) => (
                                    <a class={classNames('nav-link d-flex align-items-center gap-2', { active: active(item.href) })} href={item.href} aria-current={active(item.href) ? 'page' : undefined}>
                                        <i class={`bi bi-${item.icon}`} aria-hidden="true"></i>
                                        {item.label}
                                    </a>
                                ))}
                            </nav>
                            <div class="mt-auto pt-3 border-top small">
                                <div class="fw-semibold text-truncate">{user.name ?? user.email}</div>
                                <div class="text-body-secondary text-truncate mb-2">{user.groups.join(', ') || 'no group'}</div>
                                <form method="post" action="/logout">
                                    <button class="btn btn-sm btn-outline-secondary w-100" type="submit">
                                        <i class="bi bi-box-arrow-right me-1" aria-hidden="true"></i>Sign out
                                    </button>
                                </form>
                            </div>
                        </aside>
                        <main class="content p-4">
                            {ctx.flashes.map((flash) => (
                                <div class={`alert alert-${flash.type === 'error' ? 'danger' : flash.type}`} role="status">{flash.text}</div>
                            ))}
                            {children}
                        </main>
                    </div>
                ) : (
                    <main class="min-vh-100 d-flex align-items-center justify-content-center p-3">{children}</main>
                )}
                <script src={asset('/app.js')} defer></script>
            </body>
        </html>
    );
}
