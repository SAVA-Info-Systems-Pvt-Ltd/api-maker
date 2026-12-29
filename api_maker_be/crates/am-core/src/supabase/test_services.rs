//! What the live tests of the Supabase parts ask : a database of Supabase's image, a Redis, Deno. `scripts/test-all/run.sh cargo` starts
//! them and says where they are.
//!
//! A test which has none of its own to ask FAILS : one which does nothing looks like one which passed, and what Supabase answers is
//! compared nowhere then. `AM_TEST_WITHOUT_SUPABASE=1` leaves these tests out, for whoever works on something else.

/// Whether these tests are left out. Panics when they are not : `what` is missing, and the test can not run.
pub(crate) fn left_out(what: &str) -> bool {
    let is_left_out = std::env::var("AM_TEST_WITHOUT_SUPABASE").is_ok_and(|said| said == "1");
    assert!(
        is_left_out,
        "{what} : this test did not run. `scripts/test-all/run.sh cargo` starts what it needs ; \
         AM_TEST_WITHOUT_SUPABASE=1 leaves the tests of the Supabase parts out"
    );
    is_left_out
}

/// The address of a service, by the name of the variable which says it.
pub(crate) fn address(name: &str) -> Option<String> {
    let there = std::env::var(name).ok().filter(|address| !address.is_empty());
    there.or_else(|| {
        left_out(&format!("{name} is not set"));
        None
    })
}

/// A database of Supabase's image, with its roles and the schemas of its services (`AM_TEST_SUPABASE_DB`).
pub(crate) fn supabase_database() -> Option<String> {
    address("AM_TEST_SUPABASE_DB")
}

/// Any PostgreSQL (`AM_TEST_POSTGRESQL`).
pub(crate) fn postgresql() -> Option<String> {
    address("AM_TEST_POSTGRESQL")
}

/// A Redis (`AM_TEST_REDIS`).
pub(crate) fn redis() -> Option<String> {
    address("AM_TEST_REDIS")
}
