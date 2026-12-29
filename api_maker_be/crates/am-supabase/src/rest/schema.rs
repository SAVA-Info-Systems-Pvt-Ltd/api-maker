//! What the database holds, as PostgREST keeps it in its schema cache : the tables and views of the exposed schemas,
//! their columns, keys and relationships, the functions, the enums. Read with one statement ([`CATALOG`]), whose answer
//! is one JSON document ([`SchemaCache::from_catalog`]).
//!
//! Relationships are made as PostgREST makes them : a foreign key is many-to-one from its table, one-to-many from the
//! table it references, one-to-one when its columns are unique ; a table whose primary key holds the columns of two
//! foreign keys joins their tables many-to-many. A view takes the relationships of the base columns it shows unchanged
//! (`resorigtbl`, `resorigcol` of its rule), followed through the views of the exposed schemas to a table of any
//! schema : a view relates to a table, to a view, and joins many-to-many with the primary key PostgREST infers for it
//! (of each table whose whole primary key it shows, the first column showing each column of that key). A function of a
//! row of a table which gives rows of another one is a relationship too (a computed one).
//!
//! The settings of the roles come with it : the time limits Supabase gives `anon` and `authenticated`, and what a project
//! sets for PostgREST in its database (`ALTER ROLE authenticator SET pgrst.db_aggregates_enabled = 'true'`).

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use super::error::ApiError;
use super::rule::{Shown, shown_by};

