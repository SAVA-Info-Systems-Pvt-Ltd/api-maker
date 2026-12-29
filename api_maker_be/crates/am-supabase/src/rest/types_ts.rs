//! `supabase gen types typescript` : the `Database` type of the schemas, as the Supabase CLI writes it (its typegen,
//! unformatted), byte for byte. `createClient<Database>(…)` keeps its types.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use super::schema::{
    Argument, Cardinality, Column, Function, Generated, Relationship, Returns, SchemaCache, Table, Type,
};

/// The statement which reads what the types need beside the catalog, one JSON text, `$1` the schemas (a text array) :
/// - `signatures` : how PostgreSQL writes the arguments of each function, and what it gives. The ways to call a function of one name
///   stand in the order of these texts ;
/// - `views` : the rule of each view, and of the ones it reads, with the columns of tables there which are `NOT NULL` ;
/// - `stands` : for a domain and a list of domains, the type a column of it is written as (one step down) and the one an argument
///   or an attribute is written as (the end of the domains), as Supabase's generator reads each ;
/// - `types` : those types.
pub const MORE: &str = r"
WITH RECURSIVE asked AS (SELECT unnest($1::text[]) AS name),
views(oid) AS (
  SELECT c.oid FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
  WHERE c.relkind IN ('v', 'm') AND n.nspname IN (SELECT name FROM asked)
  UNION
  SELECT d.refobjid FROM views v JOIN pg_rewrite r ON r.ev_class = v.oid AND r.rulename = '_RETURN'
  JOIN pg_depend d ON d.classid = 'pg_rewrite'::regclass AND d.objid = r.oid AND d.refclassid = 'pg_class'::regclass
  JOIN pg_class c ON c.oid = d.refobjid AND c.relkind IN ('v', 'm')
),
under(domain, base) AS (
  SELECT t.oid, t.typbasetype FROM pg_type t WHERE t.typtype = 'd'
  UNION ALL SELECT u.domain, b.typbasetype FROM under u JOIN pg_type b ON b.oid = u.base WHERE b.typtype = 'd'
),
ends AS (SELECT u.domain, u.base FROM under u JOIN pg_type b ON b.oid = u.base WHERE b.typtype <> 'd'),
lists AS (
  SELECT a.oid AS list, nullif(b.typarray, 0) AS base
  FROM pg_type a JOIN ends e ON e.domain = a.typelem JOIN pg_type b ON b.oid = e.base WHERE a.typtype <> 'd'
),
stands AS (
  SELECT t.oid, CASE WHEN t.typtype = 'd' THEN t.typbasetype ELSE nullif(made.typarray, 0) END AS shown,
         coalesce(of_list.base, e.base, l.base) AS named
  FROM pg_type t
  LEFT JOIN ends e ON e.domain = t.oid LEFT JOIN lists of_list ON of_list.list = e.base LEFT JOIN lists l ON l.list = t.oid
  LEFT JOIN pg_type item ON t.typtype <> 'd' AND item.oid = t.typelem AND item.typtype = 'd'
  LEFT JOIN pg_type made ON made.oid = item.typbasetype
  WHERE e.domain IS NOT NULL OR l.list IS NOT NULL
),
reached AS (SELECT shown AS oid FROM stands UNION SELECT named FROM stands),
written AS (SELECT oid FROM reached UNION SELECT t.typelem FROM reached r JOIN pg_type t ON t.oid = r.oid)
SELECT json_build_object(
  'signatures', (SELECT coalesce(json_object_agg(p.oid::int8, json_build_array(pg_get_function_arguments(p.oid), pg_get_function_result(p.oid))), '{}')
    FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace WHERE p.prokind = 'f' AND n.nspname IN (SELECT name FROM asked)),
  'views', (SELECT coalesce(json_agg(json_build_object('view', v.oid::int8, 'rule', r.ev_action::text,
      'never', (SELECT coalesce(json_agg(json_build_array(d.refobjid::int8, d.refobjsubid)), '[]')
        FROM pg_depend d JOIN pg_attribute a ON a.attrelid = d.refobjid AND a.attnum = d.refobjsubid JOIN pg_type t ON t.oid = a.atttypid
        WHERE d.classid = 'pg_rewrite'::regclass AND d.objid = r.oid AND d.refclassid = 'pg_class'::regclass AND d.refobjsubid > 0
          AND (a.attnotnull OR t.typtype = 'd' AND t.typnotnull))) ORDER BY v.oid), '[]')
    FROM views v JOIN pg_rewrite r ON r.ev_class = v.oid AND r.rulename = '_RETURN'),
  'stands', (SELECT coalesce(json_agg(json_build_array(s.oid::int8, s.shown::int8, s.named::int8) ORDER BY s.oid), '[]') FROM stands s),
  'types', (SELECT coalesce(json_agg(json_build_object(
      'oid', t.oid::int8, 'schema', n.nspname, 'name', t.typname, 'kind', t.typtype::text, 'category', t.typcategory::text,
      'element', CASE WHEN t.typcategory = 'A' THEN t.typelem::int8 END, 'relation', nullif(t.typrelid, 0)::int8,
      'relation_kind', (SELECT c.relkind::text FROM pg_class c WHERE c.oid = t.typrelid),
      'labels', (SELECT json_agg(e.enumlabel ORDER BY e.enumsortorder) FROM pg_enum e WHERE e.enumtypid = t.oid)) ORDER BY t.oid), '[]')
    FROM written w JOIN pg_type t ON t.oid = w.oid JOIN pg_namespace n ON n.oid = t.typnamespace)
)::text";

