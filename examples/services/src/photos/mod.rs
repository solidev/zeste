//! The lab's photos, `/photos`: an image column, its width and height
//! read from the file, its resized copies made by the storage.

use zeste::Resource;
use zeste::images::Image;
use zeste::prelude::*;
use zeste::schema::Table;

// ANCHOR: image
/// A photo: its `image`, `image_width` and `image_height`.
#[zeste::with_fields(zeste::images::image)]
#[derive(Debug, Clone, Model)]
#[model(table = "lab_photo")]
pub struct Photo {
    pub id: PhotoId,
    #[column(max_length = 200)]
    pub title: String,
}

/// A photo as it goes out.
#[zeste::serializer(model = Photo, fields = all, mandatory(id))]
pub struct PhotoOut;

/// What is sent: a title, a file.
#[zeste::input(model = Photo, fields(title, image))]
pub struct PhotoIn;

/// Everyone sees the photos; the staff sends them.
#[derive(Resource)]
#[resource(model = Photo, path = "photos", out = PhotoOut, input = PhotoIn,
           behaviours(Image))]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve))]
#[ordering(by(id), default("-id"))]
pub struct PhotoResource;
// ANCHOR_END: image

/// The table of the photos.
pub fn schema() -> Vec<Table> {
    vec![Table::of::<Photo>()]
}
