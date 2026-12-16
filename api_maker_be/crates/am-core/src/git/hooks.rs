//! The hooks of the instances, the databases, the tables, the APIs of tables and the system APIs in the repository :
//! one folder per hook, named by the name the hook was given.
//!
//! ```text
//! src/collection_hooks/Row_scope-customers/Row_scope-customers.ts    the code of the hook
//! src/collection_hooks/Row_scope-customers/Row_scope-customers.yaml  the hook without its code
//! ```
//!
//! The database keeps the hooks of one place (an instance, a database, a table, an API) in one row, a list of hooks
//! before the APIs (`preHooks`) and one after them (`postHooks`). The YAML of a hook says all of it : the place of
//! its row (`instanceName`, `databaseName`, `collectionName`, `apiId`), the `guid` of the row, the list it is in
//! (`hookType` : `pre` or `post`) and where (`order`, from 1). A pull puts the hooks of a place back into one row.
//!
//! Two hooks of a part can have one name (`Check access` on two tables, a hook before and one after a table) : the
//! oldest one (by the id of the hook, which says when it was made) keeps the name, the next one gets what tells it
//! apart (`Check_access--orders`, the table), then a number. Names are compared without case : the disk of the local
//! client may not tell `Audit` from `audit`.
//!
//! Repositories written before have one folder per row of hooks (its guid, or `<instance> -- <database> -- <table>`
//! before July 2026), with the YAML of the row and `pre-hooks/<name>.ts`, `post-hooks/<name>.ts` :
//! they are still read ([`is_hook_yaml`] tells them apart), and a commit writes them as they are written today.

use std::collections::{HashMap, HashSet};

use bson::{Bson, Document};

use am_value::js::value::{is_truthy, to_text};

use super::kinds::{self, SyncType, sub};
use super::write::lean;
use crate::sites::models::Model;

/// The parts whose items are hooks.
pub const KINDS: [SyncType; 5] = [
    SyncType::InstanceHooks,
    SyncType::DatabaseHooks,
    SyncType::CollectionHooks,
    SyncType::InstanceApiHooks,
    SyncType::SystemApiHooks,
];

/// Whether the items of a part are hooks, one folder each.
#[must_use]
pub fn is_kind(kind: SyncType) -> bool {
    KINDS.contains(&kind)
}

/// Whether the rows of a model are rows of hooks.
#[must_use]
pub fn is_model(model: Model) -> bool {
    !place_keys(model).is_empty()
}

/// What names the place of a row of hooks, from the instance to the API : one row of an account for each place.
#[must_use]
pub fn place_keys(model: Model) -> &'static [&'static str] {
    match model {
        Model::InstanceHooks => &["instanceName"],
        Model::DatabaseHooks => &["instanceName", "databaseName"],
        Model::CollectionHooks => &["instanceName", "databaseName", "collectionName"],
        Model::InstanceApiHooks => &["instanceName", "databaseName", "collectionName", "apiId"],
        Model::SystemApiHooks => &["apiId"],
        _ => &[],
    }
}

/// The place of a row of hooks as one text : what tells the rows of an account apart.
#[must_use]
pub fn place_of(model: Model, row: &Document) -> String {
    place_keys(model)
        .iter()
        .map(|key| row.get(*key).filter(|value| !matches!(value, Bson::Null | Bson::Undefined)).map(to_text))
        .map(Option::unwrap_or_default)
        .collect::<Vec<_>>()
        .join("\u{0}")
}

/// The shortest part of a place which tells a hook from another one of the same name : the table, the database, the
/// instance, the API.
fn qualifier_of(model: Model, row: &Document) -> String {
    let text = |key: &str| row.get(key).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default();
    let short = match model {
        Model::InstanceHooks => text("instanceName"),
        Model::DatabaseHooks => text("databaseName"),
        Model::CollectionHooks => text("collectionName"),
        Model::InstanceApiHooks => [text("collectionName"), text("apiId")]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" -- "),
        Model::SystemApiHooks => text("apiId"),
        _ => String::new(),
    };
    kinds::folder_name(&short)
}

/// The two lists of hooks of a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum List {
    /// The hooks before the APIs (`preHooks`).
    Pre,
    /// The hooks after the APIs (`postHooks`).
    Post,
}

impl List {
    /// Both, in the order a row writes them.
    pub const ALL: [Self; 2] = [Self::Pre, Self::Post];

