import type { PageContext } from 'am-ssr';
import { productsOf } from '@/lib/shop';
import type { OrderLine } from '@/lib/shop';

/**
 * The cart : a cookie of slugs and quantities, `[{ "s": "basalt-mug", "q": 2 }]`. It holds no price and no secret :
 * the prices come from the products each time, and a script of the website reads it to show the count in the header
 * (`httpOnly: false`), so the pages stay the same for every anonymous visitor and can be kept.
 */
const COOKIE = 'cart';
const MOST_LINES = 30;
const MOST_QUANTITY = 20;

export interface Line {
    s: string;
    q: number;
}

/** The lines of the cookie : what can not be read is an empty cart. */
export function linesOf(ctx: PageContext): Line[] {
    try {
        const parsed = JSON.parse(decodeURIComponent(ctx.cookies.get(COOKIE) ?? '[]'));
        if (!Array.isArray(parsed)) return [];
        return parsed
            .filter((line) => line && typeof line.s === 'string' && Number.isInteger(line.q) && line.q > 0)
            .slice(0, MOST_LINES)
            .map((line) => ({ s: line.s.slice(0, 100), q: Math.min(line.q, MOST_QUANTITY) }));
    } catch {
        return [];
    }
}

export function save(ctx: PageContext, lines: Line[]) {
    if (lines.length === 0) {
        ctx.cookies.delete(COOKIE);
        return;
    }
    ctx.cookies.set(COOKIE, encodeURIComponent(JSON.stringify(lines)), { maxAge: 30 * 86400, httpOnly: false });
}

/** Adds a quantity of a product (or sets it with `set`) ; 0 takes the line away. */
export function change(lines: Line[], slug: string, quantity: number, set = false): Line[] {
    const q = Math.max(0, Math.min(MOST_QUANTITY, Math.floor(quantity)));
    const others = lines.filter((line) => line.s !== slug);
    const current = lines.find((line) => line.s === slug)?.q ?? 0;
    const next = set ? q : Math.min(MOST_QUANTITY, current + q);
    return next > 0 ? [...others, { s: slug, q: next }].slice(0, MOST_LINES) : others;
}

/** The cart with the products of today : names and prices from the products, lines of products gone left out. */
export async function cartOf(ctx: PageContext): Promise<{ lines: (OrderLine & { icon: string; stock: number })[]; total: number; count: number }> {
    const lines = linesOf(ctx);
    const products = await productsOf(ctx, lines.map((line) => line.s));
    const known = lines
        .map((line) => {
            const product = products.get(line.s);
            return product && { slug: product.slug, name: product.name, price: product.price, icon: product.icon, stock: product.stock, quantity: line.q };
        })
        .filter((line): line is NonNullable<typeof line> => Boolean(line));
    const total = Math.round(known.reduce((sum, line) => sum + line.price * line.quantity, 0) * 100) / 100;
    return { lines: known, total, count: known.reduce((sum, line) => sum + line.quantity, 0) };
}
