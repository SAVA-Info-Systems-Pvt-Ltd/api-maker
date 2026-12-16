import type { PageConfig, PageProps } from 'am-ssr';

/**
 * Who may open the page, decided by the server before any code of the page runs :
 * - 'authenticated' : a signed-in visitor (one of `auth.providers` of site.config.ts) ;
 * - { groups: ['admin'] } : a signed-in visitor of one of these groups ;
 * - { providers: ['customers'] } : signed in with one of these providers ;
 * - { check: (ctx) => ... } : code which decides, run before the loader.
 * A visitor who is not signed in goes to `auth.loginPath` (with `?next=`) ; one who may not gets the page of 403.
 */
export const config: PageConfig = {
    title: 'My account',
    access: 'authenticated',
    // Pages of a visitor are never kept for others ; `scope: 'user'` would keep one per visitor.
    index: false,
};

export default function Account({ ctx }: PageProps) {
    const user = ctx.user!;
    return (
        <section>
            <h1>Hello {user.name ?? user.email}</h1>
            <dl>
                <dt>Email</dt>
                <dd>{user.email}</dd>
                <dt>Groups</dt>
                <dd>{user.groups.join(', ') || 'none'}</dd>
                <dt>Signed in with</dt>
                <dd>{user.provider}</dd>
            </dl>
            <form method="post" action="/logout">
                <button type="submit">Sign out</button>
            </form>
        </section>
    );
}
