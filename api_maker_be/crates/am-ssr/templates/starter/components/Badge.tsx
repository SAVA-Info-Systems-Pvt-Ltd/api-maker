/** A small label : `<Badge tone="success">In stock</Badge>`. */
export default function Badge({ tone = 'info', children }: { tone?: 'info' | 'success' | 'warning' | 'danger' | 'muted'; children?: unknown }) {
    return <span class={`badge badge-${tone}`}>{children}</span>;
}
