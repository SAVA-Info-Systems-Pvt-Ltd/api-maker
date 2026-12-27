//! The recorded changes made on this installation : `g.sys.system.applyRecordedChanges` of a migration script.
//!
//! The changes run in their order, and the script is safe to run again and again : before a change runs, what it
//! makes, renames or removes is looked for on this server ([`super::state`], the catalog `getTableMeta` reads), and
//! each of its statements is decided ([`super::plan`]) :
//!
//! - What a change makes and is there already (a table, a column, an index, a schema, a database) is left as it is :
//!   its statement does not run, made before or not. A change none of whose statements has to run is
//!   `ALREADY_APPLIED` ; one this server never made is then noted as found here.
//! - What a change made before (when it was recorded here, by an earlier run, or taken as made by a person) and is
//!   not there any more is made again : a table removed by hand comes back with what the changes after it did to it,
//!   a column or an index removed by hand comes back. Unless a later change of the list removes it : the list says
//!   what the server ends with.
//! - What a change removes is removed once : a table which came back after its removal ran here stays.
//! - Any other statement (it writes rows, changes a type, adds a key) runs once on a server, as the notes say : again
//!   only for a table this run made again.
//!
//! The first change which fails stops the ones after it, which run on the next run. What became of each is noted in
//! [`super::RUNS`], and said back : one result per change.
//!
//! A change of a table runs the statements it holds (an `ALTER TABLE` of several parts with the parts which have to
//! run only), in the database of the change. A change of a database is written again into statements, the way the
//! designer writes them. A change of an index is made the way `createIndexes` makes one : an index which
//! is there already is left as it is.
//!
//! A change which failed half way on a database which commits each statement by itself (MySQL, MariaDB) starts
//! again from the statement which failed : the ones before it are made already.

use std::collections::HashMap;
use std::sync::Arc;

use am_value::js::value::{is_truthy, to_text};
use bson::oid::ObjectId;
use bson::{Bson, Document, doc};

use am_ddl::Kind;

use super::effects::{self, Read};
use super::plan::{self, Act, DatabaseKey, Place, Remade, Skip, Spot, Verdict};
use super::record::{self, is_made};
use super::state::{Live, Placed};
use super::{Operation, how, normalized, problem_of, statements_of, status, text_of};
use crate::app::App;
use crate::engine::script::{Ran, Report, RunOptions, Statement};
use crate::error::Thrown;

/// What a migration script asks : `{ changes, dryRun, script }`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Asked {
    /// The changes, in their order.
    pub changes: Vec<Document>,
    /// Only say what would run : nothing runs, nothing is noted.
    pub dry_run: bool,
    /// The name of the script, for the notes.
    pub script: String,
}

impl Asked {
    /// What the code gave the call : one object, or the list of changes alone.
    ///
    /// # Errors
    ///
    /// Changes which are none, every one of them said : nothing runs then.
    pub fn of(given: &Bson) -> Result<Self, Thrown> {
        let (changes, dry_run, script) = match given {
            Bson::Document(asked) => (
                asked.get("changes").cloned().unwrap_or(Bson::Undefined),
                asked.get("dryRun").is_some_and(is_truthy),
                text_of(asked, "script"),
            ),
            Bson::Array(_) => (given.clone(), false, String::new()),
            _ => (Bson::Undefined, false, String::new()),
        };
        let Bson::Array(items) = changes else {
            return Err(refused("applyRecordedChanges takes { changes : [...] } : the list of the recorded changes."));
        };
        let mut problems = Vec::new();
        let mut ids = std::collections::HashSet::new();
        let mut found = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            if let Some(problem) = problem_of(item) {
                problems.push(format!("change {} : {problem}", index + 1));
                continue;
            }
            let Bson::Document(change) = item else { continue };
            let id = text_of(change, "id");
            if !ids.insert(id.clone()) {
                problems.push(format!("change {} : the id \"{id}\" is given twice", index + 1));
                continue;
            }
            // A statement the script wrote between backticks comes with the indentation of its code.
            found.push(normalized(change));
        }
        if !problems.is_empty() {
            return Err(refused(format!("Nothing ran, some recorded changes can not run : {}.", problems.join(" ; "))));
        }
        Ok(Self { changes: found, dry_run, script })
    }
}

/// An error of the call, as code is told it.
fn refused(message: impl Into<String>) -> Thrown {
    Thrown::Errors(vec![doc! { "code": crate::consts::status::BAD_REQUEST, "message": message.into() }])
}

/// The result of a change, as the code is given it (`IRecordedChangeResult`).
fn result_of(change: &Document, state: &str, millis: f64, statements: usize, message: Option<&str>) -> Document {
    let mut result = doc! {
        "id": text_of(change, "id"),
        "operation": text_of(change, "operation"),
        "summary": text_of(change, "summary"),
        "instance": text_of(change, "instance"),
        "database": text_of(change, "database"),
        "table": text_of(change, "table"),
        "status": state,
        "statements": i64::try_from(statements).unwrap_or(i64::MAX),
        "executionTimeMS": am_value::json5::number_value(millis),
    };
    if let Some(message) = message {
        result.insert("message", message);
    }
    result
}

