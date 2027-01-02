//! One field into a [`Column`]: its `#[column(..)]`, its
//! SQL type (`types.rs`), its foreign keys (`#[fk(..)]`), each of which
//! also gives the model a relation, or a key declared by its table.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Error, Ident, LitInt, LitStr, Result, Token, Type};

use super::args::FkArgs;
use super::types::{column_sql_type, path_type};
use super::{
    Column, ColumnSchema, KeyByTable, ModelDef, References, Relation, RelationKind, option_inner,
    optional,
};

/// What `#[column(..)]` says of a field.
#[derive(Default)]
pub(super) struct ColumnAttrs {
    pub(super) max_length: Option<LitInt>,
    /// `format = "email"`, for the inputs and the outputs.
    format: Option<crate::limits::Format>,
    pub(super) sql: Option<LitStr>,
    /// `db_default = "…"`: SQL, the database's default (Django's
    /// `db_default`).
    db_default: Option<LitStr>,
    /// `default = expr`: a Rust value, what a generated input writes on a
    /// creation (Django's `default`).
    default: Option<syn::Expr>,
    /// `unique`, or `unique = "the constraint's name"`.
    unique: bool,
    unique_name: Option<LitStr>,
    read: Option<LitStr>,
    generated: Option<LitStr>,
    /// `spatial_index = false`: no GiST index by default on a geographic
    /// column (`spatial.rs`).
    spatial_index: Option<syn::LitBool>,
}

impl ModelDef {
    /// Adds the field's column, and what its keys give the model.
    pub(super) fn add_field(&mut self, field: &syn::Field) -> Result<()> {
        let ident = field.ident.clone().expect("named field");
        let name = ident.unraw().to_string();
        let method = if ident.to_string().starts_with("r#") {
            format_ident!("{name}_")
        } else {
            ident.clone()
        };
        let attrs = self.column_attrs(field, &name)?;
        // A typed key: the key field, `id: StationId`, the alias the derive
        // makes, whose raw type the model says (`key = Uuid`, an `i64` by
        // default).
        let own_alias = format!("{}Id", self.ident);
        let names_own_alias =
            matches!(&field.ty, Type::Path(p) if p.path.is_ident(own_alias.as_str()));
        let own_key = name == self.pk.value() && names_own_alias;
        let raw_key: Type = self
            .args
            .key
            .clone()
            .unwrap_or_else(|| syn::parse_quote!(i64));
        let (sql_type, sql_expr) = column_sql_type(field, &attrs, own_key.then_some(&raw_key))?;
        self.spatial_default(&name, &sql_type, attrs.spatial_index.as_ref())?;
        let mut references = None;
        // The prefix a key column is sent with: the model's own for its
        // key, the target's for a foreign key.
        let mut key_prefix = (name == self.pk.value()).then(|| {
            let model = &self.ident;
            quote!(<#model as ::zeste::query::Model>::PREFIX)
        });
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("fk")) {
            let (target, prefix) =
                self.foreign_key(attr.parse_args()?, field, &ident, &name, attrs.unique)?;
            (references, key_prefix) = (Some(target), Some(prefix));
        }
        self.columns.push(Column {
            doc: crate::util::doc(&field.attrs),
            rust_default: attrs.default,
            field: ident,
            name,
            method,
            path_type: path_type(&field.ty),
            value_type: option_inner(&field.ty).unwrap_or(&field.ty).clone(),
            max_length: attrs.max_length.clone(),
            format: attrs.format,
            key_prefix,
            raw_key: own_key.then(|| raw_key.clone()),
            key_type: {
                let inner = option_inner(&field.ty).unwrap_or(&field.ty);
                let key = crate::util::inner(inner, "Vec").unwrap_or(inner);
                crate::util::names_a_key(key).then(|| key.clone())
            },
            schema: ColumnSchema {
                sql_type,
                sql_expr,
                nullable: option_inner(&field.ty).is_some(),
                unique: attrs.unique,
                unique_name: attrs.unique_name,
                default: attrs.db_default,
                read: attrs.read,
                references,
                generated: attrs.generated,
            },
        });
        Ok(())
    }

