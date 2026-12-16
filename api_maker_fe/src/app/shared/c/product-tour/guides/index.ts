import { ITourGuide } from '../tour-types';
import { INSTANCE_API } from './instance-api';
import { CUSTOM_API } from './custom-api';
import { SSR_WEBSITES } from './ssr-websites';
import { SYSTEM_API } from './system-api';
import { EVENTS } from './events';
import { SCHEDULERS } from './schedulers';
import { WEBSOCKETS } from './websockets';
import { INITIALIZERS } from './initializers';
import { UTILITY_CLASSES } from './utility-classes';
import { API_TESTING } from './api-testing';
import { TEST_CASES } from './test-cases';
import { SECURITY_REPORT } from './security-report';
import { GROUP_PERMISSIONS } from './group-permissions';
import { USER_PERMISSIONS } from './user-permissions';
import { AUTH_PROVIDERS } from './auth-providers';
import { SECRETS } from './secrets';
import { DEV_ACCOUNT } from './dev-account';
import { ER_DIAGRAM } from './er-diagram';
import { DATABASE_MIGRATION } from './database-migration';
import { AUTO_INCREMENTS } from './auto-increments';
import { DATABASE_INSTALLER } from './database-installer';
import { LOG_EXPLORER } from './log-explorer';
import { SERVERS } from './servers';
import { REDIS } from './redis';
import { GIT } from './git';
import { CICD } from './cicd';
import { LOG_PROFILE } from './log-profile';
import { PROCESS_LOGS } from './process-logs';
import { SANDBOX_SETTINGS } from './sandbox-settings';
import { UPGRADE_ENGINE } from './upgrade-engine';
import { GENERATED_INTERFACES } from './generated-interfaces';
import { WELCOME } from './welcome';
import { ADMIN_USERS } from './admin-users';
import { DEPLOYMENT_SETTINGS } from './deployment-settings';
import { SECURITY_SETTINGS } from './security-settings';
import { SUPABASE } from './supabase';

/** The hand-written guides : the main controls of each page. Explain mode says the rest from the page itself. */
export const PANEL_GUIDES: ITourGuide[] = [
    INSTANCE_API,
    CUSTOM_API,
    SSR_WEBSITES,
    SYSTEM_API,
    EVENTS,
    SCHEDULERS,
    WEBSOCKETS,
    INITIALIZERS,
    UTILITY_CLASSES,
    API_TESTING,
    TEST_CASES,
    SECURITY_REPORT,
    GROUP_PERMISSIONS,
    USER_PERMISSIONS,
    AUTH_PROVIDERS,
    SECRETS,
    DEV_ACCOUNT,
    ER_DIAGRAM,
    DATABASE_MIGRATION,
    AUTO_INCREMENTS,
    DATABASE_INSTALLER,
    LOG_EXPLORER,
    SERVERS,
    REDIS,
    GIT,
    CICD,
    LOG_PROFILE,
    PROCESS_LOGS,
    SANDBOX_SETTINGS,
    UPGRADE_ENGINE,
    GENERATED_INTERFACES,
    WELCOME,
    ADMIN_USERS,
    DEPLOYMENT_SETTINGS,
    SECURITY_SETTINGS,
    SUPABASE,
];