/// The statement which reads the catalog : one JSON text, `$1` the exposed schemas (a text array).
pub const CATALOG: &str = r"
WITH schemas AS (SELECT unnest($1::text[]) AS name),
rels AS (
  SELECT c.oid, n.nspname AS schema, c.relname AS name, c.relkind::text AS kind, c.relrowsecurity AS rls,
         obj_description(c.oid, 'pg_class') AS comment,
         CASE WHEN c.relkind IN ('r', 'p') THEN 28 ELSE pg_relation_is_updatable(c.oid::regclass, true) END AS updatable
  FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE c.relkind IN ('r', 'v', 'm', 'f', 'p') AND n.nspname IN (SELECT name FROM schemas)
),
bases AS (
  SELECT DISTINCT d.refobjid AS oid
  FROM pg_rewrite rw JOIN rels r ON r.oid = rw.ev_class
  JOIN pg_depend d ON d.classid = 'pg_rewrite'::regclass AND d.objid = rw.oid AND d.refclassid = 'pg_class'::regclass
  WHERE r.kind IN ('v', 'm') AND d.refobjid NOT IN (SELECT oid FROM rels)
)
SELECT json_build_object(
  'version', current_setting('server_version_num')::int,
  'existing', (SELECT coalesce(json_agg(n.nspname), '[]') FROM pg_namespace n WHERE n.nspname IN (SELECT name FROM schemas)),
  'tables', (SELECT coalesce(json_agg(json_build_object(
      'oid', r.oid::int8, 'schema', r.schema, 'name', r.name, 'kind', r.kind, 'rls', r.rls, 'comment', r.comment,
      'updatable', r.updatable) ORDER BY r.schema, r.name), '[]') FROM rels r),
  'columns', (SELECT coalesce(json_agg(json_build_object(
      'table', a.attrelid::int8, 'name', a.attname, 'position', a.attnum,
      'data_type', format_type(a.atttypid, a.atttypmod), 'type', a.atttypid::int8,
      'not_null', a.attnotnull OR (t.typtype = 'd' AND t.typnotnull), 'default', pg_get_expr(d.adbin, d.adrelid),
      'type_default', CASE WHEN t.typtype = 'd' THEN pg_get_expr(t.typdefaultbin, 0) END,
      'writable', r.kind NOT IN ('v', 'f') OR pg_column_is_updatable(a.attrelid::regclass, a.attnum, false)
        OR EXISTS (SELECT 1 FROM pg_trigger tg WHERE tg.tgrelid = a.attrelid AND tg.tgtype & 64 <> 0 AND tg.tgtype & 20 <> 0
                   AND NOT tg.tgisinternal)
        OR EXISTS (SELECT 1 FROM pg_rewrite rw WHERE rw.ev_class = a.attrelid AND rw.is_instead AND rw.ev_type IN ('2', '3')
                   AND rw.ev_qual::text = '<>'),
      'identity', a.attidentity::text, 'generated', a.attgenerated::text,
      'comment', col_description(a.attrelid, a.attnum)) ORDER BY a.attrelid, a.attnum), '[]')
    FROM pg_attribute a JOIN rels r ON r.oid = a.attrelid JOIN pg_type t ON t.oid = a.atttypid
    LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
    WHERE a.attnum > 0 AND NOT a.attisdropped),
  'constraints', (SELECT coalesce(json_agg(json_build_object(
      'table', con.conrelid::int8, 'name', con.conname, 'kind', con.contype::text,
      'columns', (SELECT json_agg(a.attname ORDER BY k.o) FROM unnest(con.conkey) WITH ORDINALITY k(n, o)
                  JOIN pg_attribute a ON a.attrelid = con.conrelid AND a.attnum = k.n),
      'foreign_table', CASE WHEN con.contype = 'f' THEN con.confrelid::int8 END,
      'foreign_columns', (SELECT json_agg(a.attname ORDER BY k.o) FROM unnest(con.confkey) WITH ORDINALITY k(n, o)
                  JOIN pg_attribute a ON a.attrelid = con.confrelid AND a.attnum = k.n)) ORDER BY con.conname), '[]')
    FROM pg_constraint con
    WHERE con.contype IN ('p', 'u', 'f')
      AND (con.conrelid IN (SELECT oid FROM rels) OR con.conrelid IN (SELECT oid FROM bases))),
  'hidden', (SELECT coalesce(json_agg(json_build_object('oid', b.oid::int8,
      'columns', (SELECT coalesce(json_agg(json_build_object('name', a.attname, 'position', a.attnum,
                                                            'not_null', a.attnotnull OR (t.typtype = 'd' AND t.typnotnull)) ORDER BY a.attnum), '[]')
                  FROM pg_attribute a JOIN pg_type t ON t.oid = a.atttypid WHERE a.attrelid = b.oid AND a.attnum > 0 AND NOT a.attisdropped)) ORDER BY b.oid), '[]')
    FROM bases b),
  'views', (SELECT coalesce(json_agg(json_build_object('view', rw.ev_class::int8, 'rule', rw.ev_action::text)), '[]')
    FROM pg_rewrite rw JOIN rels r ON r.oid = rw.ev_class WHERE r.kind IN ('v', 'm') AND rw.rulename = '_RETURN'),
  'functions', (SELECT coalesce(json_agg(json_build_object(
      'oid', p.oid::int8, 'schema', n.nspname, 'name', p.proname,
      'arg_names', coalesce(to_json(p.proargnames), '[]'::json),
      'arg_modes', coalesce(to_json(p.proargmodes::text[]), '[]'::json),
      'arg_types', (SELECT coalesce(json_agg(t::int8 ORDER BY o), '[]') FROM unnest(coalesce(p.proallargtypes, p.proargtypes::oid[])) WITH ORDINALITY u(t, o)),
      'input_count', p.pronargs, 'default_count', p.pronargdefaults,
      'variadic', p.provariadic <> 0, 'settings', coalesce(to_json(p.proconfig), '[]'::json),
      'returns', p.prorettype::int8, 'returns_set', p.proretset,
      'volatility', p.provolatile::text, 'rows', p.prorows, 'comment', obj_description(p.oid, 'pg_proc')) ORDER BY n.nspname, p.proname, p.oid), '[]')
    FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
    WHERE p.prokind = 'f' AND n.nspname IN (SELECT name FROM schemas)),
  'types', (SELECT coalesce(json_agg(json_build_object(
      'oid', t.oid::int8, 'schema', tn.nspname, 'name', t.typname, 'kind', t.typtype::text, 'category', t.typcategory::text,
      'element', CASE WHEN t.typcategory = 'A' THEN t.typelem::int8 END, 'relation', nullif(t.typrelid, 0)::int8,
      'base', nullif(t.typbasetype, 0)::int8, 'formatted', format_type(t.oid, NULL),
      'made_of', CASE WHEN t.typtype = 'd' THEN (
        WITH RECURSIVE under(oid, next) AS (SELECT t.oid, t.typbasetype
          UNION ALL SELECT b.oid, b.typbasetype FROM under JOIN pg_type b ON b.oid = under.next)
        SELECT format_type(under.oid, NULL) FROM under WHERE under.next = 0) END,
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
  'handlers', (SELECT coalesce(json_agg(h ORDER BY h.schema, h.name, h.of_schema, h.of_name, h.media), '[]') FROM (
    WITH media AS (SELECT t.oid, t.typname AS name, n.nspname AS schema, b.typname = 'bytea' AS bytes
      FROM pg_type t JOIN pg_type b ON b.oid = t.typbasetype JOIN pg_namespace n ON n.oid = t.typnamespace
      WHERE t.typname ~* '^[A-Za-z0-9.-]+/[A-Za-z0-9.\+-]+$' OR t.typname = '*/*')
    SELECT pn.nspname AS schema, p.proname AS name, an.nspname AS of_schema, a.typname AS of_name, m.name AS media, m.bytes
      FROM media m JOIN pg_proc p ON p.prorettype = m.oid JOIN pg_aggregate g ON g.aggfnoid = p.oid
      JOIN pg_namespace pn ON pn.oid = p.pronamespace JOIN pg_type a ON a.oid = p.proargtypes[0]
      JOIN pg_namespace an ON an.oid = a.typnamespace
      WHERE pn.nspname IN (SELECT name FROM schemas) AND p.pronargs = 1
        AND (a.typname = 'anyelement' OR EXISTS (SELECT 1 FROM pg_class c WHERE c.reltype = a.oid AND c.relkind IN ('v', 'r', 'm', 'f', 'p')))
    UNION SELECT m.schema, m.name, pn.nspname, p.proname, m.name, m.bytes
      FROM media m JOIN pg_proc p ON p.prorettype = m.oid JOIN pg_namespace pn ON pn.oid = p.pronamespace
      WHERE pn.nspname IN (SELECT name FROM schemas) AND NOT p.proretset AND p.prokind = 'f') h),
  'representations', (SELECT coalesce(json_agg(json_build_object(
      'domain', CASE WHEN s.typtype = 'd' THEN s.oid ELSE d.oid END::int8,
      'use', CASE WHEN s.typtype = 'd' THEN 'to_' || d.typname ELSE 'from_' || s.typname END,
      'function', quote_ident(pn.nspname) || '.' || quote_ident(p.proname)) ORDER BY c.oid), '[]')
    FROM pg_cast c JOIN pg_type s ON s.oid = c.castsource JOIN pg_type d ON d.oid = c.casttarget
    JOIN pg_proc p ON p.oid = c.castfunc JOIN pg_namespace pn ON pn.oid = p.pronamespace
    WHERE c.castcontext = 'i' AND c.castmethod = 'f' AND has_function_privilege(c.castfunc, 'execute')
      AND ((s.typtype = 'd' AND d.oid = 'json'::regtype) OR (d.typtype = 'd' AND s.oid IN ('json'::regtype, 'text'::regtype)))),
  'roles', (SELECT json_object_agg(r.rolname, pg_has_role(a.oid, r.oid, 'MEMBER')) FROM pg_roles r, pg_roles a
    WHERE a.rolname = 'authenticator'),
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
    /// Whether null is refused : by the column, or by its type (a domain).
    pub not_null: bool,
    /// Whether it can be written : no column of a view which computes it, unless a trigger or a rule takes the writes of
    /// the view (`instead of insert`), which takes whole rows.
    pub writable: bool,
    /// Its default, as an expression.
    pub default: Option<String>,
    /// The default of its type, when that is a domain which has one.
    pub type_default: Option<String>,
    /// Whether and how it is generated.
    pub generated: Generated,
    /// Its comment.
    pub comment: Option<String>,
    /// For a column of a view : the column of a table or a view of the exposed schemas it shows unchanged.
    pub origin: Option<(i64, String)>,
    /// For a column of a view : the column it shows unchanged followed through the views of the exposed schemas, to a
    /// relation of any schema, as PostgREST follows it for the keys and the relationships of views.
    pub base: Option<(i64, String)>,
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

    /// A relation of a schema which is not exposed, which a view reads : its columns' names and numbers alone.
    fn hidden(relation: &CatalogHidden) -> Self {
        let columns = relation
            .columns
            .iter()
            .map(|column| Column {
                name: column.name.clone(),
                position: column.position,
                data_type: String::new(),
                type_oid: 0,
                not_null: column.not_null,
                writable: true,
                default: None,
                type_default: None,
                generated: Generated::No,
                comment: None,
                origin: None,
                base: None,
            })
            .collect();
        Self {
            oid: relation.oid,
            schema: String::new(),
            name: String::new(),
            kind: Kind::Table,
            rls: false,
            comment: None,
            insertable: false,
            updatable: false,
            deletable: false,
            columns,
            primary_key: Vec::new(),
            uniques: Vec::new(),
        }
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

    /// Its place among the ones between two tables, as PostgREST lists them : one-to-many, many-to-one, one-to-one,
    /// many-to-many ; then by their foreign keys, or by their junction tables.
    fn place(&self) -> (u8, Vec<&str>) {
        match &self.cardinality {
            Cardinality::OneToMany => (0, vec![&self.constraint]),
            Cardinality::ManyToOne => (1, vec![&self.constraint]),
            Cardinality::OneToOne { .. } => (2, vec![&self.constraint]),
            Cardinality::ManyToMany(junction) => {
                (3, vec![&junction.schema, &junction.name, &junction.constraint_source, &junction.constraint_target])
            }
            Cardinality::Computed { .. } => (4, vec![&self.constraint]),
        }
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
    /// Rows of the columns the function names itself : `returns table (…)`, `out` and `inout` arguments.
    Columns {
        /// The name of each column, and the id of its type.
        columns: Vec<(String, i64)>,
        /// Many rows (`returns table`, `returns setof record`), or one.
        set: bool,
        /// Whether `returns table` names them.
        table: bool,
    },
    /// `record`, `trigger`, `event_trigger` and other pseudo types.
    Other {
        /// The id of the type.
        type_oid: i64,
        /// `setof`.
        set: bool,
    },
}

impl Returns {
    /// Whether it gives a set, of rows or of values.
    #[must_use]
    pub fn is_set(&self) -> bool {
        match self {
            Self::Void => false,
            Self::Scalar { set, .. } | Self::Rows { set, .. } | Self::Columns { set, .. } | Self::Other { set, .. } => {
                *set
            }
        }
    }

    /// Whether what it gives are rows, whose columns a request selects, filters and orders.
    #[must_use]
    pub fn is_rows(&self) -> bool {
        matches!(self, Self::Rows { .. } | Self::Columns { .. })
    }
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
    /// A set of one row at most (`rows 1`).
    pub one_row: bool,
    /// Its comment.
    pub comment: Option<String>,
    /// The settings it runs with (`set statement_timeout = '60s'`).
    pub settings: Vec<(String, String)>,
    /// Whether a request may call it : every argument has a name, or there is one of a type which is a whole body (`json`, `jsonb`,
    /// `text`, `xml`, `bytea`). PostgREST knows no other function.
    pub callable: bool,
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
    /// For a domain : the type at the end of the domains it is made of, as `format_type` writes it.
    pub made_of: Option<String>,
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
    /// The ones of them the database does not have.
    pub missing: Vec<String>,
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
    /// The functions and aggregates which write a media type of the project's own.
    pub handlers: Vec<super::media::Handler>,
    /// The domains whose values are written and read by functions of their own, by their ids.
    pub representations: BTreeMap<i64, Representation>,
    /// The roles of the server, and whether the one PostgREST connects as may become them. Empty where the database has no such
    /// role.
    pub roles: BTreeMap<String, bool>,
    /// The version of the server (`server_version_num`), 0 when it is not known.
    pub version: i32,
}

/// What a role of a token is to the database.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Taken {
    /// A request may run as it.
    Allowed,
    /// It is there, and no request may become it : `postgres`, the owner of the tables.
    Refused,
    /// There is none.
    Unknown,
}

/// How the values of a domain are written in an answer and read from a request, when the database says it with casts of its own
/// (`create cast (color as json) with function … as implicit` : PostgREST's data representations). Each function by its
/// name, ready for a statement.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Representation {
    /// Makes the JSON of an answer.
    pub to_json: Option<String>,
    /// Makes a value of the JSON of a body.
    pub from_json: Option<String>,
    /// Makes a value of the text of a filter.
    pub from_text: Option<String>,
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

/// How much of what others do meanwhile a transaction sees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Isolation {
    /// What is committed before each of its statements : the default.
    #[default]
    ReadCommitted,
    /// What was committed before its first one.
    RepeatableRead,
    /// As if it ran alone.
    Serializable,
}

/// The role PostgREST connects as : its settings are the ones of PostgREST (`pgrst.…`), and of every connection of it.
pub const AUTHENTICATOR: &str = "authenticator";
/// The settings of the connection of PostgREST every request runs under, whatever its role.
const LIMITS: [&str; 2] = ["statement_timeout", "lock_timeout"];

/// The catalog as [`CATALOG`] gives it.
#[derive(Debug, Deserialize)]
struct Catalog {
    /// `server_version_num`.
    #[serde(default)]
    version: i32,
    /// The schemas which were asked for and are there.
    #[serde(default)]
    existing: Option<Vec<String>>,
    tables: Vec<CatalogTable>,
    columns: Vec<CatalogColumn>,
    constraints: Vec<CatalogConstraint>,
    views: Vec<CatalogView>,
    /// The relations of the schemas which are not exposed that the views of the exposed ones read.
    #[serde(default)]
    hidden: Vec<CatalogHidden>,
    functions: Vec<CatalogFunction>,
    types: Vec<CatalogType>,
    #[serde(default)]
    settings: Vec<RoleSetting>,
    #[serde(default)]
    handlers: Vec<CatalogHandler>,
    #[serde(default)]
    representations: Vec<CatalogRepresentation>,
    #[serde(default)]
    roles: Option<BTreeMap<String, bool>>,
}

/// A function which writes or reads the values of a domain : `use` says which way.
#[derive(Debug, Deserialize)]
struct CatalogRepresentation {
    domain: i64,
    #[serde(rename = "use")]
    way: String,
    function: String,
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

const fn yes() -> bool {
    true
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
    #[serde(default = "yes")]
    writable: bool,
    default: Option<String>,
    #[serde(default)]
    type_default: Option<String>,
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

/// A relation of a schema which is not exposed, which a view of an exposed one reads : its columns.
#[derive(Debug, Deserialize)]
struct CatalogHidden {
    oid: i64,
    columns: Vec<CatalogHiddenColumn>,
}

#[derive(Debug, Deserialize)]
struct CatalogHiddenColumn {
    name: String,
    position: i64,
    #[serde(default)]
    not_null: bool,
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
    #[serde(default)]
    settings: Vec<String>,
}

/// A function or an aggregate which gives a domain named like a media type.
#[derive(Debug, Deserialize)]
struct CatalogHandler {
    schema: String,
    name: String,
    of_schema: String,
    of_name: String,
    media: String,
    bytes: bool,
}

impl CatalogHandler {
    fn read(self) -> super::media::Handler {
        super::media::Handler {
            function: (self.schema, self.name),
            of: (self.of_name != "anyelement").then_some((self.of_schema, self.of_name)),
            media: self.media.to_ascii_lowercase(),
            // (A function of `*/*` says the type itself, by `response.headers`.)
            answers: if self.media == "*/*" { "application/octet-stream".to_owned() } else { self.media },
            bytes: self.bytes,
        }
    }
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
    #[serde(default)]
    made_of: Option<String>,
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
    /// Whether the server may be given a time zone of this name. A PostgreSQL without the correction of CVE-2026-14669 may not be
    /// given one of more than 24 bytes, which PostgREST refuses for it.
    #[must_use]
    pub fn takes_zone(&self, zone: &str) -> bool {
        const CORRECTED: [(i32, i32); 5] =
            [(180_000, 180_006), (170_000, 170_011), (160_000, 160_015), (150_000, 150_019), (140_000, 140_024)];
        zone.len() <= 24 || !CORRECTED.iter().any(|(first, corrected)| (*first..*corrected).contains(&self.version))
    }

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
                writable: column.writable,
                default: column.default,
                type_default: column.type_default,
                generated: match (column.identity.as_str(), column.generated.as_str()) {
                    ("a", _) => Generated::IdentityAlways,
                    ("d", _) => Generated::IdentityByDefault,
                    (_, "s" | "v") => Generated::Stored,
                    _ => Generated::No,
                },
                comment: column.comment,
                origin: None,
                base: None,
            });
        }
        // The relations of the schemas which are not exposed that the views read : their columns, their keys below. They
        // serve no request ; their keys and foreign keys are those of the views which show them.
        let mut hidden: Vec<Table> = catalog.hidden.iter().map(Table::hidden).collect();
        let hidden_at: BTreeMap<i64, usize> = hidden.iter().enumerate().map(|(at, table)| (table.oid, at)).collect();
        // The columns of the views which show a column of a table unchanged : followed through the views of the exposed
        // schemas to the relation they come from, of any schema, as PostgREST follows them.
        let direct: BTreeMap<i64, Vec<Shown>> =
            catalog.views.iter().map(|view| (view.view, shown_by(&view.rule))).collect();
        let column_at = |oid: i64, position: i64| -> Option<&Column> {
            let table =
                at_of.get(&oid).map(|at| &tables[*at]).or_else(|| hidden_at.get(&oid).map(|at| &hidden[*at]))?;
            table.columns.iter().find(|column| column.position == position)
        };
        let name_at = |oid: i64, position: i64| column_at(oid, position).map(|column| column.name.clone());
        // The view, the name in it, what it shows directly and at the end.
        type Origin<'a> = (usize, &'a str, [Option<(i64, String)>; 2]);
        let mut origins: Vec<Origin<'_>> = Vec::new();
        for (view, entries) in &direct {
            let Some(at) = at_of.get(view) else { continue };
            for shown in entries {
                let origin = at_of.get(&shown.table).and_then(|_| name_at(shown.table, shown.column));
                let followed = base_of(&direct, &name_at, shown);
                let base = followed.and_then(|(oid, position)| name_at(oid, position).map(|name| (oid, name)));
                origins.push((*at, &shown.name, [origin.map(|name| (shown.table, name)), base]));
            }
        }
        for (at, name, [origin, base]) in origins {
            if let Some(column) = tables[at].columns.iter_mut().find(|column| column.name == name) {
                column.origin = origin;
                column.base = base;
            }
        }
        let mut foreign_keys: Vec<ForeignKey> = Vec::new();
        for constraint in &catalog.constraints {
            let owner = match (at_of.get(&constraint.table), hidden_at.get(&constraint.table)) {
                (Some(at), _) => &mut tables[*at],
                (None, Some(at)) => &mut hidden[*at],
                (None, None) => continue,
            };
            let columns = constraint.columns.clone().unwrap_or_default();
            match constraint.kind.as_str() {
                "p" => {
                    owner.primary_key.clone_from(&columns);
                    owner.uniques.insert(0, columns);
                }
                "u" => owner.uniques.push(columns),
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
        // The primary key of a view, as PostgREST infers it : of each table whose whole primary key the view shows, the
        // first column which shows each column of that key, in the order of the view's columns.
        let keys: Vec<(usize, Vec<String>)> = tables
            .iter()
            .enumerate()
            .filter(|(_, view)| view.kind.is_view())
            .map(|(at, view)| {
                let mut bases: Vec<i64> =
                    view.columns.iter().filter_map(|column| column.base.as_ref().map(|(oid, _)| *oid)).collect();
                bases.sort_unstable();
                bases.dedup();
                let mut chosen: Vec<usize> = Vec::new();
                for base in bases {
                    let key = at_of
                        .get(&base)
                        .map(|base| &tables[*base].primary_key)
                        .or_else(|| hidden_at.get(&base).map(|base| &hidden[*base].primary_key));
                    let Some(key) = key.filter(|key| !key.is_empty()) else { continue };
                    let shown: Option<Vec<usize>> = key
                        .iter()
                        .map(|wanted| {
                            view.columns.iter().position(|column| {
                                column.base.as_ref().is_some_and(|(oid, name)| *oid == base && name == wanted)
                            })
                        })
                        .collect();
                    chosen.extend(shown.unwrap_or_default());
                }
                chosen.sort_unstable();
                chosen.dedup();
                (at, chosen.iter().map(|column| view.columns[*column].name.clone()).collect())
            })
            .collect();
        for (at, key) in keys {
            tables[at].primary_key = key;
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
                        made_of: found.made_of,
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
                // The columns of its rows : `t` (returns table), `o` (out), `b` (inout).
                let mut columns = Vec::new();
                for (at, type_oid) in function.arg_types.iter().enumerate() {
                    let mode = function.arg_modes.get(at).map_or("i", String::as_str);
                    if matches!(mode, "t" | "o" | "b") {
                        let name = function.arg_names.get(at).cloned().flatten().filter(|name| !name.is_empty());
                        // PostgreSQL's name of a column which has none.
                        columns.push((name.unwrap_or_else(|| format!("column{}", columns.len() + 1)), *type_oid));
                    }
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
                    _ if !columns.is_empty() => Returns::Columns {
                        columns,
                        set: function.returns_set,
                        table: function.arg_modes.iter().any(|mode| mode == "t"),
                    },
                    Some(found) if found.kind == 'p' => {
                        Returns::Other { type_oid: found.oid, set: function.returns_set }
                    }
                    _ => Returns::Scalar { type_oid: function.returns, set: function.returns_set },
                };
                let _ = function.variadic;
                // (PostgreSQL keeps no names at all where no argument has one.)
                let is_body = |argument: &Argument| {
                    let known = types.get(&argument.type_oid).map(|found| found.name.as_str());
                    matches!(known, Some("json" | "jsonb" | "text" | "xml" | "bytea"))
                };
                let callable = !function.arg_names.is_empty()
                    || arguments.is_empty()
                    || matches!(arguments.as_slice(), [only] if is_body(only));
                Function {
                    callable,
                    oid: function.oid,
                    schema: function.schema,
                    name: function.name,
                    arguments,
                    returns,
                    volatility: first_char(&function.volatility),
                    one_row: function.rows <= 1.0,
                    comment: function.comment,
                    settings: function
                        .settings
                        .iter()
                        .filter_map(|setting| setting.split_once('='))
                        .map(|(name, value)| (name.to_owned(), value.to_owned()))
                        .collect(),
                }
            })
            .collect();
        let missing = catalog.existing.map_or_else(Vec::new, |existing| {
            schemas.iter().filter(|schema| !existing.contains(schema)).cloned().collect()
        });
        let mut representations: BTreeMap<i64, Representation> = BTreeMap::new();
        for found in catalog.representations {
            let of = representations.entry(found.domain).or_default();
            match found.way.as_str() {
                "to_json" => of.to_json = Some(found.function),
                "from_json" => of.from_json = Some(found.function),
                _ => of.from_text = Some(found.function),
            }
        }
        let mut cache = Self {
            schemas: schemas.to_vec(),
            missing,
            tables,
            relationships: Vec::new(),
            computed,
            functions,
            types,
            settings: catalog.settings,
            handlers: catalog.handlers.into_iter().map(CatalogHandler::read).collect(),
            representations,
            roles: catalog.roles.unwrap_or_default(),
            version: catalog.version,
        };
        cache.relationships = relationships_of(&cache, &foreign_keys, &hidden);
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

    /// What a role is which a token names. PostgREST connects as `authenticator`, which may become the roles it is a member of :
    /// `anon`, `authenticated`, `service_role`, and the ones a project grants it. The connection of the engine may become others
    /// too, so it asks here.
    #[must_use]
    pub fn taken(&self, role: &str) -> Taken {
        match self.roles.get(role) {
            _ if self.roles.is_empty() => Taken::Allowed,
            Some(true) => Taken::Allowed,
            Some(false) => Taken::Refused,
            None => Taken::Unknown,
        }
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

    /// The settings of a function which count for the whole transaction of its call, over the ones of the role : a function made
    /// with `set statement_timeout = '60s'` may run that long. PostgREST lifts these three, or the ones the database names
    /// (`pgrst.db_hoisted_tx_settings`).
    #[must_use]
    pub fn settings_of_call<'a>(&self, function: &'a Function) -> Vec<(&'a str, &'a str)> {
        const LIFTED: &str = "statement_timeout, plan_filter.statement_cost_limit, default_transaction_isolation";
        let lifted = self.postgrest_setting("db_hoisted_tx_settings").unwrap_or(LIFTED);
        let is_lifted = |name: &str| lifted.split(',').any(|one| one.trim() == name);
        let settings = function.settings.iter().filter(|(name, _)| is_lifted(name));
        settings.map(|(name, value)| (name.as_str(), value.as_str())).collect()
    }

    /// The isolation level a request of a role runs with, or the call of a function : the one the function was made with, else
    /// the one of the role (`default_transaction_isolation`).
    #[must_use]
    pub fn isolation_of(&self, role: &str, function: Option<&Function>) -> Isolation {
        const NAME: &str = "default_transaction_isolation";
        let of_function = function.and_then(|function| function.settings.iter().find(|(name, _)| name == NAME));
        let of_role = || self.settings.iter().rev().find(|setting| setting.role == role && setting.name == NAME);
        match of_function.map(|(_, value)| value).or_else(|| of_role().map(|setting| &setting.value)) {
            Some(level) if level == "repeatable read" => Isolation::RepeatableRead,
            Some(level) if level == "serializable" => Isolation::Serializable,
            _ => Isolation::ReadCommitted,
        }
    }

    /// The rows a function returns of a composite type which is no table of an exposed schema, as a relation : the
    /// attributes of the type as its columns, nothing to write. A type of a schema which is not exposed
    /// (`pgmq.message_record`, which the functions of Supabase Queues return), or one made by `create type … as (…)`.
    #[must_use]
    pub fn composite_table(&self, type_oid: i64) -> Option<Table> {
        let found = self.types.get(&type_oid).filter(|found| found.kind == 'c')?;
        let mut made = self.table_of_columns(&found.schema, &found.name, &found.attributes);
        made.oid = found.relation.unwrap_or(0);
        Some(made)
    }

    /// Rows of these columns (each its name and the id of its type) as a relation, nothing to write : what a function
    /// gives which names its columns itself ([`Returns::Columns`]).
    #[must_use]
    pub fn table_of_columns(&self, schema: &str, name: &str, columns: &[(String, i64)]) -> Table {
        let columns = columns
            .iter()
            .enumerate()
            .map(|(at, (name, attribute_type))| Column {
                name: name.clone(),
                position: i64::try_from(at + 1).unwrap_or(0),
                data_type: self.formatted(*attribute_type),
                type_oid: *attribute_type,
                not_null: false,
                writable: true,
                default: None,
                type_default: None,
                generated: Generated::No,
                comment: None,
                origin: None,
                base: None,
            })
            .collect();
        Table {
            oid: 0,
            schema: schema.to_owned(),
            name: name.to_owned(),
            kind: Kind::View,
            rls: false,
            comment: None,
            insertable: false,
            updatable: false,
            deletable: false,
            columns,
            primary_key: Vec::new(),
            uniques: Vec::new(),
        }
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

    /// The relationship an embedded table names, from `origin` : by its name, or by the column or foreign key it names,
    /// picked by the hint when there are several. PostgREST's `findRel` reaches the tables and views of the schema of
    /// the request alone. What it does not find is looked for once more in the other exposed schemas, and through the
    /// junction tables of a table with itself : PostgREST refuses those (`PGRST200`), they are joined here.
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
        let mut found = self.named(schema, origin, target, hint, true);
        if found.is_empty() {
            found = self.named(schema, origin, target, hint, false);
        }
        match found.as_slice() {
            [] => {
                let refused = ApiError::no_relationship(origin, target, schema, hint);
                Err(match self.nearest_relation(schema, origin, target) {
                    Some(said) => refused.hint(said),
                    None => refused,
                })
            }
            [only] => Ok(only),
            several => {
                let details: Vec<Value> = several.iter().map(|relationship| relationship.described()).collect();
                let hints: Vec<String> = several
                    .iter()
                    .map(|relationship| format!("'{}!{}'", relationship.foreign_table.1, relationship.hint_name()))
                    .collect();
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

    /// « Perhaps you meant … » for two tables which are not related : a table which is related to others is near the first name,
    /// or one of its related ones near the second.
    fn nearest_relation(&self, schema: &str, origin: &str, target: &str) -> Option<String> {
        let related = || self.relationships.iter().chain(&self.computed).filter(|found| found.table.0 == schema);
        let once = |names: &mut dyn Iterator<Item = &String>| {
            let mut all: Vec<String> = Vec::new();
            names.for_each(|name| {
                if !all.contains(name) {
                    all.push(name.clone());
                }
            });
            all
        };
        let children = once(&mut related().filter(|found| found.table.1 == origin).map(|found| &found.foreign_table.1));
        let (name, instead) = if children.is_empty() {
            let parents = once(&mut related().map(|found| &found.table.1));
            (super::hints::nearest(&parents, origin, super::hints::LEAST)?, origin)
        } else {
            let near = super::hints::near(&children, target, super::hints::LEAST);
            // (One which is there under its very name has another fault.)
            (near.into_iter().find(|(score, _)| *score < 1.0)?.1, target)
        };
        Some(format!("Perhaps you meant '{name}' instead of '{instead}'."))
    }

    /// The relationships from `origin` a name and a hint may mean. `strict` : the ones PostgREST knows.
    fn named(&self, schema: &str, origin: &str, target: &str, hint: Option<&str>, strict: bool) -> Vec<&Relationship> {
        let computed = self.computed.iter().find(|computed| {
            let own = matches!(&computed.cardinality, Cardinality::Computed { function, .. } if function.0 == schema);
            computed.table.0 == schema
                && computed.table.1 == origin
                && computed.constraint == target
                && (own || !strict)
        });
        if let Some(computed) = computed {
            return vec![computed];
        }
        let is_view =
            |place: &(String, String)| self.table(&place.0, &place.1).is_some_and(|table| table.kind.is_view());
        self.relationships_from(schema, origin)
            .filter(|relationship| {
                let of_table = relationship.foreign_table.1 == target;
                // The column of a foreign key of one column, and the one it references.
                let (own, foreign) = match relationship.columns.as_slice() {
                    [(own, foreign)] => (Some(own.as_str()), Some(foreign.as_str())),
                    _ => (None, None),
                };
                let junction = match &relationship.cardinality {
                    Cardinality::ManyToMany(junction) => Some(junction.name.as_str()),
                    _ => None,
                };
                if relationship.foreign_table == relationship.table {
                    // One foreign key is two relationships of a table with itself : the name of the table means the rows
                    // which reference a row (`folders?select=folders(*)`), the column the row it references
                    // (`folders?select=parent_id(*)`).
                    let many = matches!(relationship.cardinality, Cardinality::OneToMany);
                    let one = matches!(
                        relationship.cardinality,
                        Cardinality::ManyToOne | Cardinality::OneToOne { holds: true }
                    );
                    return match (strict, hint) {
                        (true, None) => {
                            (of_table && many)
                                || (matches!(relationship.cardinality, Cardinality::ManyToOne) && own == Some(target))
                        }
                        (true, Some(hint)) => of_table && many && foreign == Some(hint),
                        (false, None) => {
                            (of_table && junction.is_some())
                                || (one && (own == Some(target) || relationship.constraint == target))
                        }
                        (false, Some(_)) => of_table && hint == junction,
                    };
                }
                if strict && relationship.foreign_table.0 != schema {
                    return false;
                }
                match (hint, junction) {
                    // `tasks?select=assignee_id(*)`, `tasks?select=tasks_assignee_id_fkey(*)` : a column or a foreign key
                    // names the table it leads to, never a view of it.
                    (None, None) => {
                        of_table
                            || ((relationship.constraint == target || own == Some(target))
                                && !is_view(&relationship.foreign_table))
                    }
                    (None, Some(_)) => of_table,
                    (Some(hint), None) => {
                        of_table && (relationship.constraint == hint || own == Some(hint) || foreign == Some(hint))
                    }
                    (Some(hint), Some(junction)) => of_table && junction == hint,
                }
            })
            .collect()
    }

    /// The functions of a schema with a name.
    pub fn functions_named<'a>(&'a self, schema: &str, name: &str) -> impl Iterator<Item = &'a Function> + 'a {
        let (schema, name) = (schema.to_owned(), name.to_owned());
        self.functions.iter().filter(move |function| function.schema == schema && function.name == name)
    }

    /// The functions of a name a request may call, in the order PostgREST has them : the ones of fewer arguments first, then by
    /// their comments, then by their arguments.
    #[must_use]
    pub fn callable(&self, schema: &str, name: &str) -> Vec<&Function> {
        let mut found: Vec<&Function> =
            self.functions_named(schema, name).filter(|function| function.callable).collect();
        if found.len() > 1 {
            found.sort_by_cached_key(|function| {
                let arguments: Vec<_> = function
                    .arguments
                    .iter()
                    .map(|one| (one.name.clone(), self.formatted(one.type_oid), !one.has_default, one.variadic))
                    .collect();
                (function.arguments.len(), function.comment.clone(), arguments)
            });
        }
        found
    }

    /// A type by its id.
    #[must_use]
    pub fn type_of(&self, oid: i64) -> Option<&Type> {
        self.types.get(&oid)
    }

    /// The text PostgreSQL writes a type as.
    #[must_use]
    pub fn formatted(&self, oid: i64) -> String {
        self.types.get(&oid).map_or_else(|| "text".to_owned(), |found| found.formatted.clone())
    }

    /// The type a value for an argument is given as. A type which takes one letter or one bit when no length is said is given as
    /// the one which takes any number of them, as PostgREST does.
    #[must_use]
    pub fn argument_type(&self, oid: i64) -> String {
        match self.formatted(oid).as_str() {
            "bit" => "bit varying".to_owned(),
            "bit[]" => "bit varying[]".to_owned(),
            "character" => "character varying".to_owned(),
            "character[]" => "character varying[]".to_owned(),
            other => other.to_owned(),
        }
    }

    /// The functions which write and read the values of a column, when its type has some of its own.
    #[must_use]
    pub fn representation(&self, column: &Column) -> Option<&Representation> {
        self.representations.get(&column.type_oid)
    }
}

/// The relationships of the foreign keys, from both sides, with the views which show their columns, and the
/// many-to-many ones through junction tables.
/// A foreign key as the catalog gives it : the table, its name, its columns, the table it references, their columns.
type ForeignKey = (i64, String, Vec<String>, i64, Vec<String>);

fn relationships_of(cache: &SchemaCache, foreign_keys: &[ForeignKey], hidden: &[Table]) -> Vec<Relationship> {
    // A table of the exposed schemas is a side of its foreign keys ; one of another schema is not, its views are.
    let by_oid: BTreeMap<i64, (&Table, bool)> = cache
        .tables
        .iter()
        .map(|table| (table.oid, (table, true)))
        .chain(hidden.iter().map(|table| (table.oid, (table, false))))
        .collect();
    let name_of = |table: &Table| (table.schema.clone(), table.name.clone());
    let mut found: Vec<Relationship> = Vec::new();
    // Each foreign key, then its views : a view which shows the columns of a side unchanged takes that side's place.
    for (table_oid, constraint, columns, foreign_oid, foreign_columns) in foreign_keys {
        let (Some((table, table_exposed)), Some((foreign, foreign_exposed))) =
            (by_oid.get(table_oid), by_oid.get(foreign_oid))
        else {
            continue;
        };
        let pairs: Vec<(String, String)> = columns.iter().cloned().zip(foreign_columns.iter().cloned()).collect();
        let unique = table.uniques.iter().any(|unique| {
            let mut sorted_unique = unique.clone();
            sorted_unique.sort();
            let mut sorted_columns = columns.clone();
            sorted_columns.sort();
            sorted_unique == sorted_columns
        });
        // The sides : the table and the views of its columns, the foreign table and the views of its columns.
        let sources = sides(cache, table, *table_exposed, columns);
        let targets = sides(cache, foreign, *foreign_exposed, foreign_columns);
        // Every pair of sides, a view to a view too, as PostgREST 16.7 relates them.
        for (source, source_columns) in &sources {
            for (target, target_columns) in &targets {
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
    // Many-to-many : a table, or a view with the primary key PostgREST infers for it, whose primary key holds the columns
    // of two of its foreign keys.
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
        (&a.table, &a.foreign_table, a.place(), &a.columns).cmp(&(&b.table, &b.foreign_table, b.place(), &b.columns))
    });
    found.dedup();
    found
}

/// A table with the columns of one side of a foreign key (when it is of an exposed schema), and every view which shows
/// all those columns unchanged (with the names it shows them under).
fn sides<'a>(
    cache: &'a SchemaCache,
    table: &'a Table,
    exposed: bool,
    columns: &[String],
) -> Vec<(&'a Table, Vec<String>)> {
    let mut sides = if exposed { vec![(table, columns.to_vec())] } else { Vec::new() };
    for view in cache.tables.iter().filter(|view| view.kind.is_view()) {
        let shown: Option<Vec<String>> = columns
            .iter()
            .map(|wanted| {
                view.columns
                    .iter()
                    .find(|column| column.base.as_ref().is_some_and(|(oid, name)| *oid == table.oid && name == wanted))
                    .map(|column| column.name.clone())
            })
            .collect();
        if let Some(shown) = shown {
            sides.push((view, shown));
        }
    }
    sides
}

/// The relation and the column number a column shows unchanged : through the views of the exposed schemas (`direct`, the
/// entries of their rules), to a table, or to a relation of a schema which is not exposed, where PostgREST stops too ;
/// and whether an outer join on the way may leave it without a row. `None` when a view on the way computes it.
fn base_of(
    direct: &BTreeMap<i64, Vec<Shown>>,
    name_at: &impl Fn(i64, i64) -> Option<String>,
    shown: &Shown,
) -> Option<(i64, i64)> {
    let (mut oid, mut position) = (shown.table, shown.column);
    // A view can not read itself : the bound only guards against a catalog which would say so.
    for _ in 0..64 {
        let Some(entries) = direct.get(&oid) else { return Some((oid, position)) };
        let name = name_at(oid, position)?;
        let shown = entries.iter().find(|shown| shown.name == name)?;
        (oid, position) = (shown.table, shown.column);
    }
    None
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The primary keys PostgREST 16.7 inferred for such views (17 Dec 2026), and the relationships of the foreign key of
    /// a table of a schema which is not exposed, read from a catalog : `items` (1, key `id`), `pairs` (2, key `a, b`), a
    /// hidden `things` (100, key `id`) and a hidden `notes` (101) whose `item_id` references `items`.
    #[test]
    fn a_view_takes_the_primary_key_postgrest_infers() {
        let table = |oid: i64, name: &str, kind: &str| serde_json::json!({ "oid": oid, "schema": "s", "name": name, "kind": kind, "rls": false, "comment": null, "updatable": 28 });
        let column = |table: i64, name: &str, position: i64| {
            serde_json::json!({ "table": table, "name": name, "position": position, "data_type": "integer", "type": 23,
                "not_null": false, "default": null, "identity": "", "generated": "", "comment": null })
        };
        // A rule with the entries PostgreSQL writes : (name, table, column).
        let rule = |entries: &[(&str, i64, i64)]| {
            let listed: Vec<String> = entries
                .iter()
                .map(|(name, table, column)| {
                    format!("{{TARGETENTRY :resname {name} :resorigtbl {table} :resorigcol {column} :resjunk false}}")
                })
                .collect();
            format!("({{QUERY :targetList ({}) :override 0}})", listed.join(" "))
        };
        let view = |oid: i64, entries: &[(&str, i64, i64)]| serde_json::json!({ "view": oid, "rule": rule(entries) });
        let key = |table: i64, name: &str, columns: &[&str]| serde_json::json!({ "table": table, "name": name, "kind": "p", "columns": columns, "foreign_table": null, "foreign_columns": null });
        let catalog = serde_json::json!({
            "tables": [
                table(1, "items", "r"), table(2, "pairs", "r"), table(3, "v_pair_full", "v"), table(4, "v_on_view", "v"),
                table(5, "v_hidden", "v"), table(6, "v_pair_part", "v"), table(7, "v_twice", "v"), table(8, "v_notes", "v"),
                table(9, "v_items", "v"), table(10, "v_computed", "v")
            ],
            "columns": [
                column(1, "id", 1), column(1, "note", 2), column(2, "a", 1), column(2, "b", 2), column(2, "note", 3),
                column(3, "b", 1), column(3, "a", 2), column(3, "note", 3), column(4, "a", 1), column(4, "b", 2),
                column(5, "id", 1), column(5, "n", 2), column(6, "a", 1), column(6, "note", 2),
                column(7, "first_id", 1), column(7, "second_id", 2), column(8, "id", 1), column(8, "item_id", 2),
                column(9, "id", 1), column(10, "id", 1)
            ],
            "constraints": [
                key(1, "items_pkey", &["id"]), key(2, "pairs_pkey", &["a", "b"]), key(100, "things_pkey", &["id"]),
                key(101, "notes_pkey", &["id"]),
                { "table": 101, "name": "notes_item_id_fkey", "kind": "f", "columns": ["item_id"], "foreign_table": 1, "foreign_columns": ["id"] }
            ],
            "views": [
                view(3, &[("b", 2, 2), ("a", 2, 1), ("note", 2, 3)]),
                // A view of a view : its entries name the view, which names the table.
                view(4, &[("a", 3, 2), ("b", 3, 1)]),
                view(5, &[("id", 100, 1), ("n", 100, 2)]),
                view(6, &[("a", 2, 1), ("note", 2, 3)]),
                view(7, &[("first_id", 1, 1), ("second_id", 1, 1)]),
                view(8, &[("id", 101, 1), ("item_id", 101, 2)]),
                view(9, &[("id", 1, 1)]),
                view(10, &[])
            ],
            "hidden": [
                { "oid": 100, "columns": [{ "name": "id", "position": 1 }, { "name": "n", "position": 2 }] },
                { "oid": 101, "columns": [{ "name": "id", "position": 1 }, { "name": "item_id", "position": 2 }] }
            ],
            "functions": [], "types": []
        });
        let cache = SchemaCache::from_catalog(&catalog.to_string(), &["s".to_owned()]).expect("read");
        let key_of = |name: &str| cache.table("s", name).map(|table| table.primary_key.clone()).unwrap_or_default();
        assert_eq!(key_of("v_pair_full"), ["b", "a"], "the order of the view");
        assert_eq!(key_of("v_on_view"), ["a", "b"], "through the view it reads");
        assert_eq!(key_of("v_hidden"), ["id"], "of a table of a schema which is not exposed");
        assert!(key_of("v_pair_part").is_empty(), "a part of a key is none");
        assert_eq!(key_of("v_twice"), ["first_id"], "the first column which shows it");
        assert!(key_of("v_computed").is_empty());
        assert_eq!(key_of("items"), ["id"], "a table keeps its own");
        // `gen types` reads the column a view shows as such (here a view's) ; the keys and the relationships follow it to
        // the table.
        let shown = cache.table("s", "v_on_view").and_then(|view| view.column("a")).expect("a column");
        assert_eq!((shown.origin.clone(), shown.base.clone()), (Some((3, "a".to_owned())), Some((2, "a".to_owned()))));
        let hidden = cache.table("s", "v_hidden").and_then(|view| view.column("id")).expect("a column");
        assert_eq!((hidden.origin.clone(), hidden.base.clone()), (None, Some((100, "id".to_owned()))));
        // The foreign key of a hidden table relates its views : to the table it references, and to a view of it.
        let related: Vec<(String, &str)> = cache
            .relationships_from("s", "v_notes")
            .map(|found| (found.foreign_table.1.clone(), found.cardinality_name()))
            .collect();
        // `v_twice` shows `items.id` too : it is a side of the foreign key, by its first column showing it.
        assert_eq!(
            related,
            [
                ("items".to_owned(), "many-to-one"),
                ("v_items".to_owned(), "many-to-one"),
                ("v_twice".to_owned(), "many-to-one")
            ]
        );
        assert!(cache.table("s", "things").is_none(), "a hidden table serves no request");
        assert!(
            cache.relationships.iter().all(|found| !found.table.1.is_empty() && !found.foreign_table.1.is_empty()),
            "a hidden table is a side of no relationship, its views are"
        );
    }

    /// The versions with the correction of CVE-2026-14669, as PostgREST 16.8 knows them.
    #[test]
    fn a_server_without_its_correction_is_given_no_long_time_zone() {
        let (longest, longer) = ("x".repeat(24), "x".repeat(25));
        for (version, takes) in [
            (0, true),
            (130_020, true),
            (140_000, false),
            (140_023, false),
            (140_024, true),
            (150_018, false),
            (150_019, true),
            (160_014, false),
            (170_010, false),
            (170_011, true),
            (180_005, false),
            (180_006, true),
            (190_000, true),
        ] {
            let cache = SchemaCache { version, ..SchemaCache::default() };
            assert!(cache.takes_zone(&longest), "{version}");
            assert_eq!(cache.takes_zone(&longer), takes, "{version}");
        }
        let error = crate::rest::error::ApiError::long_time_zone("America/Argentina/ComodRivadavia");
        assert_eq!((error.status, error.code.as_str()), (400, "PGRST129"));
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
