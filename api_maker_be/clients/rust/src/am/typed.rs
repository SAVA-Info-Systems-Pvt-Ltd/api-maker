//! The typed calls of `g` : what each call of `g.sys` takes and answers, the request and the answer, with the types of
//! Rust. Written from types.ts : do not edit.

use crate::am::{Errors, Map, Saved, Value, read};

// ───────────────────────────────────────── what the calls take ─────────────────────────────────────────

/// What `getAll` and `getAllByStream` take : the table, and which of its rows.
///
/// ```ignore
/// GetAll::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GetAll(Map<String, Value>);

impl GetAll {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related tables.
    #[must_use]
    pub fn find(mut self, find: impl Into<Value>) -> Self {
        read::under(&mut self.0, "queryParams").insert("find".to_owned(), find.into());
        self
    }

    /// Rows to leave out first.
    #[must_use]
    pub fn skip(mut self, skip: i64) -> Self {
        read::under(&mut self.0, "queryParams").insert("skip".to_owned(), Value::from(skip));
        self
    }

    /// At most this many rows.
    #[must_use]
    pub fn limit(mut self, limit: i64) -> Self {
        read::under(&mut self.0, "queryParams").insert("limit".to_owned(), Value::from(limit));
        self
    }

    /// "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
    #[must_use]
    pub fn sort(mut self, sort: impl Into<Value>) -> Self {
        read::under(&mut self.0, "queryParams").insert("sort".to_owned(), sort.into());
        self
    }

    /// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
    #[must_use]
    pub fn select(mut self, select: impl Into<Value>) -> Self {
        read::under(&mut self.0, "queryParams").insert("select".to_owned(), select.into());
        self
    }

    /// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
    #[must_use]
    pub fn deep(mut self, deep: impl Into<Value>) -> Self {
        read::under(&mut self.0, "queryParams").insert("deep".to_owned(), deep.into());
        self
    }

