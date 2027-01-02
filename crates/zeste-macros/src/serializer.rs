//! `#[derive(Serializer)]`: what an API sends of a model's rows, each
//! field selectable by the request, with what is loaded for a page beside
//! the rows (nested serializers, annotations, computed values).
//!
//! [`expand`] parses, checks, then writes:
//!
//! - `def.rs`: the struct into a [`SerializerDef`], its attribute through
//!   `args.rs` (with the lists and groups every attribute takes, and the
//!   selection keys every field shares), its fields through `field.rs`
//!   (one field's attribute into a [`Field`] of its [`Kind`]);
//! - `check.rs`: the mistakes no single attribute shows (an alias that is
//!   a field, `default_with` without `on_request`, a `skip_null` on a
//!   field never null…);
//! - `emit.rs`: the generated items, in order, from `emit/`.

mod args;
mod check;
mod def;
mod emit;
mod field;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::ext::IdentExt;
use syn::{DeriveInput, Expr, Ident, LitStr, Path, Result, Type, Visibility};

use crate::util::inner;

/// `#[derive(Serializer)]`: the struct parsed, checked, then its items
/// written.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    crate::dates::refuse_chrono(&input)?;
    let serializer = SerializerDef::parse(&input)?;
    check::all(&serializer)?;
    Ok(emit::all(&serializer))
}

/// A serializer, as its derive reads it: what every generated item is
/// written from.
struct SerializerDef {
    /// The struct's name.
    ident: Ident,
    /// The struct's visibility, given to its `…Loaded` struct.
    vis: Visibility,
    /// The model whose rows it sends (`model = …`, required).
    model: Path,
    args: SerializerArgs,
    /// The struct's doc comment: the description of its schema.
    doc: Option<String>,
    fields: Vec<Field>,
}

/// `#[serializer(..)]`.
#[derive(Default)]
struct SerializerArgs {
    /// `model = …`; required (taken out by `SerializerDef::parse`).
    model: Option<Path>,
    /// `alias(..)` and `prefix(..)`, in the order written.
    aliases: Vec<AliasDef>,
    /// `skip_nulls`: every field that can be null is left out when it is.
    skip_nulls: bool,
    /// `parameters(..)`: what its loaders read (`ctx.parameters::<P>()`).
    parameters: Vec<Type>,
}

/// What every kind of field can say about its selection.
#[derive(Default)]
struct Selection {
    /// `format = "money-cents"`: what its text or number is.
    format: Option<crate::limits::Format>,
    name: Option<LitStr>,
    /// `description = "…"`: what the document says of it instead of its
    /// doc comment (`""`: nothing).
    description: Option<LitStr>,
    mandatory: bool,
    on_request: bool,
    /// `default_with = "near"`: on request, but sent by default when the
    /// request has that parameter.
    default_with: Option<LitStr>,
    /// `skip_null`: left out of the row when its value is null.
    skip_null: Option<Span>,
    implies: Vec<String>,
    /// `readable(..)`: who may read the field, wherever it goes out.
    readable: Option<Readable>,
}

/// `readable(staff, superuser, authenticated, group("…", …), with = function)`:
/// any of them lets a user read the field.
#[derive(Default)]
struct Readable {
    staff: bool,
    superuser: bool,
    authenticated: bool,
    groups: Vec<syn::Expr>,
    with: Vec<Path>,
}

/// `allow(..)` on a nested field.
enum Allow {
    Names(Vec<String>),
    All,
}

/// One `alias(name = field)` or `prefix(name_ = (a, b))` entry.
struct AliasDef {
    name: Ident,
    prefix: bool,
    brings: Vec<Ident>,
}

/// Where a nested serializer's rows come from.
enum Source {
    /// A foreign key of the row; `via` adds one intermediate model:
    /// `(its type, its foreign key field to the target)`.
    One {
        key: Ident,
        via: Option<(Path, Ident)>,
    },
    /// The rows whose `by` column holds this row's key.
    Many { by: Expr },
    /// The rows linked to this one by an m2m hop.
    M2m { hop: Path },
}