/// The answer of [`MORE`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct More {
    /// By the id of a function : its arguments, and what it gives.
    signatures: BTreeMap<i64, (String, String)>,
    /// The columns of views which are never null.
    never_null: BTreeSet<(i64, i64)>,
    /// By the id of a type : what a column of it is written as, what anything else of it is.
    stands: BTreeMap<i64, (Option<i64>, Option<i64>)>,
    types: BTreeMap<i64, Type>,
}

impl More {
    /// From the JSON the statement gives.
    ///
    /// # Errors
    ///
    /// When the text is not what the statement gives.
    pub fn from_json(text: &str) -> Result<Self, String> {
        #[derive(serde::Deserialize)]
        struct Found {
            signatures: BTreeMap<String, (String, String)>,
            views: Vec<super::never_null::View>,
            stands: Vec<(i64, Option<i64>, Option<i64>)>,
            types: Vec<Written>,
        }
        #[derive(serde::Deserialize)]
        struct Written {
            oid: i64,
            schema: String,
            name: String,
            kind: char,
            category: char,
            element: Option<i64>,
            relation: Option<i64>,
            relation_kind: Option<char>,
            labels: Option<Vec<String>>,
        }
        let found: Found =
            serde_json::from_str(text).map_err(|error| format!("the database can not be read : {error}"))?;
        let type_of = |one: Written| Type {
            oid: one.oid,
            schema: one.schema,
            name: one.name,
            kind: one.kind,
            category: one.category,
            element: one.element,
            relation: one.relation,
            relation_kind: one.relation_kind,
            base: None,
            made_of: None,
            formatted: String::new(),
            labels: one.labels.unwrap_or_default(),
            attributes: Vec::new(),
        };
        Ok(Self {
            signatures: found
                .signatures
                .into_iter()
                .filter_map(|(oid, texts)| Some((oid.parse().ok()?, texts)))
                .collect(),
            never_null: super::never_null::columns_of(&found.views),
            stands: found.stands.into_iter().map(|(oid, shown, named)| (oid, (shown, named))).collect(),
            types: found.types.into_iter().map(|one| (one.oid, type_of(one))).collect(),
        })
    }

    /// The order of two ways to call a function of one name : their arguments, then what they give, then their ids.
    fn order(&self, a: &Function, b: &Function) -> Ordering {
        let texts = |function: &Function| self.signatures.get(&function.oid).cloned().unwrap_or_default();
        let ((arguments_a, gives_a), (arguments_b, gives_b)) = (texts(a), texts(b));
        by_name(&arguments_a, &arguments_b).then_with(|| by_name(&gives_a, &gives_b)).then_with(|| a.oid.cmp(&b.oid))
    }
}

/// Whether a line of the comment of a column is this word and nothing else : what a person says of it where PostgreSQL can not
/// know (`@notNull` : a column of a view which is never null ; `@hasDefault` : one something else than a default fills, a trigger).
fn is_said(column: &Column, word: &str) -> bool {
    column.comment.as_deref().is_some_and(|comment| comment.lines().any(|line| line.trim() == word))
}