    /// The field of the row.
    #[must_use]
    pub fn key(self) -> &'static str {
        match self {
            Self::Pre => "preHooks",
            Self::Post => "postHooks",
        }
    }

    /// What the YAML of a hook says (`hookType`).
    #[must_use]
    pub fn hook_type(self) -> &'static str {
        match self {
            Self::Pre => "pre",
            Self::Post => "post",
        }
    }

    /// The part of an item a file of the hook is (`EGitSyncSubType`).
    #[must_use]
    pub fn sub(self) -> &'static str {
        match self {
            Self::Pre => sub::PRE_HOOKS,
            Self::Post => sub::POST_HOOKS,
        }
    }

    /// The folder of the hooks of a list in a folder of a row of a repository written before (`pre-hooks`).
    #[must_use]
    pub fn folder(self) -> &'static str {
        match self {
            Self::Pre => kinds::PRE_HOOKS,
            Self::Post => kinds::POST_HOOKS,
        }
    }

    /// The list a `hookType` names : `pre` or `post`, in any case, `pre-hooks` and `PRE_HOOKS` too.
    #[must_use]
    pub fn of_hook_type(value: &Bson) -> Option<Self> {
        let Bson::String(text) = value else { return None };
        match text.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "pre" | "pre-hooks" | "prehooks" => Some(Self::Pre),
            "post" | "post-hooks" | "posthooks" => Some(Self::Post),
            _ => None,
        }
    }
}

/// Where the file of the code of a hook of a repository written before is today, when no other hook of its part has
/// its name : `src/Collection hooks/orders/pre-hooks/check it.ts`, in the folder of its row, is
/// `src/collection_hooks/check_it/check_it.ts`. Any other path is where [`kinds::path_of_today`] puts it.
#[must_use]
pub fn path_of_today(path: &str) -> String {
    let today = kinds::path_of_today(path);
    let parts: Vec<&str> = today.split('/').collect();
    let of_hooks = parts.len() >= 5
        && parts[0] == kinds::SRC
        && SyncType::of_folder(parts[1]).is_some_and(is_kind)
        && matches!(parts[3], kinds::PRE_HOOKS | kinds::POST_HOOKS);
    let Some(file) = parts.last().filter(|_| of_hooks) else { return today };
    // `<name>.<extension>`.
    let (stem, extension) = match file.rfind('.').filter(|at| *at > 0) {
        Some(at) => (&file[..at], &file[at..]),
        None => (*file, ""),
    };
    let folder = if parts.len() > 5 { parts[4] } else { stem };
    super::write::code_path(&format!("{}/{}/{folder}", kinds::SRC, parts[1]), folder, extension)
}

/// The hooks of a list of a row, as documents (what is no document is an empty one, a list which is no list none).
#[must_use]
pub fn hooks_of(row: &Document, list: List) -> Vec<Document> {
    match row.get(list.key()) {
        Some(Bson::Array(hooks)) => hooks.iter().map(|hook| hook.as_document().cloned().unwrap_or_default()).collect(),
        _ => Vec::new(),
    }
}

/// The id of a hook (or of a row) as a text, empty when it has none.
#[must_use]
pub fn id_of(document: &Document) -> String {
    document.get("_id").filter(|id| is_truthy(id)).map(|id| to_text(&lean(id.clone()))).unwrap_or_default()
}

/// A hook of the rows given to [`folders`], and the folder it has in the repository.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    /// Where its row is among the rows.
    pub row: usize,
    /// The list it is in.
    pub list: List,
    /// Where it is in its list.
    pub position: usize,
    /// The id of the hook, empty when it has none.
    pub hook_id: String,
    /// The name of its folder.
    pub folder: String,
}

/// The folders of the hooks of the rows of a part ([`folders`]).
#[derive(Debug, Clone, Default)]
pub struct Folders {
    /// Every hook, in the order the rows and their lists have them.
    pub placed: Vec<Placed>,
}

impl Folders {
    /// The folder of a hook of a row.
    #[must_use]
    pub fn of_hook(&self, row: usize, list: List, position: usize) -> Option<&str> {
        self.placed
            .iter()
            .find(|placed| placed.row == row && placed.list == list && placed.position == position)
            .map(|placed| placed.folder.as_str())
    }

    /// The hook of an id.
    #[must_use]
    pub fn of_hook_id(&self, hook_id: &str) -> Option<&Placed> {
        (!hook_id.is_empty()).then(|| self.placed.iter().find(|placed| placed.hook_id == hook_id)).flatten()
    }

    /// The hook a folder is of, by the name of the folder (in any case, as a disk which does not tell cases apart
    /// names it).
    #[must_use]
    pub fn of_folder(&self, folder: &str) -> Option<&Placed> {
        let wanted = folder.to_lowercase();
        self.placed.iter().find(|placed| placed.folder.to_lowercase() == wanted)
    }

