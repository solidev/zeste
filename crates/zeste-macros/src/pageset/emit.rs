//! What `#[derive(PageSet)]` writes: the `zeste::pages::PageSet` impl, its
//! rules' readers per page (a rule naming a page the set does not have
//! refused here, or by `zeste check` when it has pages of its own).

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, Result};

use super::{PageArgs, Paths, SetDef};

/// The impl.
pub(super) fn emit(def: &SetDef) -> Result<TokenStream> {
    let (name, model) = (&def.name, &def.model);
    let types = types(def);
    let consts = consts(def);
    let path = path_fn(def)?;
    let (lookup, lookup_value) = lookup(def);
    let query = match &def.args.query {
        Some(f) => quote!(#f(ctx)),
        None => quote!(::zeste::query::Query::new()),
    };
    let (search, ordering, like) = sorting(def)?;
    let (allowed, named) = allowed(def)?;
    let form_of = def.args.update.as_ref().map(|_| {
        quote! {
            fn form_of(object: &#model) -> ::zeste::pages::FormState {
                ::zeste::pages::FormState::of(object)
            }
        }
    });
    let own = def.args.own_pages.then(|| {
        quote! {
            fn own(pages: ::zeste::pages::Pages<Self::Lang>) -> ::zeste::pages::Pages<Self::Lang> {
                <Self as ::zeste::pages::OwnPages>::own_pages(pages)
            }
        }
    });
    Ok(quote! {
        #like
        impl ::zeste::pages::PageSet for #name {
            #types
            #consts
            #path
            const RULE_PAGES: &'static [&'static str] = &[#(#named),*];
            #lookup
            #lookup_value
            #form_of
            #own
            fn query(ctx: &::zeste::api::Ctx) -> ::zeste::query::Query<#model> {
                let _ = ctx;
                #query
            }
            fn search() -> Vec<::zeste::api::SearchField> {
                #search
            }
            fn ordering() -> ::zeste::api::Ordering {
                #ordering
            }
            fn allowed(page: &str) -> Vec<::zeste::api::Who> {
                #allowed
            }
        }
    })
}

