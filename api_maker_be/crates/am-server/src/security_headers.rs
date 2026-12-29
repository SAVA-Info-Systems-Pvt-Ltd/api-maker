//! What the answers of the admin panel tell a browser not to do with them.
//!
//! The APIs of the accounts, and the Supabase-compatible endpoints of a project, are answered as their callers and the code
//! behind them make them : nothing is added there but the headers of [`crate::cors`]. The admin panel is a page people are signed in to, and its answers say
//! what a browser may do with them :
//!
//! - `X-Content-Type-Options: nosniff` : an answer is what its `Content-Type` says, never what its bytes look like
//!   (JSON which holds what somebody typed is not run as a script).
//! - `Referrer-Policy: same-origin` : the address of a page of the panel (the path of an account, the name of a
//!   table) is not told to the sites its links lead to.
//! - `Content-Security-Policy: frame-ancestors 'self'` and `X-Frame-Options: SAMEORIGIN`, on the pages and the files of
//!   the panel : no other site shows the panel inside a page of its own, to have a person click what it does not see.
//!   The panel shows frames of its own (its code editors), which stay allowed.
//! - `Strict-Transport-Security`, for a request a proxy says came over TLS (`x-forwarded-proto: https`) : the browser
//!   then never asks the panel without TLS again. This server speaks no TLS itself; without a proxy which does,
//!   nothing is said, and a browser ignores the header on an answer which did not come over TLS anyway.

use http::header::{
    CONTENT_SECURITY_POLICY, HeaderMap, HeaderName, HeaderValue, REFERRER_POLICY, STRICT_TRANSPORT_SECURITY,
    X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};

const NOSNIFF: HeaderValue = HeaderValue::from_static("nosniff");
const SAME_ORIGIN: HeaderValue = HeaderValue::from_static("same-origin");
const FRAMED_BY_ITSELF: HeaderValue = HeaderValue::from_static("frame-ancestors 'self'");
const FRAMES_OF_THE_SAME_ORIGIN: HeaderValue = HeaderValue::from_static("SAMEORIGIN");
/// Half a year : long enough to matter, and over by itself when an installation gives TLS up.
const WITH_TLS_FOR: HeaderValue = HeaderValue::from_static("max-age=15552000");
const FORWARDED_PROTO: HeaderName = HeaderName::from_static("x-forwarded-proto");

/// Whether a path of the port of the APIs is one the admin panel asks : its routes (`/api/sites/...`), its encrypted
/// channel, the API of API Maker Launchpad, and what is no API at all (the page of the process, the public files).
/// The APIs of the accounts (`/api/gen`, `/api/schema`, `/api/custom-api`, `/api/system-api`) and the endpoints of a project
/// (`/rest/v1`, `/functions/v1`…) are not.
#[must_use]
pub fn is_of_the_panel(path: &str) -> bool {
    const OF_THE_PANEL: [&str; 3] = ["/api/sites/", "/api/secure/", "/api/local-run/"];
    OF_THE_PANEL.iter().any(|prefix| path.starts_with(prefix))
        || (!path.starts_with("/api/") && !am_core::supabase::is_endpoint(path))
}

/// Adds the headers of an answer of the routes of the admin panel ([`is_of_the_panel`]) to `out`. `over_tls` :
/// whether its request came over TLS ([`came_over_tls`]). A header the answer has already stays as it is.
pub fn of_a_panel_answer(over_tls: bool, out: &mut HeaderMap) {
    set(out, X_CONTENT_TYPE_OPTIONS, NOSNIFF);
    set(out, REFERRER_POLICY, SAME_ORIGIN);
    if over_tls {
        set(out, STRICT_TRANSPORT_SECURITY, WITH_TLS_FOR);
    }
}

/// Adds the headers of a page or a file of the admin panel to `out` : the ones of [`of_a_panel_answer`], and no
/// other site may show it in a frame.
pub fn of_a_panel_page(over_tls: bool, out: &mut HeaderMap) {
    of_a_panel_answer(over_tls, out);
    set(out, CONTENT_SECURITY_POLICY, FRAMED_BY_ITSELF);
    set(out, X_FRAME_OPTIONS, FRAMES_OF_THE_SAME_ORIGIN);
}

fn set(out: &mut HeaderMap, name: HeaderName, value: HeaderValue) {
    if !out.contains_key(&name) {
        out.insert(name, value);
    }
}

