//! A message as the code writes it, in `tr!(..)` or `#[msg(..)]`: its
//! key (a text, a plural, or an id), its context, its values.

use proc_macro2::{Span, TokenStream};
use syn::{Ident, LitStr};

/// What the code says of a message.
pub struct Message {
    /// `ctx = ".."`: the `msgctxt`.
    pub context: Option<LitStr>,
    /// The text, or the id.
    pub key: Key,
    /// The values, in the order written.
    pub values: Vec<Value>,
    /// Where a mistake of the message is said.
    pub span: Span,
    /// `count = field`: the value that counts a plural, when said.
    pub count: Option<Ident>,
    /// Whether the values are a struct's fields: a field the texts do
    /// not name is data, not a mistake.
    pub fields: bool,
}

/// How a message is found in the catalogues.
pub enum Key {
    /// A text, its own key; with a plural, its master's two forms.
    Text {
        singular: LitStr,
        plural: Option<LitStr>,
    },
    /// `id = "home.intro"`: a long text, written in every catalogue, the
    /// master's included.
    Id(LitStr),
}

/// A value: `name = expression` in `tr!`, a field in a derive.
pub struct Value {
    /// What the texts call it (`{name}`).
    pub name: Ident,
    /// What it is: the expression, or the field's binding.
    pub expr: TokenStream,
}

impl Message {
    /// The `msgid`: the master's text, or the id.
    pub fn id(&self) -> String {
        match &self.key {
            Key::Text { singular, .. } => singular.value(),
            Key::Id(id) => id.value(),
        }
    }

    /// The `msgctxt`, when there is one.
    pub fn context(&self) -> Option<String> {
        self.context.as_ref().map(LitStr::value)
    }

    /// Whether the message has forms (a plural): a text given its plural,
    /// or a counted id (given `n` or `count` in `tr!`, `count = field` in a
    /// derive).
    pub fn is_plural(&self) -> bool {
        match &self.key {
            Key::Text { plural, .. } => plural.is_some(),
            Key::Id(_) => {
                let counted = self
                    .values
                    .iter()
                    .any(|v| v.name == "n" || v.name == "count");
                self.count.is_some() || (!self.fields && counted)
            }
        }
    }

    /// The value that counts a plural: the one `count = ..` names, else
    /// the one named `n`, else `count`.
    pub fn count(&self) -> syn::Result<Option<&Value>> {
        if !self.is_plural() {
            return Ok(None);
        }
        let named = |name: &str| self.values.iter().find(|v| v.name == name);
        if let Some(count) = &self.count {
            return named(&count.to_string()).map(Some).ok_or_else(|| {
                syn::Error::new(
                    count.span(),
                    format!("`count = {count}`: no field `{count}`"),
                )
            });
        }
        match (named("n"), named("count")) {
            (Some(n), None) | (None, Some(n)) => Ok(Some(n)),
            (Some(_), Some(_)) => Err(syn::Error::new(
                self.span,
                "a plural is counted by one value, named `n` or `count`: not both",
            )),
            (None, None) => Err(syn::Error::new(
                self.span,
                "a plural is counted by a value named `n` or `count`: \
                 `tr!(lang, \"{n} book\", \"{n} books\", n = books.len())`",
            )),
        }
    }
}

/// Whether `id` is an id's shape: dotted names of `a-z`, `0-9`, `_`.
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id.split('.').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        })
}

/// An id checked for its shape.
pub fn checked_id(id: LitStr) -> syn::Result<LitStr> {
    match is_id(&id.value()) {
        true => Ok(id),
        false => Err(syn::Error::new(
            id.span(),
            format!(
                "`{}` is not an id: an id is a dotted name (`home.intro`), and a text is given \
                 without `id =`",
                id.value()
            ),
        )),
    }
}
