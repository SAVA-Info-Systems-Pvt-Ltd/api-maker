//! The files sent to a custom API, against its settings (`fileUpload`, `FileUploadUtils.validateFileUpload`) : an
//! API which takes no files refuses them, the fields it names are the only ones, and each field can limit the size
//! and the extensions of its files. What is refused is removed from the folder of the uploads.

use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

use crate::consts::status;
use crate::error::Thrown;
use crate::messages::message;

/// Checks the files of a request (by their fields, as multer gives them) against the settings of its API.
///
/// # Errors
///
/// The errors for the client (400), once the files were removed.
pub(super) async fn check(api: &Document, files: &Document) -> Result<(), Thrown> {
    let settings = api.get_document("fileUpload").ok();
    let error =
        |id: &str, values: &[(&str, &Bson)]| doc! { "code": status::BAD_REQUEST, "message": message(id, values) };
    let mut errors: Vec<Document> = Vec::new();
    if settings.and_then(|settings| settings.get("enable")) == Some(&Bson::Boolean(false)) {
        if !files.is_empty() {
            let name = api.get("name").cloned().unwrap_or(Bson::Undefined);
            errors.push(error("AM_00120", &[("name", &name)]));
        }
    } else {
        let allowed = settings
            .and_then(|settings| settings.get_array("allowFileUploadFields").ok())
            .filter(|allowed| !allowed.is_empty());
        if let Some(allowed) = allowed {
            let names: Vec<String> = allowed.iter().map(|name| text_or_empty(name).to_lowercase()).collect();
            if let Some(field) = files.keys().find(|field| !names.iter().any(|name| name == *field)) {
                let value = Bson::String(allowed.iter().map(text_or_empty).collect::<Vec<_>>().join(", "));
                errors.push(error("AM_00124", &[("field", &Bson::String(field.clone())), ("value", &value)]));
            }
        }
        let validations =
            settings.and_then(|settings| settings.get_document("validations").ok()).filter(|_| errors.is_empty());
        if let Some(validations) = validations {
            for (field, list) in files {
                let Ok(rules) = validations.get_document(field) else { continue };
                let uploaded: Vec<&Document> = match list {
                    Bson::Array(list) => list.iter().filter_map(Bson::as_document).collect(),
                    Bson::Document(one) => vec![one],
                    _ => Vec::new(),
                };
                let size_of = |file: &Document| file.get("size").map_or(0.0, am_value::js::value::to_number);
                let field_value = Bson::String(field.clone());
                let original = |file: &Document| file.get("originalname").cloned().unwrap_or(Bson::Undefined);
                if let Some(least) = rules.get("minFileSizeBytes").filter(|least| is_truthy(least)) {
                    for file in &uploaded {
                        if size_of(file) < am_value::js::value::to_number(least) {
                            let size = file.get("size").cloned().unwrap_or(Bson::Undefined);
                            errors.push(error(
                                "AM_00121",
                                &[
                                    ("field", &field_value),
                                    ("name", &original(file)),
                                    ("value", least),
                                    ("value2", &size),
                                ],
                            ));
                        }
                    }
                }
                if let Some(most) = rules.get("maxFileSizeBytes").filter(|most| is_truthy(most)) {
                    for file in &uploaded {
                        if size_of(file) > am_value::js::value::to_number(most) {
                            let size = file.get("size").cloned().unwrap_or(Bson::Undefined);
                            errors.push(error(
                                "AM_00122",
                                &[
                                    ("field", &field_value),
                                    ("name", &original(file)),
                                    ("value", most),
                                    ("value2", &size),
                                ],
                            ));
                        }
                    }
                }
                if let Ok(extensions) = rules.get_array("allowedExtensionsArr")
                    && !extensions.is_empty()
                {
                    let lowered: Vec<String> =
                        extensions.iter().map(|extension| text_or_empty(extension).to_lowercase()).collect();
                    for file in &uploaded {
                        let extension = extension_of(&to_text(&original(file))).to_lowercase();
                        if !lowered.contains(&extension) {
                            let value =
                                Bson::String(extensions.iter().map(text_or_empty).collect::<Vec<_>>().join(", "));
                            errors.push(error(
                                "AM_00123",
                                &[("name", &original(file)), ("value", &value), ("value2", &Bson::String(extension))],
                            ));
                        }
                    }
                }
            }
        }
    }
    if errors.is_empty() {
        return Ok(());
    }
    remove_all(files).await;
    Err(Thrown::Errors(errors))
}

/// `(value || '')` as a text.
fn text_or_empty(value: &Bson) -> String {
    if is_truthy(value) { to_text(value) } else { String::new() }
}

/// `path.extname(name)` : from the last dot of the name, unless the name starts with it.
fn extension_of(name: &str) -> &str {
    let base = name.rsplit('/').next().unwrap_or(name);
    match base.rfind('.') {
        Some(0) | None => "",
        Some(at) => &base[at..],
    }
}

/// Removes the files of a request no code of its API saw, when it sent any.
pub(super) async fn unseen(files: Option<&Document>) {
    if let Some(files) = files {
        remove_all(files).await;
    }
}

/// Removes the files of a request (`removeAllUploadedFiles`).
pub(super) async fn remove_all(files: &Document) {
    for list in files.values() {
        let paths: Vec<String> = match list {
            Bson::Array(list) => {
                list.iter().filter_map(|file| file.as_document()?.get_str("path").ok().map(str::to_owned)).collect()
            }
            Bson::Document(one) => one.get_str("path").ok().map(str::to_owned).into_iter().collect(),
            _ => Vec::new(),
        };
        for path in paths {
            let _ = tokio::fs::remove_file(path).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_extension_of_a_name_is_the_one_of_node() {
        assert_eq!(extension_of("a.txt"), ".txt");
        assert_eq!(extension_of("archive.tar.gz"), ".gz");
        assert_eq!(extension_of(".bashrc"), "");
        assert_eq!(extension_of("name"), "");
        assert_eq!(extension_of("a."), ".");
    }

    #[tokio::test]
    async fn files_are_refused_by_the_settings_of_their_api() {
        let file = |size: i32, name: &str| doc! { "originalname": name, "size": size, "path": "/nowhere/x" };
        let files = doc! { "files": [file(10, "a.txt")] };
        let closed = doc! { "name": "up", "fileUpload": { "enable": false } };
        assert!(check(&closed, &files).await.is_err());
        let open = doc! { "name": "up" };
        assert!(check(&open, &files).await.is_ok());
        let only_files1 = doc! { "name": "up", "fileUpload": { "allowFileUploadFields": ["FILES1"] } };
        assert!(check(&only_files1, &files).await.is_err());
        let rules = doc! { "name": "up", "fileUpload": { "validations": { "files": { "maxFileSizeBytes": 5, "allowedExtensionsArr": [".TXT"] } } } };
        let Err(Thrown::Errors(errors)) = check(&rules, &files).await else { panic!("refused") };
        assert_eq!(errors.len(), 1, "the size only : the extension is allowed in any case");
    }
}
