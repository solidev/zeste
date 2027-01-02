//! The links in zeste-auth's mails: to the application's own pages (its
//! front end), which call the API with what the link carries
//! ([`Auth::links`](crate::Auth::links)).
//!
//! ```ignore
//! # // from: examples/services/src/accounts/mod.rs#links
//! auth.links(
//!     Links::base("https://app.example.com")
//!         // One of its own for a kind of mail.
//!         .reset("https://app.example.com/#/password?user={username}&token={token}"),
//! )
//! ```
//!
//! A pattern names what the link carries between braces: `{token}` (or
//! `{code}` for a sign-in code), `{username}`, `{uid}` (the user's key),
//! `{email}`; each value is percent-encoded. A pattern that names another,
//! or that does not carry its token, is said by `zeste check`.

use std::collections::BTreeMap;

/// A kind of mail zeste-auth sends, by its template's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    /// `auth_code`: a sign-in code.
    Code,
    /// `auth_pwreset`: a password reset.
    Reset,
    /// `auth_activate`: an address confirmed, an account reactivated.
    Activate,
    /// `auth_register`: an account just signed up, to activate.
    Register,
    /// `auth_email_confirm`: a new address to confirm.
    EmailConfirm,
}

impl Kind {
    /// What the link must carry for the page to call the API.
    fn secret(self) -> &'static str {
        match self {
            Kind::Code => "code",
            _ => "token",
        }
    }

    /// The builder method that sets it, for `zeste check`'s words.
    fn method(self) -> &'static str {
        match self {
            Kind::Code => "code",
            Kind::Reset => "reset",
            Kind::Activate => "activate",
            Kind::Register => "register",
            Kind::EmailConfirm => "email_confirm",
        }
    }

    /// The page below [`Links::base`].
    fn page(self) -> &'static str {
        match self {
            Kind::Code => "/signin/code?username={username}&code={code}",
            Kind::Reset => "/password/reset?username={username}&token={token}",
            Kind::Activate | Kind::Register => "/activate?username={username}&token={token}",
            Kind::EmailConfirm => "/email/confirm?token={token}",
        }
    }
}

/// The front end's pages a mail links to: [`Links::base`] for each kind
/// below one URL, a pattern of its own for a kind. None by default: a
/// mail carries its token, without a link.
#[derive(Debug, Clone, Default)]
pub struct Links {
    base: Option<String>,
    patterns: BTreeMap<Kind, String>,
}

impl Links {
    /// No link: each kind is given its pattern.
    pub fn new() -> Links {
        Links::default()
    }

    /// Every mail links below `url` (`https://app.example.com`):
    /// `{url}/signin/code?username=…&code=…`,
    /// `{url}/password/reset?username=…&token=…`,
    /// `{url}/activate?username=…&token=…` (activation and sign-up),
    /// `{url}/email/confirm?token=…`. `ZESTE_AUTH_LINKS` in
    /// [`Auth::from_env`](crate::Auth::from_env).
    pub fn base(url: &str) -> Links {
        Links {
            base: Some(url.trim_end_matches('/').to_owned()),
            patterns: BTreeMap::new(),
        }
    }

    /// The pattern of `kind`'s link.
    fn with(mut self, kind: Kind, pattern: &str) -> Links {
        self.patterns.insert(kind, pattern.to_owned());
        self
    }

    /// The link of a sign-in code (`auth_code`): `{code}`.
    pub fn code(self, pattern: &str) -> Links {
        self.with(Kind::Code, pattern)
    }

    /// The link of a password reset (`auth_pwreset`): `{token}`.
    pub fn reset(self, pattern: &str) -> Links {
        self.with(Kind::Reset, pattern)
    }

    /// The link of an activation (`auth_activate`), and of a sign-up's
    /// unless [`Links::register`] gives its own: `{token}`.
    pub fn activate(self, pattern: &str) -> Links {
        self.with(Kind::Activate, pattern)
    }

    /// The link of a sign-up (`auth_register`): `{token}`.
    pub fn register(self, pattern: &str) -> Links {
        self.with(Kind::Register, pattern)
    }

