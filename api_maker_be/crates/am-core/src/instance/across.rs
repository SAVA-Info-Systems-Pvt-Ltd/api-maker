//! Tokens across accounts, for the agent of a sandbox.
//!
//! The root user can let a token of one account stand for the user of the same name of another account
//! (`allowApiUserTokenAcrossAdminUsers`) : the token of an API user for the API user of that name ([`access`]), and the
//! token of a user of the table of a provider for the user of that name of the provider of that name ([`providers`]),
//! when the two have the same password. The check reads the account the token was made in : its API user, or its
//! provider, its table, the schema of its table and its default secret.
//!
//! The agent of a sandbox reads the documents of its own account only (`crate::data_store`) : the account of such a
//! token is not there for it. It checks what it can itself (the token, the setting of the root user, its own API user
//! or provider), and asks its server for the rest ([`crate::agent::ACROSS_ELSEWHERE`]). The server checks the token
//! again with its own store, for the account it started the agent for and never one the agent names, and answers what
//! the check gave : whether the token stands for the API user, the user of the table it stands for. Nothing of the
//! other account reaches the sandbox. The agent of a runner of the machine of the server reads every account : it
//! checks such a token itself, as the server does.

use std::sync::Arc;

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::{access, providers};
use crate::agent::Agent;
use crate::app::App;
use crate::error::Outcome;

/// The agent of a sandbox, when this process is one : its server checks the tokens of other accounts for it. `None` on
/// a server, and for the agent of a runner of the machine of the server.
pub(super) fn agent_of_a_sandbox(app: &App) -> Option<&Agent> {
    app.agent.as_deref().filter(|agent| !agent.native)
}

/// Whether `token`, the token of an API user of another account, stands for `api_user`, the API user of the account
/// of the sandbox, as the server of the agent checks it.
///
/// # Errors
///
/// What the check threw on the server, or why the server could not be asked.
pub(super) async fn api_user(agent: &Agent, token: &str, api_user: &Document) -> Outcome<bool> {
    let asked = doc! { "token": token, "apiUser": api_user.get("_id").cloned().unwrap_or(Bson::Null) };
    Ok(matches!(agent.across_elsewhere(asked).await?, Bson::Boolean(true)))
}

/// The users of the table of `provider`, a provider of the account of the sandbox, which `token`, a token of the
/// provider of that name of another account, stands for, as the server of the agent reads them : none, or one.
///
/// # Errors
///
/// What the check threw on the server, or why the server could not be asked.
pub(super) async fn users_of_table(agent: &Agent, token: &str, provider: &Document) -> Outcome<Vec<Bson>> {
    let id = provider.get("_id").cloned().unwrap_or(Bson::Null);
    let asked = doc! { "token": token, "provider": id };
    Ok(match agent.across_elsewhere(asked).await? {
        Bson::Array(rows) => rows,
        _ => Vec::new(),
    })
}

/// What a server answers the agent of a sandbox which asks it to check a token of another account
/// ([`crate::agent::ACROSS_ELSEWHERE`]) : for the API user `apiUser`, whether the token stands for it ; for the
/// provider `provider`, the users of its table the token stands for.
///
/// `agent` is what the server started the agent for ([`am_sandbox::There::agent`] of its runner), never what the agent
/// says : the server reads the token itself, and the API user or the provider among the ones of that account only.
///
/// # Errors
///
/// What the server does not check : an ask of no agent of a sandbox, or one which names neither an API user nor a
/// provider. The check itself answers what it threw.
pub(crate) async fn for_an_agent(
    app: &Arc<App>,
    agent: Option<&am_sandbox::AgentOf>,
    asked: &Document,
) -> Result<Outcome<Bson>, String> {
    let account = match agent {
        Some(agent) if !agent.native => ObjectId::parse_str(&agent.account),
        _ => {
            return Err(
                "The server checks a token of another account only for the agent of a sandbox it started.".to_owned()
            );
        }
    };
    let Ok(account) = account else {
        return Err("The agent of this sandbox was started for no account : no token is checked for it.".to_owned());
    };
    // An id of the account's own : the server reads that document of the account, nothing a filter could say.
    let id_of = |name: &str| match asked.get(name)? {
        Bson::ObjectId(id) => Some(Some(*id)),
        Bson::String(text) => Some(ObjectId::parse_str(text).ok()),
        _ => Some(None),
    };
    let token = asked.get_str("token").unwrap_or_default();
    let (api_user, provider) = (id_of("apiUser"), id_of("provider"));
    if api_user.is_none() && provider.is_none() {
        return Err("An ask about a token of another account names neither an API user nor a provider.".to_owned());
    }
    Ok(async {
        let claims = access::claims_of(app, token).await?;
        if let Some(id) = api_user {
            let (Some(claims), Some(id)) = (claims, id) else { return Ok(Bson::Boolean(false)) };
            return access::api_user_for_a_sandbox(app, token, &claims, account, id).await.map(Bson::Boolean);
        }
        let (Some(claims), Some(Some(id))) = (claims, provider) else { return Ok(Bson::Array(Vec::new())) };
        providers::users_for_a_sandbox(app, &claims, account, id).await.map(Bson::Array)
    }
    .await)
}
