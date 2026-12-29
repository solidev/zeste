//! Settings read from the environment, each in one way.
//!
//! A variable that is set to something its reader cannot use is an error
//! that names it and says what was expected: never the default, silently.
//! A variable that is set to nothing (or to spaces) is as one not set.
//!
//! zeste's own settings are here ([`NAMES`]); a plugin reads its own with
//! the same functions and declares their names when it is installed, so
//! that a variable nothing reads (`ZESTE_CORS_ORIGIN` for
//! `ZESTE_CORS_ORIGINS`) can be told ([`unread`]).

use std::str::FromStr;

/// The slowest a statement may be before it is logged as slow, in
/// milliseconds (500).
pub const SLOW_QUERY_MS: &str = "ZESTE_SLOW_QUERY_MS";
/// The largest body a request may have, in bytes (32 MiB).
pub const BODY_LIMIT: &str = "ZESTE_BODY_LIMIT";
/// How the log is written: `text` (the default) or `json`.
pub const LOG: &str = "ZESTE_LOG";

/// The most connections a pool keeps to a database (four per CPU).
pub const POOL_SIZE: &str = "ZESTE_DB_POOL_SIZE";
/// How long a request waits for a connection when the pool has none
/// free, in milliseconds (30,000): after that it is answered a 503.
pub const POOL_WAIT_MS: &str = "ZESTE_DB_POOL_WAIT_MS";

/// `off` turns throttling off, whatever the application and its resources
/// say (`on`, or nothing: as they say). zeste-auth's limits on attempts stay.
pub const THROTTLE: &str = "ZESTE_THROTTLE";
/// The rate of the requests without a user, over the application's
/// (`100/hour`).
pub const THROTTLE_ANON: &str = "ZESTE_THROTTLE_ANON";
/// The rate of each user's requests, over the application's (`1000/hour`).
pub const THROTTLE_USER: &str = "ZESTE_THROTTLE_USER";

/// `off` mounts no nested route (`/trains/{train}/wagons`), whatever the
/// application and its domains say (`on`, or nothing: as they say); the
/// flat routes stay. Read with zeste's feature `nested-routes`.
pub const NESTED_ROUTES: &str = "ZESTE_NESTED_ROUTES";

/// The proxies whose `X-Forwarded-For` tells a client's address, beside
/// the application's (`Application::trusted_proxies`): addresses and
/// networks, comma-separated (`10.0.0.0/8, 192.168.1.5`).
pub const TRUSTED_PROXIES: &str = "ZESTE_TRUSTED_PROXIES";

/// The settings zeste reads whatever the application installs.
pub const NAMES: &[&str] = &[
    SLOW_QUERY_MS,
    BODY_LIMIT,
    LOG,
    POOL_SIZE,
    POOL_WAIT_MS,
    THROTTLE,
    THROTTLE_ANON,
    THROTTLE_USER,
    NESTED_ROUTES,
    TRUSTED_PROXIES,
];

/// The beginnings of the names zeste's tools and tests read: not an
/// application's settings, and not told as unread.
pub const TOOLS: &[&str] = &["ZESTE_TEST_", "ZESTE_INSPECT_", "ZESTE_CLI_"];

/// The value of `name`, without the spaces around it; `None` when it is
/// not set, or set to nothing.
pub fn text(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// `value` read as a `T`, or an error naming `name` and what it `expects`
/// ("a number of seconds").
pub fn parse<T: FromStr>(
    name: &str,
    value: Option<&str>,
    expects: &str,
) -> Result<Option<T>, String> {
    match value {
        None => Ok(None),
        Some(value) => value
            .parse()
            .map(Some)
            .map_err(|_| format!("{name}={value}: expected {expects}")),
    }
}

/// The variable `name` read as a `T`: see [`parse`].
pub fn parsed<T: FromStr>(name: &str, expects: &str) -> Result<Option<T>, String> {
    parse(name, text(name).as_deref(), expects)
}

/// `value` read as yes or no: `1`, `true`, `yes`, `on`, or `0`, `false`,
/// `no`, `off`, in any case. Anything else is an error: `ture` is not no.
pub fn parse_flag(name: &str, value: Option<&str>) -> Result<Option<bool>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    match value.to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(Some(true)),
        "0" | "false" | "no" | "off" => Ok(Some(false)),
        _ => Err(format!("{name}={value}: expected true or false")),
    }
}

/// The variable `name` read as yes or no: see [`parse_flag`].
pub fn flag(name: &str) -> Result<Option<bool>, String> {
    parse_flag(name, text(name).as_deref())
}

/// `value` when it is one of `allowed`, or an error listing them.
pub fn parse_choice<'a>(
    name: &str,
    value: Option<&'a str>,
    allowed: &[&str],
) -> Result<Option<&'a str>, String> {
    match value {
        Some(value) if !allowed.contains(&value) => Err(format!(
            "{name}={value}: expected one of {}",
            allowed.join(", ")
        )),
        value => Ok(value),
    }
}

/// [`SLOW_QUERY_MS`], when it is set.
pub fn slow_query_ms() -> Result<Option<u64>, String> {
    parsed(SLOW_QUERY_MS, "a number of milliseconds")
}

/// [`BODY_LIMIT`], when it is set.
pub fn body_limit() -> Result<Option<usize>, String> {
    parsed(BODY_LIMIT, "a number of bytes")
}

