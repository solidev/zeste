//! Image: the table `network_image`.

use zeste::prelude::*;

/// An image of the network: a line's logo, or one of its gallery. Its
/// width, height and type are read from the file when it is sent.
#[derive(Debug, Clone, Model)]
#[model(table = "network_image")]
pub struct Image {
    pub id: ImageId,
    /// Its key in the storage.
    #[column(max_length = 500)]
    pub file: zeste::db::types::File,
    pub width: Option<i32>,
    pub height: Option<i32>,
    #[column(max_length = 30)]
    pub mimetype: Option<String>,
    #[column(max_length = 200, db_default = "''")]
    pub title: String,
    #[column(max_length = 500, db_default = "''")]
    pub credits: String,
}
