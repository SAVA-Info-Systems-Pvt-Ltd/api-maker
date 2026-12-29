//! The code the fix actions install (`SecurityFixTemplates`) : plain text building, so the page can show the code
//! before it is applied.
//!
//! The row scoping hook is written in TypeScript, the language of the hooks : the code of an API and all its hooks run
//! on one runtime ([`crate::code::mixed_refusal`]). The readers of the report read it as a hook which scopes every
//! family of APIs.

use am_sandbox::Family;
use bson::{Bson, Document, doc};

use am_value::js::value::{is_truthy, to_text};

/// What the row scoping hook is made of (`IRowScopeHookTemplateOptions`).
#[derive(Debug, Clone, Default)]
pub struct RowScopeHook {
    /// `INSTANCE`, `DATABASE`, `COLLECTION` or `API`.
    pub level: String,
    /// For a database level hook : the collections to scope, none for all of them.
    pub collections: Vec<String>,
    /// The column which holds the owner.
    pub owner_column: String,
    /// The property of `g.req.auth` : `authAMDB` ...
    pub identity: String,
    /// The property of the token which holds the id of the person.
    pub identity_field: String,
    /// Refuse aggregate and distinct. Default true.
    pub deny_unscopable_apis: bool,
    /// Write the owner into every row a write carries. Default true.
    pub stamp_owner_on_writes: bool,
    /// Let internal calls through unscoped. Default true.
    pub guard_internal_calls: bool,
    /// For the header comment, ex : the name of the collection.
    pub scope_label: Option<String>,
    /// When the code was made, in milliseconds : now when not given.
    pub generated_at: Option<i64>,
    /// The language of the code, TypeScript when none is named.
    pub language: Option<Family>,
    /// For a collection nobody owns by a column of its own, whose rows hang on rows persons own : the tables on the
    /// way, the one persons own first. `owner_column` is then the column of the collection which holds the key of a
    /// row of the last one, and the hook keeps a person to the rows which hang on their own rows.
    pub through: Vec<ThroughStep>,
    /// With `through` : the column of the collection which says who wrote a row. The person is written into it on every
    /// insert, and in the place of whatever an update sends for it.
    pub author_column: Option<String>,
}

/// A table on the way from the collection of a row scoping hook to the rows persons own (`IRowScopeThroughStep`) :
/// the hook of a collection whose rows hang on rows of other tables reads the keys of the rows of the person, table
/// after table, the one persons own first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThroughStep {
    /// The table.
    pub instance: String,
    #[allow(missing_docs, reason = "see instance")]
    pub database: String,
    #[allow(missing_docs, reason = "see instance")]
    pub collection: String,
    /// The column a row of it is found by : on the first table the one which holds the id of the person (its owner
    /// column), on the others the one which holds the key of a row of the table before.
    pub by: String,
    /// The column whose values the next table holds : the collection of the hook, after the last one.
    pub key: String,
}

impl ThroughStep {
    /// A step as the parameters of an action carry it.
    #[must_use]
    pub fn of(given: &Document) -> Self {
        let text = |name: &str| {
            given.get(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default().trim().to_owned()
        };
        Self {
            instance: text("instance"),
            database: text("database"),
            collection: text("collection"),
            by: text("by"),
            key: text("key"),
        }
    }

    /// As the parameters of an action carry it.
    #[must_use]
    pub fn to_document(&self) -> Document {
        doc! {
            "instance": &self.instance,
            "database": &self.database,
            "collection": &self.collection,
            "by": &self.by,
            "key": &self.key,
        }
    }

    /// Whether everything a hook needs of the table is known.
    fn is_complete(&self) -> bool {
        [&self.instance, &self.database, &self.collection, &self.by, &self.key].iter().all(|text| !text.is_empty())
    }
}

impl RowScopeHook {
    /// The options as the Node.js backend passes them, with `codeLanguage` for a language other than TypeScript.
    #[must_use]
    pub fn of(given: &Document) -> Self {
        let text = |name: &str| given.get(name).map(to_text).unwrap_or_default();
        let unless_false = |name: &str| given.get_bool(name).unwrap_or(true);
        Self {
            level: text("level"),
            collections: given
                .get_array("collections")
                .map(|items| items.iter().map(to_text).collect())
                .unwrap_or_default(),
            owner_column: text("ownerColumn"),
            identity: text("identity"),
            identity_field: text("identityField"),
            deny_unscopable_apis: unless_false("denyUnscopableApis"),
            stamp_owner_on_writes: unless_false("stampOwnerOnWrites"),
            guard_internal_calls: unless_false("guardInternalCalls"),
            scope_label: given.get_str("scopeLabel").ok().filter(|label| !label.is_empty()).map(str::to_owned),
            generated_at: given.get_datetime("generatedAt").ok().map(|date| date.timestamp_millis()),
            language: given.get_str("codeLanguage").ok().and_then(|language| Family::of_language(Some(language))),
            through: given
                .get_array("through")
                .map(|steps| steps.iter().filter_map(Bson::as_document).map(ThroughStep::of).collect())
                .unwrap_or_default(),
            author_column: Some(text("authorColumn")).filter(|column| !column.is_empty()),
        }
    }

    /// The column which says who wrote a row, where the hook stamps it.
    fn author(&self) -> Option<&str> {
        self.author_column.as_deref().filter(|_| self.is_through() && self.stamp_owner_on_writes)
    }

    fn family(&self) -> Family {
        self.language.unwrap_or(Family::JavaScript)
    }

    fn is_database(&self) -> bool {
        self.level == "DATABASE"
    }

    /// Whether the rows hang on rows persons own, instead of naming their owner in a column of their own.
    fn is_through(&self) -> bool {
        !self.through.is_empty()
    }

    /// The name of the column the hook writes into the filter : the owner, or the link to the row a row hangs on.
    fn column_constant(&self, family: Family) -> &'static str {
        match (self.is_through(), family) {
            (true, _) => "LINK_COLUMN",
            (false, _) => "OWNER_COLUMN",
        }
    }

    /// What a write which names a row of another person is refused with.
    fn not_yours(&self) -> String {
        format!(
            "\"{}\" does not name a row of \"{}\" which is yours.",
            self.owner_column,
            self.through.last().map_or("", |step| step.collection.as_str())
        )
    }

    /// The comments of the writes of the rows : what the hook does to the row a write names.
    fn write_comments(&self) -> [&'static str; 2] {
        if self.is_through() {
            [MOVED_COMMENT, NEVER_PARENT_COMMENT]
        } else {
            [HANDED_OVER_COMMENT, NEVER_OWNER_COMMENT]
        }
    }

    /// The lines which say what the hook is, the same in every language.
    fn header(&self) -> Vec<String> {
        let millis = self.generated_at.unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
        let when = am_value::js::date::iso_string(millis).unwrap_or_default().chars().take(10).collect::<String>();
        let label = self
            .scope_label
            .clone()
            .unwrap_or_else(|| (if self.is_database() { "this database" } else { "this collection" }).to_owned());
        let first = format!("Row scoping pre-hook for {label}, generated by the API Security Report on {when}.");
        if self.is_through() {
            // `"order_id" holds the "id" of a row of "orders", whose "customer_id" is the person.`
            let mut way = format!("\"{}\"", self.owner_column);
            for step in self.through.iter().rev() {
                way.push_str(&format!(
                    " holds the \"{}\" of a row of \"{}\", whose \"{}\"",
                    step.key, step.collection, step.by
                ));
            }
            way.push_str(" is the person.");
            return vec![
                first,
                format!(
                    "Every request is limited to the rows which hang on rows of the person behind it (g.req.auth.{}.{}) :",
                    self.identity, self.identity_field
                ),
                way,
                "Edit freely : the report reads the code again on every scan.".to_owned(),
            ];
        }
        vec![
            first,
            format!(
                "Every request is limited to the rows whose \"{}\" equals the id of the person behind it",
                self.owner_column
            ),
            format!(
                "(g.req.auth.{}.{}). Edit freely : the report reads the code again on every scan.",
                self.identity, self.identity_field
            ),
        ]
    }
}

