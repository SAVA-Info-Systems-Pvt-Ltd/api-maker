//! What a system API answers the code of an account at once (`g.sys.system`, `g.sys.cache`) : the value the whole way of
//! a request gives ([`super::call`]), without the work of that request, when that work would change nothing for the
//! call.
//!
//! The whole way finds the account and its default secret, the settings of the API, its hooks, the events it triggers,
//! the clients of its web socket event and the log profile of the account, checks the caller, keeps a cycle, writes the envelope of an answer, and reads the data out of it again. For a call
//! of the account's own code with nothing of that set, all of it gives the value the API makes, and only that. The APIs
//! which answer at once are the ones whose work is the value itself : a read of the secret, an encryption, a decryption,
//! a hash, one exchange with Redis for a key of the code ([`answers`]).
//!
//! Whatever is set goes the whole way : settings of the API in any state (an answer kept in Redis, a body which has to
//! come encrypted, providers of authentication, an API made public), a token of an API user which the checks refuse, an event the API triggers, a client of its web socket event, a log profile which writes its calls ;
//! and so does every error, which is said there in its own words. Nothing is done twice : what is checked is only read,
//! and the APIs which write (`setKey`, `removeKey`) refuse what they refuse before they write.

use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::{SystemApi, apis, triggers_of, ws_event_of};
use crate::app::{App, collection};
use crate::error::Outcome;
use crate::instance::{context, fill};

/// Whether a system API answers code at once when nothing else would run for the call.
#[must_use]
pub(crate) fn answers(api: SystemApi) -> bool {
    matches!(
        api,
        SystemApi::GetSecret
            | SystemApi::EncryptData
            | SystemApi::DecryptData
            | SystemApi::HashData
            | SystemApi::GetRedisKey
            | SystemApi::SetRedisKey
            | SystemApi::RemoveRedisKey
    )
}

/// What `api` answers code of the account `user` at once, for `body`, the body the call made (`body ?? {}` already) :
/// `parent` is what `g.req.params` is for the code (an installed bundle of APIs reads its own keys first), `token` the
/// token of an API user the call carries (`x-am-authorization`, empty for none). `None` : the call goes the whole way.
///
/// The caller checked the rest : the call is code's own (no visitor of a website, no token of the admin panel, no run of
/// the panel, no headers of its own, an origin the account allows), it asks for the value and not for the whole answer,
/// the hooks of the API do not run for it, and it is no step of a cycle.
pub(crate) async fn answer(
    app: &App,
    user: &Document,
    api: SystemApi,
    body: &Bson,
    parent: &Document,
    token: &str,
) -> Option<Bson> {
    if !answers(api) {
        return None;
    }
    let user_id = user.get_object_id("_id").ok()?;
    // What the validation of the secret API refuses goes the whole way, before anything is read.
    if api == SystemApi::GetSecret && !apis::takes_secret(body) {
        return None;
    }
    if !alone(app, user_id, api, token).await.ok()? {
        return None;
    }
    let value = match api {
        SystemApi::GetSecret => apis::secret_for_code(app, user_id, body, parent).await?,
        SystemApi::EncryptData | SystemApi::DecryptData | SystemApi::HashData => {
            let secret = context::default_secret(app, user_id).await.ok()?;
            apis::crypt_for_code(app, secret.as_ref(), api, body)?
        }
        _ => apis::keys_for_code(app, user_id, api, body).await?,
    };
    // `undefined` is answered as `null` (`response::success`).
    Some(if matches!(value, Bson::Undefined) { Bson::Null } else { value })
}

/// Whether nothing but the API itself would run for a call of code of the account `user` which carries `token` : the
/// account has no settings for the API in any state, and the token of an API user the call carries is let through ([`crate::instance::access::lets_code_through`]). The secret
/// API is followed by nothing else (it writes its answer itself, and leaves no entry in the logs) ; the others by the
/// events they trigger, the clients of their web socket event and the entry of their call in the logs, so none of these
/// may be there either.
async fn alone(app: &App, user: ObjectId, api: SystemApi, token: &str) -> Outcome<bool> {
    let settings = doc! { "user": user, "apiId": api.id() };
    if app.find_one(collection::SYSTEM_API_SETTINGS, settings).await?.is_some() {
        return Ok(false);
    }
    if api != SystemApi::GetSecret
        && (!fill::triggered_by(app, user, triggers_of(api)).await?.is_empty()
            || ws_event_of(app, user, api).await?.is_some()
            || crate::logs::logs_system_api(app, user, api).await)
    {
        return Ok(false);
    }
    crate::instance::access::lets_code_through(app, user, token).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_apis_which_answer_at_once_are_the_ones_whose_work_is_their_value() {
        let at_once: Vec<SystemApi> = super::super::TABLE.iter().map(|row| row.0).filter(|api| answers(*api)).collect();
        assert_eq!(
            at_once,
            [
                SystemApi::EncryptData,
                SystemApi::DecryptData,
                SystemApi::HashData,
                SystemApi::GetSecret,
                SystemApi::GetRedisKey,
                SystemApi::SetRedisKey,
                SystemApi::RemoveRedisKey,
            ]
        );
        // Each of them is followed by what the whole way checks for it here : the events and the web socket events of
        // the system APIs name an API by its id.
        for api in at_once {
            let triggers = triggers_of(api);
            assert_eq!(triggers.get_str("triggerOnApis.systemApiName").ok(), Some(api.id()));
            assert_eq!(triggers.get_str("triggerOnApis.apiCategory").ok(), Some("SYSTEM_APIS"));
        }
    }
}