    /// true : the full response holds `totalCount`, the rows `find` matches before skip and limit.
    #[must_use]
    pub fn get_total_count(mut self, get_total_count: bool) -> Self {
        read::under(&mut self.0, "queryParams").insert("getTotalCount".to_owned(), Value::from(get_total_count));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(GetAll);

/// What `getById` takes : the table, and the id of the row.
///
/// ```ignore
/// GetById::new("mongodb", "shop", "products", 1)
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GetById(Map<String, Value>);

impl GetById {
    /// Made with what it is about : `instance`, `database`, `collection`, `id`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>, id: impl Into<Value>) -> Self {
        Self::default().instance(instance).database(database).collection(collection).id(id)
    }

    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn on(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// Value of the primary key, or of the column `primaryKey`.
    ///
    /// Required.
    #[must_use]
    pub fn id(mut self, id: impl Into<Value>) -> Self {
        self.0.insert("id".to_owned(), id.into());
        self
    }

    /// Another column to find the row by.
    #[must_use]
    pub fn primary_key(mut self, primary_key: impl Into<String>) -> Self {
        self.0.insert("primaryKey".to_owned(), Value::String(primary_key.into()));
        self
    }

    /// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
    #[must_use]
    pub fn select(mut self, select: impl Into<Value>) -> Self {
        self.0.insert("select".to_owned(), select.into());
        self
    }

    /// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
    #[must_use]
    pub fn deep(mut self, deep: impl Into<Value>) -> Self {
        self.0.insert("deep".to_owned(), deep.into());
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(GetById);

/// What `saveSingleOrMultiple` and `masterSave` take : the table, and the row or the rows to save.
///
/// ```ignore
/// Save::new("mongodb", "shop", "products", json!({ "name": "Pen" }))
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Save(Map<String, Value>);

impl Save {
    /// Made with what it is about : `instance`, `database`, `collection`, `save_data`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>, save_data: impl Into<Value>) -> Self {
        Self::default().instance(instance).database(database).collection(collection).save_data(save_data)
    }

    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn on(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// The row to save (an object), or the rows (an array).
    #[must_use]
    pub fn save_data(mut self, save_data: impl Into<Value>) -> Self {
        self.0.insert("saveData".to_owned(), save_data.into());
        self
    }

    /// Default true, if true, it will allow update by id & replace by id & master save without version field and it
    /// will not throw error when version is different.
    #[must_use]
    pub fn skip_concurrency_control(mut self, skip_concurrency_control: bool) -> Self {
        self.0.insert("skipConcurrencyControl".to_owned(), Value::from(skip_concurrency_control));
        self
    }

    /// Default true : the saved rows are returned. false : only `{ savedRowsCount }`, and the rows are not read
    /// back.
    #[must_use]
    pub fn return_data(mut self, return_data: bool) -> Self {
        self.0.insert("returnData".to_owned(), Value::from(return_data));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(Save);

/// What `query` and `queryByStream` take : the table, and which of its rows.
///
/// ```ignore
/// Query::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Query(Map<String, Value>);

impl Query {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// The filter : a value per column, MongoDB operators ($gte, $in, $or...), dotted keys for related tables.
    #[must_use]
    pub fn find(mut self, find: impl Into<Value>) -> Self {
        self.0.insert("find".to_owned(), find.into());
        self
    }

    /// "-last_update,first_name" (- for descending), or `{ last_update: -1 }`.
    #[must_use]
    pub fn sort(mut self, sort: impl Into<Value>) -> Self {
        self.0.insert("sort".to_owned(), sort.into());
        self
    }

    /// Rows to leave out first.
    #[must_use]
    pub fn skip(mut self, skip: i64) -> Self {
        self.0.insert("skip".to_owned(), Value::from(skip));
        self
    }

    /// At most this many rows.
    #[must_use]
    pub fn limit(mut self, limit: i64) -> Self {
        self.0.insert("limit".to_owned(), Value::from(limit));
        self
    }

    /// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
    #[must_use]
    pub fn select(mut self, select: impl Into<Value>) -> Self {
        self.0.insert("select".to_owned(), select.into());
        self
    }

    /// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
    #[must_use]
    pub fn deep(mut self, deep: impl Into<Value>) -> Self {
        self.0.insert("deep".to_owned(), deep.into());
        self
    }

    /// SQL databases : the columns the rows are grouped by.
    #[must_use]
    pub fn group_by(mut self, group_by: impl Into<Value>) -> Self {
        self.0.insert("groupBy".to_owned(), group_by.into());
        self
    }

    /// true : the full response holds `totalCount`, the rows `find` matches before skip and limit.
    #[must_use]
    pub fn get_total_count(mut self, get_total_count: bool) -> Self {
        self.0.insert("getTotalCount".to_owned(), Value::from(get_total_count));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(Query);

/// What `count` takes : the table, and which of its rows are counted.
///
/// ```ignore
/// Count::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Count(Map<String, Value>);

impl Count {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// The rows to count. Without it, the whole table.
    #[must_use]
    pub fn find(mut self, find: impl Into<Value>) -> Self {
        self.0.insert("find".to_owned(), find.into());
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(Count);

/// What `updateById` and `replaceById` take : the table, the id of the row and its new values.
///
/// ```ignore
/// UpdateById::new("mongodb", "shop", "products", 1)
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UpdateById(Map<String, Value>);

impl UpdateById {
    /// Made with what it is about : `instance`, `database`, `collection`, `id`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>, id: impl Into<Value>) -> Self {
        Self::default().instance(instance).database(database).collection(collection).id(id)
    }

    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn on(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// Value of the primary key, or of the column `primaryKey`.
    #[must_use]
    pub fn id(mut self, id: impl Into<Value>) -> Self {
        self.0.insert("id".to_owned(), id.into());
        self
    }

    /// The columns to change (update by id), or the whole new row (replace by id).
    #[must_use]
    pub fn update_data(mut self, update_data: impl Into<Value>) -> Self {
        self.0.insert("updateData".to_owned(), update_data.into());
        self
    }

    /// Another column to find the row by.
    #[must_use]
    pub fn primary_key(mut self, primary_key: impl Into<String>) -> Self {
        self.0.insert("primaryKey".to_owned(), Value::String(primary_key.into()));
        self
    }

    /// true : inserts the row when there is none with this id.
    #[must_use]
    pub fn upsert(mut self, upsert: bool) -> Self {
        self.0.insert("upsert".to_owned(), Value::from(upsert));
        self
    }

    /// 'before' : answer with the row as it was before the change. 'after' by default.
    #[must_use]
    pub fn return_document(mut self, return_document: impl Into<String>) -> Self {
        self.0.insert("returnDocument".to_owned(), Value::String(return_document.into()));
        self
    }

    /// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
    #[must_use]
    pub fn select(mut self, select: impl Into<Value>) -> Self {
        self.0.insert("select".to_owned(), select.into());
        self
    }

    /// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
    #[must_use]
    pub fn deep(mut self, deep: impl Into<Value>) -> Self {
        self.0.insert("deep".to_owned(), deep.into());
        self
    }

    /// System will throw when record not found for the operation
    #[must_use]
    pub fn throw_error_if_record_not_found(mut self, throw_error_if_record_not_found: bool) -> Self {
        self.0.insert("throwErrorIfRecordNotFound".to_owned(), Value::from(throw_error_if_record_not_found));
        self
    }

    /// Default true, if true, it will allow update by id & replace by id & master save without version field and it
    /// will not throw error when version is different.
    #[must_use]
    pub fn skip_concurrency_control(mut self, skip_concurrency_control: bool) -> Self {
        self.0.insert("skipConcurrencyControl".to_owned(), Value::from(skip_concurrency_control));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(UpdateById);

/// What `updateMany` takes : the table, which of its rows change, and their new values.
///
/// ```ignore
/// UpdateMany::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UpdateMany(Map<String, Value>);

impl UpdateMany {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// The rows to change. `{}` : every row.
    ///
    /// Required.
    #[must_use]
    pub fn find(mut self, find: impl Into<Value>) -> Self {
        self.0.insert("find".to_owned(), find.into());
        self
    }

    /// The columns to change, with their new values.
    ///
    /// Required.
    #[must_use]
    pub fn update_data(mut self, update_data: impl Into<Value>) -> Self {
        self.0.insert("updateData".to_owned(), update_data.into());
        self
    }

    /// Default false. true : `updatedRows` is returned too, the rows `find` matched as they are after the update.
    #[must_use]
    pub fn return_data(mut self, return_data: bool) -> Self {
        self.0.insert("returnData".to_owned(), Value::from(return_data));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(UpdateMany);

/// What `aggregate` takes : the collection, and the stages of the pipeline.
///
/// ```ignore
/// Aggregate::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Aggregate(Map<String, Value>);

impl Aggregate {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// The pipeline, an array of stages : `[{ $match: { ... } }, { $group: { ... } }]`.
    #[must_use]
    pub fn aggregate_query(mut self, aggregate_query: impl IntoIterator<Item = impl Into<Value>>) -> Self {
        self.0.insert("aggregateQuery".to_owned(), Value::Array(aggregate_query.into_iter().map(Into::into).collect()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(Aggregate);

/// What `removeById` takes : the table, and the id of the row.
///
/// ```ignore
/// RemoveById::new("mongodb", "shop", "products", 1)
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemoveById(Map<String, Value>);

impl RemoveById {
    /// Made with what it is about : `instance`, `database`, `collection`, `id`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>, id: impl Into<Value>) -> Self {
        Self::default().instance(instance).database(database).collection(collection).id(id)
    }

    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn on(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// Value of the primary key, or of the column `primaryKey`.
    #[must_use]
    pub fn id(mut self, id: impl Into<Value>) -> Self {
        self.0.insert("id".to_owned(), id.into());
        self
    }

    /// Another column to find the row by.
    #[must_use]
    pub fn primary_key(mut self, primary_key: impl Into<String>) -> Self {
        self.0.insert("primaryKey".to_owned(), Value::String(primary_key.into()));
        self
    }

    /// "first_name,last_name", "-password" (everything but), or `{ first_name: 1 }`.
    #[must_use]
    pub fn select(mut self, select: impl Into<Value>) -> Self {
        self.0.insert("select".to_owned(), select.into());
        self
    }

    /// Replaces the ids of columns by the related rows : `[{ s_key: 'customer_id', t_col: 'customers' }]`.
    #[must_use]
    pub fn deep(mut self, deep: impl Into<Value>) -> Self {
        self.0.insert("deep".to_owned(), deep.into());
        self
    }

    /// System will throw when record not found for the operation
    #[must_use]
    pub fn throw_error_if_record_not_found(mut self, throw_error_if_record_not_found: bool) -> Self {
        self.0.insert("throwErrorIfRecordNotFound".to_owned(), Value::from(throw_error_if_record_not_found));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(RemoveById);

/// What `removeByQuery` takes : the table, and which of its rows are removed.
///
/// ```ignore
/// RemoveByQuery::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RemoveByQuery(Map<String, Value>);

impl RemoveByQuery {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// The rows to remove. Without it, or with `{}`, every row of the table.
    #[must_use]
    pub fn find(mut self, find: impl Into<Value>) -> Self {
        self.0.insert("find".to_owned(), find.into());
        self
    }

    /// Default false : only `deletedRowsCount` is returned. true : `deletedRows` and `ids` too, the rows read
    /// before they go.
    #[must_use]
    pub fn return_data(mut self, return_data: bool) -> Self {
        self.0.insert("returnData".to_owned(), Value::from(return_data));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(RemoveByQuery);

/// What `distinct` and `distinctQuery` take : the table, and the column whose values are asked for.
///
/// ```ignore
/// Distinct::new("mongodb", "shop", "products", "category")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Distinct(Map<String, Value>);

impl Distinct {
    /// Made with what it is about : `instance`, `database`, `collection`, `distinct_field`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>, distinct_field: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection).distinct_field(distinct_field)
    }

    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn on(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// The column, or the columns of a combination : "first_name,pincode".
    ///
    /// Required.
    #[must_use]
    pub fn distinct_field(mut self, distinct_field: impl Into<String>) -> Self {
        self.0.insert("distinctField".to_owned(), Value::String(distinct_field.into()));
        self
    }

    /// 'asc' (default) or 'desc', one per column : "asc,desc". Also 1 / -1, true / false.
    #[must_use]
    pub fn order(mut self, order: impl Into<Value>) -> Self {
        self.0.insert("order".to_owned(), order.into());
        self
    }

    /// The rows to look at (distinctQuery).
    #[must_use]
    pub fn find(mut self, find: impl Into<Value>) -> Self {
        self.0.insert("find".to_owned(), find.into());
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(Distinct);

/// What `arrayOperations` takes : the collection, which of its rows change, and what is done to their lists.
///
/// ```ignore
/// ArrayOperations::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArrayOperations(Map<String, Value>);

impl ArrayOperations {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// The rows to change.
    ///
    /// Required.
    #[must_use]
    pub fn find(mut self, find: impl Into<Value>) -> Self {
        self.0.insert("find".to_owned(), find.into());
        self
    }

    /// The fields of the rows to answer with. Not sent by g.sys.db.arrayOperations : its rows hold `_id` and the
    /// changed field.
    #[must_use]
    pub fn select(mut self, select: impl Into<Value>) -> Self {
        self.0.insert("select".to_owned(), select.into());
        self
    }

    /// Run one after the other, each on every row `find` matches.
    ///
    /// Required.
    #[must_use]
    pub fn operations(mut self, operations: impl IntoIterator<Item = ArrayOperation>) -> Self {
        self.0.insert("operations".to_owned(), Value::Array(operations.into_iter().map(Into::into).collect()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(ArrayOperations);

/// One change of a list of the rows `arrayOperations` changes.
///
/// ```ignore
/// ArrayOperation::new("push", "tags")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArrayOperation(Map<String, Value>);

impl ArrayOperation {
    /// Made with what it is about : `operation`, `path`.
    #[must_use]
    pub fn new(operation: impl Into<String>, path: impl Into<String>) -> Self {
        Self::default().operation(operation).path(path)
    }

    /// Type of array operation to perform.
    #[must_use]
    pub fn operation(mut self, operation: impl Into<String>) -> Self {
        self.0.insert("operation".to_owned(), Value::String(operation.into()));
        self
    }

    /// Field path to the array being modified.
    #[must_use]
    pub fn path(mut self, path: impl Into<String>) -> Self {
        self.0.insert("path".to_owned(), Value::String(path.into()));
        self
    }

    /// Data to push into the array ($push operation).
    #[must_use]
    pub fn data_to_push(mut self, data_to_push: impl IntoIterator<Item = impl Into<Value>>) -> Self {
        self.0.insert("dataToPush".to_owned(), Value::Array(data_to_push.into_iter().map(Into::into).collect()));
        self
    }

    /// Query to identify items to remove from array ($pull operation).
    #[must_use]
    pub fn query_to_remove(mut self, query_to_remove: impl Into<Value>) -> Self {
        self.0.insert("queryToRemove".to_owned(), query_to_remove.into());
        self
    }

    /// Array of items to remove from array ($pullAll operation).
    #[must_use]
    pub fn data_to_pull(mut self, data_to_pull: impl IntoIterator<Item = impl Into<Value>>) -> Self {
        self.0.insert("dataToPull".to_owned(), Value::Array(data_to_pull.into_iter().map(Into::into).collect()));
        self
    }

    /// Direction for pop operation. -1: Remove first element, 1: Remove last element.
    #[must_use]
    pub fn direction(mut self, direction: i64) -> Self {
        self.0.insert("direction".to_owned(), Value::from(direction));
        self
    }

    /// Position for inserting data in push operation. Used with $each operator when dataToPush is an array.
    #[must_use]
    pub fn position(mut self, position: i64) -> Self {
        self.0.insert("position".to_owned(), Value::from(position));
        self
    }

    /// Number of elements to keep in array after push. Must be used with $each operator. Positive: Keep first N
    /// elements, Negative: Keep last N elements.
    #[must_use]
    pub fn slice(mut self, slice: i64) -> Self {
        self.0.insert("slice".to_owned(), Value::from(slice));
        self
    }

    /// Sort order to apply after push. Must be used with $each operator.
    #[must_use]
    pub fn sort(mut self, sort: i64) -> Self {
        self.0.insert("sort".to_owned(), Value::from(sort));
        self
    }

    /// Object to be used with $set operator for updating array elements.
    #[must_use]
    pub fn data_to_set(mut self, data_to_set: impl Into<Value>) -> Self {
        self.0.insert("dataToSet".to_owned(), data_to_set.into());
        self
    }

    /// Array of filter objects for identifying specific array elements. Used with $set operator to conditionally
    /// update array items.
    #[must_use]
    pub fn array_filters(mut self, array_filters: impl IntoIterator<Item = impl Into<Value>>) -> Self {
        self.0.insert("arrayFilters".to_owned(), Value::Array(array_filters.into_iter().map(Into::into).collect()));
        self
    }

    /// When true and value not found in $set operation, inserts new value.
    ///
    /// Default : false
    #[must_use]
    pub fn upsert(mut self, upsert: bool) -> Self {
        self.0.insert("upsert".to_owned(), Value::from(upsert));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(ArrayOperation);

/// One item of `deep` : the column whose id is replaced by the row it names.
///
/// ```ignore
/// DeepItem::new("customer_id")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeepItem(Map<String, Value>);

impl DeepItem {
    /// Made with what it is about : `s_key`.
    #[must_use]
    pub fn new(s_key: impl Into<String>) -> Self {
        Self::default().s_key(s_key)
    }

    /// The column of this table which holds the id of the related row (the source key). Required.
    ///
    /// Required.
    #[must_use]
    pub fn s_key(mut self, s_key: impl Into<String>) -> Self {
        self.0.insert("s_key".to_owned(), Value::String(s_key.into()));
        self
    }

    /// Source column for virtual field deep population. Specifies which column value is used to compare with
    /// t_keyColumnVirtualLinker in the target collection.
    #[must_use]
    pub fn s_key_column_virtual_linker(mut self, s_key_column_virtual_linker: impl Into<String>) -> Self {
        self.0.insert("s_keyColumnVirtualLinker".to_owned(), Value::String(s_key_column_virtual_linker.into()));
        self
    }

    /// Instance of the related table. The one of this table when absent.
    #[must_use]
    pub fn t_instance(mut self, t_instance: impl Into<String>) -> Self {
        self.0.insert("t_instance".to_owned(), Value::String(t_instance.into()));
        self
    }

    /// Database of the related table. The one of this table when absent.
    #[must_use]
    pub fn t_db(mut self, t_db: impl Into<String>) -> Self {
        self.0.insert("t_db".to_owned(), Value::String(t_db.into()));
        self
    }

    /// The related table or collection. Not needed when the schema of `s_key` names it.
    #[must_use]
    pub fn t_col(mut self, t_col: impl Into<String>) -> Self {
        self.0.insert("t_col".to_owned(), Value::String(t_col.into()));
        self
    }

    /// The column of the related table to match. Its primary key when absent.
    #[must_use]
    pub fn t_key(mut self, t_key: impl Into<String>) -> Self {
        self.0.insert("t_key".to_owned(), Value::String(t_key.into()));
        self
    }

    /// Column in target table that holds data linking to the current table.
    #[must_use]
    pub fn t_key_column_virtual_linker(mut self, t_key_column_virtual_linker: impl Into<String>) -> Self {
        self.0.insert("t_keyColumnVirtualLinker".to_owned(), Value::String(t_key_column_virtual_linker.into()));
        self
    }

    /// Nested deep population configuration.
    #[must_use]
    pub fn deep(mut self, deep: impl Into<Value>) -> Self {
        self.0.insert("deep".to_owned(), deep.into());
        self
    }

    /// Fields to select from the populated data.
    #[must_use]
    pub fn select(mut self, select: impl Into<Value>) -> Self {
        self.0.insert("select".to_owned(), select.into());
        self
    }

    /// When true, populates as an array of objects; otherwise as a single object.
    #[must_use]
    pub fn is_multiple(mut self, is_multiple: bool) -> Self {
        self.0.insert("isMultiple".to_owned(), Value::from(is_multiple));
        self
    }

    /// Filter criteria for the populated data.
    #[must_use]
    pub fn find(mut self, find: impl Into<Value>) -> Self {
        self.0.insert("find".to_owned(), find.into());
        self
    }

    /// Sort order for the populated data.
    #[must_use]
    pub fn sort(mut self, sort: impl Into<Value>) -> Self {
        self.0.insert("sort".to_owned(), sort.into());
        self
    }

    /// Number of records to skip in the populated data. Note: Cannot be directly supported in queries because all
    /// IDs are fetched at once. Skip and limit are processed while setting multiple data.
    #[must_use]
    pub fn skip(mut self, skip: i64) -> Self {
        self.0.insert("skip".to_owned(), Value::from(skip));
        self
    }

    /// Maximum number of records in the populated data. Note: Cannot be directly supported in queries because all
    /// IDs are fetched at once. Skip and limit are processed while setting multiple data.
    #[must_use]
    pub fn limit(mut self, limit: i64) -> Self {
        self.0.insert("limit".to_owned(), Value::from(limit));
        self
    }

    /// Data fetching strategy for virtual fields (isVirtualField: true).
    ///
    /// - `chunk`: Fetches data in chunks from database (default method with chunk size = 1000)
    ///
    /// - `one_by_one`: Fetches nested data individually for each object (use when applying limit & skip with large
    /// datasets)
    #[must_use]
    pub fn fetching_technique(mut self, fetching_technique: impl Into<String>) -> Self {
        self.0.insert("fetchingTechnique".to_owned(), Value::String(fetching_technique.into()));
        self
    }

    /// Configuration options for the fetching technique. Only applicable when field has isVirtualField: true in
    /// schema.
    #[must_use]
    pub fn fetching_technique_settings(mut self, fetching_technique_settings: impl Into<Value>) -> Self {
        self.0.insert("fetchingTechniqueSettings".to_owned(), fetching_technique_settings.into());
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(DeepItem);

/// What `callExternalApi` takes : the request of HTTP to send.
///
/// ```ignore
/// CallExternalApi::new("https://api.example.com/customers/42")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CallExternalApi(Map<String, Value>);

impl CallExternalApi {
    /// Made with what it is about : `url`.
    #[must_use]
    pub fn new(url: impl Into<String>) -> Self {
        Self::default().url(url)
    }

    /// Target API endpoint URL.
    ///
    /// Required.
    #[must_use]
    pub fn url(mut self, url: impl Into<String>) -> Self {
        self.0.insert("url".to_owned(), Value::String(url.into()));
        self
    }

    /// HTTP method for the request.
    ///
    /// Default : 'GET'
    #[must_use]
    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.0.insert("method".to_owned(), Value::String(method.into()));
        self
    }

    /// Request timeout in milliseconds.
    #[must_use]
    pub fn timeout(mut self, timeout: i64) -> Self {
        self.0.insert("timeout".to_owned(), Value::from(timeout));
        self
    }

    /// Request body payload : an object or an array is sent as JSON, a text as it is. `bodyType` sends it as a
    /// form, as a form of several parts with files, as XML or as bytes.
    #[must_use]
    pub fn body(mut self, body: impl Into<Value>) -> Self {
        self.0.insert("body".to_owned(), body.into());
        self
    }

    /// URL query parameters.
    #[must_use]
    pub fn query_params(mut self, query_params: impl Into<Value>) -> Self {
        self.0.insert("queryParams".to_owned(), query_params.into());
        self
    }

    /// HTTP request headers.
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// Unique identifier for this API call (useful for referencing in pre/post processing).
    #[must_use]
    pub fn id(mut self, id: impl Into<String>) -> Self {
        self.0.insert("id".to_owned(), Value::String(id.into()));
        self
    }

    /// Data transformations to apply before making the request.
    #[must_use]
    pub fn pre_process(mut self, pre_process: impl IntoIterator<Item = DataProcess>) -> Self {
        self.0.insert("preProcess".to_owned(), Value::Array(pre_process.into_iter().map(Into::into).collect()));
        self
    }

    /// Data transformations to apply after receiving the response.
    #[must_use]
    pub fn post_process(mut self, post_process: impl IntoIterator<Item = DataProcess>) -> Self {
        self.0.insert("postProcess".to_owned(), Value::Array(post_process.into_iter().map(Into::into).collect()));
        self
    }

    /// Values for the placeholders of the URL : `{ id: 42 }` fills `:id` and `{id}` of
    /// 'https://api.example.com/customers/:id'. Each value is written as a part of a path (`a/b` is `a%2Fb`).
    #[must_use]
    pub fn path_params(mut self, path_params: impl Into<Value>) -> Self {
        self.0.insert("pathParams".to_owned(), path_params.into());
        self
    }

    /// How a list of `queryParams` is written : 'json' is `ids=[1,2]`, 'repeat' is `ids=1&ids=2`, 'brackets' is
    /// `ids[]=1&ids[]=2`, 'comma' is `ids=1,2`.
    ///
    /// Default : 'json'
    #[must_use]
    pub fn query_array_format(mut self, query_array_format: impl Into<String>) -> Self {
        self.0.insert("queryArrayFormat".to_owned(), Value::String(query_array_format.into()));
        self
    }

    /// The form the body is sent in : 'json', 'form' (application/x-www-form-urlencoded), 'multipart'
    /// (multipart/form-data : every key of the body is a field, and `{ file: 'reports/a.pdf' }` a file of the
    /// uploads folder), 'text', 'xml', or 'binary' (bytes, their Base64 text, or `{ file }`). Without it an object
    /// is sent as JSON, or as the form its `content-type` header names, and a text as it is.
    #[must_use]
    pub fn body_type(mut self, body_type: impl Into<String>) -> Self {
        self.0.insert("bodyType".to_owned(), Value::String(body_type.into()));
        self
    }

    /// Who asks : `{ type: 'basic', username, password }`, `{ type: 'bearer', token }`, `{ type: 'apiKey', name,
    /// value, in: 'header' | 'query' }`, or `{ type: 'oauth2', tokenUrl, clientId, clientSecret, scope }`, whose
    /// token is asked for, kept until it ends and renewed when the API refuses it.
    #[must_use]
    pub fn auth(mut self, auth: impl Into<Value>) -> Self {
        self.0.insert("auth".to_owned(), auth.into());
        self
    }

    /// How the body of the answer is given : 'auto' (JSON when it is JSON, else its text, and its bytes when it is
    /// no text), 'json' (anything else is an error), 'text', 'base64' (its bytes as Base64 text) or 'buffer' (its
    /// bytes).
    ///
    /// Default : 'auto'
    #[must_use]
    pub fn response_type(mut self, response_type: impl Into<String>) -> Self {
        self.0.insert("responseType".to_owned(), Value::String(response_type.into()));
        self
    }

    /// Saves the body of the answer as a file of the uploads folder, and answers with `file` : `true` for a place
    /// of its own, the place of the file ('reports/a.pdf'), a folder ('reports/'), or `{ path, fileName }`.
    /// Redirects are followed. An answer whose status is not 200 to 299 is no file : it is given as any other
    /// answer.
    #[must_use]
    pub fn download(mut self, download: impl Into<Value>) -> Self {
        self.0.insert("download".to_owned(), download.into());
        self
    }

    /// Follows the redirects of the answer : `true` for 10 at most, or how many. Another server is not sent the
    /// `authorization` and `cookie` headers.
    ///
    /// Default : false
    #[must_use]
    pub fn follow_redirects(mut self, follow_redirects: impl Into<Value>) -> Self {
        self.0.insert("followRedirects".to_owned(), follow_redirects.into());
        self
    }

    /// Sends the request again when it failed : how many times, or `{ count, delay, factor, maxDelay, statusCodes,
    /// onNetworkError }`. The statuses 408, 429, 500, 502, 503 and 504 are tried again, and a request which got no
    /// answer ; a `Retry-After` header of the answer is waited for.
    #[must_use]
    pub fn retry(mut self, retry: impl Into<Value>) -> Self {
        self.0.insert("retry".to_owned(), retry.into());
        self
    }

    /// Throws when the status of the answer is 400 or above : the error has the status as its `code`, and the
    /// `statusCode`, the `headers` and the `body` of the answer.
    ///
    /// Default : false
    #[must_use]
    pub fn throw_on_error(mut self, throw_on_error: bool) -> Self {
        self.0.insert("throwOnError".to_owned(), Value::from(throw_on_error));
        self
    }

    /// The call may fail : a failure is not thrown, the answer has `ok: false` and the `error`, and the calls after
    /// it run.
    ///
    /// Default : false
    #[must_use]
    pub fn allow_failure(mut self, allow_failure: bool) -> Self {
        self.0.insert("allowFailure".to_owned(), Value::from(allow_failure));
        self
    }

    /// The most bytes of the answer : 64 MB when it is not given, 2 GB for a `download`.
    #[must_use]
    pub fn max_response_size(mut self, max_response_size: i64) -> Self {
        self.0.insert("maxResponseSize".to_owned(), Value::from(max_response_size));
        self
    }

    /// The address has to be on the internet : for one somebody typed (a webhook, a domain). The server looks it up
    /// once and refuses it when it leads to the machine itself, to a private network or to the metadata of a cloud,
    /// and so does each redirect which is followed. The error says no more than that.
    ///
    /// Default : false
    #[must_use]
    pub fn only_public_addresses(mut self, only_public_addresses: bool) -> Self {
        self.0.insert("onlyPublicAddresses".to_owned(), Value::from(only_public_addresses));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(CallExternalApi);

/// A value copied between the calls of `callExternalApi`.
///
/// ```ignore
/// DataProcess::new("saveApi.output.body.id", "setApi.body.customerId")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DataProcess(Map<String, Value>);

impl DataProcess {
    /// Made with what it is about : `from_`, `to`.
    #[must_use]
    pub fn new(from_: impl Into<String>, to: impl Into<String>) -> Self {
        Self::default().from_(from_).to(to)
    }

    /// Source path for data extraction.
    ///
    /// Example : '1.resp.id' - Get 'id' from response of API call with id='1'
    #[must_use]
    pub fn from_(mut self, from_: impl Into<String>) -> Self {
        self.0.insert("from".to_owned(), Value::String(from_.into()));
        self
    }

    /// Destination path for data placement.
    ///
    /// Example : 'body.orderId' - Set 'orderId' in request body
    #[must_use]
    pub fn to(mut self, to: impl Into<String>) -> Self {
        self.0.insert("to".to_owned(), Value::String(to.into()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(DataProcess);

/// What `getToken` takes : who asks for a token.
///
/// ```ignore
/// GetToken::new("api_user", "its_password")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GetToken(Map<String, Value>);

impl GetToken {
    /// Made with what it is about : `u`, `p`.
    #[must_use]
    pub fn new(u: impl Into<String>, p: impl Into<String>) -> Self {
        Self::default().u(u).p(p)
    }

    /// Name of token generator
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.0.insert("name".to_owned(), Value::String(name.into()));
        self
    }

    /// Username.
    #[must_use]
    pub fn u(mut self, u: impl Into<String>) -> Self {
        self.0.insert("u".to_owned(), Value::String(u.into()));
        self
    }

    /// Password.
    #[must_use]
    pub fn p(mut self, p: impl Into<String>) -> Self {
        self.0.insert("p".to_owned(), Value::String(p.into()));
        self
    }

    /// Refresh token for obtaining a new access token without re-authenticating.
    #[must_use]
    pub fn refresh_token(mut self, refresh_token: impl Into<String>) -> Self {
        self.0.insert("refresh_token".to_owned(), Value::String(refresh_token.into()));
        self
    }

    /// Token expiration time in seconds. Used to get only AM user token.
    #[must_use]
    pub fn expires_in_seconds(mut self, expires_in_seconds: i64) -> Self {
        self.0.insert("expiresInSeconds".to_owned(), Value::from(expires_in_seconds));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(GetToken);

/// What `executeQuery` takes : the instance, and the query of its database.
///
/// ```ignore
/// ExecuteQuery::new("mongodb", "SELECT COUNT(*) AS orders FROM inventory.orders")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExecuteQuery(Map<String, Value>);

impl ExecuteQuery {
    /// Made with what it is about : `instance`, `query`.
    #[must_use]
    pub fn new(instance: impl Into<String>, query: impl Into<Value>) -> Self {
        Self::default().instance(instance).query(query)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Required on PostgreSQL and MongoDB.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// You can give SQL query for SQL based databases.
    ///
    /// PostgreSQL = { text: "SELECT * FROM tasks WHERE owner = $1", values: [owner] } keeps the values apart from
    /// the SQL.
    ///
    /// MongoDB = You can give object which will be passed in "command" function. ex:
    /// https://www.mongodb.com/docs/drivers/node/current/usage-examples/command/ Supported commands :
    /// https://www.mongodb.com/docs/v6.0/reference/command/
    ///
    /// Required.
    #[must_use]
    pub fn query(mut self, query: impl Into<Value>) -> Self {
        self.0.insert("query".to_owned(), query.into());
        self
    }

    /// Headers of the call : x-am-response-case, x-am-cache-control...
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(ExecuteQuery);

/// What `getTableMeta` takes : the table whose columns are asked for.
///
/// ```ignore
/// GetTableMeta::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GetTableMeta(Map<String, Value>);

impl GetTableMeta {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(GetTableMeta);

/// What `createIndexes` takes : the indexes to create.
///
/// ```ignore
/// CreateIndexes::default()
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CreateIndexes(Map<String, Value>);

impl CreateIndexes {
    /// The indexes to create.
    ///
    /// Required.
    #[must_use]
    pub fn indexes(mut self, indexes: impl IntoIterator<Item = IndexDefinition>) -> Self {
        self.0.insert("indexes".to_owned(), Value::Array(indexes.into_iter().map(Into::into).collect()));
        self
    }

    /// Default true : an index which exists already (same name, or same fields) is reported as EXISTS, not created
    /// twice.
    #[must_use]
    pub fn if_not_exists(mut self, if_not_exists: bool) -> Self {
        self.0.insert("ifNotExists".to_owned(), Value::from(if_not_exists));
        self
    }

    /// Default true : a failed index does not stop the others, its result says FAILED. False : the first failure
    /// throws.
    #[must_use]
    pub fn continue_on_error(mut self, continue_on_error: bool) -> Self {
        self.0.insert("continueOnError".to_owned(), Value::from(continue_on_error));
        self
    }

    /// Default true : a field the database can not put in a plain index (TEXT, BLOB, JSON...) makes the index
    /// SKIPPED instead of FAILED.
    #[must_use]
    pub fn skip_unindexable(mut self, skip_unindexable: bool) -> Self {
        self.0.insert("skipUnindexable".to_owned(), Value::from(skip_unindexable));
        self
    }

    /// Who asks, for the index log : "MIGRATION_SCRIPT" from a migration script, "SYSTEM_API" when missing.
    #[must_use]
    pub fn source(mut self, source: impl Into<String>) -> Self {
        self.0.insert("source".to_owned(), Value::String(source.into()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(CreateIndexes);

/// An index of `createIndexes`, in the words every database understands.
///
/// ```ignore
/// IndexDefinition::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IndexDefinition(Map<String, Value>);

impl IndexDefinition {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    ///
    /// Required.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection, for those who think in tables.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// Given to the index. When missing a deterministic one is built from the table and the fields.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.0.insert("name".to_owned(), Value::String(name.into()));
        self
    }

    /// The columns of the index, in their order.
    ///
    /// Required.
    #[must_use]
    pub fn fields(mut self, fields: impl IntoIterator<Item = IndexField>) -> Self {
        self.0.insert("fields".to_owned(), Value::Array(fields.into_iter().map(Into::into).collect()));
        self
    }

    /// true : no two rows may hold the same values in the columns of the index.
    #[must_use]
    pub fn unique(mut self, unique: bool) -> Self {
        self.0.insert("unique".to_owned(), Value::from(unique));
        self
    }

    /// The rows the index holds, when it does not hold them all : columns with the values they have, joined by and.
    /// "One open operation per environment" is a unique index on the environment with { state: 'OPEN' }. Compared
    /// with $eq, $ne, $gt, $gte, $lt, $lte, $in and $exists ; null is a column without a value. MongoDB and
    /// PostgreSQL keep it for every index, MySQL and MariaDB for a unique one.
    #[must_use]
    pub fn where_(mut self, where_: impl Into<Value>) -> Self {
        self.0.insert("where".to_owned(), where_.into());
        self
    }

    /// Kind of index of the database : MySQL and MariaDB FULLTEXT or SPATIAL, PostgreSQL btree, hash, gist, gin,
    /// spgist or brin. A plain index when missing.
    #[must_use]
    pub fn type_(mut self, type_: impl Into<String>) -> Self {
        self.0.insert("type".to_owned(), Value::String(type_.into()));
        self
    }

    /// MySQL and MariaDB only : BTREE or HASH.
    #[must_use]
    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.0.insert("method".to_owned(), Value::String(method.into()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(IndexDefinition);

/// A column of an index of `createIndexes`.
///
/// ```ignore
/// IndexField::new("email")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IndexField(Map<String, Value>);

impl IndexField {
    /// Made with what it is about : `name`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self::default().name(name)
    }

    /// Column of a table, or field of a collection ("address.city" reaches into a document on MongoDB).
    ///
    /// Required.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.0.insert("name".to_owned(), Value::String(name.into()));
        self
    }

    /// ASC (when missing) or DESC ; HASHED and TEXT on MongoDB only.
    #[must_use]
    pub fn order(mut self, order: impl Into<String>) -> Self {
        self.0.insert("order".to_owned(), Value::String(order.into()));
        self
    }

    /// PostgreSQL only : NULLS FIRST instead of NULLS LAST.
    #[must_use]
    pub fn nulls_first(mut self, nulls_first: bool) -> Self {
        self.0.insert("nullsFirst".to_owned(), Value::from(nulls_first));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(IndexField);

/// What `dropIndexes` takes : the table, and the names of its indexes to drop.
///
/// ```ignore
/// DropIndexes::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DropIndexes(Map<String, Value>);

impl DropIndexes {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    ///
    /// Required.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// Names of the indexes to drop.
    ///
    /// Required.
    #[must_use]
    pub fn indexes(mut self, indexes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.0.insert("indexes".to_owned(), Value::Array(indexes.into_iter().map(|one| Value::String(one.into())).collect()));
        self
    }

    /// Default true : a missing index is reported as NOT_FOUND.
    #[must_use]
    pub fn if_exists(mut self, if_exists: bool) -> Self {
        self.0.insert("ifExists".to_owned(), Value::from(if_exists));
        self
    }

    /// Default true.
    #[must_use]
    pub fn continue_on_error(mut self, continue_on_error: bool) -> Self {
        self.0.insert("continueOnError".to_owned(), Value::from(continue_on_error));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(DropIndexes);

/// What `getIndexes` takes : the table whose indexes are asked for.
///
/// ```ignore
/// GetIndexes::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GetIndexes(Map<String, Value>);

impl GetIndexes {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    ///
    /// Required.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(GetIndexes);

/// What `applyRecordedChanges` takes : the changes the panel recorded into the migration script.
///
/// ```ignore
/// ApplyRecordedChanges::default()
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ApplyRecordedChanges(Map<String, Value>);

impl ApplyRecordedChanges {
    /// The CHANGES list of the script, in order.
    ///
    /// Required.
    #[must_use]
    pub fn changes(mut self, changes: impl IntoIterator<Item = impl Into<Value>>) -> Self {
        self.0.insert("changes".to_owned(), Value::Array(changes.into_iter().map(Into::into).collect()));
        self
    }

    /// True : nothing runs, each change says whether it would (PENDING).
    #[must_use]
    pub fn dry_run(mut self, dry_run: bool) -> Self {
        self.0.insert("dryRun".to_owned(), Value::from(dry_run));
        self
    }

    /// The name of the script, kept in the log of this server.
    #[must_use]
    pub fn script(mut self, script: impl Into<String>) -> Self {
        self.0.insert("script".to_owned(), Value::String(script.into()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(ApplyRecordedChanges);

/// What `getLock` takes : the name of the lock, and how it is taken.
///
/// ```ignore
/// GetLock::new("…")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GetLock(Map<String, Value>);

impl GetLock {
    /// Made with what it is about : `name`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self::default().name(name)
    }

    /// The name of the lock : any text of up to 256 characters, of your account only. Runs which ask for the same
    /// name share the lock, on every server.
    ///
    /// Required.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.0.insert("name".to_owned(), Value::String(name.into()));
        self
    }

    /// The lock frees itself this many seconds after it was taken (or kept longer), even when the code which holds
    /// it never releases it : a crash, a timeout, a server which went away. 60 by default ; fractions allowed, up
    /// to 30 days.
    #[must_use]
    pub fn ttl_seconds(mut self, ttl_seconds: f64) -> Self {
        self.0.insert("ttlSeconds".to_owned(), Value::from(ttl_seconds));
        self
    }

    /// How long to wait for the lock while others hold it, in seconds : 0 (the default) answers at once. A waiting
    /// call gets the lock as soon as it is released.
    #[must_use]
    pub fn wait_seconds(mut self, wait_seconds: f64) -> Self {
        self.0.insert("waitSeconds".to_owned(), Value::from(wait_seconds));
        self
    }

    /// How many times to ask for the lock at most. Without waitSeconds : 1 by default ; with it, as many as the
    /// wait leaves room for.
    #[must_use]
    pub fn tries(mut self, tries: i64) -> Self {
        self.0.insert("tries".to_owned(), Value::from(tries));
        self
    }

    /// The pause between two tries, in milliseconds : 100 by default. A release wakes a waiting call at once,
    /// whatever the pause.
    #[must_use]
    pub fn retry_delay_ms(mut self, retry_delay_ms: i64) -> Self {
        self.0.insert("retryDelayMs".to_owned(), Value::from(retry_delay_ms));
        self
    }

    /// How many runs may hold the lock at once : 1 by default (one at a time). With 3, three runs work at once and
    /// the fourth waits : a limit of how many call a service together.
    #[must_use]
    pub fn max_holders(mut self, max_holders: i64) -> Self {
        self.0.insert("maxHolders".to_owned(), Value::from(max_holders));
        self
    }

    /// The token of a lock you hold : getLock keeps that hold for ttlSeconds more, with the same token, and takes
    /// nothing else. A hold which ended is taken again when the lock is free.
    #[must_use]
    pub fn token(mut self, token: impl Into<String>) -> Self {
        self.0.insert("token".to_owned(), Value::String(token.into()));
        self
    }

    /// Throw an error when the lock was not taken, instead of answering acquired false.
    #[must_use]
    pub fn throw_if_not_acquired(mut self, throw_if_not_acquired: bool) -> Self {
        self.0.insert("throwIfNotAcquired".to_owned(), Value::from(throw_if_not_acquired));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(GetLock);

/// What `verifySignature` takes : the secret, what the caller signed, and the signature it sent.
///
/// ```ignore
/// VerifySignature::new("…", "…")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VerifySignature(Map<String, Value>);

impl VerifySignature {
    /// Made with what it is about : `secret`, `signature`.
    #[must_use]
    pub fn new(secret: impl Into<String>, signature: impl Into<String>) -> Self {
        Self::default().secret(secret).signature(signature)
    }

    /// The secret you share with the caller. An empty one is an error : it would let everybody in.
    ///
    /// Required.
    #[must_use]
    pub fn secret(mut self, secret: impl Into<String>) -> Self {
        self.0.insert("secret".to_owned(), Value::String(secret.into()));
        self
    }

    /// What the caller signed : the body as it came, often with a time before it. Without it, `signature` is a
    /// shared key : compared with the secret itself.
    #[must_use]
    pub fn payload(mut self, payload: impl Into<String>) -> Self {
        self.0.insert("payload".to_owned(), Value::String(payload.into()));
        self
    }

    /// 'utf8' (the default), or 'base64' for a payload like `g.req.rawBody`.
    #[must_use]
    pub fn payload_encoding(mut self, payload_encoding: impl Into<String>) -> Self {
        self.0.insert("payloadEncoding".to_owned(), Value::String(payload_encoding.into()));
        self
    }

    /// The signature as the caller sent it, in hex or in Base64. What stands before it (`sha256=`) is left out.
    ///
    /// Required.
    #[must_use]
    pub fn signature(mut self, signature: impl Into<String>) -> Self {
        self.0.insert("signature".to_owned(), Value::String(signature.into()));
        self
    }

    /// The hash of the HMAC : 'sha256' by default.
    #[must_use]
    pub fn algorithm(mut self, algorithm: impl Into<String>) -> Self {
        self.0.insert("algorithm".to_owned(), Value::String(algorithm.into()));
        self
    }

    /// When the caller signed it (seconds or milliseconds since 1970, or a date), for a signature which counts for
    /// a while only. Sign it with the payload, else anybody can change it.
    #[must_use]
    pub fn timestamp(mut self, timestamp: impl Into<Value>) -> Self {
        self.0.insert("timestamp".to_owned(), timestamp.into());
        self
    }

    /// With `timestamp` : how old a signature may be. 300 by default.
    #[must_use]
    pub fn tolerance_seconds(mut self, tolerance_seconds: i64) -> Self {
        self.0.insert("toleranceSeconds".to_owned(), Value::from(tolerance_seconds));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(VerifySignature);

/// What `isValidDataForTable` takes : the table, and the data its schema checks.
///
/// ```ignore
/// IsValidDataForTable::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IsValidDataForTable(Map<String, Value>);

impl IsValidDataForTable {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// One object, or an array of objects : then one error list per object.
    ///
    /// Required.
    #[must_use]
    pub fn data(mut self, data: impl Into<Value>) -> Self {
        self.0.insert("data".to_owned(), data.into());
        self
    }

    /// 'SAVE' (default) : the required fields must be there. 'UPDATE' : only the fields present are checked.
    #[must_use]
    pub fn sending_to(mut self, sending_to: impl Into<String>) -> Self {
        self.0.insert("sendingTo".to_owned(), Value::String(sending_to.into()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(IsValidDataForTable);

/// What `isValidDataForCustomAPI` takes : the custom API, and the data its schema checks.
///
/// ```ignore
/// IsValidDataForCustomAPI::new("orders")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IsValidDataForCustomAPI(Map<String, Value>);

impl IsValidDataForCustomAPI {
    /// Made with what it is about : `name`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self::default().name(name)
    }

    /// Name of the custom API.
    ///
    /// Required.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.0.insert("name".to_owned(), Value::String(name.into()));
        self
    }

    /// The data to check.
    ///
    /// Required.
    #[must_use]
    pub fn data(mut self, data: impl Into<Value>) -> Self {
        self.0.insert("data".to_owned(), data.into());
        self
    }

    /// 'BODY' : against the schema of the body of the API. 'QUERY_PARAMS' : against the schema of its query params.
    ///
    /// Required.
    #[must_use]
    pub fn type_(mut self, type_: impl Into<String>) -> Self {
        self.0.insert("type".to_owned(), Value::String(type_.into()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(IsValidDataForCustomAPI);

/// What `isValidConnectionString` takes : the connection string to try, and the kind of its database.
///
/// ```ignore
/// IsValidConnectionString::new("mongodb://localhost:27017", "MONGO_DB")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IsValidConnectionString(Map<String, Value>);

impl IsValidConnectionString {
    /// Made with what it is about : `connection_string`, `instance_type`.
    #[must_use]
    pub fn new(connection_string: impl Into<String>, instance_type: impl Into<String>) -> Self {
        Self::default().connection_string(connection_string).instance_type(instance_type)
    }

    /// The connection string to try.
    ///
    /// Required.
    #[must_use]
    pub fn connection_string(mut self, connection_string: impl Into<String>) -> Self {
        self.0.insert("connectionString".to_owned(), Value::String(connection_string.into()));
        self
    }

    /// The kind of its database : 'MONGO_DB', 'MYSQL_DB', 'MARIA_DB' or 'POSTGRE_SQL_DB'.
    ///
    /// Required.
    #[must_use]
    pub fn instance_type(mut self, instance_type: impl Into<String>) -> Self {
        self.0.insert("instanceType".to_owned(), Value::String(instance_type.into()));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(IsValidConnectionString);

/// One key `setKeys` writes.
///
/// ```ignore
/// SetKey::new("captcha:42", "4821")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SetKey(Map<String, Value>);

impl SetKey {
    /// Made with what it is about : `key`, `value`.
    #[must_use]
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self::default().key(key).value(value)
    }

    /// The key.
    ///
    /// Required.
    #[must_use]
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.0.insert("key".to_owned(), Value::String(key.into()));
        self
    }

    /// Its value, a text.
    #[must_use]
    pub fn value(mut self, value: impl Into<String>) -> Self {
        self.0.insert("value".to_owned(), Value::String(value.into()));
        self
    }

    /// The seconds before the key expires.
    #[must_use]
    pub fn ttl(mut self, ttl: i64) -> Self {
        self.0.insert("ttl".to_owned(), Value::from(ttl));
        self
    }

    /// true : the key is written only when it does not exist yet. Together with a ttl.
    #[must_use]
    pub fn nx(mut self, nx: bool) -> Self {
        self.0.insert("NX".to_owned(), Value::from(nx));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(SetKey);

/// What `resetCacheDB` takes : the table, the database or the instance whose cached answers are removed.
///
/// ```ignore
/// ResetCacheDB::new("mongodb", "shop", "products")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResetCacheDB(Map<String, Value>);

impl ResetCacheDB {
    /// Made with what it is about : `instance`, `database`, `collection`.
    #[must_use]
    pub fn new(instance: impl Into<String>, database: impl Into<String>, collection: impl Into<String>) -> Self {
        Self::default().instance(instance).database(database).collection(collection)
    }

    /// Instance name.
    ///
    /// Required.
    #[must_use]
    pub fn instance(mut self, instance: impl Into<String>) -> Self {
        self.0.insert("instance".to_owned(), Value::String(instance.into()));
        self
    }

    /// Database name.
    #[must_use]
    pub fn database(mut self, database: impl Into<String>) -> Self {
        self.0.insert("database".to_owned(), Value::String(database.into()));
        self
    }

    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    #[must_use]
    pub fn collection(mut self, collection: impl Into<String>) -> Self {
        self.0.insert("collection".to_owned(), Value::String(collection.into()));
        self
    }

    /// Same as collection.
    #[must_use]
    pub fn table(mut self, table: impl Into<String>) -> Self {
        self.0.insert("table".to_owned(), Value::String(table.into()));
        self
    }

    /// If true, it will not throw cycle error.
    ///
    /// true = Default in custom APIs, schedulers, migration scripts, test cases, because they can not call
    /// themselves.
    ///
    /// false = Default in Events & pre hooks & post hooks.
    ///
    /// If utility class is called from default true category like custom API, it is true, otherwise false.
    #[must_use]
    pub fn no_cycle(mut self, no_cycle: bool) -> Self {
        self.0.insert("noCycle".to_owned(), Value::from(no_cycle));
        self
    }

    /// Default: true, If true, it will skip pre hook & post hook running.
    #[must_use]
    pub fn skip_hook_running(mut self, skip_hook_running: bool) -> Self {
        self.0.insert("skipHookRunning".to_owned(), Value::from(skip_hook_running));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(ResetCacheDB);

/// What `runCustomApi` takes : the custom API, and the request it is run with.
///
/// ```ignore
/// RunCustomApi::new("orders")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RunCustomApi(Map<String, Value>);

impl RunCustomApi {
    /// Made with what it is about : `name`.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self::default().name(name)
    }

    /// Name of the custom API.
    ///
    /// Required.
    #[must_use]
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.0.insert("name".to_owned(), Value::String(name.into()));
        self
    }

    /// Version of the API to run (`version` or `name` of the version). Default : the code the API serves now.
    #[must_use]
    pub fn version(mut self, version: impl Into<String>) -> Self {
        self.0.insert("version".to_owned(), Value::String(version.into()));
        self
    }

    /// The body of the request the API is run with.
    #[must_use]
    pub fn body(mut self, body: impl Into<Value>) -> Self {
        self.0.insert("body".to_owned(), body.into());
        self
    }

    /// Its query parameters.
    #[must_use]
    pub fn query(mut self, query: impl Into<Value>) -> Self {
        self.0.insert("query".to_owned(), query.into());
        self
    }

    /// Path parameters of the API.
    #[must_use]
    pub fn params(mut self, params: impl Into<Value>) -> Self {
        self.0.insert("params".to_owned(), params.into());
        self
    }

    /// Its headers.
    #[must_use]
    pub fn headers(mut self, headers: impl Into<Value>) -> Self {
        self.0.insert("headers".to_owned(), headers.into());
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(RunCustomApi);

/// A mock written in the code of a test case, next to the small test (`mocks: [...]`) or added while it runs
/// (`g.sys.test.mock(...)`). It answers a `g.sys` call instead of the real API.
///
/// ```ignore
/// Mock::new("db.getAll")
/// ```
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mock(Map<String, Value>);

impl Mock {
    /// Made with what it is about : `method`.
    #[must_use]
    pub fn new(method: impl Into<String>) -> Self {
        Self::default().method(method)
    }

    /// The mocked call : the id of the API (`SCHEMA_GET_ALL`) or its name in code (`g.sys.db.getAll`, `db.getAll`).
    ///
    /// Required.
    #[must_use]
    pub fn method(mut self, method: impl Into<String>) -> Self {
        self.0.insert("method".to_owned(), Value::String(method.into()));
        self
    }

    /// When the mock applies : one entry per argument of the call, in order. An object matches an argument which
    /// has (at least) the same keys with the same values, at any depth, a string, a number or a boolean must be
    /// equal, a function is called with the argument and must return true. No `when` : the mock answers every call
    /// of the method.
    #[must_use]
    pub fn when(mut self, when: impl Into<Value>) -> Self {
        self.0.insert("when".to_owned(), when.into());
        self
    }

    /// The answer : a value, or a function called with the arguments of the call : what it returns is the answer,
    /// what it throws the failure of the call.
    #[must_use]
    pub fn returns(mut self, returns: impl Into<Value>) -> Self {
        self.0.insert("return".to_owned(), returns.into());
        self
    }

    /// The call fails with these errors instead, as the API would fail : a text (the message), an error `{ message,
    /// code }`, a list of errors, or `true`. An error without a `code` has 500.
    #[must_use]
    pub fn error(mut self, error: impl Into<Value>) -> Self {
        self.0.insert("error".to_owned(), error.into());
        self
    }

    /// The mock answers this many calls, then the next mock (or the real API) answers. No `times` : every call.
    #[must_use]
    pub fn times(mut self, times: i64) -> Self {
        self.0.insert("times".to_owned(), Value::from(times));
        self
    }

    /// Sets any key, as it is : a key the API takes and this type has no method for.
    #[must_use]
    pub fn with(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.0.insert(key.to_owned(), value.into());
        self
    }
}

taken!(Mock);

// ───────────────────────────────────────── what the calls answer ─────────────────────────────────────────

/// The whole answer of a call : whether it succeeded, its data or its errors, its status code.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiResponse<T> {
    /// What the API answers.
    pub data: T,
    /// With getTotalCount : the rows the filter matches, before skip and limit.
    pub total_count: Option<i64>,
    /// The answer encrypted, when the request asks for it (`x-am-get-encrypted-data`).
    pub encrypted_data: Option<String>,
    /// The errors of the call : it failed.
    pub errors: Vec<ResponseError>,
    /// The lines the code of the API logged.
    pub logs: Vec<Value>,
    /// How the call ran : the time it took, who ran its code.
    pub meta: Value,
    /// The stack traces of the errors, where the API gives them.
    pub stack_trace_errors: Vec<Value>,
    /// The HTTP status code of the answer.
    pub status_code: i64,
    /// Whether the call succeeded.
    pub success: bool,
    /// The warnings of the call : it succeeded, and has something to say.
    pub warnings: Vec<ResponseError>,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl<T> ApiResponse<T> {
    /// What the backend answered, as the whole answer of a call : `data` reads its data.
    pub fn of(raw: Value, data: impl FnOnce(Value) -> T) -> Self {
        Self {
            data: data(raw["data"].clone()),
            total_count: read::whole_or_none(&raw["totalCount"]),
            encrypted_data: read::text_or_none(&raw["encryptedData"]),
            errors: read::list(&raw["errors"], ResponseError::of),
            logs: read::values(&raw["logs"]),
            meta: raw["meta"].clone(),
            stack_trace_errors: read::values(&raw["stackTraceErrors"]),
            status_code: read::whole(&raw["statusCode"]),
            success: read::flag(&raw["success"]),
            warnings: read::list(&raw["warnings"], ResponseError::of),
            raw,
        }
    }
}

impl<T> From<ApiResponse<T>> for Value {
    fn from(given: ApiResponse<T>) -> Self {
        given.raw
    }
}

impl<T> serde::Serialize for ApiResponse<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.raw.serialize(serializer)
    }
}

/// Error or warning details returned in API responses.
#[derive(Debug, Clone, PartialEq)]
pub struct ResponseError {
    /// Error type classification.
    pub type_: Option<String>,
    /// Field name where the error occurred.
    pub field: Option<String>,
    /// Human-readable error message.
    pub message: Option<String>,
    /// Suggested action to resolve the error or issue.
    pub action: Option<String>,
    /// The actual value that caused the error.
    pub value: Value,
    /// HTTP status code associated with this error.
    pub code: Option<i64>,
    /// System-generated technical error message.
    pub system_message: Option<String>,
    /// Array index where error occurred (for batch operations).
    pub data_index: Option<i64>,
    /// Stack trace information (may be present for debugging).
    pub stack: Value,
    /// Sequence of API calls leading to this error.
    pub api_call_sequence: Vec<String>,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl ResponseError {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            type_: read::text_or_none(&raw["type"]),
            field: read::text_or_none(&raw["field"]),
            message: read::text_or_none(&raw["message"]),
            action: read::text_or_none(&raw["action"]),
            value: raw["value"].clone(),
            code: read::whole_or_none(&raw["code"]),
            system_message: read::text_or_none(&raw["systemMessage"]),
            data_index: read::whole_or_none(&raw["dataIndex"]),
            stack: raw["stack"].clone(),
            api_call_sequence: read::texts(&raw["apiCallSequence"]),
            raw,
        }
    }
}

given!(ResponseError);

/// What `updateMany` answers.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateManyResult {
    /// When actual update operation happens, it has value greater than 0
    pub updated_rows_count: i64,
    /// With `returnData: true` : the rows `find` matched, as they are after the update.
    pub updated_rows: Vec<Value>,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl UpdateManyResult {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            updated_rows_count: read::whole(&raw["updatedRowsCount"]),
            updated_rows: read::values(&raw["updatedRows"]),
            raw,
        }
    }
}

given!(UpdateManyResult);

/// What `removeByQuery` answers : how many rows were removed, and with `returnData` the rows themselves.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoveByQueryResult {
    /// With `returnData: true` : the removed rows, as they were.
    pub deleted_rows: Vec<Value>,
    /// How many rows were removed.
    pub deleted_rows_count: i64,
    /// With `returnData: true` : their primary keys.
    pub ids: Vec<Value>,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl RemoveByQueryResult {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            deleted_rows: read::values(&raw["deletedRows"]),
            deleted_rows_count: read::whole(&raw["deletedRowsCount"]),
            ids: read::values(&raw["ids"]),
            raw,
        }
    }
}

given!(RemoveByQueryResult);

/// What `callExternalApi` answers : the answer of the API it called.
#[derive(Debug, Clone, PartialEq)]
pub struct ExternalApiResponse {
    /// The HTTP status code the API answered with.
    pub status_code: i64,
    /// The headers of its answer.
    pub headers: Value,
    /// The body of its answer, parsed when it is JSON. With `responseType` : its text, its Base64, or its bytes.
    /// `null` for a `download` which was saved.
    pub body: Value,
    /// Whether the status says that the request went well : 200 to 299.
    pub ok: Option<bool>,
    /// The URL the answer came from, when redirects are followed (`followRedirects`, `download`).
    pub url: Option<String>,
    /// Whether a redirect was followed on the way to the answer, when redirects are followed.
    pub redirected: Option<bool>,
    /// How many times the request was sent, when `retry` is asked for.
    pub attempts: Option<i64>,
    /// The file the body of the answer was saved as (`download`).
    pub file: Value,
    /// Why the call failed, for a call which may fail (`allowFailure`) : its `message`, and its `code` when it has
    /// one.
    pub error: ResponseError,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl ExternalApiResponse {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            status_code: read::whole(&raw["statusCode"]),
            headers: raw["headers"].clone(),
            body: raw["body"].clone(),
            ok: read::flag_or_none(&raw["ok"]),
            url: read::text_or_none(&raw["url"]),
            redirected: read::flag_or_none(&raw["redirected"]),
            attempts: read::whole_or_none(&raw["attempts"]),
            file: raw["file"].clone(),
            error: ResponseError::of(raw["error"].clone()),
            raw,
        }
    }
}

given!(ExternalApiResponse);

/// Response structure for token generation API calls.
#[derive(Debug, Clone, PartialEq)]
pub struct TokenResponse {
    /// JWT authentication token.
    pub token: String,
    /// Refresh token for obtaining new access tokens.
    pub refresh_token: String,
    /// Token expiration time.
    pub expires_in: i64,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl TokenResponse {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            token: read::text(&raw["token"]),
            refresh_token: read::text(&raw["refresh_token"]),
            expires_in: read::whole(&raw["expires_in"]),
            raw,
        }
    }
}

given!(TokenResponse);

/// A column of getTableMeta.
#[derive(Debug, Clone, PartialEq)]
pub struct TableMetaField {
    /// The column.
    pub name: String,
    /// Its path : 'address.city' for a nested MongoDB field.
    pub path: Option<String>,
    /// Its type ('Number', 'String'...), or the types seen in the sample on MongoDB.
    pub type_: Value,
    /// MongoDB : in how many of the sampled documents the field is.
    pub count: Option<i64>,
    /// Whether a value appears twice in the sample.
    pub has_duplicates: Option<bool>,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl TableMetaField {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            name: read::text(&raw["name"]),
            path: read::text_or_none(&raw["path"]),
            type_: raw["type"].clone(),
            count: read::whole_or_none(&raw["count"]),
            has_duplicates: read::flag_or_none(&raw["has_duplicates"]),
            raw,
        }
    }
}

given!(TableMetaField);

/// What happened to one index of a createIndexes or dropIndexes call.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexOperationResult {
    /// Instance name.
    pub instance: String,
    /// Database name.
    pub database: String,
    /// Table or collection name. On PostgreSQL with its schema : "public.orders".
    pub collection: String,
    /// Name of the index.
    pub name: String,
    /// The columns of the index.
    pub fields: Vec<String>,
    /// CREATED, EXISTS, DROPPED, NOT_FOUND, SKIPPED or FAILED.
    pub status: String,
    /// The reason of a SKIPPED, the error of a FAILED, the name of the existing index of an EXISTS.
    pub message: Option<String>,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl IndexOperationResult {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            instance: read::text(&raw["instance"]),
            database: read::text(&raw["database"]),
            collection: read::text(&raw["collection"]),
            name: read::text(&raw["name"]),
            fields: read::texts(&raw["fields"]),
            status: read::text(&raw["status"]),
            message: read::text_or_none(&raw["message"]),
            raw,
        }
    }
}

given!(IndexOperationResult);

/// An index of a table or collection, the same shape on every database.
#[derive(Debug, Clone, PartialEq)]
pub struct IndexInfo {
    /// Name of the index.
    pub name: String,
    /// field -> 1 (ascending), -1 (descending), or the kind of key on MongoDB ("hashed", "text").
    pub key: Value,
    /// Whether no two rows may hold the same values in its columns.
    pub unique: bool,
    /// PostgreSQL : btree, hash, gin...
    pub method: Option<String>,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl IndexInfo {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            name: read::text(&raw["name"]),
            key: raw["key"].clone(),
            unique: read::flag(&raw["unique"]),
            method: read::text_or_none(&raw["method"]),
            raw,
        }
    }
}

given!(IndexInfo);

/// What became of a recorded change on this server.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedChangeResult {
    /// The id of the change.
    pub id: String,
    /// CREATE_TABLE, ALTER_TABLE...
    pub operation: String,
    /// What it does, in words.
    pub summary: String,
    /// Instance name.
    pub instance: String,
    /// Database name.
    pub database: String,
    /// Same as collection.
    pub table: String,
    /// APPLIED (made by this run : new here, or made again because what it made was not there), ALREADY_APPLIED
    /// (nothing to do : there already), FAILED (see `message`), NOT_RUN (one before it failed) or PENDING (a dry
    /// run).
    pub status: String,
    /// How many of its statements ran.
    pub statements: i64,
    /// How long it took.
    pub execution_time_ms: f64,
    /// What failed ; what was made again, or found there already.
    pub message: Option<String>,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl RecordedChangeResult {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            id: read::text(&raw["id"]),
            operation: read::text(&raw["operation"]),
            summary: read::text(&raw["summary"]),
            instance: read::text(&raw["instance"]),
            database: read::text(&raw["database"]),
            table: read::text(&raw["table"]),
            status: read::text(&raw["status"]),
            statements: read::whole(&raw["statements"]),
            execution_time_ms: read::number(&raw["executionTimeMS"]),
            message: read::text_or_none(&raw["message"]),
            raw,
        }
    }
}

given!(RecordedChangeResult);

/// What `getLock` answers : whether the code holds the lock, and the token which says so.
#[derive(Debug, Clone, PartialEq)]
pub struct Lock {
    /// Whether your code holds the lock now.
    pub acquired: bool,
    /// The name of the lock.
    pub name: String,
    /// What says that your code holds the lock : give it to releaseLock, or to getLock to keep the lock longer.
    /// Empty when the lock was not taken.
    pub token: String,
    /// When the hold ends, in milliseconds since 1970. When the lock was not taken : when the first hold of the
    /// others ends.
    pub expires_at: i64,
    /// How long the lock is held, in seconds.
    pub ttl_seconds: f64,
    /// How many hold the lock now, your code among them when it took it.
    pub holders: i64,
    /// How many may hold it at once.
    pub max_holders: i64,
    /// How many times it was asked for.
    pub tries: i64,
    /// How long the call waited for it, in milliseconds.
    pub waited_ms: i64,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl Lock {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            acquired: read::flag(&raw["acquired"]),
            name: read::text(&raw["name"]),
            token: read::text(&raw["token"]),
            expires_at: read::whole(&raw["expiresAt"]),
            ttl_seconds: read::number(&raw["ttlSeconds"]),
            holders: read::whole(&raw["holders"]),
            max_holders: read::whole(&raw["maxHolders"]),
            tries: read::whole(&raw["tries"]),
            waited_ms: read::whole(&raw["waitedMs"]),
            raw,
        }
    }
}

given!(Lock);

/// What `emitEvent` answers : the event, with what each of its listeners returned.
#[derive(Debug, Clone, PartialEq)]
pub struct EmittedEvent {
    /// Name of the event.
    pub name: String,
    /// What the event carries : the `g.req.eventData` of its listeners.
    pub event_data: Value,
    /// The listeners which were asked for. Every listener of the event ran when it is missing.
    pub execute_listeners: Vec<String>,
    /// What each listener returned.
    pub output_arr: Vec<Value>,
    /// The events this one was emitted from : an event does not start itself again.
    pub executed_events: Value,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl EmittedEvent {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            name: read::text(&raw["name"]),
            event_data: raw["eventData"].clone(),
            execute_listeners: read::texts(&raw["executeListeners"]),
            output_arr: read::values(&raw["outputArr"]),
            executed_events: raw["executedEvents"].clone(),
            raw,
        }
    }
}

given!(EmittedEvent);

/// What a check answers : whether it passed, and why it did not.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// Whether the check passed.
    pub success: bool,
    /// The same, as the data of the answer.
    pub data: bool,
    /// Why it did not pass.
    pub error: Value,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl Checked {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            success: read::flag(&raw["success"]),
            data: read::flag(&raw["data"]),
            error: raw["error"].clone(),
            raw,
        }
    }
}

given!(Checked);

/// The whole answer of a custom API a test runs.
#[derive(Debug, Clone, PartialEq)]
pub struct RunCustomApiResponse {
    /// What the API returned.
    pub data: Value,
    /// The status code its code set.
    pub status_code: Option<i64>,
    /// The headers its code set.
    pub headers: Value,
    /// The lines its code logged.
    pub logs: Vec<String>,
    /// The warnings its code added.
    pub warnings: Vec<Value>,
    /// What its code left in `g.res.shared`.
    pub shared: Value,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl RunCustomApiResponse {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            data: raw["data"].clone(),
            status_code: read::whole_or_none(&raw["statusCode"]),
            headers: raw["headers"].clone(),
            logs: read::texts(&raw["logs"]),
            warnings: read::values(&raw["warnings"]),
            shared: raw["shared"].clone(),
            raw,
        }
    }
}

given!(RunCustomApiResponse);

/// One call a mock answered, see `g.sys.test.calls()`.
#[derive(Debug, Clone, PartialEq)]
pub struct MockCall {
    /// Id of the API, e.g. `SCHEMA_GET_ALL`.
    pub method: String,
    /// Its name in code, e.g. `g.sys.db.getAll`.
    pub name: String,
    /// The arguments of the call.
    pub args: Vec<Value>,
    /// The object of JSON as it was answered : a key the struct has no field for is read there.
    pub raw: Value,
}

impl MockCall {
    /// What the backend answered, as this.
    #[must_use]
    pub fn of(raw: Value) -> Self {
        Self {
            method: read::text(&raw["method"]),
            name: read::text(&raw["name"]),
            args: read::values(&raw["args"]),
            raw,
        }
    }
}

given!(MockCall);

// ───────────────────────────────────────── the request and the answer ─────────────────────────────────────────

impl crate::am::Request {
    /// The request headers, names in lower case. A pre hook can change them for the rest of the call.
    #[must_use]
    pub fn headers(&self) -> &Value {
        &self.0["headers"]
    }

    /// `headers`, to change it where it is : it is made when it is not there.
    pub fn headers_mut(&mut self) -> &mut Value {
        &mut self.0["headers"]
    }

    /// Sets `headers`.
    pub fn set_headers(&mut self, headers: impl Into<Value>) {
        self.0.set("headers", headers.into());
    }

    /// The path parameters : instanceName, database, collection, id, primaryKey...
    #[must_use]
    pub fn params(&self) -> &Value {
        &self.0["params"]
    }

    /// `params`, to change it where it is : it is made when it is not there.
    pub fn params_mut(&mut self) -> &mut Value {
        &mut self.0["params"]
    }

    /// Sets `params`.
    pub fn set_params(&mut self, params: impl Into<Value>) {
        self.0.set("params", params.into());
    }

    /// The query parameters as an object. For the APIs of a table they are parsed already (find, select, sort,
    /// skip, limit, deep...), and a pre hook can change them : that is how row level security is done.
    #[must_use]
    pub fn query(&self) -> &Value {
        &self.0["query"]
    }

    /// `query`, to change it where it is : it is made when it is not there.
    pub fn query_mut(&mut self) -> &mut Value {
        &mut self.0["query"]
    }

    /// Sets `query`.
    pub fn set_query(&mut self, query: impl Into<Value>) {
        self.0.set("query", query.into());
    }

    /// The request body. A pre hook can change it.
    #[must_use]
    pub fn body(&self) -> &Value {
        &self.0["body"]
    }

    /// `body`, to change it where it is : it is made when it is not there.
    pub fn body_mut(&mut self) -> &mut Value {
        &mut self.0["body"]
    }

    /// Sets `body`.
    pub fn set_body(&mut self, body: impl Into<Value>) {
        self.0.set("body", body.into());
    }

    /// The data of the event, in an event listener.
    #[must_use]
    pub fn event_data(&self) -> &Value {
        &self.0["eventData"]
    }

    /// `eventData`, to change it where it is : it is made when it is not there.
    pub fn event_data_mut(&mut self) -> &mut Value {
        &mut self.0["eventData"]
    }

    /// Sets `eventData`.
    pub fn set_event_data(&mut self, event_data: impl Into<Value>) {
        self.0.set("eventData", event_data.into());
    }

    /// The opened tokens of the call : the API user, the person of a DB token generator, Google, AWS, Azure...
    #[must_use]
    pub fn auth(&self) -> &Value {
        &self.0["auth"]
    }

    /// `auth`, to change it where it is : it is made when it is not there.
    pub fn auth_mut(&mut self) -> &mut Value {
        &mut self.0["auth"]
    }

    /// Sets `auth`.
    pub fn set_auth(&mut self, auth: impl Into<Value>) {
        self.0.set("auth", auth.into());
    }

    /// Which API runs : its url, category, method, id and name.
    #[must_use]
    pub fn req_info(&self) -> &Value {
        &self.0["reqInfo"]
    }

    /// `reqInfo`, to change it where it is : it is made when it is not there.
    pub fn req_info_mut(&mut self) -> &mut Value {
        &mut self.0["reqInfo"]
    }

    /// Sets `reqInfo`.
    pub fn set_req_info(&mut self, req_info: impl Into<Value>) {
        self.0.set("reqInfo", req_info.into());
    }

    /// In a scheduler : this run among the runs of the same moment. A scheduler which runs on every server (or in
    /// every runner) starts several runs at once : `worker` and `workers` give each its share of the work. Not
    /// there in other code.
    #[must_use]
    pub fn scheduler(&self) -> &Value {
        &self.0["scheduler"]
    }

    /// `scheduler`, to change it where it is : it is made when it is not there.
    pub fn scheduler_mut(&mut self) -> &mut Value {
        &mut self.0["scheduler"]
    }

    /// Sets `scheduler`.
    pub fn set_scheduler(&mut self, scheduler: impl Into<Value>) {
        self.0.set("scheduler", scheduler.into());
    }

    /// Indicates whether the request originates from an actual end user. Will be `true` for direct user requests,
    /// `false` for internal code execution (e.g., custom API calls, AM UI operations).
    #[must_use]
    pub fn is_api_request_from_user(&self) -> bool {
        read::flag(&self.0["isApiRequestFromUser"])
    }

    /// Sets `isApiRequestFromUser`.
    pub fn set_is_api_request_from_user(&mut self, is_api_request_from_user: bool) {
        self.0.set("isApiRequestFromUser", Value::from(is_api_request_from_user));
    }

    /// The body as it came, in Base64 : only for a custom API whose settings say `keepRawBody: true`.
    #[must_use]
    pub fn raw_body(&self) -> Option<&str> {
        self.0["rawBody"].as_str()
    }

    /// Sets `rawBody`.
    pub fn set_raw_body(&mut self, raw_body: impl Into<String>) {
        self.0.set("rawBody", Value::String(raw_body.into()));
    }
}

impl crate::am::Response {
    /// HTTP status code of the response, `201` or any other code (409...). Set by your code, it wins over the one
    /// of the API.
    ///
    /// Example : 200, 401, 500
    #[must_use]
    pub fn status_code(&self) -> Option<i64> {
        read::whole_or_none(&self.0["statusCode"])
    }

    /// Sets `statusCode`.
    pub fn set_status_code(&mut self, status_code: i64) {
        self.0.set("statusCode", Value::from(status_code));
    }

    /// Content-Type of the response : `text/html`, or any other type ('text/csv'...) for a text output.
    ///
    /// Default : 'application/json'
    #[must_use]
    pub fn content_type(&self) -> Option<&str> {
        self.0["contentType"].as_str()
    }

    /// Sets `contentType`.
    pub fn set_content_type(&mut self, content_type: impl Into<String>) {
        self.0.set("contentType", Value::String(content_type.into()));
    }

    /// Response data that will be sent to the client. This is the main payload of the API response.
    #[must_use]
    pub fn output(&self) -> &Value {
        &self.0["output"]
    }

    /// `output`, to change it where it is : it is made when it is not there.
    pub fn output_mut(&mut self) -> &mut Value {
        &mut self.0["output"]
    }

    /// Sets `output`.
    pub fn set_output(&mut self, output: impl Into<Value>) {
        self.0.set("output", output.into());
    }

    /// An object which travels with this request : what a pre hook puts in it, the API and the post hooks read.
    #[must_use]
    pub fn shared(&self) -> &Value {
        &self.0["shared"]
    }

    /// `shared`, to change it where it is : it is made when it is not there.
    pub fn shared_mut(&mut self) -> &mut Value {
        &mut self.0["shared"]
    }

    /// Sets `shared`.
    pub fn set_shared(&mut self, shared: impl Into<Value>) {
        self.0.set("shared", shared.into());
    }

    /// Array of error objects to be returned to the client. Populated when validation or processing errors occur.
    #[must_use]
    pub fn errors(&self) -> Vec<ResponseError> {
        read::list(&self.0["errors"], ResponseError::of)
    }

    /// `errors`, to change it where it is : it is made when it is not there.
    pub fn errors_mut(&mut self) -> &mut Value {
        &mut self.0["errors"]
    }

    /// Array of warning objects to be returned to the client. Populated for non-critical issues that don't prevent
    /// operation completion.
    #[must_use]
    pub fn warnings(&self) -> Vec<ResponseError> {
        read::list(&self.0["warnings"], ResponseError::of)
    }

    /// `warnings`, to change it where it is : it is made when it is not there.
    pub fn warnings_mut(&mut self) -> &mut Value {
        &mut self.0["warnings"]
    }

    /// Custom HTTP headers to include in the response.
    #[must_use]
    pub fn headers(&self) -> &Value {
        &self.0["headers"]
    }

    /// `headers`, to change it where it is : it is made when it is not there.
    pub fn headers_mut(&mut self) -> &mut Value {
        &mut self.0["headers"]
    }

    /// Sets `headers`.
    pub fn set_headers(&mut self, headers: impl Into<Value>) {
        self.0.set("headers", headers.into());
    }
}

// ───────────────────────────────────────── the calls ─────────────────────────────────────────

impl crate::am::Db {
    /// Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep, getTotalCount.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_all(&self, query: GetAll) -> Result<Vec<Value>, Errors> {
        self.link.call("db.getAll", vec![query.into()]).map(read::into_values)
    }

    /// Rows of a table one by one, without holding them all in memory : `each` gets each row as it is read. Ends
    /// when every row was given ; the errors of the API are its errors.
    ///
    /// # Errors
    ///
    /// The errors of the API, and the first error `each` returns : the rows which still arrive are then left.
    pub fn get_all_by_stream(&self, query: GetAll, each: impl FnMut(Value) -> Result<(), Errors>) -> Result<(), Errors> {
        self.link.stream("db.getAllByStream", query.into(), each)
    }

    /// One row by its primary key, or by the column named in `primaryKey`. `null` when there is none.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_by_id(&self, query: GetById) -> Result<Option<Value>, Errors> {
        self.link.call("db.getById", vec![query.into()]).map(read::into_row)
    }

    /// Inserts one row (an object in `saveData`) or several (an array). The schema checks, converts and completes
    /// the values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns the saved row, or
    /// the saved rows for an array. With `returnData: false` it returns `{ savedRowsCount }` only, and does not
    /// read the rows back.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn save_single_or_multiple(&self, query: Save) -> Result<Saved, Errors> {
        self.link.call("db.saveSingleOrMultiple", vec![query.into()]).map(Saved::of)
    }

    /// Saves a tree of related rows in one call : each object is inserted, or updated when it has its primary key ;
    /// nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many relations. A
    /// failure reverts everything. Returns the saved row, or rows for an array, with the ids of the nested rows.
    /// With `returnData: false` it returns `{ savedRowsCount }` only.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn master_save(&self, query: Save) -> Result<Saved, Errors> {
        self.link.call("db.masterSave", vec![query.into()]).map(Saved::of)
    }

    /// MongoDB : changes array fields of every row `find` matches, one operation after the other : push, addToSet,
    /// pull, pullAll, pop, set. Returns one entry per operation : the rows `find` matches, with `_id` and the
    /// changed field.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn array_operations(&self, query: ArrayOperations) -> Result<Vec<Vec<Value>>, Errors> {
        self.link.call("db.arrayOperations", vec![query.into()]).map(|value| read::into_list(value, read::into_values))
    }

    /// Updates the row with this `id` : only the columns of `updateData` change. Returns the row after the change
    /// (`returnDocument: 'before'` : as it was), `null` when there is no such row (`throwErrorIfRecordNotFound` : a
    /// 404).
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn update_by_id(&self, query: UpdateById) -> Result<Option<Value>, Errors> {
        self.link.call("db.updateById", vec![query.into()]).map(read::into_row)
    }

    /// Updates the columns of `updateData` in every row `find` matches. Returns `{ updatedRowsCount }`, the rows
    /// the database really changed. With `returnData: true` it returns `updatedRows` too : the rows `find` matched,
    /// as they are after the update.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn update_many(&self, query: UpdateMany) -> Result<UpdateManyResult, Errors> {
        self.link.call("db.updateMany", vec![query.into()]).map(UpdateManyResult::of)
    }

    /// Replaces the whole row with this `id` by `updateData`. Returns the new row, `null` when there is no such
    /// row.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn replace_by_id(&self, query: UpdateById) -> Result<Option<Value>, Errors> {
        self.link.call("db.replaceById", vec![query.into()]).map(read::into_row)
    }

    /// Removes the row with this `id`. Returns the removed row, `null` when there was none.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn remove_by_id(&self, query: RemoveById) -> Result<Option<Value>, Errors> {
        self.link.call("db.removeById", vec![query.into()]).map(read::into_row)
    }

    /// Removes every row `find` matches. Without `find`, or with `{}`, every row of the table goes. Returns `{
    /// deletedRowsCount }`. With `returnData: true` it returns `{ deletedRows, deletedRowsCount, ids }` : the rows
    /// are read before they go, as they were.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn remove_by_query(&self, query: RemoveByQuery) -> Result<RemoveByQueryResult, Errors> {
        self.link.call("db.removeByQuery", vec![query.into()]).map(RemoveByQueryResult::of)
    }

    /// Rows matching `find` : the query schema API, with sort, skip, limit, select, deep, groupBy (SQL),
    /// getTotalCount. `find` takes the MongoDB operators on every database, and dotted keys reach columns of
    /// related tables.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn query(&self, query: Query) -> Result<Vec<Value>, Errors> {
        self.link.call("db.query", vec![query.into()]).map(read::into_values)
    }

    /// Like query, the rows given one by one to `each`, without holding them all in memory. Ends when every row was
    /// given ; the errors of the API are its errors.
    ///
    /// # Errors
    ///
    /// The errors of the API, and the first error `each` returns : the rows which still arrive are then left.
    pub fn query_by_stream(&self, query: Query, each: impl FnMut(Value) -> Result<(), Errors>) -> Result<(), Errors> {
        self.link.stream("db.queryByStream", query.into(), each)
    }

    /// MongoDB : runs the aggregation pipeline `aggregateQuery` (an array of stages). Returns the documents of the
    /// last stage.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn aggregate(&self, query: Aggregate) -> Result<Vec<Value>, Errors> {
        self.link.call("db.aggregate", vec![query.into()]).map(read::into_values)
    }

    /// Counts the rows `find` matches. Without `find`, or with `{}`, the rows of the whole table.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn count(&self, query: Count) -> Result<i64, Errors> {
        self.link.call("db.count", vec![query.into()]).map(read::into_whole)
    }

    /// The distinct values of a column, or the distinct combinations of several ("first_name,pincode"), sorted : an
    /// array of objects, `[{ pincode: 382345 }, { pincode: 382346 }]`. With a filter : distinctQuery.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn distinct(&self, query: Distinct) -> Result<Vec<Value>, Errors> {
        self.link.call("db.distinct", vec![query.into()]).map(read::into_values)
    }

    /// distinct with a `find` : the distinct values of the column(s) among the rows `find` matches.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn distinct_query(&self, query: Distinct) -> Result<Vec<Value>, Errors> {
        self.link.call("db.distinctQuery", vec![query.into()]).map(read::into_values)
    }

    /// getAll without schema : rows of a table, with find, sort, skip, limit, select, deep, getTotalCount.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_all_gen(&self, query: GetAll) -> Result<Vec<Value>, Errors> {
        self.link.call("db.gen.getAllGen", vec![query.into()]).map(read::into_values)
    }

    /// getAllByStream without schema : the rows given one by one to `each`.
    ///
    /// # Errors
    ///
    /// The errors of the API, and the first error `each` returns : the rows which still arrive are then left.
    pub fn get_all_by_stream_gen(&self, query: GetAll, each: impl FnMut(Value) -> Result<(), Errors>) -> Result<(), Errors> {
        self.link.stream("db.gen.getAllByStreamGen", query.into(), each)
    }

    /// getById without schema : one row by its primary key, `null` when there is none.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_by_id_gen(&self, query: GetById) -> Result<Option<Value>, Errors> {
        self.link.call("db.gen.getByIdGen", vec![query.into()]).map(read::into_row)
    }

    /// saveSingleOrMultiple without schema : inserts `saveData` as it is, one object or an array, and answers what
    /// the database gives for it : on PostgreSQL the saved rows, a list even for one row. With `returnData: false`
    /// it returns `{ savedRowsCount }` only.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn save_single_or_multiple_gen(&self, query: Save) -> Result<Saved, Errors> {
        self.link.call("db.gen.saveSingleOrMultipleGen", vec![query.into()]).map(Saved::of)
    }

    /// masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with the same
    /// answer. With `returnData: false` it returns `{ savedRowsCount }` only.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn master_save_gen(&self, query: Save) -> Result<Saved, Errors> {
        self.link.call("db.gen.masterSaveGen", vec![query.into()]).map(Saved::of)
    }

    /// arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with `_id` and the
    /// changed field.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn array_operations_gen(&self, query: ArrayOperations) -> Result<Vec<Vec<Value>>, Errors> {
        self.link.call("db.gen.arrayOperationsGen", vec![query.into()]).map(|value| read::into_list(value, read::into_values))
    }

    /// updateById without schema : the columns of `updateData` of the row with this `id`. Returns the row, `null`
    /// when there is none.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn update_by_id_gen(&self, query: UpdateById) -> Result<Option<Value>, Errors> {
        self.link.call("db.gen.updateByIdGen", vec![query.into()]).map(read::into_row)
    }

    /// updateMany without schema : the columns of `updateData` in every row `find` matches. Returns `{
    /// updatedRowsCount }`, and `updatedRows` with `returnData: true`.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn update_many_gen(&self, query: UpdateMany) -> Result<UpdateManyResult, Errors> {
        self.link.call("db.gen.updateManyGen", vec![query.into()]).map(UpdateManyResult::of)
    }

    /// replaceById without schema : the whole row with this `id` becomes `updateData`.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn replace_by_id_gen(&self, query: UpdateById) -> Result<Option<Value>, Errors> {
        self.link.call("db.gen.replaceByIdGen", vec![query.into()]).map(read::into_row)
    }

    /// removeById without schema : returns the removed row, `null` when there was none.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn remove_by_id_gen(&self, query: RemoveById) -> Result<Option<Value>, Errors> {
        self.link.call("db.gen.removeByIdGen", vec![query.into()]).map(read::into_row)
    }

    /// removeByQuery without schema : removes every row `find` matches (without `find`, every row). Returns `{
    /// deletedRowsCount }`, and `{ deletedRows, deletedRowsCount, ids }` with `returnData: true`.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn remove_by_query_gen(&self, query: RemoveByQuery) -> Result<RemoveByQueryResult, Errors> {
        self.link.call("db.gen.removeByQueryGen", vec![query.into()]).map(RemoveByQueryResult::of)
    }

    /// query without schema : rows matching `find`, with sort, skip, limit, select, deep, groupBy, getTotalCount.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn query_gen(&self, query: Query) -> Result<Vec<Value>, Errors> {
        self.link.call("db.gen.queryGen", vec![query.into()]).map(read::into_values)
    }

    /// queryByStream without schema : the rows given one by one to `each`.
    ///
    /// # Errors
    ///
    /// The errors of the API, and the first error `each` returns : the rows which still arrive are then left.
    pub fn query_by_stream_gen(&self, query: Query, each: impl FnMut(Value) -> Result<(), Errors>) -> Result<(), Errors> {
        self.link.stream("db.gen.queryByStreamGen", query.into(), each)
    }

    /// aggregate without schema (MongoDB) : the documents of the last stage of `aggregateQuery`.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn aggregate_gen(&self, query: Aggregate) -> Result<Vec<Value>, Errors> {
        self.link.call("db.gen.aggregateGen", vec![query.into()]).map(read::into_values)
    }

    /// count without schema : the rows `find` matches (without `find`, the whole table).
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn count_gen(&self, query: Count) -> Result<i64, Errors> {
        self.link.call("db.gen.countGen", vec![query.into()]).map(read::into_whole)
    }

    /// distinct without schema : the distinct values of a column, or combinations of several, as objects.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn distinct_gen(&self, query: Distinct) -> Result<Vec<Value>, Errors> {
        self.link.call("db.gen.distinctGen", vec![query.into()]).map(read::into_values)
    }

    /// distinctQuery without schema : the distinct values among the rows `find` matches.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn distinct_query_gen(&self, query: Distinct) -> Result<Vec<Value>, Errors> {
        self.link.call("db.gen.distinctQueryGen", vec![query.into()]).map(read::into_values)
    }
}

impl crate::am::DbFull {
    /// Rows of a table : the get all schema API. With find, sort, skip, limit, select, deep, getTotalCount.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_all(&self, query: GetAll) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.getAll", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// One row by its primary key, or by the column named in `primaryKey`. `null` when there is none.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_by_id(&self, query: GetById) -> Result<ApiResponse<Option<Value>>, Errors> {
        self.link.full("db.getById", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_row))
    }

    /// Inserts one row (an object in `saveData`) or several (an array). The schema checks, converts and completes
    /// the values first (ids, defaults, encryption...) ; an error refuses the whole call. Returns the saved row, or
    /// the saved rows for an array. With `returnData: false` it returns `{ savedRowsCount }` only, and does not
    /// read the rows back.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn save_single_or_multiple(&self, query: Save) -> Result<ApiResponse<Saved>, Errors> {
        self.link.full("db.saveSingleOrMultiple", vec![query.into()]).map(|value| ApiResponse::of(value, Saved::of))
    }

    /// Saves a tree of related rows in one call : each object is inserted, or updated when it has its primary key ;
    /// nested objects go to their own tables (the relations of the schema) and arrays fill one-to-many relations. A
    /// failure reverts everything. Returns the saved row, or rows for an array, with the ids of the nested rows.
    /// With `returnData: false` it returns `{ savedRowsCount }` only.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn master_save(&self, query: Save) -> Result<ApiResponse<Saved>, Errors> {
        self.link.full("db.masterSave", vec![query.into()]).map(|value| ApiResponse::of(value, Saved::of))
    }

    /// MongoDB : changes array fields of every row `find` matches, one operation after the other : push, addToSet,
    /// pull, pullAll, pop, set. Returns one entry per operation : the rows `find` matches, with `_id` and the
    /// changed field.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn array_operations(&self, query: ArrayOperations) -> Result<ApiResponse<Vec<Vec<Value>>>, Errors> {
        self.link.full("db.arrayOperations", vec![query.into()]).map(|value| ApiResponse::of(value, |value| read::into_list(value, read::into_values)))
    }

    /// Updates the row with this `id` : only the columns of `updateData` change. Returns the row after the change
    /// (`returnDocument: 'before'` : as it was), `null` when there is no such row (`throwErrorIfRecordNotFound` : a
    /// 404).
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn update_by_id(&self, query: UpdateById) -> Result<ApiResponse<Option<Value>>, Errors> {
        self.link.full("db.updateById", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_row))
    }

    /// Updates the columns of `updateData` in every row `find` matches. Returns `{ updatedRowsCount }`, the rows
    /// the database really changed. With `returnData: true` it returns `updatedRows` too : the rows `find` matched,
    /// as they are after the update.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn update_many(&self, query: UpdateMany) -> Result<ApiResponse<UpdateManyResult>, Errors> {
        self.link.full("db.updateMany", vec![query.into()]).map(|value| ApiResponse::of(value, UpdateManyResult::of))
    }

    /// Replaces the whole row with this `id` by `updateData`. Returns the new row, `null` when there is no such
    /// row.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn replace_by_id(&self, query: UpdateById) -> Result<ApiResponse<Option<Value>>, Errors> {
        self.link.full("db.replaceById", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_row))
    }

    /// Removes the row with this `id`. Returns the removed row, `null` when there was none.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn remove_by_id(&self, query: RemoveById) -> Result<ApiResponse<Option<Value>>, Errors> {
        self.link.full("db.removeById", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_row))
    }

    /// Removes every row `find` matches. Without `find`, or with `{}`, every row of the table goes. Returns `{
    /// deletedRowsCount }`. With `returnData: true` it returns `{ deletedRows, deletedRowsCount, ids }` : the rows
    /// are read before they go, as they were.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn remove_by_query(&self, query: RemoveByQuery) -> Result<ApiResponse<RemoveByQueryResult>, Errors> {
        self.link.full("db.removeByQuery", vec![query.into()]).map(|value| ApiResponse::of(value, RemoveByQueryResult::of))
    }

    /// Rows matching `find` : the query schema API, with sort, skip, limit, select, deep, groupBy (SQL),
    /// getTotalCount. `find` takes the MongoDB operators on every database, and dotted keys reach columns of
    /// related tables.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn query(&self, query: Query) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.query", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// MongoDB : runs the aggregation pipeline `aggregateQuery` (an array of stages). Returns the documents of the
    /// last stage.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn aggregate(&self, query: Aggregate) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.aggregate", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// Counts the rows `find` matches. Without `find`, or with `{}`, the rows of the whole table.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn count(&self, query: Count) -> Result<ApiResponse<i64>, Errors> {
        self.link.full("db.count", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_whole))
    }

    /// The distinct values of a column, or the distinct combinations of several ("first_name,pincode"), sorted : an
    /// array of objects, `[{ pincode: 382345 }, { pincode: 382346 }]`. With a filter : distinctQuery.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn distinct(&self, query: Distinct) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.distinct", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// distinct with a `find` : the distinct values of the column(s) among the rows `find` matches.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn distinct_query(&self, query: Distinct) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.distinctQuery", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// getAll without schema : rows of a table, with find, sort, skip, limit, select, deep, getTotalCount.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_all_gen(&self, query: GetAll) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.gen.getAllGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// getById without schema : one row by its primary key, `null` when there is none.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_by_id_gen(&self, query: GetById) -> Result<ApiResponse<Option<Value>>, Errors> {
        self.link.full("db.gen.getByIdGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_row))
    }

    /// saveSingleOrMultiple without schema : inserts `saveData` as it is, one object or an array, and answers what
    /// the database gives for it : on PostgreSQL the saved rows, a list even for one row. With `returnData: false`
    /// it returns `{ savedRowsCount }` only.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn save_single_or_multiple_gen(&self, query: Save) -> Result<ApiResponse<Saved>, Errors> {
        self.link.full("db.gen.saveSingleOrMultipleGen", vec![query.into()]).map(|value| ApiResponse::of(value, Saved::of))
    }

    /// masterSave without schema : the rows are inserted as saveSingleOrMultipleGen inserts them, with the same
    /// answer. With `returnData: false` it returns `{ savedRowsCount }` only.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn master_save_gen(&self, query: Save) -> Result<ApiResponse<Saved>, Errors> {
        self.link.full("db.gen.masterSaveGen", vec![query.into()]).map(|value| ApiResponse::of(value, Saved::of))
    }

    /// arrayOperations without schema (MongoDB) : one entry per operation, the matched rows with `_id` and the
    /// changed field.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn array_operations_gen(&self, query: ArrayOperations) -> Result<ApiResponse<Vec<Vec<Value>>>, Errors> {
        self.link.full("db.gen.arrayOperationsGen", vec![query.into()]).map(|value| ApiResponse::of(value, |value| read::into_list(value, read::into_values)))
    }

    /// updateById without schema : the columns of `updateData` of the row with this `id`. Returns the row, `null`
    /// when there is none.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn update_by_id_gen(&self, query: UpdateById) -> Result<ApiResponse<Option<Value>>, Errors> {
        self.link.full("db.gen.updateByIdGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_row))
    }

    /// updateMany without schema : the columns of `updateData` in every row `find` matches. Returns `{
    /// updatedRowsCount }`, and `updatedRows` with `returnData: true`.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn update_many_gen(&self, query: UpdateMany) -> Result<ApiResponse<UpdateManyResult>, Errors> {
        self.link.full("db.gen.updateManyGen", vec![query.into()]).map(|value| ApiResponse::of(value, UpdateManyResult::of))
    }

