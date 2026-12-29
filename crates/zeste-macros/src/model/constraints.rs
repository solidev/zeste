//! What a model declares on its struct besides `#[model(..)]`: its
//! indexes, the columns unique together, its checks (`#[index]`,
//! `#[unique]`, `#[check]`), and the relations held elsewhere
//! (`#[reverse]`, `#[m2m]`).

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Attribute, DeriveInput, Error, Ident, LitStr, Path, Result, Type};

use super::vector_index::VectorArgs;
use super::{Relation, RelationKind, optional, required};

/// What `parse_constraints` reads: the indexes, the sets of columns unique
/// together and the conditions a model declares on its struct:
///
/// - `#[index(on(a, b))]`, with `name = "…"` for the name a database
///   already has;
/// - `#[index(name = "…", sql = "…")]`, with `unique`: an index written by
///   hand, `sql` being what follows `ON <table>`;
/// - `#[unique(on(a, b))]`, with `name = "…"`, `nulls_not_distinct`,
///   `variant = …` (its variant of `<Model>Unique`), and `index` for a
///   unique index rather than a constraint, `where = "…"` for a partial
///   one;
/// - `#[index(gin(column))]`: a GIN index (a `tsvector`'s);
/// - `#[index(hnsw(column, distance), ..)]`, `#[index(ivfflat(..), ..)]`:
///   a pgvector index (`vector_index.rs`);
/// - `#[check(name = "…", sql = "…")]`.
#[derive(Default)]
pub(super) struct Constraints {
    pub(super) indexes: Vec<TokenStream>,
    pub(super) uniques: Vec<TokenStream>,
    pub(super) checks: Vec<TokenStream>,
    /// Each `#[unique]`, for the enum of the model's uniques.
    pub(super) declared: Vec<DeclaredUnique>,
    /// The columns a declared GiST index is on: no default one for them
    /// (`spatial.rs`).
    pub(super) gist: Vec<String>,
}

/// A `#[unique(..)]`, as the enum of the model's uniques reads it.
pub(super) struct DeclaredUnique {
    pub(super) columns: Vec<String>,
    pub(super) variant: Option<Ident>,
    pub(super) condition: Option<LitStr>,
    pub(super) nulls_not_distinct: bool,
}

/// The struct's `#[index]`, `#[unique]` and `#[check]`, in their order;
/// the columns they name are the model's (`columns`).
pub(super) fn parse_constraints(
    input: &DeriveInput,
    columns: &[String],
    types: &[(String, Type)],
) -> Result<Constraints> {
    let mut out = Constraints::default();
    for attr in &input.attrs {
        let kind = match attr.path().get_ident().map(Ident::to_string).as_deref() {
            Some(kind @ ("index" | "unique" | "check")) => kind.to_owned(),
            _ => continue,
        };
        let args = ConstraintArgs::parse(attr, &kind, columns)?;
        let span = attr.span();
        match kind.as_str() {
            "index" => {
                out.gist.extend(args.gist_column());
                out.indexes.push(args.index(span, types)?)
            }
            "unique" => args.unique(span, &mut out)?,
            _ => out.checks.push(args.check(span)?),
        }
    }
    Ok(out)
}

/// What an `#[index]`, `#[unique]` or `#[check]` says.
#[derive(Default)]
struct ConstraintArgs {
    /// `on(a, b)`: columns of the model.
    on: Option<Vec<String>>,
    name: Option<LitStr>,
    sql: Option<LitStr>,
    /// An index written by hand is unique.
    unique: bool,
    nulls_not_distinct: bool,
    /// A unique made as an index (`index`), partial (`where = "…"`).
    index: bool,
    condition: Option<LitStr>,
    /// A unique's variant of `<Model>Unique`.
    variant: Option<Ident>,
    /// A pgvector index's keys.
    vector: VectorArgs,
    /// `gin(column)`: a GIN index on a column (a `tsvector`, an array, a
    /// `jsonb`).
    gin: Option<Ident>,
    /// `gist(column)`: a GiST index on a column (a geographic one's).
    gist: Option<Ident>,
}

