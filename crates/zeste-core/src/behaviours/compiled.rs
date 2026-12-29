//! [`Compiled`]: a column computed from another on the writes that set
//! it, by a [`Compile`]; a behaviour of the resource and of the model.
//! [`Markdown`] and [`Content`] (feature `markdown`) are the one zeste
//! gives.

use std::marker::PhantomData;

use crate::api::{ApiError, Behaviour, Ctx, Resource};
use crate::query::{Insert, Model, Prefix, Update, Value as Sql};

/// How a [`Compiled`] behaviour computes its column.
pub trait Compile: 'static {
    /// The column written by the clients.
    const SOURCE: &'static str;
    /// The column computed from it.
    const TARGET: &'static str;
    /// The target's value for `source`: called on each write that sets the
    /// source to a text (one that sets it to null empties the target).
    fn compile(source: &str) -> String;
}

/// A column computed from another one on every write that sets it.
pub struct Compiled<C>(PhantomData<C>);

impl<C: Compile> Compiled<C> {
    fn compiled(source: Option<&Sql>) -> Option<String> {
        match source? {
            Sql::Text(source) => Some(C::compile(source)),
            Sql::Null => Some(String::new()),
            _ => None,
        }
    }
}

impl<R: Resource, C: Compile> Behaviour<R> for Compiled<C> {
    type Parameters = ();
    const COLUMNS: &'static [&'static str] = &[C::SOURCE, C::TARGET];
    /// The target, computed when the source is sent (a target sent is
    /// overwritten): a generated input leaves it out, and offers the
    /// source.
    const WRITES: &'static [&'static str] = &[C::TARGET];

    async fn creating(_ctx: &Ctx, insert: Insert<R::Model>) -> Result<Insert<R::Model>, ApiError> {
        Ok(match Self::compiled(insert.literal(C::SOURCE)) {
            Some(target) => {
                insert.value(Prefix::root::<R::Model>().col::<String>(C::TARGET), target)
            }
            None => insert,
        })
    }

    async fn updating(
        _ctx: &Ctx,
        _current: &R::Model,
        update: Update<R::Model>,
    ) -> Result<Update<R::Model>, ApiError> {
        Ok(match Self::compiled(update.literal(C::SOURCE)) {
            Some(target) => update.set(Prefix::root::<R::Model>().col::<String>(C::TARGET), target),
            None => update,
        })
    }
}

/// On the model (`#[model(behaviours(Content))]`): a write that writes the
/// source writes its result.
impl<M: Model, C: Compile> crate::query::ModelBehaviour<M> for Compiled<C> {
    const COLUMNS: &'static [&'static str] = &[C::SOURCE, C::TARGET];
    /// The target, computed when the source is sent (a target sent is
    /// overwritten): a generated input leaves it out, and offers the
    /// source.
    const WRITES: &'static [&'static str] = &[C::TARGET];

    fn inserting(insert: Insert<M>) -> Insert<M> {
        match Self::compiled(insert.literal(C::SOURCE)) {
            Some(target) => insert.value(Prefix::root::<M>().col::<String>(C::TARGET), target),
            None => insert,
        }
    }

    fn updating(update: Update<M>) -> Update<M> {
        match Self::compiled(update.literal(C::SOURCE)) {
            Some(target) => update.set(Prefix::root::<M>().col::<String>(C::TARGET), target),
            None => update,
        }
    }
}

/// Markdown (CommonMark, with GitHub's tables, strikethrough, autolinks and
/// footnotes) to HTML, from `content_src` to `content_html`, with
/// typographic quotes, dashes and ellipses (`'` becomes `’`, `--` `–`), as
/// pandoc writes them. Raw HTML in the source is not kept.
#[cfg(feature = "markdown")]
pub struct Markdown;

#[cfg(feature = "markdown")]
impl Markdown {
    /// The HTML of a markdown text, as [`Content`] writes it.
    pub fn html(source: &str) -> String {
        let mut options = comrak::Options::default();
        options.extension.table = true;
        options.extension.strikethrough = true;
        options.extension.autolink = true;
        options.extension.footnotes = true;
        options.parse.smart = true;
        comrak::markdown_to_html(source, &options)
    }
}

#[cfg(feature = "markdown")]
impl Compile for Markdown {
    const SOURCE: &'static str = "content_src";
    const TARGET: &'static str = "content_html";

    fn compile(source: &str) -> String {
        Markdown::html(source)
    }
}

/// `content_html` rendered from `content_src`, in markdown.
#[cfg(feature = "markdown")]
pub type Content = Compiled<Markdown>;