    /// replaceById without schema : the whole row with this `id` becomes `updateData`.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn replace_by_id_gen(&self, query: UpdateById) -> Result<ApiResponse<Option<Value>>, Errors> {
        self.link.full("db.gen.replaceByIdGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_row))
    }

    /// removeById without schema : returns the removed row, `null` when there was none.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn remove_by_id_gen(&self, query: RemoveById) -> Result<ApiResponse<Option<Value>>, Errors> {
        self.link.full("db.gen.removeByIdGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_row))
    }

    /// removeByQuery without schema : removes every row `find` matches (without `find`, every row). Returns `{
    /// deletedRowsCount }`, and `{ deletedRows, deletedRowsCount, ids }` with `returnData: true`.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn remove_by_query_gen(&self, query: RemoveByQuery) -> Result<ApiResponse<RemoveByQueryResult>, Errors> {
        self.link.full("db.gen.removeByQueryGen", vec![query.into()]).map(|value| ApiResponse::of(value, RemoveByQueryResult::of))
    }

    /// query without schema : rows matching `find`, with sort, skip, limit, select, deep, groupBy, getTotalCount.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn query_gen(&self, query: Query) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.gen.queryGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// aggregate without schema (MongoDB) : the documents of the last stage of `aggregateQuery`.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn aggregate_gen(&self, query: Aggregate) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.gen.aggregateGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// count without schema : the rows `find` matches (without `find`, the whole table).
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn count_gen(&self, query: Count) -> Result<ApiResponse<i64>, Errors> {
        self.link.full("db.gen.countGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_whole))
    }

    /// distinct without schema : the distinct values of a column, or combinations of several, as objects.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn distinct_gen(&self, query: Distinct) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.gen.distinctGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// distinctQuery without schema : the distinct values among the rows `find` matches.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn distinct_query_gen(&self, query: Distinct) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("db.gen.distinctQueryGen", vec![query.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }
}

