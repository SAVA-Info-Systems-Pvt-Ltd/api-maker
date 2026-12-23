//! `supabase gen types typescript` : the `Database` type of the schemas, as the Supabase CLI writes it (its typegen,
//! unformatted), byte for byte. `createClient<Database>(…)` keeps its types.

use std::fmt::Write as _;

use super::schema::{Cardinality, Column, Function, Generated, Relationship, Returns, SchemaCache, Table};

/// The text of `database.types.ts` for `schemas`, in their order of names.
#[must_use]
pub fn database_types(cache: &SchemaCache, schemas: &[String]) -> String {
    let mut sorted: Vec<&String> = schemas.iter().collect();
    sorted.sort();
    sorted.dedup();
    let mut out = String::new();
    out.push_str(
        "\nexport type Json = string | number | boolean | null | { [key: string]: Json | undefined } | Json[]\n\n",
    );
    out.push_str("export type Database = {\n  \n  ");
    let parts: Vec<String> = sorted.iter().map(|schema| schema_block(cache, schema, &sorted)).collect();
    out.push_str(&parts.join(","));
    out.push_str("\n}\n\n");
    // `public` is the schema the helpers read first ; without it, the first one.
    let first = if schemas.iter().any(|schema| schema == "public") {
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
fn schema_block(cache: &SchemaCache, schema: &str, schemas: &[&String]) -> String {
    let mut tables: Vec<&Table> =
        cache.tables.iter().filter(|table| table.schema == schema && !table.kind.is_view()).collect();
    tables.sort_by(|a, b| by_name(&a.name, &b.name));
    let mut views: Vec<&Table> =
        cache.tables.iter().filter(|table| table.schema == schema && table.kind.is_view()).collect();
    views.sort_by(|a, b| by_name(&a.name, &b.name));
    let mut functions: Vec<&Function> = cache
        .functions
        .iter()
        .filter(|function| function.schema == schema && shown_function(cache, function))
        .collect();
    functions.sort_by(|a, b| by_name(&a.name, &b.name));
    let mut enums: Vec<(&str, &[String])> = cache
        .types
        .values()
        .filter(|found| found.schema == schema && found.kind == 'e')
        .map(|found| (found.name.as_str(), found.labels.as_slice()))
        .collect();
    enums.sort_by(|a, b| by_name(a.0, b.0));
    enums.dedup_by(|a, b| a.0 == b.0);
    let mut composites: Vec<&super::schema::Type> = cache
        .types
        .values()
        .filter(|found| found.schema == schema && found.kind == 'c' && found.relation_kind == Some('c'))
        .collect();
    composites.sort_by(|a, b| by_name(&a.name, &b.name));

    let context = Context { cache, schemas };
    let mut out = format!("{}: {{\n          Tables: {{\n", json_text(schema));
    if tables.is_empty() {
        out.push_str("            [_ in never]: never");
    } else {
        out.push_str("            ");
        let parts: Vec<String> = tables.iter().map(|table| table_block(&context, table, true)).collect();
        out.push_str(&parts.join(","));
    }
    out.push_str("\n          }\n          Views: {\n");
    if views.is_empty() {
        out.push_str("            [_ in never]: never");
    } else {
        out.push_str("            ");
        let parts: Vec<String> =
            views.iter().map(|view| table_block(&context, view, view.insertable || view.updatable)).collect();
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
                let calls: Vec<String> = ways.iter().map(|function| function_block(&context, function)).collect();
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
                    .map(|(name, type_oid)| format!("{}: {} | null", json_text(name), context.ts_type(*type_oid)))
                    .collect();
                format!("{}: {{\n        {}\n      }}", json_text(&composite.name), attributes.join("\n"))
            })
            .collect();
        out.push_str(&parts.join(","));
    }
    out.push_str("\n          }\n        }");
    out
}

/// Whether a function is in the types : not a trigger, nor a function of a pseudo type other than `void` and
/// `record`.
fn shown_function(cache: &SchemaCache, function: &Function) -> bool {
    match &function.returns {
        Returns::Other { type_oid, .. } => cache.type_of(*type_oid).is_some_and(|found| found.name == "record"),
        _ => true,
    }
}

/// What the types need of the cache.
struct Context<'a> {
    cache: &'a SchemaCache,
    schemas: &'a [&'a String],
}

