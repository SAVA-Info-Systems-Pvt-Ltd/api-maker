export enum EGitSyncType {
    ADMIN_USER = 'Admin user',
    API_TESTING_STATES = 'API testing states',
    API_USERS = 'API users',
    AUTO_INCREMENTS = 'Auto Increments', // specific to admin and specific to branch
    CUSTOM_APIS = 'Custom APIs',
    AUTH_PROVIDERS = 'Auth Providers',
    SECURITY_REPORT = 'API Security Report', // written by the API Security Report page, only its skipped findings are read back
    DB_MIGRATIONS = 'Database migrations',
    PROCESS_INITIALIZERS = 'Process initializers',
    EVENTS = 'Events',
    GROUPS = 'Groups',
    INSTANCES = 'Instances',
    INSTANCE_API_HOOKS = 'Instance API hooks',
    INSTANCE_HOOKS = 'Instance hooks',
    DATABASE_HOOKS = 'Database hooks',
    COLLECTION_HOOKS = 'Collection hooks',
    INSTANCE_API_SETTINGS = 'Instance API settings',
    LOG_PROFILES = 'Log profiles',
    SCHEDULERS = 'Schedulers',
    SCHEMAS = 'Schemas',
    SYSTEM_API_HOOKS = 'System API hooks',
    SYSTEM_API_SETTINGS = 'System API settings',
    TEST_CASES = 'Test cases',
    UTILITY_CLASSES = 'Utility classes',
    EVENTS_WS = 'WebSocket events',
    SSR_WEBSITES = 'SSR Websites', // src/ssr/<website>/... : the files of the SSR websites

    // common to admin
    AM_TYPES = 'types.ts', // types.ts
    DB_INTERFACES = 'db-interfaces.d.ts', // db-interfaces.d.ts

    // common to all admin users
    EDITOR_CONFIG_FILE = '.editorconfig',
    GIT_IGNORE_FILE = '.gitignore',
    TS_CONFIG = 'tsconfig.json',
    PACKAGE_JSON = 'package.json',
    LOCAL_CLIENT = 'localClient.js',
    LOCAL_CLIENT_CONFIG_SAMPLE = 'local-client-sample.config.js',
    AGENTS_MD = 'AGENTS.md', // the guide for AI agents : every commit writes the block of API Maker, the rest of the file is the account's
    AGENTS_SKILLS = '.agents/skills', // the skills for AI agents of the server (Codex, Gemini CLI, Copilot, Cursor read this folder), written by every commit
    CLAUDE_SKILLS = '.claude/skills', // the same skills, in the folder Claude Code reads
}
