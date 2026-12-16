//! What the database holds, as PostgREST keeps it in its schema cache : the tables and views of the exposed schemas,
//! their columns, keys and relationships, the functions, the enums. Read with one statement ([`CATALOG`]), whose answer
//! is one JSON document ([`SchemaCache::from_catalog`]).
//!
//! Relationships are made as PostgREST makes them : a foreign key is many-to-one from its table, one-to-many from the
//! table it references, one-to-one when its columns are unique ; a table whose primary key holds the columns of two
//! foreign keys joins their tables many-to-many. A view takes the relationships of the base columns it shows unchanged
//! (`resorigtbl`, `resorigcol` of its rule). A function of a row of a table which gives rows of another one is a
//! relationship too (a computed one).
//!
//! The settings of the roles come with it : the time limits Supabase gives `anon` and `authenticated`, and what a project
//! sets for PostgREST in its database (`ALTER ROLE authenticator SET pgrst.db_aggregates_enabled = 'true'`).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use super::error::ApiError;

/// The statement which reads the catalog : one JSON text, `$1` the exposed schemas (a text array).
pub const CATALOG: &str = r"
WITH schemas AS (SELECT unnest($1::text[]) AS name),
rels AS (
  SELECT c.oid, n.nspname AS schema, c.relname AS name, c.relkind::text AS kind, c.relrowsecurity AS rls,
         obj_description(c.oid, 'pg_class') AS comment,
         CASE WHEN c.relkind IN ('r', 'p') THEN 28 ELSE pg_relation_is_updatable(c.oid::regclass, true) END AS updatable
  FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE c.relkind IN ('r', 'v', 'm', 'f', 'p') AND n.nspname IN (SELECT name FROM schemas)
)
SELECT json_build_object(
  'tables', (SELECT coalesce(json_agg(json_build_object(
      'oid', r.oid::int8, 'schema', r.schema, 'name', r.name, 'kind', r.kind, 'rls', r.rls, 'comment', r.comment,
      'updatable', r.updatable) ORDER BY r.schema, r.name), '[]') FROM rels r),
  'columns', (SELECT coalesce(json_agg(json_build_object(
      'table', a.attrelid::int8, 'name', a.attname, 'position', a.attnum,
      'data_type', format_type(a.atttypid, a.atttypmod), 'type', a.atttypid::int8,
      'not_null', a.attnotnull, 'default', pg_get_expr(d.adbin, d.adrelid),
      'identity', a.attidentity::text, 'generated', a.attgenerated::text,
      'comment', col_description(a.attrelid, a.attnum)) ORDER BY a.attrelid, a.attnum), '[]')
    FROM pg_attribute a JOIN rels r ON r.oid = a.attrelid
    LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
    WHERE a.attnum > 0 AND NOT a.attisdropped),
  'constraints', (SELECT coalesce(json_agg(json_build_object(
      'table', con.conrelid::int8, 'name', con.conname, 'kind', con.contype::text,
      'columns', (SELECT json_agg(a.attname ORDER BY k.o) FROM unnest(con.conkey) WITH ORDINALITY k(n, o)
                  JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.n),
      'foreign_table', CASE WHEN con.contype = 'f' THEN con.confrelid::int8 END,
      'foreign_columns', (SELECT json_agg(a.attname ORDER BY k.o) FROM unnest(con.confkey) WITH ORDINALITY k(n, o)
                  JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.n)) ORDER BY con.conname), '[]')
    FROM pg_constraint con JOIN rels r ON r.oid = con.conrelid
    WHERE con.contype IN ('p', 'u', 'f')),
  'views', (SELECT coalesce(json_agg(json_build_object('view', rw.ev_class::int8, 'rule', rw.ev_action::text)), '[]')
    FROM pg_rewrite rw JOIN rels r ON r.oid = rw.ev_class WHERE r.kind IN ('v', 'm') AND rw.rulename = '_RETURN'),
  'functions', (SELECT coalesce(json_agg(json_build_object(
      'oid', p.oid::int8, 'schema', n.nspname, 'name', p.proname,
      'arg_names', coalesce(to_json(p.proargnames), '[]'::json),
      'arg_modes', coalesce(to_json(p.proargmodes::text[]), '[]'::json),
      'arg_types', (SELECT coalesce(json_agg(t::int8 ORDER BY o), '[]') FROM unnest(coalesce(p.proallargtypes, p.proargtypes::oid[])) WITH ORDINALITY u(t, o)),
      'input_count', p.pronargs, 'default_count', p.pronargdefaults,
      'variadic', p.provariadic <> 0,
      'returns', p.prorettype::int8, 'returns_set', p.proretset,
      'volatility', p.provolatile::text, 'rows', p.prorows, 'comment', obj_description(p.oid, 'pg_proc')) ORDER BY n.nspname, p.proname, p.oid), '[]')
    FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
    WHERE p.prokind = 'f' AND n.nspname IN (SELECT name FROM schemas)),
  'types', (SELECT coalesce(json_agg(json_build_object(
      'oid', t.oid::int8, 'schema', tn.nspname, 'name', t.typname, 'kind', t.typtype::text, 'category', t.typcategory::text,
      'element', CASE WHEN t.typcategory = 'A' THEN t.typelem::int8 END, 'relation', nullif(t.typrelid, 0)::int8,
      'base', nullif(t.typbasetype, 0)::int8, 'formatted', format_type(t.oid, NULL),
      'relation_kind', (SELECT c.relkind::text FROM pg_class c WHERE c.oid = t.typrelid),
      'labels', CASE WHEN t.typtype = 'e' THEN (SELECT json_agg(e.enumlabel ORDER BY e.enumsortorder) FROM pg_enum e WHERE e.enumtypid = t.oid) END,
      'attributes', CASE WHEN t.typtype = 'c' THEN (SELECT json_agg(json_build_object('name', a.attname, 'type', a.atttypid::int8) ORDER BY a.attnum)
                    FROM pg_attribute a WHERE a.attrelid = t.typrelid AND a.attnum > 0 AND NOT a.attisdropped) END)), '[]')
    FROM pg_type t JOIN pg_namespace tn ON tn.oid = t.typnamespace
    WHERE t.oid IN (
      SELECT a.atttypid FROM pg_attribute a JOIN rels r ON r.oid = a.attrelid WHERE a.attnum > 0
      UNION SELECT p.prorettype FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname IN (SELECT name FROM schemas)
      UNION SELECT unnest(coalesce(p.proallargtypes, p.proargtypes::oid[])) FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname IN (SELECT name FROM schemas)
      UNION SELECT t2.oid FROM pg_type t2 JOIN pg_namespace n2 ON n2.oid = t2.typnamespace
        WHERE n2.nspname IN (SELECT name FROM schemas) AND (t2.typtype = 'e' OR (t2.typtype = 'c' AND (SELECT c.relkind FROM pg_class c WHERE c.oid = t2.typrelid) = 'c'))
    ) OR t.oid IN (
      SELECT t3.typelem FROM pg_type t3 WHERE t3.oid IN (SELECT a.atttypid FROM pg_attribute a JOIN rels r ON r.oid = a.attrelid WHERE a.attnum > 0)
    ) OR t.oid IN (
      SELECT a.atttypid FROM pg_attribute a JOIN pg_type t4 ON t4.typrelid = a.attrelid JOIN pg_namespace n4 ON n4.oid = t4.typnamespace
      WHERE (n4.nspname IN (SELECT name FROM schemas)
             OR t4.oid IN (SELECT p.prorettype FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE n.nspname IN (SELECT name FROM schemas)))
        AND t4.typtype = 'c' AND a.attnum > 0)
  ),
  'settings', (SELECT coalesce(json_agg(json_build_object(
      'role', r.rolname, 'name', split_part(c.setting, '=', 1), 'value', substr(c.setting, strpos(c.setting, '=') + 1),
      'user', EXISTS (SELECT 1 FROM pg_settings ps WHERE ps.name = split_part(c.setting, '=', 1) AND ps.context = 'user'))
      ORDER BY s.setdatabase, c.at), '[]')
    FROM pg_db_role_setting s JOIN pg_roles r ON r.oid = s.setrole, unnest(s.setconfig) WITH ORDINALITY c(setting, at)
    WHERE s.setdatabase IN (0, (SELECT d.oid FROM pg_database d WHERE d.datname = current_database())))
)::text AS catalog
";

