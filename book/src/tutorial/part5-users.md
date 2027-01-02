# Part 5: Users and permissions

So far everyone can do everything. In this part we will:

1. let users sign in, with the `zeste-auth` crate;
2. close the catalogue: everyone reads, only the staff writes;
3. add the loans, in a second domain, where each member sees only their
   own.

## How zeste sees users

zeste itself does not know your users. It asks one question per request:
**who is this?** The answer is an [`Identity`](api:zeste::api::Identity): an id, the flags
`is_staff` and `is_superuser`, and the user's groups. Everything else —
the rules, the modes — reads this identity.

Something must answer the question. You can write it yourself (the
[Authentication](../authentication.md) chapter shows how), or use
**`zeste-auth`**, which does what Django's auth app and
`djangorestframework-simplejwt` do: a user model, password hashing,
`POST /auth/token` to sign in, JSON Web Tokens, `createsuperuser`.

## Adding zeste-auth

`zeste-auth` is a crate of its own, beside `zeste`. Add it next to
`zeste`, at the same version, in the workspace's `Cargo.toml`:

```toml
# Cargo.toml
[workspace.dependencies]
zeste = "0.0.2"
zeste-auth = "0.0.2"
```

and in `app/Cargo.toml`:

```toml
[dependencies]
zeste-auth.workspace = true
```

Then, in `app()`:

```rust
// app/src/lib.rs
{{#include ../../tutorial-project/steps/part5/app/src/lib.rs:9:}}
```

- `.models(zeste_auth::models::migrations())` adds the crate's own user
  and group tables, `auth_user` and `auth_group`, as Django's
  `django.contrib.auth` does. An application can use its own user model
  instead: see [Signing in](../signing-in.md).
- `.with(..)` installs a **plugin**: something that adds routes,
  commands, checks or behaviour to the application. This one adds the
  sign-in routes, below `/auth`, and answers "who is this?" for every
  request.
- `.without_codes()` and `.without_reset()` leave out two groups of its
  routes: sign-in codes and password reset, which send mails, and the
  library has no mailer yet. Without them, `zeste check` says so: a route
  that would answer 500 at its first mail is found before it is served.
- `from_env()` reads the secret that signs the tokens from
  `ZESTE_JWT_SECRET`. Add it to `.env`:

```text
ZESTE_JWT_SECRET=change-me-to-a-long-random-string
```

Without it, the application stops when it starts, with the message of
the `expect`: a setting is read once, when the application is built,
never by a request.

## Creating users

First the tables:

```bash
zeste migrate
```

```text
{{#include ../../tutorial-project/out/p5-migrate.txt:2:}}
```

The plugin brings two domains of migrations: `auth`, its users and
groups, and `zeste_auth`, its own tables.

A member is created by a command of our own: the equivalent of a Django
management command (Django creates its members through a form, or its
admin). Commands are added in `main.rs`:

```rust
// app/src/main.rs
{{#include ../../tutorial-project/steps/part5/app/src/main.rs:3:}}
```

`Insert::<User>::new().value(..)` builds an `INSERT` with typed paths,
and `db.insert(..)` runs it and returns the new row.
`zeste_auth::passwords::<User>(&cmd.app)` gives the plugin's password
rules: `set` refuses a password shorter than its minimum, and stores the
others hashed the way Django hashes them, with the plugin's iterations.

```bash
zeste create-user alice wonderland1
```

```text
{{#include ../../tutorial-project/out/p5-alice.txt:2:}}
```

The librarian is a superuser, and for those the plugin adds Django's
`createsuperuser` to the application's commands. Run without options, it
asks the name, the email and the password (twice, not shown as you
type); for a script, `--noinput` takes the password from
`ZESTE_SUPERUSER_PASSWORD`:

```bash
ZESTE_SUPERUSER_PASSWORD=builder123 zeste createsuperuser --username bob --email bob@library.example --noinput
```

```text
{{#include ../../tutorial-project/out/p5-bob.txt:2:}}
```

Alice is a member; Bob is the librarian (`is_staff`, and
`is_superuser`). `zeste changepassword bob` would ask him a new password,
as Django's `changepassword` does.

## Signing in

`POST /auth/token` takes a user name and a password, and answers two
tokens:

```bash
curl -X POST -H 'Content-Type: application/json' \
     -d '{"username": "alice", "password": "wonderland1"}' localhost:8080/auth/token
```

```json
{"refresh":"eyJ0eXAiOiJKV1Qi…","access":"eyJ0eXAiOiJKV1Qi…"}
```

