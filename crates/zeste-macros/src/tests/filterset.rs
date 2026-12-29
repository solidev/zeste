//! `#[derive(FilterSet)]`'s refusals.

use syn::parse_quote;

use super::says;

#[test]
fn filterset() {
    use crate::filterset::expand;
    says(
        expand(parse_quote!(
            enum Filters {
                A,
            }
        )),
        "FilterSet can only be derived on a struct",
    );
    says(
        expand(parse_quote!(
            struct Filters(i64);
        )),
        "FilterSet needs named fields",
    );
    // The cache's parameter (a fresh answer) is no filter's name.
    says(
        expand(parse_quote!(
            #[filterset(model = Book)]
            struct Filters {
                #[filter(method = fresh)]
                no_cache: Option<bool>,
            }
        )),
        "`no_cache` and `nocache` are the cache's",
    );
    says(
        expand(parse_quote!(
            #[filterset(model = Book)]
            struct Filters {
                #[filter(method = fresh, alias = "nocache")]
                fresh: Option<bool>,
            }
        )),
        "`no_cache` and `nocache` are the cache's",
    );
}