/// Its associated types: the language, the model, the filters, the input
/// and each page's template (`NoPage` for a page it does not have).
fn types(def: &SetDef) -> TokenStream {
    let (model, args, pages) = (&def.model, &def.args, quote!(::zeste::pages));
    let template = |page: &Option<PageArgs>| match page.as_ref().and_then(|p| p.template.as_ref()) {
        Some(t) => quote!(#t),
        None => quote!(#pages::NoPage),
    };
    let lang = args
        .lang
        .as_ref()
        .map_or(quote!(#pages::OneLanguage), |l| quote!(#l));
    let filters = match (&args.like, &args.filters) {
        (Some(like), _) => quote!(<#like as ::zeste::api::Resource>::Filters),
        (None, Some(f)) => quote!(#f),
        (None, None) => quote!(()),
    };
    let input = args
        .input
        .as_ref()
        .map_or(quote!(::zeste::api::NoInput<#model>), |i| quote!(#i));
    let (list, detail) = (template(&args.list), template(&args.detail));
    let form = template(&args.create).to_string() != quote!(#pages::NoPage).to_string();
    let form = match form {
        true => template(&args.create),
        false => template(&args.update),
    };
    let delete = template(&args.delete);
    quote! {
        type Lang = #lang;
        type Model = #model;
        type Filters = #filters;
        type List = #list;
        type Detail = #detail;
        type Input = #input;
        type Form = #form;
        type Delete = #delete;
    }
}

/// Its constants: names, paths, which pages, a list's size, its keeping.
fn consts(def: &SetDef) -> TokenStream {
    let args = &def.args;
    let prefix = match &args.name {
        Some(name) => name.value(),
        None => def.path.first().trim_matches('/').replace('/', "_"),
    };
    let lookup = args
        .lookup
        .as_ref()
        .map_or("id".to_owned(), ToString::to_string);
    let (has_list, has_detail) = (args.list.is_some(), args.detail.is_some());
    let page_size = args
        .list
        .as_ref()
        .and_then(|l| l.page_size.as_ref())
        .map_or(quote!(20), |n| quote!(#n));
    let walk = args.like.as_ref().map(|like| {
        quote!(const WALK: Option<::std::time::Duration> = <#like as ::zeste::api::Resource>::PAGE.walk;)
    });
    let cached = match &args.cached {
        Some(seconds) => quote!(Some(::std::time::Duration::from_secs(#seconds))),
        None => quote!(None),
    };
    let (create, update, delete) = (
        args.create.is_some(),
        args.update.is_some(),
        args.delete.is_some(),
    );
    quote! {
        const NAME: &'static str = #prefix;
        const LOOKUP: &'static str = #lookup;
        const LIST: bool = #has_list;
        const DETAIL: bool = #has_detail;
        const CREATE: bool = #create;
        const UPDATE: bool = #update;
        const DELETE: bool = #delete;
        const PAGE_SIZE: u64 = #page_size;
        #walk
        const CACHED: Option<::std::time::Duration> = #cached;
    }
}

/// Its list's search and ordering: its own, or its `like` resource's
/// (and the check that the resource is of its model).
fn sorting(def: &SetDef) -> Result<(TokenStream, TokenStream, TokenStream)> {
    let model = &def.model;
    if let Some(like) = &def.args.like {
        let check = quote! {
            const _: fn() = || {
                fn same<A: ::zeste::pages::SameModel<B>, B>() {}
                same::<<#like as ::zeste::api::Resource>::Model, #model>();
            };
        };
        return Ok((
            quote!(<#like as ::zeste::api::Resource>::search()),
            quote!(<#like as ::zeste::api::Resource>::ordering()),
            check,
        ));
    }
    let search = crate::sorting::search_tokens(&quote!(::zeste::api), &def.search)?;
    let ordering = def.ordering.tokens(&quote!(::zeste::api), &quote!(#model));
    Ok((quote!(::std::vec![#(#search),*]), ordering, quote!()))
}

/// `fn path(which, lang)`: the set's path and its forms' in each
/// language (`new`, `edit`, `delete` by default).
fn path_fn(def: &SetDef) -> Result<TokenStream> {
    let lang = def.args.lang.as_ref();
    let own = def.path.tokens(lang)?;
    let form = |page: &Option<PageArgs>, default: &str| -> Result<TokenStream> {
        match page {
            Some(page) => match &page.path {
                Some(paths) => paths.tokens(lang),
                None => Paths::same(default).tokens(lang),
            },
            None => Ok(quote!(None)),
        }
    };
    let create = form(&def.args.create, "new")?;
    let update = form(&def.args.update, "edit")?;
    let delete = form(&def.args.delete, "delete")?;
    Ok(quote! {
        fn path(which: ::zeste::pages::SetPath, lang: Self::Lang) -> Option<&'static str> {
            let _ = lang;
            match which {
                ::zeste::pages::SetPath::Own => #own,
                ::zeste::pages::SetPath::Create => #create,
                ::zeste::pages::SetPath::Update => #update,
                ::zeste::pages::SetPath::Delete => #delete,
            }
        }
    })
}

/// How an object's URL names it: by its lookup column (`lookup` and
/// `lookup_value` written), or by its key (the trait's own).
fn lookup(def: &SetDef) -> (TokenStream, TokenStream) {
    let (model, pages) = (&def.model, quote!(::zeste::pages));
    let Some(field) = &def.args.lookup else {
        return (TokenStream::new(), TokenStream::new());
    };
    (
        quote! {
            fn lookup(value: &str) -> Result<::zeste::query::Cond, #pages::PageError> {
                #pages::set::by_column(#model::#field(), value)
            }
        },
        quote! {
            fn lookup_value(object: &#model) -> String {
                object.#field.to_string()
            }
        },
    )
}

/// Who may read each page (the rules that name it, or name no page), and
/// the pages the rules name.
fn allowed(def: &SetDef) -> Result<(TokenStream, Vec<String>)> {
    let args = &def.args;
    let known: Vec<&str> = [
        ("list", args.list.is_some()),
        ("detail", args.detail.is_some()),
        ("create", args.create.is_some()),
        ("update", args.update.is_some()),
        ("delete", args.delete.is_some()),
    ]
    .into_iter()
    .filter_map(|(name, has)| has.then_some(name))
    .collect();
    let (mut arms, mut named) = (Vec::new(), Vec::new());
    for rule in &def.rules {
        if rule.mode.is_some() {
            return Err(Error::new(rule.span, "a page set's rule has no mode"));
        }
        let who = &rule.who;
        let Some(names) = &rule.actions else {
            arms.push(quote!(out.push(#who);));
            continue;
        };
        for (name, span) in names.iter().zip(&rule.spans) {
            if !args.own_pages && !known.contains(&name.as_str()) {
                let pages = known.join(", ");
                let message = format!("the page set has no page `{name}`: its pages are {pages}");
                return Err(Error::new(*span, message));
            }
        }
        named.extend(names.iter().cloned());
        arms.push(quote!(if [#(#names),*].contains(&page) { out.push(#who); }));
    }
    named.sort();
    named.dedup();
    let allowed = quote! {
        let mut out = ::std::vec::Vec::new();
        #(#arms)*
        out
    };
    Ok((allowed, named))
}
