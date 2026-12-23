//! The number of API Maker : the version of this workspace, and in a release the number of that release.
//!
//! What says the number reads it here, not with `env!("CARGO_PKG_VERSION")` in its own crate : that writes the number
//! into the code of each function which says it, and a release of another number compiled all of those again, with what
//! stands next to them. This one is a `static` : their code holds the place of the number, not the number, so another
//! one compiles this crate alone.

/// The number : `4.8.0`, `4.9.0-beta.1`.
pub static VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn the_number_is_the_one_of_the_workspace() {
        let number = VERSION.split('-').next().unwrap_or_default();
        assert_eq!(number.split('.').filter(|part| part.parse::<u32>().is_ok()).count(), 3, "{VERSION}");
    }
}
