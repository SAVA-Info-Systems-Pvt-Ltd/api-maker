//! The fixes of the page as changes of the repository (`repository` of each action of a finding) : what a button of
//! the page changes, said as the files of the git repository of the account to create or change, so that a person or
//! an AI agent working on the repository makes the change the button makes. Worked out from the snapshot with what
//! the actions themselves use ([`crate::security::fix_templates`], [`crate::security::code::patch`],
//! [`super::freeze_grants`]) : the same code, names, patches and grants.
//!
//! Each change (`changes`) is one of :
//!
//! - `CREATE` : a new file and its `content` (a hook : its YAML and its code ; new settings) ;
//! - `REPLACE` : the whole `content` of a file (a hook rewritten, settings written again) ;
//! - `EDIT` : lines of a file, from `line` (from 1), the `lines` lines `before` become `after` (no line : `after` is
//!   added before `line`) ;
//! - `DELETE` : a file which goes ;
//! - `SET` : a `key` of a YAML file (`apisRegex.allInstances`) gets a `value` ;
//! - `ADD`, `REMOVE` : `values` added to, or taken out of, a list of a YAML file (`queryParams.instanceNames`).
//!
//! Code changes say their `language` (as the editors name it : `typescript`). A fix which needs what
//! only its dialog asks (the column which says who owns a row), or whose change is not in the repository (the
//! secrets), has a `note` which says so.

use std::collections::{HashMap, HashSet};

use am_sandbox::Family;
use am_value::js::value::{is_truthy, to_text};
use bson::{Bson, Document, doc};

use super::{COLLECTION_SETTINGS, Hook, PAGE_SECRETS, Snapshot, custom_api_settings_path, git_path, hook_git_folder};
use crate::git::code_files;
use crate::git::kinds::SyncType;
use crate::security::code::{patch, place};
use crate::security::fix_templates;
use crate::sites::models::Model;

/// How many values one list of a change names at most : the grants a freeze writes for thousands of tables are the
/// button's to write, the change says how many it leaves out (`omitted`).
const LIST_LIMIT: usize = 2000;

/// The language a YAML file is shown in.
const YAML: &str = "yaml";

