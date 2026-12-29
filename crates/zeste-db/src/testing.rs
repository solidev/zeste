//! The database of the tests: where it is, and what a test does without
//! one.
//!
//! A test on PostgreSQL that cannot run does not pass: it fails, and says
//! how to give it a database, or how to skip such tests on purpose. A
//! test that returned early without a database was green, and a whole
//! suite could be green without having checked anything.

#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "what a test calls: a panic is how a test fails"
)]

use std::path::{Path, PathBuf};

/// The variable that gives the tests their database.
pub const DATABASE_URL: &str = "ZESTE_TEST_DATABASE_URL";

/// Set to `1` (or `true`, `yes`, `on`) to skip the tests on PostgreSQL on
/// purpose: they then pass without running.
pub const SKIP_DATABASE: &str = "ZESTE_TEST_SKIP_DATABASE";

/// The address of the tests' database: [`DATABASE_URL`], from the
/// environment or else from the project's `.env` (the nearest one above
/// the crate being tested: `cargo test` does not read it).
///
/// `None` when the tests on PostgreSQL are skipped on purpose
/// ([`SKIP_DATABASE`]): the caller returns, and its test passes.
///
/// # Panics
///
/// When there is no address and the tests are not skipped on purpose: the
/// test fails, with what to do.
#[track_caller]
pub fn database_url() -> Option<String> {
    let skip = crate::settings::flag(SKIP_DATABASE).unwrap_or_else(|error| panic!("{error}"));
    let found = crate::settings::text(DATABASE_URL).or_else(|| {
        let from = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from)?;
        from_dotenv(&from, DATABASE_URL)
    });
    match resolve(found, skip.unwrap_or(false)) {
        Ok(url) => url,
        Err(what_to_do) => panic!("{what_to_do}"),
    }
}

/// What a test does: run on `found`, pass without running (`skip`), or
/// fail with a message.
fn resolve(found: Option<String>, skip: bool) -> Result<Option<String>, String> {
    match (found, skip) {
        (_, true) => {
            eprintln!("{SKIP_DATABASE} is set: the test on PostgreSQL is skipped");
            Ok(None)
        }
        (Some(url), false) => Ok(Some(url)),
        (None, false) => Err(format!(
            "this test needs PostgreSQL, and {DATABASE_URL} is not set.\n\
             - give it a database: {DATABASE_URL}=postgres://user:password@host:port/database, \
             in the environment or in the project's .env (the tests make schemas of their own there);\n\
             - or skip the tests on PostgreSQL on purpose: {SKIP_DATABASE}=1"
        )),
    }
}

/// The value of `name` in the nearest `.env` at or above `from`.
fn from_dotenv(from: &Path, name: &str) -> Option<String> {
    let file = from
        .ancestors()
        .map(|folder| folder.join(".env"))
        .find(|file| file.is_file())?;
    let content = std::fs::read_to_string(file).ok()?;
    value_in(&content, name)
}

/// The value of `name` in the text of a `.env`: `NAME=value`, with or
/// without `export`, with or without quotes; comments and other lines
/// left alone.
fn value_in(content: &str, name: &str) -> Option<String> {
    content.lines().find_map(|line| {
        let line = line.trim();
        let line = line.strip_prefix("export ").unwrap_or(line);
        let (key, value) = line.split_once('=')?;
        if key.trim() != name {
            return None;
        }
        let value = value.trim();
        let value = value
            .strip_prefix('"')
            .and_then(|v| v.strip_suffix('"'))
            .or_else(|| value.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')))
            .unwrap_or(value);
        (!value.is_empty()).then(|| value.to_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_database_a_test_fails_unless_skipped_on_purpose() {
        let url = || Some("postgres://x".to_owned());
        assert_eq!(resolve(url(), false), Ok(url()));
        assert_eq!(resolve(None, true), Ok(None));
        // Skipped on purpose even with a database at hand.
        assert_eq!(resolve(url(), true), Ok(None));
        let message = resolve(None, false).unwrap_err();
        assert!(message.contains(DATABASE_URL), "{message}");
        assert!(message.contains("ZESTE_TEST_SKIP_DATABASE=1"), "{message}");
    }

    #[test]
    fn the_address_is_read_from_a_dotenv() {
        let content = "# the tests\nDATABASE_URL=postgres://app\n\
                       ZESTE_TEST_DATABASE_URL=postgres://tests\nexport OTHER=\"quoted\"\nEMPTY=\n";
        assert_eq!(
            value_in(content, "ZESTE_TEST_DATABASE_URL").as_deref(),
            Some("postgres://tests")
        );
        assert_eq!(value_in(content, "OTHER").as_deref(), Some("quoted"));
        assert_eq!(value_in(content, "EMPTY"), None);
        assert_eq!(value_in(content, "ABSENT"), None);
    }
}