    /// The link that confirms a new address (`auth_email_confirm`):
    /// `{token}`.
    pub fn email_confirm(self, pattern: &str) -> Links {
        self.with(Kind::EmailConfirm, pattern)
    }

    /// The pattern of `kind`: its own, a sign-up's the activation's, or
    /// the base's page.
    fn pattern(&self, kind: Kind) -> Option<String> {
        if let Some(own) = self.patterns.get(&kind) {
            return Some(own.clone());
        }
        if kind == Kind::Register
            && let Some(activate) = self.patterns.get(&Kind::Activate)
        {
            return Some(activate.clone());
        }
        self.base
            .as_ref()
            .map(|base| format!("{base}{}", kind.page()))
    }

    /// The link of `kind` with these values, none without a pattern.
    pub(crate) fn link(&self, kind: Kind, values: &[(&str, &str)]) -> Option<String> {
        let pattern = self.pattern(kind)?;
        let mut link = pattern;
        for (name, value) in values {
            link = link.replace(&format!("{{{name}}}"), &encode(value));
        }
        Some(link)
    }

    /// What `zeste check` says of the patterns: a name a link cannot
    /// carry, a link without its token.
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for kind in [
            Kind::Code,
            Kind::Reset,
            Kind::Activate,
            Kind::Register,
            Kind::EmailConfirm,
        ] {
            let Some(pattern) = self.patterns.get(&kind) else {
                continue;
            };
            let secret = kind.secret();
            let allowed = [secret, "username", "uid", "email"];
            let method = kind.method();
            for name in names(pattern) {
                if !allowed.contains(&name.as_str()) {
                    problems.push(format!(
                        "zeste_auth: the link `Links::{method}(\"{pattern}\")` names `{{{name}}}`, \
                         which a link cannot carry: {{{secret}}}, {{username}}, {{uid}}, {{email}}"
                    ));
                }
            }
            if !pattern.contains(&format!("{{{secret}}}")) {
                problems.push(format!(
                    "zeste_auth: the link `Links::{method}(\"{pattern}\")` does not carry \
                     {{{secret}}}: the page it opens could not use it"
                ));
            }
        }
        problems
    }
}

/// The `{name}`s of a pattern.
fn names(pattern: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = pattern;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            break;
        };
        found.push(after[..close].to_owned());
        rest = &after[close + 1..];
    }
    found
}

/// A value percent-encoded for a URL: everything but RFC 3986's
/// unreserved characters.
fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(byte))
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_gives_each_kind_its_page() {
        let links = Links::base("https://app.example/");
        assert_eq!(
            links
                .link(Kind::Reset, &[("username", "ana b"), ("token", "x-1")])
                .as_deref(),
            Some("https://app.example/password/reset?username=ana%20b&token=x-1")
        );
        assert_eq!(
            links
                .link(Kind::Register, &[("username", "a@b"), ("token", "t")])
                .as_deref(),
            Some("https://app.example/activate?username=a%40b&token=t")
        );
        assert!(Links::new().link(Kind::Code, &[]).is_none());
    }

    #[test]
    fn a_sign_up_follows_the_activation() {
        let links = Links::new().activate("https://x/a/{token}");
        assert_eq!(
            links.link(Kind::Register, &[("token", "t")]).as_deref(),
            Some("https://x/a/t")
        );
        assert!(links.link(Kind::Reset, &[("token", "t")]).is_none());
    }

    #[test]
    fn check_says_a_wrong_pattern() {
        let links = Links::new()
            .reset("https://x/?t={tokn}")
            .code("https://x/?c={code}&u={username}");
        assert_eq!(
            links.problems(),
            [
                "zeste_auth: the link `Links::reset(\"https://x/?t={tokn}\")` names `{tokn}`, \
                 which a link cannot carry: {token}, {username}, {uid}, {email}",
                "zeste_auth: the link `Links::reset(\"https://x/?t={tokn}\")` does not carry \
                 {token}: the page it opens could not use it",
            ]
        );
    }
}
