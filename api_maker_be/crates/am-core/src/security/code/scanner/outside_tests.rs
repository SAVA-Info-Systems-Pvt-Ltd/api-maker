//! Addresses the code calls : one of the request, one which stands in a table, and the change which holds both to the
//! internet, in every language.

use super::super::library::{ClassCode, Library};
use super::*;

fn context() -> Context {
    Context {
        tables: vec![
            Table { table: "hooks".to_owned(), primary_key: Some("id".to_owned()), ..Table::default() },
            Table { table: "servers".to_owned(), primary_key: Some("id".to_owned()), ..Table::default() },
        ],
        owned_tables: vec![OwnedTable { table: "hooks".to_owned(), owner_column: "userId".to_owned() }],
        has_persons: true,
        ..Context::default()
    }
}

const CLASS: &str = "class Calls {
    base = 'https://api.partner.com/v1';
    host = 'https://api.partner.com';
    async send(g: any, url: string) { return g.sys.system.callExternalApi({ url, method: 'POST' }); }
    async ping(g: any, address: string) { return g.sys.system.callExternalApi({ url: `${address}/ping` }); }
    async partner(g: any, path: string) { return g.sys.system.callExternalApi({ url: this.base + path }); }
    async order(g: any, id: string) { return this.send(g, `${this.host}/orders/${id}`); }
    async domain(g: any, domain: string) { if (!/^[a-z0-9.-]+$/.test(domain)) throw new Error('No'); return g.sys.system.callExternalApi({ url: `https://${domain}/ping` }); }
}
export = new Calls();";

fn scan(code: &str, family: Family) -> Vec<Issue> {
    let class = ClassCode { name: "Calls", path: "shop/Calls".to_owned(), family: Family::JavaScript, code: CLASS };
    let (library, context) = (Library::of(vec![class]), context());
    let unit =
        Unit { name: "api", code, family, role: Role::CustomApi, public: false, tests_only: false, checked: false };
    Follow::new(&library, &context).scan(&unit).issues.into_iter().filter(|issue| issue.rule == "CODE_SSRF").collect()
}

fn of(body: &str) -> Vec<Issue> {
    scan(
        &format!(
            "import * as Calls from 'shop/Calls';\nasync function main(g: any) {{ {body} }}\nmodule.exports = main;"
        ),
        Family::JavaScript,
    )
}

const HOOK: &str = "const [hook] = await g.sys.db.query({ instance: 'sql', database: 'shop', collection: 'hooks', find: { userId: g.req.auth.authAMDB._id } });";

/// Who writes a row chooses the address in it : the table and the column are told, for the report to say who that is.
#[test]
fn an_address_which_stands_in_a_table_is_told_with_its_place() {
    let hook = |column: &str| Some(Stored { table: Some("hooks".to_owned()), column: Some(column.to_owned()) });
    for (body, stored) in [
        ("return g.sys.system.callExternalApi({ url: hook.url });", hook("url")),
        ("return fetch(hook.url);", hook("url")),
        ("return g.sys.system.callExternalApi({ url: `https://${hook.domain}/ping` });", hook("domain")),
        ("const { target } = hook; const url = target; return fetch(url);", hook("target")),
        ("const address = hook.url.trim(); return fetch(address + '/x');", hook("url")),
        ("return Calls.send(g, hook.url);", hook("url")),
        ("return Calls.ping(g, hook.address);", hook("address")),
    ] {
        let found = of(&format!("{HOOK} {body}"));
        let [issue] = found.as_slice() else { panic!("{body} : {found:?}") };
        assert_eq!(issue.stored, stored, "{body}");
        assert_eq!(issue.title.split(" (").next(), Some("The code calls an address which stands in a table"), "{body}");
    }
    // The host stands in the code, the address is held to a pattern or to the internet, or a row gives something else.
    for body in [
        "return g.sys.system.callExternalApi({ url: `https://api.partner.com/${hook.url}` });",
        "return Calls.partner(g, hook.url);",
        "return Calls.order(g, hook.id);",
        "return Calls.domain(g, hook.domain);",
        "return g.sys.system.callExternalApi({ url: hook.url, onlyPublicAddresses: true });",
        "return g.sys.system.callExternalApi({ url: 'https://api.partner.com', body: { url: hook.url } });",
        "if (!/^https:\\/\\/[a-z.]+$/.test(hook.url)) throw new Error('No'); return fetch(hook.url);",
        "return fetch(await g.sys.system.getSecret('partner.url'));",
    ] {
        let found = of(&format!("{HOOK} {body}"));
        assert!(found.is_empty(), "{body} : {found:?}");
    }
}

