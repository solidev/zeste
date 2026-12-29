# Part 6: Forms

The page set's forms read what is posted with the model's **input**,
the same as an API's resource ([Inputs](../inputs.md)): its types, the
author the book points to, a slug taken. Bob, signed in, adds a book.

The form's template calls a macro per field: its label, its value sent
back, its error.

```html
<!-- crates/catalog/catalog-pages/src/books/form.html -->
{{#include ../../site-project/steps/part3/crates/catalog/catalog-pages/src/books/form.html}}
```

```html
<!-- crates/catalog/catalog-pages/templates/fields.html, written by zeste add pages -->
{{#include ../../site-project/out/generated/p3/crates/catalog/catalog-pages/templates/fields.html}}
```

The author is a `<select>` of every author, by name, filled by
`BookEdit`'s `FormTemplate::new` (`authors`): a library has some hundreds;
a larger table would filter it by another field, or ask the API's list
as the reader types. The year is a `number` input, which the browser
checks before sending; the input checks it again.

A browser sends nothing for a checkbox left unticked: the form lists
its checkboxes in `unchecked`, and one listed and not sent is `false`.

## Refused

A title missing, a year that is not one, an author that does not exist:
each field says what is wrong, what was sent written back, with a 422.

```text
{{#include ../../site-project/out/p6-create-wrong.txt}}
```

What must be unique is checked once the rest is right:

```text
{{#include ../../site-project/out/p6-create-taken.txt}}
```

## Written

Written, the book's page:

```text
{{#include ../../site-project/out/p6-create.txt}}
```

The change's form is filled from the book; posted, the book changes:

```text
{{#include ../../site-project/out/p6-update.txt}}
```

The deletion asks to confirm, then deletes and goes to the list:

```text
{{#include ../../site-project/out/p6-delete.txt}}
```

```text
{{#include ../../site-project/out/p6-deleted.txt}}
```

Every write runs in a transaction, the model's behaviours and hooks
with it, as the API's. A function page writes the same way:
`page.create::<BookForm>()`, `page.update::<BookForm>(&book)`,
`page.delete(&book)` ([Forms and writes](../pages/forms.md)).

**CSRF.** The forms are posted with Bob's cookie: zeste-auth checks that
they come from the site (their `Origin`). No token to put in a form.

Next: [actions](part7-actions.md).
