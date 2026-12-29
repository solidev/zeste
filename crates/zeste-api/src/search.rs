//! Search: `?search=term other`.
//!
//! As with DRF's `SearchFilter` (3.15 and later): the value is split on
//! whitespace and commas, a quoted phrase (`"La Porée"`) staying one term;
//! every term must match at least one search field. Matching is
//! case-insensitive. The modes are the lookup prefixes of a real Django
//! application's `EnhancedSearchFilter`.

#[cfg(test)]
mod tests;

use crate::params::RawParams as _;
use zeste_query::{Cond, Expr, Typed, func};

use crate::params::QueryParams;

/// The query parameter a list's search is read from.
pub const SEARCH_PARAM: &str = "search";

/// How a searchable field matches a term: given by the prefix of its name
/// in `#[resource(search(..))]`, as DRF's `search_fields`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Match {
    /// No prefix: the field contains the term.
    Contains,
    /// `^`: the field starts with the term.
    StartsWith,
    /// `=`: the field equals the term.
    Exact,
    /// `&`: contains, ignoring accents on both sides.
    UnaccentContains,
    /// `@`: PostgreSQL full-text match of the term against the field, as
    /// Django's `search` lookup does it: the field's vector made on the
    /// fly, in a configuration (`full_text("french")`) or the server's
    /// default.
    FullText(Option<&'static str>),
    /// `$`: the field matches the term as a regular expression, without
    /// case (PostgreSQL's `~*`). A term the database cannot read is a 400.
    Regex,
    /// `#`: full-text match, ignoring accents on both sides.
    UnaccentFullText(Option<&'static str>),
    /// A stored `tsvector` column matches the term, read as a search box's
    /// (`websearch_to_tsquery`), in the configuration its vector was made
    /// with (`stored("french")`): a GIN index on the column serves it.
    Stored(Option<&'static str>),
}

impl Match {
    /// The PostgreSQL extension the mode needs: `unaccent` for the modes
    /// that ignore accents.
    pub fn extension(self) -> Option<&'static str> {
        match self {
            Match::UnaccentContains | Match::UnaccentFullText(_) => Some("unaccent"),
            _ => None,
        }
    }
}

/// A field `?search=` looks into.
pub struct SearchField {
    /// Its text: a column, or an expression, made for each term.
    pub expr: std::sync::Arc<dyn Fn() -> Typed<String> + Send + Sync>,
    /// How it matches a term.
    pub mode: Match,
    /// A field of a tree model the row points at
    /// (`#[search(tree(Article::family_id(), Family::name()))]`): `expr` is
    /// the tree's column, and this turns a term's condition on it into one
    /// on the row: its key is in the subtree of the nodes that match. The
    /// row's node, or any of its ancestors, matches: at any depth, one walk
    /// of the tree per term.
    pub tree: Option<fn(Cond) -> Cond>,
}

impl SearchField {
    /// A field searched as it is, in `mode`.
    pub fn new(
        expr: impl Fn() -> Typed<String> + Send + Sync + 'static,
        mode: Match,
    ) -> SearchField {
        SearchField {
            expr: std::sync::Arc::new(expr),
            mode,
            tree: None,
        }
    }
}

use zeste_query::like_escape;

/// `to_tsvector([config,] COALESCE(field, '')) @@ plainto_tsquery([config,]
/// term)`, both sides through `unaccent` when `unaccent`.
fn full_text(
    field: Typed<String>,
    term: &str,
    unaccent: bool,
    config: Option<&'static str>,
) -> Cond {
    let (field, term) = match unaccent {
        true => (
            func::coalesce((field, "")).unaccent(),
            Typed::text(term).unaccent(),
        ),
        false => (func::coalesce((field, "")), Typed::text(term)),
    };
    let configured = |arg: Expr| match config {
        Some(config) => vec![regconfig(config), arg],
        None => vec![arg],
    };
    let document = Expr::Func("to_tsvector", configured(field.into_expr()));
    let query = Expr::Func("plainto_tsquery", configured(term.into_expr()));
    Cond::Expr(Expr::Infix(Box::new(document), "@@", Box::new(query)))
}

/// `$1::text::regconfig`.
fn regconfig(config: &'static str) -> Expr {
    let text = Expr::Cast(Box::new(Typed::text(config).into_expr()), "text");
    Expr::Cast(Box::new(text), "regconfig")
}

/// A stored vector matches the term: `column @@ websearch_to_tsquery(..)`.
fn stored(field: Typed<String>, term: &str, config: Option<&'static str>) -> Cond {
    let query = match config {
        Some(config) => zeste_query::text_search::TsQuery::websearch(term).config(config),
        None => zeste_query::text_search::TsQuery::websearch(term),
    };
    let query = query.into_expr();
    Cond::Expr(Expr::Infix(
        Box::new(field.into_expr()),
        "@@",
        Box::new(query),
    ))
}

impl SearchField {
    fn matches(&self, raw: &str) -> Cond {
        let cond = self.matches_field(raw);
        match self.tree {
            Some(tree) => tree(cond),
            None => cond,
        }
    }

    fn matches_field(&self, raw: &str) -> Cond {
        let field = (self.expr)();
        // `UPPER(field) LIKE UPPER(pattern)`, as Django writes its
        // case-insensitive lookups on PostgreSQL, rather than `ILIKE`: the
        // same rows (but for rare letters, the Turkish dotted i), and faster
        // in a non-C locale, where `ILIKE` lowercases both sides on every
        // row (1.6× on a table of French communes, fr_FR.utf8). The pattern is
        // uppercased once.
        let term = like_escape(raw);
        let like = |field: Typed<String>, pattern: String| {
            field.upper().like(Typed::text(pattern).upper())
        };
        match self.mode {
            Match::FullText(config) => full_text(field, raw, false, config),
            Match::UnaccentFullText(config) => full_text(field, raw, true, config),
            Match::Stored(config) => stored(field, raw, config),
            Match::Regex => Cond::Expr(Expr::Infix(
                Box::new(field.into_expr()),
                "~*",
                Box::new(Typed::text(raw).into_expr()),
            )),
            Match::Contains => like(field, format!("%{term}%")),
            Match::StartsWith => like(field, format!("{term}%")),
            Match::Exact => like(field, term),
            Match::UnaccentContains => field
                .unaccent()
                .upper()
                .like(Typed::text(format!("%{term}%")).unaccent().upper()),
        }
    }
}

/// The condition for the request's search terms, if it has any.
pub fn condition(fields: &[SearchField], params: &QueryParams) -> Option<Cond> {
    if fields.is_empty() {
        return None;
    }
    let raw = params.get(SEARCH_PARAM)?;
    let terms = split_terms(raw);
    if terms.is_empty() {
        return None;
    }
    // One condition per term: any of the fields (there is one at least).
    let per_term = terms
        .into_iter()
        .filter_map(|term| fields.iter().map(|f| f.matches(&term)).reduce(|a, b| a | b));
    per_term.reduce(|a, b| a & b)
}

/// DRF's `search_smart_split`: Django's `smart_split` (whitespace, a
/// quoted string staying one piece), then each piece that is not a quoted
/// phrase split on commas.
pub fn split_terms(raw: &str) -> Vec<String> {
    let raw = raw.replace('\0', "");
    let mut pieces: Vec<String> = Vec::new();
    let mut piece = String::new();
    let mut quote: Option<char> = None;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                piece.push(c);
                if c == '\\' {
                    if let Some(next) = chars.next() {
                        piece.push(next);
                    }
                } else if c == q {
                    quote = None;
                }
            }
            None if c.is_whitespace() => {
                if !piece.is_empty() {
                    pieces.push(std::mem::take(&mut piece));
                }
            }
            None => {
                if c == '"' || c == '\'' {
                    quote = Some(c);
                }
                piece.push(c);
            }
        }
    }
    if !piece.is_empty() {
        pieces.push(piece);
    }
    let mut terms = Vec::new();
    for piece in pieces {
        let piece = piece.trim_matches(',');
        let mut chars = piece.chars();
        let (first, last) = (chars.next(), piece.chars().last());
        if let Some(q @ ('"' | '\'')) = first
            && piece.len() >= 2
            && first == last
        {
            // A quoted phrase: one term, its quotes and escapes removed.
            let inner = &piece[1..piece.len() - 1];
            terms.push(
                inner
                    .replace(&format!("\\{q}"), &q.to_string())
                    .replace("\\\\", "\\"),
            );
        } else {
            terms.extend(
                piece
                    .split(',')
                    .map(str::trim)
                    .filter(|t| !t.is_empty())
                    .map(str::to_owned),
            );
        }
    }
    terms
}
