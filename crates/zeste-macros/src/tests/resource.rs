//! `#[resource]`'s refusals.

use syn::parse_quote;

use super::says;

#[test]
fn resource() {
    use crate::resource::expand;
    says(
        expand(parse_quote!(
            #[resource(path = "books", out = BookOut)]
            #[rule(anyone)]
            struct Books;
        )),
        "missing #[resource(model = …)]",
    );
    says(
        expand(parse_quote!(
            #[resource(model = Book, path = "books", out = BookOut)]
            struct Books;
        )),
        "a resource has at least one #[rule(..)]: nobody can call it otherwise",
    );
    says(
        expand(parse_quote!(
            #[resource(model = Book, path = "books", out = BookOut)]
            #[rule(actions(list))]
            struct Books;
        )),
        "a rule says who it applies to",
    );
    says(
        expand(parse_quote!(
            #[resource(model = Book, path = "books", out = BookOut)]
            #[rule(anyone, staff)]
            struct Books;
        )),
        "a rule names one kind of user",
    );
    says(
        expand(parse_quote!(
            #[resource(model = Book, path = "books", out = BookOut, mode = Mode)]
            #[rule(anyone)]
            #[mode(Mode::Read, query = Query::new())]
            struct Books;
        )),
        "this resource has modes: every rule gives one, `mode = …`",
    );
    says(
        expand(parse_quote!(
            #[resource(model = Book, path = "books", out = BookOut, mode = Mode)]
            #[rule(anyone, mode = Mode::Read)]
            #[mode(Mode::Read, hide(price))]
            struct Books;
        )),
        "a mode has a base query: `query = …`",
    );
    says(
        expand(parse_quote!(
            #[resource(model = Book, path = "books", out = BookOut, hook)]
            #[rule(anyone)]
            struct Books;
        )),
        "unknown key: expected `model`, `path`, `out`",
    );
}
