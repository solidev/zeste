//! [`Srcset`]: an image's address with those of its resized copies, as an
//! `<img>` has them, so that the browser takes the one it needs.

use std::fmt;

use super::Storage;

/// An image offered at several sizes: what [`Storage::srcset`] gives a
/// page, and what a template writes in its `<img>`:
///
/// ```html
/// <img {{ photo.attributes("(max-width: 640px) 100vw, 640px") }} alt="The station">
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Srcset {
    src: String,
    /// The width of each copy, and its address, the narrowest first.
    copies: Vec<(u32, String)>,
    size: Option<(u32, u32)>,
}

impl Storage {
    /// The image `key`, whose width and height are `size` (its columns
    /// `image_width` and `image_height`, read on upload), with its
    /// copies ([`Storage::sizes`]): none is wider than the image. Without
    /// `sizes`, for a file that has no copy (a GIF, an SVG) or a size that
    /// is not known (`0`), the image alone.
    ///
    /// `None` for a file without a lasting address: a private one, or one
    /// of a bucket that signs its addresses.
    pub fn srcset(&self, key: &str, size: (i32, i32)) -> Option<Srcset> {
        if self.is_private(key) {
            return None;
        }
        let src = self.public_url(key)?;
        let side = |side: i32| u32::try_from(side).ok().filter(|side| *side > 0);
        let size = side(size.0).zip(side(size.1));
        let copies = match (&self.inner.sizes, size) {
            (Some(sizes), Some((width, _))) => sizes.offered(key, width),
            _ => Vec::new(),
        };
        let copies = copies
            .into_iter()
            .filter_map(|(width, key)| Some((width, self.public_url(&key)?)))
            .collect();
        Some(Srcset { src, copies, size })
    }
}

impl Srcset {
    /// The address of the image itself.
    pub fn src(&self) -> &str {
        &self.src
    }

    /// Its width and height, when they are known.
    pub fn size(&self) -> Option<(u32, u32)> {
        self.size
    }

    /// Each address offered, with its width: the attribute `srcset`. Empty
    /// when there is only the image.
    pub fn srcset(&self) -> String {
        let each = self.copies.iter();
        let each = each.map(|(width, url)| format!("{} {width}w", in_a_list(url)));
        each.collect::<Vec<_>>().join(", ")
    }

    /// The attributes of its `<img>`: `src`, `srcset` and `sizes` when it
    /// has copies, `width` and `height` when they are known, so that the
    /// page does not move when it comes. `sizes` says how wide it is
    /// shown, as CSS writes it (`(max-width: 640px) 100vw, 640px`).
    ///
    /// Escaped, and written by a template as it is.
    pub fn attributes(&self, sizes: &str) -> Attributes {
        let mut html = format!(r#"src="{}""#, Escaped(&self.src));
        if !self.copies.is_empty() {
            let srcset = self.srcset();
            let (srcset, sizes) = (Escaped(&srcset), Escaped(sizes));
            html += &format!(r#" srcset="{srcset}" sizes="{sizes}""#);
        }
        if let Some((width, height)) = self.size {
            html += &format!(r#" width="{width}" height="{height}""#);
        }
        Attributes(html)
    }
}

/// An address in a `srcset`, whose separators are spaces and commas.
fn in_a_list(url: &str) -> String {
    url.replace(' ', "%20").replace(',', "%2C")
}

/// Attributes of an element, escaped already ([`Srcset::attributes`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attributes(String);

impl fmt::Display for Attributes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Written by a template without escaping it again.
#[cfg(feature = "pages")]
impl askama::filters::HtmlSafe for Attributes {}

/// A text in an attribute's quotes.
struct Escaped<'a>(&'a str);

impl fmt::Display for Escaped<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for c in self.0.chars() {
            match c {
                '&' => f.write_str("&amp;")?,
                '<' => f.write_str("&lt;")?,
                '>' => f.write_str("&gt;")?,
                '"' => f.write_str("&quot;")?,
                other => write!(f, "{other}")?,
            }
        }
        Ok(())
    }
}
