//! The settings of an account : code which describes something to API Maker and runs once, when it is saved
//! (`SandboxUtils.runCode` with a `…_JSON` kind of code). The Basic Info of a custom API or of a token generator, the
//! settings of the APIs of a table or of a system API, a schema, the keys of a secret. What
//! its module exports is what it describes.
//!
//! Settings are TypeScript, compiled when they are saved, and the server runs them itself, with QuickJS
//! ([`am_jslib::settings`]) : what they make is JSON on its way to the database, which needs no sandbox and no
//! Node.js. Each run has a thread and an engine of its own, a time to end by, a most memory, and reaches nothing of
//! the machine. An account needs no sandbox to save settings : not its first secret either, when it is made.
//!
//! What settings throw is the error of their save, with the lines of their TypeScript. QuickJS notes the place of
//! its code at few things (a call, a `throw`…), so settings which threw are compiled once more with marks
//! (`am_tsc::to_marked_javascript`, in the program `am_tools`) and run again, only to say where : the line of the name which is not defined,
//! of the property of nothing, inside the object settings are made of.
//!
//! What settings find : JavaScript itself, `require('types')`, the utility classes of their account which are
//! written in TypeScript or JavaScript, `console` (the console of the account), `crypto`, `Buffer` and the timers.
//! `process.env` is there, and empty : nothing of the machine of the server. The packages of npm, the other modules
//! of Node.js, files, the network and `g.sys` are for code which runs : settings which ask for them are told so in
//! words. The answer is the one a runner of JavaScript gives for the same code (a test holds the two against
//! each other).

use std::sync::{Arc, LazyLock};
use std::time::Duration;

use am_jslib::settings::{Described, Failure, Host, Settings};
use bson::{Bson, Document, doc};
use tokio::sync::Semaphore;

use crate::app::App;
use crate::consts::status;
use crate::error::{Exception, Thrown};

/// How long settings may take : they describe an item, and are stopped when they do not come back.
const SETTINGS_TIMEOUT: Duration = Duration::from_secs(10);
/// How long settings which were told to stop may take to be stopped.
const STOPPING: Duration = Duration::from_secs(5);
/// The most one run of settings prints into the console of its account, in bytes : what it prints waits in this
/// process until the run is over.
const MOST_PRINTED: usize = 1 << 20;

/// The settings which run at a time : each has a thread of its own, the others wait for their turn (a pull of git
/// saves the items of an account one after the other, many accounts save at once).
static RUNNING: LazyLock<Arc<Semaphore>> = LazyLock::new(|| {
    let processors = std::thread::available_parallelism().map_or(2, std::num::NonZero::get);
    Arc::new(Semaphore::new(processors.clamp(2, 8)))
});

/// What a kind of settings is, in the words of a person.
fn words_of(kind: &str) -> &'static str {
    match kind {
        "CUSTOM_API_JSON" => "The Basic Info of the custom API",
        "TOKEN_GENERATOR_JSON" => "The Basic Info of the token generator",
        "INSTANCE_API_SETTINGS_JSON" => "The settings of the APIs",
        "SYSTEM_API_SETTINGS_JSON" => "The settings of the system API",
        "SCHEMA_JSON" => "The schema",
        "SECRET_JSON" => "The secret",
        _ => "The settings",
    }
}

/// Runs settings (`kind` says of what, for what is told when they do not end) and gives what they export as their
/// module : `undefined` for settings which describe nothing.
///
/// # Errors
///
/// What the settings threw, as the errors of an answer with the lines of the TypeScript, and an exception for
/// settings which did not end in their time or could not be run.
pub(crate) async fn exported(
    app: &Arc<App>,
    kind: &str,
    user: &Document,
    made: &am_tools_client::Compiled,
) -> Result<Bson, Thrown> {
    let admin = user.get_object_id("_id").map(|id| id.to_hex()).unwrap_or_default();
    let classes = crate::code::classes_for_settings(app, user).await?;
    let (console, account) = (Arc::clone(&app.console), admin.clone());
    let print = printer_of(MOST_PRINTED, move |text: &str| am_sandbox::Output::printed(&*console, &account, text));
    let with = With { classes, print, patience: SETTINGS_TIMEOUT };
    let described = described_with_places(made, &with).await;
    // What the settings printed is in the console of their account when their save is answered.
    if app.console.has_waiting(&admin) {
        app.console.flush(app, &admin).await;
    }
    told(kind, described, SETTINGS_TIMEOUT)
}

/// What a run of settings is given besides its code.
struct With {
    /// The utility classes of the account.
    classes: am_jslib::settings::Classes,
    /// What the settings print.
    print: Arc<dyn Fn(&str) + Send + Sync>,
    /// How long the settings may take.
    patience: Duration,
}

impl With {
    /// The settings to run : `quiet` for a run nobody reads the prints of.
    fn settings(&self, made: &am_tools_client::Compiled, quiet: bool) -> Settings {
        let print = if quiet { Arc::new(|_: &str| {}) } else { Arc::clone(&self.print) };
        Settings {
            code: made.code.clone(),
            map: made.map.clone(),
            classes: Arc::clone(&self.classes),
            host: Host { types: am_sandbox::TYPES_JS, env: Vec::new(), print },
            patience: self.patience,
        }
    }
}

/// Runs settings : what they describe, and for settings which threw, the errors with the places they were thrown at
/// ([`located`]).
async fn described_with_places(made: &am_tools_client::Compiled, with: &With) -> Result<Described, Failure> {
    match described(with.settings(made, false)).await {
        Err(Failure::Errors(errors)) => Err(Failure::Errors(located(made, with, errors).await)),
        other => other,
    }
}

