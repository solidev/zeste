//! The items of an enum of choices, in this order: the check that no two
//! choices share a value; `impl TextChoices` (the choices, a value's
//! variant and back); `Display` and `FromStr` (a filter's, a parameter's
//! text); `ToValue`, `SqlType`, `JsonPaths` and postgres' `FromSql` (a column's value); serde's
//! `Serialize` and `Deserialize` (refusing a value that is no choice);
//! and the API's `JsonSchema`, `CursorValue` and `ParamType`.

use proc_macro2::TokenStream;
use quote::quote;

use super::ChoicesDef;

impl ChoicesDef {
    /// Every item, in order.
    pub(crate) fn emit(&self) -> TokenStream {
        let pieces = [
            self.distinct(),
            self.text_choices(),
            self.text(),
            self.to_value(),
            self.postgres(),
            self.serde(),
            self.api(),
        ];
        quote!(#(#pieces)*)
    }

    /// `label_in(lang)`: the labels translated, with zeste's feature
    /// `translate` (nothing without it: the trait's default, `label()`).
    fn label_in(&self) -> TokenStream {
        #[cfg(feature = "translate")]
        {
            let other = self.others().next();
            crate::translate::label_in(&self.name, &self.labels(), other)
                .unwrap_or_else(syn::Error::into_compile_error)
        }
        #[cfg(not(feature = "translate"))]
        TokenStream::new()
    }

    /// No two choices have the same value: a compile error otherwise.
    fn distinct(&self) -> TokenStream {
        let (q, name) = (quote!(::zeste::query), &self.name);
        let values = self.choices().into_iter().map(|c| c.1);
        let distinct = format!("two choices of `{name}` have the same value");
        quote! {
            const _: () = ::core::assert!(#q::choices::distinct(&[#(#values),*]), #distinct);
        }
    }

    /// `impl TextChoices`: the choices and their labels, whether other
    /// values are kept, a variant's value and a value's variant.
    fn text_choices(&self) -> TokenStream {
        let (q, name) = (quote!(::zeste::query), &self.name);
        let choices = self.choices();
        let idents: Vec<_> = choices.iter().map(|c| c.0).collect();
        let values: Vec<_> = choices.iter().map(|c| c.1).collect();
        let labels: Vec<_> = choices.iter().map(|c| c.2).collect();
        let other = self.others().next();
        let open = other.is_some();
        let other_value = other.map(|other| quote!(#name::#other(value) => value,));
        let from_other = match other {
            Some(other) => quote!(::core::option::Option::Some(#name::#other(value.to_owned()))),
            None => quote!(::core::option::Option::None),
        };
        let label_in = self.label_in();
        quote! {
        impl #q::TextChoices for #name {
            #label_in

            const CHOICES: &'static [(&'static str, &'static str)] = &[#((#values, #labels)),*];
            const OPEN: bool = #open;

            fn value(&self) -> &str {
                match self {
                    #(#name::#idents => #values,)*
                    #other_value
                }
            }

            fn choice(value: &str) -> ::core::option::Option<Self> {
                match value {
                    #(#values => ::core::option::Option::Some(#name::#idents),)*
                    _ => ::core::option::Option::None,
                }
            }

            fn from_value(value: &str) -> ::core::option::Option<Self> {
                match <Self as #q::TextChoices>::choice(value) {
                    ::core::option::Option::Some(choice) => ::core::option::Option::Some(choice),
                    ::core::option::Option::None => #from_other,
                }
            }
        }
        }
    }

    /// `Display` and `FromStr`: the value as text, and read from it.
    fn text(&self) -> TokenStream {
        let (q, name) = (quote!(::zeste::query), &self.name);
        quote! {
        impl ::core::fmt::Display for #name {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.write_str(#q::TextChoices::value(self))
            }
        }

        // A filter, a parameter: a value that is not a choice is one for a
        // type that keeps them (the rows that hold it can be asked for).
        impl ::core::str::FromStr for #name {
            type Err = ::std::string::String;
            fn from_str(value: &str) -> ::core::result::Result<Self, Self::Err> {
                <Self as #q::TextChoices>::from_value(value)
                    .ok_or_else(|| #q::choices::not_a_choice(value))
            }
        }
        }
    }

    /// `ToValue`: the value written into its column; `SqlType`: `text`.
    fn to_value(&self) -> TokenStream {
        let (q, name) = (quote!(::zeste::query), &self.name);
        // A cast names the enumerated type, or a text.
        let sql = self.enum_type.as_deref().unwrap_or("text");
        // `#[search(..)]` reads a text, which an enumerated type is not.
        let searched = self
            .enum_type
            .is_none()
            .then(|| quote!(impl #q::text_search::SearchedText for #name {}));
        quote! {
        #searched

        impl #q::ToValue for #name {
            fn to_value(self) -> #q::Value {
                #q::Value::Text(#q::TextChoices::value(&self).to_owned())
            }
        }

        // A cast to it (a `Case` of its values) names its SQL type.
        impl #q::SqlType for #name {
            const SQL: &'static str = #sql;
        }

        // A bulk write sends an array of them as text.
        impl #q::ArrayText for #name {}

        // A key of a map held in a JSON column: its value.
        impl #q::JsonKey for #name {
            fn key_text(&self) -> ::std::string::String {
                ::std::borrow::ToOwned::to_owned(#q::TextChoices::value(self))
            }
        }

        // Held in a JSON column: its value's text, compared with choices.
        impl #q::JsonPaths for #name {
            type At<N: #q::Nullity> = #q::Typed<#name, N>;
            fn node<N: #q::Nullity>(at: #q::JsonAt<Self, N>) -> #q::Typed<#name, N> {
                at.scalar()
            }
        }
        }
    }

    /// postgres' `FromSql`: the value read from its column (a text, or
    /// a label of its enumerated type).
    fn postgres(&self) -> TokenStream {
        let (db, name) = (quote!(::zeste::db), &self.name);
        let accepts = match self.enum_type {
            Some(_) => quote!(#db::choices::accepts_enum(ty)),
            None => quote!(#db::choices::accepts(ty)),
        };
        quote! {
        impl<'a> #db::postgres_types::FromSql<'a> for #name {
            fn from_sql(
                ty: &#db::postgres_types::Type,
                raw: &'a [u8],
            ) -> ::core::result::Result<
                Self,
                ::std::boxed::Box<dyn ::std::error::Error + ::core::marker::Sync + ::core::marker::Send>,
            > {
                #db::choices::from_sql::<Self>(ty, raw)
            }

            fn accepts(ty: &#db::postgres_types::Type) -> bool {
                #accepts
            }
        }
        }
    }

    /// serde's `Serialize` and `Deserialize`: the value as a JSON string.
    fn serde(&self) -> TokenStream {
        let (q, api, name) = (quote!(::zeste::query), quote!(::zeste::api), &self.name);
        let serde = quote!(#api::serde);
        quote! {
        impl #serde::Serialize for #name {
            fn serialize<S: #serde::Serializer>(
                &self,
                serializer: S,
            ) -> ::core::result::Result<S::Ok, S::Error> {
                serializer.serialize_str(#q::TextChoices::value(self))
            }
        }

        // What a client sends is a choice: a value from before the choices
        // is kept where it is, and not written anew.
        impl<'de> #serde::Deserialize<'de> for #name {
            fn deserialize<D: #serde::Deserializer<'de>>(
                deserializer: D,
            ) -> ::core::result::Result<Self, D::Error> {
                let value = <::std::string::String as #serde::Deserialize>::deserialize(deserializer)?;
                <Self as #q::TextChoices>::choice(&value).ok_or_else(|| {
                    <D::Error as #serde::de::Error>::custom(::std::format!(
                        "{}{}",
                        #q::FOR_THE_CLIENT,
                        #q::choices::not_a_choice(&value),
                    ))
                })
            }
        }
        }
    }

    /// The API's `JsonSchema` (an enum of strings), `CursorValue` and
    /// `ParamType` (a query parameter's type).
    fn api(&self) -> TokenStream {
        let (q, api, name) = (quote!(::zeste::query), quote!(::zeste::api), &self.name);
        quote! {
        impl #api::openapi::JsonSchema for #name {
            fn schema(_: &mut #api::openapi::Components) -> #api::serde_json::Value {
                #q::choices::schema::<Self>()
            }
        }

        // A key of a JSON map: its names are the choices' values.
        impl #api::openapi::JsonKey for #name {
            fn names() -> ::core::option::Option<#api::serde_json::Value> {
                ::core::option::Option::Some(#q::choices::schema::<Self>())
            }
        }

        // A text in SQL: a cursor holds it as one, compared as the column.
        impl #api::ordering::CursorValue for #name {}

        impl #api::ParamType for #name {
            fn parse(raw: &str) -> ::core::result::Result<Self, #api::Message> {
                <Self as #q::TextChoices>::from_value(raw)
                    .ok_or_else(|| #api::Message::from(#api::Msg::SelectChoice))
            }

            fn schema() -> #api::serde_json::Value {
                #q::choices::schema::<Self>()
            }
        }
        }
    }
}