/// [`POOL_SIZE`], when it is set.
pub fn pool_size() -> Result<Option<usize>, String> {
    match parsed(POOL_SIZE, "a number of connections, one at least")? {
        Some(0) => Err(format!(
            "{POOL_SIZE}=0: a number of connections, one at least"
        )),
        size => Ok(size),
    }
}

/// [`POOL_WAIT_MS`]: 30 seconds unless it is set.
pub fn pool_wait_ms() -> Result<u64, String> {
    Ok(parsed(POOL_WAIT_MS, "a number of milliseconds")?.unwrap_or(30_000))
}

/// [`LOG`]: is the log written as JSON?
pub fn log_json() -> Result<bool, String> {
    let value = text(LOG);
    Ok(parse_choice(LOG, value.as_deref(), &["text", "json"])? == Some("json"))
}

/// Whether [`THROTTLE`] turns throttling off.
pub fn throttle_off() -> Result<bool, String> {
    let value = text(THROTTLE);
    Ok(parse_choice(THROTTLE, value.as_deref(), &["on", "off"])? == Some("off"))
}

/// Whether [`NESTED_ROUTES`] turns nested routes off.
pub fn nested_routes_off() -> Result<bool, String> {
    let value = text(NESTED_ROUTES);
    Ok(parse_choice(NESTED_ROUTES, value.as_deref(), &["on", "off"])? == Some("off"))
}

/// What is wrong with zeste's own settings as they are now: one message
/// per variable that cannot be read. Empty when all is well.
pub fn problems() -> Vec<String> {
    [
        slow_query_ms().err(),
        body_limit().err(),
        log_json().err(),
        pool_size().err(),
        pool_wait_ms().err(),
        throttle_off().err(),
        nested_routes_off().err(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Among the variables `present`, those named `ZESTE_…` that nothing
/// reads: neither zeste ([`NAMES`]), nor its tools ([`TOOLS`]), nor what
/// the application installed (`declared`). One message each.
pub fn unread_among(present: impl Iterator<Item = String>, declared: &[&str]) -> Vec<String> {
    let mut known: Vec<&str> = NAMES.iter().chain(declared).copied().collect();
    known.sort_unstable();
    known.dedup();
    let mut names: Vec<String> = present
        .filter(|name| name.starts_with("ZESTE_"))
        .filter(|name| !known.contains(&name.as_str()))
        .filter(|name| !TOOLS.iter().any(|tool| name.starts_with(tool)))
        .collect();
    names.sort_unstable();
    names
        .into_iter()
        .map(|name| {
            format!(
                "{name} is set, and nothing in this application reads it (read: {})",
                known.join(", ")
            )
        })
        .collect()
}

/// [`unread_among`] the variables of the environment.
pub fn unread(declared: &[&str]) -> Vec<String> {
    unread_among(
        std::env::vars_os().filter_map(|(name, _)| name.into_string().ok()),
        declared,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_that_cannot_be_read_is_an_error_naming_it() {
        assert_eq!(
            parse::<usize>("ZESTE_BODY_LIMIT", None, "a number"),
            Ok(None)
        );
        assert_eq!(
            parse::<usize>("ZESTE_BODY_LIMIT", Some("1024"), "a number"),
            Ok(Some(1024))
        );
        assert_eq!(
            parse::<usize>("ZESTE_BODY_LIMIT", Some("64M"), "a number of bytes"),
            Err("ZESTE_BODY_LIMIT=64M: expected a number of bytes".to_owned())
        );
    }

    #[test]
    fn a_flag_is_yes_or_no_and_nothing_else() {
        assert_eq!(parse_flag("X", Some("TRUE")), Ok(Some(true)));
        assert_eq!(parse_flag("X", Some("off")), Ok(Some(false)));
        assert_eq!(parse_flag("X", None), Ok(None));
        assert_eq!(
            parse_flag("X", Some("ture")),
            Err("X=ture: expected true or false".to_owned())
        );
    }

    #[test]
    fn a_choice_is_one_of_those_allowed() {
        assert_eq!(
            parse_choice("ZESTE_LOG", Some("json"), &["text", "json"]),
            Ok(Some("json"))
        );
        assert_eq!(parse_choice("ZESTE_LOG", None, &["text", "json"]), Ok(None));
        assert_eq!(
            parse_choice("ZESTE_LOG", Some("jsn"), &["text", "json"]),
            Err("ZESTE_LOG=jsn: expected one of text, json".to_owned())
        );
    }

    #[test]
    fn a_variable_nothing_reads_is_told() {
        let present = [
            "PATH",
            "ZESTE_LOG",
            "ZESTE_CORS_ORIGINS",
            "ZESTE_CORS_ORIGIN",
            "ZESTE_TEST_DATABASE_URL",
            "ZESTE_INSPECT_SOURCE",
        ];
        let unread = unread_among(
            present.iter().map(|name| (*name).to_owned()),
            &["ZESTE_CORS_ORIGINS"],
        );
        assert_eq!(unread.len(), 1, "{unread:?}");
        assert!(
            unread[0].starts_with("ZESTE_CORS_ORIGIN is set"),
            "{unread:?}"
        );
        assert!(unread[0].contains("ZESTE_CORS_ORIGINS"), "{unread:?}");
    }
}