/// Makes the changes in their order, as this server needs them : one result per change. A change which fails stops
/// the ones after it ; the results then say which.
///
/// # Errors
///
/// When the notes of this installation can not be read : nothing ran then.
pub async fn apply(
    app: &Arc<App>,
    user: &Arc<Document>,
    asked: &Asked,
    logs: &mut Vec<String>,
) -> Result<Vec<Document>, Thrown> {
    let user_id = user.get_object_id("_id").map_err(|_| Thrown::exception("The account has no id."))?;
    let ids: Vec<String> = asked.changes.iter().map(|change| text_of(change, "id")).collect();
    let runs = record::runs_of(app, user_id, &ids).await?;
    let planned = crate::boxed(plans_of(app, user_id, &asked.changes)).await;
    // Every act of the list in its order : what comes after an act says what becomes of what it makes.
    let mut starts = Vec::with_capacity(planned.len());
    let mut acts: Vec<&Act> = Vec::new();
    for plan in &planned {
        starts.push(acts.len());
        acts.extend(plan.acts.iter().flatten());
    }
    let mut live = Live::new(app, user);
    let mut remade = Remade::default();
    let mut results = Vec::with_capacity(asked.changes.len());
    let mut failed = false;
    for (at, (change, plan)) in asked.changes.iter().zip(&planned).enumerate() {
        let id = text_of(change, "id");
        let run = runs.get(&id);
        let noted = is_made(run);
        if failed {
            results.push(result_of(change, status::NOT_RUN, 0.0, 0, None));
            continue;
        }
        let from = run
            .filter(|run| run.get_str("status").ok() == Some(status::FAILED))
            .and_then(|run| run.get("statementsRan"))
            .map_or(0, |ran| usize::try_from(am_value::js::value::to_number(ran) as i64).unwrap_or(0));
        let started = std::time::Instant::now();
        let turn = Turn { change, plan, noted, from, dry_run: asked.dry_run, first: starts[at], acts: &acts };
        let settled = crate::boxed(settle(app, user, &turn, &mut live, &mut remade)).await;
        let millis = (started.elapsed().as_secs_f64() * 100_000.0).round() / 100.0;
        let at = bson::DateTime::now();
        let summary = text_of(change, "summary");
        match settled {
            Settled::Already { message, found } => {
                if found && !asked.dry_run {
                    record::note(app, user_id, change, &asked.script, how::FOUND, status::APPLIED, millis, None, at)
                        .await;
                    let said = message.as_deref().map(|message| format!(" : {message}")).unwrap_or_default();
                    logs.push(format!("[recorded change] {} {id} : {summary}{said}", status::ALREADY_APPLIED));
                }
                results.push(result_of(change, status::ALREADY_APPLIED, 0.0, 0, message.as_deref()));
            }
            Settled::Pending { message } => {
                let message = message.or_else(|| {
                    run.and_then(|run| run.get_str("error").ok()).map(|error| format!("It failed last time : {error}"))
                });
                results.push(result_of(change, status::PENDING, 0.0, 0, message.as_deref()));
            }
            Settled::Made { statements, message } => {
                record::note(app, user_id, change, &asked.script, how::RUN, status::APPLIED, millis, None, at).await;
                let said = message.as_deref().map(|message| format!(" : {message}")).unwrap_or_default();
                logs.push(format!("[recorded change] {} {id} : {summary} ({millis} ms){said}", status::APPLIED));
                results.push(result_of(change, status::APPLIED, millis, statements, message.as_deref()));
            }
            Settled::Failed(Failure { message, ran, done }) => {
                failed = true;
                let error = Some((message.as_str(), ran));
                record::note(app, user_id, change, &asked.script, how::RUN, status::FAILED, millis, error, at).await;
                logs.push(format!("[recorded change] {} {id} : {summary} : {message}", status::FAILED));
                results.push(result_of(change, status::FAILED, millis, done, Some(&message)));
            }
        }
    }
    Ok(results)
}

/// A change as a run reads it before anything runs : where it works on this server, and what it does.
#[derive(Debug)]
struct Planned {
    /// The instance of this server, or why the change can not run here.
    placed: Result<Placed, String>,
    /// The database of the change, as this server names it.
    database: String,
    /// The statements of a change of a table, as they run here, each with what it does.
    steps: Vec<(Statement, Read)>,
    /// What each statement does (one act per part of an `ALTER TABLE` of several parts) ; a change of a database or
    /// of an index has one act of its own.
    acts: Vec<Vec<Act>>,
}

impl Planned {
    fn not_here(problem: String) -> Self {
        Self { placed: Err(problem), database: String::new(), steps: Vec::new(), acts: Vec::new() }
    }
}

/// The instance of a change on this server (with its kind), or why there is none.
type Found = Result<(Arc<Document>, Kind), String>;

