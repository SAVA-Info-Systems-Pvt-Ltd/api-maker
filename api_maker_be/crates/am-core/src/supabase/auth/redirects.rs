//! Where Auth may send a browser on to after a link or a sign-in (`redirect_to`) : the sessions of people go there, in
//! the address. As GoTrue decides it : a page of the site (the same scheme, host and port ; any port when the site is on this machine), this machine by its
//! number (`127.0.0.1`, `[::1]` : an app on the device of the person), or an address `additional_redirect_urls` names.

/// Whether a caller may have the browser sent to `asked`. `site` is the project's page, `listed` the addresses which
/// are allowed beside it.
#[must_use]
pub fn allowed(site: &str, listed: &[String], asked: &str) -> bool {
    // A letter no address has (a line break) is left out by who reads the address : what is checked is what is sent.
    if asked.chars().any(char::is_control) {
        return false;
    }
    let Ok(address) = url::Url::parse(asked) else { return false };
    let place =
        |url: &url::Url| (url.scheme().to_owned(), url.host_str().map(str::to_owned), url.port_or_known_default());
    let of_the_site = |site: &url::Url| {
        let (its, asked) = (place(site), place(&address));
        // An app of this machine may take any port (RFC 8252, 7.3).
        its == asked || (this_machine(&address) && (its.0, its.1) == (asked.0, asked.1))
    };
    if address.host_str().is_some() && url::Url::parse(site).is_ok_and(|site| of_the_site(&site)) {
        return true;
    }
    match address.host() {
        Some(url::Host::Ipv4(number)) => return number.is_loopback() && said(asked, &number.to_string()),
        Some(url::Host::Ipv6(number)) => return number.is_loopback(),
        _ => {}
    }
    listed.iter().any(|listed| matches(listed, asked) || without_slash(listed) == without_slash(asked))
}

/// Whether an address is of this machine.
fn this_machine(address: &url::Url) -> bool {
    matches!(address.host_str(), Some("localhost" | "127.0.0.1" | "[::1]" | "0.0.0.0" | "[::]"))
}

/// Whether an address writes its host this way : `http://2130706433/` is `127.0.0.1` too, and nobody means it.
fn said(asked: &str, host: &str) -> bool {
    asked.split_once("://").is_some_and(|(_, rest)| {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
        authority.rsplit('@').next().unwrap_or_default().split(':').next() == Some(host)
    })
}

fn without_slash(address: &str) -> &str {
    address.strip_suffix('/').unwrap_or(address)
}

/// A piece of a listed address.
#[derive(Debug, PartialEq, Eq)]
enum Piece {
    /// `**` : any text.
    Any,
    /// `*` : any text without `.` and `/`.
    Word,
    /// `?` : one letter which is neither.
    One,
    /// The letter itself.
    Is(char),
}

