//! Ordering: `?ordering=-name,id` against a whitelist.
//!
//! As with DRF's `OrderingFilter`, names outside the whitelist are dropped,
//! and if none is left the default ordering applies.

use zeste_query::{NotNull, Null, Nullity, OrderItem, Path, Typed};

use crate::auth::Ctx;
#[cfg(test)]
use crate::params::QueryParams;
use crate::params::RawParams as _;

/// The query parameter a list's ordering is read from.
pub const ORDERING_PARAM: &str = "ordering";

/// One name the client may order by, and the expression behind it.
pub struct OrderField {
    /// The name, as `?ordering=` gives it.
    pub name: &'static str,
    /// The ascending form; `-name` flips it. It may depend on the request
    /// (its typed parameters: `ctx.parameters::<P>()`), and be absent for
    /// this request: the name is then ignored like an unknown one.
    pub item: OrderFn,
    /// Only for the default ordering: a client cannot ask for it (Django's
    /// `ordering` naming a field that `ordering_fields` does not).
    pub hidden: bool,
}

/// What an ordering name orders by, for a request: [`OrderField::item`].
pub type OrderFn = std::sync::Arc<dyn Fn(&Ctx) -> Option<OrderItem> + Send + Sync>;

/// What a list may be ordered by (`?ordering=`), and its default.
pub struct Ordering {
    /// The names a client may order by.
    pub fields: Vec<OrderField>,
    /// Applied when the request names no valid field, e.g. `&["-date", "id"]`.
    pub default: Vec<&'static str>,
}

impl Ordering {
    /// No client ordering, no default.
    pub fn none() -> Self {
        Ordering {
            fields: Vec::new(),
            default: Vec::new(),
        }
    }

    fn term(&self, term: &str, ctx: &Ctx, default: bool) -> Option<OrderItem> {
        let (name, desc) = match term.strip_prefix('-') {
            Some(name) => (name, true),
            None => (term, false),
        };
        let field = self
            .fields
            .iter()
            .find(|f| f.name == name && (default || !f.hidden))?;
        let mut item = (field.item)(ctx)?;
        item.desc ^= desc;
        Some(item)
    }

    /// What the request asks for, without the default: the names it may
    /// order by, unknown ones dropped.
    pub fn requested(&self, ctx: &Ctx) -> Vec<OrderItem> {
        ctx.params
            .get(ORDERING_PARAM)
            .into_iter()
            .flat_map(|raw| raw.split(','))
            .filter_map(|term| self.term(term.trim(), ctx, false))
            .collect()
    }

    /// What the request asks for, or the default.
    pub fn resolve(&self, ctx: &Ctx) -> Vec<OrderItem> {
        self.resolve_named(ctx).1
    }

    /// The same, with its name: its terms as the request wrote them, or
    /// the default's (`-date,name`), the names it may not use dropped.
    /// What a cursor carries, to tell that the ordering has not changed.
    pub fn resolve_named(&self, ctx: &Ctx) -> (String, Vec<OrderItem>) {
        let mut names = Vec::new();
        let mut items = Vec::new();
        for term in ctx
            .params
            .get(ORDERING_PARAM)
            .into_iter()
            .flat_map(|raw| raw.split(','))
            .map(str::trim)
        {
            if let Some(item) = self.term(term, ctx, false) {
                names.push(term);
                items.push(item);
            }
        }
        if items.is_empty() {
            for term in &self.default {
                if let Some(item) = self.term(term, ctx, true) {
                    names.push(term);
                    items.push(item);
                }
            }
        }
        (names.join(","), items)
    }
}

/// What an ordering name can be declared with: a column, an expression, or
/// either of them only when the request allows it.
pub trait IntoOrder {
    /// The term, `None` when this request has none (the name is then
    /// ignored).
    fn into_order(self) -> Option<OrderItem>;
}

impl<T, N: Nullity> IntoOrder for Path<T, N> {
    fn into_order(self) -> Option<OrderItem> {
        Some(self.asc())
    }
}

