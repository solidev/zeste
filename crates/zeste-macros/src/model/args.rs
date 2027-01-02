//! The arguments of the model's attributes: `#[model(..)]` on the struct
//! (`ModelArgs`), `#[fk(..)]` on a key field (`FkArgs`).

use syn::parse::{Parse, ParseStream};
use syn::{DeriveInput, Error, Ident, LitStr, Path, Result, Token, Type};

use super::ModelArgs;

/// `#[fk(Target)]`, `#[fk(Target, name = relation, reverse = relation)]`, or
/// `#[fk(table = "…")]` for a target this crate cannot name.
#[derive(Default)]
pub(super) struct FkArgs {
    /// The target model; `None` when it is given by its table.
    pub(super) model: Option<Path>,
    /// The target's table and key, for a model of a crate above this one.
    pub(super) table: Option<LitStr>,
    pub(super) key: Option<LitStr>,
    /// The table has no model in the application.
    pub(super) external: bool,
    /// No relation follows the key.
    pub(super) unfollowed: bool,
    pub(super) name: Option<Ident>,
    /// The relation the target gets back to this model.
    pub(super) reverse: Option<Ident>,
    pub(super) on_delete: Option<Ident>,
    /// `on_delete` is zeste's deletion's, not the database key's.
    pub(super) in_code: bool,
    /// The names a database already gives the constraint and its index.
    pub(super) constraint: Option<LitStr>,
    pub(super) index: Option<LitStr>,
    /// `DEFERRABLE INITIALLY DEFERRED`.
    pub(super) deferred: bool,
    /// No index on the column for the key.
    pub(super) unindexed: bool,
    /// The target's prefix, for a target given by its table.
    pub(super) prefix: Option<LitStr>,
}

impl Parse for FkArgs {
    /// The target first (a model, or `table = "…"`), then its keys.
    fn parse(input: ParseStream) -> Result<Self> {
        // `table = "…"` first: the target is not a type this crate knows.
        let by_table = input.peek(Ident) && input.peek2(Token![=]);
        let mut fk = FkArgs {
            model: match by_table {
                true => None,
                false => Some(input.parse()?),
            },
            ..FkArgs::default()
        };
        let mut first = by_table;
        while first || input.peek(Token![,]) {
            if !first {
                input.parse::<Token![,]>()?;
            }
            first = false;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            if !fk.flag(&key) {
                input.parse::<Token![=]>()?;
                fk.value(key, input)?;
            }
        }
        if fk.model.is_none() && fk.table.is_none() {
            return Err(input.error("a foreign key names its target: a model, or `table = \"…\"`"));
        }
        Ok(fk)
    }
}

impl FkArgs {
    /// A key without a value (`deferred`; `external` and `unfollowed` for
    /// a target given by its table): set, and `true`.
    fn flag(&mut self, key: &Ident) -> bool {
        let by_table = self.model.is_none();
        let flag = match key.to_string().as_str() {
            "external" if by_table => &mut self.external,
            "unfollowed" if by_table => &mut self.unfollowed,
            "deferred" => &mut self.deferred,
            "unindexed" => &mut self.unindexed,
            "in_code" => &mut self.in_code,
            _ => return false,
        };
        *flag = true;
        true
    }

    /// A key's value, after its `=`; `reverse` for a target model, `table`,
    /// `key` and `prefix` for a target given by its table.
    fn value(&mut self, key: Ident, input: ParseStream) -> Result<()> {
        let by_table = self.model.is_none();
        match key.to_string().as_str() {
            "name" => self.name = Some(input.parse()?),
            "on_delete" => self.on_delete = Some(input.parse()?),
            "constraint" => self.constraint = Some(input.parse()?),
            "index" => self.index = Some(input.parse()?),
            "reverse" if !by_table => self.reverse = Some(input.parse()?),
            "table" if by_table => self.table = Some(input.parse()?),
            "key" if by_table => self.key = Some(input.parse()?),
            "prefix" if by_table => self.prefix = Some(input.parse()?),
            _ if !by_table => {
                return Err(Error::new(
                    key.span(),
                    "expected `name = <relation>`, `reverse = <relation>`, \
                     `on_delete = <action>`, `constraint = \"…\"` or `index = \"…\"`",
                ));
            }
            _ => {
                return Err(Error::new(
                    key.span(),
                    "a foreign key to a table is `table = \"…\"`, with `key = \"…\"`, \
                     `prefix = \"…\"`, `on_delete = <action>`, `external` and `unfollowed`: its \
                     relation is declared where both models are seen, zeste::relations! { .. }",
                ));
            }
        }
        Ok(())
    }
}

/// Every `#[model(..)]` of the struct, read into one `ModelArgs`.
pub(super) fn parse_model_args(input: &DeriveInput) -> Result<ModelArgs> {
    let mut args = ModelArgs::default();
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("model")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("scoped") {
                args.scoped = true;
                return Ok(());
            }
            if meta.path.is_ident("manual_key") {
                args.manual_key = true;
                return Ok(());
            }
            if meta.path.is_ident("elsewhere") {
                args.elsewhere = true;
                return Ok(());
            }
            if meta.path.is_ident("behaviours") {
                let content;
                syn::parenthesized!(content in meta.input);
                let types = content.parse_terminated(Type::parse, Token![,])?;
                args.behaviours.extend(types);
                return Ok(());
            }
            if meta.path.is_ident("key") {
                args.key = Some(meta.value()?.parse()?);
                return Ok(());
            }
            if meta.path.is_ident("grants") {
                args.grants = Some(super::grants::GrantsArgs::parse(&meta)?);
                return Ok(());
            }
            if meta.path.is_ident("hooks") {
                let content;
                syn::parenthesized!(content in meta.input);
                let types = content.parse_terminated(Type::parse, Token![,])?;
                args.hooks.extend(types);
                return Ok(());
            }
            let slot = if meta.path.is_ident("table") {
                &mut args.table
            } else if meta.path.is_ident("pk") {
                &mut args.pk
            } else if meta.path.is_ident("tree") {
                &mut args.tree
            } else if meta.path.is_ident("database") {
                &mut args.database
            } else if meta.path.is_ident("key_name") {
                &mut args.key_name
            } else if meta.path.is_ident("prefix") {
                &mut args.prefix
            } else {
                return Err(meta.error(
                    "unknown key: expected `table`, `pk`, `tree`, `database`, `scoped`, \
                     `manual_key`, `elsewhere`, `key_name`, `prefix`, `key`, `behaviours`, `hooks` or \
                     `grants(..)`",
                ));
            };
            *slot = Some(meta.value()?.parse()?);
            Ok(())
        })?;
    }
    Ok(args)
}