/// A name which none of `taken` has : `name`, else `name (2)`, `name (3)`…
#[must_use]
pub fn free_name(name: &str, taken: &[String]) -> String {
    let mut free = name.to_owned();
    let mut counter = 2;
    while taken.contains(&free) {
        free = format!("{name} ({counter})");
        counter += 1;
    }
    free
}

/// The name of the settings of a collection made from its name (`replace(/[^a-zA-Z0-9_ -]/g, '_')`, which counts in
/// units of UTF-16).
#[must_use]
pub fn settings_name_of(collection_name: &str) -> String {
    collection_name
        .chars()
        .flat_map(|letter| {
            let kept = letter.is_ascii_alphanumeric() || matches!(letter, '_' | ' ' | '-');
            std::iter::repeat_n(if kept { letter } else { '_' }, if kept { 1 } else { letter.len_utf16() })
        })
        .collect()
}

/// The name a row scoping hook of a database looks for, for a collection : the hook compares the name of the table
/// of the request after its last dot (`public.orders` and `orders` alike, `String(...).split('.').pop()`), so the name
/// is written so too, or the hook would let the table of a schema through unscoped.
#[must_use]
pub fn table_of_database_hook(collection: &str) -> String {
    collection.rsplit('.').next().unwrap_or(collection).to_owned()
}

/// A text of the parameters of an action, trimmed : empty when it is not given (what JavaScript takes as false).
fn param_text(params: &Document, name: &str) -> String {
    params.get(name).filter(|value| is_truthy(value)).map(to_text).unwrap_or_default().trim().to_owned()
}

/// The code of the row scoping hook the parameters of an action ask for (`ADD_ROW_SCOPE_HOOK`, `REPLACE_HOOK_CODE`) :
/// the code the person wrote in the dialog (`hookCode`), else the hook of the report for the collection
/// `instance / database / collection` at `level`, in `family`. The page installs this code, and the report shows it as
/// the file to write. `generated_at` dates it (now when none is given). What the action refuses is the error.
///
/// With `through` (the tables on the way to the rows persons own, [`ThroughStep`]), the hook keeps a person to the
/// rows which hang on their own rows, and `ownerColumn` is the column of the collection which holds the key of a row
/// of the last table of the way.
///
/// # Errors
///
/// No owner column, or no field of the token, is chosen, or a table of the way is not known whole.
pub fn row_scope_code_of_action(
    params: &Document,
    (instance, database, collection): (&str, &str, &str),
    level: &str,
    family: Family,
    generated_at: Option<i64>,
) -> Result<String, String> {
    let code = param_text(params, "hookCode");
    if !code.is_empty() {
        return Ok(code);
    }
    let (owner_column, identity_field) = (param_text(params, "ownerColumn"), param_text(params, "identityField"));
    let through: Vec<ThroughStep> = params
        .get_array("through")
        .map(|steps| steps.iter().filter_map(Bson::as_document).map(ThroughStep::of).collect())
        .unwrap_or_default();
    if let Some(step) = through.iter().find(|step| !step.is_complete()) {
        let name = if step.collection.is_empty() { "a table" } else { step.collection.as_str() };
        return Err(format!(
            "The way to the rows of the person is not known whole : the instance, the database, the column a row is found by and the key of \"{name}\" are needed."
        ));
    }
    if owner_column.is_empty() {
        return Err(match through.last() {
            Some(parent) => {
                format!(
                    "Please choose the column which holds the key of the row of \"{}\" a row hangs on.",
                    parent.collection
                )
            }
            None => "Please choose the column which says who owns a row.".to_owned(),
        });
    }
    if identity_field.is_empty() {
        return Err("Please choose the field of the token which identifies the person.".to_owned());
    }
    let unless_false = |name: &str| !matches!(params.get(name), Some(Bson::Boolean(false)));
    let mut options = doc! {
        "level": level,
        "ownerColumn": owner_column,
        "identity": Some(param_text(params, "identity")).filter(|identity| !identity.is_empty()).unwrap_or_else(|| "authAMDB".to_owned()),
        "identityField": identity_field,
        "denyUnscopableApis": unless_false("denyUnscopableApis"),
        "stampOwnerOnWrites": unless_false("stampOwnerOnWrites"),
        "guardInternalCalls": unless_false("guardInternalCalls"),
        "scopeLabel": format!("{instance} / {database} / {collection}"),
        "codeLanguage": family.language().0,
    };
    if level == "DATABASE" {
        options.insert("collections", vec![Bson::String(table_of_database_hook(collection))]);
    }
    let mut hook = RowScopeHook::of(&options);
    hook.generated_at = generated_at;
    hook.through = through;
    hook.author_column = Some(param_text(params, "authorColumn")).filter(|column| !column.is_empty());
    Ok(row_scope_hook_code(&hook).trim().to_owned())
}

/// `Row scope - orders` (`getDefaultRowScopeHookName`).
#[must_use]
pub fn default_row_scope_hook_name(collection_name: &str) -> String {
    let name = if collection_name.is_empty() { "rows" } else { collection_name };
    let base = name.rsplit('.').next().unwrap_or_default();
    // `/[^a-zA-Z0-9_-]/g` matches units of UTF-16 : a letter out of the basic plane is two of them.
    let base: String = base
        .chars()
        .flat_map(|letter| {
            let kept = letter.is_ascii_alphanumeric() || letter == '_' || letter == '-';
            let times = if kept { 1 } else { letter.len_utf16() };
            std::iter::repeat_n(if kept { letter } else { '_' }, times)
        })
        .collect();
    format!("Row scope - {base}")
}

/// `'text'` with `\` and `'` escaped.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}

/// `'text'` with `'` escaped only.
fn quoted_simply(text: &str) -> String {
    format!("'{}'", text.replace('\'', "\\'"))
}

fn listed(ids: &[&str]) -> String {
    ids.iter().map(|id| quoted(id)).collect::<Vec<_>>().join(", ")
}

/// A pre-hook which limits every instance API to the rows whose owner column is the id of the person behind the
/// request (`buildRowScopeHookCode`) : the filter goes into `query.find` or `body.find`, writes get the owner
/// stamped, count gets its body merged, aggregate and distinct are refused. Written in the language of
/// `options.language`.
#[must_use]
pub fn row_scope_hook_code(options: &RowScopeHook) -> String {
    match options.family() {
        Family::JavaScript => typescript(options),
    }
}