The client sends the `access` token with each request, in the
`Authorization` header. It is valid for five minutes; `POST
/auth/token/refresh` with the `refresh` token gives a new one. This is
`simplejwt`'s protocol, so existing clients work as they are (they call
`/token`? `.prefix("")` puts the routes there). `GET /auth/me` answers
who the token signs in, `POST /auth/password` changes one's password,
`POST /auth/logout` signs out: [Signing in](../signing-in.md) has them
all.

To keep the commands short, put the tokens in shell variables:

```bash
ALICE=$(curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"username": "alice", "password": "wonderland1"}' localhost:8080/auth/token | jq -r .access)
BOB=$(curl -s -X POST -H 'Content-Type: application/json' \
  -d '{"username": "bob", "password": "builder123"}' localhost:8080/auth/token | jq -r .access)
```

A wrong password is a `401`:

```json
{{#include ../../tutorial-project/out/p5-token-wrong.txt:3}}
```

## Rules: who may do what

Now close the catalogue. In both `books/views.rs` and `authors/views.rs`,
replace `#[rule(anyone)]` with:

```rust
#[rule(staff)]
#[rule(anyone, actions(list, retrieve))]
```

A **rule** says who it is for, and which actions it allows (all of them
when it lists none). The rules are read in order, and the first one that
accepts the request decides. Here: the staff may do everything; anyone
else may only list and retrieve. This is DRF's
`IsAdminUser`-or-`ReadOnly`, without writing a permission class.

An action name that does not exist is a compile error, not a rule that
silently allows nothing. With `actions(lsit, retrieve)`:

```text
error[E0080]: evaluation panicked: a rule of `BookResource` names `lsit`: the resource has no such action (its operations, its `#[actions]`, its behaviours' actions)
  --> crates/catalog/catalog-api/src/books/views.rs:20:24
   |
20 | #[rule(anyone, actions(lsit, retrieve))]
   |                        ^^^^ evaluation of `books::views::_` failed here
```

A creation without a token:

```bash
curl -X POST -H 'Content-Type: application/json' \
     -d '{"title": "Children of Dune", "year": 1976, "author": 1}' localhost:8080/books
