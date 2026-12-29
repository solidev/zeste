//! What the `Serializer` derive writes of each field: a [`FieldDef`] (on
//! request or by default, mandatory, what it reads and implies, who may
//! read it, its nested serializer), a [`NestedDef`] (what a nested field
//! sends, allows and filters) and the [`Alias`]es that stand for other
//! fields. All `const`: the definitions are statics of the derive.

use super::{Allow, NestedFilters, Readable};
use crate::auth::Identity;
use crate::params::QueryParams;
use crate::params::RawParams as _;

/// What a nested field is to the selection: the `#[nested]` derive's
/// definition.
#[derive(Debug, Clone, Copy)]
pub struct NestedDef {
    /// The child serializer's fields. A function, not a constant: a
    /// serializer may nest itself.
    pub fields: fn() -> &'static [FieldDef],
    /// The child serializer's aliases, read inside the field
    /// (`resto_details[storage_relations_members]`).
    pub aliases: fn() -> &'static [Alias],
    /// What the derive's `fields(..)` sends; `None`: the child's defaults.
    pub selection: Option<&'static [&'static str]>,
    /// What a request may add to it.
    pub allow: Allow,
    /// The filters it takes, for a `many` field that names some.
    pub filters: Option<NestedFilters>,
}

impl NestedDef {
    /// A nested field of the child serializer whose fields `fields` gives,
    /// sending its defaults, allowing nothing more, without aliases or filters.
    pub const fn new(fields: fn() -> &'static [FieldDef]) -> Self {
        NestedDef {
            fields,
            aliases: no_aliases,
            selection: None,
            allow: Allow::Only(&[]),
            filters: None,
        }
    }

    /// The child serializer's aliases ([`NestedDef::aliases`]).
    pub const fn aliases(mut self, aliases: fn() -> &'static [Alias]) -> Self {
        self.aliases = aliases;
        self
    }

    /// What it sends: these fields of the child (`fields(..)`), not its
    /// defaults.
    pub const fn selection(mut self, names: &'static [&'static str]) -> Self {
        self.selection = Some(names);
        self
    }

    /// What a request may add to it inside the field (`allow(..)`).
    pub const fn allow(mut self, names: &'static [&'static str]) -> Self {
        self.allow = Allow::Only(names);
        self
    }

    /// A request may ask for any field of the child (`allow(all)`).
    pub const fn allow_all(mut self) -> Self {
        self.allow = Allow::All;
        self
    }

    /// The filters it takes in parentheses (a `many` field that names some).
    pub const fn filters(mut self, filters: NestedFilters) -> Self {
        self.filters = Some(filters);
        self
    }

    /// May a request ask for this field of the child?
    pub(super) fn reaches(&self, def: &FieldDef, params: &QueryParams) -> bool {
        def.mandatory
            || matches!(self.allow, Allow::All)
            || matches!(self.allow, Allow::Only(names) if names.contains(&def.name))
            || self.sends(def, params)
    }

    /// Does the derive send it, when the request says nothing?
    pub(super) fn sends(&self, def: &FieldDef, params: &QueryParams) -> bool {
        match self.selection {
            Some(names) => names.contains(&def.name),
            None => def.by_default(params),
        }
    }
}

/// A name the selection reads as other fields: the
/// `on_request_fields_deps` of a real Django application. What the `Serializer` derive emits from
/// `alias(name = field)` and `prefix(name_ = field)`.
///
/// A name in `fields`, `include` or `omit` that is a field is that field.
/// Otherwise, an alias of that name, or else every prefix it starts with,
/// stands for the fields it brings: `fields=storage_relations_members` is
/// read as `fields=storage_relations_details`. An alias is never sent.
#[derive(Debug, Clone, Copy)]
pub struct Alias {
    /// The name, or the prefix.
    pub name: &'static str,
    /// `name` is a prefix: it matches the longer names starting with it.
    pub prefix: bool,
    /// The serializer's fields it stands for.
    pub brings: &'static [&'static str],
}