impl ConstraintArgs {
    /// The keys `kind` takes; the columns of `on(..)` are the model's.
    fn parse(attr: &Attribute, kind: &str, columns: &[String]) -> Result<Self> {
        let mut args = ConstraintArgs::default();
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("on") && kind != "check" {
                let mut listed = Vec::new();
                meta.parse_nested_meta(|column| {
                    let ident = column.path.require_ident()?;
                    let column_name = ident.unraw().to_string();
                    if !columns.contains(&column_name) {
                        return Err(
                            column.error(format!("the model has no column `{column_name}`"))
                        );
                    }
                    listed.push(column_name);
                    Ok(())
                })?;
                if listed.is_empty() {
                    return Err(meta.error("`on(..)` names at least one column"));
                }
                args.on = Some(listed);
            } else if meta.path.is_ident("name") {
                args.name = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("sql") && kind != "unique" {
                args.sql = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("unique") && kind == "index" {
                args.unique = true;
            } else if meta.path.is_ident("nulls_not_distinct") && kind == "unique" {
                args.nulls_not_distinct = true;
            } else if meta.path.is_ident("index") && kind == "unique" {
                args.index = true;
            } else if kind == "index" && meta.path.is_ident("gin") {
                let content;
                syn::parenthesized!(content in meta.input);
                let column: Ident = content.parse()?;
                if !columns.contains(&column.to_string()) {
                    return Err(Error::new(column.span(), format!("the model has no column `{column}`")));
                }
                args.gin = Some(column);
            } else if kind == "index" && meta.path.is_ident("gist") {
                let content;
                syn::parenthesized!(content in meta.input);
                let column: Ident = content.parse()?;
                if !columns.contains(&column.to_string()) {
                    return Err(Error::new(column.span(), format!("the model has no column `{column}`")));
                }
                args.gist = Some(column);
            } else if kind == "index" && args.vector.key(&meta)? {
            } else if meta.path.is_ident("where") && kind != "check" {
                args.condition = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("variant") && kind == "unique" {
                args.variant = Some(meta.value()?.parse()?);
            } else {
                return Err(meta.error(match kind {
                    "index" => {
                        "expected `on(columns)` or `sql = \"…\"`, `name = \"…\"`, `unique`, \
                         `where = \"…\"`, `gin(column)`, `gist(column)`; or a vector index: `hnsw(column, distance)` or \
                         `ivfflat(column, distance)`, `m`, `ef_construction`, `lists`, `dimensions`"
                    }
                    "unique" => {
                        "expected `on(columns)`, `name = \"…\"`, `nulls_not_distinct`, \
                         `variant = …`, `index` and `where = \"…\"`"
                    }
                    _ => "expected `name = \"…\"` and `sql = \"…\"`",
                }));
            }
            Ok(())
        })?;
        Ok(args)
    }

    /// The one column a GiST index is on: `gist(column)`, or an index
    /// written by hand `USING gist (column)`.
    fn gist_column(&self) -> Option<String> {
        if let Some(column) = &self.gist {
            return Some(column.to_string());
        }
        super::spatial::gist_column(&self.sql.as_ref()?.value())
    }

    /// A GIN or GiST index on one column (`gin(column)`, `gist(column)`),
    /// alone; `None` for another index.
    fn method_index(&self, span: Span) -> Result<Option<TokenStream>> {
        let condition = optional(self.condition.as_ref());
        let method = [("gin", &self.gin), ("gist", &self.gist)];
        if let Some((method, Some(column))) = method.into_iter().find(|(_, c)| c.is_some()) {
            let both = self.gin.is_some() && self.gist.is_some();
            let other = self.on.is_some() || self.sql.is_some() || self.vector.method.is_some();
            if both || other || self.unique {
                return Err(Error::new(
                    span,
                    format!(
                        "a {} index is `{method}(column)` alone: not with `on(..)`, `sql`, \
                         `unique`, another method or a vector index",
                        method.to_uppercase()
                    ),
                ));
            }
            let (name, column) = (optional(self.name.as_ref()), column.to_string());
            let sql = format!("USING {method} (\"{column}\")");
            return Ok(Some(quote! {
                ::zeste::query::IndexDef {
                    name: #name,
                    columns: &[#column],
                    unique: false,
                    sql: ::core::option::Option::Some(#sql),
                    condition: #condition,
                    vector: ::core::option::Option::None,
                }
            }));
        }
        Ok(None)
    }

    /// An index: on columns, written by hand (named, then), or a vector
    /// index.
    fn index(self, span: Span, types: &[(String, Type)]) -> Result<TokenStream> {
        let unique = self.unique;
        let condition = optional(self.condition.as_ref());
        if let Some(index) = self.method_index(span)? {
            return Ok(index);
        }
        if self.vector.method.is_some() {
            if self.on.is_some() || self.sql.is_some() || unique {
                return Err(Error::new(
                    span,
                    "a vector index is `hnsw(..)` or `ivfflat(..)` alone: not with `on(..)`, \
                     `sql` or `unique`",
                ));
            }
            let name = optional(self.name.as_ref());
            return self.vector.emit(span, types, name, condition);
        }
        match (&self.on, &self.sql, &self.name) {
            (Some(_), Some(_), _) => {
                return Err(Error::new(
                    span,
                    "an index is either on columns, `on(..)`, or written by hand, \
                     `sql = \"…\"`: not both",
                ));
            }
            (None, None, _) => {
                return Err(Error::new(
                    span,
                    "an index says what it is on: `on(columns)`, or `sql = \"…\"` for \
                     what follows `ON <table>`",
                ));
            }
            (None, Some(_), None) => {
                return Err(Error::new(
                    span,
                    "an index written by hand needs its name: `name = \"…\"`",
                ));
            }
            (Some(_), None, _) if unique => {
                return Err(Error::new(
                    span,
                    "columns unique together are #[unique(on(..))] (with `index` for a \
                     unique index); `unique` is for an index written by hand",
                ));
            }
            _ => {}
        }
        let on = self.on.unwrap_or_default();
        let (name, sql) = (optional(self.name.as_ref()), optional(self.sql.as_ref()));
        Ok(quote! {
            ::zeste::query::IndexDef {
                name: #name,
                columns: &[#(#on),*],
                unique: #unique,
                sql: #sql,
                condition: #condition,
                vector: ::core::option::Option::None,
            }
        })
    }

    /// Columns unique together: a constraint, or a unique index (partial
    /// with a condition, which a constraint cannot have).
    fn unique(self, span: Span, out: &mut Constraints) -> Result<()> {
        let on = required(self.on, span, "on(columns)")?;
        if self.condition.is_some() && !self.index {
            return Err(Error::new(
                span,
                "a unique with a condition is a partial unique index, which a constraint \
                 cannot be: add `index`, #[unique(on(..), where = \"…\", index)]",
            ));
        }
        let (name, nulls_not_distinct) = (optional(self.name.as_ref()), self.nulls_not_distinct);
        let condition = optional(self.condition.as_ref());
        match self.index {
            true => out.indexes.push(quote! {
                ::zeste::query::IndexDef {
                    name: #name,
                    columns: &[#(#on),*],
                    unique: true,
                    sql: ::core::option::Option::None,
                    condition: #condition,
                    vector: ::core::option::Option::None,
                }
            }),
            false => out.uniques.push(quote! {
                ::zeste::query::UniqueDef {
                    name: #name,
                    columns: &[#(#on),*],
                    nulls_not_distinct: #nulls_not_distinct,
                }
            }),
        }
        out.declared.push(DeclaredUnique {
            columns: on,
            variant: self.variant,
            condition: self.condition,
            nulls_not_distinct,
        });
        Ok(())
    }

    /// A condition every row meets.
    fn check(self, span: Span) -> Result<TokenStream> {
        let name = required(self.name, span, "name = \"…\"")?;
        let sql = required(self.sql, span, "sql = \"…\"")?;
        Ok(quote! {
            ::zeste::query::CheckDef { name: #name, sql: #sql }
        })
    }
}

/// The relations declared on the struct, held by another table:
/// `#[reverse(name = …, model = …, fk = "…")]`, and
/// `#[m2m(name = …, model = …, through = "…", from = "…", to = "…")]`,
/// with `reverse = …` for the relation the target gets back.
pub(super) fn parse_struct_relations(input: &DeriveInput) -> Result<Vec<Relation>> {
    let mut relations = Vec::new();
    for attr in &input.attrs {
        let reverse = attr.path().is_ident("reverse");
        if !reverse && !attr.path().is_ident("m2m") {
            continue;
        }
        let (mut name, mut model, mut forward) = (None, None, None);
        let (mut fk, mut through, mut from, mut to) = (None, None, None, None);
        attr.parse_nested_meta(|meta| {
            let key = |k: &str| meta.path.is_ident(k);
            if key("name") {
                name = Some(meta.value()?.parse::<Ident>()?);
            } else if key("model") {
                model = Some(meta.value()?.parse::<Path>()?);
            } else if reverse && key("fk") {
                fk = Some(meta.value()?.parse::<LitStr>()?);
            } else if reverse && key("forward") {
                return Err(meta.error(
                    "a key declared by its table is followed by a relation declared where both \
                     models are seen: zeste::relations! { <Model>.<key> -> <Target> as <name>, \
                     back <name>; }, listed in `app()`",
                ));
            } else if !reverse && key("reverse") {
                // The relation walked from the target, through the same
                // link table: `Group::users()` from `User::groups`.
                forward = Some(meta.value()?.parse::<Ident>()?);
            } else if !reverse && key("through") {
                through = Some(meta.value()?.parse::<LitStr>()?);
            } else if !reverse && key("from") {
                from = Some(meta.value()?.parse::<LitStr>()?);
            } else if !reverse && key("to") {
                to = Some(meta.value()?.parse::<LitStr>()?);
            } else if reverse {
                return Err(meta.error("unknown key: expected `name`, `model` or `fk`"));
            } else {
                return Err(meta.error(
                    "unknown key: expected `name`, `model`, `through`, `from`, `to` or `reverse`",
                ));
            }
            Ok(())
        })?;
        let span = attr.span();
        let kind = if reverse {
            RelationKind::Reverse {
                fk: required(fk, span, "fk")?,
            }
        } else {
            RelationKind::M2m {
                through: required(through, span, "through")?,
                from: required(from, span, "from")?,
                to: required(to, span, "to")?,
            }
        };
        relations.push(Relation {
            name: required(name, span, "name")?,
            model: required(model, span, "model")?,
            kind,
            back: forward,
        });
    }
    Ok(relations)
}