/// The text of `database.types.ts` for `schemas`, in their order of names. A schema the database does not have is left out
/// ([`SchemaCache::missing`] names it).
#[must_use]
pub fn database_types(cache: &SchemaCache, schemas: &[String], more: &More) -> String {
    let mut sorted: Vec<&String> = schemas.iter().filter(|schema| !cache.missing.contains(schema)).collect();
    sorted.sort();
    sorted.dedup();
    let mut out = String::new();
    out.push_str(
        "\nexport type Json = string | number | boolean | null | { [key: string]: Json | undefined } | Json[]\n\n",
    );
    out.push_str("export type Database = {\n  \n  ");
    let context = Context { cache, schemas: &sorted, more };
    let parts: Vec<String> = sorted.iter().map(|schema| schema_block(&context, schema)).collect();
    out.push_str(&parts.join(","));
    out.push_str("\n}\n\n");
    // `public` is the schema the helpers read first ; without it, the first one.
    let first = if sorted.iter().any(|schema| *schema == "public") {
        "public"
    } else {
        sorted.first().map_or("public", |schema| schema)
    };
    out.push_str(&HELPERS.replacen("\"public\"", &json_text(first), 1));
    out.push_str("export const Constants = {\n  ");
    let constants: Vec<String> = sorted.iter().map(|schema| constants_block(cache, schema)).collect();
    out.push_str(&constants.join(","));
    out.push_str("\n} as const\n");
    out
}

/// What follows the `Database` type : the helpers `Tables`, `TablesInsert`, `TablesUpdate`, `Enums`, `CompositeTypes`.
const HELPERS: &str = r#"type DatabaseWithoutInternals = Omit<Database, '__InternalSupabase'>

type DefaultSchema = DatabaseWithoutInternals[Extract<keyof Database, "public">]

export type Tables<
  DefaultSchemaTableNameOrOptions extends
    | keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
        DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? (DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"] &
      DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Views"])[TableName] extends {
      Row: infer R
    }
    ? R
    : never
  : DefaultSchemaTableNameOrOptions extends keyof (DefaultSchema["Tables"] & DefaultSchema["Views"])
  ? (DefaultSchema["Tables"] & DefaultSchema["Views"])[DefaultSchemaTableNameOrOptions] extends {
      Row: infer R
    }
    ? R
    : never
  : never

export type TablesInsert<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Insert: infer I
    }
    ? I
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
  ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
      Insert: infer I
    }
    ? I
    : never
  : never

export type TablesUpdate<
  DefaultSchemaTableNameOrOptions extends
    | keyof DefaultSchema["Tables"]
    | { schema: keyof DatabaseWithoutInternals },
  TableName extends DefaultSchemaTableNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"]
    : never = never
> = DefaultSchemaTableNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaTableNameOrOptions["schema"]]["Tables"][TableName] extends {
      Update: infer U
    }
    ? U
    : never
  : DefaultSchemaTableNameOrOptions extends keyof DefaultSchema["Tables"]
  ? DefaultSchema["Tables"][DefaultSchemaTableNameOrOptions] extends {
      Update: infer U
    }
    ? U
    : never
  : never

export type Enums<
  DefaultSchemaEnumNameOrOptions extends
    | keyof DefaultSchema["Enums"]
    | { schema: keyof DatabaseWithoutInternals },
  EnumName extends DefaultSchemaEnumNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"]
    : never = never
> = DefaultSchemaEnumNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[DefaultSchemaEnumNameOrOptions["schema"]]["Enums"][EnumName]
  : DefaultSchemaEnumNameOrOptions extends keyof DefaultSchema["Enums"]
  ? DefaultSchema["Enums"][DefaultSchemaEnumNameOrOptions]
  : never

export type CompositeTypes<
  PublicCompositeTypeNameOrOptions extends
    | keyof DefaultSchema["CompositeTypes"]
    | { schema: keyof DatabaseWithoutInternals },
  CompositeTypeName extends PublicCompositeTypeNameOrOptions extends {
    schema: keyof DatabaseWithoutInternals
  }
    ? keyof DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"]
    : never = never
> = PublicCompositeTypeNameOrOptions extends { schema: keyof DatabaseWithoutInternals }
  ? DatabaseWithoutInternals[PublicCompositeTypeNameOrOptions["schema"]]["CompositeTypes"][CompositeTypeName]
  : PublicCompositeTypeNameOrOptions extends keyof DefaultSchema["CompositeTypes"]
  ? DefaultSchema["CompositeTypes"][PublicCompositeTypeNameOrOptions]
  : never

"#;

/// A text as JSON writes it.
fn json_text(text: &str) -> String {
    serde_json::Value::String(text.to_owned()).to_string()
}

