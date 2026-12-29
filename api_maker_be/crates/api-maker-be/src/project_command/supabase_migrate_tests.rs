//! Tests of `supabase migrate` and `supabase restore` : the settings written, the plan and what blocks it, the restore
//! points, git brought back to a restore point in every case, the folder moved away. The parts that need Docker run
//! when `AM_TEST_DOCKER=1` (scratch volumes and containers with a small local image, removed after).

use std::path::{Path, PathBuf};
use std::process::Command;

use am_supabase::config::SupabaseFile;

use super::*;

/// The settings of a Supabase project as `supabase init` writes them today, and as its older versions did (the parts
/// read here).
const SUPABASE_CONFIG: &str = "{\n  \"$schema\": \"https://supabase.com/schemas/config/v1.json\",\n  // Its name.\n  \"project_id\": \"demo\",\n\n  \"api\": {\n    \"port\": 54321\n  },\n\n  \"db\": {\n    \"port\": 54322,\n    \"major_version\": 17,\n    // \"root_key\": \"\",\n  },\n\n  \"studio\": {\n    \"port\": 54323\n  },\n\n  \"local_smtp\": {\n    \"port\": 54324\n  }\n}\n";
const OLDER_CONFIG: &str = "project_id = \"demo\"\n\n[api]\nport = 54321\n\n[db]\nport = 54322\nmajor_version = 17\n\n[studio]\nport = 54323\n\n[inbucket]\nport = 54324\n";

/// The settings file of a Supabase project of today.
fn settings_file() -> SupabaseFile {
    SupabaseFile { name: "config.jsonc", text: SUPABASE_CONFIG.to_owned() }
}

fn parsed(line: &str) -> Options {
    Options::parse(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
}

fn git_here() -> bool {
    Command::new("git").arg("--version").output().is_ok_and(|output| output.status.success())
}

fn sh(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(dir)
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git {args:?} : {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

/// A repository with one commit (`README.md`), its identity set for later commits.
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("a folder");
    sh(dir.path(), &["init", "-q", "-b", "main"]);
    sh(dir.path(), &["config", "user.name", "Test"]);
    sh(dir.path(), &["config", "user.email", "test@example.com"]);
    sh(dir.path(), &["config", "commit.gpgsign", "false"]);
    std::fs::write(dir.path().join("README.md"), "first\n").expect("written");
    sh(dir.path(), &["add", "-A"]);
    sh(dir.path(), &["commit", "-q", "-m", "first"]);
    dir
}

fn commit_file(dir: &Path, file: &str, text: &str, message: &str) -> String {
    let path = dir.join(file);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("folder");
    }
    std::fs::write(path, text).expect("written");
    sh(dir, &["add", "-A"]);
    sh(dir, &["commit", "-q", "-m", message]);
    sh(dir, &["rev-parse", "HEAD"])
}

/// The project of a settings file of Supabase alone.
fn project(name: &'static str, text: &str) -> Project {
    Project::read(None, Some(&SupabaseFile { name, text: text.to_owned() }), &|_| None).expect("settings")
}

/// A port nothing listens on now.
fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port").local_addr().expect("its address").port()
}

/// What a migration looks at, with no Docker and a clean repository : each test changes what it is about.
fn facts(app: &Path) -> Facts {
    let project = project("config.jsonc", SUPABASE_CONFIG);
    Facts {
        app: app.to_path_buf(),
        folder: app.join("api_maker"),
        supabase_id: project.name.clone(),
        own_id: docker_name(&project.name),
        project,
        imported: false,
        git: GitFacts {
            available: true,
            repo: true,
            root: Some(app.to_string_lossy().into_owned()),
            branch: Some("main".to_owned()),
            head: Some("a".repeat(40)),
            dirty: Vec::new(),
        },
        docker: Ok("28.3.3".to_owned()),
        supabase: Vec::new(),
        db_volume: Some("supabase_db_demo".to_owned()),
        storage_volume: None,
        vault_key: "ab".repeat(32),
        own: Vec::new(),
        engine: None,
        images: vec![SUPABASE_POSTGRES_IMAGE.to_owned()],
        moved: None,
    }
}

/// Choices with ports nothing holds (the test runs next to other programs).
fn choices(facts: &Facts, line: &str) -> Choices {
    let ports = format!(
        "--api-port={} --panel-port={} --db-port={} --redis-port={}",
        free_port(),
        free_port(),
        free_port(),
        free_port()
    );
    let mut choices = Choices::of(&parsed(&format!("supabase migrate {ports} {line}")), facts).expect("choices");
    choices.mail_port = free_port();
    choices
}

fn codes(plan: &Plan) -> Vec<&'static str> {
    plan.blockers.iter().map(|blocker| blocker.code).collect()
}

fn skipped<'a>(plan: &'a Plan, id: &str) -> Option<&'a str> {
    plan.steps.iter().find(|step| step.id == id).and_then(|step| step.skip.as_deref())
}

// ───────────────────────────────────────────── config.toml

#[test]
fn a_table_is_replaced_whole_and_the_others_stay() {
    let text = "[project]\nname = \"demo\"\n\n[db]\n# a comment\nurl = \"env(SUPABASE_DB_URL)\"\n\n[db.pooler]\nenabled = false\n\n[redis]\nurl = \"env(REDIS_URL)\"\n";
    let written = set_table(text, "db", "docker = { image = \"x\", port = 1, volume = \"v\" }");
    assert_eq!(
        written,
        "[project]\nname = \"demo\"\n\n[db]\ndocker = { image = \"x\", port = 1, volume = \"v\" }\n\n[db.pooler]\nenabled = false\n\n[redis]\nurl = \"env(REDIS_URL)\"\n"
    );
    // The settings read the new table, the url gone.
    let project = Project::read(Some(&written), None, &|_| None).expect("settings");
    assert!(project.db_url.is_none());
    assert_eq!(project.db_docker.as_ref().map(|docker| (docker.image.as_str(), docker.port)), Some(("x", 1)));
    // The last table, and one which is not there.
    let written = set_table(&written, "redis", "docker = { image = \"redis:7-alpine\", port = 6380 }");
    assert!(written.ends_with("[redis]\ndocker = { image = \"redis:7-alpine\", port = 6380 }\n"), "{written}");
    let written = set_table("[project]\nname = \"a\"\n", "mail", "port = 54324\n");
    assert_eq!(written, "[project]\nname = \"a\"\n\n[mail]\nport = 54324\n");
    assert_eq!(set_table("", "db", "url = \"x\""), "[db]\nurl = \"x\"\n");
}

#[test]
fn a_key_is_set_in_its_table_only() {
    let text = "[project]\nport = 1\n\n[api] # the ports\nport = 54321\npanel_port = 54323\n\n[mail]\nport = 54324\n";
    let written = set_key(text, "api", "port", "60000");
    assert_eq!(
        written,
        "[project]\nport = 1\n\n[api] # the ports\nport = 60000\npanel_port = 54323\n\n[mail]\nport = 54324\n"
    );
    // A key which is not there goes under the header ; `port` is never taken for `panel_port`.
    let written = set_key("[api]\npanel_port = 2\n", "api", "port", "3");
    assert_eq!(written, "[api]\nport = 3\npanel_port = 2\n");
    let written = set_key("[project]\nname = \"a\"\n", "api", "port", "3");
    assert_eq!(written, "[project]\nname = \"a\"\n\n[api]\nport = 3\n");
}

