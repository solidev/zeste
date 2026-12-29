//! The site's languages: `[workspace.metadata.zeste] languages` in the
//! workspace's `Cargo.toml`, English (the master, at the root) and French
//! (under `/fr`).

// ANCHOR: lang
/// The languages of the site's URLs and of its texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    En,
    Fr,
}
// ANCHOR_END: lang
