//! Which page of the admin panel a request is for : one table of every route which is no generic route of a
//! model, as the Node.js backend registers them (`server.get(basePath + '/login', …)`).
//!
//! A path can fit several routes (`/api/sites/users/get-user-info` and `/api/sites/users/:id`). The router of
//! fastify (`find-my-way`) then takes the one whose parts are fixed earliest : a fixed part beats a parameter at
//! the first place they differ. The table is matched the same way, so the order of its rows does not matter.

use std::sync::LazyLock;

use bson::Document;

use super::generic::Operation;
use super::models::{self, Model};
use super::{
    code_samples, configuration, dashboards, defaults, engine_hooks, instances, log_explorer, sandbox, server_pages,
    settings, test_tokens, types, users,
};

/// A page of the admin panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// `/api/sites/users/...` : signing in, the user of the panel and its second factors.
    Users(users::Name),
    /// `/api/sites/instances/...` : the databases, tables and indexes of the instances.
    Instances(instances::Name),
    /// `/api/sites/root-user-settings/...` : the settings of the installation; the check of a cron expression.
    Settings(settings::Name),
    /// `/api/sites/root-user-settings/server-configuration...` : the settings of the `am` block of the page Deployment
    /// settings, which every server reads when it starts; the root user's alone.
    Configuration(configuration::Name),
    /// `/api/sites/types/...` : the files a sandbox is made from, open without a token, and the declarations of
    /// an account for the code editors, which need the token of the panel.
    Types(types::Name),
    /// What a new item starts with : its code, the values of a request being tried.
    Defaults(defaults::Name),
    /// `/api/sites/logs/...` : the Log Explorer.
    Logs(log_explorer::Name),
    /// Small pages of the dashboards.
    Dashboards(dashboards::Name),
    /// `/api/sites/api-users/token/...` : the tokens the panel tries APIs with.
    TestTokens(test_tokens::Name),
    /// `/api/sites/sandbox/...` : the settings of the sandboxes : runtimes, environments, images, packages.
    Sandbox(sandbox::Name),
    /// The log of the process of a server.
    Servers(server_pages::Name),
    /// Code made by the libraries of JavaScript : snippets of requests, models of JSON values.
    CodeSamples(code_samples::Name),
    /// `GET /api/sites/deploy/:apiPath/:deploymentURL` : the deployment hook of an account, open to all.
    Deploy,
    /// `POST /api/sites/deploy/:apiPath/:deploymentURL` : the same hook, called by a Git host with a push in its body.
    DeployByPost,
    /// `/api/sites/engine-update/…` and `/api/sites/engine-hooks/:apiPath/…` : the engine webhooks of an account.
    EngineHooks(engine_hooks::Name),
    /// `POST /api/sites/root-user-settings/operate-api-maker-using-api` : accounts made and changed by another
    /// program, with the communication token of the root settings.
    OperateByApi,
}

impl Page {
    /// Whether the page is answered without the token of the panel (`JWTVerifyOnRequest.skipInJwt`, and the routes
    /// under `/api/sites/types`, `/mock` and `/deploy`). The Node.js backend opens every route under
    /// `/api/sites/types` : here the ones which give what an account keeps (the interfaces of its tables, its
    /// utility classes, its packages) are asked with the token of the panel, as the panel asks them.
    #[must_use]
    pub fn is_public(self) -> bool {
        match self {
            Self::Users(name) => name.is_public(),
            // `/api/sites/types/get-api-logs` is served with the pages of the instances.
            Self::Instances(name) => matches!(name, instances::Name::ApiLogs),
            Self::Settings(_)
            | Self::Configuration(_)
            | Self::Defaults(_)
            | Self::Logs(_)
            | Self::Dashboards(_)
            | Self::TestTokens(_)
            | Self::Sandbox(_)
            | Self::Servers(_) => false,
            Self::Types(name) => name.is_public(),
            Self::CodeSamples(name) => name.is_public(),
            Self::EngineHooks(name) => name.is_public(),
            Self::Deploy | Self::DeployByPost | Self::OperateByApi => true,
        }
    }

    /// How the errors of the page are answered : `None` as the pages of the panel answer them (without a stack),
    /// else as every API answers them, `Some(true)` when the page catches what it throws, `Some(false)` when what
    /// it throws reaches the error handler of the server.
    #[must_use]
    pub fn catches(self) -> Option<bool> {
        match self {
            Self::Users(_) => None,
            Self::Instances(name) => Some(name.catches()),
            Self::Settings(name) => Some(name.catches()),
            Self::Configuration(_) => Some(true),
            Self::Types(name) => Some(name.catches()),
            Self::Defaults(name) => Some(name.catches()),
            Self::Logs(name) => Some(name.catches()),
            Self::Dashboards(name) => Some(name.catches()),
            Self::TestTokens(name) => Some(name.catches()),
            Self::Sandbox(name) => Some(name.catches()),
            Self::Servers(name) => Some(name.catches()),
            Self::CodeSamples(name) => Some(name.catches()),
            Self::EngineHooks(_) => Some(true),
            Self::Deploy | Self::DeployByPost | Self::OperateByApi => Some(false),
        }
    }