impl crate::am::System {
    /// Encrypts any value (serialized first, so decrypt gives the same type back) with
    /// `common.encryptionAlgorithmFETransfer` and `common.secretFETransfer` of your secret (the keys an app can
    /// decrypt with), or with the `algorithm` and `pass` given. Returns the encrypted text.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn encrypt(&self, data: impl Into<Value>) -> Result<String, Errors> {
        self.link.call("system.encrypt", vec![data.into()]).map(read::into_text)
    }

    /// encrypt with the algorithm and the key given, in place of the ones of your secret : `AES`, `RC4` or
    /// `TRIPLEDES`.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn encrypt_with(&self, data: impl Into<Value>, algorithm: &str, pass: Option<&str>) -> Result<String, Errors> {
        self.link.call("system.encrypt", read::given(vec![data.into(), Value::from(algorithm), pass.map_or(Value::Null, Value::from)])).map(read::into_text)
    }

    /// Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an object
    /// for an object). `null` when the text does not decrypt with the key.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn decrypt(&self, data: &str) -> Result<Value, Errors> {
        self.link.call("system.decrypt", vec![Value::from(data)])
    }

    /// decrypt with the algorithm and the key given, in place of the ones of your secret.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn decrypt_with(&self, data: &str, algorithm: &str, pass: Option<&str>) -> Result<Value, Errors> {
        self.link.call("system.decrypt", read::given(vec![Value::from(data), Value::from(algorithm), pass.map_or(Value::Null, Value::from)]))
    }

    /// Hashes any value (SHA256, with `common.nonce` of your secret, else `common.secret`) : the same value always
    /// gives the same hex string, the one a field with `conversions: { hashing: true }` stores. Compare hashes, not
    /// values.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn hash(&self, data: impl Into<Value>) -> Result<String, Errors> {
        self.link.call("system.hash", vec![data.into()]).map(read::into_text)
    }

    /// Reads your secret : `name` is a path with dots ('stripe.apiKey', 'common.connectionString.mysql_8'), a path
    /// to an object gives the object, and an array of paths gives an array of values. `fromSecretName` reads
    /// another secret of your account than the default one. A name your default secret has no value for is read
    /// from the environment : the variables the server lists in `am__secretsFromEnvironment`, and for a project
    /// moved from Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only cards.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_secret(&self, name: &str, from_secret_name: Option<&str>) -> Result<Value, Errors> {
        self.link.call("system.getSecret", read::given(vec![Value::from(name), from_secret_name.map_or(Value::Null, Value::from)]))
    }

    /// getSecret for several paths : their values, in the same order.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_secrets(&self, names: &[&str], from_secret_name: Option<&str>) -> Result<Vec<Value>, Errors> {
        self.link.call("system.getSecret", read::given(vec![Value::from(names), from_secret_name.map_or(Value::Null, Value::from)])).map(read::into_values)
    }

    /// Calls an HTTP API from the server : `{ url, method, headers, queryParams, body, timeout }`. Returns its
    /// answer `{ statusCode, ok, headers, body }`, the body parsed when it is JSON. `bodyType` sends a form, files
    /// or bytes, `auth` says who asks, `responseType` and `download` say how the answer is given,
    /// `followRedirects`, `retry`, `throwOnError` and `allowFailure` what happens on the way.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn call_external_api(&self, data: CallExternalApi) -> Result<ExternalApiResponse, Errors> {
        self.link.call("system.callExternalApi", vec![data.into()]).map(ExternalApiResponse::of)
    }

    /// Several calls : a list runs them one after the other, `{ type: 'parallel', data: [...] }` at once, and
    /// groups nest. `id` names a call, `preProcess` and `postProcess` copy values between calls. Gives a list of
    /// answers, nested like the calls.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn call_external_apis(&self, data: impl Into<Value>) -> Result<Vec<Value>, Errors> {
        self.link.call("system.callExternalApi", vec![data.into()]).map(read::into_values)
    }

    /// A token : of an API user (`{ u, p }`, without name), of a person with the `name` of a DB token generator (`{
    /// name, u, p }`), or a new one from a `refresh_token`. Returns `{ token, refresh_token, expires_in }`.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_token(&self, data: GetToken) -> Result<TokenResponse, Errors> {
        self.link.call("system.getToken", vec![data.into()]).map(TokenResponse::of)
    }

    /// Several tokens in one call : the answers in the same order.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_tokens(&self, data: Vec<GetToken>) -> Result<Vec<TokenResponse>, Errors> {
        self.link.call("system.getToken", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| read::into_list(value, TokenResponse::of))
    }

    /// Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB (`{
    /// dbStats: 1 }`). Returns what the driver returns, the rows for a SELECT. `database` : required on MongoDB and
    /// PostgreSQL.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn execute_query(&self, query: ExecuteQuery) -> Result<Value, Errors> {
        self.link.call("system.executeQuery", vec![query.into()])
    }

    /// The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the
    /// documents. Handy in a migration which adds a column once.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_table_meta(&self, data: GetTableMeta) -> Result<Vec<TableMetaField>, Errors> {
        self.link.call("system.getTableMeta", vec![data.into()]).map(|value| read::into_list(value, TableMetaField::of))
    }

    /// getTableMeta for several tables : one list of columns per table, in the same order.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_table_metas(&self, data: Vec<GetTableMeta>) -> Result<Vec<Vec<TableMetaField>>, Errors> {
        self.link.call("system.getTableMeta", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| read::into_list(value, |value| read::into_list(value, TableMetaField::of)))
    }

    /// Creates indexes on your tables and collections, on any of your databases, in one call. With ifNotExists (the
    /// default) an index that is there already, by name or by the same fields, is reported as EXISTS and left
    /// alone, so the call can run again and again : a migration script can rely on it.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn create_indexes(&self, data: CreateIndexes) -> Result<Vec<IndexOperationResult>, Errors> {
        self.link.call("system.createIndexes", vec![data.into()]).map(|value| read::into_list(value, IndexOperationResult::of))
    }

    /// Drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as an
    /// error.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn drop_indexes(&self, data: DropIndexes) -> Result<Vec<IndexOperationResult>, Errors> {
        self.link.call("system.dropIndexes", vec![data.into()]).map(|value| read::into_list(value, IndexOperationResult::of))
    }

    /// dropIndexes for several tables in one call.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn drop_indexes_of_many(&self, data: Vec<DropIndexes>) -> Result<Vec<IndexOperationResult>, Errors> {
        self.link.call("system.dropIndexes", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| read::into_list(value, IndexOperationResult::of))
    }

    /// The indexes of a table or collection : name, fields with their order, unique.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_indexes(&self, data: GetIndexes) -> Result<Vec<IndexInfo>, Errors> {
        self.link.call("system.getIndexes", vec![data.into()]).map(|value| read::into_list(value, IndexInfo::of))
    }

    /// The indexes of several tables : one list per table, in the same order.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_indexes_of_many(&self, data: Vec<GetIndexes>) -> Result<Vec<Vec<IndexInfo>>, Errors> {
        self.link.call("system.getIndexes", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| read::into_list(value, |value| read::into_list(value, IndexInfo::of)))
    }

    /// Makes the changes the panel recorded into a migration script, in order, and is safe to run again and again :
    /// what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made before and is
    /// missing (a table removed by hand) is made again (APPLIED), the rest runs once per server. The first which
    /// fails throws. Any code can call it : a migration script, a custom API, a scheduler, code sent from the API
    /// Testing page.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn apply_recorded_changes(&self, data: ApplyRecordedChanges) -> Result<Vec<RecordedChangeResult>, Errors> {
        self.link.call("system.applyRecordedChanges", vec![data.into()]).map(|value| read::into_list(value, RecordedChangeResult::of))
    }

    /// Takes a lock shared by every run of your code, on every server and in every runner : one run at a time does
    /// what it guards (or `maxHolders` runs). Give a name, or `{ name, ttlSeconds, waitSeconds, tries,
    /// retryDelayMs, maxHolders }`. While others hold it the answer is `acquired: false` at once, unless the call
    /// waits for it. The lock frees itself after ttlSeconds (60 by default) : a run which crashes never blocks the
    /// others. Code only : no system API answers it over HTTP.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_lock(&self, data: GetLock) -> Result<Lock, Errors> {
        self.link.call("system.getLock", vec![data.into()]).map(Lock::of)
    }

    /// Releases a lock getLock gave you : a run which waits for it gets it at once. `true` when your code held it
    /// until now, `false` when its hold had ended (its ttlSeconds were over : others may have held it meanwhile).
    /// Give the lock, or its token ; a lock which was not taken releases nothing (`false`). Code only, as getLock.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn release_lock(&self, token: &str) -> Result<bool, Errors> {
        self.link.call("system.releaseLock", vec![Value::from(token)]).map(read::into_flag)
    }

    /// Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe, GitHub,
    /// Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody finds the right
    /// one by its time. `true` or `false`, never an error for a wrong signature. Without `payload` the `signature`
    /// is compared with the secret itself : a shared key. Code only : no system API answers it over HTTP.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn verify_signature(&self, data: VerifySignature) -> Result<bool, Errors> {
        self.link.call("system.verifySignature", vec![data.into()]).map(read::into_flag)
    }

    /// Emits an event of your account : its listeners run with `eventData` (their `g.req.eventData`), every one of
    /// them or only the ones named in `executeListeners`. Returns the event with `outputArr`, what each listener
    /// returned.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn emit_event(&self, event_name: &str, event_data: impl Into<Value>, execute_listeners: &[&str]) -> Result<EmittedEvent, Errors> {
        self.link.call("system.emitEvent", read::given(vec![Value::from(event_name), event_data.into(), read::listed(execute_listeners)])).map(EmittedEvent::of)
    }

    /// Sends `eventData` to the clients subscribed to this WebSocket event of your account. Returns how many
    /// subscriptions it reached.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn emit_event_ws(&self, event_name: &str, event_data: impl Into<Value>) -> Result<i64, Errors> {
        self.link.call("system.emitEventWS", read::given(vec![Value::from(event_name), event_data.into()])).map(read::into_whole)
    }

    /// Runs the schema of a table on `data` without writing anything : the errors a save would give (`sendingTo:
    /// 'UPDATE'` : an update by id, only the fields present are checked). `[]` when the data is fine ; an array of
    /// data gives one list per object.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn is_valid_data_for_table(&self, data: IsValidDataForTable) -> Result<Vec<ResponseError>, Errors> {
        self.link.call("system.isValidDataForTable", vec![data.into()]).map(|value| read::into_list(value, ResponseError::of))
    }

    /// Several checks : one list of errors per item, in the same order.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn is_valid_data_for_tables(&self, data: Vec<IsValidDataForTable>) -> Result<Vec<Vec<ResponseError>>, Errors> {
        self.link.call("system.isValidDataForTable", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| read::into_list(value, |value| read::into_list(value, ResponseError::of)))
    }

    /// Checks `data` against the body (`type: 'BODY'`) or query params (`'QUERY_PARAMS'`) schema of a custom API,
    /// without calling it. `[]` when fine.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn is_valid_data_for_custom_api(&self, data: IsValidDataForCustomAPI) -> Result<Vec<ResponseError>, Errors> {
        self.link.call("system.isValidDataForCustomAPI", vec![data.into()]).map(|value| read::into_list(value, ResponseError::of))
    }

    /// Several checks : one list of errors per item, in the same order.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn is_valid_data_for_custom_apis(&self, data: Vec<IsValidDataForCustomAPI>) -> Result<Vec<Vec<ResponseError>>, Errors> {
        self.link.call("system.isValidDataForCustomAPI", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| read::into_list(value, |value| read::into_list(value, ResponseError::of)))
    }

    /// Opens a connection with this connection string and closes it : `{ success: true, data: true }` when the
    /// database answers, else `{ success: false, data: false, error }`. An array gives an array.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn is_valid_connection_string(&self, data: IsValidConnectionString) -> Result<Checked, Errors> {
        self.link.call("system.isValidConnectionString", vec![data.into()]).map(Checked::of)
    }

    /// isValidConnectionString for several connection strings : one answer per item, in the same order.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn is_valid_connection_strings(&self, data: Vec<IsValidConnectionString>) -> Result<Vec<Checked>, Errors> {
        self.link.call("system.isValidConnectionString", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| read::into_list(value, Checked::of))
    }
}

