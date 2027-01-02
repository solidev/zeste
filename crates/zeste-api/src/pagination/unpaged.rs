//! What `zeste check` says of a list without pagination that the derive
//! could not see: the application's default mode is none, and a resource
//! that does not say its own has no `max_rows`; or a resource says
//! `max_rows` and its list, paged by the application's default, never
//! reads it, or a `walk`.

use super::{Pagination, Paging};

/// The problem of `R`'s `max_rows`, when it has one.
pub(super) fn problem<R: crate::Resource>(defaults: Paging) -> Option<String> {
    let path = R::PATH;
    let unpaged = R::PAGE.pagination(defaults) == Pagination::None;
    if unpaged && R::PAGE.walk.is_some() {
        return Some(format!(
            "/{path}: `walk` is how long a page is looked for, and the application's lists have \
             no pages (`Pagination::None`): remove `walk`, or give this one a pagination, \
             `#[resource(pagination = pages)]`"
        ));
    }
    match (unpaged, R::PAGE.max_rows) {
        (true, None) => Some(format!(
            "/{path}: the application's lists are not paginated (`Pagination::None`), so this \
             one answers every row: say how many at most, `#[resource(max_rows = 500)]`, or \
             give it a pagination, `#[resource(pagination = pages)]`"
        )),
        (false, Some(max)) => Some(format!(
            "/{path}: `max_rows = {max}` caps a list without pagination, and this one is \
             paginated by the application's default (`{}`): remove `max_rows`, or say \
             `#[resource(pagination = none)]`",
            R::PAGE.pagination(defaults).name()
        )),
        _ => None,
    }
}
