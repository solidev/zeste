//! The writes of an object, for a model with a key: its column enum
//! (`StationColumn`, what `update` takes, and `impl PartialModel`), and
//! one `impl` of the model with `insert`, `save`, `update`, their raw
//! variants, `refresh`, `delete` and `delete_cascade`, and what they
//! share (`__insert`, `__update`, `__key`, `__run`, `__old`, `__write`).
//! Each runs the model's behaviours and hooks in one transaction
//! (`zeste::db::hooks::atomic`), but the raw variants.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::Ident;

use super::writes::raw_type;
use crate::model::{Column, ModelDef, camel};

/// What the writes of an object read: its model, its key, and the
/// columns they write.
pub(super) struct Object<'a> {
    model: &'a ModelDef,
    key: &'a Column,
    /// `StationColumn`.
    enum_name: Ident,
    /// What an object's writes give: not the key (but a manual one, on an
    /// insert), not a generated column, not one read through SQL.
    writable: Vec<&'a Column>,
    /// Each writable column's variant of the enum.
    variants: Vec<Ident>,
}

impl<'a> Object<'a> {
    /// The model's object writes, `key` its key column.
    pub(super) fn new(model: &'a ModelDef, key: &'a Column) -> Self {
        // Captured, not given as an argument: `format_ident!` gives the
        // span of an argument (the struct's name, here) to the new name,
        // and a name written by the macro is the macro's (clippy's lints
        // on it are not the user's to answer).
        let ident = &model.ident;
        let pk = model.pk.value();
        let writable: Vec<&Column> = model
            .columns
            .iter()
            .filter(|c| c.name != pk && c.schema.generated.is_none() && c.schema.read.is_none())
            .collect();
        let variants = writable
            .iter()
            .map(|c| format_ident!("{}", camel(&c.name)))
            .collect();
        Object {
            model,
            key,
            enum_name: format_ident!("{ident}Column"),
            writable,
            variants,
        }
    }

