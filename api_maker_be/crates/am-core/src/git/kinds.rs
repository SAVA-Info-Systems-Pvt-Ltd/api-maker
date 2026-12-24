//! What the repository of an account is made of (`EGitSyncType`, `EGitSyncSubType`) and the names of its files
//! and folders (`GitUtils`).
//!
//! # The names of the folders
//!
//! The repository is a project of the language the account writes code in (`package.json` at its root) : the tools of
//! that language read its folders. No folder has a space in its name :
//!
//! - the folder of a part is its name in small letters with `_` ([`SyncType::folder`] : `src/custom_apis`,
//!   `src/web_socket_events`);
//! - the folder of an item, and the files in it, are the name of the item with what is no letter, digit, `.`, `-` or
//!   `_` written `_` ([`folder_name`] : the scheduler `Daily report` is `src/schedulers/Daily_report`). The name itself
//!   is in the YAML of the item : nothing is read back from the name of a folder.
//!
//! Repositories written before had the names of the parts as their folders (`src/Custom APIs`) and the names of the
//! items as they are. They are still read ([`SyncType::of_folder`], [`folder_in`]); a commit writes the folders of
//! today and takes the ones before away.

/// The folder the repository is written into (`GitUtils.repo`).
pub const REPO: &str = "/repo";
/// The folder of the items in the repository (`GitUtils.src`).
pub const SRC: &str = "src";
/// The folder of the versions of code (`GitUtils.versions`).
pub const VERSIONS: &str = "versions";
/// The folder of the listeners of an event.
pub const LISTENERS: &str = "listeners";
/// The folder of the declarations of the tables (`GitUtils.types`).
pub const TYPES: &str = "types";
/// The declarations of the tables.
pub const DB_INTERFACES_FILE: &str = "db-interfaces.d.ts";
/// The folder of the declarations of API Maker.
pub const AM_TYPES: &str = "am-types";
/// The declarations of API Maker : the module `types` of the code of an account.
pub const TYPES_TS: &str = "types.ts";
/// The folder of the hooks before a request.
pub const PRE_HOOKS: &str = "pre-hooks";
/// The folder of the hooks after a request.
pub const POST_HOOKS: &str = "post-hooks";
/// The folder of the files of the sandboxes of the user, one folder per family of languages
/// (`src/Admin user/sandbox/javascript/Dockerfile`).
pub const SANDBOX: &str = "sandbox";
/// The Dockerfile of the sandboxes of a family of languages.
pub const DOCKERFILE: &str = "Dockerfile";
/// What every item is described by.
pub const YAML: &str = ".yaml";
/// The name of the file of the user (`data.yaml`).
pub const DATA: &str = "data";
/// The code of the settings of an item.
pub const CONFIG_TS: &str = ".config.ts";
/// The documentation of an API.
pub const DOCS_JSON: &str = ".docs.json";
/// The answer kept by a state of the API testing page.
pub const API_TESTING_STATE_RESPONSE: &str = ".response.txt";
/// The code of a state of the API testing page.
pub const API_TESTING_STATE_CODE: &str = ".code.ts";
/// The counters of auto increments : `auto_increments_<branch>.yml`.
pub const AUTO_INCREMENTS_PREFIX: &str = "auto_increments";

/// The language the code editor of the admin panel shows a file of the repository in : by its extension (`.py` is
/// `python`), a `Dockerfile` by its name, `plaintext` for anything else (`monacoLanguageByFileExtension`).
#[must_use]
pub fn editor_language(path: &str) -> &'static str {
    let name = super::memfs::basename(path);
    if name == "Dockerfile" || name.starts_with("Dockerfile.") {
        return "dockerfile";
    }
    // `path.extname` : from the last dot of the name, a dot which starts the name is none.
    let extension =
        name.rfind('.').filter(|at| *at > 0).map(|at| name[at + 1..].to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "ts" => "typescript",
        "js" => "javascript",
        "py" => "python",
        "php" => "php",
        "cs" => "csharp",
        "go" => "go",
        "rs" => "rust",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "yaml" | "yml" => "yaml",
        "json" => "json",
        "css" => "css",
        "scss" => "scss",
        "html" => "html",
        "md" => "markdown",
        "xml" => "xml",
        "sql" => "sql",
        _ => "plaintext",
    }
}