/// A text of the parameters of an action, trimmed : empty when it is not given.
fn text_of(params: &Document, name: &str) -> String {
    params.get(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default().trim().to_owned()
}

/// The texts of a list of the parameters.
fn texts_of(params: &Document, name: &str) -> Vec<String> {
    params.get_array(name).map(|items| items.iter().map(to_text).collect()).unwrap_or_default()
}

/// A place in a text the parameters name : a number which is no less than zero.
fn offset_of(params: &Document, name: &str) -> Option<usize> {
    match params.get(name)? {
        Bson::Int32(number) => usize::try_from(*number).ok(),
        Bson::Int64(number) => usize::try_from(*number).ok(),
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a whole number no less than zero")]
        Bson::Double(number) if number.fract() == 0.0 && *number >= 0.0 => Some(*number as usize),
        _ => None,
    }
}

/// The YAML of a new item, as a commit writes it : its keys in order.
fn yaml_of(item: Document) -> String {
    crate::git::write::yaml_of(crate::sorting::sorted(&Bson::Document(item), None))
}

/// The lines two texts differ by ([`Changes::edit`]).
#[derive(Debug, PartialEq, Eq)]
struct Changed {
    /// The first line which differs, from 1.
    line: usize,
    /// How many lines of `before` from there differ (none : lines are added before `line`),
    lines: usize,
    /// and how many lines of `after` take their place (none : the lines go).
    new_lines: usize,
    /// Those lines, in `before` and in `after`.
    before: String,
    after: String,
}

/// [`Changed`] : `None` for the same text.
fn changed_lines(before: &str, after: &str) -> Option<Changed> {
    if before == after {
        return None;
    }
    let old: Vec<&str> = before.split('\n').collect();
    let new: Vec<&str> = after.split('\n').collect();
    let mut start = 0;
    while start < old.len() && start < new.len() && old[start] == new[start] {
        start += 1;
    }
    let (mut old_end, mut new_end) = (old.len(), new.len());
    while old_end > start && new_end > start && old[old_end - 1] == new[new_end - 1] {
        old_end -= 1;
        new_end -= 1;
    }
    Some(Changed {
        line: start + 1,
        lines: old_end - start,
        new_lines: new_end - start,
        before: old[start..old_end].join("\n"),
        after: new[start..new_end].join("\n"),
    })
}

/// The changes of one fix, as they are found.
#[derive(Debug, Default)]
struct Changes {
    list: Vec<Bson>,
    note: Option<String>,
}

impl Changes {
    fn push(&mut self, change: Document) {
        self.list.push(Bson::Document(change));
    }

    fn create(&mut self, file: &str, language: &str, content: &str) {
        self.push(doc! { "change": "CREATE", "file": file, "language": language, "content": content });
    }

    fn replace(&mut self, file: &str, language: &str, content: &str) {
        self.push(doc! { "change": "REPLACE", "file": file, "language": language, "content": content });
    }

    fn delete(&mut self, file: &str) {
        self.push(doc! { "change": "DELETE", "file": file });
    }

    /// The lines of a file which change for its code to go from `before` to `after` : `what` says what the code is,
    /// for a file the scan could not name.
    fn edit(&mut self, file: Option<&str>, what: &str, language: &str, before: &str, after: &str) {
        let Some(changed) = changed_lines(before, after) else { return };
        let number = |count: usize| i64::try_from(count).unwrap_or(i64::MAX);
        let mut change = doc! { "change": "EDIT" };
        match file {
            Some(file) => change.insert("file", file),
            None => change.insert("what", what),
        };
        change.insert("language", language);
        change.insert("line", number(changed.line));
        change.insert("lines", number(changed.lines));
        change.insert("newLines", number(changed.new_lines));
        change.insert("before", changed.before);
        change.insert("after", changed.after);
        self.push(change);
    }

    /// The code of a file written again : the lines which change when they are few, else the whole file.
    fn rewrite(&mut self, file: &str, language: &str, before: Option<&str>, after: &str) {
        match before.and_then(|before| changed_lines(before, after).map(|changed| (before, changed))) {
            Some((before, changed)) if 2 * changed.lines.max(changed.new_lines) <= after.split('\n').count() => {
                self.edit(Some(file), "", language, before, after);
            }
            _ => self.replace(file, language, after),
        }
    }

    fn set(&mut self, file: &str, key: &str, value: impl Into<Bson>) {
        self.push(doc! { "change": "SET", "file": file, "key": key, "value": value.into() });
    }

    /// Values of a list of a YAML file, added or taken out (`change`), at most [`LIST_LIMIT`] of them.
    fn values(&mut self, change: &str, file: &str, key: &str, mut values: Vec<String>) {
        if values.is_empty() {
            return;
        }
        let omitted = values.len().saturating_sub(LIST_LIMIT);
        values.truncate(LIST_LIMIT);
        let mut out = doc! { "change": change, "file": file, "key": key, "values": values };
        if omitted > 0 {
            out.insert("omitted", i64::try_from(omitted).unwrap_or(i64::MAX));
        }
        self.push(out);
    }

    fn noted(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    /// The `repository` of the action : `None` when there is nothing to say.
    fn done(self) -> Option<Document> {
        if self.list.is_empty() && self.note.is_none() {
            return None;
        }
        let mut out = doc! { "changes": self.list };
        if let Some(note) = self.note {
            out.insert("note", note);
        }
        Some(out)
    }
}

/// A fix said only in words : the change can not be made from the repository, or needs what the dialog asks.
fn only_note(note: impl Into<String>) -> Option<Document> {
    Changes::default().noted(note).done()
}

/// What the fixes of one scan share.
struct Fixes<'a> {
    snapshot: &'a Snapshot,
    /// What freezing the broad flags of a group writes, by the id of the group : the grants are read once for every
    /// flag of it.
    frozen: HashMap<String, Vec<(&'static str, String)>>,
}

/// Puts the change of the repository each action of each finding makes into the action (`repository`).
pub(super) fn attach(snapshot: &Snapshot, findings: &mut [Document]) {
    let mut fixes = Fixes { snapshot, frozen: HashMap::new() };
    for finding in findings.iter_mut() {
        let target = finding.get_document("target").cloned().unwrap_or_default();
        let Ok(actions) = finding.get_array_mut("actions") else { continue };
        for action in actions.iter_mut().filter_map(Bson::as_document_mut) {
            if let Some(repository) = fixes.repository(&target, action) {
                action.insert("repository", repository);
            }
        }
    }
}

impl<'a> Fixes<'a> {
    fn repository(&mut self, target: &Document, action: &Document) -> Option<Document> {
        let params = action.get_document("params").cloned().unwrap_or_default();
        match action.get_str("kind").unwrap_or_default() {
            "NARROW_GROUP" => self.narrow_group(&params),
            "REVOKE_GRANT" => self.revoke_grant(&params),
            "ADD_ROW_SCOPE_HOOK" => self.row_scope_hook(target, &params),
            "REPLACE_HOOK_CODE" => self.replace_hook_code(target, &params),
            "ADD_INTERNAL_GUARD" => self.internal_guard(&params),
            "SET_HOOK_GROUPS" => self.hook_groups(&params),
            "ACTIVATE_HOOK" => self.activate_hook(&params),
            "REQUIRE_PERSON_TOKEN" => self.person_token(target, &params),
            "ADD_TOKEN_FIELD" => self.token_field(&params),
            "REQUIRE_TOKEN_ACCESS" => self.token_access(&params),
            "APPLY_CODE_FIX" => self.code_fix(target, &params),
            "OPEN_PAGE" if action.get_str("description").ok() == Some(PAGE_SECRETS) => only_note(
                "The secrets are kept by the server, not in the repository : this change is made on the Secrets page of the admin panel (or ask the person who manages the secrets).",
            ),
            _ => None,
        }
    }

    /// The instance, database and collection a finding is about.
    fn collection_of(target: &Document) -> Option<(String, String, String)> {
        let text = |name: &str| target.get_str(name).ok().filter(|text| !text.is_empty()).map(str::to_owned);
        Some((text("instanceName")?, text("databaseName")?, text("collectionName")?))
    }

    /// The group an action names, and its YAML.
    fn group(&self, params: &Document) -> Option<(&'a super::Group, String)> {
        let id = text_of(params, "groupId");
        let group = self.snapshot.groups.iter().find(|group| !id.is_empty() && group.id == id)?;
        Some((group, git_path(SyncType::Groups, &group.name, crate::git::kinds::YAML)))
    }

    /// The hook an action names (`hookId`, in the document `hookDocId`).
    fn hook(&self, params: &Document) -> Option<&'a Hook> {
        let (id, document) = (text_of(params, "hookId"), text_of(params, "hookDocId"));
        self.snapshot
            .hooks
            .iter()
            .find(|hook| !id.is_empty() && hook.hook_id == id && (document.is_empty() || hook.doc_id == document))
    }

    /// The YAML of a hook.
    fn hook_yaml(&self, hook: &Hook) -> String {
        let (kind, folder) = hook_git_folder(hook, self.snapshot);
        code_files::hook_yaml_file(kind, &folder)
    }

    /// `NARROW_GROUP` : the flag off in the YAML of the group ; frozen, the flags below it off too, and what the
    /// group reaches today written as explicit grants, the ones it does not have yet.
    fn narrow_group(&mut self, params: &Document) -> Option<Document> {
        let flag = text_of(params, "flag");
        let (group, file) = self.group(params)?;
        if !group.flag(&flag) {
            return None;
        }
        let mut changes = Changes::default();
        changes.set(&file, &format!("apisRegex.{flag}"), false);
        if params.get_str("mode").ok() != Some("freeze") || !super::is_freezable(&flag) {
            return changes.done();
        }
        for below in super::flags_below(&flag).iter().filter(|below| group.flag(below)) {
            changes.set(&file, &format!("apisRegex.{below}"), false);
        }
        let snapshot = self.snapshot;
        let grants =
            self.frozen.entry(group.id.clone()).or_insert_with(|| super::freeze_grants(snapshot, &group.id)).clone();
        for field in ["instanceNames", "databaseNames", "collectionNames", "supportedApiNames"] {
            let mut seen: HashSet<String> = group.granted(field).into_iter().collect();
            let added: Vec<String> = grants
                .iter()
                .filter(|(of, _)| *of == field)
                .filter(|(_, value)| seen.insert(value.clone()))
                .map(|(_, value)| value.clone())
                .collect();
            changes.values("ADD", &file, &format!("queryParams.{field}"), added);
        }
        changes.done()
    }

    /// `REVOKE_GRANT` : the grants taken out of their list in the YAML of the group.
    fn revoke_grant(&self, params: &Document) -> Option<Document> {
        let field = text_of(params, "grantField");
        let (group, file) = self.group(params)?;
        let granted: HashSet<String> = group.granted(&field).into_iter().collect();
        let revoked: Vec<String> =
            texts_of(params, "grantValues").into_iter().filter(|value| granted.contains(value)).collect();
        let mut changes = Changes::default();
        changes.values("REMOVE", &file, &format!("queryParams.{field}"), revoked);
        changes.done()
    }

    /// `ADD_ROW_SCOPE_HOOK` : a hook folder of its own, its YAML (the place of the hook, after the pre-hooks the
    /// collection has) and its code, in the language of the hooks which run there ; the name the button gives it.
    fn row_scope_hook(&self, target: &Document, params: &Document) -> Option<Document> {
        let (instance, database, collection) = Self::collection_of(target)?;
        let level =
            Some(text_of(params, "level")).filter(|level| !level.is_empty()).unwrap_or_else(|| "COLLECTION".to_owned());
        let of_collection = match level.as_str() {
            "COLLECTION" => true,
            "DATABASE" => false,
            _ => return None,
        };
        let family = Family::of_language(Some(text_of(params, "codeLanguage").as_str()))?;
        let code = match fix_templates::row_scope_code_of_action(
            params,
            (&instance, &database, &collection),
            &level,
            family,
            Some(self.snapshot.now),
        ) {
            Ok(code) => code,
            Err(asked) => {
                return only_note(format!("{asked} The dialog of this fix asks for it, then writes the hook."));
            }
        };
        // The pre-hooks of the document the hook goes into : the one of the collection (or of its database).
        let placed = |hook: &&Hook| {
            hook.level == level
                && hook.instance_name == instance
                && hook.database_name.as_deref() == Some(database.as_str())
                && (!of_collection || hook.collection_name.as_deref() == Some(collection.as_str()))
        };
        let document = self.snapshot.hooks.iter().find(placed).map(|hook| hook.doc_id.clone());
        let siblings: Vec<&Hook> =
            self.snapshot.hooks.iter().filter(placed).filter(|hook| Some(&hook.doc_id) == document.as_ref()).collect();
        let taken: Vec<String> = siblings.iter().map(|hook| hook.name.clone()).collect();
        let wanted = Some(text_of(params, "hookName"))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| fix_templates::default_row_scope_hook_name(&collection).trim().to_owned());
        let name = fix_templates::free_name(&wanted, &taken);

        let (kind, model) = if of_collection {
            (SyncType::CollectionHooks, Model::CollectionHooks)
        } else {
            (SyncType::DatabaseHooks, Model::DatabaseHooks)
        };
        let mut place = doc! { "instanceName": &instance, "databaseName": &database };
        if of_collection {
            place.insert("collectionName", &collection);
        }
        let taken_folders = self.snapshot.hook_folders_taken.get(&level).cloned().unwrap_or_default();
        let folder = crate::git::hooks::folder_of_new_hook(model, &place, &name, &taken_folders);
        let mut yaml = place;
        yaml.insert("active", true);
        yaml.insert("hookType", "pre");
        yaml.insert("order", i64::try_from(siblings.len() + 1).unwrap_or(i64::MAX));
        yaml.insert("name", &name);
        yaml.insert("isActive", true);
        yaml.insert("runOnNativeProcess", false);
        yaml.insert("codeLanguage", family.language().0);
        let runtime = text_of(params, "codeRuntime");
        if !runtime.is_empty() {
            yaml.insert("codeRuntime", runtime);
        }
        let groups = texts_of(params, "groupNames");
        if !groups.is_empty() {
            yaml.insert("groupNames", groups);
        }
        let mut changes = Changes::default();
        changes.create(&code_files::hook_yaml_file(kind, &folder), YAML, &yaml_of(yaml));
        changes.create(
            &code_files::hook_code_file(kind, &folder, Some(family.language().0)),
            family.language().1,
            &code,
        );
        changes.done()
    }

    /// `REPLACE_HOOK_CODE` : the code of the hook written again as the row scoping hook of the report.
    fn replace_hook_code(&self, target: &Document, params: &Document) -> Option<Document> {
        let hook = self.hook(params)?;
        if !matches!(hook.level.as_str(), "COLLECTION" | "API") {
            return None;
        }
        let (instance, database, collection) = Self::collection_of(target)?;
        let language = Some(text_of(params, "codeLanguage"))
            .filter(|language| !language.is_empty())
            .or_else(|| hook.language.clone())
            .unwrap_or_else(|| "typescript".to_owned());
        let family = Family::of_language(Some(language.as_str()))?;
        let code = match fix_templates::row_scope_code_of_action(
            params,
            (&instance, &database, &collection),
            "COLLECTION",
            family,
            Some(self.snapshot.now),
        ) {
            Ok(code) => code,
            Err(asked) => {
                return only_note(format!("{asked} The dialog of this fix asks for it, then writes the code."));
            }
        };
        if hook.code.trim() == code.trim() {
            return None;
        }
        let file = super::hook_git_path(hook, self.snapshot);
        let mut changes = Changes::default();
        if hook.family() == Some(family) {
            changes.rewrite(&file, family.language().1, Some(hook.code.as_str()), &code);
        } else {
            // Another language : another file, and the YAML says the language.
            let (kind, folder) = hook_git_folder(hook, self.snapshot);
            changes.set(&code_files::hook_yaml_file(kind, &folder), "codeLanguage", family.language().0);
            changes.delete(&file);
            changes.create(
                &code_files::hook_code_file(kind, &folder, Some(family.language().0)),
                family.language().1,
                &code,
            );
        }
        changes.done()
    }

    /// `ADD_INTERNAL_GUARD` : the lines of the guard at the top of `main` of the hook.
    fn internal_guard(&self, params: &Document) -> Option<Document> {
        let hook = self.hook(params)?;
        let family = hook.family()?;
        if hook.analysis.guards_internal_calls {
            return None;
        }
        let Some(after) = patch::add_internal_guard(&hook.code, family) else {
            return only_note(format!(
                "Hook \"{}\" has no main function to put the guard in : add \"{}\" at the top of its main by hand.",
                hook.name,
                fix_templates::internal_guard(family).join(" ")
            ));
        };
        let mut changes = Changes::default();
        changes.edit(Some(&super::hook_git_path(hook, self.snapshot)), "", family.language().1, &hook.code, &after);
        changes.done()
    }

    /// `SET_HOOK_GROUPS` : the groups the hook runs for, in its YAML (none : every group).
    fn hook_groups(&self, params: &Document) -> Option<Document> {
        let hook = self.hook(params)?;
        let mut groups: Vec<String> = Vec::new();
        for group in texts_of(params, "groupNames").into_iter().map(|name| name.trim().to_owned()) {
            if !group.is_empty() && !groups.contains(&group) {
                groups.push(group);
            }
        }
        let mut changes = Changes::default();
        changes.set(&self.hook_yaml(hook), "groupNames", groups);
        changes.done()
    }

    /// `ACTIVATE_HOOK` : the hook switched on in its YAML.
    fn activate_hook(&self, params: &Document) -> Option<Document> {
        let hook = self.hook(params)?;
        let mut changes = Changes::default();
        changes.set(&self.hook_yaml(hook), "isActive", true);
        changes.done()
    }

    /// `REQUIRE_PERSON_TOKEN` : the settings of the collection written again with the auth providers, or made when
    /// it has none, with the name the button gives them.
    fn person_token(&self, target: &Document, params: &Document) -> Option<Document> {
        let (instance, database, collection) = Self::collection_of(target)?;
        let providers: Vec<String> = texts_of(params, "providerNames")
            .into_iter()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
        if providers.is_empty() {
            return None;
        }
        let settings = &self.snapshot.api_settings;
        let existing = settings.iter().find(|setting| {
            setting.instance_name == instance
                && setting.database_name == database
                && setting.collection_name == collection
                && setting.api_id == COLLECTION_SETTINGS
        });
        let name = existing.and_then(|existing| existing.name.clone()).unwrap_or_else(|| {
            let wanted = fix_templates::settings_name_of(&collection);
            let taken = |name: &str| settings.iter().any(|setting| setting.name.as_deref() == Some(name));
            let mut name = wanted.clone();
            let mut counter = 2;
            while taken(&name) {
                name = format!("{wanted} {counter}");
                counter += 1;
            }
            name
        });
        let closed = existing.and_then(|existing| existing.api_access_type.as_deref()) == Some("NO_ACCESS");
        // The route keeps the code without the line break at its end.
        let code = fix_templates::collection_settings_code(
            &name,
            &providers,
            existing.is_some_and(|existing| existing.enable_caching),
            existing.is_some_and(|existing| existing.accept_only_encrypted_data),
            if closed { "NO_ACCESS" } else { "TOKEN_ACCESS" },
        )
        .trim_end()
        .to_owned();
        let file = git_path(SyncType::InstanceApiSettings, &name, crate::git::kinds::CONFIG_TS);
        let mut changes = Changes::default();
        match existing {
            Some(existing) => changes.rewrite(&file, "typescript", Some(existing.code.as_str()), &code),
            None => {
                // What the route keeps of the code in the YAML too : whether the data has to come encrypted.
                let yaml = doc! {
                    "name": &name,
                    "instanceName": &instance,
                    "databaseName": &database,
                    "collectionName": &collection,
                    "apiId": COLLECTION_SETTINGS,
                    "active": true,
                    "acceptOnlyEncryptedData": false,
                };
                changes.create(
                    &git_path(SyncType::InstanceApiSettings, &name, crate::git::kinds::YAML),
                    YAML,
                    &yaml_of(yaml),
                );
                changes.create(&file, "typescript", &code);
            }
        }
        changes.done()
    }

    /// `ADD_TOKEN_FIELD` : the column put into the `select` of the code of the DB token generator.
    fn token_field(&self, params: &Document) -> Option<Document> {
        let field = text_of(params, "tokenField");
        if !patch::is_token_field(&field) {
            return None;
        }
        let (id, name) = (text_of(params, "providerId"), text_of(params, "providerName"));
        let provider = self.snapshot.auth_providers.iter().find(|provider| {
            if id.is_empty() { !name.is_empty() && provider.name == name } else { provider.id == id }
        })?;
        if !provider.is_db_token_generator() || patch::selects(provider.select.as_ref(), &field) {
            return None;
        }
        let Some(after) = patch::with_token_field(&provider.code, &field) else {
            return only_note(format!(
                "The code of \"{}\" has no object to add a \"select\" to. Add \"select: {{ {field}: 1 }}\" by hand.",
                provider.name
            ));
        };
        let file = code_files::settings_file(SyncType::AuthProviders, &doc! { "name": &provider.name })?;
        let mut changes = Changes::default();
        changes.edit(Some(&file), "", "typescript", &provider.code, &after);
        // Its YAML says the `select` the code says, once the route ran it.
        if let Some(select) = patch::token_field_select(&provider.code, &field, provider.select.as_ref()) {
            changes.set(&git_path(SyncType::AuthProviders, &provider.name, crate::git::kinds::YAML), "select", select);
        }
        changes.noted(format!("Persons have to log in again to get a token which carries \"{field}\".")).done()
    }

    /// `REQUIRE_TOKEN_ACCESS` : `IS_PUBLIC` turned to `TOKEN_ACCESS` in the code of the settings, of the Basic Info of
    /// the custom API, or of the settings of the system API.
    fn token_access(&self, params: &Document) -> Option<Document> {
        let snapshot = self.snapshot;
        let (settings, custom_api, system_api) =
            (text_of(params, "settingsId"), text_of(params, "customApiId"), text_of(params, "systemApiSettingsId"));
        // The YAML of the settings of a system API keeps their access too : it says the one of the code.
        let mut yaml = None;
        let (code, file) = if !settings.is_empty() {
            let setting = snapshot.api_settings.iter().find(|setting| setting.id == settings)?;
            if setting.api_access_type.as_deref() != Some(super::IS_PUBLIC) {
                return None;
            }
            let name = setting.name.as_ref()?;
            (&setting.code, git_path(SyncType::InstanceApiSettings, name, crate::git::kinds::CONFIG_TS))
        } else if !custom_api.is_empty() {
            let api = snapshot.custom_apis.iter().find(|api| api.id == custom_api)?;
            if api.api_access_type.as_deref() != Some(super::IS_PUBLIC) {
                return None;
            }
            (&api.basic_info, custom_api_settings_path(&api.name))
        } else if !system_api.is_empty() {
            let setting = snapshot.system_api_settings.iter().find(|setting| setting.id == system_api)?;
            if setting.api_access_type.as_deref() != Some(super::IS_PUBLIC) {
                return None;
            }
            yaml = Some(git_path(SyncType::SystemApiSettings, &setting.api_id, crate::git::kinds::YAML));
            (&setting.code, git_path(SyncType::SystemApiSettings, &setting.api_id, crate::git::kinds::CONFIG_TS))
        } else {
            return None;
        };
        let Some(after) = patch::token_access(code) else {
            return only_note(format!(
                "The code of `{file}` does not say IS_PUBLIC where the report can change it : set apiAccessType to TOKEN_ACCESS in it by hand."
            ));
        };
        let mut changes = Changes::default();
        changes.edit(Some(&file), "", "typescript", code, &after);
        if let Some(yaml) = yaml {
            changes.set(&yaml, "apiAccessType", "TOKEN_ACCESS");
        }
        changes.done()
    }

    /// `APPLY_CODE_FIX` : the change a rule of the code scan made for an issue, at its lines of the file of the code.
    fn code_fix(&self, target: &Document, params: &Document) -> Option<Document> {
        let (collection, document) = (text_of(params, "codeCollection"), text_of(params, "codeDocId"));
        let place = params.get_document("codePlace").ok()?;
        let unit = self
            .snapshot
            .code_units
            .iter()
            .find(|unit| unit.collection == collection && unit.doc_id == document && unit.place == *place)?;
        let (start, end) = (offset_of(params, "start")?, offset_of(params, "end")?);
        let replacement = params.get_str("replacement").unwrap_or_default();
        let after = place::replaced(&unit.code, start, end, replacement)?;
        let family = Family::of_language(Some(unit.language.as_str()))?;
        let what = format!(
            "the code of {} \"{}\"",
            super::code_kind_label(target.get_str("codeKind").unwrap_or(&unit.kind)),
            unit.name
        );
        let mut changes = Changes::default();
        changes.edit(unit.git_path.as_deref(), &what, family.language().1, &unit.code, &after);
        changes.done()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_two_texts_differ_by() {
        let changed = |line, lines, new_lines, before: &str, after: &str| {
            Some(Changed { line, lines, new_lines, before: before.to_owned(), after: after.to_owned() })
        };
        assert_eq!(changed_lines("a\nb\nc", "a\nB\nc"), changed(2, 1, 1, "b", "B"));
        // Lines added : none of before, the new ones of after.
        assert_eq!(changed_lines("a\nc", "a\nb1\nb2\nc"), changed(2, 0, 2, "", "b1\nb2"));
        // Lines taken away, and a line which becomes a blank one : told apart by the count of the new lines.
        assert_eq!(changed_lines("a\nb\nc", "a\nc"), changed(2, 1, 0, "b", ""));
        assert_eq!(changed_lines("a\nb\nc", "a\n\nc"), changed(2, 1, 1, "b", ""));
        // At the start and at the end.
        assert_eq!(changed_lines("a\nb", "x\na\nb"), changed(1, 0, 1, "", "x"));
        assert_eq!(changed_lines("a\nb\n", "a\nb\nc\n"), changed(3, 0, 1, "", "c"));
        assert_eq!(changed_lines("same", "same"), None);
    }

    #[test]
    fn a_file_written_again_shows_the_lines_which_change_when_they_are_few() {
        let before = "1\n2\n3\n4\n5\n6";
        let mut changes = Changes::default();
        changes.rewrite("f.ts", "typescript", Some(before), "1\n2\nthree\n4\n5\n6");
        changes.rewrite("g.ts", "typescript", Some(before), "a\nb\nc\nd\n5\n6");
        changes.rewrite("h.ts", "typescript", None, "x");
        let kinds: Vec<&str> = changes
            .list
            .iter()
            .filter_map(Bson::as_document)
            .filter_map(|change| change.get_str("change").ok())
            .collect();
        assert_eq!(kinds, ["EDIT", "REPLACE", "REPLACE"]);
    }

    #[test]
    fn a_list_names_so_many_values_and_says_how_many_it_leaves_out() {
        let mut changes = Changes::default();
        changes.values(
            "ADD",
            "g.yaml",
            "queryParams.supportedApiNames",
            (0..LIST_LIMIT + 5).map(|at| at.to_string()).collect(),
        );
        changes.values("ADD", "g.yaml", "queryParams.instanceNames", Vec::new());
        let done = changes.done().expect("changes");
        let list = done.get_array("changes").expect("a list");
        assert_eq!(list.len(), 1, "an empty list is no change");
        let change = list[0].as_document().expect("a change");
        assert_eq!(change.get_array("values").map(Vec::len).ok(), Some(LIST_LIMIT));
        assert_eq!(change.get_i64("omitted").ok(), Some(5));
        assert_eq!(Changes::default().done(), None);
        assert_eq!(
            only_note("why").and_then(|done| done.get_str("note").ok().map(str::to_owned)).as_deref(),
            Some("why")
        );
    }
}
