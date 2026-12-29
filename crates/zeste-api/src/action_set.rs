//! Named action sets: a resource's (or a view's) actions in several files.
//!
//! ```ignore
//! # // from: examples/api/src/trains/service.rs#set
//! #[actions(set = Service)]
//! impl TrainResource {
//!     /// Takes the train out of service.
//!     #[action(POST)]
//!     pub async fn stop(ctx: &Ctx, train: Train) -> Result<TrainOut, ApiError> {
//!         flagged(ctx, train, true).await
//!     }
//!
//!     /// Puts it back.
//!     #[action(POST)]
//!     pub async fn start(ctx: &Ctx, train: Train) -> Result<TrainOut, ApiError> {
//!         flagged(ctx, train, false).await
//!     }
//! }
//!
//! # // from: examples/api/src/trains/views.rs#resource
//! /// Everyone signed in reads the trains; the staff writes them.
//! #[derive(Resource)]
//! #[resource(
//!     model = Train,
//!     path = "trains",
//!     out = TrainOut,
//!     input = TrainIn,
//!     filters = TrainFilters,
//!     actions(service::Service)
//! )]
//! #[rule(staff)]
//! #[rule(authenticated, actions(list, retrieve))]
//! #[ordering(by(id, number), default("number"))]
//! pub struct TrainResource;
//! ```
//!
//! `#[actions(set = Service)]` writes the type `Service` and its
//! [`ActionSet`]; the resource lists its sets, as a DRF viewset lists its
//! mixins. The functions stay the resource's: `Self` is the resource.
//!
//! What the derives check across a host's sets, when it compiles
//! ([`refusal`]): no two actions of one name (of one kind: on the list,
//! or on an object), none at one route; and no anonymous `#[actions]`
//! block beside the sets ([`Probe`]).

mod refusal;

pub use refusal::{Refusal, refusal};

use std::marker::PhantomData;

use crate::resource::Action;
use crate::view::{HasActions, Host};

/// A named set of the actions of `H`: what `#[actions(set = Name)] impl
/// H` writes, and `#[resource(.., actions(Name))]` (or `#[view(..)]`)
/// lists.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an action set of `{H}`",
    label = "not one of `{H}`'s action sets",
    note = "an action set is written `#[actions(set = Name)] impl {H} {{ .. }}`: a block on \
            another resource or view is that one's"
)]
pub trait ActionSet<H: Host> {
    /// Its name, as written: what a refusal across sets tells.
    const NAME: &'static str;
    /// Its actions' names: what the rules are checked against.
    const NAMES: &'static [&'static str];
    /// Its actions' routes: what the checks across sets compare.
    const ROUTES: &'static [Declared];
    /// The actions.
    fn actions() -> Vec<Action<H>>;
}

/// An action of a set, as the checks across sets compare it: its name,
/// whether it takes an object, its method, its path as written and its
/// shape (the path, each segment's name left out: `{line}` and `{code}`
/// are one place).
#[derive(Debug, Clone, Copy)]
pub struct Declared {
    /// Its name.
    pub name: &'static str,
    /// Does it take an object?
    pub detail: bool,
    /// `GET`, `POST`…
    pub method: &'static str,
    /// Its path, as written.
    pub path: &'static str,
    /// Its path, each segment's name left out.
    pub shape: &'static str,
}

/// Does `H` have an anonymous `#[actions]` block (`impl HasActions`)?
/// `<Probe<H>>::ANONYMOUS`, the trait [`NoBlock`] in scope: the inherent
/// constant when `H: HasActions`, the trait's `false` otherwise. What
/// refuses a host that has both an anonymous block and sets.
#[doc(hidden)]
pub struct Probe<H>(PhantomData<H>);

/// The `false` of [`Probe`], for a host without an anonymous block.
#[doc(hidden)]
pub trait NoBlock {
    const ANONYMOUS: bool = false;
}

impl<H> NoBlock for Probe<H> {}

impl<H: HasActions> Probe<H> {
    #[doc(hidden)]
    pub const ANONYMOUS: bool = true;
}

/// Have any of these lists a name? A view's check that it has actions.
#[doc(hidden)]
pub const fn any(lists: &[&[&str]]) -> bool {
    let mut i = 0;
    while i < lists.len() {
        if !lists[i].is_empty() {
            return true;
        }
        i += 1;
    }
    false
}
