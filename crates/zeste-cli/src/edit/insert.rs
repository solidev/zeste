//! The other lists the tool wrote and grows: an item of the `vec!` that
//! `schema()` returns (a model's table), a `pub mod` line (a resource's
//! folder), a model's struct before `fn schema`. Each found by `syn`, a
//! line of text inserted, the rest of the file as it was.

use syn::spanned::Spanned;
use syn::{Expr, Item};

use super::{Refused, after_line, find_fn, indent_of, line_text, offset, parse, tail};

/// Inserts `item` in the `vec![…]` that `function` returns.
pub fn vec_insert(source: &str, function: &str, item: &str) -> Result<String, Refused> {
    let file = parse(source)?;
    let f = find_fn(&file, function).ok_or_else(|| format!("there is no `fn {function}()`"))?;
    let Some(Expr::Macro(mac)) = tail(f) else {
        return Err(format!("`{function}()` does not end with `vec![…]`"));
    };
    if !mac.mac.path.is_ident("vec") {
        return Err(format!("`{function}()` does not end with `vec![…]`"));
    }
    let syn::MacroDelimiter::Bracket(bracket) = &mac.mac.delimiter else {
        return Err(format!("`{function}()` does not end with `vec![…]`"));
    };
    let open = offset(source, bracket.span.open().start()) + 1;
    let close = offset(source, bracket.span.close().start());
    let inner = &source[open..close];
    if inner.contains(item) {
        return Ok(source.to_owned());
    }
    let line = bracket.span.open().start().line;
    let indent = indent_of(line_text(source, line)).to_owned();
    let mut out = source.to_owned();
    if inner.trim().is_empty() {
        out.replace_range(open..close, &format!("\n{indent}    {item},\n{indent}"));
    } else if !inner.contains('\n') {
        let trimmed = inner.trim_end();
        let at = open + trimmed.len();
        let text = match trimmed.ends_with(',') {
            true => format!(" {item}"),
            false => format!(", {item}"),
        };
        out.replace_range(at..close, &text);
    } else {
        let last = open + inner.trim_end().len();
        let line_start = source[..close].rfind('\n').map_or(0, |i| i + 1);
        let mut text = String::new();
        if !source[..last].ends_with(',') {
            text.push(',');
        }
        // `]` alone on its line: the item goes on the line before it.
        if source[line_start..close].trim().is_empty() {
            out.insert_str(line_start, &format!("{indent}    {item},\n"));
            out.insert_str(last, &text);
        } else {
            out.insert_str(last, &format!("{text}\n{indent}    {item},"));
        }
    }
    Ok(out)
}

/// Adds `pub mod {name};` after the last module, or before the first item.
pub fn mod_insert(source: &str, name: &str) -> Result<String, Refused> {
    let file = parse(source)?;
    let line = format!("pub mod {name};");
    if file
        .items
        .iter()
        .any(|item| matches!(item, Item::Mod(m) if m.ident == name))
    {
        return Ok(source.to_owned());
    }
    let mut out = source.to_owned();
    let last_mod = file.items.iter().rev().find_map(|item| match item {
        Item::Mod(m) if m.content.is_none() => Some(m.span().end().line),
        _ => None,
    });
    match (last_mod, file.items.first()) {
        (Some(end), _) => out.insert_str(after_line(source, end), &format!("{line}\n")),
        (None, Some(first)) => {
            let at = item_start(source, first);
            out.insert_str(at, &format!("{line}\n\n"));
        }
        (None, None) => {
            if !out.ends_with('\n') && !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("\n{line}\n"));
        }
    }
    Ok(out)
}

/// Where an item starts, with its doc comments and attributes.
fn item_start(source: &str, item: &Item) -> usize {
    let attrs = match item {
        Item::Fn(f) => &f.attrs,
        Item::Struct(s) => &s.attrs,
        Item::Use(u) => &u.attrs,
        Item::Mod(m) => &m.attrs,
        Item::Const(c) => &c.attrs,
        Item::Enum(e) => &e.attrs,
        Item::Impl(i) => &i.attrs,
        _ => return after_line(source, item.span().start().line - 1),
    };
    let line = attrs
        .iter()
        .map(|attr| attr.span().start().line)
        .chain([item.span().start().line])
        .min()
        .unwrap_or(1);
    after_line(source, line - 1)
}

/// Inserts `text` before `fn {function}` (and its doc comments), or at the
/// end of the file without it.
pub fn insert_before_fn(source: &str, function: &str, text: &str) -> Result<String, Refused> {
    let file = parse(source)?;
    let mut out = source.to_owned();
    match file
        .items
        .iter()
        .find(|item| matches!(item, Item::Fn(f) if f.sig.ident == function))
    {
        Some(item) => out.insert_str(item_start(source, item), &format!("{text}\n")),
        None => {
            if !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str(&format!("\n{text}"));
        }
    }
    Ok(out)
}

/// Adds `path` to the derive of the struct `name` (`#[derive(Debug,
/// Clone, Model)]` → `#[derive(Debug, Clone, Model, serde::Serialize)]`),
/// unless it derives it already.
pub fn add_derive(source: &str, name: &str, path: &str) -> Result<String, Refused> {
    let file = parse(source)?;
    let item = file
        .items
        .iter()
        .find_map(|item| match item {
            Item::Struct(s) if s.ident == name => Some(s),
            _ => None,
        })
        .ok_or_else(|| format!("no struct {name}"))?;
    let last = path.rsplit("::").next().unwrap_or(path);
    let derive = item
        .attrs
        .iter()
        .find(|a| a.path().is_ident("derive"))
        .ok_or_else(|| format!("{name} has no `#[derive(..)]`"))?;
    let (start, end) = (
        offset(source, derive.span().start()),
        offset(source, derive.span().end()),
    );
    let text = &source[start..end];
    if text
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|w| w == last)
    {
        return Ok(source.to_owned());
    }
    // `#[derive(…)]`: before its last two characters, `)]`.
    let at = end - 2;
    let mut out = source.to_owned();
    out.insert_str(at, &format!(", {path}"));
    Ok(out)
}