/// The errors of settings which threw, with their places as exact as they can be said. The engine says where an
/// error of its own was thrown by the last call before it : the settings are compiled once more, with a mark before
/// every value and statement, and run again without their prints, only for the places. What that run throws is
/// taken when it is what the first one threw ; settings which do something else the second time (they look at the
/// time, they draw a number) keep the errors of the first.
async fn located(made: &am_tools_client::Compiled, with: &With, errors: String) -> String {
    // Only an error says where it was thrown : a text or a list which was thrown has no place.
    let Some(messages) = messages_with_a_stack(&errors) else { return errors };
    let Some(source) = source_of(&made.map) else { return errors };
    // Compiled by the program `am_tools` : when it can not answer, the errors stay as the first run said them.
    let Ok(Ok(marked)) = crate::tools::tools().compile_marked(&source).await else {
        return errors;
    };
    match described(with.settings(&marked, true)).await {
        Err(Failure::Errors(again)) if messages_with_a_stack(&again).as_ref() == Some(&messages) => again,
        _ => errors,
    }
}

/// The TypeScript a source map of the compiler was made of (`sourcesContent`).
fn source_of(map: &str) -> Option<String> {
    let map: serde_json::Value = serde_json::from_str(map).ok()?;
    map.get("sourcesContent")?.get(0)?.as_str().map(str::to_owned)
}

/// The messages of the errors of an answer (the JSON of a list), when one of them has a stack : none for errors
/// which say no place.
fn messages_with_a_stack(errors: &str) -> Option<Vec<String>> {
    let errors: serde_json::Value = serde_json::from_str(errors).ok()?;
    let errors = errors.as_array()?;
    let has_stack = errors.iter().any(|error| error.get("stack").is_some_and(serde_json::Value::is_array));
    has_stack
        .then(|| errors.iter().map(|error| error.get("message").map(ToString::to_string).unwrap_or_default()).collect())
}

/// What one run of settings prints with : `print` gets what the settings print until they printed `most` bytes, then
/// one line which says that the rest is left out, then nothing. What is printed waits in this process until the run
/// is over : settings which print without end must not fill its memory.
fn printer_of(most: usize, print: impl Fn(&str) + Send + Sync + 'static) -> Arc<dyn Fn(&str) + Send + Sync> {
    let printed = std::sync::atomic::AtomicUsize::new(0);
    Arc::new(move |text: &str| {
        let before = printed.fetch_add(text.len(), std::sync::atomic::Ordering::Relaxed);
        if before >= most {
            return;
        }
        if before + text.len() <= most {
            print(text);
            return;
        }
        // The start which still fits, cut where a letter ends.
        let mut fits = most - before;
        while !text.is_char_boundary(fits) {
            fits -= 1;
        }
        print(&text[..fits]);
        print("\nThese settings printed more than the console keeps of one save : the rest is left out.\n");
    })
}

/// Runs settings on a thread of their own, when it is their turn : what they describe.
async fn described(settings: Settings) -> Result<Described, Failure> {
    let not_run = || Failure::Stopped("The settings could not be run.".to_owned());
    let turn = Arc::clone(&RUNNING).acquire_owned().await.map_err(|_| not_run())?;
    let patience = settings.patience;
    let (tell, told) = tokio::sync::oneshot::channel();
    am_jslib::settings::run(
        settings,
        Box::new(move |answer| {
            // The turn is over when the thread is : also for settings nobody waits for any more.
            drop(turn);
            drop(tell.send(answer));
        }),
    );
    // Settings are stopped by what runs them when their time is over : only what does not come back from there at
    // all is waited for a little longer than that.
    match tokio::time::timeout(patience + STOPPING, told).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(_)) => Err(not_run()),
        Err(_) => Err(Failure::TimedOut),
    }
}

/// What settings described, as the hooks of the models take it : the value their module exports (`undefined` for
/// none), or what they threw.
fn told(kind: &str, described: Result<Described, Failure>, patience: Duration) -> Result<Bson, Thrown> {
    let failed = |message: String| {
        let mut exception = Exception::new(message);
        exception.fields.insert("code", status::INTERNAL_SERVER_ERROR);
        Thrown::from(exception)
    };
    let read = |json: &str| {
        am_value::json::parse(json).map_err(|_| failed(format!("{} answered what is no JSON.", words_of(kind))))
    };
    match described {
        Ok(Described::Value(json)) => read(&json),
        Ok(Described::Nothing) => Ok(Bson::Undefined),
        Err(Failure::Errors(json)) => match read(&json)? {
            // An empty list is no error (`throw []`) : nothing was described.
            Bson::Array(errors) => match crate::code::errors_of(&doc! { "errors": errors }) {
                Some(errors) => Err(Thrown::Errors(errors)),
                None => Ok(Bson::Undefined),
            },
            other => Err(Thrown::Errors(vec![doc! { "message": other }])),
        },
        Err(Failure::TimedOut) => Err(failed(format!(
            "{} did not finish in {} seconds : settings describe an item, the server runs them itself when they are saved, and gives them that long.",
            words_of(kind),
            patience.as_secs()
        ))),
        Err(Failure::Stopped(why)) => Err(failed(why)),
    }
}

#[cfg(test)]
mod tests {
    use am_jslib::settings::{Class, Classes};
    use bson::bson;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(20);

    /// What a run of settings of a test is given : the classes of the test, no console.
    fn with(classes: Classes, patience: Duration) -> With {
        With { classes, print: Arc::new(|_: &str| {}), patience }
    }

