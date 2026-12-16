import type { LayoutProps, PageConfig } from 'am-ssr';

/**
 * Every page of `admin/` is for the group `admin` : the server checks it before any code of these pages runs, and a
 * person without the group gets the page of the error 403. The groups are the column of groups of the auth
 * provider (`staff`), or what its token says.
 */
export const config: PageConfig = { access: { groups: ['admin'] } };

export default function AdminLayout({ children }: LayoutProps) {
    return (
        <>
            <div class="alert alert-secondary py-2 small"><i class="bi bi-shield-lock me-1" aria-hidden="true"></i>Admin : the group admin sees these pages.</div>
            {children}
        </>
    );
}