    /// The field's `#[column(..)]`; an `index` there is added to the
    /// model's indexes at once.
    fn column_attrs(&mut self, field: &syn::Field, name: &str) -> Result<ColumnAttrs> {
        // `#[zeste::i18n]` above the derives takes every `#[i18n]` away.
        if let Some(i18n) = field.attrs.iter().find(|a| a.path().is_ident("i18n")) {
            return Err(syn::Error::new_spanned(
                i18n,
                format!(
                    "`#[i18n]` on `{name}` needs `#[zeste::i18n]` on the model's struct, above its \
                     derives: it writes a column per language"
                ),
            ));
        }
        let mut attrs = ColumnAttrs::default();
        for attr in field.attrs.iter().filter(|a| a.path().is_ident("column")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("max_length") {
                    attrs.max_length = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("format") {
                    attrs.format = Some(crate::limits::Format::parse(&meta)?);
                } else if meta.path.is_ident("sql") {
                    attrs.sql = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("db_default") {
                    attrs.db_default = Some(meta.value()?.parse::<LitStr>()?);
                } else if meta.path.is_ident("default") {
                    attrs.default = Some(rust_default(meta.value()?.parse()?)?);
                } else if meta.path.is_ident("unique") {
                    attrs.unique = true;
                    if meta.input.peek(Token![=]) {
                        attrs.unique_name = Some(meta.value()?.parse()?);
                    }
                } else if meta.path.is_ident("index") {
                    // `index`, or `index = "the index's name"`.
                    let named: Option<LitStr> = match meta.input.peek(Token![=]) {
                        true => Some(meta.value()?.parse()?),
                        false => None,
                    };
                    let named = optional(named.as_ref());
                    self.indexes.push(quote! {
                        ::zeste::query::IndexDef {
                            name: #named,
                            columns: &[#name],
                            unique: false,
                            sql: ::core::option::Option::None,
                            condition: ::core::option::Option::None,
                            vector: ::core::option::Option::None,
                        }
                    });
                } else if meta.path.is_ident("read") {
                    attrs.read = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("generated") {
                    attrs.generated = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("spatial_index") {
                    attrs.spatial_index = Some(meta.value()?.parse()?);
                } else if meta.path.is_ident("primary_key") || meta.path.is_ident("pk") {
                    return Err(meta.error(format!(
                        "the primary key is said on the model, not on its column: \
                         `#[model(pk = \"{name}\")]`, and `manual_key` when the application gives \
                         its values"
                    )));
                } else {
                    return Err(meta.error(
                        "unknown key: expected `max_length`, `format`, `sql`, `default`, `db_default`, `unique`, \
                         `index`, `read`, `generated` or `spatial_index`",
                    ));
                }
                Ok(())
            })?;
        }
        Ok(attrs)
    }

    /// A geographic column gets a GiST index by default, unless
    /// `spatial_index = false`; another column cannot say it.
    fn spatial_default(
        &mut self,
        name: &str,
        sql_type: &str,
        said: Option<&syn::LitBool>,
    ) -> Result<()> {
        match (super::spatial::is_spatial(sql_type), said) {
            (true, Some(no)) if !no.value => Ok(()),
            (true, _) => {
                self.spatial.push(name.to_owned());
                Ok(())
            }
            (false, Some(said)) => Err(Error::new(
                said.span(),
                format!(
                    "`spatial_index` is for a geographic column (`sql = \"geography(…)\"` or \
                     `geometry(…)`): `{name}` is `{sql_type}`"
                ),
            )),
            (false, None) => Ok(()),
        }
    }

    /// A `#[fk(..)]` of the field `name`: what its column references, and
    /// the prefix its keys are sent with. A key to a model gives this one a
    /// relation; a key declared by its table is declared for `zeste check`
    /// and for a relation declared apart (`zeste::relations!`).
    fn foreign_key(
        &mut self,
        fk: FkArgs,
        field: &syn::Field,
        ident: &Ident,
        name: &str,
        unique: bool,
    ) -> Result<(References, TokenStream)> {
        let on_delete = on_delete(&fk, field)?;
        let (constraint, index) = (
            optional(fk.constraint.as_ref()),
            optional(fk.index.as_ref()),
        );
        // A unique key (or the primary key) has the index of its
        // constraint: none more, as Django does for a one-to-one, unless
        // the key names one (a database that has both).
        let already = (unique || name == self.pk.value()) && fk.index.is_none();
        let (deferred, unindexed, in_code) = (fk.deferred, fk.unindexed || already, fk.in_code);
        let names = quote!(
            name: #constraint, index: #index, deferred: #deferred, unindexed: #unindexed,
            in_code: #in_code
        );
        // A target of a crate above: a column and a constraint here,
        // the relation where the target is.
        let Some(target) = fk.model.clone() else {
            return Ok(self.key_by_table(fk, field, name, on_delete, names));
        };
        let key_prefix = quote!(<#target as ::zeste::query::Model>::PREFIX);
        let references = (
            quote!(<#target as ::zeste::query::Model>::TABLE),
            quote!(<#target as ::zeste::query::Model>::PK),
            on_delete,
            names,
        );
        let relation = match fk.name {
            Some(relation) => relation,
            None => match name.strip_suffix("_id") {
                Some(stem) if !stem.is_empty() => Ident::new(stem, ident.span()),
                _ => {
                    return Err(Error::new(
                        ident.span(),
                        "a foreign key field is named `<relation>_id`, or the relation \
                         is given: #[fk(Target, name = relation)]",
                    ));
                }
            },
        };
        self.relations.push(Relation {
            name: relation,
            model: target,
            kind: RelationKind::Fk {
                column: name.to_owned(),
                nullable: option_inner(&field.ty).is_some(),
            },
            back: fk.reverse,
        });
        Ok((references, key_prefix))
    }

    /// A key to a table (`#[fk(table = "…")]`): declared, and kept for the
    /// `KeyByTable` impls.
    fn key_by_table(
        &mut self,
        fk: FkArgs,
        field: &syn::Field,
        name: &str,
        on_delete: TokenStream,
        names: TokenStream,
    ) -> (References, TokenStream) {
        let table = fk.table.expect("checked when parsed");
        let (external, unfollowed) = (fk.external, fk.unfollowed);
        let target_key = fk
            .key
            .as_ref()
            .map_or_else(|| "id".to_owned(), LitStr::value);
        self.by_table.push(KeyByTable {
            column: name.to_owned(),
            table: table.clone(),
            key: target_key,
            nullable: option_inner(&field.ty).is_some(),
        });
        self.declared.push(quote! {
            ::zeste::query::Declared::KeyByTable {
                column: #name,
                table: #table,
                external: #external,
                unfollowed: #unfollowed,
            }
        });
        let key = fk.key.map_or_else(|| quote!("id"), |key| quote!(#key));
        let key_prefix = match &fk.prefix {
            Some(prefix) => quote!(::core::option::Option::Some(#prefix)),
            None => quote!(::core::option::Option::None),
        };
        ((quote!(#table), key, on_delete, names), key_prefix)
    }
}

/// `default = expr`: a Rust value; a string literal is the SQL of a
/// `db_default`, which `default` was.
fn rust_default(expr: syn::Expr) -> Result<syn::Expr> {
    match &expr {
        syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(sql),
            ..
        }) => Err(Error::new(
            sql.span(),
            format!(
                "`default` is a Rust value; `{:?}` is SQL: write `db_default = {:?}`",
                sql.value(),
                sql.value()
            ),
        )),
        _ => Ok(expr),
    }
}

/// `on_delete = …` as the variant of `zeste::query::OnDelete`; `set_null`
/// needs a nullable key.
fn on_delete(fk: &FkArgs, field: &syn::Field) -> Result<TokenStream> {
    let on_delete = match fk.on_delete.as_ref().map(|a| a.to_string()).as_deref() {
        None => quote!(NoAction),
        Some("cascade") => quote!(Cascade),
        Some("set_null") => quote!(SetNull),
        Some("restrict") => quote!(Restrict),
        Some("no_action") => quote!(NoAction),
        Some(other) => {
            return Err(Error::new(
                fk.on_delete.span(),
                format!(
                    "unknown action `{other}`: expected cascade, set_null, restrict or no_action"
                ),
            ));
        }
    };
    if fk.on_delete.as_ref().is_some_and(|a| a == "set_null") && option_inner(&field.ty).is_none() {
        return Err(Error::new(
            fk.on_delete.span(),
            "`on_delete = set_null` needs a nullable key: make the field an `Option`",
        ));
    }
    Ok(on_delete)
}
