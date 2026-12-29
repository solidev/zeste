//! A message looked up in the catalogues: its text in each language, and
//! every check `tr!` promises (values, forms, ids, missing translations
//! under `strict`), said where the code calls it.

use zeste_po::{Entry, PluralForms};

use super::catalogues::{Catalogues, File, Place};
use super::message::{Key, Message};
use super::placeholders;

/// What a language shows.
#[derive(Clone)]
pub enum Arm {
    /// One text.
    Text(String),
    /// A plural: the language's rule, and its forms.
    Forms(PluralForms, Vec<String>),
}

impl Arm {
    /// Its texts.
    pub fn texts(&self) -> &[String] {
        match self {
            Arm::Text(text) => std::slice::from_ref(text),
            Arm::Forms(_, forms) => forms,
        }
    }
}

/// A message in every language.
pub struct Resolved {
    /// The languages translated, by their place in the list (or their
    /// code, in a library).
    pub arms: Vec<(Place, Arm)>,
    /// The master's: what a language without its translation shows.
    pub master: Arm,
    /// A library's text: its key, by which the application's translation
    /// of it is looked up first.
    pub key: Option<u64>,
}

/// The message in each language, checked.
pub fn resolve(message: &Message, catalogues: &Catalogues) -> syn::Result<Resolved> {
    let fail = |why: String| syn::Error::new(message.span, why);
    let master = master_arm(message, catalogues).map_err(fail)?;
    names_given(message, &master, "the text").map_err(fail)?;
    let mut arms = Vec::new();
    for (place, file) in catalogues.places() {
        match translation(message, file).map_err(fail)? {
            Some(arm) => arms.push((place, arm)),
            None if catalogues.strict => return Err(fail(not_translated(message, file))),
            None => {}
        }
    }
    names_used(message, &master, &arms).map_err(fail)?;
    let key = listed(message, catalogues).map_err(fail)?;
    Ok(Resolved { arms, master, key })
}

/// A library's text is in its list (`locale/<crate>.pot`), with its
/// shape: its key. `None` for an application crate's.
fn listed(message: &Message, catalogues: &Catalogues) -> Result<Option<u64>, String> {
    let Some((name, pot)) = &catalogues.pot else {
        return Ok(None);
    };
    let (context, id) = (message.context(), message.id());
    let write = format!("`zeste messages -p {name}` writes it");
    let Some(list) = &pot.catalogue else {
        return Err(format!(
            "a library lists its texts in {}, which it has not: {write}",
            pot.name
        ));
    };
    let Some(entry) = list.find(context.as_deref(), &id) else {
        return Err(format!(
            "`{id}` is not in {}, the library's list of its texts: {write} again",
            pot.name
        ));
    };
    same_shape(message, entry, pot)?;
    Ok(Some(zeste_po::key(name, context.as_deref(), &id)))
}

/// The master's text: the code's, or an id's in the master's file.
fn master_arm(message: &Message, catalogues: &Catalogues) -> Result<Arm, String> {
    match &message.key {
        Key::Text {
            singular,
            plural: None,
        } => Ok(Arm::Text(singular.value())),
        Key::Text {
            singular,
            plural: Some(plural),
        } => Ok(Arm::Forms(
            catalogues.master_forms(),
            vec![singular.value(), plural.value()],
        )),
        Key::Id(id) => id_text(message, &id.value(), catalogues),
    }
}

/// An id's text, which the master's file must hold.
fn id_text(message: &Message, id: &str, catalogues: &Catalogues) -> Result<Arm, String> {
    let file = &catalogues.master_file;
    let entry = file
        .catalogue
        .as_ref()
        .and_then(|c| c.find(message.context().as_deref(), id))
        .ok_or_else(|| {
            format!(
                "the id `{id}` is not in {}, the master's (`{}`): an id's text is written there \
                 (`msgid \"{id}\"`, its `msgstr` the text)",
                file.name, catalogues.master
            )
        })?;
    id_shape(message, id, entry, file)?;
    if !entry.is_translated() {
        return Err(format!(
            "the id `{id}` has no text in {} (line {}), the master's: write it in its `msgstr`",
            file.name, entry.line
        ));
    }
    match message.is_plural() {
        true => forms(entry, file),
        false => Ok(Arm::Text(entry.strs[0].clone())),
    }
}

