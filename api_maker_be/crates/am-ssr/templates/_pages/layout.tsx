import { asset } from 'am-ssr';
import type { LayoutProps } from 'am-ssr';

/**
 * The HTML around the pages of this folder and of the folders below it, inside the layouts of the folders above.
 * The layout at the root of `pages/` writes `<html>` ; the server writes the title, the description, the CSRF token
 * and the UI libraries into its head.
 */
export default function Layout({ children, ctx }: LayoutProps) {
    return (
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <link rel="stylesheet" href={asset('/styles.css')} />
            </head>
            <body>
                <header>
                    <a href="/">{ctx.site.title}</a>
                </header>
                <main>
                    {ctx.flashes.map((flash) => (
                        <p class={'flash flash-' + flash.type}>{flash.text}</p>
                    ))}
                    {children}
                </main>
            </body>
        </html>
    );
}
