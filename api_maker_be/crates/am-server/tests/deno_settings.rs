//! What the Sandbox Settings say of Deno and of the Edge Functions of a Supabase project, through a whole server : what
//! the page saves is kept with the account and read back as it was sent, and refused in words when it can not be.
//!
//! - The Edge Functions (`settings.sandbox.edgeFunctions`) : what they run in, their memory, their processors, how long an
//!   idle one stays, and what they may do.
//! - The code of the account on Deno : what it may do (`permissions`, beside the version of Deno).
//! - The page is told the permissions Deno has, with the default of the code and the one of the functions.
//!
//! The test needs what a server needs (`tests/common`) : it does nothing without it. It runs no code.

#![allow(clippy::expect_used, reason = "a test says what it expects")]

use http::Method;
use serde_json::{Value, json};

mod common;

use common::{Installation, short};

/// The images of the sandboxes of this test are its own (see `separate_sandboxes.rs`).
const IMAGES: (&str, &str) = ("am__sandbox__imageName__sandboxNode", "am/deno-settings-test-node");

/// The settings of the sandboxes of the account, as the page reads them.
async fn sandbox_settings(installation: &Installation, user: &str) -> Value {
    let path = format!("/api/sites/users/settings/get-settings?adminId={user}");
    installation.panel.data(Method::GET, &path, None).await["sandbox"].clone()
}

/// What the server says when the settings of an account can not be saved.
async fn refused(installation: &Installation, person: &str, settings: &Value) -> String {
    let (status, answer) = installation.panel.ask(Method::PUT, person, Some(settings)).await;
    assert_eq!(status, 400, "{settings} : {}", short(&answer));
    answer["errors"][0]["message"].as_str().unwrap_or_default().to_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_deno_and_the_edge_functions_may_do_is_saved_read_back_and_refused_in_words() {
    let Some(mut installation) = Installation::start("deno_settings", &[IMAGES]).await else { return };
    let admin = installation.first_admin().await;
    let user = admin["_id"].as_str().expect("an id").to_owned();
    let person = format!("/api/sites/users/{user}");

    // What the page offers : every permission of Deno, with what is allowed when the account says nothing.
    let catalog = installation.panel.data(Method::GET, "/api/sites/sandbox/catalog", None).await;
    let deno = catalog["families"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|family| family["runtimes"].as_array().cloned().unwrap_or_default())
        .find(|runtime| runtime["name"] == json!("deno"))
        .unwrap_or_else(|| panic!("Deno : {}", short(&catalog)));
    let names: Vec<&str> =
        deno["permissions"].as_array().into_iter().flatten().filter_map(|one| one["name"].as_str()).collect();
    assert_eq!(names, ["net", "read", "write", "env", "run", "ffi", "sys", "import"], "{}", short(&deno));
    assert!(catalog["edgeFunctions"].is_object(), "{}", short(&catalog));

    // The Edge Functions : saved as the page sends them (by the path of the setting), read back the same.
    let functions = json!({
        "runIn": "sandbox", "memoryMb": 256, "idleMinutes": 0, "sandboxMemoryMb": 1024, "sandboxProcessors": 1.5,
        "permissions": { "net": ["api.stripe.com"], "run": ["ffmpeg"], "env": false },
    });
    let answer = installation
        .panel
        .data(Method::PUT, &person, Some(&json!({ "settings.sandbox.edgeFunctions": functions })))
        .await;
    assert_eq!(answer["settings"]["sandbox"]["edgeFunctions"], functions, "{}", short(&answer));
    assert_eq!(sandbox_settings(&installation, &user).await["edgeFunctions"], functions);

    // The code of the account on Deno, beside its version : the Edge Functions stay as they were.
    let environments = json!({ "javascript": {
        "runtime": "node", "packages": [],
        "runtimes": { "deno": { "version": "2.9.9", "permissions": { "net": ["api.stripe.com"], "run": false } } },
    } });
    let change = json!({ "settings.sandbox.environments": environments });
    installation.panel.data(Method::PUT, &person, Some(&change)).await;
    let settings = sandbox_settings(&installation, &user).await;
    assert_eq!(
        settings["environments"]["javascript"]["runtimes"], environments["javascript"]["runtimes"],
        "{settings}"
    );
    assert_eq!(settings["edgeFunctions"], functions, "{settings}");

    // What can not be saved is said in words, and changes nothing.
    for (wrong, said) in [
        (json!({ "runIn": "cloud" }), "Edge Functions run in 'automatic', 'sandbox' or 'process', not in 'cloud'."),
        (json!({ "memoryMb": 8 }), "The memory of an Edge Function is a number of MB from 32 to 65536"),
        (json!({ "idleMinutes": -1 }), "An Edge Function with nothing to do ends after a number of minutes"),
        (json!({ "permissions": { "network": true } }), "'network' is no permission of Deno : net, read, write"),
        (json!({ "permissions": { "net": ["https://api.stripe.com"] } }), "'https://api.stripe.com' is no host"),
        (json!({ "timeout": 5 }), "'timeout' is no setting of the Edge Functions"),
    ] {
        let message = refused(&installation, &person, &json!({ "settings.sandbox.edgeFunctions": wrong })).await;
        assert!(message.contains(said), "{wrong} : {message}");
    }
    assert_eq!(sandbox_settings(&installation, &user).await["edgeFunctions"], functions, "nothing changed");

    // Back to the defaults : the page sends nothing for what is not said.
    installation.panel.data(Method::PUT, &person, Some(&json!({ "settings.sandbox.edgeFunctions": {} }))).await;
    let left = sandbox_settings(&installation, &user).await["edgeFunctions"].clone();
    assert!(left.is_null() || left == json!({}), "{left}");
    installation.end().await;
}
