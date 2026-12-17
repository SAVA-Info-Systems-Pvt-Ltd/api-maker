//! A server which stops while the folder of its project is read into the account ([`super::stop`]).

use std::sync::Arc;
use std::time::Duration;

use super::Context;

/// A project of its own, in a folder of the test.
fn context() -> (tempfile::TempDir, Arc<Context>) {
    let folder = tempfile::tempdir().unwrap();
    let own = folder.path().join("api_maker");
    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(
        own.join("config.toml"),
        "[project]\nname = \"stopping\"\n\n[db]\nurl = \"postgresql://postgres:postgres@127.0.0.1:1/postgres\"\n",
    )
    .unwrap();
    (folder, Arc::new(Context::of_folder(&own, &|_| None).unwrap()))
}

/// The reading of `src/` puts each item again in the store every process of the project shares : a server which stops
/// in the middle of it waits until it ended, then stops.
#[tokio::test]
async fn a_server_stops_once_the_folder_of_its_project_is_read() {
    let (app, _root) = crate::testing::app_with(&[]).await;
    let (_folder, context) = context();
    app.supabase.set(Arc::clone(&context));
    let stopping = tokio::spawn({
        let app = Arc::clone(&app);
        async move { super::stop(&app).await }
    });
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!stopping.is_finished(), "the server waits for the folder to be read");
    context.read_its_items();
    tokio::time::timeout(Duration::from_secs(10), stopping)
        .await
        .expect("it stops once the folder is read")
        .expect("the stop ends well");
}

/// A server whose project's folder was read stops at once.
#[tokio::test]
async fn a_server_whose_project_was_read_stops_at_once() {
    let (app, _root) = crate::testing::app_with(&[]).await;
    let (_folder, context) = context();
    context.read_its_items();
    app.supabase.set(context);
    tokio::time::timeout(Duration::from_secs(5), super::stop(&app)).await.expect("it stops at once");
}
