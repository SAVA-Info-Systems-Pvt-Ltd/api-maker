/**
 * `am-ssr` : the module of the SSR websites.
 *
 * A website is files :
 * - `pages/` : the routes. `index.tsx` is `/`, `about.tsx` is `/about`, `blog/[slug].tsx` is `/blog/:slug`,
 *   `docs/[...path].tsx` takes the rest of a path, `(group)/` gathers pages without being part of their path.
 *   A `.ts` file of `pages/` is an endpoint : it exports `GET`, `POST`, `PUT`, `PATCH`, `DELETE`.
 *   `_layout.tsx` wraps the pages of its folder, `_middleware.ts` runs before them, `_404.tsx` and `_error.tsx` answer
 *   what nothing else answers and what failed.
 * - `components/`, `lib/` : code of the website, imported with `./`, `../` or `@/` (the root of the website).
 * - `public/` : files sent as they are (`public/logo.png` is `/logo.png`).
 * - `site.config.ts` : the settings of the website. `libraries.json` : the UI libraries its pages load.
 *
 * A page :
 *
 * ```tsx
 * import type { PageProps, PageContext, PageConfig } from 'am-ssr';
 *
 * export const config: PageConfig = { title: 'Products', access: 'public', cache: { maxAge: 60 } };
 *
 * export async function loader(ctx: PageContext) {
 *     return { products: await ctx.db.query({ instance: 'mongodb', database: 'shop', table: 'products', limit: 20 }) };
 * }
 *
 * export default function Products({ data }: PageProps<typeof loader>) {
 *     return <ul>{data.products.map((product) => <li>{product.name}</li>)}</ul>;
 * }
 * ```
 *
 * Every value written into a page is escaped. An address of the website (`/about`) gets the base path of the
 * website in front of it, a `<form method="post">` its CSRF field, a `<script>` the nonce of the page.
 */
declare module 'am-ssr' {
    // ---- HTML -----------------------------------------------------------------------------------------------------

    /** HTML which is written as it is : what an element gives, or `raw()`. */
    export class Html {
        private constructor();
        toString(): string;
    }

    /** An address : `url('/about')` is `/about` with the base path of the website in front of it. */
    export class Url {
        private constructor();
        toString(): string;
    }

    /** HTML which is written as it is, not escaped. Never give it what a visitor wrote. */
    export function raw(html: string | Html | null | undefined): Html;
    /** An address of the website, with its base path : for a value which is no attribute (a redirect is one already). */
    export function url(path: string): Url;
    /** An address of the server outside the website (`/api/custom-api/...`) : no base path in front of it. */
    export function withoutBase(path: string): Url;
    /** A file of `public/`, with the hash of its content : browsers keep it for a year, and take a new one when it changes. */
    export function asset(path: string): Url;
    /** JSON which a `<script>` can hold : `<script>{`window.DATA = ${serialize(data)}`}</script>`. */
    export function serialize(value: unknown): string;
    /** A text as HTML writes it. */
    export function escape(text: unknown): string;
    /** Class names : `classNames('btn', active && 'active', { disabled })`. */
    export function classNames(...values: unknown[]): string;
    /** Children without an element around them. */
    export function Fragment(props: { children?: unknown }): unknown;

    // ---- Formats ----------------------------------------------------------------------------------------------------

    /**
     * A date as a pattern writes it (in UTC unless asked) : `YYYY` `YY` `MMMM` `MMM` `MM` `M` `DD` `D` `dddd` `ddd`
     * `HH` `H` `hh` `h` `mm` `m` `ss` `s` `SSS` `A` `a`, text between brackets as it is.
     * `formatDate(order.createdAt, 'D MMM YYYY [at] HH:mm')` is `14 Oct 2026 at 09:05`.
     */
    export function formatDate(
        value: Date | string | number | { $date: string | number },
        pattern?: string,
        options?: { utc?: boolean; offsetMinutes?: number },
    ): string;
    /** `formatNumber(1234.5, { decimals: 2 })` is `1,234.50`. */
    export function formatNumber(
        value: number | string,
        options?: { decimals?: number; thousands?: string; decimal?: string },
    ): string;
    /** `formatCurrency(1234.5, 'USD')` is `$1,234.50`, `formatCurrency(99, 'INR')` is `₹99.00`. */
    export function formatCurrency(
        value: number | string,
        currency?: string,
        options?: { decimals?: number; symbol?: string; thousands?: string; decimal?: string },
    ): string;
    /** `5 minutes ago`, `in 2 days`, `just now`. */
    export function timeAgo(value: Date | string | number, now?: Date | string | number): string;
    /** `Hello, World !` is `hello-world`. */
    export function slugify(text: string): string;
    /** A text cut to a length, with `…` where it was cut. */
    export function truncate(text: string, length: number, more?: string): string;
    /** The pages of a list : `skip` and `limit` for the query, the page before and after, the numbers to show. */
    export function paginate(options: { page: number | string; perPage?: number; total: number; window?: number }): Pagination;

    export interface Pagination {
        page: number;
        perPage: number;
        total: number;
        pages: number;
        /** The numbers to show, `'…'` where some are left out : `[1, '…', 4, 5, 6, '…', 20]`. */
        items: (number | '…')[];
        skip: number;
        limit: number;
        hasPrevious: boolean;
        hasNext: boolean;
        previous: number | null;
        next: number | null;
    }

    // ---- Answers ----------------------------------------------------------------------------------------------------