#[test]
fn secrets_files_keep_their_other_lines_and_only_their_owner_reads_them() {
    let dir = tempfile::tempdir().expect("a folder");
    let file = dir.path().join("api_maker").join(".env.secrets");
    std::fs::create_dir_all(file.parent().expect("parent")).expect("folder");
    std::fs::write(&file, "KEEP=1\nSUPABASE_DB_URL=old\n").expect("written");
    set_env_value(&file, "SUPABASE_DB_URL", "postgresql://new").expect("set");
    set_env_value(&file, "REDIS_URL", "redis://127.0.0.1:6380").expect("set");
    assert_eq!(
        std::fs::read_to_string(&file).expect("read"),
        "KEEP=1\nSUPABASE_DB_URL=postgresql://new\nREDIS_URL=redis://127.0.0.1:6380\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        // A file written again keeps its mode : the one made here is 0600.
        let made = dir.path().join("new.env");
        set_env_value(&made, "A", "b").expect("set");
        assert_eq!(std::fs::metadata(&made).expect("metadata").permissions().mode() & 0o777, 0o600);
    }
}

// ───────────────────────────────────────────── names, images, ports

#[test]
fn names_docker_takes() {
    assert_eq!(docker_name("teamboard"), "teamboard");
    assert_eq!(docker_name("My App!"), "My-App-");
    assert_eq!(docker_name("-_.x"), "x");
    assert_eq!(docker_name(""), "project");
    for good in ["api-maker", "feature/move", "a.b", "v1"] {
        assert!(valid_branch(good), "{good}");
    }
    for bad in ["", "-x", "a b", "a..b", "a~1", "x.lock", "a//b", "end/", "@{u}", "a:b", "q?"] {
        assert!(!valid_branch(bad), "{bad}");
    }
}

#[test]
fn images_of_supabase_postgres_are_sorted_by_their_version() {
    assert_eq!(version_of("public.ecr.aws/supabase/postgres:17.12.0.006"), vec![17, 12, 0, 6]);
    assert_eq!(major_of("supabase/postgres:15.8.1.085"), Some(15));
    assert_eq!(major_of("postgres:latest"), None);
    let mut images = vec![
        "supabase/postgres:15.8.1.085".to_owned(),
        "public.ecr.aws/supabase/postgres:17.6.1.002".to_owned(),
        "public.ecr.aws/supabase/postgres:17.12.0.006".to_owned(),
    ];
    images.sort_by_key(|image| std::cmp::Reverse(version_of(image)));
    assert_eq!(images[0], "public.ecr.aws/supabase/postgres:17.12.0.006");
    // The newest of the major version ; API Maker's own image when nothing local is of that version.
    assert_eq!(image_for_volume(None, 15, &images).as_deref(), Some("supabase/postgres:15.8.1.085"));
    assert_eq!(image_for_volume(None, 17, &[]).as_deref(), Some(SUPABASE_POSTGRES_IMAGE));
    // (An older project keeps its version, also on a machine which has no such image yet.)
    assert_eq!(image_for_volume(None, 15, &[]).as_deref(), Some(am_supabase::config::SUPABASE_POSTGRES_15_IMAGE));
    assert_eq!(image_for_volume(None, 14, &images), None);
}

#[test]
fn published_ports_are_read_from_what_docker_lists() {
    let container = Container {
        name: "supabase_kong_demo".to_owned(),
        running: true,
        image: "kong".to_owned(),
        ports: "8001/tcp, 0.0.0.0:54321->8000/tcp, [::]:54321->8000/tcp, 127.0.0.1:54329->1/tcp".to_owned(),
    };
    assert!(publishes(&container, 54321));
    assert!(publishes(&container, 54329));
    assert!(!publishes(&container, 8001));
    assert!(!publishes(&container, 8000));
}

#[test]
fn a_port_something_listens_on_is_not_free() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("address").port();
    assert!(!port_free(port));
    drop(listener);
    // A port nothing listened on (a port just closed may linger a moment : it is not the one checked).
    assert!(port_free(free_port()));
}

// ───────────────────────────────────────────── Storage

#[test]
fn the_buckets_of_storage_are_found_in_its_volume() {
    let dirs = |list: &[&str]| list.iter().map(|dir| (*dir).to_owned()).collect::<Vec<_>>();
    // The Supabase CLI : its tenant `stub` and its global bucket `stub`.
    assert_eq!(
        storage_root(&dirs(&["/from", "/from/stub", "/from/stub/stub", "/from/stub/stub/avatars"])),
        "/from/stub/stub"
    );
    // Another tenant, one global bucket : the folder alone at each level.
    assert_eq!(
        storage_root(&dirs(&["/from", "/from/t1", "/from/t1/global", "/from/t1/global/files"])),
        "/from/t1/global"
    );
    // Uploads in parts are no bucket.
    assert_eq!(
        storage_root(&dirs(&["/from", "/from/t1", "/from/t1/g", "/from/multiparts", "/from/multiparts/x"])),
        "/from/t1/g"
    );
    // Buckets right in the volume.
    assert_eq!(storage_root(&dirs(&["/from", "/from/avatars", "/from/files"])), "/from");
    assert_eq!(storage_root(&dirs(&["/from"])), "/from");
}

// ───────────────────────────────────────────── the plan

#[test]
fn a_clean_project_with_docker_has_nothing_to_answer() {
    let dir = tempfile::tempdir().expect("a folder");
    let facts = facts(dir.path());
    let choices = choices(&facts, "");
    assert_eq!(choices.db, DbMode::Copy, "Supabase's database volume is there : it is copied");
    let plan = plan(&facts, &choices);
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    let ids: Vec<&str> = plan.steps.iter().map(|step| step.id).collect();
    assert_eq!(
        ids,
        ["check", "git", "supabase", "archive", "convert", "database", "types", "storage", "commit", "start"]
    );
    assert_eq!(skipped(&plan, "supabase"), Some("Supabase is not running"));
    assert_eq!(skipped(&plan, "archive"), None);
    assert_eq!(skipped(&plan, "storage"), Some("no Storage volume : no file was uploaded"));
    assert!(skipped(&plan, "commit").is_some_and(|why| why.contains("--branch")));
    assert!(skipped(&plan, "start").is_some());
}

