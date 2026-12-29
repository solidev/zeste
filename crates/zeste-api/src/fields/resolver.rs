//! From the items read to a [`FieldSet`]: the aliases and prefixes
//! expanded ([`expand`]), a name given twice merged ([`merge`]), then
//! [`Resolver::resolve`], one level at a time: the defaults, the
//! selection, the implied and mandatory fields, `omit`, what the user
//! may read, and each nested field's own set under it.

use super::reader::add_filters;
use super::{Alias, FieldDef, FieldSet, Item, NestedDef, Resolver, Spec, UnknownFields};
use crate::Msg;
use crate::error::ApiError;
use crate::params::QueryParams;

/// The aliases and prefixes replaced by the fields they bring. A name that
/// is a field stays itself, even where a nested field does not let the
/// request reach it; then an alias of that name; then every prefix it
/// starts with. An alias takes no selection and no filters.
fn expand(
    items: Vec<Item>,
    defs: &[FieldDef],
    aliases: &[Alias],
    path: &str,
) -> Result<Vec<Item>, ApiError> {
    if aliases.is_empty() {
        return Ok(items);
    }
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        if defs.iter().any(|d| d.name == item.name) {
            out.push(item);
            continue;
        }
        let exact: Vec<&Alias> = aliases
            .iter()
            .filter(|a| !a.prefix && a.matches(&item.name))
            .collect();
        let found = match exact.is_empty() {
            false => exact,
            true => aliases
                .iter()
                .filter(|a| a.prefix && a.matches(&item.name))
                .collect(),
        };
        if found.is_empty() {
            out.push(item);
            continue;
        }
        if item.sub.is_some() || !item.filters.is_empty() {
            let of = found
                .iter()
                .flat_map(|a| a.brings)
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", ");
            let field = join(path, &item.name);
            return Err(ApiError::BadRequest(
                Msg::AliasSelection { field, of }.into(),
            ));
        }
        for name in found.iter().flat_map(|a| a.brings) {
            out.push(Item {
                name: (*name).to_owned(),
                filters: Vec::new(),
                sub: None,
            });
        }
    }
    Ok(out)
}

/// The mentions of each name merged: selections added, filters added.
fn merge(items: Vec<Item>, path: &str) -> Result<Vec<Item>, ApiError> {
    let mut out: Vec<Item> = Vec::new();
    for item in items {
        let Some(seen) = out.iter_mut().find(|i| i.name == item.name) else {
            out.push(item);
            continue;
        };
        add_filters(&mut seen.filters, item.filters, &join(path, &item.name))?;
        seen.sub = match (seen.sub.take(), item.sub) {
            (None, sub) | (sub, None) => sub,
            (Some(mut a), Some(b)) => {
                a.extend(b);
                Some(a)
            }
        };
    }
    Ok(out)
}

fn join(path: &str, name: &str) -> String {
    if path.is_empty() {
        name.to_owned()
    } else {
        format!("{path}.{name}")
    }
}

/// What a request asks at one level, its names read (aliases expanded,
/// a name given twice merged): what [`Resolver::resolve`] works on.
struct Asked<'a> {
    defs: &'static [FieldDef],
    /// The nested field this level is inside: `None` at the top.
    nested: Option<&'a NestedDef>,
    params: &'a QueryParams,
    /// Where it is: `client_details.logo_details`, empty at the top.
    path: &'a str,
    fields: Option<Vec<Item>>,
    include: Vec<Item>,
    omit: Vec<Item>,
}

impl Asked<'_> {
    /// The index of the field `name`, when a request may name it here.
    fn find(&self, name: &str) -> Option<usize> {
        self.defs
            .iter()
            .position(|d| d.name == name && self.nested.is_none_or(|n| n.reaches(d, self.params)))
    }

    /// The item of `items` that names the field `i`.
    fn pick(&self, items: &[Item], i: usize) -> Option<Item> {
        let name = self.defs[i].name;
        items
            .iter()
            .find(|item| item.name == name && self.find(&item.name) == Some(i))
            .cloned()
    }
}