    /** An answer of an endpoint, an action or a middleware. */
    export class Response {
        constructor(body: unknown, init?: { status?: number; headers?: Record<string, string> | [string, string][]; type?: 'json' | 'text' | 'html' });
        body: unknown;
        status: number;
    }
    /** What `redirect()` throws. */
    export class Redirect {
        location: string;
        status: number;
    }
    /** What `notFound()`, `forbidden()` and `error()` throw : the page of the error of the folder answers. */
    export class HttpError extends Error {
        constructor(status: number, message?: string, errors?: unknown[]);
        status: number;
        errors?: unknown[];
        code?: string;
    }
    /** JSON with a status : `return json({ id }, { status: 201 })`. */
    export function json(data: unknown, init?: { status?: number; headers?: Record<string, string> }): Response;
    /** A text with a status. */
    export function text(body: string, init?: { status?: number; headers?: Record<string, string> }): Response;
    /**
     * Stops the render : the browser goes to `location` (an address of the website gets its base path). Another host
     * is refused unless `{ external: true }` says so : a `?next=` a visitor wrote never sends to another site.
     */
    export function redirect(location: string | Url, status?: 301 | 302 | 303 | 307 | 308, options?: { external?: boolean }): never;
    /** Stops the render with the 404 page. */
    export function notFound(message?: string): never;
    /** Stops the render with a 403. */
    export function forbidden(message?: string): never;
    /** Stops the render with this status and message. */
    export function error(status: number, message?: string): never;

    /** The settings of a page, typed : `export const config = definePage({ ... })`. */
    export function definePage<T extends PageConfig>(config: T): T;
    /**
     * The settings of the website, typed : `export default defineSite({ ... })` in `site.config.ts`. A setting of
     * another name, or a value of another kind, is marked by the editor ; the server tells it as a problem of the
     * website when the file is saved.
     *
     * @example
     * export default defineSite({
     *     title: 'My shop',
     *     titleTemplate: '%s · My shop',
     *     data: { read: ['mongodb/shop/products'] },
     * });
     * @see https://docs.apimaker.dev/v4/docs/ssr/site-config.html
     */
    export function defineSite(config: SiteConfig): SiteConfig;
    /** The website : its name and its title. */
    export const site: { readonly name: string; readonly title?: string };

    // ---- Pages ------------------------------------------------------------------------------------------------------

    /** What a loader gives, for the props of its page : `PageProps<typeof loader>`. */
    export type LoaderData<L> = L extends (...args: any[]) => Promise<infer D> ? D : L extends (...args: any[]) => infer D ? D : L;

    /** The props of a page. */
    export interface PageProps<L = any, A = any> {
        /** What the `loader` of the page gave. */
        data: LoaderData<L>;
        /** The request, the visitor, and what the page asks of the server. */
        ctx: PageContext;
        /** The values of the parts of the path : `[id]` is `params.id`. */
        params: Record<string, string | string[]>;
        /** What the `action` of the page gave, after a form was sent. */
        actionData?: A;
    }

    /** The props of a layout. */
    export interface LayoutProps<L = any> {
        /** The page, or the layouts inside this one. */
        children: Html;
        /** What the `loader` of the layout gave (nothing on the page of an error). */
        data: LoaderData<L>;
        ctx: PageContext;
        /** The error, when the page is the page of an error. */
        error?: ErrorInfo;
    }

    /** The props of `_error.tsx` and `_404.tsx`. */
    export interface ErrorProps {
        error: ErrorInfo;
        ctx: PageContext;
    }

    export interface ErrorInfo {
        status: number;
        /** What went wrong : the message of an error the code threw on purpose, a sentence for the others. */
        message: string;
        /** Where, in the preview of the panel only. */
        stack?: string;
        errors?: unknown[];
    }

    /** Who may open a page : everyone, signed-in visitors, or the visitors these rules let in. */
    export type Access =
        | 'public'
        | 'authenticated'
        | {
              /** The visitor is signed in. */
              authenticated?: boolean;
              /** The visitor is in one of these groups (the groups of the user of the auth provider). */
              groups?: string[];
              /** The visitor signed in with one of these auth providers. */
              providers?: string[];
              /** Code which decides : run before the loaders, `false` refuses (401 for a visitor who is not signed in, else 403). */
              check?: (ctx: PageContext) => boolean | Promise<boolean>;
          };

    /** How long an answer is kept. */
    export interface CacheConfig {
        /** Seconds the answer is kept by the server and by browsers. */
        maxAge?: number;
        /** Seconds an answer older than `maxAge` is still sent while a new one is made. */
        staleWhileRevalidate?: number;
        /**
         * `public` : one answer for every anonymous visitor (a signed-in visitor gets a page of its own).
         * `user` : one answer per visitor. `none` : never kept (the default).
         */
        scope?: 'public' | 'user' | 'none';
        /** Names `ctx.revalidate('products')` drops the kept answers of. */
        tags?: string[];
        /** The parts of the query which make another answer (all of them when not said). */
        query?: string[];
    }

    /** The settings of a page, of a layout (for every page inside it) or of an endpoint. */
    export interface PageConfig {
        /** The title : the title template of the website goes around it. */
        title?: string | ((data: any, ctx: PageContext) => string);
        /** `<meta name="description">` and `og:description`. */
        description?: string | ((data: any, ctx: PageContext) => string);
        /** `og:image` : a file of `public/` or an address. */
        image?: string | ((data: any, ctx: PageContext) => string);
        /** `<link rel="canonical">`. */
        canonical?: string | ((data: any, ctx: PageContext) => string);
        /** `false` : search engines do not index the page. */
        index?: boolean;
        /** Who may open the page. A layout says it for every page inside it. */
        access?: Access;
        /** How long the answer is kept. */
        cache?: CacheConfig;
        /** The UI libraries the page loads : `false` none, a list the ones it names, every one by default. */
        libraries?: false | string[];
        /** `false` : an endpoint takes requests without the CSRF token (an API other servers call). */
        csrf?: boolean;
        /** Whether the page is in `/sitemap.xml` (pages without parts which take values are, by default). */
        sitemap?: boolean | { changefreq?: 'always' | 'hourly' | 'daily' | 'weekly' | 'monthly' | 'yearly' | 'never'; priority?: number };
    }

