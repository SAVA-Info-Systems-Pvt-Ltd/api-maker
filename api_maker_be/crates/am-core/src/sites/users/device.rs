//! What a sign in says of where it came from, for the page Active Sessions : the browser, the system and the kind of
//! device its `user-agent` names, and the kind of network its address is in. Read once, when the session starts : the
//! page shows what is kept, and the browser and the system without their versions tell a new device from a known one.
//!
//! A `user-agent` is what its sender says : it proves nothing. It names a browser well enough to tell a person which of
//! their sessions is which, and a sign in from a device they never used apart from the others.

use std::net::IpAddr;

/// What a `user-agent` names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Device {
    /// The browser and its major version (`Chrome 131`), or the program (`curl 8`, `Postman 11`).
    pub(crate) browser: String,
    /// The system and its version where it is said (`Android 14`, `iOS 17`, `macOS`, `Windows`).
    pub(crate) os: String,
    /// [`DESKTOP`], [`MOBILE`], [`TABLET`] or [`PROGRAM`].
    pub(crate) kind: &'static str,
    /// The browser, the system and the kind without versions : what tells a device the person used before from a new
    /// one. An update of the browser is no new device.
    pub(crate) key: String,
}

/// A computer.
pub(crate) const DESKTOP: &str = "Desktop";
/// A phone.
pub(crate) const MOBILE: &str = "Mobile";
/// A tablet.
pub(crate) const TABLET: &str = "Tablet";
/// A program which calls the server itself : a script, an API client, a test suite.
pub(crate) const PROGRAM: &str = "Program";

/// What nothing names.
const UNKNOWN: &str = "Unknown";

/// Browsers by the word of their `user-agent`, the ones built on another one first : Edge and Opera say `Chrome` too,
/// Chrome says `Safari` too.
const BROWSERS: [(&str, &str); 13] = [
    ("Edg/", "Edge"),
    ("EdgA/", "Edge"),
    ("EdgiOS/", "Edge"),
    ("OPR/", "Opera"),
    ("OPiOS/", "Opera"),
    ("SamsungBrowser/", "Samsung Internet"),
    ("Vivaldi/", "Vivaldi"),
    ("YaBrowser/", "Yandex Browser"),
    ("FxiOS/", "Firefox"),
    ("Firefox/", "Firefox"),
    ("CriOS/", "Chrome"),
    ("HeadlessChrome/", "Headless Chrome"),
    ("Chrome/", "Chrome"),
];

/// Programs by the first word of their `user-agent`, in lower case.
const PROGRAMS: [(&str, &str); 16] = [
    ("curl/", "curl"),
    ("wget/", "Wget"),
    ("postmanruntime/", "Postman"),
    ("insomnia/", "Insomnia"),
    ("httpie/", "HTTPie"),
    ("python-requests/", "Python requests"),
    ("python-urllib/", "Python urllib"),
    ("python-httpx/", "Python httpx"),
    ("aiohttp/", "Python aiohttp"),
    ("axios/", "axios"),
    ("node-fetch", "node-fetch"),
    ("undici", "Node.js"),
    ("node", "Node.js"),
    ("go-http-client/", "Go"),
    ("okhttp/", "OkHttp"),
    ("java/", "Java"),
];

/// The device a `user-agent` names. An empty one names nothing.
pub(crate) fn of(user_agent: &str) -> Device {
    let agent = user_agent.trim();
    let lower = agent.to_ascii_lowercase();
    if let Some((word, name)) = PROGRAMS.iter().find(|(word, _)| lower.starts_with(word)) {
        let browser = with_version(name, &version_after(agent, word.len()));
        return made(browser, name, String::new(), PROGRAM);
    }
    // What is no browser names itself first : `MyTool/3.2`.
    if agent.is_empty() || (!agent.contains("Mozilla/") && !agent.contains("Opera")) {
        let name = agent.split(['/', ' ']).next().filter(|name| !name.is_empty()).unwrap_or(UNKNOWN);
        let name: String = name.chars().take(40).collect();
        let version = agent.split_once('/').map(|(_, rest)| major(rest)).unwrap_or_default();
        return made(with_version(&name, &version), &name, String::new(), PROGRAM);
    }
    let (family, version) = browser_of(agent);
    let (os_family, os) = system_of(agent);
    let kind = kind_of(agent, &os_family);
    made(with_version(family, &version), family, if os.is_empty() { os_family } else { os }, kind)
}

