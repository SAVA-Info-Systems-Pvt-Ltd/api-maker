import type { ErrorProps, PageConfig } from 'am-ssr';

export const config: PageConfig = { title: 'Not found', index: false };

export default function NotFound({ error }: ErrorProps) {
    return (
        <section class="mx-auto max-w-xl px-6 py-32 text-center">
            <p class="text-6xl font-extrabold text-brand-600">404</p>
            <h1 class="mt-4 text-2xl font-bold text-slate-900">This page does not exist</h1>
            <p class="mt-2 text-slate-600">{error.message}</p>
            <a href="/" class="mt-8 inline-block rounded-full bg-brand-600 px-5 py-2.5 font-semibold text-white hover:bg-brand-700">Back home</a>
        </section>
    );
}