impl crate::am::SystemFull {
    /// Encrypts any value (serialized first, so decrypt gives the same type back) with
    /// `common.encryptionAlgorithmFETransfer` and `common.secretFETransfer` of your secret (the keys an app can
    /// decrypt with), or with the `algorithm` and `pass` given. Returns the encrypted text.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn encrypt(&self, data: impl Into<Value>) -> Result<ApiResponse<String>, Errors> {
        self.link.full("system.encrypt", vec![data.into()]).map(|value| ApiResponse::of(value, read::into_text))
    }

    /// encrypt with the algorithm and the key given, in place of the ones of your secret : `AES`, `RC4` or
    /// `TRIPLEDES`.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn encrypt_with(&self, data: impl Into<Value>, algorithm: &str, pass: Option<&str>) -> Result<ApiResponse<String>, Errors> {
        self.link.full("system.encrypt", read::given(vec![data.into(), Value::from(algorithm), pass.map_or(Value::Null, Value::from)])).map(|value| ApiResponse::of(value, read::into_text))
    }

    /// Decrypts a text of encrypt, with the same algorithm and key : the value comes back with its type (an object
    /// for an object). `null` when the text does not decrypt with the key.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn decrypt(&self, data: &str) -> Result<ApiResponse<Value>, Errors> {
        self.link.full("system.decrypt", vec![Value::from(data)]).map(|value| ApiResponse::of(value, std::convert::identity))
    }

    /// decrypt with the algorithm and the key given, in place of the ones of your secret.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn decrypt_with(&self, data: &str, algorithm: &str, pass: Option<&str>) -> Result<ApiResponse<Value>, Errors> {
        self.link.full("system.decrypt", read::given(vec![Value::from(data), Value::from(algorithm), pass.map_or(Value::Null, Value::from)])).map(|value| ApiResponse::of(value, std::convert::identity))
    }

    /// Hashes any value (SHA256, with `common.nonce` of your secret, else `common.secret`) : the same value always
    /// gives the same hex string, the one a field with `conversions: { hashing: true }` stores. Compare hashes, not
    /// values.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn hash(&self, data: impl Into<Value>) -> Result<ApiResponse<String>, Errors> {
        self.link.full("system.hash", vec![data.into()]).map(|value| ApiResponse::of(value, read::into_text))
    }

    /// Reads your secret : `name` is a path with dots ('stripe.apiKey', 'common.connectionString.mysql_8'), a path
    /// to an object gives the object, and an array of paths gives an array of values. `fromSecretName` reads
    /// another secret of your account than the default one. A name your default secret has no value for is read
    /// from the environment : the variables the server lists in `am__secretsFromEnvironment`, and for a project
    /// moved from Supabase the secrets of its Edge Functions. The page Secrets shows them as read-only cards.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_secret(&self, name: &str, from_secret_name: Option<&str>) -> Result<ApiResponse<Value>, Errors> {
        self.link.full("system.getSecret", read::given(vec![Value::from(name), from_secret_name.map_or(Value::Null, Value::from)])).map(|value| ApiResponse::of(value, std::convert::identity))
    }

    /// getSecret for several paths : their values, in the same order.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_secrets(&self, names: &[&str], from_secret_name: Option<&str>) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("system.getSecret", read::given(vec![Value::from(names), from_secret_name.map_or(Value::Null, Value::from)])).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// Calls an HTTP API from the server : `{ url, method, headers, queryParams, body, timeout }`. Returns its
    /// answer `{ statusCode, ok, headers, body }`, the body parsed when it is JSON. `bodyType` sends a form, files
    /// or bytes, `auth` says who asks, `responseType` and `download` say how the answer is given,
    /// `followRedirects`, `retry`, `throwOnError` and `allowFailure` what happens on the way.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn call_external_api(&self, data: CallExternalApi) -> Result<ApiResponse<ExternalApiResponse>, Errors> {
        self.link.full("system.callExternalApi", vec![data.into()]).map(|value| ApiResponse::of(value, ExternalApiResponse::of))
    }

    /// Several calls : a list runs them one after the other, `{ type: 'parallel', data: [...] }` at once, and
    /// groups nest. `id` names a call, `preProcess` and `postProcess` copy values between calls. Gives a list of
    /// answers, nested like the calls.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn call_external_apis(&self, data: impl Into<Value>) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("system.callExternalApi", vec![data.into()]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// A token : of an API user (`{ u, p }`, without name), of a person with the `name` of a DB token generator (`{
    /// name, u, p }`), or a new one from a `refresh_token`. Returns `{ token, refresh_token, expires_in }`.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_token(&self, data: GetToken) -> Result<ApiResponse<TokenResponse>, Errors> {
        self.link.full("system.getToken", vec![data.into()]).map(|value| ApiResponse::of(value, TokenResponse::of))
    }

    /// Several tokens in one call : the answers in the same order.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_tokens(&self, data: Vec<GetToken>) -> Result<ApiResponse<Vec<TokenResponse>>, Errors> {
        self.link.full("system.getToken", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| ApiResponse::of(value, |value| read::into_list(value, TokenResponse::of)))
    }

    /// Runs a query of your own on an instance : SQL text on SQL databases, a command object on MongoDB (`{
    /// dbStats: 1 }`). Returns what the driver returns, the rows for a SELECT. `database` : required on MongoDB and
    /// PostgreSQL.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn execute_query(&self, query: ExecuteQuery) -> Result<ApiResponse<Value>, Errors> {
        self.link.full("system.executeQuery", vec![query.into()]).map(|value| ApiResponse::of(value, std::convert::identity))
    }

    /// The columns of a table as the database sees them : name, path, type... On MongoDB, sampled from the
    /// documents. Handy in a migration which adds a column once.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_table_meta(&self, data: GetTableMeta) -> Result<ApiResponse<Vec<TableMetaField>>, Errors> {
        self.link.full("system.getTableMeta", vec![data.into()]).map(|value| ApiResponse::of(value, |value| read::into_list(value, TableMetaField::of)))
    }

    /// getTableMeta for several tables : one list of columns per table, in the same order.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_table_metas(&self, data: Vec<GetTableMeta>) -> Result<ApiResponse<Vec<Vec<TableMetaField>>>, Errors> {
        self.link.full("system.getTableMeta", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| ApiResponse::of(value, |value| read::into_list(value, |value| read::into_list(value, TableMetaField::of))))
    }

    /// Creates indexes on your tables and collections, on any of your databases, in one call. With ifNotExists (the
    /// default) an index that is there already, by name or by the same fields, is reported as EXISTS and left
    /// alone, so the call can run again and again : a migration script can rely on it.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn create_indexes(&self, data: CreateIndexes) -> Result<ApiResponse<Vec<IndexOperationResult>>, Errors> {
        self.link.full("system.createIndexes", vec![data.into()]).map(|value| ApiResponse::of(value, |value| read::into_list(value, IndexOperationResult::of)))
    }

    /// Drops indexes by name. With ifExists (the default) a missing index is reported as NOT_FOUND, not as an
    /// error.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn drop_indexes(&self, data: DropIndexes) -> Result<ApiResponse<Vec<IndexOperationResult>>, Errors> {
        self.link.full("system.dropIndexes", vec![data.into()]).map(|value| ApiResponse::of(value, |value| read::into_list(value, IndexOperationResult::of)))
    }

    /// dropIndexes for several tables in one call.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn drop_indexes_of_many(&self, data: Vec<DropIndexes>) -> Result<ApiResponse<Vec<IndexOperationResult>>, Errors> {
        self.link.full("system.dropIndexes", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| ApiResponse::of(value, |value| read::into_list(value, IndexOperationResult::of)))
    }

    /// The indexes of a table or collection : name, fields with their order, unique.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_indexes(&self, data: GetIndexes) -> Result<ApiResponse<Vec<IndexInfo>>, Errors> {
        self.link.full("system.getIndexes", vec![data.into()]).map(|value| ApiResponse::of(value, |value| read::into_list(value, IndexInfo::of)))
    }

    /// The indexes of several tables : one list per table, in the same order.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_indexes_of_many(&self, data: Vec<GetIndexes>) -> Result<ApiResponse<Vec<Vec<IndexInfo>>>, Errors> {
        self.link.full("system.getIndexes", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| ApiResponse::of(value, |value| read::into_list(value, |value| read::into_list(value, IndexInfo::of))))
    }

    /// Makes the changes the panel recorded into a migration script, in order, and is safe to run again and again :
    /// what a change makes and is there already is left as it is (ALREADY_APPLIED), what it made before and is
    /// missing (a table removed by hand) is made again (APPLIED), the rest runs once per server. The first which
    /// fails throws. Any code can call it : a migration script, a custom API, a scheduler, code sent from the API
    /// Testing page.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn apply_recorded_changes(&self, data: ApplyRecordedChanges) -> Result<ApiResponse<Vec<RecordedChangeResult>>, Errors> {
        self.link.full("system.applyRecordedChanges", vec![data.into()]).map(|value| ApiResponse::of(value, |value| read::into_list(value, RecordedChangeResult::of)))
    }

    /// Takes a lock shared by every run of your code, on every server and in every runner : one run at a time does
    /// what it guards (or `maxHolders` runs). Give a name, or `{ name, ttlSeconds, waitSeconds, tries,
    /// retryDelayMs, maxHolders }`. While others hold it the answer is `acquired: false` at once, unless the call
    /// waits for it. The lock frees itself after ttlSeconds (60 by default) : a run which crashes never blocks the
    /// others. Code only : no system API answers it over HTTP.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_lock(&self, data: GetLock) -> Result<ApiResponse<Lock>, Errors> {
        self.link.full("system.getLock", vec![data.into()]).map(|value| ApiResponse::of(value, Lock::of))
    }

    /// Releases a lock getLock gave you : a run which waits for it gets it at once. `true` when your code held it
    /// until now, `false` when its hold had ended (its ttlSeconds were over : others may have held it meanwhile).
    /// Give the lock, or its token ; a lock which was not taken releases nothing (`false`). Code only, as getLock.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn release_lock(&self, token: &str) -> Result<ApiResponse<bool>, Errors> {
        self.link.full("system.releaseLock", vec![Value::from(token)]).map(|value| ApiResponse::of(value, read::into_flag))
    }

    /// Whether what a caller sent was signed with a secret only you two know : the webhooks of Stripe, GitHub,
    /// Shopify. The comparison takes as long for a wrong signature as for a right one, so nobody finds the right
    /// one by its time. `true` or `false`, never an error for a wrong signature. Without `payload` the `signature`
    /// is compared with the secret itself : a shared key. Code only : no system API answers it over HTTP.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn verify_signature(&self, data: VerifySignature) -> Result<ApiResponse<bool>, Errors> {
        self.link.full("system.verifySignature", vec![data.into()]).map(|value| ApiResponse::of(value, read::into_flag))
    }

    /// Emits an event of your account : its listeners run with `eventData` (their `g.req.eventData`), every one of
    /// them or only the ones named in `executeListeners`. Returns the event with `outputArr`, what each listener
    /// returned.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn emit_event(&self, event_name: &str, event_data: impl Into<Value>, execute_listeners: &[&str]) -> Result<ApiResponse<EmittedEvent>, Errors> {
        self.link.full("system.emitEvent", read::given(vec![Value::from(event_name), event_data.into(), read::listed(execute_listeners)])).map(|value| ApiResponse::of(value, EmittedEvent::of))
    }

    /// Sends `eventData` to the clients subscribed to this WebSocket event of your account. Returns how many
    /// subscriptions it reached.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn emit_event_ws(&self, event_name: &str, event_data: impl Into<Value>) -> Result<ApiResponse<i64>, Errors> {
        self.link.full("system.emitEventWS", read::given(vec![Value::from(event_name), event_data.into()])).map(|value| ApiResponse::of(value, read::into_whole))
    }

    /// Runs the schema of a table on `data` without writing anything : the errors a save would give (`sendingTo:
    /// 'UPDATE'` : an update by id, only the fields present are checked). `[]` when the data is fine ; an array of
    /// data gives one list per object.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn is_valid_data_for_table(&self, data: IsValidDataForTable) -> Result<ApiResponse<Vec<ResponseError>>, Errors> {
        self.link.full("system.isValidDataForTable", vec![data.into()]).map(|value| ApiResponse::of(value, |value| read::into_list(value, ResponseError::of)))
    }

    /// Several checks : one list of errors per item, in the same order.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn is_valid_data_for_tables(&self, data: Vec<IsValidDataForTable>) -> Result<ApiResponse<Vec<Vec<ResponseError>>>, Errors> {
        self.link.full("system.isValidDataForTable", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| ApiResponse::of(value, |value| read::into_list(value, |value| read::into_list(value, ResponseError::of))))
    }

    /// Checks `data` against the body (`type: 'BODY'`) or query params (`'QUERY_PARAMS'`) schema of a custom API,
    /// without calling it. `[]` when fine.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn is_valid_data_for_custom_api(&self, data: IsValidDataForCustomAPI) -> Result<ApiResponse<Vec<ResponseError>>, Errors> {
        self.link.full("system.isValidDataForCustomAPI", vec![data.into()]).map(|value| ApiResponse::of(value, |value| read::into_list(value, ResponseError::of)))
    }

    /// Several checks : one list of errors per item, in the same order.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn is_valid_data_for_custom_apis(&self, data: Vec<IsValidDataForCustomAPI>) -> Result<ApiResponse<Vec<Vec<ResponseError>>>, Errors> {
        self.link.full("system.isValidDataForCustomAPI", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| ApiResponse::of(value, |value| read::into_list(value, |value| read::into_list(value, ResponseError::of))))
    }

    /// Opens a connection with this connection string and closes it : `{ success: true, data: true }` when the
    /// database answers, else `{ success: false, data: false, error }`. An array gives an array.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn is_valid_connection_string(&self, data: IsValidConnectionString) -> Result<ApiResponse<Checked>, Errors> {
        self.link.full("system.isValidConnectionString", vec![data.into()]).map(|value| ApiResponse::of(value, Checked::of))
    }

    /// isValidConnectionString for several connection strings : one answer per item, in the same order.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn is_valid_connection_strings(&self, data: Vec<IsValidConnectionString>) -> Result<ApiResponse<Vec<Checked>>, Errors> {
        self.link.full("system.isValidConnectionString", vec![Value::Array(data.into_iter().map(Into::into).collect())]).map(|value| ApiResponse::of(value, |value| read::into_list(value, Checked::of)))
    }
}