#[test]
fn what_keeps_a_migration_from_starting_is_said_with_its_fix() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut facts = facts(dir.path());

    // Docker is needed to copy the database.
    facts.docker = Err("Cannot connect to the Docker daemon".to_owned());
    let plan_of = |facts: &Facts, line: &str| plan(facts, &choices(facts, line));
    assert_eq!(codes(&plan_of(&facts, "")), ["docker"]);
    // Not with the database of a URL, Redis of a URL and no archive.
    assert!(codes(&plan_of(&facts, "--db=url --redis=url --no-archive")).is_empty());
    facts.docker = Ok("28".to_owned());

    // Changes not committed : --commit commits them.
    facts.git.dirty = vec![" M src/client.ts".to_owned(), "?? notes.md".to_owned()];
    let plan = plan_of(&facts, "");
    assert_eq!(codes(&plan), ["dirty"]);
    assert_eq!(plan.blockers[0].message, "2 change(s) are not committed.");
    assert!(plan_of(&facts, "--commit=Save").blockers.is_empty());
    assert!(plan_of(&facts, "--no-git").blockers.is_empty());
    facts.git.dirty.clear();

    // No repository : --git-init, or --no-git.
    facts.git.repo = false;
    assert_eq!(codes(&plan_of(&facts, "")), ["no-repo"]);
    assert!(plan_of(&facts, "--git-init").blockers.is_empty());
    assert_eq!(skipped(&plan_of(&facts, "--no-git"), "git").map(|why| why.starts_with("--no-git")), Some(true));
    facts.git.repo = true;

    // A repository with no commit.
    facts.git.head = None;
    assert_eq!(codes(&plan_of(&facts, "")), ["no-commit"]);
    assert!(plan_of(&facts, "--commit").blockers.is_empty());
    facts.git.head = Some("b".repeat(40));

    // No git at all.
    facts.git.available = false;
    assert_eq!(codes(&plan_of(&facts, "")), ["git-missing"]);
    facts.git.available = true;

    // Supabase runs : its database must rest while it is copied.
    facts.supabase = vec![Container {
        name: "supabase_db_demo".to_owned(),
        running: true,
        image: SUPABASE_POSTGRES_IMAGE.to_owned(),
        ports: String::new(),
    }];
    assert_eq!(codes(&plan_of(&facts, "")), ["supabase-running"]);
    let plan = plan_of(&facts, "--stop-supabase");
    assert!(plan.blockers.is_empty());
    assert_eq!(skipped(&plan, "supabase"), None);
    // A fresh database, no archive, other ports : Supabase may keep running.
    let plan = plan_of(&facts, "--db=fresh --no-archive");
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert!(skipped(&plan, "supabase").is_some_and(|why| why.contains("keeps running")));
    facts.supabase.clear();

    // Nothing to copy.
    facts.db_volume = None;
    assert_eq!(Choices::of(&parsed("supabase migrate"), &facts).expect("choices").db, DbMode::Fresh);
    assert_eq!(codes(&plan_of(&facts, "--db=copy")), ["no-volume"]);
    facts.db_volume = Some("supabase_db_demo".to_owned());

    // No image of the PostgreSQL of the project here : the one of 15 is fetched, as the one of 17. Supabase makes none of 14 any more.
    let mut old = facts;
    let of_version =
        |major: &str| SUPABASE_CONFIG.replace("\"major_version\": 17", &format!("\"major_version\": {major}"));
    old.project = project("config.jsonc", &of_version("15"));
    assert!(plan_of(&old, "").blockers.is_empty());
    old.project = project("config.jsonc", &of_version("14"));
    assert_eq!(codes(&plan_of(&old, "")), ["db-image"]);
    assert!(plan_of(&old, "--db-image=supabase/postgres:14.1.0.89").blockers.is_empty());
}

#[test]
fn ports_given_twice_or_held_by_another_program_block() {
    let dir = tempfile::tempdir().expect("a folder");
    let facts = facts(dir.path());
    let mut same = choices(&facts, "");
    same.panel_port = same.api_port;
    assert_eq!(codes(&plan(&facts, &same)), ["same-port"]);
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let mut held = choices(&facts, "");
    held.api_port = listener.local_addr().expect("address").port();
    let plan = plan(&facts, &held);
    assert_eq!(codes(&plan), ["port-busy"]);
    assert!(plan.blockers[0].fix.starts_with("--api-port="), "{:?}", plan.blockers);
    // Supabase's own container holding the port : stopping Supabase frees it.
    let mut facts = facts;
    facts.supabase = vec![Container {
        name: "supabase_kong_demo".to_owned(),
        running: true,
        image: "kong".to_owned(),
        ports: format!("127.0.0.1:{}->8000/tcp", held.api_port),
    }];
    let mut fresh = held;
    fresh.db = DbMode::Fresh;
    fresh.archive = false;
    let plan = super::plan(&facts, &fresh);
    assert_eq!(codes(&plan), ["supabase-running"], "{:?}", plan.blockers);
    assert!(plan.blockers[0].message.contains("ports API Maker takes"));
}

#[test]
fn the_move_run_again_keeps_its_restore_point() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut facts = facts(dir.path());
    facts.imported = true;
    facts.moved = Some(RestorePoint {
        id: "20261215-101010".to_owned(),
        state: "migrated".to_owned(),
        ..RestorePoint::default()
    });
    // api_maker/ left uncommitted by the first run (and any other change) : the code has its restore point already.
    facts.git.dirty = vec!["?? api_maker/config.toml".to_owned(), " M src/client.ts".to_owned()];
    let plan_of = |facts: &Facts, line: &str| plan(facts, &choices(facts, line));
    let plan = plan_of(&facts, "");
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert!(
        skipped(&plan, "git").is_some_and(|why| why.contains("20261215-101010 stays")),
        "{:?}",
        skipped(&plan, "git")
    );
    assert!(skipped(&plan, "archive").is_some_and(|why| why.contains("20261215-101010")));
    assert_eq!(skipped(&plan, "convert"), None);
    assert_eq!(skipped(&plan, "database"), None);
    // --branch : the branch it is on already is no new branch ; another one is made, if git has none of that name.
    let plan = plan_of(&facts, "--branch=main");
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert!(skipped(&plan, "git").is_some());
    assert_eq!(skipped(&plan, "commit"), None, "api_maker/ committed on main");
    let plan = plan_of(&facts, "--branch=api-maker-2");
    assert!(plan.blockers.is_empty(), "{:?}", plan.blockers);
    assert_eq!(skipped(&plan, "git"), None);
    assert!(plan.steps[1].label.contains("Switching to the branch api-maker-2"));
    // --no-git : as on the first run.
    assert!(skipped(&plan_of(&facts, "--no-git"), "git").is_some_and(|why| why.starts_with("--no-git")));
    // A restored move is over : the next one keeps a new restore point, and git must be clean again.
    facts.moved = None;
    assert_eq!(codes(&plan_of(&facts, "")), ["dirty"]);
}

