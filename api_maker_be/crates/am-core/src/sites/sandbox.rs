//! `/api/sites/sandbox/...` : what the settings of the sandboxes of an account show and do. The runtimes of every
//! language with their versions, the environments of the account with the state of their images on every server, the
//! Dockerfile an environment is built from, a new build, and the packages of the registry of each runtime.

use std::sync::Arc;

use bson::{Bson, Document, doc};

use crate::app::{App, collection};
use crate::error::Thrown;
use crate::request::ApiRequest;

/// A page of the settings of the sandboxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Name {
    /// `GET /api/sites/sandbox/catalog` : the families of languages and their runtimes.
    Catalog,
    /// `GET /api/sites/sandbox/overview` : the environments of the account, their images and sandboxes.
    Overview,
    /// `GET /api/sites/sandbox/runtime-versions?runtime=` : the versions of a runtime on Docker Hub.
    RuntimeVersions,
    /// `POST /api/sites/sandbox/dockerfile-preview` : the Dockerfile of an environment being edited.
    DockerfilePreview,
    /// `POST /api/sites/sandbox/rebuild` : the sandboxes of a family made anew, its image built.
    Rebuild,
    /// `GET /api/sites/sandbox/packages/search?registry=&q=` : the packages a text finds.
    PackageSearch,
    /// `GET /api/sites/sandbox/packages/versions?registry=&name=` : the versions of a package.
    PackageVersions,
    /// `GET /api/sites/sandbox/native-languages` : the languages of the native code, the versions the account installs,
    /// and where every server stands.
    NativeLanguages,
    /// `GET /api/sites/sandbox/native-languages/releases?language=&refresh=` : the releases of a language.
    NativeReleases,
    /// `POST /api/sites/sandbox/native-languages/retry` : an install which failed is tried again on every server.
    NativeRetry,
}

impl Name {
    /// Every page answers what it throws as errors.
    #[must_use]
    pub fn catches(self) -> bool {
        true
    }
}

/// A value of the query (`GET`) or of the body (`POST`) as a text, trimmed.
fn asked(request: &ApiRequest, name: &str) -> String {
    let from = |value: &Bson| value.as_document().and_then(|values| values.get(name)).map(am_value::js::value::to_text);
    from(&request.query).or_else(|| from(&request.body)).map(|text| text.trim().to_owned()).unwrap_or_default()
}

/// The user whose sandboxes the person sets : the person, or the admin of a developer. The root user names the
/// account (`adminId`).
async fn account_of(app: &App, request: &ApiRequest, person: Option<&Document>) -> Result<Arc<Document>, Thrown> {
    let Some(person) = person else {
        return Err(Thrown::unauthorized("Sign in to see the settings of the sandboxes."));
    };
    let id = match person.get_str("userType").unwrap_or_default() {
        "DEVELOPER" => person.get("user").cloned(),
        "ROOT" => {
            Some(Bson::String(asked(request, "adminId"))).filter(|id| id.as_str().is_some_and(|id| !id.is_empty()))
        }
        _ => person.get("_id").cloned(),
    };
    let Some(id) = id else {
        return Err(Thrown::bad_request(
            "Say whose sandboxes these are : the root user passes the id of an admin user as 'adminId'.",
        ));
    };
    let id = match id {
        Bson::String(text) => bson::oid::ObjectId::parse_str(&text)
            .map(Bson::ObjectId)
            .map_err(|_| Thrown::bad_request(format!("'{text}' is no id of a user.")))?,
        other => other,
    };
    app.find_one(collection::USERS, doc! { "_id": id })
        .await?
        .ok_or_else(|| Thrown::not_found("The user whose sandboxes these are is not there any more."))
}

/// The registry a request names.
fn registry_of(request: &ApiRequest) -> Result<am_sandbox::Registry, Thrown> {
    let name = asked(request, "registry");
    crate::registries::registry_of(&name)
        .ok_or_else(|| Thrown::bad_request(format!("'{name}' is no registry of packages. Ask npm.")))
}

/// Answers a page of the settings of the sandboxes.
///
/// # Errors
///
/// What the page refuses (a runtime, a family or a registry API Maker does not know), and a registry which does not
/// answer.
#[am_boxed::boxed]
pub async fn handle(
    app: &Arc<App>,
    request: &ApiRequest,
    name: Name,
    person: Option<&Document>,
) -> Result<Bson, Thrown> {
    match name {
        Name::Catalog => Ok(doc! {
            "families": crate::sandbox_env::catalog(app),
            "registries": registries(),
            "edgeFunctions": crate::sandbox_functions::offered(),
        }
        .into()),
        Name::Overview => {
            let user = account_of(app, request, person).await?;
            crate::sandbox_env::overview(app, &user).await.map(Bson::Document)
        }
        Name::RuntimeVersions => {
            let runtime = asked(request, "runtime");
            let versions = crate::sandbox_env::versions_of(app, &runtime).await?;
            Ok(doc! { "runtime": runtime, "versions": versions }.into())
        }
        Name::DockerfilePreview => {
            let empty = Document::new();
            let body = request.body.as_document().unwrap_or(&empty);
            crate::sandbox_env::preview(app, body).await.map(Bson::Document)
        }
        Name::Rebuild => {
            let user = account_of(app, request, person).await?;
            let runtime = Some(asked(request, "runtime")).filter(|runtime| !runtime.is_empty());
            let of_functions = asked(request, "environment") == crate::sandbox_functions::ENVIRONMENT;
            crate::sandbox_env::rebuild(app, &user, &asked(request, "family"), runtime.as_deref(), of_functions)
                .await
                .map(Bson::Document)
        }
        Name::NativeLanguages => {
            let user = account_of(app, request, person).await?;
            crate::native_languages::overview(app, &user).await.map(Bson::Document)
        }
        Name::NativeReleases => {
            let refresh = matches!(asked(request, "refresh").as_str(), "true" | "1");
            crate::native_languages::releases_page(app, &asked(request, "language"), refresh).await.map(Bson::Document)
        }
        Name::NativeRetry => {
            account_of(app, request, person).await?;
            crate::native_languages::retry(app, &asked(request, "language"), &asked(request, "version"))
                .await
                .map(Bson::Document)
        }
        Name::PackageSearch => {
            let registry = registry_of(request)?;
            let found = crate::registries::search(app, registry, &asked(request, "q"))
                .await
                .map_err(|error| unreachable(registry, &error))?;
            let found: Vec<Bson> = found
                .iter()
                .map(|found| {
                    Bson::Document(
                        doc! { "name": &found.name, "version": &found.version, "description": &found.description },
                    )
                })
                .collect();
            Ok(doc! { "registry": registry.name(), "packages": found }.into())
        }
        Name::PackageVersions => {
            let registry = registry_of(request)?;
            let name = asked(request, "name");
            let versions = crate::registries::versions(app, registry, &name)
                .await
                .map_err(|error| unreachable(registry, &error))?;
            Ok(doc! { "registry": registry.name(), "name": name, "versions": versions }.into())
        }
    }
}

