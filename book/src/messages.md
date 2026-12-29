# zeste's own messages

zeste answers a client with sentences of its own: a field that is
required, a parameter that does not read, a refusal, a page past the
last. There are about ninety, most of them DRF's, Django's,
django-filter's and simplejwt's own sentences. zeste writes each one in
**the request's language**:

```text
GET /stations/999                    Accept-Language: fr
404 {"detail": "Pas trouvé."}

POST /stations {"name": " "}         Accept-Language: fr
400 {"name": ["Ce champ ne peut être vide."]}
```

## Which language {#language}

It is the request's, as a translated field reads it
([Translated fields](models/translated-fields.md#api)): `?lang=`, then
the user's own language, then `Accept-Language`, then the application's
master. The answer is in the first of these that zeste translates;
otherwise it is in English.

- An application **without languages** answers in English, as before.
- An application whose master is French (`languages = ["fr", "en"]`)
  answers in French, unless the request asks for English.
- zeste ships **English and French**. A request in Spanish gets zeste's
  English, unless the application translates zeste's messages itself
  ([Translating a library](translations.md#libraries-translated)).

A 401, a 413 (a body too large), a 429 and CSRF's 403 are written
before the request has a context: their language is read from the
request alone (`?lang=`, `Accept-Language`).

## What is translated {#what}

- bodies' validation: a field required, null or blank, a length or a
  bound, a choice, a type, a date's format, a key that does not exist, a
  unique value;
- query parameters and filters: "Enter a number.", lists, dates, UUIDs,
  an unknown field or filter, `?fields=`'s syntax (each problem a
  sentence of its own), `limit`, `offset`, cursors; a parameter type of
  the application's own refuses with its message
  ([Parameters](parameters.md));
- a body that is not JSON, by its place and its kind ("Invalid JSON at
  line 1, column 2: the text is not JSON."), serde's own sentence not
  sent; an action's body read as an input is, its mistakes at their
  fields; a form's parts;
- refusals and failures: 401, 403, 404, 405, 409, 413, 429, 500, 503,
  the database's constraints;
- zeste-auth's answers (credentials, tokens, codes, passwords, signing
  out) and its default mails;
- the forms and lists of [pages](pages/forms.md), which show the API's
  refusals in the page's language.

A message that holds another (`` `fields`: a `)` is missing. ``, a
nested field's error, an invalid JSON's kind) writes both in the same
language: no English fragment inside a French sentence.

Not translated: the OpenAPI document, compile errors, `zeste check`, the
logs and the command line. They are written for the developer, in
English. A text that comes from elsewhere is left as it comes: an
application's own text, PostgreSQL's cause of an invalid regular
expression, a column type's own sentence (a geometry's).

## The table {#table}

Every message in English and in French, with sample values, is frozen
in zeste's tests (`crates/zeste/tests/snapshots/messages__messages.snap`),
so that a sentence changed is seen in review:

```text
{{#include ../../crates/zeste/tests/snapshots/messages__messages.snap:5:16}}
…
```

Each message also has a machine code, DRF's
([`Msg::code`](api:zeste::api::Msg::code): `required`, `max_length`,
`throttled`…), for an error format that sends codes.

## An application's messages {#application}

An error holds a [`Message`](api:zeste::api::Message): one of zeste's
sentences ([`Msg`](api:zeste::api::Msg)), an application's text, or an
application's translated message. A text is written as it is:

```rust
ApiError::field(LoanInField::Book, "Ce livre est sorti.")      // a text, in its language
ApiError::BadRequest(format!("The journey is {status}.").into())
```

An application's own messages can follow the request's language too. An
enum that derives `Translate` converts into a `Message`
([Translations](translations.md#derive)):

```rust
#[derive(Translate)]
enum LoanError {
    #[msg("This book is out.")]
    Out,
}

return Err(ApiError::field(LoanInField::Book, LoanError::Out));   // in the request's language
```