#[test]
fn branches_are_checked_before_anything_is_done() {
    if !git_here() {
        return;
    }
    let dir = repo();
    sh(dir.path(), &["branch", "api-maker"]);
    let facts = facts(dir.path());
    let plan_of = |line: &str| plan(&facts, &choices(&facts, line));
    assert_eq!(codes(&plan_of("--branch")), ["branch-exists"], "the default branch api-maker is there");
    assert!(plan_of("--branch=api-maker-2").blockers.is_empty());
    assert_eq!(codes(&plan_of("--branch=a..b")), ["branch-name"]);
    let mut dirty = facts;
    dirty.git.dirty = vec!["?? x".to_owned()];
    let plan = plan(&dirty, &choices(&dirty, "--commit=x --commit-branch=wip --branch=wip"));
    assert_eq!(codes(&plan), ["branch-exists"]);
}

#[test]
fn choices_come_from_the_options_then_the_settings() {
    let dir = tempfile::tempdir().expect("a folder");
    let mut facts = facts(dir.path());
    let choices = Choices::of(
        &parsed("supabase migrate --db=fresh --api-port=6000 --panel-port=6001 --db-port=6002 --redis-port=6003 --commit --branch --start --no-storage --no-archive"),
        &facts,
    )
    .expect("choices");
    assert_eq!((choices.api_port, choices.panel_port, choices.db_port, choices.redis_port), (6000, 6001, 6002, 6003));
    assert_eq!(choices.db, DbMode::Fresh);
    assert_eq!(choices.volume, "am-db-demo");
    assert_eq!(choices.commit.as_deref(), Some(BEFORE_MESSAGE));
    assert_eq!(choices.branch.as_deref(), Some(DEFAULT_BRANCH));
    assert!(choices.start && !choices.storage && !choices.archive);
    // The ports of the Supabase project by default, the database's from [db] port.
    let defaults = Choices::of(&parsed("supabase migrate --commit=Save --branch=move"), &facts).expect("choices");
    assert_eq!(
        (defaults.api_port, defaults.panel_port, defaults.mail_port, defaults.db_port),
        (54321, 54323, 54324, 54322)
    );
    assert_eq!(defaults.commit.as_deref(), Some("Save"));
    assert_eq!(defaults.branch.as_deref(), Some("move"));
    assert!(defaults.archive && defaults.storage && defaults.redis_docker);
    assert!(Choices::of(&parsed("supabase migrate --db=elsewhere"), &facts).is_err());
    assert!(Choices::of(&parsed("supabase migrate --api-port=0"), &facts).is_err());
    assert!(Choices::of(&parsed("supabase migrate --redis=memory"), &facts).is_err());
    // A project imported before keeps its settings : the database of its URL, its Redis.
    facts.imported = true;
    facts.project = Project::read(
        Some("[project]\nname = \"demo\"\n[db]\nurl = \"postgresql://x\"\n[redis]\nurl = \"redis://y\"\n"),
        Some(&settings_file()),
        &|_| None,
    )
    .expect("settings");
    let kept = Choices::of(&parsed("supabase migrate"), &facts).expect("choices");
    assert_eq!(kept.db, DbMode::Url);
    assert!(!kept.redis_docker);
    // An image in Docker set before is kept.
    facts.project = Project::read(
        Some("[project]\nname = \"demo\"\n[db]\ndocker = { image = \"supabase/postgres:15.1.0.1\", port = 7000, volume = \"mine\" }\n[redis]\ndocker = { port = 7001 }\n"),
        Some(&settings_file()),
        &|_| None,
    )
    .expect("settings");
    let kept = Choices::of(&parsed("supabase migrate"), &facts).expect("choices");
    assert_eq!(
        (kept.image.as_deref(), kept.db_port, kept.volume.as_str(), kept.redis_port),
        (Some("supabase/postgres:15.1.0.1"), 7000, "mine", 7001)
    );
}

#[test]
fn options_which_take_no_value_never_eat_the_next_word() {
    let options = parsed("supabase migrate --plan --start --stop-supabase --dir ./x");
    assert_eq!(options.verbs, ["supabase", "migrate"]);
    assert!(options.flag("plan") && options.flag("start") && options.flag("stop-supabase"));
    assert_eq!(options.get("dir"), Some("./x"));
    let options = parsed("supabase restore --list -o json");
    assert!(options.flag("list"));
    assert_eq!(options.get("output"), Some("json"));
}

// ───────────────────────────────────────────── restore points

#[test]
fn restore_points_are_kept_by_the_path_of_the_app_newest_first() {
    let a = points_folder_name(Path::new("/work/shop"));
    let b = points_folder_name(Path::new("/other/shop"));
    assert!(a.starts_with("shop-") && a.len() == "shop-".len() + 12, "{a}");
    assert_ne!(a, b, "two apps of the same name");
    assert_eq!(a, points_folder_name(Path::new("/work/shop")), "the same app, the same folder");
    // Launchpad finds them the same way (internal/supabasemig/points_test.go holds the same names).
    assert_eq!(a, "shop-dbea7844263c");
    assert_eq!(points_folder_name(Path::new("/Users/me/My App")), "My-App-ca799e010ccb");

    let root = tempfile::tempdir().expect("a folder");
    let app = tempfile::tempdir().expect("an app");
    let facts = facts(app.path());
    let mut first = new_point_in(root.path(), &facts).expect("a point");
    first.state = "migrated".to_owned();
    first.git = Some(GitPoint { root: "/r".to_owned(), branch: Some("main".to_owned()), commit: "c".repeat(40) });
    first.database.archive = Some(Archive { file: ARCHIVE_FILE.to_owned(), bytes: 10, sha256: "d".repeat(64) });
    save_point(&first).expect("saved");
    let mut second = new_point_in(root.path(), &facts).expect("a second point");
    assert_ne!(first.id, second.id, "a second point of the same second gets a name of its own");
    second.id = format!("{}-zzz", first.id);
    second.path = root.path().join(&second.id).to_string_lossy().into_owned();
    save_point(&second).expect("saved");
    let listed = restore_points_in(root.path());
    assert_eq!(
        listed.iter().map(|point| point.id.as_str()).collect::<Vec<_>>(),
        [second.id.as_str(), first.id.as_str()]
    );
    let read = &listed[1];
    assert_eq!(read.git, first.git);
    assert_eq!(read.database.archive, first.database.archive);
    assert_eq!(read.state, "migrated");
    assert_eq!(read.engine, am_version::version());
    // Written with the names of JSON (camelCase), which Launchpad reads.
    let text = std::fs::read_to_string(Path::new(&first.path).join(RESTORE_POINT_FILE)).expect("written");
    for name in ["\"apiMakerExisted\"", "\"stoppedContainers\"", "\"madeCopy\"", "\"savedBranches\""] {
        assert!(text.contains(name), "{name} in {text}");
    }
    // A folder without a description is no restore point.
    std::fs::create_dir_all(root.path().join("junk")).expect("folder");
    assert_eq!(restore_points_in(root.path()).len(), 2);
}