/// Where each change works on this server, and what each does. An instance is looked for once.
async fn plans_of(app: &Arc<App>, user_id: ObjectId, changes: &[Document]) -> Vec<Planned> {
    let mut instances: HashMap<String, Found> = HashMap::new();
    let mut planned = Vec::with_capacity(changes.len());
    for change in changes {
        let key = text_of(change, "instance");
        if !instances.contains_key(&key) {
            let found = instance_of(app, user_id, change).await.map_err(|failure| failure.message);
            instances.insert(key.clone(), found);
        }
        let found = instances.get(&key).cloned().unwrap_or_else(|| Err("The instance was not looked for.".to_owned()));
        planned.push(plan_of(change, found));
    }
    planned
}

/// Where a change works on this server, and what it does.
fn plan_of(change: &Document, found: Found) -> Planned {
    let (instance, kind) = match found {
        Ok(found) => found,
        Err(problem) => return Planned::not_here(problem),
    };
    let instance_name = instance.get_str("name").unwrap_or_default().to_owned();
    let place = Place { instance: instance_name, kind };
    let database = text_of(change, "database");
    let Some(operation) = Operation::of(&text_of(change, "operation")) else {
        return Planned::not_here("The change says no operation the recorder knows.".to_owned());
    };
    let (steps, acts) = if operation.has_statements() {
        let statements = match runnable(kind, change) {
            Ok(statements) => statements,
            Err(failure) => return Planned::not_here(failure.message),
        };
        let steps: Vec<(Statement, Read)> = statements
            .into_iter()
            .map(|statement| {
                let read = match &statement {
                    Statement::Sql(text) => effects::of_sql(kind, text),
                    Statement::Command(command) => effects::of_command(command),
                };
                (statement, read)
            })
            .collect();
        let acts = steps
            .iter()
            .map(|(_, read)| read.effects.iter().map(|effect| Act::of(&place, &database, effect)).collect())
            .collect();
        (steps, acts)
    } else {
        let named = |key: &str| change.get_document(key).map(|design| text_of(design, "name")).unwrap_or_default();
        let act = match operation {
            Operation::CreateDatabase => Act::MakeDatabase(DatabaseKey::of(&place, &named("design"))),
            Operation::AlterDatabase => {
                let (was, will) = (named("original"), named("design"));
                if was == will {
                    Act::ChangeDatabase(DatabaseKey::of(&place, &was))
                } else {
                    Act::RenameDatabase(DatabaseKey::of(&place, &was), DatabaseKey::of(&place, &will))
                }
            }
            Operation::DropDatabase => Act::RemoveDatabase(DatabaseKey::of(&place, &database)),
            _ => {
                let definition = definition_of(change);
                let table = Some(text_of(&definition, "collection"))
                    .filter(|table| !table.is_empty())
                    .unwrap_or_else(|| text_of(&definition, "table"));
                let spot = Spot::of_change(&place, &text_of(&definition, "database"), &table);
                let name = place.fold(&text_of(&definition, "name"));
                match operation {
                    Operation::DropIndex => Act::RemoveIndex(Some(spot), name),
                    _ if name.is_empty() => Act::Change(spot),
                    _ => Act::MakeIndex(spot, name),
                }
            }
        };
        (Vec::new(), vec![vec![act]])
    };
    Planned { placed: Ok(Placed { place, instance }), database, steps, acts }
}

/// A change at its turn in a run.
struct Turn<'a> {
    change: &'a Document,
    plan: &'a Planned,
    /// The server made it before.
    noted: bool,
    /// The statements an earlier run which failed half way made : the run starts after them.
    from: usize,
    dry_run: bool,
    /// Where its acts start in `acts`.
    first: usize,
    /// Every act of the list, in its order.
    acts: &'a [&'a Act],
}

/// What became of a change at its turn.
#[derive(Debug)]
enum Settled {
    /// Nothing had to run. `found` : the server never made it, and has what it makes : it is noted as made here.
    Already { message: Option<String>, found: bool },
    /// A run which only looks : something would run.
    Pending { message: Option<String> },
    /// It ran : how many statements, and why it ran again for a change made before.
    Made { statements: usize, message: Option<String> },
    /// It failed.
    Failed(Failure),
}

/// What a run decided for the statements of a change.
#[derive(Debug, Default)]
struct Decided {
    /// Per statement (from the first which runs this time) : the parts which run.
    kept: Vec<Vec<usize>>,
    /// Why what a change made before runs again.
    again: Vec<String>,
    /// What is there already, for a change this server never made.
    there: Vec<String>,
    /// What could not be read.
    unchecked: Vec<String>,
}

impl Decided {
    fn note(&mut self, verdict: &Verdict) {
        let push = |list: &mut Vec<String>, said: &str| {
            if !list.iter().any(|known| known == said) {
                list.push(said.to_owned());
            }
        };
        match verdict {
            Verdict::Run(Some(why)) => push(&mut self.again, why),
            Verdict::Skip(Skip::There(what)) => push(&mut self.there, what),
            Verdict::Skip(Skip::Unchecked(why)) => push(&mut self.unchecked, why),
            _ => {}
        }
    }

