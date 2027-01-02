//! The formats a field may say (`format = "email"`), a closed list: two
//! are checked, `money-cents` is said for the screens. The macros hold the
//! same list (`zeste-macros/src/limits.rs`).

use crate::Msg;

/// What a text or a number is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// `email`: an email address, checked.
    Email,
    /// `uri`: the address of a page, `http://` or `https://`, checked.
    Uri,
    /// `money-cents`: an amount in hundredths, which a screen shows and
    /// asks for in units (`1250` is `12.50`). Said, not checked.
    MoneyCents,
}

impl Format {
    /// Its word in the schema.
    pub fn word(self) -> &'static str {
        match self {
            Format::Email => "email",
            Format::Uri => "uri",
            Format::MoneyCents => "money-cents",
        }
    }

    /// What is said of `text` when it is not of the format.
    pub fn refused(self, text: &str) -> Option<Msg> {
        match self {
            Format::Email => (!is_email(text)).then_some(Msg::Email),
            Format::Uri => (!is_url(text)).then_some(Msg::Url),
            Format::MoneyCents => None,
        }
    }
}

/// `name@host.tld`, as a browser's `<input type="email">` reads it, with a
/// dot in the host: no proof that the address exists.
fn is_email(text: &str) -> bool {
    let Some((name, host)) = text.rsplit_once('@') else {
        return false;
    };
    let allowed = |c: char| c.is_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(c);
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(allowed)
        && host.contains('.')
        && is_host(host)
}

/// Names of letters, digits and dashes, separated by dots.
fn is_host(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
}

/// `http://` or `https://`, a host (a name, an IPv4 or a bracketed IPv6
/// address; a port), then anything without a space. No other scheme: a
/// `javascript:` in a link is a script.
fn is_url(text: &str) -> bool {
    let Some((scheme, rest)) = text.split_once("://") else {
        return false;
    };
    if !["http", "https"]
        .iter()
        .any(|s| scheme.eq_ignore_ascii_case(s))
        || text.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return false;
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..end];
    let authority = authority.rsplit_once('@').map_or(authority, |(_, at)| at);
    if let Some((address, port)) = authority.strip_prefix('[').and_then(|a| a.split_once(']')) {
        return address.parse::<std::net::Ipv6Addr>().is_ok()
            && (port.is_empty() || port.strip_prefix(':').is_some_and(is_port));
    }
    match authority.split_once(':') {
        Some((host, port)) => is_host(host) && is_port(port),
        None => is_host(authority),
    }
}

fn is_port(port: &str) -> bool {
    port.parse::<u16>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails() {
        for good in ["a@b.fr", "jo.o'neil+x@mail.example.org", "é@exemple.fr"] {
            assert!(is_email(good), "{good}");
        }
        for bad in [
            "", "a", "@b.fr", "a@b", "a b@c.fr", "a@b..fr", "a@-b.fr", "a@b@c.fr",
        ] {
            assert!(!is_email(bad), "{bad}");
        }
    }

    #[test]
    fn urls() {
        for good in [
            "https://example.org",
            "HTTP://localhost:8000/a?b=c#d",
            "https://u:p@example.org/",
            "http://[::1]:80/x",
            "http://127.0.0.1",
        ] {
            assert!(is_url(good), "{good}");
        }
        for bad in [
            "",
            "example.org",
            "javascript:alert(1)",
            "javascript://example.org/%0aalert(1)",
            "https://",
            "https:///x",
            "http://a b",
            "http://a:99999",
            "http://[x]",
        ] {
            assert!(!is_url(bad), "{bad}");
        }
    }
}
