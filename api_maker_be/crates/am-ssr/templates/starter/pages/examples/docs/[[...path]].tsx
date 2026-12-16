import type { PageConfig, PageContext, PageProps } from 'am-ssr';

export const config: PageConfig = { title: 'Catch-all', sitemap: false };

/**
 * `[[...path]]` takes any number of parts, none too : `/examples/docs` gives `[]`, `/examples/docs/guide/install` gives
 * `['guide', 'install']`. `[...path]` (single brackets) takes one part or more.
 */
export function loader(ctx: PageContext) {
    const parts = Array.isArray(ctx.params.path) ? ctx.params.path : [];
    return { parts };
}

export default function CatchAll({ data }: PageProps<typeof loader>) {
    const links = [[], ['guide'], ['guide', 'install'], ['api', 'ctx', 'db']];
    return (
        <>
            <h1>Catch-all routes</h1>
            <p>
                The parts of this path : <code>{JSON.stringify(data.parts)}</code>
            </p>
            {data.parts.length > 0 && (
                <nav class="breadcrumbs" aria-label="Breadcrumbs">
                    <a href="/examples/docs">docs</a>
                    {data.parts.map((part, index) => (
                        <>
                            {' / '}
                            <a href={'/examples/docs/' + data.parts.slice(0, index + 1).map(encodeURIComponent).join('/')}>{part}</a>
                        </>
                    ))}
                </nav>
            )}
            <ul>
                {links.map((parts) => {
                    const path = '/examples/docs' + parts.map((part) => '/' + part).join('');
                    return (
                        <li>
                            <a href={path}>{path}</a>
                        </li>
                    );
                })}
            </ul>
        </>
    );
}
