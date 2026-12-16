//! The installs : where each one stands, kept on the Redis of the installation (a key per install, gone after
//! [`KEEP_SECONDS`]) where every server reads it. One server writes an install : the one it runs on.

use serde::{Deserialize, Serialize};

use crate::app::App;

/// Where an install is kept : `<prefix><id>`.
const KEY_PREFIX: &str = "AM:temp:db-installer:job:";
/// What holds the name of a database while it is installed : `<prefix><name>`.
const BUSY_PREFIX: &str = "AM:temp:db-installer:busy:";
/// How long an install is kept after its last change.
const KEEP_SECONDS: u64 = 2 * 24 * 60 * 60;
/// How long a name stays held when its server stops in the middle of an install.
const BUSY_SECONDS: u64 = 30 * 60;
/// The lines of the log an install keeps.
const LOG_LINES: usize = 60;
/// The installs a list reads at most.
const MOST_LISTED: usize = 500;

/// A step of an install.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Step {
    /// `pull`, `create`, `start`, `database`, `instance`.
    pub key: String,
    /// What it does, in words.
    pub label: String,
    /// `pending`, `running`, `done`, `failed`, `skipped`.
    pub state: String,
    /// What it did, or why it failed.
    pub detail: String,
}

/// An install.
#[allow(missing_docs, reason = "the names of the fields say what they are")]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Job {
    pub id: String,
    /// The account of the database : `root` for the root user.
    pub account: String,
    pub by: String,
    pub server: String,
    pub server_name: String,
    pub name: String,
    pub engine: String,
    pub version: String,
    pub port: u16,
    pub container: String,
    /// Whether the instance is made once the database answers.
    pub attach: bool,
    /// `running`, `done`, `failed`.
    pub state: String,
    pub steps: Vec<Step>,
    /// How far the download of the image is, 0 to 100.
    pub progress: f64,
    /// What is done now, in words.
    pub message: String,
    pub error: String,
    pub log: Vec<String>,
    pub started_at: i64,
    pub ended_at: i64,
    /// The instance made.
    pub instance: String,
}

impl Job {
    /// A new install, its steps waiting.
    #[must_use]
    pub fn new(spec: &super::Spec, server: &str, server_name: &str, container: &str, attach: bool) -> Self {
        let mut steps = vec![
            ("pull", "Download the image"),
            ("create", "Create the container"),
            ("start", "Start the database"),
            ("database", "Create the first database"),
        ];
        if attach {
            steps.push(("instance", "Create the API Maker instance"));
            if spec.default_data {
                steps.push(("data", "Insert the default data"));
            }
        }
        Self {
            id: spec.id.clone(),
            account: spec.account.clone(),
            by: spec.by.clone(),
            server: server.to_owned(),
            server_name: server_name.to_owned(),
            name: spec.name.clone(),
            engine: spec.engine.clone(),
            version: spec.version.clone(),
            port: spec.port,
            container: container.to_owned(),
            attach,
            state: "running".to_owned(),
            steps: steps
                .into_iter()
                .map(|(key, label)| Step {
                    key: key.to_owned(),
                    label: label.to_owned(),
                    state: "pending".to_owned(),
                    detail: String::new(),
                })
                .collect(),
            started_at: crate::instance::now_millis(),
            ..Self::default()
        }
    }

    fn step(&mut self, key: &str) -> Option<&mut Step> {
        self.steps.iter_mut().find(|step| step.key == key)
    }

    /// A step starts.
    pub fn begin(&mut self, key: &str, message: &str) {
        if let Some(step) = self.step(key) {
            "running".clone_into(&mut step.state);
        }
        message.clone_into(&mut self.message);
        self.note(message);
    }

    /// A step is done.
    pub fn done(&mut self, key: &str, detail: &str) {
        if let Some(step) = self.step(key) {
            "done".clone_into(&mut step.state);
            detail.clone_into(&mut step.detail);
        }
        if !detail.is_empty() {
            self.note(detail);
        }
    }

    /// The install failed in the step which runs.
    pub fn fail(&mut self, error: &str) {
        let running = self.steps.iter_mut().find(|step| step.state == "running");
        if let Some(step) = running {
            "failed".clone_into(&mut step.state);
            error.clone_into(&mut step.detail);
        }
        "failed".clone_into(&mut self.state);
        error.clone_into(&mut self.error);
        self.message = "The install failed.".to_owned();
        self.ended_at = crate::instance::now_millis();
        self.note(&format!("✖ {error}"));
    }

