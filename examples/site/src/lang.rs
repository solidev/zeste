//! The site's languages.

// ANCHOR: lang
/// The languages of the site, as the workspace's `Cargo.toml` lists them
/// (`[workspace.metadata.zeste] languages = ["fr", "en", "es"]`): French,
/// the first, is the master.
#[derive(Debug, Clone, Copy, PartialEq, Eq, zeste::Languages)]
pub enum Lang {
    Fr,
    En,
    Es,
}
// ANCHOR_END: lang
