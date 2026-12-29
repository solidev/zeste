//! A catalogue written as gettext writes it: comments, then keywords, a
//! blank line between entries, a multi-line text a quoted line per line.

use crate::catalogue::{Catalogue, Entry};
use crate::strings::escape;

impl Catalogue {
    /// The `.po` file's text.
    pub fn write(&self) -> String {
        let blocks: Vec<String> = self.entries.iter().map(entry).collect();
        blocks.join("\n")
    }
}

/// One entry, ending with its line break.
fn entry(entry: &Entry) -> String {
    let mut out = String::new();
    for comment in &entry.comments {
        push_comment(&mut out, "#", comment);
    }
    for extracted in &entry.extracted {
        push_comment(&mut out, "#.", extracted);
    }
    if !entry.references.is_empty() {
        out.push_str(&format!("#: {}\n", entry.references.join(" ")));
    }
    let mut flags: Vec<&str> = Vec::new();
    if entry.fuzzy {
        flags.push("fuzzy");
    }
    flags.extend(entry.flags.iter().map(String::as_str));
    if !flags.is_empty() {
        out.push_str(&format!("#, {}\n", flags.join(", ")));
    }
    let prefix = if entry.obsolete { "#~ " } else { "" };
    if let Some(context) = &entry.context {
        keyword(&mut out, prefix, "msgctxt", context);
    }
    keyword(&mut out, prefix, "msgid", &entry.id);
    if let Some(plural) = &entry.plural {
        keyword(&mut out, prefix, "msgid_plural", plural);
        for (at, form) in entry.strs.iter().enumerate() {
            keyword(&mut out, prefix, &format!("msgstr[{at}]"), form);
        }
    } else {
        keyword(
            &mut out,
            prefix,
            "msgstr",
            entry.strs.first().map_or("", String::as_str),
        );
    }
    out
}

/// `#. text`, `#` alone for an empty line.
fn push_comment(out: &mut String, mark: &str, text: &str) {
    match text.is_empty() {
        true => out.push_str(&format!("{mark}\n")),
        false => out.push_str(&format!("{mark} {text}\n")),
    }
}

/// `msgid "text"`, or `msgid ""` and a line per line of a text that has
/// several.
fn keyword(out: &mut String, prefix: &str, name: &str, text: &str) {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    if lines.len() <= 1 {
        out.push_str(&format!("{prefix}{name} \"{}\"\n", escape(text)));
        return;
    }
    out.push_str(&format!("{prefix}{name} \"\"\n"));
    for line in lines {
        out.push_str(&format!("{prefix}\"{}\"\n", escape(line)));
    }
}
