/** __NAME__ : what it shows. Use it as `<__NAME__ title="...">children</__NAME__>`. */
export default function __NAME__({ title, children }: { title: string; children?: unknown }) {
    return (
        <section class="__NAME__">
            <h2>{title}</h2>
            {children}
        </section>
    );
}
