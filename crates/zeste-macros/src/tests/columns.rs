//! What a model's derive writes for the attributes that generate fields
//! from it: its macro, the columns it holds, the types of the columns
//! another crate may not name, what a creation needs.

use syn::parse_quote;

use crate::model::expand;

/// The derive's output, as text.
fn expanded(input: syn::DeriveInput) -> String {
    expand(input).expect("a model").to_string()
}

#[test]
fn the_models_macro() {
    let out = expanded(parse_quote! {
        #[model(table = "catalog_brand")]
        #[unique(on(code, name))]
        pub struct Brand {
            pub id: BrandId,
            /// The brand's code.
            #[column(max_length = 100)]
            pub code: String,
            pub name: Option<String>,
            #[column(max_length = 3, db_default = "'a'")]
            pub r#type: BrandType,
            #[fk(Producer)]
            pub producer_id: Option<ProducerId>,
            #[fk(table = "structures_provider")]
            pub provider_id: zeste::table_key!("structures_provider"),
            pub created: Timestamp,
            #[column(max_length = 20, default = String::new())]
            pub note: String,
            pub photo: Option<zeste::db::types::File>,
        }
    });
    // Exported under a name of its own, re-exported under the model's.
    assert!(
        out.contains("macro_rules ! __zeste_columns_catalog_brand_"),
        "{out}"
    );
    assert!(
        out.contains("pub use __zeste_columns_catalog_brand_"),
        "{out}"
    );
    assert!(out.contains("as Brand ;"), "{out}");
    // Each column, with what the attributes read of it.
    assert!(out.contains("{ id (BrandId) pk key }"), "{out}");
    assert!(
        out.contains(
            "{ code (String) text portable max_length (100) doc (\"The brand's code.\") }"
        ),
        "{out}"
    );
    assert!(
        out.contains("{ name (String) nullable text portable }"),
        "{out}"
    );
    assert!(
        out.contains("{ r#type (BrandType) db_default max_length (3) }"),
        "{out}"
    );
    assert!(
        out.contains("{ producer_id (ProducerId) nullable key fk (producer) }"),
        "{out}"
    );
    assert!(
        out.contains("{ provider_id (zeste :: table_key ! (\"structures_provider\")) key portable fk (provider) }"),
        "{out}"
    );
    assert!(out.contains("{ created (Timestamp) time }"), "{out}");
    assert!(
        out.contains("{ note (String) text blank_default default portable max_length (20) }"),
        "{out}"
    );
    assert!(
        out.contains("{ photo (zeste :: db :: types :: File) nullable file portable }"),
        "{out}"
    );
    // Each column's name as sent.
    assert!(out.contains("(\"producer_id\" , \"producer\")"), "{out}");
    assert!(out.contains("(\"code\" , \"code\")"), "{out}");
    assert!(out.contains("[unique (\"code\" , \"name\")]"), "{out}");
}

#[test]
fn the_columns_types() {
    let out = expanded(parse_quote! {
        #[model(table = "catalog_brand")]
        pub struct Brand {
            pub id: BrandId,
            pub code: String,
            #[column(max_length = 3)]
            pub kind: Option<BrandType>,
        }
    });
    // A key column and a column of a type of the model's crate; not a
    // `String`.
    assert!(out.contains("ColumnValue < (:: zeste :: query :: Ch < 'i' > , :: zeste :: query :: Ch < 'd' > ,) > for Brand { type Value = BrandId ; }"), "{out}");
    assert!(
        out.contains("for Brand { type Value = BrandType ; }"),
        "{out}"
    );
    assert!(!out.contains("type Value = String"), "{out}");
}