fn made(browser: String, family: &str, os: String, kind: &'static str) -> Device {
    // The system without its version : the words before the first number.
    let os_family = os.split(|letter: char| letter.is_ascii_digit()).next().unwrap_or_default().trim().to_owned();
    let key = format!("{family}|{os_family}|{kind}");
    Device { browser, os, kind, key }
}

/// The browser and its major version.
fn browser_of(agent: &str) -> (&'static str, String) {
    for (word, name) in BROWSERS {
        if let Some(at) = agent.find(word) {
            return (name, major(&agent[at + word.len()..]));
        }
    }
    if agent.contains("Safari/") || agent.contains("AppleWebKit/") {
        // Safari says its version after `Version/` ; a view of an app (no `Safari/`) is WebKit.
        let name = if agent.contains("Safari/") { "Safari" } else { "WebKit" };
        let version = agent.find("Version/").map(|at| major(&agent[at + "Version/".len()..])).unwrap_or_default();
        return (name, version);
    }
    if agent.contains("Trident/") || agent.contains("MSIE ") {
        return ("Internet Explorer", String::new());
    }
    (UNKNOWN, String::new())
}

/// The system without its version, and with it where the `user-agent` says one worth showing.
fn system_of(agent: &str) -> (String, String) {
    if agent.contains("iPad") {
        return ("iPadOS".to_owned(), apple_version(agent, "iPadOS"));
    }
    if agent.contains("iPhone") || agent.contains("iPod") {
        return ("iOS".to_owned(), apple_version(agent, "iOS"));
    }
    if let Some(at) = agent.find("Android") {
        let rest = agent[at + "Android".len()..].trim_start();
        let version = major(rest);
        let os = if version.is_empty() { "Android".to_owned() } else { format!("Android {version}") };
        return ("Android".to_owned(), os);
    }
    if agent.contains("CrOS") {
        return ("ChromeOS".to_owned(), String::new());
    }
    if let Some(at) = agent.find("Windows NT ") {
        let version: String = agent[at + "Windows NT ".len()..]
            .chars()
            .take_while(|letter| letter.is_ascii_digit() || *letter == '.')
            .collect();
        // Windows 11 says 10.0 too : the two are told apart by nobody.
        let os = match version.as_str() {
            "6.1" => "Windows 7",
            "6.2" => "Windows 8",
            "6.3" => "Windows 8.1",
            _ => "Windows",
        };
        return ("Windows".to_owned(), os.to_owned());
    }
    if agent.contains("Windows") {
        return ("Windows".to_owned(), String::new());
    }
    // The browsers of a Mac say 10.15.7 whatever the version is : it says nothing.
    if agent.contains("Macintosh") || agent.contains("Mac OS X") {
        return ("macOS".to_owned(), String::new());
    }
    if agent.contains("Ubuntu") {
        return ("Linux".to_owned(), "Ubuntu".to_owned());
    }
    if agent.contains("Fedora") {
        return ("Linux".to_owned(), "Fedora".to_owned());
    }
    if agent.contains("Linux") || agent.contains("X11") {
        return ("Linux".to_owned(), String::new());
    }
    (UNKNOWN.to_owned(), String::new())
}

/// `iOS 17` of `… CPU iPhone OS 17_4 like Mac OS X …`.
fn apple_version(agent: &str, name: &str) -> String {
    let version = agent.find(" OS ").map(|at| major(&agent[at + " OS ".len()..])).unwrap_or_default();
    if version.is_empty() { name.to_owned() } else { format!("{name} {version}") }
}

