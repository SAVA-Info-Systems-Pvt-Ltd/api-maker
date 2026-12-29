/** The Supabase section of a project's account (`/api/sites/supabase/:apiPath/<route>`). */

/** A route of the section. */
export type TSbRoute =
    | 'overview'
    | 'secrets'
    | 'mail'
    | 'mail-test'
    | 'mail-message'
    | 'mail-clear'
    | 'auth'
    | 'auth-user-delete'
    | 'storage'
    | 'functions'
    | 'realtime'
    | 'policies'
    | 'webhooks'
    | 'import-report'
    | 'unmet-clear'
    | 'shadow'
    | 'shadow-clear'
    | 'graphql'
    | 'graphql-on'
    | 'graphql-run'
    | 'queues'
    | 'queues-on'
    | 'queues-expose'
    | 'queue-create'
    | 'queue-drop'
    | 'queue-purge'
    | 'queue-messages'
    | 'queue-send'
    | 'queue-message-delete'
    | 'queue-message-archive';

/** How the mails of Auth go out : kept by Mailpit, or by the project's own provider (a hook) ; `none` : the project is on
 * the Internet, and nothing sends them. */
export type TSbSending = 'catcher' | 'hook' | 'none';

/** A hook of Auth which is on, and why it can not be called when it can not. */
export interface ISbHook {
    uri: string | null;
    problem: string | null;
}

/** How the SMS of Auth go out. */
export interface ISbSms {
    sending: TSbSending;
    hook: ISbHook | null;
    /** Whether people sign in by phone at all. */
    phoneSignIn: boolean;
    /** The provider Supabase's settings name (`twilio`), which the project's own function takes the place of. */
    provider: string | null;
}

/** A mail the catcher keeps. */
export interface ISbMail {
    id: string;
    from: { name: string; address: string };
    to: string[];
    subject: string;
    created: string;
    snippet: string;
    /** It is an SMS. */
    sms?: boolean;
    html?: string;
    text?: string;
}

/** The page Mail and SMS : how each goes out, Mailpit's address, and what it keeps, the newest first. */
export interface ISbMailPage {
    sending: TSbSending;
    /** The hook which sends the mails, when one is on. */
    hook: ISbHook | null;
    sms: ISbSms;
    /** The project runs on a developer's machine. */
    local: boolean;
    /** Mailpit keeps a copy of what goes out. */
    keepCopy: boolean;
    catcher: { url: string; total: number };
    mails: ISbMail[];
}

/** What a test mail, or a test SMS, did. */
export interface ISbMailTest {
    success: boolean;
    message: string;
}

/** The page Overview. */
export interface ISbOverview {
    name: string;
    folder: string;
    adminPath: string;
    fromSupabase: boolean;
    urls: { [name: string]: string };
    ports: { api: number; panel: number; mail: number };
    keys: { anon: string; publishable: string[]; serviceRole: string; secret: string[] };
    database: string;
    schemas: string[];
    policies: string;
    webhooks: string;
    changes: string;
    files: any;
}

/** A user of the project, as the page Auth lists it. */
export interface ISbUser {
    id: string;
    email: string;
    phone: string;
    providers: string[];
    createdAt: string;
    lastSignInAt: string | null;
    confirmed: boolean;
    banned: boolean;
    anonymous: boolean;
    sso: boolean;
}

/** The page Auth. */
export interface ISbAuthPage {
    signIn: {
        email: boolean;
        phone: boolean;
        anonymous: boolean;
        signup: boolean;
        emailConfirmations: boolean;
        providers: string[];
        manualLinking: boolean;
        passkeys: boolean;
        saml: boolean;
        totp: boolean;
        webauthn: boolean;
        siteUrl: string;
        redirectUrls: string[];
        jwtExpiry: number;
    };
    users: ISbUser[];
    total: number;
    page: number;
    pageSize: number;
    sso: { id: string; entityId: string; domains: string[] }[];
}

/** A bucket of Storage. */
export interface ISbBucket {
    id: string;
    name: string;
    public: boolean;
    fileSizeLimit: number | null;
    allowedMimeTypes: string[] | null;
    createdAt: string;
    files: number;
    bytes: number;
}

/** The page Storage. */
export interface ISbStoragePage {
    buckets: ISbBucket[];
    url: string;
    s3: { url: string; region: string; accessKeyId: string; secretAccessKey: string };
    transforms: boolean;
    resumable: string;
    fileSizeLimit: string;
    /** Where the files are kept : a folder, or a bucket of S3 (never its keys). */
    backend?: ISbStorageBackend;
}