impl Context<'_> {
    /// The TypeScript type of a type of PostgreSQL (`pgTypeToTsType`).
    fn ts_type(&self, oid: i64) -> String {
        let Some(found) = self.cache.type_of(oid) else { return "unknown".to_owned() };
        let name = found.name.as_str();
        match name {
            "bool" => return "boolean".to_owned(),
            "int2" | "int4" | "int8" | "float4" | "float8" | "numeric" => return "number".to_owned(),
            "bytea" | "bpchar" | "varchar" | "date" | "text" | "citext" | "time" | "timetz" | "timestamp"
            | "timestamptz" | "uuid" | "vector" => return "string".to_owned(),
            "json" | "jsonb" => return "Json".to_owned(),
            "void" => return "undefined".to_owned(),
            "record" => return "Record<string, unknown>".to_owned(),
            _ => {}
        }
        if found.category == 'A'
            && let Some(element) = found.element
        {
            return format!("({})[]", self.ts_type(element));
        }
        if found.kind == 'e' {
            if self.schemas.iter().any(|schema| **schema == found.schema) {
                return format!("Database[{}]['Enums'][{}]", json_text(&found.schema), json_text(&found.name));
            }
            return found.labels.iter().map(|label| json_text(label)).collect::<Vec<_>>().join("|");
        }
        if found.kind == 'c'
            && found.relation_kind == Some('c')
            && self.schemas.iter().any(|schema| **schema == found.schema)
        {
            return format!("Database[{}]['CompositeTypes'][{}]", json_text(&found.schema), json_text(&found.name));
        }
        // A row of a table or a view, without the fields its functions compute.
        if found.kind == 'c' && self.schemas.iter().any(|schema| **schema == found.schema) {
            let of = match found.relation_kind {
                Some('v' | 'm') => "Views",
                _ => "Tables",
            };
            let relation = format!("Database[{}]['{of}'][{}]", json_text(&found.schema), json_text(&found.name));
            return format!("Omit<{relation}['Row'], {relation}['ComputedFields']>");
        }
        if found.kind == 'd'
            && let Some(base) = found.base
        {
            return self.ts_type(base);
        }
        "unknown".to_owned()
    }

    /// The type of a column in a `Row` : ` | null` when it may be null, `NonNullable<Json>` for JSON which may not.
    fn row_type(&self, column: &Column, nullable: bool) -> String {
        let ts = self.ts_type(column.type_oid);
        // `unknown` takes null already.
        if nullable && ts != "unknown" {
            format!("{ts} | null")
        } else if ts == "Json" {
            "NonNullable<Json>".to_owned()
        } else {
            ts
        }
    }

    /// Whether a column of a table or a view may be null.
    fn nullable(table: &Table, column: &Column) -> bool {
        if table.kind.is_view() { !column.shows_not_null } else { !column.not_null }
    }
}

/// The order of the names in the file : `localeCompare` of JavaScript, which puts punctuation before digits and those
/// before letters, and looks at the case only to tell equal names apart (the small letter first).
fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
    let folded = |name: &str| -> Vec<(u8, char)> {
        name.chars()
            .map(|letter| match letter {
                ' ' => (0, letter),
                // Before the other punctuation, as ICU has it.
                '_' => (1, letter),
                _ if letter.is_alphabetic() => (4, letter.to_lowercase().next().unwrap_or(letter)),
                _ if letter.is_numeric() => (3, letter),
                _ => (2, letter),
            })
            .collect()
    };
    let capitals = |name: &str| -> Vec<bool> { name.chars().map(char::is_uppercase).collect() };
    folded(a).cmp(&folded(b)).then_with(|| capitals(a).cmp(&capitals(b)))
}