    /// The name the requests of the page are counted under : its method and its route.
    #[must_use]
    pub fn id(self) -> &'static str {
        ROUTES.iter().find(|(_, page)| *page == self).map_or("page of the admin panel", |(route, _)| route)
    }
}

/// Every page : its method and its route, the parameters written `:name`.
const ROUTES: &[(&str, Page)] = &[
    ("GET /api/sites/users/settings/get-settings", Page::Users(users::Name::Settings)),
    ("GET /api/sites/users/get-user-info", Page::Users(users::Name::UserInfo)),
    ("POST /api/sites/users/login", Page::Users(users::Name::Login)),
    ("POST /api/sites/users/refresh-token", Page::Users(users::Name::RefreshToken)),
    ("POST /api/sites/users/captcha", Page::Users(users::Name::Captcha)),
    ("POST /api/sites/users/mfa/verify", Page::Users(users::Name::MfaVerify)),
    ("GET /api/sites/users/mfa/status", Page::Users(users::Name::MfaStatus)),
    ("POST /api/sites/users/mfa/setup-totp", Page::Users(users::Name::MfaSetupTotp)),
    ("POST /api/sites/users/mfa/confirm-totp", Page::Users(users::Name::MfaConfirmTotp)),
    ("POST /api/sites/users/mfa/disable-totp", Page::Users(users::Name::MfaDisableTotp)),
    ("POST /api/sites/users/mfa/regenerate-recovery-codes", Page::Users(users::Name::MfaRegenerateRecoveryCodes)),
    ("POST /api/sites/users/logout", Page::Users(users::Name::Logout)),
    ("POST /api/sites/users/sessions", Page::Users(users::Name::Sessions)),
    ("POST /api/sites/users/sessions/end", Page::Users(users::Name::EndSession)),
    ("POST /api/sites/users/sessions/end-others", Page::Users(users::Name::EndOtherSessions)),
    ("POST /api/sites/users/sessions/end-person", Page::Users(users::Name::EndPersonSessions)),
    ("POST /api/sites/instances/:apiPath/get-databases", Page::Instances(instances::Name::GetDatabases)),
    ("POST /api/sites/instances/:apiPath/get-collections", Page::Instances(instances::Name::GetCollections)),
    ("POST /api/sites/instances/:apiPath/get-indexes", Page::Instances(instances::Name::GetIndexes)),
    ("POST /api/sites/instances/:apiPath/create-indexes", Page::Instances(instances::Name::CreateIndexes)),
    ("POST /api/sites/instances/:apiPath/drop-indexes", Page::Instances(instances::Name::DropIndexes)),
    ("POST /api/sites/instances/:apiPath/get-index-fields", Page::Instances(instances::Name::GetIndexFields)),
    ("POST /api/sites/instances/:apiPath/get-table-count", Page::Instances(instances::Name::GetTableCount)),
    ("GET /api/sites/instances/cache/reset", Page::Instances(instances::Name::ResetCache)),
    ("GET /api/sites/instances/settings/backend-settings", Page::Instances(instances::Name::BackendSettings)),
    ("GET /api/sites/instances/settings/engine-version", Page::Instances(instances::Name::EngineVersion)),
    ("GET /api/sites/instances/get-external-setup-status", Page::Instances(instances::Name::ExternalSetupStatus)),
    ("POST /api/sites/instances/test-instance", Page::Instances(instances::Name::TestInstance)),
    ("POST /api/sites/instances/generate-payload-for-api", Page::Instances(instances::Name::GeneratePayload)),
    ("GET /api/sites/instances/summary-dashboard", Page::Instances(instances::Name::SummaryDashboard)),
    ("POST /api/sites/instances/:apiPath/deploy-api-maker", Page::Instances(instances::Name::DeployApiMaker)),
    ("POST /api/sites/postman/language-list", Page::CodeSamples(code_samples::Name::SnippetLanguages)),
    ("POST /api/sites/postman/get-snippet", Page::CodeSamples(code_samples::Name::Snippet)),
    ("POST /api/sites/mock/get-model-from-json", Page::CodeSamples(code_samples::Name::ModelFromJson)),
    ("GET /api/sites/deploy/:apiPath/:deploymentURL", Page::Deploy),
    // A Git host calls a hook with a push in its body.
    ("POST /api/sites/deploy/:apiPath/:deploymentURL", Page::DeployByPost),
    ("POST /api/sites/engine-update/:apiPath/:hookUrl", Page::EngineHooks(engine_hooks::Name::Start)),
    ("GET /api/sites/engine-update/:apiPath/:hookUrl", Page::EngineHooks(engine_hooks::Name::StartByGet)),
    ("POST /api/sites/engine-update/:apiPath/:hookUrl/status", Page::EngineHooks(engine_hooks::Name::Status)),
    ("GET /api/sites/engine-update/:apiPath/:hookUrl/status", Page::EngineHooks(engine_hooks::Name::StatusByGet)),
    ("POST /api/sites/engine-hooks/:apiPath/recent-calls", Page::EngineHooks(engine_hooks::Name::RecentCalls)),
    ("POST /api/sites/engine-hooks/:apiPath/clear-recent-calls", Page::EngineHooks(engine_hooks::Name::ClearCalls)),
    ("POST /api/sites/root-user-settings/operate-api-maker-using-api", Page::OperateByApi),
    (
        "POST /api/sites/instances/:apiPath/restart-all-backend-processes",
        Page::Instances(instances::Name::RestartAllProcesses),
    ),
    ("POST /api/sites/instances/:apiPath/restart-all-sandbox", Page::Instances(instances::Name::RestartSandboxes)),
    (
        "POST /api/sites/instances/:apiPath/get-generated-interface-code",
        Page::Instances(instances::Name::GeneratedInterfaceCode),
    ),
    (
        "POST /api/sites/instances/execute-data-migration-script",
        Page::Instances(instances::Name::ExecuteMigrationScripts),
    ),
    (
        "POST /api/sites/instances/settings/get-installed-packages-and-schemas",
        Page::Instances(instances::Name::InstalledPackages),
    ),
    (
        "POST /api/sites/web-socket-events/:apiPath/get-ws-event-kendo-grid",
        Page::Instances(instances::Name::WsEventGrid),
    ),
    ("POST /api/sites/functions/:apiPath/get-ws-event-kendo-tree", Page::Instances(instances::Name::WsEventTree)),
    (
        "POST /api/sites/web-socket-events/:apiPath/web-socket-user-can-connect-api-list",
        Page::Instances(instances::Name::WsCanConnectList),
    ),
    ("GET /api/sites/instances/get-redis-keys-tree", Page::Instances(instances::Name::RedisKeysTree)),
    ("POST /api/sites/instances/save-redis-keys", Page::Instances(instances::Name::SaveRedisKeys)),
    ("PUT /api/sites/instances/update-redis-keys", Page::Instances(instances::Name::UpdateRedisKeys)),
    ("POST /api/sites/instances/get-redis-value", Page::Instances(instances::Name::RedisValue)),
    ("POST /api/sites/instances/redis-keys-delete", Page::Instances(instances::Name::DeleteRedisKeys)),
    ("POST /api/sites/instances/:apiPath/get-all-auto-increment", Page::Instances(instances::Name::AutoIncrements)),
    (
        "PUT /api/sites/instances/:apiPath/update-auto-increment-key",
        Page::Instances(instances::Name::UpdateAutoIncrement),
    ),
    (
        "POST /api/sites/instances/:apiPath/delete-auto-increment-key",
        Page::Instances(instances::Name::DeleteAutoIncrement),
    ),
    ("GET /api/sites/instances/:apiPath/get-console-logs", Page::Instances(instances::Name::ConsoleLogs)),
    ("DELETE /api/sites/instances/:apiPath/clear-console-logs", Page::Instances(instances::Name::ClearConsoleLogs)),
    (
        "POST /api/sites/instances/:apiPath/get-all-connected-servers",
        Page::Instances(instances::Name::ConnectedServers),
    ),
    (
        "GET /api/sites/instances/:apiPath/get-connection-string-secret",
        Page::Instances(instances::Name::ConnectionStringSecrets),
    ),
    ("POST /api/sites/instances/:apiPath/get-diagram-image", Page::Instances(instances::Name::DiagramSchemas)),
    (
        "POST /api/sites/instance-api-settings/:apiPath/get-instance-api-settings",
        Page::Instances(instances::Name::InstanceApiSettings),
    ),
    ("POST /api/sites/types/get-api-logs", Page::Instances(instances::Name::ApiLogs)),
    ("POST /api/sites/instances/:apiPath/:instanceName/databases", Page::Instances(instances::Name::CreateDatabase)),
    ("POST /api/sites/instances/:apiPath/remove-database", Page::Instances(instances::Name::DropDatabase)),
    ("POST /api/sites/instances/:apiPath/get-database-compact-stats", Page::Instances(instances::Name::CompactStats)),
    ("POST /api/sites/instances/:apiPath/compact-database", Page::Instances(instances::Name::CompactDatabase)),
    (
        "POST /api/sites/instances/:apiPath/get-instance-compact-stats",
        Page::Instances(instances::Name::InstanceCompactStats),
    ),
    ("POST /api/sites/instances/:apiPath/compact-instance", Page::Instances(instances::Name::CompactInstance)),
    (
        "POST /api/sites/instances/:apiPath/:instanceName/:database/collections",
        Page::Instances(instances::Name::CreateCollection),
    ),
    (
        "PUT /api/sites/instances/:apiPath/:instanceName/:database/collections",
        Page::Instances(instances::Name::RenameCollection),
    ),
    (
        "DELETE /api/sites/instances/:apiPath/:instanceName/:database/collections/:collection",
        Page::Instances(instances::Name::DropCollection),
    ),
    (
        "GET /api/sites/instances/:apiPath/:instanceName/:database/:collection/get-schema",
        Page::Instances(instances::Name::TableSchema),
    ),
    (
        "GET /api/sites/instances/:apiPath/table-designer/:instanceName/meta",
        Page::Instances(instances::Name::DesignerMeta),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/generate",
        Page::Instances(instances::Name::DesignerGenerate),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/database-script",
        Page::Instances(instances::Name::DesignerDatabaseScript),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/split",
        Page::Instances(instances::Name::DesignerSplit),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/run-script",
        Page::Instances(instances::Name::DesignerRunScript),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/describe",
        Page::Instances(instances::Name::DesignerDescribe),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/alter",
        Page::Instances(instances::Name::DesignerAlter),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/drop-table",
        Page::Instances(instances::Name::DesignerDropTable),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/describe-database",
        Page::Instances(instances::Name::DesignerDescribeDatabase),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/alter-database",
        Page::Instances(instances::Name::DesignerAlterDatabase),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/drop-database",
        Page::Instances(instances::Name::DesignerDropDatabase),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/sync-status",
        Page::Instances(instances::Name::DesignerSyncStatus),
    ),
    (
        "POST /api/sites/instances/:apiPath/table-designer/:instanceName/sync-schema",
        Page::Instances(instances::Name::DesignerSyncSchema),
    ),
    (
        "POST /api/sites/instances/:apiPath/migration-recorder/scripts",
        Page::Instances(instances::Name::Recorder(crate::recorder::pages::Name::Scripts)),
    ),
    (
        "POST /api/sites/instances/:apiPath/migration-recorder/changes",
        Page::Instances(instances::Name::Recorder(crate::recorder::pages::Name::Changes)),
    ),
    (
        "POST /api/sites/instances/:apiPath/migration-recorder/create",
        Page::Instances(instances::Name::Recorder(crate::recorder::pages::Name::Create)),
    ),
    (
        "POST /api/sites/instances/:apiPath/migration-recorder/remove-change",
        Page::Instances(instances::Name::Recorder(crate::recorder::pages::Name::RemoveChange)),
    ),
    (
        "POST /api/sites/instances/:apiPath/migration-recorder/mark",
        Page::Instances(instances::Name::Recorder(crate::recorder::pages::Name::Mark)),
    ),
    (
        "POST /api/sites/instances/:apiPath/migration-recorder/record",
        Page::Instances(instances::Name::Recorder(crate::recorder::pages::Name::Record)),
    ),
    ("POST /api/sites/instances/:apiPath/schemas", Page::Instances(instances::Name::Schemas)),
    ("POST /api/sites/instances/:apiPath/instance-api-list", Page::Instances(instances::Name::InstanceApiList)),
    ("POST /api/sites/instances/:apiPath/system-api-list", Page::Instances(instances::Name::SystemApiList)),
    ("POST /api/sites/functions/:apiPath/custom-api-list-arr", Page::Instances(instances::Name::CustomApiListArr)),
    (
        "POST /api/sites/token-generators/:apiPath/token-generators-api-list-arr",
        Page::Instances(instances::Name::TokenGeneratorListArr),
    ),
    ("POST /api/sites/am-events/:apiPath/:amEvent/events-api-list-arr", Page::Instances(instances::Name::EventListArr)),
    ("POST /api/sites/schedulers/:apiPath/schedulers-list-arr", Page::Instances(instances::Name::SchedulerListArr)),
    (
        "POST /api/sites/databases-migration/:apiPath/db-migration-scripts-list-arr",
        Page::Instances(instances::Name::MigrationListArr),
    ),
    (
        "POST /api/sites/process-initializers/:apiPath/process-initializers-list-arr",
        Page::Instances(instances::Name::InitializerListArr),
    ),
    (
        "POST /api/sites/instance-hooks/:apiPath/instance-hooks-list-arr",
        Page::Instances(instances::Name::InstanceHookListArr),
    ),
    (
        "POST /api/sites/database-hooks/:apiPath/database-hooks-list-arr",
        Page::Instances(instances::Name::DatabaseHookListArr),
    ),
    (
        "POST /api/sites/collection-hooks/:apiPath/collection-hooks-list-arr",
        Page::Instances(instances::Name::CollectionHookListArr),
    ),
    ("GET /api/sites/schedulers/cron/is-expression-valid", Page::Settings(settings::Name::CronIsValid)),
    ("GET /api/sites/root-user-settings/get-root-user-settings", Page::Settings(settings::Name::Get)),
    ("PUT /api/sites/root-user-settings/set-root-user-settings", Page::Settings(settings::Name::Set)),
    ("POST /api/sites/root-user-settings/verify-root-user-settings", Page::Settings(settings::Name::Verify)),
    ("GET /api/sites/root-user-settings/server-configuration", Page::Configuration(configuration::Name::Read)),
    ("PUT /api/sites/root-user-settings/server-configuration", Page::Configuration(configuration::Name::Save)),
    ("POST /api/sites/root-user-settings/server-configuration/check", Page::Configuration(configuration::Name::Check)),
    (
        "POST /api/sites/root-user-settings/server-configuration/export",
        Page::Configuration(configuration::Name::Export),
    ),
    (
        "POST /api/sites/root-user-settings/server-configuration/import",
        Page::Configuration(configuration::Name::Import),
    ),
    (
        "POST /api/sites/root-user-settings/server-configuration/restart",
        Page::Configuration(configuration::Name::Restart),
    ),
    ("POST /api/sites/schedulers/run-info", Page::Settings(settings::Name::SchedulerRunInfo)),
    ("GET /api/sites/schedulers/running-on", Page::Settings(settings::Name::SchedulersRunningOn)),
    ("POST /api/sites/types/get-default-dockerfile", Page::Types(types::Name::DefaultDockerfile)),
    ("POST /api/sites/types/get-default-dockerfile-base", Page::Types(types::Name::DefaultDockerfileBase)),
    (
        "POST /api/sites/types/get-default-dockerfile-extended-base",
        Page::Types(types::Name::DefaultDockerfileExtendedBase),
    ),
    ("POST /api/sites/types/get-default-pnpm-workspace-yaml", Page::Types(types::Name::DefaultPnpmWorkspaceYaml)),
    ("POST /api/sites/types/:adminUserId/db-interfaces", Page::Types(types::Name::DbInterfaces)),
    ("POST /api/sites/types/:adminUserId/language-types", Page::Types(types::Name::LanguageTypes)),
    ("POST /api/sites/types/:adminUserId/utility-class-types", Page::Types(types::Name::UtilityClassTypes)),
    ("POST /api/sites/types/:adminUserId/get-common-types-from-be", Page::Types(types::Name::CommonTypes)),
    ("POST /api/sites/types/:adminUserId/settings-types", Page::Types(types::Name::SettingsTypes)),
    ("GET /api/sites/instances/get-default-content", Page::Defaults(defaults::Name::DefaultContent)),
    ("GET /api/sites/instances/get-default-api-values-for-ui", Page::Defaults(defaults::Name::ApiValuesForUi)),
    ("POST /api/sites/functions/:apiPath/get-custom-apis-tree", Page::Instances(instances::Name::CustomApisTree)),
    (
        "POST /api/sites/functions/:apiPath/get-utility-class-kendo-tree",
        Page::Instances(instances::Name::UtilityClassTree),
    ),
    ("POST /api/sites/functions/:apiPath/get-event-kendo-tree", Page::Instances(instances::Name::EventTree)),
    ("POST /api/sites/instances/:apiPath/get-all-schemas-tree", Page::Instances(instances::Name::SchemasTree)),
    ("POST /api/sites/logs/explorer/query", Page::Logs(log_explorer::Name::Query)),
    ("GET /api/sites/logs/explorer/detail/:id", Page::Logs(log_explorer::Name::Detail)),
    ("POST /api/sites/logs/explorer/export", Page::Logs(log_explorer::Name::Export)),
    ("POST /api/sites/logs/user-logs/clear", Page::Logs(log_explorer::Name::ClearUserLogs)),
    (
        "GET /api/sites/admin-dashboards/get-admin-dashboard/:adminId",
        Page::Dashboards(dashboards::Name::AdminDashboard),
    ),
    ("GET /api/sites/npm/search", Page::Dashboards(dashboards::Name::NpmSearch)),
    ("GET /api/sites/npm/package/versions", Page::Dashboards(dashboards::Name::NpmVersions)),
    (
        "POST /api/sites/deployment-hooks/:apiPath/get-list-of-recent-hits-from-ips",
        Page::Dashboards(dashboards::Name::DeploymentHits),
    ),
    (
        "POST /api/sites/deployment-hooks/:apiPath/clear-list-of-recent-hits-from-ips",
        Page::Dashboards(dashboards::Name::ClearDeploymentHits),
    ),
    ("POST /api/sites/api-users/token/is-server-ready-t", Page::TestTokens(test_tokens::Name::PrivateTokens)),
    ("POST /api/sites/api-users/token/user-authorization-user-list", Page::TestTokens(test_tokens::Name::TestUsers)),
    ("POST /api/sites/functions/:apiPath/is-server-ready", Page::TestTokens(test_tokens::Name::CodeHash)),
    ("POST /api/sites/instances/:apiPath/get-all-native-process-logs", Page::Servers(server_pages::Name::Logs)),
    ("GET /api/sites/instances/:apiPath/download-native-process-logs", Page::Servers(server_pages::Name::DownloadLogs)),
    ("POST /api/sites/instances/:apiPath/clear-server-logs", Page::Servers(server_pages::Name::ClearLogs)),
    ("GET /api/sites/sandbox/catalog", Page::Sandbox(sandbox::Name::Catalog)),
    ("GET /api/sites/sandbox/overview", Page::Sandbox(sandbox::Name::Overview)),
    ("GET /api/sites/sandbox/runtime-versions", Page::Sandbox(sandbox::Name::RuntimeVersions)),
    ("POST /api/sites/sandbox/dockerfile-preview", Page::Sandbox(sandbox::Name::DockerfilePreview)),
    ("POST /api/sites/sandbox/rebuild", Page::Sandbox(sandbox::Name::Rebuild)),
    ("GET /api/sites/sandbox/packages/search", Page::Sandbox(sandbox::Name::PackageSearch)),
    ("GET /api/sites/sandbox/packages/versions", Page::Sandbox(sandbox::Name::PackageVersions)),
    ("GET /api/sites/sandbox/native-languages", Page::Sandbox(sandbox::Name::NativeLanguages)),
    ("GET /api/sites/sandbox/native-languages/releases", Page::Sandbox(sandbox::Name::NativeReleases)),
    ("POST /api/sites/sandbox/native-languages/retry", Page::Sandbox(sandbox::Name::NativeRetry)),
];

