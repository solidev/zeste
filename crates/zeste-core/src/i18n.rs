//! Translated fields (`#[i18n]`, book: "Translated fields"): the
//! application's languages ([`Language`], `#[derive(zeste::Languages)]`),
//! preferred ones ([`Langs`]), and a translation's status ([`Status`],
//! [`Entry`], the statuses shown: [`Accept`]).

pub use zeste_query::i18n::*;

/// A field's translation in one language, as `#[zeste::i18n(status)]`
/// keeps it in the language's status column (`i18n_en`): its status,
/// and when it was set.
#[crate::json]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// How the translation came.
    pub status: Status,
    /// When the status was set.
    pub at: zeste_query::jiff::Timestamp,
}

impl Entry {
    /// `status`, now.
    pub fn now(status: Status) -> Entry {
        Entry {
            status,
            at: zeste_query::jiff::Timestamp::now(),
        }
    }
}
