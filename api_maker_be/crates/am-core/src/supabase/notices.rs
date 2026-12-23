//! What the database of a project tells PostgREST, on the channel `pgrst` : `NOTIFY pgrst, 'reload schema'` after a change
//! of its tables or functions (Supabase's own event triggers send it after each one), `NOTIFY pgrst, 'reload config'`
//! after a change of its settings (`ALTER ROLE authenticator SET pgrst.db_aggregates_enabled = 'true'`). The engine
//! reads what the database holds again : a new column or function is there at the next request, with no restart.

use std::sync::{Arc, Weak};
use std::time::Duration;

use super::{Context, kept_answers};
use crate::engine::postgres::Dedicated;
use crate::error::Thrown;

/// The channel.
const CHANNEL: &str = "pgrst";
/// How long the notices which come together are waited for : a migration sends one for each of its statements.
const TOGETHER: Duration = Duration::from_millis(100);
/// The first and the longest wait before the database is listened to again, once it went.
const AGAIN: (Duration, Duration) = (Duration::from_secs(1), Duration::from_secs(60));

/// Listens to the database of a project for as long as the project is there.
pub fn listen(context: &Arc<Context>) {
    let project = Arc::downgrade(context);
    tokio::spawn(async move {
        let mut wait = AGAIN.0;
        let mut first = true;
        while let Some(context) = project.upgrade() {
            match connected(&context).await {
                Ok(connection) => {
                    wait = AGAIN.0;
                    // What was said while nobody listened is not known : read again (the start read it just now).
                    if !std::mem::take(&mut first) {
                        reload(&context).await;
                        kept_answers::prepare(&context).await;
                    }
                    drop(context);
                    heard(&project, connection).await;
                }
                Err(thrown) => {
                    tracing::debug!(?thrown, "the notices of the project's database can not be heard yet");
                    drop(context);
                }
            }
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(AGAIN.1);
        }
    });
}

async fn connected(context: &Context) -> Result<Dedicated, Thrown> {
    let pool = context.pool().map_err(|error| Thrown::exception(&error.message))?;
    let mut connection = Dedicated::connect(&pool).await?;
    connection
        .run(&[("LISTEN pgrst", &[])], false)
        .await
        .map_err(|failed| Thrown::exception(format!("LISTEN {CHANNEL} : {failed:?}")))?;
    Ok(connection)
}

/// Reads what the database holds again after each notice, until the connection or the project goes.
async fn heard(project: &Weak<Context>, mut connection: Dedicated) {
    while let Ok((channel, said)) = connection.notified().await {
        if channel != CHANNEL || !matches!(said.as_str(), "" | "reload schema" | "reload config") {
            continue;
        }
        let mut changes_tables = said != "reload config";
        // The ones which follow at once are for the same change.
        while let Ok(Ok((channel, said))) = tokio::time::timeout(TOGETHER, connection.notified()).await {
            changes_tables |= channel == CHANNEL && matches!(said.as_str(), "" | "reload schema");
        }
        let Some(context) = project.upgrade() else { return };
        reload(&context).await;
        if changes_tables {
            kept_answers::changed(&context).await;
        }
    }
}

async fn reload(context: &Context) {
    match context.reload_schema_cache().await {
        Ok(cache) => tracing::info!(
            tables = cache.tables.len(),
            functions = cache.functions.len(),
            "the project's database changed : its tables and functions were read again"
        ),
        Err(error) => tracing::warn!(error = %error.message, "the project's database changed, and could not be read"),
    }
}
