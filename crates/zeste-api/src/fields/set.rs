//! [`FieldSet`]: the fields one request sends, at the top level and inside
//! each nested field, built from `fields`, `omit` and `include`
//! ([`FieldSet::from_params`]) and narrowed by the mode's hidden paths;
//! what the serializers ask (`has`, `child`) when they write a row.

use std::borrow::Cow;

use super::reader::{filtered, parse};
use super::{Alias, FieldDef, FieldSet, Resolver, Spec};
use crate::auth::Identity;
use crate::error::ApiError;
use crate::params::QueryParams;
use crate::params::RawParams as _;

/// What to do with a field name the serializer does not have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownFields {
    /// 400 naming the unknown fields.
    Reject,
    /// Ignore them silently, as the Django API does.
    Ignore,
}

impl FieldSet {
    pub(super) fn new(defs: &'static [FieldDef], on: Vec<bool>) -> FieldSet {
        let n = defs.len();
        FieldSet {
            defs,
            on,
            children: vec![None; n],
            filters: vec![None; n],
            hidden: vec![Vec::new(); n],
        }
    }

    /// The selection for a request's `fields`, `omit` and `include`, for
    /// this user: the fields they may not read are left out.
    pub fn from_params(
        defs: &'static [FieldDef],
        aliases: &'static [Alias],
        params: &QueryParams,
        unknown: UnknownFields,
        user: Option<&Identity>,
    ) -> Result<FieldSet, ApiError> {
        let read = |name: &'static str| params.get(name).map(|raw| parse(name, raw)).transpose();
        let spec = Spec {
            fields: read("fields")?,
            include: read("include")?.unwrap_or_default(),
            omit: read("omit")?.unwrap_or_default(),
        };
        if let Some(item) = filtered(&spec.omit) {
            let item = item.to_string();
            return Err(ApiError::BadRequest(
                crate::Msg::OmitFilters { item }.into(),
            ));
        }
        let mut resolver = Resolver {
            unknown,
            user,
            params,
            unknowns: Vec::new(),
        };
        let set = resolver.resolve(defs, aliases, None, spec, "")?;
        let mut bad = resolver.unknowns;
        if !bad.is_empty() {
            bad.sort_unstable();
            bad.dedup();
            let names = bad.join(", ");
            return Err(ApiError::BadRequest(
                crate::Msg::UnknownFields { names }.into(),
            ));
        }
        Ok(set)
    }

    /// A fixed selection, for a nested serializer (`fields(id, name)`).
    pub fn only(defs: &'static [FieldDef], names: &[&str]) -> FieldSet {
        FieldSet::new(defs, defs.iter().map(|d| names.contains(&d.name)).collect())
    }

    /// The selection of a request without parameters: everything but the
    /// on-request fields. No user is known: nothing `readable` restricts is
    /// left out (see [`FieldSet::from_params`]).
    pub fn defaults(defs: &'static [FieldDef]) -> FieldSet {
        FieldSet::new(defs, defs.iter().map(|d| !d.on_request).collect())
    }

    /// Removes the fields named in `hidden`, whatever selected them. A path
    /// (`client_details.siret`) hides a field inside a nested one.
    pub fn hide(&mut self, hidden: &[&str]) {
        for path in hidden {
            match path.split_once('.') {
                None => {
                    for (def, on) in self.defs.iter().zip(&mut self.on) {
                        *on &= def.name != *path;
                    }
                }
                Some((head, rest)) => {
                    let Some(i) = self.position(head) else {
                        continue;
                    };
                    match &mut self.children[i] {
                        Some(child) => child.hide(&[rest]),
                        None => self.hidden[i].push(rest.to_owned()),
                    }
                }
            }
        }
    }

    /// Is the field `name` sent?
    pub fn has(&self, name: &str) -> bool {
        self.defs
            .iter()
            .zip(&self.on)
            .any(|(d, on)| *on && d.name == name)
    }

    /// The selected field names, in declaration order.
    pub fn names(&self) -> Vec<&'static str> {
        self.defs
            .iter()
            .zip(&self.on)
            .filter(|(_, on)| **on)
            .map(|(d, _)| d.name)
            .collect()
    }

    /// The selection inside the nested field `name`: the request's, or
    /// what the derive fixes, without what `user` may not read.
    #[allow(
        clippy::panic,
        reason = "the names are a derive's; one written by hand that is wrong is a 500 that names it"
    )]
    pub fn child(
        &self,
        name: &str,
        user: Option<&Identity>,
        params: &QueryParams,
    ) -> Cow<'_, FieldSet> {
        let i = self
            .position(name)
            .unwrap_or_else(|| panic!("`{name}` is not a field of this serializer"));
        if let Some(child) = &self.children[i] {
            return Cow::Borrowed(child);
        }
        let nested = self.defs[i]
            .nested
            .unwrap_or_else(|| panic!("`{name}` is not a nested field"));
        let defs = (nested.fields)();
        let mut set = FieldSet::new(defs, defs.iter().map(|d| nested.sends(d, params)).collect());
        for (def, on) in defs.iter().zip(&mut set.on) {
            *on &= def.readable_by(user);
        }
        let hidden: Vec<&str> = self.hidden[i].iter().map(String::as_str).collect();
        set.hide(&hidden);
        Cow::Owned(set)
    }

    /// The filters the request gave the nested field `name`.
    pub fn filters(&self, name: &str) -> Option<&QueryParams> {
        self.filters[self.position(name)?].as_ref()
    }

    fn position(&self, name: &str) -> Option<usize> {
        self.defs.iter().position(|d| d.name == name)
    }
}
