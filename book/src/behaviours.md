# Behaviours

Several models of an application often need the same thing: a
`created` and an `updated` date, a list of flags, a description in
markdown with its HTML. In Django you write that once, as an abstract
model (the columns and a `save()` override) and a view mixin (the
filters and the extra routes), and every model and viewset that needs it
inherits from them.

In zeste, that shared piece is a *behaviour*. A behaviour is a type that
you list on a model or on a resource, and that adds to it:

- what its writes set (`updated` on every change, the HTML from the
  markdown);
- for a resource, filters of its own (`?flags=fast`) and actions of its
  own (`add_flag`, `get_flags`).

Its columns come separately, from a *field group* that you add to the
model. The feature is `behaviours` (and `markdown` for [`Content`](api:zeste::behaviours::Content)).
Each crate that uses them names it in its own `Cargo.toml`, `zeste = {
workspace = true, features = ["behaviours"] }`; one that does not is told
so when it is built alone.

> **Coming from Django:** a behaviour does what an abstract model and its
> view mixin did together. It also does what you may have done with a
> `pre_save` signal: set a column of the row being written.

## Why behaviours, and not signals

A Django signal is a function registered somewhere, that runs when a
model is saved. It is easy to add, and hard to follow: when you read the
model, nothing tells you that a signal will change the row, or in which
order the receivers run. A behaviour is listed on the model or the
resource itself, `behaviours(Tracking, Content)`, so you see everything
that a write will do where the model is declared. They run in the order
listed, and the compiler checks that the model has the columns each one
needs.