fn typescript(options: &RowScopeHook) -> String {
    let database = options.level == "DATABASE";
    let through = options.is_through();
    let (owner, identity, field) = (&options.owner_column, &options.identity, &options.identity_field);
    let column = options.column_constant(Family::JavaScript);
    let stamp = options.stamp_owner_on_writes;
    let [moved, never] = options.write_comments();

    let mut lines: Vec<String> = Vec::new();
    let mut push = |line: &str| lines.push(line.to_owned());
    push("import * as T from 'types';");
    push("");
    push("/**");
    for line in options.header() {
        push(&format!(" * {line}"));
    }
    push(" */");
    push(&format!("const {column} = {};", quoted(owner)));
    push(&format!("const IDENTITY_FIELD = {};", quoted(field)));
    if through {
        for line in WAY_COMMENT {
            push(&format!("// {line}"));
        }
        push("const WAY = [");
        for step in &options.through {
            push(&format!(
                "    {{ instance: {}, database: {}, collection: {}, by: {}, key: {} }},",
                quoted(&step.instance),
                quoted(&step.database),
                quoted(&step.collection),
                quoted(&step.by),
                quoted(&step.key)
            ));
        }
        push("];");
    }
    if let Some(author) = options.author() {
        push(&format!("// {AUTHOR_COMMENT}"));
        push(&format!("const AUTHOR_COLUMN = {};", quoted(author)));
    }
    if database {
        push("// Collections scoped by this hook. Leave the set empty to scope every collection of the database.");
        let collections: Vec<&str> = options.collections.iter().map(String::as_str).collect();
        push(&format!("const COLLECTIONS = new Set<string>([{}]);", listed(&collections)));
    }
    push("");
    push(
        "// Where each generated API keeps its filter. query.find is ANDed onto the primary key for the *-by-id APIs.",
    );
    push(&format!("const QUERY_FIND_APIS = new Set<string>([{}]);", listed(&super::QUERY_FIND_APIS)));
    push(&format!("const BODY_FIND_APIS = new Set<string>([{}]);", listed(&super::BODY_FIND_APIS)));
    push(&format!("const STAMP_OWNER_APIS = new Set<string>([{}]);", listed(&super::STAMP_OWNER_APIS)));
    push("");
    push("async function main(g: T.IAMGlobal) {");
    if options.guard_internal_calls {
        push(
            "    // Custom APIs, schedulers and events calling g.sys.db run under their own rules, only real callers are scoped.",
        );
        push("    if (!g.req.isApiRequestFromUser) return;");
        push("");
    }
    if database {
        push("    const collection = String(g.req.params?.collection || '').split('.').pop();");
        push("    if (COLLECTIONS.size && !COLLECTIONS.has(collection)) return;");
        push("");
    }
    push(&format!("    const person = g.req.auth?.{identity};"));
    push("    const me = person ? person[IDENTITY_FIELD] : undefined;");
    push("    if (me === undefined || me === null || me === '') {");
    push("        g.res.statusCode = T.EStatusCode.UNAUTHORIZED;");
    push("        throw new Error('A person token is required for this API.');");
    push("    }");
    push("");
    if through {
        for line in KEYS_COMMENT {
            push(&format!("    // {line}"));
        }
        push("    let keys: any[] = [me];");
        push("    for (const step of WAY) {");
        push("        const found = await g.sys.db.query({");
        push("            instance: step.instance, database: step.database, collection: step.collection,");
        push("            find: { [step.by]: { $in: keys } }, select: step.key, skipHookRunning: true,");
        push("        });");
        push("        keys = (found || []).map((parent: any) => parent[step.key]);");
        push("    }");
        push("    const scope = { [LINK_COLUMN]: { $in: keys } };");
    } else {
        push("    const scope = { [OWNER_COLUMN]: me };");
    }
    push("    // MERGE, never replace : $and keeps what the caller asked for and adds the owner on top, so a caller");
    push("    // can never widen the rows by sending its own owner filter.");
    push(
        "    const merge = (existing: any) => (existing && typeof existing === 'object' && Object.keys(existing).length ? { $and: [existing, scope] } : { ...scope });",
    );
    if stamp && through {
        for line in OWN_COMMENT {
            push(&format!("    // {line}"));
        }
        push("    const own = (value: any) => {");
        push(
            "        const key = value === undefined || value === null ? undefined : keys.find((key: any) => key !== undefined && key !== null && String(key) === String(value));",
        );
        push("        if (key === undefined) {");
        push("            g.res.statusCode = T.EStatusCode.FORBIDDEN;");
        push(&format!("            throw new Error({});", quoted(&options.not_yours())));
        push("        }");
        push("        return key;");
        push("    };");
        if options.author().is_some() {
            push("    const stamp = (row: any, isNew = false) => {");
            push("        if (!row || typeof row !== 'object') return;");
            push("        if (LINK_COLUMN in row) row[LINK_COLUMN] = own(row[LINK_COLUMN]);");
            push(&format!("        if (isNew || AUTHOR_COLUMN in row) row[AUTHOR_COLUMN] = me; // {WROTE_COMMENT}"));
            push("    };");
        } else {
            push(
                "    const stamp = (row: any) => { if (row && typeof row === 'object' && LINK_COLUMN in row) row[LINK_COLUMN] = own(row[LINK_COLUMN]); };",
            );
        }
    } else if stamp {
        push("    const stamp = (row: any) => { if (row && typeof row === 'object') row[OWNER_COLUMN] = me; };");
    }
    push("");
    push("    const apiId = g.req.reqInfo?.apiInfo?.id;");
    push("    if (QUERY_FIND_APIS.has(apiId)) {");
    push("        g.req.query.find = merge(g.req.query.find);");
    if stamp {
        push(&format!("        stamp(g.req.body); // {moved}"));
    }
    push("        return;");
    push("    }");
    push("    if (BODY_FIND_APIS.has(apiId)) {");
    push("        g.req.body = g.req.body || {};");
    push("        g.req.body.find = merge(g.req.body.find);");
    if stamp {
        push("        if (g.req.body.updateData) stamp(g.req.body.updateData); // update-many");
    }
    push("        return;");
    push("    }");
    push("    if (STAMP_OWNER_APIS.has(apiId)) {");
    if stamp {
        push("        const rows = Array.isArray(g.req.body) ? g.req.body : [g.req.body];");
        let is_new = if options.author().is_some() { ", true" } else { "" };
        push(&format!("        for (const row of rows) stamp(row{is_new}); // {never}"));
    } else {
        push("        // Writes are not scoped by this hook.");
    }
    push("        return;");
    push("    }");
    push("");
    if options.deny_unscopable_apis {
        push(
            "    // Fail closed : aggregate and distinct can not be scoped generically, so they are refused for row scoped callers.",
        );
        push("    g.res.statusCode = T.EStatusCode.FORBIDDEN;");
        push("    throw new Error(`API ${apiId} is not available for row scoped users.`);");
    } else {
        push("    // aggregate and distinct are NOT scoped by this hook.");
    }
    push("}");
    push("module.exports = main;");
    push("");
    lines.join("\n")
}

const HANDED_OVER_COMMENT: &str = "update-by-id and replace-by-id : the owner of a row can not be handed over";
const NEVER_OWNER_COMMENT: &str = "never trust the owner sent by the caller";
/// The comments of a hook which scopes the rows through the rows they hang on.
const WAY_COMMENT: [&str; 2] = [
    "The tables on the way to the rows of the person, the one they own first. \"by\" : the column a row is found by (the",
    "id of the person on the first one, the key of a row of the table before on the others). \"key\" : what the next holds.",
];
const KEYS_COMMENT: [&str; 2] = [
    "The keys of the rows of the person, table after table : the rows of this collection hang on the last ones. A person",
    "with very many of them makes a long list : an owner column of this collection, stamped on every write, is faster.",
];
const OWN_COMMENT: [&str; 2] = [
    "A write which names the row its row hangs on names one of the person's : written as its table holds its key, and",
    "refused otherwise. A write which names none leaves it as it is.",
];
const MOVED_COMMENT: &str = "update-by-id and replace-by-id : a row is not moved under a row of another person";
const NEVER_PARENT_COMMENT: &str = "never trust the parent sent by the caller";
/// The comments of the column which says who wrote a row.
const AUTHOR_COMMENT: &str =
    "The column which says who wrote a row : the person of the token, whatever a write sends for it.";
const WROTE_COMMENT: &str = "nobody writes in the name of somebody else";

/// The guard of the internal calls in a language : the lines put at the top of `main` ([`super::code::patch`]).
#[must_use]
pub fn internal_guard(family: Family) -> &'static [&'static str] {
    match family {
        Family::JavaScript => &["if (!g.req.isApiRequestFromUser) return;"],
    }
}

/// The call which reads a key of a secret in a language : what a password written in the code becomes.
#[must_use]
pub fn secret_lookup(family: Family, path: &str) -> String {
    match family {
        Family::JavaScript => format!("await g.sys.system.getSecret({})", quoted_simply(path)),
    }
}

