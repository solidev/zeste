# Inputs: what a client can write

An *input* says what a client may send to create or change an object, and
how each value is checked. It is the write side of Django REST
framework's `ModelSerializer`: its fields with their validators,
`validate_<field>()`, `validate()`, `create()` and `update()`.

The read side is a separate struct, the [serializer](serializers.md).
That chapter explains [why there are two](serializers.md): in short, an
answer and a write rarely have the same fields, and a field that is not in
the input cannot be written at all. In the sample, a reservation's
`status` is not in `ReservationIn`: a client can only change it through
the `cancel` action.

## A first input

This is the input of the sample's stations:

```rust
// sample/crates/network/network-api/src/stations/serializers.rs
use network_models::Station;

/// What can be written on a station.
#[zeste::input(model = Station, fields = all)]
pub struct StationIn {
    #[input(validate = upper_case)]
    pub code: _,
    #[input(choices("open", "closed"))]
    pub status: _,
    #[input(min = 0, max = 50)]
    pub platforms: _,
}

fn upper_case(code: &str) -> Result<(), String> {
    if code.chars().any(char::is_lowercase) {
        return Err("Use upper case.".to_owned());
    }
    Ok(())
}
```

`model = Station` says which model the input writes. `fields = all`
gives a field to each column a client may write (not the key), with what
the model says of it ([below](#what-the-model-gives)): its type, its
length, `region` for the key `region_id` and that the region exists,
`code` unique, the database's defaults of `status` and `platforms`. The
three fields written add what the model does not say: a check of the
code, the values a status may take, the bounds of the platforms; `_`
takes the column's type. The resource names the input with
`input = StationIn` ([Resources](resources.md)); a resource without an
input is read-only.

The attribute writes the struct again, every field an `Option`, then
`#[derive(Debug, Input)]`; that derive, with each field written by
hand, is still public, and is what the rest of this chapter shows:

```rust
#[derive(Debug, Input)]
#[input(model = Station, unique(code))]
pub struct StationIn {
    #[input(max_length = 8, validate = upper_case)]
    pub code: Option<String>,
    #[input(choices("open", "closed"), optional)]
    pub status: Option<String>,
    #[input(name = "region", fk)]
    pub region_id: Option<RegionId>,
    // …
}
```

A creation sends the fields as JSON, and gets the new object back, as a
read would show it, with status 201:

```text
POST /stations
Authorization: Bearer staff-token
Content-Type: application/json

{"code": "NTE", "name": "Nantes", "city": "Nantes", "region": 1}
```

```json
{"id": 101, "code": "NTE", "name": "Nantes", "city": "Nantes", "status": "open",
 "platforms": 0, "services": [], "opened": null, "region": 1, "manager": null,
 "photo": null, "position": null}
```

`status`, `platforms` and `services` were not sent, so they got the
database's defaults. The answer is written by the resource's serializer, and it
follows `fields=` as a read does.

A body that is not right gets a 400 with **every error at once**, per
field, in the words that DRF uses:

```text
POST /stations

{"code": "far-too-long", "name": "  ", "city": "x", "status": "burning",
 "platforms": 99, "services": "wifi", "opened": "yesterday", "region": 404,
 "manager": 404}
```

```json
{"code": ["Ensure this field has no more than 8 characters.", "Use upper case."],
 "name": ["This field may not be blank."],
 "status": ["\"burning\" is not a valid choice."],
 "platforms": ["Ensure this value is less than or equal to 50."],
 "services": ["Invalid value."],
 "opened": ["Expected a date as YYYY-MM-DD."],
 "region": ["Invalid pk \"404\" - object does not exist."],
 "manager": ["Invalid pk \"404\" - object does not exist."]}
```

A client written for a DRF API can show these messages as it did before.

## Why every field is an `Option` {#required}

Every field of an input is an `Option`, and `None` means "the client did
not send this field". This is how zeste tells "not sent" from "sent": a
`PATCH` changes only the fields that are `Some`.

A column that can be `NULL` has two `Option`s: `Option<Option<T>>`. The
outer one says whether the field was sent; the inner one is the value,
`None` when the client sent `null`. A field with a single `Option` cannot
be set to null: sending `null` is the error "This field may not be null."

On a creation, a field is **required** unless one of these is true:

- it has a `default`;
- it is nullable (`Option<Option<T>>`);
- it is marked `optional`: the column's default in the database then
  applies.

A missing required field is "This field is required.":

```text
POST /stations

{}
```

```json
{"code": ["This field is required."],
 "name": ["This field is required."],
 "city": ["This field is required."],
 "region": ["This field is required."]}
```

## What the model gives {#what-the-model-gives}

Most of an input says again what the model says: each column's type,
its length, whether it takes null, which model a key points to.
`#[zeste::input]` writes those fields from the model's columns, as
DRF's `ModelSerializer` does for its writes:

```rust
#[zeste::input(model = Brand, fields = all, exclude(created, updated))]
pub struct BrandIn {
    #[input(min = 0)]
    pub orig_id: _,
}
```

`fields = all`, `fields(a, b)`, `exclude(..)` and `keys = columns` are
the serializer's ([Fields from the model](serializers.md#fields-from-the-model));
`unique(..)` and `validate = …` are the derive's. The input writes every
column but the model's key (unless `#[model(manual_key)]`), a generated
column and a column read through SQL. A binary column
([`Bytes`](api:zeste::db::types::Bytes)) only when `fields(..)` names it,
as Django's `BinaryField` is not editable; the client then sends it in
base64. Each field gets:

| The model says | The field gets |
| --- | --- |
| `T` | `Option<T>`: required on `POST` and `PUT` |
| `Option<T>` | `Option<Option<T>>`: `null` accepted, not required |
| `#[column(max_length = N)]` on text | `max_length = N` |
| `#[column(format = "…")]` | `format = "…"` |
| nullable text, or text whose default is empty | `allow_blank` |
| `#[fk(..)]` on `producer_id` | `name = "producer"`, `fk`: the object must exist |
| `db_default = "…"` | `optional`: not sent, the database's default applies |
| `default = expr` | `default = expr` on a creation |
| `#[column(unique)]`, `#[unique(on(a, b))]` without a condition, all written | `unique(a, b)` on the struct |
| a `File` | an [`Upload`](api:zeste::api::files::Upload) |
| a doc comment | the OpenAPI description |

`min`, `max`, `choices(..)`, `validate`, `normalize`, `folder` and
`m2m` are not in the model: write them on a field of the column's name,
as `orig_id` above. Its keys are added to the model's, its type may be
`_`, and `allow_blank = false` turns that rule off. A field of another
name says what it writes: `skip`, `m2m = …`, or `column = …`.

**A key left to the database.** `fk = false` turns a key's check off:
on a field (`#[input(fk = false)] pub producer_id: _`), or on the
struct for every key, a field saying `fk` to check its own:

```rust
#[zeste::input(model = Brand, fields = all, fk = false)]
pub struct BrandImportIn {
    #[input(fk)]
    pub producer_id: _,
}
```

A key that does not exist then reaches the database, whose foreign key
refuses it with a general 400 that names the constraint, not the field
([Foreign keys](#foreign-keys-uniqueness-and-many-to-many-fields)). It
is for rows fed by another system, whose targets may come later: `zeste
inspect`'s inputs are written so, for their round trip ([The
API](inspect.md#the-api)).

A model's `default` is a Rust value, for the inputs; `db_default` is SQL,
for the database ([Column options](models/column-options.md#default-a-value-for-the-inputs)).

**A behaviour's columns.** What a behaviour of the model or of the
resource writes on every creation (its `WRITES`: `Tracking`'s `created`
and `updated`, `Content`'s `content_html`) is left out of the input, with
`exclude(..)`; a generated field for one does not compile. The columns a
behaviour needs and leaves to the client stay: `Flags`' `flags`, `Logo`'s
key, `Content`'s `content_src`, an image's file under `Dimensions`. So
the sample's lines take every column but those three
([Behaviours](behaviours.md#writes)):

```rust
// sample/crates/network/network-api/src/lines/serializers.rs
#[zeste::input(model = Line, fields = all, exclude(created, updated, content_html))]
pub struct LineIn {
    #[input(m2m = network_models::LINE_IMAGES)]
    pub images: Option<Vec<ImageId>>,
}
```

## POST, PUT and PATCH

The three write methods read the same input, in different ways:

- **`POST`** creates an object. A field that is not sent takes its
  `default`. A required field that is not sent is an error.
- **`PUT`** replaces the object's fields. Every required field must be
  sent, as for a creation. The fields that are not required and not sent
  keep their value: a `default` is only for creations.
- **`PATCH`** changes the fields that are sent, and nothing else. No
  field is required.

All three answer the object as it is after the write (201 for a
creation, 200 for the others).

A write must leave the object where the user can still see it. When a
user's [mode](permissions.md#modes) only shows some rows, a write that
would move the object out of those rows is refused with a 403, and
nothing is written. DRF has no such check.

## Checking a value

Each field can carry checks. They run on the value that was sent, and
every failure is reported:

```rust
#[input(max_length = 8, validate = upper_case)]
pub code: Option<String>,
#[input(choices("open", "closed"), default = "open")]
pub status: Option<String>,
#[input(min = 0, max = 50, default = 0)]
pub platforms: Option<i32>,
```

- `max_length = N`: a text of at most `N` characters.
- `min = N` and `max = N`: bounds for a number.
- `format = "email"` or `"uri"`: a text that is one; `"money-cents"`: an
  amount in cents, said to the screens ([the
  formats](models/column-options.md#format)).
- `choices("a", "b")`: the values accepted, as DRF's `ChoiceField`, for a
  `String` field. A field whose type is an enum of choices
  ([`TextChoices`](api:trait@zeste::TextChoices), [Types of your own](models/custom-types.md)) needs none:
  the enum accepts its choices and refuses the rest, `"\"lost\" is not a
  valid choice."`.
- `validate = function`: a check of your own, as DRF's
  `validate_<field>()`. The function receives the value and gives back
  `Err(message)` to refuse it: `fn(&T) -> Result<(), String>`.

Texts get some care, as in DRF:

- A text is written **without the spaces around it**: `"  Rennes  "` is
  written as `"Rennes"`. `keep_spaces` writes it as it was sent.
- An empty text (or one made only of spaces) is refused with "This field
  may not be blank.". `allow_blank` accepts it.
- `normalize = function` changes the text before it is written, for
  example `normalize = str::to_uppercase` for a code. It runs after the
  spaces are removed, and before the checks.

**JSON values are read strictly.** `"12"` is not a number, and `"false"`
is not a boolean: both are "Invalid value.". A date has one format, and its
error says it: `20260102` is not a `Date`
([what is read](models/fields.md#client-dates)). A value of the wrong type
never reaches the checks.

**A JSON field** (`Json<T>`, [JSON columns](models/fields.md#json)) is
read as `T`: what DRF's `JSONField` takes (anything) becomes what `T`
takes. A mistake inside the value is the error of its key, or of its
index in a list, in the shape DRF gives a nested serializer and a
`ListField`, and in DRF's words for the common cases (a missing key, a
value of another type); serde's sentence otherwise:

```text
PATCH /providers/12   {"stats": {"billitems_6m": "a lot", "storages_6m": [3, "x"]}}

400 {"stats": {"billitems_6m": ["A valid integer is required."]}}
```

serde stops at the first mistake: one error per field. A field sent
replaces the stored value whole, as DRF's `JSONField` does (no merge). A
check across keys ("`date_start` before `date_end`") is Rust code on `T`,
in the input's `validate`. `ApiError::Validation` holds these errors
([`FieldErrors`](api:zeste::api::FieldErrors): a field's messages, or the
errors of its keys); a flat map of messages becomes one with `.into()`.

### Checks across fields

A rule that involves several fields goes on the struct, as DRF's
`validate()`:

```rust
// A fragment: the sample's JourneyIn does not have this check.
#[derive(Debug, Input)]
#[input(model = Journey, validate = times_in_order)]
pub struct JourneyIn { … }

fn times_in_order(input: &JourneyIn) -> Result<(), Vec<(&'static str, String)>> {
    match (input.departs_at, input.arrives_at) {
        (Some(departs), Some(arrives)) if arrives <= departs => {
            Err(vec![("arrives_at", "Must be after the departure.".to_owned())])
        }
        _ => Ok(()),
    }
}
```

Each error names the field it belongs to. The function sees only what the
body sent: on a `PATCH`, a field that was not sent is `None`. A check
that needs the object as it is in the database goes in a
[hook](#hooks).

So does a check that one of two fields is there: `validate` is not told
whether the row is new, and cannot tell a creation that gives neither
(to refuse) from a `PATCH` that leaves both alone. `creating` and
`updating` know, and call one function of yours with what the row will
hold: the input's two values, and on a `PATCH` the current ones for those
it did not send. Keep the table's [`#[check(..)]`](models/constraints.md#checks)
beside it: it holds for every other way to write.

## Foreign keys, uniqueness and many-to-many fields

Some checks need the database. The input runs them itself, before the
write, so that the client gets an answer per field rather than a refused
constraint.

**A foreign key** is checked with `fk`: the key sent must be the key of a
row that exists. The model it points to is the one the model's `#[fk(..)]`
says, read when the code compiles: there is nothing to repeat. Most
foreign keys also have a `name`, so that the client writes the key under
the relation's name, as DRF does and as the serializer sends it:

```rust
#[input(name = "region", fk)]
pub region_id: Option<RegionId>,
```

The field has the column's type, the region's key: a client sends a
number (`"region": 3`), and the code reads a `RegionId`.

A key that does not exist is
`"Invalid pk \"9\" - object does not exist."` (the
[tutorial](tutorial/part3-resources.md#validation-errors) shows it). `fk`
on a field whose column is not a key does not compile:

```text
error: `#[input(fk)]` on `days`: the column `days` of the input's model is not a key (`#[fk(..)]`); say the model it points to, `fk = Model`
```

`fk = Model` names the target itself, for a column that has no `#[fk]` (a
key declared by its table, `#[fk(table = "…")]`). A field without `fk` is
not checked by the input (nor one with `fk = false`, which says so); the
database's foreign key still refuses a wrong key, but the answer is then
a general 400 that names the constraint, not the field. Another form of
`fk` does not compile:

```text
error: `fk` takes nothing (check the key), a model (`fk = Model`) or `false` (do not check it)
```

`#[zeste::input]`, which `zeste add resource` writes, gives each key its
relation's name and `fk`, the target read from the model; `fk = false`
on a field, or on the struct, leaves it out
([What the model gives](#what-the-model-gives)).

**Uniqueness** is checked with `unique(..)` on the struct:

```rust
#[input(model = Station, unique(code))]
```

No other row may have the same value (or, with several fields, the same
values together). The object being changed does not count. The answer is
`{"code": ["An object with this value already exists."]}` for one field,
and `{"non_field_errors": ["The fields a, b must make a unique set."]}`
for several. Uniqueness is only checked when every other check passed.

**A many-to-many field** is a list of ids, with `m2m = LINK`. `LINK` is
the constant that the model's `#[m2m(..)]` makes (`LINE_IMAGES`, a
`Link<Line, Image>`):

```rust
// sample/crates/network/network-api/src/lines/serializers.rs
/// The images of its gallery, all at once: the ids of existing images.
#[input(m2m = network_models::LINE_IMAGES)]
pub images: Option<Vec<ImageId>>,
```

Each id must exist. After the row is written, in the same transaction,
the link table's rows become exactly that set: links that are not in the
list are deleted, and missing ones are added. This is DRF's
`ManyRelatedField` and its `set()`. A field that is not sent leaves the
links as they are. In a form, the ids are the name sent several times
(`images=1&images=2`), or one text (`[1, 2]`, `1,2`):
[Files](files.md).

## Forms and files

A body can also be a form (`multipart/form-data`). Its values are text,
so zeste reads each one as the field's type: `12` for a number, `true` for
a boolean. An empty value for a nullable field that is not a text is
`null`; for another field that is not a text, it is not sent (a
required field's error). A single value of a list is a list of one. A
page's form is read the same way ([Forms and writes](pages/forms.md)).

A field of type [`Upload`](api:zeste::api::files::Upload) is a file. It can be sent in a form, or in JSON
as `{name, type, content}` with the content in base64. The file is stored
before the write. `folder = "images"` stores it in that folder, as
`images/<sha1>/<name>`, as Django's `upload_to` does. See
[Files](files.md).

The OpenAPI document says both: an input with `Upload` fields takes
`application/json` and `multipart/form-data`, its files as binary parts
(`format: binary`), its other fields as text parts. The body is read
whole, under the resource's limit (`body_limit = "…"`, else
`ZESTE_BODY_LIMIT`); a file of hundreds of MB goes through an action that
reads it as it comes ([Uploads streamed](files.md#uploads-streamed)),
whose form the document describes from its `parts(..)`.

## How a write can be checked or completed {#hooks}

Some writes need more than an input: a check that reads other tables, a
column the server sets itself, a row to write elsewhere. In DRF, this
goes in `perform_create()`, in `serializer.create()`, or in the model's
`save()`. In zeste, it goes in *hooks*.

A resource declared with `hooks` implements the trait [`Writes`](api:zeste::api::Writes) itself.
Each hook has a default that does nothing, so you write only the ones you
need:

```rust
// sample/crates/booking/booking-api/src/reservations/views.rs
#[derive(Resource)]
#[resource(model = Reservation, path = "reservations", /* … */ input = ReservationIn, hooks, hooks_write(code))]
pub struct ReservationResource;

{{#include ../../sample/crates/booking/booking-api/src/reservations/views.rs:109:134}}
}
```

`creating` receives the input that was read and checked, and the insert
it produced. It can refuse the write by returning an error, or add
columns to the insert: here the reservation's code, and the user who made
it.

Every hook runs in the write's transaction: `ctx.db` is that
transaction. If a hook fails, nothing of the write is kept.

| Hook | When it runs | What it is for |
| --- | --- | --- |
| `creating(ctx, input, insert)` | before the insert | checks that need the database; columns a creation sets by itself |
| `updating(ctx, current, input, partial, update)` | before the update | the same, with the object as it is now; `partial` is false for a `PUT` |
| `saved(ctx, id, input, created)` | after the insert or the update | what a write changes outside the object's own row |
| `deleting(ctx, id)` | instead of the delete | what a deletion takes with it ([below](#deleting)) |

`id` is the model's key, [`KeyOf<Model>`](api:zeste::query::KeyOf): a `StationId` for the stations
([Primary keys](models/primary-keys.md#typed-keys)).

To refuse a write on one field, return `ApiError::field(field, message)`.
It is answered as the input's own errors are. The field is a variant of
an enum that the [`Input`](api:derive@zeste::Input) derive writes, `<Input>Field`, one variant per
field, under the name the request gives it (`book`, not `book_id`). From
the tutorial's loans:

```rust
// book/tutorial-project: crates/lending/lending-api/src/loans/views.rs
return Err(ApiError::field(
    LoanInField::Book,
    "This book is already lent.",
));
```

```json
{{#include ../tutorial-project/out/p5-lent.txt:3}}
```

A field that the input does not have does not compile: a misspelt variant
is the compiler's own error, and a name given as text,
`ApiError::field("boook", …)`, is refused too:

```text
error: `&str` is not a field of an input
```

For a name known only as text (a field a plugin is told, the body of an
action that is not an input), `ApiError::field_unchecked(name, message)`
takes a string: its name says that nothing checks it.

The sample's domain refuses in its own words, without knowing the input;
the view, which knows it, says which field a refusal is about:

```rust
{{#include ../../sample/crates/booking/booking-api/src/reservations/views.rs:78:95}}
```

Several fields at once are an `ApiError::Validation`, a map of each
field to its messages.

> **Coming from Django:** **there are no signals.** What must happen when
> something else happens is an operation of the domain, a plain function,
> and each write that needs it calls it by name. You can read a write and
> see everything it does.

### The statuses its writes refuse with {#answers}

A hook refuses a write with an error: a `400` on a field
(`ApiError::field(..)`), or a status of its own, such as the `409` of a
text somebody else changed since. The document lists zeste's refusals by
itself; the resource says its own with `answers(..)`, as an
[action](actions.md#answers) does:

```rust
// crates/zeste/tests/resource_answers.rs
{{#include ../../crates/zeste/tests/resource_answers.rs:answers}}
    // …
}
```

Each of its writes (`POST`, `PUT`, `PATCH`, `DELETE`) then lists them: a
bare status with zeste's `Error` (`{"detail": "…"}`), `423 = Held` with the
type's schema. The reads do not. A deletion already has a `409` of zeste's
(rows still point to the object): its body is then described as either.
The [tests' client](testing.md#each-answer-held-to-the-openapi-document)
accepts these answers, and still fails a test on a status that is not
named.

### Required columns {#required-columns}

A creation that does not write a `NOT NULL` column without a default
fails in the database. zeste refuses it when the code compiles: each
column a creation needs is written by the input, by a behaviour of the
model or of the resource (one that lists it in its `WRITES`: `Tracking`
writes `created`, `Flags` does not write `flags`), or by the hooks, which say so with
`hooks_write(..)` beside `hooks`, by the names as sent:

```rust
#[resource(model = Loan, /* … */ input = LoanIn, hooks, hooks_write(borrower))]
```

```text
error: a creation of `Loan` needs `borrower_id` (NOT NULL, no default), and neither the resource's input nor a behaviour writes it: write it in the input, give the column a `db_default`, or say that the hooks write it, `hooks_write(borrower)`
```

The key a nested route takes from its URL counts when the resource is
served nested only (`flat = false`). A resource that does not create
(`without(create)`) is not checked. What is not proved: that the hook
really sets the column.

The other way round, a column a behaviour writes (`Tracking`'s `created`)
must not be offered by an input `#[zeste::input]` generated: leave it out,
`exclude(created, updated)`. A column a behaviour only needs (`flags`)
may be offered, and must be when it is required.

### Going further

**The order of a write.** A creation runs these steps, in one
transaction:

1. The body is read and checked by the input, then the foreign keys and
   the uniqueness are checked. Any error stops here.
2. The files sent are stored.
3. The model's [behaviours](behaviours.md), then the resource's, change
   the insert.
4. The `creating` hook changes the insert, or refuses it.
5. The row is inserted, and the model's own hooks run on it.
6. The many-to-many links are written.
7. The `saved` hook runs.
8. The object is read back through the user's mode, and answered.

An update runs the same steps with `updating`. An update that sets
nothing (a `PATCH` with an empty body) runs no statement, but still runs
`saved`.

**The answer's parameters.** `Writes::answer_params(params, created)`
gives the query parameters the written object is answered with. By
default, they are the request's own, so `fields=` applies to a write's
answer as it does to a read.

**Writing an object of another resource.** An action that creates or
changes an object of another resource, in its own transaction, can run
that resource's whole write with
`zeste::api::resource::insert_from::<R>(ctx, &body)` and
`update_from::<R>(ctx, &current, id, &body, partial)`: the input, the
behaviours and the hooks, without the permission check or the answer.
`insert_from` answers the new object's key, `KeyOf<R::Model>`.

### A second input for one action

An action that changes a few fields of the object through another input
than the resource's (fewer fields, other checks) calls
`resource::update_as::<Resource, OtherIn>(ctx, &current, id, &body)`. The
other input is read and checked as the resource's would be, and the
model's behaviours and hooks run; the resource's own `updating` and
`saved` take its own input, so they do not. zeste's `update_image`
action, which changes an image of a gallery, is written this way
([Images](images.md)).

## Deleting {#deleting}

By default, `DELETE` runs one statement and answers an empty 204. What
points to the row is then the database's business: its `ON DELETE`
rules, which the migrations write from the models
(`#[fk(.., on_delete = …)]`, see [Models](models/index.md)).

A resource can instead follow the models itself, in its `deleting` hook.
This lets it say what a deletion would take with it before doing it,
much as Django's admin shows the objects a deletion would remove:

```rust
// sample/crates/network/network-api/src/stations/views.rs
/// What a deletion of a station reads; the resource lists it,
/// `#[resource(.., parameters(StationDelete))]`.
#[derive(Debug, Parameters)]
#[parameters(read_by(StationResource), on(destroy))]
pub struct StationDelete {
    /// `yes` deletes; without it the deletion is only tried.
    pub confirm: Option<Confirm>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ParamValue)]
pub enum Confirm {
    Yes,
}

// #[resource(.., delete(answer = Consequences), hooks, parameters(StationDelete))]
impl Writes for StationResource {
    async fn deleting(ctx: &Ctx, id: StationId) -> Result<Deleted<Consequences>, ApiError> {
        let deleted = delete::cascade(&ctx.db, ctx.tables(), Station::TABLE, vec![id])
            .await
            .map_err(write_error)?;
        Ok(Deleted {
            body: deleted,
            simulated: ctx.parameters::<StationDelete>().confirm != Some(Confirm::Yes),
        })
    }
}
```

[`Deleted`](api:zeste::api::Deleted) says what the deletion answers, and the resource says it too,
`delete(answer = Consequences)`: the OpenAPI document then describes the
answer (a 200 with [`Consequences`](api:zeste::api::delete::Consequences)' schema), and a hook that answers
another type does not compile. `Consequences` is what `cascade` counts,
`{count, details}`. Without `answer = …`, a deletion answers
`Deleted<NoContent>` (`Deleted::default()`), an empty 204. With
`simulated`, the transaction is rolled back, so nothing is deleted.

A type of your own is answered the same way: it derives `Serialize` and
`zeste::JsonSchema`, and `delete(answer = MyAnswer)` names it. Saying an
answer and keeping the default hook (which answers nothing) fails to
build ([Compile errors](errors.md#answers)).

Without `confirm=yes`, the deletion is only tried:

```text
DELETE /stations/4
```

```json
{"count": 1, "details": [["network_station", 1]]}
```

Nothing is deleted. `DELETE /stations/4?confirm=yes` deletes, and answers
the same. `confirm` is a [typed parameter](parameters.md):
`?confirm=sure` is a 400, and the OpenAPI document lists `confirm` on the
deletion.

`delete::cascade` follows each foreign key's `on_delete`, whoever would
apply it otherwise: the database (the migrations' `ON DELETE`), or nobody
(a key marked `in_code`, or a database that Django made, whose keys do
nothing). Where the database would have done it, nothing is left for it
to do; either way, the walk is what counts the rows.

A key that neither cascades nor empties (`restrict`, or no rule) refuses
the deletion while a row that is not deleted with the rest points to the
object. The error is `Referenced`, and the answer is a **409** that names
the key:

```json
{"detail": "This object cannot be deleted: booking_reservation.wagon_id still refers to it.",
 "referenced_by": "booking_reservation.wagon_id"}
```

Django raises `ProtectedError` in this case, which is a 500 unless
something catches it.

### Tried first: `safe_delete` {#tried-first-safe}

The same thing is ready made, in the form that a real Django application
used: the deletion is only tried unless the request says `?doit=really`
(another value of `doit` is a 400),
and the answer is `{"count", "details"}` by table name. The function
reads the parameters [`SafeDelete`](api:zeste::api::delete::SafeDelete), which the resource lists: without
them, `safe_delete` does not compile for that resource.

```rust
#[resource(model = Line, path = "lines", hooks,
           delete(answer = zeste::api::delete::Consequences),
           parameters(zeste::api::delete::SafeDelete))]
pub struct LineResource;

impl Writes for LineResource {
    async fn deleting(ctx: &Ctx, id: LineId) -> Result<Deleted<Consequences>, ApiError> {
        zeste::api::delete::safe_delete::<LineResource>(ctx, id).await
    }
}
```

A row that refuses (`restrict`, `no_action`) makes it a 409 that names
it, whether the deletion is tried or confirmed.

### Tables no model describes {#tables-no-model-describes}

When you port part of a database to zeste, you model some tables. The
others still belong to the old application, and some of them point to the
modelled ones. A deletion must know them, or the database refuses it. The
application gives them as **foreign tables**: a name, a primary key, the
foreign keys, and nothing else.

```rust
static FOREIGN: &[Table] = &[Table::foreign("sales_billitem", "id", &[
    ColumnDef::key("bill_id", "sales_bill", OnDelete::Cascade),
    ColumnDef::key("producer_id", "structures_producer", OnDelete::SetNull),
])];

zeste::Application::new("The shop", env!("CARGO_PKG_VERSION"))
    .foreign_tables(FOREIGN.to_vec())
```

A deletion walks them as it walks the models' tables: into them, on from
them (`sales_billitem` to its own dependants), emptying their keys, or
refused by them. They are never migrated, never read otherwise, and not
in the OpenAPI document. `dbcheck` checks that each one exists, with its
key columns and their foreign keys. `zeste inspect` writes them, from the
database and from the old application's rules ([Inspect](inspect.md)).

## Reference

### Keys of a field

| Key | Meaning |
| --- | --- |
| `name = "…"` | the key in the body, when it is not the field's name |
| `column = …` | the model's column, when it is not the field's name |
| `description = "…"` | the OpenAPI description, instead of the doc comment (or the model column's); `""` gives none |
| `max_length = N` | a text of at most `N` characters |
| `min = N`, `max = N` | bounds for a number |
| `format = "…"` | `email`, `uri` (checked), `money-cents` (said): [the formats](models/column-options.md#format) |
| `choices("a", "b")` | the values accepted |
| `default = …` | the value of a creation that does not send the field; for a nullable field too, a value and not `null` |
| `optional` | can be left out of a creation: the column's database default applies |
| `allow_blank` | an empty text is accepted |
| `keep_spaces` | a text is written as sent (by default, without the spaces around it, as DRF does) |
| `normalize = function` | the text written is the function's result (`str::to_uppercase`), after the trim and before the checks; text fields only |
| `validate = function` | a check of your own, `fn(&T) -> Result<(), String>` |
| `fk` | the key must be the key of an existing row of the model the column's `#[fk]` points to (for a list, each key); a compile error on a column that is not a key |
| `fk = Model` | the same, with the target named, for a column without `#[fk]` |
| `fk = false` | not checked by the input, as without `fk`: the database's foreign key refuses a missing row; on a field of `#[zeste::input]`, turns off the `fk` the model gives |
| `m2m = LINK` | an `Option<Vec<ImageId>>`, the target's keys: the ids of a many-to-many relation's targets; each must exist; the links become that set after the row is written, in its transaction; not sent, they are left as they are; no `fk`, no `default` |
| `folder = "…"` | an [`Upload`](api:zeste::api::files::Upload) stored in that folder, `folder/<sha1>/<name>`, as Django's `upload_to` ([Files](files.md)) |
| `skip` | read and checked, but not a column: for a hook to use; required in a creation, as any `Option<T>`, unless `optional` |

### Keys of the struct

| Key | Meaning |
| --- | --- |
| `model = M` | the model written (required) |
| `unique(a, b)` | no other row has these values together; can be given several times |
| `validate = function` | a check across fields, `fn(&Self) -> Result<(), Vec<(&'static str, String)>>` |

`#[zeste::input(..)]` takes these, with `fields = all`, `fields(..)`,
`exclude(..)` and `keys = columns` ([above](#what-the-model-gives)).

### Error messages

| Message | When |
| --- | --- |
| `This field is required.` | a required field is missing from a `POST` or a `PUT` |
| `This field may not be null.` | `null` sent for a field that is not nullable |
| `This field may not be blank.` | an empty text, without `allow_blank` |
| `Invalid value.` | a value of the wrong type |
| `Expected a date as YYYY-MM-DD.` | a `Date` in another format |
| `Expected a time as HH:MM or HH:MM:SS.` | the same for a `Time` |
| `Expected a date and time without an offset, as YYYY-MM-DDTHH:MM:SS.` | the same for a `DateTime` |
| `Expected a moment with its offset, as YYYY-MM-DDTHH:MM:SSZ or …+01:00.` | the same for a `Timestamp` |
| `Ensure this field has no more than N characters.` | `max_length` |
| `Ensure this field has at least N characters.` | `min_length`, in a [body's type](actions.md#limits) |
| `Enter a valid email address.` | `format = "email"` |
| `Enter a valid URL.` | `format = "uri"` |
| `Ensure this value is greater than or equal to N.` | `min` |
| `Ensure this value is less than or equal to N.` | `max` |
| `"x" is not a valid choice.` | `choices` |
| `Invalid pk "x" - object does not exist.` | `fk`, `m2m` |
| `An object with this value already exists.` | `unique` with one field |
| `The fields a, b must make a unique set.` | `unique` with several fields, under `non_field_errors` |

A body that is not a JSON object is a 400, `{"detail": "Expected a JSON object."}`,
and a body that is not JSON at all is `{"detail": "Invalid JSON at line 1, column 2: the text is not JSON."}`
(its place and its kind, in the request's language: [zeste's own messages](messages.md#what)).
A field in the body that the input does not have is ignored, as in DRF.
