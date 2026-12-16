import { classNames } from 'am-ssr';
import type { LayoutProps, PageConfig } from 'am-ssr';

/**
 * The pages of `account/` are for signed-in customers : a layout says it for every page inside it, and the server
 * refuses the others before any code runs (they go to /login?next=...).
 */
export const config: PageConfig = { access: 'authenticated', index: false };

export default function AccountLayout({ children, ctx }: LayoutProps) {
    const links = [
        { href: '/account', label: 'Account', icon: 'person' },
        { href: '/account/orders', label: 'Orders', icon: 'receipt' },
    ];
    return (
        <div class="container">
            <div class="row g-4">
                <aside class="col-md-3">
                    <div class="list-group">
                        {links.map((link) => (
                            <a class={classNames('list-group-item list-group-item-action', { active: ctx.path === link.href })} href={link.href}>
                                <i class={`bi bi-${link.icon} me-2`} aria-hidden="true"></i>
                                {link.label}
                            </a>
                        ))}
                    </div>
                </aside>
                <div class="col-md-9">{children}</div>
            </div>
        </div>
    );
}
