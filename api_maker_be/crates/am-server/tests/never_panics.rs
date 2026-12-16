//! What reads a request answers every request : paths, query strings, headers and bodies made by chance, and good
//! ones broken by chance, never make a reader of this crate panic.

#[path = "../../am-value/tests/common/chance.rs"]
mod chance;

use am_server::{api, compress, public, routes, upload};
use bytes::Bytes;
use chance::{Chance, never_panics};
use http::{HeaderMap, HeaderName, HeaderValue, Method};

/// What a path and a query string are written with, and what breaks them.
const URL_PIECES: [&str; 52] = [
    "/",
    "//",
    "api",
    "gen",
    "schema",
    "custom-api",
    "system",
    "sites",
    "local-run",
    "admin",
    "db",
    "users",
    "get-by-id",
    "distinct",
    "stream",
    "query",
    "delete",
    "count",
    "aggregate",
    "update-by-id",
    "replace-by-id",
    "master-save",
    "save-single-or-multiple",
    "array-operations",
    "update-many",
    "query-stream",
    "?",
    "&",
    "=",
    "+",
    "%",
    "%2",
    "%2F",
    "%00",
    "%E0%A4",
    "%zz",
    "%C3%A9",
    "é",
    "😀",
    "..",
    ".",
    "#",
    ";",
    ":",
    "@",
    "[",
    "]",
    "{",
    "}",
    "find",
    "\u{0}",
    " ",
];

const GOOD_URLS: [&str; 8] = [
    "/api/gen/admin/mongo/shop/customers",
    "/api/gen/admin/mongo/shop/customers/get-by-id/5f1a/_id",
    "/api/schema/admin/mysql_8/inventory/products/distinct/name/asc",
    "/api/custom-api/admin/orders/list",
    "/api/system/admin/encrypt-data",
    "/api/sites/users/5f1a",
    "/api/gen/admin/mongo/shop/customers?find={name:'a',$or:[{age:{$gt:18}}]}&sort=-name&limit=10&skip=5&select=name,age&deep=[{s_key:'x'}]",
    "/api/gen/a/b/c/d/?a=1&a=2&b[]=3&c[d]=4&e=%7B%22f%22%3A1%7D&g",
];

const METHODS: [Method; 7] =
    [Method::GET, Method::POST, Method::PUT, Method::DELETE, Method::PATCH, Method::HEAD, Method::OPTIONS];

fn any_url(chance: &mut Chance) -> String {
    if chance.once_in(2) {
        let good = *chance.pick(&GOOD_URLS);
        chance.broken(good, &URL_PIECES)
    } else {
        chance.text(&URL_PIECES, 24)
    }
}

#[test]
fn any_path_is_a_route_or_none() {
    never_panics(
        "the routes of a path",
        100,
        8000,
        |chance| (chance.pick(&METHODS).clone(), any_url(chance)),
        |(method, url)| {
            let path = url.split(['?', '#']).next().unwrap_or_default();
            let _ = api::instance_route(method, path);
            let _ = api::system_route(method, path);
            let _ = api::custom_route(method, path);
            let _ = api::decode_component(path);
            let _ = public::is_decodable(path);
            let _ = am_core::sites::route(method.as_str(), path);
            let _ = am_core::sites::panel_route(method.as_str(), path);
            let _ = am_core::local_run::Route::of(method.as_str(), path);
            if let Ok(uri) = url.parse::<http::Uri>() {
                let _ = routes::bad_url(&uri);
            }
            let _ = routes::unknown_method(method);
        },
    );
}

#[test]
fn any_query_string_is_read() {
    never_panics(
        "api::parse_query",
        101,
        8000,
        |chance| {
            let url = any_url(chance);
            url.split_once('?').map_or(url.clone(), |(_, query)| query.to_owned())
        },
        |query| {
            let read = api::parse_query(query);
            // What was read is a value which can be written.
            let _ = am_value::json::document_to_string(&read);
        },
    );
}

/// Headers as a client can send them : any value of bytes a header may hold.
fn any_headers(chance: &mut Chance) -> HeaderMap {
    let names = [
        "content-type",
        "accept-encoding",
        "accept",
        "authorization",
        "x-am-authorization",
        "x-am-meta",
        "content-length",
        "range",
        "if-none-match",
        "origin",
        "cookie",
        "x-forwarded-for",
        "user-agent",
    ];
    let values = [
        "application/json",
        "application/json; charset=utf-8",
        "APPLICATION/JSON ;x",
        "text/plain",
        "application/x-www-form-urlencoded",
        "multipart/form-data; boundary=form",
        "multipart/form-data",
        "multipart/",
        "",
        " ",
        ";",
        "gzip, deflate, br, zstd",
        "br;q=1.0, gzip;q=0.8, *;q=0.1",
        "*;q=0",
        "gzip;q=",
        "gzip;q=abc",
        "identity",
        ",,,",
        "q=1",
        "bytes=0-1",
        "bytes=-5",
        "bytes=9999999999999999999999-",
        "Bearer a.b.c",
        "a",
        "é",
        "\u{7f}",
        "0",
        "-1",
        "18446744073709551616",
    ];
    let mut headers = HeaderMap::new();
    for _ in 0..chance.below(6) {
        let name = HeaderName::from_static(chance.pick(&names));
        let value = if chance.once_in(8) {
            // Bytes which are no text : a header may hold them.
            HeaderValue::from_bytes(
                &chance.bytes(8).into_iter().filter(|byte| *byte >= 0x20 && *byte != 0x7f).collect::<Vec<u8>>(),
            )
            .unwrap_or(HeaderValue::from_static(""))
        } else {
            HeaderValue::from_str(chance.pick(&values)).unwrap_or(HeaderValue::from_static(""))
        };
        headers.append(name, value);
    }
    headers
}