impl crate::am::Cache {
    /// The value of a key, a string (an object you stored is its text of JSON), `null` when it is not there.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_key(&self, name: &str) -> Result<Option<String>, Errors> {
        self.link.call("cache.getKey", vec![Value::from(name)]).map(read::into_text_or_none)
    }

    /// The values of several keys, in the same order : nothing for a key which is not there.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn get_keys(&self, names: &[&str]) -> Result<Vec<Value>, Errors> {
        self.link.call("cache.getKey", vec![Value::from(names)]).map(read::into_values)
    }

    /// Writes a key : the value is a string (an object as its text of JSON), `ttlSeconds` the seconds before it
    /// expires. Returns the answer of Redis.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn set_key(&self, name: &str, value: &str, ttl_seconds: Option<i64>) -> Result<Value, Errors> {
        self.link.call("cache.setKey", read::given(vec![Value::from(name), Value::from(value), ttl_seconds.map_or(Value::Null, Value::from)]))
    }

    /// Writes several keys : each with its `key`, its `value`, its `ttl` in seconds, and `NX` (only when the key
    /// does not exist yet) together with a ttl.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn set_keys(&self, items: Vec<SetKey>) -> Result<Value, Errors> {
        self.link.call("cache.setKey", vec![Value::Array(items.into_iter().map(Into::into).collect())])
    }

    /// Removes keys. No wildcards. Returns true.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn remove_key(&self, name: &str) -> Result<bool, Errors> {
        self.link.call("cache.removeKey", vec![Value::from(name)]).map(read::into_flag)
    }

    /// Removes several keys. No wildcards. Gives true.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn remove_keys(&self, names: &[&str]) -> Result<bool, Errors> {
        self.link.call("cache.removeKey", vec![Value::from(names)]).map(read::into_flag)
    }

    /// Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance (no
    /// database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn reset_cache_db(&self, params: ResetCacheDB) -> Result<i64, Errors> {
        self.link.call("cache.resetCacheDB", vec![params.into()]).map(read::into_whole)
    }

    /// resetCacheDB for several tables : how many answers were removed for each, in the same order.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn reset_cache_dbs(&self, params: Vec<ResetCacheDB>) -> Result<Vec<i64>, Errors> {
        self.link.call("cache.resetCacheDB", vec![Value::Array(params.into_iter().map(Into::into).collect())]).map(|value| read::into_list(value, read::into_whole))
    }

    /// Removes the cached answers of a custom API, by the name of its settings. Returns how many were removed, -1
    /// for an unknown name.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn reset_cache_custom_apis(&self, name: &str) -> Result<i64, Errors> {
        self.link.call("cache.resetCacheCustomApis", vec![Value::from(name)]).map(read::into_whole)
    }

    /// Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an unknown
    /// name.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn reset_cache_system_apis(&self, name: &str) -> Result<i64, Errors> {
        self.link.call("cache.resetCacheSystemApis", vec![Value::from(name)]).map(read::into_whole)
    }
}

