import { asset } from 'am-ssr';
import type { LayoutProps } from 'am-ssr';

/**
 * The HTML around every page. Tailwind (libraries.json) reads the classes of the page in the browser ; its theme is
 * the `<style type="text/tailwindcss">` below.
 */
export default function Layout({ children, ctx }: LayoutProps) {
    return (
        <html lang="en" class="scroll-smooth">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="icon" href={asset('/favicon.svg')} type="image/svg+xml" />
                <style type="text/tailwindcss">{`
@theme {
    --color-brand-50: #eef2ff;
    --color-brand-100: #e0e7ff;
    --color-brand-500: #6366f1;
    --color-brand-600: #4f46e5;
    --color-brand-700: #4338ca;
    --font-sans: ui-sans-serif, system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif;
}
`}</style>
            </head>
            <body class="bg-white text-slate-800 antialiased">
                <header class="sticky top-0 z-20 border-b border-slate-100 bg-white/80 backdrop-blur">
                    <div class="mx-auto flex max-w-6xl items-center justify-between px-6 py-4">
                        <a href="/" class="flex items-center gap-2 text-lg font-bold text-slate-900">
                            <img src={asset('/favicon.svg')} alt="" width="28" height="28" />
                            {ctx.site.title}
                        </a>
                        <nav class="hidden items-center gap-8 text-sm font-medium text-slate-600 md:flex">
                            <a href="/#features" class="hover:text-slate-900">Features</a>
                            <a href="/pricing" class="hover:text-slate-900">Pricing</a>
                            <a href="/#faq" class="hover:text-slate-900">FAQ</a>
                        </nav>
                        <a href="/pricing" class="rounded-full bg-brand-600 px-4 py-2 text-sm font-semibold text-white shadow-sm hover:bg-brand-700">Start free</a>
                    </div>
                </header>
                {ctx.flashes.map((flash) => (
                    <div class={flash.type === 'success' ? 'bg-emerald-50 text-emerald-800' : 'bg-amber-50 text-amber-800'} role="status">
                        <p class="mx-auto max-w-6xl px-6 py-3 text-sm font-medium">{flash.text}</p>
                    </div>
                ))}
                <main>{children}</main>
                <footer class="border-t border-slate-100">
                    <div class="mx-auto flex max-w-6xl flex-col gap-4 px-6 py-10 text-sm text-slate-500 md:flex-row md:justify-between">
                        <p>© {new Date().getFullYear()} {ctx.site.title}. Rendered on the server.</p>
                        <div class="flex gap-6">
                            <a href="/pricing" class="hover:text-slate-900">Pricing</a>
                            <a href="/sitemap.xml" class="hover:text-slate-900">Sitemap</a>
                        </div>
                    </div>
                </footer>
            </body>
        </html>
    );
}
