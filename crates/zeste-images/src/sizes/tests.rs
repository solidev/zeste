use std::io::Cursor;

use image::{DynamicImage, Rgba, RgbaImage};

use super::name::color;
use super::*;

#[test]
fn copies_by_their_names() {
    let asked = parse("stations/2c/03a1/gare--cover_256.webp").unwrap();
    assert_eq!(asked.folder, "stations/2c/03a1");
    assert_eq!(asked.stem, "gare");
    assert_eq!(asked.operations, vec![Operation::Cover(256, 256)]);
    assert_eq!(asked.kind, Kind::Webp);

    let asked = parse("a--b--contain_354_236_white--resize_100.jpg").unwrap();
    assert_eq!(asked.folder, "");
    assert_eq!(asked.stem, "a--b");
    assert_eq!(
        asked.operations,
        vec![
            Operation::Contain(354, 236, [255, 255, 255, 255]),
            Operation::Resize(100, 0)
        ]
    );
    assert_eq!(
        parse("x--contain_48.png").unwrap().operations,
        vec![Operation::Contain(48, 48, [0, 0, 0, 0])]
    );
    // Not a copy: no operation, an unknown one, a type not written.
    assert!(parse("ab/cd/plan.png").is_none());
    assert!(parse("ab/cd/plan--blur_3.png").is_none());
    assert!(parse("ab/cd/plan--resize_10.gif").is_none());
    assert!(parse("--resize_10.png").is_none());
    assert_eq!(color("f80"), Some([255, 136, 0, 255]));
    assert_eq!(color("ff880080"), Some([255, 136, 0, 128]));
    assert_eq!(color("nope"), None);
}

#[test]
fn sizes_allowed() {
    let sizes = Sizes::new().only(&[48, 256]);
    assert!(sizes.allowed(&parse("a--cover_256.webp").unwrap()));
    assert!(sizes.allowed(&parse("a--resize_48.webp").unwrap()));
    assert!(!sizes.allowed(&parse("a--cover_100.webp").unwrap()));
    assert!(!Sizes::new().allowed(&parse("a--resize_5000.webp").unwrap()));
}

fn png(width: u32, height: u32) -> Vec<u8> {
    let image = RgbaImage::from_pixel(width, height, Rgba([200, 10, 10, 255]));
    let mut out = Vec::new();
    DynamicImage::ImageRgba8(image)
        .write_to(&mut Cursor::new(&mut out), ImageFormat::Png)
        .unwrap();
    out
}

#[test]
fn made_to_size() {
    let source = png(400, 200);
    let info = super::super::probe(&source).unwrap();
    assert_eq!(
        (info.width, info.height, info.mime),
        (400, 200, "image/png")
    );
    let size = |ops: &[Operation], kind| {
        let made = make(&source, ops, kind, 70.0).unwrap();
        let info = super::super::probe(&made).unwrap();
        (info.width, info.height, info.mime)
    };
    assert_eq!(
        size(&[Operation::Resize(100, 0)], Kind::Webp),
        (100, 50, "image/webp")
    );
    assert_eq!(
        size(&[Operation::Resize(0, 100)], Kind::Png),
        (200, 100, "image/png")
    );
    // One side asked is that side, whatever the rounding of the other.
    let odd = png(1001, 667);
    let made = make(&odd, &[Operation::Resize(767, 0)], Kind::Png, 70.0).unwrap();
    let info = super::super::probe(&made).unwrap();
    assert_eq!((info.width, info.height), (767, 511));
    assert_eq!(
        size(&[Operation::Contain(64, 64, [0; 4])], Kind::Png),
        (64, 64, "image/png")
    );
    assert_eq!(
        size(&[Operation::Cover(50, 80)], Kind::Jpeg),
        (50, 80, "image/jpeg")
    );
    assert!(make(b"not an image", &[Operation::Cover(1, 1)], Kind::Png, 70.0).is_err());
    assert!(super::super::probe(b"%PDF-1.4").is_none());
}

/// The copies a page offers: none wider than the image, each a name the
/// storage answers.
#[test]
fn copies_offered_in_a_page() {
    let widths = |sizes: &Sizes, key: &str, width: u32| -> Vec<u32> {
        let offered = sizes.offered_of(key, width);
        offered.into_iter().map(|(width, _)| width).collect()
    };
    let any = Sizes::new();
    assert_eq!(widths(&any, "a/b.jpg", 1000), [160, 320, 480, 640, 960]);
    // A light image is offered too, after its copies.
    assert_eq!(widths(&any, "a/b.jpg", 500), [160, 320, 480, 500]);
    assert_eq!(any.offered_of("a/b.jpg", 500)[3].1, "a/b.jpg");
    assert_eq!(widths(&any, "a/b.jpg", 480), [160, 320, 480]);
    // No copy: too small, moving, drawn, without a type.
    assert!(widths(&any, "a/b.PNG", 110).is_empty());
    for key in ["a/b.gif", "a/b.svg", "a/b"] {
        assert!(widths(&any, key, 900).is_empty());
    }

    let some = Sizes::new().only(&[512, 48, 4000]).max(1000);
    assert_eq!(widths(&some, "a/b.webp", 5000), [48, 512]);
    for (width, key) in some.offered_of("a/b.webp", 5000) {
        let asked = parse(&key).unwrap();
        assert!(some.allowed(&asked));
        assert_eq!(asked.operations, [Operation::Resize(width, 0)]);
    }
}
