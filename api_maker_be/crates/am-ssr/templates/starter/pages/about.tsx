import type { Head, PageConfig } from 'am-ssr';

export const config: PageConfig = {
    title: 'About',
    description: 'How the pages of this website are made.',
    // The pages without values in their paths are in /sitemap.xml : this one says how often it changes.
    sitemap: { changefreq: 'monthly', priority: 0.5 },
};

/** What the page adds to the head : meta tags and links. The title and the description of `config` go there too. */
export function head(): Head {
    return {
        meta: [{ property: 'og:type', content: 'website' }],
        links: [{ rel: 'author', href: '/about' }],
    };
}

export default function About() {
    return (
        <article class="prose">
            <h1>About this website</h1>
            <p>
                Each file of <code>pages/</code> is a route. A page exports a component (its HTML), and may export a{' '}
                <code>loader</code> (its data, read on the server), an <code>action</code> (what a form it posts does), a{' '}
                <code>config</code> (its title, who may open it, how long it is kept) and a <code>head</code>.
            </p>
            <h2>A request</h2>
            <ol>
                <li>The server finds the page of the path, and checks who may open it before any code runs.</li>
                <li>The middlewares run, then the loaders of the layouts and of the page, all at once.</li>
                <li>The page renders, then each layout around it. JSX is compiled to templates when the file is saved.</li>
                <li>The server writes the head, the CSRF token and the nonce of the CSP, and sends the page.</li>
            </ol>
            <h2>Safe by default</h2>
            <ul>
                <li>Every value is escaped where it is written ; HTML which is not is asked for by name.</li>
                <li>
                    <code>ctx.db</code> reaches the tables <code>site.config.ts</code> lists, with the rows each visitor may reach.
                </li>
                <li>Sessions are sealed cookies (AES-256-GCM), HttpOnly, SameSite=Lax.</li>
                <li>Forms carry a CSRF token ; scripts carry the nonce of the CSP.</li>
            </ul>
        </article>
    );
}