/// The part of one schema in `Database`.
fn schema_block(context: &Context<'_>, schema: &str) -> String {
    let cache = context.cache;
    let mut tables: Vec<&Table> =
        cache.tables.iter().filter(|table| table.schema == schema && !table.kind.is_view()).collect();
    tables.sort_by(|a, b| by_name(&a.name, &b.name));
    let mut views: Vec<&Table> =
        cache.tables.iter().filter(|table| table.schema == schema && table.kind.is_view()).collect();
    views.sort_by(|a, b| by_name(&a.name, &b.name));
    let functions = context.functions_of(schema);
    let mut enums: Vec<(&str, &[String])> = cache
        .types
        .values()
        .filter(|found| found.schema == schema && found.kind == 'e')
        .map(|found| (found.name.as_str(), found.labels.as_slice()))
        .collect();
    enums.sort_by(|a, b| by_name(a.0, b.0));
    enums.dedup_by(|a, b| a.0 == b.0);
    let mut composites: Vec<&Type> = cache
        .types
        .values()
        .filter(|found| found.schema == schema && found.kind == 'c' && found.relation_kind == Some('c'))
        .collect();
    composites.sort_by(|a, b| by_name(&a.name, &b.name));

    let mut out = format!("{}: {{\n          Tables: {{\n", json_text(schema));
    if tables.is_empty() {
        out.push_str("            [_ in never]: never");
    } else {
        out.push_str("            ");
        let parts: Vec<String> = tables.iter().map(|table| table_block(context, table, &functions)).collect();
        out.push_str(&parts.join(","));
    }
    out.push_str("\n          }\n          Views: {\n");
    if views.is_empty() {
        out.push_str("            [_ in never]: never");
    } else {
        out.push_str("            ");
        let parts: Vec<String> = views.iter().map(|view| table_block(context, view, &functions)).collect();
        out.push_str(&parts.join(","));
    }
    out.push_str("\n          }\n          Functions: {\n");
    if functions.is_empty() {
        out.push_str("            [_ in never]: never");
    } else {
        out.push_str("            ");
        // The functions of one name stand together, each a way to call it.
        let parts: Vec<String> = functions
            .chunk_by(|a, b| a.name == b.name)
            .map(|ways| {
                let calls: Vec<String> = ways.iter().map(|function| function_block(context, ways, function)).collect();
                format!("{}:\n{}", json_text(&ways[0].name), calls.join(" |\n"))
            })
            .collect();
        out.push_str(&parts.join(",\n"));
    }
    out.push_str("\n          }\n          Enums: {\n");
    if enums.is_empty() {
        out.push_str("            [_ in never]: never");
    } else {
        out.push_str("            ");
        let parts: Vec<String> = enums
            .iter()
            .map(|(name, labels)| {
                format!(
                    "{}: {}",
                    json_text(name),
                    labels.iter().map(|label| json_text(label)).collect::<Vec<_>>().join("|")
                )
            })
            .collect();
        out.push_str(&parts.join(","));
    }
    out.push_str("\n          }\n          CompositeTypes: {\n");
    if composites.is_empty() {
        out.push_str("            [_ in never]: never");
    } else {
        out.push_str("            ");
        let parts: Vec<String> = composites
            .iter()
            .map(|composite| {
                let attributes: Vec<String> = composite
                    .attributes
                    .iter()
                    .map(|(name, type_oid)| {
                        format!("{}: {}", json_text(name), nullable(context.named_type(*type_oid), true))
                    })
                    .collect();
                format!(
                    "{}: {{\n                        {}\n                      }}",
                    json_text(&composite.name),
                    attributes.join(",")
                )
            })
            .collect();
        out.push_str(&parts.join(","));
    }
    out.push_str("\n          }\n        }");
    out
}

/// What the types need of the cache.
struct Context<'a> {
    cache: &'a SchemaCache,
    schemas: &'a [&'a String],
    more: &'a More,
}