/// Every page of the table, with its method and its route (`POST /api/sites/instances/:apiPath/get-databases`) :
/// for what lists them or checks them all.
#[must_use]
pub fn pages() -> &'static [(&'static str, Page)] {
    ROUTES
}

/// What a request is for : a page, or a route of a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// A page of the table above.
    Page(Page),
    /// One of the twelve routes of a model.
    Model(Model, Operation),
    /// A route of the admin panel the table does not serve (the pages which find their own routes : git, the test
    /// cases, the security report). It is known here, so that a route of a model never takes the requests of one of
    /// them.
    Other,
}

/// The twelve routes of every model (`initBasicRoutesForModel`) : method, pattern and operation.
const MODEL_ROUTES: [(&str, &str, Operation); 12] = [
    ("GET", "", Operation::All),
    ("GET", "/:id", Operation::ById),
    ("POST", "", Operation::Create),
    ("PUT", "/:id/replace", Operation::Replace),
    ("PUT", "/:id", Operation::Change),
    ("POST", "/query", Operation::Query),
    ("POST", "/aggregate", Operation::Aggregate),
    ("POST", "/count", Operation::Count),
    ("GET", "/distinct/:field/:order", Operation::Distinct),
    ("POST", "/distinct/:field/:order", Operation::DistinctOf),
    ("DELETE", "/:id", Operation::Remove),
    ("POST", "/query/delete", Operation::RemoveMany),
];

