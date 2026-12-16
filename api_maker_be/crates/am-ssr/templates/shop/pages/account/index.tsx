import type { PageConfig, PageProps } from 'am-ssr';

export const config: PageConfig = { title: 'Your account' };

export default function Account({ ctx }: PageProps) {
    const user = ctx.user!;
    return (
        <>
            <h1 class="h3 mb-4">Hello {user.fullName ?? user.name}</h1>
            <dl class="row">
                <dt class="col-sm-3">Email</dt>
                <dd class="col-sm-9">{user.email}</dd>
                <dt class="col-sm-3">Groups</dt>
                <dd class="col-sm-9">{user.groups.join(', ') || 'none'}</dd>
                <dt class="col-sm-3">Signed in with</dt>
                <dd class="col-sm-9">{user.provider}</dd>
            </dl>
            <a class="btn btn-outline-primary" href="/account/orders">Your orders</a>
        </>
    );
}
