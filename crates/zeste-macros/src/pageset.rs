//! `#[derive(PageSet)]`: the pages of a model declared as a resource is.
//!
//! - `pageset.rs`: the set as read ([`SetDef`]), the derive;
//! - `pageset/args.rs`: the keys of `#[pages(..)]`;
//! - `pageset/emit.rs`: the `zeste::pages::PageSet` impl it writes, its
//!   rules checked against its pages.

mod args;
mod emit;
mod paths;

use proc_macro2::TokenStream;
use syn::{DeriveInput, Error, Result};

use crate::resource::{Rule, parse_rule};
use crate::sorting::{OrderingSpec, Search};
use paths::Paths;

/// A page of the set: its template, and for a list its page's size.
#[derive(Default)]
pub(crate) struct PageArgs {
    pub(crate) template: Option<syn::Type>,
    pub(crate) page_size: Option<syn::LitInt>,
    /// `path = "nouveau"` or `path(En = "new", Fr = "nouveau")`: a
    /// form's path (`new`, `edit`, `delete` by default).
    pub(crate) path: Option<Paths>,
}

/// The keys of `#[pages(..)]`.
#[derive(Default)]
pub(crate) struct SetArgs {
    pub(crate) model: Option<syn::Path>,
    pub(crate) path: Option<Paths>,
    pub(crate) name: Option<syn::LitStr>,
    pub(crate) lookup: Option<syn::Ident>,
    pub(crate) filters: Option<syn::Type>,
    pub(crate) lang: Option<syn::Type>,
    pub(crate) query: Option<syn::Path>,
    pub(crate) list: Option<PageArgs>,
    pub(crate) detail: Option<PageArgs>,
    pub(crate) input: Option<syn::Type>,
    pub(crate) create: Option<PageArgs>,
    pub(crate) update: Option<PageArgs>,
    pub(crate) delete: Option<PageArgs>,
    /// `own_pages`: an `#[own_pages] impl` block adds pages of its own.
    pub(crate) own_pages: bool,
    pub(crate) cached: Option<syn::LitInt>,
    /// `like = BookResource`: the filters, search and ordering of that
    /// resource of the same model.
    pub(crate) like: Option<syn::Type>,
}

/// A page set, as its attributes say it.
pub(crate) struct SetDef {
    pub(crate) name: syn::Ident,
    pub(crate) model: syn::Path,
    pub(crate) path: Paths,
    pub(crate) args: SetArgs,
    pub(crate) rules: Vec<Rule>,
    pub(crate) search: Vec<Search>,
    pub(crate) ordering: OrderingSpec,
}

/// The derive: the set read, then its impl written.
pub fn expand(input: DeriveInput) -> Result<TokenStream> {
    let def = SetDef::parse(&input)?;
    emit::emit(&def)
}

impl SetDef {
    fn parse(input: &DeriveInput) -> Result<SetDef> {
        let mut args = SetArgs::default();
        let (mut rules, mut search) = (Vec::new(), Vec::new());
        let mut ordering = OrderingSpec::default();
        let mut own_sorting = false;
        for attr in &input.attrs {
            let path = attr.path();
            if path.is_ident("pages") {
                attr.parse_nested_meta(|meta| args.key(&meta))?;
            } else if path.is_ident("rule") {
                rules.push(parse_rule(attr)?);
            } else if path.is_ident("search") {
                own_sorting = true;
                search.extend(attr.parse_args::<crate::sorting::Searches>()?.0);
            } else if path.is_ident("ordering") {
                own_sorting = true;
                attr.parse_nested_meta(|meta| ordering.parse_key(&meta))?;
            }
        }
        ordering.check()?;
        let name = input.ident.clone();
        let missing = |what: &str| Error::new(name.span(), format!("missing #[pages({what} = …)]"));
        let model = args.model.take().ok_or_else(|| missing("model"))?;
        let path = args.path.take().ok_or_else(|| missing("path"))?;
        check(&name, &args, rules.is_empty(), own_sorting)?;
        Ok(SetDef {
            name,
            model,
            path,
            args,
            rules,
            search,
            ordering,
        })
    }
}

/// What a set must say: a rule, an input for its forms, one template for
/// create and update, a page; `like` alone, without sorting of its own.
fn check(name: &syn::Ident, args: &SetArgs, no_rule: bool, own_sorting: bool) -> Result<()> {
    if args.like.is_some() && (own_sorting || args.filters.is_some()) {
        return Err(Error::new(
            name.span(),
            "a page set `like = R` takes R's filters, search and ordering: it says no \
             `filters = …`, `#[search]` or `#[ordering]` of its own",
        ));
    }
    if no_rule {
        return Err(Error::new(
            name.span(),
            "a page set says who may read its pages: `#[rule(anyone)]`, \
             `#[rule(staff)]`, `#[rule(authenticated, actions(list, detail))]`",
        ));
    }
    let forms = args.create.is_some() || args.update.is_some();
    if forms && args.input.is_none() {
        return Err(Error::new(
            name.span(),
            "a page set's forms read an input: `input = BookIn` (the model's, as a resource's)",
        ));
    }
    if let (Some(create), Some(update)) = (&args.create, &args.update) {
        let shown = |page: &PageArgs| {
            let template = &page.template;
            quote::quote!(#template).to_string()
        };
        if shown(create) != shown(update) {
            return Err(Error::new(
                name.span(),
                "a page set's create and update pages share one template: \
                 `FormTemplate::new` is given the object to change, none to create",
            ));
        }
    }
    let pages = [
        &args.list,
        &args.detail,
        &args.create,
        &args.update,
        &args.delete,
    ];
    if pages.iter().all(|page| page.is_none()) && !args.own_pages {
        return Err(Error::new(
            name.span(),
            "a page set has a page at least: `list(template = …)`, `detail(template = …)`",
        ));
    }
    Ok(())
}
