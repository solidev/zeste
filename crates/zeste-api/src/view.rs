//! Views: endpoints that are not resources, DRF's `APIView`.
//!
//! A [`View`] is a path, its rules and its actions, without a model: the
//! same `#[actions]` and `#[action(..)]` as a resource's, read the same
//! way (`ctx`, `params`, `#[query]`, `#[path]`, `#[body]`), answered
//! through the same pipeline: authentication, the rules by action, the
//! typed parameters, the plugins' hooks, a panic as a 500, the OpenAPI
//! document. What a view has not is what a model gives a resource: a list,
//! objects, a mode, a serializer.
//!
//! ```ignore
//! # // from: examples/api/src/dashboard.rs#view
//! /// The railway's figures.
//! #[derive(View)]
//! #[view(
//!     path = "dashboard",
//!     parameters(Period),
//!     throttle(scope = "figures", user = "60/minute")
//! )]
//! #[rule(staff)]
//! #[rule(group("controllers"), actions(summary))]
//! pub struct Dashboard;
//!
//! #[actions]
//! impl Dashboard {
//!     /// The journeys and the delays of the period, `GET /dashboard`.
//!     #[action(GET, path = "")]
//!     pub async fn summary(ctx: &Ctx) -> Result<Summary, ApiError> {
//!         let from = since(ctx);
//!         let journeys = Query::<Journey>::new().filter(Journey::departs_at().ge(from));
//!         let delays = Query::<Delay>::new().filter(Delay::reported().ge(from));
//!         Ok(Summary {
//!             journeys: ctx.db.count(&journeys).await?,
//!             delays: ctx.db.count(&delays).await?,
//!         })
//!     }
//!
//!     /// A station's traffic, `GET /dashboard/stations/{station}`.
//!     #[action(GET, path = "stations/{station}")]
//!     pub async fn station(ctx: &Ctx, #[path] station: StationId) -> Result<Traffic, ApiError> {
//!         let journeys = Query::<Journey>::new().filter(Journey::departs_at().ge(since(ctx)));
//!         let departures = journeys.clone().filter(Journey::origin_id().eq(station));
//!         let arrivals = journeys.filter(Journey::destination_id().eq(station));
//!         Ok(Traffic {
//!             departures: ctx.db.count(&departures).await?,
//!             arrivals: ctx.db.count(&arrivals).await?,
//!         })
//!     }
//! }
//!
//! # // from: examples/api/src/lib.rs#mount
//! fn timetable() -> Api {
//!     Api::new("timetable")
//!         .resource::<journeys::JourneyResource>()
//!         .resource::<journeys::BoardResource>()
//!         .resource::<reservations::ReservationResource>()
//!         .view::<dashboard::Dashboard>()
//!         .endpoint(signals::departed)
//!         .endpoint(signals::other)
//! }
//! ```
//!
//! An endpoint (`#[endpoint(POST, path = "…", rule(..))] async fn`) is a
//! view of one action, written as a function: the attribute writes the
//! view.
//!
//! The actions are written once for both: an action is an
//! [`Action<H>`](crate::Action), `H` the [`Host`] of its actions, a
//! resource or a view.

#[cfg(test)]
mod tests;

use std::marker::PhantomData;
use std::str::FromStr;
use std::sync::Arc;

use serde_json::Value;
use zeste_query::KeyOf;

use crate::auth::{BoxFuture, Ctx};
use crate::call::Answer;
use crate::error::ApiError;
use crate::export::Format;
use crate::parameters::ParameterSet;
use crate::params::{Parser, QueryParams};
use crate::permissions::Rule;
use crate::resource::{self, Action, ActionInput, OptionValue, Resource};
use crate::serve::{ActionRoute, Body, Kind, Served};

/// What hosts actions: a [`Resource`], or a [`View`]. The `#[actions]`
/// attribute writes its actions for either; the derives implement it.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a resource, nor a view: it hosts no actions",
    label = "a resource or a view is asked for here (`#[actions]`'s block, a plugin's setting of one)",
    note = "derive `Resource` or `View` on `{Self}`"
)]
pub trait Host: Sized + 'static {
    /// The mode its rules give a request: a resource's, `()` on a view.
    type Mode: Copy + Send + Sync + 'static;
    /// What a detail action receives: a resource's model. A view has
    /// none ([`NoObject`]).
    type Object: Send;
    /// The key of that object.
    type Key: Send;
    /// A view's: its actions have no object, take its path when their own
    /// is empty, and name the tables a `cached` one reads.
    const VIEW: bool;
    /// The segments of its own path (`line` of a view's `lines/{line}`):
    /// every one of its actions reads each one (`#[path] line: …`).
    const SEGMENTS: &'static [&'static str] = &[];
}

impl<R: Resource> Host for R {
    type Mode = R::Mode;
    type Object = R::Model;
    type Key = KeyOf<R::Model>;
    const VIEW: bool = false;
}

