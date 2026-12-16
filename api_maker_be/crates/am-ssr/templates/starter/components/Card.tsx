/** A card which links somewhere : a title, a tag, and what is between its tags. */
export default function Card({ title, href, tag, children }: { title: string; href: string; tag?: string; children?: unknown }) {
    return (
        <a class="card" href={href}>
            {tag && <span class="card-tag">{tag}</span>}
            <h3>{title}</h3>
            <div class="card-body">{children}</div>
        </a>
    );
}