    fn no_classes() -> Classes {
        Arc::new(|_: &str| -> Option<Class> { None })
    }

    /// Runs settings written in TypeScript as [`exported`] runs them : compiled as a save compiles them.
    async fn ran_with(typescript: &str, with: &With) -> Result<Described, Failure> {
        let made = crate::tools::tools()
            .compile_to_run(typescript)
            .await
            .expect("answered")
            .expect("TypeScript which compiles");
        described_with_places(&made, with).await
    }

    async fn ran(typescript: &str) -> Result<Bson, Thrown> {
        told("CUSTOM_API_JSON", ran_with(typescript, &with(no_classes(), PATIENCE)).await, PATIENCE)
    }

    #[tokio::test]
    async fn the_basic_info_of_a_custom_api_is_what_its_typescript_exports() {
        // The Basic Info a new custom API starts with, as the admin panel shows it.
        let code = crate::sites::defaults::code_of("CUSTOM_API_JSON", None, "pass").expect("the default Basic Info");
        let described = ran(&code).await.expect("what the Basic Info describes");
        assert_eq!(
            described,
            bson!({
                "name": "Hello World", "requestMethod": "POST", "path": "/hello-world", "enableCaching": false, "resetCacheOnModificationOf": [],
                "acceptOnlyEncryptedData": false, "apiAccessType": "TOKEN_ACCESS",
                "fileUpload": { "enable": false, "allowFileUploadFields": ["files"], "validations": {} },
            })
        );
        // Numbers are the ones JSON has, read as the answer of a runner is read : a small whole number is one.
        let numbers = ran("module.exports = { small: 3600, large: 9007199254740991, part: 1.5, zero: 0 };")
            .await
            .expect("numbers");
        assert_eq!(numbers, bson!({ "small": 3600, "large": 9_007_199_254_740_991.0_f64, "part": 1.5, "zero": 0 }));
        // Settings which describe nothing.
        assert_eq!(ran("module.exports = function main() {};").await, Ok(Bson::Undefined));
        assert_eq!(ran("throw [];").await, Ok(Bson::Undefined));
    }

    #[tokio::test]
    async fn every_default_of_settings_runs_here() {
        // The code every kind of settings starts with in the admin panel : all of it runs without a sandbox.
        for kind in [
            "CUSTOM_API_JSON",
            "SECRET_JSON",
            "INSTANCE_API_SETTINGS_JSON",
            "COLLECTION_SETTINGS_JSON",
            "DATABASE_SETTINGS_JSON",
            "SYSTEM_APIS",
            "TOKEN_GENERATOR_JSON",
            "AWS_TOKEN_GENERATOR_JSON",
            "AZURE_TOKEN_GENERATOR_JSON",
            "GOOGLE_TOKEN_GENERATOR_JSON",
            "CUSTOM_TOKEN_GENERATOR_BASIC_INFO_JSON",
        ] {
            let code = crate::sites::defaults::code_of(kind, Some("named"), "the pass")
                .unwrap_or_else(|| panic!("the default of {kind}"));
            let described = ran(&code).await.unwrap_or_else(|thrown| panic!("{kind} : {thrown:?}"));
            assert!(matches!(&described, Bson::Document(described) if !described.is_empty()), "{kind} : {described:?}");
        }
        let secret = ran(&crate::sites::defaults::code_of("SECRET_JSON", None, "the pass").unwrap_or_default())
            .await
            .expect("a secret");
        assert_eq!(am_value::js::value::get_path(&secret, "common.apiUserPasswords.default"), Some(&bson!("the pass")));
    }

    #[tokio::test]
    async fn what_settings_throw_is_answered_with_the_lines_of_their_typescript() {
        let code = "import * as T from 'types';\n\nfunction named(name: string): string {\n    if (!name) throw new Error('A name, please.');\n    return name;\n}\nlet api: T.ICustomApiSettingsTypes = <any>{ name: named('') };\nmodule.exports = api;\n";
        let Err(Thrown::Errors(errors)) = ran(code).await else { panic!("errors") };
        assert_eq!(errors.len(), 1);
        assert_eq!(
            (errors[0].get_i32("code").ok(), errors[0].get_str("message").ok()),
            (Some(500), Some("A name, please."))
        );
        let stack: Vec<&str> = errors[0].get_array("stack").expect("a stack").iter().filter_map(Bson::as_str).collect();
        assert_eq!(stack[0], "Error: A name, please.");
        assert!(stack[1].starts_with("    at named (MainSandbox.ts:4:"), "{stack:?}");
        assert!(stack[2].starts_with("    at fn (MainSandbox.ts:7:"), "{stack:?}");
        // An error the engine throws itself, inside the object the settings are made of, is said at its line too :
        // the seventh here, where the engine alone says the last call before it (the first line).
        let code = "import * as T from 'types';\nlet mappings = {\n    COMMON: {},\n    CONSTANT_ERRORS: {\n        'Please provide name.': 'Please provide name.'\n    },\n    DYNAMIC_ERRORS: PROVIDE_NAME,\n};\nmodule.exports = mappings;\n";
        let Err(Thrown::Errors(errors)) = ran(code).await else { panic!("errors") };
        let stack: Vec<&str> = errors[0].get_array("stack").expect("a stack").iter().filter_map(Bson::as_str).collect();
        assert_eq!(stack[0], "ReferenceError: PROVIDE_NAME is not defined");
        assert!(stack[1].starts_with("    at fn (MainSandbox.ts:7:"), "{stack:?}");
        assert_eq!(stack.len(), 2, "{stack:?}");
        let code = "import * as T from 'types';\n\nlet schema: any = {\n    name: T.EType.string,\n    kind: (<any>T).ETyp.string,\n};\nmodule.exports = { schema };\n";
        let Err(Thrown::Errors(errors)) = ran(code).await else { panic!("errors") };
        assert_eq!(errors[0].get_str("message").ok(), Some("Cannot read properties of undefined (reading 'string')"));
        assert!(
            errors[0].get_array("stack").is_ok_and(|stack| stack[1]
                .as_str()
                .is_some_and(|line| line.starts_with("    at fn (MainSandbox.ts:5:"))),
            "{errors:?}"
        );
        // Errors the settings throw as a list are the errors of the answer.
        assert_eq!(
            ran("throw [{ code: 400, message: 'Give a path.' }];").await,
            Err(Thrown::Errors(vec![doc! { "code": 400, "message": "Give a path." }]))
        );
        // A package of npm is not here, and that is said.
        let Err(Thrown::Errors(errors)) =
            ran("import * as _ from 'lodash';\nmodule.exports = { name: _.camelCase('a b') };").await
        else {
            panic!("errors")
        };
        assert!(
            errors[0]
                .get_str("message")
                .is_ok_and(|message| message
                    .starts_with("Cannot find module 'lodash' : settings are run by the server itself")),
            "{errors:?}"
        );
    }