    /** What `head` of a page or a layout gives : JSX for the head, or this. */
    export interface Head {
        title?: string;
        description?: string;
        image?: string;
        canonical?: string;
        index?: boolean;
        meta?: Record<string, string>[];
        links?: Record<string, string>[];
    }

    // ---- The context of a render ------------------------------------------------------------------------------------

    /** The visitor who signed in. */
    export interface User {
        /** The id of the user (its row, or the subject of its token). */
        id?: string;
        name?: string;
        email?: string;
        username?: string;
        /** Its groups : the column of groups of its auth provider, or what its token says. */
        groups: string[];
        /** The auth provider it signed in with. */
        provider?: string;
        /** The kind of its token : `db` (a user of a table), `custom`, `aws`, `google`, `azure`. */
        kind: 'db' | 'custom' | 'aws' | 'google' | 'azure';
        /** What its token says. */
        claims: Record<string, any>;
        /** Its row, for a user of a table (without its password). */
        [field: string]: any;
    }

    /** A query of the APIs of a table : the words of `g.sys.db`. */
    export interface TableQuery {
        instance: string;
        database: string;
        /** The table (`collection` is the same). */
        table?: string;
        collection?: string;
        find?: Record<string, any>;
        sort?: string | Record<string, number>;
        skip?: number;
        limit?: number;
        select?: string | Record<string, 0 | 1>;
        /** Rows of other tables in place of their ids : `deep: [{ s_key: 'category_id', t_col: 'categories' }]`. */
        deep?: any[];
        getTotalCount?: boolean;
        /** For `getById`, `updateById`, `removeById`. */
        id?: string | number;
        primaryKey?: string;
        /** For `saveSingleOrMultiple`, `masterSave`. */
        saveData?: Record<string, any> | Record<string, any>[];
        /** For `updateById`, `updateMany`, `replaceById`. */
        updateData?: Record<string, any>;
        /** For `aggregate`. */
        aggregateQuery?: any[];
        /** For `distinct`, `distinctQuery`. */
        distinctField?: string;
        /** Run the hooks of the API (they do not run for code). */
        skipHookRunning?: boolean;
        queryParams?: Record<string, any>;
        headers?: Record<string, string>;
        [option: string]: any;
    }

    /** The APIs of tables. */
    export interface Db {
        getAll<T = any>(query: TableQuery): Promise<T[]>;
        getById<T = any>(query: TableQuery): Promise<T>;
        query<T = any>(query: TableQuery): Promise<T[]>;
        count(query: TableQuery): Promise<number>;
        distinct<T = any>(query: TableQuery): Promise<T[]>;
        distinctQuery<T = any>(query: TableQuery): Promise<T[]>;
        aggregate<T = any>(query: TableQuery): Promise<T[]>;
        saveSingleOrMultiple<T = any>(query: TableQuery): Promise<T>;
        masterSave<T = any>(query: TableQuery): Promise<T>;
        arrayOperations<T = any>(query: TableQuery): Promise<T>;
        updateById<T = any>(query: TableQuery): Promise<T>;
        updateMany<T = any>(query: TableQuery): Promise<T>;
        replaceById<T = any>(query: TableQuery): Promise<T>;
        removeById<T = any>(query: TableQuery): Promise<T>;
        removeByQuery<T = any>(query: TableQuery): Promise<T>;
        /** The generated APIs (`g.sys.db.gen`) : tables without a schema. */
        gen: {
            getAllGen<T = any>(query: TableQuery): Promise<T[]>;
            getByIdGen<T = any>(query: TableQuery): Promise<T>;
            queryGen<T = any>(query: TableQuery): Promise<T[]>;
            countGen(query: TableQuery): Promise<number>;
            distinctGen<T = any>(query: TableQuery): Promise<T[]>;
            distinctQueryGen<T = any>(query: TableQuery): Promise<T[]>;
            aggregateGen<T = any>(query: TableQuery): Promise<T[]>;
            saveSingleOrMultipleGen<T = any>(query: TableQuery): Promise<T>;
            masterSaveGen<T = any>(query: TableQuery): Promise<T>;
            arrayOperationsGen<T = any>(query: TableQuery): Promise<T>;
            updateByIdGen<T = any>(query: TableQuery): Promise<T>;
            updateManyGen<T = any>(query: TableQuery): Promise<T>;
            replaceByIdGen<T = any>(query: TableQuery): Promise<T>;
            removeByIdGen<T = any>(query: TableQuery): Promise<T>;
            removeByQueryGen<T = any>(query: TableQuery): Promise<T>;
        };
    }

    export interface CustomApiCall {
        /** `GET` by default. */
        method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
        body?: unknown;
        query?: Record<string, string | number | boolean>;
        headers?: Record<string, string>;
    }

    export interface Cookies {
        get(name: string): string | undefined;
        all(): Record<string, string>;
        /** A cookie of the website : `HttpOnly`, `SameSite=Lax` and `Secure` over HTTPS unless the options say otherwise. */
        set(
            name: string,
            value: string,
            options?: { maxAge?: number; expires?: Date | string; path?: string; httpOnly?: boolean; secure?: boolean; sameSite?: 'lax' | 'strict' | 'none' },
        ): void;
        delete(name: string, options?: { path?: string }): void;
    }

