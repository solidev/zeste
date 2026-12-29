//! Behaviours several resources share (feature `behaviours`; markdown with
//! `markdown`).
//!
//! ```ignore
//! # // from: examples/services/src/articles/model.rs#model
//! /// An article: when it was created and changed, its flags, its text in
//! /// markdown and in HTML are the behaviours' columns.
//! #[zeste::with_fields(
//!     zeste::behaviours::tracking,
//!     zeste::behaviours::flags,
//!     zeste::behaviours::content
//! )]
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "lab_article")]
//! #[index(hnsw(embedding, cosine))]
//! #[embed(text = ArticleText, into = embedding, model = embedding_model, stored_text = embedded_text)]
//! pub struct Article {
//!     pub id: ArticleId,
//!     #[column(max_length = 200)]
//!     pub name: String,
//!     /// What it says, as a vector; by which model, from which text.
//!     #[column(sql = "vector(8)")]
//!     pub embedding: Option<Vector>,
//!     pub embedding_model: Option<String>,
//!     pub embedded_text: Option<String>,
//! }
//!
//! # // from: examples/services/src/articles/views.rs#resource
//! /// Everyone reads the articles; the staff writes them.
//! #[derive(Resource)]
//! #[resource(model = Article, path = "articles", out = ArticleOut, input = ArticleIn,
//!            behaviours(Tracking, Flags<ArticleFlags>, Content),
//!            similar(embedding, cosine, public, max_rows = 10))]
//! #[rule(staff)]
//! #[rule(anyone, actions(list, retrieve, get_flags, similar))]
//! #[ordering(by(id, name), default("name"))]
//! pub struct ArticleResource;
//! ```
//!
//! | Behaviour | Columns (a field group) | Writes on a creation | Does |
//! | --- | --- | --- | --- |
//! | [`Tracking`] | `created`, `updated` ([`tracking`]) | both | sets both on a creation, `updated` on a change |
//! | [`Flags`] | `flags` ([`flags`]) | none | the filter `?flags=a,b` (has both), the actions `add_flag`, `remove_flag` (`{"flag": "a"}` or `{"flags": […]}`, answered `{"flags": […]}`) and `get_flags` (how many objects have each, `[{"flag", "count"}]`, kept by the cache); `Flags<H>` leaves out of the counts the flags whose prefixes [`HiddenFlags`] `H` names, unless `?full_flags` |
//! | [`Compiled`] | its source and its result | its result | on a write that sets the source, the result computed by a [`Compile`] |
//! | [`Content`] | `content_src`, `content_html` ([`content`]) | `content_html` | `Compiled` with markdown (`markdown` feature) |
//!
//! A behaviour's columns are what it needs (`COLUMNS`); what it writes on
//! every creation, whatever the client sent (`WRITES`), is said apart: an
//! input generated from the model (`#[zeste::input]`) leaves those out, and
//! offers the others (`flags`, `content_src`), which the client writes.
//!
//! A resource whose model lacks a behaviour's columns does not compile:
//!
//! ```compile_fail
//! use zeste::behaviours::Flags;
//! use zeste::prelude::*;
//! use zeste::{Resource, Serializer};
//!
//! #[derive(Debug, Clone, Model)]
//! #[model(table = "note")]
//! pub struct Note {
//!     pub id: i64,
//!     pub text: String,
//! }
//!
//! #[derive(Debug, Clone, Serializer)]
//! #[serializer(model = Note)]
//! pub struct NoteOut {
//!     pub id: Option<i64>,
//! }
//!
//! #[derive(Resource)]
//! #[resource(model = Note, path = "notes", out = NoteOut, behaviours(Flags))]
//! #[rule(superuser)]
//! pub struct NoteResource; // error: `Flags` needs columns the model does not have
//! ```
//!
//! A behaviour's actions follow the resource's rules, by their names.
//! Put a GIN index on `flags` for the filter on a large table:
//! `#[index(name = "…_flags_idx", sql = "USING gin (flags)")]`.
//!
//! This file holds the field groups and [`Tracking`]; the rest:
//!
//! - `flagging.rs`: [`Flags`], its filter and its actions, and
//!   [`HiddenFlags`] in `flagging/hidden.rs`;
//! - `compiled.rs`: [`Compiled`] and [`Compile`], with [`Markdown`] and
//!   [`Content`] (feature `markdown`).