    /// The hooks of a row.
    pub fn of_row(&self, row: usize) -> impl Iterator<Item = &Placed> {
        self.placed.iter().filter(move |placed| placed.row == row)
    }
}

/// The name of the folder of a hook before what tells it from another one : its name as a folder takes it, `hook`
/// for a hook without a name.
#[must_use]
pub fn base_folder(hook: &Document) -> String {
    let name = hook.get("name").filter(|name| is_truthy(name)).map(to_text).unwrap_or_default();
    let folder = kinds::folder_name(&name);
    if folder.is_empty() { "hook".to_owned() } else { folder }
}

/// Names the folders of all the hooks of the rows of one part of an account. Every hook gets its name as a folder
/// takes it ([`base_folder`]); a name another hook has already (in any case) gets what tells the hook apart : the
/// shortest part of its place (`Check_access--orders`), then a number (`Check_access--orders--2`). The oldest hooks
/// are named first (by their ids, an ObjectId says when it was made, then by the guid of their row, their list and
/// their place there), so a hook which is added never takes the folder of another one.
#[must_use]
pub fn folders(model: Model, rows: &[Document]) -> Folders {
    struct Hook {
        row: usize,
        list: List,
        position: usize,
        hook_id: String,
        guid: String,
        base: String,
    }
    let mut hooks: Vec<Hook> = Vec::new();
    for (row_at, row) in rows.iter().enumerate() {
        let guid = row.get("guid").filter(|guid| is_truthy(guid)).map(to_text).unwrap_or_default();
        for list in List::ALL {
            for (position, hook) in hooks_of(row, list).iter().enumerate() {
                hooks.push(Hook {
                    row: row_at,
                    list,
                    position,
                    hook_id: id_of(hook),
                    guid: guid.clone(),
                    base: base_folder(hook),
                });
            }
        }
    }
    // The hooks without an id last : a pull gives them one, which names them from then on.
    hooks.sort_by(|left, right| {
        (left.hook_id.is_empty(), &left.hook_id, &left.guid, left.list == List::Post, left.position, left.row).cmp(&(
            right.hook_id.is_empty(),
            &right.hook_id,
            &right.guid,
            right.list == List::Post,
            right.position,
            right.row,
        ))
    });
    let mut taken: HashSet<String> = HashSet::new();
    let mut placed = Vec::with_capacity(hooks.len());
    for hook in hooks {
        let folder = first_free(&hook.base, &qualifier_of(model, &rows[hook.row]), &taken);
        taken.insert(folder.to_lowercase());
        placed.push(Placed { row: hook.row, list: hook.list, position: hook.position, hook_id: hook.hook_id, folder });
    }
    placed.sort_by_key(|placed| (placed.row, placed.list == List::Post, placed.position));
    Folders { placed }
}

/// The first name of a folder of a hook no other hook has (`taken`, in small letters) : its name as a folder takes it,
/// then with what tells it apart (`Check_access--orders`), then a number (`Check_access--orders--2`).
fn first_free(base: &str, qualifier: &str, taken: &HashSet<String>) -> String {
    let mut candidates = vec![base.to_owned()];
    if !qualifier.is_empty() && qualifier.to_lowercase() != base.to_lowercase() {
        candidates.push(format!("{base}--{qualifier}"));
    }
    let last = candidates.last().cloned().unwrap_or_else(|| base.to_owned());
    candidates
        .into_iter()
        .chain((2..).map(|number| format!("{last}--{number}")))
        .find(|candidate| !taken.contains(&candidate.to_lowercase()))
        .unwrap_or(last)
}

/// The folder a hook added now to a row of `model` gets (`row` names its place) : the newest hook is named last
/// ([`folders`]), so it takes the first of its names no hook of the part has (`taken`, the folders of the part in
/// small letters).
#[must_use]
pub fn folder_of_new_hook(model: Model, row: &Document, name: &str, taken: &HashSet<String>) -> String {
    first_free(&base_folder(&bson::doc! { "name": name }), &qualifier_of(model, row), taken)
}

/// The YAML of a hook as a document : the place and the `guid` of its row (and `active` of the row), its list
/// (`hookType`), where it is in it (`order`, from 1), and the hook without its code.
#[must_use]
pub fn hook_document(model: Model, row: &Document, list: List, position: usize, hook: &Document) -> Document {
    let mut out = Document::new();
    for key in place_keys(model) {
        if let Some(value) = row.get(*key) {
            out.insert(*key, value.clone());
        }
    }
    for key in ["guid", "active"] {
        if let Some(value) = row.get(key) {
            out.insert(key, value.clone());
        }
    }
    out.insert("hookType", list.hook_type());
    out.insert("order", i64::try_from(position + 1).unwrap_or(i64::MAX));
    for (key, value) in hook {
        if !matches!(key.as_str(), "hookCode" | "hookCodeJS" | "hookCodeMap") {
            out.insert(key.clone(), value.clone());
        }
    }
    out
}