    export interface Auth {
        /** The visitor who signed in, or `null`. */
        readonly user: User | null;
        readonly isLoggedIn: boolean;
        readonly groups: string[];
        hasGroup(...groups: string[]): boolean;
        /**
         * Signs the visitor in with an auth provider of the account (a token generator) : its token is kept in the
         * session of the visitor (an encrypted cookie, `HttpOnly`). Throws a 401 for a wrong name or password.
         * `await ctx.auth.login({ provider: 'customers', username: ctx.form.email, password: ctx.form.password })`.
         */
        login(options: { provider: string; username?: string; password?: string; [field: string]: any }): Promise<User>;
        /** Signs the visitor out. */
        logout(): Promise<void>;
        /**
         * Keeps a token the visitor got elsewhere (Google, Azure AD, AWS Cognito, a custom provider) : it is checked as
         * the APIs check it, and kept in the session. `await ctx.auth.setToken('google', credential)`.
         */
        setToken(kind: 'db' | 'custom' | 'aws' | 'google' | 'azure', token: string): Promise<User>;
    }

    export interface Cache {
        get<T = any>(key: string): Promise<T | undefined>;
        set(key: string, value: unknown, seconds?: number): Promise<void>;
        remove(key: string): Promise<void>;
        /** The value kept under the key, else what `make` gives, kept for `seconds`. */
        getOrSet<T>(key: string, seconds: number, make: () => Promise<T> | T): Promise<T>;
    }

    export interface FetchAnswer {
        status: number;
        headers: Record<string, string>;
        /** The body, as a text. */
        body: string;
        /** The body, read as JSON. */
        json?: any;
    }

    /** The request, the visitor, and what a page asks of the server. One per render : never keep it in a variable of a module. */
    export interface PageContext {
        readonly method: 'GET' | 'HEAD' | 'POST' | 'PUT' | 'PATCH' | 'DELETE' | 'OPTIONS';
        /** The path and the query, without the base path : `/products?page=2`. */
        readonly url: string;
        /** The path, without the base path : `/products`. */
        readonly path: string;
        readonly params: Record<string, string | string[]>;
        readonly query: Record<string, string | string[]>;
        /** The headers, their names in small letters. */
        readonly headers: Record<string, string>;
        /** The body : a form, or JSON. */
        readonly body: any;
        /** The fields of a form (or of a JSON object). */
        readonly form: Record<string, any>;
        /** The files of a form of several parts, written to the folder of the uploads. */
        readonly files: { fieldname: string; originalname: string; mimetype: string; size: number; path: string; filename: string }[];
        readonly ip: string;
        /** The language the visitor prefers (`accept-language`). */
        readonly locale: string;
        /** The CSRF token of the visitor : forms of the website get it by themselves, `fetch` sends it as `x-csrf-token`. */
        readonly csrf: string;
        /** The page is rendered for the preview of the panel : errors show what failed and where. */
        readonly dev: boolean;
        readonly site: { readonly name: string; readonly title?: string; readonly base: string; readonly origin: string };
        /** The visitor who signed in, or `null`. */
        readonly user: User | null;
        readonly auth: Auth;
        readonly cookies: Cookies;
        /**
         * The tables of the website : the ones `data.read` and `data.write` of `site.config.ts` list, with the rules of
         * their rows. Nothing else is reached : a new website reads no table until it lists it.
         */
        readonly db: Db;
        /**
         * The APIs of the account as the visitor : the access of each API, the groups of the API user of the website,
         * the tokens of the visitor its auth providers ask for, and its hooks, as for a request of the visitor's browser.
         */
        readonly api: {
            readonly db: Db;
            /** A custom API : `ctx.api.customApi('/shop/checkout', { method: 'POST', body })`. */
            customApi<T = any>(path: string, call?: CustomApiCall): Promise<T>;
        };
        /** `g.sys` : everything the account may do. Off unless `data.allowSys` of `site.config.ts` turns it on. */
        readonly sys: any;
        /** The cache of the website (Redis), its keys its own. */
        readonly cache: Cache;
        /** A request to another server : only to the hosts `data.fetch` of `site.config.ts` lists. */
        fetch(address: string, options?: { method?: string; headers?: Record<string, string>; body?: unknown; timeout?: number }): Promise<FetchAnswer>;
        /** Drops the kept answers of the pages with these tags. */
        revalidate(...tags: string[]): Promise<void>;
        /** The messages kept for this page by `flash` (shown once). */
        readonly flashes: { type: string; text: string }[];
        /** Keeps a message for the next page of the visitor : `ctx.flash('success', 'Saved')`. */
        flash(type: string, text?: string): void;
        status(code: number): PageContext;
        setHeader(name: string, value: string): PageContext;
        /** See `redirect` of `am-ssr`. */
        redirect(location: string | Url, status?: 301 | 302 | 303 | 307 | 308, options?: { external?: boolean }): never;
        notFound(message?: string): never;
        forbidden(message?: string): never;
        unauthorized(message?: string): never;
        error(status: number, message?: string): never;
        json(data: unknown, status?: number): Response;
        text(body: string, status?: number): Response;
        /** HTML : a text, or what a component gives (`ctx.html(await Card({ ... }))`). */
        html(body: string | Html, status?: number): Response;
        /** An address of the website with its base path, for a value which is no attribute : `ctx.link('/cart')`. */
        link(path: string): Url;
        asset(path: string): Url;
        withoutBase(path: string): Url;
        /** Writes to the console of the account. */
        log(...values: unknown[]): void;
    }

