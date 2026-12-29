//! The book's pages, in the order of its summary, and the two files made
//! of them: `llms.txt`, an index, and `llms-full.txt`, the whole text.

use std::fmt::Write as _;

use serde_json::Value;

use crate::links;

/// What the files say of the book.
pub struct Info<'a> {
    pub title: &'a str,
    pub description: &'a str,
    pub version: &'a str,
}

/// A part's title, or a page.
#[derive(Debug, PartialEq)]
pub enum Item {
    Part(String),
    Page {
        /// Its name, after its parents': `Queries: Conditions`.
        name: String,
        /// Its path in the book, `queries/conditions.md`.
        path: String,
        /// Its text, includes expanded, links from the book's root.
        content: String,
    },
}

/// The book's parts and pages, but those of `exclude` (paths in the book).
pub fn read(book: &Value, exclude: &[&str]) -> Result<Vec<Item>, String> {
    // `items` from mdbook 0.5, `sections` before it.
    let items = book.get("items").or_else(|| book.get("sections")).ok_or(
        "book-llms: the book has neither `items` (mdbook 0.5) nor `sections` (mdbook 0.4)",
    )?;
    let mut out = Vec::new();
    walk(items, "", exclude, &mut out);
    Ok(out)
}

/// The items of one level, and their sub-chapters.
fn walk(items: &Value, parent: &str, exclude: &[&str], out: &mut Vec<Item>) {
    for item in items.as_array().into_iter().flatten() {
        if let Some(title) = item.get("PartTitle").and_then(Value::as_str) {
            out.push(Item::Part(title.to_string()));
            continue;
        }
        let Some(chapter) = item.get("Chapter") else {
            continue;
        };
        let title = chapter["name"].as_str().unwrap_or_default();
        let name = if parent.is_empty() {
            title.to_string()
        } else {
            format!("{parent}: {title}")
        };
        // A draft chapter has no path, and no page.
        if let Some(path) = chapter["path"].as_str()
            && !exclude.contains(&path)
        {
            let content = chapter["content"].as_str().unwrap_or_default();
            out.push(Item::Page {
                name: name.clone(),
                path: path.to_string(),
                content: links::rewrite(content, path),
            });
        }
        walk(&chapter["sub_items"], title, exclude, out);
    }
}

/// `llms.txt`: the book's pages by part, each linked with its first
/// sentence.
pub fn index(info: &Info, items: &[Item]) -> String {
    let mut out = header(info);
    let _ = writeln!(
        out,
        "Start with [AGENTS.md](AGENTS.md): the rules and the canonical code of a zeste \
         application, short enough to keep in an agent's context. \
         [llms-full.txt](llms-full.txt) is every page below in one file.\n"
    );
    let mut part = false;
    for item in items {
        match item {
            Item::Part(title) => {
                let _ = writeln!(out, "\n## {title}\n");
                part = true;
            }
            Item::Page {
                name,
                path,
                content,
            } => {
                if !part {
                    let _ = writeln!(out, "## Start\n");
                    part = true;
                }
                let link = links::resolve(path, "", "");
                match first_sentence(content) {
                    Some(sentence) => {
                        let _ = writeln!(out, "- [{name}]({link}): {sentence}");
                    }
                    None => {
                        let _ = writeln!(out, "- [{name}]({link})");
                    }
                }
            }
        }
    }
    out
}

/// `llms-full.txt`: every page, in the summary's order.
pub fn full(info: &Info, items: &[Item]) -> String {
    let mut out = header(info);
    let _ = writeln!(
        out,
        "Every page of the book, in the order of its summary. The links are \
         relative to the book's root: `queries/conditions.html` is a page, \
         `api/` the API documentation. A page starts with a comment that \
         names it. The short instructions for coding agents are AGENTS.md, \
         next to this file.\n"
    );
    for item in items {
        if let Item::Page { path, content, .. } = item {
            let _ = writeln!(out, "\n<!-- page: {} -->\n", links::resolve(path, "", ""));
            out.push_str(content.trim_end());
            out.push('\n');
        }
    }
    out
}

/// The head both files share: the title, the description, what wrote it.
fn header(info: &Info) -> String {
    format!(
        "# {}\n\n> {}\n\nThe book of zeste {}, for a coding agent that writes an application \
         with zeste. Written from the book's pages when the book is built \
         (`make book`, tools/book-llms).\n\n",
        info.title, info.description, info.version
    )
}

/// The first sentence of a page's first paragraph, without its links'
/// targets: what `llms.txt` says of the page.
pub fn first_sentence(content: &str) -> Option<String> {
    let paragraph: Vec<&str> = content
        .lines()
        .map(str::trim)
        .skip_while(|line| line.is_empty() || line.starts_with('#'))
        .take_while(|line| !line.is_empty())
        .collect();
    let first = paragraph.first()?;
    if first.starts_with(['`', '|', '<', '>', '-', '!', '{']) {
        return None;
    }
    let text = unlink(&paragraph.join(" "));
    let end = text.find(". ").map_or(text.len(), |i| i + 1);
    Some(text[..end].trim_end_matches(':').to_string())
}

/// `[text](target)` as `text`.
fn unlink(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("](") {
        let Some(end) = rest[start..].find(')') else {
            break;
        };
        let before = &rest[..start];
        match before.rfind('[') {
            Some(open) => {
                out.push_str(&before[..open]);
                out.push_str(&before[open + 1..]);
            }
            None => out.push_str(before),
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}
