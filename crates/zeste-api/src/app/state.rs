//! [`Application::state`](super::Application::state): the [`AppState`]
//! every request is served with, built once when the application starts
//! (its databases observed, its services, the OpenAPI documents to build,
//! the throttle's counters); what `zeste check` says is logged there too.

use std::sync::Arc;

use zeste_db::Db;

use super::{Application, OpenApi};
use crate::auth::AppState;
use crate::databases::Databases;

impl Application {
    /// What the resources share between requests: one database, how users
    /// sign in, and the tables.
    pub fn state(&self, db: Db) -> AppState {
        self.state_with(Databases::new(db))
    }

    /// The same, with several databases or replicas.
    ///
    /// The plugins' observers are given to every server of every database.
    pub fn state_with(&self, databases: Databases) -> AppState {
        // What `check` reports, said where it runs too.
        for problem in self.option_problems() {
            tracing::warn!(target: "zeste::check", "{problem}");
        }
        for problem in self.route_problems() {
            tracing::error!(target: "zeste::check", "{problem}");
        }
        for problem in self.plugin_problems() {
            tracing::error!(target: "zeste::check", "{problem}");
        }
        for problem in self.throttle_problems() {
            tracing::error!(target: "zeste::check", "{problem}");
        }
        // The settings: read here, where the environment is the one the
        // application runs in.
        for problem in self.setting_problems() {
            tracing::error!(target: "zeste::check", "{problem}");
        }
        for problem in self.unread_settings() {
            tracing::warn!(target: "zeste::check", "{problem}");
        }
        // What no check can see before: the databases are given here.
        for problem in databases.missing(&self.schema()) {
            tracing::error!(target: "zeste::check", "{problem}");
        }
        for (_, cluster) in databases.clusters() {
            for db in cluster.servers() {
                for observer in &self.plugins.observers {
                    db.observe(observer.clone());
                }
                db.set_uuid_keys(self.uuid_keys);
            }
        }
        let mut state =
            AppState::shared(databases, self.authenticator()).with_tables(self.tables());
        state.services = self.plugins.services.clone();
        state.services.insert(crate::plugin::HealthChecks(
            self.plugins.checks.clone().into(),
        ));
        state
            .services
            .insert(crate::export::Formats(self.plugins.formats.clone().into()));
        state.services.insert(OpenApi::of(self));
        state.services.insert(self.paging);
        state.services.insert(self.trailing_slash);
        // The application's, and the environment's (`zeste check` says
        // a value that does not parse).
        let mut proxies = self.trusted_proxies.clone();
        proxies.extend(crate::Proxy::from_env().unwrap_or_default());
        state
            .services
            .insert(crate::throttle::TrustedProxies(proxies.into()));
        // The throttle counts in the cache's store when there is one
        // (shared by every process through Redis), in its own otherwise:
        // one per state, as a process has one.
        let counters = match state.services.get::<crate::throttle::SharedCounters>() {
            Some(shared) => shared.0.clone(),
            None => Arc::new(crate::throttle::MemoryCounters::new()),
        };
        state
            .services
            .insert(crate::throttle::Throttling::new(&self.throttle, counters));
        state.around = self.plugins.around.clone().into();
        state
    }
}
