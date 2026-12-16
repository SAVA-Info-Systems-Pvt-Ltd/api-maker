import { classNames, raw } from 'am-ssr';
import type { PageConfig } from 'am-ssr';
import Badge from '@/components/Badge';
import Card from '@/components/Card';
import products from '@/data/products.json';

export const config: PageConfig = {
    title: 'Components',
    description: 'Components, children, async components, lists, conditions, classes and styles.',
};

/** A component is a function of its props which returns JSX. */
function Stat({ label, value, trend }: { label: string; value: string | number; trend?: number }) {
    return (
        <div class="stat">
            <span class="stat-label">{label}</span>
            <strong class="stat-value">{value}</strong>
            {/* A condition : `false`, `null` and `undefined` write nothing, `0` writes 0. */}
            {trend != null && <span class={classNames('trend', trend >= 0 ? 'up' : 'down')}>{trend >= 0 ? '▲' : '▼'} {Math.abs(trend)}%</span>}
        </div>
    );
}

/** A component may be async : it waits for what it reads, and the page waits for it. */
async function InStock() {
    // With a table : `const count = await ctx.db.count({ ... })` — pass `ctx` in the props of a component which reads.
    const all = await Promise.resolve(products);
    return <Badge tone="success">{all.filter((product) => product.stock > 0).length} in stock</Badge>;
}

/** `children` : what is written between the tags of the component. */
function Callout({ title, children }: { title: string; children?: unknown }) {
    return (
        <aside class="callout">
            <strong>{title}</strong>
            <div>{children}</div>
        </aside>
    );
}

export default function Components() {
    const visitorText = '<img src=x onerror=alert(1)> is shown as text, never run';
    return (
        <>
            <h1>Components</h1>
            <div class="stats">
                <Stat label="Products" value={products.length} trend={12} />
                <Stat label="Categories" value={new Set(products.map((product) => product.category)).size} />
                <Stat label="Returns" value="1.2%" trend={-3} />
            </div>

            <h2>Async components</h2>
            <p>
                <InStock />
            </p>

            <h2>Children</h2>
            <Callout title="Escaped by default">
                <p>{visitorText}</p>
            </Callout>

            <h2>Lists</h2>
            <div class="grid">
                {products.slice(0, 3).map((product) => (
                    <Card title={product.name} href={`/examples/products/${product.id}`} tag={product.category}>
                        {product.description}
                    </Card>
                ))}
            </div>

            <h2>Classes and styles</h2>
            {/* `class` takes a text, a list or an object ; `style` an object. */}
            <p class={['note', { highlighted: true, hidden: false }]} style={{ borderLeftColor: '#6366f1', paddingLeft: 12 }}>
                A class from a list and an object, a style from an object.
            </p>

            <h2>HTML which is not escaped</h2>
            {/* `raw()` writes HTML as it is : only HTML the website itself wrote, never what a visitor sent. */}
            <div>{raw('<p class="note">This paragraph is HTML written by the website : <em>raw()</em> keeps it.</p>')}</div>
        </>
    );
}
