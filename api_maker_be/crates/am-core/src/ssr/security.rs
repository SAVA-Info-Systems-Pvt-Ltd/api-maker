//! What a page tells the browser it may do with it : the Content Security Policy, and the headers every answer of a
//! website carries.
//!
//! - `strict` (the default) : scripts of the website, of its UI libraries and with the nonce of the answer (every
//!   `<script>` a page writes has it) ; styles of the website, of its libraries and inline ; images from anywhere
//!   over https ; frames of the same origin only ; forms post to the website only.
//! - `relaxed` : what https gives, inline scripts and `eval` included. For pages which load what they find.
//! - `off` : no policy.
//! - Any other text is the policy itself, `{nonce}` written as the nonce of the answer.

use am_ssr::libraries::Sources;

/// The policy of an answer, `None` for none.
#[must_use]
pub fn csp(mode: &str, nonce: &str, libraries: &Sources, frame_ancestors: &[String], preview: bool) -> Option<String> {
    let ancestors = if preview { "*".to_owned() } else { frame_ancestors.join(" ") };
    let join = |sources: &std::collections::BTreeSet<String>| {
        sources.iter().fold(String::new(), |mut all, source| {
            all.push(' ');
            all.push_str(source);
            all
        })
    };
    match mode {
        "off" => None,
        "relaxed" => Some(format!(
            "default-src 'self' https: data: blob: 'unsafe-inline' 'unsafe-eval'; object-src 'none'; base-uri 'self'; frame-ancestors {ancestors}"
        )),
        "strict" | "" => Some(format!(
            "default-src 'self'; script-src 'self' 'nonce-{nonce}'{}; style-src 'self' 'unsafe-inline'{}; img-src 'self' data: blob: https:{}; font-src 'self' data:{}; connect-src 'self'{}; media-src 'self' https: blob:; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors {ancestors}",
            join(&libraries.script),
            join(&libraries.style),
            join(&libraries.img),
            join(&libraries.font),
            join(&libraries.connect),
        )),
        policy => Some(policy.replace("{nonce}", nonce)),
    }
}

/// The headers every answer of a website carries, but what the website says otherwise.
#[must_use]
pub fn headers(tls: bool, frame_ancestors: &[String], preview: bool) -> Vec<(String, String)> {
    let mut headers = vec![
        ("x-content-type-options".to_owned(), "nosniff".to_owned()),
        ("referrer-policy".to_owned(), "strict-origin-when-cross-origin".to_owned()),
        ("cross-origin-opener-policy".to_owned(), "same-origin".to_owned()),
        ("permissions-policy".to_owned(), "camera=(), microphone=(), geolocation=(), payment=()".to_owned()),
    ];
    if !preview && frame_ancestors.iter().all(|ancestor| ancestor == "'self'") {
        headers.push(("x-frame-options".to_owned(), "SAMEORIGIN".to_owned()));
    }
    if tls {
        headers.push(("strict-transport-security".to_owned(), "max-age=15552000".to_owned()));
    }
    headers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strict_policy_lets_in_the_website_its_libraries_and_its_nonce() {
        let mut libraries = Sources::default();
        libraries.script.insert("https://cdn.jsdelivr.net".to_owned());
        libraries.script.insert("'unsafe-eval'".to_owned());
        libraries.style.insert("https://cdn.jsdelivr.net".to_owned());
        let policy = csp("strict", "abc", &libraries, &["'self'".to_owned()], false).expect("a policy");
        assert!(policy.contains("script-src 'self' 'nonce-abc' 'unsafe-eval' https://cdn.jsdelivr.net;"), "{policy}");
        assert!(policy.contains("style-src 'self' 'unsafe-inline' https://cdn.jsdelivr.net;"), "{policy}");
        assert!(policy.contains("object-src 'none'"), "{policy}");
        assert!(policy.ends_with("frame-ancestors 'self'"), "{policy}");
        let preview = csp("strict", "abc", &Sources::default(), &["'self'".to_owned()], true).expect("a policy");
        assert!(preview.ends_with("frame-ancestors *"), "the panel shows the preview in a frame : {preview}");
        assert!(csp("off", "abc", &Sources::default(), &[], false).is_none());
        assert!(
            csp("relaxed", "abc", &Sources::default(), &["'self'".to_owned()], false)
                .expect("a policy")
                .contains("'unsafe-eval'")
        );
        assert_eq!(
            csp("default-src 'self' 'nonce-{nonce}'", "n1", &Sources::default(), &[], false).as_deref(),
            Some("default-src 'self' 'nonce-n1'")
        );
    }

    #[test]
    fn every_answer_says_what_a_browser_may_not_do() {
        let headers = headers(true, &["'self'".to_owned()], false);
        let names: Vec<&str> = headers.iter().map(|(name, _)| name.as_str()).collect();
        assert!(
            names.contains(&"x-content-type-options")
                && names.contains(&"x-frame-options")
                && names.contains(&"strict-transport-security")
        );
        let preview = super::headers(false, &["'self'".to_owned()], true);
        assert!(!preview.iter().any(|(name, _)| name == "x-frame-options" || name == "strict-transport-security"));
    }
}
