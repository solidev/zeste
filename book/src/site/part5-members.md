# Part 5: Members and rights

The staff writes the books; members will borrow them. A browser signs
in with **cookies**: zeste-auth's, the same users as the API's
([Signing in](../signing-in.md)).

## Signing in

zeste-auth is added as in the first tutorial
([Part 5](../tutorial/part5-users.md)), with its cookies on, and the
site says where an anonymous reader is sent when a page refuses them:

```rust
// app/src/lib.rs
{{#include ../../site-project/steps/part5/app/src/lib.rs:auth}}
```

```rust
{{#include ../../site-project/steps/part5/app/src/lib.rs:site}}
```

The sign-in page is a form posted to zeste-auth's `/auth/token`. A
browser's form is answered with a redirection: to `next` once signed in,
the cookies set; back to the form when refused, `failed` saying why.

```rust
// crates/catalog/catalog-pages/src/account.rs
{{#include ../../site-project/steps/part5/crates/catalog/catalog-pages/src/account.rs:sign_in}}
```

```html
<!-- crates/catalog/catalog-pages/src/sign_in.html -->
{{#include ../../site-project/steps/part5/crates/catalog/catalog-pages/src/sign_in.html}}
```

And a page of the reader's own, for the signed-in only (`allow`), never
kept for another (`personal`):

```rust
{{#include ../../site-project/steps/part5/crates/catalog/catalog-pages/src/lib.rs:pages}}
```

```rust
{{#include ../../site-project/steps/part5/crates/catalog/catalog-pages/src/account.rs:account}}
```

Two users: Alice, a member, and Bob, a librarian (the staff):

```text
{{#include ../../site-project/out/p5-alice.txt}}
```

```text
{{#include ../../site-project/out/p5-bob.txt}}
```

## Who may do what

The page set's rules are a resource's: the forms are the staff's. An
anonymous reader is sent to sign in, the page they asked for in `next`:

```text
{{#include ../../site-project/out/p5-new-anonymous.txt}}
```

```text
{{#include ../../site-project/out/p5-sign-in-wrong.txt}}
```

```text
{{#include ../../site-project/out/p5-sign-in-alice.txt}}
```

```text
{{#include ../../site-project/out/p5-account.txt}}
```

She stays signed in while she reads: the server renews the access cookie
from the refresh one ([Staying signed in](../signing-in.md#staying-signed-in)).

Alice is signed in, but she is not the staff: the form is a 403.

```text
{{#include ../../site-project/out/p5-new-member.txt}}
```

Bob signs in, and is sent to the page he asked for:

```text
{{#include ../../site-project/out/p5-sign-in-bob.txt}}
```

```text
{{#include ../../site-project/out/p5-new-staff.txt}}
```

`zeste routes` says who reads each page:

```text
{{#include ../../site-project/out/p5-routes.txt}}
```

A page written as a function says the same with
`Page::get(..).allow(Who::Staff)` ([Users and rights](../pages/users.md)).

Next: [the forms](part6-forms.md).