/// The extension of the files of the code of what holds a language (`codeLanguage` of a custom API, a scheduler, a
/// listener of an event, a hook, a migration script, a test case…) : `.ts`. The versions of an item are in the language
/// of the item.
#[must_use]
pub fn code_extension(holder: &bson::Document) -> &'static str {
    am_sandbox::Family::extension_of_language(holder.get_str("codeLanguage").ok())
}

/// The extension of the file of settings (the settings of an API, a schema, the Basic Info
/// of a custom API, what a token generator is) : `.ts`. That code is TypeScript for every item, whatever the code of
/// the item is written in ([`crate::sites::hooks::code`]).
pub const SETTINGS_EXTENSION: &str = ".ts";

/// What the name of the file of the settings of an API, of a schema and of the Basic Info of a custom API has before
/// its extension (`orders.config.ts`).
pub const CONFIG: &str = ".config";

/// A part of the repository (`EGitSyncType`), in the order of the enum : a folder of `src` for the items of a
/// kind, or a file of the repository.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[expect(missing_docs, reason = "the names say what they are, see `SyncType::name`")]
pub enum SyncType {
    AdminUser,
    ApiTestingStates,
    ApiUsers,
    AutoIncrements,
    CustomApis,
    AuthProviders,
    SecurityReport,
    DbMigrations,
    ProcessInitializers,
    Events,
    Groups,
    Instances,
    InstanceApiHooks,
    InstanceHooks,
    DatabaseHooks,
    CollectionHooks,
    InstanceApiSettings,
    LogProfiles,
    Schedulers,
    Schemas,
    SystemApiHooks,
    SystemApiSettings,
    TestCases,
    UtilityClasses,
    EventsWs,
    SsrWebsites,
    AmTypes,
    DbInterfaces,
    EditorConfigFile,
    GitIgnoreFile,
    TsConfig,
    PackageJson,
    LocalClient,
    LocalClientConfigSample,
    AgentsMd,
    AgentsSkills,
    ClaudeSkills,
}

/// The kinds whose items are saved from files, in the order they are saved : what others name comes first.
pub const SAVE_ORDER: [SyncType; 24] = [
    SyncType::AdminUser,
    SyncType::Instances,
    SyncType::UtilityClasses,
    SyncType::AuthProviders,
    SyncType::CustomApis,
    SyncType::EventsWs,
    SyncType::Events,
    SyncType::Schemas,
    SyncType::InstanceApiSettings,
    SyncType::InstanceApiHooks,
    SyncType::InstanceHooks,
    SyncType::DatabaseHooks,
    SyncType::CollectionHooks,
    SyncType::SystemApiSettings,
    SyncType::SystemApiHooks,
    SyncType::Schedulers,
    SyncType::DbMigrations,
    SyncType::ProcessInitializers,
    SyncType::TestCases,
    SyncType::ApiTestingStates,
    SyncType::LogProfiles,
    SyncType::Groups,
    SyncType::ApiUsers,
    SyncType::SsrWebsites,
];

/// Where a kind is among the ones which are saved ([`SAVE_ORDER`]) : the items others name are saved before them.
pub(super) fn order_of(kind: SyncType) -> usize {
    SAVE_ORDER.into_iter().position(|other| other == kind).unwrap_or(SAVE_ORDER.len())
}

impl SyncType {
    /// Every part, in the order of the enum.
    pub const ALL: [Self; 37] = [
        Self::AdminUser,
        Self::ApiTestingStates,
        Self::ApiUsers,
        Self::AutoIncrements,
        Self::CustomApis,
        Self::AuthProviders,
        Self::SecurityReport,
        Self::DbMigrations,
        Self::ProcessInitializers,
        Self::Events,
        Self::Groups,
        Self::Instances,
        Self::InstanceApiHooks,
        Self::InstanceHooks,
        Self::DatabaseHooks,
        Self::CollectionHooks,
        Self::InstanceApiSettings,
        Self::LogProfiles,
        Self::Schedulers,
        Self::Schemas,
        Self::SystemApiHooks,
        Self::SystemApiSettings,
        Self::TestCases,
        Self::UtilityClasses,
        Self::EventsWs,
        Self::SsrWebsites,
        Self::AmTypes,
        Self::DbInterfaces,
        Self::EditorConfigFile,
        Self::GitIgnoreFile,
        Self::TsConfig,
        Self::PackageJson,
        Self::LocalClient,
        Self::LocalClientConfigSample,
        Self::AgentsMd,
        Self::AgentsSkills,
        Self::ClaudeSkills,
    ];

