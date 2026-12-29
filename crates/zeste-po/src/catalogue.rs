//! A catalogue and its entries, as a `.po` file holds them.

use crate::plural::PluralForms;

/// One `.po` file: its entries in the file's order, the header's first
/// (`msgid ""`) when it has one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Catalogue {
    /// Every entry, obsolete ones (`#~`) included.
    pub entries: Vec<Entry>,
}

/// One entry: a text of the code and its translation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    /// `msgctxt`: what tells two equal texts apart (`May` the month).
    pub context: Option<String>,
    /// `msgid`: the master's text (or an id, `home.intro`).
    pub id: String,
    /// `msgid_plural`: the master's plural, for an entry with forms.
    pub plural: Option<String>,
    /// `msgstr`, or `msgstr[0]`, `msgstr[1]`… for a plural.
    pub strs: Vec<String>,
    /// `#,` flags but `fuzzy` (`rust-format`).
    pub flags: Vec<String>,
    /// `#, fuzzy`: a translation to review, taken as missing.
    pub fuzzy: bool,
    /// `#.` lines: what the code says to the translator.
    pub extracted: Vec<String>,
    /// `#:` lines: where the code uses the text (`src/lib.rs:12`).
    pub references: Vec<String>,
    /// `# ` lines: the translator's own comments.
    pub comments: Vec<String>,
    /// `#~`: a text the code no longer has, kept for its translation.
    pub obsolete: bool,
    /// The line of the file where the entry starts (its first comment or
    /// keyword), from 1.
    pub line: usize,
}

impl Entry {
    /// An entry for `id` in `context`, not translated.
    pub fn new(context: Option<&str>, id: &str) -> Entry {
        Entry {
            context: context.map(str::to_owned),
            id: id.to_owned(),
            ..Entry::default()
        }
    }

    /// Whether it is the header: `msgid ""` without a context.
    pub fn is_header(&self) -> bool {
        self.id.is_empty() && self.context.is_none()
    }

    /// Whether it has a translation to use: not fuzzy, not obsolete, and
    /// each of its strings written.
    pub fn is_translated(&self) -> bool {
        !self.fuzzy
            && !self.obsolete
            && !self.strs.is_empty()
            && self.strs.iter().all(|s| !s.is_empty())
    }

    /// Whether it is the entry of `id` in `context`.
    pub fn is(&self, context: Option<&str>, id: &str) -> bool {
        self.context.as_deref() == context && self.id == id
    }
}

impl Catalogue {
    /// The live entry of `id` in `context` (obsolete ones are not).
    pub fn find(&self, context: Option<&str>, id: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|e| !e.obsolete && e.is(context, id))
    }

    /// The header's value of `field` (`Plural-Forms`), when it has one.
    pub fn header(&self, field: &str) -> Option<String> {
        let header = self.entries.iter().find(|e| e.is_header() && !e.obsolete)?;
        let text = header.strs.first()?;
        text.lines().find_map(|line| {
            let (name, value) = line.split_once(':')?;
            (name.trim().eq_ignore_ascii_case(field)).then(|| value.trim().to_owned())
        })
    }

    /// The header's `Plural-Forms`, read: `None` when the header does not
    /// say it, an error when it says it wrong.
    pub fn plural_forms(&self) -> Option<Result<PluralForms, String>> {
        self.header("Plural-Forms")
            .map(|forms| PluralForms::parse(&forms))
    }
}