/// Collection settings which make the person token of the named providers mandatory (`buildCollectionSettingsCode`),
/// with the `apiAccessType` they say (`TOKEN_ACCESS`, or `NO_ACCESS` for settings which kept everybody out already).
#[must_use]
pub fn collection_settings_code(
    name: &str,
    provider_names: &[String],
    enable_caching: bool,
    accept_only_encrypted_data: bool,
    api_access_type: &str,
) -> String {
    let providers = provider_names.iter().map(|name| quoted_simply(name)).collect::<Vec<_>>().join(", ");
    [
        "import * as T from 'types';".to_owned(),
        String::new(),
        "// Generated by the API Security Report : the auth providers below are required on every API of this collection.".to_owned(),
        "// Remove properties which you want to apply from parent level".to_owned(),
        "let instanceColSetting: T.IInstanceApiSettingsTypes = {".to_owned(),
        format!("    name: {},", quoted_simply(name)),
        format!("    enableCaching: {enable_caching}, // need to provide external redis settings from root user."),
        format!("    acceptOnlyEncryptedData: {accept_only_encrypted_data},"),
        format!("    apiAccessType: T.EAPIAccessType.{api_access_type},"),
        String::new(),
        "    // A person token of one of these providers is mandatory, next to x-am-authorization.".to_owned(),
        format!("    authProviders: [{providers}],"),
        "};".to_owned(),
        "module.exports = instanceColSetting;".to_owned(),
        String::new(),
    ]
    .join("\n")
}

/// What the settings of a table take from the ones of its database : settings of a table which are saved without them say
/// the defaults, and not what the database says.
const FROM_THE_DATABASE: [&str; 4] = ["enableCaching", "acceptOnlyEncryptedData", "apiAccessType", "authProviders"];

/// The code of new settings of a table, with what its database says (`of_database`, its settings) and `settings`, each with
/// its value as code.
#[must_use]
pub fn new_table_settings_code(name: &str, of_database: Option<&Document>, settings: &[(&str, String)]) -> String {
    let mut lines = vec![format!("    name: {},", quoted(name))];
    for key in FROM_THE_DATABASE {
        let Some(value) = of_database.and_then(|of| of.get(key)).filter(|value| is_truthy(value)) else { continue };
        if settings.iter().any(|(name, _)| *name == key) {
            continue;
        }
        let value = match value.as_str().filter(|_| key == "apiAccessType") {
            Some(access) => format!("T.EAPIAccessType.{access}"),
            None => super::code::patch::literal(value, 4),
        };
        lines.push(format!("    {key}: {value}, // as its database"));
    }
    lines.extend(settings.iter().map(|(key, value)| format!("    {key}: {value},")));
    format!(
        "import * as T from 'types';\n\nlet instanceColSetting: T.IInstanceApiSettingsTypes = {{\n{}\n}};\nmodule.exports = instanceColSetting;",
        lines.join("\n")
    )
}

/// The code of the settings of a table (or of a database) with some of them changed : the code which is there with them
/// written into it (`existing`), else new settings, which say what the ones of its database say. `None` for code which
/// exports nothing they can be written into.
#[must_use]
pub fn table_settings_code(
    name: &str,
    existing: Option<&str>,
    of_database: Option<&Document>,
    settings: &[(&str, Bson)],
) -> Option<String> {
    let existing = existing.filter(|code| !code.trim().is_empty());
    let values: Vec<(&str, String)> =
        settings.iter().map(|(key, value)| (*key, super::code::patch::setting_value(existing, key, value))).collect();
    match existing {
        Some(code) => super::code::patch::with_settings(code, &values),
        None => Some(new_table_settings_code(name, of_database, &values)),
    }
}

