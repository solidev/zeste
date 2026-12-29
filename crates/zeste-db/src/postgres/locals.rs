//! What a request tells the database for its transactions ([`Locals`]):
//! settings each transaction zeste opens starts with (`set_config(name,
//! value, true)`, PostgreSQL's `SET LOCAL`), so that a trigger knows who
//! writes (`current_setting('app.user_id', true)`).
//!
//! A `Db` given them ([`Db::with_locals`]) sends them with its `BEGIN`, in
//! the same round trip; a write it makes outside a transaction runs in a
//! short one of its own that sets them first. Reads are left as they are.
//! A setting is local to its transaction: nothing reaches another
//! request's use of the connection. After a transaction, the setting is
//! `''` on that connection, not NULL: a trigger reads it with
//! `nullif(current_setting('app.user_id', true), '')`.

use std::sync::Arc;

use super::Db;

/// The settings of a request's transactions: names (`app.user_id`, a dot
/// in each) and values, `None` written `''`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locals(Vec<(&'static str, Option<String>)>);

impl Locals {
    /// No setting.
    pub fn new() -> Locals {
        Locals::default()
    }

    /// `name` set to `value` (`None`: `''`).
    pub fn set(mut self, name: &'static str, value: impl ToLocal) -> Locals {
        self.0.retain(|(n, _)| *n != name);
        self.0.push((name, value.to_local()));
        self
    }

    /// The settings, in order.
    pub fn settings(&self) -> &[(&'static str, Option<String>)] {
        &self.0
    }

    /// Is there none?
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The statement that sets them: one `SELECT` of `set_config`s, the
    /// values as literals (sent with the `BEGIN`, which takes none).
    pub(super) fn statement(&self) -> String {
        let calls: Vec<String> = self
            .0
            .iter()
            .map(|(name, value)| {
                format!(
                    "set_config({}, {}, true)",
                    literal(name),
                    literal(value.as_deref().unwrap_or(""))
                )
            })
            .collect();
        format!("SELECT {}", calls.join(", "))
    }
}

fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// A value a setting can hold: its text. `None` is `''`.
pub trait ToLocal {
    /// The setting's text.
    fn to_local(self) -> Option<String>;
}

macro_rules! to_local {
    ($($t:ty),*) => {$(
        impl ToLocal for $t {
            fn to_local(self) -> Option<String> {
                Some(self.to_string())
            }
        }
    )*};
}

impl ToLocal for zeste_query::UserKey {
    fn to_local(self) -> Option<String> {
        Some(self.to_string())
    }
}

to_local!(
    i16,
    i32,
    i64,
    u32,
    u64,
    bool,
    String,
    &str,
    zeste_query::uuid::Uuid
);

impl<T: ToLocal> ToLocal for Option<T> {
    fn to_local(self) -> Option<String> {
        self.and_then(ToLocal::to_local)
    }
}

impl Db {
    /// The same connections, whose transactions (and writes outside one)
    /// start with `locals`: see [`Locals`]. Empty: none.
    pub fn with_locals(&self, locals: Locals) -> Db {
        Db {
            locals: (!locals.is_empty()).then(|| Arc::new(locals)),
            ..self.clone()
        }
    }

    /// The settings this `Db`'s transactions start with.
    pub fn locals(&self) -> Option<&Locals> {
        self.locals.as_deref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statement_quotes_its_values() {
        let locals = Locals::new()
            .set("app.user_id", Some(42_i64))
            .set("app.name", "l'été")
            .set("app.group", None::<i64>);
        assert_eq!(
            locals.statement(),
            "SELECT set_config('app.user_id', '42', true), set_config('app.name', 'l''été', true), \
             set_config('app.group', '', true)"
        );
    }
}
