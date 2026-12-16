/** The addresses the steps open. */
export const DB_API = '/api-info/db-cell/layout';
export const CUSTOM_API = '/api-info/custom-api';
export const EVENTS = '/api-info/am-events/layout-tree';
export const SCHEDULERS = '/api-info/schedulers/scheduler-layout';
export const WEBSOCKETS = '/api-info/web-socket-events';
export const SYSTEM_API = '/api-info/system-api/layout';
export const INITIALIZERS = '/api-info/process-initializers/main';
export const UTILITY_CLASSES = '/utility/utility-classes/utility-classes-internal/main';
export const TEST_CASES = '/api-info/test-cases/layout';
export const SSR = '/ssr-websites/list';
export const GROUPS = '/permissions/group/group-layout';
export const API_USERS = '/permissions/api-user/layout';
export const AUTH_PROVIDERS = '/permissions/auth-providers/layout';
export const SECURITY_REPORT = '/permissions/security-report/layout';
export const SECRETS = '/accounts/secret-management';
export const DEVELOPERS = '/accounts/dev-accounts';
export const ER_DIAGRAM = '/diagram/main';
export const MIGRATIONS = '/utility/system-migration/main';
export const AUTO_INCREMENTS = '/utility/auto-increment/main';
export const INTERFACES = '/utility/ts-gen-interfaces/main';
export const LOG_EXPLORER = '/utility/log-table/main';
export const LOG_PROFILE = '/utility/log-profile/main';
export const PROCESS_LOGS = '/utility/native-process-logs';
export const SERVERS = '/dashboard/summary-dashboard';
export const REDIS = '/dashboard/redis-dashboard';
export const GIT = '/utility/git/main';
export const CICD = '/utility/cicd';
export const SANDBOXES = '/utility/sandbox-settings/main';
export const ENGINE = '/utility/deploy-api-maker';
export const WELCOME = '/dashboard/welcome';

/** API Testing, open on the table of the pick. */
const TESTING = '/api-info/api-testing/testing?at_category=INSTANCES&at_instance={{instanceId}}&at_user={{user}}&at_database={{instance}}:{{database}}&at_collection={{instance}}:{{database}}:{{table}}';

/** API Testing on one API of the table of the pick. */
export function testing(api: string): string {
    return `${TESTING}&at_api=${api}`;
}

/** A request of the panel to an API of the table of the pick. */
export const TABLE_CALL = '/api/(schema|gen)/[^/]+/{{instance}}/{{database}}/{{table}}';
