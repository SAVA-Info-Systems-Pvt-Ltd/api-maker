//! The versions of the languages : dotted numbers (`24.11.1`, `1.3.1`), sometimes with a tag after them (`25.0.0-rc.1`,
//! `1.3.0-canary`) : those are pre-releases, which are never offered.

use std::cmp::Ordering;

/// The numbers a version starts with, after a prefix its publisher writes (`v`, `bun-v`), and what follows them.
fn parts(version: &str) -> (Vec<u64>, &str) {
    let version = version.trim();
    let start = version.find(|letter: char| letter.is_ascii_digit()).unwrap_or(version.len());
    if !matches!(&version[..start], "" | "v" | "bun-v") {
        return (Vec::new(), version);
    }
    let rest = &version[start..];
    let end = rest.find(|letter: char| !letter.is_ascii_digit() && letter != '.').unwrap_or(rest.len());
    // `1.2.` : the dot without a number after it is part of what follows.
    let numbers = rest[..end].trim_end_matches('.');
    let parsed: Vec<u64> = numbers.split('.').map_while(|part| part.parse().ok()).collect();
    (parsed, &rest[numbers.len()..])
}

/// Whether a version is a pre-release : an alpha, a beta, a release candidate, a preview… A build number (`+8`) is not
/// one.
#[must_use]
pub fn is_prerelease(version: &str) -> bool {
    let (_, rest) = parts(version);
    let rest = rest.trim();
    if rest.is_empty() || rest.starts_with('+') {
        return false;
    }
    let lower = rest.trim_start_matches(['-', '.', '_']).to_ascii_lowercase();
    ["a", "b", "rc", "alpha", "beta", "pre", "preview", "dev", "m", "snapshot", "canary", "nightly", "ea"]
        .iter()
        .any(|tag| lower.starts_with(tag))
}

/// Two versions by their numbers (`1.10` after `1.9`), a pre-release before the release of its numbers.
#[must_use]
pub fn compare(left: &str, right: &str) -> Ordering {
    let ((a, rest_a), (b, rest_b)) = (parts(left), parts(right));
    for at in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(at).copied().unwrap_or(0), b.get(at).copied().unwrap_or(0));
        if x != y {
            return x.cmp(&y);
        }
    }
    match (is_prerelease(left), is_prerelease(right)) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => rest_a.cmp(rest_b),
    }
}

/// Whether a version is `oldest` or newer, by the numbers `oldest` names : `3.12.4` is at least `3.12`, and so is
/// `3.12.0a1` as far as API Maker is concerned.
#[must_use]
pub fn at_least(version: &str, oldest: &str) -> bool {
    if oldest.is_empty() {
        return true;
    }
    let ((numbers, _), (least, _)) = (parts(version), parts(oldest));
    if numbers.is_empty() {
        return false;
    }
    for (at, least) in least.iter().enumerate() {
        let number = numbers.get(at).copied().unwrap_or(0);
        if number != *least {
            return number > *least;
        }
    }
    true
}

/// The line of a version, the way its language names its releases : the first number of Node.js (`24`), the first two
/// of Bun (`1.3`).
#[must_use]
pub fn line(language: &str, version: &str) -> String {
    let (numbers, _) = parts(version);
    if numbers.is_empty() {
        return version.to_owned();
    }
    let count = if language == "node" { 1 } else { 2 };
    numbers.iter().take(count).map(u64::to_string).collect::<Vec<_>>().join(".")
}

/// Whether a version belongs to a line : `24.11.1` to `24`, `3.13.9` to `3.13`. Every version belongs to no line.
#[must_use]
pub fn in_line(version: &str, of: &str) -> bool {
    if of.is_empty() {
        return true;
    }
    let ((numbers, _), (line, _)) = (parts(version), parts(of));
    numbers.len() >= line.len() && numbers.iter().zip(&line).all(|(number, of)| number == of)
}

/// Whether a text can be the version of a language : it names a folder and is handed to programs, so digits, letters
/// and `._+-` only, starting with a digit, without `..`.
#[must_use]
pub fn is_valid(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version.starts_with(|letter: char| letter.is_ascii_digit())
        && version.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte))
        && !version.contains("..")
}

/// The numbers of a version a program says when it says its version : `24.11.1` of `24.11.1`, `25.0.1` of
/// `25.0.1+8`.
#[must_use]
pub fn said(version: &str) -> String {
    parts(version).0.iter().map(u64::to_string).collect::<Vec<_>>().join(".")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared_by_their_numbers_and_a_prerelease_comes_first() {
        assert_eq!(compare("1.10", "1.9"), Ordering::Greater);
        assert_eq!(compare("24.11.1", "24.11.1"), Ordering::Equal);
        assert_eq!(compare("v22.1.0", "22.1"), Ordering::Equal);
        assert_eq!(compare("go1.27.3", "1.27.10"), Ordering::Less);
        assert_eq!(compare("3.16.0a1", "3.16.0"), Ordering::Less);
        assert_eq!(compare("25.0.1+8", "25.0.1+9"), Ordering::Less);
        let mut versions = vec!["1.9", "1.10.0", "1.10.0-rc.1", "1.2"];
        versions.sort_by(|a, b| compare(b, a));
        assert_eq!(versions, ["1.10.0", "1.10.0-rc.1", "1.9", "1.2"]);
    }

    #[test]
    fn a_prerelease_is_told_by_what_follows_its_numbers() {
        for prerelease in ["3.16.0a1", "11.0.100-rc.2", "2.5.0-Beta1", "1.0.0-preview.3", "26.0.0-nightly2026", "25-ea"]
        {
            assert!(is_prerelease(prerelease), "{prerelease}");
        }
        for release in ["24.11.1", "25.0.1+8", "v22.0.0", "go1.27", "1.3.1"] {
            assert!(!is_prerelease(release), "{release}");
        }
    }

    #[test]
    fn a_version_is_at_least_another_by_the_numbers_the_other_names() {
        assert!(at_least("3.12.4", "3.12") && at_least("3.13", "3.12") && at_least("4", "3.12"));
        assert!(!at_least("3.11.9", "3.12") && !at_least("19.9.0", "20") && !at_least("lts", "20"));
        assert!(at_least("anything", ""));
        assert!(at_least("25.0.1+8", "20"));
    }

    #[test]
    fn the_line_of_a_version_is_the_way_its_language_names_its_releases() {
        assert_eq!(line("node", "24.11.1"), "24");
        assert_eq!(line("bun", "1.3.1"), "1.3");
        assert!(in_line("24.11.1", "24") && in_line("3.13.9", "3.13") && in_line("1.2", ""));
        assert!(!in_line("24.11.1", "22") && !in_line("3", "3.13"));
        assert_eq!(said("25.0.1+8"), "25.0.1");
        assert_eq!(said("24.11.1"), "24.11.1");
    }

    #[test]
    fn a_version_names_a_folder_and_nothing_else() {
        for valid in ["24.11.1", "25.0.1+8", "3.13.9", "10.0.100", "1.3.1"] {
            assert!(is_valid(valid), "{valid}");
        }
        for invalid in ["", "v24", "../24", "24..1", "24 1", "24;rm", "24/1", &"9".repeat(65)] {
            assert!(!is_valid(invalid), "{invalid}");
        }
    }
}
