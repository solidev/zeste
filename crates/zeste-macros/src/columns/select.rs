//! Which columns are generated, in which order, and the sentences for a
//! name of `fields(..)` or `exclude(..)` that is no column.
//!
//! The order is DRF's for `"__all__"`: the key, the fields written, the
//! other columns in the model's order, the keys to other models last.
//! With `fields(..)`: the key when listed, the fields written, then the
//! list's order.

use syn::ext::IdentExt;
use syn::{Error, Ident, Result};

use super::data::ModelColumns;
use super::spec::{Columns, Spec};
use super::written::Written;

/// The columns generated around the written fields: those before them
/// (the key) and those after, by index.
pub(super) struct Chosen {
    pub(super) before: Vec<usize>,
    pub(super) after: Vec<usize>,
}

/// The columns `spec` asks for, but the overridden ones; `usable` says
/// which the target may generate (an input: not the key, not generated),
/// `unnamed` which it generates without their being named (an input: not
/// a binary column, Django's `editable=False`).
pub(super) fn choose(
    model: &ModelColumns,
    spec: &Spec,
    written: &[Written],
    usable: impl Fn(usize) -> Option<&'static str>,
    unnamed: impl Fn(usize) -> bool,
) -> Result<Chosen> {
    let overridden: Vec<usize> = written
        .iter()
        .filter_map(|w| match w {
            Written::Override(_, i) => Some(*i),
            Written::Other(_) => None,
        })
        .collect();
    let excluded = spec
        .exclude
        .iter()
        .map(|name| find(model, spec, name, "exclude"))
        .collect::<Result<Vec<_>>>()?;
    for (index, name) in excluded.iter().zip(&spec.exclude) {
        if overridden.contains(index) {
            return Err(Error::new(
                name.span(),
                format!("`{}` is excluded and written: remove one", name.unraw()),
            ));
        }
    }
    let listed: Vec<usize> = match &spec.columns {
        Columns::Written => Vec::new(),
        Columns::All => {
            let all = (0..model.columns.len()).filter(|i| usable(*i).is_none() && unnamed(*i));
            let (keys, plain): (Vec<usize>, Vec<usize>) =
                all.partition(|i| model.columns[*i].fk.is_some());
            plain.into_iter().chain(keys).collect()
        }
        Columns::List(names) => names
            .iter()
            .map(|name| {
                let index = find(model, spec, name, "fields")?;
                match usable(index) {
                    Some(why) => Err(Error::new(
                        name.span(),
                        why.replace("{}", &name.unraw().to_string()),
                    )),
                    None => Ok(index),
                }
            })
            .collect::<Result<_>>()?,
    };
    let chosen = listed
        .into_iter()
        .filter(|i| !excluded.contains(i) && !overridden.contains(i));
    let (before, after) = chosen.partition(|i| model.columns[*i].pk);
    Ok(Chosen { before, after })
}

/// The column a name of `key(..)` says, by its name as sent.
fn find(model: &ModelColumns, spec: &Spec, name: &Ident, key: &str) -> Result<usize> {
    let wanted = name.unraw().to_string();
    let keys = spec.keys_as_columns;
    if let Some(index) = model.columns.iter().position(|c| c.sent(keys) == wanted) {
        return Ok(index);
    }
    let message = match model.columns.iter().find(|c| c.name() == wanted) {
        Some(column) => format!(
            "`{key}(..)` names `{wanted}`: it is sent as `{}`; name it so, or say `keys = columns`",
            column.sent(keys)
        ),
        None => format!(
            "`{key}(..)` names `{wanted}`: `{}` has no such column",
            model.name
        ),
    };
    Err(Error::new(name.span(), message))
}
