//! A library's list of its texts, `locale/<crate>.pot`: every text of
//! its code (contexts, plurals, ids), each `msgstr` empty, as gettext's
//! `xgettext` writes a template (its places by file, not line; no
//! comment: the list is what the code holds, nothing else). The library's
//! build checks each of its calls against it, its generated test the
//! whole list.

use super::Found;
use crate::{Catalogue, Entry};

/// The list's text for the crate's messages `found`.
pub fn pot(found: &[Found]) -> String {
    let mut header = Entry::new(None, "");
    header.strs = vec![
        "MIME-Version: 1.0\nContent-Type: text/plain; charset=UTF-8\n\
        Content-Transfer-Encoding: 8bit\n"
            .to_owned(),
    ];
    let mut entries = vec![header];
    for message in found {
        let place = message
            .place
            .split(':')
            .next()
            .unwrap_or_default()
            .to_owned();
        if let Some(seen) = entries
            .iter_mut()
            .find(|e| e.is(message.context.as_deref(), &message.id))
        {
            if !seen.references.contains(&place) {
                seen.references.push(place);
            }
            continue;
        }
        let mut entry = Entry::new(message.context.as_deref(), &message.id);
        entry.plural = message.plural.clone();
        entry.strs = vec![String::new(); if entry.plural.is_some() { 2 } else { 1 }];
        entry.references = vec![place];
        entries.push(entry);
    }
    Catalogue { entries }.write()
}
