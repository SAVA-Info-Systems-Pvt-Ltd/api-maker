//! The database migration scripts and the process initializers of the accounts (`DatabasesMigrations`,
//! `ProcessInitializers`) : their code is compiled, and their name is kept on a change.

use std::sync::Arc;

use bson::Bson;

use super::common;
use crate::app::App;
use crate::response::Envelope;
use crate::sites::generic::{Call, Hooked, Operation};
use crate::sites::models::Model;

/// The field of the code of a model.
fn code_field(model: Model) -> &'static str {
    if model == Model::DatabasesMigrations { "dbMigrationScriptCode" } else { "processInitializerCode" }
}

/// The steps before a route.
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    common::guid_to_id(app, call).await?;
    if call.operation.saves() {
        // `modelDataChange` : the code compiled, whatever the body sends for it.
        let field = code_field(call.model);
        match &mut call.body {
            Bson::Document(body) => common::compile_field(body, field).await?,
            _ => return Err(common::not_a_text(None).await),
        }
        if let Some(validation) = call.spec().validation {
            common::validate(app, call, validation).await?;
        }
        // `migrationNameDelete`, `processInitializerNameDelete` : a change keeps the name.
        if matches!(call.operation, Operation::Change | Operation::Replace)
            && let Some(body) = call.body_document_mut()
            && body.get("name").is_some_and(am_value::js::value::is_truthy)
        {
            body.remove("name");
        }
    }
    Ok(None)
}

/// The steps after a route.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    if matches!(
        call.operation,
        Operation::Create | Operation::Change | Operation::Replace | Operation::Remove | Operation::RemoveMany
    ) {
        return super::local_client::data_modified(app, call, answer).await;
    }
    Ok(None)
}