/// A view's object: there is none, and no value of this type.
pub enum NoObject {}

/// What an action's object is taken from: the object its host read
/// (a resource's model), as the type the argument says.
#[diagnostic::on_unimplemented(
    message = "`{T}` is not this action's object",
    label = "not an argument zeste gives",
    note = "an action takes `ctx`, `mode`, `params`, `#[query]`, `#[path]` and `#[body]` \
            arguments; a resource's detail action also takes its model, its object; a view's \
            action has no object"
)]
pub trait Takes<T> {
    /// The object, when the host read one.
    fn taken(self) -> Option<T>;
}

impl<T> Takes<T> for Option<T> {
    fn taken(self) -> Option<T> {
        self
    }
}

/// The object of a detail action, as its argument's type: what
/// `#[actions]` writes for the argument that is none of the others.
#[doc(hidden)]
pub fn object<T, O: Takes<T>>(object: O) -> Result<T, ApiError> {
    object.taken().ok_or(ApiError::NotFound)
}

/// The actions of a host: what `#[actions]` writes, on a resource or a
/// view.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no actions",
    label = "no `#[actions] impl` block",
    note = "write them in an `#[actions] impl {Self}` block, each an `async fn` marked \
            `#[action(GET)]`, `#[action(POST)]`…"
)]
pub trait HasActions: Host {
    /// Their names: what the rules are checked against.
    const NAMES: &'static [&'static str];
    /// The actions.
    fn actions() -> Vec<Action<Self>>;
}

/// The segments of a request's path that its route names (`line` of
/// `/lines/{line}/delays`), as the URL has them, decoded.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Segments(Vec<(String, String)>);

impl Segments {
    /// The segments `(name, value)`, decoded.
    pub fn new(segments: Vec<(String, String)>) -> Segments {
        Segments(segments)
    }

    /// A segment, by its name.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, value)| value.as_str())
    }

    /// Every segment, in the path's order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    /// Has the route none?
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The segment `name`, read as `T`: what a `#[path]` argument is
    /// given. A segment that is not a `T` is a URL that names nothing: a
    /// 404, as a Django path converter that does not match.
    pub fn read<T: FromStr>(&self, name: &str) -> Result<T, ApiError> {
        self.get(name)
            .and_then(|value| crate::dates::parse(value).ok())
            .ok_or(ApiError::NotFound)
    }
}

/// An endpoint that is not a resource: a path, its rules, its actions
/// (DRF's `APIView`). `#[derive(View)]` implements it, and `#[endpoint]`
/// for a view of one action. See the [module](self).
pub trait View: Host<Mode = (), Object = NoObject, Key = NoObject> {
    /// Its path (`dashboard`, `lines/{line}`), without a leading `/`.
    const PATH: &'static str;
    /// What the OpenAPI document says of it (its tag): its doc comment.
    const DESCRIPTION: &'static str = "";
    /// Its name for readers (`#[view(title = "Dashboard")]`): its tag's
    /// `x-displayName`. Empty: made from its path's last segment (an
    /// endpoint's: from its function's name).
    const TITLE: &'static str = "";
    /// A view of one action written as a function (`#[endpoint]`).
    const ENDPOINT: bool = false;
    /// Its throttling (`#[view(throttle(..))]`): one budget for its
    /// actions without their own; `None`, the application's.
    const THROTTLE: Option<crate::throttle::Declared> = None;
    /// The names of its actions, as lists (its block's, or each of its
    /// action sets'): what its rules and [`action_is!`](crate::action_is)
    /// are checked against.
    #[doc(hidden)]
    const ACTIONS: &'static [&'static [&'static str]];

    /// Its actions: its `#[actions]` block's, or its action sets'
    /// (`#[view(.., actions(Live, Totals))]`).
    fn actions() -> Vec<Action<Self>>;

    /// Who may run which action; the first accepting rule wins.
    fn rules() -> Vec<Rule<()>>;

    /// The structs of typed parameters it reads (`parameters(..)`).
    fn parameters(_set: &mut ParameterSet) {}

    /// Options the plugins read (`#[view(options(cache_ttl = 60))]`).
    fn options() -> &'static [(&'static str, OptionValue)] {
        &[]
    }
}

/// Runs the action `name` of the view `V`: its rules, its typed
/// parameters, then the action, with no object to read.
pub async fn action<V: View>(
    ctx: &Ctx,
    name: &str,
    params: QueryParams,
    body: Value,
    segments: Segments,
) -> Result<Value, ApiError> {
    let ctx = &ctx.with_params(&params);
    let mut actions = V::actions();
    let at = actions
        .iter()
        .position(|a| a.name == name)
        .ok_or(ApiError::NotFound)?;
    let action = actions.swap_remove(at);
    let ctx = &ctx.with_action(action.name);
    (action.segments)(&segments)?;
    resource::authorized(&V::rules(), ctx, action.name)?;
    let mut set = ParameterSet::default();
    V::parameters(&mut set);
    let mut parser = Parser::new(&params);
    set.read(ctx, &mut parser, action.name);
    parser.finish()?;
    let input = ActionInput {
        mode: (),
        object: None,
        id: None,
        params,
        body,
        segments,
    };
    (action.run)(ctx, input).await
}

