//! {domain}: the models, written by `zeste inspect` from the database.

{modules}
{uses}
/// The tables of this domain.
pub fn schema() -> Vec<zeste::schema::Table> {{
    use zeste::schema::Table;
    vec![
{tables}    ]
}}

/// The migrations of this domain: its tables, change after change.
pub fn migrations() -> zeste::migrations::Domain {{
    zeste::migrations::domain!({domain:?}, schema()){calls}
}}
