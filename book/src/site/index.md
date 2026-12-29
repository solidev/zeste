# Tutorial: a library site

The first tutorial built a library's **API**. This one builds its
**site**: HTML pages written by the server, read by a browser, a search
engine, a feed reader. If you have followed Django's "Writing your first
Django app", the path is the same: a first view and its template, the
pages of a model written by hand, then the same pages declared as
generic views, forms, users, tests.

The site, part by part:

- a home page, then the catalogue: a list of the books, a page per book,
  an author's page with their books;
- a search, filters, an ordering, pages of results;
- members who sign in; librarians who add, change and delete books;
- a "Borrow it" button, a contact form that cannot be flooded;
- a home page kept for a minute, a feed of the new books, a sitemap;
- the tests of the site.

It does not need the first tutorial: it starts from `zeste new`, with the
same two models, authors and books. Every command and every page shown
was really run: the project is kept in zeste's repository,
`book/site-project/`, with the script that builds it again.

## The parts, and the API's chapters they mirror

Each part is a level of the book's section [The API](../resources.md),
for pages: a page set is to pages what a resource is to the API.

| Part | What it adds | In The API |
| --- | --- | --- |
| [1. A first page](part1-first-page.md) | a pages crate, a home page and its template | [Views](../views.md) |
| [2. The catalogue as functions](part2-functions.md) | a list and a page per book, written by hand | [Views](../views.md) |
| [3. The catalogue as a page set](part3-page-set.md) | `zeste add pages`, the same pages declared; an author's page | [Resources](../resources.md), [Nested routes](../nested-routes.md), [Serializers](../serializers.md) |
| [4. Search, filters, ordering, pages](part4-lists.md) | what a reader can ask of the list | [Filters](../filters.md), [Pagination](../pagination.md), [Parameters](../parameters.md) |
| [5. Members and rights](part5-members.md) | signing in with cookies, who may read and write | [Authentication](../authentication.md), [Signing in](../signing-in.md), [Permissions](../permissions.md) |
| [6. Forms](part6-forms.md) | adding, changing, deleting a book | [Inputs](../inputs.md) |
| [7. Actions](part7-actions.md) | a button that borrows a book; a throttled form | [Actions](../actions.md), [Throttling](../throttling.md) |
| [8. A page kept](part8-kept.md) | the home page kept, a `304` | [Cache](../cache.md) |
| [9. Feeds and sitemaps](part9-feeds.md) | what the site tells other sites | [OpenAPI](../openapi.md) |
| [10. Tests](part10-tests.md) | the site tested over HTTP | [Testing](../testing.md) |
| [11. Two languages](part11-languages.md) | English and French: a URL per language, the texts from `.po` files | [Translated fields](../models/translated-fields.md) |

Each part takes fifteen to thirty minutes. You need what the first
tutorial needs ([What you need](../tutorial/index.md#what-you-need)),
and a browser, or `curl`.

The reference for each piece is the section [Pages](../pages/index.md).