/// Settings as somebody writes them by hand : `rowAccess: 'shared'`.
#[must_use]
pub fn said_settings(code: Option<&str>, settings: &[(&str, Bson)]) -> String {
    settings
        .iter()
        .map(|(key, value)| format!("{key}: {}", super::code::patch::setting_value(code, key, value)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The settings an action writes into the ones of a table (`SET_ROW_ACCESS`, `MARK_WRITABLE_COLUMNS`, `SET_SERVER_WRITES`), of its database
/// (`SET_DATABASE_PURPOSE`) or of a custom API (`SET_PUBLIC_ACCESS`). `given` : the settings which are there.
///
/// # Errors
///
/// What is not chosen yet, in words.
pub fn settings_of_action(
    kind: &str,
    params: &Document,
    given: Option<&Document>,
) -> Result<Vec<(&'static str, Bson)>, String> {
    let listed = |of: Option<&Document>, name: &str| -> Vec<String> {
        let items = of.and_then(|of| of.get_array(name).ok()).into_iter().flatten();
        items.map(to_text).map(|name| name.trim().to_owned()).filter(|name| !name.is_empty()).collect()
    };
    match kind {
        "SET_ROW_ACCESS" => row_access_of_action(params),
        "MARK_WRITABLE_COLUMNS" => {
            let chosen = listed(Some(params), "columns");
            if chosen.is_empty() {
                return Err("Please choose the columns persons may write.".to_owned());
            }
            let mut columns = listed(given, "personsMayWrite");
            for column in chosen {
                if !columns.contains(&column) {
                    columns.push(column);
                }
            }
            Ok(vec![("personsMayWrite", Bson::from(columns))])
        }
        "SET_SERVER_WRITES" => {
            let types = params.get_document("types").cloned().unwrap_or_default();
            let mut writes =
                given.and_then(|given| given.get_document("serverWrites").ok()).cloned().unwrap_or_default();
            let asked = params.get_document("values").into_iter().flatten();
            let asked = asked.filter(|(column, value)| !column.trim().is_empty() && !matches!(value, Bson::Null));
            let mut is_said = false;
            for (column, value) in asked {
                let kind = types.get(column).map(to_text).unwrap_or_default();
                writes.insert(column.trim(), value_of_its_type(value, &kind)?);
                is_said = true;
            }
            if !is_said {
                return Err("Please say which value each column has in a new row.".to_owned());
            }
            Ok(vec![("serverWrites", Bson::Document(writes))])
        }
        "SET_PUBLIC_ACCESS" => {
            let (check, reason) = (param_text(params, "check"), param_text(params, "reason"));
            if !crate::security::PUBLIC_CHECKS.contains(&check.as_str()) {
                return Err("Please choose how the API knows who calls it.".to_owned());
            }
            if reason.is_empty() {
                return Err("Please say who calls the API, and why it sends no token.".to_owned());
            }
            let mut said = doc! { "check": &check, "reason": reason };
            if check == crate::security::STORED_KEY {
                let (table, column) = (param_text(params, "table"), param_text(params, "column"));
                if table.is_empty() || column.is_empty() {
                    return Err(
                        "Please say in which table the keys of its callers stand, and in which column.".to_owned()
                    );
                }
                said.extend(doc! { "table": table, "column": column });
            }
            Ok(vec![("publicAccess", Bson::Document(said))])
        }
        "SET_DATABASE_PURPOSE" => match param_text(params, "databasePurpose") {
            purpose if ["production", "test", "unused"].contains(&purpose.as_str()) => {
                Ok(vec![("databasePurpose", Bson::from(purpose))])
            }
            _ => Err("Please choose what the database is for.".to_owned()),
        },
        other => Err(format!("\"{other}\" writes no settings.")),
    }
}

/// A value somebody typed for a column, as its type has it : `true` of a column of yes and no, `0` of a number. `NOW` is the time
/// of the save.
fn value_of_its_type(value: &Bson, kind: &str) -> Result<Bson, String> {
    let Some(text) = value.as_str().map(str::trim) else { return Ok(value.clone()) };
    let kind = kind.to_lowercase();
    let is = |words: &[&str]| words.iter().any(|word| kind.contains(word));
    let number = || -> Option<Bson> {
        if let Ok(whole) = text.parse::<i64>() {
            return Some(Bson::Int64(whole));
        }
        text.parse::<f64>().ok().filter(|number| number.is_finite()).map(Bson::Double)
    };
    let yes_or_no = || match text.to_lowercase().as_str() {
        "true" | "yes" => Some(Bson::Boolean(true)),
        "false" | "no" => Some(Bson::Boolean(false)),
        _ => None,
    };
    if is(&["bool"]) || kind == "bit" {
        return yes_or_no().ok_or_else(|| format!("\"{text}\" is neither true nor false."));
    }
    if is(&["int", "number", "numeric", "decimal", "float", "double", "real", "money"]) && !is(&["point", "interval"]) {
        return number().ok_or_else(|| format!("\"{text}\" is no number."));
    }
    if kind.is_empty() {
        // Nothing says what the column holds.
        return Ok(yes_or_no().or_else(number).unwrap_or_else(|| Bson::from(text)));
    }
    Ok(Bson::from(text))
}

/// The rules of the columns of a table in a group which keep its users from writing `closed`, and the columns below them :
/// the rules which are there (`given`), or every column (`paths`) read and written as before.
#[must_use]
pub fn column_rules(given: Option<&Document>, paths: &[String], closed: &[String]) -> Document {
    let is_closed = |path: &str| {
        closed.iter().any(|column| {
            path == column || path.strip_prefix(column.as_str()).is_some_and(|rest| rest.starts_with('.'))
        })
    };
    let mut rules = given.cloned().unwrap_or_default();
    if rules.is_empty() {
        for path in paths {
            rules.insert(path.clone(), doc! { "allowRead": true, "allowWrite": true });
        }
    }
    for (path, allowed) in rules.iter_mut() {
        if let (true, Bson::Document(allowed)) = (is_closed(path), allowed) {
            allowed.insert("allowWrite", false);
        }
    }
    rules
}

/// The first lines of a public custom API which knows who calls it : a signature of the body as it came, or a key both
/// sides know (`PUBLIC_CHECK_MISSING`).
#[must_use]
pub fn caller_check_code(family: Family, is_signature: bool) -> String {
    let (what, secret, header) = if is_signature {
        ("signature", "partner.webhookSecret", "x-signature")
    } else {
        ("key", "partner.apiKey", "x-api-key")
    };
    let note = if is_signature {
        "keepRawBody: true in the settings of this API gives the body as it came."
    } else {
        "The key both sides know, kept in Secret Management."
    };
    let lines: Vec<String> = match family {
        Family::JavaScript => {
            let payload =
                if is_signature { "\n        payload: g.req.rawBody, payloadEncoding: 'base64'," } else { "" };
            vec![
                "import * as T from 'types';".to_owned(),
                String::new(),
                "async function main(g: T.IAMGlobal) {".to_owned(),
                format!("    // {note}"),
                format!(
                    "    const isKnown = await g.sys.system.verifySignature({{\n        secret: await g.sys.system.getSecret('{secret}'),{payload}\n        signature: g.req.headers['{header}'],\n    }});"
                ),
                format!(
                    "    if (!isKnown) {{\n        g.res.statusCode = T.EStatusCode.UNAUTHORIZED;\n        throw new Error('Wrong {what}.');\n    }}"
                ),
                "    // ... from here on the caller is known".to_owned(),
                "}".to_owned(),
                "module.exports = main;".to_owned(),
            ]
        }
    };
    lines.join("\n")
}

/// The first lines of a public custom API whose callers have a key of their own (`check: 'STORED_KEY'`) : the row of the key
/// is found, and nobody goes on without one. The table : its instance, its database, its collection.
#[must_use]
pub fn stored_key_code(family: Family, table: [&str; 3], column: &str) -> String {
    let text = "A text, never an object : {\"$ne\": null} would find any row.";
    let hashed = "The table keeps the hash of a key, not the key : hash it here as it was hashed there.";
    let named = |name: &str| format!("'{}'", name.replace('\\', "\\\\").replace('\'', "\\'"));
    let [instance, database, collection] = table.map(named);
    let column = named(column);
    match family {
        Family::JavaScript => format!(
            r#"import * as T from 'types';

async function main(g: T.IAMGlobal) {{
    // {text}
    const key = String(g.req.headers['x-api-key'] || '');
    // {hashed}
    const [caller] = key ? await g.sys.db.query({{
        instance: {instance}, database: {database}, collection: {collection},
        find: {{ {column}: key }}, limit: 1,
    }}) : [];
    if (!caller) {{
        g.res.statusCode = T.EStatusCode.UNAUTHORIZED;
        throw new Error('Wrong key.');
    }}
    // ... from here on `caller` is the row of who calls
}}
module.exports = main;"#
        ),
    }
}

/// A custom API which takes the place of an aggregate API a caller reaches (`GROUP_AGGREGATE_APIS`) : its caller gives one
/// value, a text of the column `asked`, and the pipeline which counts the rows by the column `grouped` is written in the
/// code. The table : its instance, its database, its collection.
#[must_use]
pub fn aggregate_api_code(family: Family, table: [&str; 3], asked: &str, grouped: &str) -> String {
    let value = "The caller gives a value, never a stage. A text : an operator such as {\"$ne\": null} is refused.";
    let pipeline = "The pipeline is written here : which rows, which columns, which tables.";
    let please = quoted(&format!("Please give the {asked} as a text."));
    let (path, asked) = (quoted(&format!("${grouped}")), quoted(asked));
    let [instance, database, collection] = table.map(quoted);
    match family {
        Family::JavaScript => format!(
            r#"import * as T from 'types';

async function main(g: T.IAMGlobal) {{
    // {value}
    const wanted = g.req.body[{asked}];
    if (typeof wanted !== 'string') {{
        g.res.statusCode = T.EStatusCode.BAD_REQUEST;
        throw new Error({please});
    }}
    // {pipeline}
    return await g.sys.db.aggregate({{
        instance: {instance}, database: {database}, collection: {collection},
        aggregateQuery: [
            {{ $match: {{ {asked}: wanted }} }},
            {{ $group: {{ _id: {path}, count: {{ $sum: 1 }} }} }},
            {{ $sort: {{ count: -1 }} }},
            {{ $limit: 100 }},
        ],
    }});
}}
module.exports = main;"#
        ),
    }
}

/// Whose the rows of a table are, as its settings say it (`rowAccess`, `rowOwner`), from the parameters of the action which
/// writes them (`SET_ROW_ACCESS`) : the ones of the row scoping hook, or `shared` alone.
///
/// # Errors
///
/// What is not chosen yet, as [`row_scope_code_of_action`] says it.
pub fn row_access_of_action(params: &Document) -> Result<Vec<(&'static str, Bson)>, String> {
    if param_text(params, "rowAccess") == "shared" {
        return Ok(vec![("rowAccess", Bson::from("shared"))]);
    }
    let through: Vec<ThroughStep> = params
        .get_array("through")
        .map(|steps| steps.iter().filter_map(Bson::as_document).map(ThroughStep::of).collect())
        .unwrap_or_default();
    // The same questions as the hook asks, in the same words.
    let mut asked = params.clone();
    asked.remove("hookCode");
    row_scope_code_of_action(&asked, ("", "", ""), "COLLECTION", Family::JavaScript, Some(0))?;
    let column = param_text(params, "ownerColumn");
    let identity =
        Some(param_text(params, "identity")).filter(|name| !name.is_empty()).unwrap_or_else(|| "authAMDB".to_owned());
    let mut owner = Document::new();
    if through.is_empty() {
        owner.insert("column", column);
    } else {
        // The closest table first : each with the column which holds its key, the one persons own with the person.
        let here = |name: &str| param_text(params, name);
        let steps: Vec<Bson> = through
            .iter()
            .enumerate()
            .rev()
            .map(|(at, step)| {
                let link = through.get(at + 1).map_or_else(|| column.clone(), |next| next.by.clone());
                let mut out = doc! { "column": link, "table": &step.collection };
                if at == 0 {
                    out.insert("ownerColumn", &step.by);
                }
                if !matches!(step.key.as_str(), "id" | "_id") {
                    out.insert("key", &step.key);
                }
                for (name, value) in [("instance", &step.instance), ("database", &step.database)] {
                    if *value != here(&format!("{name}Name")) && !here(&format!("{name}Name")).is_empty() {
                        out.insert(name, value);
                    }
                }
                Bson::Document(out)
            })
            .collect();
        match <[Bson; 1]>::try_from(steps) {
            Ok([one]) => owner.insert("through", one),
            Err(several) => owner.insert("through", several),
        };
        let author = param_text(params, "authorColumn");
        if !author.is_empty() {
            owner.insert("authorColumn", author);
        }
    }
    owner.insert("identity", format!("{identity}.{}", param_text(params, "identityField")));
    if let Some(everybody) = params.get("everybody").filter(|everybody| is_truthy(everybody)) {
        owner.insert("everybody", everybody.clone());
    }
    crate::instance::row_owner::RowOwner::of(Some(&Bson::Document(owner.clone())))?;
    Ok(vec![("rowAccess", Bson::from("owner")), ("rowOwner", Bson::Document(owner))])
}

/// The snippet the report shows for a default secret which requires no person token (`buildSecretAuthProvidersSnippet`).
#[must_use]
pub fn secret_auth_providers_snippet(provider_names: &[String]) -> String {
    let providers = provider_names.iter().map(|name| quoted_simply(name)).collect::<Vec<_>>().join(", ");
    [
        "// In the default secret, inside \"common\" :".to_owned(),
        "common: {".to_owned(),
        "    // ...".to_owned(),
        "    // A person token of one of these auth providers becomes mandatory on every API of the account."
            .to_owned(),
        format!("    authProviders: [{providers}],"),
        "}".to_owned(),
    ]
    .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security::hook_analyzer;

    #[test]
    fn names_and_settings() {
        assert_eq!(default_row_scope_hook_name("shop.order lines"), "Row scope - order_lines");
        assert_eq!(default_row_scope_hook_name(""), "Row scope - rows");
        assert_eq!(default_row_scope_hook_name("a😀"), "Row scope - a__");
        let code =
            collection_settings_code("orders", &["AMDB".to_owned(), "it's".to_owned()], false, true, "TOKEN_ACCESS");
        assert!(code.contains("    authProviders: ['AMDB', 'it\\'s'],"));
        assert!(code.contains("    enableCaching: false, //"));
        assert!(code.contains("    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,"));
        // Settings which kept everybody out keep doing so.
        let closed = collection_settings_code("orders", &["AMDB".to_owned()], false, false, "NO_ACCESS");
        assert!(closed.contains("    apiAccessType: T.EAPIAccessType.NO_ACCESS,"), "{closed}");
    }

    fn hook(family: Family, level: &str) -> RowScopeHook {
        RowScopeHook {
            level: level.to_owned(),
            collections: if level == "DATABASE" { vec!["orders".to_owned()] } else { Vec::new() },
            owner_column: "customer_id".to_owned(),
            identity: "authAMDB".to_owned(),
            identity_field: "_id".to_owned(),
            deny_unscopable_apis: true,
            stamp_owner_on_writes: true,
            guard_internal_calls: true,
            scope_label: Some("mongodb / shop / orders".to_owned()),
            generated_at: Some(0),
            language: Some(family),
            through: Vec::new(),
            author_column: None,
        }
    }

    #[test]
    fn a_new_hook_gets_a_name_no_other_hook_of_its_document_has() {
        let taken = ["Row scope - orders".to_owned(), "Row scope - orders (2)".to_owned()];
        assert_eq!(free_name("Row scope - orders", &taken), "Row scope - orders (3)");
        assert_eq!(free_name("Row scope - orders", &taken[1..]), "Row scope - orders");
        assert_eq!(free_name("other", &taken), "other");
    }

    #[test]
    fn the_settings_of_a_collection_are_named_after_it() {
        assert_eq!(settings_name_of("orders"), "orders");
        assert_eq!(settings_name_of("public.orders"), "public_orders");
        assert_eq!(settings_name_of("my orders-2_x"), "my orders-2_x");
        // A letter out of the basic plane is two units of UTF-16 : two underscores, as JavaScript writes them.
        assert_eq!(settings_name_of("a😀é"), "a___");
    }

    /// The hook of every language is read by the report as one which scopes every family of APIs, at both levels.
    #[test]
    fn the_hook_of_every_language_scopes_every_family() {
        for family in Family::ALL {
            for level in ["COLLECTION", "DATABASE"] {
                let code = row_scope_hook_code(&hook(family, level));
                let analysis = hook_analyzer::analyze_in_now(&code, Some(family.language().0));
                assert_eq!(analysis.parse_error, None, "{family:?} {level}\n{code}");
                assert_eq!(analysis.identities, ["authAMDB"], "{family:?} {level}");
                assert!(analysis.guards_internal_calls, "{family:?} {level}");
                assert_eq!(analysis.merge_style, "AND", "{family:?} {level}");
                assert_eq!(analysis.verdict(), "SCOPES", "{family:?} {level}\n{code}");
                assert_eq!(
                    analysis.covered_families(),
                    ["QUERY_FIND", "BODY_FIND", "STAMP_OWNER", "UNSCOPABLE"],
                    "{family:?} {level}\n{code}"
                );
                assert_eq!(analysis.uses_params_collection, level == "DATABASE", "{family:?} {level}");
                assert!(code.contains("generated by the API Security Report on 1970-01-01"), "{family:?}");
                assert!(code.contains("customer_id"), "{family:?}");
            }
        }
    }

    /// Without the switches : no stamp, no refusal, no guard, and the code says so.
    #[test]
    fn the_switches_are_followed_in_every_language() {
        for family in Family::ALL {
            let options = RowScopeHook {
                deny_unscopable_apis: false,
                stamp_owner_on_writes: false,
                guard_internal_calls: false,
                ..hook(family, "COLLECTION")
            };
            let code = row_scope_hook_code(&options);
            let analysis = hook_analyzer::analyze_in_now(&code, Some(family.language().0));
            assert_eq!(analysis.parse_error, None, "{family:?}");
            assert!(analysis.scopes_query_find && analysis.scopes_body_find, "{family:?}\n{code}");
            assert!(!analysis.stamps_body, "{family:?}\n{code}");
            assert!(!analysis.denies_unscopable, "{family:?}\n{code}");
            assert!(!analysis.guards_internal_calls, "{family:?}\n{code}");
            assert!(code.contains("NOT scoped by this hook"), "{family:?}");
        }
    }

    /// The hook of the items of the orders : each item hangs on an order by `order_id`, and persons own the orders by
    /// `customer_id`. Two tables away : the notes of the items, by `item_id`, through the items.
    pub(super) fn through_hook(family: Family, level: &str, tables: usize) -> RowScopeHook {
        let orders = ThroughStep {
            instance: "mongodb".to_owned(),
            database: "shop".to_owned(),
            collection: "orders".to_owned(),
            by: "customer_id".to_owned(),
            key: "_id".to_owned(),
        };
        let items = ThroughStep { collection: "order_items".to_owned(), by: "order_id".to_owned(), ..orders.clone() };
        let (link, through, label) = if tables == 1 {
            ("order_id", vec![orders], "mongodb / shop / order_items")
        } else {
            ("item_id", vec![orders, items], "mongodb / shop / item_notes")
        };
        RowScopeHook {
            owner_column: link.to_owned(),
            through,
            scope_label: Some(label.to_owned()),
            collections: if level == "DATABASE" {
                vec![label.rsplit(" / ").next().unwrap_or_default().to_owned()]
            } else {
                Vec::new()
            },
            ..hook(family, level)
        }
    }

    /// The hook of a collection whose rows hang on the rows persons own : read as one which scopes every family, at both
    /// levels, one or two tables away. It reads the keys of the rows of the person with `g.sys.db.query`, without the hooks
    /// of those tables, and checks the row each write names.
    #[test]
    fn the_hook_through_the_rows_of_the_person_scopes_every_family_in_every_language() {
        for family in Family::ALL {
            for (level, tables) in [("COLLECTION", 1), ("DATABASE", 1), ("COLLECTION", 2)] {
                let code = row_scope_hook_code(&through_hook(family, level, tables));
                let analysis = hook_analyzer::analyze_in_now(&code, Some(family.language().0));
                let name = format!("{family:?} {level} {tables}");
                assert_eq!(analysis.parse_error, None, "{name}\n{code}");
                assert_eq!(analysis.identities, ["authAMDB"], "{name}");
                assert!(analysis.guards_internal_calls, "{name}");
                assert_eq!(analysis.merge_style, "AND", "{name}\n{code}");
                assert_eq!(analysis.verdict(), "SCOPES", "{name}\n{code}");
                assert_eq!(
                    analysis.covered_families(),
                    ["QUERY_FIND", "BODY_FIND", "STAMP_OWNER", "UNSCOPABLE"],
                    "{name}\n{code}"
                );
                assert!(analysis.picked_apis.is_empty(), "{name} : {:?}", analysis.picked_apis);
                assert_eq!(analysis.uses_params_collection, level == "DATABASE", "{name}");
                let way = if tables == 1 {
                    "\"order_id\" holds the \"_id\" of a row of \"orders\", whose \"customer_id\" is the person."
                } else {
                    "\"item_id\" holds the \"_id\" of a row of \"order_items\", whose \"order_id\" holds the \"_id\" of a row of \"orders\", whose \"customer_id\" is the person."
                };
                assert!(code.contains(way), "{name}\n{code}");
                let refusal = if tables == 1 {
                    "does not name a row of \\\"orders\\\" which is yours."
                } else {
                    "does not name a row of \\\"order_items\\\" which is yours."
                };
                let refusal =
                    if family == Family::JavaScript { refusal.replace("\\\"", "\"") } else { refusal.to_owned() };
                assert!(code.contains(&refusal), "{name}\n{code}");
                // The tables it reads, without their hooks, and nothing of an owner column of the collection itself.
                assert!(code.contains("$in"), "{name}");
                assert!(
                    !code.contains("OWNER_COLUMN") && !code.contains("ownerColumn") && !code.contains("OwnerColumn")
                );
                let skips = [
                    "skipHookRunning: true",
                    "skip_hook_running=True",
                    "SkipHookRunning = true",
                    "SkipHookRunning: am.Ptr(true)",
                    ".skip_hook_running(true)",
                    ".skipHookRunning(true)",
                ];
                assert!(skips.iter().any(|skip| code.contains(skip)), "{name}\n{code}");
            }
        }
    }

    /// Where a row has a column for who wrote it, the hook through the row it hangs on writes the person into it, and never
    /// filters by it : a row another person wrote is still one of the person's.
    #[test]
    fn the_author_of_a_row_is_stamped_and_no_filter() {
        for family in Family::ALL {
            let with = |stamp: bool| {
                row_scope_hook_code(&RowScopeHook {
                    author_column: Some("written_by".to_owned()),
                    stamp_owner_on_writes: stamp,
                    ..through_hook(family, "COLLECTION", 1)
                })
            };
            let code = with(true);
            let analysis = hook_analyzer::analyze_in_now(&code, Some(family.language().0));
            assert_eq!(analysis.parse_error, None, "{family:?}\n{code}");
            assert_eq!(analysis.verdict(), "SCOPES", "{family:?}\n{code}");
            assert_eq!(analysis.merge_style, "AND", "{family:?}\n{code}");
            assert_eq!(code.matches("written_by").count(), 1, "{family:?} : named once, in its constant\n{code}");
            assert!(code.contains(WROTE_COMMENT), "{family:?}\n{code}");
            // A hook which stamps nothing stamps no author either.
            assert!(!with(false).contains("written_by"), "{family:?}");
            // Nor does the hook of a collection which names its owner itself.
            let own = RowScopeHook { author_column: Some("written_by".to_owned()), ..hook(family, "COLLECTION") };
            assert_eq!(row_scope_hook_code(&own), row_scope_hook_code(&hook(family, "COLLECTION")), "{family:?}");
        }
        // The parameters of the action carry it.
        let step = doc! { "instance": "m", "database": "shop", "collection": "tickets", "by": "user_id", "key": "id" };
        let params =
            doc! { "ownerColumn": "ticket_id", "authorColumn": "user_id", "identityField": "id", "through": [step] };
        let code =
            row_scope_code_of_action(&params, ("m", "shop", "messages"), "COLLECTION", Family::JavaScript, Some(0))
                .expect("the hook");
        assert!(code.contains("const AUTHOR_COLUMN = 'user_id';"), "{code}");
    }

    /// Without the switches the hook of a collection whose rows hang on others checks no write, refuses nothing and
    /// scopes the internal calls too : it still scopes the filters.
    #[test]
    fn the_switches_are_followed_through_the_rows_of_the_person() {
        for family in Family::ALL {
            let options = RowScopeHook {
                deny_unscopable_apis: false,
                stamp_owner_on_writes: false,
                guard_internal_calls: false,
                ..through_hook(family, "COLLECTION", 1)
            };
            let code = row_scope_hook_code(&options);
            let analysis = hook_analyzer::analyze_in_now(&code, Some(family.language().0));
            assert_eq!(analysis.parse_error, None, "{family:?}");
            assert!(analysis.scopes_query_find && analysis.scopes_body_find, "{family:?}\n{code}");
            assert!(!analysis.stamps_body, "{family:?}\n{code}");
            assert!(!analysis.denies_unscopable, "{family:?}\n{code}");
            assert!(!analysis.guards_internal_calls, "{family:?}\n{code}");
            assert!(!code.contains("does not name a row"), "{family:?}\n{code}");
            assert!(code.contains("NOT scoped by this hook"), "{family:?}");
        }
    }

    /// What the dialog of the row scoping hook asks for makes the settings of the table as well : the same owner, the same
    /// way.
    #[test]
    fn the_settings_of_a_table_say_what_the_hook_does() {
        let own = doc! { "ownerColumn": "customer_id", "identity": "authAMDB", "identityField": "_id" };
        let code = |params: &Document| -> Result<String, String> {
            let settings: Vec<(&str, String)> = row_access_of_action(params)?
                .into_iter()
                .map(|(name, value)| (name, crate::security::code::patch::literal(&value, 4)))
                .collect();
            let of_database =
                doc! { "apiAccessType": "NO_ACCESS", "authProviders": ["people"], "enableCaching": false };
            Ok(new_table_settings_code("orders", Some(&of_database), &settings))
        };
        assert_eq!(
            code(&own).as_deref(),
            Ok(
                "import * as T from 'types';\n\nlet instanceColSetting: T.IInstanceApiSettingsTypes = {\n    name: 'orders',\n    apiAccessType: T.EAPIAccessType.NO_ACCESS, // as its database\n    authProviders: ['people'], // as its database\n    rowAccess: 'owner',\n    rowOwner: { column: 'customer_id', identity: 'authAMDB._id' },\n};\nmodule.exports = instanceColSetting;"
            )
        );
        let step = |collection: &str, by: &str, database: &str| doc! { "instance": "m", "database": database, "collection": collection, "by": by, "key": "id" };
        let through = doc! {
            "ownerColumn": "item_id", "authorColumn": "user_id", "identityField": "id", "instanceName": "m", "databaseName": "shop",
            "through": [step("orders", "customer_id", "erp"), step("order_items", "order_id", "shop")],
        };
        let settings = row_access_of_action(&through).expect("the owner");
        let owner = settings[1].1.as_document().expect("an object");
        assert_eq!(
            *owner,
            doc! {
                "through": [
                    { "column": "item_id", "table": "order_items" },
                    { "column": "order_id", "table": "orders", "ownerColumn": "customer_id", "database": "erp" },
                ],
                "authorColumn": "user_id", "identity": "authAMDB.id",
            }
        );
        assert_eq!(
            row_access_of_action(&doc! { "rowAccess": "shared" }),
            Ok(vec![("rowAccess", Bson::from("shared"))])
        );
        let asked = row_access_of_action(&doc! { "identityField": "id" }).expect_err("no column is chosen");
        assert_eq!(asked, "Please choose the column which says who owns a row.");
    }

    #[test]
    fn the_rules_of_columns_keep_what_was_allowed() {
        let paths = ["id", "amount", "address", "address.city", "amounts"].map(str::to_owned);
        let both = |write: bool| doc! { "allowRead": true, "allowWrite": write };
        assert_eq!(
            column_rules(None, &paths, &["amount".to_owned(), "address".to_owned()]),
            doc! { "id": both(true), "amount": both(false), "address": both(false), "address.city": both(false), "amounts": both(true) }
        );
        // Rules which are there stay as they are : a hidden column stays hidden, one which is not listed is not added.
        let given = doc! { "id": both(true), "amount": both(true), "note": { "allowRead": false, "allowWrite": true } };
        assert_eq!(
            column_rules(Some(&given), &paths, &["amount".to_owned()]),
            doc! { "id": both(true), "amount": both(false), "note": { "allowRead": false, "allowWrite": true } }
        );
    }

    /// Settings which are there are changed at one place : what somebody wrote in them stays, comments too.
    #[test]
    fn an_action_changes_only_its_own_settings() {
        let code = "import * as T from 'types';\n\nlet s: T.IInstanceApiSettingsTypes = {\n    name: 'orders',\n    // nothing in the clear\n    acceptOnlyEncryptedData: true,\n    personsMayWrite: ['status'],\n};\nmodule.exports = s;\n";
        let given = doc! { "personsMayWrite": ["status"] };
        let params = doc! { "columns": ["note", "status"] };
        let settings = settings_of_action("MARK_WRITABLE_COLUMNS", &params, Some(&given)).expect("settings");
        assert_eq!(
            table_settings_code("orders", Some(code), None, &settings),
            Some(code.replace("['status']", "['status', 'note']"))
        );
        let token = [("apiAccessType", Bson::from("TOKEN_ACCESS")), ("authProviders", Bson::from(vec!["people"]))];
        let changed = table_settings_code("orders", Some(code), None, &token).expect("changed");
        assert!(changed.contains("    acceptOnlyEncryptedData: true,\n    personsMayWrite: ['status'],\n    apiAccessType: T.EAPIAccessType.TOKEN_ACCESS,\n    authProviders: ['people'],\n};"), "{changed}");
        assert_eq!(table_settings_code("orders", Some("module.exports = made();"), None, &token), None);
        assert!(settings_of_action("MARK_WRITABLE_COLUMNS", &doc! {}, None).is_err());
        assert!(settings_of_action("SET_DATABASE_PURPOSE", &doc! { "databasePurpose": "old" }, None).is_err());
        assert_eq!(
            settings_of_action("SET_DATABASE_PURPOSE", &doc! { "databasePurpose": "test" }, None),
            Ok(vec![("databasePurpose", Bson::from("test"))])
        );
    }

    /// The dialog gives texts : the settings hold values of the types of the columns, on any database.
    #[test]
    fn what_the_server_writes_has_the_types_of_the_columns() {
        let written = |types: Document, values: Document, given: Document| {
            settings_of_action("SET_SERVER_WRITES", &doc! { "types": types, "values": values }, Some(&given))
        };
        let types = doc! { "amount": "numeric(10,2)", "active": "boolean", "paid": "bit", "level": "integer", "status": "varchar(20)", "created_at": "timestamp", "rate": "DOUBLE" };
        let values = doc! { "amount": "0", "active": "yes", "paid": "false", "level": " 3 ", "status": "0", "created_at": "NOW", "rate": "1.5", "kind": "true", "count": "7", "word": "new" };
        assert_eq!(
            written(types.clone(), values, doc! {}),
            Ok(vec![(
                "serverWrites",
                Bson::Document(doc! {
                    "amount": 0_i64, "active": true, "paid": false, "level": 3_i64, "status": "0", "created_at": "NOW",
                    "rate": 1.5, "kind": true, "count": 7_i64, "word": "new",
                })
            )])
        );
        // What the settings said before stays, a value which is no value of the column is refused in words.
        assert_eq!(
            written(doc! {}, doc! { "status": "OPEN" }, doc! { "serverWrites": { "active": true, "status": "NEW" } }),
            Ok(vec![("serverWrites", Bson::Document(doc! { "active": true, "status": "OPEN" }))])
        );
        assert_eq!(
            written(types.clone(), doc! { "active": "maybe" }, doc! {}),
            Err("\"maybe\" is neither true nor false.".to_owned())
        );
        assert_eq!(
            written(types.clone(), doc! { "amount": "a lot" }, doc! {}),
            Err("\"a lot\" is no number.".to_owned())
        );
        assert!(written(types, doc! {}, doc! {}).is_err());
        // Into the code of the settings, as people write it.
        let settings = written(doc! {}, doc! { "status": "OPEN", "active": "true" }, doc! {}).expect("settings");
        let code = table_settings_code("tickets", None, None, &settings).expect("the code");
        assert!(code.contains("serverWrites: { status: 'OPEN', active: true },"), "{code}");
    }

    /// The parameters of the action name the way : each table whole, the column of the collection chosen.
    #[test]
    fn the_action_names_the_way_whole() {
        let step = |collection: &str, by: &str| doc! { "instance": "mongodb", "database": "shop", "collection": collection, "by": by, "key": "_id" };
        let params = |link: &str, steps: Vec<Document>| {
            doc! { "ownerColumn": link, "identityField": "_id", "through": steps, "codeLanguage": "typescript" }
        };
        let place = ("mongodb", "shop", "order_items");
        let action = |params: &Document, place| {
            row_scope_code_of_action(params, place, "COLLECTION", Family::JavaScript, Some(0))
        };
        let code = action(&params("order_id", vec![step("orders", "customer_id")]), place).expect("the hook");
        assert!(code.contains("const LINK_COLUMN = 'order_id';"), "{code}");
        assert!(
            code.contains(
                "    { instance: 'mongodb', database: 'shop', collection: 'orders', by: 'customer_id', key: '_id' },"
            ),
            "{code}"
        );
        assert!(code.contains("Row scoping pre-hook for mongodb / shop / order_items, generated by the API Security Report on 1970-01-01."), "{code}");
        // The column of the collection is not chosen : said with the table it links to.
        assert_eq!(
            action(&params("", vec![step("orders", "customer_id")]), place),
            Err("Please choose the column which holds the key of the row of \"orders\" a row hangs on.".to_owned())
        );
        // A table of the way not known whole : nothing is written.
        let refused = action(&params("order_id", vec![step("orders", "")]), place)
            .expect_err("a table without the column of the person");
        assert!(refused.contains("\"orders\""), "{refused}");
        // Without a way : the owner column of the collection, as before.
        let mut plain = params("customer_id", Vec::new());
        plain.remove("through");
        let code = action(&plain, ("mongodb", "shop", "orders")).expect("the hook");
        assert!(code.contains("const OWNER_COLUMN = 'customer_id';") && !code.contains("WAY"), "{code}");
        assert_eq!(RowScopeHook::of(&params("order_id", vec![step("orders", "customer_id")])).through.len(), 1);
        assert_eq!(ThroughStep::of(&step("orders", "customer_id")).to_document(), step("orders", "customer_id"));
    }

    /// What the user typed into the dialog is a text of the code, quoted as TypeScript quotes.
    #[test]
    fn names_are_quoted_as_typescript_quotes() {
        let options =
            RowScopeHook { owner_column: "it's \\ here".to_owned(), ..hook(Family::JavaScript, "COLLECTION") };
        assert!(row_scope_hook_code(&options).contains("const OWNER_COLUMN = 'it\\'s \\\\ here';"));
        assert_eq!(secret_lookup(Family::JavaScript, "it's.stripe"), "await g.sys.system.getSecret('it\\'s.stripe')");
    }
}

#[cfg(test)]
#[path = "fix_templates_run_tests.rs"]
mod run_tests;
