//! zeste-api: from an HTTP request to a JSON response.
//!
//! What a Django REST Framework `ModelViewSet` and its mixins do in a real
//! Django application, written once:
//!
//! - [`params`]: the query string, and typed parsing with collected errors;
//! - [`fields`]: on-demand fields (`fields=`, `omit=`, `include=`);
//! - [`input`]: writable fields, their validation, and the insert or
//!   update they become;
//! - [`ordering`], [`search`], [`pagination`]: the three list backends;
//! - [`auth`], [`permissions`]: who is asking, and the rules that give a
//!   request its mode;
//! - [`plugin`], [`call`]: what an application can be given beyond its
//!   models (a cache, metrics, a storage), and the hooks around every call;
//! - [`resource`]: the traits a resource implements and the list / retrieve
//!   / action pipeline that uses them;
//! - [`view`]: endpoints that are not resources (DRF's `APIView`): a path,
//!   its rules and its actions, through the same pipeline;
//! - `actix` / `axum`: mounting a resource in either framework, each behind
//!   the feature of the same name. The rest of the crate knows neither.
//!
//! Behaviour follows the current API (parameter names, response format,
//! silent fallbacks) so that the existing front end works unchanged.

#![warn(missing_docs)]
// No new panic in the code a request or a job runs (the book, "Working on
// zeste"): each one left says why it cannot happen, where it is allowed.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented
    )
)]

// `#[derive(Translate)]` writes `::zeste::query::…`: zeste's messages are
// derived here, below the facade.
extern crate self as zeste;
#[doc(hidden)]
pub mod query {
    //! What the translation derives' code names here (`::zeste::query::translate`).
    pub mod translate {
        //! `zeste_query::translate`.
        pub use zeste_query::translate::*;
    }
}

pub mod action_set;
#[cfg(feature = "actix")]
pub mod actix;
pub mod app;
pub mod auth;
#[cfg(feature = "axum")]
pub mod axum;
pub mod behaviour;
pub mod call;
#[cfg(any(feature = "axum", feature = "actix"))]
mod client_address;
pub mod cors;
pub mod databases;
pub mod dates;
pub mod delete;
pub mod dispatch;
pub mod download;
pub mod error;
pub mod export;
pub mod fields;
pub mod files;
pub mod form_body;
pub mod generations;
pub mod grants;
pub mod input;
mod kept;
pub mod keys;
pub mod langs;
pub mod listed;
pub mod locals;
pub mod messages;
pub mod nested;
#[cfg(feature = "nested-routes")]
pub mod nesting;
pub mod openapi;
pub mod operations;
pub mod ordering;
pub mod pagination;
#[cfg(any(feature = "axum", feature = "actix"))]
mod panics;
pub mod parameters;
pub mod params;
pub mod permissions;
pub mod plugin;
mod proxy;
pub mod resource;
pub mod scope;
pub mod search;
pub mod serve;
pub mod session;
pub mod slash;
pub mod sse;
pub mod throttle;
pub mod uploads;
pub mod view;

pub use action_set::ActionSet;
pub use app::{Api, Application, Mounted, OpenApi, Translations};
pub use auth::{
    AppState, Authenticate, BoxFuture, CreateUsers, Ctx, Identity, Incoming, NewUser, NoAuth,
    POSITION_HEADER, SignInRoutes, TestUsers,
};
pub use behaviour::Behaviour;
pub use call::{Answer, Around, BodyStream, Bytes, Call, Next, Operation, Pieces, Request, Stream};
#[cfg(any(feature = "axum", feature = "actix"))]
pub use client_address::ClientAddress;
pub use databases::Databases;
pub use download::{Cache, Download};
pub use error::{ApiError, FieldErrors, FieldName};
pub use fields::{
    Alias, Allow, FieldDef, FieldSet, NestedDef, NestedFilters, Readable, UnknownFields,
};
pub use generations::{Generations, TableGenerations};
pub use input::{Input, NoInput};
pub use listed::ListedRoute;
pub use locals::RequestLocals;
pub use messages::{Message, Msg};
pub use nested::Key;
pub use openapi::AnyJson;
pub use operations::Operations;
pub use ordering::{OrderField, Ordering};
pub use pagination::{
    Count, CursorNav, Nav, OffsetNav, Page, PageConfig, PageNav, Pagination, Paging,
};
pub use parameters::{Declares, ParamType, ParameterSet, Parameters};
pub use params::{CommaList, Parser, QueryParams};
pub use permissions::{Actions, KnownGroups, Rule, Who, unknown_groups};
pub use plugin::{
    Check, CommandError, CommandInput, HealthChecks, Plugin, Route, RouteCall, Services, Setup,
};
pub use proxy::Proxy;
pub use resource::{
    Action, ActionAnswer, ActionBody, ActionInput, DeleteAnswer, Deleted, FileAnswer, FilterSet,
    FormPart, LookupText, Method, NoContent, OptionValue, PartKind, Parts, Resource, Serializer,
    Transfer, Writes, lookup_text,
};
pub use search::{Match, SearchField};
pub use serve::Kind;
pub use slash::TrailingSlash;
pub use sse::{LastEventId, Sse};
pub use throttle::{Rate, Throttle};
pub use uploads::{Part, Uploads};
pub use view::{HasActions, Host, NoObject, Segments, View};

// Re-exported for the code the derives emit, so that an application does not
// have to depend on them itself.
#[doc(hidden)]
pub use serde;
#[doc(hidden)]
pub use serde_json;