    fn runs(&self) -> bool {
        self.kept.iter().any(|parts| !parts.is_empty())
    }

    /// What the person is told, for a change made before or not.
    fn message(&self, noted: bool) -> Option<String> {
        let mut said = Vec::new();
        if !self.again.is_empty() {
            said.push(format!("Made again : {}.", self.again.join(" ; ")));
        }
        if !noted && !self.there.is_empty() {
            let left = if self.runs() { "Left as it is, there already" } else { "Already there on this server" };
            said.push(format!("{left} : {}.", self.there.join(" ; ")));
        }
        if !self.unchecked.is_empty() {
            said.push(format!("Not checked on this server : {}.", self.unchecked.join(" ; ")));
        }
        (!said.is_empty()).then(|| said.join(" "))
    }
}

/// Decides and makes a change at its turn.
async fn settle(
    app: &Arc<App>,
    user: &Arc<Document>,
    turn: &Turn<'_>,
    live: &mut Live<'_>,
    remade: &mut Remade,
) -> Settled {
    let placed = match &turn.plan.placed {
        Ok(placed) => placed,
        // What can not run here was made before (its note says so) : taken as made.
        Err(problem) if turn.noted => {
            return Settled::Already { message: Some(format!("Not checked on this server : {problem}")), found: false };
        }
        Err(problem) => return Settled::Failed(Failure::said(problem.clone())),
    };
    let mut decided = Decided::default();
    let mut ran: Vec<&Act> = Vec::new();
    let mut position = turn.first;
    for (step, acts) in turn.plan.acts.iter().enumerate() {
        let mut kept = Vec::new();
        for (part, act) in acts.iter().enumerate() {
            let later = &turn.acts[(position + 1).min(turn.acts.len())..];
            position += 1;
            if step < turn.from {
                continue;
            }
            live.look(placed, &[act], later).await;
            let verdict = plan::decide(act, turn.noted, &live.known, remade, later);
            decided.note(&verdict);
            if matches!(verdict, Verdict::Run(_)) {
                live.known.after(act);
                remade.after(act);
                ran.push(act);
                kept.push(part);
            }
        }
        if step >= turn.from {
            decided.kept.push(kept);
        }
    }
    let message = decided.message(turn.noted);
    if !decided.runs() {
        return Settled::Already { message, found: !turn.noted };
    }
    if turn.dry_run {
        return Settled::Pending { message };
    }
    let made = match operation_of(turn.change) {
        Some(operation) if operation.has_statements() => {
            crate::boxed(make_statements(app, user, turn, placed, &decided)).await
        }
        Some(Operation::CreateIndex) => make_index(app, user, turn.change).await.map(|made| (made, true)),
        Some(Operation::DropIndex) => drop_index(app, user, turn.change).await.map(|made| (made, true)),
        Some(_) => crate::boxed(make_database(app, user, turn.change, placed)).await.map(|made| (made, false)),
        None => Err(Failure::said("The change says no operation the recorder knows.")),
    };
    // What ran is read again by the changes after this one.
    for act in &ran {
        for spot in act.tables() {
            live.known.forget(&spot.key);
            if placed.place.kind == Kind::MongoDb {
                live.forget_collections(&placed.place, &spot.database);
            }
        }
        match act {
            Act::MakeSchema(schema) | Act::RemoveSchema(schema) => {
                live.known.schemas.remove(schema);
            }
            Act::MakeDatabase(_) | Act::RemoveDatabase(_) | Act::RenameDatabase(..) | Act::ChangeDatabase(_) => {
                live.forget_databases(&placed.place);
            }
            _ => {}
        }
    }
    match made {
        // An index there already (by its fields) : nothing was made.
        Ok((0, true)) => Settled::Already { message, found: !turn.noted },
        Ok((statements, _)) => Settled::Made { statements, message },
        Err(failure) => Settled::Failed(failure),
    }
}

/// The operation of a change.
fn operation_of(change: &Document) -> Option<Operation> {
    Operation::of(&text_of(change, "operation"))
}