/// What a relation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A table (`r`, `p` : partitioned).
    Table,
    /// A view (`v`).
    View,
    /// A materialized view (`m`).
    MaterializedView,
    /// A foreign table (`f`).
    ForeignTable,
}

impl Kind {
    /// Whether it is a view of either kind.
    #[must_use]
    pub const fn is_view(self) -> bool {
        matches!(self, Self::View | Self::MaterializedView)
    }
}

/// How a column is made when a row is written without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generated {
    /// It is not : its default, or null.
    No,
    /// `generated always as (…) stored` : it can not be written.
    Stored,
    /// `generated always as identity` : it can not be written.
    IdentityAlways,
    /// `generated by default as identity`.
    IdentityByDefault,
}

/// A column of a table or a view.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    /// Its name.
    pub name: String,
    /// Its number in the table (`attnum`).
    pub position: i64,
    /// Its type as PostgreSQL writes it : `text`, `bigint`, `text[]`, `task_status`.
    pub data_type: String,
    /// The id of its type.
    pub type_oid: i64,
    /// Whether null is refused.
    pub not_null: bool,
    /// Its default, as an expression.
    pub default: Option<String>,
    /// Whether and how it is generated.
    pub generated: Generated,
    /// Its comment.
    pub comment: Option<String>,
    /// For a column of a view : the column of a table it shows unchanged.
    pub origin: Option<(i64, String)>,
}

/// A table, a view, a materialized view or a foreign table of an exposed schema.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    /// Its id.
    pub oid: i64,
    /// Its schema.
    pub schema: String,
    /// Its name.
    pub name: String,
    /// What it is.
    pub kind: Kind,
    /// Whether row level security is on.
    pub rls: bool,
    /// Its comment.
    pub comment: Option<String>,
    /// Whether rows can be inserted (a table, or a view PostgreSQL can write through).
    pub insertable: bool,
    /// Whether rows can be updated.
    pub updatable: bool,
    /// Whether rows can be deleted.
    pub deletable: bool,
    /// Its columns, in their order.
    pub columns: Vec<Column>,
    /// The columns of its primary key.
    pub primary_key: Vec<String>,
    /// The column sets of its unique constraints, the primary key first.
    pub uniques: Vec<Vec<String>>,
}

impl Table {
    /// A column by its name.
    #[must_use]
    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|column| column.name == name)
    }
}

/// How the rows of two tables relate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cardinality {
    /// Many rows of the table to one of the foreign table : the table holds the foreign key.
    ManyToOne,
    /// One row of the table to many of the foreign table : the foreign table holds the foreign key.
    OneToMany,
    /// One to one : the columns of the foreign key are unique. `holds` : the table holds the foreign key.
    OneToOne {
        /// The table holds the foreign key.
        holds: bool,
    },
    /// Through a junction table.
    ManyToMany(Junction),
    /// By a function which takes a row of the table and gives rows of the foreign one.
    Computed {
        /// The function : its schema, its name.
        function: (String, String),
        /// It gives one row at most (it returns no set, or says `ROWS 1`).
        one: bool,
    },
}

/// The table between two tables of a many-to-many relationship.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Junction {
    /// Its schema.
    pub schema: String,
    /// Its name.
    pub name: String,
    /// The foreign key from it to the table.
    pub constraint_source: String,
    /// The foreign key from it to the foreign table.
    pub constraint_target: String,
    /// Pairs (column of the table, column of the junction).
    pub columns_source: Vec<(String, String)>,
    /// Pairs (column of the foreign table, column of the junction).
    pub columns_target: Vec<(String, String)>,
}

