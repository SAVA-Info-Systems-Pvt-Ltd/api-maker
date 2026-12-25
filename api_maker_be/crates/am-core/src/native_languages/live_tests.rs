//! The languages of the native code from their official publishers, on this machine : gated, as they reach the internet
//! and download hundreds of megabytes.
//!
//! - `AM_TEST_NATIVE_LANGUAGES_LIVE=1` : every language lists its releases for this platform, and its recommended one
//!   is resolved with a checksum for every file.
//! - `AM_TEST_NATIVE_LANGUAGES_LIVE_INSTALL=all` (or `node,bun`) : the recommended release of each language is
//!   installed, and native code runs on it : each runner says the version it runs. The builds go
//!   to `AM_TEST_NATIVE_LANGUAGES_FOLDER` when it is set (kept : a second run downloads nothing), else to a folder
//!   removed at the end.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use am_sandbox::native::{Native, Options};
use am_sandbox::{Code, Job, NoCalls, Runtimes};
use bson::doc;

use super::catalog::{self, Platform};
use super::sources::{self, Endpoints};
use super::store::{Progress, Store};
use super::{toolchain_of, version};

fn here() -> Platform {
    Platform::this().expect("a platform of the languages")
}

#[tokio::test]
async fn every_language_lists_its_releases_from_its_publisher() {
    if std::env::var("AM_TEST_NATIVE_LANGUAGES_LIVE").is_err() {
        return;
    }
    let endpoints = Endpoints::default();
    for language in catalog::LANGUAGES {
        let list = sources::releases(&endpoints, language.id, here())
            .await
            .unwrap_or_else(|error| panic!("{} : {error}", language.id));
        assert!(!list.is_empty(), "{} has releases for {}", language.id, here());
        let recommended = list.iter().find(|release| release.recommended).expect("one is recommended");
        assert!(
            list.iter().all(|release| version::at_least(&release.version, language.oldest)
                && !version::is_prerelease(&release.version))
        );
        let resolved = sources::resolve(&endpoints, recommended.clone())
            .await
            .unwrap_or_else(|error| panic!("{} : {error}", language.id));
        assert!(
            !resolved.assets.is_empty() && resolved.assets.iter().all(sources::Asset::is_checked),
            "{} : {resolved:?}",
            language.id
        );
        println!(
            "{:<7} {} releases, recommended {} ({} MB to download, from {})",
            language.id,
            list.len(),
            resolved.version,
            resolved.download_bytes >> 20,
            resolved.from
        );
    }
}

#[tokio::test]
async fn every_language_has_checked_builds_for_every_platform() {
    if std::env::var("AM_TEST_NATIVE_LANGUAGES_LIVE").is_err() {
        return;
    }
    let endpoints = Endpoints::default();
    for name in ["linux-x64", "linux-arm64", "darwin-x64", "darwin-arm64", "windows-x64", "windows-arm64"] {
        let platform = Platform::parse(name).expect("a platform");
        let mut said = Vec::new();
        for language in catalog::LANGUAGES {
            let list = sources::releases(&endpoints, language.id, platform)
                .await
                .unwrap_or_else(|error| panic!("{} on {name} : {error}", language.id));
            // Bun publishes no build for Windows on ARM yet : the list says nothing, the page offers nothing.
            if list.is_empty() && language.id == "bun" && name == "windows-arm64" {
                said.push("bun none".to_owned());
                continue;
            }
            let recommended = list
                .iter()
                .find(|release| release.recommended)
                .unwrap_or_else(|| panic!("{} on {name} : nothing recommended", language.id));
            let resolved = sources::resolve(&endpoints, recommended.clone())
                .await
                .unwrap_or_else(|error| panic!("{} on {name} : {error}", language.id));
            // Every file checked.
            for asset in &resolved.assets {
                assert!(
                    asset.is_checked(),
                    "{} {} on {name} : {} without a checksum",
                    language.id,
                    resolved.version,
                    asset.name
                );
            }
            assert!(!resolved.checksum.is_empty(), "{} on {name}", language.id);
            said.push(format!("{} {}", language.id, resolved.version));
        }
        println!("{name:<14} {}", said.join(" · "));
    }
}