    // ---- The settings of the website (`site.config.ts`) ------------------------------------------------------------
    //
    // `site.config.ts` gives the settings as values : the server reads them when the file is saved (never by running
    // it), and decides with them before any code of a page runs. What it can not read is a problem of the website,
    // which the panel shows ; the website runs with the defaults of those settings, and a mistake never opens more.
    // Every setting : https://docs.apimaker.dev/v4/docs/ssr/site-config.html

    /**
     * A table of the account : `instance/database/table`, as the APIs of the account name it
     * (`mongodb/shop/products`). `*` for every table of a database : `mongodb/shop/*`.
     */
    export type TableName = `${string}/${string}/${string}`;

    /** What a rule of `data.write` lets a visitor do to the rows of its table. */
    export type TableWrite = 'create' | 'update' | 'delete';

    /** A table `ctx.db` reaches, with the rule of its rows. */
    export interface TableRule {
        /** `instance/database/table` : `mongodb/shop/orders`. `*` for every table of a database (`mongodb/shop/*`). */
        table: TableName;
        /**
         * The rows the website reaches : added to every query, update and removal of the table. `'$user.<field>'` is
         * a field of the visitor : `{ customer_id: '$user._id' }` reaches the rows of the visitor alone.
         *
         * @example { customer_id: '$user._id', deleted: { $ne: true } }
         */
        where?: Record<string, any>;
        /**
         * What every row the website saves gets : `{ customer_id: '$user._id' }`. By default, the equalities of
         * `where`, so a visitor never saves a row it could not read back.
         */
        set?: Record<string, any>;
        /**
         * The table is reached for a signed-in visitor only : for an anonymous one a read gives nothing and a write
         * is refused (401).
         *
         * @default false
         */
        requireUser?: boolean;
        /** The columns a read gives : the others never leave the server. All of them by default. */
        fields?: string[];
        /**
         * The writes a rule of `data.write` lets through (all by default) : `['create']` lets a visitor add rows (a
         * sign-up, an order) and never change nor remove one. A write it does not list is refused (403). In a rule of
         * `data.read` it is a problem.
         */
        allow?: TableWrite[];
    }

    /** Who may open a page which says nothing : the values of `access`, without code (`check` is for pages). */
    export type SiteAccess =
        | 'public'
        | 'authenticated'
        | {
              /** The visitor is signed in. */
              authenticated?: boolean;
              /** The visitor is in one of these groups (the groups of the user of the auth provider). */
              groups?: string[];
              /** The visitor signed in with one of these auth providers. */
              providers?: string[];
          };

    /** The sign-in of the visitors of the website. */
    export interface SiteAuth {
        /**
         * The auth providers (token generators) of the account the visitors sign in with, by their names :
         * `ctx.auth.login({ provider: 'customers', ... })` names one of them.
         *
         * @default []
         */
        providers?: string[];
        /**
         * The page a visitor who is not signed in is sent to, for a page which asks for a signed-in visitor : a path of
         * the website (`/login`), `?next=` added with the page asked for. Without it, such a visitor gets the page of
         * the error 401.
         */
        loginPath?: `/${string}`;
        /**
         * How long a session lasts, in days : 1 to 365.
         *
         * @default 7
         */
        sessionDays?: number;
    }

    /** What the code of the pages reaches of the account. */
    export interface SiteData {
        /**
         * The tables `ctx.db` reads, each a name or a rule : nothing else is read. A new website reads no table.
         *
         * @example ['mongodb/shop/products', { table: 'mongodb/shop/orders', where: { customer_id: '$user._id' }, requireUser: true }]
         * @default []
         */
        read?: (TableName | TableRule)[];
        /**
         * The tables `ctx.db` writes, each a name or a rule : `allow` keeps a table to some writes.
         *
         * @example [{ table: 'mongodb/shop/orders', where: { customer_id: '$user._id' }, requireUser: true, allow: ['create'] }]
         * @default []
         */
        write?: (TableName | TableRule)[];
        /**
         * The API user whose groups the calls of `ctx.api` carry, by its user name : `ctx.api` calls the APIs of the
         * account as the visitor, with the access of each API and the groups of this user.
         */
        apiUser?: string;
        /**
         * Turns `ctx.sys` on : `g.sys`, everything the account may do, with no rule of rows. Keep it off unless a page
         * needs it.
         *
         * @default false
         */
        allowSys?: boolean;
        /**
         * The hosts `ctx.fetch` may ask : `'api.stripe.com'`, or `'*.example.com'` for every host below a domain.
         *
         * @default []
         */
        fetch?: string[];
    }

    /** What the answers of the pages tell the browser. */
    export interface SiteSecurity {
        /**
         * The Content Security Policy of the pages : `strict` (the files of the website and of its UI libraries, and
         * the scripts with the nonce of the answer), `relaxed` (anything over https, inline scripts and `eval` too),
         * `off` (no policy), or a policy of your own, on one line : `{nonce}` in it is the nonce of the answer.
         *
         * @default 'strict'
         */
        csp?: 'strict' | 'relaxed' | 'off' | (string & {});
        /**
         * Who may show the pages in a frame (`frame-ancestors` of the CSP) : `["'none'"]` for nobody.
         *
         * @default ["'self'"]
         */
        frameAncestors?: string[];
        /**
         * Headers of every answer, by their names. The ones the server writes itself (`set-cookie`, `content-type`,
         * `content-length`, `location`, `transfer-encoding`, `connection`) are not taken.
         *
         * @example { 'x-robots-tag': 'noarchive' }
         * @default {}
         */
        headers?: Record<string, string>;
    }