#[test]
fn the_folder_the_migration_made_is_no_change_to_keep() {
    let dirty: Vec<String> = [
        "?? api_maker/config.toml",
        "?? api_maker/src/a.yaml",
        " M src/client.ts",
        "?? api_maker.md",
        "?? \"api_maker/x y\"",
    ]
    .iter()
    .map(|line| (*line).to_owned())
    .collect();
    assert_eq!(changes_to_keep(&dirty, Some("api_maker")), [" M src/client.ts", "?? api_maker.md"]);
    assert_eq!(changes_to_keep(&dirty, None).len(), 5, "a folder which was there before is code like any other");
    let nested: Vec<String> = vec!["?? apps/web/api_maker/config.toml".to_owned(), "?? apps/web/src/x.ts".to_owned()];
    assert_eq!(changes_to_keep(&nested, Some("apps/web/api_maker")), ["?? apps/web/src/x.ts"]);
}

// ───────────────────────────────────────────── git back to a restore point

#[test]
fn git_facts_tell_a_folder_a_repository_and_its_changes() {
    if !git_here() {
        return;
    }
    let plain = tempfile::tempdir().expect("a folder");
    let facts = git_facts(plain.path());
    assert!(facts.available && !facts.repo && facts.head.is_none());
    let dir = repo();
    let clean = git_facts(dir.path());
    assert!(clean.repo && clean.dirty.is_empty());
    assert_eq!(clean.branch.as_deref(), Some("main"));
    assert_eq!(clean.head.as_deref().map(str::len), Some(40));
    std::fs::write(dir.path().join("new.txt"), "x").expect("written");
    std::fs::write(dir.path().join("README.md"), "changed").expect("written");
    let dirty = git_facts(dir.path());
    assert_eq!(dirty.dirty.len(), 2, "{:?}", dirty.dirty);
    // Each line keeps its two letters of status : ` M` of the first line too, so its path is read whole.
    assert_eq!(dirty.dirty, [" M README.md", "?? new.txt"]);
    // A change inside the api_maker/ a migration made is never one to keep (`restore --commit` leaves it).
    std::fs::remove_file(dir.path().join("new.txt")).expect("removed");
    commit_file(dir.path(), "api_maker/reports/import.md", "first", "api_maker");
    std::fs::write(dir.path().join("api_maker/reports/import.md"), "again").expect("written");
    sh(dir.path(), &["checkout", "--", "README.md"]);
    let inside = git_facts(dir.path());
    assert_eq!(inside.dirty, [" M api_maker/reports/import.md"]);
    assert!(changes_to_keep(&inside.dirty, Some("api_maker")).is_empty());
    let empty = tempfile::tempdir().expect("a folder");
    sh(empty.path(), &["init", "-q"]);
    let none = git_facts(empty.path());
    assert!(none.repo && none.head.is_none());
}

#[test]
fn a_migration_on_a_branch_of_its_own_goes_back_by_switching() {
    if !git_here() {
        return;
    }
    let dir = repo();
    let root = std::fs::canonicalize(dir.path()).expect("path");
    let before = sh(&root, &["rev-parse", "HEAD"]);
    sh(&root, &["switch", "-q", "-c", "api-maker"]);
    commit_file(&root, "api_maker/config.toml", "[project]\n", "Move to API Maker");
    let point =
        GitPoint { root: root.to_string_lossy().into_owned(), branch: Some("main".to_owned()), commit: before.clone() };
    let saved = back_to(&root, &point, "20261215-120000").expect("back");
    assert!(saved.is_empty(), "nothing was committed on main since : {saved:?}");
    assert_eq!(sh(&root, &["symbolic-ref", "--short", "HEAD"]), "main");
    assert_eq!(sh(&root, &["rev-parse", "HEAD"]), before);
    assert!(!root.join("api_maker").exists(), "the files of the branch are not checked out");
    assert!(branch_exists(&root, "api-maker"), "the migration stays on its branch");
    // Twice : nothing more to do.
    assert!(back_to(&root, &point, "20261215-120001").expect("again").is_empty());
}

#[test]
fn commits_made_after_the_restore_point_on_its_branch_are_kept_on_a_new_one() {
    if !git_here() {
        return;
    }
    let dir = repo();
    let root = std::fs::canonicalize(dir.path()).expect("path");
    let before = sh(&root, &["rev-parse", "HEAD"]);
    let migration = commit_file(&root, "api_maker/config.toml", "[project]\n", "Move to API Maker");
    let later = commit_file(&root, "src/client.ts", "import x\n", "Use API Maker's client");
    let point =
        GitPoint { root: root.to_string_lossy().into_owned(), branch: Some("main".to_owned()), commit: before.clone() };
    let saved = back_to(&root, &point, "20261215-120000").expect("back");
    assert_eq!(saved, ["api-maker-saved-20261215-120000"]);
    assert_eq!(sh(&root, &["rev-parse", "api-maker-saved-20261215-120000"]), later);
    assert_eq!(sh(&root, &["rev-parse", "main"]), before);
    assert_eq!(sh(&root, &["symbolic-ref", "--short", "HEAD"]), "main");
    assert!(!root.join("src/client.ts").exists());
    assert!(sh(&root, &["branch", "--contains", &migration]).contains("api-maker-saved"));
    // A second restore of the same second does not take the name again.
    commit_file(&root, "x.txt", "x", "x");
    let saved = back_to(&root, &point, "20261215-120000").expect("back");
    assert_eq!(saved, ["api-maker-saved-20261215-120000-2"]);
}

#[test]
fn a_detached_head_and_a_deleted_branch_are_brought_back_too() {
    if !git_here() {
        return;
    }
    let dir = repo();
    let root = std::fs::canonicalize(dir.path()).expect("path");
    let before = sh(&root, &["rev-parse", "HEAD"]);
    // Work on a detached HEAD : no branch holds it.
    sh(&root, &["switch", "-q", "--detach"]);
    let lost = commit_file(&root, "a.txt", "a", "detached work");
    let point =
        GitPoint { root: root.to_string_lossy().into_owned(), branch: Some("main".to_owned()), commit: before.clone() };
    let saved = back_to(&root, &point, "s1").expect("back");
    assert_eq!(saved, ["api-maker-saved-s1"]);
    assert_eq!(sh(&root, &["rev-parse", "api-maker-saved-s1"]), lost);
    assert_eq!(sh(&root, &["symbolic-ref", "--short", "HEAD"]), "main");
    // The branch of the restore point deleted : made again at its commit.
    sh(&root, &["switch", "-q", "-c", "other"]);
    sh(&root, &["branch", "-D", "main"]);
    let saved = back_to(&root, &point, "s2").expect("back");
    assert!(saved.is_empty());
    assert_eq!(sh(&root, &["symbolic-ref", "--short", "HEAD"]), "main");
    assert_eq!(sh(&root, &["rev-parse", "HEAD"]), before);
    // A restore point of a detached HEAD : the commit, detached.
    let detached = GitPoint { root: root.to_string_lossy().into_owned(), branch: None, commit: before.clone() };
    commit_file(&root, "b.txt", "b", "more");
    let saved = back_to(&root, &detached, "s3").expect("back");
    assert!(saved.is_empty(), "main holds the new commit : {saved:?}");
    assert_eq!(sh(&root, &["rev-parse", "HEAD"]), before);
    assert!(git(&root, &["symbolic-ref", "-q", "HEAD"]).is_err());
}