#[test]
fn what_a_creation_needs() {
    let out = expanded(parse_quote! {
        #[model(table = "lending_loan", behaviours(Tracking))]
        pub struct Loan {
            pub id: LoanId,
            #[fk(Book)]
            pub book_id: BookId,
            pub note: Option<String>,
            #[column(db_default = "now()")]
            pub borrowed_on: Timestamp,
            pub created: Timestamp,
        }
    });
    // Its key and what has a default or may be null are not needed.
    assert!(
        out.contains("column : \"book_id\" , sent : \"book\""),
        "{out}"
    );
    assert!(out.contains("hooks_write(book)"), "{out}");
    assert!(out.contains("column : \"created\""), "{out}");
    for column in ["id", "note", "borrowed_on"] {
        assert!(
            !out.contains(&format!("column : \"{column}\"")),
            "{column}: {out}"
        );
    }
    assert!(
        out.contains("< Tracking as :: zeste :: query :: ModelBehaviour < Loan >> :: WRITES"),
        "{out}"
    );
}

/// A model written by a `macro_rules!`, its types in invisible groups: the
/// derive opens them (`lib.rs`), so that its macro holds the words.
#[test]
fn types_from_a_macro() {
    use proc_macro2::{Delimiter, Group, TokenTree};
    let ty = TokenTree::Group(Group::new(Delimiter::None, quote::quote!(Option<String>)));
    let mut input: syn::DeriveInput = syn::parse2(quote::quote! {
        #[model(table = "t")]
        pub struct Thing { pub id: i64, pub label: #ty }
    })
    .unwrap();
    crate::util::open_field_types(&mut input);
    let out = expanded(input);
    assert!(
        out.contains("{ label (String) nullable text portable }"),
        "{out}"
    );
}

#[test]
fn a_rust_default() {
    let out = expanded(parse_quote! {
        #[model(table = "t_station")]
        pub struct Station {
            pub id: i64,
            #[column(max_length = 10, default = Status::Open, db_default = "'open'")]
            pub status: Status,
        }
    });
    assert!(
        out.contains("pub fn __zeste_default_status () -> Status { Status :: Open }"),
        "{out}"
    );
    assert!(
        out.contains("{ status (Status) db_default default max_length (10) }"),
        "{out}"
    );
    super::says(
        expand(parse_quote! {
            #[model(table = "t_station")]
            pub struct Station {
                pub id: i64,
                #[column(default = "'open'")]
                pub status: String,
            }
        }),
        "`default` is a Rust value; `\"'open'\"` is SQL: write `db_default = \"'open'\"`",
    );
}

/// What `#[zeste::serializer]` writes, from the columns a model's macro
/// gives: the fields in order, an override's keys merged, `_` replaced.
#[test]
fn a_serializer_from_the_columns() {
    let out = crate::columns::with_columns(quote::quote! {
        [model(Brand) table("catalog_brand")]
        [
            { id (BrandId) pk key }
            { code (String) text portable max_length(100) doc("The code.") }
            { producer_id (ProducerId) nullable key fk(producer) }
            { made (Timestamp) time }
        ]
        []
        serializer (model = catalog::Brand, fields = all, mandatory(id))
        pub struct BrandOut {
            #[field(on_request)]
            pub code: _,
        }
    })
    .unwrap()
    .to_string();
    assert!(out.starts_with("# [derive (:: core :: fmt :: Debug , :: core :: clone :: Clone , :: zeste :: Serializer)] # [serializer (model = catalog :: Brand)]"), "{out}");
    let at = |what: &str| out.find(what).unwrap_or_else(|| panic!("{what}: {out}"));
    // The key, the field written, the other columns, the keys.
    assert!(
        at("pub id") < at("pub code")
            && at("pub code") < at("pub made")
            && at("pub made") < at("pub producer_id"),
        "{out}"
    );
    assert!(out.contains("# [field (on_request , description = \"The code.\")] pub code : :: core :: option :: Option < String >"), "{out}");
    assert!(out.contains("# [field (name = \"producer\" , description = \"\")] pub producer_id : :: core :: option :: Option < :: core :: option :: Option < :: zeste :: query :: KeyType < catalog :: Brand"), "{out}");
    assert!(
        out.contains("# [field (description = \"\" , mandatory)] pub id"),
        "{out}"
    );
    assert!(
        out.contains("The column `producer_id` of `Brand`: `Option<ProducerId>`."),
        "{out}"
    );
}
