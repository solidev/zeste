# Users and rights

A page says who may read it, as a resource's `#[rule]` does, and how
often, as its `throttle` does. Both are checked before the handler, and
before a kept copy is sent: a page kept for the signed-in is never
served to the anonymous.

## Who may read a page {#allow}

```rust
// crates/zeste/tests/pages_rules.rs
{{#include ../../../crates/zeste/tests/pages_rules.rs:site}}
```

[`Page::allow(who)`](api:zeste::pages::Page::allow) lets a kind of reader
in: [`Who`](api:zeste::api::Who)'s `Authenticated`, `Staff`,
`Superuser`, `Group(&["librarians"])`, the same as a resource's rules.
Several: any of them lets in. None: everyone may read the page.

A reader the page refuses:

| | |
| --- | --- |
| anonymous, the site has a [`sign_in`](api:zeste::pages::Pages::sign_in) page | `302` to it, the path asked for in `?next=` (Django's `login_required` and `LOGIN_URL`) |
| anonymous, no sign-in page | the 401 page |
| signed in | the 403 page |

```text
GET /mes-prets?tri=date        → 302, Location: /connexion?next=%2Fmes-prets%3Ftri%3Ddate
GET /stock   (a member)        → 403
GET /stock   (a librarian)     → 200
```

## The sign-in page {#sign-in}

With zeste-auth's [cookies](../signing-in.md#cookies) on, the sign-in page
is a form posted to zeste-auth's `/auth/token`, which answers a browser's
form with a `303`: to `next` once signed in, the cookies set; back to
the sign-in page with `failed=1` when refused.

```html
<form method="post" action="/auth/token">
  {% if failed %}<p class="error">Wrong name or password.</p>{% endif %}
  <input name="username"> <input name="password" type="password">
  <input type="hidden" name="next" value="{{ next }}">
  <button>Sign in</button>
</form>
```

```rust
async fn sign_in(page: PageCall) -> Result<Html, PageError> {
    let next = page.query("next").unwrap_or("/").to_owned();
    let failed = page.query("failed").is_some();
    Html::of(SignIn { next, failed })
}
```

`next` is a path of the site: zeste-auth sends anything else to `/`, so
that the form cannot send anyone to another site. Signing out is a form
posted to `/auth/logout`, with its `next`.
`zeste routes` says each page's readers (`the page \`stock\`, staff`);
`zeste check` refuses a sign-in page that is not a page.

What a page shows of its reader is the handler's: `page.ctx.user` is
the [`Identity`](api:zeste::api::Identity), or `None`
([The signed-in user](pages-and-forms.md#user)). A list of the reader's
own rows starts from them:
`page.listing(Query::<Loan>::new().filter(Loan::member_id().eq(id)))`
([Lists](lists.md)).

## How often: `throttle` {#throttle}

[`Page::throttle("2/hour")`](api:zeste::pages::Page::throttle): each
signed-in user, and each address of the anonymous, may ask so many
times in the window; past it, the 429 page. A contact form, a search
that costs: the rates are the API's (`100/hour`, `5/10minutes`), counted
in the same store (memory, or Redis shared by the processes), whether
the application throttles its API or not. A rate that does not read is
said by `zeste check`.

## Coming from Django

| Django | zeste |
| --- | --- |
| `@login_required`, `LoginRequiredMixin`, `LOGIN_URL`, `?next=` | `.allow(Who::Authenticated)`, `Pages::sign_in("sign_in")` |
| `@staff_member_required`, `@user_passes_test(is_staff)` | `.allow(Who::Staff)` |
| `@permission_required`, groups | `.allow(Who::Group(&["librarians"]))` |
| django-ratelimit's `@ratelimit(rate="2/h")` | `.throttle("2/hour")` |