```

```json
{{#include ../../tutorial-project/out/p5-anonymous.txt:3}}
```

The answer is `401`: nobody signed in, and signing in might help. With
Alice's token, it is `403`, because signing in did not help:

```bash
curl -X POST -H "Authorization: Bearer $ALICE" -H 'Content-Type: application/json' \
     -d '{"title": "Children of Dune", "year": 1976, "author": 1}' localhost:8080/books
```

```json
{{#include ../../tutorial-project/out/p5-member.txt:3}}
```

And with Bob's, the book is created:

```json
{{#include ../../tutorial-project/out/p5-staff.txt:3}}
```

## A second domain: the loans

Loans are another subject than the catalogue, so they get a domain of
their own:

```bash
zeste add domain lending
zeste add model lending Loan 'borrowed_on:Date' 'returned_on:Option<Date>'
```

`add domain` writes the two crates, `lending-models` and `lending-api`,
and adds them to `app()`:

```rust
// app/src/lib.rs
{{#include ../../tutorial-project/library/app/src/lib.rs:9:}}
```

The loans point to the books and to the users, so `lending-models`
depends on `catalog-models` and on `zeste-auth`. Add to the dependencies
of `crates/lending/lending-models/Cargo.toml`:

```toml
zeste-auth.workspace = true
catalog-models = { path = "../../catalog/catalog-models" }
```

The dates are `jiff`'s `Date`. zeste re-exports `jiff` as
`zeste::db::jiff`, and the tool imports it from there
(`use zeste::db::jiff::civil::Date;`), so the crate needs no dependency
of its own.

The model, in its file `loan.rs` (the tool gave `lib.rs` its module):

```rust
// crates/lending/lending-models/src/loan.rs
{{#include ../../tutorial-project/steps/part5-lending/crates/lending/lending-models/src/loan.rs}}
```

Three new things:

- `book_id` is a `BookId`, the book's key, imported from `catalog-models`
  as `Book` is. `borrower_id` is a [`UserId`](api:zeste_auth::models::UserId), the key of `zeste-auth`'s
  users, imported beside [`User`](api:zeste_auth::models::User). `Loan::of(user)` compares the column
  with `user.id`, the key of the signed-in identity, which is raw (an
  `i64`): a raw key goes to any table's column.
- `db_default = "CURRENT_DATE"` is a default given by the database, written
  in SQL.
- `Loan::of(user)` is a **scope**: a plain function that returns a
  query. It is where a Django developer would write a custom manager
  method, `Loan.objects.of(user)`. You can test it without HTTP, and use
  it anywhere.

Domains are ordered: a domain may point to the domains before it, never
after. `lending` comes after `catalog` and `auth` in `app()`, which is
where the tool put it. Then:

```bash
zeste make
zeste migrate
```

```text
{{#include ../../tutorial-project/out/p5-make.txt:2:}}
```

The library now has two domains. A loan points to a book of the
catalogue, and to a user of `zeste-auth`, drawn faint: its domain is not
the library's own (`zeste diagram --domains catalog,lending --group`):

```d2 title="The library after part 5: a loan points to a book and to a user (zeste diagram)"
{{#include ../../tutorial-project/out/p5-models.d2}}
```

## The loans resource

```bash
zeste add resource lending Loan --rule authenticated
```

The serializers the tool writes take their fields from the model: the
keys `book` and `borrower`, read under these names and checked to exist.
The views you write below name `catalog_models::Book` and
[`zeste_auth::models::UserId`]: add both crates to `lending-api`, as for
the models:

```toml
# crates/lending/lending-api/Cargo.toml
[dependencies]
zeste-auth.workspace = true
catalog-models = { path = "../../catalog/catalog-models" }
```

Then write the serializer and the input:

```rust
// crates/lending/lending-api/src/loans/serializers.rs
{{#include ../../tutorial-project/steps/part5-loans/crates/lending/lending-api/src/loans/serializers.rs}}
```

`returned_on`, nullable, is an `Option<Option<…>>` in the output: the
outer `Option` is "was the field asked for", the inner one is the SQL
`NULL`.

The input has only `book`: `fields(book)` names the columns it writes,
by their names as sent. A member does not choose the borrower: it is
whoever is signed in. That is set by the resource, below.

## Modes: which rows each user sees

Alice must see her loans, not Bob's. In DRF you would write
`get_queryset()` and filter on `request.user`. In zeste, a rule can give a
**mode**: a value that decides which rows the request works on, and which
fields it hides.

```rust
// crates/lending/lending-api/src/loans/views.rs
{{#include ../../tutorial-project/steps/part5-loans/crates/lending/lending-api/src/loans/views.rs:1:38}}
```

Read the rules and the modes together:

- the staff may do everything, in mode `All`: every loan;
- a signed-in user may list, retrieve and create, in mode `Own`: the rows
  of `Loan::of(user)`, and the field `borrower` is hidden, since it is
  always themselves.

There is no `delete` in `#[resource]`, so nobody deletes a loan.

**Everything happens inside the mode's rows**: the list, the count, the
filters, and each object. A loan that is not yours does not exist for
you: `GET /loans/3` answers `404`, not `403`, so that nobody learns which
ids exist.

The name in `hide(..)` is checked against the output when the code
compiles. With `hide(borower)`:

```text
error[E0080]: evaluation panicked: `hide(borower)`: `borower` is not a field of the resource's output
  --> crates/lending/lending-api/src/loans/views.rs:36:52
   |
36 | #[mode(LoanMode::Own, query = Loan::of(user), hide(borower))]
   |                                                    ^^^^^^^ evaluation of `loans::views::_` failed here
```

## A hook: completing a write

`hooks` in `#[resource]` says that the resource implements [`Writes`](api:zeste::api::Writes): code
that runs inside the write's transaction. It is where Django's
`perform_create`, or an overridden `save()`, goes. Ours checks that the
book can be borrowed, and sets the borrower:

```rust
{{#include ../../tutorial-project/steps/part5-loans/crates/lending/lending-api/src/loans/views.rs:40:}}
```

- `ctx` is the context of the request: `ctx.user` is the identity,
  `ctx.db` the database (here, the write's transaction).
- `creating` receives the input, already validated, and the `INSERT`
  that zeste is about to run. It returns that insert, possibly completed.
- `Book::status().eq(BookStatus::Withdrawn)` compares the column with a
  value of its enum, as in part 4.
- `ApiError::field` answers a 400 with a message on a field, like a
  DRF `ValidationError({"book": [...]})`. The field is named by
  `LoanInField`, an enum that the [`Input`](api:derive@zeste::Input) derive writes, with one
  variant per field of the input, under the name the request gives it
  (`book`, not `book_id`). (`ApiError::Validation` gives several fields
  at once.)

`hooks_write(borrower)`, beside `hooks`, says that the hook writes the
borrower. A loan needs one (its column is `NOT NULL`, without a default)
and `LoanIn` does not send it: without that word, the build stops on it.

```text
error[E0080]: evaluation panicked: a creation of `Loan` needs `borrower_id` (NOT NULL, no default), and neither the resource's input nor a behaviour writes it: write it in the input, give the column a `db_default`, or say that the hooks write it, `hooks_write(borrower)`
  --> crates/lending/lending-api/src/loans/views.rs:29:13
   |
29 |     input = LoanIn,
   |             ^^^^^^ evaluation of `loans::views::_` failed here
```

The two names in this hook are checked by the compiler. A misspelt
field, `LoanInField::Boook`:

```text
error[E0599]: no variant, associated function, or constant named `Boook` found for enum `LoanInField` in the current scope
  --> crates/lending/lending-api/src/loans/views.rs:55:30
   |
55 |                 LoanInField::Boook,
   |                              ^^^^^ variant, associated function, or constant not found in `LoanInField`
```

and a status written as a string, `Book::status().eq("withdrawn")`:

```text
error[E0277]: a `BookStatus` column cannot be compared with `&str`
   --> crates/lending/lending-api/src/loans/views.rs:52:39
    |
 52 |             .filter(Book::status().eq("withdrawn"));
    |                                    -- ^^^^^^^^^^^ not a `BookStatus`, nor a value or a column it compares with
```

The keys are checked too. `book` is the input's `BookId`; compared with
the book's author, `Book::author_id().eq(book)`, it does not compile:

```text
{{#include ../../tutorial-project/out/p5-mistake-key.txt:2:6}}
```

The numbers name the tables: `12977893005456195798` is `catalog_author`,
`4556594475772705304` is `catalog_book` (their names hashed: [Primary
keys](../models/primary-keys.md#reading-the-compilers-message) says how
to read them). In Django, `Book.objects.filter(author_id=book_id)` runs,
and answers the books of whichever author has that number.

> **Coming from Django:** there are no signals. Code that must run when a
> loan is created is in the hook, where you can see it, or in a function
> the hook calls.

## Trying it

```bash
curl -X POST -H "Authorization: Bearer $ALICE" -H 'Content-Type: application/json' \
     -d '{"book": 1}' localhost:8080/loans
```

```json
{{#include ../../tutorial-project/out/p5-borrow.txt:3}}
```

`borrower` is not there: the mode hides it. Alice borrows book 3 too.
Then Bob tries to borrow book 1, which is out, and book 4, which is
withdrawn:

```bash
curl -X POST -H "Authorization: Bearer $BOB" -H 'Content-Type: application/json' \
     -d '{"book": 1}' localhost:8080/loans
```

```json
{{#include ../../tutorial-project/out/p5-lent.txt:3}}
```

```bash
curl -X POST -H "Authorization: Bearer $BOB" -H 'Content-Type: application/json' \
     -d '{"book": 4}' localhost:8080/loans
```

```json
{{#include ../../tutorial-project/out/p5-withdrawn.txt:3}}
```

Bob borrows book 2 instead. Now compare the lists. Alice's:

```bash
curl -H "Authorization: Bearer $ALICE" localhost:8080/loans
```

```json
{
  "parameters": {…},
  "nav": {"size": 100, "page": 1, "next": null, "prev": null, "count": 2, "pages": 1},
  "results": [
    {"id": 1, "borrowed_on": "2026-11-29", "returned_on": null, "book": 1},
    {"id": 2, "borrowed_on": "2026-11-29", "returned_on": null, "book": 3}
  ]
}
```

Bob's, as a librarian, has every loan, with their borrowers:

```json
{
  "parameters": {…},
  "nav": {"size": 100, "page": 1, "next": null, "prev": null, "count": 3, "pages": 1},
  "results": [
    {"id": 1, "borrowed_on": "2026-11-29", "returned_on": null, "book": 1, "borrower": 1},
    {"id": 2, "borrowed_on": "2026-11-29", "returned_on": null, "book": 3, "borrower": 1},
    {"id": 3, "borrowed_on": "2026-11-29", "returned_on": null, "book": 2, "borrower": 2}
  ]
}
```

And Bob's loan, seen by Alice:

```bash
curl -H "Authorization: Bearer $ALICE" localhost:8080/loans/3
```

```json
{{#include ../../tutorial-project/out/p5-not-hers.txt:3}}
```

Next: [Part 6: Actions and tests](part6-actions-tests.md).
