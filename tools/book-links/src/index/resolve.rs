//! What a chapter's path names: an item, maybe of a kind (`derive@…`), or a
//! member of one (`Query::select`), found on its parent's page by anchor.

use super::{Index, Item};

/// A page, and an anchor on it for a member.
type Found = (String, Option<String>);

impl Index {
    /// The page (and anchor) of a path: an item, or a member of one
    /// (`Query::select`, `Cond::And`).
    pub(crate) fn resolve(&self, written: &str) -> Result<Found, String> {
        let (kind, path) = written_kind(written)?;
        let member_kind = matches!(kind, Some("method" | "variant" | "field"));
        if !member_kind && let Some(found) = self.item(written, path, kind)? {
            return Ok(found);
        }
        if (kind.is_none() || member_kind)
            && let Some(found) = self.member(path, kind)
        {
            return Ok(found);
        }
        Err(format!(
            "`{written}` resolves to nothing in the API documentation"
        ))
    }

    /// The one item `path` names (of `kind`, when given); an error when it
    /// names several, `None` when none.
    fn item(&self, written: &str, path: &str, kind: Option<&str>) -> Result<Option<Found>, String> {
        let items = self.lookup(path, kind, 0);
        match items.len() {
            0 => Ok(None),
            1 => Ok(Some((items[0].file.clone(), None))),
            _ => {
                let choices: Vec<String> =
                    items.iter().map(|i| format!("{}@{path}", i.kind)).collect();
                Err(format!(
                    "`{written}` names {} items: write {}",
                    items.len(),
                    choices.join(" or ")
                ))
            }
        }
    }

    /// A member: the parent's page, and the member's anchor on it.
    fn member(&self, path: &str, kind: Option<&str>) -> Option<Found> {
        let (parent, member) = path.rsplit_once("::")?;
        let parents: Vec<Item> = self
            .lookup(parent, None, 0)
            .into_iter()
            .filter(|i| {
                matches!(
                    i.kind.as_str(),
                    "struct" | "enum" | "trait" | "union" | "type"
                )
            })
            .collect();
        let [parent] = parents.as_slice() else {
            return None;
        };
        let html = std::fs::read_to_string(self.docs.join(&parent.file)).unwrap_or_default();
        let prefixes: &[&str] = match kind {
            Some("method") => &["method", "tymethod"],
            Some("variant") => &["variant"],
            Some("field") => &["structfield"],
            _ => &[
                "method",
                "tymethod",
                "variant",
                "structfield",
                "associatedtype",
                "associatedconstant",
            ],
        };
        prefixes.iter().find_map(|prefix| {
            let anchor = format!("{prefix}.{member}");
            html.contains(&format!("id=\"{anchor}\""))
                .then(|| (parent.file.clone(), Some(anchor)))
        })
    }
}

/// The kind a path is written with (`derive@zeste::Model`, `zeste::x!` a
/// macro), in rustdoc's words, and the path without it.
fn written_kind(written: &str) -> Result<(Option<&str>, &str), String> {
    let (kind, path) = match written.split_once('@') {
        Some((kind, path)) => (Some(kind), path),
        None => (None, written),
    };
    let (kind, path) = match (kind, path) {
        (None, p) if p.ends_with('!') => (Some("macro"), &p[..p.len() - 1]),
        (None, p) if p.ends_with("()") => (None, &p[..p.len() - 2]),
        (k, p) => (k, p.trim_end_matches("()")),
    };
    let kind = kind.map(|k| match k {
        "const" => "constant",
        "function" => "fn",
        "module" => "mod",
        "derive" | "macro" | "struct" | "enum" | "trait" | "fn" | "type" | "constant" | "attr"
        | "static" | "union" | "mod" | "method" | "variant" | "field" => k,
        _ => "?",
    });
    if kind == Some("?") {
        return Err(format!(
            "`{written}`: unknown kind before `@` (struct, enum, trait, derive, macro, fn, type, const, attr, mod, method, variant, field)"
        ));
    }
    Ok((kind, path))
}
