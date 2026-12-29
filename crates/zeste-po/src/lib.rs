//! zeste's translation catalogues, read as gettext's `msgfmt` reads them.
//!
//! A crate keeps its translations in `locale/<code>.po`, beside its
//! `Cargo.toml`. Two readers need them: zeste's macros (`tr!`,
//! `#[derive(Translate)]`), which write each translation into the code
//! when the crate compiles, and `zeste messages`, which gathers the texts
//! of the code into the files. This crate is what they share, below
//! every crate of zeste's, so that the macros' crate can use it.
//!
//! - [`Catalogue::parse`]: a `.po` file's entries (contexts, plurals,
//!   `fuzzy`, obsolete `#~` entries, comments, multi-line strings), or the
//!   line where it stops making sense ([`ParseError`]);
//! - [`PluralForms`]: the header's `Plural-Forms: nplurals=2; plural=(n >
//!   1);`, its expression evaluated ([`PluralForms::index`]) or turned
//!   into Rust ([`PluralForms::to_rust`]);
//! - [`default_plural_forms`]: the rule a new file is given for its
//!   language;
//! - [`Catalogue::write`]: a catalogue as gettext writes it;
//! - [`found`]: the messages a crate's code uses, and a library's list
//!   of them ([`found::pot`]).

mod catalogue;
pub mod found;
mod parse;
mod plural;
mod strings;
mod table;
mod write;

pub use catalogue::{Catalogue, Entry};
pub use parse::ParseError;
pub use plural::{Expr, PluralForms};
pub use strings::{escape, unescape};
pub use table::default_plural_forms;

/// The stable key of a library's text: what a library's call and an
/// application's translation of it agree on (FNV-1a of the library's
/// name, the context and the `msgid`).
pub fn key(library: &str, context: Option<&str>, id: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let parts = [library, "\u{0}", context.unwrap_or(""), "\u{4}", id];
    for byte in parts.iter().flat_map(|part| part.bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}
