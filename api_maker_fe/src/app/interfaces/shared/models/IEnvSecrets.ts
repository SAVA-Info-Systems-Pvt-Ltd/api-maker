/**
 * Secrets the code of an account reads with `g.sys.system.getSecret('NAME')` after its default secret : variables of the
 * environment of the server (`am__secretsFromEnvironment` lists them), and for the account of a project moved from
 * Supabase, the secrets of its Edge Functions. The panel shows them read-only : names, sources and digests, never values
 * (`POST /api/sites/secrets-environment/:apiPath/cards`).
 */
export interface IEnvSecretItem {
    name: string;
    /** Where the value comes from, in words : "Environment of the server", "supabase/functions/.env"… */
    source: string;
    /** SHA-256 of the value, in hexadecimal. */
    digest: string;
}

export interface IEnvSecretCard {
    key: 'environment' | 'supabase';
    name: string;
    readOnly: true;
    /** The names and prefixes (`STRIPE_*`) which are read. */
    patterns: string[];
    /** The setting of the server which lists them (`am__secretsFromEnvironment`). */
    setting?: string;
    /** The project, for the card of Supabase. */
    project?: string;
    items: IEnvSecretItem[];
}

export interface IEnvSecretCards {
    cards: IEnvSecretCard[];
}
