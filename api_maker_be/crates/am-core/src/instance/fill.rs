//! What a request is about, and who sends it (`FillDataUtils.fillData`, for the APIs of tables).

use std::sync::Arc;

use am_meta::Is;
use am_value::js::value::is_truthy;
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use super::Done;
use super::access;
use super::context::{self, Names};
use crate::app::{App, collection};
use crate::cache;
use crate::consts::{ApiCategory, InstanceApi, InstanceApiKind, header, status};
use crate::cycle;
use crate::error::{Outcome, Thrown};
use crate::messages::message_with;
use crate::request::{AmData, ApiRequest, Common};
use crate::response::{self, ByCode, Failed};
use crate::sites::PersonNow;

/// What [`fill`] found.
#[derive(Debug)]
pub enum Filled {
    /// The request can be answered.
    Ready(Box<AmData>),
    /// The request was answered already : it is not valid, or its sender may not send it.
    Answered(Box<Done>),
    /// See [`super::Handled::NotDone`].
    NotDone(&'static str),
}

/// The `authorization` header of the admin panel on a request for an API (`validateAuthorizationHeader`) : the
/// token the process was started with, or the token of a person of the panel whose password did not change since.
/// A request with one comes from the admin panel. Only a request of the panel keeps `x-am-meta`
/// ([`ApiRequest::meta_for_the_panel_only`]). Gives the person, when it is one : which account the request is for is known
/// later, and [`is_for`] has to be told it.
///
/// # Errors
///
/// The answer of a token which is refused.
pub(crate) async fn admin_panel(app: &App, request: &mut ApiRequest) -> Result<Option<PersonNow>, Box<Done>> {
    let authorization = request.header(header::AUTHORIZATION).unwrap_or_default().to_owned();
    let mut person = None;
    if !authorization.is_empty() {
        if !app.is_access_token(&authorization) {
            match crate::sites::person_now(app, &authorization).await {
                // A person who still has its first password calls nothing with it : it chooses its own first.
                Ok((claims, _)) if crate::sites::must_change_password(Some(&claims)) => {
                    return Err(Box::new(refused_with(status::FORBIDDEN, crate::sites::CHANGE_PASSWORD_FIRST)));
                }
                Ok((claims, now)) => {
                    let address = crate::throttle::address_of(request);
                    crate::sites::users::sessions::seen(app, &claims, &address);
                    person = Some(now);
                }
                Err(refused) => return Err(Box::new(refused_by_panel(refused))),
            }
        }
        request.internals.is_fe_request = true;
    }
    request.meta_for_the_panel_only();
    Ok(person)
}

/// The account a request is for is known. A person of the panel reaches its own account and no other, but for the root user
/// ([`crate::sites::reach`]) : for the APIs of another account of the installation it is a caller like any.
pub(crate) fn is_for(request: &mut ApiRequest, person: Option<PersonNow>, account: Option<ObjectId>) {
    if person.is_some_and(|person| !person.reaches(account)) {
        request.internals.is_fe_request = false;
        request.meta_for_the_panel_only();
    }
}

/// What a refused token of the admin panel is answered : 401 and the error alone, not in an envelope
/// (`sendUnauthorizedResponse`); a refresh token and a person who is not there any more as what their checks throw.
fn refused_by_panel(refused: crate::sites::PersonRefused) -> Done {
    use crate::sites::PersonRefused;
    match refused {
        PersonRefused::Text(text) => refused_with(status::UNAUTHORIZED, text),
        PersonRefused::Refresh => early_answer(Thrown::Errors(vec![
            doc! { "code": status::BAD_REQUEST, "message": "Refresh token can not be used for authorization." },
        ])),
        PersonRefused::Gone => {
            let message = "Cannot read properties of null (reading 'password')";
            early_answer(Thrown::Exception(Box::new(crate::error::Exception {
                message: message.to_owned(),
                stack: Some(format!("TypeError: {message}")),
                fields: Document::new(),
            })))
        }
    }
}

/// The refusal of a token of the admin panel : the status, and the error alone, not in an envelope.
fn refused_with(code: i32, text: &str) -> Done {
    let mut done = Done::early(doc! { "success": false, "errors": [{ "code": code, "message": text }] });
    done.by_code = ByCode {
        content_type: Some("application/json".to_owned()),
        status: Some(Bson::Int32(code)),
        headers: Vec::new(),
    };
    done
}

/// Finds out what the request is about and checks who sends it.
pub async fn fill(app: &Arc<App>, request: &mut ApiRequest, kind: InstanceApi) -> Filled {
    // The `authorization` header is the one of the admin panel.
    let person = match admin_panel(app, request).await {
        Ok(person) => person,
        Err(refused) => return Filled::Answered(refused),
    };
    // A call the code of a run of the admin panel made belongs to the run.
    request.internals.code_exec_id = code_run_of(request);

    let instance_name = request.param("instanceName").unwrap_or_default().to_owned();
    let api_path = request.param("apiPath").unwrap_or_default().to_owned();
    let database = request.param("database").unwrap_or_default().to_owned();
    let table = request.param("collection").unwrap_or_default().to_owned();
    request.params.insert("reqMethod", request.method.to_uppercase());

    let names = Names { api_path: &api_path, instance: &instance_name, database: &database, collection: &table };
    let context = match context::resolve_kept(app, names, kind).await {
        Ok(context) => context,
        Err(thrown) => return Filled::Answered(Box::new(early_answer(thrown))),
    };

    let Some(user) = context.user.clone() else {
        let message = message_with("AM_00099", &[("value", &api_path)]);
        return Filled::Answered(Box::new(early_answer(Thrown::bad_request(message))));
    };
    is_for(request, person, user.get_object_id("_id").ok());
    if let Err(thrown) = check_allowed_origin(request, &user) {
        return Filled::Answered(Box::new(early_answer(thrown)));
    }
    let Some(instance) = context.instance.clone() else {
        let message = message_with("AM_00031", &[("instanceName", &instance_name)]);
        return Filled::Answered(Box::new(early_answer(Thrown::bad_request(message))));
    };
    let Some(engine) = app.engines.of_instance(&instance).cloned() else {
        return Filled::NotDone("instance of an unknown kind");
    };
    // The database keeps the name the caller gave it (`dbEnvironment`) next to its real one (`dbUser`).
    let mut base_params = request.params.clone();
    base_params.insert("dbEnvironment", database.clone());
    base_params.insert("dbUser", context.db_user.clone());
    base_params.remove("database");
    base_params.insert("collection", context.collection.clone());

    if kind.schema && context.schema.is_none() {
        let message = message_with("AM_00056", &[("collectionName", &context.collection)]);
        return Filled::Answered(Box::new(early_answer(Thrown::bad_request(message))));
    }
    let Some(api) = context.api.clone() else { return Filled::NotDone("API which is not described") };
    let hooks = super::hooks::Hooks {
        instance: context.instance_hooks.clone(),
        database: context.database_hooks.clone(),
        collection: context.collection_hooks.clone(),
        api: context.api_hooks.clone(),
        row_owner: context.row_owner.clone(),
        own_rows: None,
        server_writes: context.server_writes.clone(),
        spelling: context.spelling.clone(),
    };
    let truthy = |name: &str| context.api_settings.get(name).is_some_and(is_truthy);
    // The answers of the API are kept for a while : also the ones of a call API Maker makes itself. Rows as they
    // arrive are never kept, and are not looked for among what was kept : a request of rows as they arrive asks what a
    // query of rows asks, and would be answered with what was kept of that query, in the form of that answer.
    let streams = matches!(kind.kind, InstanceApiKind::GetAllStream | InstanceApiKind::QueryStream);
    let keeps_answers = truthy("enableCaching") && !streams;
    if keeps_answers && let Some(what) = app.answers.unavailable() {
        return Filled::NotDone(what);
    }
    // An API which only takes what was sent encrypted. A call API Maker makes itself sends nothing that way.
    let only_encrypted = truthy("acceptOnlyEncryptedData") && !request.internals.is_internal_api_call;
    let triggers = match needs_more(app, &context, &user, &api.id, request).await {
        Ok(Needed::Ready { events }) => events,
        Ok(Needed::NotDone(what)) => return Filled::NotDone(what),
        Err(thrown) => return Filled::Answered(Box::new(early_answer(thrown))),
    };
    // The data of an event an API triggers is the answer of the API : rows which are sent while they are read
    // are no such answer here yet.
    if !triggers.is_empty() && matches!(kind.kind, InstanceApiKind::GetAllStream | InstanceApiKind::QueryStream) {
        return Filled::NotDone("events of rows as they arrive");
    }

    let request_id = request.request_id.clone();
    let key = cycle::instance_api_key(&api_path, &instance_name, &database, &context.collection, &api.id);
    if let Err(thrown) = app.cycles.enter(&request.cycle_id(), &key) {
        return Filled::Answered(Box::new(early_answer(thrown)));
    }

    let mut am = Box::new(AmData {
        common: Common {
            api_category: ApiCategory::Instances,
            secret: context.secret.clone(),
            internals: request.internals.clone(),
            meta: doc! { "executionTime": "0ms", "executionTimeMS": 0 },
            is_having_meta_header: request.header_is_true(header::META),
            base_params,
            user,
            api_access_type: api.access_type,
            api,
            api_user: None,
            api_settings: Arc::clone(&context.api_settings),
            is_caching_enabled: keeps_answers,
            making: None,
            request_time: request.request_time,
            request_id,
            auth: Document::new(),
            db_query_execution_time_ms: 0,
            wrote: false,
            rows: crate::instance::written::Rows::default(),
            is_told: false,
            hooks,
            code: super::hooks::Coded { tracked: key, ..super::hooks::Coded::default() },
            functions: crate::functions::Place::of(request.there.clone()),
        },
        kind,
        schema: context.schema.clone(),
        instance,
        engine,
        deep_errors: Vec::new(),
        to_caller: false,
        to_code: false,
        rendered: None,
        fills: crate::instance::fills::Fills::default(),
    });
    am.common.code.triggers = triggers;
    // The clients of the web socket event of the API are told once it answered (`getBasicEventObject`).
    if context.ws_event.is_some() {
        am.common.code.ws_event = Some(crate::ws::keys::Event {
            kind: "INSTANCES".to_owned(),
            api_name: am.common.api.id.clone(),
            instance: am.instance.get_str("name").unwrap_or_default().to_owned(),
            database: am.common.base_param("dbEnvironment").to_owned(),
            table: am.common.base_param("collection").to_owned(),
        });
    }
    // A request which leaves an entry in the logs of its account keeps its query for it. Rows which are sent while
    // they are read leave no entry : api_maker_be writes none for them either (`StreamUtils.endResponse`).
    if !request.internals.is_internal_api_call && crate::logs::profile_of(app, &am.common).await.is_some() {
        use crate::consts::InstanceApiKind as K;
        am.common.code.keeps_query = !matches!(kind.kind, K::GetAllStream | K::QueryStream);
    }

    // The agent of a sandbox answers with the databases its sandbox reaches : a request for another one is left to
    // its server, before anything is done for it.
    if app.agent.is_some() && !crate::agent::reaches(app, &am).await {
        super::leave_cycle(app, &am);
        return Filled::NotDone(crate::agent::NOT_REACHED);
    }

    let checked = match access::check(app, request, &mut am.common).await {
        // What the caller sent encrypted is read once the caller was checked : the request goes on with it.
        Ok(access::Checked::Allowed) => {
            crate::payload::read(app, request, &am.common, only_encrypted).map(|()| access::Checked::Allowed)
        }
        other => other,
    };
    match checked {
        Ok(access::Checked::Allowed) => {
            // The rows of this call are for another answer, which is to be kept : how often their table was changed until
            // now is noted with it, before one of them is read.
            let above = am.common.internals.made_of.clone();
            if kind.modifies_data() {
                super::written::begins(app, &am);
            }
            // Code which went elsewhere on its connection, or left settings there, reads what others do not, and so do the
            // hooks of the APIs it calls : it is given nothing which was kept for them, and nobody is given its answer.
            if crate::engine::is_away(|| am.common.internals.sender)
                && (am.engine.settings_tell_the_rows() || runs_hooks(&am.common))
            {
                am.common.is_caching_enabled = false;
            }
            if !am.common.is_caching_enabled {
                if let Some(above) = &above {
                    app.answers.note(&cache::counters_of_table(app, &am), above).await;
                }
                return Filled::Ready(am);
            }
            // An API which writes has no answer of its own to keep : what is kept for its table is dropped once it
            // sent a write, whether the write worked or not (`write::drop_kept_answers`). Dropped before it runs
            // too, as the Node.js backend has it, it took a pass over every key of Redis more, and changed nothing.
            if kind.modifies_data() {
                return Filled::Ready(am);
            }
            // What was kept for this request is the answer, unless the caller wants it made anew.
            let (anew, wide) = (cache::resets(request, false), may_hold_others(request, &am));
            // The admin panel is given the rows of closed tables too (`deep`) : an answer which may hold some is kept for the panel
            // only. When the panel wants it made anew, it is made anew for everybody.
            let for_the_panel = wide && am.common.internals.is_fe_request;
            let kept_under = cache::key_of_table(app, &am, request, for_the_panel);
            if for_the_panel && anew {
                let of_everybody = cache::key_of_table(app, &am, request, false);
                drop(app.answers.look_up_for(of_everybody, true, true, None).await);
            }
            match app.answers.look_up_for(kept_under, anew, wide, above.as_ref()).await {
                cache::Looked::Kept(kept) => {
                    super::leave_cycle(app, &am);
                    let mut done = Done::kept(kept, am.common.request_id.clone());
                    done.events = crate::system::events::Trigger::of(&am.common, || {
                        Some(super::hooks::request_info(request, &am.common))
                    });
                    done.log = crate::logs::begin(app, request, &am.common, Some(&am), false).await;
                    return Filled::Answered(Box::new(done));
                }
                cache::Looked::Nothing(making) => {
                    am.common.making = Some(making);
                    super::written::meets(app, &am).await;
                }
            }
            Filled::Ready(am)
        }
        Ok(access::Checked::NotDone(what)) => {
            super::leave_cycle(app, &am);
            Filled::NotDone(what)
        }
        Err(thrown) => {
            tracing::debug!(
                url = %request.url,
                skips_access = request.internals.skip_api_access_check,
                internal = request.internals.is_internal_api_call,
                from_user = ?request.internals.is_api_request_from_user,
                body = %request.body,
                access = ?am.common.api_access_type,
                ?thrown,
                "a request for a table is refused"
            );
            let mut envelope = response::thrown(thrown, Failed::EARLY);
            envelope.remove("logs");
            super::leave_cycle(app, &am);
            // A caller who is refused leaves an entry in the logs too : without what its API would have read.
            let log = crate::logs::begin(app, request, &am.common, Some(&am), false).await;
            Filled::Answered(Box::new(Done {
                envelope,
                raw: None,
                with_meta: am.common.is_having_meta_header,
                request_id: Some(am.common.request_id.clone()),
                code_exec_id: None,
                kept: None,
                making: None,
                wrote: false,
                by_code: ByCode::default(),
                log,
                events: None,
                ws: crate::ws::Tell::of(&am.common),
                rendered: None,
                fills: crate::instance::fills::Fills::default(),
            }))
        }
    }
}

/// Whether code of the account runs with an API : its hooks.
pub(crate) fn runs_hooks(am: &Common) -> bool {
    am.hooks.any() && !am.internals.skip_hook_execution
}

/// The answer for an error found before the request was understood : nothing of the account is used for it.
pub(crate) fn early_answer(thrown: Thrown) -> Done {
    let mut envelope = match thrown {
        // Nothing says yet which kind of database the request is for : what was thrown is answered as it is.
        Thrown::Exception(exception) => {
            let mut error = Document::new();
            error.insert("stack", exception.stack.map_or(Bson::Undefined, Bson::String));
            error.insert("message", exception.message);
            error.extend(exception.fields);
            response::failure(vec![error], Failed::EARLY)
        }
        thrown => response::thrown(thrown, Failed::EARLY),
    };
    envelope.remove("logs");
    Done::early(envelope)
}

/// A request sent by a page of another origin is refused when the account allows only some origins.
pub(crate) fn check_allowed_origin(request: &ApiRequest, user: &Document) -> Outcome<()> {
    let origin = request.header(header::ORIGIN).unwrap_or_default();
    if origin_allowed(origin, user) {
        return Ok(());
    }
    Err(Thrown::forbidden(format!(
        "Cross-Origin Request Blocked: The Same Origin Policy disallows reading the remote resource at {origin}"
    )))
}

/// Whether the account lets a request of a page of this origin through : no origin, an account which names no
/// origins, or one of the origins it names.
pub(crate) fn origin_allowed(origin: &str, user: &Document) -> bool {
    if origin.is_empty() {
        return true;
    }
    let allowed = user.get_document("settings").ok().and_then(|settings| settings.get_array("allowedOrigins").ok());
    let Some(allowed) = allowed.filter(|allowed| !allowed.is_empty()) else { return true };
    allowed.iter().any(|item| item.as_str() == Some(origin))
}

/// What a request needs of its account besides its API.
pub(crate) enum Needed {
    /// Something which is not done here yet.
    NotDone(&'static str),
    /// What the request goes on with.
    Ready {
        /// The events the API triggers once it answered : none, most of the time.
        events: Vec<Arc<Document>>,
    },
}

/// What the request needs of the account : the events the API triggers.
async fn needs_more(
    app: &App,
    context: &context::Context,
    user: &Document,
    api_id: &str,
    request: &ApiRequest,
) -> Outcome<Needed> {
    let instance_name =
        context.instance.as_ref().and_then(|instance| instance.get_str("name").ok()).unwrap_or_default();
    let triggers = [
        ("triggerOnApis.apiCategory", Is::Text("INSTANCES")),
        ("triggerOnApis.collectionName", Is::Text(&context.collection)),
        ("triggerOnApis.databaseName", Is::Text(request.param("database").unwrap_or_default())),
        ("triggerOnApis.instanceApiName", Is::Text(api_id)),
        ("triggerOnApis.instanceName", Is::Text(instance_name)),
    ];
    needs_more_of(app, user, &triggers).await
}

/// The id of the run of code from the admin panel a request belongs to (`getCodeExecIdOfRun`) : the run the request
/// itself opened, or for a call the code of a run made, the one its `x-am-code-exec-id` names. A header a client
/// sends does not add its calls to a run.
#[must_use]
pub(crate) fn code_run_of(request: &ApiRequest) -> Option<String> {
    if let Some(run) = request.internals.code_exec_id.as_ref().filter(|run| !run.is_empty()) {
        return Some(run.clone());
    }
    let named = request.header(header::CODE_EXEC_ID).filter(|run| !run.is_empty())?;
    (request.internals.is_api_request_from_user == Some(false)).then(|| named.to_owned())
}

/// [`needs_more`] for any kind of API : `triggers` names the API in the words of the events which are triggered
/// by it, `run` the run of code from the admin panel the request belongs to.
pub(crate) async fn needs_more_of(app: &App, user: &Document, triggers: &[(&str, Is<'_>)]) -> Outcome<Needed> {
    let Ok(user_id) = user.get_object_id("_id") else { return Ok(Needed::NotDone("account without an id")) };
    let events = triggered_by(app, user_id, triggers).await?;
    Ok(Needed::Ready { events: events.to_vec() })
}

/// The events of the account `user` an API triggers once it answered : `triggers` names the API in the words of the
/// events which are triggered by it, in the order of these. None, most of the time.
///
/// # Errors
///
/// When MongoDB fails.
pub(crate) async fn triggered_by(
    app: &App,
    user: bson::oid::ObjectId,
    triggers: &[(&str, Is<'_>)],
) -> Outcome<Arc<[Arc<Document>]>> {
    let mut fields = Vec::with_capacity(triggers.len() + 3);
    fields.extend([("active", Is::Flag(true)), ("isAutomaticallyTriggerOnApiHit", Is::Flag(true))]);
    fields.extend_from_slice(triggers);
    fields.push(("user", Is::Id(user)));
    app.find_by(collection::EVENTS, &fields).await
}

/// Whether a question asks for an answer which may hold rows of other tables : it follows references (`deep`), it looks for
/// rows by the columns of another table, its stages read what they like, and so does the code of its hooks.
fn may_hold_others(request: &ApiRequest, am: &AmData) -> bool {
    // (`{ town: { name: "x" } }` is one, `{ amount: { $gt: 5 } }` is none.)
    let is_of_another =
        |value: &Bson| value.as_document().and_then(|of| of.keys().next()).is_some_and(|first| !first.starts_with('$'));
    let by_another = |find: &Bson| {
        find.as_document().is_some_and(|find| find.iter().any(|(key, value)| key.contains('.') || is_of_another(value)))
    };
    let asks = |of: &Bson| {
        of.as_document().is_some_and(|of| of.contains_key("deep") || of.get("find").is_some_and(by_another))
    };
    // (The rows of a table whose settings say that they hang on the rows of another one go by that one.)
    am.kind.kind == InstanceApiKind::Aggregate
        || am.common.hooks.any()
        || am.common.hooks.row_owner.is_some()
        || asks(&request.query)
        || asks(&request.body)
}
