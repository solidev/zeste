# Glossary

The words this book uses with a precise meaning, in alphabetical order.

**Action.** The name a rule uses for what a request does: `list`,
`retrieve`, `create`, `update`, `partial_update`, `destroy`, or the name
of an action of the resource's own (`#[action]`, DRF's `@action`). A
*detail action* works on one object (`/loans/{id}/give_back`), a *list
action* on the resource (`/stations/count`). See [Actions](actions.md).

**Alias, prefix.** Names a client can put in `fields` that stand for
other fields of a serializer. See [Serializers](serializers.md).

**Annotated field.** A serializer field computed by the database, as an
SQL expression, in the same query as the list (Django's `annotate`).

**`app()`.** The function of the application crate that returns the
[`Application`](api:zeste::Application): its domains, its plugins, how users sign in. It plays the
part of `INSTALLED_APPS` and of the root `urls.py`.

**Audit log.** The `audit` plugin: one entry per call to a resource,
reads included (who, what, when, the status, the duration, the body if
asked for). A log of the API's calls, not a history of the objects'
changes such as `django-simple-history` keeps. See [Audit log](audit.md).

**Authenticator.** The value that implements [`Authenticate`](api:zeste::api::Authenticate): it turns
the `Authorization` header into an identity, nobody, or a 401. See
[Authentication](authentication.md).

**Behaviour.** A type listed on a model or a resource
(`behaviours(Tracking)`) that adds what its writes set, and possibly
filters and actions. It replaces Django's abstract models, view mixins
and `pre_save` signals. See [Behaviours](behaviours.md).

**Context ([`Ctx`](api:zeste::api::Ctx)).** What every piece of resource code receives about
the request: the database (`ctx.db`), the user (`ctx.user`), the action
([`action_is!(ctx, Resource, "list")`](api:zeste::action_is!)), the typed parameters, the
services.

**Cursor.** The position of a page in a list paginated by a cursor
(`pagination = cursor`): the values of the ordering's columns at the
edge of the page, which the next page is read after (*keyset*
pagination). Sent back by the client as `?cursor=…`. See
[Pagination](pagination.md#cursor).

**Domain.** One subject of the application, like a Django app: authors
and books, or loans. A domain is several crates, one per layer:
`<domain>-models`, `<domain>-api`… Domains are ordered: a domain's
models may point to the domains before it. See [Organising an
application](crates.md).

**Endpoint.** A [view](views.md) of one action, written as a function
marked `#[endpoint(METHOD, path = "…", rule(..))]`: DRF's `@api_view`.
See [Views](views.md#an-endpoint-a-view-of-one-action).

**Field group.** A named set of columns added to models with
`#[with_fields(..)]`: `zeste_auth::user_base` adds the password and
`last_login`.

**Filterset.** A struct of filters for one model's list
([`#[derive(FilterSet)]`](api:derive@zeste::FilterSet)), as django-filter's `FilterSet`. See
[Filters](filters.md).

**Foreign table.** A table no model describes, known to zeste only by its
keys, so that a deletion can still follow them.

**Fresh schema.** A PostgreSQL schema created for one test, with the
application's migrations applied (`#[zeste::test(schema)]`,
[`zeste::testing::fresh_schema`]). See [Testing](testing.md).

**Hook.** Code that runs inside a write's transaction: a method of
[`Writes`](api:zeste::api::Writes) (`creating`, `updating`, `saved`, `deleting`). Django's
`perform_create` and `save()` overrides. See [Inputs](inputs.md#hooks).
Plugins have hooks of another kind, around every call ([`Around`](api:zeste::api::Around)): see
[Plugins](plugins.md).

**Identity.** What zeste knows of the user of a request: an id, the
`is_staff` and `is_superuser` flags, the slugs of their groups, and data
of the application's own.

**Input.** The struct that says what a client may write on a model, and
how it is checked ([`#[derive(Input)]`](api:derive@zeste::Input)): the writing half of a DRF
`ModelSerializer`. See [Inputs](inputs.md).

**JSON schema (`zeste::JsonSchema`).** What a type says of its JSON in
the OpenAPI document. Outputs, inputs and rows have one; a struct or an
enum of your own derives it beside serde's traits. Every action's answer
and body must have one; [`zeste::api::AnyJson`] is any JSON, said on
purpose. See [Actions](actions.md#what-it-answers).

**Layer.** One of `models`, `shared`, `ops`, `api`: the crates a domain
is cut into. A crate depends only on the layers below it. `ops` holds
what the domain does without HTTP (Django's `services.py`); `shared` the
serializers and filters other domains reuse.

**Loader.** An async function that computes a serializer field for the
keys of a whole page at once (`#[computed(loader = …)]`): one call per
page, never one per row.

**Lookup.** How a filter compares its column with the value: `eq`, `gt`,
`icontains`, `contains`, `under`…

**Mandatory, on request.** A *mandatory* field is always sent, whatever
the client asks. An *on request* field is sent only when the client asks
for it (`fields` or `include`).

**Mode.** A value a rule gives to a request, which decides the rows the
request works on (a query) and the fields it hides. It is zeste's
`get_queryset`. An object outside the mode's rows answers 404. See
[Permissions](permissions.md#modes).

**Nested form, nested route.** A resource served under its parent's
objects (`/trains/{train}/wagons`), declared by `nested(under = …, by =
…)`: the parent checked, the list and the objects filtered by it. A
resource may have several forms, each named
([Nested routes](nested-routes.md)).

**Nested field.** A serializer field holding a related object, or a list
of them, loaded once per page.

**Output, serializer.** The struct that says what an object looks like in
an answer ([`#[derive(Serializer)]`](api:derive@zeste::Serializer)): the reading half of a DRF
`ModelSerializer`. See [Serializers](serializers.md).

**Page envelope.** The shape of a list answer: `{"parameters", "nav",
"results"}`, in each mode of [pagination](pagination.md) (pages, limit
and offset, a cursor).

**Path.** A typed function that names a column or a relation of a model:
`Book::title()`, `Book::author().name()`. Paths replace the strings of
Django's querysets (`"author__name"`), and the compiler checks them.

**Pinned connection.** A test's one connection to the database, in a
transaction never committed ([`Db::pinned`](api:zeste::prelude::Db::pinned)):
what a `#[zeste::test]` runs in. Inside it a transaction is a savepoint.
See [Testing](testing.md#two-ways-to-isolate-a-test).

**Plugin.** A value installed with `.with(..)` in `app()`, usually behind
a Cargo feature. It can add services, hooks, routes, models, commands
and checks. See [Plugins](plugins.md).

**Raw key.** A key held as its plain type (`i64`, [`Uuid`](api:zeste::db::types::Uuid), `String`)
rather than as a typed key: a key of any table. A literal, a key read
from JSON or a token, a key to a table outside the application. See
[Primary keys](models/primary-keys.md#raw-keys).

**Relation declared apart.** The relation along a key declared by its
table (`#[fk(table = "…")]`), and back, declared by a crate that sees
both models: `zeste::relations! { Station.manager_id -> User as manager,
back managed_stations; }`, or `#[derive(zeste::Relation)]`. Listed in
`app()` with `.relations(…)`. See [Organising an
application](crates.md#a-key-that-points-the-other-way).

**Resource.** A model served over HTTP, with its list, detail, writes and
actions ([`#[derive(Resource)]`](api:derive@zeste::Resource)): DRF's `ModelViewSet`. See
[Resources](resources.md).

**Row ([`#[derive(Row)]`](api:zeste::Row)).** A struct whose fields say where their
columns come from (a column, a path, an expression): what a query reads
when it selects `Sheet::columns()`, typed and checked when the code
compiles. A row is sent as JSON, described in the OpenAPI document, and
names a CTE's columns. Django's `values()`, as a type. See [Rows of your
own](queries/rows.md).

**Rule.** `#[rule(..)]` on a resource or a view: it gives a kind of user (anyone,
signed in, staff, a group…) some actions, and optionally a mode. The
rules are read in order, and the first that accepts the request decides.
See [Permissions](permissions.md#rules).

**Segment.** A part of a path that varies, `{line}` in
`lines/{line}`, read by an action's argument `#[path] line: LineId`. One
that does not parse is a 404. See [Actions](actions.md#segments).

**Scope.** A function of a model that returns a query:
`Loan::of(user)`, `Reservation::made_by(user)`. Where Django has
manager methods.
Modes use scopes as their queries.

**Scoped model.** A model with `#[model(scoped)]`: it has no default
query, so every use must say which rows it reads.

**Service.** A value shared by all requests (a mailer, a cache), found
by its type: `ctx.service::<T>()`.

**State file.** `NNNN_name.state.json`, beside each migration: the
schema of the domain after it, which `zeste make` compares the models
with.

**Table key ([`zeste::table_key!`]).** A table's typed key named by the
table's name, where its model cannot be seen (a model of a crate above):
`zeste::table_key!("accounts_user")` is the very type [`UserId`](api:zeste_auth::models::UserId). See
[Foreign keys](models/foreign-keys.md#a-key-to-a-model-this-crate-cannot-name).

**Typed key (`StationId`, [`KeyOf<M>`](api:zeste::query::KeyOf)).** The type of a model's key, an
alias the [`Model`](api:derive@zeste::Model) derive makes beside the model: it holds the raw key
(an `i64`) and is one table's only. Foreign keys to that model have the
same type; one table's key given for another's does not compile.
`zeste::query::KeyOf<Station>` names it in generic code. See [Primary
keys](models/primary-keys.md#typed-keys).

**Typed parameters.** A struct of query parameters that are not filters
([`#[derive(Parameters)]`](api:derive@zeste::Parameters)), read once and found with
`ctx.parameters::<P>()`. See [Parameters](parameters.md).

**View.** An endpoint that is not a model's: a path, its rules
and its actions ([`#[derive(View)]`](api:derive@zeste::View)), DRF's
`APIView`. A dashboard, a webhook, a search across models. See
[Views](views.md).
