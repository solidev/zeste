//! PostgreSQL's full-text search on a stored `tsvector`: what Django's
//! `SearchVectorField`, `SearchQuery` and `SearchRank` do, typed.
//!
//! ```ignore
//! # // from: examples/queries/src/searching.rs#text-search
//! let q = TsQuery::websearch(text).config("french");
//! let query = Query::<Article>::new()
//!     .filter(Article::search().matches(q.clone()))
//!     .order_by([Article::search().rank_cd(q).desc()]);
//! ```
//!
//! `matches` is `@@`, which a GIN index on the column serves
//! (`#[index(gin(search))]`). The column's type belongs to the database
//! layer (`TsVector`), which marks itself with [`TsVectorType`].

use crate::expr::{Cond, Expr};
use crate::path::{Nullity, Path, Typed};
use crate::value::Value;

/// A column type holding a `tsvector`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a `tsvector`: a stored search mode reads a `TsVector` column",
    label = "`stored(..)` searches a column of type `TsVector`",
    note = "a text column is searched with `full_text`, which makes its vector on the fly"
)]
pub trait TsVectorType {}

/// How the text of a query is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Syntax {
    /// `websearch_to_tsquery`: what a search box sends: words, `"a
    /// phrase"`, `or`, `-word`. Never an error.
    Web,
    /// `plainto_tsquery`: every word.
    Plain,
    /// `phraseto_tsquery`: the words, in that order.
    Phrase,
    /// `to_tsquery`: PostgreSQL's own syntax (`gare & !nord`); one that
    /// does not read is an error of the database.
    Raw,
}

/// A full-text query: its text, how it is read, and the configuration
/// (`french`, a custom `fr_unaccent`) its words are normalized with: the
/// server's default (`default_text_search_config`) without one. Django's
/// `SearchQuery(text, search_type=…, config=…)`.
#[derive(Debug, Clone, PartialEq)]
pub struct TsQuery {
    syntax: Syntax,
    text: String,
    config: Option<&'static str>,
}

impl TsQuery {
    /// What a search box sends (`websearch_to_tsquery`): words, quoted
    /// phrases, `or`, `-word`; any text reads.
    pub fn websearch(text: impl Into<String>) -> TsQuery {
        TsQuery::new(Syntax::Web, text)
    }

    /// Every word (`plainto_tsquery`).
    pub fn plain(text: impl Into<String>) -> TsQuery {
        TsQuery::new(Syntax::Plain, text)
    }

    /// The words, next to each other in that order (`phraseto_tsquery`).
    pub fn phrase(text: impl Into<String>) -> TsQuery {
        TsQuery::new(Syntax::Phrase, text)
    }

    /// PostgreSQL's syntax (`to_tsquery`: `gare & !nord`, `voyag:*`). Not
    /// for what a user types: a text that does not read is an error.
    pub fn raw(text: impl Into<String>) -> TsQuery {
        TsQuery::new(Syntax::Raw, text)
    }

    fn new(syntax: Syntax, text: impl Into<String>) -> TsQuery {
        TsQuery {
            syntax,
            text: text.into(),
            config: None,
        }
    }

    /// The text search configuration: the one the column's vector was
    /// made with (`french`, `fr_unaccent`).
    pub fn config(mut self, config: &'static str) -> TsQuery {
        self.config = Some(config);
        self
    }

    /// `websearch_to_tsquery('french'::regconfig, $1)`.
    pub fn into_expr(self) -> Expr {
        let name = match self.syntax {
            Syntax::Web => "websearch_to_tsquery",
            Syntax::Plain => "plainto_tsquery",
            Syntax::Phrase => "phraseto_tsquery",
            Syntax::Raw => "to_tsquery",
        };
        let text = Expr::Lit(Value::Text(self.text));
        Expr::Func(name, with_config(self.config, vec![text]))
    }
}

/// `args`, after the configuration when there is one: a parameter read as
/// text, then cast (`$1::text::regconfig`).
fn with_config(config: Option<&'static str>, args: Vec<Expr>) -> Vec<Expr> {
    let Some(config) = config else {
        return args;
    };
    let config = Expr::Lit(Value::Text(config.to_owned()));
    let config = Expr::Cast(Box::new(Expr::Cast(Box::new(config), "text")), "regconfig");
    std::iter::once(config).chain(args).collect()
}

/// The methods of a `tsvector`, shared by `Path<V>` and `Typed<V>`.
macro_rules! ts_vector_methods {
    ($ty:ident) => {
        impl<V: TsVectorType, N: Nullity> $ty<V, N> {
            /// The vector matches the query (`@@`): Django's
            /// `search_vector=SearchQuery(..)`. A GIN index on the column
            /// serves it.
            pub fn matches(self, query: TsQuery) -> Cond {
                let (left, right) = (self.into_expr(), query.into_expr());
                Cond::Expr(Expr::Infix(Box::new(left), "@@", Box::new(right)))
            }

            /// How well it matches, by the frequency of the words
            /// (`ts_rank`, a `real`): Django's `SearchRank`. `.desc()`
            /// orders the best first.
            pub fn rank(self, query: TsQuery) -> Typed<f32, N> {
                Typed::new(Expr::Func(
                    "ts_rank",
                    vec![self.into_expr(), query.into_expr()],
                ))
            }

            /// How well it matches, the words' closeness counted too
            /// (`ts_rank_cd`, cover density): Django's
            /// `SearchRank(cover_density=True)`.
            pub fn rank_cd(self, query: TsQuery) -> Typed<f32, N> {
                Typed::new(Expr::Func(
                    "ts_rank_cd",
                    vec![self.into_expr(), query.into_expr()],
                ))
            }
        }
    };
}

ts_vector_methods!(Path);

ts_vector_methods!(Typed);

/// `headline`, shared by `Path<String>` and `Typed<String>`.
macro_rules! headline {
    ($ty:ident) => {
        impl<N: Nullity> $ty<String, N> {
            /// The text with the query's words marked (`<b>…</b>`), cut
            /// around them (`ts_headline`, with the query's configuration):
            /// Django's `SearchHeadline`. Computed on the text: select it
            /// for the rows of a page, not to filter.
            pub fn headline(self, query: TsQuery) -> Typed<String, N> {
                let config = query.config;
                let args = with_config(config, vec![self.into_expr(), query.into_expr()]);
                Typed::new(Expr::Func("ts_headline", args))
            }
        }
    };
}

headline!(Path);

headline!(Typed);

/// A stored search mode's column is a `tsvector`: what
/// `#[search(Model::search(), stored("french"))]` checks.
#[doc(hidden)]
pub fn stored_column<V: TsVectorType, N>(_: &Path<V, N>) {}

/// A type held in a text column, which the search modes but `stored` read:
/// `String`, a file's key, a text key, an enum of choices
/// (`#[derive(TextChoices)]` writes it).
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a text: `#[search(..)]` looks into a text column",
    label = "`?search=` compares a text, and this column is not one",
    note = "search it as text with `Model::column().expr().wrap::<String>(\"CAST({{}} AS text)\")`, or filter on it: a `#[derive(FilterSet)]`"
)]
pub trait SearchedText {}

impl SearchedText for String {}

/// A search field's expression, its type checked.
#[doc(hidden)]
pub fn searched<T: SearchedText, N>(field: Typed<T, N>) -> Typed<String> {
    Typed::new(field.into_expr())
}
