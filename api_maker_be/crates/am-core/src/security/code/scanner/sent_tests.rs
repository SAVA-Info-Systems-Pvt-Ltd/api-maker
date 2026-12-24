use am_sandbox::Family;

use super::super::tests::{API, rules};

/// Whether a statement of SQL of the code of an API holds the text of the caller.
fn injects(code: &str) -> bool {
    rules(code, Family::JavaScript, API).contains(&"CODE_SQL_INJECTION")
}

/// What the caller only chooses, a number, a length : the statement holds no text of the caller. A field whose name is a
/// word for a number is a text all the same.
#[test]
fn a_statement_holds_the_text_of_the_caller_or_does_not() {
    let sql = |text: &str| format!("const id = g.req.body.id;\nawait g.sys.system.executeQuery({{ query: {text} }});");
    for text in [
        "`SELECT * FROM a WHERE id = ${id}`",
        "'SELECT * FROM a WHERE id = ' + id",
        "'SELECT * FROM a WHERE id = '.concat(id)",
        "`SELECT * FROM a WHERE id = ${id.trim()}`",
        "`SELECT * FROM a WHERE id = ${clean(id)}`",
        "`SELECT * FROM a WHERE id = ${String(id)}`",
        "`SELECT * FROM a WHERE id = ${id ? id : 'x'}`",
        "`SELECT * FROM a WHERE id = ${id ?? 'x'}`",
        "`SELECT * FROM a LIMIT ${g.req.body.size}`",
        "`SELECT * FROM a LIMIT ${g.req.query.count}`",
        "`SELECT * FROM a LIMIT ${g.req.body.length}`",
        "`SELECT * FROM a WHERE id IN (${g.req.body.ids.map((one) => `'${one}'`).join(',')})`",
        "['SELECT * FROM a WHERE id =', id].join(' ')",
    ] {
        assert!(injects(&sql(text)), "{text}");
    }
    for text in [
        "`SELECT * FROM a LIMIT ${Number(id)}`",
        "`SELECT * FROM a LIMIT ${+id}`",
        "`SELECT * FROM a LIMIT ${parseInt(id, 10) || 20}`",
        "`SELECT * FROM a LIMIT ${Math.min(Number(id), 100)}`",
        "`SELECT * FROM a LIMIT ${g.req.body.ids.length}`",
        "`SELECT * FROM ${id === 'a' ? 'orders' : 'items'}`",
        "`SELECT * FROM ${id ? 'orders' : 'items'}`",
        "`SELECT * FROM ${TABLES[id]}`",
        "'SELECT * FROM a WHERE id = ?', params: [id]",
        "`SELECT * FROM ${TABLE} WHERE id = ?`, params: [id]",
        "'SELECT * FROM ' + (id === 'a' ? 'orders' : 'items')",
    ] {
        assert!(!injects(&sql(text)), "{text}");
    }
    // Through names.
    assert!(!injects(
        "const n = Number(g.req.body.n);\nawait g.sys.system.executeQuery({ query: `SELECT * FROM a LIMIT ${n}` });"
    ));
    assert!(!injects(
        "const n = g.req.body.list.length;\nawait g.sys.system.executeQuery({ query: `SELECT * FROM a LIMIT ${n}` });"
    ));
    assert!(injects(
        "const { name } = g.req.body;\nconst where = `name = '${name}'`;\nawait g.sys.system.executeQuery({ query: `SELECT * FROM a WHERE ${where}` });"
    ));
}

/// What a finding advises closes it : a value the code holds to a list, or to a pattern from its start to its end.
#[test]
fn a_value_which_is_held_to_a_list_or_a_pattern_first_is_no_text_of_the_caller() {
    let order = |check: &str| {
        format!(
            "const SORTS = ['name', 'price'];\nconst sort = g.req.query.sort;\n{check}\nawait g.sys.system.executeQuery({{ query: `SELECT * FROM a WHERE x = 1 ORDER BY ${{sort}}` }});"
        )
    };
    for check in [
        "if (!SORTS.includes(sort)) throw new Error('No such order');",
        "if (!/^[a-z_]+$/.test(sort)) throw new Error('No such order');",
        "if (!sort.match(/^[a-z_]+$/)) throw new Error('No such order');",
        "const isKnown = SORTS.includes(sort);\nif (!isKnown) throw new Error('No such order');",
    ] {
        assert!(!injects(&order(check)), "{check}");
    }
    for check in [
        "",
        "SORTS.includes(sort);",
        "if (!SORTS.includes(other)) throw new Error('No such order');",
        "if (!g.req.body.sorts.includes(sort)) throw new Error('No such order');",
        "if (!/[a-z_]+/.test(sort)) throw new Error('No such order');",
        "if (sort.includes('x')) throw new Error('No such order');",
    ] {
        assert!(injects(&order(check)), "{check}");
    }
    let choice = "const sort = SORTS.includes(g.req.query.sort) ? g.req.query.sort : 'name';\nawait g.sys.system.executeQuery({ query: `SELECT * FROM a WHERE x = 1 ORDER BY ${sort}` });";
    assert!(!injects(choice));
}