#[test]
fn folders_are_moved_with_their_files_also_across_disks() {
    let dir = tempfile::tempdir().expect("a folder");
    let from = dir.path().join("api_maker");
    std::fs::create_dir_all(from.join("data").join("storage").join("avatars")).expect("folders");
    std::fs::write(from.join("config.toml"), "[project]\n").expect("written");
    std::fs::write(from.join("data").join("storage").join("avatars").join("v1"), [0_u8, 1, 2]).expect("written");
    // The copy (what a move to another disk does).
    let copied = dir.path().join("copy");
    copy_tree(&from, &copied).expect("copied");
    assert_eq!(std::fs::read(copied.join("data/storage/avatars/v1")).expect("read"), [0, 1, 2]);
    assert_eq!(std::fs::read_to_string(copied.join("config.toml")).expect("read"), "[project]\n");
    // The move.
    let to = dir.path().join("points").join("leftovers").join("api_maker");
    move_folder(&from, &to).expect("moved");
    assert!(!from.exists());
    assert!(to.join("data/storage/avatars/v1").is_file());
}

#[test]
fn programs_say_their_lines_and_their_failure() {
    if cfg!(windows) {
        return;
    }
    let say = Say { json: true };
    assert!(run_said(&say, "t", "sh", None, &["-c", "echo one; echo two 1>&2"], None).is_ok());
    let failed = run_said(&say, "t", "sh", None, &["-c", "echo first; echo the reason 1>&2; exit 3"], None);
    assert!(failed.as_ref().is_err_and(|why| why.contains("the reason")), "{failed:?}");
    assert!(run("sh", None, &["-c", "echo said; exit 1"]).is_err_and(|why| why == "said"));
    assert_eq!(run("sh", None, &["-c", "printf ' x \\n'"]).as_deref(), Ok("x"));
}

// ───────────────────────────────────────────── Docker (AM_TEST_DOCKER=1)

/// A small image of this machine with `sh`, `tar`, `cp` and `find` (busybox) : Docker tests use it as they would use
/// Supabase's PostgreSQL image.
const TEST_IMAGE: &str = "redis:7.0.9-alpine";

fn docker_tests() -> bool {
    runs_with(TEST_IMAGE)
}

/// Whether a test may use an image of this machine. One which may not fails, as it did not run
/// (`scripts/test-all/run.sh cargo` has what it needs) ; `AM_TEST_WITHOUT_SUPABASE=1` leaves such tests out.
fn runs_with(image: &str) -> bool {
    let set = |name: &str| std::env::var(name).is_ok_and(|value| value == "1");
    let there = set("AM_TEST_DOCKER") && image_local(image);
    assert!(
        there || set("AM_TEST_WITHOUT_SUPABASE"),
        "AM_TEST_DOCKER=1 is not set, or the image {image} is not here : this test did not run"
    );
    there
}

/// A scratch volume with files, removed when dropped.
struct Volume(String);

impl Volume {
    fn with(files: &str) -> Self {
        let name = format!("am-test-migrate-{}-{}", std::process::id(), rand_part());
        docker(&["volume", "create", &name]).expect("a volume");
        docker(&["run", "--rm", "-v", &format!("{name}:/v"), "--entrypoint", "sh", TEST_IMAGE, "-c", files])
            .expect("files written");
        Self(name)
    }

    fn read(&self, path: &str) -> String {
        docker(&[
            "run",
            "--rm",
            "-v",
            &format!("{}:/v:ro", self.0),
            "--entrypoint",
            "cat",
            TEST_IMAGE,
            &format!("/v/{path}"),
        ])
        .unwrap_or_default()
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        let _ = docker(&["volume", "rm", "-f", &self.0]);
    }
}

fn rand_part() -> String {
    format!(
        "{:x}",
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|time| time.subsec_nanos()).unwrap_or(0)
    )
}

#[test]
fn a_database_volume_is_archived_copied_and_put_back() {
    if !docker_tests() {
        return;
    }
    let say = Say { json: true };
    let source = Volume::with(
        "mkdir -p /v/base/1 && echo row-1 > /v/base/1/data && echo 17 > /v/PG_VERSION && chown -R 100:101 /v/base",
    );
    let dir = tempfile::tempdir().expect("a folder");
    let file = dir.path().join(ARCHIVE_FILE);
    let (bytes, sha256) = archive_volume(&say, "archive", &source.0, TEST_IMAGE, &file).expect("archived");
    assert!(bytes > 0 && sha256.len() == 64);
    assert_eq!(file_sha256(&file).expect("sha"), sha256);
    // API Maker's copy : the same files, the same owners.
    let copy = Volume(format!("{}-copy", source.0));
    copy_volume(&say, &source.0, &copy.0, TEST_IMAGE, "test").expect("copied");
    assert_eq!(copy.read("base/1/data"), "row-1");
    let owner = docker(&[
        "run",
        "--rm",
        "-v",
        &format!("{}:/v:ro", copy.0),
        "--entrypoint",
        "stat",
        TEST_IMAGE,
        "-c",
        "%u:%g",
        "/v/base/1/data",
    ])
    .expect("stat");
    assert_eq!(owner, "100:101");
    // Supabase's volume changed later : the archive puts it back as it was, files made since gone.
    docker(&[
        "run",
        "--rm",
        "-v",
        &format!("{}:/v", source.0),
        "--entrypoint",
        "sh",
        TEST_IMAGE,
        "-c",
        "echo row-2 > /v/base/1/data && echo x > /v/new",
    ])
    .expect("changed");
    put_back(&say, "database", &source.0, TEST_IMAGE, &file, "test=1").expect("put back");
    assert_eq!(source.read("base/1/data"), "row-1");
    assert_eq!(source.read("new"), "");
    assert_eq!(source.read("PG_VERSION"), "17");
    // A volume which is gone is made again.
    let gone = format!("{}-gone", source.0);
    put_back(&say, "database", &gone, TEST_IMAGE, &file, "test=1").expect("made again");
    let made = Volume(gone);
    assert_eq!(made.read("base/1/data"), "row-1");
}

#[test]
fn a_volume_a_running_container_uses_is_never_read() {
    if !docker_tests() {
        return;
    }
    let volume = Volume::with("echo x > /v/f");
    let name = format!("am-test-migrate-holder-{}", rand_part());
    docker(&["run", "-d", "--name", &name, "-v", &format!("{}:/v", volume.0), TEST_IMAGE]).expect("running");
    let refused = resting(&volume.0);
    let _ = docker(&["rm", "-f", &name]);
    assert!(refused.is_err_and(|problem| problem.message.contains(&name)));
    assert!(resting(&volume.0).is_ok());
}

