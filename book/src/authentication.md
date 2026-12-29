# Authentication: who is asking

Every request that reaches a resource first answers one question: **who
is making it?** This chapter explains how zeste asks that question, and how
your application answers it.

In Django REST framework, the answer comes from the *authentication
classes* (`DEFAULT_AUTHENTICATION_CLASSES`): `SessionAuthentication`,
`TokenAuthentication`, simplejwt's `JWTAuthentication`. Each one reads the
request and sets `request.user`. zeste works the same way, with two
differences:

- zeste itself has no user model, no passwords, no sessions and no login
  route. It only defines the question and the shape of the answer. Your
  application gives the code that answers it.
- There is one authenticator per application, not a list. When you want
  several schemes, one authenticator tries them in turn (the
  [`zeste-auth`](signing-in.md) crate does exactly that).

Three chapters cover users, in this order:

1. **This chapter, Authentication:** how a request becomes a user, or
   nobody.
2. **[Signing in](signing-in.md):** how users get a token in the first
   place. This is the `zeste-auth` crate: tokens, passwords, password
   reset, codes by mail. It plays the part of `django.contrib.auth` and
   `djangorestframework-simplejwt`.
3. **[Permissions](permissions.md):** what a user may do once zeste knows
   who they are: which actions, on which rows, seeing which fields.

## A first example

The sample application (the railway, in `sample/`) stores a token in a
column of each user. A client sends it in the `Authorization` header, and
the application finds the user who has it:

```rust
// sample/crates/accounts/accounts-ops/src/lib.rs
use accounts_models::{Group, USER_GROUPS, User};
use zeste::api::{ApiError, Authenticate, BoxFuture, Identity};
use zeste::prelude::*;

pub struct TokenAuth;

impl Authenticate for TokenAuth {
    fn authenticate<'a>(
        &'a self,
        db: &'a Db,
        authorization: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>> {
        Box::pin(async move {
            let Some(token) = authorization.and_then(|h| h.strip_prefix("Bearer ")) else {
                return Ok(None);
            };
            let user = db
                .first(&Query::<User>::new().filter(User::token().eq(token.trim())))
                .await?
                .ok_or(ApiError::Unauthorized)?;
            let groups = db
                .load_m2m(Query::<Group>::new(), &USER_GROUPS, [user.id])
                .await?
                .remove(&user.id)
                .unwrap_or_default();
            Ok(Some(Identity {
                id: user.id.into_raw().into(),    // a UserKey: an integer or a UUID
                is_superuser: user.is_superuser,
                is_staff: user.is_staff,
                groups: groups.into_iter().map(|g| g.slug).collect(),
                ..Default::default()
            }))
        })
    }
}
```