    /** What the website tells search engines. */
    export interface SiteSeo {
        /**
         * `/sitemap.xml` : the public pages whose paths take no value. A page says otherwise with `config.sitemap`.
         *
         * @default true
         */
        sitemap?: boolean;
        /**
         * `/robots.txt` : `allow` every robot, `disallow` them all, or its text.
         *
         * @default 'allow'
         */
        robots?: 'allow' | 'disallow' | (string & {});
        /**
         * No page is indexed by search engines.
         *
         * @default false
         */
        noIndex?: boolean;
    }

    /** A path of the website sent elsewhere, before any code runs. */
    export interface SiteRedirect {
        /** A path of the website (`/old-shop`), or every path below one (`/old-shop/*`). */
        from: `/${string}`;
        /** A path of the website (`/products` : its base path is added) or an address (`https://example.com`). */
        to: string;
        /**
         * The status of the answer : 301 and 308 are kept by browsers, 302 and 307 are not.
         *
         * @default 308
         */
        status?: 301 | 302 | 307 | 308;
    }

    /** The website closed for its visitors while it is worked on. */
    export interface SiteMaintenance {
        /**
         * What the visitors read, with the status 503.
         *
         * @default 'The website is being worked on. Please come back soon.'
         */
        message?: string;
        /** The groups which still see the website. */
        allowGroups?: string[];
    }

    /**
     * What one render of a page of the website may take. Without a value, the settings of the server
     * (`ssr.memoryMb`, `ssr.cpuMs`, `ssr.timeoutMs`).
     */
    export interface SiteLimits {
        /** The memory of an engine of the website, in MB : 8 to 1024. */
        memoryMb?: number;
        /** The time the code of one render may run, in milliseconds : 10 to 60000. The waits for data do not count. */
        cpuMs?: number;
        /** The time of one render in all, the waits for data counted, in milliseconds : 100 to 600000. */
        timeoutMs?: number;
    }

    /** The settings of a website : `export default defineSite({ ... })` in `site.config.ts`. */
    export interface SiteConfig {
        /**
         * The title of the website : the title of a page which has none, and `ctx.site.title`. The title of the website
         * in the panel by default.
         */
        title?: string;
        /**
         * What goes around the title of a page : `%s` is the title of the page.
         *
         * @example '%s · My shop'
         */
        titleTemplate?: string;
        /** The description of a page which has none (`<meta name="description">`, `og:description`). */
        description?: string;
        /**
         * The language of the pages : `<html lang>`.
         *
         * @default 'en'
         */
        lang?: string;
        /**
         * The domains a reverse proxy serves the website at, at their root (`shop.example.com`) : for a request of such
         * a host, addresses of the website are written without `/ssr/<apiPath>/<name>`.
         *
         * @default []
         * @see https://docs.apimaker.dev/v4/docs/ssr/deployment.html
         */
        domains?: string[];
        /** The sign-in of the visitors. */
        auth?: SiteAuth;
        /**
         * Who may open a page which says nothing of itself (`access` of the page or of a layout around it). A value
         * which can not be read closes those pages (403) until it is right.
         *
         * @default 'public'
         */
        defaultAccess?: SiteAccess;
        /** The tables, the APIs and the hosts the code of the pages reaches. */
        data?: SiteData;
        /** How long the pages which say nothing are kept. None are kept by default. */
        cache?: CacheConfig;
        /** The CSP, the frames and the headers of the answers. */
        security?: SiteSecurity;
        /** The sitemap, `/robots.txt` and the indexing of the pages. */
        seo?: SiteSeo;
        /**
         * Paths sent elsewhere before any code runs.
         *
         * @example [{ from: '/old-shop/*', to: '/products', status: 301 }]
         * @default []
         */
        redirects?: SiteRedirect[];
        /**
         * A path with a slash at its end : sent to the path without it (`never`), a path without one sent to the path
         * with it (`always`), or both answered as they are (`ignore`).
         *
         * @default 'never'
         */
        trailingSlash?: 'never' | 'always' | 'ignore';
        /**
         * The website answers 503 with a message, but to the groups which may see it : `true`, or the message and
         * the groups.
         *
         * @default false
         */
        maintenance?: boolean | SiteMaintenance;
        /** What a render may take : more or less than the settings of the server. */
        limits?: SiteLimits;
    }

    const am: {
        raw: typeof raw;
        url: typeof url;
        asset: typeof asset;
        serialize: typeof serialize;
    };
    export default am;
}

/** What JSX is in the pages of an SSR website : HTML, written when the page renders. */
declare namespace JSX {
    type Element = import('am-ssr').Html;
    /** A component is a function of its props ; it may be `async`. */
    type ElementType = string | ((props: any) => unknown);
    interface ElementChildrenAttribute {
        children: {};
    }
    interface IntrinsicAttributes {
        key?: string | number | bigint | null;
    }

    type Value = string | number | boolean | null | undefined;
    type Url = string | import('am-ssr').Url;

    /** What every element takes. An attribute of another name is taken too (`x-data`, `hx-get`, `data-*`, `aria-*`). */
    interface HtmlAttributes {
        children?: unknown;
        id?: Value;
        /** A text, a list (`['btn', active && 'active']`) or an object (`{ active: true }`). */
        class?: string | unknown[] | Record<string, unknown> | null;
        className?: string | unknown[] | Record<string, unknown> | null;
        /** A text, or an object : `{ color: 'red', fontSize: 14 }`. */
        style?: string | Record<string, string | number | null | undefined>;
        title?: Value;
        lang?: Value;
        dir?: 'ltr' | 'rtl' | 'auto';
        hidden?: boolean;
        tabIndex?: number;
        tabindex?: number;
        role?: string;
        draggable?: boolean;
        contentEditable?: boolean | 'true' | 'false';
        contenteditable?: boolean | 'true' | 'false';
        spellcheck?: boolean;
        translate?: 'yes' | 'no';
        slot?: string;
        part?: string;
        inert?: boolean;
        popover?: boolean | 'auto' | 'manual';
        /** HTML which is written as it is, not escaped : never what a visitor wrote. */
        dangerouslySetInnerHTML?: { __html: string };
        [attribute: string]: any;
    }

