/** A feature : an icon (a path of SVG), a title and a sentence. */
export default function Feature({ title, icon, children }: { title: string; icon: string; children?: unknown }) {
    return (
        <div class="rounded-2xl border border-slate-100 bg-white p-6 shadow-sm transition hover:-translate-y-0.5 hover:shadow-md">
            <div class="mb-4 grid h-11 w-11 place-items-center rounded-xl bg-brand-50 text-brand-600">
                <svg viewBox="0 0 24 24" width="24" height="24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
                    <path d={icon} />
                </svg>
            </div>
            <h3 class="font-semibold text-slate-900">{title}</h3>
            <p class="mt-2 text-sm leading-6 text-slate-600">{children}</p>
        </div>
    );
}
