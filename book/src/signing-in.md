# Signing in: zeste-auth

The [Authentication](authentication.md) chapter explains how a request
becomes a user: an authenticator reads the `Authorization` header. This
chapter explains how users get a token to put in that header in the first
place. What they may then do is the subject of
[Permissions](permissions.md).

`zeste-auth` is a crate of its own, for an application that wants zeste to
sign its users in. It gives:

- tokens (JWTs) for a name and a password, their refresh, and their
  rotation;
- who the signed-in user is (`/auth/me`), and what they may change of
  themselves;
- passwords, hashed and checked, and changed by their user;
- signing out: one token, or everywhere;
- password reset by mail, and account activation by mail;
- sign-in codes sent by mail, as an alternative to a password;
- sign-up, an account activated from the mail it is sent, and the
  confirmation of a new email address, when the application turns them
  on;
- the commands `createsuperuser` and `changepassword`.

In Django, these come from `django.contrib.auth` (the password hashers,
`PasswordResetTokenGenerator`, the management commands), from
`djangorestframework-simplejwt` (the `/token` and `/token/refresh`
views, the token blacklist), from `dj-rest-auth` (the user, password
and logout views) and from `django-allauth` or `djoser` (registration,
email verification). `zeste-auth` works on your own
user and group models, as Django does with `AUTH_USER_MODEL`. It also
reads and writes the same formats as Django: a database that Django signs
its users in to, zeste signs them in to the same way. This lets an
application move from Django to zeste one module at a time.

## Adding zeste-auth to a project

`zeste-auth` is a separate crate. The `zeste` crate does not re-export it,
and no feature of `zeste` turns it on: you add it as a dependency yourself.
`zeste new` writes the `zeste` line in the workspace's `Cargo.toml`; add
`zeste-auth` beside it, at the same version:

```toml
# Cargo.toml of the workspace
[workspace.dependencies]
zeste = "0.0.1"
zeste-auth = "0.0.1"
```

If your `zeste` comes from a checkout (`path`) or a repository (`git`),
`zeste-auth` must come from the same one. Otherwise Cargo builds two
different `zeste` crates, and the types of one do not fit the other.

Then two crates of your application use it:

```toml
# Cargo.toml of the users' models crate (for `user_base` and `AuthUser`)
# and of the application crate (for the plugin)
[dependencies]
zeste-auth.workspace = true
```

`zeste-auth` turns on the `mail` feature of `zeste` by itself, since it
sends mails.

## A first example

Three steps: a user model that `zeste-auth` can read, the plugin in
`app()`, and a client asking for a token.

The user model adds the columns that signing in needs, and tells
`zeste-auth` how to read a user:

```rust
// sample/crates/accounts/accounts-models/src/user.rs (shortened)
use zeste::prelude::*;

#[zeste::with_fields(zeste_auth::user_base)]   // password, last_login, is_active
#[derive(Debug, Clone, Model)]
#[model(table = "accounts_user")]
pub struct User {
    pub id: UserId,
    #[column(max_length = 150, unique)]
    pub username: String,
    #[column(db_default = "false")]
    pub is_superuser: bool,
    #[column(db_default = "false")]
    pub is_staff: bool,
    #[column(max_length = 254)]
    pub email: Option<String>,
}

impl zeste_auth::AuthUser for User {
    fn username(&self) -> &str { &self.username }
    fn password_hash(&self) -> &str { &self.password }
    fn email(&self) -> Option<&str> { self.email.as_deref() }
    fn last_login(&self) -> Option<zeste::db::jiff::Timestamp> { self.last_login }
    fn is_active(&self) -> bool { self.is_active }
    fn is_superuser(&self) -> bool { self.is_superuser }
    fn is_staff(&self) -> bool { self.is_staff }
}
```

The application adds the plugin, and a mailer for the routes that send
mails:

```rust
// app(), in the application crate
zeste::Application::new("The railway", env!("CARGO_PKG_VERSION"))
    // .models(…), .api(…), .auth(…)
    .with(zeste::mail::Mailer::from_env()?)                      // the mails it sends
    .with(
        zeste_auth::Auth::<accounts_models::User>::from_env()?   // ZESTE_JWT_SECRET
            .groups(zeste_auth::SlugGroups::new(
                "accounts_user_groups", "user_id", "group_id", "accounts_group", "slug",
            )),
    )
```

`Auth::from_env()` reads the secret that signs the tokens from
`ZESTE_JWT_SECRET`, and fails when it is not set. The sample uses
`.unwrap_or_else(|_| zeste_auth::Auth::new("railway-development-secret"))`
so that it runs without any setting; do not do that in production.

Every route of the plugin is below `/auth`. A client now signs in with a
name and a password:

```text
POST /auth/token
Content-Type: application/json

{"username": "alice", "password": "alice-password"}
```

```json
{"refresh": "eyJ0eXAiOiJKV1Qi…", "access": "eyJ0eXAiOiJKV1Qi…"}
```

and sends the access token with each request:

```text
GET /reservations
Authorization: Bearer eyJ0eXAiOiJKV1Qi…
```

A wrong name or password is answered 401:

```json
{"detail": "No active account found with the given credentials"}
```

The plugin is also the application's authenticator. A bearer token that
looks like a JWT is checked here: its signature, its expiry, its audience
and issuer when they are set, then that the user exists and is active, and
then the user's groups are read. Any other header goes to the
authenticator the application had before. The sample keeps its simple
`Bearer root-token` beside the JWTs this way. A bearer token that
neither knows (`Bearer garbage`) is answered 401, as simplejwt does: a
client whose token is broken is told so, rather than served as
anonymous. Another scheme (`Basic …`) is left to the application's
authenticator. The plugin wraps the application's `.auth(..)` when the
application starts, so the two may be given in either order.

## The user model

`zeste-auth` needs two things from your user model.

**The columns.** `#[zeste::with_fields(zeste_auth::user_base)]` adds the
three columns of Django's `AbstractBaseUser`:

| Column | Type | Default |
| --- | --- | --- |
| `password` | `String`, at most 128 characters | `''` (no usable password) |
| `last_login` | `Option<Timestamp>` | `NULL` |
| `is_active` | `bool` | `true` |