/// Every route : the pages, then the routes of the models, then the other routes of the admin panel
/// (`assets/routes.json`, the list of every route of API Maker : a new route which is no row of the table above
/// is added there).
static ALL_ROUTES: LazyLock<Vec<(String, Target)>> = LazyLock::new(|| {
    let mut all: Vec<(String, Target)> =
        ROUTES.iter().map(|(route, page)| ((*route).to_owned(), Target::Page(*page))).collect();
    for spec in models::ALL {
        for (method, rest, operation) in MODEL_ROUTES {
            all.push((format!("{method} /api/sites/{}{rest}", spec.path), Target::Model(spec.model, operation)));
        }
    }
    // The routes are compared without the names of their parameters : `:apiPath` and `:id` are one place.
    let shape = |route: &str| -> String {
        route.split('/').map(|part| if part.starts_with(':') { ":" } else { part }).collect::<Vec<_>>().join("/")
    };
    let known: std::collections::HashSet<String> = all.iter().map(|(route, _)| shape(route)).collect();
    for route in listed_routes() {
        if route.starts_with("OPTIONS ") || !route.contains(" /api/sites/") || known.contains(&shape(&route)) {
            continue;
        }
        all.push((route, Target::Other));
    }
    all
});

/// The routes of API Maker as `METHOD /path` (`assets/routes.json`).
fn listed_routes() -> Vec<String> {
    let listed: serde_json::Value =
        serde_json::from_str(&am_packed::packed!("assets/routes.json").text()).unwrap_or_default();
    listed
        .as_array()
        .map(|routes| {
            routes
                .iter()
                .filter_map(|route| Some(format!("{} {}", route.get("method")?.as_str()?, route.get("url")?.as_str()?)))
                .collect()
        })
        .unwrap_or_default()
}

