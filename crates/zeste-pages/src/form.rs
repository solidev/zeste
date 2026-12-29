//! [`Form`]: the fields of a form posted to a page
//! (`application/x-www-form-urlencoded`), read by name: Django's
//! `request.POST`.

use std::str::FromStr;

use super::call::PageCall;
use super::lang::SiteLanguage;
use zeste::api::params::RawParams as _;

/// A form's fields, in the order they were sent; a name may come several
/// times (checkboxes, a `<select multiple>`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Form {
    fields: Vec<(String, String)>,
}

impl Form {
    /// The fields of `body`, an url-encoded form (`a=1&b=x+y`).
    pub fn parse(body: &str) -> Form {
        Form {
            fields: zeste::api::QueryParams::parse(body).pairs(),
        }
    }

    /// The first value of `name`, as sent; `None` when the form has none.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// The value of `name`, its spaces trimmed; `""` when the form has
    /// none: what an `<input>` left empty sends.
    pub fn text(&self, name: &str) -> &str {
        self.get(name).map(str::trim).unwrap_or("")
    }

    /// Every value of `name` (checkboxes of one name), in their order.
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    /// The value of `name` read as a `T`: `None` when it is missing or
    /// empty, `Some(Err(..))` when it does not parse (a form's error to
    /// show beside its field). A date is read in its one format
    /// (`zeste::api::dates`).
    pub fn parsed<T: FromStr>(&self, name: &str) -> Option<Result<T, T::Err>> {
        let text = self.text(name);
        (!text.is_empty()).then(|| zeste::api::dates::parse(text))
    }

    /// Is the checkbox `name` checked (sent, whatever its value)?
    pub fn checked(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    /// Every field, as sent.
    pub fn fields(&self) -> &[(String, String)] {
        &self.fields
    }
}

impl<L: SiteLanguage> PageCall<L> {
    /// The form posted to the page (`application/x-www-form-urlencoded`,
    /// a `<form method="post">`'s); empty for another body.
    pub fn form(&self) -> Form {
        let urlencoded = self
            .request
            .header("content-type")
            .is_some_and(|t| t.starts_with("application/x-www-form-urlencoded"));
        match (urlencoded, std::str::from_utf8(&self.request.body)) {
            (true, Ok(body)) => Form::parse(body),
            _ => Form::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Form;
    use zeste::db::jiff::civil::{Date, DateTime};

    #[test]
    fn a_date_is_read_as_a_browser_sends_it() {
        let form = Form::parse("day=2026-01-02&at=2026-01-02T08%3A00&guessed=20260102&none=");
        assert!(matches!(form.parsed::<Date>("day"), Some(Ok(_))));
        assert!(matches!(form.parsed::<DateTime>("at"), Some(Ok(_))));
        assert!(matches!(form.parsed::<Date>("guessed"), Some(Err(_))));
        assert!(matches!(form.parsed::<DateTime>("day"), Some(Err(_))));
        assert!(form.parsed::<Date>("none").is_none());
    }
}