impl Context<'_> {
    /// The functions of a schema which are in the types, by their names, the ways to call one in their order.
    fn functions_of(&self, schema: &str) -> Vec<&Function> {
        let mut functions: Vec<&Function> = self
            .cache
            .functions
            .iter()
            .filter(|function| function.schema == schema && self.is_written(function))
            .collect();
        functions.sort_by(|a, b| by_name(&a.name, &b.name).then_with(|| self.more.order(a, b)));
        functions
    }

    /// Whether a function is in the types : no trigger, and one the REST API can call. Each of its arguments has a name ;
    /// or its only one has none, and takes the whole body (`json`, `jsonb`, `text`) or a row.
    fn is_written(&self, function: &Function) -> bool {
        let is_trigger = matches!(&function.returns, Returns::Other { type_oid, .. }
            if self.cache.type_of(*type_oid).is_some_and(|found| matches!(found.name.as_str(), "trigger" | "event_trigger")));
        if is_trigger {
            return false;
        }
        // `json`, `jsonb`, `text`
        let takes_a_body = |argument: &Argument| matches!(argument.type_oid, 114 | 3802 | 25);
        let arguments = &function.arguments;
        arguments.iter().all(|one| !one.name.is_empty() || one.has_default && takes_a_body(one))
            || matches!(arguments.as_slice(), [one] if takes_a_body(one) || self.is_row(one.type_oid))
    }

    /// Whether a type is the one of a row, of a table, a view or `create type … as (…)`.
    fn is_row(&self, type_oid: i64) -> bool {
        self.cache.type_of(type_oid).is_some_and(|found| found.relation.is_some())
    }

    /// A type : of the catalog, or one a domain is made of.
    fn type_of(&self, oid: i64) -> Option<&Type> {
        self.cache.type_of(oid).or_else(|| self.more.types.get(&oid))
    }

    /// The TypeScript type of an argument, of what a function gives, of an attribute : a domain is the type at its end.
    fn named_type(&self, oid: i64) -> String {
        self.written(self.end_of(oid))
    }

    /// The type an argument is written as : its own, or the one at the end of the domains it is made of.
    fn end_of(&self, oid: i64) -> i64 {
        self.more.stands.get(&oid).and_then(|(_, named)| *named).unwrap_or(oid)
    }

    /// The TypeScript type of a type as its name says it (`pgTypeToTsType` of the CLI).
    fn written(&self, oid: i64) -> String {
        let Some(found) = self.type_of(oid) else { return "unknown".to_owned() };
        match found.name.as_str() {
            "bool" => return "boolean".to_owned(),
            "int2" | "int4" | "int8" | "float4" | "float8" | "numeric" => return "number".to_owned(),
            "bytea" | "bpchar" | "varchar" | "date" | "text" | "citext" | "time" | "timetz" | "timestamp"
            | "timestamptz" | "uuid" | "vector" | "interval" => return "string".to_owned(),
            "json" | "jsonb" => return "Json".to_owned(),
            "void" => return "undefined".to_owned(),
            "record" => return "Record<string, unknown>".to_owned(),
            _ => {}
        }
        // (Only a list has a name which begins so : a domain which is made of a list is of the same category.)
        if found.name.starts_with('_')
            && let Some(element) = found.element
        {
            return format!("({})[]", self.written(element));
        }
        let is_listed = self.schemas.iter().any(|schema| **schema == found.schema);
        if found.kind == 'e' {
            if is_listed {
                return format!("Database[{}]['Enums'][{}]", json_text(&found.schema), json_text(&found.name));
            }
            return found.labels.iter().map(|label| json_text(label)).collect::<Vec<_>>().join("|");
        }
        if found.kind == 'c' && is_listed {
            if found.relation_kind == Some('c') {
                return format!("Database[{}]['CompositeTypes'][{}]", json_text(&found.schema), json_text(&found.name));
            }
            return format!("{}['Row']", relation_type(found));
        }
        "unknown".to_owned()
    }

    /// The TypeScript type of a column : the one its domain is made of, one step down.
    fn column_type(&self, oid: i64) -> String {
        self.written(self.more.stands.get(&oid).and_then(|(shown, _)| *shown).unwrap_or(oid))
    }

    /// The type of an argument : a row is asked without the fields its functions compute.
    fn argument_type(&self, argument: &Argument) -> String {
        let ts = self.named_type(argument.type_oid);
        if let Some(found) = self.type_of(self.end_of(argument.type_oid))
            && !argument.name.is_empty()
            && found.kind == 'c'
            && ts.ends_with("['Row']")
        {
            return format!("Omit<{ts}, {}['ComputedFields']>", relation_type(found));
        }
        ts
    }

    /// The type of a column in a `Row`.
    fn row_type(&self, column: &Column, may_be_null: bool) -> String {
        nullable(self.column_type(column.type_oid), may_be_null)
    }

    /// Whether a column of a table or a view may be null.
    fn nullable(&self, table: &Table, column: &Column) -> bool {
        let is_never = |oid: i64| self.more.never_null.contains(&(oid, column.position)) || is_said(column, "@notNull");
        !column.not_null && !(table.kind.is_view() && is_never(table.oid))
    }

    /// The columns of a table with their types, by their names.
    fn fields_of(&self, table: &Table) -> Vec<String> {
        in_order(&table.columns, |column| &column.name)
            .into_iter()
            .map(|column| {
                format!("{}: {}", json_text(&column.name), self.row_type(column, self.nullable(table, column)))
            })
            .collect()
    }

    /// What a function gives, without the `[]` of a set.
    fn given(&self, function: &Function) -> String {
        match &function.returns {
            Returns::Void => "undefined".to_owned(),
            Returns::Rows { relation, type_oid, .. } => {
                match self.cache.table(&relation.0, &relation.1).filter(|table| table.schema == function.schema) {
                    Some(table) => {
                        format!("{{\n              {}\n            }}", self.fields_of(table).join(",\n"))
                    }
                    None => self.named_type(*type_oid),
                }
            }
            Returns::Columns { columns, table: true, .. } => {
                let fields: Vec<String> = in_order(columns, |(name, _)| name)
                    .into_iter()
                    .map(|(name, type_oid)| format!("{}: {}", json_text(name), self.named_type(*type_oid)))
                    .collect();
                format!("{{\n              {}\n            }}", fields.join(","))
            }
            // One `out` argument : the function returns its type, and PostgreSQL says nothing else of it.
            Returns::Columns { columns, .. } => match columns.as_slice() {
                [(_, type_oid)] => self.named_type(*type_oid),
                _ => "Record<string, unknown>".to_owned(),
            },
            Returns::Scalar { type_oid, .. } | Returns::Other { type_oid, .. } => self.named_type(*type_oid),
        }
    }

    /// The functions which compute a field of the rows of a table : their only argument is such a row, they stand in the
    /// schema of the table, and no column has their name.
    fn computed_fields<'a>(&self, table: &Table, functions: &[&'a Function]) -> Vec<&'a Function> {
        let mut found: Vec<&Function> = Vec::new();
        for function in functions {
            let [argument] = function.arguments.as_slice() else { continue };
            let row = self.cache.type_of(argument.type_oid).and_then(|found| found.relation);
            if row == Some(table.oid)
                && table.column(&function.name).is_none()
                && found.last().is_none_or(|last| last.name != function.name)
            {
                found.push(function);
            }
        }
        found
    }

    /// Why a way to call a function can not be called, when it can not : PostgREST can not tell it from another one of its
    /// name, or it takes a row which has no name.
    fn refused(&self, ways: &[&Function], function: &Function) -> Option<String> {
        const ADVICE: &str = "Try renaming the parameters or the function itself in the database so function overloading can be resolved";
        let name_of = |oid: i64| self.cache.type_of(oid).map_or("unknown", |found| found.name.as_str());
        let path = format!("{}.{}", function.schema, function.name);
        let others = || ways.iter().filter(|way| way.oid != function.oid);
        if function.arguments.is_empty()
            && let Some(other) =
                others().find(|way| matches!(way.arguments.as_slice(), [one] if one.name.is_empty() && one.has_default))
        {
            let gives = match &other.returns {
                Returns::Void => "void",
                Returns::Scalar { type_oid, .. } | Returns::Rows { type_oid, .. } | Returns::Other { type_oid, .. } => {
                    name_of(*type_oid)
                }
                Returns::Columns { .. } => "record",
            };
            return Some(format!(
                "Could not choose the best candidate function between: {path}(), {path}( => {gives}). {ADVICE}"
            ));
        }
        let [only] = function.arguments.as_slice() else { return None };
        if !only.name.is_empty() {
            let mut alike: Vec<&Argument> = others()
                .filter_map(|way| match way.arguments.as_slice() {
                    [one] if one.name == only.name && one.type_oid != only.type_oid => Some(one),
                    _ => None,
                })
                .collect();
            if alike.is_empty() {
                return None;
            }
            alike.push(only);
            let place = |argument: &Argument| {
                self.cache
                    .type_of(argument.type_oid)
                    .map(|found| (found.schema.as_str(), found.name.as_str()))
                    .unwrap_or_default()
            };
            alike.sort_by(|a, b| {
                let ((schema_a, name_a), (schema_b, name_b)) = (place(a), place(b));
                by_name(schema_a, schema_b).then_with(|| by_name(name_a, name_b))
            });
            let calls: Vec<String> =
                alike.iter().map(|one| format!("{path}({} => {})", one.name, name_of(one.type_oid))).collect();
            return Some(format!(
                "Could not choose the best candidate function between: {}. {ADVICE}",
                calls.join(", ")
            ));
        }
        self.is_row(only.type_oid).then(|| {
            format!("the function {path} with parameter or with a single unnamed json/jsonb parameter, but no matches were found in the schema cache")
        })
    }
}

