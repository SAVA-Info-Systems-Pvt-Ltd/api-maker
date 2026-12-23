//! MongoDB : a view shows a collection, and the ones its stages name. Nothing else hangs together.

use std::collections::BTreeSet;
use std::sync::Arc;

use am_value::js::value::to_text;
use bson::{Bson, Document, doc};

use super::catalog::Asked;
use super::graph::{Facts, Shows, table};
use crate::error::{Outcome, Thrown};
use crate::instance::pipeline;

/// What MongoDB says of a command its user may not run.
const UNAUTHORIZED: &str = "13";

/// A view and what it shows are in one database.
pub(super) async fn facts(asked: &Asked<'_>, databases: &BTreeSet<String>) -> Outcome<Facts> {
    let mut facts = Facts::default();
    let engine = Arc::clone(&asked.am.engine);
    for database in databases {
        // (Its name as the request has it : one written in other letters is another one.)
        let asked_for = asked.am.common.base_param("dbUser");
        let name = if asked_for.eq_ignore_ascii_case(database) { asked_for } else { database };
        let collections = match engine.catalog().collections(asked.app, asked.am, name).await {
            Err(thrown) if is_refused(&thrown) => names(asked, name).await?,
            answered => answered?,
        };
        for collection in collections {
            let own = table(database, "", collection.get_str("name").unwrap_or_default());
            facts.tables.insert(own.clone());
            if collection.get_str("type").ok() == Some("view") && !collection.contains_key("options") {
                facts.shows.push((own, Shows::Text(None)));
                continue;
            }
            let Ok(options) = collection.get_document("options") else { continue };
            let Ok(shown) = options.get_str("viewOn") else { continue };
            let stages: Vec<Document> = match options.get("pipeline") {
                Some(Bson::Array(stages)) => stages.iter().filter_map(Bson::as_document).cloned().collect(),
                _ => Vec::new(),
            };
            let mut all = vec![table(database, "", shown)];
            for named in pipeline::read_by(&stages) {
                all.push(table(named.database.as_deref().unwrap_or(database), "", &named.collection));
            }
            facts.shows.extend(all.into_iter().map(|table| (own.clone(), Shows::Table { table, through: false })));
        }
    }
    Ok(facts)
}

fn is_refused(thrown: &Thrown) -> bool {
    let Thrown::Exception(exception) = thrown else { return false };
    exception.fields.get("code").is_some_and(|code| to_text(code) == UNAUTHORIZED)
}

/// The names of the collections and of the views the user of the instance may use : everybody is told these. (What a view shows
/// is told only to who may list the collections.)
async fn names(asked: &Asked<'_>, database: &str) -> Outcome<Vec<Document>> {
    let command = doc! { "listCollections": 1, "nameOnly": true, "authorizedCollections": true };
    let answer = asked.am.engine.run_plain(asked.app, asked.am, database, &command.into()).await?;
    let listed =
        answer.as_document().and_then(|answer| answer.get_document("cursor").ok()?.get_array("firstBatch").ok());
    Ok(listed.into_iter().flatten().filter_map(Bson::as_document).cloned().collect())
}
