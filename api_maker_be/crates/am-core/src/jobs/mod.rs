//! The work API Maker does by itself, on clocks (`CronJobUtils.startCronJobs` of the Node.js backend) : the
//! schedulers of the accounts, and the upkeep of the installation.

pub mod clock;
pub mod schedulers;
pub mod upkeep;

use std::future::Future;
use std::sync::Arc;

use crate::app::App;
use clock::Clock;

/// Starts the jobs of the process.
pub fn start(app: &Arc<App>) {
    // This server says to the others that it is there : the schedulers are spread over the servers by it.
    crate::servers::start(app);
    // The other servers ask this one what it is and what it counted.
    crate::servers::answer_questions(app);
    // The runs of `x-am-run-in-sandbox` meet the oldest sandboxes of their account on every server : this server says
    // its own, and runs what the others hand to it.
    crate::oldest::start(app);
    schedulers::start(app);
    // The images of the sandboxes no account asks for any more are removed every hour.
    crate::sandbox_env::collect_garbage(app);
    // The versions of the languages the admins want for their native code are installed on this server.
    crate::native_languages::start(app);
    upkeep::start(app);
    crate::ws::start(app);
    crate::security::auto_scan::start(app);
}

/// A job of the process on a clock, in the zone of the process, with the state of the process : it ends with it.
pub(crate) fn every<F, W>(app: &Arc<App>, expression: &str, work: W)
where
    W: Fn(Arc<App>) -> F + Send + Sync + 'static,
    F: Future<Output = ()> + Send + 'static,
{
    let state = Arc::downgrade(app);
    let started = Clock::start(expression, "", move |_| {
        let work = state.upgrade().map(&work);
        async move {
            if let Some(work) = work {
                work.await;
            }
        }
    });
    match started {
        // The job lives as long as the process.
        Ok(clock) => {
            tokio::spawn(async move {
                let _clock = clock;
                std::future::pending::<()>().await;
            });
        }
        Err(error) => tracing::error!(%error, expression, "a job of the process could not be started"),
    }
}