impl<T, N: Nullity> IntoOrder for Typed<T, N> {
    fn into_order(self) -> Option<OrderItem> {
        Some(self.asc())
    }
}

/// A JSON column ordered whole.
impl<T: zeste_query::JsonPaths, N: Nullity> IntoOrder for zeste_query::JsonRoot<T, N> {
    fn into_order(self) -> Option<OrderItem> {
        Some(self.asc())
    }
}

impl IntoOrder for OrderItem {
    fn into_order(self) -> Option<OrderItem> {
        Some(self)
    }
}

impl<O: IntoOrder> IntoOrder for Option<O> {
    fn into_order(self) -> Option<OrderItem> {
        self.and_then(IntoOrder::into_order)
    }
}

/// What a cursor can follow: a column, of the model or of a model it
/// points to (not through a relation to many, whose rows are several), of
/// a type it holds ([`CursorValue`]). An ordering name of a cursor
/// resource (`#[resource(pagination = cursor)]`) must be one; an aggregate
/// or an annotation does not compile.
#[diagnostic::on_unimplemented(
    message = "a cursor follows columns: this ordering name orders by a value computed (an \
               aggregate, an annotation, an expression) or through a relation to many",
    label = "not a column a cursor can follow",
    note = "a cursor's next page is the rows after the last one's values: they must be columns, \
            of the model or of a model it points to, that an index can read in order",
    note = "order this resource by columns, or paginate it by pages or by limit and offset \
            (`pagination = pages` or `pagination = limit_offset`)"
)]
pub trait FollowsCursor {}

impl<T: CursorValue> FollowsCursor for Path<T, NotNull> {}

impl<T: CursorValue> FollowsCursor for Path<T, Null> {}

/// An `OrderItem` written by hand (`Station::name().desc()`): what it
/// orders by is seen when the application runs, and by `zeste check`.
impl FollowsCursor for OrderItem {}

impl<O: FollowsCursor> FollowsCursor for Option<O> {}

/// A JSON column ordered whole: a cursor holds no JSON (refused as its
/// type, `Json<T>`, says).
impl<T: zeste_query::JsonPaths> FollowsCursor for zeste_query::JsonRoot<T, NotNull> where
    zeste_query::Json<T>: CursorValue
{
}

impl<T: zeste_query::JsonPaths> FollowsCursor for zeste_query::JsonRoot<T, Null> where
    zeste_query::Json<T>: CursorValue
{
}

/// A column type a cursor holds: its value at the edge of a page is
/// written into the cursor (a JSON value and its kind) and bound back as
/// a parameter of the next page's query, where PostgreSQL compares it in
/// the column's own order (a total one: a text by its collation, an enum
/// by its labels' declared order).
///
/// Integers, numbers, `numeric`s, booleans, texts (and the enums of
/// choices, `#[derive(TextChoices)]`, which are texts in SQL), dates,
/// local dates and times, moments, uuids, PostgreSQL enums
/// ([`EnumValue`](zeste_db::types::EnumValue)), stored files' keys, typed
/// keys of any of those, and an `Option` of each. Not an array, a
/// geometry, JSON, a vector, or a type of your own: an ordering name of a
/// cursor resource on such a column does not compile.
#[diagnostic::on_unimplemented(
    message = "a cursor cannot hold this ordering name's value: its column is of a type a \
               cursor has no kind for",
    label = "`{Self}`: a type a cursor cannot hold",
    note = "a cursor holds integers, numbers, numerics, booleans, texts, choices, PostgreSQL \
            enums, dates, timestamps, times, intervals, uuids and keys of those: not an array, a geometry, JSON or a \
            type of your own",
    note = "order this resource by another column, or paginate it by pages or by limit and \
            offset (`pagination = pages` or `pagination = limit_offset`)"
)]
pub trait CursorValue {}

macro_rules! cursor_values {
    ($($ty:ty),* $(,)?) => {
        $(impl CursorValue for $ty {})*
    };
}

