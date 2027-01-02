//! `#[actions]`'s refusals.

use syn::parse_quote;

use super::says;

#[test]
fn actions() {
    // An anonymous block: `#[actions]` without a set.
    let expand = |item| crate::actions::expand(item, None);
    says(
        expand(parse_quote!(
            impl Books {
                #[action]
                async fn export(ctx: &Ctx) -> Result<(), ApiError> {
                    Ok(())
                }
            }
        )),
        "expected attribute arguments in parentheses",
    );
    says(
        expand(parse_quote!(
            impl Books {
                #[action(name = "export")]
                async fn export(ctx: &Ctx) -> Result<(), ApiError> {
                    Ok(())
                }
            }
        )),
        "an action says its method: GET, POST, PUT, PATCH or DELETE",
    );
    says(
        expand(parse_quote!(
            impl Books {
                #[action(GET)]
                fn export(ctx: &Ctx) -> Result<(), ApiError> {
                    Ok(())
                }
            }
        )),
        "an action is an `async fn`",
    );
    says(
        expand(parse_quote!(
            impl Books {
                #[action(POST)]
                async fn move_to(ctx: &Ctx, book: Book, shelf: Shelf) -> Result<(), ApiError> {
                    Ok(())
                }
            }
        )),
        "at most one other parameter, its object",
    );
    says(
        expand(parse_quote!(
            impl Books {
                #[action(GET)]
                async fn pages(
                    ctx: &Ctx,
                    #[query(default = 5)] count: Option<u32>,
                ) -> Result<(), ApiError> {
                    Ok(())
                }
            }
        )),
        "a parameter with a default is not an Option",
    );
    says(
        expand(parse_quote!(
            impl Books {
                #[action(GET)]
                async fn pages(ctx: &Ctx, #[query(nmae = "n")] count: u32) -> Result<(), ApiError> {
                    Ok(())
                }
            }
        )),
        "expected `name = \"…\"` or `default = …`",
    );
    // A POST changes something: its answer is not kept.
    says(
        expand(parse_quote!(
            impl Books {
                #[action(POST, cached)]
                async fn sort(ctx: &Ctx) -> Result<(), ApiError> {
                    Ok(())
                }
            }
        )),
        "`cached` is for a GET action",
    );
    says(
        expand(parse_quote!(
            impl Books {
                #[action(GET, touches(Loan))]
                async fn count(ctx: &Ctx) -> Result<i64, ApiError> {
                    Ok(1)
                }
            }
        )),
        "`touches` says what an action writes: a GET changes nothing",
    );
    // Events: a browser's `EventSource` sends a GET; never kept.
    says(
        expand(parse_quote!(
            impl Books {
                #[action(POST, sse)]
                async fn live(ctx: &Ctx) -> Result<Sse<u32>, ApiError> {
                    todo!()
                }
            }
        )),
        "`sse` is for a GET action",
    );
    says(
        expand(parse_quote!(
            impl Books {
                #[action(GET, cached, sse)]
                async fn live(ctx: &Ctx) -> Result<Sse<u32>, ApiError> {
                    todo!()
                }
            }
        )),
        "an `sse` action is not `cached`",
    );
}