/// `Database["public"]['Tables']["tasks"]` : where the types hold the table or the view of a type.
fn relation_type(found: &Type) -> String {
    let of = if matches!(found.relation_kind, Some('v' | 'm')) { "Views" } else { "Tables" };
    format!("Database[{}]['{of}'][{}]", json_text(&found.schema), json_text(&found.name))
}

/// A type which may be null, or not : ` | null` ; `unknown` takes null already, and JSON which may not be null is
/// `NonNullable<Json>`.
fn nullable(ts: String, may_be_null: bool) -> String {
    if ts == "Json" && !may_be_null {
        "NonNullable<Json>".to_owned()
    } else if may_be_null && ts != "unknown" {
        format!("{ts} | null")
    } else {
        ts
    }
}

/// Items in the order of their names.
fn in_order<T>(items: &[T], name: impl Fn(&T) -> &str) -> Vec<&T> {
    let mut sorted: Vec<&T> = items.iter().collect();
    sorted.sort_by(|a, b| by_name(name(a), name(b)));
    sorted
}

/// The order of the names in the file : the one of JavaScript's `Intl.Collator("en")`, which puts punctuation before digits
/// and those before letters, and looks at the case only to tell equal names apart (the small letter first).
fn by_name(a: &str, b: &str) -> Ordering {
    /// The punctuation of ASCII, as ICU orders it.
    const PUNCTUATION: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    let folded = |name: &str| -> Vec<(u8, usize, char)> {
        name.chars()
            .map(|letter| {
                if let Some(rank) = PUNCTUATION.find(letter) {
                    (0, rank, ' ')
                } else if letter.is_alphabetic() {
                    (3, 0, letter.to_lowercase().next().unwrap_or(letter))
                } else if letter.is_numeric() {
                    (2, 0, letter)
                } else {
                    (1, 0, letter)
                }
            })
            .collect()
    };
    let capitals = |name: &str| -> Vec<bool> { name.chars().map(char::is_uppercase).collect() };
    folded(a).cmp(&folded(b)).then_with(|| capitals(a).cmp(&capitals(b)))
}

