// The keys a function gets from its environment : the newer named keys first (JSON of named keys, then one key),
// the legacy JWT keys last.

function keyOf(many: string, one: string, legacy: string): string {
    const named = Deno.env.get(many)
    if (named) {
        try {
            const keys = JSON.parse(named) as Record<string, string>
            if (keys.default) return keys.default
        } catch {
            // Not JSON : fall through to the other names.
        }
    }
    const key = Deno.env.get(one) ?? Deno.env.get(legacy)
    if (!key) throw new Error(`None of ${many}, ${one}, ${legacy} is set`)
    return key
}

export const publishableKey = (): string =>
    keyOf('SUPABASE_PUBLISHABLE_KEYS', 'SUPABASE_PUBLISHABLE_KEY', 'SUPABASE_ANON_KEY')

export const secretKey = (): string => keyOf('SUPABASE_SECRET_KEYS', 'SUPABASE_SECRET_KEY', 'SUPABASE_SERVICE_ROLE_KEY')