    /// The column enum, its name, and `impl PartialModel`.
    pub(super) fn column_enum(&self) -> TokenStream {
        let (model, vis) = (&self.model.ident, &self.model.vis);
        let (enum_name, variants) = (&self.enum_name, &self.variants);
        let names: Vec<&String> = self.writable.iter().map(|c| &c.name).collect();
        let docs = names.iter().map(|name| format!("The column `{name}`."));
        let enum_doc =
            format!("A column of `{model}` an update writes: `{model}::update(&db, &[…])`.");
        quote! {
            #[doc = #enum_doc]
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
            #vis enum #enum_name {
                #(#[doc = #docs] #variants),*
            }

            impl ::zeste::db::PartialModel for #model {
                type Column = #enum_name;

                fn column_name(column: #enum_name) -> &'static str {
                    column.name()
                }

                async fn update_columns(&mut self, db: &::zeste::db::Db, columns: &[#enum_name]) -> ::core::result::Result<(), ::zeste::db::Error> {
                    self.update(db, columns).await
                }

                async fn read_again(&mut self, db: &::zeste::db::Db) -> ::core::result::Result<(), ::zeste::db::Error> {
                    self.refresh(db).await
                }
            }

            impl #enum_name {
                /// The column's name.
                pub fn name(self) -> &'static str {
                    match self {
                        #(#enum_name::#variants => #names),*
                    }
                }
            }
        }
    }

    /// The object's writes: one `impl` of the model.
    pub(super) fn methods(&self) -> TokenStream {
        let model = &self.model.ident;
        let (internals, operations, cascade) =
            (self.internals(), self.operations(), self.cascade());
        quote! {
            impl #model {
                #internals
                #operations
                #cascade
            }
        }
    }

    /// What the operations share: the insert and the update of the
    /// object's columns, its key's condition, an update run, the row as it
    /// was.
    fn internals(&self) -> TokenStream {
        let (q, h) = (quote!(::zeste::query), quote!(::zeste::db::hooks));
        let enum_name = &self.enum_name;
        let (key_method, key_field) = (&self.key.method, &self.key.field);
        let key_value = match self.model.args.manual_key {
            true => {
                quote!(let insert = insert.value(Self::#key_method(), ::core::clone::Clone::clone(&self.#key_field));)
            }
            false => quote!(),
        };
        let values = self.writable.iter().map(|c| {
            let (method, field) = (&c.method, &c.field);
            quote!(let insert = insert.value(Self::#method(), ::core::clone::Clone::clone(&self.#field));)
        });
        let sets = self.writable.iter().zip(&self.variants).map(|(c, v)| {
            let (method, field) = (&c.method, &c.field);
            quote!(#enum_name::#v => update.set(Self::#method(), ::core::clone::Clone::clone(&self.#field)))
        });
        let what = format!("{} {{}}", self.model.ident);
        quote! {
            #[doc(hidden)]
            pub fn __insert(&self) -> #q::Insert<Self> {
                let insert = #q::Insert::<Self>::new();
                #key_value
                #(#values)*
                insert
            }

            #[doc(hidden)]
            pub fn __update(&self, columns: &[#enum_name]) -> #q::Update<Self> {
                let mut update = #q::Update::<Self>::new();
                #[allow(unreachable_code, clippy::never_loop)]
                for column in columns {
                    update = match *column {
                        #(#sets),*
                    };
                }
                update
            }

            fn __key(&self) -> #q::Cond {
                Self::#key_method().eq(::core::clone::Clone::clone(&self.#key_field))
            }

            async fn __run(&self, db: &::zeste::db::Db, update: #q::Update<Self>) -> ::core::result::Result<(), ::zeste::db::Error> {
                if update.is_empty() {
                    return ::core::result::Result::Ok(());
                }
                match db.execute(&update.filter(self.__key())).await? {
                    0 => ::core::result::Result::Err(::zeste::db::Error::NotFound(::std::format!(#what, ::core::clone::Clone::clone(&self.#key_field)))),
                    _ => ::core::result::Result::Ok(()),
                }
            }

            /// The row as it is before an update, read (`FOR UPDATE`) only
            /// when one of the model's hooks asks for it.
            async fn __old(&self, db: &::zeste::db::Db) -> ::core::result::Result<::core::option::Option<Self>, ::zeste::db::Error> {
                if !<Self as #h::ModelHooks>::OLD {
                    return ::core::result::Result::Ok(::core::option::Option::None);
                }
                db.first(&#q::Query::<Self>::all().filter(self.__key()).for_update()).await
            }
        }
    }

    /// `insert`, `save`, `update`, their raw variants, `refresh`,
    /// `delete`. One `quote!` (C4's allow-list: the methods of one
    /// `impl`, each with its doc).
    fn operations(&self) -> TokenStream {
        let (q, h) = (quote!(::zeste::query), quote!(::zeste::db::hooks));
        let enum_name = &self.enum_name;
        let key_field = &self.key.field;
        let every = self.variants.iter().map(|v| quote!(#enum_name::#v));
        let every: Vec<TokenStream> = every.collect();
        let what = format!("{} {{}}", self.model.ident);
        quote! {
            /// Inserts this object, its model's behaviours run (`Tracking`
            /// sets `created`); answers the row as the database has it, its
            /// key included. The key, generated columns and columns read
            /// through SQL are not written. Its hooks run after the insert,
            /// in the same transaction.
            pub async fn insert(&self, db: &::zeste::db::Db) -> ::core::result::Result<Self, ::zeste::db::Error> {
                #h::atomic(db, <Self as #h::ModelHooks>::ANY, async |db: &::zeste::db::Db| {
                    let row: Self = db.insert(&<Self as #q::ModelWrites>::inserting(self.__insert())).await?;
                    <Self as #h::ModelHooks>::inserted(db, &row).await?;
                    ::core::result::Result::Ok(row)
                })
                .await
            }

            /// [`Self::insert`] without the model's behaviours and hooks.
            pub async fn insert_raw(&self, db: &::zeste::db::Db) -> ::core::result::Result<Self, ::zeste::db::Error> {
                db.insert(&self.__insert()).await
            }

            /// Writes every column of this object, its model's behaviours
            /// run, then reads it again: what they set is in it. A row
            /// that is not there is `Error::NotFound`. For a whole row: a
            /// model read partially has defaults in what it did not read.
            /// Its hooks run after the update, in the same transaction.
            pub async fn save(&mut self, db: &::zeste::db::Db) -> ::core::result::Result<(), ::zeste::db::Error> {
                let update = <Self as #q::ModelWrites>::updating(self.__update(&[#(#every),*]));
                self.__write(db, update).await
            }

            /// An update of this object, then its hooks: what `save` and
            /// `update` share.
            async fn __write(&mut self, db: &::zeste::db::Db, update: #q::Update<Self>) -> ::core::result::Result<(), ::zeste::db::Error> {
                #h::atomic(db, <Self as #h::ModelHooks>::ANY, async |db: &::zeste::db::Db| {
                    let old = self.__old(db).await?;
                    self.__run(db, update).await?;
                    self.refresh(db).await?;
                    <Self as #h::ModelHooks>::updated(db, old.as_ref(), self).await
                })
                .await
            }

            /// [`Self::save`] without the model's behaviours and hooks, and
            /// without reading the row again.
            pub async fn save_raw(&mut self, db: &::zeste::db::Db) -> ::core::result::Result<(), ::zeste::db::Error> {
                self.__run(db, self.__update(&[#(#every),*])).await
            }

            /// Writes these columns of this object (and what the model's
            /// behaviours add: `updated`), then reads it again. Its hooks
            /// run after the update, in the same transaction.
            pub async fn update(&mut self, db: &::zeste::db::Db, columns: &[#enum_name]) -> ::core::result::Result<(), ::zeste::db::Error> {
                let update = <Self as #q::ModelWrites>::updating(self.__update(columns));
                self.__write(db, update).await
            }

            /// [`Self::update`] without the model's behaviours and hooks,
            /// and without reading the row again.
            pub async fn update_raw(&mut self, db: &::zeste::db::Db, columns: &[#enum_name]) -> ::core::result::Result<(), ::zeste::db::Error> {
                self.__run(db, self.__update(columns)).await
            }

            /// Reads this object again from the database.
            pub async fn refresh(&mut self, db: &::zeste::db::Db) -> ::core::result::Result<(), ::zeste::db::Error> {
                match db.first(&#q::Query::<Self>::all().filter(self.__key())).await? {
                    ::core::option::Option::Some(row) => {
                        *self = row;
                        ::core::result::Result::Ok(())
                    }
                    ::core::option::Option::None => ::core::result::Result::Err(::zeste::db::Error::NotFound(::std::format!(#what, ::core::clone::Clone::clone(&self.#key_field)))),
                }
            }

            /// Deletes this object: one `DELETE`, the database's keys
            /// deciding what goes with it. Answers how many rows went (0 or 1).
            /// Its hooks run before the deletion, in the same transaction.
            pub async fn delete(&self, db: &::zeste::db::Db) -> ::core::result::Result<u64, ::zeste::db::Error> {
                #h::atomic(db, <Self as #h::ModelHooks>::ANY, async |db: &::zeste::db::Db| {
                    <Self as #h::ModelHooks>::deleting(db, self).await?;
                    db.delete(&#q::Delete::<Self>::new().filter(self.__key())).await
                })
                .await
            }
        }
    }

    /// `delete_cascade`, for a model whose key is an integer: zeste's
    /// walk of the relations takes keys that are integers.
    fn cascade(&self) -> Option<TokenStream> {
        let q = quote!(::zeste::query);
        let key_field = &self.key.field;
        let integer_key = matches!(
            raw_type(self.key).to_string().as_str(),
            "i16" | "i32" | "i64"
        );
        let key_as_i64 = match &self.key.raw_key {
            Some(_) => quote!(*self.#key_field.raw() as i64),
            None => quote!(self.#key_field as i64),
        };
        integer_key.then(|| quote! {
            /// Deletes this object and what the models say depends on it, in
            /// every table of `tables` (the application's: `app.schema()`,
            /// `ctx.tables()`), as a resource's deletion does: what a
            /// database whose keys do nothing (Django's) needs. A relation
            /// `on_delete = restrict` refuses it. Answers what went, table by
            /// table. This object's hooks run before (`deleting`); those of
            /// the rows that go with it do not: they go as rows, not objects.
            pub async fn delete_cascade(
                &self,
                db: &::zeste::db::Db,
                tables: &[::zeste::schema::Table],
            ) -> ::core::result::Result<::zeste::api::delete::Consequences, ::zeste::db::Error> {
                ::zeste::db::hooks::atomic(db, <Self as ::zeste::db::hooks::ModelHooks>::ANY, async |db: &::zeste::db::Db| {
                    <Self as ::zeste::db::hooks::ModelHooks>::deleting(db, self).await?;
                    ::zeste::api::delete::cascade(db, tables, <Self as #q::Model>::TABLE, ::std::vec![#key_as_i64]).await
                })
                .await
            }
        })
    }
}