/// The page or the route of a model a request is for, with the parameters of its path. `HEAD` is served by the
/// route of `GET`, as fastify does.
#[must_use]
pub fn find(method: &str, path: &str) -> Option<(Target, Document)> {
    let method = if method == "HEAD" { "GET" } else { method };
    let parts: Vec<&str> = split(path).collect();
    let mut best: Option<(Fit, Target, Params<'_, '_>)> = None;
    for (route, target) in ALL_ROUTES.iter() {
        let Some((route_method, pattern)) = route.split_once(' ') else { continue };
        if route_method != method {
            continue;
        }
        let Some((rank, params)) = matched(pattern, &parts) else { continue };
        if best.as_ref().is_none_or(|(best_rank, _, _)| rank < *best_rank) {
            best = Some((rank, *target, params));
        }
    }
    let (_, target, params) = best?;
    let mut found = Document::new();
    for (name, value) in params {
        found.insert(name, decoded(value));
    }
    Some((target, found))
}

/// The name the requests of a route of a model are counted under : its method and the path of the model.
#[must_use]
pub fn model_route_id(model: Model, operation: Operation) -> &'static str {
    static IDS: LazyLock<Vec<(Model, Operation, String)>> = LazyLock::new(|| {
        let mut ids = Vec::new();
        for spec in models::ALL {
            for (method, _, operation) in MODEL_ROUTES {
                ids.push((spec.model, operation, format!("{method} /api/sites/{}", spec.path)));
            }
        }
        ids
    });
    IDS.iter()
        .find(|(of, operation_of, _)| *of == model && *operation_of == operation)
        .map_or("route of a model", |(_, _, id)| id.as_str())
}

