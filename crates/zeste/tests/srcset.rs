//! An image in a page, with its resized copies: `Storage::srcset`, and
//! what a template writes of it.
#![cfg(all(feature = "images", feature = "pages"))]

use askama::Template;
use zeste::images::Sizes;
use zeste::storage::{Srcset, Storage};

/// A storage in a folder of its own, served at `/media`.
fn storage(name: &str) -> Storage {
    let dir = std::env::temp_dir().join(format!("zeste-srcset-{name}-{}", std::process::id()));
    let storage = Storage::local(&dir).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    storage
}

#[derive(Template)]
#[template(
    source = r#"<img {{ photo.attributes("(max-width: 40rem) 100vw, \"x\"") }} alt="">"#,
    ext = "html"
)]
struct Photo {
    photo: Srcset,
}

#[test]
fn a_template_writes_the_image_and_its_copies() {
    let storage = storage("copies").serve("/media").sizes(Sizes::new());
    let photo = storage.srcset("s/a&b, c.jpg", (400, 300)).unwrap();
    assert_eq!(photo.src(), "/media/s/a&b, c.jpg");
    assert_eq!(photo.size(), Some((400, 300)));
    assert_eq!(
        Photo { photo }.render().unwrap(),
        "<img src=\"/media/s/a&amp;b, c.jpg\" \
         srcset=\"/media/s/a&amp;b%2C%20c--resize_160.webp 160w, \
         /media/s/a&amp;b%2C%20c--resize_320.webp 320w, \
         /media/s/a&amp;b%2C%20c.jpg 400w\" \
         sizes=\"(max-width: 40rem) 100vw, &quot;x&quot;\" width=\"400\" height=\"300\" alt=\"\">"
    );
}

#[test]
fn the_image_alone() {
    let html = |storage: &Storage, key: &str, size| {
        let photo = storage.srcset(key, size).unwrap();
        photo.attributes("100vw").to_string()
    };
    let with = storage("alone").serve("/media").sizes(Sizes::new());
    // It moves; its size is not known; the storage makes no copy.
    let gif = html(&with, "a.gif", (900, 600));
    assert_eq!(gif, r#"src="/media/a.gif" width="900" height="600""#);
    assert_eq!(html(&with, "a.jpg", (0, 0)), r#"src="/media/a.jpg""#);
    let without = storage("without").base_url("https://files.example.org/m");
    assert_eq!(
        html(&without, "a.jpg", (900, 600)),
        r#"src="https://files.example.org/m/a.jpg" width="900" height="600""#
    );
}

#[test]
fn a_private_file_has_no_address() {
    let storage = storage("private").serve("/media").private("scans");
    assert_eq!(storage.srcset("scans/a.jpg", (900, 600)), None);
}
