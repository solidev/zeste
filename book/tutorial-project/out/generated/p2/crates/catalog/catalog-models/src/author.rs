//! Author: the table `catalog_author`.

use zeste::prelude::*;

/// An author.
#[derive(Debug, Clone, Model)]
#[model(table = "catalog_author")]
pub struct Author {
    pub id: AuthorId,
    pub name: String,
    // zeste: syntax reminder, delete when done ----------------------------
    // #[column(max_length = 100, unique)]          pub code: String,
    // #[column(max_length = 10, db_default = "'open'")]   pub status: Status,
    //     with #[derive(TextChoices)] enum Status { #[choice("open", "Open")] Open, … }
    // #[fk(Other, on_delete = cascade)]            pub other_id: OtherId,
    //     with use crate::{Other, OtherId}; for a model of this crate
    // #[fk(table = "other_table", on_delete = set_null)]   a key to a domain above
    //                                              pub other_id: Option<zeste::table_key!("other_table")>,
    // on the struct: #[index(on(a, b))]  #[unique(on(a, b))]  #[check(name = "…", sql = "…")]
    // ---------------------------------------------------------------------
}
