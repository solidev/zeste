# Part 6: Actions and tests

## An action: giving a book back

Not everything is a create, an update or a delete. Giving a book back is
an operation of its own, on one loan: `POST /loans/{id}/give_back`. In
DRF it is a method decorated with `@action(detail=True,
methods=["post"])`. In zeste it is a method in an `#[actions]` block.

Start with the rule: members may give a book back. Add `give_back` to
their actions, and `actions` to `#[resource]`, which says the resource
has an `#[actions]` block:

```rust
// crates/lending/lending-api/src/loans/views.rs
{{#include ../../tutorial-project/steps/part6-rule/crates/lending/lending-api/src/loans/views.rs:23:35}}
// …

#[actions]
impl LoanResource {}
```

The action does not exist yet, and the rule names it. The code does not
compile:

```text
error[E0080]: evaluation panicked: a rule of `LoanResource` names `give_back`: the resource has no such action (its operations, its `#[actions]`, its behaviours' actions)
  --> crates/lending/lending-api/src/loans/views.rs:35:55
   |
35 | #[rule(authenticated, actions(list, retrieve, create, give_back), mode = LoanMode::Own)]
   |                                                       ^^^^^^^^^ evaluation of `loans::views::_` failed here
```

Now write it:

```rust
// crates/lending/lending-api/src/loans/views.rs
use zeste::api::{ApiError, Ctx, QueryParams, resource};
// …

