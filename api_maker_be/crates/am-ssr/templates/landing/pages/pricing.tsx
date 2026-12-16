import { classNames, formatCurrency } from 'am-ssr';
import type { PageConfig, PageContext, PageProps } from 'am-ssr';
import Newsletter from '@/components/Newsletter';

export const config: PageConfig = {
    title: 'Pricing',
    description: 'Free to start, simple when you grow.',
    // `?billing=yearly` is another page, kept apart ; the rest of the query is not.
    cache: { maxAge: 600, scope: 'public', query: ['billing'] },
};

const PLANS = [
    { name: 'Starter', monthly: 0, text: 'For a side project.', features: ['1 website', '10,000 requests a day', 'Community support'], highlight: false },
    { name: 'Team', monthly: 49, text: 'For a product with customers.', features: ['10 websites', '1,000,000 requests a day', 'Your own domains', 'Email support'], highlight: true },
    { name: 'Business', monthly: 199, text: 'For a company with many teams.', features: ['Unlimited websites', 'Unlimited requests', 'Single sign-on', 'A support engineer'], highlight: false },
];

export function loader(ctx: PageContext) {
    return { yearly: ctx.query.billing === 'yearly' };
}

export default function Pricing({ data, ctx }: PageProps<typeof loader>) {
    const price = (monthly: number) => (data.yearly ? Math.round(monthly * 10) : monthly);
    return (
        <section class="py-20">
            <div class="mx-auto max-w-6xl px-6">
                <h1 class="text-center text-4xl font-extrabold tracking-tight text-slate-900">Pricing</h1>
                <p class="mt-4 text-center text-slate-600">Free to start. Two months free when you pay for a year.</p>
                <div class="mx-auto mt-8 flex w-fit rounded-full bg-slate-100 p-1 text-sm font-semibold">
                    <a href="/pricing" class={classNames('rounded-full px-4 py-1.5', data.yearly ? 'text-slate-600' : 'bg-white shadow-sm text-slate-900')}>Monthly</a>
                    <a href="/pricing?billing=yearly" class={classNames('rounded-full px-4 py-1.5', data.yearly ? 'bg-white shadow-sm text-slate-900' : 'text-slate-600')}>Yearly</a>
                </div>
                <div class="mt-12 grid gap-6 lg:grid-cols-3">
                    {PLANS.map((plan) => (
                        <div class={classNames('flex flex-col rounded-3xl p-8 ring-1', plan.highlight ? 'bg-slate-900 text-white ring-slate-900 shadow-xl' : 'bg-white ring-slate-200')}>
                            <h2 class="text-lg font-semibold">{plan.name}</h2>
                            <p class={plan.highlight ? 'mt-2 text-slate-300' : 'mt-2 text-slate-600'}>{plan.text}</p>
                            <p class="mt-6 flex items-baseline gap-1">
                                <span class="text-4xl font-extrabold">{formatCurrency(price(plan.monthly), 'USD', { decimals: 0 })}</span>
                                <span class={plan.highlight ? 'text-slate-300' : 'text-slate-500'}>/{data.yearly ? 'year' : 'month'}</span>
                            </p>
                            <ul class="mt-6 flex-1 space-y-3 text-sm">
                                {plan.features.map((feature) => (
                                    <li class="flex gap-2">
                                        <span class={plan.highlight ? 'text-brand-100' : 'text-brand-600'}>✓</span>
                                        {feature}
                                    </li>
                                ))}
                            </ul>
                            <a href="#newsletter" class={classNames('mt-8 rounded-full px-4 py-2.5 text-center font-semibold', plan.highlight ? 'bg-brand-500 text-white hover:bg-brand-600' : 'bg-brand-50 text-brand-700 hover:bg-brand-100')}>
                                {plan.monthly === 0 ? 'Start free' : `Choose ${plan.name}`}
                            </a>
                        </div>
                    ))}
                </div>
                <div id="newsletter" class="mt-20 flex flex-col items-center gap-4 text-center">
                    <h2 class="text-2xl font-bold text-slate-900">Not ready yet ?</h2>
                    <p class="text-slate-600">Hear from us once a month.</p>
                    <Newsletter back={ctx.path} />
                </div>
            </div>
        </section>
    );
}
