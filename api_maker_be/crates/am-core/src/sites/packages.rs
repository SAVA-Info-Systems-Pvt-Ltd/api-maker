//! Versions of packages, compared as `compare-versions` compares them.

use bson::Bson;

use crate::error::Thrown;

/// `compareVersions(v1, v2)` of `compare-versions` 3.6 : -1, 0 or 1.
///
/// # Errors
///
/// What it throws for a version which is no text or no semantic version.
pub(crate) fn compare_versions(left: &Bson, right: &Bson) -> Result<i32, Thrown> {
    let valid = |value: &Bson| -> Result<String, Thrown> {
        let Bson::String(text) = value else {
            return Err(crate::sites::hooks::common::js_error("TypeError", "Invalid argument expected string"));
        };
        if !is_semver(text) {
            return Err(crate::sites::hooks::common::js_error(
                "Error",
                format!("Invalid argument not valid semver ('{text}' received)"),
            ));
        }
        Ok(text.clone())
    };
    let (left, right) = (valid(left)?, valid(right)?);
    let split = |version: &str| -> Vec<String> {
        let version = version.strip_prefix('v').unwrap_or(version);
        let version = version.split('+').next().unwrap_or(version);
        let patch = version.find('-').unwrap_or(version.len());
        let mut parts: Vec<String> = version[..patch].split('.').map(str::to_owned).collect();
        parts.push(version.get(patch + 1..).unwrap_or_default().to_owned());
        parts
    };
    let (a, b) = (split(&left), split(&right));
    let number = |part: Option<&String>| -> f64 {
        let part = part.map_or("0", String::as_str);
        let digits: String = part.chars().take_while(char::is_ascii_digit).collect();
        if part.is_empty() { 0.0 } else { digits.parse::<f64>().unwrap_or(f64::NAN) }
    };
    for index in 0..(a.len() - 1).max(b.len() - 1) {
        let (n1, n2) = (
            number(a.get(index).filter(|part| !part.is_empty())),
            number(b.get(index).filter(|part| !part.is_empty())),
        );
        if n1 > n2 {
            return Ok(1);
        }
        if n2 > n1 {
            return Ok(-1);
        }
    }
    let (sp1, sp2) = (a.last().cloned().unwrap_or_default(), b.last().cloned().unwrap_or_default());
    if !sp1.is_empty() && !sp2.is_empty() {
        let parse =
            |part: &str| -> Bson { part.parse::<f64>().map_or_else(|_| Bson::String(part.to_owned()), Bson::Double) };
        let p1: Vec<Bson> = sp1.split('.').map(parse).collect();
        let p2: Vec<Bson> = sp2.split('.').map(parse).collect();
        for index in 0..p1.len().max(p2.len()) {
            let (x, y) = (p1.get(index), p2.get(index));
            if x.is_none() || (matches!(y, Some(Bson::String(_))) && matches!(x, Some(Bson::Double(_)))) {
                return Ok(-1);
            }
            if y.is_none() || (matches!(x, Some(Bson::String(_))) && matches!(y, Some(Bson::Double(_)))) {
                return Ok(1);
            }
            match (x, y) {
                (Some(Bson::Double(x)), Some(Bson::Double(y))) if x > y => return Ok(1),
                (Some(Bson::Double(x)), Some(Bson::Double(y))) if y > x => return Ok(-1),
                (Some(Bson::String(x)), Some(Bson::String(y))) if x > y => return Ok(1),
                (Some(Bson::String(x)), Some(Bson::String(y))) if y > x => return Ok(-1),
                _ => {}
            }
        }
    } else if !sp1.is_empty() || !sp2.is_empty() {
        return Ok(if sp1.is_empty() { 1 } else { -1 });
    }
    Ok(0)
}

/// The test of `compare-versions` 3.6 : `/^v?(?:\d+)(\.(?:[x*]|\d+)(\.(?:[x*]|\d+)(\.(?:[x*]|\d+))?(?:-[\da-z\-]+(?:\.[\da-z\-]+)*)?(?:\+[\da-z\-]+(?:\.[\da-z\-]+)*)?)?)?$/i`
fn is_semver(text: &str) -> bool {
    static PATTERN: std::sync::LazyLock<Option<regress::Regex>> = std::sync::LazyLock::new(|| {
        regress::Regex::with_flags(
            r"^v?(?:\d+)(\.(?:[x*]|\d+)(\.(?:[x*]|\d+)(\.(?:[x*]|\d+))?(?:-[\da-z\-]+(?:\.[\da-z\-]+)*)?(?:\+[\da-z\-]+(?:\.[\da-z\-]+)*)?)?)?$",
            "i",
        )
        .ok()
    });
    PATTERN.as_ref().is_some_and(|pattern| pattern.find(text).is_some())
}

#[cfg(test)]
mod version_tests {
    use bson::Bson;

    use super::compare_versions;

    #[test]
    fn versions_are_compared_as_compare_versions_compares_them() {
        let v = |text: &str| Bson::String(text.to_owned());
        assert_eq!(compare_versions(&v("1.2.3"), &v("1.10.0")).ok(), Some(-1));
        assert_eq!(compare_versions(&v("v2.0.0"), &v("2.0")).ok(), Some(0));
        assert_eq!(compare_versions(&v("1.0.0-beta"), &v("1.0.0")).ok(), Some(-1));
        assert_eq!(compare_versions(&v("1.0.0-beta.2"), &v("1.0.0-beta.10")).ok(), Some(-1));
        assert_eq!(compare_versions(&v("1.0.0-alpha"), &v("1.0.0-beta")).ok(), Some(-1));
        assert!(compare_versions(&v("^1.2.3"), &v("1.0.0")).is_err());
        assert!(compare_versions(&v("latest"), &v("1.0.0")).is_err());
    }
}
