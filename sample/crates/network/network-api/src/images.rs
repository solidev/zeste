//! The images resource: the lines' logos and galleries.

use network_models::Image;
use zeste::Resource;
use zeste::images::{Dimensions, Picture};

/// An image as it goes out.
#[zeste::serializer(model = Image, fields = all, mandatory(id))]
pub struct ImageOut;

/// What a client sends: the file (in a form, or in JSON as
/// `{name, type, content}`), a title, credits. The size is not sent: it is
/// read. The file is stored in the folder `images`.
#[zeste::input(model = Image, fields(file, title, credits))]
pub struct ImageIn {
    #[input(folder = "images")]
    pub file: _,
}

/// What changes of an image through a line's `update_image` and
/// `update_logo`: its title and credits, not its file.
#[zeste::input(model = Image, fields(title, credits))]
pub struct ImageChanges;

/// The columns `Dimensions` reads and writes.
pub struct ImageFile;

impl Picture for ImageFile {
    const FILE: &'static str = "file";
    const WIDTH: &'static str = "width";
    const HEIGHT: &'static str = "height";
    const TYPE: &'static str = "mimetype";
}

/// Everyone sees the images; the staff sends and changes them, also
/// through the lines' actions.
#[derive(Resource)]
#[resource(
    model = Image,
    path = "images",
    out = ImageOut,
    input = ImageIn,
    delete,
    behaviours(Dimensions<ImageFile>)
)]
#[rule(superuser)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve))]
#[ordering(by(id, title), default("id"))]
pub struct ImageResource;