A behaviour only changes the row being written. What must happen
*elsewhere* when a row is written (other rows, other tables) is a model
hook ([The model's hooks](models/writing.md)) or a resource's
hook ([Inputs](inputs.md#hooks)). Those are also declared on the model or
the resource, by name.

## A first example

The railway's lines have the three behaviours that zeste gives: when they
were created and changed ([`Tracking`](api:zeste::behaviours::Tracking)), flags ([`Flags`](api:zeste::behaviours::Flags)), and a description
in markdown (`Content`):

```rust
// sample/crates/network/network-models/src/line.rs
#[zeste::with_fields(
    zeste::behaviours::tracking,
    zeste::behaviours::flags,
    zeste::behaviours::content
)]
#[derive(Debug, Clone, Model)]
// When a line was created and changed, and its description in HTML, are
// the model's: every write sets them, the API's and the code's
// (`line.save(&db)`).
#[model(
    table = "network_line",
    behaviours(zeste::behaviours::Tracking, zeste::behaviours::Content)
)]
#[index(name = "network_line_flags_idx", sql = "USING gin (flags)")]
pub struct Line {
    pub id: LineId,
    #[column(max_length = 10, unique)]
    pub code: String,
    #[column(max_length = 200)]
    pub name: String,
    // …
}
```

```rust
// sample/crates/network/network-api/src/lines/views.rs
#[derive(Resource)]
#[resource(
    model = Line,
    path = "lines",
    out = LineOut,
    input = LineIn,
    delete,
    // `Tracking` and `Content` are the model's: they run on every write.
    behaviours(Flags<LineFlags>, Images<LineImages>, Logo<LineLogo>)
)]
#[rule(superuser)]
#[rule(staff)]
#[rule(anyone, actions(list, retrieve, get_flags, get_image, get_logo))]
pub struct LineResource;
```

There are three parts:

1. **The columns** come from the field groups in `#[zeste::with_fields(..)]`:
   `tracking` gives `created` and `updated`, `flags` gives `flags`,
   `content` gives `content_src` and `content_html` ([Groups of
   fields](models/field-groups.md)).
2. **The model's behaviours**, in `#[model(behaviours(..))]`, run on every
   write of the model, whether it comes from the API or from code
   (`line.save(&db)`).
3. **The resource's behaviours**, in `#[resource(behaviours(..))]`, run on
   the resource's writes, and add its filters and actions. A behaviour
   that needs the request, or adds routes (`Flags`, [`Images`](api:zeste::images::Images)), can only
   be the resource's.

What it does:

```text
POST /lines
{"code": "L1", "name": "Atlantique", "content_src": "From *Paris*"}
```

```json
{{#include ../queries-project/out/sample-post-lines.json}}
```

(`book/queries-project/run.sh` sends it to the sample's server.)

A later `PATCH` moves `updated` and leaves `created`. A `PATCH` that
changes `content_src` writes `content_html` again; one that does not
change it leaves it.

### The compiler checks the columns

A behaviour lists the columns it needs. A resource or a model whose model
lacks one does not compile:

```text
error[E0080]: the behaviour `Flags` needs columns the model does not have
```

### What a behaviour needs, and what it writes {#writes}

A behaviour needs columns, and it writes only some of them. `Tracking`
needs `created` and `updated`, and sets both on every creation. `Flags`
needs `flags`, but it is the client who writes it, in the input or with
the actions. `Content` needs `content_src` and `content_html`; it
writes only `content_html`, from the `content_src` the client sent.

What a behaviour writes on every creation, whatever the client sent,
counts in two checks of a resource that creates (see
[Inputs](inputs.md#what-the-model-gives)):

- an input generated from the model (`#[zeste::input]`) must leave those
  columns out (`exclude(created, updated)`); it offers the others, so
  `flags` and `content_src` are written as DRF's `"__all__"` writes them;
- a column that a creation must write (`NOT NULL`, no default) is
  written if a behaviour writes it. A `flags` column without a default
  must be in the input, since `Flags` does not write it.

`Compiled` writes its target only when the source is sent, and
`Dimensions` writes an image's size only when a file is sent. Both count
as writing it: a target sent by the client would be overwritten.

### Behaviours take types

`behaviours(..)` takes types, so a behaviour can be generic, configured
by another type: [`Compiled<Pandoc>`](api:zeste::behaviours::Compiled), `Images<LineImages>`.

## The behaviours zeste gives

### `Tracking`: when an object was created and changed

`Tracking` sets `created` and `updated` to now on a creation, and
`updated` to now on every change. The columns come from the field group
`zeste::behaviours::tracking`.

Put it on the model, as the railway does, so that writes from code set
the dates too. On the model, a creation always sets both dates, whatever
the object held, as Django's `auto_now_add` and `auto_now` do. The
model's raw writes (`insert_raw`, `save_raw`, `update_raw`) do not run
it, for an import that keeps its own dates.

On a resource only, `Tracking` does the same for the API's writes: a
creation sets both dates to now, and a change sets `updated` to now,
whatever the client sent. A `created` sent in a change is dropped. The
client cannot set them, as DRF's read-only fields; the values sent are
ignored, not refused.

### `Flags`: labels added and removed one by one {#flags}

Flags are short strings an object carries (`night`, `fast`), in a column
`flags` (a `varchar[]`, from the field group `zeste::behaviours::flags`).
`Flags`, on a resource, gives it a filter and three actions.

**The filter**: `?flags=a,b` keeps the objects that have every one of
these flags.

```text
GET /lines?flags=fast,night
```

On a large table, put a GIN index on `flags` for this filter, as the
railway does: `#[index(name = "…_flags_idx", sql = "USING gin (flags)")]`.

**`add_flag`** and **`remove_flag`** (`POST /lines/{id}/add_flag`) take
one flag or several:

```text
POST /lines/3/add_flag
{"flags": ["night", "fast"]}
```

```json
{"flags": ["night", "fast"]}
```

- `add_flag` puts the flags sent at the end, only those the object does
  not have yet, and once each. So the flags keep the order they were
  added in.
- `remove_flag` takes them out, and leaves the others where they were.
  Removing a flag the object does not have is not an error.
- Both answer with the object's flags.
- A body with neither `flag` (a string) nor `flags` (a list of strings)
  is a 400. So is a flag that is empty or longer than 30 characters.

**`get_flags`** (`GET /lines/get_flags`) counts how many objects have
each flag, the most frequent first, then by name:

```json
[{"flag": "fast", "count": 12}, {"flag": "night", "count": 3}]
```

It counts only the objects **the request may see** (the query of the
request's [mode](permissions.md)). The [cache](cache.md) keeps its
answer, and `add_flag` and `remove_flag` make it stale, since they write
the table.

> **Coming from Django:** this is what a `FlagsAPIViewMixin` did in a
> real Django application, with the same action names and answers. Two
> things differ: removing a missing flag was a 500 there, and `get_flags`
> counted the whole table, whoever asked.

#### Flags left out of the counts: `Flags<H>` {#hidden-flags}

Some flags are marks a program leaves (a job's `check:late`, a copy's
`clone_parent:12`), not labels for the users' lists. `Flags<H>` leaves
them out of `get_flags`' counts: `H` is a type that says their prefixes,
with the trait [`HiddenFlags`](api:zeste::behaviours::HiddenFlags). The
railway hides what its checks leave:

```rust
// sample/crates/network/network-api/src/lines/views.rs
pub struct LineFlags;

impl HiddenFlags for LineFlags {
    const PREFIXES: &'static [&'static str] = &["check:"];
}

#[resource(.., behaviours(Flags<LineFlags>, ..))]
pub struct LineResource;
```

```text
GET /lines/get_flags              [{"flag": "fast", "count": 1}]
GET /lines/get_flags?full_flags   [{"flag": "check:full", "count": 1},
                                   {"flag": "check:late", "count": 1},
                                   {"flag": "fast", "count": 1}]
```

- A flag is hidden when it starts with one of the prefixes; a whole
  flag is its own prefix.
- Only the counts change. A hidden flag is still on the object, in its
  `flags`; `?flags=check:late` filters by it; `add_flag` and
  `remove_flag` change it as any other.
- `?full_flags`, present whatever its value (even `full_flags=0`),
  counts every flag. The OpenAPI document shows the parameter on
  `get_flags`, with the prefixes, only on a resource that hides some.
- `Flags` alone is `Flags<AllFlags>`: nothing hidden, no `full_flags`.

> **Coming from Django:** this is a `FlagsAPIViewMixin`'s
> `flags_exclude` and its `?full_flags`. `flags_exclude` took strings
> (a whole flag) or regular expressions; every one a real application
> used was a prefix (`re.compile("parent:.*")`), which `PREFIXES` says.

### `Compiled` and `Content`: a column computed from another

`Compiled<C>` writes a column computed from another one, on every write
that sets the source. A write that sets the source to `null` empties the
target. A write that does not touch the source leaves the target alone.

`Content` is `Compiled` with markdown: it renders `content_src` into
`content_html` (the field group `zeste::behaviours::content`, the feature
`markdown`). The railway puts it on the model.

The markdown is rendered with comrak: CommonMark, with GitHub's tables,
strikethrough, autolinks and footnotes, and typographic quotes, dashes
and ellipses, as pandoc writes them (`'` becomes `’`, `--` becomes `–`).
Raw HTML in the source is not kept, so a `<script>` in a description is
not sent to browsers. `zeste::behaviours::Markdown::html(source)` renders
a text the same way, for code of your own.

#### Going further: a rendering of your own

An application that needs another rendering (pandoc itself, shortcuts of
its own) writes its own [`Compile`](api:zeste::behaviours::Compile), and uses `Compiled<…>` with it:

```rust
use zeste::behaviours::{Compile, Compiled};

pub struct Pandoc;

impl Compile for Pandoc {
    const SOURCE: &'static str = "content_src";
    const TARGET: &'static str = "content_html";
    fn compile(source: &str) -> String {
        run_pandoc(source)   // your own function
    }
}

#[resource(…, behaviours(Compiled<Pandoc>))]
```

`Compiled<C>` works on a model too: `#[model(behaviours(Compiled<Pandoc>))]`.

### Images

[`Image`](api:zeste::images::Image), [`Dimensions<P>`](api:zeste::images::Dimensions), `Images<G>` and [`Logo<L>`](api:zeste::images::Logo) read an image's size
on upload, and give a resource a gallery's and a logo's actions. They are
described in [Images](images.md).

## In what order they run {#in-what-order}

On a write through a resource:

1. the model's behaviours, in the order of `#[model(behaviours(..))]`;
2. then the resource's behaviours, in the order of
   `#[resource(behaviours(..))]`;
3. then the resource's own hooks ([Inputs](inputs.md#hooks)).

So a hook sees what the behaviours set. The model's own writes
(`insert`, `save`, `update`) run only the first step ([Writing an
object](models/writing.md)).

A behaviour works on the write, not on the input. It reads and sets the
columns of the [`Insert`](api:zeste::query::Insert) or the [`Update`](api:zeste::query::Update) by their names
(`insert.literal("content_src")`, `insert.sets("created")`), so it works
with any input the resource has.

## A behaviour's actions and rules

A behaviour's actions are the resource's actions. The resource's rules
name them like any other action: above, `actions(get_flags)` lets anyone
count the flags, while only the staff can add them. The rules are checked
when compiling: a rule that names an action the resource does not have
does not compile. The OpenAPI document lists a behaviour's actions with
the resource's ([OpenAPI](openapi.md)).

## Writing a behaviour {#writing-one}

### On a resource

A behaviour of a resource implements [`Behaviour<R>`](api:zeste::api::Behaviour) for every resource
`R`. Here is one that writes a slug from the name, on a creation:

```rust
use zeste::api::{ApiError, Behaviour, Ctx, Resource};
use zeste::query::{Insert, Prefix, Value};

pub struct Slugged;

impl<R: Resource> Behaviour<R> for Slugged {
    const COLUMNS: &'static [&'static str] = &["name", "slug"];
    type Parameters = ();

    async fn creating(_ctx: &Ctx, insert: Insert<R::Model>) -> Result<Insert<R::Model>, ApiError> {
        let Some(Value::Text(name)) = insert.literal("name") else { return Ok(insert) };
        let slug = slugify(name);   // your own function
        Ok(insert.value(Prefix::root::<R::Model>().col::<String>("slug"), slug))
    }
}
```

- `COLUMNS` are the columns the model must have; the compiler checks them.
- `WRITES` are the columns it sets on every creation, whatever the
  client sent (`&[]` by default). An input generated from the model
  leaves them out, and they count as written for the columns a creation
  must write ([above](#writes)). `Slugged` above needs `name` and writes
  `slug`, so it would say `const WRITES: &'static [&'static str] =
  &["slug"];`. A behaviour that writes a column and does not list it
  gets one of two answers from the build: a required column "nothing
  writes", or nothing, and a generated input that offers a column the
  behaviour then overwrites.
- `creating` runs before an insert and `updating` before an update (it
  also receives the object as it is). Each has a default that does
  nothing.
- `type Parameters` is what the behaviour reads from the query string:
  `()` for nothing, or a struct deriving [`Parameters`](parameters.md).
  `filter(query, params)` receives it, already read, on a list, and
  returns the query filtered. The resource lists these parameters with
  its own, in the OpenAPI document too. `Flags` reads [`FlagsParams`](api:zeste::behaviours::FlagsParams)
  (`flags`, on a list).
- `actions()` gives the behaviour's actions. A behaviour with actions
  also names them all in `const ACTIONS` (`Flags` has `&["add_flag",
  "remove_flag", "get_flags"]`). The resource's rules are checked against
  these names when compiling ([Permissions](permissions.md)). A debug
  build stops, when it makes the routes, on an action the list forgot.

### On a model

A behaviour of a model implements `zeste::query::ModelBehaviour<M>`. It
has `COLUMNS`, `WRITES`, `inserting(insert)` and `updating(update)`. These are not
`async` and take no request: a model's behaviour is about the data
only, so that it can run on every write, including those of a job or a
command. A behaviour that needs the request, or adds routes, is a
resource's. `Tracking` and `Compiled` implement both traits, so they can
be put on either.

## Reference

| Behaviour | Columns (field group) | Writes on a creation | On | What it does |
| --- | --- | --- | --- | --- |
| [`Tracking`](api:zeste::behaviours::Tracking) | `created`, `updated` (`tracking`) | both | model, resource | sets both on a creation, `updated` on a change |
| [`Flags`](api:zeste::behaviours::Flags) | `flags` (`flags`) | none | resource | the filter `?flags=a,b` (objects that have both); the actions `add_flag` and `remove_flag` (`{"flag": "a"}` or `{"flags": […]}`, answered `{"flags": […]}`); `get_flags`, how many of the objects the request may see have each, `[{"flag": "a", "count": 12}, …]`; `Flags<H>` leaves out those whose prefixes [`HiddenFlags`](api:zeste::behaviours::HiddenFlags) `H` names, unless `?full_flags` |
| [`Compiled<C>`](api:zeste::behaviours::Compiled) | `C::SOURCE`, `C::TARGET` | `C::TARGET` | model, resource | on a write that sets the source, the target is [`C::compile(source)`](api:zeste::behaviours::Compile::compile) |
| [`Content`](api:zeste::behaviours::Content) | `content_src`, `content_html` (`content`) | `content_html` | model, resource | `Compiled` with markdown (feature `markdown`) |
| [`Image`](api:zeste::images::Image), [`Dimensions<P>`](api:zeste::images::Dimensions), [`Images<G>`](api:zeste::images::Images), [`Logo<L>`](api:zeste::images::Logo) | an image's file, width and height; a link table; a foreign key | the width, height and type (`Dimensions`) | resource | [Images](images.md): the size read on upload, a gallery's and a logo's actions |

### The `Behaviour<R>` trait

| Item | Default | |
| --- | --- | --- |
| [`const COLUMNS`](api:zeste::api::Behaviour::COLUMNS) | `&[]` | the columns the model must have |
| [`const WRITES`](api:zeste::api::Behaviour::WRITES) | `&[]` | the columns every creation sets, whatever the client sent |
| [`const ACTIONS`](api:zeste::api::Behaviour::ACTIONS) | `&[]` | the names of its actions |
| [`type Parameters`](api:zeste::api::Behaviour::Parameters) | (required) | what it reads from the query string, `()` for nothing |
| [`creating(ctx, insert)`](api:zeste::api::Behaviour::creating) | returns the insert | before an insert |
| [`updating(ctx, current, update)`](api:zeste::api::Behaviour::updating) | returns the update | before an update of `current` |
| [`filter(query, params)`](api:zeste::api::Behaviour::filter) | returns the query | on a list |
| [`actions()`](api:zeste::api::Behaviour::actions) | none | its actions |

### Markdown checked against pandoc

On the markdown sources of a real Django application, which pandoc
rendered, zeste's HTML is the same for 2,121 of 2,156 producers, 609 of
612 products, 2 of 2 families and 23 of 24 storages. The differences:
quotes whose side is ambiguous (`" La Porée "`), and a list written
without a blank line before it, which CommonMark reads as a list and
pandoc's markdown does not.
