//! The steps each model adds before and after its routes (`MongooseHooksUtils.addHook` in the models of the
//! Node.js backend), in the order the models register them.

mod api_users;
pub(crate) mod code;
pub(crate) mod common;
mod custom_apis;
mod events;
pub(crate) mod groups;
pub(crate) mod instances;
pub(crate) mod one_language;
mod periods;
mod schemas;
mod scripts;
mod secrets;
mod token_generators;
pub(crate) mod users;
pub(crate) mod utility_classes;
pub(crate) use users::created as users_created;
pub(crate) use users::default_secrets;
pub(crate) use users::sample_steps;
pub(crate) mod local_client;
pub(crate) mod simple;
mod tables;
pub(crate) mod testing_states;

use std::sync::Arc;

use crate::app::App;
use crate::response::Envelope;
use crate::sites::definitions::Changed;
use crate::sites::generic::{Call, Hooked, Operation};
use crate::sites::models::Model;

/// The settings of an item which its code gives (its Basic Info, the code of its settings) : what its YAML says of them is
/// not read.
pub(crate) fn given_by_code(model: Model) -> Vec<&'static str> {
    match model {
        Model::CustomApis => custom_apis::given_by_basic_info().collect(),
        Model::TokenGenerators => token_generators::FROM_BASIC_INFO.to_vec(),
        Model::InstanceApiSettings | Model::SystemApiSettings => {
            tables::given_by_code(model).unwrap_or_default().to_vec()
        }
        _ => Vec::new(),
    }
}

/// The steps before a route : an answer ends the request with it.
#[am_boxed::boxed]
pub(crate) async fn pre(app: &Arc<App>, call: &mut Call) -> Hooked {
    // A delete by query without a query is refused before anything else (`deleteAll`).
    if call.operation == Operation::RemoveMany && crate::sites::generic::is_empty_body(&call.body) {
        return Ok(Some(crate::sites::generic::no_query_to_delete(&call.body)));
    }
    // Code is saved in a language API Maker runs, for a runtime of that language.
    if call.operation.saves() {
        common::languages_are_run(app, &call.body)?;
    }
    let hooked = of_model(app, call).await?;
    // The code of an API and all its hooks are one language on one runtime : checked on the document as the steps of
    // its model made it, when they did not answer the request themselves.
    if hooked.is_none() {
        one_language::check(app, call).await?;
    }
    Ok(hooked)
}

/// The steps of the model of a call, before its route.
async fn of_model(app: &Arc<App>, call: &mut Call) -> Hooked {
    match call.model {
        Model::InstanceHooks
        | Model::DatabaseHooks
        | Model::CollectionHooks
        | Model::InstanceApiHooks
        | Model::InstanceApiSettings
        | Model::SystemApiHooks
        | Model::SystemApiSettings => tables::pre(app, call).await,
        Model::Groups => groups::pre(app, call).await,
        Model::ApiUsers => api_users::pre(app, call).await,
        Model::Secrets => secrets::pre(app, call).await,
        Model::Instances => instances::pre(app, call).await,
        Model::LogProfiles | Model::AmTestCases => periods::pre(app, call).await,
        Model::UtilityClasses => utility_classes::pre(app, call).await,
        Model::Schemas => schemas::pre(app, call).await,
        Model::CustomApis => custom_apis::pre(app, call).await,
        Model::DatabasesMigrations | Model::ProcessInitializers => scripts::pre(app, call).await,
        Model::AmEvents | Model::WebSocketEvents | Model::Schedulers => events::pre(app, call).await,
        Model::TokenGenerators => token_generators::pre(app, call).await,
        Model::Users => users::pre(app, call).await,
        _ => simple::pre(app, call).await,
    }
}

/// The steps after a route which did not write : what the steps before it changed is put back.
pub(crate) async fn failed(app: &Arc<App>, call: &mut Call) {
    if call.model == Model::Secrets {
        secrets::failed(app, call).await;
    }
}

/// The steps after a route : an answer takes the place of the one of the route. What was kept of the answers of the account
/// goes with what the route changed of its definitions, also when one of the steps fails : it is written.
pub(crate) async fn post(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    let changed = Changed::by(call, answer);
    let hooked = after_model(app, call, answer).await;
    changed.tell(app).await;
    hooked
}

/// The steps of the model of a call, after its route.
async fn after_model(app: &Arc<App>, call: &mut Call, answer: &mut Envelope) -> Hooked {
    match call.model {
        Model::InstanceHooks
        | Model::DatabaseHooks
        | Model::CollectionHooks
        | Model::InstanceApiHooks
        | Model::InstanceApiSettings
        | Model::SystemApiHooks
        | Model::SystemApiSettings => tables::post(app, call, answer).await,
        Model::Groups => groups::post(app, call, answer).await,
        Model::ApiUsers => api_users::post(app, call, answer).await,
        Model::Secrets => secrets::post(app, call, answer).await,
        Model::Instances => instances::post(app, call, answer).await,
        Model::LogProfiles | Model::AmTestCases => periods::post(app, call, answer).await,
        Model::UtilityClasses => utility_classes::post(app, call, answer).await,
        Model::Schemas => schemas::post(app, call, answer).await,
        Model::CustomApis => custom_apis::post(app, call, answer).await,
        Model::DatabasesMigrations | Model::ProcessInitializers => scripts::post(app, call, answer).await,
        Model::AmEvents | Model::WebSocketEvents | Model::Schedulers => events::post(app, call, answer).await,
        Model::TokenGenerators => token_generators::post(app, call, answer).await,
        Model::Users => users::post(app, call, answer).await,
        _ => simple::post(app, call, answer).await,
    }
}