/** Where the files of Storage are kept : `[storage] backend` of config.toml. */
export interface ISbStorageBackend {
    kind: 'folder' | 's3';
    folder?: string;
    bucket?: string;
    endpoint?: string;
    region?: string;
    prefix?: string;
    pathStyle?: boolean;
}

/** An Edge Function. */
export interface ISbFunction {
    name: string;
    url: string;
    verifyJwt: boolean;
    entry: string | null;
    running: boolean;
    /** Why it does not start, in the words of Deno. */
    problem: string | null;
}

/** A line a function wrote. */
export interface ISbFunctionLine {
    at: number;
    function: string;
    error: boolean;
    text: string;
}

/** The page Edge Functions. */
export interface ISbFunctionsPage {
    functions: ISbFunction[];
    folder: string;
    /** Where the functions run now : a sandbox of the account of the project, or processes of the server (`why` there is no sandbox). */
    home?: { runIn: string; fromConfig: boolean; in: 'sandbox' | 'process'; sandbox?: { name: string; image: string } | null; version?: string | null; why?: string | null };
    /** The Deno the functions run in : `missing` until the engine downloaded it. */
    runtime: { version?: string; program?: string | null; from?: string; missing?: boolean; problem?: string };
    lines: ISbFunctionLine[];
}

/** The page Realtime. */
export interface ISbRealtimePage {
    url: string;
    tables: { schema: string; table: string; event: string }[];
    channels: { topic: string; clients: number }[];
    clients: number;
    alwaysOn: boolean;
    changes: string;
}

/** The page Policies : the tables and policies of the database, which PostgreSQL applies (`mode` : native, hooks, both). */
export interface ISbPoliciesPage {
    mode: string;
    tables: { schema: string; table: string; rls: boolean; forced: boolean }[];
    policies: { schema: string; table: string; name: string; permissive: boolean; roles: string[]; command: string; using: string | null; check: string | null }[];
}

/** The page Webhooks. */
export interface ISbWebhooksPage {
    mode: string;
    webhooks: { name: string; table: string; events: string[]; url: string; method: string; headers: { [name: string]: string }; timeoutMs: number; event: string }[];
    deliveries: any[];
}

/** The page Secrets. */
export interface ISbSecretsPage {
    patterns: string[];
    items: { name: string; source: string; digest: string }[];
    files: string[];
}

/** The page Import report. */
export interface ISbImportPage {
    found: boolean;
    report?: any;
    command?: string;
}

/** The page Shadow mode. */
export interface ISbShadowPage {
    entries: { at: string; method?: string; path?: string; query?: string; status?: any; difference?: string; role?: string }[];
    total: number;
    endpoint: string;
}

/** The page GraphQL : pg_graphql (on, or in the database to turn on), its schema, the address of `/graphql/v1`. */
export interface ISbGraphqlPage {
    /** The version which is on, `null` when it is off. */
    installed: string | null;
    /** The version the database has, `null` when it has none. */
    available: string | null;
    /** `graphql_public.graphql` is there (pg_graphql's, or the stand-in which says it is off). */
    function: boolean;
    /** `graphql_public` is one of the exposed schemas. */
    exposed: boolean;
    url: string;
    schema: string;
    example: string;
}

/** What a query run from the page answered. */
export interface ISbGraphqlRun {
    status: number;
    body: any;
}

/** A queue of pgmq, with its numbers. */
export interface ISbQueue {
    name: string;
    partitioned: boolean;
    unlogged: boolean;
    createdAt: string;
    /** Messages waiting. */
    length: number | null;
    /** Messages sent since it was made. */
    total: number | null;
    /** Seconds since the oldest message waiting came, `null` for none. */
    oldest: number | null;
    newest: number | null;
    rls: boolean;
}

/** The page Queues. */
export interface ISbQueuesPage {
    installed: string | null;
    available: string | null;
    /** The functions of `pgmq_public` are there. */
    functions: boolean;
    /** `pgmq_public` is one of the exposed schemas. */
    inSchemas: boolean;
    /** Apps reach the queues : the functions are there and their schema is exposed. */
    exposed: boolean;
    schema: string;
    queues: ISbQueue[];
    purged?: number;
}

/** A message of a queue, as pgmq keeps it. */
export interface ISbQueueMessage {
    msg_id: number;
    read_ct: number;
    enqueued_at: string;
    /** When it is seen again by a read. */
    vt: string;
    message: any;
    archived_at?: string;
}

/** The messages of a queue (or of its archive), the newest first. */
export interface ISbQueueMessages {
    total: number;
    messages: ISbQueueMessage[];
    /** The id of the message just sent. */
    sent?: number;
}