/// The parts of a path. A slash at the end changes nothing (`ignoreTrailingSlash`).
fn split(path: &str) -> impl Iterator<Item = &str> {
    let path = path.split_once('?').map_or(path, |(path, _)| path);
    let path = path.strip_prefix('/').unwrap_or(path);
    path.strip_suffix('/').unwrap_or(path).split('/')
}

/// How well a path fits a route : a fixed part is `0`, a parameter `1`; smaller wins.
type Fit = Vec<u8>;
/// The parameters of a route with their values.
type Params<'a, 'b> = Vec<(&'a str, &'b str)>;

/// Whether the parts of a path fit a route : how well (a fixed part is `0`, a parameter `1`, smaller wins), and
/// the values of the parameters.
fn matched<'a, 'b>(pattern: &'a str, parts: &[&'b str]) -> Option<(Fit, Params<'a, 'b>)> {
    let fixed: Vec<&'a str> = split(pattern).collect();
    if fixed.len() != parts.len() {
        return None;
    }
    let mut rank = Vec::with_capacity(parts.len());
    let mut params = Vec::new();
    for (wanted, part) in fixed.iter().zip(parts) {
        if let Some(name) = wanted.strip_prefix(':') {
            // A parameter is never empty.
            if part.is_empty() {
                return None;
            }
            rank.push(1);
            params.push((name, *part));
        } else if wanted == part {
            rank.push(0);
        } else {
            return None;
        }
    }
    Some((rank, params))
}