/// One table or view.
fn table_block(context: &Context<'_>, table: &Table, writable: bool) -> String {
    let mut columns: Vec<&Column> = table.columns.iter().collect();
    columns.sort_by(|a, b| by_name(&a.name, &b.name));
    let row: Vec<String> = columns
        .iter()
        .map(|column| {
            format!("{}: {}", json_text(&column.name), context.row_type(column, Context::nullable(table, column)))
        })
        .collect();
    let mut out = format!(
        "{}: {{\n                  Row: {{\n                    {}\n                  }}\n                  ComputedFields: never\n",
        json_text(&table.name),
        row.join(",")
    );
    if writable && table.kind.is_view() {
        // A view says nothing of what must be given : every column which can be written may be left out, or null.
        let given: Vec<String> = columns
            .iter()
            .map(|column| {
                let ts = if column.writable { context.row_type(column, true) } else { "never".to_owned() };
                format!("{}?: {ts}", json_text(&column.name))
            })
            .collect();
        let given = given.join(",");
        let _ = write!(
            out,
            "                  Insert: {{\n                           {given}\n                         }}\n                        Update: {{\n                           {given}\n                         }}\n      "
        );
    } else if writable {
        let insert: Vec<String> = columns
            .iter()
            .map(|column| {
                let name = json_text(&column.name);
                if matches!(column.generated, Generated::IdentityAlways | Generated::Stored) {
                    return format!("{name}?: never");
                }
                let nullable = Context::nullable(table, column);
                let optional =
                    nullable || column.default.is_some() || matches!(column.generated, Generated::IdentityByDefault);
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
                format!("{name}?: {}", context.row_type(column, Context::nullable(table, column)))
            })
            .collect();
        let _ = write!(
            out,
            "                  Insert: {{\n                    {}\n                  }}\n                  Update: {{\n                    {}\n                  }}\n",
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
    out.push_str("                  Relationships: [\n                    ");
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

/// One way to call a function.
fn function_block(context: &Context<'_>, function: &Function) -> String {
    let mut named: Vec<&super::schema::Argument> =
        function.arguments.iter().filter(|argument| !argument.name.is_empty()).collect();
    named.sort_by(|a, b| by_name(&a.name, &b.name));
    let arguments = if named.is_empty() {
        "Record<PropertyKey, never>".to_owned()
    } else {
        let parts: Vec<String> = named
            .iter()
            .map(|argument| {
                format!(
                    "{}{}: {}",
                    json_text(&argument.name),
                    if argument.has_default { "?" } else { "" },
                    context.ts_type(argument.type_oid)
                )
            })
            .collect();
        format!("{{ {} }}", parts.join(","))
    };
    let (returns, setof) = match &function.returns {
        Returns::Void => ("undefined".to_owned(), None),
        Returns::Scalar { type_oid, set } => {
            let ts = context.ts_type(*type_oid);
            (if *set { format!("{ts}[]") } else { ts }, None)
        }
        Returns::Rows { relation, set, .. } => match context.cache.table(&relation.0, &relation.1) {
            Some(table) => {
                let mut columns: Vec<&Column> = table.columns.iter().collect();
                columns.sort_by(|a, b| by_name(&a.name, &b.name));
                let fields: Vec<String> = columns
                    .iter()
                    .map(|column| {
                        format!(
                            "{}: {}",
                            json_text(&column.name),
                            context.row_type(column, Context::nullable(table, column))
                        )
                    })
                    .collect();
                let object =
                    format!("{{\n              {}\n            }}{}", fields.join(",\n"), if *set { "[]" } else { "" });
                let options = format!(
                    "SetofOptions: {{\n        from: \"*\"\n        to: {}\n        isOneToOne: {}\n        isSetofReturn: {}\n      }}",
                    json_text(&table.name),
                    !*set,
                    *set
                );
                (object, Some(options))
            }
            None => ("unknown".to_owned(), None),
        },
        Returns::Columns { columns, set, table: true } => {
            let mut columns: Vec<&(String, i64)> = columns.iter().collect();
            columns.sort_by(|a, b| by_name(&a.0, &b.0));
            let fields: Vec<String> = columns
                .iter()
                .map(|(name, type_oid)| format!("{}: {}", json_text(name), context.ts_type(*type_oid)))
                .collect();
            (format!("{{\n              {}\n            }}{}", fields.join(","), if *set { "[]" } else { "" }), None)
        }
        // One `out` argument : the function returns its type, and PostgreSQL says nothing else of it.
        Returns::Columns { columns, set, .. } => {
            let ts = match columns.as_slice() {
                [(_, type_oid)] => context.ts_type(*type_oid),
                _ => "Record<string, unknown>".to_owned(),
            };
            (if *set { format!("{ts}[]") } else { ts }, None)
        }
        Returns::Other { set, .. } => (format!("Record<string, unknown>{}", if *set { "[]" } else { "" }), None),
    };
    format!("{{ Args: {arguments}; Returns: {returns}\n                          {} }}", setof.unwrap_or_default())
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
