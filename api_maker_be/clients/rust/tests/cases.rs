//! The decisions of every adapter (`clients/spec/cases.json`), against a fake engine program which says how it was
//! called and describes an engine. The cases change the environment and the current folder : they run one by one, in
//! one test, and each part gives back what it changed.

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;

use api_maker_client::{Options, attach, describe, engine_command, engine_url, is_local};
use serde_json::Value;

fn cases() -> Value {
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../spec/cases.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn executable(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn local_urls_and_descriptions() {
    let cases = cases();
    for url in cases["local"].as_array().unwrap() {
        assert!(is_local(url.as_str().unwrap()), "{url}");
    }
    for url in cases["notLocal"].as_array().unwrap() {
        assert!(!is_local(url.as_str().unwrap()), "{url}");
    }
    let printed = cases["description"]["printed"].as_str().unwrap();
    let described = describe(printed).unwrap();
    assert_eq!(described.api(), cases["description"]["api"].as_str());
    assert_eq!(described.key("publishable"), Some("sb_publishable_x"));
    assert!(describe("nothing").is_err());
}

#[test]
fn every_decision_of_the_spec() {
    if cfg!(windows) {
        return;
    }
    let cases = cases();
    engine_urls(&cases);
    engine_commands(&cases);
    an_engine_which_fails_says_why();
}

fn engine_urls(cases: &Value) {
    let printed = cases["description"]["printed"].as_str().unwrap();
    let api = cases["description"]["api"].as_str().unwrap();
    let start = std::env::current_dir().unwrap();
    for case in cases["engineUrl"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let root = tempfile::tempdir().unwrap();
        // <root> is the temporary folder of the case : a folder named by its full path.
        let rooted = |value: &str| value.replace("<root>", &root.path().display().to_string());
        let folder = match &case["folder"] {
            Value::Bool(true) => Some(root.path().join("api_maker")),
            Value::String(named) => Some(root.path().join(named)),
            _ => None,
        };
        if let Some(folder) = &folder {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join("config.toml"), "[project]\nname = \"demo\"\n").unwrap();
        }
        let program = root.path().join("api_maker_be");
        let script = format!(
            "#!/bin/sh\necho \"$*\" > \"{}/called\"\nprintf '%s' '{}'\n",
            root.path().display(),
            printed.replace('\'', "'\\''")
        );
        executable(&program, &script);
        // SAFETY of the test : the parts which change the environment run one by one, in one test.
        unsafe {
            std::env::set_var("AM_ENGINE_PATH", &program);
            std::env::remove_var("API_MAKER");
            std::env::remove_var("API_MAKER_PROJECT");
            for (key, value) in case["env"].as_object().unwrap() {
                std::env::set_var(key, rooted(value.as_str().unwrap()));
            }
        }
        std::env::set_current_dir(root.path()).unwrap();
        let text = |name: &str| case["options"].get(name).and_then(Value::as_str).map(rooted);
        let got =
            engine_url(case["url"].as_str().unwrap(), &Options { engine: text("engine"), project: text("project") })
                .unwrap();
        let called = std::fs::read_to_string(root.path().join("called")).unwrap_or_default();
        if case["attaches"].as_bool().unwrap() {
            assert_eq!(got, api, "{name}");
            let folder = std::fs::canonicalize(folder.unwrap()).unwrap();
            assert_eq!(called.trim(), format!("project attach --json --dir={}", folder.display()), "{name}");
        } else {
            assert_eq!(got, case["url"].as_str().unwrap(), "{name}");
            assert!(called.is_empty(), "{name} : nothing is started");
        }
        std::env::set_current_dir(&start).unwrap();
    }
    // SAFETY of the test : as above.
    unsafe {
        for name in ["AM_ENGINE_PATH", "API_MAKER", "API_MAKER_PROJECT"] {
            std::env::remove_var(name);
        }
    }
}

fn engine_commands(cases: &Value) {
    let found = std::env::var_os("PATH");
    for case in cases["engineCommand"].as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("bin");
        std::fs::create_dir_all(&path).unwrap();
        for program in case["onPath"].as_array().unwrap() {
            executable(&path.join(program.as_str().unwrap()), "#!/bin/sh\nexit 0\n");
        }
        let named = root.path().join("named").join("api_maker_be").display().to_string();
        // SAFETY of the test : the parts which change the environment run one by one, in one test.
        unsafe {
            if case["named"].as_bool().unwrap() {
                std::env::set_var("AM_ENGINE_PATH", &named);
            } else {
                std::env::remove_var("AM_ENGINE_PATH");
            }
            std::env::set_var("PATH", &path);
        }
        let got = engine_command();
        match &case["command"] {
            Value::Null => {
                let said = got.unwrap_err().to_string();
                assert!(said.contains("engine is not found") && said.contains("AM_ENGINE_PATH"), "{name} : {said}");
                // The engine package of names.json (clients/names.py writes src/names.rs) : how the person adds it.
                assert!(said.contains(&format!("npm install {}", api_maker_client::names::ENGINE_PACKAGE)), "{name} : {said}");
            }
            command => {
                let path = path.display().to_string();
                let expected: Vec<String> = command
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|part| part.as_str().unwrap().replace("<named>", &named).replace("<path>", &path))
                    .collect();
                assert_eq!(got.unwrap(), expected, "{name}");
            }
        }
    }
    // SAFETY of the test : as above.
    unsafe {
        std::env::remove_var("AM_ENGINE_PATH");
        match found {
            Some(found) => std::env::set_var("PATH", found),
            None => std::env::remove_var("PATH"),
        }
    }
}

fn an_engine_which_fails_says_why() {
    let root = tempfile::tempdir().unwrap();
    let program = root.path().join("api_maker_be");
    // More than a pipe holds goes to the errors first : the engine is never left waiting for its reader.
    executable(
        &program,
        "#!/bin/sh\nhead -c 200000 /dev/zero | tr '\\0' 'x' >&2\necho >&2\necho 'the port is taken' >&2\nexit 3\n",
    );
    // SAFETY of the test : the parts which change the environment run one by one, in one test.
    unsafe { std::env::set_var("AM_ENGINE_PATH", &program) };
    let said = attach(root.path()).unwrap_err().to_string();
    // SAFETY of the test : as above.
    unsafe { std::env::remove_var("AM_ENGINE_PATH") };
    assert!(said.starts_with("the engine could not be attached"), "{}", &said[..80.min(said.len())]);
    assert!(said.ends_with("the port is taken"), "{}", &said[said.len().saturating_sub(80)..]);
}
