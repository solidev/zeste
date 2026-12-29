//! {domain}: the models.

/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {{
    vec![]
}}

/// The migrations of this domain: its tables, change after change.
pub fn migrations() -> zeste::migrations::Domain {{
    zeste::migrations::domain!({domain:?}, schema())
}}