#[test]
fn any_headers_are_read() {
    never_panics("what is read of the headers", 102, 6000, any_headers, |headers| {
        let _ = api::headers_of(headers);
        let _ = compress::wanted(headers);
        let _ = compress::wanted_of(headers, &compress::ROUTE_ENCODINGS);
        for value in headers.values() {
            if let Ok(text) = value.to_str() {
                let _ = compress::negotiate(text, &["zstd", "br", "gzip", "deflate"]);
                let _ = compress::negotiate(text, &[]);
                let _ = compress::compressible(text);
            }
        }
        let _ = am_server::cors::preflight(headers);
    });
}

#[test]
fn any_body_is_read_or_refused() {
    let pieces = [
        "{",
        "}",
        "[",
        "]",
        ",",
        ":",
        "\"",
        "\\",
        "a",
        "1",
        "=",
        "&",
        "%",
        "%zz",
        "+",
        "é",
        "\u{0}",
        "__proto__",
        "constructor",
        "null",
        " ",
        "\n",
        "true",
        "1e999",
    ];
    never_panics(
        "api::read_body",
        103,
        8000,
        |chance| {
            let body = if chance.once_in(4) { chance.bytes(40) } else { chance.text(&pieces, 30).into_bytes() };
            (chance.pick(&METHODS).clone(), any_headers(chance), body)
        },
        |(method, headers, body)| {
            let _ = api::read_body(method, headers, body);
        },
    );
}

/// A form of several parts, as a browser sends one, and what breaks it.
const FORM: &str = "--form\r\ncontent-disposition: form-data; name=\"files\"; filename=\"a.txt\"\r\ncontent-type: text/plain\r\n\r\nthe file\r\n--form\r\ncontent-disposition: form-data; name=\"body[name]\"\r\n\r\na value\r\n--form\r\ncontent-disposition: form-data; name=\"list[0][deep]\"\r\n\r\n1\r\n--form--\r\n";
const FORM_PIECES: [&str; 24] = [
    "--form",
    "--form--",
    "\r\n",
    "\r\n\r\n",
    "\n",
    "content-disposition: form-data; name=\"",
    "\"",
    "; filename=\"",
    "content-type: ",
    "name",
    "[",
    "]",
    "[]",
    "[0]",
    "[a][b]",
    "..",
    "/",
    "../../etc",
    "\u{0}",
    "é",
    "files",
    "file",
    "=",
    ";",
];

#[tokio::test]
async fn any_form_is_read_or_refused_and_nothing_is_written_elsewhere() {
    let root = tempfile::tempdir().expect("a temporary folder");
    let uploads = root.path().join("uploads");
    std::fs::create_dir_all(&uploads).expect("the folder of the uploads");
    let kinds = [
        "multipart/form-data; boundary=form",
        "multipart/form-data",
        "multipart/form-data; boundary=",
        "multipart/mixed; boundary=form",
        "multipart/form-data; boundary=\"form\"",
        "multipart/form-data; boundary=é",
    ];
    let mut failed = Vec::new();
    for number in 0..1500_u64 {
        let mut chance = Chance::new(104 + number);
        let body = if chance.once_in(5) { chance.text(&FORM_PIECES, 30) } else { chance.broken(FORM, &FORM_PIECES) };
        let kind = *chance.pick(&kinds);
        // The form arrives in pieces of any length, and what a form may be is now and then very little.
        let limits = upload::Limits {
            size: if chance.once_in(4) { chance.below(200) as u64 } else { 1 << 20 },
            files: 1 + chance.below(3),
            fields: if chance.once_in(4) { chance.below(64) } else { 1 << 20 },
        };
        let pieces: Vec<Result<Bytes, am_server::intake::Gone>> =
            body.as_bytes().chunks(1 + chance.below(40)).map(|piece| Ok(Bytes::copy_from_slice(piece))).collect();
        let folder = uploads.clone();
        // A task of its own : a panic in the reader is the failure of this input.
        let read = tokio::spawn(async move {
            drop(upload::read(kind, futures_util::stream::iter(pieces), &folder, limits).await);
        })
        .await;
        if read.is_err() {
            failed.push(format!("#{number} {kind} : {body:?}"));
        }
    }
    assert!(
        failed.is_empty(),
        "upload::read panicked for {} forms, the first ones :\n{}",
        failed.len(),
        failed.iter().take(5).cloned().collect::<Vec<_>>().join("\n")
    );
    // Whatever a form names its files, they are written in the folder of the uploads, and nowhere else.
    let beside: Vec<_> = std::fs::read_dir(root.path())
        .expect("the folder")
        .flatten()
        .map(|entry| entry.file_name())
        .filter(|name| name != "uploads")
        .collect();
    assert!(beside.is_empty(), "written beside the folder of the uploads : {beside:?}");
    for entry in std::fs::read_dir(&uploads).expect("the uploads").flatten() {
        assert!(entry.file_type().expect("a kind").is_file(), "{:?} is no file", entry.path());
    }
}