/// What a field is: a column, a nested serializer, a computed value, the
/// ids of a many-to-many relation, or an annotation.
// One value per field, while the macro runs: its size does not matter.
#[allow(clippy::large_enum_variant)]
enum Kind {
    Column {
        column: Ident,
        /// A function turning the model's value into the output's.
        with: Option<Path>,
    },
    Nested {
        source: Source,
        /// The rows a many relation is read from, when not all of them.
        query: Option<Expr>,
        /// The row field holding the key of a many relation.
        from: Ident,
        fields: Option<Vec<String>>,
        /// What a request may ask for inside, beyond `fields`.
        allow: Option<Allow>,
        /// Each name of `fields(..)` and `allow(..)`, with its key and
        /// where it is written: checked against the child's fields.
        named: Vec<(&'static str, String, Span)>,
        /// The filterset, ordering and search a `many` field's rows take in
        /// parentheses.
        filters: Option<Type>,
        ordering: Option<Expr>,
        search: Option<Expr>,
    },
    Computed {
        /// The function called: `loader = f`, or, for `levels = M`,
        /// zeste's loader of `M`'s grants.
        loader: TokenStream,
        /// `levels = M`: the tables it reads are `M`'s grants'.
        levels: Option<Path>,
        key: Ident,
        /// Leave the field out for a row the loader gives nothing for.
        optional: bool,
    },
    /// The ids at the other end of an m2m hop (DRF's m2m field).
    M2mIds {
        hop: Path,
        key: Ident,
        link_order: bool,
        /// `query = <Query<Target>>`: the ids read through it, in its order.
        query: Option<Expr>,
    },
    /// An SQL expression evaluated for the rows of the page.
    Annotated {
        expr: Expr,
        /// The row field holding the primary key.
        from: Ident,
        /// A function from the value read to the value written.
        with: Option<Path>,
    },
}

/// One field of the serializer, as its attribute says.
struct Field {
    ident: Ident,
    /// Its doc comment.
    doc: Option<String>,
    /// The type inside the field's `Option`.
    ty: Type,
    selection: Selection,
    kind: Kind,
    /// `reads(Model, …)` on `#[annotated]` or `#[computed]`: the models
    /// whose tables it reads besides its own.
    reads: Option<Vec<Path>>,
}

impl Field {
    /// Its name in the JSON: `name = "…"`, or the field's.
    fn json(&self) -> String {
        self.selection
            .name
            .as_ref()
            .map(LitStr::value)
            .unwrap_or_else(|| self.ident.unraw().to_string())
    }

    /// A nested field's child serializer, and whether a single one may go
    /// out as null: `Option<Vec<S>>` for a many relation, `Option<S>` for a
    /// foreign key, `Option<Option<S>>` for a nullable one that must go out
    /// as null. `None` for another kind, or for a `many` field that is no
    /// `Vec` (`check::all` refuses it).
    fn child(&self) -> Option<(&Type, bool)> {
        let Kind::Nested { source, .. } = &self.kind else {
            return None;
        };
        if !matches!(source, Source::One { .. }) {
            return inner(&self.ty, "Vec").map(|child| (child, false));
        }
        Some(match inner(&self.ty, "Option") {
            Some(child) => (child, true),
            None => (&self.ty, false),
        })
    }
}

/// How to tell a field's value is null, when it can be: `ty` is the
/// selection's content (`T` of the field's `Option<T>`), an `Option`
/// (`Option<Option<U>>`) or any JSON (`Option<Json>`, a
/// `serde_json::Value`), whose `null` is a value. A `Json<T>` of a type
/// of the application is never `null`.
fn nullable(value: &Type) -> Option<TokenStream> {
    if inner(value, "Option").is_some() {
        return Some(quote!(value.is_none()));
    }
    let Type::Path(path) = value else { return None };
    let last = path.path.segments.last()?;
    let any_json = match &last.arguments {
        syn::PathArguments::None => last.ident == "Value" || last.ident == "Json",
        syn::PathArguments::AngleBracketed(_) => {
            last.ident == "Json"
                && inner(value, "Json").is_some_and(|t| crate::util::last_ident_is(t, "Value"))
        }
        syn::PathArguments::Parenthesized(_) => false,
    };
    any_json.then(|| quote!(::zeste::__private::serde_json::Value::is_null(value)))
}
