import type { PageConfig, PageProps } from 'am-ssr';
import Feature from '@/components/Feature';
import Newsletter from '@/components/Newsletter';

export const config: PageConfig = {
    title: 'Ship your next product in days',
    description: 'Data, APIs and pages in one place : build the product, not the plumbing.',
    image: '/og.png',
};

const FEATURES = [
    { title: 'APIs in minutes', icon: 'M4 6h16M4 12h16M4 18h10', text: 'Every table gets its APIs, with their access, their hooks and their cache.' },
    { title: 'Pages from the server', icon: 'M3 5h18v14H3zM3 9h18', text: 'Pages written in TSX, rendered next to the data, sent as HTML.' },
    { title: 'Secure by default', icon: 'M12 3l8 4v5c0 5-3.5 8-8 9-4.5-1-8-4-8-9V7z', text: 'Every value escaped, forms with a CSRF token, data a page reaches listed.' },
    { title: 'Fast everywhere', icon: 'M13 2L3 14h8l-1 8 10-12h-8z', text: 'Pages kept by the server, files kept by browsers for a year.' },
    { title: 'Your own domain', icon: 'M12 2a10 10 0 100 20 10 10 0 000-20zM2 12h20', text: 'A reverse proxy shows the website at the root of its own domain.' },
    { title: 'Git, always', icon: 'M6 3v12M18 9a3 3 0 100-6 3 3 0 000 6zM6 21a3 3 0 100-6 3 3 0 000 6zM18 9a9 9 0 01-9 9', text: 'Commit, pull and push the files of the website with the rest of the account.' },
];

const QUOTES = [
    { text: 'We moved our shop over a weekend. The pages are faster than the old ones, and we wrote less code.', name: 'Ann Ortega', role: 'CTO, Northwind' },
    { text: 'The rules of the tables are what sold us : a customer reaches its own orders, and we did not write a line for it.', name: 'Ravi Menon', role: 'Lead engineer, Acme' },
];

const QUESTIONS = [
    { q: 'Do I need to know React ?', a: 'No. The pages are TSX, which reads like HTML with values in braces. Nothing runs in the browser unless you add a script.' },
    { q: 'Where are the pages rendered ?', a: 'On the server, next to your data, in an engine of their own with a limit of memory and of time.' },
    { q: 'Can I use Bootstrap or Tailwind ?', a: 'Yes : add a library from the catalog of the panel, or any package of npm, with its hash.' },
    { q: 'How do visitors sign in ?', a: 'With the auth providers of the account : a table of users, Google, Azure AD, AWS Cognito or your own.' },
];

export default function Home({ ctx }: PageProps) {
    return (
        <>
            <section class="relative overflow-hidden">
                <div class="absolute inset-0 -z-10 bg-[radial-gradient(60rem_30rem_at_70%_-10%,var(--color-brand-100),transparent)]"></div>
                <div class="mx-auto max-w-6xl px-6 pb-20 pt-24 text-center">
                    <p class="mx-auto mb-6 w-fit rounded-full border border-brand-100 bg-brand-50 px-4 py-1 text-sm font-medium text-brand-700">New : pages rendered on the server</p>
                    <h1 class="mx-auto max-w-3xl text-4xl font-extrabold tracking-tight text-slate-900 sm:text-6xl">Ship your next product in days, not months.</h1>
                    <p class="mx-auto mt-6 max-w-2xl text-lg leading-8 text-slate-600">Data, APIs and pages in one place. Build the product, not the plumbing.</p>
                    <div class="mt-10 flex flex-wrap items-center justify-center gap-4">
                        <a href="/pricing" class="rounded-full bg-brand-600 px-6 py-3 font-semibold text-white shadow-lg shadow-brand-600/20 hover:bg-brand-700">Start free</a>
                        <a href="#features" class="rounded-full px-6 py-3 font-semibold text-slate-700 ring-1 ring-slate-200 hover:bg-slate-50">See how it works →</a>
                    </div>
                </div>
            </section>

            <section id="features" class="bg-slate-50 py-24">
                <div class="mx-auto max-w-6xl px-6">
                    <h2 class="text-center text-3xl font-bold tracking-tight text-slate-900">Everything a product needs</h2>
                    <p class="mx-auto mt-4 max-w-2xl text-center text-slate-600">What would take a team weeks to wire, ready the day you start.</p>
                    <div class="mt-14 grid gap-6 sm:grid-cols-2 lg:grid-cols-3">
                        {FEATURES.map((feature) => (
                            <Feature title={feature.title} icon={feature.icon}>{feature.text}</Feature>
                        ))}
                    </div>
                </div>
            </section>

            <section class="py-24">
                <div class="mx-auto grid max-w-6xl gap-8 px-6 md:grid-cols-2">
                    {QUOTES.map((quote) => (
                        <figure class="rounded-2xl bg-slate-900 p-8 text-white">
                            <blockquote class="text-lg leading-8">“{quote.text}”</blockquote>
                            <figcaption class="mt-6 text-sm text-slate-300">
                                <strong class="text-white">{quote.name}</strong> · {quote.role}
                            </figcaption>
                        </figure>
                    ))}
                </div>
            </section>

            <section id="faq" class="bg-slate-50 py-24">
                <div class="mx-auto max-w-3xl px-6">
                    <h2 class="text-center text-3xl font-bold tracking-tight text-slate-900">Questions</h2>
                    <div class="mt-10 divide-y divide-slate-200 rounded-2xl bg-white shadow-sm">
                        {QUESTIONS.map((item) => (
                            <details class="group p-6">
                                <summary class="flex cursor-pointer list-none items-center justify-between font-semibold text-slate-900">
                                    {item.q}
                                    <span class="ml-4 text-brand-600 transition group-open:rotate-45">+</span>
                                </summary>
                                <p class="mt-3 leading-7 text-slate-600">{item.a}</p>
                            </details>
                        ))}
                    </div>
                </div>
            </section>

            <section class="py-24">
                <div class="mx-auto flex max-w-6xl flex-col items-center gap-6 px-6 text-center">
                    <h2 class="text-3xl font-bold tracking-tight text-slate-900">News, once a month</h2>
                    <p class="max-w-xl text-slate-600">What we shipped, and what we learned. No spam, one click to leave.</p>
                    <Newsletter back={ctx.path} />
                </div>
            </section>
        </>
    );
}
