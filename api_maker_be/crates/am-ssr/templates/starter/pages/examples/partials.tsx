import type { PageConfig } from 'am-ssr';
import Clock from '@/components/Clock';

export const config: PageConfig = {
    title: 'Partials',
    description: 'A piece of HTML from an endpoint, swapped into the page by a script.',
};

/**
 * `/api/clock` answers the HTML of a component, without the layout : a script asks for it and puts it in place. The
 * same component renders the first time with the page. htmx does the same with attributes (`hx-get`, which gets the
 * base path of the website by itself) : add it in `libraries.json`.
 */
export default function Partials() {
    return (
        <>
            <h1>Partials</h1>
            <p class="lead">The clock below comes from the server, every two seconds.</p>
            <div id="clock" class="panel">
                <Clock now={new Date()} />
            </div>
            <script>{`
const { base } = window.__AM_SSR__;
const target = document.getElementById('clock');
setInterval(async () => {
    const answer = await fetch(base + '/api/clock');
    if (answer.ok) target.innerHTML = await answer.text();
}, 2000);
`}</script>
        </>
    );
}