/// One table or view : its rows, with the fields its functions compute, and what a write gives.
fn table_block(context: &Context<'_>, table: &Table, functions: &[&Function]) -> String {
    let columns = in_order(&table.columns, |column| &column.name);
    let computed = context.computed_fields(table, functions);
    let mut row = context.fields_of(table);
    row.extend(
        computed.iter().map(|field| format!("{}: {}", json_text(&field.name), nullable(context.given(field), true))),
    );
    let computed: Vec<String> = computed.iter().map(|field| json_text(&field.name)).collect();
    let mut out = format!(
        "{}: {{\n                  Row: {{\n                    {}\n                  }}\n                  ComputedFields: {}\n                  ",
        json_text(&table.name),
        row.join(","),
        if computed.is_empty() { "never".to_owned() } else { computed.join(" | ") }
    );
    if table.kind.is_view() {
        // A view says nothing of what must be given : every column which can be written may be left out, or null.
        let given: Vec<String> = columns
            .iter()
            .map(|column| {
                let ts = if column.writable { context.row_type(column, true) } else { "never".to_owned() };
                format!("{}?: {ts}", json_text(&column.name))
            })
            .collect();
        let given = given.join(",");
        for (write, can) in [("Insert", table.insertable), ("Update", table.updatable)] {
            if can {
                let _ = write!(
                    out,
                    "{write}: {{\n                           {given}\n                         }}\n                        "
                );
            }
        }
    } else {
        let insert: Vec<String> = columns
            .iter()
            .map(|column| {
                let name = json_text(&column.name);
                if matches!(column.generated, Generated::IdentityAlways | Generated::Stored) {
                    return format!("{name}?: never");
                }
                let nullable = context.nullable(table, column);
                let optional = nullable
                    || column.default.is_some()
                    || matches!(column.generated, Generated::IdentityByDefault)
                    || is_said(column, "@hasDefault");
                format!("{name}{}: {}", if optional { "?" } else { "" }, context.row_type(column, nullable))
            })
            .collect();
        let update: Vec<String> = columns
            .iter()
            .map(|column| {
                let name = json_text(&column.name);
                if matches!(column.generated, Generated::IdentityAlways | Generated::Stored) {
                    return format!("{name}?: never");
                }
                format!("{name}?: {}", context.row_type(column, context.nullable(table, column)))
            })
            .collect();
        let _ = write!(
            out,
            "Insert: {{\n                    {}\n                  }}\n                  Update: {{\n                    {}\n                  }}\n                  ",
            insert.join(","),
            update.join(",")
        );
    }
    let mut relationships: Vec<&Relationship> = context
        .cache
        .relationships_from(&table.schema, &table.name)
        .filter(|relationship| {
            matches!(relationship.cardinality, Cardinality::ManyToOne | Cardinality::OneToOne { holds: true })
                && relationship.foreign_table.0 == table.schema
        })
        .collect();
    relationships.sort_by(|a, b| {
        by_name(&a.constraint, &b.constraint).then_with(|| by_name(&a.foreign_table.1, &b.foreign_table.1))
    });
    out.push_str("Relationships: [\n                    ");
    let items: Vec<String> = relationships
        .iter()
        .map(|relationship| {
            let own: Vec<&str> = relationship.columns.iter().map(|(own, _)| own.as_str()).collect();
            let foreign: Vec<&str> = relationship.columns.iter().map(|(_, foreign)| foreign.as_str()).collect();
            format!(
                "{{\n      foreignKeyName: {}\n      columns: {}\nisOneToOne: {}\n      referencedRelation: {}\n      referencedColumns: {}\n    }}",
                json_text(&relationship.constraint),
                serde_json::to_string(&own).unwrap_or_default(),
                matches!(relationship.cardinality, Cardinality::OneToOne { .. }),
                json_text(&relationship.foreign_table.1),
                serde_json::to_string(&foreign).unwrap_or_default()
            )
        })
        .collect();
    out.push_str(&items.join(","));
    out.push_str("\n                  ]\n                }");
    out
}

