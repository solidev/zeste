/// The site: every domain's pages, one site (`zeste add layer … pages`
/// adds a line here per crate).
pub fn site() -> zeste::pages::Pages {
    zeste::pages::Pages::new()
}