use jiff::Timestamp;

use crate::api::{ApiError, Behaviour, Ctx, Resource};
use crate::query::{Insert, Model, Prefix, Update};

mod compiled;
mod flagging;

pub use compiled::{Compile, Compiled};
#[cfg(feature = "markdown")]
pub use compiled::{Content, Markdown};
pub use flagging::{AllFlags, Flags, FlagsParams, HiddenFlags};

// `created` and `updated`, for [`Tracking`]. (`#[with_fields(zeste::behaviours::tracking)]`)
crate::field_group!(
    pub tracking {
        #[column(db_default = "now()")]
        pub created: ::zeste::db::jiff::Timestamp,
        #[column(db_default = "now()")]
        pub updated: ::zeste::db::jiff::Timestamp,
    }
);

// `flags`, for [`Flags`]. (`#[with_fields(zeste::behaviours::flags)]`)
crate::field_group!(
    pub flags {
        #[column(max_length = 30, db_default = "'{}'")]
        pub flags: Vec<String>,
    }
);

// `content_src` and `content_html`, for [`Content`]. (`#[with_fields(zeste::behaviours::content)]`)
crate::field_group!(
    pub content {
        #[column(db_default = "''")]
        pub content_src: String,
        #[column(db_default = "''")]
        pub content_html: String,
    }
);

/// `created` and `updated`, set by the writes.
pub struct Tracking;

fn now_path<M: Model>(column: &'static str) -> crate::query::Path<Timestamp> {
    Prefix::root::<M>().col::<Timestamp>(column)
}

impl<R: Resource> Behaviour<R> for Tracking {
    type Parameters = ();
    const COLUMNS: &'static [&'static str] = &["created", "updated"];
    /// Both, on every creation: a generated input leaves them out.
    const WRITES: &'static [&'static str] = &["created", "updated"];

    /// Both set to now, whatever the client sent: as the model's
    /// `Tracking`, and Django's `auto_now_add` and `auto_now` (read-only
    /// in DRF).
    async fn creating(_ctx: &Ctx, insert: Insert<R::Model>) -> Result<Insert<R::Model>, ApiError> {
        let now = Timestamp::now();
        Ok(insert
            .value(now_path::<R::Model>("created"), now)
            .value(now_path::<R::Model>("updated"), now))
    }

    /// `updated` set to now; a `created` sent is dropped.
    async fn updating(
        _ctx: &Ctx,
        _current: &R::Model,
        update: Update<R::Model>,
    ) -> Result<Update<R::Model>, ApiError> {
        Ok(update
            .without("created")
            .set(now_path::<R::Model>("updated"), Timestamp::now()))
    }
}

/// On the model (`#[model(behaviours(Tracking))]`): every insert sets
/// `created` and `updated` to now, as Django's `auto_now_add` and
/// `auto_now` do, whatever the object held; every update sets `updated`.
/// The model's raw writes (`insert_raw`, `save_raw`) do not.
impl<M: Model> crate::query::ModelBehaviour<M> for Tracking {
    const COLUMNS: &'static [&'static str] = &["created", "updated"];
    /// Both, on every creation: a generated input leaves them out.
    const WRITES: &'static [&'static str] = &["created", "updated"];

    fn inserting(insert: Insert<M>) -> Insert<M> {
        let now = Timestamp::now();
        insert
            .value(now_path::<M>("created"), now)
            .value(now_path::<M>("updated"), now)
    }

    fn updating(update: Update<M>) -> Update<M> {
        update.set(now_path::<M>("updated"), Timestamp::now())
    }
}
