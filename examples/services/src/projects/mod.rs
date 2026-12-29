//! The projects, `/projects`: scans sent, indexed by a job whose progress
//! is pushed to the browser, the index downloaded.

mod files;
mod index;
mod indexing;
mod model;
mod progress;
mod scans;
mod views;

pub use index::IndexScans;
pub use model::{Project, ProjectColumn, ProjectId};
pub use progress::{Progress, ProjectEvent, topic};
pub use views::{ProjectIn, ProjectOut, ProjectResource};

use zeste::schema::Table;

/// The table of the projects.
pub fn schema() -> Vec<Table> {
    vec![Table::of::<Project>()]
}
