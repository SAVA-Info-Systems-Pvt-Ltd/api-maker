/** What a page can not do yet, and where it is said how. */
export default function Notice({ title, children }: { title: string; children?: unknown }) {
    return (
        <div class="alert alert-info d-flex gap-3 align-items-start" role="note">
            <i class="bi bi-info-circle fs-4" aria-hidden="true"></i>
            <div>
                <strong>{title}</strong>
                <div class="small">{children}</div>
            </div>
        </div>
    );
}
