//! A catalogue brought up to the code's messages: new ones added with an
//! empty translation, the others' translations kept, the ones the code
//! lost marked obsolete (`#~`), in the order the code has them.

use zeste_po::{Catalogue, Entry, PluralForms};

use zeste_po::found::Found;

/// What a catalogue is for.
pub struct Target<'a> {
    /// Its language.
    pub code: &'a str,
    /// The crate's master: its file holds the ids only.
    pub master: &'a str,
}

/// What changed in a catalogue.
#[derive(Debug, Default, PartialEq)]
pub struct Changes {
    /// Messages added.
    pub added: usize,
    /// Messages the code no longer has, marked obsolete.
    pub gone: usize,
}

/// `existing` (or a new file) with the messages `found`.
pub fn update(
    existing: Option<&Catalogue>,
    found: &[Found],
    target: &Target<'_>,
) -> (Catalogue, Changes) {
    let mut changes = Changes::default();
    let old = existing.cloned().unwrap_or_else(|| new_file(target.code));
    let forms = old
        .plural_forms()
        .and_then(Result::ok)
        .or_else(|| PluralForms::parse(zeste_po::default_plural_forms(target.code)).ok())
        .map_or(2, |f| f.count);
    let mut entries: Vec<Entry> = old
        .entries
        .iter()
        .filter(|e| e.is_header())
        .cloned()
        .collect();
    for message in merged(found, target) {
        let before = old
            .entries
            .iter()
            .find(|e| e.is(message.context.as_deref(), &message.id));
        if before.is_none() {
            changes.added += 1;
        }
        entries.push(entry(before, &message, target, forms));
    }
    for gone in old.entries.iter().filter(|e| !e.is_header()) {
        let kept = entries
            .iter()
            .any(|e| e.is(gone.context.as_deref(), &gone.id));
        if !kept {
            changes.gone += usize::from(!gone.obsolete);
            entries.push(Entry {
                obsolete: true,
                references: Vec::new(),
                ..gone.clone()
            });
        }
    }
    (Catalogue { entries }, changes)
}

/// The messages of the file, each once, its places gathered: the ids
/// only in the master's file.
fn merged(found: &[Found], target: &Target<'_>) -> Vec<Found> {
    let mut out: Vec<Found> = Vec::new();
    let wanted = found
        .iter()
        .filter(|f| f.is_id || target.code != target.master);
    for message in wanted {
        match out
            .iter_mut()
            .find(|m| m.context == message.context && m.id == message.id)
        {
            Some(seen) => {
                seen.place = format!("{} {}", seen.place, message.place);
                if seen.comments.is_empty() {
                    seen.comments = message.comments.clone();
                }
            }
            None => out.push(message.clone()),
        }
    }
    out
}

/// The entry of a message: its earlier one's translation, the code's
/// places, comments and plural.
fn entry(before: Option<&Entry>, message: &Found, target: &Target<'_>, forms: usize) -> Entry {
    let mut entry = before
        .cloned()
        .unwrap_or_else(|| Entry::new(message.context.as_deref(), &message.id));
    if entry.plural.is_some() != message.plural.is_some() || entry.strs.is_empty() {
        let count = if message.plural.is_some() { forms } else { 1 };
        entry.strs = vec![String::new(); count];
    }
    entry.obsolete = false;
    entry.plural = message.plural.clone();
    entry.references = message
        .place
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    entry.extracted = message.comments.clone();
    let master = target.code == target.master;
    if message.is_id && !(master && entry.is_translated()) {
        entry.extracted.push(match master {
            true => "An id: write the master's text here.".to_owned(),
            false => format!(
                "An id: the master's text is in locale/{}.po.",
                target.master
            ),
        });
    }
    entry
}

/// A new file's header: its language and its plural rule.
fn new_file(code: &str) -> Catalogue {
    let header = format!(
        "Language: {code}\nMIME-Version: 1.0\nContent-Type: text/plain; charset=UTF-8\n\
         Content-Transfer-Encoding: 8bit\nPlural-Forms: {}\n",
        zeste_po::default_plural_forms(code)
    );
    let mut entry = Entry::new(None, "");
    entry.strs = vec![header];
    Catalogue {
        entries: vec![entry],
    }
}