The application gives it to zeste once, in
[`app()`](cli.md#the-application-described-once):

```rust
// sample/src/lib.rs
zeste::Application::new("The railway", env!("CARGO_PKG_VERSION"))
    // .models(…), .api(…)
    .auth(accounts_ops::TokenAuth)
```

Now a request with `Authorization: Bearer root-token` is the sample's
superuser, and a request without the header is anonymous:

```text
GET /reservations
Authorization: Bearer root-token
```

```json
{"parameters": {…}, "nav": {…}, "results": [{"id": 1, …}, …]}
```

```text
GET /reservations
```

```json
{"detail": "Authentication credentials were not provided or are invalid."}
```

The second request gets a 401, because the rules of the reservations
resource accept nobody anonymous ([Permissions](permissions.md)).

`User` and `Group` are ordinary models of the sample. zeste asks nothing of
them: not their names, not their columns. The rest of this chapter
explains each part of the example.

> This scheme is fine for a sample. A token that never expires, stored in
> clear in the database, is not what a real application wants. Use
> [`zeste-auth`](signing-in.md), or check a signed token as shown in
> [Checking a signed token yourself](#with-a-signed-token).

## The identity: what zeste knows about a user {#the-identity}

The answer to "who is asking?" is an [`Identity`](api:zeste::api::Identity), or nobody (`None`):

```rust
// crates/zeste-api/src/auth.rs
pub struct Identity {
    pub id: UserKey,             // UserKey::Int(i64) or UserKey::Uuid(Uuid)
    pub is_superuser: bool,
    pub is_staff: bool,
    pub groups: Vec<String>,     // the slugs of the user's groups
    pub group_ids: GroupKeys,    // their keys, for the grants of objects
    pub data: Option<Arc<dyn Any + Send + Sync>>,
    pub scope: Option<Arc<Scope>>, // what the credential limits it to
}
```

It is much smaller than a Django `User`. It holds only what zeste itself
reads, plus a slot for your own data:

- `id` is the user's key, a [`UserKey`](api:zeste::query::UserKey): an
  integer or a UUID, as the user model has it. Your own code reads it,
  for example to filter the reservations a user made
  (`Reservation::booked_by_id().eq(user.id)`: it compares with a user
  model's key, typed or raw); `user.id.key::<UserId>()` gives it typed,
  `user.id.as_i64()` as a number. When the
  application has database replicas, zeste also uses it to remember who
  just wrote, so that this user's next read sees the write
  ([Databases](databases.md)).
- `is_staff` and `is_superuser` are read by the rules `#[rule(staff)]` and
  `#[rule(superuser)]`.
- `groups` is read by the rule `#[rule(group("…"))]`.
- `data` is never read by zeste. It is for your application: see
  [Carrying more than the flags](#carrying-more-than-the-flags).
- `scope` is what the **credential** limits the user to, beside their
  rules: `None` for a full credential (a password's token, a session),
  something for a token made read-only or for some paths
  ([below](#scope)).

These are zeste's words, not columns of a table. An application whose users
have no `is_staff` column decides what "staff" means for it when it
builds the identity, or it never uses that rule.

`Identity` implements `Default`, so you can write only the fields you set:
`Identity { id: 1.into(), is_staff: true, ..Default::default() }`.

> **Coming from Django:** there is no `request.user` object with a
> database row behind it. A resource that needs more than the identity
> loads the user itself, by `id`, or the authenticator attaches what is
> needed in `data`.

## The three answers of an authenticator {#answering-the-question}

An authenticator is a value that implements the [`Authenticate`](api:zeste::api::Authenticate) trait:

```rust
// crates/zeste-api/src/auth.rs
pub trait Authenticate: Send + Sync + 'static {
    fn authenticate<'a>(
        &'a self,
        db: &'a Db,
        authorization: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Identity>, ApiError>>;
}
```

It receives the `Authorization` header of the request, exactly as the
client sent it (or `None` when there is none), and a database to look the
user up in. It gives one of three answers:

| Answer | Meaning | What happens to the request |
| --- | --- | --- |
| `Ok(None)` | no credentials, or a scheme this authenticator does not handle | it goes on as anonymous |
| `Ok(Some(identity))` | the credentials are this user's | it goes on as that user |
| `Err(ApiError::Unauthorized)` | there are credentials, but they are wrong | it is answered 401, **even on a resource open to anyone** |

This is the same contract as DRF's `authenticate()`: return `None` to
pass, return a user, or raise `AuthenticationFailed`.

The last line is deliberate. A client that sends an expired token learns
it at once, with a 401, instead of quietly reading the public data as
nobody and wondering where its private data went.

### Giving the authenticator to the application

The application gives its authenticator in `app()`, with `.auth(..)`, as
in the first example. The authenticator is a value, built once when the
application starts. It can hold a key, a client of an identity provider,
or anything else that is costly to build.

Each request's state, `app.state(db)` (or `app.state_with(databases)`,
with several databases or replicas), uses it, wrapped by the sign-in
plugins. A state is always made by the application: it holds the
tables, the plugins and the services, which a deletion, a file or a
mail needs.

### A cookie instead of the header {#a-cookie}

When the application signs browsers in with cookies
([zeste-auth's `Cookies`](signing-in.md#cookies)), a request without an
`Authorization` header but with the access cookie is given to the
authenticator as `Bearer <the cookie>`: one authenticator for both. A
request the cookie authenticates that may change something must come
from the site (its `Origin`), or it is refused before the authenticator
runs. A plugin's route reads it the same way: `call.state.ctx_of(&call.request)`.

## The usual case: zeste-auth

Most applications want their users to sign in with a name and a password,
and then send a signed token (a JWT) with each request. The
[`zeste-auth`](signing-in.md) crate does all of that: it mounts the login
routes, and it installs an authenticator that checks its own tokens. It
is added as a plugin, with `.with(..)`:

```rust
// sample/src/lib.rs
.with(
    zeste_auth::Auth::<accounts_models::User>::from_env()
        .unwrap_or_else(|_| zeste_auth::Auth::new("railway-development-secret"))
        .groups(accounts_models::auth_groups()),
)
```

The plugin wraps the authenticator the application already had. A bearer
token that looks like a JWT is checked by `zeste-auth`; any other header
goes to the previous authenticator. This is how the sample keeps its
simple `Bearer root-token` working beside real JWTs. The wrapping is done
when the application starts, so `.with(zeste_auth::Auth…)` and `.auth(..)`
may come in either order.

The rest of this chapter is for applications that write their own
authenticator.

## A limited credential: `Scope` {#scope}

A user's rules say what the *user* may do. A credential can be given
less: a personal token for a backup script that should only read, a
token for one part of the API. That is the identity's
[`scope`](api:zeste::api::scope::Scope):

```rust
pub struct Scope {
    pub read_only: bool,                 // GET, HEAD, OPTIONS only
    pub paths: Vec<String>,              // these paths and below; every path when empty
}
```

zeste checks it **once, before anything else**, where every request gets
its identity (`AppState::enter`): a request outside the scope is a
**403**, for a resource, a view, a page or a plugin's route alike. A
scope only narrows: what the user's rules refuse stays refused, and what
the scope lets in still goes through the rules.

```rust
// sample/tests/testing.rs
{{#include ../../sample/tests/testing.rs:scope}}
```

The scope is the authenticator's to give: zeste-auth gives one to a
personal token made read-only or for some paths ([Signing
in](signing-in.md#scopes)). A request whose method and path zeste does
not know (code that calls the pipeline itself, `state.ctx(..)`) is
refused to a limited credential.

## Writing your own authenticator

### Checking a signed token yourself {#with-a-signed-token}

Sometimes something else signs the users in and hands out the token: an
identity provider, or another service. Each request then proves who it is
with that token. The authenticator checks the signature, then reads the
user. This fragment uses the `jsonwebtoken` crate:

```rust
pub struct JwtAuth {
    key: DecodingKey,
    validation: Validation,
}

// in `authenticate`:
let Some(token) = authorization.and_then(|h| h.strip_prefix("Bearer ")) else {
    return Ok(None);
};
let claims = decode::<Claims>(token.trim(), &self.key, &self.validation)
    .map_err(|_| ApiError::Unauthorized)?
    .claims;
let user = db
    .first(&Query::<User>::new().filter(User::id().eq(claims.user_id) & User::is_active().eq(true)))
    .await?
    .ok_or(ApiError::Unauthorized)?;
// … then build the Identity from `user`, as in the first example.
```

Reading the user at each request is a choice. It costs one query, and in
exchange a user who was disabled a minute ago is refused now. An
application that trusts its tokens for their whole lifetime can put the
flags and the groups in the claims, and read no table at all.

If the tokens come from a Django service using simplejwt,
`zeste-auth` can check them for you: see
[Checking only](signing-in.md#checking-only-tokens-another-service-issues).

### Keys for other services, without a table of users

You do not need a table to have users. A service that is called by two
other services can know each caller by a key, given in its settings:

```rust
pub struct Keys(pub HashMap<String, Identity>);

// in `authenticate`:
let Some(key) = authorization.and_then(|h| h.strip_prefix("Bearer ")) else {
    return Ok(None);
};
self.0.get(key.trim()).cloned().map(Some).ok_or(ApiError::Unauthorized)
```

An unknown key is wrong credentials, so it gets a 401.


## An application that signs nobody in {#without-any-user}

An application without `.auth(..)` (and without a plugin such as
`zeste-auth`) signs nobody in. Every request is anonymous, as with the
authenticator [`zeste::api::NoAuth`]. This is how `zeste new` starts a
project.

In such an application, only `#[rule(anyone)]` ever accepts a request.
**A resource with `#[rule(staff)]` or `#[rule(authenticated)]` answers
401 to everybody.** It is closed, not broken. `zeste add resource` warns
you when it writes a rule for the staff in an application that signs
nobody in.

## Carrying more than the flags

What a user may see often depends on more than a flag: the stations they
manage, the companies they belong to. Reading that again in every
resource would cost a query each time. Instead, the authenticator reads it
once and attaches it to the identity with `with_data`:

```rust
pub struct Managed {
    pub stations: Vec<StationId>,
}

// at the end of `authenticate`:
Ok(Some(identity.with_data(Managed { stations })))
```

Any code that has the identity reads it back by its type, with
`data::<T>()`:

```rust
pub fn managed_by(user: &Identity) -> Query<Station> {
    let stations = user.data::<Managed>().map(|m| m.stations.clone()).unwrap_or_default();
    Query::new().filter(Station::id().in_(stations))
}
```

`data::<T>()` returns `None` when the identity carries nothing of type
`T`. Put the type where both sides can name it: in a `shared` crate of the
users' domain ([Organising an application](crates.md)).

With `zeste-auth`, the same thing is done with
[`.identity(..)`](signing-in.md#adding-to-the-identity).

## Where your code reads the identity

There are three places.

**In the rules**, without writing any code. The rules read the flags and
the groups:

```rust
#[rule(superuser)]
#[rule(staff)]
#[rule(group("drivers"), actions(list, retrieve))]
#[rule(authenticated, actions(list, retrieve))]
```

**In a mode's query**, where the identity is called `user`:

```rust
#[mode(ReservationMode::Own, query = Reservation::made_by(user), hide(booked_by))]
```

There is no `Option` to unwrap here. When the request is anonymous, a
query that names `user` matches no row.

**In a hook, an action or a computed field**, as `ctx.user`, which is an
`Option<Identity>`:

```rust
let user = ctx.user.as_ref().ok_or(ApiError::Unauthorized)?;
```

## What a client is answered

Authentication and permissions together decide the status code:

| The request… | on a resource whose rules… | is answered |
| --- | --- | --- |
| has wrong credentials | (anything) | 401 |
| has no credentials | accept nobody anonymous for this action | 401 |
| is a user's | accept nobody of this kind for this action | 403 |
| is a user's | accept, but in a mode whose query does not contain the object | 404 |

The [Permissions](permissions.md) chapter explains the last two lines.

## Signing in, signing out, and passwords

The [`zeste-auth`](signing-in.md) crate gives all of these. An application
that does not use it writes them as ordinary code; zeste has nothing to add:

- **A login route** takes a name and a password, checks them, and answers
  a token. It is not a resource. It is a plain route of the web framework,
  merged with zeste's router (or added to the same actix `App`), that
  calls an operation of the users' domain ([Routes that are not
  resources](cli.md#routes-that-are-not-resources)).
- **Passwords** are hashed with a crate made for it (`argon2`, for
  example). An application that takes over a Django database must read
  Django's format (`pbkdf2_sha256$…`) with the same care; `zeste-auth`
  reads both, and writes either.
- **Signing out** is the client forgetting its token, or the application
  keeping a list of revoked tokens that its authenticator reads.
- **"Who am I?"** is a route that answers the user of the request. Outside
  any resource, with an [`AppState`](api:zeste::api::AppState), the user is
  `state.ctx(authorization).await?.user`.

## In the tests

A test that calls the pipeline without HTTP builds its context with the
user it wants:

```rust
let staff = Identity { id: 1.into(), is_staff: true, ..Default::default() };
let ctx = Ctx::new(db.clone(), Some(staff));
```

A scope is tested as the plain function it is: `Reservation::made_by(&user)`
is a query, which you run on the test database. Through HTTP, the sample's
tests send the tokens of its seed data (`sample/tests/common/api_cases.rs`).

## Reference

### Limits {#what-is-not-there}

These are stated plainly, so that nobody looks for them:

- **Only the `Authorization` header reaches the authenticator.** Not the
  cookies, not another header, not the client's address. A session in a
  cookie, or a key in `X-Api-Key`, needs a layer of the web framework in
  front of zeste that rewrites it as an `Authorization` header.
- **The authenticator runs at every request**, and zeste keeps nothing
  between two requests. An application that wants a cache of users puts
  it in its authenticator.
- **An identity's `id` is a `UserKey`**, an integer or a UUID: zeste
  knows no user model. It compares with a user model's key as it is
  (`.eq(user.id)`); code that needs it typed (a field, a loader) asks
  `user.id.key::<UserId>()`, `None` when it is of the other kind
  ([Primary keys](models/primary-keys.md#crossings)).
- **OpenAPI always says `bearer`.** The [OpenAPI document](openapi.md)
  declares one security scheme, an HTTP bearer token, whatever your
  authenticator really reads. Operations open to anyone have no security
  requirement.

### Types

| Name | Where | What it is |
| --- | --- | --- |
| [`Identity`](api:zeste::api::Identity) | [`zeste::api`] | who is asking: `id`, `is_staff`, `is_superuser`, `groups`, `data` |
| [`Identity::with_data(value)`](api:zeste::api::Identity::with_data) | | attaches application data, read back with [`data::<T>()`](api:zeste::api::Identity::data) |
| [`Authenticate`](api:zeste::api::Authenticate) | `zeste::api` | the trait an authenticator implements |
| [`NoAuth`](api:zeste::api::NoAuth) | `zeste::api` | an authenticator for which every request is anonymous |
| [`Application::auth(value)`](api:zeste::Application::auth) | `zeste` | gives the application's authenticator |
| [`app.state(db)`](api:zeste::Application::state), [`app.state_with(databases)`](api:zeste::Application::state_with) | `zeste` | the application's state, with its authenticator, its tables and its plugins |
| [`AppState::ctx(authorization)`](api:zeste::api::AppState::ctx) | | the context (and so the user) of an `Authorization` header |
| [`Ctx::new(db, user)`](api:zeste::api::Ctx::new) | `zeste::api` | a context for a test, a command or a job |