An application where people [sign up](#signing-up) adds a second group,
`#[zeste::with_fields(zeste_auth::user_base, zeste_auth::user_confirmed)]`:

| Column | Type | Default |
| --- | --- | --- |
| `is_confirmed` | `bool` | `true` |

and names the column in its `AuthUser`:

```rust
impl zeste_auth::AuthUser for User {
    const CONFIRMED: Option<&'static str> = Some("is_confirmed");
    // …
}
```

`is_confirmed` says that the user's address is theirs; `is_active` is
then the application's alone, to block an account
([A confirmed address](#confirmed)).

A model of an existing Django database already has these columns. You do
not need `user_base` there; implement the trait on the inspected model
([Inspecting a database](inspect.md)).

**The [`AuthUser`](api:zeste_auth::AuthUser) trait**, which says how to read a user. Its methods
`username`, `password_hash` and `email` are required. The others
(`last_login`, `is_active`, `is_superuser`, `is_staff`) have defaults
(none, active, not a superuser, not staff) for a model that lacks them.
The user's key is not asked: the plugin reads it from the model, whose key
is an integer or a UUID, typed ([`UserId`](api:zeste_auth::models::UserId)) or raw (`i64`, `Uuid`); another
type does not compile (`` `String` cannot be the key of a user or group
model ``). The tokens carry it as text, the request's identity as a
[`UserKey`](api:zeste::query::UserKey) ([The identity](authentication.md#the-identity)).

**A user model keyed by a UUID.** The plugin's own tables
(`zeste_auth_code`, `zeste_auth_blacklist`, `zeste_auth_email`) hold the
user's key in their `user_id`: a `bigint` for a model keyed by an
integer, a `uuid` for one keyed by a UUID. The plugin installs the right
one, `zeste_auth::migrations()` or `zeste_auth::migrations_uuid()`, from
the model's key type; `migrate` creates them. The groups' keys follow
theirs (`Identity::group_ids` is a `GroupKeys`, integers or UUIDs).

The trait's constants name the columns, for a model whose columns are not
Django's:

| Constant | Default | Used for |
| --- | --- | --- |
| `LOGIN` | `&["username", "email"]` | where a sign-in name is looked up, without case. A name is looked up in the first column; a name with an `@` is looked up in all of them |
| `PASSWORD` | `"password"` | the hash, written when a password is set |
| `LAST_LOGIN` | `Some("last_login")` | written at each sign-in; `None` when there is no such column |
| `IS_ACTIVE` | `Some("is_active")` | written by activation, for a model without `CONFIRMED`; `None` when there is no such column |
| `CONFIRMED` | `None` | the `bool` column that says the address is confirmed ([A confirmed address](#confirmed)) |

When two accounts have the same name except for case (`Alice` and
`alice`), neither can sign in by that name: `zeste-auth` takes no guess.

### Using the crate's own user model

An application without users of its own can take the crate's:
[`zeste_auth::models::User`] and [`zeste_auth::models::Group`], on the tables
`auth_user`, `auth_group` and `auth_user_groups`. These are the columns of
Django's `auth_user`, except that a user has `is_confirmed`, and a group
a `slug`, which the rules name. Their keys are typed, [`zeste_auth::models::UserId`] and [`GroupId`](api:zeste_auth::models::GroupId): a
model of the application that points to a user names it
(`pub borrower_id: UserId`), as any key to another crate's model. Give
their migrations and their groups:

```rust
.models(zeste_auth::models::migrations())          // the domain `auth`
// …
.with(
    zeste_auth::Auth::<zeste_auth::models::User>::from_env()?
        .groups(zeste_auth::models::groups()),
)
```

### Where the groups come from

A user's groups, which `#[rule(group("…"))]` reads, come from a value that
implements [`AuthGroups`](api:zeste_auth::AuthGroups). Without `.groups(..)`, a user has no group.

[`SlugGroups`](api:zeste_auth::SlugGroups) reads them through a link table, by their slugs, as Django's
`user.groups` does. Its arguments are the link table, its column for the
user, its column for the group, the table of groups, and the column the
rules name:

```rust
zeste_auth::SlugGroups::new("accounts_user_groups", "user_id", "group_id", "accounts_group", "slug")
```

Groups that work differently (with validity dates, say, or computed from
another table) are an `AuthGroups` of your own: one async function that
gives the slugs of a user.

### Adding to the identity {#adding-to-the-identity}

`.identity(|db, user, identity| …)` adds what your application knows of
the user to the identity of each request, with `Identity::with_data`
([Carrying more than the flags](authentication.md#carrying-more-than-the-flags)).
It receives the database, the user row, and the identity built so far, and
returns the identity to use:

```rust
.identity(|db, user, identity| Box::pin(async move {
    let stations = …;   // read with `db`, for `user`
    Ok(identity.with_data(Managed { stations }))
}))
```

### Keeping the identity a few seconds {#keeping-the-identity}

Each authenticated request reads the user's row, their groups, and what
the hook reads: two to four queries before its own. A front end that
sends ten requests at once reads them ten times. Keep the identity:

```rust
Auth::<User>::from_env()?
    .groups(accounts_models::auth_groups())
    .identity(identity)
    .cache_identity(Duration::from_secs(5))
```

Each user's identity is then kept in the process's memory, and a request
of a user whose identity is kept reads no table to know who they are.
It is used while it is younger than the time to live **and** no write
zeste committed since it was built touched a table it was built from:

- **which tables**: those its statements read (the user table, the
  groups', the hook's queries, their joins), noted as it is built: you
  list nothing. A hook that reads by hand-written SQL zeste cannot read
  the tables of names them, `.identity_reads(&["structures_resto"])`;
  without it, zeste says so once in the log;
- **a write zeste commits** to one of them makes it stale at once: in this
  process, and, with the [cache plugin](cache.md) installed, in every
  process sharing its store (its generations of tables); without it,
  another process's write within the time to live;
- **a write by another program** (Django's admin, `psql`, an import) is
  seen within the time to live: a user made superuser, removed from a
  group or deactivated there keeps their rights that long. Django reads
  the user at every request: this window is yours to choose, and the
  keeping is off unless you say so. Code that changes users outside zeste
  can forget one: `ctx.services.shared::<zeste_auth::IdentityCache>()`,
  `.forget(user_id)` or `.clear()`.

Many requests of one user at once build the identity once. A build that
fails is not kept. The identity is built on the primary database, even
for a request that reads a replica. At most 10,000 identities are kept
(`.identity_capacity(n)`); in a test's pinned transaction none is, unless
`.cache_identity_in_tests()` says so.

## Creating users and setting passwords

### The commands `createsuperuser` and `changepassword`

The plugin adds Django's two commands to the application's command line
([The command line](cli.md)); `createsuperuser` only when the user model
has `is_staff` and `is_superuser` (a model of the application's own,
without them, has no superuser: its accounts are made by its own
commands), `changepassword` always (it needs only the password).
`createsuperuser` asks the name, the email
(when the user model has a column `email`) and the password, twice; the
password is not shown as it is typed, and a password shorter than the
plugin's minimum is asked again:

```text
$ cargo run -p app -- createsuperuser
Username: admin
Email address: admin@example.org
Password:
Password (again):
Superuser created successfully.
```

For a script or the CI, `--noinput` asks nothing: `--username` is
required, `--email` is optional, and the password is read from
`ZESTE_SUPERUSER_PASSWORD`, as Django reads `DJANGO_SUPERUSER_PASSWORD`:

```text
$ ZESTE_SUPERUSER_PASSWORD=a-good-password cargo run -p app -- createsuperuser --username admin --email admin@example.org --noinput
Superuser created successfully.
```

With a user model that says its [confirmed address](#confirmed), the
superuser's is said confirmed: they sign in at once.

Without the variable, the user is created without a usable password, as
Django does, and the command says so. A name already taken (whatever
its case: a sign-in reads it without case), a missing `--username`, a
password too short are refused in words, and the command fails:

```text
Error: That username is already taken (`admin`).
--noinput needs --username: the new superuser's name (and its password in ZESTE_SUPERUSER_PASSWORD)
ZESTE_SUPERUSER_PASSWORD: This password is too short. It must contain at least 8 characters.
```

The user is `is_staff` and `is_superuser`, and active. It is written as
the tests' users are (`t.user(..)`, through the plugin's
[`CreateUsers`](api:zeste::api::CreateUsers)), with the plugin's
hasher: a user model without the columns `is_staff` and
`is_superuser` is told so.

`changepassword <username>` asks a new password twice, sets it, and
signs the user out everywhere ([Signing out](#signing-out)):

```text
$ cargo run -p app -- changepassword alice
Changing password for user 'alice'
Password:
Password (again):
Password changed successfully for user 'alice'
```

Both are tested as any command of a plugin is, with
[`t.command(..)`](testing.md#what-a-test-reads-besides-the-answer).

### From code: the plugin's `Passwords`

A user created by the application's own code (a member, by a command of
its own: the [tutorial](tutorial/part5-users.md#creating-users) writes
one) is given a password by the plugin's
[`Passwords`](api:zeste_auth::Passwords). It hashes the password with
the plugin's hasher (PBKDF2 in Django's format by default, see
[Passwords](#passwords)), and writes it; a password shorter than the
plugin's minimum (`.min_password_length(..)`) is refused, as a reset
refuses it:

```rust
zeste_auth::passwords::<User>(&app)?.set(&db, user_id, "a-good-password").await?;
```

It takes the user's key, `user.id` (a `UserId`), or the raw key it holds
(`1`, an `i64` read elsewhere); another table's key does not compile.
`passwords` finds it among the application's services: an error when
the application has no [`Auth<User>`](api:zeste_auth::Auth). (An import
that writes hashes of its own uses a hasher of
[`zeste_auth::password`](api:zeste_auth::password):
`Pbkdf2::default().hash(password)?`.) As the commands and the routes do,
`set` **signs the user out everywhere**: their refresh tokens issued
before are refused (Django's `set_password` and `save` end the user's
sessions the same way). Give it a transaction (`tx.db()`) to write the
password and the sign-out together.

`Passwords::sign_out(&db, user_id)` signs a user out everywhere without
changing their password, as `POST /auth/logout/all` does: for an admin's
command that disables an account, or a device lost:

```rust
let passwords = zeste_auth::passwords::<User>(&app)?;
db.execute(&Update::<User>::new().set(User::is_active(), false).filter(User::id().eq(user_id))).await?;
passwords.sign_out(&db, user_id).await?;   // its refresh tokens refused
```

An inactive account is refused at its next request anyway; the access
token of an active one lives until it expires (below).

A user row whose `password` is empty cannot sign in, and cannot ask for
a password reset either: like Django, `zeste-auth` sends no reset mail
for an account without a usable password. `.reset_without_password()`
sends it one, for accounts imported without a password
([Password reset](#password-reset-and-activation-by-mail)).

**From Django.** When zeste works on a database that a Django application
also uses, `manage.py createsuperuser` or `changepassword` there writes a
hash that zeste reads.

## The routes

The plugin mounts these routes. They are plain routes, not resources:

| Route | Body | Answer |
| --- | --- | --- |
| `POST /auth/token` | `username` (or an email), `password` | `{refresh, access}`; 401 `{"detail": "No active account found with the given credentials"}`, or, the password right but the [address to confirm](#confirmed), `{"detail": "Confirm your e-mail address first, by the mail sent to it.", "code": "not_confirmed"}` |
| `POST /auth/token/refresh` | `refresh` | `{access}` (`{access, refresh}` with [rotation](#rotation)); 401 `{"detail": "Token is invalid or expired", "code": "token_not_valid"}` |
| `GET /auth/me` | | the signed-in user ([Who am I](#who-am-i)) |
| `PATCH /auth/me` | the fields the application lets a user change, with `.me::<Out, In>()` | the user |
| `POST /auth/password` | `old_password`, `new_password` | `{detail, refresh, access}` ([Changing one's password](#changing-ones-password)) |
| `POST /auth/logout` | `refresh` | `{"detail": "Successfully logged out."}` ([Signing out](#signing-out)) |
| `POST /auth/logout/all` | | `{"detail": "Successfully logged out everywhere."}` |
| `POST /auth/code` | `username` | `{success: true}`, and a mail with a sign-in code |
| `POST /auth/code/token` | `username`, `code` | `{refresh, access}`; 401 `{"detail": "Invalid or expired code."}` |
| `POST /auth/pwreset` | `username` | `{success: true}`, and a mail with a reset token |
| `POST /auth/pwreset/process` | `username`, `token`, `password` | `{success: true}`, or 400 `{success: false}` |
| `POST /auth/activate` | `username` | `{success: true}`, and a mail with an activation token |
| `POST /auth/activate/process` | `username`, `token` | `{success: true}`, or 400 `{success: false}` |
| `POST /auth/register` | the application's input, `password` | 201 `{"detail": "Verification e-mail sent."}` ([Signing up](#signing-up)) |
| `POST /auth/email/confirm` | `token` | `{"detail": "ok", "email": …}` ([Email verification](#email-verification)) |

The last two are there only when the application turns them on.

`/auth/me`, `/auth/password` and `/auth/logout/all` are a signed-in
user's: without an access token, or with one expired, they answer 401
`{"detail": …}`. The others are anyone's.

A few rules hold for all of them:

- A body is JSON, or a form (`application/x-www-form-urlencoded`), as
  simplejwt accepts (`PATCH /auth/me` reads JSON).
- A missing field is answered 400, in DRF's shape:
  `{"password": ["This field is required."]}`.
- The routes that send a mail answer the same whether the account exists
  or not. A client cannot use them to learn which names exist.
- They are in the [OpenAPI document](openapi.md), tagged `auth` in a
  group "Signing in", each with who may call it, and in `zeste routes`.
- The routes end as the application's
  [trailing slash](resources.md#trailing-slashes) says: under
  `TrailingSlash::Always`, `POST /auth/token/` signs in, `POST
  /auth/token` is a 404, and the OpenAPI document says `/auth/token/`.
  simplejwt's `TokenObtainPairView` is mounted wherever `urls.py` puts
  it; zeste puts it in the form of the rest of the API.

### Where the routes are: the prefix

Every route is below one prefix, `/auth` unless `.prefix(..)` says
another:

```rust
Auth::<User>::from_env()?.prefix("/api/v3/auth")   // /api/v3/auth/token, /api/v3/auth/me…
Auth::<User>::from_env()?.prefix("")               // /token, /token/refresh, /me…
```

`.prefix("")` serves the token routes where simplejwt's usual `urls.py`
puts them, `/token` and `/token/refresh`: for clients written for a
Django application. The test client's `sign_in` and `logout` find the
routes wherever the prefix puts them.

### Leaving parts out

Each group of routes can be left out; the routes are then a 404, and
the OpenAPI document does not have them:

| Method | Leaves out |
| --- | --- |
| [`.without_codes()`](api:zeste_auth::Auth::without_codes) | `/auth/code`, `/auth/code/token` |
| [`.without_reset()`](api:zeste_auth::Auth::without_reset) | `/auth/pwreset`, `/auth/pwreset/process` |
| [`.without_me()`](api:zeste_auth::Auth::without_me) | `/auth/me` |
| [`.without_password_change()`](api:zeste_auth::Auth::without_password_change) | `/auth/password` (a reset and `changepassword` still change a password) |
| [`.without_logout()`](api:zeste_auth::Auth::without_logout) | `/auth/logout`, `/auth/logout/all` |

Other parts are the other way round, off unless the application turns
them on:

| Method | Turns on |
| --- | --- |
| [`.with_activation()`](api:zeste_auth::Auth::with_activation) | `/auth/activate`, `/auth/activate/process`: they confirm the user's address; for a model without [`CONFIRMED`](#confirmed), they let an account an administrator turned off turn itself on again |
| [`.registration::<In>()`](api:zeste_auth::Auth::registration) | `/auth/register`, and the activation routes ([Signing up](#signing-up)) |
| [`.verify_email()`](api:zeste_auth::Auth::verify_email) | `/auth/email/confirm`, and a new address kept aside by `PATCH /auth/me` ([Email verification](#email-verification)) |

Sign-in codes, the reset, the activation, sign-up and email verification
send mails. An application that keeps one of them and has no
[`Mailer`](mail.md) is told by `zeste check` (and the tests'
`zeste::testing::problems`, and the log when the application starts), not
by a 500 at the first mail:

```text
zeste_auth: sign-in codes (.without_codes()), password reset (.without_reset()) send mails, and the application has no zeste::mail::Mailer: add one (`.with(Mailer::from_env()?)`), or leave them out
```

## Who am I {#who-am-i}

`GET /auth/me` answers who the access token signs in. By default, the
basic identity, from the user model and the plugin's groups:

```text
GET /auth/me
Authorization: Bearer eyJ0eXAiOiJKV1Qi…
```

```json
{"id": 7, "username": "ana", "email": "ana@railway.example", "is_staff": false, "is_superuser": false, "groups": ["drivers"]}
```

A user model of the application has more than that, and a user may
change some of it: their email, their station. dj-rest-auth's
`/auth/user/` does that with a `UserDetailsSerializer`; zeste-auth with
the application's own [serializer](serializers.md) and
[input](inputs.md) of its user model, given to the plugin:

```rust
// sample/crates/accounts/accounts-api/src/lib.rs
{{#include ../../sample/crates/accounts/accounts-api/src/lib.rs:me}}
```

```rust
// sample/src/lib.rs, in app()
zeste_auth::Auth::<accounts_models::User>::from_env()?
    .groups(accounts_models::auth_groups())
    .me::<accounts_api::MeOut, accounts_api::MeIn>()
```

`GET /auth/me` then answers `MeOut`, with the fields the request asks
for (`?fields=id,email`, as on a resource). `PATCH /auth/me` reads
`MeIn`, as a resource's partial update reads its input: its validation
(the keys it points to exist, the values that must be unique are), the
model's behaviours and hooks, in a transaction; and answers `MeOut`:

```text
PATCH /auth/me
Authorization: Bearer eyJ0eXAiOiJKV1Qi…
Content-Type: application/json

{"email": "ana@elsewhere.example", "home_station": 1}
```

```json
{"id": 7, "username": "ana", "email": "ana@elsewhere.example", "is_staff": false, "home_station": 1}
```

(The sample also [verifies a new address](#email-verification): there,
the answer keeps the old one until it is confirmed.)

A field the input does not have (`username`, `is_staff`) is not
changed. A refusal is DRF's: `{"home_station": ["Invalid pk \"999\" -
object does not exist."]}`. Without `.me(..)`, there is no `PATCH`
(405).

The serializer and the input must be of the plugin's user model. Another
model's does not compile:

```text
error[E0277]: `.me::<Out, In>()` takes a serializer and an input of the user model `zeste_auth::models::User`, and this one's model is `zeste_auth::models::Group`
```

**A richer "me"**: a route that answers what is not the user's row (their
loans, their rights), or reads another body, is a
[view](views.md) of the application's, beside the plugin's (leave the
plugin's out with `.without_me()` if it takes the same path):

```rust
/// The signed-in user, with their loans.
#[derive(View)]
#[view(path = "me")]
#[rule(authenticated)]
pub struct Me;

#[actions]
impl Me {
    #[action(GET, path = "")]
    pub async fn read(ctx: &Ctx) -> Result<MeWithLoans, ApiError> {
        let user = ctx.user.as_ref().ok_or(ApiError::Unauthorized)?;
        …
    }
}
```

## Signing up {#signing-up}

Sign-up is off unless the application turns it on, with its own
[input](inputs.md) of its user model: what someone signing up may give.
The sample's:

```rust
// sample/crates/accounts/accounts-api/src/lib.rs
{{#include ../../sample/crates/accounts/accounts-api/src/lib.rs:register}}
```

```rust
// sample/src/lib.rs, in app()
zeste_auth::Auth::<accounts_models::User>::from_env()?
    .me::<accounts_api::MeOut, accounts_api::MeIn>()
    .registration::<accounts_api::RegisterIn>()
    .verify_email()
```

`POST /auth/register` reads the body by the input, as a resource's
creation does (its checks, the keys it points to, the values that must
be unique, the model's behaviours and hooks, in a transaction), with a
`password` the plugin reads itself:

```text
POST /auth/register
Content-Type: application/json

{"username": "zoe", "email": "zoe@railway.example", "password": "zoe-password"}
```

```json
{"detail": "Verification e-mail sent."}
```

The answer is a 201, dj-rest-auth's with allauth's mandatory
verification. The account is created **to confirm**, its password hashed
(never the input's, should it have a field of that name), and the mail
`auth_register` sends the token that confirms it, at
`/auth/activate/process` (`username`, `token`). Until then the account
does not sign in by its password ([A confirmed address](#confirmed)).
`.registration(..)` turns
[activation](#password-reset-and-activation-by-mail) on, so that
`/auth/activate` sends the token again to someone who lost the mail.

The test that runs it, in the sample:

```rust
// sample/tests/auth_signup.rs
{{#include ../../sample/tests/auth_signup.rs:sign_up}}
```

What is refused, in DRF's shape, all together:

- a name or an address already taken, compared without case as a
  sign-in reads them: `{"username": ["A user with that username already
  exists."]}`, `{"email": ["A user with that email address already
  exists."]}`. The application's choice, rather than an answer that
  says nothing: someone who signs up twice learns why, and the
  [limits](#limits) keep anyone from trying every name;
- a password missing or too short (`{"password": ["This password is too
  short. It must contain at least 8 characters."]}`);
- an address missing: the token is mailed to it, so the plugin requires
  it even when the column may be null;
- what the input refuses (`{"username": ["Enter a valid username. This
  value may contain only letters, numbers, and @/./+/-/_ characters."]}`,
  `{"home_station": ["Invalid pk \"999\" - object does not exist."]}`).

A field the input does not have (`is_staff`, `is_confirmed`) is not
written. The name and the address are read under their columns' names
(`username`, `email`: `AuthUser::LOGIN`'s first and `AuthUser::EMAIL`).
Sign-ups are limited as the other routes that mail are, per name and per
address: the sixth in a minute for the same address is a 429.

The input must be of the plugin's user model; another model's does not
compile:

```text
error[E0277]: `.registration::<In>()` takes an input of the user model `zeste_auth::models::User`, and this one's model is `zeste_auth::models::Group`
```

A user model without a column for an account to confirm
(`AuthUser::CONFIRMED`, else `IS_ACTIVE`), or for its address
(`AuthUser::EMAIL`), cannot be signed up to: `zeste check` says so.

### A confirmed address {#confirmed}

With `AuthUser::CONFIRMED`, a sign-up writes the column false and leaves
`is_active` alone. What proves that the user reads their mail writes it
true:

- the token of the sign-up's mail, or of `/auth/activate`'s
  (`/auth/activate/process`);
- a password reset;
- a mailed [sign-in code](#sign-in-codes);
- the confirmation of [a new address](#email-verification).

An account to confirm, whose password is right, is told so, and only
then: someone who does not know the password learns nothing.

```json
{"detail": "Confirm your e-mail address first, by the mail sent to it.", "code": "not_confirmed"}
```

`.unconfirmed_sign_in()` lets it sign in by its password all the same:
an application that only shows a reminder.

**An account the application blocked** (`is_active` false) gets no mail,
and a token mailed before does nothing: it stays blocked.

**A password chosen before the address was proved** may be a stranger's,
who signed up with an address that is not theirs. When the address's
owner signs in by a code, that password is replaced by one nobody knows;
a reset gives them theirs. (Not with `.unconfirmed_sign_in()`, where the
password already signs in.)

**Without `CONFIRMED`**, `is_active` says both, as in a Django
application that uses it for sign-ups: the account is created inactive,
and activating it makes it active. An account an administrator blocked
can then activate itself again, so `zeste check` warns:

```text
zeste_auth: sign-up (.registration::<In>()) lets a blocked account activate itself again: `is_active` also says that an address is to confirm. Give the user model `accounts_user` a column of its own for that: `zeste_auth::user_confirmed`, and `const CONFIRMED: Option<&'static str> = Some("is_confirmed")`
```

It refuses a `CONFIRMED` that is not a `bool` column of the model:

```text
zeste_auth: the user model `accounts_user` says its confirmed address is in `confirmed` (AuthUser::CONFIRMED), and the column is a `text`, not a `bool`
```

### Signing up from a page {#sign-up-page}

A site's form can be posted to `/auth/register`: accepted, the browser is
sent to `next`; refused, back to the form with
`failed=invalid&fields=email,password`
([A page's form](#cookies)). What was typed is then lost. A page that
keeps it signs up by its own handler, with the feature `pages` of
zeste-auth and [`zeste_auth::pages::sign_up`](api:zeste_auth::pages::sign_up):

```rust
// sample/tests/auth_signup/page.rs
{{#include ../../sample/tests/auth_signup/page.rs:sign_up}}
```

```html
{{#include ../../sample/tests/auth_signup/sign_up.html}}
```

It does what the route does: the input's checks, the limits, the mail.
A refusal gives the [form](pages/pages-and-forms.md) back, each value but
the password, each field's errors in the page's language; too many
attempts is an error of no field.

## Email verification {#email-verification}

With [`.verify_email()`](api:zeste_auth::Auth::verify_email), a user who
changes their address through `PATCH /auth/me` keeps the old one until
they confirm the new one, from a mail sent to it:

```text
PATCH /auth/me
Authorization: Bearer eyJ0eXAiOiJKV1Qi…

{"email": "ana@elsewhere.example", "home_station": 1}
```

```json
{"id": 7, "username": "ana", "email": "ana@railway.example", "is_staff": false, "home_station": 1}
```

The other fields are written; the new address waits in the plugin's
table `zeste_auth_email` (one per user: a new change replaces it), and
the mail `auth_email_confirm` sends it a token. Until it comes back, the
old address is the one that signs in and is mailed. `POST
/auth/email/confirm` takes the token, from anyone (a link opened in a
browser is not signed in), and the address becomes the user's, through
the input's model: its behaviours and hooks see the change then.

```text
POST /auth/email/confirm

{"token": "W3hP…"}
```

```json
{"detail": "ok", "email": "ana@elsewhere.example"}
```

A token is used once and is valid as long as a reset token (3 days). A
wrong or expired one is 400 `{"token": ["Invalid or expired token."]}`.
An address another user has is refused when it is asked for, and again
when it is confirmed (taken in between): `{"email": ["A user with that
email address already exists."]}`. The same address but for case, or
none (`null`), is written at once. A change of address is limited as the
other mails are.

```rust
// sample/tests/auth_signup.rs
{{#include ../../sample/tests/auth_signup.rs:verify_email}}
```

Verification needs `.me::<Out, In>()`: without a `PATCH /auth/me`, there
is no address to change, and `zeste check` says so. At sign-up, the
activation mail already proves the address. An application with
[`CONFIRMED`](#confirmed) whose `PATCH /auth/me` changes the address
without `.verify_email()` is warned by `zeste check`: the new address
would be said confirmed.

## Changing one's password {#changing-ones-password}

`POST /auth/password` changes the signed-in user's password. The old
one is checked, under the same [limits](#limits) as a sign-in; the new
one must be as long as the plugin's minimum:

```text
POST /auth/password
Authorization: Bearer eyJ0eXAiOiJKV1Qi…

{"old_password": "ana-password", "new_password": "a-new-password"}
```

```json
{"detail": "New password has been saved.", "refresh": "eyJ0eXAiOiJKV1Qi…", "access": "eyJ0eXAiOiJKV1Qi…"}
```

The refusals are Django's words, in DRF's shape:

```json
{"old_password": ["Your old password was entered incorrectly. Please enter it again."]}
{"new_password": ["This password is too short. It must contain at least 8 characters."]}
```

Every token the user had before is then refused at its next refresh:
their other devices sign in again. The client that changed it is given
new tokens, as Django's `update_session_auth_hash` keeps the session
that changed the password. A password reset and `changepassword` sign
the user out the same way.

## Tokens

The tokens are simplejwt's, so that Django and zeste accept each other's
tokens when they share the secret. A token is signed with HS256 and
carries these claims:

- `token_type`: `access` or `refresh`;
- `user_id`, the user's id, written as text (as simplejwt writes it);
- `exp`, `iat` and `jti`;
- `aud` and `iss`, when an audience and an issuer are set:
  `.audience("my-app", "my-app")`, or `ZESTE_JWT_AUDIENCE` and
  `ZESTE_JWT_ISSUER` with `from_env()`. Once they are set, a token without
  them is refused;
- `su: "superuser"` for a superuser;
- your own claims, added with `.claims(|user, claims| …)`, where `claims`
  is a JSON map.

An access token lasts 5 minutes and a refresh token 15 days.
`.lifetimes(access, refresh)` changes both. A sign-in sets the user's
`last_login`.

`POST /auth/token/refresh` gives a new access token for a refresh
token, with the same extra claims, as long as the user still exists and
is active and the token is not [signed out](#signing-out). By default
it gives no new refresh token: the client signs in again when the
refresh token expires.

> **Coming from Django:** simplejwt's default refresh lifetime is one
> day; zeste-auth's is 15 days.

### Rotation {#rotation}

`.rotate_refresh()` is simplejwt's `ROTATE_REFRESH_TOKENS` with
`BLACKLIST_AFTER_ROTATION`: a refresh answers a new refresh token too,
`{access, refresh}`, and the one sent is refused from then on. A refresh
token is used once; one stolen and used after its owner is refused, and
two requests that send the same token at once get one pair between
them:

```json
{"detail": "Token is blacklisted", "code": "token_not_valid"}
```

## Personal API tokens {#api-tokens}

A script, a CI job, another service calls the API as one of the users,
for months, without a password: it holds a **personal API token**, which
its user made, named, and can revoke. GitHub's personal access tokens;
DRF's `TokenAuthentication`, with names.

```rust
// sample/tests/auth_routes/api_tokens.rs
Auth::new("test-secret").api_tokens()
```

```text
POST   /auth/tokens        {"name": "the backup script", "days": 30}
  201  {"id": 4, "name": "the backup script", "prefix": "zeste_Qx3a",
        "created": "…", "expires": "…", "last_used": null,
        "read_only": false, "paths": [], "token": "zeste_Qx3aT0…"}
GET    /auth/tokens        the user's tokens, the newest first: never the token
DELETE /auth/tokens/4      204: refused from now on; 404 for another's
```

- **The token is shown once**, in the answer that makes it. The table
  `zeste_auth_api_token` keeps its SHA-256 (256 random bits need no salt
  nor a slow hash) and its first characters, for a list to tell the
  tokens apart.
- **It is sent as any token**: `Authorization: Bearer zeste_…`, or DRF's
  `Authorization: Token zeste_…`. Its `zeste_` start tells it from a JWT,
  and lets a secret scanner (GitHub's) find one pushed by mistake.
- **It is its user's**: the request is that user's, with their groups
  and the application's `identity` hook, as a JWT's. An inactive user's
  tokens are refused. A token that expired, or was revoked, is a `401`.
- `days` (1 to 3650) gives it an end; without, it lives until it is
  revoked. Signing out and a new password leave the tokens: they are
  revoked one by one.
- The routes need a signed-in user (a JWT, a cookie, or a full token: a
  token may make others; a limited one may not, below). They are in the
  [OpenAPI](openapi.md) document, tag `auth`.

### A token limited to what its script does {#scopes}

A backup script reads; an export job reads one part of the API. Give
its token **no more** than that: if it leaks, it can do no more either.

```text
POST /auth/tokens  {"name": "the backup script", "read_only": true}
POST /auth/tokens  {"name": "the documents' export", "paths": ["/api/documents"]}
```

- **`read_only`**: it may call `GET`, `HEAD`, `OPTIONS` only. A `POST`,
  `PATCH`, `PUT` or `DELETE` with it is a **403**.
- **`paths`** (at most 20, each starting with `/`): it may call these
  paths and below (`/api/documents` lets in `/api/documents/12`, not
  `/api/documentsx`). Another path is a **403**. Both may be given.
- A scope **only narrows**: the token is its user's, and the user's rules
  still apply. A read-only token of a user who may not read the bills
  does not read the bills.
- It is checked **once, before anything else**, for every resource,
  view, page and plugin route ([A limited
  credential](authentication.md#scope)): zeste-auth's own routes too, so
  a limited token cannot make itself a wider one (`POST /auth/tokens` is a
  write, and not among its paths).

```rust
// sample/tests/auth_routes/api_tokens.rs
{{#include ../../sample/tests/auth_routes/api_tokens.rs:scoped}}
```

**Its last use**, `last_used`, is in the list: the tokens no script uses
any more stand out, to revoke. It is written at most once an hour per
token (a script calling a thousand times an hour writes once), and by a
request served on the primary only: a token used only by reads served on
a [replica](databases.md) has its use noted at its next request on the
primary.

## Signing out {#signing-out}

`POST /auth/logout` signs a refresh token out: it is refused from then
on, by a refresh and by a second sign-out. It needs no access token, as
simplejwt's `TokenBlacklistView`: the refresh token is the proof.

```text
POST /auth/logout

{"refresh": "eyJ0eXAiOiJKV1Qi…"}
```

```json
{"detail": "Successfully logged out."}
```

`POST /auth/logout/all`, signed in, signs the user out everywhere: every
refresh token of theirs issued until then is refused (a stolen phone, a
password that leaked). A password change, a reset, `changepassword`,
`Passwords::set` and `Passwords::sign_out` do the same. A sign-in in the
same second as such a sign-out keeps its tokens (they say they were
issued the second after: a token's time is in whole seconds).

An access token is not looked up, as simplejwt does not look it up: it
stays valid until it expires, 5 minutes by default. A client that signs
out forgets its access token too.

### The blacklist

What is signed out is kept in the plugin's table `zeste_auth_blacklist`,
in the domain `zeste_auth` (its migration comes with the plugin): a
refresh token by its `jti`, until it would have expired; and, for
"everywhere", one row per user that refuses their tokens issued before
a time, kept as long as such a token lives. It is read when a refresh
token is used (a refresh, a sign-out), never for an access token. The
command `auth-clean` deletes the rows no token needs any more
(simplejwt's `flushexpiredtokens`), with the expired sign-in codes.

This is zeste's own table: a token signed out in a Django application
that shares the secret, in simplejwt's `token_blacklist_*` tables, is
not refused by zeste, and the other way round.

### Checking only: tokens another service issues

While an application moves to zeste module by module, its clients may
keep signing in to the old service (Django) and send the same token to
both. `.verify_only()` turns the plugin into a token checker only:

```rust
.with(
    Auth::<User>::new(&secret)
        .audience("my-app", "my-app")
        .verify_only()
        .groups(MyGroups),
)
```

No route is mounted (`/auth/token` answers 404), no table is added (no
`zeste_auth_code`, no `zeste_auth_blacklist`, no `zeste_auth_email`), and no command. Each request is checked as usual: the
user is read, an inactive one is refused, and the groups and
`.identity(..)` are filled in. A refresh token is not accepted as an
access token.

## A browser signed in with cookies {#cookies}

A front end that keeps its tokens in JavaScript can lose them to a
script injected in the page. A browser can keep them in **`HttpOnly`
cookies** instead, out of any script's reach:

```rust
// sample/tests/auth_routes/cookies.rs
Auth::new("test-secret")
    .rotate_refresh()
    .cookies(Cookies::new().insecure().trusted_origin("https://app.railway.example"))
```

- `POST /auth/token` (and every route that answers a token pair)
  answers the tokens as before, and **sets two cookies**: `zeste_access`
  (`Path=/`, its life the access token's) and `zeste_refresh`
  (`Path=/`, its life the refresh token's), both
  `HttpOnly; SameSite=Lax` and `Secure`.
- **Every request without an `Authorization` header is authenticated by
  the access cookie**: the resources, the [pages](pages/index.md), `/auth/me`.
  A header still wins.
- **The browser stays signed in**: when the access cookie has expired,
  the server renews it from the refresh cookie before it serves the
  request, and the answer sets the new one
  ([Staying signed in](#staying-signed-in)).
- `POST /auth/token/refresh` with no body reads the refresh cookie, and
  sets the new cookies. `logout` reads it too and refuses it from then
  on; `logout/all` refuses every token of the user the access cookie
  is. Both clear the cookies, even when the refresh token was missing or
  already refused (a `400` or a `401`): the browser ends signed out.
  (zeste 0.0.1 set the refresh cookie at `/auth`; a sign-in and a
  sign-out expire that old cookie.)
- `Cookies::names(..)` renames them, `strict()` says `SameSite=Strict`
  (a link from another site then arrives signed out), `insecure()` drops
  `Secure` for a development server over http, `without_renewal()` leaves
  the renewal to the front end.

**A page's form.** An HTML page signs in with a form posted to the same
route: `username`, `password`, and `next`, the page to go to after. A
form (`application/x-www-form-urlencoded`) is answered with a `303`, not
JSON: signed in, to `next` (a path of the site; anything else is `/`),
the cookies set; refused, back to the page the form was on (its
`Referer`), why in its query:

| Query | Why |
| --- | --- |
| `failed=1` | a wrong name, password, code or token |
| `failed=unconfirmed` | the password is right, the [address is to confirm](#confirmed) |
| `failed=throttled&wait=42` | too many [attempts](#limits): the seconds to wait |
| `failed=invalid&fields=email,password` | the fields refused (a sign-up, a new password) |
| `failed=error` | the server failed: the log says why |

The other routes answer a form the same way: `logout`, `code`,
`pwreset`, `register`… ([Users and rights](pages/users.md#sign-in)).

### Staying signed in {#staying-signed-in}

An access token lives minutes, a refresh token days. A front end asks
`/auth/token/refresh` when the first has expired; a page's reader has no
script to do it. So the server does: a request whose access cookie has
expired, with a valid refresh cookie and no `Authorization` header, is
served as the user's, and its answer carries a new `zeste_access`. It is
then `Cache-Control: private, no-store`, so that no shared cache keeps
the cookie.

- The refresh cookie is **not** rotated by it, `.rotate_refresh()` or
  not: two tabs at once would refuse each other. A sign-out, a new
  password, an account blocked end it as they end any refresh token.
- A session that has ended (signed out elsewhere, the account inactive)
  clears both cookies. A [page](pages/index.md) is then served as to
  anyone; the API answers its 401.
- The refresh cookie is at `/` for that, sent with every request of the
  site. `Cookies::without_renewal()` keeps it to zeste-auth's routes, and
  a request is anonymous once the access token has expired.
- The files of a front end and of the storage are served without a look
  at the session, so that they keep their caching. A plugin's route says
  the same with [`Route::without_session`](api:zeste::api::Route::without_session).

**CSRF.** A cookie is sent by the browser whoever asks: another site's
page could post a form to yours with your user's cookie. So **a request
a cookie authenticates, other than `GET`, `HEAD` and `OPTIONS`, must
come from the site**: its `Origin` (else its `Referer`) is the
request's own host, or an origin of `trusted_origin(..)`. Otherwise:

```text
403 {"detail": "CSRF: this request comes from https://evil.example, not from this site."}
```

`SameSite=Lax` already keeps a browser from sending the cookie with
another site's `POST`; the origin is the second lock. A request with an
`Authorization` header is not checked: another site cannot set a header.
A page's own forms pass: a browser sends their `Origin`. A form posted to
zeste-auth's routes from another site is refused too, the reader signed
in or not: another site could sign them in to an account of its own.

## Passwords

zeste reads three formats of stored password, whatever the application
writes:

```text
pbkdf2_sha256$<iterations>$<salt>$<hash>        Django's PBKDF2
$argon2id$v=19$m=19456,t=2,p=1$<salt>$<hash>     argon2, a PHC string
argon2$argon2id$v=19$m=102400,t=2,p=8$<salt>$<hash>   Django's argon2
```

As Django's `PASSWORD_HASHERS`, one hasher writes the new passwords:

- **PBKDF2**, by default, in Django's format, with 1,200,000 iterations
  (Django 6's count); `.iterations(n)` changes them. A password set by
  zeste is one Django reads, and the other way round.
- **argon2id**, with `.argon2()` (or `ZESTE_AUTH_HASHER=argon2`), as a PHC
  string, at the argon2 crate's costs (19 MiB, 2 passes, 1 lane);
  `.hasher(Argon2::new(65536, 3, 1)?)` for more. Older argon2i hashes
  are read too.

A stored hash is made again by the writing hasher at its next sign-in
when it is weaker than what that hasher makes now (fewer iterations;
less memory, fewer passes, or not argon2id), or in an older format (a
pbkdf2 hash once argon2 writes). An argon2 hash is never made pbkdf2:
an application going back to PBKDF2 keeps its argon2 hashes.

```rust
use zeste_auth::password::Argon2;

Auth::<User>::from_env()?.argon2()                              // argon2id writes
Auth::<User>::from_env()?.hasher(Argon2::new(65536, 3, 1)?)     // stronger costs
Auth::<User>::from_env()?.also_read(WordPressHashes)            // one more format read
```

Another system's format (an imported WordPress's, say) is a
[`PasswordFormat`](api:zeste_auth::password::PasswordFormat) of the
application's (`recognises`, `verify`, `outdated`), added with
`.also_read(..)`: its users sign in, and their hashes are made again in
the writer's format. One zeste may also write implements
[`Hasher`](api:zeste_auth::password::Hasher) (`hash`).

An empty hash, one that starts with `!` (Django's "unusable password"),
or one no format recognises never matches.

Two protections are built in:

- A sign-in with an unknown name takes as long as one with a wrong
  password, so the time of the answer does not tell which names exist.
- A new password (a reset, a change, the commands) has at least 8
  characters; `.min_password_length(n)` changes it. A shorter one is
  answered 400, in Django's words: `{"password": ["This password is too
  short. It must contain at least 8 characters."]}`. The length is the
  only rule: Django's other validators (a common password, one like the
  user's name, all digits) are not there.

## Password reset and activation by mail

`POST /auth/pwreset` mails a reset token to the user, when the account
has a usable password and an email. `POST /auth/pwreset/process` takes the
name, the token and the new password, sets it, and signs the user out
everywhere. It also confirms the [address](#confirmed); for a model
without `CONFIRMED`, with `.with_activation()`, it makes the account
active again.

With `.with_activation()`, `POST /auth/activate` mails a token in the
same way, to an active account whose address is not confirmed, and
`POST /auth/activate/process` confirms it (without `CONFIRMED`: makes the
account active).

**Accounts without a password**, imported from elsewhere or that sign in
by codes, get no reset mail, as in Django: their password may be kept in
a directory, and a reset would open another door.
`.reset_without_password()` mails it to them too, and their first
password is chosen that way. The answer is `{"success": true}` in any
case; the log (`zeste::auth`, at `info`) says which mail was not sent,
and why.

The tokens are those of Django's `PasswordResetTokenGenerator`, keyed by
Django's `SECRET_KEY`: a link sent by Django works in zeste, and the other
way round. The key is `ZESTE_AUTH_SECRET_KEY` (or `.django_secret(key)`);
when it is not set, it is the JWT secret. A token stops working once the
password changes or the user signs in, and after 3 days.

Django reads its clock in local time for these tokens, so zeste reads the
process's local time too. Run both in the same time zone.

## Sign-in codes

A sign-in code lets a user sign in without a password: `POST /auth/code`
mails a code, and `POST /auth/code/token` exchanges it for tokens.

A code has 6 digits and is valid 10 minutes; `.codes(digits, valid)`
changes both (from 4 to 12 digits). A code is used once, and it is refused
after 5 wrong attempts: each one is counted before the code is compared,
so attempts sent at once count as many. It proves the user's address: an
account [to confirm](#confirmed) is confirmed by it. It is kept hashed in the plugin's table
`zeste_auth_code`, and asking again replaces it. Codes are only sent to an
active account with an email.

The table belongs to the domain `zeste_auth`, which the plugin adds to the
application's migrations by itself. `.without_codes()` leaves sign-in
codes out. The command `auth-clean` deletes the expired codes (and the
signed-out tokens and the addresses to confirm that expired):

```text
cargo run -p app -- auth-clean
```

## Mails

Each mail of the plugin is a template of the [mailer](mail.md), with a
default of the plugin's. A template of the mailer with the same name
replaces it, its subject, its text and its HTML:

| Template | Sent by | Its context, besides `user` and `link` |
| --- | --- | --- |
| `auth_code` | `/auth/code` | `code`, `minutes` |
| `auth_pwreset` | `/auth/pwreset` | `token` |
| `auth_activate` | `/auth/activate` | `token` |
| `auth_register` | `/auth/register` | `token` |
| `auth_email_confirm` | `PATCH /auth/me`, a new address | `token`, `new_email` (`user.email` is the old one) |

`user` has `id`, `username` and `email`. The sender is the mailer's
(`ZESTE_MAIL_FROM`, `Mailer::from`); each mail is tagged with its
template's name, for the transport's statistics. The defaults say the
token in plain words ("use this token: …"), and the link when there is
one.

### Links to the front end {#links}

A mail is read in a mail client, and the token in it is sent back by the
application's own page, not typed into the API. `link` is that page's
address, built from a setting:

```rust
// sample/tests/auth_signup.rs
{{#include ../../sample/tests/auth_signup.rs:links}}
```

[`Links::base(url)`](api:zeste_auth::Links::base) (or `ZESTE_AUTH_LINKS`
in `from_env()`) gives each kind of mail a page below `url`:

| Mail | Link |
| --- | --- |
| `auth_code` | `{url}/signin/code?username={username}&code={code}` |
| `auth_pwreset` | `{url}/password/reset?username={username}&token={token}` |
| `auth_activate`, `auth_register` | `{url}/activate?username={username}&token={token}` |
| `auth_email_confirm` | `{url}/email/confirm?token={token}` |

`.code(..)`, `.reset(..)`, `.activate(..)`, `.register(..)` (the
activation's unless given) and `.email_confirm(..)` give a kind a pattern
of its own. A pattern carries `{token}` (`{code}` for a sign-in code),
and may carry `{username}`, `{uid}` (the user's key) and `{email}`; each
value is percent-encoded. Another name, or a pattern without its token,
is said by `zeste check`:

```text
zeste_auth: the link `Links::email_confirm("https://x.example/?t={tokn}")` names `{tokn}`, which a link cannot carry: {token}, {username}, {uid}, {email}
```

Without links, `link` is null and the defaults leave it out: the mail
carries the token alone, as before.

An application without a [`zeste::mail::Mailer`] is told so by `zeste
check` ([Leaving parts out](#leaving-parts-out)).

## Limits on attempts {#limits}

Signing in, with a password or with a code, is limited to 5 **refused**
attempts a minute per account and per client address: a sign-in that
succeeds does not count, so that a class behind one address can sign in
at once. The next attempt is answered
as a [throttled](throttling.md) request is: `429`, a `Retry-After` header,
and DRF's body, `{"detail": "Request was throttled. Expected available in
42 seconds."}`. `.attempts(n, window)` changes the limit. The routes that
send a mail (a sign-up per name and per address, a change of address per
user), and the ones that use a reset or activation token, are limited per
account in the same way; the confirmation of an address, per client
address.

The client address is the peer's. When the peer is one of the proxies
the application names with
[`Application::trusted_proxies`](api:zeste::Application::trusted_proxies),
it is read from its `X-Forwarded-For` header instead: the last address
there that is not itself a trusted proxy. Each proxy appends the address
it received the request from, so the addresses on the right were written
by your proxies, and the first one by whoever sent the request, which
anyone can forge. The setting is the application's, not the plugin's: the
throttle reads the same ([Behind a proxy](throttling.md#trusted-proxies)).

The old password of [a password change](#changing-ones-password) is
limited as a sign-in is: per account and per address.

The attempts are counted in the throttle's counters: in the
[cache](cache.md)'s store when the application has one, so in Redis
every process shares them and a restart does not forget them; in the
process's memory otherwise. They are counted even when throttling is off
(`ZESTE_THROTTLE=off`, a test): they guard the passwords.

### Going further: a master password, sign-in by address {#a-master-password-sign-in-by-address}

Some applications need two unusual ways to sign in. Both are off unless
the application turns them on:

- `.master_password(hash)` sets a password that opens any active account,
  except a superuser's (add `.master_password_for_superusers()` for
  those). It is given as its hash, in a format the plugin reads (pbkdf2, argon2),
  never in clear, or
  through `ZESTE_AUTH_MASTER_PASSWORD_HASH` with `from_env()`. Its tokens
  carry `master: true`, and each sign-in with it is logged at warning
  level.
- `.sign_in_by_ip("203.0.113.0/24", "kiosk")?` makes a request from that
  network, signing in with the name and password `loginbyip`, the user
  `kiosk`. `.ip_credentials(name, password)` changes the special name and
  password. The address is read as the limits read it. A private address
  (IPv4's private, loopback and link-local ranges, IPv6's `::1`,
  `fc00::/7` and `fe80::/10`) is refused outside a development build, since it is a proxy's as often
  as a client's. Its tokens carry `by_ip: true`. The method returns a
  `Result`, because the network may not parse.

Unless the application also calls `.allow_in_production()`, a warning is
logged at start-up when either one is on.

## Reference

### What is not there

- Signed links to an object of the API or a page, opened without
  signing in (django-sesame's): deferred until a project needs them; a
  file's signed link is the storage's (`Storage::signed_url`,
  [Files](files.md)).

- Password validators other than the minimum length (Django's
  `AUTH_PASSWORD_VALIDATORS`).
- Django's blacklist tables (`token_blacklist_*`) are not read: a token
  signed out on one side is still taken by the other
  ([The blacklist](#the-blacklist)).
- An access token is not refused by a sign-out before it expires
  (simplejwt's behaviour).
- `PUT /auth/me`: a user changes their fields with `PATCH`.
- A command that creates a user who is not a superuser (Django has none
  either): the application writes one ([`Passwords`](#from-code-the-plugins-passwords)).
- The limits on attempts are per process, in memory.
- A signed-in user cannot read the address waiting for its confirmation
  (`GET /auth/me` answers the one they have), nor cancel it but by
  asking for another; the old address is not told of the change.
- A sender per template: the mails go from the mailer's sender.

### The builder

| Method | Default | What it does |
| --- | --- | --- |
| [`.api_tokens()`](api:zeste_auth::Auth::api_tokens) | off | [personal API tokens](#api-tokens): `{prefix}/tokens`, `Bearer zeste_…` |
| [`Auth::new(secret)`](api:zeste_auth::Auth::new) | | tokens signed with `secret` |
| [`Auth::from_env()`](api:zeste_auth::Auth::from_env) | | reads the variables below; fails without `ZESTE_JWT_SECRET` |
| [`.groups(groups)`](api:zeste_auth::Auth::groups) | no groups | where a user's groups come from: an [`AuthGroups`](api:zeste_auth::AuthGroups) ([`SlugGroups`](api:zeste_auth::SlugGroups), [`models::groups()`](api:zeste_auth::models::groups)) |
| [`.identity(f)`](api:zeste_auth::Auth::identity) | | adds to each request's identity |
| [`.cache_identity(ttl)`](api:zeste_auth::Auth::cache_identity) | off | keeps each user's identity at most `ttl` ([Keeping the identity](#keeping-the-identity)) |
| [`.identity_reads(tables)`](api:zeste_auth::Auth::identity_reads) | | tables the hook reads by hand-written SQL |
| [`.identity_capacity(n)`](api:zeste_auth::Auth::identity_capacity) | 10,000 | the most identities kept |
| [`.claims(f)`](api:zeste_auth::Auth::claims) | | adds claims to each token |
| [`.audience(audience, issuer)`](api:zeste_auth::Auth::audience) | none | the audience and issuer tokens carry and must carry |
| [`.django_secret(key)`](api:zeste_auth::Auth::django_secret) | the JWT secret | Django's `SECRET_KEY`, for reset and activation tokens |
| [`.lifetimes(access, refresh)`](api:zeste_auth::Auth::lifetimes) | 5 minutes, 15 days | how long tokens are valid |
| [`.prefix(path)`](api:zeste_auth::Auth::prefix) | `/auth` | the path every route is below; `""` for none |
| [`.me::<Out, In>()`](api:zeste_auth::Auth::me) | the basic identity, no `PATCH` | `GET`/`PATCH /auth/me` by the application's serializer and input of its user model |
| [`.rotate_refresh()`](api:zeste_auth::Auth::rotate_refresh) | off | a refresh answers a new refresh token, the old one refused |
| [`.without_codes()`](api:zeste_auth::Auth::without_codes), [`.without_reset()`](api:zeste_auth::Auth::without_reset), [`.without_me()`](api:zeste_auth::Auth::without_me), [`.without_password_change()`](api:zeste_auth::Auth::without_password_change), [`.without_logout()`](api:zeste_auth::Auth::without_logout) | on | leave a group of routes out |
| [`.with_activation()`](api:zeste_auth::Auth::with_activation) | off | the routes that [confirm an address](#confirmed) (without `CONFIRMED`, that reactivate an account, as a reset then does) |
| [`.unconfirmed_sign_in()`](api:zeste_auth::Auth::unconfirmed_sign_in) | off | an account whose address is not confirmed signs in by its password |
| [`.reset_without_password()`](api:zeste_auth::Auth::reset_without_password) | off | a reset is mailed to an account without a usable password too |
| [`.cookies(cookies)`](api:zeste_auth::Auth::cookies) | off | [a browser signed in with cookies](#cookies): [`Cookies`](api:zeste_auth::Cookies)`::new()`, `.names(..)`, `.strict()`, `.insecure()`, `.without_renewal()`, `.trusted_origin(..)` |
| [`.registration::<In>()`](api:zeste_auth::Auth::registration) | off | `POST /auth/register` by the application's input of its user model; turns activation on |
| [`.verify_email()`](api:zeste_auth::Auth::verify_email) | off | a new address through `PATCH /auth/me` waits for `POST /auth/email/confirm` |
| [`.links(links)`](api:zeste_auth::Auth::links) | none | the front end's pages the mails link to ([`Links`](api:zeste_auth::Links)) |
| [`.iterations(n)`](api:zeste_auth::Auth::iterations) | 1,200,000 | PBKDF2 writes, with these iterations |
| [`.argon2()`](api:zeste_auth::Auth::argon2) | off | argon2id writes the new passwords |
| [`.hasher(h)`](api:zeste_auth::Auth::hasher) | PBKDF2 | this [`Hasher`](api:zeste_auth::password::Hasher) writes the new passwords |
| [`.also_read(f)`](api:zeste_auth::Auth::also_read) | pbkdf2, argon2 | one more [`PasswordFormat`](api:zeste_auth::password::PasswordFormat) read |
| [`.min_password_length(n)`](api:zeste_auth::Auth::min_password_length) | 8 | the shortest new password |
| [`.codes(digits, valid)`](api:zeste_auth::Auth::codes) | 6, 10 minutes | sign-in codes |
| [`.attempts(n, window)`](api:zeste_auth::Auth::attempts) | 5 a minute | the limit on attempts, in the throttle's counters; the trusted proxies are the application's ([`Application::trusted_proxies`](api:zeste::Application::trusted_proxies)) |
| [`.master_password(hash)`](api:zeste_auth::Auth::master_password) | off | a password that opens any account |
| [`.master_password_for_superusers()`](api:zeste_auth::Auth::master_password_for_superusers) | off | …superusers' accounts too |
| [`.sign_in_by_ip(network, username)`](api:zeste_auth::Auth::sign_in_by_ip) | off | sign-in by address; returns a `Result` |
| [`.ip_credentials(name, password)`](api:zeste_auth::Auth::ip_credentials) | `loginbyip`, `loginbyip` | the special name and password of sign-in by address |
| [`.allow_in_production()`](api:zeste_auth::Auth::allow_in_production) | | no warning for the two above |
| [`.verify_only()`](api:zeste_auth::Auth::verify_only) | | only checks tokens: no route, table or command |

### Commands

| Command | What it does |
| --- | --- |
| `createsuperuser` | asks a name, an email and a password, and creates a superuser (a user model with `is_staff` and `is_superuser`) |
| `createsuperuser --username NAME [--email ADDRESS] --noinput` | the same without a question, the password from `ZESTE_SUPERUSER_PASSWORD` (none: no usable password) |
| `changepassword NAME` | asks a new password twice, sets it, signs the user out everywhere |
| `auth-clean` | deletes the expired sign-in codes, signed-out tokens and addresses to confirm |

### Environment variables of `from_env()`

| Variable | Meaning |
| --- | --- |
| `ZESTE_JWT_SECRET` | the secret that signs the tokens (required) |
| `ZESTE_AUTH_SECRET_KEY` | Django's `SECRET_KEY`, for reset and activation tokens |
| `ZESTE_JWT_AUDIENCE`, `ZESTE_JWT_ISSUER` | the audience and issuer |
| `ZESTE_AUTH_MASTER_PASSWORD_HASH` | the master password's hash |
| `ZESTE_AUTH_HASHER` | `pbkdf2` (the default) or `argon2`: the hasher of new passwords |
| `ZESTE_AUTH_ITERATIONS` | PBKDF2's iterations (1,200,000 by default; fewer for tests); an error with `argon2` |
| `ZESTE_AUTH_LINKS` | the front end the mails link to ([`Links::base`](api:zeste_auth::Links::base)) |
| `ZESTE_AUTH_IDENTITY_TTL` | seconds each user's identity is kept (`0`, unset: not kept) |

`createsuperuser --noinput` reads `ZESTE_SUPERUSER_PASSWORD`.

### Functions and modules

| Name | What it is |
| --- | --- |
| [`zeste_auth::passwords::<U>(&app)?.set(db, id, password)`](api:zeste_auth::passwords) | sets a user's password, by the plugin's rules (length, hasher); signs them out everywhere |
| [`Passwords::sign_out(db, id)`](api:zeste_auth::Passwords::sign_out) | signs a user out everywhere (`logout/all` from code) |
| [`zeste_auth::password`] | the formats: [`Pbkdf2`](api:zeste_auth::password::Pbkdf2), [`Argon2`](api:zeste_auth::password::Argon2), the traits [`PasswordFormat`](api:zeste_auth::password::PasswordFormat) and [`Hasher`](api:zeste_auth::password::Hasher), the list [`Hashers`](api:zeste_auth::password::Hashers); `usable` |
| [`zeste_auth::tokens::Jwt`] | signs and checks tokens, for tests and tools |
| [`zeste_auth::models`] | the crate's own [`User`](api:zeste_auth::models::User) and [`Group`](api:zeste_auth::models::Group), their [`migrations()`](api:zeste_auth::models::migrations) and [`groups()`](api:zeste_auth::models::groups) |
| [`zeste_auth::migrations()`] | the domain `zeste_auth` (the codes' table, the blacklist, the addresses to confirm), which the plugin adds itself |
| [`zeste_auth::blacklist`] | the blacklist's table, [`BlacklistRow`](api:zeste_auth::blacklist::BlacklistRow) |
| [`zeste_auth::email`] | the addresses to confirm, [`PendingEmail`](api:zeste_auth::email::PendingEmail) |
| [`zeste_auth::Links`] | the front end's pages the mails link to |
| [`zeste_auth::pages::sign_up(&page)`](api:zeste_auth::pages::sign_up) | signs up from a page's own form (feature `pages`) |
| [`IsUserModel`](api:zeste_auth::IsUserModel) | what the model of `.me::<Out, In>()`'s serializer and input must be: the user model |
| [`RegistersUser`](api:zeste_auth::RegistersUser) | the same for `.registration::<In>()`'s input |
