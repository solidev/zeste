//! Typed query parameters: what a resource reads from the query string
//! besides its filters, its pagination, its ordering and its fields.
//!
//! A parameter is a field of a struct deriving [`Parameters`]:
//!
//! ```ignore
//! # // from: examples/api/src/stations/parameters.rs#parameters
//! #[derive(Debug, Parameters)]
//! #[parameters(read_by(StationResource, StationOut), on(list, retrieve))]
//! pub struct StationParams {
//!     /// `all` adds the stations that are closed.
//!     #[parameter(default)]
//!     pub show: Show,
//!     /// `false` leaves out the halts, of one platform at most.
//!     #[parameter(default = true)]
//!     pub with_halts: bool,
//!     /// `lng,lat`: adds `distance`, in metres from there.
//!     pub near: Option<Vec<f64>>,
//! }
//! ```
//!
//! The code reads it with [`Ctx::parameters`]: `ctx.parameters::<StationParams>()`.
//! The name is written once, in the struct; the document lists it from
//! the same struct. Three compile errors keep the two in step:
//!
//! - a resource or a serializer reads only the structs it lists
//!   (`#[resource(parameters(StationParams))]`); a struct that names
//!   its readers (`read_by(..)`) does not compile when one of them does
//!   not list it ([`Declares`]);
//! - a struct shared by many resources names none; the functions that
//!   read it take the resource as a type parameter, bound by
//!   `R: Declares<Shared>` (zeste's [`SafeDelete`](crate::delete::SafeDelete));
//! - two parameters of the same name on one resource (a filter, a
//!   behaviour's, a struct's, or one of zeste's own: `page`, `fields`, …)
//!   do not compile either ([`refuse_repeated`]).
//!
//! **When they are read.** Before the operation starts, zeste reads the
//! structs the resource lists, those of its behaviours and those of its
//! serializers (nested ones included) whose `on(..)` names the
//! operation: a value that does not parse is a 400 before the first
//! query, with the filters' errors. A struct read in another operation,
//! or by code these checks do not see, is read when first asked for, and
//! a value that does not parse then gives the field's default: never a
//! panic, at worst a parameter one operation's document does not list.

#[cfg(test)]
mod tests;

use std::any::{Any, TypeId};
use std::sync::OnceLock;

use serde_json::{Value, json};

use crate::auth::Ctx;
use crate::openapi::Parameter;
use crate::params::{Parser, QueryParams};

/// A struct of query parameters: `#[derive(Parameters)]`, or a derived
/// filterset (a resource may list a filterset of another model, as the
/// filters a mode applies inside a subquery).
pub trait Parameters: Sized + Send + Sync + 'static {
    /// Every name it reads, aliases included: for the check that a
    /// resource has no name twice.
    const NAMES: &'static [&'static str];
    /// The operations whose document lists it (`list`, `retrieve`,
    /// `create`, `update`, `destroy`, an action's name), and that read it
    /// before they start. Empty: every one.
    const ON: &'static [&'static str] = &[];

    /// Reads it; what does not parse is recorded in `parser` and left to
    /// the field's default.
    fn read(parser: &mut Parser<'_>) -> Self;

    /// Its parameters, for the OpenAPI document.
    fn describe() -> Vec<Parameter>;
}

/// No parameters: a behaviour that reads none.
impl Parameters for () {
    const NAMES: &'static [&'static str] = &[];
    fn read(_: &mut Parser<'_>) -> Self {}
    fn describe() -> Vec<Parameter> {
        Vec::new()
    }
}

/// `Self` lists the parameters `P`: written by the `Resource` and
/// `Serializer` derives for every struct of their `parameters(..)`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` reads the parameters `{P}` without listing them",
    label = "not listed",
    note = "add `parameters({P})` to `{Self}`'s `#[resource(..)]` or `#[serializer(..)]`"
)]
pub trait Declares<P: Parameters> {}