/// The registries, by their names, with what a person calls them.
fn registries() -> Vec<Bson> {
    use am_sandbox::Registry;
    [(Registry::Npm, "npm")]
        .into_iter()
        .map(|(registry, label)| Bson::Document(doc! { "name": registry.name(), "label": label, "searches": true }))
        .collect()
}

/// A registry which did not answer, as the panel shows it.
fn unreachable(registry: am_sandbox::Registry, error: &str) -> Thrown {
    Thrown::exception(format!("The registry {} could not be asked : {error}. Try again in a moment.", registry.name()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(query: Bson, body: Bson) -> ApiRequest {
        ApiRequest { query, body, ..ApiRequest::default() }
    }

    #[test]
    fn values_come_from_the_query_then_the_body() {
        assert_eq!(asked(&request(Bson::Document(doc! { "q": " lodash " }), Bson::Undefined), "q"), "lodash");
        assert_eq!(
            asked(&request(Bson::Undefined, Bson::Document(doc! { "family": "javascript" })), "family"),
            "javascript"
        );
        assert_eq!(asked(&request(Bson::Document(doc! { "q": "a" }), Bson::Document(doc! { "q": "b" })), "q"), "a");
        assert_eq!(asked(&request(Bson::Undefined, Bson::Undefined), "q"), "");
    }

    #[test]
    fn every_registry_is_offered_and_known() {
        let listed = registries();
        let names: Vec<&str> =
            listed.iter().filter_map(|registry| registry.as_document()?.get_str("name").ok()).collect();
        assert_eq!(names, ["npm"]);
        let searching: Vec<bool> =
            listed.iter().filter_map(|registry| registry.as_document()?.get_bool("searches").ok()).collect();
        assert_eq!(searching, [true]);
        for name in names {
            assert_eq!(
                registry_of(&request(Bson::Document(doc! { "registry": name }), Bson::Undefined))
                    .map(|registry| registry.name())
                    .ok(),
                Some(name)
            );
        }
        for other in ["hex", "pypi"] {
            let refused = registry_of(&request(Bson::Document(doc! { "registry": other }), Bson::Undefined))
                .expect_err("refused");
            assert!(crate::sites::instances::errors_of(refused).iter().any(|error| {
                error.get_str("message").is_ok_and(|message| message.starts_with(&format!("'{other}' is no registry")))
            }));
        }
    }

    #[tokio::test]
    async fn the_pages_which_need_no_account_answer_without_one() {
        let (app, _root) = crate::testing::app().await;
        let catalog =
            handle(&app, &request(Bson::Undefined, Bson::Undefined), Name::Catalog, None).await.expect("the catalog");
        let catalog = catalog.as_document().expect("an object");
        assert_eq!(catalog.get_array("families").map(Vec::len).ok(), Some(1));
        assert_eq!(catalog.get_array("registries").map(Vec::len).ok(), Some(1));
        let preview = handle(
            &app,
            &request(Bson::Undefined, Bson::Document(doc! { "family": "javascript" })),
            Name::DockerfilePreview,
            None,
        )
        .await
        .expect("a preview");
        assert!(
            preview
                .as_document()
                .and_then(|preview| preview.get_str("dockerfile").ok())
                .is_some_and(|dockerfile| dockerfile.contains("FROM "))
        );
        // An empty search asks no registry.
        let found = handle(
            &app,
            &request(Bson::Document(doc! { "registry": "npm", "q": "  " }), Bson::Undefined),
            Name::PackageSearch,
            None,
        )
        .await
        .expect("a search");
        assert_eq!(found.as_document().and_then(|found| found.get_array("packages").ok()).map(Vec::len), Some(0));
        // The settings of an account need a person.
        assert!(handle(&app, &request(Bson::Undefined, Bson::Undefined), Name::Overview, None).await.is_err());
        let developer = doc! { "userType": "ROOT" };
        let refused = handle(&app, &request(Bson::Undefined, Bson::Undefined), Name::Overview, Some(&developer))
            .await
            .expect_err("no admin named");
        assert!(
            crate::sites::instances::errors_of(refused)
                .iter()
                .any(|error| error.get_str("message").is_ok_and(|message| message.contains("adminId")))
        );
    }
}
