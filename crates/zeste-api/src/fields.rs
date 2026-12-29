//! On-demand fields: which fields of a serializer go out for this request.
//!
//! Same rules as the `DynamicFieldsSerializerMixin` of a real Django
//! application:
//!
//! - no `fields` parameter: every field except the on-request ones, plus
//!   those named by `include`;
//! - `fields=a,b`: only those (an empty `fields=` selects nothing), and
//!   those named by `include` (the mixin did not read `include` with
//!   `fields`: zeste adds them, as a client sending both means);
//! - an alias (`storage_relations_members`) or a name starting with a
//!   prefix (`earticle_code`, prefix `earticle_`) is read as the fields it
//!   brings, in `fields`, `include` and `omit` (the book, Serializers);
//! - the fields implied by a selected field are added (one level);
//! - mandatory fields are always added;
//! - `omit` removes last, mandatory fields included.
//!
//! The same rules apply inside a nested field (the book, Serializers):
//!
//! ```text
//! list    := item ("," item)*
//! item    := name ("(" filters ")")? ("." item | "[" list "]")?
//! filters := filter (";" filter)*
//! filter  := name "=" value
//! ```
//!
//! - `client_details[cvva,code]`, or `client_details.cvva`: a selection
//!   inside `client_details`, with the top level's rules. A nested field
//!   the request says nothing about sends what the derive fixes.
//! - `labels_details(type=bio;ids=1,2)`: filters for a `many` nested
//!   field's rows, read by the nested field's filterset.
//! - in `omit`, `client_details[code]` removes `code` and keeps the field.
//! - A field named several times is merged; one filter given two values is
//!   a 400.
//!
//! What a request may reach: inside a nested field, only the fields the
//! derive sends and those it `allow`s; anywhere, only the fields the user
//! may read (`readable`): a field one may not read is simply absent.
//!
//! The limits, [`FieldSet`] and the types the reading shares are here; the
//! rest by concern: `def.rs` (what the derive writes of each field), `set.rs`
//! (what a set answers), `reader.rs` (the grammar, read), `resolver.rs`
//! (from the items read to a set, level by level).

mod def;
mod reader;
mod resolver;
mod set;
#[cfg(test)]
mod tests;

use crate::auth::Identity;
use crate::error::ApiError;
use crate::params::QueryParams;

pub use def::{Alias, FieldDef, NestedDef};
pub use set::UnknownFields;

/// How deep a selection may go: `a[b[c[d[e]]]]`.
pub const MAX_DEPTH: usize = 5;
/// How many names one parameter may hold, at every level together.
pub const MAX_ITEMS: usize = 200;

/// Who may read a field: given the request's user, or none.
pub type Readable = fn(Option<&Identity>) -> bool;

/// What a request may ask for inside a nested field, beyond what the derive
/// sends.
#[derive(Debug, Clone, Copy)]
pub enum Allow {
    /// These fields (none: the selection can be narrowed, not widened).
    Only(&'static [&'static str]),
    /// Every field of the child serializer.
    All,
}

/// The filters a `many` nested field takes in parentheses.
#[derive(Debug, Clone, Copy)]
pub struct NestedFilters {
    /// The names the parentheses may hold: the filterset's parameters, and
    /// `ordering` and `search` when the field takes them.
    pub names: fn() -> Vec<String>,
    /// Reads the parameters as the load will: a wrong value is an error,
    /// before anything is read.
    pub check: fn(&QueryParams) -> Result<(), ApiError>,
}

/// The tables the fields of `defs` read besides their model's, whichever
/// are selected, nested fields included: `None` when one cannot be told.
/// For a nested field, what any of its fields may read.
pub fn every_read(defs: &[FieldDef], out: &mut Vec<&'static str>) -> Option<()> {
    for def in defs {
        if let Some(reads) = def.reads {
            out.extend(reads()?);
        }
        if let Some(nested) = &def.nested {
            every_read((nested.fields)(), out)?;
        }
    }
    Some(())
}

/// The key of a nested field's name: what [`Nests`] is implemented for.
/// A number, since a trait cannot be told apart by a text.
pub const fn nested_key(name: &str) -> u64 {
    // FNV-1a.
    let name = name.as_bytes();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut i = 0;
    while i < name.len() {
        hash = (hash ^ name[i] as u64).wrapping_mul(0x0000_0100_0000_01b3);
        i += 1;
    }
    hash
}

/// A serializer's nested field, by its name's [`nested_key`]: the child
/// serializer. The `Serializer` derive implements it for each `#[nested]`
/// field; a path of a mode's `hide(..)` (`client_details.siret`) is
/// followed through it when the code compiles, whatever its depth.
///
/// A serializer written by hand that nests another says so the same way:
///
/// ```ignore
/// # // from: examples/api/src/journeys/board.rs#nests
/// impl Nests<{ nested_key("destination_details") }> for BoardOut {
///     type Child = StationBrief;
/// }
/// ```
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no nested field of that name",
    label = "the name before a `.` is not a nested field of `{Self}`",
    note = "a path of `hide(..)` goes through `#[nested]` fields only: `hide(client_details.siret)` \
            hides `siret` inside the nested field `client_details`"
)]
pub trait Nests<const KEY: u64> {
    /// The nested field's serializer.
    type Child: crate::resource::Serializer;
}

/// Is `path`'s first name (`client_details` of `client_details.siret`) a
/// field of `defs`? What a nested field's `fields(..)` and `allow(..)`,
/// and each name of a mode's `hide(..)`, are checked by when the code
/// compiles.
pub const fn has_field(defs: &[FieldDef], path: &str) -> bool {
    let path = path.as_bytes();
    let mut end = 0;
    while end < path.len() && path[end] != b'.' {
        end += 1;
    }
    let mut i = 0;
    while i < defs.len() {
        let name = defs[i].name.as_bytes();
        if name.len() == end {
            let mut j = 0;
            while j < end && name[j] == path[j] {
                j += 1;
            }
            if j == end {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// The set of fields selected for a request: for each field, selected or
/// not, and for a nested field the request said something about, its own
/// selection and its filters.
#[derive(Debug, Clone)]
pub struct FieldSet {
    defs: &'static [FieldDef],
    on: Vec<bool>,
    /// The selection inside a nested field, when the request gave one.
    children: Vec<Option<FieldSet>>,
    /// The filters of a nested field, when the request gave some.
    filters: Vec<Option<QueryParams>>,
    /// Paths a mode hides below a nested field whose selection is the
    /// derive's: applied when it is built.
    hidden: Vec<Vec<String>>,
}

/// One name of a parameter, with what follows it.
#[derive(Debug, Clone, PartialEq)]
struct Item {
    name: String,
    filters: Vec<(String, String)>,
    /// `None`: the name alone; `Some`: a selection inside (`a[..]`, `a.b`).
    sub: Option<Vec<Item>>,
}

/// The parameters at one level.
#[derive(Default)]
struct Spec {
    fields: Option<Vec<Item>>,
    include: Vec<Item>,
    omit: Vec<Item>,
}

impl Spec {
    fn is_empty(&self) -> bool {
        self.fields.is_none() && self.include.is_empty() && self.omit.is_empty()
    }
}

struct Resolver<'a> {
    unknown: UnknownFields,
    user: Option<&'a Identity>,
    /// The request's parameters: a field may be sent by default with one
    /// (`default_with`), at every level.
    params: &'a QueryParams,
    /// The unknown names, by path: reported together.
    unknowns: Vec<String>,
}
