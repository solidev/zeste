//! `#[derive(Model)]`: a struct as a table, read and queried through
//! typed paths, and written.
//!
//! [`expand`] parses, checks, then writes:
//!
//! - `args.rs`: `#[model(..)]` on the struct, `#[fk(..)]` on a key field;
//! - `def.rs`: the struct into a [`ModelDef`], its fields through
//!   `field.rs` (a field's `#[column(..)]`, its foreign keys) and
//!   `types.rs` (a field's SQL type and path type), its struct attributes
//!   through `constraints.rs` (indexes, uniques, checks, relations held
//!   elsewhere);
//! - `check.rs`: the mistakes that need the whole struct (a key that is no
//!   field, a relation named as a column…);
//! - `emit.rs`: the generated items, in order, one file each in `emit/`.

mod args;
mod check;
mod constraints;
mod def;
mod embed;
mod emit;
mod field;
mod grants;
mod spatial;
mod types;
mod uniques;
mod vector_index;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{DeriveInput, Error, Ident, LitStr, Path, Result, Type, Visibility};

use args::parse_model_args;

/// `#[derive(Model)]`: the struct parsed, checked, then its items
/// written; an `Id<…>` spelt in a field is answered with its sentence and
/// the key's alias alone.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    crate::dates::refuse_chrono(&input)?;
    let fields = def::named_fields(&input)?;
    let mut args = parse_model_args(&input)?;
    let table = required(
        args.table.take(),
        input.ident.span(),
        "#[model(table = \"…\")]",
    )?;
    if let Some(refused) = check::spelt_id(&input, fields, &args, &table) {
        return Ok(refused);
    }
    let model = ModelDef::parse(&input, fields, args, table)?;
    check::all(&model)?;
    // A mistake in `grants(..)` is told alone: the model's items are
    // written all the same, so that nothing else fails with it.
    let grants = grants::emit(&model).unwrap_or_else(Error::into_compile_error);
    let items = emit::all(&model);
    let types: Vec<(String, Type)> = model
        .columns
        .iter()
        .map(|c| (c.name.clone(), c.value_type.clone()))
        .collect();
    let embed = embed::emit(&input, &model.ident, &types).unwrap_or_else(Error::into_compile_error);
    Ok(quote!(#items #grants #embed))
}

/// A model, as its derive reads it: what every generated item is written
/// from.
struct ModelDef {
    /// The struct's name.
    ident: Ident,
    /// The struct's visibility, given to the items made beside it (its
    /// path, its key alias, its column enum, its relations' statics).
    vis: Visibility,
    args: ModelArgs,
    table: LitStr,
    /// The primary key's column, `id` by default.
    pk: LitStr,
    columns: Vec<Column>,
    /// The relations of its keys, then those declared on the struct.
    relations: Vec<Relation>,
    /// What the model declares with the name of a table or of a column
    /// (`zeste::query::Declared`), for `zeste check`.
    declared: Vec<TokenStream>,
    /// The keys declared by their table.
    by_table: Vec<KeyByTable>,
    /// The indexes the fields declare on themselves, then the struct's.
    indexes: Vec<TokenStream>,
    uniques: Vec<TokenStream>,
    checks: Vec<TokenStream>,
    /// The geographic columns that get a GiST index by default
    /// (`spatial.rs`), unless the struct declares one.
    spatial: Vec<String>,
    /// The struct's `#[unique]`s, for the enum of the model's uniques.
    declared_uniques: Vec<constraints::DeclaredUnique>,
}

/// A key declared by its table (`#[fk(table = "…")]`): its column, the
/// table, the table's key, whether it is nullable.
struct KeyByTable {
    column: String,
    table: LitStr,
    key: String,
    nullable: bool,
}

impl ModelDef {
    /// The primary key's column (`check::all` makes sure there is one).
    fn key(&self) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == self.pk.value())
    }

    /// A column or a relation has this name: the path's method of that
    /// name (`count`, `rows`, `sum`…) is not written.
    fn taken(&self, name: &str) -> bool {
        self.columns.iter().any(|c| c.method == name)
            || self.relations.iter().any(|r| r.name == name)
    }
}

/// `#[model(...)]`.
#[derive(Default)]
struct ModelArgs {
    /// The table; required (taken out by `expand`).
    table: Option<LitStr>,
    /// The primary key's column, `id` by default.
    pk: Option<LitStr>,
    /// `tree = "parent"`: the column of a row's parent.
    tree: Option<LitStr>,
    /// The database the table is in, when not the default one.
    database: Option<LitStr>,
    /// Its queries go through a scope: no `Unscoped`.
    scoped: bool,
    /// The inserts give the key: no identity.
    manual_key: bool,
    /// The table is another crate's: not in `schema()`.
    elsewhere: bool,
    /// The name of the primary key's constraint.
    key_name: Option<LitStr>,
    /// `behaviours(Tracking, Content)`: what the model's writes run.
    behaviours: Vec<Type>,
    /// `hooks(MarkDistances)`: what the model's writes run after their
    /// statement, with the `Db` (zeste-db's `ModelHook`).
    hooks: Vec<Type>,
    /// `prefix = "stor"`: its keys are sent as `"stor_10"`.
    prefix: Option<LitStr>,
    /// `key = Uuid`: the raw type of a typed key (`id: NoteId`), an
    /// `i64` by default.
    key: Option<Type>,
    /// `grants(target = M, levels = L, ..)`: a table of grants.
    grants: Option<grants::GrantsArgs>,
}