    interface AnchorAttributes extends HtmlAttributes {
        href?: Url;
        target?: '_blank' | '_self' | '_parent' | '_top' | string;
        rel?: string;
        download?: boolean | string;
        hreflang?: string;
        type?: string;
    }
    interface ImgAttributes extends HtmlAttributes {
        src?: Url;
        alt?: string;
        width?: number | string;
        height?: number | string;
        loading?: 'lazy' | 'eager';
        decoding?: 'async' | 'sync' | 'auto';
        srcset?: string;
        sizes?: string;
        fetchpriority?: 'high' | 'low' | 'auto';
    }
    interface FormAttributes extends HtmlAttributes {
        /** `post` : the form gets the CSRF token of the visitor, and the `action` of the page takes it. */
        method?: 'get' | 'post' | 'GET' | 'POST' | 'dialog';
        action?: Url;
        enctype?: 'application/x-www-form-urlencoded' | 'multipart/form-data' | 'text/plain';
        novalidate?: boolean;
        autocomplete?: 'on' | 'off';
        target?: string;
    }
    interface InputAttributes extends HtmlAttributes {
        type?:
            | 'text' | 'email' | 'password' | 'number' | 'search' | 'tel' | 'url' | 'date' | 'datetime-local' | 'time'
            | 'month' | 'week' | 'color' | 'range' | 'checkbox' | 'radio' | 'file' | 'hidden' | 'submit' | 'reset'
            | 'button' | 'image';
        name?: string;
        value?: Value;
        defaultValue?: Value;
        placeholder?: string;
        required?: boolean;
        disabled?: boolean;
        readonly?: boolean;
        checked?: boolean;
        defaultChecked?: boolean;
        min?: number | string;
        max?: number | string;
        step?: number | string;
        minlength?: number;
        maxlength?: number;
        pattern?: string;
        autocomplete?: string;
        autofocus?: boolean;
        multiple?: boolean;
        accept?: string;
        list?: string;
        size?: number;
        form?: string;
        inputmode?: string;
    }
    interface ButtonAttributes extends HtmlAttributes {
        type?: 'submit' | 'button' | 'reset';
        name?: string;
        value?: Value;
        disabled?: boolean;
        form?: string;
        formaction?: Url;
        formmethod?: 'get' | 'post';
        autofocus?: boolean;
    }
    interface SelectAttributes extends HtmlAttributes {
        name?: string;
        value?: Value;
        required?: boolean;
        disabled?: boolean;
        multiple?: boolean;
        size?: number;
        autocomplete?: string;
        form?: string;
    }
    interface OptionAttributes extends HtmlAttributes {
        value?: Value;
        selected?: boolean;
        disabled?: boolean;
        label?: string;
    }
    interface TextareaAttributes extends HtmlAttributes {
        name?: string;
        /** Written as the content of the element. */
        value?: Value;
        defaultValue?: Value;
        placeholder?: string;
        rows?: number;
        cols?: number;
        required?: boolean;
        disabled?: boolean;
        readonly?: boolean;
        maxlength?: number;
        minlength?: number;
        wrap?: 'hard' | 'soft';
    }
    interface LabelAttributes extends HtmlAttributes {
        for?: string;
        htmlFor?: string;
    }
    interface ScriptAttributes extends HtmlAttributes {
        src?: Url;
        type?: string;
        defer?: boolean;
        async?: boolean;
        /** The nonce of the page is added by itself. */
        nonce?: string;
        integrity?: string;
        crossorigin?: 'anonymous' | 'use-credentials';
        nomodule?: boolean;
    }
    interface LinkAttributes extends HtmlAttributes {
        rel?: string;
        href?: Url;
        type?: string;
        media?: string;
        sizes?: string;
        as?: string;
        integrity?: string;
        crossorigin?: 'anonymous' | 'use-credentials';
        hreflang?: string;
    }
    interface MetaAttributes extends HtmlAttributes {
        name?: string;
        content?: Value;
        charset?: string;
        property?: string;
        'http-equiv'?: string;
        httpEquiv?: string;
    }
    interface MediaAttributes extends HtmlAttributes {
        src?: Url;
        controls?: boolean;
        autoplay?: boolean;
        loop?: boolean;
        muted?: boolean;
        playsinline?: boolean;
        poster?: Url;
        preload?: 'none' | 'metadata' | 'auto';
        width?: number | string;
        height?: number | string;
    }
    interface SourceAttributes extends HtmlAttributes {
        src?: Url;
        srcset?: string;
        type?: string;
        media?: string;
        sizes?: string;
    }
    interface IframeAttributes extends HtmlAttributes {
        src?: Url;
        width?: number | string;
        height?: number | string;
        allow?: string;
        allowfullscreen?: boolean;
        loading?: 'lazy' | 'eager';
        sandbox?: string;
        referrerpolicy?: string;
        name?: string;
    }
    interface TableCellAttributes extends HtmlAttributes {
        colspan?: number;
        rowspan?: number;
        headers?: string;
        scope?: 'row' | 'col' | 'rowgroup' | 'colgroup';
    }
    interface TimeAttributes extends HtmlAttributes {
        datetime?: string;
    }
    interface DetailsAttributes extends HtmlAttributes {
        open?: boolean;
        name?: string;
    }
    interface DialogAttributes extends HtmlAttributes {
        open?: boolean;
    }
    interface ProgressAttributes extends HtmlAttributes {
        value?: number;
        max?: number;
    }
    interface CanvasAttributes extends HtmlAttributes {
        width?: number | string;
        height?: number | string;
    }
    interface SvgAttributes extends HtmlAttributes {
        viewBox?: string;
        width?: number | string;
        height?: number | string;
        fill?: string;
        stroke?: string;
        xmlns?: string;
        d?: string;
    }