/// Whether the YAML of a folder of a part of hooks is the YAML of one hook ([`hook_document`]), and not the one of a
/// row of hooks of a repository written before (`preHooks`, `postHooks`).
#[must_use]
pub fn is_hook_yaml(item: &Document) -> bool {
    item.get("hookType").and_then(List::of_hook_type).is_some()
        && !item.contains_key("preHooks")
        && !item.contains_key("postHooks")
}

/// A hook read from its folder : its row (the place, the `guid`, `active`), its list, where it is in it, and the
/// hook itself (with its code).
#[derive(Debug, Clone)]
pub struct ReadHook {
    /// The name of the folder it was read from.
    pub folder: String,
    /// The fields of its row : the place, the `guid`, `active`.
    pub row: Document,
    /// The list it is in.
    pub list: List,
    /// Where it is in its list, as the YAML says (`order`).
    pub order: f64,
    /// The hook.
    pub hook: Document,
}

impl ReadHook {
    /// A hook of the YAML of its folder ([`is_hook_yaml`]), its code not read yet.
    #[must_use]
    pub fn of_yaml(model: Model, folder: &str, mut item: Document) -> Option<Self> {
        let list = item.get("hookType").and_then(List::of_hook_type)?;
        item.remove("hookType");
        let order = match item.remove("order") {
            Some(order) => {
                let number = am_value::js::value::to_number(&order);
                if number.is_finite() { number } else { f64::MAX }
            }
            None => f64::MAX,
        };
        let mut row = Document::new();
        for key in place_keys(model).iter().copied().chain(["guid", "active"]) {
            if let Some(value) = item.remove(key) {
                row.insert(key, value);
            }
        }
        Some(Self { folder: folder.to_owned(), row, list, order, hook: item })
    }
}

/// The rows of hooks read one folder per hook : the hooks of one place in one row, each list in the order the YAML
/// gives (`order`, then the name of the folder). The `guid` of a row is the first one its hooks give (by the names of
/// their folders), `active` too. Each row comes with the folders it was read from.
#[must_use]
pub fn rows_of(model: Model, mut read: Vec<ReadHook>) -> Vec<(Document, Vec<String>)> {
    read.sort_by(|left, right| left.folder.cmp(&right.folder));
    let mut places: Vec<String> = Vec::new();
    let mut by_place: HashMap<String, Vec<ReadHook>> = HashMap::new();
    for hook in read {
        let place = place_of(model, &hook.row);
        if !by_place.contains_key(&place) {
            places.push(place.clone());
        }
        by_place.entry(place).or_default().push(hook);
    }
    let mut rows = Vec::with_capacity(places.len());
    for place in places {
        let Some(mut hooks) = by_place.remove(&place) else { continue };
        let mut row = Document::new();
        for key in place_keys(model) {
            if let Some(value) = hooks.iter().find_map(|hook| hook.row.get(*key)) {
                row.insert(*key, value.clone());
            }
        }
        if let Some(guid) = hooks.iter().find_map(|hook| hook.row.get("guid").filter(|guid| is_truthy(guid))) {
            row.insert("guid", guid.clone());
        }
        if let Some(active) = hooks.iter().find_map(|hook| hook.row.get("active")) {
            row.insert("active", active.clone());
        }
        hooks.sort_by(|left, right| left.order.total_cmp(&right.order).then_with(|| left.folder.cmp(&right.folder)));
        let folders: Vec<String> = hooks.iter().map(|hook| hook.folder.clone()).collect();
        for list in List::ALL {
            let of_list: Vec<Bson> = hooks
                .iter()
                .filter(|hook| hook.list == list)
                .map(|hook| {
                    let mut one = hook.hook.clone();
                    if hook.order.is_finite() && hook.order >= 1.0 && hook.order < f64::from(u32::MAX) {
                        one.insert(ORDER, hook.order);
                    }
                    Bson::Document(one)
                })
                .collect();
            row.insert(list.key(), of_list);
        }
        rows.push((row, folders));
    }
    rows
}