/// Whether a proxy in front of this server says the request came over TLS : `x-forwarded-proto: https`, or
/// `proto=https` in `forwarded` (RFC 7239). Of several proxies the first one is the one the browser reached.
#[must_use]
pub fn came_over_tls(request: &HeaderMap) -> bool {
    let text = |name: &HeaderName| request.get(name).and_then(|value| value.to_str().ok());
    if let Some(said) = text(&FORWARDED_PROTO) {
        return said.split(',').next().is_some_and(|first| first.trim().eq_ignore_ascii_case("https"));
    }
    text(&http::header::FORWARDED).is_some_and(|said| {
        let first = said.split(',').next().unwrap_or_default();
        first.split(';').any(|pair| {
            pair.split_once('=').is_some_and(|(name, value)| {
                name.trim().eq_ignore_ascii_case("proto")
                    && value.trim().trim_matches('"').eq_ignore_ascii_case("https")
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(headers: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut request = HeaderMap::new();
        for (name, value) in headers {
            request.insert(HeaderName::from_static(name), HeaderValue::from_static(value));
        }
        request
    }

    #[test]
    fn an_answer_of_the_panel_is_what_its_type_says_and_tells_no_other_site_where_it_was() {
        let mut out = HeaderMap::new();
        of_a_panel_answer(false, &mut out);
        assert_eq!(out[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(out[REFERRER_POLICY], "same-origin");
        // An answer of an API is no page : nothing is said about frames, and nothing of TLS without TLS.
        assert_eq!(out.len(), 2, "{out:?}");
    }

    #[test]
    fn a_page_of_the_panel_is_shown_in_no_frame_of_another_site() {
        let mut out = HeaderMap::new();
        of_a_panel_page(false, &mut out);
        assert_eq!(out[CONTENT_SECURITY_POLICY], "frame-ancestors 'self'");
        assert_eq!(out[X_FRAME_OPTIONS], "SAMEORIGIN");
        assert_eq!(out[X_CONTENT_TYPE_OPTIONS], "nosniff");
        assert_eq!(out[REFERRER_POLICY], "same-origin");
        assert!(!out.contains_key(STRICT_TRANSPORT_SECURITY));
    }

    #[test]
    fn tls_is_asked_for_from_then_on_when_a_proxy_says_the_request_came_over_it() {
        for request in [
            asked(&[("x-forwarded-proto", "https")]),
            asked(&[("x-forwarded-proto", "HTTPS , http")]),
            asked(&[("forwarded", "for=192.0.2.60;proto=https;by=203.0.113.43")]),
            asked(&[("forwarded", "for=192.0.2.60; Proto=\"https\", for=198.51.100.17;proto=http")]),
        ] {
            assert!(came_over_tls(&request), "{request:?}");
            let mut out = HeaderMap::new();
            of_a_panel_answer(came_over_tls(&request), &mut out);
            assert_eq!(out[STRICT_TRANSPORT_SECURITY], "max-age=15552000", "{request:?}");
        }
        for request in [
            HeaderMap::new(),
            asked(&[("x-forwarded-proto", "http")]),
            asked(&[("x-forwarded-proto", "http, https")]),
            asked(&[("x-forwarded-proto", "http"), ("forwarded", "proto=https")]),
            asked(&[("forwarded", "for=192.0.2.60;proto=http, for=198.51.100.17;proto=https")]),
            asked(&[("forwarded", "for=\"[2001:db8::1]\"")]),
        ] {
            let mut out = HeaderMap::new();
            of_a_panel_page(came_over_tls(&request), &mut out);
            assert!(!out.contains_key(STRICT_TRANSPORT_SECURITY), "{request:?}");
        }
    }

    #[test]
    fn the_apis_of_the_accounts_are_answered_as_they_are() {
        for path in ["/api/sites/users/login", "/api/secure/request", "/api/local-run/shop/x", "/", "/css/styles.css"] {
            assert!(is_of_the_panel(path), "{path}");
        }
        for path in [
            "/api/gen/shop/mysql/inventory/customers",
            "/api/schema/shop/a/b/c",
            "/api/custom-api/shop/x",
            "/api/system-api/shop/get-token",
            "/api/sites",
            "/api/",
        ] {
            assert!(!is_of_the_panel(path), "{path}");
        }
    }

    #[test]
    fn what_an_answer_says_itself_stays() {
        let mut out = HeaderMap::new();
        out.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'"));
        out.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
        of_a_panel_page(came_over_tls(&asked(&[("x-forwarded-proto", "https")])), &mut out);
        assert_eq!(out[CONTENT_SECURITY_POLICY], "default-src 'none'");
        assert_eq!(out[REFERRER_POLICY], "no-referrer");
        assert_eq!(out[X_FRAME_OPTIONS], "SAMEORIGIN");
        assert_eq!(out[STRICT_TRANSPORT_SECURITY], "max-age=15552000");
    }
}
