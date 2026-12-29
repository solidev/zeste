//! A pgvector index read back as the attribute that declares it:
//! `USING hnsw (embedding vector_cosine_ops) WITH (m='16')` becomes
//! `#[index(name = "…", hnsw(embedding, cosine), m = 16)]`. What does not
//! read so (an expression other than a cast, another parameter) stays an
//! index written by hand.

use crate::inspect::names::field;

/// The attribute's parts after its name, when `sql` (what follows `ON
/// <table>`) is an HNSW or IVFFlat index zeste can declare.
pub(super) fn vector_index(sql: &str) -> Option<Vec<String>> {
    let (method, rest) = ["hnsw", "ivfflat"]
        .iter()
        .find_map(|m| Some((*m, sql.strip_prefix(&format!("USING {m} ("))?)))?;
    let (target, rest) = split_target(rest)?;
    let (column, dimensions) = column_and_dimensions(target.0)?;
    let distance = distance(target.1)?;
    let (with, condition) = with_and_condition(rest)?;
    let mut parts = vec![format!("{method}({}, {distance})", field(&column).ok()?)];
    parts.extend(with);
    parts.extend(dimensions.map(|n| format!("dimensions = {n}")));
    parts.extend(condition.map(|c| format!("where = {c:?}")));
    Some(parts)
}

/// `(expr ops) rest` read up to the list's closing parenthesis:
/// `((expr, ops), rest)`.
fn split_target(text: &str) -> Option<((&str, &str), &str)> {
    let mut depth = 0usize;
    for (at, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 0 => {
                let (expr, ops) = text[..at].trim().rsplit_once(' ')?;
                return Some(((expr.trim(), ops), text[at + 1..].trim()));
            }
            ')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// `embedding`, or `((embedding)::vector(1024))`: the column, and the
/// dimension it is cast to.
fn column_and_dimensions(expr: &str) -> Option<(String, Option<u16>)> {
    let bare = expr.trim_matches('"');
    if !expr.contains('(') {
        return Some((bare.to_owned(), None));
    }
    let inner = expr.strip_prefix('(')?.strip_suffix(')')?;
    let (column, cast) = inner.split_once("::")?;
    let column = column.trim_matches(|c| c == '(' || c == ')' || c == '"');
    let n = cast.split_once('(')?.1.strip_suffix(')')?.parse().ok()?;
    Some((column.to_owned(), Some(n)))
}

/// `vector_cosine_ops` → `cosine`.
fn distance(ops: &str) -> Option<&'static str> {
    let kind = ops
        .strip_prefix("vector_")
        .or(ops.strip_prefix("halfvec_"))?;
    Some(match kind {
        "l2_ops" => "l2",
        "cosine_ops" => "cosine",
        "ip_ops" => "inner_product",
        "l1_ops" => "l1",
        _ => return None,
    })
}

/// `WITH (m='16', ef_construction='64') WHERE (…)`: `m = 16`, … and the
/// condition, its outer parentheses removed.
fn with_and_condition(rest: &str) -> Option<(Vec<String>, Option<String>)> {
    let (with, condition) = match rest.split_once("WHERE ") {
        Some((with, condition)) => (with.trim(), Some(condition.trim())),
        None => (rest.trim(), None),
    };
    let mut params = Vec::new();
    if let Some(list) = with.strip_prefix("WITH (") {
        for pair in list.strip_suffix(')')?.split(',') {
            let (key, value) = pair.split_once('=')?;
            let key = key.trim();
            if !["m", "ef_construction", "lists"].contains(&key) {
                return None;
            }
            let value: u32 = value.trim().trim_matches('\'').parse().ok()?;
            params.push(format!("{key} = {value}"));
        }
    } else if !with.is_empty() {
        return None;
    }
    let condition = condition.map(|c| {
        let c = c
            .strip_prefix('(')
            .and_then(|c| c.strip_suffix(')'))
            .unwrap_or(c);
        c.to_owned()
    });
    Some((params, condition))
}

#[cfg(test)]
mod tests {
    use super::vector_index;

    #[test]
    fn indexes_read_back_as_attributes() {
        let read = |sql| vector_index(sql).map(|p| p.join(", "));
        assert_eq!(
            read("USING hnsw (embedding vector_cosine_ops) WITH (m='16', ef_construction='64')"),
            Some("hnsw(embedding, cosine), m = 16, ef_construction = 64".to_owned())
        );
        assert_eq!(
            read("USING ivfflat (embedding vector_cosine_ops) WITH (lists='200')"),
            Some("ivfflat(embedding, cosine), lists = 200".to_owned())
        );
        assert_eq!(
            read(
                "USING hnsw (((free)::halfvec(1024)) halfvec_ip_ops) \
                 WHERE (model = 'small'::text)"
            ),
            Some(
                "hnsw(free, inner_product), dimensions = 1024, where = \"model = 'small'::text\""
                    .to_owned()
            )
        );
        assert_eq!(read("USING btree (name)"), None);
        assert_eq!(read("USING hnsw (lower(name) vector_l2_ops)"), None);
    }
}
