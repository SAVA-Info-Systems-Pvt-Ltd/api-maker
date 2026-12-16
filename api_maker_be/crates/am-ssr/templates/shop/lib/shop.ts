import { HttpError, paginate } from 'am-ssr';
import type { PageContext, Pagination } from 'am-ssr';
import sample from '@/data/products.json';

/**
 * Where the data of the shop is. With `USE_DATABASE` off, the products are the sample of `data/products.json` and
 * nothing is saved : the pages say what is missing. On, every function reads and writes the tables of `DB` through
 * `ctx.db`, which reaches only what `site.config.ts` lists, with the rules of its rows.
 */
export const USE_DATABASE = false as boolean;
export const DB = { instance: 'mongodb', database: 'shop' };

export interface Product {
    _id?: string;
    slug: string;
    name: string;
    price: number;
    category: string;
    icon: string;
    stock: number;
    featured: boolean;
    rating: number;
    description: string;
}

export interface OrderLine {
    slug: string;
    name: string;
    price: number;
    quantity: number;
}

export interface Order {
    _id: string;
    items: OrderLine[];
    subtotal: number;
    delivery: number;
    total: number;
    status: string;
    address: Address;
    createdAt: string;
}

export interface Address {
    fullName: string;
    line1: string;
    city: string;
    postcode: string;
    country: string;
}

export const SORTS = { featured: 'Featured', price: 'Price, low to high', '-price': 'Price, high to low', rating: 'Best rated' } as const;
export type Sort = keyof typeof SORTS;

/** What delivery costs : free from $75. */
export function deliveryOf(subtotal: number): number {
    return subtotal === 0 || subtotal >= 75 ? 0 : 6.5;
}

/** A text a visitor typed, as a regular expression which finds it as it is. */
function literal(text: string): string {
    return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** The products of a page of the list : by category, by words of their names, in an order. */
export async function listProducts(
    ctx: PageContext,
    options: { category?: string; q?: string; sort?: Sort; page?: string; perPage?: number },
): Promise<{ products: Product[]; pages: Pagination }> {
    const perPage = options.perPage ?? 9;
    if (USE_DATABASE) {
        // What a visitor sent goes into the query as values, never as operators.
        const find: Record<string, unknown> = {};
        if (options.category) find.category = String(options.category);
        if (options.q) find.name = { $regex: literal(options.q), $options: 'i' };
        const sort: Record<string, number> =
            options.sort === 'price' ? { price: 1 } : options.sort === '-price' ? { price: -1 } : options.sort === 'rating' ? { rating: -1 } : { featured: -1, name: 1 };
        const total = await ctx.db.count({ ...DB, table: 'products', find });
        const pages = paginate({ page: options.page ?? '1', perPage, total });
        const products = await ctx.db.query<Product>({ ...DB, table: 'products', find, sort, skip: pages.skip, limit: pages.limit });
        return { products, pages };
    }
    const words = (options.q ?? '').toLowerCase();
    let found = (sample as Product[]).filter(
        (product) => (!options.category || product.category === options.category) && (!words || product.name.toLowerCase().includes(words)),
    );
    found = [...found].sort((a, b) => {
        if (options.sort === 'price') return a.price - b.price;
        if (options.sort === '-price') return b.price - a.price;
        if (options.sort === 'rating') return b.rating - a.rating;
        return Number(b.featured) - Number(a.featured) || a.name.localeCompare(b.name);
    });
    const pages = paginate({ page: options.page ?? '1', perPage, total: found.length });
    return { products: found.slice(pages.skip, pages.skip + pages.limit), pages };
}

/** The product of a slug, or none. */
export async function productOf(ctx: PageContext, slug: string): Promise<Product | undefined> {
    if (USE_DATABASE) {
        const found = await ctx.db.query<Product>({ ...DB, table: 'products', find: { slug: String(slug) }, limit: 1 });
        return found[0];
    }
    return (sample as Product[]).find((product) => product.slug === slug);
}

/** The products of some slugs, by slug : the prices of a cart come from here, never from the visitor. */
export async function productsOf(ctx: PageContext, slugs: string[]): Promise<Map<string, Product>> {
    const wanted = [...new Set(slugs.map(String))].slice(0, 50);
    const products = USE_DATABASE
        ? await ctx.db.query<Product>({ ...DB, table: 'products', find: { slug: { $in: wanted } }, limit: 50 })
        : (sample as Product[]).filter((product) => wanted.includes(product.slug));
    return new Map(products.map((product) => [product.slug, product]));
}

export async function featured(ctx: PageContext): Promise<Product[]> {
    if (USE_DATABASE) return ctx.db.query<Product>({ ...DB, table: 'products', find: { featured: true }, limit: 4 });
    return (sample as Product[]).filter((product) => product.featured).slice(0, 4);
}

export function categories(): string[] {
    return [...new Set((sample as Product[]).map((product) => product.category))];
}

/**
 * Saves an order of the signed-in customer. `customer_id` is not written here : the rule of the table gives every
 * saved order the id of the visitor, whatever the page sent.
 */
export async function placeOrder(ctx: PageContext, items: OrderLine[], address: Address): Promise<Order> {
    if (!USE_DATABASE) throw new HttpError(503, 'Orders are saved once the database is connected : see README.md.');
    const subtotal = Math.round(items.reduce((sum, item) => sum + item.price * item.quantity, 0) * 100) / 100;
    const delivery = deliveryOf(subtotal);
    const saved = await ctx.db.saveSingleOrMultiple({
        ...DB,
        table: 'orders',
        saveData: { items, subtotal, delivery, total: subtotal + delivery, status: 'placed', address, createdAt: new Date().toISOString() },
    });
    return Array.isArray(saved) ? saved[0] : saved;
}

/** The orders of the signed-in customer : the rule of the table keeps the query to them. */
export async function ordersOf(ctx: PageContext): Promise<Order[]> {
    if (!USE_DATABASE) return [];
    return ctx.db.query<Order>({ ...DB, table: 'orders', find: {}, sort: { createdAt: -1 }, limit: 50 });
}

/** One order of the signed-in customer : the order of another customer is not found. */
export async function orderOf(ctx: PageContext, id: string): Promise<Order | undefined> {
    if (!USE_DATABASE) return undefined;
    try {
        return await ctx.db.getById<Order>({ ...DB, table: 'orders', id });
    } catch (error) {
        if (error instanceof HttpError && error.status < 500) return undefined;
        throw error;
    }
}

/** Signs a new customer up : a row of `customers` (its password hashed by the column), then signs it in. */
export async function register(ctx: PageContext, customer: { fullName: string; email: string; password: string }) {
    if (!USE_DATABASE) throw new HttpError(503, 'Customers are saved once the database is connected : see README.md.');
    await ctx.db.saveSingleOrMultiple({ ...DB, table: 'customers', saveData: { ...customer, createdAt: new Date().toISOString() } });
    return ctx.auth.login({ provider: 'customers', username: customer.email, password: customer.password });
}