cursor_values!(
    i16,
    i32,
    i64,
    f32,
    f64,
    bool,
    String,
    jiff::civil::Date,
    jiff::civil::DateTime,
    jiff::civil::Time,
    zeste_query::Interval,
    jiff::Timestamp,
    zeste_query::uuid::Uuid,
    zeste_db::types::EnumValue,
    zeste_db::types::File,
);

#[cfg(feature = "decimal")]
impl CursorValue for zeste_db::types::Decimal {}

/// A key typed by its table (`StationId`): its raw key's.
impl<T: zeste_query::KeyTag> CursorValue for zeste_db::Id<T> where T::Raw: CursorValue {}

impl<T: CursorValue> CursorValue for Option<T> {}

/// What `zeste check` learns of an ordering name's type, where the derive
/// could not refuse it (a resource whose cursor is the application's
/// default): the derive writes a probe of each name's expression, which
/// tells whether a cursor holds its column's type. By autoref: the first
/// trait where the type allows it, the second for the others.
#[doc(hidden)]
pub mod probe {
    use super::CursorValue;
    use zeste_query::{Many, NotNull, Null, OrderItem, Path};

    /// An ordering name's expression, probed: [`Known`] for what a cursor can
    /// be told of, [`Unknown`] for anything else.
    pub struct Probe<'a, T>(pub &'a T);

    /// What a cursor makes of an ordering name's column.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Held {
        /// A column of a type it holds.
        Yes,
        /// An `OrderItem` written by hand: its type is not known here
        /// (`zeste check` reads its column's SQL type).
        ByHand,
        /// Through a relation to many.
        Many,
        /// A column of this type, or a value computed: none it holds.
        No(&'static str),
    }

    /// The probe of a column, typed or written by hand: what it says.
    pub trait Known {
        /// What a cursor makes of it.
        fn held(&self) -> Held;
    }

    /// The probe of anything else: a value computed, which no cursor holds.
    pub trait Unknown {
        /// What a cursor makes of it.
        fn held(&self) -> Held;
    }

    impl<T: CursorValue> Known for &Probe<'_, Path<T, NotNull>> {
        fn held(&self) -> Held {
            Held::Yes
        }
    }

    impl<T: CursorValue> Known for &Probe<'_, Path<T, Null>> {
        fn held(&self) -> Held {
            Held::Yes
        }
    }

    impl<T: CursorValue> Known for &Probe<'_, Option<Path<T, NotNull>>> {
        fn held(&self) -> Held {
            Held::Yes
        }
    }

    impl<T: CursorValue> Known for &Probe<'_, Option<Path<T, Null>>> {
        fn held(&self) -> Held {
            Held::Yes
        }
    }

    impl<T> Known for &Probe<'_, Path<T, Many>> {
        fn held(&self) -> Held {
            Held::Many
        }
    }

    impl Known for &Probe<'_, OrderItem> {
        fn held(&self) -> Held {
            Held::ByHand
        }
    }

    impl Known for &Probe<'_, Option<OrderItem>> {
        fn held(&self) -> Held {
            Held::ByHand
        }
    }

    impl<X> Unknown for Probe<'_, X> {
        fn held(&self) -> Held {
            Held::No(std::any::type_name::<X>())
        }
    }

    /// A type's name as the code writes it, and the column's within a
    /// path: `Vec<String>` for `zeste_query::path::Path<alloc::vec::Vec<
    /// alloc::string::String>, zeste_query::path::NotNull>`.
    pub fn column_type(full: &str) -> String {
        let mut short = String::new();
        let mut word = String::new();
        let mut chars = full.chars().peekable();
        while let Some(c) = chars.next() {
            if c == ':' && chars.peek() == Some(&':') {
                chars.next();
                word.clear();
            } else if c.is_alphanumeric() || c == '_' {
                word.push(c);
            } else {
                short.push_str(&word);
                word.clear();
                short.push(c);
            }
        }
        short.push_str(&word);
        let mut ty = short.as_str();
        if let Some(inner) = ty.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')) {
            ty = inner;
        }
        if let Some(inner) = ty.strip_prefix("Path<") {
            for nullity in [", NotNull>", ", Null>", ">"] {
                if let Some(column) = inner.strip_suffix(nullity) {
                    return column.to_owned();
                }
            }
        }
        ty.to_owned()
    }

    #[cfg(test)]
    #[test]
    fn a_column_type_as_the_code_writes_it() {
        use std::any::type_name;
        assert_eq!(column_type(type_name::<Path<Vec<String>>>()), "Vec<String>");
        assert_eq!(
            column_type(type_name::<Option<Path<serde_json::Value, Null>>>()),
            "Value"
        );
        assert_eq!(column_type(type_name::<Path<i64, NotNull>>()), "i64");
    }
}

