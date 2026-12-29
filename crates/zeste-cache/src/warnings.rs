//! What `zeste check` says of the cache without refusing it: a resource
//! whose answers are shared (`cache_by` groups, mode, everyone, a key of
//! the application's) though its objects have grants, given per user.
//! The rows such a list answers usually depend on the reader; the writer
//! may know better (a key that holds what they depend on), so it is a
//! warning, which the resource's `cache_by_checked = true` (or
//! [`Config::checked`](super::Config::checked)) silences.

use std::collections::HashSet;

use super::Cache;
use zeste::api::Application;
use zeste::query::Declared;

impl Cache {
    /// The warnings of `app`: see the [module](self).
    pub(super) fn warnings(&self, app: &Application) -> Vec<String> {
        let granted: HashSet<&str> = app
            .schema()
            .iter()
            .flat_map(|table| table.declared.iter())
            .filter_map(|declared| match declared {
                Declared::Grants { target } => Some(*target),
                _ => None,
            })
            .collect();
        let mut out = Vec::new();
        for mounted in app.mounted() {
            let served = &mounted.served;
            let Some(config) = self.config_of_served(served.as_ref()) else {
                continue;
            };
            let by = config.by;
            if by.is_shared() && !config.checked && granted.contains(served.table()) {
                out.push(format!(
                    "/{}: its answers are kept by {}, but its objects are granted per user \
                     (`grants(..)`): is the answer the same for every user who shares it?",
                    served.path(),
                    by.name()
                ));
            }
        }
        out
    }
}
