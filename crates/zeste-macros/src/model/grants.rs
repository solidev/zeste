//! `#[model(grants(target = M, levels = L))]`: the model of a table of
//! grants. Its columns are found (a key to `M`, a column of `L`, a user's
//! key and a group's, at least one) and the derive writes
//! `zeste::query::Grants` on it and `HasGrants` on `M`, whose
//! `granted(user, level)` they give. `inherits(..)` (`inherit.rs`): a
//! parent's grants reaching `M`'s objects; `down(..)` (`down.rs`): the
//! grants walking `M`'s tree.

mod down;
mod inherit;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::meta::ParseNestedMeta;
use syn::spanned::Spanned;
use syn::{Error, Ident, Path, Result};

use super::{Column, ModelDef, RelationKind};

/// What `grants(..)` says.
pub(super) struct GrantsArgs {
    span: Span,
    target: Option<Path>,
    levels: Option<Path>,
    /// The key to the target, when there are two.
    key: Option<Ident>,
    user: Option<Ident>,
    group: Option<Ident>,
    inherits: Vec<inherit::Inherits>,
    down: Option<down::DownArgs>,
}

impl GrantsArgs {
    /// The model whose objects are granted, when `target = M` says it.
    pub(super) fn target(&self) -> Option<&Path> {
        self.target.as_ref()
    }

    /// `grants(target = M, levels = L, key = …, user = …, group = …,
    /// inherits(..))`.
    pub(super) fn parse(meta: &ParseNestedMeta) -> Result<Self> {
        let mut args = GrantsArgs {
            span: meta.path.span(),
            target: None,
            levels: None,
            key: None,
            user: None,
            group: None,
            inherits: Vec::new(),
            down: None,
        };
        meta.parse_nested_meta(|inner| {
            let key = inner
                .path
                .get_ident()
                .map(Ident::to_string)
                .unwrap_or_default();
            match key.as_str() {
                "target" => args.target = Some(inner.value()?.parse()?),
                "levels" => args.levels = Some(inner.value()?.parse()?),
                "key" => args.key = Some(inner.value()?.parse()?),
                "user" => args.user = Some(inner.value()?.parse()?),
                "group" => args.group = Some(inner.value()?.parse()?),
                "inherits" => args.inherits.push(inherit::Inherits::parse(&inner)?),
                "down" => args.down = Some(down::DownArgs::parse(&inner)?),
                _ => {
                    return Err(inner.error(
                        "expected `target = Model`, `levels = Levels`, `key = …`, `user = …`, \
                         `group = …`, `inherits(..)` or `down(..)`",
                    ));
                }
            }
            Ok(())
        })?;
        Ok(args)
    }
}

/// The columns found.
struct Found<'a> {
    key: &'a Column,
    level: &'a Column,
    user: Option<&'a Column>,
    group: Option<&'a Column>,
}

/// `impl Grants` on the model, `impl HasGrants` on its target; nothing
/// for a model that is no grants table.
pub(super) fn emit(model: &ModelDef) -> Result<TokenStream> {
    let Some(args) = &model.args.grants else {
        return Ok(TokenStream::new());
    };
    let missing = |what: &str| Error::new(args.span, format!("`grants(..)` names its {what}"));
    let target = args
        .target
        .as_ref()
        .ok_or_else(|| missing("target: `target = Model`"))?;
    let levels = args
        .levels
        .as_ref()
        .ok_or_else(|| missing("levels: `levels = Levels`"))?;
    let found = find(model, args, target, levels)?;
    let (q, ident, table) = (quote!(::zeste::query), &model.ident, &model.table);
    let name = |c: &Column| c.name.clone();
    let opt = |c: Option<&Column>| match c {
        Some(c) => {
            let n = name(c);
            quote!(::core::option::Option::Some(#n))
        }
        None => quote!(::core::option::Option::None),
    };
    let (key, level) = (name(found.key), name(found.level));
    let (user, group) = (opt(found.user), opt(found.group));
    let level_field = &found.level.field;
    let inherits = inherit::emit(args, levels)?;
    let down = down::emit(args.down.as_ref(), target, levels)?;
    let navigable = down::navigable(args.down.as_ref(), target);
    Ok(quote! {
        impl #q::Grants for #ident {
            type Target = #target;
            type Level = #levels;
            const COLUMNS_OF: #q::grants::GrantsTable = #q::grants::GrantsTable {
                table: #table,
                target: #key,
                user: #user,
                group: #group,
                level: #level,
            };
            #inherits
            #down
        }

        impl #q::HasGrants for #target {
            type Grants = #ident;
        }

        #navigable

        // The column of levels holds them, never null.
        const _: fn(&#ident) -> &#levels = |grant| &grant.#level_field;
    })
}

/// The key to the target, the column of levels, the user's and the
/// group's keys; a sentence for each missing.
fn find<'a>(
    model: &'a ModelDef,
    args: &GrantsArgs,
    target: &Path,
    levels: &Path,
) -> Result<Found<'a>> {
    let last = |p: &Path| p.segments.last().map(|s| s.ident.to_string());
    let column = |name: &str| model.columns.iter().find(|c| c.name == name);
    let keys: Vec<&Column> = model
        .relations
        .iter()
        .filter(|r| last(&r.model) == last(target))
        .filter_map(|r| match &r.kind {
            RelationKind::Fk { column: c, .. } => column(c),
            _ => None,
        })
        .collect();
    let key = match (&args.key, keys.as_slice()) {
        (Some(named), _) => column(&named.to_string())
            .ok_or_else(|| Error::new(named.span(), format!("no column `{named}`")))?,
        (None, [one]) => one,
        (None, []) => {
            return Err(Error::new(
                target.span(),
                format!(
                    "a grants table has a key to `{}`: #[fk({0})] on its column",
                    last(target).unwrap_or_default()
                ),
            ));
        }
        (None, _) => {
            return Err(Error::new(
                target.span(),
                "two keys to the target: say which, `key = <column>`",
            ));
        }
    };
    let typed = |c: &&Column| {
        let ty = &c.value_type;
        quote!(#ty)
            .to_string()
            .replace(' ', "")
            .ends_with(&last(levels).unwrap_or_default())
    };
    let level = model.columns.iter().find(typed).ok_or_else(|| {
        Error::new(
            levels.span(),
            format!(
                "a grants table has a column of its levels, `{}`",
                last(levels).unwrap_or_default()
            ),
        )
    })?;
    let who = |named: &Option<Ident>, default: &str| match named {
        Some(named) => column(&named.to_string())
            .map(Some)
            .ok_or_else(|| Error::new(named.span(), format!("no column `{named}`"))),
        None => Ok(column(default)),
    };
    let (user, group) = (who(&args.user, "user_id")?, who(&args.group, "group_id")?);
    if user.is_none() && group.is_none() {
        return Err(Error::new(
            args.span,
            "a grants table says who holds a grant: a `user_id` or a `group_id` column (or \
             `user = …`, `group = …`)",
        ));
    }
    Ok(Found {
        key,
        level,
        user,
        group,
    })
}