/// A parameter as fastify hands it over : its `%xx` escapes decoded, when they make text.
fn decoded(value: &str) -> String {
    if !value.contains('%') {
        return value.to_owned();
    }
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%'
            && let Some(byte) = value.get(index + 1..index + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok())
        {
            out.push(byte);
            index += 3;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| value.to_owned())
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    #[test]
    fn a_page_is_found_by_its_method_and_path() {
        let page = |name| Target::Page(Page::Users(name));
        assert_eq!(find("POST", "/api/sites/users/captcha"), Some((page(users::Name::Captcha), doc! {})));
        assert_eq!(find("POST", "/api/sites/users/captcha/"), Some((page(users::Name::Captcha), doc! {})));
        assert_eq!(
            find("GET", "/api/sites/users/captcha"),
            Some((Target::Model(Model::Users, Operation::ById), doc! { "id": "captcha" }))
        );
        assert_eq!(
            find("HEAD", "/api/sites/users/mfa/status").map(|(target, _)| target),
            Some(page(users::Name::MfaStatus))
        );
        assert_eq!(find("POST", "/api/sites/users/captcha/more"), None);
        assert_eq!(
            find("GET", "/api/sites/users/get-user-info").map(|(target, _)| target),
            Some(page(users::Name::UserInfo)),
            "a fixed part wins"
        );
    }

    #[test]
    fn the_pages_of_the_sessions_are_found_before_the_routes_of_the_people() {
        let page = |name| Some((Target::Page(Page::Users(name)), doc! {}));
        assert_eq!(find("POST", "/api/sites/users/logout"), page(users::Name::Logout));
        assert_eq!(find("POST", "/api/sites/users/sessions"), page(users::Name::Sessions));
        assert_eq!(find("POST", "/api/sites/users/sessions/end"), page(users::Name::EndSession));
        assert_eq!(find("POST", "/api/sites/users/sessions/end-others"), page(users::Name::EndOtherSessions));
        assert_eq!(find("POST", "/api/sites/users/sessions/end-person"), page(users::Name::EndPersonSessions));
        // Only the sign out is answered without a token : the access token of a sign out may have run out.
        assert!(Page::Users(users::Name::Logout).is_public());
        for name in [
            users::Name::Sessions,
            users::Name::EndSession,
            users::Name::EndOtherSessions,
            users::Name::EndPersonSessions,
        ] {
            assert!(!Page::Users(name).is_public(), "{name:?}");
        }
        // The person of the id « sessions » is still read by its route.
        assert_eq!(
            find("GET", "/api/sites/users/sessions"),
            Some((Target::Model(Model::Users, Operation::ById), doc! { "id": "sessions" }))
        );
    }

    #[test]
    fn the_routes_of_a_model_are_found() {
        let of = |method: &str, path: &str| find(method, path);
        let base = "/api/sites/instance-api-hooks";
        let model = |operation| Target::Model(Model::InstanceApiHooks, operation);
        assert_eq!(of("POST", base), Some((model(Operation::Create), doc! {})));
        assert_eq!(of("GET", base), Some((model(Operation::All), doc! {})));
        assert_eq!(of("PUT", &format!("{base}/abc")), Some((model(Operation::Change), doc! { "id": "abc" })));
        assert_eq!(of("PUT", &format!("{base}/abc/replace")), Some((model(Operation::Replace), doc! { "id": "abc" })));
        assert_eq!(of("DELETE", &format!("{base}/abc")), Some((model(Operation::Remove), doc! { "id": "abc" })));
        assert_eq!(of("POST", &format!("{base}/query")), Some((model(Operation::Query), doc! {})));
        assert_eq!(of("POST", &format!("{base}/query/delete")), Some((model(Operation::RemoveMany), doc! {})));
        assert_eq!(of("POST", &format!("{base}/count")), Some((model(Operation::Count), doc! {})));
        assert_eq!(
            of("GET", &format!("{base}/distinct/apiId/asc")),
            Some((model(Operation::Distinct), doc! { "field": "apiId", "order": "asc" }))
        );
        assert_eq!(of("PUT", &format!("{base}/query")), Some((model(Operation::Change), doc! { "id": "query" })));
        assert_eq!(of("POST", &format!("{base}/a/b/c/d")), None);
        assert_eq!(of("DELETE", base), None);
        assert_eq!(model_route_id(Model::InstanceApiHooks, Operation::Replace), "PUT /api/sites/instance-api-hooks");
    }

    #[test]
    fn fixed_parts_win_over_parameters_and_parameters_are_decoded() {
        let fixed =
            matched("/api/sites/x/get-user-info", &["api", "sites", "x", "get-user-info"]).map(|(rank, _)| rank);
        let param = matched("/api/sites/x/:id", &["api", "sites", "x", "get-user-info"]).map(|(rank, _)| rank);
        assert!(fixed < param);
        assert_eq!(matched("/a/:id", &["a", ""]), None, "a parameter is never empty");
        assert_eq!(decoded("a%20b%2Fc"), "a b/c");
        assert_eq!(decoded("100%"), "100%");
    }

    #[test]
    fn every_listed_route_of_the_admin_panel_is_served() {
        let mut left = Vec::new();
        for route in listed_routes() {
            let Some((method, path)) = route.split_once(' ') else { continue };
            if method == "OPTIONS" || !path.starts_with("/api/sites/") {
                continue;
            }
            // A path with its parameters filled in, as a request has it.
            let sample: String = path
                .split('/')
                .map(|part| if part.starts_with(':') { "x1" } else { part })
                .collect::<Vec<_>>()
                .join("/");
            if crate::sites::route(method, &sample).is_none() && crate::sites::panel_route(method, &sample).is_none() {
                left.push(route);
            }
        }
        assert_eq!(left, Vec::<String>::new(), "routes of `assets/routes.json` which nothing serves");
    }

    #[test]
    fn what_an_account_keeps_is_not_open_to_all() {
        // The pages open without a token name no account in their path, but the ones whose address is itself a
        // secret : the deployment hook and the hook which updates the engine.
        let open: Vec<&str> = pages().iter().filter(|(_, page)| page.is_public()).map(|(route, _)| *route).collect();
        let naming: Vec<&str> = open
            .iter()
            .copied()
            .filter(|route| [":apiPath", ":adminUserId", ":adminId"].iter().any(|part| route.contains(part)))
            .collect();
        assert_eq!(
            naming,
            [
                "GET /api/sites/deploy/:apiPath/:deploymentURL",
                "POST /api/sites/deploy/:apiPath/:deploymentURL",
                "POST /api/sites/engine-update/:apiPath/:hookUrl",
                "GET /api/sites/engine-update/:apiPath/:hookUrl",
                "POST /api/sites/engine-update/:apiPath/:hookUrl/status",
                "GET /api/sites/engine-update/:apiPath/:hookUrl/status",
            ]
        );
        // The declarations of an account for the code editors need the token of the panel; the files a sandbox is
        // made from do not.
        for (route, page) in pages() {
            if route.contains("/api/sites/types/") {
                assert_eq!(page.is_public(), !route.contains(":adminUserId"), "{route}");
            }
        }
        assert!(Page::Types(types::Name::DefaultDockerfile).is_public());
        assert!(!Page::Types(types::Name::DbInterfaces).is_public());
        assert!(!Page::Types(types::Name::UtilityClassTypes).is_public());
        assert!(!Page::Types(types::Name::CommonTypes).is_public());
        assert!(!Page::Types(types::Name::LanguageTypes).is_public());
        assert!(!Page::Types(types::Name::SettingsTypes).is_public());
        // Most pages of the instances name their account in their path.
        let named = pages().iter().filter(|(route, _)| route.contains(":apiPath")).count();
        assert!(named >= 60, "{named} pages name an account by its path");
    }

    #[test]
    fn every_route_is_named_once() {
        for (index, (route, page)) in ROUTES.iter().enumerate() {
            assert!(
                route.starts_with("GET /")
                    || route.starts_with("POST /")
                    || route.starts_with("PUT /")
                    || route.starts_with("PATCH /")
                    || route.starts_with("DELETE /"),
                "{route}"
            );
            assert!(ROUTES[index + 1..].iter().all(|(other, _)| other != route), "{route} twice");
            assert_eq!(page.id(), *route);
        }
    }
}