/// Runs the statements of a change of a table which were decided : how many ran (and that something was made).
async fn make_statements(
    app: &Arc<App>,
    user: &Arc<Document>,
    turn: &Turn<'_>,
    placed: &Placed,
    decided: &Decided,
) -> Result<(usize, bool), Failure> {
    let mut statements = Vec::new();
    // The number of each statement which runs, in the change.
    let mut numbering = Vec::new();
    for (offset, kept) in decided.kept.iter().enumerate() {
        let step = turn.from + offset;
        let Some((statement, read)) = turn.plan.steps.get(step) else { continue };
        if kept.is_empty() {
            continue;
        }
        let whole = kept.len() == read.effects.len();
        let written = match (statement, &read.parts) {
            (_, _) if whole => statement.clone(),
            (Statement::Sql(_), Some(parts)) => Statement::Sql(parts.written(kept)),
            (Statement::Command(command), _) => Statement::Command(effects::with_indexes(command, kept)),
            (Statement::Sql(_), None) => statement.clone(),
        };
        statements.push(written);
        numbering.push(step);
    }
    let database = &turn.plan.database;
    let table = text_of(turn.change, "table");
    let (am, engine) = crate::sites::instances::reach(app, user, Arc::clone(&placed.instance), database, &table)
        .await
        .map_err(|thrown| Failure::of(&thrown))?;
    let atomic =
        turn.change.get("atomic").is_some_and(is_truthy) && placed.place.kind.transactional_ddl() && turn.from == 0;
    let options = RunOptions { stop_on_error: true, atomic };
    let report = engine
        .catalog()
        .run_script(app, &am, database, &statements, options)
        .await
        .map_err(|thrown| Failure { message: crate::system::indexes::said(&thrown), ran: turn.from, done: 0 })?;
    ran_whole(&report, atomic, &numbering).map(|ran| (ran, true))
}

/// The error a failed run is thrown with, from its results : which change failed, what was made before it.
#[must_use]
pub fn failure_of(results: &[Document]) -> Option<Thrown> {
    let failed = results.iter().find(|result| result.get_str("status").ok() == Some(status::FAILED))?;
    let made = results.iter().filter(|result| result.get_str("status").ok() == Some(status::APPLIED)).count();
    let left = results.iter().filter(|result| result.get_str("status").ok() == Some(status::NOT_RUN)).count();
    let message = format!(
        "The recorded change {} ({}) failed : {}. {made} change{} made before it ; {left} left for the next run.",
        text_of(failed, "id"),
        text_of(failed, "summary"),
        text_of(failed, "message"),
        if made == 1 { " was" } else { "s were" },
    );
    let mut error = doc! { "code": crate::consts::status::INTERNAL_SERVER_ERROR, "message": message };
    error.insert("results", results.iter().cloned().map(Bson::Document).collect::<Vec<_>>());
    Some(Thrown::Errors(vec![error]))
}

/// Why a change failed : the words of the database, where the next run starts in its statements (the ones before
/// are made), and how many ran this time.
#[derive(Debug)]
struct Failure {
    message: String,
    ran: usize,
    done: usize,
}

impl Failure {
    fn of(thrown: &Thrown) -> Self {
        Self::said(crate::system::indexes::said(thrown))
    }

    fn said(message: impl Into<String>) -> Self {
        Self { message: message.into(), ran: 0, done: 0 }
    }
}

/// The instance of a change, active, and the kind of database it is.
async fn instance_of(app: &Arc<App>, user: ObjectId, change: &Document) -> Result<(Arc<Document>, Kind), Failure> {
    let plain = text_of(change, "instance");
    let found = crate::sites::instances::active_instance(app, &Bson::String(plain.clone()), user)
        .await
        .map_err(|thrown| Failure::of(&thrown))?;
    let Some(instance) = found else {
        return Err(Failure::said(format!(
            "There is no active instance named \"{plain}\" on this server : add it, or change \"instance\" of the change."
        )));
    };
    let type_name = instance.get_str("type").unwrap_or_default();
    let Some(kind) = Kind::of(type_name) else {
        return Err(Failure::said(format!(
            "The instance \"{plain}\" is of a kind the recorder does not change ({type_name})."
        )));
    };
    Ok((instance, kind))
}