/// The kind of device : a tablet, a phone, else a computer.
fn kind_of(agent: &str, os_family: &str) -> &'static str {
    if agent.contains("iPad") || agent.contains("Tablet") || (os_family == "Android" && !agent.contains("Mobile")) {
        return TABLET;
    }
    if agent.contains("Mobi") || agent.contains("iPhone") || agent.contains("iPod") {
        return MOBILE;
    }
    DESKTOP
}

/// The first number of a text : `131` of `131.0.6778.86 Safari/537.36`.
fn major(text: &str) -> String {
    text.chars().take_while(char::is_ascii_digit).take(6).collect()
}

/// The number after the first `at` letters of a `user-agent`, which a program writes after its name and a slash.
fn version_after(agent: &str, at: usize) -> String {
    let rest = agent.get(at..).unwrap_or_default();
    major(rest.trim_start_matches(['/', ' ', 'v']))
}

fn with_version(name: &str, version: &str) -> String {
    if version.is_empty() { name.to_owned() } else { format!("{name} {version}") }
}

/// This server.
pub(crate) const LOCAL: &str = "local";
/// A network of an organisation or of a home : addresses nobody reaches from the internet.
pub(crate) const PRIVATE: &str = "private";
/// The internet.
pub(crate) const PUBLIC: &str = "public";