/// The type of one parameter's value. `Option<T>` is read by the derive
/// (absent: `None`); `Vec<T>` is comma-separated.
pub trait ParamType: Sized {
    /// The value, or what to tell the client.
    fn parse(raw: &str) -> Result<Self, crate::Message>;
    /// Its JSON schema.
    fn schema() -> Value;
    /// A list: every value of a name sent repeated is read, joined by
    /// commas (`?a=1&a=2` as `?a=1,2`); otherwise the last one.
    const LIST: bool = false;
}

/// The schema of a parameter whose type the derives do not know by name:
/// its own when it is a [`ParamType`] (an enum of choices), a text's
/// otherwise. The derives ask through a reference, and the compiler picks
/// the first that applies.
pub struct SchemaProbe<T>(std::marker::PhantomData<fn() -> T>);

impl<T> SchemaProbe<T> {
    /// The probe of `T`, for the derives.
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        SchemaProbe(std::marker::PhantomData)
    }
}

/// The schema of a [`ParamType`]: its own.
pub trait SchemaOfItsOwn {
    /// The parameter's schema.
    fn parameter_schema(&self) -> Value;
}

impl<T: ParamType> SchemaOfItsOwn for SchemaProbe<T> {
    fn parameter_schema(&self) -> Value {
        T::schema()
    }
}

/// The schema of any other type: a text's.
pub trait SchemaByDefault {
    /// The parameter's schema.
    fn parameter_schema(&self) -> Value;
}

impl<T> SchemaByDefault for &SchemaProbe<T> {
    fn parameter_schema(&self) -> Value {
        json!({ "type": "string" })
    }
}

impl ParamType for String {
    fn parse(raw: &str) -> Result<Self, crate::Message> {
        Ok(raw.to_owned())
    }
    fn schema() -> Value {
        json!({ "type": "string" })
    }
}

/// `true` / `1`, `false` / `0`; anything else is an error (a filter's
/// boolean leaves the filter off instead, as django-filter does).
impl ParamType for bool {
    fn parse(raw: &str) -> Result<Self, crate::Message> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            _ => Err(crate::Msg::EnterBoolean.into()),
        }
    }
    fn schema() -> Value {
        json!({ "type": "boolean" })
    }
}

macro_rules! numbers {
    ($kind:literal: $($t:ty),*) => {$(
        impl ParamType for $t {
            fn parse(raw: &str) -> Result<Self, crate::Message> {
                raw.trim().parse().map_err(|_| crate::Msg::EnterNumber.into())
            }
            fn schema() -> Value {
                json!({ "type": $kind })
            }
        }
    )*};
}
numbers!("integer": i16, i32, i64, u16, u32, u64, usize);
numbers!("number": f32, f64);

/// What a client is told when a key of this type does not parse, and the
/// same for a comma-separated list of them.
pub const fn key_messages<K: zeste_query::Key>() -> (crate::Msg, crate::Msg) {
    use crate::Msg;
    match K::KIND {
        zeste_query::KeyKind::Integer => (Msg::EnterNumber, Msg::EnterNumbers),
        zeste_query::KeyKind::Uuid => (Msg::EnterUuid, Msg::EnterUuids),
        zeste_query::KeyKind::Given => (Msg::EnterValue, Msg::EnterValues),
    }
}

/// A typed key (`?region=3`): read as the key it holds.
impl<M: zeste_query::KeyTag + 'static> ParamType for zeste_db::Id<M> {
    fn parse(raw: &str) -> Result<Self, crate::Message> {
        <Self as zeste_query::Key>::parse(raw.trim()).ok_or_else(|| key_messages::<Self>().0.into())
    }
    fn schema() -> Value {
        <Self as zeste_query::Key>::schema()
    }
}