/// Makes a change of a database (made, changed, removed), written again for the names of this server : how many
/// statements ran.
async fn make_database(
    app: &Arc<App>,
    user: &Arc<Document>,
    change: &Document,
    placed: &Placed,
) -> Result<usize, Failure> {
    let Some(operation) = Operation::of(&text_of(change, "operation")) else {
        return Err(Failure::said("The change says no operation the recorder knows."));
    };
    let (instance, kind) = (Arc::clone(&placed.instance), placed.place.kind);
    let every = |statements: &[Statement]| (0..statements.len()).collect::<Vec<usize>>();
    match operation {
        Operation::CreateDatabase => {
            let design = change.get_document("design").cloned().unwrap_or_default();
            let name = text_of(&design, "name");
            let first = app.settings.am.db.mongo.default_first_collection_name.clone();
            let made = am_ddl::database::generate(kind, &design, &first);
            if let Some(issue) = made.issues.iter().find(|issue| issue.is_error()) {
                return Err(Failure::said(issue.message.clone()));
            }
            // MongoDB makes a database with its first collection, in it ; the others make it from no database.
            let (database, statements) = if kind == Kind::MongoDb {
                let (read, _) = am_ddl::database::read(&design);
                let collection = am_ddl::database::first_collection(&read, &first);
                (name.clone(), vec![Statement::Command(doc! { "create": collection })])
            } else {
                (String::new(), made.statements.into_iter().map(Statement::Sql).collect())
            };
            let (am, engine) = crate::sites::instances::reach(app, user, instance, &database, "")
                .await
                .map_err(|thrown| Failure::of(&thrown))?;
            let options = RunOptions { stop_on_error: true, atomic: false };
            let report = engine
                .catalog()
                .run_script(app, &am, &database, &statements, options)
                .await
                .map_err(|thrown| Failure::of(&thrown))?;
            ran_whole(&report, false, &every(&statements))
        }
        Operation::AlterDatabase => {
            let original = change.get_document("original").cloned().unwrap_or_default();
            let design = change.get_document("design").cloned().unwrap_or_default();
            let (was, will) = (text_of(&original, "name"), text_of(&design, "name"));
            let (am, engine) = crate::sites::instances::reach(app, user, instance, &was, "")
                .await
                .map_err(|thrown| Failure::of(&thrown))?;
            let renamed = was != will;
            let tables = if renamed && matches!(kind, Kind::MySql | Kind::MariaDb | Kind::MongoDb) {
                engine.catalog().tables(app, &am, &was).await.map_err(|thrown| Failure::of(&thrown))?
            } else {
                Vec::new()
            };
            let altered = am_ddl::database::alter(kind, &original, &design, &tables);
            let made = &altered.generated;
            if let Some(issue) = made.issues.iter().find(|issue| issue.is_error()) {
                return Err(Failure::said(issue.message.clone()));
            }
            if made.statements.is_empty() {
                return Ok(0);
            }
            // PostgreSQL renames a database when nobody uses it : the connections of this server to it go first.
            if renamed && kind == Kind::PostgreSql {
                engine.retire();
            }
            let at = crate::sites::instances::designer::goes_outside(app, &am, kind, &was).await;
            let statements = statements_of_made(kind, made, &at)?;
            let report = engine
                .catalog()
                .run_script(app, &am, &at, &statements, RunOptions { stop_on_error: true, atomic: false })
                .await
                .map_err(|thrown| Failure::of(&thrown))?;
            let ran = ran_whole(&report, false, &every(&statements));
            if ran.is_ok() && renamed {
                engine.retire();
            }
            ran
        }
        Operation::DropDatabase => {
            let database = text_of(change, "database");
            let made = am_ddl::database::drop(kind, &database, change.get("force").is_some_and(is_truthy));
            if let Some(issue) = made.issues.iter().find(|issue| issue.is_error()) {
                return Err(Failure::said(issue.message.clone()));
            }
            let (am, engine) = crate::sites::instances::reach(app, user, instance, &database, "")
                .await
                .map_err(|thrown| Failure::of(&thrown))?;
            let at = crate::sites::instances::designer::goes_outside(app, &am, kind, &database).await;
            let statements = statements_of_made(kind, &made, &at)?;
            // The connections this server keeps open to the database go first : PostgreSQL removes no database a
            // connection is open to.
            engine.retire();
            let report = engine
                .catalog()
                .run_script(app, &am, &at, &statements, RunOptions { stop_on_error: true, atomic: false })
                .await
                .map_err(|thrown| Failure::of(&thrown))?;
            let ran = ran_whole(&report, false, &every(&statements));
            if ran.is_ok() {
                engine.retire();
            }
            ran
        }
        _ => Err(Failure::said("The change is no change of a database.")),
    }
}

/// How many statements of a report ran, when they all did ; else what failed, and where the next run starts (at
/// the one which failed ; at the first in a transaction : it took them back). `numbering` : the number of each
/// statement of the report in its change (a run leaves out the statements whose work is there).
fn ran_whole(report: &Report, atomic: bool, numbering: &[usize]) -> Result<usize, Failure> {
    let done = report.ran.iter().filter(|ran| matches!(ran, Ran::Done { .. })).count();
    if let Some(error) = report.first_error() {
        let message = error.get("message").map(to_text).unwrap_or_else(|| "The statement failed.".to_owned());
        let at = report.ran.iter().position(|ran| matches!(ran, Ran::Failed { .. })).unwrap_or(0);
        let number = numbering.get(at).copied().unwrap_or(at);
        return Err(Failure {
            message: format!("statement {} : {message}", number + 1),
            ran: if atomic { numbering.first().copied().unwrap_or(0) } else { number },
            done: if atomic { 0 } else { done },
        });
    }
    if report.transaction == Some(crate::engine::script::Transaction::RolledBack) {
        return Err(Failure::said("The transaction of the change was rolled back."));
    }
    Ok(done)
}

/// The statements of a change of a table, as they run here.
fn runnable(kind: Kind, change: &Document) -> Result<Vec<Statement>, Failure> {
    let texts = statements_of(change);
    if kind != Kind::MongoDb {
        return Ok(texts.into_iter().map(Statement::Sql).collect());
    }
    let mut statements = Vec::with_capacity(texts.len());
    for (at, text) in texts.iter().enumerate() {
        let read = am_ddl::mongo::parse(text)
            .map_err(|problem| Failure::said(format!("statement {} can not be read : {problem}", at + 1)))?;
        statements.extend(read.into_iter().map(|statement| Statement::Command(statement.command)));
    }
    Ok(statements)
}