{{#include ../../tutorial-project/steps/part6/crates/lending/lending-api/src/loans/views.rs:73:}}
```

The action **asks for what it needs by the types of its parameters**:

- `ctx: &Ctx`, the request's context;
- `mode: LoanMode`, the mode the rule gave;
- `loan: Loan`, the object of the URL. zeste reads it *inside the mode*:
  when Alice asks for Bob's loan, the action does not even run, and the
  answer is a 404.

It can also take query parameters (`#[query] name: T`) and a JSON body
(`#[body] body: T`); see [Actions](../actions.md).

Its answer is a type that serializes and that the OpenAPI document can
describe (below). Here we answer the loan as a read would, with `serialize_one`, so that the mode hides the borrower as
usual.

The action is allowed by its name in the rules. `give_back` is in the
members' rule; the staff's rule lists no actions, so it allows all of
them.

```bash
curl -X POST -H "Authorization: Bearer $ALICE" localhost:8080/loans/1/give_back
```

```json
{{#include ../../tutorial-project/out/p6-give-back.txt:3}}
```

```bash
curl -X POST -H "Authorization: Bearer $ALICE" localhost:8080/loans/1/give_back
```

```json
{{#include ../../tutorial-project/out/p6-give-back-again.txt:3}}
```

Bob's loan is not in Alice's mode, so she cannot give it back:

```bash
curl -X POST -H "Authorization: Bearer $ALICE" localhost:8080/loans/3/give_back
```

```json
{{#include ../../tutorial-project/out/p6-give-back-not-hers.txt:3}}
```

And a member cannot change a loan, since no rule gives them `update` or
`partial_update`:

```bash
curl -X PATCH -H "Authorization: Bearer $ALICE" -H 'Content-Type: application/json' \
     -d '{"book": 2}' localhost:8080/loans/2
```

```json
{{#include ../../tutorial-project/out/p6-patch.txt:3}}
```

`zeste routes` now shows the action:

```text
{{#include ../../tutorial-project/out/p6-routes.txt:7:10}}
```

And the OpenAPI document describes it, from the function itself:

```bash
zeste openapi --out openapi.json
```

```json
{{#include ../../tutorial-project/out/p6-openapi-give-back.json}}
```

(the other answers' bodies left out). The doc comment of `give_back` is
its `summary`; `x-allowed` and the `description` say who the rules let
in; the answer is `LoanOut`, the serializer's schema, because the
function returns a `LoanOut`. Every action's answer must have a schema:
an output, as here, a struct of your own that derives `zeste::JsonSchema`,
or rows that derive [`Row`](api:zeste::Row). An answer the document cannot describe does
not compile ([Actions](../actions.md#what-it-answers)).

> **Where should the work go?** Our action is short, so its work is in
> the action itself. In a larger application, the work goes in a function
> of an `ops` crate of the domain (`lending-ops`), which knows nothing of
> HTTP, and the action only calls it. The function can then be tested
> alone, and called from a command or a job. See [Organising an
> application](../crates.md).

## Testing

`zeste new` wrote three tests in `app/tests/schema.rs`:

```rust
// app/tests/schema.rs
{{#include ../../tutorial-project/library/app/tests/schema.rs}}
```

- `check` runs the checks of `zeste check` inside `cargo test`. It needs
  no database.
- `check_database` applies every migration to an empty schema, and
  compares what they built with what the models describe. It finds a
  migration edited by hand that does not do what the models say. It
  needs a database.
- `the_api_answers` is a `#[zeste::test]`: a test given
  the application, a database and a client.

Let's add tests that tell the story of this tutorial over HTTP.

A `#[zeste::test]` runs **in a transaction rolled back at its end**, as
Django's `TestCase`: the test binary migrates one PostgreSQL schema once,
and each test starts from it, writes what it wants, and leaves nothing
behind. The tests run in parallel. `sql = "…"` runs a file of SQL in the
transaction first, a fixture:

```sql
-- app/tests/fixtures/library.sql
{{#include ../../tutorial-project/steps/part6/app/tests/fixtures/library.sql}}
```

The test is given a [`Test`](api:zeste::testing::Test): `t.db`, `t.app`,
`t.client()` (DRF's `APIClient`), `t.user(..)` to create a user. The
client serves each request in process, through zeste's own routing: no
socket, no web framework. `zeste new` asked for zeste's feature `testing`
in `app/Cargo.toml`'s `[dev-dependencies]`; the tests also read JSON:

```toml
[dev-dependencies]
# The tests' client and #[zeste::test] (`zeste::testing`).
zeste = { workspace = true, features = ["testing"] }
serde_json.workspace = true
```

And the tests:

```rust
// app/tests/api.rs
{{#include ../../tutorial-project/steps/part6/app/tests/api.rs}}
```

A few remarks:

- `t.user("alice").password(..)` creates Alice in the plugin's user
  model, and `sign_in` signs in as a client does, through `POST /auth/token`.
  `as_user(&bob)` skips the sign-in: every request is Bob's (DRF's
  `force_authenticate`).
- `assert_status(201)` fails the test with the answer's body: what you
  want to read when it fails.
- Each answer is also checked against the OpenAPI document: an answer
  that is not what the document says of its operation fails the test.
- `retrieve::<BookResource>(1)` reads the answer back as the resource's
  output, `BookOut`: its fields are typed, and a key the output does not
  have fails the test.
- `t.queries(..)` counts the SQL statements a request runs (Django's
  `assertNumQueries`): the authors of a page are read in one statement,
  however many books it has.

[Testing](../testing.md) says the rest: the schema of a test's own for
what commits, mail, jobs, the CI.

## Running the tests

`cargo test` reads `ZESTE_TEST_DATABASE_URL` from `.env`, but nothing
else: our `app()` needs `ZESTE_JWT_SECRET`, and stops without it.

```bash
cargo test -q -p app
```

```text
{{#include ../../tutorial-project/out/p6-test-plain.txt:22}}
```

Export the file's variables first:

```bash
set -a; . ./.env; set +a
cargo test -q -p app
```

```text
{{#include ../../tutorial-project/out/p6-test.txt:2:}}
```

The first two lines are the library's and the binary's own tests (none),
then `api.rs` (two), `schema.rs` (three) and the documentation (none).

**A test that cannot run does not pass.** Without
`ZESTE_TEST_DATABASE_URL`, in the environment or in `.env`, a test that
needs PostgreSQL fails, and says what to do:

```text
{{#include ../../tutorial-project/out/p6-test-nodb.txt:22:24}}
```

`ZESTE_TEST_SKIP_DATABASE=1` skips them on purpose: they then pass without
running. Use it where there is no database and you know it, never in the
CI.

## What the checks promise

In [part 1](part1-project.md#what-zeste-promises-and-what-you-do) we said
what zeste promises when the checks pass. You have now met each of them:

| What you run | What it finds | Seen in |
| --- | --- | --- |
| `cargo build` (and every `zeste` command) | a name or a type that is wrong in an attribute or a query | parts 3, 5 and 6 |
| `zeste check` (and `cargo test`) | a model changed without its migration, an extension a search needs | parts 2 and 4 |
| `cargo test`, with a database | migrations that do not build what the models describe; the behaviour of your own code | this part |
| `zeste verify` | a migration with SQL written by hand that does not apply | [Migrations](../migrations.md) |

What is left for production is what the data decides. One more command
looks at the data itself: `zeste dbcheck` compares the database with the
models.

```bash
zeste dbcheck
```

```text
{{#include ../../tutorial-project/out/p6-dbcheck.txt:2:}}
```

Data does not always come through your API. Say another program writes
a status the enum does not know:

```sql
UPDATE catalog_book SET status = 'lost' WHERE id = 5;
```

The code is unchanged, and every check above still passes: nothing in
the code is wrong. The row is. A request that reads it answers a `500`:

```bash
curl localhost:8080/books/5
```

```json
{{#include ../../tutorial-project/out/p6-lost.txt:3}}
```

and the log says why, and what to do:

```text
ERROR request{method=GET resource="books" operation="retrieve" id="5"}: zeste::error: request failed error=database: error deserializing column 4: `lost` is not a choice of `catalog_models::BookStatus` (available, withdrawn): the column holds a value from before its choices; add `#[choice(other)] Other(String)` to the type to keep such values
```

`zeste dbcheck` finds it before a user does:

```text
{{#include ../../tutorial-project/out/p6-dbcheck-lost.txt:2:3}}
```

Correct the row, or keep such values with `#[choice(other)]` (see
[Fields and column types](../models/fields.md)). Run `dbcheck` against a
copy of the production database before a deployment, as you would run
the tests.

## What you have built

In six parts, you have:

- a project of two domains, cut into crates;
- three models, one with a field of choices, and their migrations as
  plain SQL;
- three resources, with serializers, inputs, nested objects and counts;
- filters, a search without accents, an ordering and pages;
- users who sign in with tokens, rules, and a permission mode;
- a hook that checks a write, an action, and a test over HTTP;
- and the checks that find a mistake before production.

The whole project is in zeste's repository, in `book/tutorial-project/`,
with the script that replays this tutorial.

## Where to go next

- The [topic guides](../models/index.md) take each subject in depth: every
  column type, every query, every option of a serializer.
- [The railway](../sample.md), the sample application of the repository,
  uses nearly every feature of zeste. Its code is the best reference after
  this book.
- [zeste for Django developers](../from-django.md) maps Django's names to
  zeste's, when you look for "the zeste way" of something you know.
- [Plugins](../plugins.md) add health checks, metrics, a cache, mail,
  background jobs, files and images.
