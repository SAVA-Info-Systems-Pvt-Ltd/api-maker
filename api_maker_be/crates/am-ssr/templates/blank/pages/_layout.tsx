import { asset } from 'am-ssr';
import type { LayoutProps } from 'am-ssr';

/** The HTML around every page : `children` is the page. */
export default function Layout({ children, ctx }: LayoutProps) {
    return (
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="stylesheet" href={asset('/styles.css')} />
            </head>
            <body>
                <header class="header">
                    <a class="brand" href="/">{ctx.site.title}</a>
                </header>
                <main class="main">
                    {ctx.flashes.map((flash) => (
                        <p class={'flash flash-' + flash.type}>{flash.text}</p>
                    ))}
                    {children}
                </main>
            </body>
        </html>
    );
}
