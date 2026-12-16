import { serialize } from 'am-ssr';
import type { PageConfig, PageProps } from 'am-ssr';
import products from '@/data/products.json';

export const config: PageConfig = {
    title: 'Scripts in the browser',
    description: 'Data handed to a script, and a fetch of an endpoint with the CSRF token.',
};

export function loader() {
    return { cheapest: [...products].sort((a, b) => a.price - b.price).slice(0, 3).map(({ id, name, price }) => ({ id, name, price })) };
}

/**
 * A `<script>` of a page gets the nonce of the page by itself : the CSP runs it, and no script a visitor slipped in.
 * `serialize()` writes data a script can read : nothing in it can end the element. Attributes such as `onclick` do
 * not run : a script listens to the events.
 *
 * `window.__AM_SSR__` holds `base` (the base path of the website : `fetch(base + '/api/hello')`) and `csrf` (the
 * token a `POST` of a script sends as `x-csrf-token`).
 */
export default function Client({ data }: PageProps<typeof loader>) {
    return (
        <>
            <h1>Scripts in the browser</h1>
            <p class="lead">The page is HTML from the server ; the script below adds what happens on a click.</p>
            <div class="panel">
                <p>
                    <button type="button" id="hello">Call GET /api/hello</button>{' '}
                    <button type="button" id="post">POST /api/hello</button>
                </p>
                <pre id="out" class="output" aria-live="polite">Click a button.</pre>
            </div>
            <h2>Data from the server</h2>
            <ul id="cheapest"></ul>
            <script>{`
const DATA = ${serialize(data)};
const { base, csrf } = window.__AM_SSR__;
const out = document.getElementById('out');
const list = document.getElementById('cheapest');
for (const product of DATA.cheapest) {
    const item = document.createElement('li');
    item.textContent = product.name + ' : $' + product.price.toFixed(2);
    list.append(item);
}
document.getElementById('hello').addEventListener('click', async () => {
    const answer = await fetch(base + '/api/hello?name=browser');
    out.textContent = JSON.stringify(await answer.json(), null, 2);
});
document.getElementById('post').addEventListener('click', async () => {
    const answer = await fetch(base + '/api/hello', {
        method: 'POST',
        headers: { 'content-type': 'application/json', 'x-csrf-token': csrf },
        body: JSON.stringify({ text: 'Sent by a script' }),
    });
    out.textContent = answer.status + '\\n' + JSON.stringify(await answer.json(), null, 2);
});
`}</script>
        </>
    );
}