/// A comma-separated list; empty items are skipped.
impl<T: ParamType> ParamType for Vec<T> {
    const LIST: bool = true;
    fn parse(raw: &str) -> Result<Self, crate::Message> {
        raw.split(',')
            .map(str::trim)
            .filter(|item| !item.is_empty())
            .map(T::parse)
            .collect()
    }
    fn schema() -> Value {
        let mut list = crate::openapi::listed(&T::schema());
        list["description"] = json!("Comma-separated.");
        list
    }
}

/// The enum schema of a `#[derive(ParamValue)]`'s values.
pub fn enum_schema(values: &[&str]) -> Value {
    json!({ "type": "string", "enum": values })
}

/// Is the action a request runs one of these names? Each name is checked,
/// when the code compiles, against the actions of the resource: its
/// operations (`list`, `retrieve`, `create`, `update`, `partial_update`,
/// `destroy`), its `#[actions]`, its behaviours' actions.
///
/// ```ignore
/// # // from: examples/api/src/reservations/views.rs#action-is
/// /// A user's reservations: their list leaves out those cancelled, which
/// /// their address still answers.
/// fn own(ctx: &Ctx, user: &Identity) -> Query<Reservation> {
///     let made = Reservation::made_by(user);
///     if action_is!(ctx, ReservationResource, "list") {
///         made.filter(Reservation::status().ne(Status::Cancelled))
///     } else {
///         made
///     }
/// }
/// ```
///
/// Several names: `action_is!(ctx, ReservationResource, "list" | "retrieve")`.
/// A name the resource does not have (`"lsit"`) does not compile.
#[macro_export]
macro_rules! action_is {
    ($ctx:expr, $resource:ty, $($name:literal)|+ $(,)?) => {{
        $(
            const _: () = ::core::assert!(
                $crate::parameters::one_of(<$resource>::__ZESTE_ACTIONS, $name),
                ::core::concat!(
                    "`", $name, "` is not an action of `", ::core::stringify!($resource),
                    "` (its operations, its `#[actions]`, its behaviours' actions)"
                )
            );
        )+
        ::core::matches!(
            ($ctx).action_unchecked(),
            ::core::option::Option::Some($($name)|+)
        )
    }};
}

/// Is `name` one of these? For the derive's check of a rule's actions.
pub const fn one_of(lists: &[&[&str]], name: &str) -> bool {
    let mut a = 0;
    while a < lists.len() {
        let mut i = 0;
        while i < lists[a].len() {
            if same(lists[a][i], name) {
                return true;
            }
            i += 1;
        }
        a += 1;
    }
    false
}

/// What every resource answers, whatever its options: the names a rule
/// may give besides its actions'.
pub const OPERATIONS: &[&str] = &[
    "list",
    "retrieve",
    "create",
    "update",
    "partial_update",
    "destroy",
];

/// Refuses, at compile time, a name given twice in `lists`: for the
/// derives' checks (a `const` evaluated at the attribute), which say
/// `before`, the name, then `after`.
///
/// # Panics
/// When a name is given twice: a compile error, since the derives call it
/// in a `const`.
#[track_caller]
#[allow(clippy::panic, reason = "evaluated by the compiler only")]
pub const fn refuse_repeated(lists: &[&[&str]], before: &str, after: &str) {
    if let Some(name) = repeated(lists) {
        let mut text = [0; 1024];
        let at = put(&mut text, 0, before);
        let at = put(&mut text, at, name);
        let at = put(&mut text, at, after);
        // Whole texts one after the other: UTF-8, unless cut short.
        match core::str::from_utf8(text.split_at(at).0) {
            Ok(message) => panic!("{}", message),
            Err(_) => panic!("{}", name),
        }
    }
}

/// `part` written into `text` from `at`, what does not fit left out; where
/// it ends.
const fn put(text: &mut [u8; 1024], at: usize, part: &str) -> usize {
    let part = part.as_bytes();
    let mut i = 0;
    while i < part.len() && at + i < text.len() {
        text[at + i] = part[i];
        i += 1;
    }
    at + i
}

