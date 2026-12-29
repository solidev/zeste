//! [`Visits`]: the plugin. Its settings, then what it adds to the
//! application when installed: a resource option, its domain, a service,
//! a hook around every call, a route, a command, a problem `zeste check`
//! says, what it changes of a test's state.

use std::any::TypeId;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use zeste::api::plugin::OptionKind;
use zeste::api::{Answer, Around, BoxFuture, Call, CommandInput, Host, Next, Plugin, Route, Setup};
use zeste::prelude::*;

use crate::{Money, Visit, migrations};

// ANCHOR: settings
/// The plugin, and its settings: built by the application, given to
/// `.with(..)`.
#[derive(Clone, Default)]
pub struct Visits {
    /// The resources (or views) whose calls are not kept.
    skipped: Vec<TypeId>,
}

impl Visits {
    /// Every call kept, but those the settings skip.
    pub fn new() -> Visits {
        Visits::default()
    }

    /// The calls of `R` not kept: a resource or a view (`Host`), else the
    /// code does not compile.
    pub fn skip<R: Host>(mut self) -> Visits {
        self.skipped.push(TypeId::of::<R>());
        self
    }
}
// ANCHOR_END: settings

// ANCHOR: service
/// How many calls were kept since the start: a service the plugin gives
/// the application, read by its route and by a test (`t.visits()`).
#[derive(Clone, Default)]
pub(crate) struct Count(pub(crate) Arc<AtomicU64>);
// ANCHOR_END: service

// ANCHOR: install
impl Plugin for Visits {
    fn install(self, setup: &mut Setup<'_>) {
        // `#[resource(options(visits = false))]`: what `zeste check` holds
        // the resources' options to (an unknown name, a wrong kind).
        setup.option(
            "visits",
            OptionKind::Bool,
            "whether the calls are kept (true by default)",
        );
        // Its table, migrated with the application's.
        setup.models(migrations());
        let count = Count::default();
        setup.service(count.clone());
        setup.around(Keep {
            visits: self,
            count: count.clone(),
        });
        setup.route(Route::get("/visits/count", move |_| {
            let count = count.clone();
            async move { text(count.0.load(Ordering::Relaxed).to_string()) }
        }));
        setup.command("visits-prune", "delete the kept visits", prune);
        // In a test, a count of its own: tests do not see each other's.
        setup.on_test(|state| state.services.insert(Count::default()));
    }
}
// ANCHOR_END: install

// ANCHOR: hook
/// The hook around every call: the resource answers, then the call is
/// kept, unless its resource is skipped.
struct Keep {
    visits: Visits,
    count: Count,
}

impl Around for Keep {
    fn around<'a>(&'a self, call: &'a Call<'a>, next: Next<'a>) -> BoxFuture<'a, Answer> {
        Box::pin(async move {
            let answer = next.run(call).await;
            if self.kept(call) {
                self.keep(call).await;
            }
            answer
        })
    }
}

impl Keep {
    /// The application's setting first, then the resource's option.
    fn kept(&self, call: &Call<'_>) -> bool {
        let skipped = self.visits.skipped.contains(&call.served.type_id());
        let option = call.option("visits").and_then(|v| v.as_bool());
        !skipped && option.unwrap_or(true)
    }

    /// Counts the call, and writes its row (a failure is logged: a call
    /// is not refused for its visit).
    async fn keep(&self, call: &Call<'_>) {
        // The test's count when there is one (`on_test`), else the
        // plugin's own.
        let count = call.state.services.get::<Count>().unwrap_or(&self.count);
        count.0.fetch_add(1, Ordering::Relaxed);
        let insert = Insert::<Visit>::new()
            .value(Visit::path(), call.request.path.clone())
            .value(Visit::spent(), Money(0));
        if let Err(error) = call.state.db.insert(&insert).await {
            tracing::warn!(target: "visits", %error, "a visit not kept");
        }
    }
}
// ANCHOR_END: hook

/// A plain answer.
fn text(body: String) -> Answer {
    let mut answer = Answer::new(200);
    answer.set_header("content-type", "text/plain; charset=utf-8");
    answer.body = body.into_bytes();
    answer
}

// ANCHOR: command
/// `visits-prune`: deletes every kept visit.
async fn prune(cmd: CommandInput) -> Result<(), zeste::api::CommandError> {
    let db = cmd.db()?;
    let deleted = db.delete(&Delete::<Visit>::new()).await?;
    println!("{deleted} visits deleted");
    Ok(())
}
// ANCHOR_END: command