/// A piece of code which answers what runs it, for each language.
fn code_of(id: &str) -> &'static str {
    match id {
        "bun" => "module.exports = async g => Bun.version;",
        "deno" => "module.exports = async g => Deno.version.deno;",
        _ => "module.exports = async g => process.version;",
    }
}

#[tokio::test]
async fn the_native_code_of_every_language_runs_on_a_version_installed_from_its_publisher() {
    let Ok(asked) = std::env::var("AM_TEST_NATIVE_LANGUAGES_LIVE_INSTALL") else { return };
    let wanted: Vec<&str> = catalog::LANGUAGES
        .iter()
        .map(|language| language.id)
        .filter(|id| asked == "all" || asked.split(',').any(|named| named.trim() == *id))
        .collect();
    let kept = std::env::var("AM_TEST_NATIVE_LANGUAGES_FOLDER").ok().map(PathBuf::from);
    let folder = kept.clone().unwrap_or_else(|| {
        std::env::temp_dir().join(format!("am-core-languages-live-{}", uuid::Uuid::new_v4().simple()))
    });
    let store = Store::new(folder.join(super::FOLDER));
    let endpoints = Endpoints::default();
    let mut toolchains = std::collections::HashMap::new();
    for id in &wanted {
        let list = sources::releases(&endpoints, id, here()).await.unwrap_or_else(|error| panic!("{id} : {error}"));
        let release = list.iter().find(|release| release.recommended).cloned().expect("a recommended release");
        let release = sources::resolve(&endpoints, release).await.unwrap_or_else(|error| panic!("{id} : {error}"));
        let started = std::time::Instant::now();
        let label = release.label();
        let report: super::store::Report = Arc::new(move |_: Progress| {});
        let build = store.install(&release, here(), report).await.unwrap_or_else(|error| panic!("{error}"));
        println!(
            "installed {label} in {:.1} s : {} MB, it says '{}'",
            started.elapsed().as_secs_f64(),
            build.bytes >> 20,
            build.said
        );
        toolchains.insert((*id).to_owned(), (build.version.clone(), toolchain_of(&build, here())));
    }
    let options = Options {
        temp: Some(folder.join("server")),
        working_folder: Some(folder.join("app")),
        patience: Duration::from_secs(60),
        ..Options::default()
    };
    let native = Native::new(Runtimes::built_in(), folder.join("runners"), options);
    for id in &wanted {
        let (version, toolchain) = toolchains[*id].clone();
        let job = Job {
            admin: "608ea15e890e0c4d20101a4d".to_owned(),
            admin_path: "test".to_owned(),
            codes: vec![Code {
                api_category: "CUSTOM_APIS".to_owned(),
                code: code_of(id).to_owned(),
                ..Code::default()
            }],
            res: doc! { "errors": [] },
            ..Job::default()
        };
        let started = std::time::Instant::now();
        let ran = native
            .run_with(
                id,
                am_sandbox::native::Kit { toolchain: Some(&toolchain), ..Default::default() },
                &job,
                Arc::new(NoCalls),
                None,
            )
            .await
            .unwrap_or_else(|error| panic!("the code of {id} did not run on {} : {error}", toolchain.label));
        let errors = ran.res.get_array("errors").cloned().unwrap_or_default();
        assert!(errors.is_empty(), "{id} : {:?}", ran.res);
        let output = am_value::js::value::to_text(ran.res.get("output").unwrap_or(&bson::Bson::Null));
        println!("{id:<7} ran on {} in {:.1} s : {output}", toolchain.label, started.elapsed().as_secs_f64());
        assert!(output.contains(&version::said(&version)), "{id} said {output}, the version installed is {version}");
    }
    if kept.is_none() {
        let _ = std::fs::remove_dir_all(&folder);
    }
}
