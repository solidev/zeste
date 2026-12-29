//! `#[zeste::test]`'s test: a database (a transaction rolled back, or a
//! schema of its own), the application, a client, users, what a test reads.
//!
//! [`Test`] and what it reads here (the statements counted; a plugin's
//! own, the mail or the jobs, through a trait of its crate); apart:
//!
//! - `users.rs`: the users it creates ([`Test::user`]);
//! - `command.rs`: a plugin's command run in it ([`Test::command`]);
//! - `run.rs`: what `#[zeste::test]` calls to run it and give it its
//!   database (a shared schema, or one of its own).

mod command;
mod run;
mod users;

pub use command::CommandBuilder;
pub use run::{__pinned, __run, __schema};
pub use users::{User, UserBuilder};

use std::future::{Future, IntoFuture};
use std::sync::{Arc, Mutex};

use zeste_api::{AppState, Application};
use zeste_db::Db;
use zeste_db::locks::Held as _;
use zeste_db::observe::{Observe, Statement};

use super::client::Client;
use super::openapi::Checker;

/// What a test is given (`#[zeste::test] async fn name(t: Test)`): its
/// database, the application, and what reads and writes through them.
///
/// ```ignore
/// # // from: examples/api/tests/api.rs#test
/// #[zeste::test(app = api::app(), seed = "../seed.sql")]
/// async fn a_member_books_a_seat(t: Test) {
///     let alice = t.user("alice").await;
///     let client = t.client().as_user(&alice);
///     let seat = json!({ "journey": 1, "seat": 12 });
///     let booked = client.post("/reservations").json(&seat).await;
///     booked.assert_status(201);
///     // Booked already.
///     let again = client.post("/reservations").json(&seat).await;
///     again.assert_status(400);
/// }
/// ```
pub struct Test {
    /// The test's database: a transaction rolled back at the end (by
    /// default), or a schema of its own (`#[zeste::test(schema)]`).
    pub db: Db,
    /// The application tested.
    pub app: Application,
    state: AppState,
    checker: Arc<Checker>,
    counter: Arc<Counter>,
    /// The schema of its own of a `#[zeste::test(schema)]` test.
    schema: Option<String>,
}

/// Records the statements while a test counts them.
#[derive(Default)]
struct Counter {
    recording: Mutex<Option<Vec<String>>>,
}

impl Observe for Counter {
    fn statement(&self, statement: &Statement<'_>) {
        // The audit log's entry: written in the call in a test's
        // transaction, by a task of its own on a server. Not the call's.
        if statement.table == Some("zeste_audit") {
            return;
        }
        if let Some(statements) = self.recording.held().as_mut() {
            statements.push(statement.sql.to_owned());
        }
    }
}

impl Test {
    /// A test of `app` on `db`: what `#[zeste::test]` gives, for a test
    /// written without it. What the plugins change of a test's state
    /// (`Setup::on_test`: a mailer that sends to a memory the test reads)
    /// is done here.
    pub fn new(app: Application, db: Db) -> Test {
        let counter = Arc::new(Counter::default());
        db.observe(counter.clone());
        let mut state = app.state(db.clone());
        // Throttling is off in a test unless it asks (`t.throttle(true)`):
        // tests do not refuse each other.
        if let Some(throttling) = state.throttling() {
            throttling.set_on(false);
        }
        for hook in app.test_hooks() {
            hook(&mut state);
        }
        Test {
            db,
            app,
            state,
            checker: Arc::default(),
            counter,
            schema: None,
        }
    }

    /// The name of the test's own schema, for a `#[zeste::test(schema)]`
    /// test (`None` in a rolled-back transaction): to connect to it again,
    /// as a second database or a replica would (`Db::connect_with_schema`).
    pub fn schema(&self) -> Option<&str> {
        self.schema.as_deref()
    }

    /// The state requests are served with: the application's, on the
    /// test's database.
    pub fn state(&self) -> &AppState {
        &self.state
    }

    /// Turns the application's throttling on (or off again): off in a
    /// test unless it asks, so that its requests are not refused by the
    /// rates the application sets. The counters are the test's own,
    /// unless the application counts in a cache it shares (Redis). zeste-auth's
    /// limits on attempts are counted either way.
    pub fn throttle(&self, on: bool) -> &Test {
        if let Some(throttling) = self.state.throttling() {
            throttling.set_on(on);
        }
        self
    }

    /// An anonymous client of the application, on the test's database.
    pub fn client(&self) -> Client {
        Client::with_state(&self.app, self.state.clone()).with_checker(self.checker.clone())
    }

    /// Runs SQL in the test's database (a fixture written in the test).
    #[track_caller]
    pub fn sql(&self, sql: &str) -> impl Future<Output = ()> + '_ {
        let caller = std::panic::Location::caller();
        let sql = sql.to_owned();
        async move {
            if let Err(error) = self.db.batch_execute(&sql).await {
                panic!("SQL of the test ({caller}): {error}");
            }
        }
    }

    /// The SQL statements `future` ran (Django's `assertNumQueries`): the
    /// answer of a list without N+1 is a fixed number of them. The audit
    /// log's entries are not counted: a server writes them apart.
    ///
    /// ```ignore
    /// # // from: examples/api/tests/api.rs#queries
    /// let listed = t
    ///     .queries(client.get("/stations?include=region_details"))
    ///     .await;
    /// // The count, the page, the regions of the whole page.
    /// listed.assert_count(3);
    /// listed.value.assert_status(200);
    /// ```
    pub async fn queries<T>(&self, future: impl IntoFuture<Output = T>) -> Queries<T> {
        *self.counter.recording.held() = Some(Vec::new());
        let value = future.into_future().await;
        let statements = self.counter.recording.held().take().unwrap_or_default();
        Queries { value, statements }
    }
}

/// What [`Test::queries`] counted, and what the future gave.
#[derive(Debug)]
pub struct Queries<T> {
    /// What the future gave.
    pub value: T,
    /// The SQL of each statement, in order.
    pub statements: Vec<String>,
}

impl<T> Queries<T> {
    /// How many statements ran.
    pub fn count(&self) -> usize {
        self.statements.len()
    }

    /// Fails the test, with the statements, unless there were `count`.
    #[track_caller]
    pub fn assert_count(&self, count: usize) -> &T {
        assert!(
            self.statements.len() == count,
            "{} SQL statements, not {count}:\n{}",
            self.statements.len(),
            self.statements
                .iter()
                .enumerate()
                .map(|(i, sql)| format!("{}. {sql}", i + 1))
                .collect::<Vec<_>>()
                .join("\n")
        );
        &self.value
    }
}