/// The derive's check that a cursor can follow an ordering name.
#[doc(hidden)]
pub fn follows_cursor<O: FollowsCursor>(_: &O) {}

/// What a cursor cannot follow in an ordering name, as the application
/// runs it: `None` when it can (a column, or not ordered for this
/// request).
pub fn cursor_problem(item: &OrderItem) -> Option<&'static str> {
    match &item.expr {
        // A cursor reads past the nulls where PostgreSQL puts them.
        zeste_query::Expr::Col(_) if item.nulls_first.is_some() => {
            Some("a column whose nulls it places itself (`nulls_last`, `nulls_first`)")
        }
        zeste_query::Expr::Col(_) => None,
        zeste_query::Expr::Aggregate { .. } => Some("an aggregate"),
        zeste_query::Expr::Extra(_) => Some("an annotation"),
        zeste_query::Expr::Sub(_) => Some("a sub-query"),
        _ => Some("an expression"),
    }
}

#[cfg(test)]
mod hidden_tests {
    use super::*;
    use zeste_query::Prefix;

    struct Book;
    impl zeste_query::Model for Book {
        const TABLE: &'static str = "book";
        const PK: &'static str = "id";
        const COLUMNS: &'static [&'static str] = &["id", "code"];
    }

    /// A hidden name orders the default, and a client cannot ask for it.
    #[test]
    fn a_hidden_name_is_for_the_default_only() {
        let field =
            |name: &'static str, hidden: bool, column: fn(&Ctx) -> Option<OrderItem>| OrderField {
                name,
                item: std::sync::Arc::new(column),
                hidden,
            };
        let ordering = Ordering {
            fields: vec![
                field("id", false, |_| {
                    Some(Prefix::root::<Book>().col::<i64>("id").asc())
                }),
                field("code", true, |_| {
                    Some(Prefix::root::<Book>().col::<String>("code").asc())
                }),
            ],
            default: vec!["code"],
        };
        let db = zeste_db::Db::connect("postgres://nobody@127.0.0.1:1/none").expect("a pool");
        let ctx = Ctx::new(db, None);
        assert_eq!(ordering.resolve(&ctx).len(), 1, "the default uses it");
        let asked = ordering.resolve(&ctx.with_params(&QueryParams::parse("ordering=-code")));
        assert_eq!(
            asked.len(),
            1,
            "a client's `code` is ignored: the default applies"
        );
        assert!(!asked[0].desc);
    }

    /// A name whose nulls go last keeps them last read the other way
    /// (`-billed`), and a cursor cannot follow it.
    #[test]
    fn a_name_keeps_its_nulls_both_ways() {
        let ordering = Ordering {
            fields: vec![OrderField {
                name: "billed",
                item: std::sync::Arc::new(|_| {
                    Some(
                        Prefix::root::<Book>()
                            .col::<Option<String>>("code")
                            .asc()
                            .nulls_last(),
                    )
                }),
                hidden: false,
            }],
            default: vec![],
        };
        let db = zeste_db::Db::connect("postgres://nobody@127.0.0.1:1/none").expect("a pool");
        let ctx = Ctx::new(db, None);
        for (asked, desc) in [("ordering=billed", false), ("ordering=-billed", true)] {
            let items = ordering.resolve(&ctx.with_params(&QueryParams::parse(asked)));
            assert_eq!(items.len(), 1);
            assert_eq!((items[0].desc, items[0].nulls_first), (desc, Some(false)));
            assert!(cursor_problem(&items[0]).is_some(), "{asked}");
        }
    }
}