    /// The install ended well.
    pub fn finish(&mut self, message: &str) {
        for step in &mut self.steps {
            if step.state == "pending" || step.state == "running" {
                "skipped".clone_into(&mut step.state);
            }
        }
        "done".clone_into(&mut self.state);
        message.clone_into(&mut self.message);
        self.progress = 100.0;
        self.ended_at = crate::instance::now_millis();
        self.note(&format!("✔ {message}"));
    }

    /// A line of the log.
    pub fn note(&mut self, line: &str) {
        let line = line.trim();
        if line.is_empty() {
            return;
        }
        let at = chrono::Utc::now().format("%H:%M:%S");
        self.log.push(format!("{at}  {}", line.chars().take(500).collect::<String>()));
        if self.log.len() > LOG_LINES {
            let extra = self.log.len() - LOG_LINES;
            self.log.drain(..extra);
        }
    }

    /// Whether the person of `account` (`None` : the root user) may read it.
    #[must_use]
    pub fn is_of(&self, account: Option<&str>) -> bool {
        account.is_none_or(|account| self.account == account)
    }
}

/// Keeps an install.
pub async fn save(app: &App, job: &Job) {
    if let Ok(text) = serde_json::to_string(job) {
        crate::kv::set(app, &format!("{KEY_PREFIX}{}", job.id), &text, KEEP_SECONDS).await;
    }
}

/// An install, by its id.
pub async fn load(app: &App, id: &str) -> Option<Job> {
    let valid = !id.is_empty() && id.len() <= 32 && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
    if !valid {
        return None;
    }
    let text = crate::kv::get(app, &format!("{KEY_PREFIX}{id}")).await?;
    serde_json::from_str(&text).ok()
}

/// The installs the person of `account` reads (`None` : every one), the newest first.
pub async fn listed(app: &App, account: Option<&str>) -> Vec<Job> {
    let keys = crate::kv::keys(app, &format!("{KEY_PREFIX}*"), MOST_LISTED).await;
    let texts = crate::kv::values(app, &keys).await;
    let mut jobs: Vec<Job> = texts
        .into_iter()
        .flatten()
        .filter_map(|text| serde_json::from_str::<Job>(&text).ok())
        .filter(|job| job.is_of(account))
        .collect();
    jobs.sort_by_key(|job| std::cmp::Reverse(job.started_at));
    jobs
}

/// Holds a name for an install : `false` when another install of that name runs.
pub async fn claim(app: &App, name: &str) -> bool {
    crate::kv::incr(app, &format!("{BUSY_PREFIX}{}", name.to_lowercase()), BUSY_SECONDS)
        .await
        .is_none_or(|count| count == 1)
}

/// Lets a name go.
pub async fn release(app: &App, name: &str) {
    crate::kv::remove(app, &[&format!("{BUSY_PREFIX}{}", name.to_lowercase())]).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_install_goes_through_its_steps() {
        let spec =
            super::super::Spec { id: "j1".into(), name: "shop".into(), account: "a".into(), ..Default::default() };
        let mut job = Job::new(&spec, "s1", "Server 1", "db_shop", true);
        assert_eq!(job.steps.len(), 5);
        job.begin("pull", "Downloading postgres:17");
        assert_eq!(job.steps[0].state, "running");
        job.done("pull", "Downloaded");
        job.begin("create", "Creating");
        job.fail("port 5433 is taken");
        assert_eq!((job.state.as_str(), job.steps[1].state.as_str()), ("failed", "failed"));
        assert_eq!(job.steps[2].state, "pending");
        assert!(job.log.last().is_some_and(|line| line.ends_with("✖ port 5433 is taken")));
        assert!(job.is_of(Some("a")) && job.is_of(None) && !job.is_of(Some("b")));
        let mut done = Job::new(&spec, "s1", "Server 1", "db_shop", false);
        done.finish("Ready");
        assert!(done.steps.iter().all(|step| step.state == "skipped"));
        assert!((done.progress - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn the_log_keeps_its_last_lines() {
        let mut job = Job::default();
        for line in 0..100 {
            job.note(&format!("line {line}"));
        }
        assert_eq!(job.log.len(), LOG_LINES);
        assert!(job.log[0].ends_with("line 40"));
        job.note("   ");
        assert_eq!(job.log.len(), LOG_LINES);
    }
}
