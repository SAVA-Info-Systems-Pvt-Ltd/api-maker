import { serialize } from 'am-ssr';
import type { PageConfig, PageProps } from 'am-ssr';
import products from '@/data/products.json';

/**
 * The UI libraries of the website are in `libraries.json` (the tab Libraries of the panel) : CSS frameworks, icons,
 * charts... loaded in the browser, with their hashes (SRI), and allowed by the CSP of the page. This page names the
 * ones it loads : Chart.js alone. A page which names none loads every library of the list (for its path).
 */
export const config: PageConfig = {
    title: 'UI libraries',
    description: 'Chart.js loaded from the list of the website, by this page only.',
    libraries: ['chartjs'],
};

export function loader() {
    const totals: Record<string, number> = {};
    for (const product of products) totals[product.category] = (totals[product.category] ?? 0) + product.stock;
    return { labels: Object.keys(totals), values: Object.values(totals) };
}

export default function Libraries({ data }: PageProps<typeof loader>) {
    return (
        <>
            <h1>UI libraries</h1>
            <p class="lead">Stock by category, drawn by Chart.js in the browser.</p>
            <div class="panel chart">
                <canvas id="stock" aria-label="Stock by category" role="img"></canvas>
            </div>
            {/* The library loads with `defer` : a script which uses it waits for the page to be read. */}
            <script>{`
document.addEventListener('DOMContentLoaded', () => {
    const data = ${serialize(data)};
    new Chart(document.getElementById('stock'), {
        type: 'bar',
        data: { labels: data.labels, datasets: [{ label: 'In stock', data: data.values, backgroundColor: '#6366f1', borderRadius: 6 }] },
        options: { responsive: true, plugins: { legend: { display: false } } },
    });
});
`}</script>
        </>
    );
}
