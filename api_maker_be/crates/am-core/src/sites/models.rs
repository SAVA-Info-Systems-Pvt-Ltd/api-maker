//! The models of the admin panel which have the generic routes (`MongooseModelUtils.initBasicRoutesForModel`) :
//! the name of each in the URL, its collection, the check its documents go through, and where it is kept.

/// A model with routes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "the names say what they are")]
pub enum Model {
    Users,
    Instances,
    Schemas,
    Groups,
    ApiUsers,
    Secrets,
    CustomApis,
    TokenGenerators,
    AmEvents,
    WebSocketEvents,
    InstanceApiSettings,
    InstanceApiHooks,
    InstanceHooks,
    DatabaseHooks,
    CollectionHooks,
    SystemApiSettings,
    SystemApiHooks,
    Schedulers,
    Logs,
    UtilityClasses,
    LogProfiles,
    DatabasesMigrations,
    ProcessInitializers,
    AmSystemLogs,
    DeploymentHooks,
    EngineHooks,
    LocalClientSyncTokens,
    AdminDashboards,
    AmTestCases,
    AmApiTestingStates,
    AmSecurityReports,
}

/// What is known about a model.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spec {
    /// The model.
    pub model: Model,
    /// Its name in the URL : `/api/sites/<path>`.
    pub path: &'static str,
    /// Its collection.
    pub collection: &'static str,
    /// The check its documents go through before a save (`EValidationDataType`), when it has one.
    pub validation: Option<&'static str>,
    /// Kept in the database of the logs when the installation has one (`am_logs`).
    pub in_logs_database: bool,
    /// Its reads are never kept (`excludeCachingInCollection`).
    pub not_cached: bool,
}

const fn spec(model: Model, path: &'static str, collection: &'static str, validation: Option<&'static str>) -> Spec {
    Spec { model, path, collection, validation, in_logs_database: false, not_cached: false }
}

const fn uncached(
    model: Model,
    path: &'static str,
    collection: &'static str,
    validation: Option<&'static str>,
) -> Spec {
    Spec { model, path, collection, validation, in_logs_database: false, not_cached: true }
}

/// Every model with routes, in the order the Node.js backend loads them.
pub const ALL: &[Spec] = &[
    spec(Model::Users, "users", "am_users", Some("MongooseUsers")),
    spec(Model::Instances, "instances", "am_instances", Some("MongooseInstances")),
    spec(Model::Schemas, "schemas", "am_schemas", Some("MongooseSchemas")),
    spec(Model::Groups, "groups", "am_groups", Some("MongooseGroups")),
    spec(Model::ApiUsers, "api-users", "am_api_users", Some("MongooseApiUsers")),
    spec(Model::Secrets, "secrets", "am_secrets", Some("MongooseSecrets")),
    spec(Model::CustomApis, "functions", "am_custom_apis", Some("MongooseCustomApis")),
    spec(Model::TokenGenerators, "token-generators", "am_auth_providers", Some("MongooseDBTokenGenerators")),
    spec(Model::AmEvents, "am-events", "am_events", Some("MongooseAmEvents")),
    spec(Model::WebSocketEvents, "web-socket-events", "am_web_socket_events", Some("MongooseWebSocketEvents")),
    spec(
        Model::InstanceApiSettings,
        "instance-api-settings",
        "am_instance_api_settings",
        Some("MongooseInstanceApiSettings"),
    ),
    spec(Model::InstanceApiHooks, "instance-api-hooks", "am_instance_api_hooks", Some("MongooseInstanceApiHooks")),
    spec(Model::InstanceHooks, "instance-hooks", "am_instance_hooks", Some("MongooseInstanceHooks")),
    spec(Model::DatabaseHooks, "database-hooks", "am_database_hooks", Some("MongooseDatabaseHooks")),
    spec(Model::CollectionHooks, "collection-hooks", "am_collection_hooks", Some("MongooseCollectionHooks")),
    spec(Model::SystemApiSettings, "system-api-settings", "am_system_api_settings", Some("MongooseSystemApiSettings")),
    spec(Model::SystemApiHooks, "system-api-hooks", "am_system_api_hooks", Some("MongooseSystemApiHooks")),
    uncached(Model::Schedulers, "schedulers", "am_schedulers", Some("MongooseSchedulers")),
    Spec {
        model: Model::Logs,
        path: "logs",
        collection: "am_logs",
        validation: None,
        in_logs_database: true,
        not_cached: true,
    },
    spec(Model::UtilityClasses, "utility-classes", "am_utility_classes", Some("MongooseUtilityClasses")),
    spec(Model::LogProfiles, "log-profile", "am_log_profiles", Some("MongooseLogProfiles")),
    spec(Model::DatabasesMigrations, "databases-migration", "am_database_migrations", Some("MongooseDbsMigrations")),
    spec(
        Model::ProcessInitializers,
        "process-initializers",
        "am_process_initializers",
        Some("MongooseProcessInitializers"),
    ),
    uncached(Model::AmSystemLogs, "am-system-logs", "am_system_logs", None),
    spec(Model::DeploymentHooks, "deployment-hooks", "am_deployment_hooks", Some("MongooseDeploymentHooks")),
    spec(Model::EngineHooks, "engine-hooks", "am_engine_hooks", Some("MongooseEngineHooks")),
    spec(
        Model::LocalClientSyncTokens,
        "local-client-sync-tokens",
        "am_local_client_sync_tokens",
        Some("MongooseLocalClientSyncTokens"),
    ),
    uncached(Model::AdminDashboards, "admin-dashboards", "am_admin_dashboards", None),
    spec(Model::AmTestCases, "am-test-cases", "am_test_cases", Some("MongooseAmTestCases")),
    spec(
        Model::AmApiTestingStates,
        "am-api-testing-states",
        "am_api_testing_states",
        Some("MongooseAmApiTestingStates"),
    ),
    spec(Model::AmSecurityReports, "am-security-reports", "am_security_reports", Some("MongooseAmSecurityReports")),
];

impl Model {
    /// What is known about the model.
    #[must_use]
    pub fn spec(self) -> &'static Spec {
        ALL.iter().find(|spec| spec.model == self).unwrap_or(&ALL[0])
    }

    /// The model of a name of the URL.
    #[must_use]
    pub fn of_path(path: &str) -> Option<Self> {
        ALL.iter().find(|spec| spec.path == path).map(|spec| spec.model)
    }

    /// The model of a collection.
    #[must_use]
    pub fn of_collection(collection: &str) -> Option<Self> {
        ALL.iter().find(|spec| spec.collection == collection).map(|spec| spec.model)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_has_one_path_and_one_collection() {
        for (index, spec) in ALL.iter().enumerate() {
            assert!(
                ALL[index + 1..].iter().all(|other| other.path != spec.path && other.collection != spec.collection),
                "{spec:?}"
            );
            assert_eq!(Model::of_path(spec.path), Some(spec.model));
            assert_eq!(spec.model.spec(), spec);
            if let Some(validation) = spec.validation {
                assert!(crate::validation::is_known(validation), "{validation}");
            }
        }
    }
}
