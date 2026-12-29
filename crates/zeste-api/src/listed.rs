//! Routes a plugin answers beside zeste's own, said so that `zeste routes`
//! shows them: a site's pages, which its fallback serves, are routes the
//! router does not know.

use std::sync::Arc;

use crate::Application;
use crate::plugin::Setup;

/// A route a plugin serves, as `zeste routes` prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedRoute {
    /// `GET`, `POST`.
    pub method: &'static str,
    /// Its path, its segments as `{name}`: `/pain/{slug}`.
    pub path: String,
    /// What serves it: `the page bread`, `kept 600 s`.
    pub by: String,
}

/// What a plugin lists ([`Setup::listed`]).
pub(crate) type ListedFn = Arc<dyn Fn() -> Vec<ListedRoute> + Send + Sync>;

impl Setup<'_> {
    /// Routes the plugin serves that no table of zeste's holds (its
    /// fallback's: a site's pages), each with its title: what `zeste
    /// routes` prints under `title`, after the application's routes.
    pub fn listed(
        &mut self,
        title: &str,
        routes: impl Fn() -> Vec<ListedRoute> + Send + Sync + 'static,
    ) -> &mut Self {
        self.app
            .plugins
            .listed
            .push((title.to_owned(), Arc::new(routes)));
        self
    }
}

impl Application {
    /// The routes the plugins listed ([`Setup::listed`]), by title, in
    /// the order the plugins were installed.
    pub fn listed_routes(&self) -> Vec<(String, Vec<ListedRoute>)> {
        self.plugins
            .listed
            .iter()
            .map(|(title, routes)| (title.clone(), routes()))
            .collect()
    }
}
