//! `#[derive(Serializer)]`'s refusals.

use syn::parse_quote;

use super::says;

#[test]
fn serializer() {
    use crate::serializer::expand;
    says(
        expand(parse_quote!(
            struct BookOut {
                id: Option<i64>,
            }
        )),
        "missing #[serializer(model = …)]",
    );
    says(
        expand(parse_quote!(
            #[serializer(model = Book)]
            struct BookOut {
                id: i64,
            }
        )),
        "a serializer field is an Option: None when the field is not selected",
    );
    says(
        expand(parse_quote!(
            #[serializer(model = Book)]
            struct BookOut {
                #[nested(many)]
                author: Option<AuthorOut>,
            }
        )),
        "a nested field is `key = <foreign key field>`",
    );
    says(
        expand(parse_quote!(
            #[serializer(model = Book)]
            struct BookOut {
                #[computed(key = id)]
                score: Option<i64>,
            }
        )),
        "missing `loader`",
    );
    says(
        expand(parse_quote!(
            #[serializer(model = Book)]
            struct BookOut {
                #[annotated(from = id)]
                reviews: Option<i64>,
            }
        )),
        "missing `expr`",
    );
}