/// The statements a design of a database made, as they run in `run_database` : a script of MongoDB may say `use` of
/// that database first, as the one which removes a database does.
fn statements_of_made(kind: Kind, made: &am_ddl::Generated, run_database: &str) -> Result<Vec<Statement>, Failure> {
    if kind == Kind::MongoDb {
        let read = am_ddl::mongo::parse_in(&made.script, run_database)
            .map_err(|problem| Failure::said(problem.to_string()))?;
        return Ok(read.into_iter().map(|statement| Statement::Command(statement.command)).collect());
    }
    Ok(made.statements.iter().cloned().map(Statement::Sql).collect())
}

/// The definition of the index of a change, in the words of `createIndexes` : its instance, its database and its
/// table are the ones of the change when the index does not name them.
fn definition_of(change: &Document) -> Document {
    let mut definition = change.get_document("index").cloned().unwrap_or_default();
    if text_of(&definition, "instance").is_empty() {
        definition.insert("instance", text_of(change, "instance"));
    }
    if text_of(&definition, "database").is_empty() {
        definition.insert("database", text_of(change, "database"));
    }
    if text_of(&definition, "collection").is_empty() && text_of(&definition, "table").is_empty() {
        definition.insert("collection", text_of(change, "table"));
    }
    definition
}

/// Makes the index of a change : an index of that name or of those very fields is left as it is.
async fn make_index(app: &Arc<App>, user: &Arc<Document>, change: &Document) -> Result<usize, Failure> {
    let user_id = user.get_object_id("_id").map_err(|_| Failure::said("The account has no id."))?;
    let mut definition = definition_of(change);
    definition.insert("operation", "CREATE");
    let mut am =
        crate::instance::context::of_account(app, Arc::clone(user)).await.map_err(|thrown| Failure::of(&thrown))?;
    let options = crate::system::indexes::Options::of_the_panel("MIGRATION_SCRIPT");
    let results = crate::system::indexes::apply_all(app, &mut am, user_id, &[definition], &options)
        .await
        .map_err(|thrown| Failure::of(&thrown))?;
    let result = results.into_iter().next().unwrap_or_default();
    match result.get_str("status").unwrap_or_default() {
        "CREATED" => Ok(1),
        "EXISTS" | "SKIPPED" => Ok(0),
        _ => Err(Failure::said(text_of(&result, "message"))),
    }
}