/// One of the `ways` to call a function.
fn function_block(context: &Context<'_>, ways: &[&Function], function: &Function) -> String {
    let arguments = if function.arguments.is_empty() {
        "Record<PropertyKey, never>".to_owned()
    } else {
        let parts: Vec<String> = in_order(&function.arguments, |argument| &argument.name)
            .into_iter()
            .map(|argument| {
                format!(
                    "{}{}: {}",
                    json_text(&argument.name),
                    if argument.has_default { "?" } else { "" },
                    context.argument_type(argument)
                )
            })
            .collect();
        format!("{{ {} }}", parts.join(","))
    };
    let set = function.returns.is_set();
    // Rows of a table, a view or a composite type : what a relationship of the function reaches. One row at most without
    // `setof`, or with `rows 1`.
    let one_row = !function.returns.is_set() || function.one_row;
    let options = if let Returns::Rows { relation, .. } = &function.returns {
        let from = match function.arguments.as_slice() {
            [argument] if context.is_row(argument.type_oid) => {
                context.cache.type_of(argument.type_oid).map(|found| {
                    // (Supabase writes it as a session does which looks into `public` and `extensions`.)
                    let written = found.formatted.as_str();
                    let near = written.strip_prefix("public.").or_else(|| written.strip_prefix("extensions."));
                    near.unwrap_or(written).to_owned()
                })
            }
            _ => None,
        };
        format!(
            "SetofOptions: {{\n        from: {}\n        to: {}\n        isOneToOne: {one_row}\n        isSetofReturn: {set}\n      }}",
            json_text(from.as_deref().unwrap_or("*")),
            json_text(&relation.1)
        )
    } else {
        String::new()
    };
    let returns = match context.refused(ways, function) {
        Some(why) => format!("{{ error: true }} & {}", json_text(&why)),
        None if set && (options.is_empty() || !one_row) => format!("{}[]", context.given(function)),
        None => context.given(function),
    };
    format!("{{ Args: {arguments}; Returns: {returns}\n                          {options} }}")
}

/// The part of one schema in `Constants`.
fn constants_block(cache: &SchemaCache, schema: &str) -> String {
    let mut enums: Vec<(&str, &[String])> = cache
        .types
        .values()
        .filter(|found| found.schema == schema && found.kind == 'e')
        .map(|found| (found.name.as_str(), found.labels.as_slice()))
        .collect();
    enums.sort_by(|a, b| by_name(a.0, b.0));
    enums.dedup_by(|a, b| a.0 == b.0);
    let parts: Vec<String> = enums
        .iter()
        .map(|(name, labels)| {
            format!(
                "{}: [{}]",
                json_text(name),
                labels.iter().map(|label| json_text(label)).collect::<Vec<_>>().join(", ")
            )
        })
        .collect();
    format!("{}: {{\n          Enums: {{\n            {}\n          }}\n        }}", json_text(schema), parts.join(","))
}
