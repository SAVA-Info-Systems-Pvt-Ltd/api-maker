import { classNames } from 'am-ssr';
import { allSections } from '@/lib/docs';

/** The navigation of the docs : the sections, their pages, the page open now marked. */
export default function Sidebar({ current }: { current: string }) {
    return (
        <nav class="sidebar" aria-label="Docs">
            {allSections().map((section) => (
                <div class="sidebar-section">
                    <p class="sidebar-title">{section.title}</p>
                    <ul>
                        {section.pages.map((page) => {
                            const path = `/docs/${section.slug}/${page.slug}`;
                            return (
                                <li>
                                    <a href={path} class={classNames({ active: path === current })} aria-current={path === current ? 'page' : undefined}>
                                        {page.title}
                                    </a>
                                </li>
                            );
                        })}
                    </ul>
                </div>
            ))}
        </nav>
    );
}
