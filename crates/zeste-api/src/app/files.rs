//! What `zeste check` says of the actions that answer files: one that
//! answers a stored file (`Download::stored`) wants a storage installed.

use super::Application;
use crate::files::FilesService;

impl Application {
    /// The actions whose function names `Download::stored`, in an
    /// application without a storage (no plugin gives the
    /// [`Files`](crate::files::Files) service): each would answer a 500.
    /// What `check` reports.
    pub fn file_problems(&self) -> Vec<String> {
        if self.plugins.services.get::<FilesService>().is_some() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for mounted in self.mounted() {
            let served = &mounted.served;
            for action in served.actions() {
                if action.transfer.file.is_some_and(|file| file.stored) {
                    out.push(format!(
                        "/{}: the action `{}` answers a stored file (`Download::stored`), and \
                         the application has no storage: install one \
                         (`.with(zeste::storage::Storage::from_env()?)`, zeste's feature `storage`)",
                        served.path(),
                        action.name
                    ));
                }
            }
        }
        out
    }
}
