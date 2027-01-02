//! `impl Schema`: what the model declares of its table, as constants that
//! `zeste check`, the migrations and the OpenAPI document read (the
//! columns' definitions, the link tables of its many-to-many relations,
//! the indexes, uniques, checks, relations, the columns' docs and the key
//! columns' prefixes). And `impl Unscoped`, unless `#[model(scoped)]`: a
//! scoped model's queries are written through its scope.

use proc_macro2::TokenStream;
use quote::quote;

use super::relations;
use crate::model::{Column, ModelDef, RelationKind, optional};

/// `impl Unscoped`, unless the model is scoped.
pub(super) fn unscoped(model: &ModelDef) -> TokenStream {
    let ident = &model.ident;
    let unscoped =
        (!model.args.scoped).then(|| quote!(impl ::zeste::query::Unscoped for #ident {}));
    quote!(#unscoped)
}

/// `impl Schema`.
pub(super) fn schema(model: &ModelDef) -> TokenStream {
    let q = quote!(::zeste::query);
    let ident = &model.ident;
    let column_defs = model.columns.iter().map(|c| column_def(model, c));
    let links = links(model);
    let (declared, indexes) = (&model.declared, &model.indexes);
    let (uniques, checks) = (&model.uniques, &model.checks);
    let relation_defs = relations::defs(model);
    let docs = model.columns.iter().filter_map(|c| {
        let (name, doc) = (&c.name, c.doc.as_ref()?);
        Some(quote!((#name, #doc)))
    });
    let key_prefixes = model.columns.iter().filter_map(|c| {
        let (name, prefix) = (&c.name, c.key_prefix.as_ref()?);
        Some(quote!((#name, #prefix)))
    });
    // Whose table it is: `schema()` lists its crate's own only.
    let whose = match model.args.elsewhere {
        true => quote!(ElsewhereTable),
        false => quote!(OwnTable),
    };
    quote! {
        impl #q::Schema for #ident {
            const COLUMN_DEFS: &'static [#q::ColumnDef] = &[#(#column_defs),*];
            const LINKS: &'static [#q::LinkTable] = &[#(#links),*];
            const DECLARED: &'static [#q::Declared] = &[#(#declared),*];
            const INDEXES: &'static [#q::IndexDef] = &[#(#indexes),*];
            const UNIQUES: &'static [#q::UniqueDef] = &[#(#uniques),*];
            const CHECKS: &'static [#q::CheckDef] = &[#(#checks),*];
            const RELATIONS: &'static [#q::RelationDef] = &[#(#relation_defs),*];
            const DOCS: &'static [(&'static str, &'static str)] = &[#(#docs),*];
            const KEY_PREFIXES: &'static [(&'static str, ::core::option::Option<&'static str>)] =
                &[#(#key_prefixes),*];
        }

        impl #q::#whose for #ident {}
    }
}

/// A column's `ColumnDef`: its SQL type, nullability, key, default,
/// reference, and the choices of its type (none but for an enum of
/// choices: `NotChoices` answers for the others).
fn column_def(model: &ModelDef, c: &Column) -> TokenStream {
    let q = quote!(::zeste::query);
    let (name, sql_type) = (&c.name, &c.schema.sql_type);
    let sql_type_tokens = match &c.schema.sql_expr {
        Some(expr) => expr.clone(),
        None => quote!(#sql_type),
    };
    let (nullable, unique) = (c.schema.nullable, c.schema.unique);
    let key_of = match &c.key_type {
        Some(key) => quote!(<#key as #q::Key>::TABLE),
        None => quote!(::core::option::Option::None),
    };
    let primary_key = *name == model.pk.value();
    // A uuid key is made by zeste or by the column's default, never by
    // an identity: for the schema, a key the insert may give.
    let uuid_key = primary_key && sql_type == "uuid";
    let manual_key = primary_key && (model.args.manual_key || uuid_key);
    let key_name = match primary_key {
        true => optional(model.args.key_name.as_ref()),
        false => quote!(::core::option::Option::None),
    };
    let generated = optional(c.schema.generated.as_ref());
    let choices_of = &c.path_type;
    let unique_name = optional(c.schema.unique_name.as_ref());
    let default = match &c.schema.default {
        Some(default) => quote!(::core::option::Option::Some(#default)),
        None if uuid_key && !model.args.manual_key => {
            quote!(::core::option::Option::Some("gen_random_uuid()"))
        }
        None => quote!(::core::option::Option::None),
    };
    let references = references(c);
    quote! {
        #q::ColumnDef {
            name: #name,
            sql_type: #sql_type_tokens,
            nullable: #nullable,
            primary_key: #primary_key,
            unique: #unique,
            unique_name: #unique_name,
            default: #default,
            references: #references,
            manual_key: #manual_key,
            key_name: #key_name,
            generated: #generated,
            key_of: #key_of,
            choices: {
                #[allow(unused_imports)]
                use #q::choices::NotChoices as _;
                #q::choices::ChoicesOf::<#choices_of>::CHOICES
            },
            enum_type: {
                #[allow(unused_imports)]
                use #q::choices::NotEnumType as _;
                #q::choices::EnumTypeOf::<#choices_of>::NAME
            },
            json: {
                #[allow(unused_imports)]
                use #q::json::check::NotJsonChecked as _;
                #[allow(unused_imports)]
                use ::zeste::api::openapi::limits::NotLimited as _;
                match #q::json::check::JsonCheckOf::<#choices_of>::CHECK {
                    ::core::option::Option::Some(check) => ::core::option::Option::Some(
                        check.with_limits(
                            ::zeste::api::openapi::limits::LimitsOf::<#choices_of>::CHECK,
                        ),
                    ),
                    none => none,
                }
            },
        }
    }
}

/// The `Reference` of a foreign key's column, `None` for another column.
fn references(c: &Column) -> TokenStream {
    match &c.schema.references {
        Some((table, key, on_delete, names)) => quote! {
            ::core::option::Option::Some(::zeste::query::Reference {
                table: #table,
                column: #key,
                on_delete: ::zeste::query::OnDelete::#on_delete,
                #names
            })
        },
        None => quote!(::core::option::Option::None),
    }
}

/// The link table of each many-to-many relation.
fn links(model: &ModelDef) -> Vec<TokenStream> {
    let (table, pk, ident) = (&model.table, &model.pk, &model.ident);
    let links = model.relations.iter().filter_map(|relation| {
        let RelationKind::M2m { through, from, to } = &relation.kind else {
            return None;
        };
        let target = &relation.model;
        Some(quote! {
            ::zeste::query::LinkTable {
                name: #through,
                from_column: #from,
                from_table: #table,
                from_key: #pk,
                to_column: #to,
                to_table: <#target as ::zeste::query::Model>::TABLE,
                to_key: <#target as ::zeste::query::Model>::PK,
                from_type: <::zeste::query::RawKeyOf<#ident> as ::zeste::query::Key>::SQL_TYPE,
                to_type: <::zeste::query::RawKeyOf<#target> as ::zeste::query::Key>::SQL_TYPE,
            }
        })
    });
    links.collect()
}