/// Whether an address matches a listed one, with its `*`, `**` and `?`. Read in one pass : an address a stranger sends
/// costs no more than its length.
fn matches(listed: &str, asked: &str) -> bool {
    let mut pieces = Vec::new();
    let mut letters = listed.chars().peekable();
    while let Some(letter) = letters.next() {
        pieces.push(match letter {
            '*' if letters.next_if_eq(&'*').is_some() => Piece::Any,
            '*' => Piece::Word,
            '?' => Piece::One,
            other => Piece::Is(other),
        });
    }
    // The places of `pieces` the letters read so far may have come to.
    let step_over = |at: &mut [bool]| {
        for (place, piece) in pieces.iter().enumerate() {
            if at[place] && matches!(piece, Piece::Any | Piece::Word) {
                at[place + 1] = true;
            }
        }
    };
    let mut at = vec![false; pieces.len() + 1];
    at[0] = true;
    step_over(&mut at);
    for letter in asked.chars() {
        let parts = matches!(letter, '.' | '/');
        let mut next = vec![false; pieces.len() + 1];
        for (place, piece) in pieces.iter().enumerate().filter(|(place, _)| at[*place]) {
            match piece {
                Piece::Any => next[place] = true,
                Piece::Word if !parts => next[place] = true,
                Piece::One if !parts => next[place + 1] = true,
                Piece::Is(wanted) if *wanted == letter => next[place + 1] = true,
                _ => {}
            }
        }
        step_over(&mut next);
        at = next;
    }
    at[pieces.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SITE: &str = "https://app.example.com/home";
    const LISTED: &[&str] = &[
        "https://exact.example.org/welcome",
        "https://one.example.org/*",
        "https://deep.example.org/**",
        "https://*-team.example.net/**",
        "myapp://**",
        "https://q.example.org/a?b",
        "https://slash.example.org",
    ];

    fn is_allowed(asked: &str) -> bool {
        let listed: Vec<String> = LISTED.iter().map(|listed| (*listed).to_owned()).collect();
        allowed(SITE, &listed, asked)
    }

    /// Asked of GoTrue 2.199 with the same site and the same list (16 Dec 2026).
    #[test]
    fn the_addresses_gotrue_takes() {
        for taken in [
            "https://app.example.com/home",
            "https://app.example.com/other?x=1",
            "https://exact.example.org/welcome",
            "https://one.example.org/a",
            "https://one.example.org/",
            "https://one.example.org/a?code=1",
            "https://deep.example.org/a/b.c?d=1",
            "https://deep.example.org/",
            "https://blue-team.example.net/x/y",
            "myapp://callback",
            "myapp://a/b",
            "https://q.example.org/aXb",
            "https://q.example.org/a?b",
            "https://slash.example.org",
            "http://127.0.0.1:3000/x",
            "http://[::1]:3000/x",
        ] {
            assert!(is_allowed(taken), "{taken}");
        }
    }

    #[test]
    fn the_addresses_gotrue_refuses() {
        for refused in [
            "http://app.example.com/other",
            "https://app.example.com:8443/x",
            "https://app.example.com.evil.com/",
            "https://app.example.com@evil.com/",
            "https://exact.example.org/welcome?x=1",
            "https://exact.example.org/",
            "https://one.example.org/a/b",
            "https://one.example.org/a.html",
            "https://blue.red-team.example.net/x",
            "http://10.0.0.5/x",
            "http://2130706433/x",
            "/relative",
            "//evil.com",
            "https://evil.com",
            "javascript:alert(1)",
            "http://localhost:3000/",
            "https://sub.app.example.com/",
        ] {
            assert!(!is_allowed(refused), "{refused}");
        }
    }

    #[test]
    fn what_is_checked_is_what_is_sent() {
        assert!(!is_allowed("https://app.example.com/a\nb"), "a line break");
        assert!(!is_allowed("https://app.example.com\t.evil.com/"), "a tab");
        // A slash at the end is no other page ; GoTrue asks for it to the letter.
        assert!(is_allowed("https://exact.example.org/welcome/"));
        assert!(is_allowed("https://slash.example.org/"));
    }

    #[test]
    fn a_site_on_this_machine_takes_every_port_of_it() {
        let site = "http://localhost:3000";
        assert!(allowed(site, &[], "http://localhost:3000/welcome"));
        assert!(allowed(site, &[], "http://localhost:5173/welcome"), "another port");
        assert!(!allowed(site, &[], "https://localhost:3000/welcome"), "another scheme");
        assert!(!allowed(site, &[], "http://localhost:3000.evil.com/"));
        assert!(!allowed("", &[], "https://evil.com/"), "no site");
    }

    #[test]
    fn a_long_address_costs_its_length() {
        let listed = "https://**/**/**/**/**/**/end".to_owned();
        let asked = format!("https://{}", "a/".repeat(20_000));
        let started = std::time::Instant::now();
        assert!(!allowed(SITE, &[listed], &asked));
        assert!(started.elapsed() < std::time::Duration::from_secs(5), "{:?}", started.elapsed());
    }
}