/// Removes the index of a change : an index which is not there is no failure, it is gone already.
async fn drop_index(app: &Arc<App>, user: &Arc<Document>, change: &Document) -> Result<usize, Failure> {
    let user_id = user.get_object_id("_id").map_err(|_| Failure::said("The account has no id."))?;
    let definition = definition_of(change);
    let name = text_of(&definition, "name");
    let am =
        crate::instance::context::of_account(app, Arc::clone(user)).await.map_err(|thrown| Failure::of(&thrown))?;
    let target =
        crate::system::indexes::target(app, &am, user_id, &definition).await.map_err(|thrown| Failure::of(&thrown))?;
    let existing = crate::system::indexes::existing(app, &target).await.map_err(|thrown| Failure::of(&thrown))?;
    if !existing.iter().any(|index| index.name.eq_ignore_ascii_case(&name)) {
        return Ok(0);
    }
    target
        .engine
        .catalog()
        .drop_indexes(app, &target.of_table, &target.database, &target.table, std::slice::from_ref(&name))
        .await
        .map_err(|thrown| Failure::of(&thrown))?;
    crate::system::indexes::log::dropped(
        app,
        &target.plain,
        &target.database,
        &target.table,
        &name,
        user_id,
        "MIGRATION_SCRIPT",
    )
    .await
    .map_err(|thrown| Failure::of(&thrown))?;
    Ok(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(id: &str) -> Bson {
        Bson::Document(doc! {
            "id": id, "operation": "CREATE_TABLE", "instance": "mysql8", "database": "shop", "table": "orders",
            "statements": ["CREATE TABLE orders (id INT)"],
        })
    }

    #[test]
    fn a_call_names_its_changes_and_nothing_runs_when_one_is_no_change() {
        let asked =
            Asked::of(&Bson::Document(doc! { "changes": [change("a"), change("b")], "dryRun": true, "script": "s" }))
                .expect("asked");
        assert_eq!(asked.changes.len(), 2);
        assert!(asked.dry_run);
        assert_eq!(asked.script, "s");
        // The list alone.
        assert_eq!(Asked::of(&Bson::Array(vec![change("a")])).expect("asked").changes.len(), 1);
        let Err(Thrown::Errors(errors)) = Asked::of(&Bson::Document(doc! { "changes": [change("a"), change("a"), 3] }))
        else {
            panic!("refused")
        };
        let message = errors[0].get_str("message").unwrap_or_default();
        assert!(message.starts_with("Nothing ran, some recorded changes can not run : change 2 : the id \"a\" is given twice ; change 3 : not an object"), "{message}");
        assert!(Asked::of(&Bson::Null).is_err());
        // What the code of a script gives : a statement written between backticks comes with the indentation of the
        // code around it, which is no part of what runs ; one of an older script is the list of its lines.
        let written = Bson::Document(doc! {
            "id": "w", "operation": "CREATE_TABLE", "instance": "mysql8", "database": "shop",
            "statements": [
                "CREATE TABLE `a` (\n                `id` INT\n            )",
                ["CREATE TABLE `b` (", "    `id` INT", ")"],
            ],
        });
        let asked = Asked::of(&Bson::Array(vec![written])).expect("asked");
        assert_eq!(
            statements_of(&asked.changes[0]),
            ["CREATE TABLE `a` (\n    `id` INT\n)", "CREATE TABLE `b` (\n    `id` INT\n)"]
        );
    }

    #[test]
    fn a_failed_run_says_which_change_failed_and_what_was_made_before_it() {
        let ok = result_of(change("a").as_document().expect("a"), status::APPLIED, 2.0, 1, None);
        let bad = result_of(change("b").as_document().expect("b"), status::FAILED, 1.0, 0, Some("no such table"));
        let left = result_of(change("c").as_document().expect("c"), status::NOT_RUN, 0.0, 0, None);
        assert!(failure_of(std::slice::from_ref(&ok)).is_none());
        let Some(Thrown::Errors(errors)) = failure_of(&[ok, bad, left]) else { panic!("a failure") };
        assert_eq!(
            errors[0].get_str("message").ok(),
            Some(
                "The recorded change b () failed : no such table. 1 change was made before it ; 1 left for the next run."
            )
        );
        assert_eq!(errors[0].get_array("results").map(Vec::len).ok(), Some(3));
    }

    #[test]
    fn a_report_says_how_many_statements_ran_before_one_failed() {
        let done = || Ran::Done { millis: 1.0, answer: crate::engine::script::Answer::default() };
        let failed = Ran::Failed { millis: 1.0, error: doc! { "message": "Duplicate column name 'note'" } };
        let report = Report { ran: vec![done(), failed, Ran::Skipped], transaction: None, millis: 3.0 };
        let Err(failure) = ran_whole(&report, false, &[0, 1, 2]) else { panic!("a failure") };
        assert_eq!(failure.message, "statement 2 : Duplicate column name 'note'");
        assert_eq!((failure.ran, failure.done), (1, 1));
        // In a transaction nothing stays made.
        let Err(failure) = ran_whole(&report, true, &[0, 1, 2]) else { panic!("a failure") };
        assert_eq!((failure.ran, failure.done), (0, 0));
        let whole = Report { ran: vec![done(), done()], transaction: None, millis: 2.0 };
        assert_eq!(ran_whole(&whole, false, &[0, 1]).ok(), Some(2));
        // A run which left out the statements whose work was there : the numbers are the ones of the change, and the
        // next run starts at the one which failed.
        let Err(failure) = ran_whole(&report, false, &[3, 5, 6]) else { panic!("a failure") };
        assert_eq!(failure.message, "statement 6 : Duplicate column name 'note'");
        assert_eq!((failure.ran, failure.done), (5, 1));
    }

    #[test]
    fn the_statements_of_a_change_run_as_they_are_written() {
        let change = doc! {
            "statements": ["db.adminCommand({ \"renameCollection\": \"shop.orders\", \"to\": \"shop.sales\", \"dropTarget\": false });", "db.createCollection(\"a\");"],
        };
        let statements = runnable(Kind::MongoDb, &change).expect("statements");
        assert_eq!(
            statements[0],
            Statement::Command(doc! { "renameCollection": "shop.orders", "to": "shop.sales", "dropTarget": false })
        );
        assert_eq!(statements[1], Statement::Command(doc! { "create": "a" }));
        let sql = runnable(Kind::PostgreSql, &doc! { "statements": ["CREATE TABLE a (id INT)"] }).expect("sql");
        assert_eq!(sql, [Statement::Sql("CREATE TABLE a (id INT)".to_owned())]);
        assert!(runnable(Kind::MongoDb, &doc! { "statements": ["db.a.find("] }).is_err());
    }

    #[test]
    fn the_index_of_a_change_names_its_place_when_the_index_does_not() {
        let change = doc! {
            "instance": "mongo", "database": "shop", "table": "users", "index": { "name": "email_1" },
        };
        let definition = definition_of(&change);
        assert_eq!(text_of(&definition, "instance"), "mongo");
        assert_eq!(text_of(&definition, "database"), "shop");
        assert_eq!(text_of(&definition, "collection"), "users");
        let named = doc! { "instance": "mongo", "index": { "instance": "other", "database": "d", "collection": "c" } };
        assert_eq!(text_of(&definition_of(&named), "instance"), "other");
    }
}