/// A relationship between a table (or a view) and another one, seen from the table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationship {
    /// The table it starts from.
    pub table: (String, String),
    /// The table it reaches.
    pub foreign_table: (String, String),
    /// The name of its foreign key (of the source side for many-to-many).
    pub constraint: String,
    /// Pairs (column of the table, column of the foreign table). Empty for many-to-many.
    pub columns: Vec<(String, String)>,
    /// How the rows relate.
    pub cardinality: Cardinality,
}

impl Relationship {
    /// Whether one row of the table has at most one row of the foreign table.
    #[must_use]
    pub const fn is_to_one(&self) -> bool {
        matches!(
            self.cardinality,
            Cardinality::ManyToOne | Cardinality::OneToOne { .. } | Cardinality::Computed { one: true, .. }
        )
    }

    /// How PostgREST names its kind.
    #[must_use]
    pub const fn cardinality_name(&self) -> &'static str {
        match self.cardinality {
            Cardinality::ManyToOne | Cardinality::Computed { one: true, .. } => "many-to-one",
            Cardinality::OneToMany | Cardinality::Computed { one: false, .. } => "one-to-many",
            Cardinality::OneToOne { .. } => "one-to-one",
            Cardinality::ManyToMany(_) => "many-to-many",
        }
    }

    /// What PostgREST says of it in the details of `PGRST201`.
    #[must_use]
    pub fn described(&self) -> Value {
        let list = |columns: Vec<&str>| format!("({})", columns.join(", "));
        let relationship = match &self.cardinality {
            Cardinality::ManyToMany(junction) => format!(
                "{} using {}{} and {}{}",
                junction.name,
                junction.constraint_source,
                list(junction.columns_source.iter().map(|(_, own)| own.as_str()).collect()),
                junction.constraint_target,
                list(junction.columns_target.iter().map(|(_, own)| own.as_str()).collect())
            ),
            _ => format!(
                "{} using {}{} and {}{}",
                self.constraint,
                self.table.1,
                list(self.columns.iter().map(|(own, _)| own.as_str()).collect()),
                self.foreign_table.1,
                list(self.columns.iter().map(|(_, foreign)| foreign.as_str()).collect())
            ),
        };
        serde_json::json!({
            "cardinality": self.cardinality_name(),
            "embedding": format!("{} with {}", self.table.1, self.foreign_table.1),
            "relationship": relationship,
        })
    }

    /// The name which picks it among several : its foreign key, or its junction table.
    #[must_use]
    pub fn hint_name(&self) -> &str {
        match &self.cardinality {
            Cardinality::ManyToMany(junction) => &junction.name,
            _ => &self.constraint,
        }
    }
}

/// An argument of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Argument {
    /// Its name : empty when it has none.
    pub name: String,
    /// The id of its type.
    pub type_oid: i64,
    /// Whether it may be left out (it has a default).
    pub has_default: bool,
    /// `variadic`.
    pub variadic: bool,
}

/// What a function gives back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Returns {
    /// Nothing (`void`).
    Void,
    /// One value, or a set of values (`setof text`), of a type.
    Scalar {
        /// The id of the type.
        type_oid: i64,
        /// `setof`.
        set: bool,
    },
    /// Rows of a table, a view or a composite type.
    Rows {
        /// The relation the rows are of (its schema and name).
        relation: (String, String),
        /// The id of its type.
        type_oid: i64,
        /// `setof`.
        set: bool,
    },
    /// `record`, `trigger`, `event_trigger` and other pseudo types.
    Other(i64),
}

/// A function of an exposed schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// Its id.
    pub oid: i64,
    /// Its schema.
    pub schema: String,
    /// Its name.
    pub name: String,
    /// Its input arguments, in order.
    pub arguments: Vec<Argument>,
    /// What it gives back.
    pub returns: Returns,
    /// `i`mmutable, `s`table or `v`olatile.
    pub volatility: char,
    /// Its comment.
    pub comment: Option<String>,
}

impl Function {
    /// Whether it may be called by `GET` (it changes nothing).
    #[must_use]
    pub const fn is_stable(&self) -> bool {
        matches!(self.volatility, 'i' | 's')
    }
}

/// A type the catalog read : its name, its kind, the type of its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Type {
    /// Its id.
    pub oid: i64,
    /// Its schema.
    pub schema: String,
    /// Its name (`int4`, `_text`, `task_status`).
    pub name: String,
    /// `b`ase, `c`omposite, `d`omain, `e`num, `p`seudo, `r`ange, `m`ultirange.
    pub kind: char,
    /// The category (`A` : an array).
    pub category: char,
    /// The type of the items of an array.
    pub element: Option<i64>,
    /// The relation of a composite type.
    pub relation: Option<i64>,
    /// The kind of that relation (`c` : a type made by `create type … as (…)`).
    pub relation_kind: Option<char>,
    /// The type a domain is made of.
    pub base: Option<i64>,
    /// As `format_type` writes it.
    pub formatted: String,
    /// The labels of an enum.
    pub labels: Vec<String>,
    /// The attributes of a composite type : (name, type id).
    pub attributes: Vec<(String, i64)>,
}

/// What the database holds, for the exposed schemas.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SchemaCache {
    /// The exposed schemas, in the order the settings give them : the first one is the default.
    pub schemas: Vec<String>,
    /// The tables and views.
    pub tables: Vec<Table>,
    /// The relationships of the foreign keys, from each side.
    pub relationships: Vec<Relationship>,
    /// The relationships functions make, by the name of the function. One wins over a foreign key its name names too.
    pub computed: Vec<Relationship>,
    /// The functions.
    pub functions: Vec<Function>,
    /// The types the tables and functions use, by their ids.
    pub types: BTreeMap<i64, Type>,
    /// The settings of the roles of the database.
    pub settings: Vec<RoleSetting>,
}

/// A setting of a role (`ALTER ROLE anon SET statement_timeout = '3s'`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RoleSetting {
    /// The role.
    pub role: String,
    /// The setting.
    pub name: String,
    /// Its value.
    pub value: String,
    /// Any role may set it for itself.
    pub user: bool,
}