/// The hooks of `incoming` put into `row` : a hook of the same id (in either list) is replaced where the incoming one
/// says (its list, its place in the order of `incoming`), the others are added at their places. The hooks of `row`
/// which `incoming` does not have stay.
pub fn merge_into(row: &mut Document, incoming: &Document) {
    let incoming_ids: HashSet<String> = List::ALL
        .iter()
        .flat_map(|list| hooks_of(incoming, *list))
        .map(|hook| id_of(&hook))
        .filter(|id| !id.is_empty())
        .collect();
    for list in List::ALL {
        let mut kept: Vec<Document> =
            hooks_of(row, list).into_iter().filter(|hook| !incoming_ids.contains(&id_of(hook))).collect();
        for (at, mut hook) in hooks_of(incoming, list).into_iter().enumerate() {
            // Where the YAML of the hook says it is in its list, else where it is among the hooks given.
            let at = without_order(&mut hook).unwrap_or(at);
            // A hook without an id is the one of the same name, when there is one.
            if id_of(&hook).is_empty()
                && let Some(same) =
                    kept.iter().position(|kept| kept.get("name") == hook.get("name") && hook.get("name").is_some())
            {
                kept.remove(same);
            }
            kept.insert(at.min(kept.len()), hook);
        }
        row.insert(list.key(), kept.into_iter().map(Bson::Document).collect::<Vec<_>>());
    }
}

/// Where a hook read from its folder is in its list ([`rows_of`] keeps what its YAML says, `order`, from 1, until the
/// row is saved) : taken out of the hook, from 0.
pub fn without_order(hook: &mut Document) -> Option<usize> {
    let order = hook.remove(ORDER)?;
    let order = am_value::js::value::to_number(&order);
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a place in a list, from 1")]
    (order.is_finite() && order >= 1.0).then(|| (order as usize).saturating_sub(1))
}

/// A row of hooks without where its hooks were in their lists ([`without_order`]) : as it is saved.
pub fn without_orders(row: &mut Document) {
    for list in List::ALL {
        if let Ok(hooks) = row.get_array_mut(list.key()) {
            for hook in hooks.iter_mut().filter_map(Bson::as_document_mut) {
                hook.remove(ORDER);
            }
        }
    }
}

/// Every hook of a row has an id : a hook made by hand (a folder written on the disk of the local client) gets one,
/// which the next commit writes into its YAML.
pub fn with_ids(row: &mut Document) {
    for list in List::ALL {
        if let Ok(hooks) = row.get_array_mut(list.key()) {
            for hook in hooks.iter_mut().filter_map(Bson::as_document_mut) {
                if id_of(hook).is_empty() {
                    hook.insert("_id", bson::oid::ObjectId::new().to_hex());
                }
            }
        }
    }
}

/// The key a hook read from its folder keeps its `order` under until its row is saved ([`without_order`]).
const ORDER: &str = "__amOrderOfHook";

/// Whether a row has no hook left.
#[must_use]
pub fn is_empty(row: &Document) -> bool {
    List::ALL.iter().all(|list| hooks_of(row, *list).is_empty())
}

/// The names of the hooks of a row by their ids : what tells whether a save renamed or took away a hook (the local
/// client then gets every file again, the folders of the hooks moved).
#[must_use]
pub fn names_by_id(row: &Document) -> HashMap<String, String> {
    List::ALL
        .iter()
        .flat_map(|list| hooks_of(row, *list))
        .filter_map(|hook| {
            let id = id_of(&hook);
            (!id.is_empty()).then(|| (id, hook.get("name").map(to_text).unwrap_or_default()))
        })
        .collect()
}

/// Whether the hooks a save sends rename or take away a hook of the row it changes : only the lists the save sends
/// are compared (a save of the pre hooks keeps the post hooks).
#[must_use]
pub fn renames_or_removes(old: &Document, sent: &Document) -> bool {
    for list in List::ALL {
        if !matches!(sent.get(list.key()), Some(Bson::Array(_))) {
            continue;
        }
        let before = names_by_id(&doc_of_list(old, list));
        let after = names_by_id(&doc_of_list(sent, list));
        if before.iter().any(|(id, name)| after.get(id) != Some(name)) {
            return true;
        }
    }
    false
}

