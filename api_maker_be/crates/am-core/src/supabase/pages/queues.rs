//! The page Queues of the Supabase section : pgmq turned on, the queues exposed to the API, queues made and dropped,
//! their messages sent, read, archived and deleted ([`crate::supabase::queues`]).

use bson::Document;
use serde_json::{Value, json};

use crate::error::Thrown;
use crate::supabase::Context;
use crate::supabase::queues::{self, Refused};

fn thrown(refused: Refused) -> Thrown {
    match refused {
        Refused::Asked(said) => Thrown::bad_request(said),
        Refused::Database(said) => Thrown::bad_request(format!("The project's database refused it : {said}")),
    }
}

fn name_of(body: &Document) -> &str {
    body.get_str("name").map(str::trim).unwrap_or_default()
}

fn flag(body: &Document, name: &str) -> bool {
    body.get_bool(name).unwrap_or(false)
}

fn number(body: &Document, name: &str) -> Option<i64> {
    body.get_i64(name)
        .ok()
        .or_else(|| body.get_i32(name).ok().map(i64::from))
        .or_else(|| body.get_f64(name).ok().filter(|value| value.fract() == 0.0).map(|value| value as i64))
}

/// The page Queues : pgmq, the API, the queues.
///
/// # Errors
///
/// A database which does not answer.
pub async fn page(context: &Context) -> Result<Value, Thrown> {
    queues::state(context).await.map_err(|error| thrown(Refused::from(error)))
}

/// An action of the page : the page then (the messages of the queue for the actions on a message).
///
/// # Errors
///
/// What was given is wrong, or the database refused it.
pub async fn act(context: &Context, action: &str, body: &Document) -> Result<Value, Thrown> {
    let name = name_of(body);
    match action {
        "queues-on" => queues::turn_on(context).await.map_err(thrown)?,
        "queues-expose" => queues::expose(context).await.map_err(thrown)?,
        "queue-create" => queues::create(
            context,
            name,
            flag(body, "unlogged"),
            body.get_bool("rls").unwrap_or(true),
            flag(body, "signedIn"),
        )
        .await
        .map_err(thrown)?,
        "queue-drop" => queues::drop_queue(context, name).await.map_err(thrown)?,
        "queue-purge" => {
            let purged = queues::purge(context, name).await.map_err(thrown)?;
            let mut state = page(context).await?;
            state["purged"] = json!(purged);
            return Ok(state);
        }
        "queue-messages" => return queues::messages(context, name, flag(body, "archived")).await.map_err(thrown),
        "queue-send" => {
            let text = body.get_str("message").map(str::trim).unwrap_or_default();
            let message: Value = serde_json::from_str(if text.is_empty() { "{}" } else { text })
                .map_err(|error| Thrown::bad_request(format!("The message is no JSON : {error}")))?;
            let delay = number(body, "delay").unwrap_or(0);
            let id = queues::send(context, name, &message, delay).await.map_err(thrown)?;
            let mut messages = queues::messages(context, name, false).await.map_err(thrown)?;
            messages["sent"] = json!(id);
            return Ok(messages);
        }
        "queue-message-delete" | "queue-message-archive" => {
            let id = number(body, "id").ok_or_else(|| Thrown::bad_request("Choose a message."))?;
            let found = queues::settle(context, name, id, action == "queue-message-archive").await.map_err(thrown)?;
            if !found {
                return Err(Thrown::not_found("This message is not there any more."));
            }
            return queues::messages(context, name, false).await.map_err(thrown);
        }
        _ => return Err(Thrown::not_found("No such action.")),
    }
    page(context).await
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn offline() -> (tempfile::TempDir, Context) {
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("config.toml"), "[db]\nurl = \"postgresql://nobody@127.0.0.1:1/none\"\n").unwrap();
        let context = Context::of_folder(&own, &|_| None).unwrap();
        (folder, context)
    }

    async fn refused(context: &Context, action: &str, body: Document) -> String {
        format!("{:?}", act(context, action, &body).await.unwrap_err())
    }

    #[tokio::test]
    async fn what_a_person_gives_wrong_is_said_before_the_database_is_asked() {
        let (_folder, context) = offline();
        assert!(refused(&context, "queue-create", doc! { "name": "Bad Name" }).await.contains("small letters"));
        assert!(refused(&context, "queue-drop", doc! { "name": "" }).await.contains("small letters"));
        assert!(
            refused(&context, "queue-send", doc! { "name": "jobs", "message": "{ nope" })
                .await
                .contains("The message is no JSON")
        );
        assert!(refused(&context, "queue-message-delete", doc! { "name": "jobs" }).await.contains("Choose a message."));
        assert!(refused(&context, "queue-nothing", doc! {}).await.contains("No such action."));
        assert_eq!(number(&doc! { "n": 3_i32 }, "n"), Some(3));
        assert_eq!(number(&doc! { "n": 4_i64 }, "n"), Some(4));
        assert_eq!(number(&doc! { "n": 5.0 }, "n"), Some(5));
        assert_eq!(number(&doc! { "n": 5.5 }, "n"), None);
        // A database which does not answer is said too.
        assert!(refused(&context, "queues", doc! {}).await.contains("No such action."));
        let error = page(&context).await.unwrap_err();
        assert!(format!("{error:?}").contains("The project's database refused it"), "{error:?}");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn the_page_works_a_queue_from_the_panel() {
        let Some(url) = crate::supabase::test_services::supabase_database() else { return };
        let folder = tempfile::tempdir().unwrap();
        let own = folder.path().join("api_maker");
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("config.toml"), format!("[db]\nurl = \"{url}\"\n")).unwrap();
        let context = Context::of_folder(&own, &|_| None).unwrap();
        let name = format!("panel_{}", &uuid::Uuid::new_v4().simple().to_string()[..8]);
        act(&context, "queues-on", &doc! {}).await.unwrap();
        let exposed = act(&context, "queues-expose", &doc! {}).await.unwrap();
        assert_eq!(exposed["exposed"], json!(true), "{exposed}");
        let made = act(&context, "queue-create", &doc! { "name": &name, "rls": true, "signedIn": true }).await.unwrap();
        assert!(made["queues"].as_array().unwrap().iter().any(|queue| queue["name"] == json!(name)), "{made}");
        let sent = act(&context, "queue-send", &doc! { "name": &name, "message": "{\"a\": 1}", "delay": 0_i32 })
            .await
            .unwrap();
        let id = sent["sent"].as_i64().unwrap();
        assert_eq!(sent["messages"][0]["msg_id"], json!(id));
        let archived = act(&context, "queue-message-archive", &doc! { "name": &name, "id": id }).await.unwrap();
        assert_eq!(archived["total"], json!(0));
        let error = act(&context, "queue-message-archive", &doc! { "name": &name, "id": id }).await.unwrap_err();
        assert!(format!("{error:?}").contains("not there any more"), "{error:?}");
        let archive = act(&context, "queue-messages", &doc! { "name": &name, "archived": true }).await.unwrap();
        assert_eq!(archive["messages"][0]["message"], json!({ "a": 1 }));
        act(&context, "queue-send", &doc! { "name": &name, "message": "[1, 2]" }).await.unwrap();
        let purged = act(&context, "queue-purge", &doc! { "name": &name }).await.unwrap();
        assert_eq!(purged["purged"], json!(1));
        let dropped = act(&context, "queue-drop", &doc! { "name": &name }).await.unwrap();
        assert!(!dropped["queues"].as_array().unwrap().iter().any(|queue| queue["name"] == json!(name)), "{dropped}");
    }
}
