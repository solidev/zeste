//! How a selected row is read: [`ReadAs`], what a column may be read as
//! (itself, or an `Option` of it), and [`ReadsRow`], a tuple of them for a
//! tuple of columns, so that a wrong tuple does not compile.

use super::{Column, SelectItem, SelectList};

/// A type that reads what a column or an expression of type `T` gives: a
/// `T`, or an `Option<T>` when it may be null. What a row's element is
/// held to for the column it reads: a `COUNT` is read by an `i64`, not by
/// an `i32`, which failed when a row came.
#[diagnostic::on_unimplemented(
    message = "a `{T}` cannot be read as a `{Self}`",
    label = "this reads a `{T}`",
    note = "read it as a `{T}`: a value that may be null is an `Option` already, and one that is never null may be read as an `Option` of it"
)]
pub trait ReadAs<T> {}

impl<T> ReadAs<T> for T {}

impl<T> ReadAs<T> for Option<T> {}

/// A nullable typed key read as its raw key (`Option<i64>`): what it gives
/// is no longer a station's. (Not nullable: `zeste-db`'s, next to `Id`.)
macro_rules! nullable_key_read_raw {
    ($($raw:ty),*) => {$(
        #[diagnostic::do_not_recommend]
        impl<K: crate::TypedKey<Raw = $raw>> ReadAs<Option<K>> for Option<$raw> {}
    )*};
}

nullable_key_read_raw!(i16, i32, i64, String, uuid::Uuid);

/// A row type that reads the rows of a typed list of columns, `Out`: a
/// tuple of as many elements, each reading its column ([`ReadAs`]).
#[diagnostic::on_unimplemented(
    message = "the rows of this query are `{Out}`, and cannot be read as `{Self}`",
    label = "not as many elements as the query selects, or one of another type",
    note = "each element reads its column: a `T`, or an `Option<T>` when it may be null"
)]
pub trait ReadsRow<Out> {}

impl<A, RA: ReadAs<A>> ReadsRow<(A,)> for (RA,) {}

impl<A, RA: ReadAs<A>, B, RB: ReadAs<B>> ReadsRow<(A, B)> for (RA, RB) {}

impl<A, RA: ReadAs<A>, B, RB: ReadAs<B>, C, RC: ReadAs<C>> ReadsRow<(A, B, C)> for (RA, RB, RC) {}

impl<A, RA: ReadAs<A>, B, RB: ReadAs<B>, C, RC: ReadAs<C>, D, RD: ReadAs<D>> ReadsRow<(A, B, C, D)>
    for (RA, RB, RC, RD)
{
}

impl<A, RA: ReadAs<A>, B, RB: ReadAs<B>, C, RC: ReadAs<C>, D, RD: ReadAs<D>, E, RE: ReadAs<E>>
    ReadsRow<(A, B, C, D, E)> for (RA, RB, RC, RD, RE)
{
}

impl<
    A,
    RA: ReadAs<A>,
    B,
    RB: ReadAs<B>,
    C,
    RC: ReadAs<C>,
    D,
    RD: ReadAs<D>,
    E,
    RE: ReadAs<E>,
    F,
    RF: ReadAs<F>,
> ReadsRow<(A, B, C, D, E, F)> for (RA, RB, RC, RD, RE, RF)
{
}

impl<
    A,
    RA: ReadAs<A>,
    B,
    RB: ReadAs<B>,
    C,
    RC: ReadAs<C>,
    D,
    RD: ReadAs<D>,
    E,
    RE: ReadAs<E>,
    F,
    RF: ReadAs<F>,
    G,
    RG: ReadAs<G>,
> ReadsRow<(A, B, C, D, E, F, G)> for (RA, RB, RC, RD, RE, RF, RG)
{
}

impl<
    A,
    RA: ReadAs<A>,
    B,
    RB: ReadAs<B>,
    C,
    RC: ReadAs<C>,
    D,
    RD: ReadAs<D>,
    E,
    RE: ReadAs<E>,
    F,
    RF: ReadAs<F>,
    G,
    RG: ReadAs<G>,
    H,
    RH: ReadAs<H>,