impl crate::am::CacheFull {
    /// The value of a key, a string (an object you stored is its text of JSON), `null` when it is not there.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_key(&self, name: &str) -> Result<ApiResponse<Option<String>>, Errors> {
        self.link.full("cache.getKey", vec![Value::from(name)]).map(|value| ApiResponse::of(value, read::into_text_or_none))
    }

    /// The values of several keys, in the same order : nothing for a key which is not there.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn get_keys(&self, names: &[&str]) -> Result<ApiResponse<Vec<Value>>, Errors> {
        self.link.full("cache.getKey", vec![Value::from(names)]).map(|value| ApiResponse::of(value, read::into_values))
    }

    /// Writes a key : the value is a string (an object as its text of JSON), `ttlSeconds` the seconds before it
    /// expires. Returns the answer of Redis.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn set_key(&self, name: &str, value: &str, ttl_seconds: Option<i64>) -> Result<ApiResponse<Value>, Errors> {
        self.link.full("cache.setKey", read::given(vec![Value::from(name), Value::from(value), ttl_seconds.map_or(Value::Null, Value::from)])).map(|value| ApiResponse::of(value, std::convert::identity))
    }

    /// Removes keys. No wildcards. Returns true.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn remove_key(&self, name: &str) -> Result<ApiResponse<bool>, Errors> {
        self.link.full("cache.removeKey", vec![Value::from(name)]).map(|value| ApiResponse::of(value, read::into_flag))
    }

    /// Removes several keys. No wildcards. Gives true.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn remove_keys(&self, names: &[&str]) -> Result<ApiResponse<bool>, Errors> {
        self.link.full("cache.removeKey", vec![Value::from(names)]).map(|value| ApiResponse::of(value, read::into_flag))
    }

    /// Removes the cached answers of the APIs of a table, of a database (no collection) or of an instance (no
    /// database). Returns how many were removed, -1 for an unknown instance ; an array gives an array.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn reset_cache_db(&self, params: ResetCacheDB) -> Result<ApiResponse<i64>, Errors> {
        self.link.full("cache.resetCacheDB", vec![params.into()]).map(|value| ApiResponse::of(value, read::into_whole))
    }

    /// resetCacheDB for several tables : how many answers were removed for each, in the same order.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn reset_cache_dbs(&self, params: Vec<ResetCacheDB>) -> Result<ApiResponse<Vec<i64>>, Errors> {
        self.link.full("cache.resetCacheDB", vec![Value::Array(params.into_iter().map(Into::into).collect())]).map(|value| ApiResponse::of(value, |value| read::into_list(value, read::into_whole)))
    }

    /// Removes the cached answers of a custom API, by the name of its settings. Returns how many were removed, -1
    /// for an unknown name.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn reset_cache_custom_apis(&self, name: &str) -> Result<ApiResponse<i64>, Errors> {
        self.link.full("cache.resetCacheCustomApis", vec![Value::from(name)]).map(|value| ApiResponse::of(value, read::into_whole))
    }

    /// Removes the cached answers of a system API, by its name. Returns how many were removed, -1 for an unknown
    /// name.
    ///
    /// Gives the whole answer : `success`, `status_code`, `data`, `errors`… The errors of the API are in it : they
    /// are no `Err`.
    ///
    /// # Errors
    ///
    /// What keeps the call from being made : the errors of the API itself are in what is answered.
    pub fn reset_cache_system_apis(&self, name: &str) -> Result<ApiResponse<i64>, Errors> {
        self.link.full("cache.resetCacheSystemApis", vec![Value::from(name)]).map(|value| ApiResponse::of(value, read::into_whole))
    }
}

