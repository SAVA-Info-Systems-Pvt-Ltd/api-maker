import type { PageContext } from 'am-ssr';
import posts from '@/data/posts.json';
import authors from '@/data/authors.json';

/** A part of the body of a post : a paragraph, a title, code, a quote, a list, a callout. */
export interface Block {
    type: 'p' | 'h2' | 'h3' | 'code' | 'quote' | 'list' | 'callout';
    text?: string;
    lang?: string;
    items?: string[];
}

export interface Post {
    slug: string;
    title: string;
    summary: string;
    date: string;
    author: string;
    tags: string[];
    featured?: boolean;
    blocks: Block[];
}

export interface Author {
    id: string;
    name: string;
    role: string;
    bio: string;
}

/**
 * Where the posts come from : `'json'` (data/posts.json) or `'table'` (a table of the account, listed in
 * `data.read` of site.config.ts). The pages call these functions only : they do not know which.
 */
const SOURCE = 'json' as 'json' | 'table';
const TABLE = { instance: 'mongodb', database: 'blog', table: 'posts' };

/** Every post, the latest first. */
export async function allPosts(ctx: PageContext): Promise<Post[]> {
    if (SOURCE === 'table') {
        return ctx.db.query<Post>({ ...TABLE, find: { published: true }, sort: { date: -1 }, limit: 500 });
    }
    return [...(posts as Post[])].sort((a, b) => b.date.localeCompare(a.date));
}

/** The post of a slug, or none. */
export async function postOf(ctx: PageContext, slug: string): Promise<Post | undefined> {
    if (SOURCE === 'table') {
        const found = await ctx.db.query<Post>({ ...TABLE, find: { slug, published: true }, limit: 1 });
        return found[0];
    }
    return (posts as Post[]).find((post) => post.slug === slug);
}

export function authorOf(id: string): Author | undefined {
    return (authors as Author[]).find((author) => author.id === id);
}

export function allAuthors(): Author[] {
    return authors as Author[];
}

/** The tags, with how many posts each has, the most used first. */
export function tagsOf(list: Post[]): { tag: string; count: number }[] {
    const counts = new Map<string, number>();
    for (const post of list) for (const tag of post.tags) counts.set(tag, (counts.get(tag) ?? 0) + 1);
    return [...counts.entries()].map(([tag, count]) => ({ tag, count })).sort((a, b) => b.count - a.count || a.tag.localeCompare(b.tag));
}

/** The posts whose title, summary or tags hold every word of a search. */
export function search(list: Post[], text: string): Post[] {
    const words = text.toLowerCase().split(/\s+/).filter(Boolean);
    if (words.length === 0) return [];
    return list.filter((post) => {
        const haystack = [post.title, post.summary, ...post.tags].join(' ').toLowerCase();
        return words.every((word) => haystack.includes(word));
    });
}

/** Minutes to read a post : 220 words a minute. */
export function readingTime(post: Post): number {
    const words = post.blocks.map((block) => [block.text ?? '', ...(block.items ?? [])].join(' ')).join(' ').split(/\s+/).length;
    return Math.max(1, Math.round(words / 220));
}