/// A relation of the model: of a foreign key it holds (`#[fk(Target)]`), or
/// declared on the struct, `#[reverse(...)]` and `#[m2m(...)]`.
struct Relation {
    /// The method that crosses it: `station.region()`.
    name: Ident,
    /// The model at its other end.
    model: Path,
    kind: RelationKind,
    /// The relation in the other direction, given to the other model from
    /// here because its crate cannot name this one (`reverse = …` of a
    /// key, of a many-to-many).
    back: Option<Ident>,
}

/// Which table holds the key a relation follows.
enum RelationKind {
    /// Foreign key held by this model, in the column `column`.
    Fk { column: String, nullable: bool },
    /// Foreign key held by the target.
    Reverse { fk: LitStr },
    /// A link table, `through`, whose column `from` is this model's key
    /// and `to` the target's.
    M2m {
        through: LitStr,
        from: LitStr,
        to: LitStr,
    },
}

/// What the schema needs to know about a column.
struct ColumnSchema {
    /// Its SQL type, when the derive can tell it; `sql_expr` otherwise.
    sql_type: String,
    /// The SQL type as a constant expression: a typed key's, which is its
    /// model's key's (`<<Station as Keyed>::Raw as Key>::SQL_TYPE`).
    sql_expr: Option<TokenStream>,
    /// The field is an `Option`.
    nullable: bool,
    /// `#[column(unique)]`, with the constraint's name a database already
    /// has.
    unique: bool,
    unique_name: Option<LitStr>,
    /// The column's SQL default (`db_default`).
    default: Option<LitStr>,
    /// The SQL the column is read through, `{}` being the column.
    read: Option<LitStr>,
    /// The expression of a generated column.
    generated: Option<LitStr>,
    /// The foreign key target (its table and key), what deleting it
    /// does, and the names of the constraint and of its index.
    references: Option<References>,
}

/// A foreign key's target table and key, its `OnDelete` variant, and the
/// rest of its `Reference` (the constraint's and index's names, deferred,
/// unindexed, in code), as tokens.
type References = (TokenStream, TokenStream, TokenStream, TokenStream);

/// A field of the model, and its column.
struct Column {
    /// The struct field, raw prefix included.
    field: Ident,
    /// The column and JSON-independent name: the field without `r#`.
    name: String,
    /// The accessor: the name, with a trailing `_` when it is a keyword.
    method: Ident,
    /// `T` of the `Path<T>` this column gives.
    path_type: TokenStream,
    /// The field's type without its `Option`, as written: what a field
    /// generated from the model is typed by (`columns.rs`).
    value_type: Type,
    /// `#[column(max_length = N)]`.
    max_length: Option<syn::LitInt>,
    /// `#[column(format = "email")]`: given to the inputs and outputs.
    format: Option<crate::limits::Format>,
    /// For a key column: the prefix it is sent with, an `Option<&str>`.
    key_prefix: Option<TokenStream>,
    /// For the model's own key when it is typed (`id: StationId`): the raw
    /// type it holds.
    raw_key: Option<Type>,
    /// For a column of typed keys (`StationId`, `zeste::table_key!(…)`, in
    /// an `Option` or a `Vec`): the key type, whose table `zeste check`
    /// compares with the one the column points to.
    key_type: Option<Type>,
    schema: ColumnSchema,
    /// The field's doc comment.
    doc: Option<String>,
    /// `#[column(default = expr)]`: a Rust value, the model's
    /// `__zeste_default_<name>()`.
    rust_default: Option<syn::Expr>,
}

/// An attribute's key that must be there: "missing `…`", at the
/// attribute, otherwise.
fn required<T>(value: Option<T>, span: Span, what: &str) -> Result<T> {
    value.ok_or_else(|| Error::new(span, format!("missing `{what}`")))
}

/// `T` of an `Option<T>`.
fn option_inner(ty: &Type) -> Option<&Type> {
    crate::util::inner(ty, "Option")
}

/// `Some("…")` or `None`, as the tokens of an `Option<&'static str>`.
fn optional(value: Option<&LitStr>) -> TokenStream {
    match value {
        Some(value) => quote!(::core::option::Option::Some(#value)),
        None => quote!(::core::option::Option::None),
    }
}

/// A name in `snake_case`, in `CamelCase`: `station_id` is `StationId`.
fn camel(name: &str) -> String {
    name.split('_')
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |c| {
                c.to_uppercase().collect::<String>() + chars.as_str()
            })
        })
        .collect()
}