impl Alias {
    /// `name` stands for `brings`.
    pub const fn name(name: &'static str, brings: &'static [&'static str]) -> Self {
        Alias {
            name,
            prefix: false,
            brings,
        }
    }

    /// Every name starting with `prefix` stands for `brings`: a client's
    /// computed columns (`earticle_code`, `earticle_uf`) read from
    /// `earticle_details`.
    pub const fn prefix(prefix: &'static str, brings: &'static [&'static str]) -> Self {
        Alias {
            name: prefix,
            prefix: true,
            brings,
        }
    }

    pub(super) fn matches(&self, name: &str) -> bool {
        match self.prefix {
            true => name.len() > self.name.len() && name.starts_with(self.name),
            false => name == self.name,
        }
    }
}

/// No aliases: a nested serializer's, when nothing names them.
fn no_aliases() -> &'static [Alias] {
    &[]
}

/// One output field of a serializer: what the `Serializer` derive emits
/// from the field attributes.
#[derive(Debug, Clone, Copy)]
pub struct FieldDef {
    /// Its name, as the output sends it and `fields` names it.
    pub name: &'static str,
    /// Costly field, only sent when asked for.
    pub on_request: bool,
    /// With `on_request`: a request parameter that makes the field sent by
    /// default (`near` for a distance to it).
    pub default_with: Option<&'static str>,
    /// Always sent, unless omitted.
    pub mandatory: bool,
    /// Fields that selecting this one also selects.
    pub implies: &'static [&'static str],
    /// A nested serializer: what can be chosen inside it.
    pub nested: Option<NestedDef>,
    /// Who may read it, wherever the serializer goes out; `None`: anyone
    /// the resource lets in.
    pub readable: Option<Readable>,
    /// The tables it reads besides its model's (an annotation's relations,
    /// a computed field's `reads(..)`): `None`, none; a function that
    /// answers `None`, tables that cannot be told. What a cache of the
    /// answers is made stale by.
    pub reads: Option<fn() -> Option<Vec<&'static str>>>,
}

impl FieldDef {
    /// A field sent by default, nothing more said of it.
    pub const fn new(name: &'static str) -> Self {
        FieldDef {
            name,
            on_request: false,
            default_with: None,
            mandatory: false,
            implies: &[],
            nested: None,
            readable: None,
            reads: None,
        }
    }

    /// Sent only when asked for (`#[field(on_request)]`).
    pub const fn on_request(mut self) -> Self {
        self.on_request = true;
        self
    }

    /// Sent by default when the request has the parameter `param` (not
    /// empty), as if it were not on request; on request otherwise.
    pub const fn default_with(mut self, param: &'static str) -> Self {
        self.on_request = true;
        self.default_with = Some(param);
        self
    }

    /// Is it sent when the request says nothing about it?
    pub(super) fn by_default(&self, params: &QueryParams) -> bool {
        !self.on_request
            || self
                .default_with
                .is_some_and(|param| params.get(param).is_some_and(|v| !v.is_empty()))
    }

    /// Always sent, unless omitted.
    pub const fn mandatory(mut self) -> Self {
        self.mandatory = true;
        self
    }

    /// The tables it reads besides its model's ([`FieldDef::reads`]).
    pub const fn reads(mut self, reads: fn() -> Option<Vec<&'static str>>) -> Self {
        self.reads = Some(reads);
        self
    }

    /// The fields selecting this one also selects ([`FieldDef::implies`]).
    pub const fn implies(mut self, fields: &'static [&'static str]) -> Self {
        self.implies = fields;
        self
    }

    /// A nested serializer, what can be chosen inside it.
    pub const fn nested(mut self, nested: NestedDef) -> Self {
        self.nested = Some(nested);
        self
    }

    /// Who may read it ([`FieldDef::readable`]).
    pub const fn readable(mut self, readable: Readable) -> Self {
        self.readable = Some(readable);
        self
    }

    pub(super) fn readable_by(&self, user: Option<&Identity>) -> bool {
        self.readable.is_none_or(|readable| readable(user))
    }
}