    /// The value of the enum : the name of the folder or of the file.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::AdminUser => "Admin user",
            Self::ApiTestingStates => "API testing states",
            Self::ApiUsers => "API users",
            Self::AutoIncrements => "Auto Increments",
            Self::CustomApis => "Custom APIs",
            Self::AuthProviders => "Auth Providers",
            Self::SecurityReport => "API Security Report",
            Self::DbMigrations => "Database migrations",
            Self::ProcessInitializers => "Process initializers",
            Self::Events => "Events",
            Self::Groups => "Groups",
            Self::Instances => "Instances",
            Self::InstanceApiHooks => "Instance API hooks",
            Self::InstanceHooks => "Instance hooks",
            Self::DatabaseHooks => "Database hooks",
            Self::CollectionHooks => "Collection hooks",
            Self::InstanceApiSettings => "Instance API settings",
            Self::LogProfiles => "Log profiles",
            Self::Schedulers => "Schedulers",
            Self::Schemas => "Schemas",
            Self::SystemApiHooks => "System API hooks",
            Self::SystemApiSettings => "System API settings",
            Self::TestCases => "Test cases",
            Self::UtilityClasses => "Utility classes",
            Self::EventsWs => "WebSocket events",
            Self::SsrWebsites => "SSR Websites",
            Self::AmTypes => "types.ts",
            Self::DbInterfaces => "db-interfaces.d.ts",
            Self::EditorConfigFile => ".editorconfig",
            Self::GitIgnoreFile => ".gitignore",
            Self::TsConfig => "tsconfig.json",
            Self::PackageJson => "package.json",
            Self::LocalClient => "localClient.js",
            Self::LocalClientConfigSample => "local-client-sample.config.js",
            Self::AgentsMd => "AGENTS.md",
            Self::AgentsSkills => crate::skills::AGENTS_FOLDER,
            Self::ClaudeSkills => crate::skills::CLAUDE_FOLDER,
        }
    }

    /// The part of a value of the enum.
    #[must_use]
    pub fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The folder of the items of the part in `src`, or the file of the part : the value of the enum in small
    /// letters, `_` where it has a space (`custom_apis`). A part which is a file keeps its name.
    #[must_use]
    pub fn folder(self) -> &'static str {
        match self {
            Self::AdminUser => "admin_user",
            Self::ApiTestingStates => "api_testing_states",
            Self::ApiUsers => "api_users",
            Self::AutoIncrements => "auto_increments",
            Self::CustomApis => "custom_apis",
            Self::AuthProviders => "auth_providers",
            Self::SecurityReport => "api_security_report",
            Self::DbMigrations => "database_migrations",
            Self::ProcessInitializers => "process_initializers",
            Self::Events => "events",
            Self::Groups => "groups",
            Self::Instances => "instances",
            Self::InstanceApiHooks => "instance_api_hooks",
            Self::InstanceHooks => "instance_hooks",
            Self::DatabaseHooks => "database_hooks",
            Self::CollectionHooks => "collection_hooks",
            Self::InstanceApiSettings => "instance_api_settings",
            Self::LogProfiles => "log_profiles",
            Self::Schedulers => "schedulers",
            Self::Schemas => "schemas",
            Self::SystemApiHooks => "system_api_hooks",
            Self::SystemApiSettings => "system_api_settings",
            Self::TestCases => "test_cases",
            Self::UtilityClasses => "utility_classes",
            Self::EventsWs => "web_socket_events",
            Self::SsrWebsites => crate::ssr::git::FOLDER,
            Self::AmTypes
            | Self::DbInterfaces
            | Self::EditorConfigFile
            | Self::GitIgnoreFile
            | Self::TsConfig
            | Self::PackageJson
            | Self::LocalClient
            | Self::LocalClientConfigSample
            | Self::AgentsMd
            | Self::AgentsSkills
            | Self::ClaudeSkills => self.name(),
        }
    }

    /// The part a folder of `src` holds : by its folder of today (`custom_apis`), or by the one repositories written
    /// before have (`Custom APIs`, the value of the enum).
    #[must_use]
    pub fn of_folder(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.folder() == name).or_else(|| Self::of_name(name))
    }

    /// The part of a key of the enum (`EGitSyncType[key]`, as `getCommitItemObject` reads the items to commit).
    #[must_use]
    pub fn of_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// The key of the enum (`CUSTOM_APIS`).
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::AdminUser => "ADMIN_USER",
            Self::ApiTestingStates => "API_TESTING_STATES",
            Self::ApiUsers => "API_USERS",
            Self::AutoIncrements => "AUTO_INCREMENTS",
            Self::CustomApis => "CUSTOM_APIS",
            Self::AuthProviders => "AUTH_PROVIDERS",
            Self::SecurityReport => "SECURITY_REPORT",
            Self::DbMigrations => "DB_MIGRATIONS",
            Self::ProcessInitializers => "PROCESS_INITIALIZERS",
            Self::Events => "EVENTS",
            Self::Groups => "GROUPS",
            Self::Instances => "INSTANCES",
            Self::InstanceApiHooks => "INSTANCE_API_HOOKS",
            Self::InstanceHooks => "INSTANCE_HOOKS",
            Self::DatabaseHooks => "DATABASE_HOOKS",
            Self::CollectionHooks => "COLLECTION_HOOKS",
            Self::InstanceApiSettings => "INSTANCE_API_SETTINGS",
            Self::LogProfiles => "LOG_PROFILES",
            Self::Schedulers => "SCHEDULERS",
            Self::Schemas => "SCHEMAS",
            Self::SystemApiHooks => "SYSTEM_API_HOOKS",
            Self::SystemApiSettings => "SYSTEM_API_SETTINGS",
            Self::TestCases => "TEST_CASES",
            Self::UtilityClasses => "UTILITY_CLASSES",
            Self::EventsWs => "EVENTS_WS",
            Self::SsrWebsites => "SSR_WEBSITES",
            Self::AmTypes => "AM_TYPES",
            Self::DbInterfaces => "DB_INTERFACES",
            Self::EditorConfigFile => "EDITOR_CONFIG_FILE",
            Self::GitIgnoreFile => "GIT_IGNORE_FILE",
            Self::TsConfig => "TS_CONFIG",
            Self::PackageJson => "PACKAGE_JSON",
            Self::LocalClient => "LOCAL_CLIENT",
            Self::LocalClientConfigSample => "LOCAL_CLIENT_CONFIG_SAMPLE",
            Self::AgentsMd => "AGENTS_MD",
            Self::AgentsSkills => "AGENTS_SKILLS",
            Self::ClaudeSkills => "CLAUDE_SKILLS",
        }
    }

    /// The part of the skills for AI agents a path of the repository is in
    /// (`.agents/skills/api-maker-moving-from-supabase/SKILL.md` : [`Self::AgentsSkills`]), when it is in one. Their
    /// folders are two folders deep : the first folder of the path alone names no part.
    #[must_use]
    pub fn of_skills_path(path: &str) -> Option<Self> {
        let path = path.trim_start_matches('/');
        let path =
            path.strip_prefix(REPO.trim_start_matches('/')).and_then(|rest| rest.strip_prefix('/')).unwrap_or(path);
        [Self::AgentsSkills, Self::ClaudeSkills]
            .into_iter()
            .find(|kind| path.strip_prefix(kind.folder()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
    }
}

/// The folder of a part as a tree has it, below `src` : the one of today, else the one of repositories written
/// before when the tree has that one, else the one of today.
#[must_use]
pub fn folder_in(fs: &super::memfs::MemFs, kind: SyncType) -> &'static str {
    let there = |folder: &str| fs.exists(&super::memfs::join(&[REPO, SRC, folder]));
    if !there(kind.folder()) && there(kind.name()) { kind.name() } else { kind.folder() }
}

