//! Field groups' refusals.

use quote::quote;

use super::says;

#[test]
fn field_groups() {
    use crate::mixin::{field_group, splice, with_fields};
    // A group is checked where it is written.
    assert!(field_group(quote!(tracked { pub created DateTime })).is_err());
    says(
        with_fields(
            quote!(),
            quote!(
                struct Book {}
            ),
        ),
        "`with_fields` names at least one group",
    );
    says(
        splice(quote!({ pub flags: Vec<String> } () struct Book(i64);)),
        "fields are added to a struct with named fields",
    );
    says(
        splice(quote!({ pub id: i64 } () struct Book { id: i64 })),
        "`id` is a field of the struct and of a group it includes",
    );
    // What it gives when it accepts: the struct, with the fields and
    // the names the struct chose.
    let spliced = splice(quote! {
        { #[filter(path = Root::city())] pub city: Option<String> }
        (Root = Storage)
        #[derive(FilterSet)]
        struct StorageFilters { pub id: Option<i64> }
    })
    .unwrap()
    .to_string();
    assert!(spliced.contains("Storage :: city"), "{spliced}");
    assert!(!spliced.contains("Root"), "{spliced}");
    assert!(spliced.starts_with("# [derive (FilterSet)]"), "{spliced}");
}
