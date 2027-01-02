//! zeste's core: what the facade `zeste` re-exports besides the plugin
//! crates. An application depends on `zeste`, never on this crate; a plugin
//! crate depends on it (`extern crate zeste_core as zeste;`, so that what the
//! derives write, `::zeste::…`, is found): the book, "Plugins".

#![warn(missing_docs)]
// No new panic in the code a request or a job runs (the book, "Working on
// zeste"): each one left says why it cannot happen, where it is allowed.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

// The derives write `::zeste::…`: so that the plugins of this crate can use
// them.
extern crate self as zeste;

#[doc(hidden)]
pub mod parameter_checks;

#[doc(hidden)]
pub mod model_checks;

#[doc(hidden)]
pub mod operation_checks;

#[doc(hidden)]
pub mod select_checks;

#[doc(hidden)]
pub mod also_checks;

#[doc(hidden)]
pub mod null_checks;

#[doc(hidden)]
pub mod date_checks;

#[doc(hidden)]
pub mod key_checks;

#[doc(hidden)]
pub mod choices_checks;

#[doc(hidden)]
pub mod enum_type_checks;

#[doc(hidden)]
pub mod row_checks;

#[doc(hidden)]
pub mod cte_checks;

#[doc(hidden)]
pub mod walk_checks;

#[doc(hidden)]
pub mod schema_checks;

#[doc(hidden)]
pub mod answer_checks;

#[doc(hidden)]
pub mod file_checks;

#[doc(hidden)]
pub mod sse_checks;

#[doc(hidden)]
pub mod answers_checks;

#[doc(hidden)]
pub mod relation_checks;

#[doc(hidden)]
pub mod view_checks;

#[doc(hidden)]
pub mod action_set_checks;

#[doc(hidden)]
pub mod pagination_checks;

#[doc(hidden)]
pub mod throttle_checks;

#[doc(hidden)]
pub mod nested_checks;

#[doc(hidden)]
pub mod expression_checks;

#[doc(hidden)]
pub mod upsert_checks;

#[doc(hidden)]
pub mod bulk_checks;

#[doc(hidden)]
pub mod columns_checks;

#[doc(hidden)]
pub mod input_columns_checks;

#[doc(hidden)]
pub mod json_checks;

#[doc(hidden)]
pub mod levels_checks;

#[doc(hidden)]
pub mod tree_grants_checks;

#[doc(hidden)]
pub mod vector_checks;

#[doc(hidden)]
pub mod text_search_checks;

#[doc(hidden)]
pub mod embed_checks;

#[cfg(feature = "i18n")]
#[doc(hidden)]
pub mod i18n_checks;

#[cfg(not(feature = "i18n"))]
#[doc(hidden)]
pub mod i18n_off_checks;

#[cfg(feature = "testing")]
#[doc(hidden)]
pub mod testing_checks;

pub use zeste_api as api;
pub use zeste_api::Application;
pub use zeste_db as db;
pub use zeste_query as query;
#[cfg(feature = "i18n")]
pub mod i18n;

pub use zeste_api::action_is;
/// The derives (see the `zeste-macros` crate) and, under the same names, the
/// traits they implement: `use zeste::FilterSet` brings both, as with serde.
pub use zeste_api::export::Export;
pub use zeste_api::openapi::JsonSchema;
pub use zeste_api::{FilterSet, Input, Parameters, Resource, Serializer, View};
/// The derive of a type's JSON paths, and the trait it implements.
pub use zeste_macros::JsonPaths;
/// `#[zeste::test]`: a test on PostgreSQL, given its database, the
/// application and a client ([`testing`]). Needs the feature `testing`.
pub use zeste_macros::test;
pub use zeste_macros::{
    EnumType, Export, FilterSet, Input, JsonSchema, Languages, Levels, Model, ParamValue,
    Parameters, Relation, Resource, Row, Serializer, SseEvents, TextChoices, View, actions,
    endpoint, field_group, i18n, input, json, relations, serializer, sql_function, table_key,
    with_fields,
};
/// A PostgreSQL enumerated type's values: the derive and its trait.
pub use zeste_query::EnumType;
pub use zeste_query::JsonPaths;
/// Permission levels: the derive and the trait share the name, as
/// `TextChoices`.
pub use zeste_query::Levels;
pub use zeste_query::TextChoices;
pub use zeste_query::{Model, Unscoped};

