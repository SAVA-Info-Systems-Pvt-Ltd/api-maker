//! Packs the longest texts of the engine for the program : see the crate am-packed. Each is read now and then (a page of
//! the admin panel, the start of the server, a commit), none of them by the requests of the APIs.

fn main() {
    am_packed::build::pack(&[
        "assets/ajv_schemas.json",
        "assets/api_lists.json",
        "assets/default_content.json",
        "assets/faker_table.json",
        "assets/model_indexes.json",
        "assets/mysql_errors.json",
        "assets/routes.json",
        "assets/sample_data.json",
        "assets/standalone/am-types/types.ts",
        "assets/standalone/localClient.js",
        "src/supabase/machine/service_steps.sql",
        "src/supabase/machine/supabase_baseline.sql",
    ]);
}