impl Resolver<'_> {
    /// The selection at one level: the top (`nested` is `None`), or inside
    /// a nested field.
    pub(super) fn resolve(
        &mut self,
        defs: &'static [FieldDef],
        aliases: &'static [Alias],
        nested: Option<&NestedDef>,
        spec: Spec,
        path: &str,
    ) -> Result<FieldSet, ApiError> {
        let read = |items| merge(expand(items, defs, aliases, path)?, path);
        let asked = Asked {
            defs,
            nested,
            params: self.params,
            path,
            fields: spec.fields.map(read).transpose()?,
            include: read(spec.include)?,
            omit: read(spec.omit)?,
        };
        self.check(&asked)?;
        let selected = self.selected(&asked);
        let mut set = FieldSet::new(defs, self.sent(&asked, selected));
        for (i, def) in defs.iter().enumerate() {
            let Some(child) = def.nested.filter(|_| set.on[i]) else {
                continue;
            };
            self.nested_field(&asked, &mut set, i, child)?;
        }
        Ok(set)
    }

    /// Every name asked for here: an unknown one noted (refused together,
    /// when the serializer refuses them); a selection inside a field that
    /// is not nested, filters on a field that takes none refused.
    fn check(&mut self, asked: &Asked) -> Result<(), ApiError> {
        let items = asked.fields.iter().flatten();
        for item in items.chain(&asked.include).chain(&asked.omit) {
            let Some(i) = asked.find(&item.name) else {
                if self.unknown == UnknownFields::Reject {
                    self.unknowns.push(join(asked.path, &item.name));
                }
                continue;
            };
            let def = &asked.defs[i];
            if item.sub.is_some() && def.nested.is_none() && self.unknown == UnknownFields::Reject {
                let field = join(asked.path, &item.name);
                return Err(ApiError::BadRequest(Msg::NotNested { field }.into()));
            }
            // TODO: parentheses on an annotation (`departures_count(status=planned)`)
            // or as the arguments of a computed field's loader (`distance(to=1234)`)
            // are not done yet. Refused for now.
            if !item.filters.is_empty() && def.nested.and_then(|n| n.filters).is_none() {
                let field = join(asked.path, &item.name);
                return Err(ApiError::BadRequest(Msg::NoFilters { field }.into()));
            }
        }
        Ok(())
    }

    /// The fields selected: those `fields` names, or the defaults (what a
    /// nested field sends inside it), and those `include` adds.
    fn selected(&self, asked: &Asked) -> Vec<bool> {
        let mut selected = vec![false; asked.defs.len()];
        match &asked.fields {
            Some(items) => {
                for i in items.iter().filter_map(|item| asked.find(&item.name)) {
                    selected[i] = true;
                }
            }
            None => {
                for (i, def) in asked.defs.iter().enumerate() {
                    selected[i] = match asked.nested {
                        None => def.by_default(self.params),
                        Some(nested) => nested.sends(def, self.params),
                    };
                }
            }
        }
        // `include` adds to `fields`, as it adds to the defaults.
        for i in asked
            .include
            .iter()
            .filter_map(|item| asked.find(&item.name))
        {
            selected[i] = true;
        }
        selected
    }

    /// What goes out of the fields selected: those the user may read, what
    /// they imply, the mandatory ones; then `omit` takes its names out.
    fn sent(&self, asked: &Asked, mut selected: Vec<bool>) -> Vec<bool> {
        let defs = asked.defs;
        // What the user may not read is not selected, and implies nothing.
        for (def, on) in defs.iter().zip(&mut selected) {
            *on &= def.readable_by(self.user);
        }
        let mut on = selected.clone();
        for (def, _) in defs.iter().zip(&selected).filter(|(_, sel)| **sel) {
            for (i, other) in defs.iter().enumerate() {
                if def.implies.contains(&other.name) && other.readable_by(self.user) {
                    on[i] = true;
                }
            }
        }
        for (i, def) in defs.iter().enumerate() {
            if def.mandatory && def.readable_by(self.user) {
                on[i] = true;
            }
        }
        for item in asked.omit.iter().filter(|item| item.sub.is_none()) {
            if let Some(i) = asked.find(&item.name) {
                on[i] = false;
            }
        }
        on
    }

    /// The nested field `i`, sent: the filters given to it, and its own set
    /// when the request selects inside it.
    fn nested_field(
        &mut self,
        asked: &Asked,
        set: &mut FieldSet,
        i: usize,
        child: NestedDef,
    ) -> Result<(), ApiError> {
        let (asked_here, added, removed) = (
            asked
                .fields
                .as_deref()
                .and_then(|items| asked.pick(items, i)),
            asked.pick(&asked.include, i),
            asked.pick(&asked.omit, i),
        );
        let here = join(asked.path, asked.defs[i].name);
        set.filters[i] = nested_filters(&child, [&asked_here, &added], &here)?;
        let spec = Spec {
            fields: asked_here.and_then(|item| item.sub),
            include: added.and_then(|item| item.sub).unwrap_or_default(),
            omit: removed.and_then(|item| item.sub).unwrap_or_default(),
        };
        if !spec.is_empty() {
            set.children[i] = Some(self.resolve(
                (child.fields)(),
                (child.aliases)(),
                Some(&child),
                spec,
                &here,
            )?);
        }
        Ok(())
    }
}

/// The filters `fields` and `include` give a nested list (`here`): each
/// one it names, and its values as its filterset reads them, checked.
/// `None` without any.
fn nested_filters(
    child: &NestedDef,
    items: [&Option<Item>; 2],
    here: &str,
) -> Result<Option<QueryParams>, ApiError> {
    let mut pairs = Vec::new();
    for item in items.into_iter().flatten() {
        add_filters(&mut pairs, item.filters.clone(), here)?;
    }
    if pairs.is_empty() {
        return Ok(None);
    }
    let Some(filters) = child.filters else {
        return Err(ApiError::Internal(format!(
            "`{here}` was given filters and has none"
        )));
    };
    let names = (filters.names)();
    let mut bad: Vec<&str> = pairs
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| !names.iter().any(|n| n == name))
        .collect();
    if !bad.is_empty() {
        bad.sort_unstable();
        let (here, names) = (here.to_string(), bad.join(", "));
        return Err(ApiError::BadRequest(
            Msg::UnknownFilters { here, names }.into(),
        ));
    }
    let params = QueryParams::from_pairs(pairs);
    (filters.check)(&params).map_err(|err| under(err, here))?;
    Ok(Some(params))
}

/// A filter error, its parameters named by their path.
fn under(err: ApiError, path: &str) -> ApiError {
    match err {
        ApiError::Validation(errors) => {
            let named: std::collections::BTreeMap<String, crate::FieldErrors> = errors
                .into_map()
                .into_iter()
                .map(|(name, messages)| (format!("{path}.{name}"), messages))
                .collect();
            ApiError::Validation(named.into())
        }
        ApiError::BadRequest(message) => {
            let (path, inner) = (path.to_string(), Box::new(message));
            ApiError::BadRequest(Msg::AtPath { path, inner }.into())
        }
        other => other,
    }
}