#[test]
fn supabase_containers_are_found_by_their_label_and_stopped_like_supabase_stop() {
    if !docker_tests() {
        return;
    }
    let project = format!("amtest{}", rand_part());
    let name = format!("supabase_db_{project}");
    docker(&["run", "-d", "--name", &name, "--label", &format!("{SUPABASE_LABEL}={project}"), TEST_IMAGE])
        .expect("running");
    let found = containers(&format!("label={SUPABASE_LABEL}={project}"));
    assert_eq!(
        found.iter().map(|container| (container.name.as_str(), container.running)).collect::<Vec<_>>(),
        [(name.as_str(), true)]
    );
    let stopped = stop_containers(&found);
    let left = containers(&format!("label={SUPABASE_LABEL}={project}"));
    let _ = docker(&["rm", "-f", &name]);
    stopped.expect("stopped");
    assert!(left.is_empty(), "removed as `supabase stop` removes them : {left:?}");
}

#[test]
fn the_files_of_storage_are_copied_from_its_volume() {
    if !docker_tests() {
        return;
    }
    let say = Say { json: true };
    let volume = Volume::with(
        "mkdir -p /v/stub/stub/avatars/alice.png /v/stub/stub/files/a /v/multiparts/u1 && \
         echo png > /v/stub/stub/avatars/alice.png/v1 && echo doc > /v/stub/stub/files/a/v9 && echo part > /v/multiparts/u1/p",
    );
    let dir = tempfile::tempdir().expect("a folder");
    let target = dir.path().join("data").join("storage");
    let copied = copy_storage(&say, &volume.0, TEST_IMAGE, &target, "test").expect("copied");
    assert_eq!(copied, 2);
    assert_eq!(std::fs::read_to_string(target.join("avatars/alice.png/v1")).expect("read"), "png\n");
    assert_eq!(std::fs::read_to_string(target.join("files/a/v9")).expect("read"), "doc\n");
    assert!(!target.join("multiparts").exists() && !target.join("stub").exists());
    // An empty volume : nothing to copy.
    let empty = Volume::with("true");
    assert_eq!(copy_storage(&say, &empty.0, TEST_IMAGE, &dir.path().join("none"), "test").expect("nothing"), 0);
    assert!(!dir.path().join("none").exists());
}

/// The folder a test app keeps : a Supabase project with its config, in a repository.
fn app_folder() -> (tempfile::TempDir, PathBuf) {
    let dir = repo();
    let app = std::fs::canonicalize(dir.path()).expect("path");
    std::fs::create_dir_all(app.join("supabase")).expect("folder");
    std::fs::write(app.join("supabase").join("config.jsonc"), SUPABASE_CONFIG).expect("written");
    sh(&app, &["add", "-A"]);
    sh(&app, &["commit", "-q", "-m", "supabase"]);
    (dir, app)
}

#[test]
fn facts_are_read_from_the_folder_of_the_app() {
    if !git_here() {
        return;
    }
    let (_dir, app) = app_folder();
    let facts = Facts::read(&app.join("api_maker")).expect("facts");
    assert_eq!(facts.app, app);
    assert_eq!(facts.supabase_id, "demo");
    assert_eq!(facts.own_id, "demo");
    assert!(!facts.imported);
    assert!(facts.git.repo && facts.git.dirty.is_empty());
    assert_eq!(facts.major(), 17);
    let ports = |facts: &Facts| {
        let choices = Choices::of(&parsed("supabase import --db=fresh"), facts).expect("choices");
        (choices.api_port, choices.panel_port, choices.db_port, choices.mail_port)
    };
    assert_eq!(ports(&facts), (54321, 54323, 54322, 54324));
    // A project of an older Supabase CLI, and one which names its file config.json : the same.
    let settings = app.join("supabase").join("config.jsonc");
    for (name, text) in [("config.toml", OLDER_CONFIG), ("config.json", SUPABASE_CONFIG)] {
        let other = app.join("supabase").join(name);
        std::fs::rename(&settings, app.join("kept")).expect("moved away");
        std::fs::write(&other, text).expect("written");
        let found = Facts::read(&app.join("api_maker")).expect("facts");
        assert_eq!((found.supabase_id.as_str(), found.major(), ports(&found)), ("demo", 17, ports(&facts)), "{name}");
        std::fs::remove_file(&other).expect("removed");
        std::fs::rename(app.join("kept"), &settings).expect("moved back");
    }
    // Both JSON files, a file with a mistake, no file : refused, and said why.
    let refused = |folder: &Path| Facts::read(&folder.join("api_maker")).err().expect("refused");
    std::fs::write(app.join("supabase").join("config.json"), "{}").expect("written");
    assert!(refused(&app).contains("has a config.json and a config.jsonc : keep the one you use"), "{}", refused(&app));
    std::fs::remove_file(app.join("supabase").join("config.json")).expect("removed");
    std::fs::write(&settings, "{ \"project_id\": }").expect("written");
    assert_eq!(refused(&app), "supabase/config.jsonc : expected value at line 1 column 17");
    let none = tempfile::tempdir().expect("a folder");
    let why = refused(none.path());
    assert!(why.contains("has no supabase/config.jsonc and no supabase/config.toml"), "{why}");
}

#[test]
fn a_restore_after_a_migration_brings_the_code_back_and_moves_api_maker_away() {
    if !git_here() {
        return;
    }
    let (_dir, app) = app_folder();
    let before = sh(&app, &["rev-parse", "HEAD"]);
    let points = tempfile::tempdir().expect("a folder");
    let facts = Facts::read(&app.join("api_maker")).expect("facts");
    // What migrate keeps, then does : a restore point, api_maker/ committed on its branch, a change of the app after.
    let mut point = new_point_in(points.path(), &facts).expect("point");
    point.git = Some(GitPoint {
        root: app.to_string_lossy().into_owned(),
        branch: Some("main".to_owned()),
        commit: before.clone(),
    });
    point.state = "migrated".to_owned();
    save_point(&point).expect("saved");
    sh(&app, &["switch", "-q", "-c", "api-maker"]);
    commit_file(&app, "api_maker/config.toml", "[project]\nname = \"demo\"\n", "Move demo to API Maker");
    std::fs::create_dir_all(app.join("api_maker/data")).expect("folder");
    std::fs::write(app.join("api_maker/.gitignore"), "data/\n").expect("written");
    sh(&app, &["add", "-A"]);
    sh(&app, &["commit", "-q", "-m", "ignore"]);
    std::fs::write(app.join("api_maker/data/api_maker.db"), "store").expect("written");
    std::fs::write(app.join("src.ts"), "changed").expect("written");
    // A file of api_maker/ changed since (the move run again rewrites its reports) : never in the way of going back.
    std::fs::write(app.join("api_maker/config.toml"), "[project]\nname = \"demo\"\n# again\n").expect("written");

    let facts = Facts::read(&app.join("api_maker")).expect("facts");
    let restore = Restore {
        database: false,
        delete_copy: false,
        start_supabase: false,
        stop_supabase: false,
        commit: None,
        commit_branch: None,
    };
    assert_eq!(
        restore_blockers(&facts, &point, &restore).iter().map(|blocker| blocker.code).collect::<Vec<_>>(),
        ["dirty"]
    );
    let restore = Restore { commit: Some("my work".to_owned()), ..restore };
    assert!(restore_blockers(&facts, &point, &restore).is_empty());
    let steps = restore_steps(&facts, &point, &restore);
    assert_eq!(
        steps.iter().map(|step| step.id).collect::<Vec<_>>(),
        ["engine", "containers", "git", "files", "database", "supabase"]
    );
    let mut work = Restoring { say: Say { json: true }, facts, point, choices: restore, saved: Vec::new() };
    for step in steps.iter().filter(|step| step.skip.is_none()) {
        work.run(step.id).unwrap_or_else(|problem| panic!("{} : {problem:?}", step.id));
    }
    assert_eq!(sh(&app, &["symbolic-ref", "--short", "HEAD"]), "main");
    assert_eq!(sh(&app, &["rev-parse", "HEAD"]), before);
    assert!(!app.join("api_maker").exists(), "api_maker/ moved away");
    let leftovers = PathBuf::from(work.point.leftovers.clone().expect("moved"));
    assert_eq!(std::fs::read_to_string(leftovers.join("data/api_maker.db")).expect("kept"), "store");
    assert!(sh(&app, &["status", "--porcelain"]).is_empty(), "the folder is as it was");
    // The work done on the migration's branch stays there, with the change of the app committed.
    assert!(sh(&app, &["log", "--format=%s", "api-maker"]).contains("my work"));
    assert!(sh(&app, &["show", "api-maker:api_maker/config.toml"]).contains("# again"), "kept on its branch");
}

