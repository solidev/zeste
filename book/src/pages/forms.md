# Forms and writes

A form that writes a model is checked as the API checks a body: by the
model's [input](../inputs.md), the same struct a resource takes. Its
types, its lengths, its minimums, the keys it points to and what must be
unique are said once, for the API and the pages alike; the page shows
each field's message beside it, and writes the model with its
behaviours and hooks, as a resource does.

## The input

```rust
// crates/zeste/tests/pages_forms.rs
{{#include ../../../crates/zeste/tests/pages_forms.rs:input}}
```

## The pages

```rust
// crates/zeste/tests/pages_forms.rs
{{#include ../../../crates/zeste/tests/pages_forms.rs:pages}}
```

| | |
| --- | --- |
| [`page.create::<I>()`](api:zeste::pages::PageCall::create) | the form read by `I`, the new object written; its key |
| `page.create_with::<I>(\|insert\| …)` | the same, with the columns the page sets itself (the signed-in user as the author) |
| [`page.update::<I>(&row)`](api:zeste::pages::PageCall::update) | the form read by `I`, the fields it has written over `row` |
| [`page.delete(&row)`](api:zeste::pages::PageCall::delete) | the row deleted, its model's `deleting` hook first |
| [`page.input::<I>()`](api:zeste::pages::PageCall::input) | the form read by `I`, nothing written: the page writes it its own way |

Each write runs in a transaction. Each answers a
[`Written`](api:zeste::pages::Written): `Ok(value)` written, or
`Err(form)`, the form refused, a [`FormState`](api:zeste::pages::FormState)
with the values sent and each field's errors, to show again with a
`422`. A failure (the database) is the outer error, the 500 page, as
`?` says it.

What the input checks, in the order the API does: each field's type
and its rules (`This field is required.`, `Ensure this value is greater
than or equal to 1450.`), then the keys the form points to (`Invalid pk
"9" - object does not exist.`), then, once all is right, what must be
unique (`book with this slug already exists.`). The messages are DRF's,
as the API's.

## A form's texts

A browser sends a form's fields as texts. The input reads them as their
fields' types, as it reads a `multipart/form-data` body:

| Sent | Read |
| --- | --- |
| `year=1947` | the number 1947; `year=soon` is `Invalid value.` |
| `bought=2026-01-02`, `at=2026-01-02T08:00` | a date, a local date and time, as `<input type="date">` and `datetime-local` send them; [other formats](../models/fields.md#client-dates) are refused, `Expected a date as YYYY-MM-DD.` |
| `lent=true`, `lent=false` | a boolean |
| `year=` (an empty input) | not sent: a required field's error, an optional one left out; a nullable field null, a text among them. A text that is not nullable is `""` |
| `tags=a&tags=b` | a list; a single `tags=a` a list of one |
| `images=3&images=5` | a many-to-many's keys, `[3, 5]` (a multi-select) |
| `unchecked=lent`, no `lent` | `false`: a checkbox left unticked |
| `unchecked=images`, no `images` | `[]`: a multi-select left empty |

A browser sends nothing for a checkbox left unticked, nor for a
multi-select with nothing selected, so a form lists them in a hidden
field named `unchecked`: each one listed and not sent is `false`, or `[]`
for a list (the set is emptied). The checkbox macro below writes it; a
multi-select adds its own `<input type="hidden" name="unchecked"
value="images">`.

## The template

[`FormState`](api:zeste::pages::FormState) is what the template reads:

| | |
| --- | --- |
| `FormState::new()`, `.with("year", 2026)` | a creation's form, its defaults |
| `FormState::of(&row)` | a change's form, filled from an object that serializes (the model, a serializer's output) |
| `form.value("title")` | the value sent, or the object's; `""` |
| `form.values("tags")`, `form.selected("tags", "a")` | a list's values, an `<option>` selected |
| `form.checked("lent")` | a checkbox ticked |
| `form.error("title")`, `form.errors("title")` | a field's first error, all of them |
| `form.non_field_errors()` | the errors of no field: values unique together |
| `form.add_error("title", "…")` | an error of the page's own check |

The fields are written once, as askama macros, and called for each:

```html
<!-- crates/zeste/tests/library/fields.html -->
{{#include ../../../crates/zeste/tests/library/fields.html}}
```

```html
<!-- crates/zeste/tests/library/book_form.html -->
{{#include ../../../crates/zeste/tests/library/book_form.html}}
```

A value sent is written back escaped: a quote in a title cannot close
the attribute. The form posts with the user's cookie, and zeste-auth
checks that it comes from the site ([CSRF](pages-and-forms.md#forms)).

## A form of no model

A contact form, a search, an order of several things: the handler reads
the fields itself with [`page.form()`](pages-and-forms.md#forms), and
gives the template what was sent and its errors, a `FormState` or a
struct of its own.

## Coming from Django

| Django | zeste |
| --- | --- |
| `ModelForm`, `fields = [...]` | the model's input, `#[zeste::input(model = Book, fields(..))]`: the API's |
| `form.is_valid()`, `form.save()` | `page.create::<I>()`, `page.update::<I>(&row)` |
| `form.save(commit=False)`, then setting a field | `page.create_with::<I>(\|insert\| insert.value(Book::author(), id))` |
| `CreateView`, `UpdateView`, `DeleteView`, `success_url` | the handlers above, `Html::redirect(..)` |
| `form.errors`, `form.non_field_errors` | `form.error(name)`, `form.non_field_errors()` |
| `{{ form.as_p }}`, widgets | askama macros of the site's own |
| `initial={...}` | `FormState::new().with(..)` |
