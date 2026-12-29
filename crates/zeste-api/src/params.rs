//! Query-string parameters.
//!
//! An application reads none by name: its parameters are typed
//! ([`crate::parameters`]), and the methods that read the query string
//! by name are those of [`RawParams`], a trait zeste's own crates import
//! (`zeste::__private::RawParams`). Without the import,
//! `ctx.params.get("x")` does not compile.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::str::FromStr;

use crate::dates;
use crate::error::ApiError;

/// The decoded query string. A repeated parameter keeps its last value, like
/// Django's `QueryDict.get`.
#[derive(Debug, Clone, Default)]
pub struct QueryParams {
    pairs: Vec<(String, String)>,
}

impl QueryParams {
    /// Decodes a query string (without its `?`).
    pub fn parse(query_string: &str) -> Self {
        QueryParams {
            pairs: form_urlencoded::parse(query_string.as_bytes())
                .into_owned()
                .collect(),
        }
    }

    /// Parameters given as pairs, already decoded: the filters inside a
    /// nested field's parentheses (`labels_details(type=bio)`).
    pub fn from_pairs(pairs: Vec<(String, String)>) -> Self {
        QueryParams { pairs }
    }

    /// Every pair, in the order of the query string.
    fn all_pairs(&self) -> Vec<(String, String)> {
        self.pairs.clone()
    }

    /// The value of `name`, present or not, possibly empty.
    fn raw(&self, name: &str) -> Option<&str> {
        self.pairs
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// The same without these parameters.
    pub fn without(&self, names: &[&str]) -> QueryParams {
        QueryParams {
            pairs: self
                .pairs
                .iter()
                .filter(|(k, _)| !names.contains(&k.as_str()))
                .cloned()
                .collect(),
        }
    }

    /// The same with `name` set to `value` (replacing it).
    pub fn with(&self, name: &str, value: &str) -> QueryParams {
        let mut params = self.without(&[name]);
        params.pairs.push((name.to_owned(), value.to_owned()));
        params
    }

    /// The value of `name` if it is present and not empty: filters ignore
    /// empty values (`?status=`).
    fn non_empty(&self, name: &str) -> Option<&str> {
        self.raw(name).filter(|v| !v.is_empty())
    }

    /// Every value of `name` that is not empty, in order: a list sent as
    /// a name repeated (`?a=1&a=2`), django-filter's multiple choices.
    fn every_value(&self, name: &str) -> Vec<&str> {
        self.pairs
            .iter()
            .filter(|(k, v)| k == name && !v.is_empty())
            .map(|(_, v)| v.as_str())
            .collect()
    }
}

/// Reading the query string by name: zeste's own crates (the pagination,
/// the fields, the cache's key), never an application's, whose
/// parameters are typed ([`crate::parameters`]). Hidden from the
/// documentation; an application that imports it
/// (`zeste::__private::RawParams`) steps out of the checks on purpose.
#[doc(hidden)]
pub trait RawParams {
    /// Every pair, in the order of the query string.
    fn pairs(&self) -> Vec<(String, String)>;
    /// The value of `name`, present or not, possibly empty.
    fn get(&self, name: &str) -> Option<&str>;
    /// The value of `name` if it is present and not empty.
    fn value(&self, name: &str) -> Option<&str>;
}

impl RawParams for QueryParams {
    fn pairs(&self) -> Vec<(String, String)> {
        self.all_pairs()
    }
    fn get(&self, name: &str) -> Option<&str> {
        self.raw(name)
    }
    fn value(&self, name: &str) -> Option<&str> {
        self.non_empty(name)
    }
}

/// A comma-separated list as the value of one parameter (`ids=1,2,3`); empty
/// items are skipped.
#[derive(Debug, Clone, PartialEq)]
pub struct CommaList<T>(pub Vec<T>);

impl<T: FromStr> FromStr for CommaList<T> {
    type Err = T::Err;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        raw.split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(dates::parse)
            .collect::<Result<Vec<T>, _>>()
            .map(CommaList)
    }
}

/// A parser of these parameters, for zeste's crates and their tests
/// (`zeste::__private::raw_parser`): an application is handed one.
#[doc(hidden)]
pub fn raw_parser(params: &QueryParams) -> Parser<'_> {
    Parser::new(params)
}

