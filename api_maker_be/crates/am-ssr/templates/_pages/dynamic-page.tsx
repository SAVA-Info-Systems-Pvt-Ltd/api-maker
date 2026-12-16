import { HttpError, notFound } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';

const TABLE = { instance: 'mongodb', database: 'shop', table: 'items' };

/** `[id]` in the name of the file : `ctx.params.id` is that part of the path. */
export async function loader(ctx: PageContext) {
    const id = String(ctx.params.id);
    try {
        const item = await ctx.db.getById({ ...TABLE, id });
        if (!item) notFound();
        return { item };
    } catch (error) {
        // An id which is no id, or no record : the page of 404.
        if (error instanceof HttpError && (error.status === 400 || error.status === 404)) notFound();
        throw error;
    }
}

export const config: PageConfig = {
    title: (data) => data.item.name,
    sitemap: false,
};

export default function Item({ data }: PageProps<typeof loader>) {
    return (
        <article>
            <p>
                <a href="/items">← All items</a>
            </p>
            <h1>{data.item.name}</h1>
            <pre>{JSON.stringify(data.item, null, 2)}</pre>
        </article>
    );
}