/// The view `V` behind [`Served`]: its actions only. The adapters route
/// nothing else to it; what a resource answers besides is not found.
pub struct ServeView<V>(PhantomData<fn() -> V>);

impl<V> Default for ServeView<V> {
    fn default() -> Self {
        ServeView(PhantomData)
    }
}

fn not_a_resource<'a, T: Send + 'a>() -> BoxFuture<'a, Result<T, ApiError>> {
    Box::pin(async { Err(ApiError::NotFound) })
}

impl<V: View> Served for ServeView<V> {
    fn path(&self) -> &'static str {
        V::PATH
    }

    fn kind(&self) -> Kind {
        match V::ENDPOINT {
            true => Kind::Endpoint,
            false => Kind::View,
        }
    }

    fn actions(&self) -> Vec<ActionRoute> {
        V::actions().iter().map(ActionRoute::of).collect()
    }

    fn table(&self) -> &'static str {
        ""
    }

    /// None: a view's `cached` action names the tables it reads.
    fn tables(&self) -> Vec<&'static str> {
        Vec::new()
    }

    fn tables_for(&self, _: &Ctx, _: &QueryParams) -> Option<Vec<&'static str>> {
        None
    }

    fn options(&self) -> &'static [(&'static str, OptionValue)] {
        V::options()
    }

    fn throttle(&self) -> Option<crate::throttle::Declared> {
        V::THROTTLE
    }

    fn who_may(&self) -> Vec<(crate::Who, crate::Actions)> {
        V::rules()
            .iter()
            .map(|rule| (rule.who, rule.actions))
            .collect()
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<V>()
    }

    fn groups(&self) -> Vec<&'static str> {
        let mut groups: Vec<&'static str> = Vec::new();
        for rule in V::rules() {
            if let crate::Who::Group(patterns) = rule.who {
                groups.extend(patterns);
            }
        }
        groups.sort_unstable();
        groups.dedup();
        groups
    }

    fn rule(&self, ctx: &Ctx, action: &str) -> Option<usize> {
        crate::permissions::rule_index(&V::rules(), ctx.user.as_ref(), action)
    }

    fn list<'a>(&'a self, _: &'a Ctx, _: &'a QueryParams) -> BoxFuture<'a, Result<Body, ApiError>> {
        not_a_resource()
    }

    fn retrieve<'a>(
        &'a self,
        _: &'a Ctx,
        _: &'a str,
        _: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        not_a_resource()
    }

    fn create<'a>(
        &'a self,
        _: &'a Ctx,
        _: &'a QueryParams,
        _: &'a Value,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        not_a_resource()
    }

    fn update<'a>(
        &'a self,
        _: &'a Ctx,
        _: &'a str,
        _: &'a QueryParams,
        _: &'a Value,
        _: bool,
    ) -> BoxFuture<'a, Result<Body, ApiError>> {
        not_a_resource()
    }

    fn destroy<'a>(
        &'a self,
        _: &'a Ctx,
        _: &'a str,
        _: &'a QueryParams,
    ) -> BoxFuture<'a, Result<Option<Value>, ApiError>> {
        not_a_resource()
    }

    fn action<'a>(
        &'a self,
        ctx: &'a Ctx,
        name: &'a str,
        _id: Option<&'a str>,
        params: QueryParams,
        body: Value,
        segments: Segments,
    ) -> BoxFuture<'a, Result<Value, ApiError>> {
        Box::pin(action::<V>(ctx, name, params, body, segments))
    }

    fn export<'a>(
        &'a self,
        _: &'a Ctx,
        _: Option<&'a str>,
        _: &'a QueryParams,
        _: Arc<dyn Format>,
    ) -> BoxFuture<'a, Result<Answer, ApiError>> {
        not_a_resource()
    }
}

/// The names of the segments of a path (`["line"]` for `lines/{line}`),
/// in its order.
pub fn segment_names(path: &str) -> Vec<&str> {
    path.split('/')
        .filter_map(|part| part.strip_prefix('{')?.strip_suffix('}'))
        .collect()
}

/// Is every name of `list` one of `names`? What an action is checked
/// with when the code compiles: it reads each segment of its view's path.
#[doc(hidden)]
pub const fn contains_all(names: &[&str], list: &[&str]) -> bool {
    let mut i = 0;
    while i < list.len() {
        if !crate::parameters::one_of(&[names], list[i]) {
            return false;
        }
        i += 1;
    }
    true
}
