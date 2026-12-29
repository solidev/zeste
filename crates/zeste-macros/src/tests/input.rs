//! `#[derive(Input)]`'s refusals.

use syn::parse_quote;

use super::says;

#[test]
fn input() {
    use crate::input::expand;
    says(
        expand(parse_quote!(
            struct BookIn {
                title: Option<String>,
            }
        )),
        "missing #[input(model = …)]",
    );
    says(
        expand(parse_quote!(
            #[input(model = Book)]
            struct BookIn {
                title: String,
            }
        )),
        "an input field is an Option: None when the request does not send it",
    );
    says(
        expand(parse_quote!(
            #[input(model = Book)]
            struct BookIn {
                #[input(normalize = str::to_uppercase)]
                pages: Option<i64>,
            }
        )),
        "`normalize` is for a text field",
    );
    says(
        expand(parse_quote!(
            #[input(model = Book)]
            struct BookIn {
                #[input(max_length = 10)]
                pages: Option<i64>,
            }
        )),
        "`max_length` and `allow_blank` are for String fields",
    );
    says(
        expand(parse_quote!(
            #[input(model = Book)]
            struct BookIn {
                #[input(maxlength = 10)]
                title: Option<String>,
            }
        )),
        "unknown key: expected `name`, `column`, `description`, `optional`, `default`",
    );
    says(
        expand(parse_quote!(
            #[input(model = Book, unique(title, isbn))]
            struct BookIn {
                title: Option<String>,
            }
        )),
        "`unique(..)` names fields of the input: `isbn` is not one",
    );
}