/// The role PostgREST connects as : its settings are the ones of PostgREST (`pgrst.…`), and of every connection of it.
pub const AUTHENTICATOR: &str = "authenticator";
/// The settings of the connection of PostgREST every request runs under, whatever its role.
const LIMITS: [&str; 2] = ["statement_timeout", "lock_timeout"];

/// The catalog as [`CATALOG`] gives it.
#[derive(Debug, Deserialize)]
struct Catalog {
    tables: Vec<CatalogTable>,
    columns: Vec<CatalogColumn>,
    constraints: Vec<CatalogConstraint>,
    views: Vec<CatalogView>,
    functions: Vec<CatalogFunction>,
    types: Vec<CatalogType>,
    #[serde(default)]
    settings: Vec<RoleSetting>,
}

#[derive(Debug, Deserialize)]
struct CatalogTable {
    oid: i64,
    schema: String,
    name: String,
    kind: String,
    rls: bool,
    comment: Option<String>,
    updatable: i64,
}

#[derive(Debug, Deserialize)]
struct CatalogColumn {
    table: i64,
    name: String,
    position: i64,
    data_type: String,
    #[serde(rename = "type")]
    type_oid: i64,
    not_null: bool,
    default: Option<String>,
    identity: String,
    generated: String,
    comment: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CatalogConstraint {
    table: i64,
    name: String,
    kind: String,
    columns: Option<Vec<String>>,
    foreign_table: Option<i64>,
    foreign_columns: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
struct CatalogView {
    view: i64,
    rule: String,
}

#[derive(Debug, Deserialize)]
struct CatalogFunction {
    oid: i64,
    schema: String,
    name: String,
    arg_names: Vec<Option<String>>,
    arg_modes: Vec<String>,
    arg_types: Vec<i64>,
    input_count: i64,
    default_count: i64,
    variadic: bool,
    returns: i64,
    returns_set: bool,
    volatility: String,
    #[serde(default)]
    rows: f64,
    comment: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CatalogType {
    oid: i64,
    schema: String,
    name: String,
    kind: String,
    category: String,
    element: Option<i64>,
    relation: Option<i64>,
    relation_kind: Option<String>,
    base: Option<i64>,
    formatted: String,
    labels: Option<Vec<String>>,
    attributes: Option<Vec<CatalogAttribute>>,
}

#[derive(Debug, Deserialize)]
struct CatalogAttribute {
    name: String,
    #[serde(rename = "type")]
    type_oid: i64,
}

fn first_char(text: &str) -> char {
    text.chars().next().unwrap_or(' ')
}

impl SchemaCache {
    /// The cache from the answer of [`CATALOG`], for the exposed `schemas` (in their order).
    ///
    /// # Errors
    ///
    /// When the text is no catalog.
    pub fn from_catalog(text: &str, schemas: &[String]) -> Result<Self, String> {
        let catalog: Catalog =
            serde_json::from_str(text).map_err(|error| format!("the catalog can not be read : {error}"))?;
        let mut tables: Vec<Table> = catalog
            .tables
            .iter()
            .map(|table| Table {
                oid: table.oid,
                schema: table.schema.clone(),
                name: table.name.clone(),
                kind: match table.kind.as_str() {
                    "v" => Kind::View,
                    "m" => Kind::MaterializedView,
                    "f" => Kind::ForeignTable,
                    _ => Kind::Table,
                },
                rls: table.rls,
                comment: table.comment.clone(),
                // `pg_relation_is_updatable` : 8 insert, 4 update, 16 delete.
                insertable: table.updatable & 8 == 8,
                updatable: table.updatable & 4 == 4,
                deletable: table.updatable & 16 == 16,
                columns: Vec::new(),
                primary_key: Vec::new(),
                uniques: Vec::new(),
            })
            .collect();
        let at_of: BTreeMap<i64, usize> = tables.iter().enumerate().map(|(at, table)| (table.oid, at)).collect();
        for column in catalog.columns {
            let Some(at) = at_of.get(&column.table) else { continue };
            tables[*at].columns.push(Column {
                name: column.name,
                position: column.position,
                data_type: column.data_type,
                type_oid: column.type_oid,
                not_null: column.not_null,
                default: column.default,
                generated: match (column.identity.as_str(), column.generated.as_str()) {
                    ("a", _) => Generated::IdentityAlways,
                    ("d", _) => Generated::IdentityByDefault,
                    (_, "s" | "v") => Generated::Stored,
                    _ => Generated::No,
                },
                comment: column.comment,
                origin: None,
            });
        }
        // The columns of the views which show a column of a table unchanged.
        for view in &catalog.views {
            let Some(at) = at_of.get(&view.view) else { continue };
            for (name, origin_table, origin_column) in view_origins(&view.rule) {
                let found = at_of.get(&origin_table).and_then(|origin| {
                    tables[*origin]
                        .columns
                        .iter()
                        .find(|column| column.position == origin_column)
                        .map(|column| column.name.clone())
                });
                if let (Some(origin_name), Some(column)) =
                    (found, tables[*at].columns.iter_mut().find(|column| column.name == name))
                {
                    column.origin = Some((origin_table, origin_name));
                }
            }
        }
        let mut foreign_keys: Vec<ForeignKey> = Vec::new();
        for constraint in &catalog.constraints {
            let Some(at) = at_of.get(&constraint.table) else { continue };
            let columns = constraint.columns.clone().unwrap_or_default();
            match constraint.kind.as_str() {
                "p" => {
                    tables[*at].primary_key.clone_from(&columns);
                    tables[*at].uniques.insert(0, columns);
                }
                "u" => tables[*at].uniques.push(columns),
                "f" => {
                    if let Some(foreign) = constraint.foreign_table {
                        foreign_keys.push((
                            constraint.table,
                            constraint.name.clone(),
                            columns,
                            foreign,
                            constraint.foreign_columns.clone().unwrap_or_default(),
                        ));
                    }
                }
                _ => {}
            }
        }
        let types: BTreeMap<i64, Type> = catalog
            .types
            .into_iter()
            .map(|found| {
                (
                    found.oid,
                    Type {
                        oid: found.oid,
                        schema: found.schema,
                        name: found.name,
                        kind: first_char(&found.kind),
                        category: first_char(&found.category),
                        element: found.element,
                        relation: found.relation,
                        relation_kind: found.relation_kind.as_deref().map(first_char),
                        base: found.base,
                        formatted: found.formatted,
                        labels: found.labels.unwrap_or_default(),
                        attributes: found
                            .attributes
                            .unwrap_or_default()
                            .into_iter()
                            .map(|attribute| (attribute.name, attribute.type_oid))
                            .collect(),
                    },
                )
            })
            .collect();
        let relation_of: BTreeMap<i64, (String, String)> =
            tables.iter().map(|table| (table.oid, (table.schema.clone(), table.name.clone()))).collect();
        // A function whose only argument is a row of a table, and which gives rows of a table.
        let row_of = |type_oid: i64| {
            types
                .get(&type_oid)
                .and_then(|found| found.relation)
                .and_then(|relation| relation_of.get(&relation))
                .cloned()
        };
        let computed = catalog
            .functions
            .iter()
            .filter(|function| function.input_count == 1)
            .filter_map(|function| {
                let table = row_of(*function.arg_types.first()?)?;
                let foreign_table = row_of(function.returns)?;
                Some(Relationship {
                    table,
                    foreign_table,
                    constraint: function.name.clone(),
                    columns: Vec::new(),
                    cardinality: Cardinality::Computed {
                        function: (function.schema.clone(), function.name.clone()),
                        one: !function.returns_set || (function.rows - 1.0).abs() < f64::EPSILON,
                    },
                })
            })
            .collect();
        let functions = catalog
            .functions
            .into_iter()
            .map(|function| {
                let input = usize::try_from(function.input_count).unwrap_or(0);
                let defaults = usize::try_from(function.default_count).unwrap_or(0);
                let mut arguments = Vec::new();
                for (at, type_oid) in function.arg_types.iter().enumerate() {
                    let mode = function.arg_modes.get(at).map_or("i", String::as_str);
                    if !matches!(mode, "i" | "b" | "v") {
                        continue;
                    }
                    arguments.push(Argument {
                        name: function.arg_names.get(at).cloned().flatten().unwrap_or_default(),
                        type_oid: *type_oid,
                        has_default: false,
                        variadic: mode == "v",
                    });
                }
                // The last `pronargdefaults` input arguments have a default.
                let first_default = input.saturating_sub(defaults);
                for (at, argument) in arguments.iter_mut().enumerate() {
                    argument.has_default = at >= first_default && defaults > 0;
                }
                let returned = types.get(&function.returns);
                let returns = match returned {
                    Some(found) if found.name == "void" => Returns::Void,
                    Some(found) if found.kind == 'c' => {
                        let relation = found
                            .relation
                            .and_then(|relation| relation_of.get(&relation).cloned())
                            .unwrap_or_else(|| (found.schema.clone(), found.name.clone()));
                        Returns::Rows { relation, type_oid: found.oid, set: function.returns_set }
                    }
                    Some(found) if found.kind == 'p' => Returns::Other(found.oid),
                    _ => Returns::Scalar { type_oid: function.returns, set: function.returns_set },
                };
                let _ = function.variadic;
                Function {
                    oid: function.oid,
                    schema: function.schema,
                    name: function.name,
                    arguments,
                    returns,
                    volatility: first_char(&function.volatility),
                    comment: function.comment,
                }
            })
            .collect();
        let mut cache = Self {
            schemas: schemas.to_vec(),
            tables,
            relationships: Vec::new(),
            computed,
            functions,
            types,
            settings: catalog.settings,
        };
        cache.relationships = relationships_of(&cache, &foreign_keys);
        Ok(cache)
    }

    /// A setting of PostgREST in the database (`ALTER ROLE authenticator SET pgrst.db_max_rows = '500'`), as the
    /// documentation of PostgREST names it (`db_max_rows`).
    #[must_use]
    pub fn postgrest_setting(&self, name: &str) -> Option<&str> {
        self.settings
            .iter()
            .rev()
            .find(|setting| setting.role == AUTHENTICATOR && setting.name.strip_prefix("pgrst.") == Some(name))
            .map(|setting| setting.value.as_str())
    }

    /// The settings a request runs under as a role, besides the role itself : the time limits of PostgREST's own
    /// connection, then what the database sets for the role (`anon` has 3 seconds on Supabase, `authenticated` 8).
    #[must_use]
    pub fn settings_of(&self, role: &str) -> Vec<(&str, &str)> {
        let limits = self
            .settings
            .iter()
            .filter(|setting| setting.role == AUTHENTICATOR && LIMITS.contains(&setting.name.as_str()));
        // What a request says itself, and what only starts a transaction, aside.
        let own = self.settings.iter().filter(|setting| {
            setting.role == role
                && setting.user
                && !matches!(setting.name.as_str(), "search_path" | "role")
                && !setting.name.starts_with("default_transaction_")
        });
        let mut found: Vec<(&str, &str)> = Vec::new();
        for setting in limits.chain(own) {
            match found.iter_mut().find(|(name, _)| *name == setting.name) {
                Some((_, value)) => *value = &setting.value,
                None => found.push((&setting.name, &setting.value)),
            }
        }
        found
    }

    /// The rows a function returns of a composite type which is no table of an exposed schema, as a relation : the
    /// attributes of the type as its columns, nothing to write. A type of a schema which is not exposed
    /// (`pgmq.message_record`, which the functions of Supabase Queues return), or one made by `create type … as (…)`.
    #[must_use]
    pub fn composite_table(&self, type_oid: i64) -> Option<Table> {
        let found = self.types.get(&type_oid).filter(|found| found.kind == 'c')?;
        let columns = found
            .attributes
            .iter()
            .enumerate()
            .map(|(at, (name, attribute_type))| Column {
                name: name.clone(),
                position: i64::try_from(at + 1).unwrap_or(0),
                data_type: self.formatted(*attribute_type),
                type_oid: *attribute_type,
                not_null: false,
                default: None,
                generated: Generated::No,
                comment: None,
                origin: None,
            })
            .collect();
        Some(Table {
            oid: found.relation.unwrap_or(0),
            schema: found.schema.clone(),
            name: found.name.clone(),
            kind: Kind::View,
            rls: false,
            comment: None,
            insertable: false,
            updatable: false,
            deletable: false,
            columns,
            primary_key: Vec::new(),
            uniques: Vec::new(),
        })
    }

    /// A table or view of a schema.
    #[must_use]
    pub fn table(&self, schema: &str, name: &str) -> Option<&Table> {
        self.tables.iter().find(|table| table.schema == schema && table.name == name)
    }

    /// The table or view of a request, or `PGRST205`.
    ///
    /// # Errors
    ///
    /// `PGRST205` when the schema has no such table.
    pub fn table_or_error(&self, schema: &str, name: &str) -> Result<&Table, ApiError> {
        self.table(schema, name).ok_or_else(|| ApiError::unknown_table(schema, name))
    }

    /// The relationships from a table of a schema.
    pub fn relationships_from<'a>(&'a self, schema: &str, table: &str) -> impl Iterator<Item = &'a Relationship> + 'a {
        let (schema, table) = (schema.to_owned(), table.to_owned());
        self.relationships.iter().filter(move |found| found.table.0 == schema && found.table.1 == table)
    }

    /// The relationship an embedded table names, from `origin` : by its name (a table or view of the same schema), or
    /// by the column or foreign key it names, picked by the hint when there are several. PostgREST's `findRel`.
    ///
    /// # Errors
    ///
    /// `PGRST200` when none is found, `PGRST201` when several are and nothing picks one.
    pub fn relationship(
        &self,
        schema: &str,
        origin: &str,
        target: &str,
        hint: Option<&str>,
    ) -> Result<&Relationship, ApiError> {
        if let Some(computed) = self
            .computed
            .iter()
            .find(|computed| computed.table.0 == schema && computed.table.1 == origin && computed.constraint == target)
        {
            return Ok(computed);
        }
        let matches_hint = |relationship: &Relationship| -> bool {
            let Some(hint) = hint else { return true };
            match &relationship.cardinality {
                Cardinality::ManyToMany(junction) => junction.name == hint,
                _ => {
                    relationship.constraint == hint
                        || (relationship.columns.len() == 1
                            && (relationship.columns[0].0 == hint || relationship.columns[0].1 == hint))
                }
            }
        };
        let found: Vec<&Relationship> = self
            .relationships_from(schema, origin)
            .filter(|relationship| {
                let by_table = relationship.foreign_table.1 == target;
                // `tasks?select=assignee_id(*)`, `tasks?select=tasks_assignee_id_fkey(*)` : a column or a foreign key of
                // a many-to-one relationship names it too.
                let by_column = !matches!(relationship.cardinality, Cardinality::ManyToMany(_))
                    && relationship.is_to_one()
                    && (relationship.constraint == target
                        || (relationship.columns.len() == 1 && relationship.columns[0].0 == target));
                (by_table || by_column) && matches_hint(relationship)
            })
            .collect();
        match found.as_slice() {
            [] => Err(ApiError::no_relationship(origin, target, schema, hint)),
            [only] => Ok(only),
            several => {
                // A table and a view of the same foreign key : the table wins only when nothing else differs.
                let details: Vec<Value> = several.iter().map(|relationship| relationship.described()).collect();
                let hints: Vec<String> =
                    several.iter().map(|relationship| format!("'{target}!{}'", relationship.hint_name())).collect();
                Err(ApiError::new(
                    300,
                    "PGRST201",
                    format!("Could not embed because more than one relationship was found for '{origin}' and '{target}'"),
                )
                .details(Value::Array(details))
                .hint(format!(
                    "Try changing '{target}' to one of the following: {}. Find the desired relationship in the 'details' key.",
                    hints.join(", ")
                )))
            }
        }
    }

    /// The functions of a schema with a name.
    pub fn functions_named<'a>(&'a self, schema: &str, name: &str) -> impl Iterator<Item = &'a Function> + 'a {
        let (schema, name) = (schema.to_owned(), name.to_owned());
        self.functions.iter().filter(move |function| function.schema == schema && function.name == name)
    }

    /// A type by its id.
    #[must_use]
    pub fn type_of(&self, oid: i64) -> Option<&Type> {
        self.types.get(&oid)
    }

    /// The text PostgreSQL writes a type as, for a column definition of `json_to_record`.
    #[must_use]
    pub fn formatted(&self, oid: i64) -> String {
        self.types.get(&oid).map_or_else(|| "text".to_owned(), |found| found.formatted.clone())
    }
}

/// The relationships of the foreign keys, from both sides, with the views which show their columns, and the
/// many-to-many ones through junction tables.
/// A foreign key as the catalog gives it : the table, its name, its columns, the table it references, their columns.
type ForeignKey = (i64, String, Vec<String>, i64, Vec<String>);

fn relationships_of(cache: &SchemaCache, foreign_keys: &[ForeignKey]) -> Vec<Relationship> {
    let by_oid: BTreeMap<i64, &Table> = cache.tables.iter().map(|table| (table.oid, table)).collect();
    let name_of = |table: &Table| (table.schema.clone(), table.name.clone());
    let mut found: Vec<Relationship> = Vec::new();
    // Each foreign key, then its views : a view which shows the columns of a side unchanged takes that side's place.
    for (table_oid, constraint, columns, foreign_oid, foreign_columns) in foreign_keys {
        let (Some(table), Some(foreign)) = (by_oid.get(table_oid), by_oid.get(foreign_oid)) else { continue };
        let pairs: Vec<(String, String)> = columns.iter().cloned().zip(foreign_columns.iter().cloned()).collect();
        let unique = table.uniques.iter().any(|unique| {
            let mut sorted_unique = unique.clone();
            sorted_unique.sort();
            let mut sorted_columns = columns.clone();
            sorted_columns.sort();
            sorted_unique == sorted_columns
        });
        // The sides : the table and the views of its columns, the foreign table and the views of its columns.
        let sources = sides(cache, table, columns);
        let targets = sides(cache, foreign, foreign_columns);
        for (source, source_columns) in &sources {
            for (target, target_columns) in &targets {
                // A view to a view is not a relationship PostgREST makes from a foreign key.
                if source.kind.is_view() && target.kind.is_view() {
                    continue;
                }
                let pairs: Vec<(String, String)> =
                    source_columns.iter().cloned().zip(target_columns.iter().cloned()).collect();
                found.push(Relationship {
                    table: name_of(source),
                    foreign_table: name_of(target),
                    constraint: constraint.clone(),
                    columns: pairs.clone(),
                    cardinality: if unique { Cardinality::OneToOne { holds: true } } else { Cardinality::ManyToOne },
                });
                found.push(Relationship {
                    table: name_of(target),
                    foreign_table: name_of(source),
                    constraint: constraint.clone(),
                    columns: pairs.iter().map(|(own, foreign)| (foreign.clone(), own.clone())).collect(),
                    cardinality: if unique { Cardinality::OneToOne { holds: false } } else { Cardinality::OneToMany },
                });
            }
        }
        let _ = pairs;
    }
    // Many-to-many : a table whose primary key holds the columns of two of its foreign keys.
    let many_to_one: Vec<Relationship> = found
        .iter()
        .filter(|relationship| {
            matches!(relationship.cardinality, Cardinality::ManyToOne | Cardinality::OneToOne { holds: true })
        })
        .cloned()
        .collect();
    for first in &many_to_one {
        for second in &many_to_one {
            if first.table != second.table || first.constraint == second.constraint {
                continue;
            }
            let Some(junction) = cache.table(&first.table.0, &first.table.1) else { continue };
            if junction.kind.is_view() {
                continue;
            }
            let held: Vec<&String> = first.columns.iter().chain(second.columns.iter()).map(|(own, _)| own).collect();
            if !held.iter().all(|column| junction.primary_key.contains(column)) {
                continue;
            }
            found.push(Relationship {
                table: first.foreign_table.clone(),
                foreign_table: second.foreign_table.clone(),
                constraint: first.constraint.clone(),
                columns: Vec::new(),
                cardinality: Cardinality::ManyToMany(Junction {
                    schema: junction.schema.clone(),
                    name: junction.name.clone(),
                    constraint_source: first.constraint.clone(),
                    constraint_target: second.constraint.clone(),
                    columns_source: first.columns.iter().map(|(own, foreign)| (foreign.clone(), own.clone())).collect(),
                    columns_target: second
                        .columns
                        .iter()
                        .map(|(own, foreign)| (foreign.clone(), own.clone()))
                        .collect(),
                }),
            });
        }
    }
    found.sort_by(|a, b| {
        (&a.table, &a.foreign_table, &a.constraint, a.cardinality_name()).cmp(&(
            &b.table,
            &b.foreign_table,
            &b.constraint,
            b.cardinality_name(),
        ))
    });
    found.dedup();
    found
}

/// A table with the columns of one side of a foreign key, and every view which shows all those columns unchanged
/// (with the names it shows them under).
fn sides<'a>(cache: &'a SchemaCache, table: &'a Table, columns: &[String]) -> Vec<(&'a Table, Vec<String>)> {
    let mut sides = vec![(table, columns.to_vec())];
    for view in cache.tables.iter().filter(|view| view.kind.is_view()) {
        let shown: Option<Vec<String>> = columns
            .iter()
            .map(|wanted| {
                view.columns
                    .iter()
                    .find(|column| {
                        column.origin.as_ref().is_some_and(|(oid, name)| *oid == table.oid && name == wanted)
                    })
                    .map(|column| column.name.clone())
            })
            .collect();
        if let Some(shown) = shown {
            sides.push((view, shown));
        }
    }
    sides
}