    interface IntrinsicElements {
        a: AnchorAttributes;
        abbr: HtmlAttributes;
        address: HtmlAttributes;
        article: HtmlAttributes;
        aside: HtmlAttributes;
        audio: MediaAttributes;
        b: HtmlAttributes;
        base: HtmlAttributes & { href?: Url; target?: string };
        blockquote: HtmlAttributes & { cite?: Url };
        body: HtmlAttributes;
        br: HtmlAttributes;
        button: ButtonAttributes;
        canvas: CanvasAttributes;
        caption: HtmlAttributes;
        cite: HtmlAttributes;
        code: HtmlAttributes;
        col: HtmlAttributes & { span?: number };
        colgroup: HtmlAttributes & { span?: number };
        data: HtmlAttributes & { value?: Value };
        datalist: HtmlAttributes;
        dd: HtmlAttributes;
        del: HtmlAttributes;
        details: DetailsAttributes;
        dfn: HtmlAttributes;
        dialog: DialogAttributes;
        div: HtmlAttributes;
        dl: HtmlAttributes;
        dt: HtmlAttributes;
        em: HtmlAttributes;
        embed: HtmlAttributes & { src?: Url; type?: string };
        fieldset: HtmlAttributes & { disabled?: boolean; name?: string };
        figcaption: HtmlAttributes;
        figure: HtmlAttributes;
        footer: HtmlAttributes;
        form: FormAttributes;
        h1: HtmlAttributes;
        h2: HtmlAttributes;
        h3: HtmlAttributes;
        h4: HtmlAttributes;
        h5: HtmlAttributes;
        h6: HtmlAttributes;
        head: HtmlAttributes;
        header: HtmlAttributes;
        hgroup: HtmlAttributes;
        hr: HtmlAttributes;
        html: HtmlAttributes;
        i: HtmlAttributes;
        iframe: IframeAttributes;
        img: ImgAttributes;
        input: InputAttributes;
        ins: HtmlAttributes;
        kbd: HtmlAttributes;
        label: LabelAttributes;
        legend: HtmlAttributes;
        li: HtmlAttributes & { value?: number };
        link: LinkAttributes;
        main: HtmlAttributes;
        map: HtmlAttributes & { name?: string };
        mark: HtmlAttributes;
        menu: HtmlAttributes;
        meta: MetaAttributes;
        meter: HtmlAttributes & { value?: number; min?: number; max?: number; low?: number; high?: number; optimum?: number };
        nav: HtmlAttributes;
        noscript: HtmlAttributes;
        object: HtmlAttributes & { data?: Url; type?: string };
        ol: HtmlAttributes & { start?: number; reversed?: boolean; type?: string };
        optgroup: HtmlAttributes & { label?: string; disabled?: boolean };
        option: OptionAttributes;
        output: HtmlAttributes & { for?: string; name?: string };
        p: HtmlAttributes;
        picture: HtmlAttributes;
        pre: HtmlAttributes;
        progress: ProgressAttributes;
        q: HtmlAttributes & { cite?: Url };
        s: HtmlAttributes;
        samp: HtmlAttributes;
        script: ScriptAttributes;
        search: HtmlAttributes;
        section: HtmlAttributes;
        select: SelectAttributes;
        slot: HtmlAttributes & { name?: string };
        small: HtmlAttributes;
        source: SourceAttributes;
        span: HtmlAttributes;
        strong: HtmlAttributes;
        style: HtmlAttributes & { media?: string };
        sub: HtmlAttributes;
        summary: HtmlAttributes;
        sup: HtmlAttributes;
        table: HtmlAttributes;
        tbody: HtmlAttributes;
        td: TableCellAttributes;
        template: HtmlAttributes;
        textarea: TextareaAttributes;
        tfoot: HtmlAttributes;
        th: TableCellAttributes & { abbr?: string };
        thead: HtmlAttributes;
        time: TimeAttributes;
        title: HtmlAttributes;
        tr: HtmlAttributes;
        track: HtmlAttributes & { src?: Url; kind?: string; srclang?: string; label?: string; default?: boolean };
        u: HtmlAttributes;
        ul: HtmlAttributes;
        var: HtmlAttributes;
        video: MediaAttributes;
        wbr: HtmlAttributes;
        svg: SvgAttributes;
        path: SvgAttributes;
        circle: SvgAttributes & { cx?: number | string; cy?: number | string; r?: number | string };
        rect: SvgAttributes & { x?: number | string; y?: number | string; rx?: number | string; ry?: number | string };
        line: SvgAttributes & { x1?: number | string; y1?: number | string; x2?: number | string; y2?: number | string };
        polyline: SvgAttributes & { points?: string };
        polygon: SvgAttributes & { points?: string };
        g: SvgAttributes;
        defs: SvgAttributes;
        use: SvgAttributes & { href?: Url };
        text: SvgAttributes & { x?: number | string; y?: number | string };
        /** Custom elements and the other elements of SVG. */
        [element: string]: HtmlAttributes;
    }
}