#[test]
fn import_is_the_whole_move_and_convert_only_the_converter() {
    if !git_here() {
        return;
    }
    let (_dir, app) = app_folder();
    let before = sh(&app, &["rev-parse", "HEAD"]);
    let folder = app.join("api_maker").to_string_lossy().into_owned();
    let run = |line: &str| {
        let mut args: Vec<String> = line.split_whitespace().map(str::to_owned).collect();
        args.extend(["--dir".to_owned(), folder.clone()]);
        super::super::command(&args)
    };
    // --dry-run : the report, nothing written.
    assert_eq!(run("supabase import --dry-run"), std::process::ExitCode::SUCCESS);
    assert!(!app.join("api_maker").exists(), "--dry-run writes nothing");
    // --convert-only (and `supabase init`) : api_maker/ written, nothing else : no commit, no branch, no restore point.
    assert_eq!(run("supabase import --convert-only"), std::process::ExitCode::SUCCESS);
    assert!(app.join("api_maker/config.toml").is_file());
    assert_eq!(sh(&app, &["rev-parse", "HEAD"]), before);
    assert!(restore_points(&app).is_empty());
    // `import` without them is the whole move, as `migrate` : it checks first. The api_maker/ just written is not
    // committed, so both stop with exit 1 and nothing changes.
    let plan = plan(&facts_read(&app), &Choices::of(&parsed("supabase import"), &facts_read(&app)).expect("choices"));
    assert!(codes(&plan).contains(&"dirty"), "{:?}", codes(&plan));
    for line in ["supabase import", "supabase migrate"] {
        assert_eq!(run(line), std::process::ExitCode::from(1), "{line}");
        assert_eq!(sh(&app, &["rev-parse", "HEAD"]), before, "{line}");
        assert_eq!(sh(&app, &["symbolic-ref", "--short", "HEAD"]), "main", "{line}");
        assert!(restore_points(&app).is_empty(), "{line}");
    }
    // `--convert-only` is a flag : the word after it is never its value.
    let options = parsed("supabase import --convert-only supabase");
    assert!(options.flag("convert-only"));
}

fn facts_read(app: &Path) -> Facts {
    Facts::read(&app.join("api_maker")).expect("facts")
}

/// The image of Supabase's PostgreSQL, when this machine has it : the tests of Vault need the real one.
fn postgres_tests() -> bool {
    runs_with(SUPABASE_POSTGRES_IMAGE)
}

#[test]
fn the_secrets_of_vault_are_read_in_a_container_made_again_and_in_a_copy() {
    if !postgres_tests() {
        return;
    }
    /// What the test makes, removed when it ends.
    struct Made(Vec<String>);
    impl Drop for Made {
        fn drop(&mut self) {
            for name in &self.0 {
                let _ = docker(&["rm", "-f", &format!("am-db-{name}")]);
                let _ = docker(&["volume", "rm", "-f", &format!("{name}-data")]);
            }
        }
    }
    let name = format!("am-test-vault-{}-{}", std::process::id(), rand_part());
    let copy = format!("{name}-copy");
    let _made = Made(vec![name.clone(), copy.clone()]);
    let app = tempfile::tempdir().expect("a folder");
    let (port, port_of_copy) = (free_port(), free_port());
    let start = |name: &str, port: u16| {
        let folder = app.path().join(name);
        std::fs::create_dir_all(&folder).expect("a folder");
        let image = SUPABASE_POSTGRES_IMAGE.to_owned();
        let settings = DockerDatabase { image, port, volume: format!("{name}-data") };
        let project = project("config.toml", &format!("project_id = \"{name}\"\n"));
        super::super::ensure_database_container_said(&folder, &project, &settings, &mut |_| ()).expect("the database");
        folder
    };
    let sql = |name: &str, sql: &str| {
        docker(&["exec", &format!("am-db-{name}"), "psql", "-U", "postgres", "-d", "postgres", "-Atc", sql])
    };
    let read = "select decrypted_secret from vault.decrypted_secrets where name = 'a'";

    // A container which is removed and made again : the volume and the key stay.
    let folder = start(&name, port);
    sql(&name, "select vault.create_secret('kept', 'a')").expect("a secret");
    assert_eq!(sql(&name, read).as_deref(), Ok("kept"));
    docker(&["rm", "-f", &format!("am-db-{name}")]).expect("removed");
    start(&name, port);
    assert_eq!(sql(&name, read).as_deref(), Ok("kept"), "after its container was made again");

    // A project which held no key yet takes the one of the container which is there.
    let key = folder.join("data").join("vault_root.key");
    let first = std::fs::read_to_string(&key).expect("the key");
    std::fs::remove_file(&key).expect("removed");
    start(&name, port);
    assert_eq!(std::fs::read_to_string(&key).expect("the key"), first);

    // A copy of the volume, with the key of the database it comes from, as the move makes one of Supabase's.
    docker(&["stop", &format!("am-db-{name}")]).expect("stopped");
    let say = Say { json: false };
    copy_volume(&say, &format!("{name}-data"), &format!("{copy}-data"), SUPABASE_POSTGRES_IMAGE, &copy)
        .expect("copied");
    let of_source =
        super::super::vault_key::of_supabase(&project("config.toml", "project_id = \"x\"\n"), &format!("am-db-{name}"));
    assert_eq!(of_source, first.trim(), "read from a container which does not run");
    let folder = app.path().join(&copy);
    super::super::vault_key::keep(&folder, &of_source).expect("kept");
    start(&copy, port_of_copy);
    assert_eq!(sql(&copy, read).as_deref(), Ok("kept"), "in the copy");
}