/// The kind of network an address is in : [`LOCAL`], [`PRIVATE`], [`PUBLIC`], or `unknown` for what is no address.
pub(crate) fn network_of(address: &str) -> &'static str {
    let text = address.trim().trim_start_matches('[').trim_end_matches(']');
    let Ok(ip) = text.parse::<IpAddr>() else { return "unknown" };
    // An address of IPv4 written as one of IPv6 (`::ffff:10.0.0.1`) is that address.
    let ip = match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map_or(IpAddr::V6(v6), IpAddr::V4),
        v4 => v4,
    };
    match ip {
        IpAddr::V4(v4) if v4.is_loopback() || v4.is_unspecified() => LOCAL,
        IpAddr::V4(v4) => {
            let [first, second, ..] = v4.octets();
            // 100.64.0.0/10 : the networks of the providers which share one address among many (CGNAT, Tailscale).
            let shared = first == 100 && (64..128).contains(&second);
            if v4.is_private() || v4.is_link_local() || shared { PRIVATE } else { PUBLIC }
        }
        IpAddr::V6(v6) if v6.is_loopback() || v6.is_unspecified() => LOCAL,
        IpAddr::V6(v6) => {
            let first = v6.segments()[0];
            // fc00::/7 (unique local) and fe80::/10 (link local).
            if first & 0xfe00 == 0xfc00 || first & 0xffc0 == 0xfe80 { PRIVATE } else { PUBLIC }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(agent: &str) -> (String, String, &'static str) {
        let device = of(agent);
        (device.browser, device.os, device.kind)
    }

    #[test]
    fn the_browsers_people_use_are_named_with_their_system_and_device() {
        let cases = [
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                ("Chrome 131", "macOS", DESKTOP),
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.2903.86",
                ("Edge 131", "Windows", DESKTOP),
            ),
            (
                "Mozilla/5.0 (Windows NT 6.1; Win64; x64; rv:115.0) Gecko/20100101 Firefox/115.0",
                ("Firefox 115", "Windows 7", DESKTOP),
            ),
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15",
                ("Safari 18", "macOS", DESKTOP),
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1",
                ("Safari 17", "iOS 17", MOBILE),
            ),
            (
                "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/131.0.6778.73 Mobile/15E148 Safari/604.1",
                ("Chrome 131", "iOS 17", MOBILE),
            ),
            (
                "Mozilla/5.0 (iPad; CPU OS 16_6 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/16.6 Mobile/15E148 Safari/604.1",
                ("Safari 16", "iPadOS 16", TABLET),
            ),
            (
                "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.6778.81 Mobile Safari/537.36",
                ("Chrome 131", "Android 14", MOBILE),
            ),
            (
                "Mozilla/5.0 (Linux; Android 13; SM-X700) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/23.0 Chrome/115.0.0.0 Safari/537.36",
                ("Samsung Internet 23", "Android 13", TABLET),
            ),
            (
                "Mozilla/5.0 (X11; Ubuntu; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0",
                ("Firefox 133", "Ubuntu", DESKTOP),
            ),
            (
                "Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                ("Chrome 131", "ChromeOS", DESKTOP),
            ),
            (
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 OPR/115.0.0.0",
                ("Opera 115", "Windows", DESKTOP),
            ),
            (
                "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/131.0.6778.33 Safari/537.36",
                ("Headless Chrome 131", "Linux", DESKTOP),
            ),
            // The view of a desktop app (Launchpad on a Mac) : WebKit without Safari.
            (
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko)",
                ("WebKit", "macOS", DESKTOP),
            ),
        ];
        for (agent, (browser, os, kind)) in cases {
            assert_eq!(named(agent), (browser.to_owned(), os.to_owned(), kind), "{agent}");
        }
    }

    #[test]
    fn programs_are_named_as_programs() {
        assert_eq!(named("curl/8.7.1"), ("curl 8".to_owned(), String::new(), PROGRAM));
        assert_eq!(named("PostmanRuntime/7.42.0"), ("Postman 7".to_owned(), String::new(), PROGRAM));
        assert_eq!(named("python-requests/2.32.3"), ("Python requests 2".to_owned(), String::new(), PROGRAM));
        assert_eq!(named("axios/1.7.7"), ("axios 1".to_owned(), String::new(), PROGRAM));
        assert_eq!(named("node"), ("Node.js".to_owned(), String::new(), PROGRAM));
        assert_eq!(named("Go-http-client/1.1"), ("Go 1".to_owned(), String::new(), PROGRAM));
        assert_eq!(named("MyTool/3.2 (build 7)"), ("MyTool 3".to_owned(), String::new(), PROGRAM));
        assert_eq!(named(""), ("Unknown".to_owned(), String::new(), PROGRAM));
        assert_eq!(named("   "), ("Unknown".to_owned(), String::new(), PROGRAM));
        // A name made up to fill the page is cut.
        assert!(of(&"x".repeat(5_000)).browser.chars().count() <= 40);
    }

    #[test]
    fn an_update_of_the_browser_is_the_same_device_and_another_browser_is_another() {
        let mac = |version: &str| {
            of(&format!(
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/{version}.0.0.0 Safari/537.36"
            ))
        };
        assert_eq!(mac("130").key, mac("131").key);
        assert_eq!(mac("131").key, "Chrome|macOS|Desktop");
        let android = |version: &str| {
            of(&format!(
                "Mozilla/5.0 (Linux; Android {version}; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36"
            ))
        };
        assert_eq!(android("14").key, android("15").key, "an update of the system is no new device");
        assert_ne!(mac("131").key, android("14").key);
        let firefox = of("Mozilla/5.0 (Macintosh; Intel Mac OS X 10.15; rv:133.0) Gecko/20100101 Firefox/133.0");
        assert_ne!(firefox.key, mac("131").key);
    }

    #[test]
    fn an_address_is_on_this_server_in_a_private_network_or_on_the_internet() {
        for local in ["127.0.0.1", "::1", "::ffff:127.0.0.1", "0.0.0.0", "[::1]"] {
            assert_eq!(network_of(local), LOCAL, "{local}");
        }
        for private in [
            "10.1.2.3",
            "172.16.0.9",
            "192.168.1.20",
            "169.254.0.1",
            "100.64.1.1",
            "fd12::1",
            "fe80::1",
            "::ffff:10.0.0.1",
        ] {
            assert_eq!(network_of(private), PRIVATE, "{private}");
        }
        for public in ["8.8.8.8", "100.128.0.1", "172.32.0.1", "2001:4860:4860::8888", " 1.1.1.1 "] {
            assert_eq!(network_of(public), PUBLIC, "{public}");
        }
        for nothing in ["", "not an address", "1.2.3"] {
            assert_eq!(network_of(nothing), "unknown", "{nothing}");
        }
    }
}