/// The first name given twice in `lists`, if any.
const fn repeated<'a>(lists: &[&[&'a str]]) -> Option<&'a str> {
    let mut a = 0;
    while a < lists.len() {
        let mut i = 0;
        while i < lists[a].len() {
            let mut b = a;
            while b < lists.len() {
                let mut j = if b == a { i + 1 } else { 0 };
                while j < lists[b].len() {
                    if same(lists[a][i], lists[b][j]) {
                        return Some(lists[a][i]);
                    }
                    j += 1;
                }
                b += 1;
            }
            i += 1;
        }
        a += 1;
    }
    None
}

const fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The names zeste reads itself on a view: the language and the cache's
/// way round. A view has no list, no serializer's fields, no export of its
/// own: the other names are its actions' to take.
pub const RESERVED_ON_VIEWS: &[&str] = &[
    "no_cache",
    "nocache",
    #[cfg(feature = "i18n")]
    "lang",
];

/// The names zeste reads itself where an action is: a view's
/// ([`RESERVED_ON_VIEWS`]), or a resource's ([`RESERVED`]).
pub const fn reserved(on_view: bool) -> &'static [&'static str] {
    if on_view { RESERVED_ON_VIEWS } else { RESERVED }
}

/// The names zeste reads itself, on every resource: no filter or
/// parameter may take one.
pub const RESERVED: &[&str] = &[
    "page",
    "page_size",
    "limit",
    "offset",
    "cursor",
    "ordering",
    "search",
    "fields",
    "omit",
    "include",
    "format",
    "export",
    "no_cache",
    "nocache",
    #[cfg(feature = "i18n")]
    "lang",
];

/// One struct a resource reads, as [`ParameterSet`] gathers them.
struct Entry {
    id: TypeId,
    on: &'static [&'static str],
    describe: fn() -> Vec<Parameter>,
    read: fn(&Ctx, &mut Parser<'_>),
}

/// The structs of parameters a resource reads: its own, its behaviours',
/// its serializers' (nested ones included, each once).
#[derive(Default)]
pub struct ParameterSet {
    entries: Vec<Entry>,
    /// The serializers already gathered: a tree of serializers may nest
    /// itself.
    serializers: Vec<TypeId>,
}

impl ParameterSet {
    /// Adds `P` (once).
    pub fn add<P: Parameters>(&mut self) {
        let id = TypeId::of::<P>();
        if P::NAMES.is_empty() || self.entries.iter().any(|e| e.id == id) {
            return;
        }
        self.entries.push(Entry {
            id,
            on: P::ON,
            describe: P::describe,
            read: |ctx, parser| {
                let value = P::read(parser);
                ctx.parameter_slots().insert(value);
            },
        });
    }

    /// The resource's own filterset `F`, which the list reads (and
    /// documents) as filters: a serializer that lists it too
    /// (`parameters(StationFilters)`, to read a filter's value) adds
    /// nothing more. Read when first asked for.
    pub fn filters<F: Parameters>(&mut self) {
        let id = TypeId::of::<F>();
        if self.entries.iter().any(|e| e.id == id) {
            return;
        }
        self.entries.push(Entry {
            id,
            on: &[],
            describe: Vec::new,
            read: |_, _| {},
        });
    }

    /// Adds what the serializer `S` reads, and the serializers it nests.
    pub fn serializer<S: crate::resource::Serializer + 'static>(&mut self) {
        let id = TypeId::of::<S>();
        if self.serializers.contains(&id) {
            return;
        }
        self.serializers.push(id);
        S::parameters(self);
    }

    /// The parameters `operation`'s document lists, past what zeste
    /// itself describes. An update's are a partial update's too.
    pub fn describe(&self, operation: &str) -> Vec<Parameter> {
        self.entries
            .iter()
            .filter(|e| applies(e.on, operation))
            .flat_map(|e| (e.describe)())
            .collect()
    }

    /// Reads, into `ctx`, the structs `operation` reads before it starts;
    /// what does not parse is recorded in `parser`.
    pub fn read(&self, ctx: &Ctx, parser: &mut Parser<'_>, operation: &str) {
        for entry in self.entries.iter().filter(|e| applies(e.on, operation)) {
            (entry.read)(ctx, parser);
        }
    }
}