/// A counted id's master entry is a plural, an id without a count's is
/// not.
fn id_shape(message: &Message, id: &str, entry: &Entry, file: &File) -> Result<(), String> {
    match (message.is_plural(), entry.plural.is_some()) {
        (false, true) => Err(format!(
            "the id `{id}` is counted in {} (line {}): give it its count, `n = …`",
            file.name, entry.line
        )),
        (true, false) => Err(format!(
            "the id `{id}` is counted here, and its entry in {} (line {}) is not: a counted id's \
             entry has `msgid_plural \"{id}\"` and a `msgstr[N]` per form",
            file.name, entry.line
        )),
        _ => Ok(()),
    }
}

/// The translation of the message in `file`, checked; `None` when it has
/// none (no file, no entry, fuzzy, empty).
fn translation(message: &Message, file: &File) -> Result<Option<Arm>, String> {
    let Some(entry) = file
        .catalogue
        .as_ref()
        .and_then(|c| c.find(message.context().as_deref(), &message.id()))
    else {
        return Ok(None);
    };
    same_shape(message, entry, file)?;
    if !entry.is_translated() {
        return Ok(None);
    }
    let arm = match message.is_plural() {
        true => forms(entry, file)?,
        false => Arm::Text(entry.strs[0].clone()),
    };
    let whose = format!(
        "the `{}` translation ({}, line {})",
        file.code, file.name, entry.line
    );
    names_given(message, &arm, &whose)?;
    Ok(Some(arm))
}

/// A plural's forms, as many as the file's rule says.
fn forms(entry: &Entry, file: &File) -> Result<Arm, String> {
    let rule = file.plural_forms()?;
    if entry.strs.len() != rule.count {
        let forms = |n: usize| format!("{n} form{}", if n == 1 { "" } else { "s" });
        return Err(format!(
            "the `{}` translation of `{}` has {}, and the `Plural-Forms` of {} says {} (line {})",
            file.code,
            entry.id,
            forms(entry.strs.len()),
            file.name,
            rule.count,
            entry.line
        ));
    }
    Ok(Arm::Forms(rule, entry.strs.clone()))
}

/// A plural's entry is a plural, a text's is not.
fn same_shape(message: &Message, entry: &Entry, file: &File) -> Result<(), String> {
    match (message.is_plural(), entry.plural.is_some()) {
        (true, false) => Err(format!(
            "`{}` is a plural, and its entry in {} (line {}) is not: it has no `msgid_plural`",
            entry.id, file.name, entry.line
        )),
        (false, true) => Err(format!(
            "`{}` is not a plural, and its entry in {} (line {}) is: it has a `msgid_plural`",
            entry.id, file.name, entry.line
        )),
        _ => Ok(()),
    }
}

/// Each value an arm's texts name is given.
fn names_given(message: &Message, arm: &Arm, whose: &str) -> Result<(), String> {
    for text in arm.texts() {
        for name in placeholders::names(text)? {
            if !message.values.iter().any(|v| v.name == name) {
                return Err(format!(
                    "`{{{name}}}` is in {whose}, and no value gives it: `{name} = …` after the text"
                ));
            }
        }
    }
    Ok(())
}

/// Each value given is named by a text, the plural's count apart.
fn names_used(message: &Message, master: &Arm, arms: &[(Place, Arm)]) -> Result<(), String> {
    let mut used: Vec<String> = Vec::new();
    for arm in std::iter::once(master).chain(arms.iter().map(|(_, arm)| arm)) {
        for text in arm.texts() {
            used.extend(placeholders::names(text)?);
        }
    }
    let count = message.count().ok().flatten().map(|v| v.name.to_string());
    for value in message.values.iter().filter(|_| !message.fields) {
        let name = value.name.to_string();
        if !used.contains(&name) && count.as_ref() != Some(&name) {
            return Err(format!(
                "the value `{name}` is in no text: a value is named in the text or a translation \
                 (`{{{name}}}`)"
            ));
        }
    }
    Ok(())
}

/// What `strict` says of a translation missing.
fn not_translated(message: &Message, file: &File) -> String {
    format!(
        "`{}` is not translated into `{}` ({}), and `translations = \"strict\"` asks for every \
         translation: run `zeste messages`, then translate it",
        message.id(),
        file.code,
        file.name
    )
}