/// The name of the folder of an item, and of the files in it : the name of the item as every tool of every language
/// takes a folder. Letters, digits, `.`, `-` and `_` stay; anything else (a space, a bracket, a quote) is written
/// `_`, once for what follows another; the ` - ` and ` -- ` which stand between the parts of a name (`orders -
/// created`) lose their spaces. A name without anything which stays is `_`; nothing stays nothing (the files of such
/// an item are in the folder of its part).
#[must_use]
pub fn folder_name(name: &str) -> String {
    let name = name.trim().replace(" -- ", "--").replace(" - ", "-");
    let mut out = String::with_capacity(name.len());
    for letter in name.chars() {
        if letter.is_alphanumeric() || matches!(letter, '.' | '-' | '_') {
            out.push(letter);
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    // A folder of dots only is the folder itself or the one above it.
    if !name.is_empty() && out.chars().all(|letter| letter == '.') {
        return "_".to_owned();
    }
    out
}

/// Where a file of a repository written before is in the repository of today : `src/Custom APIs/My API/My API.ts`
/// is `src/custom_apis/My_API/My_API.ts`. The folder of its part ([`SyncType::folder`]), then every name as a
/// folder takes it ([`folder_name`]). A path which is in no part (a file of the root, a folder nothing knows) stays
/// what it is, and so does a path of today.
#[must_use]
pub fn path_of_today(path: &str) -> String {
    let mut parts = path.split('/');
    let (Some(src), Some(part)) = (parts.next(), parts.next()) else { return path.to_owned() };
    let Some(kind) = (src == SRC).then_some(part).and_then(SyncType::of_folder) else { return path.to_owned() };
    let mut out = format!("{src}/{}", kind.folder());
    for name in parts {
        out.push('/');
        out.push_str(&folder_name(name));
    }
    out
}

/// The parts of an item a file is (`EGitSyncSubType`).
#[expect(missing_docs, reason = "the values of the enum")]
pub mod sub {
    pub const PRE_HOOKS: &str = "PRE_HOOKS";
    pub const POST_HOOKS: &str = "POST_HOOKS";
    pub const VERSIONS: &str = "VERSIONS";
    pub const CONFIG_MAIN_YAML: &str = "CONFIG_MAIN_YAML";
    pub const CONFIG_TS: &str = "CONFIG_TS";
    pub const DOCS_JSON: &str = "DOCS_JSON";
    pub const DOCKER_FILE: &str = "DOCKER_FILE";
    pub const DOCKER_FILE_BASE: &str = "DOCKER_FILE_BASE";
    pub const DOCKER_FILE_EXTENDED_BASE: &str = "DOCKER_FILE_EXTENDED_BASE";
    pub const PNPM_WORKSPACE_YAML: &str = "PNPM_WORKSPACE_YAML";
    pub const DB_MIGRATIONS_TS: &str = "DB_MIGRATIONS_TS";
    pub const PROCESS_INITIALIZERS_TS: &str = "PROCESS_INITIALIZERS_TS";
    pub const TOKEN_GENERATOR_BASIC_INFO_TS: &str = "TOKEN_GENERATOR_BASIC_INFO_TS";
    pub const TOKEN_GENERATOR_FIELDS_GENERATOR_TS: &str = "TOKEN_GENERATOR_FIELDS_GENERATOR_TS";
    pub const CUSTOM_TOKEN_GENERATOR_TS: &str = "CUSTOM_TOKEN_GENERATOR_TS";
    pub const CUSTOM_TOKEN_VALIDATOR_TS: &str = "CUSTOM_TOKEN_VALIDATOR_TS";
    pub const TEST_CASE_CODE: &str = "TEST_CASE_CODE";
    pub const API_TESTING_STATE_CODE: &str = "API_TESTING_STATE_CODE";
    pub const API_TESTING_STATE_RESPONSE: &str = "API_TESTING_STATE_RESPONSE";
    pub const EVENT_LISTENER: &str = "EVENT_LISTENER";
    /// The Dockerfile of the sandboxes of a family of languages (`settings.sandbox.environments.<family>.dockerfile`).
    pub const SANDBOX_DOCKERFILE: &str = "SANDBOX_DOCKERFILE";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_keys_go_both_ways() {
        for kind in SyncType::ALL {
            assert_eq!(SyncType::of_name(kind.name()), Some(kind));
            assert_eq!(SyncType::of_key(kind.key()), Some(kind));
        }
        assert_eq!(SyncType::of_name("nothing"), None);
    }

    #[test]
    fn the_folders_of_the_parts_have_no_space_and_the_ones_before_are_still_known() {
        for kind in SyncType::ALL {
            let folder = kind.folder();
            assert!(!folder.contains(' '), "{folder}");
            assert_eq!(SyncType::of_folder(folder), Some(kind));
            assert_eq!(SyncType::of_folder(kind.name()), Some(kind), "a repository written before");
        }
        assert_eq!(SyncType::CustomApis.folder(), "custom_apis");
        assert_eq!(SyncType::EventsWs.folder(), "web_socket_events");
        assert_eq!(SyncType::SecurityReport.folder(), "api_security_report");
        assert_eq!(SyncType::PackageJson.folder(), "package.json");
        assert_eq!(SyncType::AgentsMd.folder(), "AGENTS.md");
        assert_eq!(SyncType::of_key("AGENTS_MD"), Some(SyncType::AgentsMd));
        // The skills for AI agents : two folders of the root, two folders deep.
        assert_eq!(SyncType::AgentsSkills.folder(), ".agents/skills");
        assert_eq!(SyncType::ClaudeSkills.folder(), ".claude/skills");
        assert_eq!(SyncType::of_key("AGENTS_SKILLS"), Some(SyncType::AgentsSkills));
        assert_eq!(SyncType::of_key("CLAUDE_SKILLS"), Some(SyncType::ClaudeSkills));
        assert_eq!(SyncType::of_folder(".agents"), None, "the first folder alone names no part");
        assert_eq!(SyncType::of_folder("Custom apis"), None);
        // No two parts in one folder.
        let mut folders: Vec<&str> = SyncType::ALL.iter().map(|kind| kind.folder()).collect();
        folders.sort_unstable();
        folders.dedup();
        assert_eq!(folders.len(), SyncType::ALL.len());
    }

    #[test]
    fn the_folder_of_a_part_is_the_one_the_tree_has() {
        let mut fs = crate::git::memfs::MemFs::new();
        assert_eq!(folder_in(&fs, SyncType::CustomApis), "custom_apis");
        fs.mkdir_all("/repo/src/Custom APIs/hello");
        assert_eq!(folder_in(&fs, SyncType::CustomApis), "Custom APIs", "a repository written before");
        assert_eq!(folder_in(&fs, SyncType::Schedulers), "schedulers");
        fs.mkdir_all("/repo/src/custom_apis");
        assert_eq!(folder_in(&fs, SyncType::CustomApis), "custom_apis", "the one of today first");
    }

    #[test]
    fn the_folder_of_an_item_is_a_name_every_tool_takes() {
        for (name, folder) in [
            ("hello", "hello"),
            ("get-users_v2.1", "get-users_v2.1"),
            ("Daily report", "Daily_report"),
            ("  double it   in TypeScript ", "double_it_in_TypeScript"),
            ("orders - created", "orders-created"),
            ("lib - text -- Formatter", "lib-text--Formatter"),
            // The folder of a utility class of the folder `utils/` : `utils - ` and ` -- ` and its name.
            ("utils -  -- TestRunnerCalc", "utils---TestRunnerCalc"),
            ("a (b) [c] 'd'", "a_b_c_d_"),
            ("naïve Größe 名前", "naïve_Größe_名前"),
            ("???", "_"),
            ("..", "_"),
            ("", ""),
        ] {
            assert_eq!(folder_name(name), folder, "{name:?}");
            assert_eq!(folder_name(folder), folder, "a folder stays what it is");
        }
    }

    #[test]
    fn a_file_of_a_repository_of_before_has_its_place_of_today() {
        for (before, today) in [
            ("src/Custom APIs/My API/My API.ts", "src/custom_apis/My_API/My_API.ts"),
            (
                "src/Custom APIs/My API/versions/2/Second Version.ts",
                "src/custom_apis/My_API/versions/2/Second_Version.ts",
            ),
            (
                "src/Instance API hooks/a -- b -- c -- GEN_GET_ALL/pre-hooks/check it.ts",
                "src/instance_api_hooks/a--b--c--GEN_GET_ALL/pre-hooks/check_it.ts",
            ),
            ("src/Admin user/data.yaml", "src/admin_user/data.yaml"),
            ("src/Auto Increments/auto_increments_main.yml", "src/auto_increments/auto_increments_main.yml"),
            // What is there already, what is in no part, and the files of the root stay.
            ("src/custom_apis/hello/hello.ts", "src/custom_apis/hello/hello.ts"),
            ("src/types/db-interfaces.d.ts", "src/types/db-interfaces.d.ts"),
            ("src/john/Custom APIs/a/a.ts", "src/john/Custom APIs/a/a.ts"),
            ("package.json", "package.json"),
            ("AGENTS.md", "AGENTS.md"),
            (
                ".agents/skills/api-maker-moving-from-supabase/SKILL.md",
                ".agents/skills/api-maker-moving-from-supabase/SKILL.md",
            ),
            ("am-types/types.ts", "am-types/types.ts"),
            ("src", "src"),
        ] {
            assert_eq!(path_of_today(before), today, "{before}");
            assert_eq!(path_of_today(today), today, "a path of today stays");
        }
    }

    #[test]
    fn code_is_kept_in_files_named_for_its_language() {
        assert_eq!(code_extension(&bson::doc! {}), ".ts");
        assert_eq!(code_extension(&bson::doc! { "codeLanguage": "" }), ".ts");
        assert_eq!(code_extension(&bson::doc! { "codeLanguage": "typescript" }), ".ts");
        assert_eq!(code_extension(&bson::doc! { "codeLanguage": "javascript" }), ".ts");
        // A language which is not run is kept as TypeScript : the code is read again as TypeScript.
        assert_eq!(code_extension(&bson::doc! { "codeLanguage": "python" }), ".ts");
        // What is no text is no language.
        assert_eq!(code_extension(&bson::doc! { "codeLanguage": 5 }), ".ts");
    }

    /// The local client of this repository (`local-client/local-client.ts`) names the parts it syncs with a copy of
    /// this enum (`EGitSyncType`) : each of them is a part of the server, by its key and its name.
    #[test]
    fn the_local_client_names_its_parts_as_the_server_does() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-client/local-client.ts");
        let text = std::fs::read_to_string(&path).expect("the local client");
        let start = text.find("export enum EGitSyncType {").expect("the enum");
        let body = &text[start..];
        let body = &body[..body.find('}').expect("its end")];
        let mut named = 0;
        for line in body.lines().skip(1) {
            let Some((key, rest)) = line.trim().split_once(" = '") else { continue };
            let name = rest.split('\'').next().unwrap_or_default();
            let kind = SyncType::of_name(name).unwrap_or_else(|| panic!("`{name}` is no part of the server"));
            assert_eq!(kind.key(), key, "{name}");
            named += 1;
        }
        assert!(named > 20, "{named} parts");
    }

    #[test]
    fn the_editor_shows_every_file_in_its_language() {
        for (path, language) in [
            ("src/Custom APIs/a/a.ts", "typescript"),
            ("src/Custom APIs/a/a.config.ts", "typescript"),
            ("src/Custom APIs/a/a.py", "python"),
            ("src/Schedulers/s/versions/2/s.PHP", "php"),
            ("src/Custom APIs/a/pre-hooks/h.cs", "csharp"),
            ("src/Events/e/listeners/l/l.go", "go"),
            ("src/Custom APIs/a/a.rs", "rust"),
            ("src/custom_apis/a/a.java", "java"),
            ("src/custom_apis/a/pre-hooks/h/h.kt", "kotlin"),
            ("build.gradle.kts", "kotlin"),
            ("src/Admin user/data.yaml", "yaml"),
            ("a.YML", "yaml"),
            ("src/Custom APIs/a/a.docs.json", "json"),
            ("src/Admin user/Dockerfile", "dockerfile"),
            ("src/Admin user/Dockerfile.base", "dockerfile"),
            ("AGENTS.md", "markdown"),
            (".gitignore", "plaintext"),
            (".yaml", "plaintext"),
            ("README", "plaintext"),
        ] {
            assert_eq!(editor_language(path), language, "{path}");
        }
    }
}
