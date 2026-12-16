const TONES: Record<string, string> = {
    open: 'text-bg-primary',
    pending: 'text-bg-warning',
    solved: 'text-bg-success',
    closed: 'text-bg-secondary',
    low: 'text-bg-light border',
    normal: 'text-bg-info',
    high: 'text-bg-warning',
    urgent: 'text-bg-danger',
};

/** A status or a priority, in its colour. */
export default function StatusBadge({ value }: { value: string }) {
    return <span class={`badge ${TONES[value] ?? 'text-bg-light'}`}>{value}</span>;
}
