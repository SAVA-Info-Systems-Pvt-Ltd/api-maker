import { slugify } from 'am-ssr';
import sections from '@/data/docs.json';

export interface Block {
    type: 'p' | 'h2' | 'h3' | 'code' | 'list' | 'note' | 'warning';
    text?: string;
    lang?: string;
    items?: string[];
}

export interface Page {
    slug: string;
    title: string;
    summary: string;
    blocks: Block[];
}

export interface Section {
    slug: string;
    title: string;
    pages: Page[];
}

/** A page with where it is : its section, its path, the pages before and after it. */
export interface Placed {
    section: Section;
    page: Page;
    path: string;
    previous: { title: string; path: string } | null;
    next: { title: string; path: string } | null;
}

export function allSections(): Section[] {
    return sections as Section[];
}

/** Every page in the order of the navigation, with its path. */
export function allPages(): { section: Section; page: Page; path: string }[] {
    return allSections().flatMap((section) => section.pages.map((page) => ({ section, page, path: `/docs/${section.slug}/${page.slug}` })));
}

/** The page of the parts of a path (`['guides', 'routing']`), or none. */
export function placed(parts: string[]): Placed | undefined {
    const pages = allPages();
    const index = pages.findIndex((item) => item.section.slug === parts[0] && item.page.slug === parts[1]);
    if (index < 0 || parts.length !== 2) return undefined;
    const link = (item?: { page: Page; path: string }) => (item ? { title: item.page.title, path: item.path } : null);
    return { ...pages[index], previous: link(pages[index - 1]), next: link(pages[index + 1]) };
}

/** The headings of a page, for the list « On this page » : their texts, and the ids their elements get. */
export function headingsOf(page: Page): { id: string; text: string; level: number }[] {
    return page.blocks
        .filter((block) => block.type === 'h2' || block.type === 'h3')
        .map((block) => ({ id: slugify(block.text ?? ''), text: block.text ?? '', level: block.type === 'h2' ? 2 : 3 }));
}

/** The pages whose title, summary or text hold every word. */
export function search(text: string): { section: Section; page: Page; path: string }[] {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean).slice(0, 8);
    if (words.length === 0) return [];
    return allPages().filter(({ page }) => {
        const all = [page.title, page.summary, ...page.blocks.map((block) => [block.text ?? '', ...(block.items ?? [])].join(' '))].join(' ').toLowerCase();
        return words.every((word) => all.includes(word));
    });
}
