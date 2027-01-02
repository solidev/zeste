//! The mistakes a resource's derive refuses once all its attributes are
//! read: each one a sentence where it is written, in the order they are
//! looked for (the first one found is the one told). What checking
//! resolves on the way, the search fields and the nested forms, is
//! handed to `emit` as [`Checked`].

use quote::quote;
use syn::spanned::Spanned;
use syn::{Error, Result};

use super::{Checked, ResourceDef, nest, operations};

/// Every check, in order; the search fields and the nested forms, once
/// read.
pub(super) fn all(resource: &ResourceDef) -> Result<Checked<'_>> {
    operations::check(resource)?;
    let writes = resource.args.input.is_some() || resource.args.delete;
    let name = resource.name.to_string();
    crate::actions::answers::checked_on_writes(&resource.args.answers, writes, &name)?;
    deletion(resource)?;
    hooks_write(resource)?;
    rules(resource)?;
    modes(resource)?;
    super::similar::check(resource)?;
    let search = crate::sorting::search_tokens(&quote!(::zeste::api), &resource.search)?;
    count(resource)?;
    unpaged(resource)?;
    let forms = nest::forms(resource)?;
    Ok(Checked { search, forms })
}

/// `delete(answer = T)`: an answer other than none is written by the
/// application's `Writes::deleting`, so it needs `hooks`.
fn deletion(resource: &ResourceDef) -> Result<()> {
    if let Some(answer) = &resource.args.delete_answer
        && !resource.args.hooks
    {
        return Err(Error::new_spanned(
            answer,
            format!(
                "a deletion that answers `{}` is written in `Writes::deleting`: add `hooks` \
                 and write it",
                quote!(#answer).to_string().replace(' ', "")
            ),
        ));
    }
    Ok(())
}

/// `hooks_write(..)` says what the hooks write: it needs `hooks`.
fn hooks_write(resource: &ResourceDef) -> Result<()> {
    match resource.args.hooks_write.first() {
        Some((_, span)) if !resource.args.hooks => Err(Error::new(
            *span,
            "`hooks_write(..)` says which columns the hooks write: add `hooks` and write them \
             in `Writes::creating`",
        )),
        _ => Ok(()),
    }
}

/// At least one rule; none that gives an operation `without(..)` took
/// away; with modes, each gives one.
fn rules(resource: &ResourceDef) -> Result<()> {
    let name = &resource.name;
    if resource.rules.is_empty() {
        return Err(Error::new(
            name.span(),
            "a resource has at least one #[rule(..)]: nobody can call it otherwise",
        ));
    }
    for rule in &resource.rules {
        let names = rule.actions.iter().flatten();
        for (action, span) in names.zip(&rule.spans) {
            if resource.args.without.iter().any(|(o, _)| o == action) {
                return Err(Error::new(
                    *span,
                    format!("a rule of `{name}` names `{action}`, which `without(..)` takes away"),
                ));
            }
        }
    }
    if resource.args.mode.is_some() && resource.rules.iter().any(|r| r.mode.is_none()) {
        return Err(Error::new(
            name.span(),
            "this resource has modes: every rule gives one, `mode = …`",
        ));
    }
    Ok(())
}

/// With `#[mode(..)]`s, the base query is each mode's, not the
/// resource's.
fn modes(resource: &ResourceDef) -> Result<()> {
    if resource.modes.is_empty() {
        return Ok(());
    }
    if resource.args.query.is_some() {
        return Err(Error::new(
            resource.name.span(),
            "the base query is given per mode, in each #[mode(..)]",
        ));
    }
    for mode in &resource.modes {
        if mode.query.is_none() {
            return Err(Error::new(
                mode.pattern.span(),
                "a mode has a base query: `query = …`",
            ));
        }
    }
    Ok(())
}

/// `count` is for the paginations that count: not a cursor's, nor a list
/// without pagination.
fn count(resource: &ResourceDef) -> Result<()> {
    let Some(count) = &resource.args.count else {
        return Ok(());
    };
    let sentence = if resource.cursor() {
        "a cursor does not count its rows: `count` is for `pagination = pages` or \
         `limit_offset`"
    } else if resource.paginated_by("none") {
        "a list without pagination answers every row and counts none: `count` is for \
         `pagination = pages` or `limit_offset`"
    } else {
        return Ok(());
    };
    Err(Error::new(count.span(), sentence))
}

/// `pagination = none` says how many rows at most (`max_rows`); `max_rows`
/// is for it, or for the application's default (which `zeste check` sees):
/// not with another pagination said. `walk` is for pages.
fn unpaged(resource: &ResourceDef) -> Result<()> {
    let args = &resource.args;
    if let (Some(mode), Some((_, span))) = (&args.pagination, &args.walk)
        && mode == "none"
    {
        return Err(Error::new(
            *span,
            "`walk` is how long a page is looked for, and this list has no pages: remove \
             `walk`, or give it a pagination",
        ));
    }
    match (&args.pagination, &args.max_rows) {
        (Some(mode), None) if mode == "none" => Err(Error::new(
            mode.span(),
            "`pagination = none` answers every row: say how many at most, `max_rows = 500`",
        )),
        (Some(mode), Some(max)) if mode != "none" => Err(Error::new(
            max.span(),
            format!(
                "`max_rows` caps a list without pagination, and this one is paginated by \
                 `{mode}`: remove `max_rows`, or say `pagination = none`"
            ),
        )),
        _ => Ok(()),
    }
}