/// The schema of the models: its description, the DDL that creates it, and
/// the comparison with an existing database (`Db::check_schema`).
pub mod schema {
    #[cfg(feature = "postgres")]
    pub use zeste_db::schema::{Care, Change, Difference, ddl, migration};
    pub use zeste_query::lint::{Problem, lint};
    pub use zeste_query::{
        CheckDef, ColumnDef, Declared, IndexDef, LinkTable, OnDelete, Reference, Relation, Schema,
        Table, UniqueDef, VectorIndexDef,
    };
}

/// Migrations: each domain's schema, change after change. See the book's
/// "Migrations".
#[cfg(feature = "postgres")]
pub use zeste_db::migrations;

#[cfg(feature = "behaviours")]
pub mod behaviours;
#[cfg(not(feature = "behaviours"))]
#[path = "behaviours_off.rs"]
pub mod behaviours;
#[cfg(feature = "cli")]
pub mod cli;
#[cfg(feature = "xlsx")]
pub mod export;
#[cfg(feature = "health")]
pub mod health;

#[cfg(feature = "postgres")]
pub mod testing;

/// Everything a models or filters module imports in one go.
pub mod prelude {
    pub use zeste_api::grants::GrantLevels;
    /// `as_geometry()`: a geography (a polygon, a multipolygon…) read as
    /// any geometry.
    #[cfg(feature = "postgres")]
    pub use zeste_db::geo::GeometryExt;
    #[cfg(feature = "postgres")]
    pub use zeste_db::{Cluster, Db, FromRow, Id, Position, Row, Tx};
    /// The derive of a PostgreSQL enumerated type's values, and its trait.
    pub use zeste_macros::EnumType;
    /// Permissions per object: the derive of levels and their trait, a
    /// set of them, a model whose objects have grants (`granted`).
    pub use zeste_macros::Levels;
    /// The derive; the trait of the same name comes from `zeste_query`.
    pub use zeste_macros::Model;
    /// The derive of a struct read as a query's rows (beside the type
    /// `Row`, a row as the database gives it).
    pub use zeste_macros::Row;
    /// The derive of a column's choices, and its trait: `.value()` and
    /// `.label()` are there without another import, as Django's.
    pub use zeste_macros::TextChoices;
    pub use zeste_query::EnumType;
    /// A JSON column's type: `Json` (any JSON, `pub data: Json`) or
    /// `Json<T>` (a type of the application, `pub stats: Json<Stats>`).
    pub use zeste_query::Json;
    pub use zeste_query::TextChoices;
    /// The value of a query's parameter: `query_sql(.., &[SqlValue::Int(3)])`.
    pub use zeste_query::Value as SqlValue;
    pub use zeste_query::{
        Aggregate, Cond, Conflicts, Cte, CteRef, Delete, Extra, Hop, HopKind, Insert, Many, Model,
        NotNull, Null, Nullity, Path, Prefix, Query, Related, Select, Single, Sql, Tree, Typed,
        Union, Update,
    };
    pub use zeste_query::{HasGrants, LevelSet, Levels};
}

/// The name of an action of a resource or a view, checked when the code
/// compiles (as a rule's names are), for the tests' client:
/// `client.action(zeste::action!(JourneyResource, "delay"))`.
#[cfg(feature = "testing")]
#[macro_export]
macro_rules! action {
    ($host:ty, $name:literal $(,)?) => {{
        const _: () = ::core::assert!(
            $crate::api::parameters::one_of(<$host>::__ZESTE_ACTIONS, $name),
            ::core::concat!(
                "`",
                $name,
                "` is not an action of `",
                ::core::stringify!($host),
                "` (its operations, its `#[actions]`, its behaviours' actions)"
            )
        );
        $crate::testing::ActionName::<$host>::new($name)
    }};
}

/// `#[zeste::test]` needs zeste's feature `testing`: said in words when it
/// is not on.
#[doc(hidden)]
#[cfg(feature = "testing")]
#[macro_export]
macro_rules! __testing_on {
    () => {};
}

#[doc(hidden)]
#[cfg(not(feature = "testing"))]
#[macro_export]
macro_rules! __testing_on {
    () => {
        ::core::compile_error!(
            "#[zeste::test] needs zeste's feature `testing`: in [dev-dependencies], \
             zeste = { workspace = true, features = [\"testing\"] }"
        );
    };
}

/// What the code emitted by the derives refers to. Not for direct use.
#[doc(hidden)]
pub mod __private {
    /// Reading the query string by name: zeste's crates only (see
    /// `zeste::api::params`).
    pub use zeste_api::dates::rfc3339;
    pub use zeste_api::params::{RawParams, raw_parser};
    pub use zeste_api::serde;
    pub use zeste_api::serde_json;
    pub use zeste_macros::splice;
    pub use zeste_macros::with_columns;
}