    #[tokio::test]
    async fn settings_which_threw_are_run_again_only_to_say_where() {
        // What the settings print is printed once : the run which says where prints nothing.
        let printed: Arc<parking_lot::Mutex<String>> = Arc::default();
        let said = Arc::clone(&printed);
        let mut given = with(no_classes(), PATIENCE);
        given.print = Arc::new(move |text: &str| said.lock().push_str(text));
        let code =
            "console.log('describing');\nconst api: any = undefined;\nmodule.exports = {\n    name: api.name,\n};\n";
        let Err(Failure::Errors(errors)) = ran_with(code, &given).await else { panic!("errors") };
        assert!(errors.contains("    at fn (MainSandbox.ts:4:"), "{errors}");
        assert_eq!(printed.lock().as_str(), "describing\n");
        // Settings which do something else the second time keep what they threw the first time : these throw only
        // while their code has no marks.
        let code = "function plain() {\n    return 1;\n}\nif (!plain.toString().includes('__amAt')) throw new Error('Only without marks.');\nmodule.exports = {};\n";
        let Err(Failure::Errors(errors)) = ran_with(code, &given).await else { panic!("errors") };
        assert!(errors.contains("Only without marks.") && errors.contains("    at fn (MainSandbox.ts:4:"), "{errors}");
        // What was thrown and is no error says no place : it is not run again (it would print twice otherwise).
        let Err(Failure::Errors(errors)) =
            ran_with("console.log('once');\nthrow [{ code: 400, message: 'no' }];\n", &given).await
        else {
            panic!("errors")
        };
        assert_eq!(errors, r#"[{"code":400,"message":"no"}]"#);
        assert_eq!(printed.lock().as_str(), "describing\nonce\n");
        // The TypeScript settings were compiled from is in their source map, and errors say whether they have places.
        let made = am_tsc::to_javascript("let a: number = 1;\n").expect("compiles");
        assert_eq!(source_of(&made.map).as_deref(), Some("let a: number = 1;\n"));
        assert_eq!(source_of("{}"), None);
        assert_eq!(
            messages_with_a_stack(r#"[{"code":500,"message":"no","stack":["Error: no"]},{"message":5}]"#),
            Some(vec![r#""no""#.to_owned(), "5".to_owned()])
        );
        assert_eq!(messages_with_a_stack(r#"[{"code":400,"message":"no"}]"#), None);
    }

    #[test]
    fn settings_print_no_more_than_the_console_keeps_of_one_save() {
        let printed: Arc<parking_lot::Mutex<String>> = Arc::default();
        let said = Arc::clone(&printed);
        let print = printer_of(10, move |text: &str| said.lock().push_str(text));
        print("abcd\n");
        // What goes over is cut where a letter ends (`é` is two bytes), and said once.
        print("efgé€ and more\n");
        print("nothing of this\n");
        print("nor of this\n");
        assert_eq!(
            printed.lock().as_str(),
            "abcd\nefgé\nThese settings printed more than the console keeps of one save : the rest is left out.\n"
        );
    }

    #[tokio::test]
    async fn settings_which_do_not_end_are_stopped_and_said_so() {
        let patience = Duration::from_millis(400);
        let stopped =
            told("SCHEMA_JSON", ran_with("for (;;) {}", &with(no_classes(), patience)).await, Duration::from_secs(10));
        let Err(Thrown::Exception(exception)) = stopped else { panic!("an exception") };
        assert_eq!(
            exception.message,
            "The schema did not finish in 10 seconds : settings describe an item, the server runs them itself when they are saved, and gives them that long."
        );
        assert_eq!(exception.fields.get_i32("code").ok(), Some(500));
        assert_eq!(words_of("SECRET_JSON"), "The secret");
        assert_eq!(words_of("ANYTHING_ELSE"), "The settings");
    }

    /// What a run of code answered, as a text which is the same for the same answer : the value, or the errors with
    /// the lines of their stacks which name the code (the name of the function and the column of a line are the ones
    /// of each engine).
    fn shape(answer: &Result<Bson, Thrown>) -> String {
        fn written(value: &Bson) -> String {
            match value {
                Bson::Document(object) => format!(
                    "{{{}}}",
                    object
                        .iter()
                        .map(|(name, member)| format!("{name}: {}", written(member)))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                Bson::Array(items) => format!("[{}]", items.iter().map(written).collect::<Vec<_>>().join(", ")),
                other => format!("{other:?}"),
            }
        }
        /// `MainSandbox.ts:7` of `    at fn (MainSandbox.ts:7:24)` : the file and the line of a line of a stack.
        fn place(line: &str) -> Option<String> {
            let inside = line.trim_end_matches(')').rsplit(['(', ' ']).next()?;
            let mut parts = inside.rsplitn(3, ':');
            let (_column, line_number, file) = (parts.next()?, parts.next()?, parts.next()?);
            line_number.parse::<u32>().ok().map(|line_number| format!("{file}:{line_number}"))
        }
        match answer {
            Ok(described) => format!("described {}", written(described)),
            Err(Thrown::Errors(errors)) => {
                let errors: Vec<String> = errors
                    .iter()
                    .map(|error| {
                        let stack: Vec<&str> = error
                            .get_array("stack")
                            .map(|stack| stack.iter().filter_map(Bson::as_str).collect())
                            .unwrap_or_default();
                        let places: Vec<String> = stack.iter().skip(1).filter_map(|line| place(line)).collect();
                        let mut rest = error.clone();
                        rest.remove("stack");
                        format!("{} first line {:?} at {places:?}", written(&Bson::Document(rest)), stack.first())
                    })
                    .collect();
                format!("errors [{}]", errors.join(" ; "))
            }
            Err(other) => format!("thrown {other:?}"),
        }
    }

    /// The utility classes of the test, as an account keeps them : compiled as a save compiles them.
    fn utility_classes() -> Vec<Document> {
        let class = |folder: &str, name: &str, typescript: &str| {
            let made = am_tsc::to_javascript(typescript).expect("TypeScript which compiles");
            doc! { "name": name, "folderPath": folder, "utilityClassCode": typescript, "utilityClassCodeJS": made.code, "utilityClassCodeMap": made.map }
        };
        vec![
            class(
                "utils/",
                "Roles",
                "export const ROLES = ['admin', 'reader'];\nexport enum EPlan { free = 'FREE', paid = 'PAID' }\n",
            ),
            class(
                "utils/",
                "Address",
                "import { EType } from 'types';\nimport { ROLES } from './Roles';\nexport const address = { city: { __type: EType.string, validations: { required: true } }, role: { __type: EType.string, validations: { enum: ROLES } } };\nexport function limit(plan: string): number {\n    if (plan !== 'FREE' && plan !== 'PAID') throw new Error(`No such plan : ${plan}.`);\n    return plan === 'FREE' ? 10 : 1000;\n}\n",
            ),
            class("", "Plain", "module.exports = { answer: 42 };\n"),
        ]
    }

    /// Settings answer the same whoever runs them : this server, with QuickJS, and a runner of JavaScript, which ran
    /// them before. Each piece of settings here is run both ways, with Node.js when this machine has it.
    #[tokio::test]
    async fn settings_run_here_answer_what_a_runner_of_javascript_answers() {
        use am_sandbox::{Code, Job, NoCalls};

        if !std::process::Command::new("node").arg("--version").output().is_ok_and(|output| output.status.success()) {
            return;
        }
        let folder = std::env::temp_dir().join(format!("am-core-settings-{}", uuid::Uuid::new_v4()));
        let home = folder.join("runners");
        am_sandbox::Runtimes::built_in().install(&home).expect("the files of the runners");
        let options = am_sandbox::native::Options {
            temp: Some(folder.join("work")),
            working_folder: Some(folder.join("work")),
            ..am_sandbox::native::Options::default()
        };
        let runner =
            am_sandbox::native::Runner::start(&am_sandbox::Node, &home, &options).await.expect("a runner of Node.js");
        let classes = utility_classes();
        let for_settings: Classes = {
            let classes = classes.clone();
            Arc::new(move |name: &str| {
                let class = classes.iter().find(|class| {
                    format!(
                        "{}{}",
                        class.get_str("folderPath").unwrap_or_default(),
                        class.get_str("name").unwrap_or_default()
                    ) == name
                })?;
                Some(Class {
                    code: class.get_str("utilityClassCodeJS").ok()?.to_owned(),
                    map: class.get_str("utilityClassCodeMap").ok()?.to_owned(),
                })
            })
        };
        // The same code both ways : in a runner of JavaScript as `code::run` ran settings there, and here.
        let both = async |typescript: &str| {
            let made = am_tsc::to_javascript(typescript).expect("TypeScript which compiles");
            let job = Job {
                admin: "608ea15e890e0c4d20101a4d".to_owned(),
                admin_path: "test".to_owned(),
                codes: vec![Code {
                    api_category: "CUSTOM_API_JSON".to_owned(),
                    code: made.code.as_str().into(),
                    source_map: Some(made.map.as_str()).filter(|map| !map.is_empty()).map(Into::into),
                    ..Code::default()
                }],
                req: doc! { "body": {}, "params": {}, "query": {} },
                res: Document::new(),
                classes: Some(classes.clone()),
                classes_version: Some("1".to_owned()),
                plain: true,
                kept: Vec::new(),
                keeps_output: false,
            };
            let ran = runner.run(&job, Arc::new(NoCalls), Some(PATIENCE)).await.expect("a run");
            let by_runner = match crate::code::errors_of(&ran.res) {
                Some(errors) => Err(Thrown::Errors(errors)),
                None => Ok(ran.res.get("output").cloned().unwrap_or(Bson::Undefined)),
            };
            let by_server = told(
                "CUSTOM_API_JSON",
                ran_with(typescript, &with(Arc::clone(&for_settings), PATIENCE)).await,
                PATIENCE,
            );
            (by_runner, by_server)
        };

        let pass = "the pass";
        let default = |kind: &str| {
            crate::sites::defaults::code_of(kind, Some("named"), pass)
                .unwrap_or_else(|| panic!("the default of {kind}"))
        };
        // The secret has UUIDs which are made anew each time : the two are given the same text.
        let same: Vec<String> = [
            // What the admin panel starts every kind of settings with.
            default("CUSTOM_API_JSON"),
            default("SECRET_JSON"),
            default("INSTANCE_API_SETTINGS_JSON"),
            default("COLLECTION_SETTINGS_JSON"),
            default("DATABASE_SETTINGS_JSON"),
            default("SYSTEM_APIS"),
            default("TOKEN_GENERATOR_JSON"),
            default("AWS_TOKEN_GENERATOR_JSON"),
            default("AZURE_TOKEN_GENERATOR_JSON"),
            default("GOOGLE_TOKEN_GENERATOR_JSON"),
            default("CUSTOM_TOKEN_GENERATOR_BASIC_INFO_JSON"),
        ]
        .into_iter()
        .chain(
            [
                // A Basic Info as the documentation and the sheets write it.
                "import * as T from 'types';\nimport { EType } from 'types';\nlet customApi: T.ICustomApiSettingsTypes = {\n    name: 'orders',\n    label: 'Orders',\n    path: '/orders/:id',\n    enableCaching: true,\n    resetCacheOnModificationOf: ['DB: mongodb:shop:orders'],\n    requestMethod: T.ERequestMethod.PUT,\n    apiAccessType: T.EAPIAccessType.IS_PUBLIC,\n    authProviders: [],\n    customApiTimeoutInSeconds: 20,\n    reqBodySchema: <any>{ qty: { __type: EType.number, validations: { required: true, min: 1 } }, note: EType.string },\n    reqQueryParametersSchema: <any>{ dry: EType.boolean },\n    fileUpload: { enable: true, allowFileUploadFields: [T.EFilesVariables.files], validations: { fileSize: 1024 } },\n};\nmodule.exports = customApi;\n",
                // A schema : types, validations, and functions, which are kept as their text.
                "import { ISchemaType, EType } from 'types';\nimport * as T from 'types';\nlet name: string = 'orders_schema';\nlet schema: ISchemaType = {\n    _id: { __type: EType.objectId, isPrimaryKey: true },\n    title: {\n        __type: EType.string,\n        conversions: { trim: true, conversionFun: (value, row) => (typeof value === 'string' ? value.trim().toUpperCase() : value) },\n        validations: { required: true, minLength: 3, validatorFun: (value, row) => (typeof value === 'string' && value.length >= 3) || 'The title is too short.' },\n    },\n    slug: { __type: EType.string, conversions: { conversionFun: (value, row) => String(row.title || '').trim().toLowerCase().replace(/\\s+/g, '-') } },\n    created_at: { __type: EType.date, conversions: { defaults: { defaultFun: () => new Date(Date.UTC(2026, 0, 2)) } } },\n    price: <any>{ __type: EType.number, validations: { min: 0, max: 1e6 }, conversions: { defaults: { default: 9.99 } } },\n    tags: [EType.string],\n    owner: { name: EType.string, age: { __type: EType.number, validations: { validatorFun: async function (age: number) { return age >= 18 || 'Too young.'; } } } },\n    kind: { __type: EType.string, conversions: { defaults: { defaultFun() { return require('types').EType.string; } } } },\n};\nlet validations: T.IDataValidation[] = [];\nmodule.exports = { name, schema, validations };\n",
                // The settings of a table, a token generator.
                "import * as T from 'types';\nlet instanceColSetting: T.IInstanceApiSettingsTypes = {\n    name: 'cities_settings',\n    enableCaching: false,\n    acceptOnlyEncryptedData: false,\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    authProviders: ['admins', 'readers'],\n};\nmodule.exports = instanceColSetting;\n",
                "import * as T from 'types';\nlet tokens: Partial<T.IAuthTokenAMDB> = { name: 'tokens', instance: 'mongodb', database: 'shop', collection: 'users', usernameColumn: 'email', passwordColumn: 'password', expiresInSeconds: 60 * 60 * 24 * 3, runOnNativeProcess: false };\nmodule.exports = tokens;\n",
                // What a module exports otherwise : one by one, as the default, a plain value, nothing, a list.
                "export const name = 'by name';\nexport const count = 2;\n",
                "export default { name: 'the default' };\n",
                "const unused = 1;\n",
                "module.exports = 5;\n",
                "module.exports = 'a text';\n",
                "module.exports = null;\n",
                "module.exports = true;\n",
                "module.exports = [{ name: 'a list' }];\n",
                "module.exports = { list: [1, 'a', null, undefined, [2, [3]], {}] };\n",
                // What JSON has no place for, and what it writes its own way.
                "module.exports = { none: undefined, nan: NaN, endless: Infinity, zero: -0, at: new Date(Date.UTC(2026, 0, 2, 3, 4, 5, 6)), bad: new Date(NaN), pattern: /a+/gi, id: Symbol('s'), set: new Set([1]), map: new Map([['a', 1]]), big: 1e21, tiny: 1e-7, sum: 0.1 + 0.2, large: 9007199254740993, text: 'é€😀\\u0000\\n\"' };\n",
                "class Money { amount: number; constructor(amount: number) { this.amount = amount; } get double() { return this.amount * 2; } toJSON() { return { amount: this.amount, twice: this.double }; } }\nmodule.exports = { price: new Money(5), boxed: [new Number(1), new String('s'), new Boolean(false)], bytes: Buffer.from('hi'), typed: new Uint8Array([1, 2]), nothing: Object.create(null) };\n",
                "const made: any = { b: 2, a: 1, 10: 'ten', 2: 'two' };\nmade.c = 3;\ndelete made.b;\nObject.defineProperty(made, 'hidden', { value: 1, enumerable: false });\nmodule.exports = made;\n",
                "module.exports = { get computed() { return [1, 2, 3].map(n => n * 2); }, nested: { deep: { deeper: { deepest: [{ a: [{ b: null }] }] } } } };\n",
                // Functions of every kind are kept as their text.
                "module.exports = { arrow: (a, b) => a + b, plain: function (a) { return a; }, named: function named(a) { return a; }, later: async (a) => await a, method(a) { return a; }, made: class Made { size() { return 1; } }, list: [() => 1, 2] };\n",
                "function shared(value: string): string { return value.trim(); }\nmodule.exports = { first: shared, second: shared, bound: shared.bind(null).name };\n",
                // A module which exports a function is asked what it returns.
                "module.exports = function main(g) { return { body: g.req.body, params: g.req.params, query: g.req.query, kept: 1, fun: () => 2, at: new Date(0) }; };\n",
                "module.exports = async function main(g) { await new Promise(done => setTimeout(done, 5)); return { waited: true, list: await Promise.all([1, 2].map(async n => n * 2)) }; };\n",
                "module.exports = function main() { return undefined; };\n",
                "module.exports = async () => 'a text';\n",
                "module.exports = () => null;\n",
                "module.exports = function main(g) { g.res.errors = [{ code: 400, message: 'Left in the errors.' }]; return { ignored: true }; };\n",
                // The utility classes of the account, and `types`.
                "import { ROLES, EPlan } from 'utils/Roles';\nimport { address, limit } from 'utils/Address';\nimport * as T from 'types';\nconst Plain = require('Plain');\nmodule.exports = { roles: ROLES, plan: EPlan.paid, address, limit: limit(EPlan.free), answer: Plain.answer, same: require('utils/Roles') === require('utils/Roles'), types: T.EType.string === require('store-types').EType.string };\n",
                "import { EType, EAPIAccessType, ERequestMethod, EFilesVariables } from 'types';\nmodule.exports = { types: Object.keys(EType).sort(), access: EAPIAccessType, methods: ERequestMethod, files: EFilesVariables };\n",
                // What of Node.js settings find here too.
                "import * as crypto from 'crypto';\nmodule.exports = { sha: crypto.createHash('sha256').update('abc').digest('hex'), mac: require('node:crypto').createHmac('sha1', 'key').update('a').digest('base64'), id: crypto.randomUUID().length, text: Buffer.from('aGk=', 'base64').toString(), said: require('util').format('%s has %d', 'a', 2), kinds: [typeof setTimeout, typeof setImmediate, typeof queueMicrotask, typeof globalThis, typeof global, typeof console.log, typeof process.env].join(',') };\n",
                // What JavaScript itself has.
                "const { a, ...rest } = { a: 1, b: 2, c: 3 };\nmodule.exports = { rest, chained: (<any>rest)?.d?.e ?? 'none', spread: [...new Set('hello')].join(''), padded: 'n'.padStart(3, '*'), entries: Object.fromEntries(Object.entries({ x: 1 }).map(([key, value]) => [key.toUpperCase(), value])), sorted: [3, 1, 2].sort((x, y) => x - y), date: new Date(Date.UTC(2024, 1, 29)).toISOString(), parsed: Date.parse('2024-03-10T10:00:00+05:30'), fixed: (1.005).toFixed(2), radix: (255).toString(16), big: (2n ** 64n).toString(), template: `${1 + 1} items` };\n",
                // What settings throw : an error, with the lines of the TypeScript.
                "import * as T from 'types';\n\nfunction named(name: string): string {\n    if (!name) throw new Error('A name, please.');\n    return name;\n}\nlet api: T.ICustomApiSettingsTypes = <any>{\n    name: named(''),\n};\nmodule.exports = api;\n",
                "const check = (path: string) => {\n    if (!path.startsWith('/')) {\n        throw new TypeError(`The path ${path} has no slash.`);\n    }\n    return path;\n};\n\nmodule.exports = { path: check('orders') };\n",
                "import { limit } from 'utils/Address';\n\nmodule.exports = {\n    limit: limit('GOLD'),\n};\n",
                "module.exports = function main(g) {\n    throw new Error('Thrown by the function.');\n};\n",
                "module.exports = async function main(g) {\n    await null;\n    throw new RangeError('Thrown later.');\n};\n",
                "module.exports = () => Promise.reject(new Error('Rejected.'));\n",
                // What is thrown and is no error.
                "throw 'only words';\n",
                "throw { message: 'an object', field: 'name', code: 'E_NAME' };\n",
                "throw { code: 404 };\n",
                "throw [{ code: 400, message: 'Give a name.' }, { code: 400, message: 'Give a path.', field: 'path' }];\n",
                "throw [];\n",
                "throw ['words in a list', 5];\n",
                "throw null;\n",
                "throw undefined;\n",
                "throw 5;\n",
                "throw false;\n",
                "throw [new Error('An error in a list.')];\n",
                // What the engine throws itself, where the two say the same : said at its line, inside the object
                // settings are made of, in a function, in a list.
                "import * as T from 'types';\nlet mappings = {\n    COMMON: {},\n    CONSTANT_ERRORS: {\n        'Please provide name.': 'Please provide name.'\n    },\n    DYNAMIC_ERRORS: PROVIDE_NAME,\n};\nmodule.exports = mappings;\n",
                "import * as T from 'types';\n\nlet schema: any = {\n    name: T.EType.string,\n    kind: (<any>T).ETyp.string,\n    count: T.EType.number,\n};\nmodule.exports = { schema };\n",
                "function made(given: any) {\n    const one = given.count;\n    return {\n        one,\n        two: given.missing.deep,\n    };\n}\n\nmodule.exports = {\n    first: made({ count: 1, missing: {} }),\n    second: made({ count: 2 }),\n};\n",
                "const names: any = undefined;\nlet list = [\n    'a',\n    names.first,\n];\nmodule.exports = { list };\n",
                "let api: any = { name: 'a' };\nif (api.path.startsWith('/')) {\n    api.name = 'b';\n}\nmodule.exports = api;\n",
                "const api: any = undefined;\nmodule.exports = { name: api.name };\n",
                "const api: any = null;\napi.name = 'a';\n",
                "module.exports = { name: (<any>globalThis).notDefinedAnywhere.name };\n",
                "declare const notDefinedAnywhere: string;\nmodule.exports = { name: notDefinedAnywhere };\n",
                "module.exports = { parsed: JSON.parse('{no json') === undefined, list: new Array(-1) };\n",
                "module.exports = { at: new Date(NaN).toISOString() };\n",
            ]
            .into_iter()
            .map(str::to_owned),
        )
        .collect();
        let mut differences = Vec::new();
        for typescript in &same {
            let (by_runner, by_server) = both(typescript).await;
            if shape(&by_server) != shape(&by_runner) {
                differences.push(format!(
                    "{typescript}\n    a runner of JavaScript : {}\n    this server            : {}",
                    shape(&by_runner),
                    shape(&by_server)
                ));
            }
        }
        assert!(
            differences.is_empty(),
            "{} settings answer differently :\n{}",
            differences.len(),
            differences.join("\n")
        );

        // An error the engine throws itself is said in the words of that engine : V8 in a runner of JavaScript, QuickJS
        // here, where the two do not say the same. So is the place of an error inside a line (its column, which is in
        // the message of an error without one), and the places an engine counts in what it makes itself (the
        // constructor of a class which extends `Error`). Both threw, and say why.
        let said_in_other_words = [
            "class Refused extends Error { field = 'name'; constructor(message: string) { super(message); this.name = 'Refused'; } }\nthrow new Refused('Not this name.');\n",
            "throw new Error();\n",
            "const api: any = {};\nmodule.exports = { name: api.name() };\n",
            "const fixed = 1;\n(<any>fixed) = 2;\n",
            "module.exports = { repeated: 'abc'.repeat(-1) };\n",
            "const api: any = { name: 'a' };\napi.self = api;\nmodule.exports = api;\n",
            "module.exports = { big: 10n };\n",
            "module.exports = undefined;\n",
            "const deep = (): number => deep();\nmodule.exports = { deep: deep() };\n",
        ];
        for typescript in said_in_other_words {
            let (by_runner, by_server) = both(typescript).await;
            for (who, answered) in [("a runner of JavaScript", &by_runner), ("this server", &by_server)] {
                let message = match answered {
                    Err(Thrown::Errors(errors)) => {
                        errors.first().and_then(|error| error.get_str("message").ok()).unwrap_or_default()
                    }
                    _ => "",
                };
                assert!(!message.is_empty(), "{typescript} : {who} answered {answered:?}");
            }
        }

        // What only a runner of JavaScript has : the packages of npm, the other modules of Node.js, the variables and
        // the files of its machine, and `g.sys`. Here settings are told that they are not there, or find nothing.
        let only_in_a_runner = [
            (
                "import * as path from 'path';\nmodule.exports = { joined: path.join('a', 'b') };\n",
                "Cannot find module 'path' : settings are run by the server itself",
            ),
            (
                "const fs = require('fs');\nmodule.exports = { has: typeof fs.readFileSync };\n",
                "Cannot find module 'fs' : settings are run by the server itself",
            ),
            (
                "module.exports = { os: require('node:os').platform().length > 0 };\n",
                "Cannot find module 'node:os' : settings are run by the server itself",
            ),
            (
                "module.exports = async function main(g) { return { count: (await g.sys.db.getAll({ instance: 'a', collection: 'b' })).length }; };\n",
                "g.sys.db.getAll can not be called from settings",
            ),
        ];
        for (typescript, said) in only_in_a_runner {
            let (_, by_server) = both(typescript).await;
            let Err(Thrown::Errors(errors)) = &by_server else { panic!("{typescript} : {by_server:?}") };
            assert!(
                errors[0].get_str("message").is_ok_and(|message| message.starts_with(said)),
                "{typescript} : {errors:?}"
            );
        }
        // The variables of the machine of the server are not the ones of the settings : they have none.
        let (_, by_server) = both("module.exports = { count: Object.keys(process.env).length, path: typeof process.env.PATH, home: typeof process.env.HOME, node: typeof process.versions.node, engine: typeof process.versions.quickjs, intl: typeof Intl };\n").await;
        assert_eq!(
            by_server,
            Ok(
                bson!({ "count": 0, "path": "undefined", "home": "undefined", "node": "undefined", "engine": "string", "intl": "undefined" })
            )
        );
        runner.stop();
        let _ = std::fs::remove_dir_all(&folder);
    }
}