impl crate::am::Tests {
    /// Runs a custom API of this account here, in the process of the test, with the mocks of the test in effect for
    /// every `g.sys` call the API makes. Returns what the API returned. The errors it throws are thrown here. The
    /// pre and post hooks of the API are not run : this is the code of the API alone. With `getFullResponse` true :
    /// `{ data, statusCode, headers, logs, warnings, shared }`.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn run_custom_api(&self, options: RunCustomApi) -> Result<Value, Errors> {
        self.link.call("test.runCustomApi", vec![options.into()])
    }

    /// runCustomApi with the whole answer of the API : its `data`, `statusCode`, `headers`, `logs`, `warnings` and
    /// `shared`.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn run_custom_api_full(&self, options: RunCustomApi) -> Result<RunCustomApiResponse, Errors> {
        self.link.call("test.runCustomApi", vec![options.into(), Value::Bool(true)]).map(RunCustomApiResponse::of)
    }

    /// Adds one or more mocks for the rest of the small test. They win over the mocks of the test case document. A
    /// mock answers with a value, with errors (`error`), or with a function of the arguments of the call, as many
    /// times as it says (`times`).
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn mock(&self, mock: Mock) -> Result<(), Errors> {
        self.link.call("test.mock", vec![mock.into()]).map(|_| ())
    }

    /// Adds several mocks for the rest of the small test.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn mocks(&self, mocks: Vec<Mock>) -> Result<(), Errors> {
        self.link.call("test.mock", vec![Value::Array(mocks.into_iter().map(Into::into).collect())]).map(|_| ())
    }

    /// Removes the mocks of `method` for the rest of the small test, or every mock when no method is given.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn clear_mocks(&self, method: Option<&str>) -> Result<(), Errors> {
        self.link.call("test.clearMocks", read::given(vec![method.map_or(Value::Null, Value::from)])).map(|_| ())
    }

    /// The calls the mocks answered so far in this small test, optionally only those of `method`.
    ///
    /// # Errors
    ///
    /// The errors the API answers with.
    pub fn calls(&self, method: Option<&str>) -> Result<Vec<MockCall>, Errors> {
        self.link.call("test.calls", read::given(vec![method.map_or(Value::Null, Value::from)])).map(|value| read::into_list(value, MockCall::of))
    }
}