> ReadsRow<(A, B, C, D, E, F, G, H)> for (RA, RB, RC, RD, RE, RF, RG, RH)
{
}

impl<
    A,
    RA: ReadAs<A>,
    B,
    RB: ReadAs<B>,
    C,
    RC: ReadAs<C>,
    D,
    RD: ReadAs<D>,
    E,
    RE: ReadAs<E>,
    F,
    RF: ReadAs<F>,
    G,
    RG: ReadAs<G>,
    H,
    RH: ReadAs<H>,
    I,
    RI: ReadAs<I>,
> ReadsRow<(A, B, C, D, E, F, G, H, I)> for (RA, RB, RC, RD, RE, RF, RG, RH, RI)
{
}

impl<
    A,
    RA: ReadAs<A>,
    B,
    RB: ReadAs<B>,
    C,
    RC: ReadAs<C>,
    D,
    RD: ReadAs<D>,
    E,
    RE: ReadAs<E>,
    F,
    RF: ReadAs<F>,
    G,
    RG: ReadAs<G>,
    H,
    RH: ReadAs<H>,
    I,
    RI: ReadAs<I>,
    J,
    RJ: ReadAs<J>,
> ReadsRow<(A, B, C, D, E, F, G, H, I, J)> for (RA, RB, RC, RD, RE, RF, RG, RH, RI, RJ)
{
}

impl<
    A,
    RA: ReadAs<A>,
    B,
    RB: ReadAs<B>,
    C,
    RC: ReadAs<C>,
    D,
    RD: ReadAs<D>,
    E,
    RE: ReadAs<E>,
    F,
    RF: ReadAs<F>,
    G,
    RG: ReadAs<G>,
    H,
    RH: ReadAs<H>,
    I,
    RI: ReadAs<I>,
    J,
    RJ: ReadAs<J>,
    K,
    RK: ReadAs<K>,
> ReadsRow<(A, B, C, D, E, F, G, H, I, J, K)> for (RA, RB, RC, RD, RE, RF, RG, RH, RI, RJ, RK)
{
}

impl<
    A,
    RA: ReadAs<A>,
    B,
    RB: ReadAs<B>,
    C,
    RC: ReadAs<C>,
    D,
    RD: ReadAs<D>,
    E,
    RE: ReadAs<E>,
    F,
    RF: ReadAs<F>,
    G,
    RG: ReadAs<G>,
    H,
    RH: ReadAs<H>,
    I,
    RI: ReadAs<I>,
    J,
    RJ: ReadAs<J>,
    K,
    RK: ReadAs<K>,
    L,
    RL: ReadAs<L>,
> ReadsRow<(A, B, C, D, E, F, G, H, I, J, K, L)>
    for (RA, RB, RC, RD, RE, RF, RG, RH, RI, RJ, RK, RL)
{
}

macro_rules! tuple_select_list {
    ($($name:ident),+) => {
        impl<$($name: Column),+> SelectList for ($($name,)+) {
            type Out = ($($name::Out,)+);
            #[allow(non_snake_case)]
            fn into_items(self) -> Vec<SelectItem> {
                let ($($name,)+) = self;
                vec![$($name.into()),+]
            }
        }
    };
}

tuple_select_list!(A);

tuple_select_list!(A, B);

tuple_select_list!(A, B, C);

tuple_select_list!(A, B, C, D);

tuple_select_list!(A, B, C, D, E);

tuple_select_list!(A, B, C, D, E, F);

tuple_select_list!(A, B, C, D, E, F, G);

tuple_select_list!(A, B, C, D, E, F, G, H);

tuple_select_list!(A, B, C, D, E, F, G, H, I);

tuple_select_list!(A, B, C, D, E, F, G, H, I, J);

tuple_select_list!(A, B, C, D, E, F, G, H, I, J, K);

tuple_select_list!(A, B, C, D, E, F, G, H, I, J, K, L);
