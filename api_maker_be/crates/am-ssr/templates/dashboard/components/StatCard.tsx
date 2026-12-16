/** A number of the dashboard, with its icon and what it counts. */
export default function StatCard({ label, value, icon, tone = 'primary', href }: { label: string; value: number | string; icon: string; tone?: string; href?: string }) {
    const body = (
        <div class="card-body d-flex align-items-center gap-3">
            <span class={`stat-icon text-${tone} bg-${tone}-subtle`}>
                <i class={`bi bi-${icon}`} aria-hidden="true"></i>
            </span>
            <div>
                <div class="small text-body-secondary">{label}</div>
                <div class="fs-3 fw-semibold lh-1">{value}</div>
            </div>
        </div>
    );
    return href ? (
        <a class="card h-100 text-reset text-decoration-none stat-card" href={href}>
            {body}
        </a>
    ) : (
        <div class="card h-100">{body}</div>
    );
}
