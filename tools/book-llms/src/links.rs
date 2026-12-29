//! A page's links, made relative to the book's root: in `llms-full.txt`
//! every page is in one file at the root, so `conditions.md#null` of
//! `queries/running.md` becomes `queries/conditions.html#null`, and
//! `../api/zeste/index.html` becomes `api/zeste/index.html`.

/// The page's text with its Markdown links (`](target)`) rewritten. Fenced
/// code is left as it is.
pub fn rewrite(content: &str, page: &str) -> String {
    let dir = page.rsplit_once('/').map_or("", |(dir, _)| dir);
    let html = html_name(page);
    let mut fenced = false;
    let mut out = String::with_capacity(content.len());
    for line in content.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
        }
        if fenced || trimmed.starts_with("```") {
            out.push_str(line);
        } else {
            out.push_str(&rewrite_line(line, dir, &html));
        }
    }
    out
}

/// One line's links.
fn rewrite_line(line: &str, dir: &str, html: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find("](") {
        let (before, after) = rest.split_at(start + 2);
        out.push_str(before);
        let Some(end) = after.find(')') else {
            rest = after;
            break;
        };
        // A title after the target (`](url "title")`) is kept as written.
        let (target, title) = after[..end]
            .split_once(' ')
            .map_or((&after[..end], ""), |(t, rest)| (t, rest));
        out.push_str(&resolve(target, dir, html));
        if !title.is_empty() {
            out.push(' ');
            out.push_str(title);
        }
        out.push(')');
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// A link's target, from the book's root. An absolute URL, a path from the
/// site's root and a mail address are left as they are.
pub fn resolve(target: &str, dir: &str, html: &str) -> String {
    if target.is_empty()
        || target.contains("://")
        || target.starts_with('/')
        || target.starts_with("mailto:")
    {
        return target.to_string();
    }
    if target.starts_with('#') {
        return format!("{html}{target}");
    }
    let (path, anchor) = target
        .split_once('#')
        .map_or((target, String::new()), |(p, a)| (p, format!("#{a}")));
    let joined = if dir.is_empty() {
        path.to_string()
    } else {
        format!("{dir}/{path}")
    };
    format!("{}{anchor}", html_name(&normalize(&joined)))
}

/// A page's path as mdbook publishes it: `.md` becomes `.html`.
fn html_name(path: &str) -> String {
    match path.strip_suffix(".md") {
        Some(stem) => format!("{stem}.html"),
        None => path.to_string(),
    }
}

/// `a/./b/../c` as `a/c`. A `..` above the root is kept: it leaves the
/// book, as it did from the page.
fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}