/// A row which holds one list of another row only.
fn doc_of_list(row: &Document, list: List) -> Document {
    let mut out = Document::new();
    if let Some(hooks) = row.get(list.key()) {
        out.insert(list.key(), hooks.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use bson::doc;

    use super::*;

    fn hook(id: &str, name: &str) -> Bson {
        Bson::Document(doc! { "_id": id, "name": name, "hookCode": format!("// {name}"), "isActive": true })
    }

    #[test]
    fn the_folder_of_a_hook_is_its_name() {
        let rows = [doc! {
            "guid": "01M5RRJ7P2SVB20TX2QA4HE78R", "instanceName": "mysql", "databaseName": "shop", "collectionName": "customers",
            "preHooks": [hook("6a0000000000000000000001", "Row scope - customers")],
            "postHooks": [hook("6a0000000000000000000002", "Mask phones")],
        }];
        let folders = folders(Model::CollectionHooks, &rows);
        assert_eq!(folders.of_hook(0, List::Pre, 0), Some("Row_scope-customers"));
        assert_eq!(folders.of_hook(0, List::Post, 0), Some("Mask_phones"));
        assert_eq!(
            folders.of_hook_id("6a0000000000000000000002").map(|placed| placed.folder.as_str()),
            Some("Mask_phones")
        );
        assert_eq!(folders.of_folder("row_scope-CUSTOMERS").map(|placed| placed.list), Some(List::Pre), "any case");
        assert!(folders.of_hook_id("").is_none());
    }

    #[test]
    fn two_hooks_of_one_name_are_told_apart_the_oldest_keeps_it() {
        let rows = [
            // The newer row first, as the database reads them (newest first).
            doc! {
                "guid": "01M5S00000000000000000000B", "instanceName": "mysql", "databaseName": "shop", "collectionName": "orders",
                "preHooks": [hook("6a0000000000000000000009", "Check access"), hook("6a0000000000000000000010", "check ACCESS")],
                "postHooks": [hook("6a0000000000000000000011", "Check access")],
            },
            doc! {
                "guid": "01M5S00000000000000000000A", "instanceName": "mysql", "databaseName": "shop", "collectionName": "customers",
                "preHooks": [hook("6a0000000000000000000001", "Check access")],
            },
        ];
        let folders = folders(Model::CollectionHooks, &rows);
        assert_eq!(folders.of_hook(1, List::Pre, 0), Some("Check_access"), "the oldest hook keeps its name");
        assert_eq!(folders.of_hook(0, List::Pre, 0), Some("Check_access--orders"), "then the table tells it apart");
        assert_eq!(
            folders.of_hook(0, List::Pre, 1),
            Some("check_ACCESS--orders--2"),
            "names are compared without case"
        );
        assert_eq!(folders.of_hook(0, List::Post, 0), Some("Check_access--orders--3"), "then a number");
        // A hook which is added later (a newer id) never takes the folder of another one.
        let mut more = rows.to_vec();
        if let Ok(pre) = more[1].get_array_mut("preHooks") {
            pre.insert(0, hook("6a0000000000000000000099", "Check access"));
        }
        let again = super::folders(Model::CollectionHooks, &more);
        assert_eq!(again.of_hook(1, List::Pre, 1), Some("Check_access"));
        assert_eq!(again.of_hook(0, List::Pre, 0), Some("Check_access--orders"));
        assert_eq!(again.of_hook(1, List::Pre, 0), Some("Check_access--customers"));
    }

    /// The folder a hook added now gets is the one a commit gives it once it is added : the newest hook is named
    /// last, among the folders of the part.
    #[test]
    fn a_hook_added_now_gets_the_folder_a_commit_gives_it() {
        let rows = vec![
            doc! {
                "guid": "B", "instanceName": "mysql", "databaseName": "shop", "collectionName": "orders",
                "preHooks": [hook("6a0000000000000000000009", "Check access")],
            },
            doc! {
                "guid": "A", "instanceName": "mysql", "databaseName": "shop", "collectionName": "customers",
                "preHooks": [hook("6a0000000000000000000001", "Row scope - customers")],
            },
        ];
        let taken = |rows: &[Document]| -> HashSet<String> {
            folders(Model::CollectionHooks, rows)
                .placed
                .into_iter()
                .map(|placed| placed.folder.to_lowercase())
                .collect()
        };
        for (row, name, wanted) in [
            (1, "Row scope - customers", "Row_scope-customers--customers"),
            (0, "Row scope - orders", "Row_scope-orders"),
            (1, "check access", "check_access--customers"),
            (0, "Check access", "Check_access--orders"),
        ] {
            let folder = folder_of_new_hook(Model::CollectionHooks, &rows[row], name, &taken(&rows));
            assert_eq!(folder, wanted, "{name}");
            let mut added = rows.clone();
            if let Ok(pre) = added[row].get_array_mut("preHooks") {
                pre.push(hook("6b0000000000000000000001", name));
            }
            let named = folders(Model::CollectionHooks, &added);
            let position = added[row].get_array("preHooks").map_or(0, |pre| pre.len() - 1);
            assert_eq!(named.of_hook(row, List::Pre, position), Some(wanted), "a commit names {name} so too");
        }
        assert_eq!(folder_of_new_hook(Model::CollectionHooks, &rows[0], "", &HashSet::new()), "hook");
    }

    #[test]
    fn every_kind_of_hook_is_told_apart_by_its_place() {
        let same = |model: Model, row: Document| {
            let mut first = row.clone();
            first.insert("preHooks", vec![hook("6a0000000000000000000001", "audit")]);
            first.insert("guid", "A");
            let mut second = row;
            second.insert("preHooks", vec![hook("6a0000000000000000000002", "audit")]);
            second.insert("guid", "B");
            let folders = folders(model, &[first, second]);
            folders.of_hook(1, List::Pre, 0).map(str::to_owned)
        };
        assert_eq!(same(Model::InstanceHooks, doc! { "instanceName": "my sql" }).as_deref(), Some("audit--my_sql"));
        assert_eq!(
            same(Model::DatabaseHooks, doc! { "instanceName": "mysql", "databaseName": "shop" }).as_deref(),
            Some("audit--shop")
        );
        assert_eq!(
            same(Model::InstanceApiHooks, doc! { "instanceName": "pg", "databaseName": "shop", "collectionName": "public.orders", "apiId": "GEN_GET_ALL" })
                .as_deref(),
            Some("audit--public.orders--GEN_GET_ALL")
        );
        assert_eq!(same(Model::SystemApiHooks, doc! { "apiId": "GET_TOKEN" }).as_deref(), Some("audit--GET_TOKEN"));
        // A hook without a name, or of a name of nothing a folder keeps.
        let rows = [doc! { "apiId": "GET_TOKEN", "preHooks": [Bson::Document(doc! { "_id": "x" }), hook("y", "???")] }];
        let folders = folders(Model::SystemApiHooks, &rows);
        assert_eq!(folders.of_hook(0, List::Pre, 0), Some("hook"));
        assert_eq!(folders.of_hook(0, List::Pre, 1), Some("_"));
    }

    #[test]
    fn a_hook_is_written_with_its_place_and_read_back_into_its_row() {
        let row = doc! {
            "guid": "01M5RRJ7P2SVB20TX2QA4HE78R", "instanceName": "mysql", "databaseName": "shop", "collectionName": "customers",
            "active": true, "name": "an old name of the folder",
            "preHooks": [hook("6a0000000000000000000001", "first"), hook("6a0000000000000000000002", "second")],
            "postHooks": [hook("6a0000000000000000000003", "after")],
        };
        let mut read = Vec::new();
        for list in List::ALL {
            for (position, one) in hooks_of(&row, list).iter().enumerate() {
                let yaml = hook_document(Model::CollectionHooks, &row, list, position, one);
                assert!(!yaml.contains_key("hookCode") && !yaml.contains_key("preHooks"), "{yaml}");
                assert!(
                    !yaml.contains_key("name") || yaml.get_str("name").ok() == one.get_str("name").ok(),
                    "the name is the one of the hook"
                );
                assert!(is_hook_yaml(&yaml));
                let mut read_one =
                    ReadHook::of_yaml(Model::CollectionHooks, &format!("f{position}{list:?}"), yaml).expect("a hook");
                read_one.hook.insert("hookCode", one.get("hookCode").cloned().unwrap_or(Bson::Null));
                read.push(read_one);
            }
        }
        // In any order of the folders.
        read.reverse();
        let rows = rows_of(Model::CollectionHooks, read);
        assert_eq!(rows.len(), 1);
        let (back, folders) = &rows[0];
        assert_eq!(folders.len(), 3);
        // Each hook says where its YAML puts it, until the row is saved.
        assert_eq!(hooks_of(back, List::Pre)[1].get_f64(ORDER).ok(), Some(2.0));
        let mut back = back.clone();
        without_orders(&mut back);
        let mut expected = row.clone();
        expected.remove("name");
        for (key, value) in &expected {
            assert_eq!(back.get(key), Some(value), "{key}");
        }
        assert!(!is_hook_yaml(&row), "the YAML of a row of a repository written before");
        assert!(!is_hook_yaml(&doc! { "hookType": "pre", "preHooks": [] }));
        assert!(is_hook_yaml(&doc! { "hookType": "POST" }));
        assert_eq!(List::of_hook_type(&Bson::String("pre-hooks".to_owned())), Some(List::Pre));
        assert_eq!(List::of_hook_type(&Bson::String("POST_HOOKS".to_owned())), Some(List::Post));
        assert_eq!(List::of_hook_type(&Bson::Int32(1)), None);
    }

    #[test]
    fn hooks_of_two_places_make_two_rows_in_their_order() {
        let read = |folder: &str, table: &str, list: &str, order: Bson, id: &str| {
            let yaml = doc! { "instanceName": "m", "databaseName": "d", "collectionName": table, "hookType": list, "order": order, "_id": id, "name": folder };
            ReadHook::of_yaml(Model::CollectionHooks, folder, yaml).expect("a hook")
        };
        let rows = rows_of(
            Model::CollectionHooks,
            vec![
                read("c", "orders", "pre", Bson::Int32(2), "3"),
                read("a", "orders", "pre", Bson::Int32(1), "1"),
                read("b", "customers", "post", Bson::Null, "2"),
                // Two of one order (a YAML written by hand) : by their folders.
                read("e", "orders", "post", Bson::Int32(1), "5"),
                read("d", "orders", "post", Bson::Int32(1), "4"),
            ],
        );
        let names = |row: &Document, list: List| -> Vec<String> {
            hooks_of(row, list).iter().map(|hook| hook.get_str("name").unwrap_or_default().to_owned()).collect()
        };
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].0.get_str("collectionName").ok(), Some("orders"));
        assert_eq!(names(&rows[0].0, List::Pre), ["a", "c"]);
        assert_eq!(names(&rows[0].0, List::Post), ["d", "e"]);
        assert_eq!(names(&rows[1].0, List::Post), ["b"]);
        assert!(rows[0].0.get("guid").is_none(), "a row without a guid gets one when it is saved");
    }

    #[test]
    fn hooks_are_merged_into_their_row_by_their_ids() {
        let mut row = doc! { "preHooks": [hook("1", "one"), hook("2", "two")], "postHooks": [hook("3", "three")] };
        // The local client sent one hook, changed, and one new one before it.
        let incoming = doc! {
            "preHooks": [hook("9", "new"), Bson::Document(doc! { "_id": "2", "name": "two renamed" })],
            "postHooks": [],
        };
        merge_into(&mut row, &incoming);
        let names = |row: &Document, list: List| -> Vec<String> {
            hooks_of(row, list).iter().map(|hook| hook.get_str("name").unwrap_or_default().to_owned()).collect()
        };
        assert_eq!(names(&row, List::Pre), ["new", "two renamed", "one"]);
        assert_eq!(names(&row, List::Post), ["three"], "a list the hooks do not name stays");
        // A hook which moved to the other list.
        merge_into(&mut row, &doc! { "postHooks": [hook("1", "one")] });
        assert_eq!(names(&row, List::Pre), ["new", "two renamed"]);
        assert_eq!(names(&row, List::Post), ["one", "three"]);
        assert!(!is_empty(&row));
        assert!(is_empty(&doc! { "preHooks": [], "postHooks": [] }));
    }

    #[test]
    fn a_file_of_a_hook_of_a_repository_written_before_has_its_place_of_today() {
        for (before, today) in [
            ("src/Collection hooks/orders/pre-hooks/check it.ts", "src/collection_hooks/check_it/check_it.ts"),
            (
                "src/collection_hooks/01M5RRJ7P2SVB20TX2QA4HE78R/post-hooks/Mask_phones.ts",
                "src/collection_hooks/Mask_phones/Mask_phones.ts",
            ),
            (
                "src/Instance API hooks/a -- b -- c -- GEN_GET_ALL/pre-hooks/guard/guard.ts",
                "src/instance_api_hooks/guard/guard.ts",
            ),
            ("src/System API hooks/GET_TOKEN/pre-hooks/check/check.ts", "src/system_api_hooks/check/check.ts"),
            // What is no file of a hook in the folder of its row stays where the parts put it.
            ("src/Collection hooks/orders/orders.yaml", "src/collection_hooks/orders/orders.yaml"),
            ("src/Custom APIs/hello/pre-hooks/check it.ts", "src/custom_apis/hello/pre-hooks/check_it.ts"),
            ("src/collection_hooks/check_it/check_it.ts", "src/collection_hooks/check_it/check_it.ts"),
        ] {
            assert_eq!(path_of_today(before), today, "{before}");
        }
    }

    #[test]
    fn a_save_which_renames_or_takes_away_a_hook_is_told() {
        let old = doc! { "preHooks": [hook("1", "one"), hook("2", "two")], "postHooks": [hook("3", "three")] };
        assert!(!renames_or_removes(
            &old,
            &doc! { "preHooks": [hook("1", "one"), hook("2", "two"), hook("4", "new")] }
        ));
        assert!(!renames_or_removes(&old, &doc! { "preHooks": [hook("2", "two"), hook("1", "one")] }), "an order");
        assert!(renames_or_removes(&old, &doc! { "preHooks": [hook("1", "one")] }), "a hook taken away");
        assert!(renames_or_removes(&old, &doc! { "postHooks": [hook("3", "3")] }), "a hook renamed");
        assert!(!renames_or_removes(&old, &doc! { "active": false }), "no list");
        assert!(is_model(Model::SystemApiHooks) && !is_model(Model::CustomApis));
        assert!(is_kind(SyncType::CollectionHooks) && !is_kind(SyncType::Schemas));
    }
}