/// The columns of a view which show a column of a table unchanged, from the text of its rule (`pg_rewrite.ev_action`) :
/// (name, table id, column number) of each entry of the target list of the top query, as PostgreSQL wrote
/// `resorigtbl` and `resorigcol` for it.
#[must_use]
pub fn view_origins(rule: &str) -> Vec<(String, i64, i64)> {
    // The top query is the first `{QUERY` ; its `:targetList` is the one at depth 1 (inside its braces only).
    let Some(start) = rule.find("{QUERY") else { return Vec::new() };
    let bytes = rule.as_bytes();
    let mut depth = 0_i32;
    let mut at = start;
    let mut target_list = None;
    while at < bytes.len() {
        match bytes[at] {
            b'{' | b'(' => depth += 1,
            b'}' | b')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            b':' if depth == 1 && rule[at..].starts_with(":targetList ") => {
                target_list = Some(at + ":targetList ".len());
            }
            _ => {}
        }
        at += 1;
    }
    let Some(list_start) = target_list else { return Vec::new() };
    // The list itself : from its `(` to the `)` which closes it.
    let mut depth = 0_i32;
    let mut end = list_start;
    for (offset, byte) in bytes[list_start..].iter().enumerate() {
        match byte {
            b'{' | b'(' => depth += 1,
            b'}' | b')' => {
                depth -= 1;
                if depth == 0 {
                    end = list_start + offset + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let list = &rule[list_start..end];
    let mut origins = Vec::new();
    // Each entry at depth 1 of the list.
    let mut depth = 0_i32;
    let mut entry_start = None;
    for (offset, byte) in list.bytes().enumerate() {
        match byte {
            b'{' | b'(' => {
                depth += 1;
                if depth == 2 && list[offset..].starts_with("{TARGETENTRY") {
                    entry_start = Some(offset);
                }
            }
            b'}' | b')' => {
                if depth == 2
                    && let Some(begin) = entry_start.take()
                {
                    let entry = &list[begin..=offset];
                    let field = |name: &str| -> Option<&str> {
                        // The fields of the entry itself, after its expression : the last occurrence.
                        let found = entry.rfind(&format!(" :{name} "))?;
                        let rest = &entry[found + name.len() + 3..];
                        Some(rest.split([' ', '}']).next().unwrap_or_default())
                    };
                    let junk = field("resjunk") == Some("true");
                    if let (Some(name), Some(table), Some(column)) =
                        (field("resname"), field("resorigtbl"), field("resorigcol"))
                        && !junk
                        && let (Ok(table), Ok(column)) = (table.parse::<i64>(), column.parse::<i64>())
                        && table != 0
                    {
                        origins.push((unescape_node_text(name), table, column));
                    }
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    origins
}

/// A name as `outNode` writes it : backslashes before characters which would end it.
fn unescape_node_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            if let Some(next) = characters.next() {
                out.push(next);
            }
        } else {
            out.push(character);
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_origins_of_a_view_are_read_from_its_rule() {
        // The shape PostgreSQL 17 writes (trimmed) : a subquery in the range table has entries of its own, which are
        // not the view's.
        let rule = "({QUERY :commandType 1 :querySource 0 :canSetTag true :utilityStmt <> :resultRelation 0 :hasAggs false \
             :rtable ({RANGETBLENTRY :alias <> :eref {ALIAS :aliasname t :colnames (\"id\")} :rtekind 1 :subquery \
             {QUERY :commandType 1 :targetList ({TARGETENTRY :expr {VAR :varno 1} :resno 1 :resname inner_id \
             :ressortgroupref 0 :resorigtbl 999 :resorigcol 9 :resjunk false})}}) \
             :targetList ({TARGETENTRY :expr {VAR :varno 1 :varattno 1} :resno 1 :resname id :ressortgroupref 0 \
             :resorigtbl 16443 :resorigcol 1 :resjunk false} {TARGETENTRY :expr {FUNCEXPR :funcid 1} :resno 2 \
             :resname task_count :ressortgroupref 0 :resorigtbl 0 :resorigcol 0 :resjunk false} {TARGETENTRY :expr \
             {VAR :varno 2 :varattno 3} :resno 3 :resname project_name :ressortgroupref 0 :resorigtbl 16420 \
             :resorigcol 3 :resjunk false}) :override 0})";
        assert_eq!(view_origins(rule), [("id".to_owned(), 16443, 1), ("project_name".to_owned(), 16420, 3)]);
        assert_eq!(view_origins("nothing"), []);
    }

    /// The catalog of a database whose only exposed schema is `pgmq_public`, as Supabase Queues make it : its
    /// function `read` returns rows of `pgmq.message_record`, a type of a schema which is not exposed.
    pub(crate) fn queues_catalog() -> SchemaCache {
        let catalog = serde_json::json!({
            "tables": [], "columns": [], "constraints": [], "views": [],
            "functions": [{
                "oid": 9100, "schema": "pgmq_public", "name": "read",
                "arg_names": ["queue_name", "sleep_seconds", "n"], "arg_modes": [], "arg_types": [25, 23, 23],
                "input_count": 3, "default_count": 0, "variadic": false, "returns": 9001, "returns_set": true,
                "volatility": "v", "comment": null
            }],
            "types": [
                { "oid": 9001, "schema": "pgmq", "name": "message_record", "kind": "c", "category": "C", "element": null,
                  "relation": 9002, "relation_kind": "c", "base": null, "formatted": "pgmq.message_record", "labels": null,
                  "attributes": [{ "name": "msg_id", "type": 20 }, { "name": "read_ct", "type": 23 }, { "name": "message", "type": 3802 }] },
                { "oid": 20, "schema": "pg_catalog", "name": "int8", "kind": "b", "category": "N", "element": null, "relation": null,
                  "relation_kind": null, "base": null, "formatted": "bigint", "labels": null, "attributes": null },
                { "oid": 23, "schema": "pg_catalog", "name": "int4", "kind": "b", "category": "N", "element": null, "relation": null,
                  "relation_kind": null, "base": null, "formatted": "integer", "labels": null, "attributes": null },
                { "oid": 25, "schema": "pg_catalog", "name": "text", "kind": "b", "category": "S", "element": null, "relation": null,
                  "relation_kind": null, "base": null, "formatted": "text", "labels": null, "attributes": null },
                { "oid": 3802, "schema": "pg_catalog", "name": "jsonb", "kind": "b", "category": "U", "element": null, "relation": null,
                  "relation_kind": null, "base": null, "formatted": "jsonb", "labels": null, "attributes": null }
            ]
        });
        SchemaCache::from_catalog(&catalog.to_string(), &["pgmq_public".to_owned()]).expect("the catalog")
    }

    #[test]
    fn a_composite_type_of_another_schema_is_the_relation_of_its_rows() {
        let cache = queues_catalog();
        let function = cache.functions_named("pgmq_public", "read").next().expect("the function");
        assert!(
            matches!(&function.returns, Returns::Rows { relation, type_oid: 9001, set: true } if relation.0 == "pgmq" && relation.1 == "message_record"),
            "{:?}",
            function.returns
        );
        assert!(cache.table("pgmq", "message_record").is_none(), "no table of an exposed schema");
        let made = cache.composite_table(9001).expect("the rows of the type");
        assert_eq!((made.schema.as_str(), made.name.as_str()), ("pgmq", "message_record"));
        let columns: Vec<(&str, &str)> =
            made.columns.iter().map(|column| (column.name.as_str(), column.data_type.as_str())).collect();
        assert_eq!(columns, [("msg_id", "bigint"), ("read_ct", "integer"), ("message", "jsonb")]);
        assert!(!made.insertable && !made.updatable && !made.deletable);
        assert!(cache.composite_table(20).is_none(), "a base type has no rows");
        assert!(cache.composite_table(1).is_none());
    }
}