/// The error of a parameter the resource refuses.
pub const REFUSED: &str = "This filter is not supported."; // the OpenAPI document's example: English

/// Typed reading of filter parameters. Errors are collected per parameter and
/// reported together, as django-filter does.
pub struct Parser<'a> {
    params: &'a QueryParams,
    errors: BTreeMap<String, Vec<crate::Message>>,
}

impl<'a> Parser<'a> {
    /// A parser of `params`. zeste makes it and hands it to the filtersets
    /// and the typed parameters (an application reads nothing by name);
    /// a page's list (`zeste::pages::Listing`) makes its own.
    pub fn new(params: &'a QueryParams) -> Self {
        Parser {
            params,
            errors: BTreeMap::new(),
        }
    }

    fn error(&mut self, name: &str, message: impl Into<crate::Message>) {
        self.errors
            .entry(name.to_owned())
            .or_default()
            .push(message.into());
    }

    /// The first of `names` that carries a value: a parameter and its aliases
    /// (`restos`, `resto`).
    fn first(&self, names: &[&'a str]) -> Option<(&'a str, &'a str)> {
        names
            .iter()
            .find_map(|name| self.params.value(name).map(|v| (*name, v)))
    }

    /// The first of `names` that carries a value, with every value it
    /// carries joined by commas: a list sent repeated (`?a=1&a=2,3`) read
    /// as one sent in one value (`?a=1,2,3`).
    fn joined(&self, names: &[&'a str]) -> Option<(&'a str, String)> {
        names.iter().find_map(|name| {
            let values = self.params.every_value(name);
            (!values.is_empty()).then(|| (*name, values.join(",")))
        })
    }

    /// Is one of `names` in the query string, whatever its value, even
    /// empty? A typed parameter's `#[parameter(present)]`: Django's
    /// `"flat" in request.query_params`.
    pub fn present(&self, names: &[&'a str]) -> bool {
        names.iter().any(|name| self.params.get(name).is_some())
    }

    /// A typed parameter ([`crate::parameters`]), by its name and its
    /// aliases: `None` when none is sent (or sent empty), or when the
    /// value does not parse (the error is recorded).
    pub fn param<T: crate::parameters::ParamType>(&mut self, names: &[&'a str]) -> Option<T> {
        let (name, raw) = match T::LIST {
            true => self.joined(names)?,
            false => self
                .first(names)
                .map(|(name, raw)| (name, raw.to_owned()))?,
        };
        match T::parse(&raw) {
            Ok(value) => Some(value),
            Err(message) => {
                self.error(name, message);
                None
            }
        }
    }

    /// Parameters the resource refuses (`#[filterset(refuse(..))]`): each
    /// one sent with a value is its error, a 400 that names it, as a
    /// filter's wrong value is. Sent empty, it is ignored, as any filter.
    pub fn refuse(&mut self, names: &[&'a str]) {
        for name in names {
            if self.params.value(name).is_some() {
                self.error(name, crate::Msg::FilterRefused);
            }
        }
    }

    /// The first of `names` given, as text.
    pub fn text(&mut self, names: &[&'a str]) -> Option<String> {
        self.first(names).map(|(_, v)| v.to_owned())
    }

    /// The first of `names` given, as a number: one that is not is the
    /// parameter's error.
    pub fn number<T: FromStr>(&mut self, names: &[&'a str]) -> Option<T> {
        self.parsed(names, crate::Msg::EnterNumber)
    }

    /// A value read with its `FromStr`: `message` is the error when it
    /// does not parse. A date is read in its one format
    /// ([`dates`]), and its error says it.
    pub fn parsed<T: FromStr>(&mut self, names: &[&'a str], message: crate::Msg) -> Option<T> {
        let (name, raw) = self.first(names)?;
        match dates::parse(raw.trim()) {
            Ok(v) => Some(v),
            Err(_) => {
                self.error(name, dates::message::<T>(message));
                None
            }
        }
    }

    /// A parameter of an action, read as its type: `None` when it is not
    /// sent, or cannot be read (the error is recorded).
    pub fn read<T: FromStr>(&mut self, name: &'a str) -> Option<T> {
        self.read_as(name, crate::Msg::Invalid)
    }

    /// The same, `message` the error when it does not parse: what its
    /// type says (`Enter a number.`), as a filter's.
    pub fn read_as<T: FromStr>(&mut self, name: &'a str, message: crate::Msg) -> Option<T> {
        let raw = self.params.value(name)?;
        match dates::parse(raw.trim()) {
            Ok(value) => Some(value),
            Err(_) => {
                self.error(name, dates::message::<T>(message));
                None
            }
        }
    }

    /// The same for a parameter that must be sent.
    pub fn required<T: FromStr>(&mut self, name: &'a str) -> Option<T> {
        self.required_as(name, crate::Msg::Invalid)
    }

    /// The same, with its type's message.
    pub fn required_as<T: FromStr>(&mut self, name: &'a str, message: crate::Msg) -> Option<T> {
        if self.params.value(name).is_none() {
            self.error(name, crate::Msg::ParamRequired);
            return None;
        }
        self.read_as(name, message)
    }

    /// `true` / `1`, `false` / `0`; anything else leaves the filter off, like
    /// django-filter's `BooleanWidget`.
    pub fn boolean(&mut self, names: &[&'a str]) -> Option<bool> {
        let (_, raw) = self.first(names)?;
        match raw.to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        }
    }

    /// A comma-separated list of numbers; empty items are skipped.
    pub fn numbers<T: FromStr>(&mut self, names: &[&'a str]) -> Option<Vec<T>> {
        self.parsed_list(names, crate::Msg::EnterNumbers)
    }

    /// A comma-separated list of values read with their `FromStr`; empty
    /// items are skipped, `message` is the error when one does not parse.
    pub fn parsed_list<T: FromStr>(
        &mut self,
        names: &[&'a str],
        message: crate::Msg,
    ) -> Option<Vec<T>> {
        let (name, raw) = self.joined(names)?;
        let mut out = Vec::new();
        for item in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match dates::parse(item) {
                Ok(v) => out.push(v),
                Err(_) => {
                    self.error(name, dates::list_message::<T>(message));
                    return None;
                }
            }
        }
        Some(out)
    }

    /// A key sent with its model's prefix (`stor_10`), read as `T` without
    /// it. Without the prefix, or with another, it is the parameter's error.
    pub fn key<T: FromStr>(
        &mut self,
        names: &[&'a str],
        message: crate::Msg,
        prefix: &str,
    ) -> Option<T> {
        let (name, raw) = self.first(names)?;
        match crate::keys::strip(prefix, raw.trim()).map(dates::parse) {
            Some(Ok(v)) => Some(v),
            Some(Err(_)) => {
                self.error(name, message);
                None
            }
            None => {
                self.error(
                    name,
                    crate::Msg::KeyPrefix {
                        prefix: prefix.to_owned(),
                    },
                );
                None
            }
        }
    }

    /// A comma-separated list of keys sent with their prefix.
    pub fn key_list<T: FromStr>(
        &mut self,
        names: &[&'a str],
        message: crate::Msg,
        prefix: &str,
    ) -> Option<Vec<T>> {
        let (name, raw) = self.joined(names)?;
        let mut out = Vec::new();
        for item in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            match crate::keys::strip(prefix, item).map(dates::parse) {
                Some(Ok(v)) => out.push(v),
                Some(Err(_)) => {
                    self.error(name, message);
                    return None;
                }
                None => {
                    self.error(
                        name,
                        crate::Msg::KeyPrefix {
                            prefix: prefix.to_owned(),
                        },
                    );
                    return None;
                }
            }
        }
        Some(out)
    }

    /// A comma-separated list of strings; empty items are skipped.
    pub fn texts(&mut self, names: &[&'a str]) -> Option<Vec<String>> {
        let (_, raw) = self.joined(names)?;
        Some(
            raw.split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
        )
    }

    /// The errors, together: a 400 with each parameter's.
    pub fn finish(self) -> Result<(), ApiError> {
        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(ApiError::Validation(self.errors.into()))
        }
    }
}
