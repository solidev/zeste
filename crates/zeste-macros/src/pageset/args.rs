//! The keys of `#[pages(..)]`: `model`, `path`, `name`, `lookup`,
//! `filters`, `lang`, `query`, `list(..)`, `detail(..)`, `cached(..)`.

use syn::Result;
use syn::meta::ParseNestedMeta;

use super::{PageArgs, Paths, SetArgs};

impl SetArgs {
    /// One key of `#[pages(..)]`.
    pub(super) fn key(&mut self, meta: &ParseNestedMeta) -> Result<()> {
        let key = |k: &str| meta.path.is_ident(k);
        if key("model") {
            self.model = Some(meta.value()?.parse()?);
        } else if key("path") {
            self.path = Some(Paths::parse(meta)?);
        } else if key("name") {
            self.name = Some(meta.value()?.parse()?);
        } else if key("lookup") {
            self.lookup = Some(meta.value()?.parse()?);
        } else if key("filters") {
            self.filters = Some(meta.value()?.parse()?);
        } else if key("like") {
            self.like = Some(meta.value()?.parse()?);
        } else if key("lang") {
            self.lang = Some(meta.value()?.parse()?);
        } else if key("query") {
            self.query = Some(meta.value()?.parse()?);
        } else if key("list") {
            self.list = Some(page(meta, true)?);
        } else if key("detail") {
            self.detail = Some(page(meta, false)?);
        } else if key("input") {
            self.input = Some(meta.value()?.parse()?);
        } else if key("create") {
            self.create = Some(form(meta)?);
        } else if key("update") {
            self.update = Some(form(meta)?);
        } else if key("delete") {
            self.delete = Some(form(meta)?);
        } else if key("own_pages") {
            self.own_pages = true;
        } else if key("cached") {
            let content;
            syn::parenthesized!(content in meta.input);
            self.cached = Some(content.parse()?);
        } else {
            return Err(meta.error(
                "unknown key: expected `model`, `path`, `name`, `lookup`, `filters`, `like`, `lang`, \
                 `query`, `input`, `list(..)`, `detail(..)`, `create(..)`, `update(..)`, \
                 `delete(..)`, `own_pages` or `cached(seconds)`",
            ));
        }
        Ok(())
    }
}

/// `list(template = T, page_size = 20)`, `detail(template = T)`.
fn page(meta: &ParseNestedMeta, list: bool) -> Result<PageArgs> {
    let mut page = PageArgs::default();
    meta.parse_nested_meta(|item| {
        if item.path.is_ident("template") {
            page.template = Some(item.value()?.parse()?);
        } else if list && item.path.is_ident("page_size") {
            page.page_size = Some(item.value()?.parse()?);
        } else {
            let keys = if list {
                "`template` or `page_size`"
            } else {
                "`template`"
            };
            return Err(item.error(format!("unknown key: expected {keys}")));
        }
        Ok(())
    })?;
    if page.template.is_none() {
        return Err(meta.error("a page says its template: `template = MyTemplate`"));
    }
    Ok(page)
}

/// `create(template = T, path = "nouveau")`, `update(..)`, `delete(..)`.
fn form(meta: &ParseNestedMeta) -> Result<PageArgs> {
    let mut page = PageArgs::default();
    meta.parse_nested_meta(|item| {
        if item.path.is_ident("template") {
            page.template = Some(item.value()?.parse()?);
        } else if item.path.is_ident("path") {
            page.path = Some(Paths::parse(&item)?);
        } else {
            return Err(item.error("unknown key: expected `template` or `path`"));
        }
        Ok(())
    })?;
    if page.template.is_none() {
        return Err(meta.error("a page says its template: `template = MyTemplate`"));
    }
    Ok(page)
}
