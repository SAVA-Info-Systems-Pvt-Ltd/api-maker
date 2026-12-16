import { serialize } from 'am-ssr';

/**
 * A chart of Chart.js (from libraries.json) : a canvas, and a script of the page which draws it once the library
 * is there. The data goes to the script with `serialize`, which nothing in it can break out of.
 */
export default function Chart({ id, type, labels, series, height = 260 }: { id: string; type: 'bar' | 'line' | 'doughnut'; labels: string[]; series: { label: string; data: number[]; color?: string }[]; height?: number }) {
    const config = {
        type,
        data: {
            labels,
            datasets: series.map((one) => ({
                label: one.label,
                data: one.data,
                backgroundColor: one.color ?? (type === 'doughnut' ? ['#4f46e5', '#f59e0b', '#10b981', '#64748b', '#ef4444'] : '#4f46e5'),
                borderColor: one.color ?? '#4f46e5',
                borderRadius: type === 'bar' ? 6 : 0,
                tension: 0.35,
                fill: type === 'line',
            })),
        },
        options: { responsive: true, maintainAspectRatio: false, plugins: { legend: { display: type === 'doughnut' } } },
    };
    return (
        <div style={{ height: `${height}px`, position: 'relative' }}>
            <canvas id={id} role="img" aria-label={series.map((one) => one.label).join(', ')}></canvas>
            <script>{`document.addEventListener('DOMContentLoaded', () => { if (window.Chart) new Chart(document.getElementById(${serialize(id)}), ${serialize(config)}); });`}</script>
        </div>
    );
}
