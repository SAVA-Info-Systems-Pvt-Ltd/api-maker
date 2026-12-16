import { asset, classNames } from 'am-ssr';
import type { LayoutProps } from 'am-ssr';
import { categories } from '@/lib/shop';

/**
 * The HTML around every page : Bootstrap's navbar and footer. Bootstrap and its icons come from `libraries.json`.
 * The count of the cart is written by `public/app.js` from the cookie of the cart : the layout reads no cookie, so a
 * page stays the same for every anonymous visitor and the server can keep it.
 */
export default function Layout({ children, ctx }: LayoutProps) {
    const active = (path: string) => ctx.path === path || ctx.path.startsWith(path + '/');
    return (
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="stylesheet" href={asset('/styles.css')} />
            </head>
            <body class="d-flex flex-column min-vh-100">
                <nav class="navbar navbar-expand-lg bg-body border-bottom sticky-top">
                    <div class="container">
                        <a class="navbar-brand fw-bold" href="/">
                            <i class="bi bi-bag-heart-fill text-primary me-1" aria-hidden="true"></i>
                            {ctx.site.title}
                        </a>
                        <button class="navbar-toggler" type="button" data-bs-toggle="collapse" data-bs-target="#nav" aria-controls="nav" aria-expanded="false" aria-label="Menu">
                            <span class="navbar-toggler-icon"></span>
                        </button>
                        <div class="collapse navbar-collapse" id="nav">
                            <ul class="navbar-nav me-auto">
                                <li class="nav-item">
                                    <a class={classNames('nav-link', { active: active('/products') })} href="/products">All products</a>
                                </li>
                                {categories().map((category) => (
                                    <li class="nav-item">
                                        <a class="nav-link" href={'/products?category=' + encodeURIComponent(category)}>{category}</a>
                                    </li>
                                ))}
                            </ul>
                            <form class="d-flex me-lg-3 my-2 my-lg-0" role="search" method="get" action="/products">
                                <input class="form-control form-control-sm" type="search" name="q" placeholder="Search products" aria-label="Search" />
                            </form>
                            <ul class="navbar-nav">
                                {ctx.user ? (
                                    <li class="nav-item dropdown">
                                        <a class="nav-link dropdown-toggle" href="/account" role="button" data-bs-toggle="dropdown" aria-expanded="false">
                                            <i class="bi bi-person-circle me-1" aria-hidden="true"></i>
                                            {ctx.user.fullName ?? ctx.user.name ?? 'Account'}
                                        </a>
                                        <ul class="dropdown-menu dropdown-menu-end">
                                            <li><a class="dropdown-item" href="/account">Account</a></li>
                                            <li><a class="dropdown-item" href="/account/orders">Orders</a></li>
                                            <li><hr class="dropdown-divider" /></li>
                                            <li>
                                                <form method="post" action="/logout">
                                                    <button class="dropdown-item" type="submit">Sign out</button>
                                                </form>
                                            </li>
                                        </ul>
                                    </li>
                                ) : (
                                    <li class="nav-item">
                                        <a class="nav-link" href="/login">Sign in</a>
                                    </li>
                                )}
                                <li class="nav-item">
                                    <a class={classNames('nav-link position-relative', { active: active('/cart') })} href="/cart" aria-label="Cart">
                                        <i class="bi bi-bag" aria-hidden="true"></i>
                                        <span class="badge rounded-pill text-bg-primary ms-1" data-cart-count hidden></span>
                                    </a>
                                </li>
                            </ul>
                        </div>
                    </div>
                </nav>
                <main class="flex-grow-1 py-4">
                    <div class="container">
                        {ctx.flashes.map((flash) => (
                            <div class={`alert alert-${flash.type === 'error' ? 'danger' : flash.type} alert-dismissible fade show`} role="alert">
                                {flash.text}
                                <button type="button" class="btn-close" data-bs-dismiss="alert" aria-label="Close"></button>
                            </div>
                        ))}
                    </div>
                    {children}
                </main>
                <footer class="border-top py-4 bg-body-tertiary">
                    <div class="container d-flex flex-wrap justify-content-between gap-2 small text-body-secondary">
                        <span>© {new Date().getFullYear()} {ctx.site.title}</span>
                        <span>Rendered on the server</span>
                    </div>
                </footer>
                <script src={asset('/app.js')} defer></script>
            </body>
        </html>
    );
}