fn applies(on: &[&str], operation: &str) -> bool {
    let operation = match operation {
        "partial_update" => "update",
        other => other,
    };
    on.is_empty() || on.contains(&operation)
}

/// The structs a request has read, by type: written once each, never
/// changed nor removed, so a reference to one lives as long as the
/// request's context.
///
/// A chain of [`OnceLock`]s: an empty slot is filled once, a full one
/// points to the next. Safe Rust; a request reads a handful.
#[derive(Default)]
pub(crate) struct Slots {
    head: Slot,
}

#[derive(Default)]
struct Slot {
    entry: OnceLock<(TypeId, Box<dyn Any + Send + Sync>)>,
    next: OnceLock<Box<Slot>>,
}

impl Slots {
    /// `P`, if read.
    pub(crate) fn get<P: Parameters>(&self) -> Option<&P> {
        let mut slot = &self.head;
        loop {
            let (id, value) = slot.entry.get()?;
            if *id == TypeId::of::<P>() {
                return value.downcast_ref();
            }
            slot = slot.next.get()?;
        }
    }

    /// `P`, or `make()` kept for the next time.
    #[allow(
        clippy::expect_used,
        reason = "`make` is taken by the one slot this call fills, and the call returns from that slot"
    )]
    pub(crate) fn get_or_insert<P: Parameters>(&self, make: impl FnOnce() -> P) -> &P {
        let mut make = Some(make);
        let mut slot = &self.head;
        loop {
            let (id, value) = slot.entry.get_or_init(|| {
                let value = (make.take().expect("made once"))();
                (TypeId::of::<P>(), Box::new(value))
            });
            // The slot of its type holds a `P`.
            if *id == TypeId::of::<P>()
                && let Some(found) = value.downcast_ref()
            {
                return found;
            }
            slot = slot.next.get_or_init(Box::default);
        }
    }

    /// Keeps `value` (read before the operation); a second read of the
    /// same struct keeps the first.
    pub(crate) fn insert<P: Parameters>(&self, value: P) {
        self.get_or_insert(|| value);
    }
}

impl std::fmt::Debug for Slots {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Slots")
    }
}

impl Ctx {
    /// The parameters `P` of this request, read from the query string:
    /// before the operation when the resource lists them (a bad value was
    /// then a 400), or now, a bad value giving the field's default.
    pub fn parameters<P: Parameters>(&self) -> &P {
        let slots = self.parameter_slots();
        if let Some(value) = slots.get::<P>() {
            return value;
        }
        slots.get_or_insert(|| P::read(&mut Parser::new(&self.params)))
    }
}

/// Reads `S`'s parameters, for a test: what `ctx.parameters` would give
/// with this query string.
pub fn read_from<P: Parameters>(query: &str) -> Result<P, crate::ApiError> {
    let params = QueryParams::parse(query);
    let mut parser = Parser::new(&params);
    let value = P::read(&mut parser);
    parser.finish().map(|_| value)
}

#[cfg(test)]
mod fields_tests {
    use crate::params::QueryParams;

    #[test]
    fn the_fields_asked_for_split_at_the_top() {
        let db = zeste_db::Db::connect("postgres://nobody@127.0.0.1:1/none").expect("a pool");
        let ctx = crate::Ctx::new(db, None).with_params(&QueryParams::parse(
            "fields=id, ar,client_details(type=GC,x=1)[name,code],,pr",
        ));
        assert_eq!(
            ctx.fields(),
            ["id", "ar", "client_details(type=GC,x=1)[name,code]", "pr"]
        );
        let ctx = ctx.with_params(&QueryParams::default());
        assert!(ctx.fields().is_empty());
    }
}
