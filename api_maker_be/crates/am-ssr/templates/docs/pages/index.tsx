import type { PageConfig } from 'am-ssr';
import { allSections } from '@/lib/docs';

export const config: PageConfig = { title: 'Documentation' };

export default function Home() {
    return (
        <main class="home">
            <h1>Documentation</h1>
            <p class="lead">From the first step to the last detail.</p>
            <div class="cards">
                {allSections().map((section) => (
                    <section class="card">
                        <h2>{section.title}</h2>
                        <ul>
                            {section.pages.map((page) => (
                                <li>
                                    <a href={`/docs/${section.slug}/${page.slug}`}>{page.title}</a>
                                    <span class="muted"> — {page.summary}</span>
                                </li>
                            ))}
                        </ul>
                    </section>
                ))}
            </div>
        </main>
    );
}
