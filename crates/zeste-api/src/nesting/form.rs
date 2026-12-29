//! A nested form of a resource: its [`Nesting`] (its levels, from the
//! root, its path, its name), the [`Form`] another resource names to go
//! under it (`under = StationResource::in_region`), and [`HasForm`], the
//! compile error when that form does not exist.

use std::marker::PhantomData;
use std::sync::{Mutex, OnceLock};

use serde_json::Value;

use super::{Level, Link, Nesting, Setter};
use crate::resource::Resource;

impl<R: Resource> Clone for Nesting<R> {
    fn clone(&self) -> Self {
        Nesting {
            name: self.name,
            flat: self.flat,
            parents: self.parents.clone(),
            column: self.column,
            filter: self.filter,
            set: self.set,
            json: self.json,
        }
    }
}

impl<R: Resource> Nesting<R> {
    /// The form `name` under `parents`, its last one's key in `column`,
    /// named `segment` in the URL. What the derive writes.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        name: &'static str,
        flat: bool,
        mut parents: Vec<Level>,
        segment: &'static str,
        column: &'static str,
        filter: Link<R::Model>,
        set: Setter<R::Model>,
        json: fn(&str) -> Option<Value>,
    ) -> Nesting<R> {
        if let Some(last) = parents.last_mut() {
            last.segment = segment;
        }
        Nesting {
            name,
            flat,
            parents,
            column,
            filter,
            set,
            json,
        }
    }

    /// Its parents, then `R` itself checked inside the last one: what a
    /// resource nested under this form goes through.
    pub fn levels(&self) -> Vec<Level> {
        let mut levels = self.parents.clone();
        levels.push(Level::of::<R>(Some(self.filter)));
        levels
    }

    /// Its path: `trains/{train}/wagons`.
    pub fn path(&self) -> &'static str {
        let mut path = String::new();
        for level in &self.parents {
            path.push_str(&format!("{}/{{{}}}/", level.path, level.segment));
        }
        path.push_str(R::PATH);
        intern(path)
    }
}

/// `text`, kept for the life of the program, once whatever the number of
/// times an application is put together (a test builds it per test).
fn intern(text: String) -> &'static str {
    static KEPT: OnceLock<Mutex<Vec<&'static str>>> = OnceLock::new();
    let mut kept = KEPT
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(found) = kept.iter().find(|k| **k == text) {
        return found;
    }
    let leaked: &'static str = Box::leak(text.into_boxed_str());
    kept.push(leaked);
    leaked
}

/// A nested form of `R`, as code names it: `WagonResource::train`,
/// `StationResource::in_region`. `K` is the keys of its parents, the
/// outermost first (`(RegionId,)`): what the test client is given.
pub struct Form<R: Resource, K> {
    /// Its name: the parent's segment, or `name = …`.
    pub name: &'static str,
    nesting: fn() -> Nesting<R>,
    _keys: PhantomData<fn() -> K>,
}

impl<R: Resource, K> Clone for Form<R, K> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R: Resource, K> Copy for Form<R, K> {}

impl<R: Resource, K> Form<R, K> {
    #[doc(hidden)]
    pub const fn new(name: &'static str, nesting: fn() -> Nesting<R>) -> Form<R, K> {
        Form {
            name,
            nesting,
            _keys: PhantomData,
        }
    }

    /// The nesting it is.
    pub fn nesting(&self) -> Nesting<R> {
        (self.nesting)()
    }
}

/// The form of a resource named `H` (its name, hashed when the code
/// compiles): what `under = StationResource::in_region` reaches. The
/// derive implements it for each of the resource's forms.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no nested form of the name `under = …` gives it",
    label = "no `nested(name = …)` of this resource has this name",
    note = "a form a resource goes under is one of its parent's `nested(..)`, named \
            `nested(name = \"in_region\", ..)` (or, unnamed, by its segments: `train`)"
)]
pub trait HasForm<const H: u64>: Resource {
    /// The keys a route under it names, the outermost first: its
    /// parents', then its own (`(RegionId, StationId)`).
    type Keys;
    /// Its levels: its parents, then itself, checked inside the last.
    fn levels() -> Vec<Level>;
}

/// A tuple of keys with one more at its end: the keys of a form under
/// another.
pub trait Append<K> {
    /// The keys, with one more.
    type Out;
}

macro_rules! append {
    ($(($($t:ident),*)),*) => {$(
        impl<$($t,)* K> Append<K> for ($($t,)*) {
            type Out = ($($t,)* K,);
        }
    )*};
}

append!((A), (A, B), (A, B, C), (A, B, C, D), (A, B, C, D, E));