/// The example names the part of the request the code takes the address from, in the way it is sent.
#[test]
fn the_example_sends_what_the_code_reads() {
    let attack = |body: &str| of(body)[0].attack.clone().unwrap_or_default();
    let inside = "http://169.254.169.254/latest/meta-data/";
    for body in [
        "return fetch(g.req.body.hookUrl);",
        "const { hookUrl } = g.req.body; return g.sys.system.callExternalApi({ url: hookUrl });",
        "const url = String(g.req.body.hookUrl).trim(); return Calls.send(g, url);",
        "return Calls.ping(g, g.req.body.hookUrl);",
    ] {
        let told = attack(body);
        assert!(
            told.starts_with("curl -X <method> ") && told.contains(&format!("-d '{{\"hookUrl\": \"{inside}\"}}'")),
            "{body} : {told}"
        );
    }
    assert!(attack("return fetch(g.req.query.to);").contains(&format!("/<path>?to={inside}\"")));
    assert!(attack("return fetch(g.req.headers['x-target']);").contains(&format!("-H \"x-target: {inside}\"")));
}

/// The fix of a call adds the option, and the scan of the changed code finds nothing any more.
#[test]
fn the_fix_holds_the_call_to_the_internet() {
    for (family, code, fixed) in [
        (
            Family::JavaScript,
            "async function main(g) { return g.sys.system.callExternalApi({ url: g.req.body.url }); }\nmodule.exports = main;",
            "({ onlyPublicAddresses: true, url: g.req.body.url })",
        ),
        (
            Family::JavaScript,
            "async function main(g: any) { return g.sys.system.callExternalApi(<any>{ url: g.req.body.url }); }\nmodule.exports = main;",
            "(<any>{ onlyPublicAddresses: true, url: g.req.body.url })",
        ),
    ] {
        let found = scan(code, family);
        let [issue] = found.as_slice() else { panic!("{family:?} : {found:?}\n{code}") };
        let fix = issue.fix.as_ref().unwrap_or_else(|| panic!("{family:?} : no fix\n{code}"));
        let changed = format!("{}{}{}", &code[..fix.start], fix.replacement, &code[fix.end..]);
        assert!(changed.contains(fixed), "{family:?} : {changed}");
        assert!(scan(&changed, family).is_empty(), "{family:?} : {changed}");
        // The sample beside it does the same.
        assert!(
            issue
                .suggested
                .as_ref()
                .is_some_and(|sample| sample.to_lowercase().replace('_', "").contains("onlypublicaddresses"))
        );
    }
    // A call which is no `callExternalApi` has nothing to add : the text names the call which has.
    let found = of("return fetch(g.req.body.url);");
    assert!(found[0].fix.is_none() && found[0].remediation.contains("onlyPublicAddresses"));
}

/// A row which was found by an e-mail address of the request : the finding says so, and speaks of no ids.
#[test]
fn a_finding_says_what_the_row_was_found_by() {
    let told = |code: &str| {
        let (library, context) = (Library::of(Vec::new()), context());
        let unit = Unit {
            name: "api",
            code,
            family: Family::JavaScript,
            role: Role::CustomApi,
            public: true,
            tests_only: false,
            checked: false,
        };
        let found = Follow::new(&library, &context).scan(&unit).issues;
        let issue = found.into_iter().find(|issue| issue.rule == "CODE_ID_FROM_REQUEST").expect("told");
        (issue.title, issue.description)
    };
    let change = "g.sys.db.updateById({ instance: 'sql', database: 'shop', collection: 'servers', id: ID, updateData: { open: true } })";
    let (title, description) = told(&format!(
        "async function main(g) {{ const [row] = await g.sys.db.query({{ instance: 'sql', database: 'shop', collection: 'servers', find: {{ email: g.req.body.email, active: true }} }}); return {}; }}\nmodule.exports = main;",
        change.replace("ID", "row.id")
    ));
    assert_eq!(title, "The code changes any row it finds by \"email\" of the request");
    assert!(
        description.starts_with("The row is found by \"email\"") && !description.contains("walks the ids"),
        "{description}"
    );
    let (title, description) = told(&format!(
        "async function main(g) {{ return {}; }}\nmodule.exports = main;",
        change.replace("ID", "g.req.body.id")
    ));
    assert_eq!(title, "The code changes any row by an id the caller sends");
    assert!(description.contains("walks the ids"), "{description}");
}
