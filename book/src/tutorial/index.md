# Tutorial: a library API

This tutorial builds a small, complete REST API with zeste, one step at a
time. If you have followed Django's "Writing your first Django app"
tutorial, the path will feel familiar: create a project, describe the
data, serve it over HTTP, open it to users, add some behaviour of your
own, and test it.

The application is a **library**:

- the library has **authors** and **books**;
- anyone can read the catalogue, but only librarians can change it;
- signed-in members can **borrow** a book and **give it back**;
- members see their own loans, librarians see every loan.

Every command and every answer shown in these pages was really run. The
project is kept in zeste's repository, in `book/tutorial-project/`, with
the script that builds it again from `zeste new`: the code and the
answers you read here are copied from it.

## The parts

1. [Creating a project](part1-project.md): `zeste new`, what it writes,
   and the first `zeste serve`.
2. [Models and migrations](part2-models.md): authors and books, a foreign
   key, and the SQL that `zeste make` writes.
3. [A first resource](part3-resources.md): the `/books` endpoint, its
   serializer and its input; creating, reading, changing and deleting
   books with `curl`.
4. [Lists: filters, search, ordering, pages](part4-lists.md): a field
   of choices, and what a client can ask of a list.
5. [Users and permissions](part5-users.md): signing in with `zeste-auth`,
   a second domain for the loans, rules, and permission modes.
6. [Actions and tests](part6-actions-tests.md): a `give_back` action, a
   test that runs the whole story over HTTP, and what the checks promise.

Each part takes between fifteen and thirty minutes.

## What you need

- **Rust**, 1.95 or later (`rustup update`).
- **Docker**, to run PostgreSQL. Any PostgreSQL server will do if you
  already have one.
- **`curl`**, to talk to the API. Any HTTP client works.

You should be able to read Rust. You do not need to know how macros work:
zeste uses *derives* ([`#[derive(Model)]`](api:derive@zeste::Model), [`#[derive(Resource)]`](api:derive@zeste::Resource)) to write
most of the code for you, and you will only write attributes on structs.

## Where to go after

The same library's **site**, its HTML pages, is the second tutorial:
[A library site](../site/index.md).

The tutorial shows the common path. Each topic has a chapter of its own
that goes into detail: [Models](../models/index.md), [Queries](../queries/index.md),
[Resources](../resources.md), [Serializers](../serializers.md),
[Inputs](../inputs.md), [Filters](../filters.md),
[Permissions](../permissions.md), and the others in the table of
contents. [zeste for Django developers](../from-django.md) maps the Django
names you know to the zeste ones.
