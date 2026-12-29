//! The compile errors of `#[zeste::test]` ([`crate::testing`]), as
//! doctests: a baseline that compiles, then each mistake, which must not.
//! Hidden from the documentation; `tests/errors.rs` holds each to its
//! `// error:` comment.
//!
//! The baseline: a test in a transaction, one in a schema of its own, the
//! application given.
//!
//! ```
//! # use zeste::testing::Test;
//! #[zeste::test(app = zeste::Application::new("Library", "1"))]
//! async fn lists_the_books(t: Test) {
//!     t.client().get("/books").await.assert_status(404);
//! }
//!
//! #[zeste::test(schema, app = zeste::Application::new("Library", "1"))]
//! async fn commits(t: Test) -> Result<(), String> {
//!     let _ = t.db.in_transaction();
//!     Ok(())
//! }
//! ```
//!
//! A test that is not `async`:
//!
//! ```compile_fail
//! # use zeste::testing::Test;
//! #[zeste::test(app = zeste::Application::new("Library", "1"))]
//! fn lists_the_books(t: Test) {}
//! // error: a `#[zeste::test]` is an `async fn`: `async fn name(t: zeste::testing::Test)`
//! ```
//!
//! A test without its argument:
//!
//! ```compile_fail
//! # use zeste::testing::Test;
//! #[zeste::test(app = zeste::Application::new("Library", "1"))]
//! async fn lists_the_books() {}
//! // error: a `#[zeste::test]` takes one argument, the test: `t: zeste::testing::Test`
//! ```
//!
//! Two arguments:
//!
//! ```compile_fail
//! # use zeste::testing::Test;
//! #[zeste::test(app = zeste::Application::new("Library", "1"))]
//! async fn lists_the_books(t: Test, db: zeste::prelude::Db) {}
//! // error: a `#[zeste::test]` takes one argument, the test: `t: zeste::testing::Test`
//! ```
//!
//! A key it does not read:
//!
//! ```compile_fail
//! # use zeste::testing::Test;
//! #[zeste::test(transaction = false)]
//! async fn lists_the_books(t: Test) {}
//! // error: unknown key: expected `schema`, `app = …`, `seed = "file.sql"` or `sql = "file.sql"`
//! ```
//!
//! `schema` with a value:
//!
//! ```compile_fail
//! # use zeste::testing::Test;
//! #[zeste::test(schema = true)]
//! async fn lists_the_books(t: Test) {}
//! // error: `schema` takes no value: `#[zeste::test(schema)]` gives the test a schema of its own
//! ```
//!
//! A fixture that is not a file's path:
//!
//! ```compile_fail
//! # use zeste::testing::Test;
//! const STATIONS: &str = "INSERT INTO station …";
//! #[zeste::test(sql = STATIONS)]
//! async fn lists_the_books(t: Test) {}
//! // error: `sql` is the path of an SQL file, from the test's file: `sql = "fixtures/stations.sql"`
//! ```
//!
//! The application given twice:
//!
//! ```compile_fail
//! # use zeste::testing::Test;
//! #[zeste::test(app = zeste::Application::new("A", "1"), app = zeste::Application::new("B", "1"))]
//! async fn lists_the_books(t: Test) {}
//! // error: `app` is given twice
//! ```
//!
//! A generic test:
//!
//! ```compile_fail
//! # use zeste::testing::Test;
//! #[zeste::test(app = zeste::Application::new("Library", "1"))]
//! async fn lists_the_books<T>(t: Test) {}
//! // error: a `#[zeste::test]` has no generic parameters
//! ```
//!
//! An action the host does not have (`zeste::action!`):
//!
//! ```compile_fail
//! # use zeste::prelude::*;
//! # use zeste::{Resource, Serializer};
//! # #[derive(Debug, Clone, Model)]
//! # #[model(table = "book")]
//! # pub struct Book { pub id: i64, pub title: String }
//! # #[derive(Debug, Clone, Serializer)]
//! # #[serializer(model = Book)]
//! # pub struct BookOut { pub id: Option<i64> }
//! #[derive(Resource)]
//! #[resource(model = Book, path = "books", out = BookOut)]
//! #[rule(anyone)]
//! pub struct BookResource;
//!
//! let lend = zeste::action!(BookResource, "lend");
//! // error: `lend` is not an action of `BookResource` (its operations, its `#[actions]`, its behaviours' actions)
//! ```