/// The report advises to keep the base name of a file : code which does has no finding.
#[test]
fn a_path_with_the_base_name_of_what_the_caller_sends_stays_in_its_folder() {
    for (code, closed) in [
        (
            "const name = NAME;\nfs.createReadStream(path.join(__dirname, 'uploads', name));",
            "path.basename(g.req.query.key)",
        ),
        (
            "import { readFile } from 'fs/promises';\nasync function main(g) {\n  return readFile(path.join('uploads', NAME));\n}\nmodule.exports = main;",
            "path.basename(String(g.req.query.key))",
        ),
    ] {
        let is_told =
            |name: &str| rules(&code.replace("NAME", name), Family::JavaScript, API).contains(&"CODE_PATH_TRAVERSAL");
        assert!(is_told("g.req.query.key"), "{code}");
        assert!(!is_told(closed), "{code}");
    }
}

/// The caller chooses the address when it says the host, not when it fills the path behind a host of the code.
#[test]
fn an_address_whose_host_is_in_the_code_is_not_chosen_by_the_caller() {
    let is_told = |code: &str| rules(code, Family::JavaScript, API).contains(&"CODE_SSRF");
    let call = |url: &str| {
        format!(
            "const id = g.req.body.id;\nconst BASE = 'https://api.partner.com';\nawait g.sys.system.callExternalApi({{ url: {url}, method: 'GET' }});"
        )
    };
    for url in [
        "id",
        "`${id}/orders`",
        "'https://' + id + '/orders'",
        "`https://${id}/orders`",
        "`https://${id}.partner.com/orders`",
        "'https://api.partner.com' + id",
        "`${BASE}${id}`",
        "BASE + id",
        "new URL(id, BASE)",
    ] {
        assert!(is_told(&call(url)), "{url}");
    }
    for url in [
        "`https://api.partner.com/orders/${id}`",
        "'https://api.partner.com/orders/' + id",
        "`${BASE}/orders/${id}`",
        "BASE + '/orders/' + id",
        "`https://api.partner.com/orders/${encodeURIComponent(id)}`",
        "`https://${encodeURIComponent(id)}.partner.com/orders`",
        "new URL(`https://api.partner.com/orders/${id}`)",
    ] {
        assert!(!is_told(&call(url)), "{url}");
    }
    let named = "const id = g.req.body.id;\nconst url = `https://api.partner.com/orders/${id}`;\nawait fetch(url);";
    assert!(!is_told(named));
    assert!(is_told(&named.replace("https://api.partner.com/orders/", "")));
}

/// What a loop hands on, and what a function gets which is called for each value.
#[test]
fn a_loop_and_a_function_called_for_each_value_hand_on_what_the_caller_sends() {
    for code in [
        "for (const row of g.req.body.rows) {\n  await g.sys.system.executeQuery({ query: `DELETE FROM a WHERE id = ${row.id}` });\n}",
        "for await (const { id } of g.req.body.rows) await g.sys.system.executeQuery({ query: `DELETE FROM a WHERE id = ${id}` });",
        "await Promise.all(g.req.body.rows.map((row) => g.sys.system.executeQuery({ query: `DELETE FROM a WHERE id = ${row.id}` })));",
        "g.req.body.rows.forEach(async function (row) {\n  await g.sys.system.executeQuery({ query: `DELETE FROM a WHERE id = ${row.id}` });\n});",
        "const all = g.req.body.rows.reduce((text, row) => text + row.id, '');\nawait g.sys.system.executeQuery({ query: `DELETE FROM a WHERE id IN (${all})` });",
        "const rows: Row[] = g.req.body.rows;\nfor (const row of rows) {\n  await g.sys.system.executeQuery<any>({ query: `DELETE FROM a WHERE id = ${row.id}` });\n}",
    ] {
        assert!(injects(code), "{code}");
    }
    // The rows of the code itself.
    for code in [
        "for (const row of ROWS) {\n  await g.sys.system.executeQuery({ query: `DELETE FROM a WHERE id = ${row.id}` });\n}",
        "ROWS.map((row) => g.sys.system.executeQuery({ query: `DELETE FROM a WHERE id = ${row.id}` }));\nreturn g.req.body.rows.length;",
    ] {
        assert!(!injects(code), "{code}");
    }
}
